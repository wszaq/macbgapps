//! Docker containers (through `docker`) and the Colima VM (through `colima`).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{error_text, BgSource, ListError};
use crate::host::TIMED_OUT;
use crate::{appdata, undo, ApplyError, CmdOutput, Host, Item, Source, Switch};

pub(crate) struct Docker;

/// The fields of `docker ps --format '{{json .}}'` that we use.
#[derive(Deserialize)]
struct Ps {
    #[serde(rename = "Names")]
    names: String,
    #[serde(rename = "Image")]
    image: String,
    #[serde(rename = "State")]
    state: String,
    #[serde(rename = "Status")]
    status: String,
}

/// What `docker` prints when the daemon is down: before version 29, and since.
const DOWN: [&str; 2] = [
    "Cannot connect to the Docker daemon",
    "failed to connect to the docker API",
];

impl BgSource for Docker {
    fn name(&self) -> &'static str {
        "docker"
    }

    fn kinds(&self) -> &'static [Source] {
        &[Source::Container, Source::Colima]
    }

    /// A failing `docker ps` never hides the Colima item, so Colima can start Docker again.
    fn list(&self, host: &dyn Host) -> Result<Vec<Item>, ListError> {
        let out = host.query("docker", &["ps", "-a", "--format", "{{json .}}"]);
        // A missing `docker` or a down daemon gives no containers and no warning.
        let down = out.status == 127 || DOWN.iter().any(|text| out.stderr.contains(text));
        let containers = if down {
            Ok(vec![])
        } else {
            containers(host, &out)
        };
        let vm = colima(host, down);
        match containers {
            Ok(mut items) => {
                items.extend(vm);
                Ok(items)
            }
            Err(message) => Err(ListError {
                items: vm.into_iter().collect(),
                message,
            }),
        }
    }

    fn apply(
        &self,
        host: &dyn Host,
        item: &Item,
        switch: Switch,
        on: bool,
    ) -> Result<(), ApplyError> {
        let name = item.name.as_str();
        let verb = if on { "start" } else { "stop" };
        match (item.source, switch) {
            (Source::Colima, _) => run(host, "colima", &[verb]),
            (_, Switch::Active) => run(host, "docker", &[verb, name]),
            (_, Switch::Autostart) => set_autostart(host, item, on),
        }
    }
}

/// Runs a command that changes something.
fn run(host: &dyn Host, program: &str, args: &[&str]) -> Result<(), ApplyError> {
    let out = host.run(program, args, None);
    if out.status == 0 {
        return Ok(());
    }
    let cmd = format!("{program} {}", args[0]);
    Err(ApplyError::Failed(error_text(&cmd, &out)))
}

/// The restart policy that a container had before Autostart off: its undo entry.
#[derive(Serialize, Deserialize)]
struct SavedPolicy {
    name: String,
    /// As `docker update --restart` takes it, e.g. `always` or `on-failure:3`.
    policy: String,
}

impl undo::Entry for SavedPolicy {
    const LIST: &'static str = "restart_policies";
    fn name(&self) -> &str {
        &self.name
    }
}

/// Off saves the restart policy and sets `no`. On sets the saved policy again, or
/// `unless-stopped` if there is none.
fn set_autostart(host: &dyn Host, item: &Item, on: bool) -> Result<(), ApplyError> {
    let name = item.name.as_str();
    let old = restart_policy(host, name)?;
    // On must not replace a policy like `always`, and off must not save `no`.
    if is_autostart(&old) == on {
        return Ok(());
    }
    appdata::log_note(host, &item.id, &format!("old restart policy: {old}"));
    let update = |policy: &str| run(host, "docker", &["update", "--restart", policy, name]);
    if on {
        undo::restoring(host, name, |saved: Option<&SavedPolicy>| {
            update(saved.map_or("unless-stopped", |s| s.policy.as_str()))
        })
    } else {
        let entry = SavedPolicy {
            name: name.to_string(),
            policy: old,
        };
        undo::saving(host, &entry, || update("no"))
    }
}

/// The containers from the output of `docker ps`.
fn containers(host: &dyn Host, out: &CmdOutput) -> Result<Vec<Item>, String> {
    if out.status != 0 {
        return Err(format!("docker ps failed: {}", out.stderr.trim()));
    }
    let mut rows = vec![];
    for line in out.stdout.lines().filter(|l| !l.trim().is_empty()) {
        let ps: Ps = serde_json::from_str(line).map_err(|e| format!("docker ps output: {e}"))?;
        let name = ps.names.split(',').next().unwrap_or_default().to_string();
        rows.push((name, ps));
    }
    let names: Vec<&str> = rows.iter().map(|(name, _)| name.as_str()).collect();
    let policies = restart_policies(host, &names);
    Ok(rows
        .into_iter()
        .map(|(name, ps)| Item {
            id: format!("container:{name}"),
            source: Source::Container,
            detail: format!("{}, {}", ps.image, ps.status),
            active: Some(ps.state == "running"),
            autostart: policies.get(&name).map(|p| is_autostart(p)),
            schedule: None,
            last_exit: exit_code(&ps.status),
            pid: None,
            read_only: None,
            switches: vec![Switch::Active, Switch::Autostart],
            name,
        })
        .collect())
}

/// The restart policy of every named container, from one `docker inspect` call.
/// A name that `docker inspect` cannot find is not in the map (it exits 1 and still
/// prints the others), so that container has unknown autostart.
fn restart_policies(host: &dyn Host, names: &[&str]) -> HashMap<String, String> {
    if names.is_empty() {
        return HashMap::new();
    }
    let mut args = vec![
        "inspect",
        "--format",
        "{{.Name}} {{.HostConfig.RestartPolicy.Name}}",
    ];
    args.extend(names);
    let out = host.query("docker", &args);
    out.stdout
        .lines()
        .filter_map(|line| {
            // `.Name` has a leading slash. A container name has no space.
            let (name, policy) = line.strip_prefix('/')?.split_once(' ')?;
            Some((name.to_string(), policy.trim().to_string()))
        })
        .collect()
}

fn is_autostart(policy: &str) -> bool {
    !matches!(policy, "" | "no")
}

/// The restart policy of one container, as `docker update --restart` takes it.
fn restart_policy(host: &dyn Host, name: &str) -> Result<String, ApplyError> {
    let args = [
        "inspect",
        "--format",
        "{{.HostConfig.RestartPolicy.Name}}:{{.HostConfig.RestartPolicy.MaximumRetryCount}}",
        name,
    ];
    let out = host.query("docker", &args);
    if out.status != 0 {
        return Err(ApplyError::Failed(error_text("docker inspect", &out)));
    }
    let policy = out.stdout.trim();
    // Only `on-failure` has a retry count, and 0 means no limit.
    Ok(policy.strip_suffix(":0").unwrap_or(policy).to_string())
}

/// "Exited (137) 3 days ago" gives 137.
fn exit_code(status: &str) -> Option<i32> {
    let rest = status.strip_prefix("Exited (")?;
    rest.split(')').next()?.parse().ok()
}

/// The Colima VM. No item if `colima` is not installed.
fn colima(host: &dyn Host, docker_down: bool) -> Option<Item> {
    let out = host.query("colima", &["status"]);
    if out.status == 127 {
        return None;
    }
    Some(Item {
        id: "colima:default".into(),
        source: Source::Colima,
        name: "Colima VM".into(),
        detail: if docker_down {
            "Docker daemon down".into()
        } else {
            "Docker runtime VM (default profile)".into()
        },
        active: (out.status != TIMED_OUT).then_some(out.status == 0),
        autostart: None,
        schedule: None,
        last_exit: None,
        pid: None,
        read_only: None,
        switches: vec![Switch::Active],
    })
}
