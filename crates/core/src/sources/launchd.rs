//! Everything about launchd: reading job plists, asking `launchctl` for the
//! state of jobs, and starting, stopping and enabling them.
//! The sources (`LaunchAgents`, `Library`) only pick a folder and a `Domain`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use plist::{Dictionary, Value};

use super::{error_text, ListError};
use crate::{ApplyError, Host, Item, Source, Switch};

/// The launchd domain that the jobs of a folder load in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Domain {
    /// `gui/<uid>`: the agents of the logged-in user, also those in `/Library`.
    Gui,
    /// The system domain. It needs admin to read, so its jobs have no state.
    System,
}

/// Lists the job plists in `dir` with the state that `domain` lets us read.
/// A failed `launchctl` call keeps the scanned plists, with that state unknown.
pub(super) fn scan(
    host: &dyn Host,
    dir: &Path,
    source: Source,
    domain: Domain,
) -> Result<Vec<Item>, ListError> {
    let mut items = scan_plists(dir, source);
    // Only the user's own agents have an autostart switch, so only they need its state.
    let has_autostart = source == Source::LaunchAgent;
    // An empty user folder still asks launchctl, so that a broken launchctl gives a warning.
    if domain == Domain::System || (items.is_empty() && !has_autostart) {
        return Ok(items);
    }
    let mut error = None;
    match launchctl_list(host) {
        Ok(loaded) => {
            for item in &mut items {
                let state = loaded.get(&item.name);
                item.active = Some(state.is_some());
                item.pid = state.and_then(|s| s.0);
                item.last_exit = state.map(|s| s.1);
            }
        }
        Err(message) => error = Some(message),
    }
    if has_autostart {
        match disabled_labels(host, &gui_domain(host)) {
            Ok(disabled) => {
                for item in &mut items {
                    item.autostart = Some(!disabled.contains(&item.name));
                }
            }
            // The first error is the one that shows.
            Err(message) => error = error.or(Some(message)),
        }
    }
    match error {
        None => Ok(items),
        Some(message) => Err(ListError { items, message }),
    }
}

/// Changes one switch of a user agent: `Active` boots it in or out of the gui
/// domain, `Autostart` enables or disables it.
pub(super) fn set(
    host: &dyn Host,
    agents_dir: &Path,
    item: &Item,
    switch: Switch,
    on: bool,
) -> Result<(), ApplyError> {
    let domain = gui_domain(host);
    let target = format!("{domain}/{}", item.name);
    let (verb, out) = match (switch, on) {
        (Switch::Active, false) => (
            "bootout",
            host.run("launchctl", &["bootout", &target], None),
        ),
        (Switch::Active, true) => {
            let path = find_plist(agents_dir, &item.name).ok_or_else(|| {
                ApplyError::Failed(format!(
                    "no plist for {} in {}",
                    item.name,
                    agents_dir.display()
                ))
            })?;
            let args = ["bootstrap", &domain, &path.to_string_lossy()];
            ("bootstrap", host.run("launchctl", &args, None))
        }
        (Switch::Autostart, on) => {
            let verb = if on { "enable" } else { "disable" };
            (verb, host.run("launchctl", &[verb, &target], None))
        }
    };
    if out.status == 0 {
        return Ok(());
    }
    Err(ApplyError::Failed(error_text(
        &format!("launchctl {verb}"),
        &out,
    )))
}

fn gui_domain(host: &dyn Host) -> String {
    format!("gui/{}", host.uid())
}

/// Parses `launchctl print-disabled <domain>`: lines like `"label" => disabled`.
fn disabled_labels(host: &dyn Host, domain: &str) -> Result<HashSet<String>, String> {
    let out = host.run("launchctl", &["print-disabled", domain], None);
    if out.status != 0 {
        return Err(format!(
            "launchctl print-disabled {domain} failed: {}",
            out.stderr.trim()
        ));
    }
    Ok(out
        .stdout
        .lines()
        .filter_map(|line| line.trim().strip_suffix("=> disabled"))
        .map(|label| label.trim().trim_matches('"').to_string())
        .collect())
}

/// Parses `launchctl list`: a header line, then `PID<TAB>Status<TAB>Label`.
/// The PID is `-` when the job does not run. Gives label -> (pid, last exit).
fn launchctl_list(host: &dyn Host) -> Result<HashMap<String, (Option<u32>, i32)>, String> {
    let out = host.run("launchctl", &["list"], None);
    if out.status != 0 {
        return Err(format!("launchctl list failed: {}", out.stderr.trim()));
    }
    let mut map = HashMap::new();
    for line in out.stdout.lines().skip(1) {
        let mut cols = line.split('\t');
        if let (Some(pid), Some(status), Some(label)) = (cols.next(), cols.next(), cols.next()) {
            map.insert(
                label.to_string(),
                (pid.parse().ok(), status.parse().unwrap_or(0)),
            );
        }
    }
    Ok(map)
}

/// Reads every job plist in `dir`. It skips folders, `.bak-*` copies and
/// files that do not end in `.plist`. A plist that does not parse still
/// gives an item, named after its file.
fn scan_plists(dir: &Path, source: Source) -> Vec<Item> {
    let mut items = Vec::new();
    for (path, file) in job_plists(dir) {
        let dict = Value::from_file(&path)
            .ok()
            .and_then(Value::into_dictionary)
            .unwrap_or_default();
        let label = label_of(&dict, &file);
        items.push(Item {
            id: format!("{}:{label}", source.as_str()),
            source,
            name: label,
            detail: program(&dict),
            active: None,
            autostart: None,
            schedule: schedule(&dict),
            last_exit: None,
            pid: None,
            read_only: None,
            switches: vec![Switch::Active, Switch::Autostart],
        });
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

/// The label of a job: its `Label` key, or else its file name without `.plist`.
fn label_of(dict: &Dictionary, file: &str) -> String {
    dict.get("Label")
        .and_then(Value::as_string)
        .map(str::to_string)
        .unwrap_or_else(|| file.trim_end_matches(".plist").to_string())
}

/// The job plist files in `dir` as `(path, file name)`: files that end in
/// `.plist` and are not `.bak-*` copies.
fn job_plists(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    entries
        .flatten()
        .map(|e| (e.path(), e.file_name().to_string_lossy().into_owned()))
        .filter(|(path, file)| {
            path.is_file() && file.ends_with(".plist") && !file.contains(".bak-")
        })
        .collect()
}

/// The plist file of the job with this label. Its name can differ from the label.
fn find_plist(dir: &Path, label: &str) -> Option<PathBuf> {
    job_plists(dir).into_iter().find_map(|(path, file)| {
        let dict = Value::from_file(&path)
            .ok()
            .and_then(Value::into_dictionary)
            .unwrap_or_default();
        (label_of(&dict, &file) == label).then_some(path)
    })
}

fn program(dict: &Dictionary) -> String {
    if let Some(args) = dict.get("ProgramArguments").and_then(Value::as_array) {
        return args
            .iter()
            .filter_map(Value::as_string)
            .collect::<Vec<_>>()
            .join(" ");
    }
    dict.get("Program")
        .and_then(Value::as_string)
        .unwrap_or_default()
        .to_string()
}

/// Human text for when launchd starts the job, e.g. `daily 02:30; keep alive`.
fn schedule(dict: &Dictionary) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(secs) = dict
        .get("StartInterval")
        .and_then(Value::as_unsigned_integer)
    {
        parts.push(match secs {
            s if s % 3600 == 0 => format!("every {}h", s / 3600),
            s if s % 60 == 0 => format!("every {}m", s / 60),
            s => format!("every {s}s"),
        });
    }
    let calendar: Vec<&Dictionary> = match dict.get("StartCalendarInterval") {
        Some(Value::Dictionary(d)) => vec![d],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_dictionary).collect(),
        _ => vec![],
    };
    if !calendar.is_empty() {
        // Show at most 3 times; a long list does not fit in the popover.
        let mut text = calendar
            .iter()
            .take(3)
            .map(|d| calendar_text(d))
            .collect::<Vec<_>>()
            .join(", ");
        if calendar.len() > 3 {
            text += &format!(" and {} more", calendar.len() - 3);
        }
        parts.push(text);
    }
    if dict.get("RunAtLoad").and_then(Value::as_boolean) == Some(true) {
        parts.push("at load".to_string());
    }
    match dict.get("KeepAlive") {
        Some(Value::Boolean(true)) | Some(Value::Dictionary(_)) => {
            parts.push("keep alive".to_string())
        }
        _ => {}
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// One StartCalendarInterval entry, e.g. `Mon 09:05`, `daily 02:30`, `hourly :15`.
fn calendar_text(d: &Dictionary) -> String {
    let get = |k: &str| d.get(k).and_then(Value::as_unsigned_integer);
    let mut words = Vec::new();
    if let Some(m) = get("Month") {
        words.push(format!("month {m}"));
    }
    if let Some(day) = get("Day") {
        words.push(format!("day {day}"));
    }
    if let Some(w) = get("Weekday") {
        words.push(
            ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                .get(w as usize)
                .unwrap_or(&"?")
                .to_string(),
        );
    }
    let dated = !words.is_empty();
    words.push(match (get("Hour"), get("Minute")) {
        (Some(h), Some(m)) if dated => format!("{h:02}:{m:02}"),
        (Some(h), Some(m)) => format!("daily {h:02}:{m:02}"),
        (Some(h), None) => format!("{h:02}:*"),
        (None, Some(m)) => format!("hourly :{m:02}"),
        (None, None) => "every minute".to_string(),
    });
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CmdOutput;
    use std::cell::RefCell;

    /// Gives the same answer to each command and records the commands.
    struct StubHost {
        out: CmdOutput,
        calls: RefCell<Vec<String>>,
    }

    impl StubHost {
        fn new(status: i32, stdout: &str, stderr: &str) -> StubHost {
            StubHost {
                out: CmdOutput {
                    status,
                    stdout: stdout.into(),
                    stderr: stderr.into(),
                },
                calls: RefCell::new(vec![]),
            }
        }
    }

    impl Host for StubHost {
        fn run(&self, program: &str, args: &[&str], _: Option<&str>) -> CmdOutput {
            let call = format!("{program} {}", args.join(" "));
            self.calls.borrow_mut().push(call);
            self.out.clone()
        }
        fn home(&self) -> PathBuf {
            PathBuf::new()
        }
        fn uid(&self) -> u32 {
            501
        }
    }

    #[test]
    fn launchctl_list_skips_the_header_and_reads_a_dash_as_no_pid() {
        let text = "PID\tStatus\tLabel\n42\t0\tcom.a\n-\t-9\tcom.b\nnot a job line\n";
        let jobs = launchctl_list(&StubHost::new(0, text, "")).unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs["com.a"], (Some(42), 0));
        assert_eq!(jobs["com.b"], (None, -9));
    }

    #[test]
    fn disabled_labels_keeps_only_the_disabled_lines() {
        let text = "disabled services = {\n\t\"com.a\" => disabled\n\t\"com.b\" => enabled\n}\n";
        let labels = disabled_labels(&StubHost::new(0, text, ""), "gui/501").unwrap();
        assert_eq!(labels, HashSet::from(["com.a".to_string()]));
    }

    #[test]
    fn an_empty_user_folder_still_reports_a_broken_launchctl() {
        let dir = tempfile::tempdir().unwrap();
        let host = StubHost::new(1, "", "boom");
        let result = scan(&host, dir.path(), Source::LaunchAgent, Domain::Gui);
        let error = result.err().unwrap();
        assert_eq!(error.message, "launchctl list failed: boom");
        assert_eq!(
            *host.calls.borrow(),
            ["launchctl list", "launchctl print-disabled gui/501"]
        );
    }

    #[test]
    fn an_empty_library_agents_folder_does_not_run_launchctl() {
        let dir = tempfile::tempdir().unwrap();
        let host = StubHost::new(1, "", "boom");
        let result = scan(&host, dir.path(), Source::SystemAgent, Domain::Gui);
        assert!(result.is_ok_and(|items| items.is_empty()));
        assert!(host.calls.borrow().is_empty());
    }

    #[test]
    fn system_domain_jobs_list_without_state_and_without_launchctl() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("com.a.plist"), "not a plist").unwrap();
        let host = StubHost::new(1, "", "boom");
        let result = scan(&host, dir.path(), Source::SystemDaemon, Domain::System);
        let items = result.ok().unwrap();
        assert_eq!(items[0].name, "com.a");
        assert_eq!((items[0].active, items[0].autostart), (None, None));
        assert!(host.calls.borrow().is_empty());
    }
}
