//! Docker containers (through `docker`) and the Colima VM (through `colima`).

use std::collections::HashMap;

use serde::Deserialize;

use super::{error_text, BgSource, ListError};
use crate::{appdata, ApplyError, CmdOutput, Host, Item, Source, Switch};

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

impl BgSource for Docker {
    fn name(&self) -> &'static str {
        "docker"
    }

    fn kinds(&self) -> &'static [Source] {
        &[Source::Container, Source::Colima]
    }

    /// A failing `docker ps` never hides the Colima item, so Colima can start Docker again.
    fn list(&self, host: &dyn Host) -> Result<Vec<Item>, ListError> {
        let out = host.run("docker", &["ps", "-a", "--format", "{{json .}}"], None);
        // A missing `docker` or a down daemon gives no containers and no warning.
        let down = out.status == 127 || out.stderr.contains("Cannot connect to the Docker daemon");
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
        let (program, args): (&str, Vec<&str>) = match (item.source, switch) {
            (Source::Colima, _) => ("colima", vec![if on { "start" } else { "stop" }]),
            (_, Switch::Active) => ("docker", vec![if on { "start" } else { "stop" }, name]),
            (_, Switch::Autostart) => {
                let old = restart_policy(host, name).unwrap_or_else(|| "unknown".into());
                appdata::log_note(host, &item.id, &format!("old restart policy: {old}"));
                let new = if on { "unless-stopped" } else { "no" };
                ("docker", vec!["update", "--restart", new, name])
            }
        };
        let out = host.run(program, &args, None);
        if out.status == 0 {
            return Ok(());
        }
        let cmd = format!("{program} {}", args[0]);
        Err(ApplyError::Failed(error_text(&cmd, &out)))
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
            autostart: policies.get(&name).map(|p| p != "no" && !p.is_empty()),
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
    let out = host.run("docker", &args, None);
    out.stdout
        .lines()
        .filter_map(|line| {
            // `.Name` has a leading slash. A container name has no space.
            let (name, policy) = line.strip_prefix('/')?.split_once(' ')?;
            Some((name.to_string(), policy.trim().to_string()))
        })
        .collect()
}

fn restart_policy(host: &dyn Host, name: &str) -> Option<String> {
    let args = [
        "inspect",
        "--format",
        "{{.HostConfig.RestartPolicy.Name}}",
        name,
    ];
    let out = host.run("docker", &args, None);
    (out.status == 0).then(|| out.stdout.trim().to_string())
}

/// "Exited (137) 3 days ago" gives 137.
fn exit_code(status: &str) -> Option<i32> {
    let rest = status.strip_prefix("Exited (")?;
    rest.split(')').next()?.parse().ok()
}

/// The Colima VM. No item if `colima` is not installed.
fn colima(host: &dyn Host, docker_down: bool) -> Option<Item> {
    let out = host.run("colima", &["status"], None);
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
        active: Some(out.status == 0),
        autostart: None,
        schedule: None,
        last_exit: None,
        pid: None,
        read_only: None,
        switches: vec![Switch::Active],
    })
}
