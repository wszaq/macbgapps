//! Login Items, through `osascript` and System Events. Only Autostart changes.
//! Autostart off deletes the login item after it saves `{name, path, hidden}` as an undo
//! entry, so Autostart on can make it again. Active (the app runs) is read-only.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{error_text, BgSource, ListError};
use crate::{undo, ApplyError, Host, Item, Source, Switch};

pub(crate) struct LoginItems;

/// One call, one line per item: `name<TAB>path<TAB>hidden`. A comma in a name is safe.
const LIST_SCRIPT: [&str; 7] = [
    "tell application \"System Events\"",
    "set out to \"\"",
    "repeat with i in login items",
    "set out to out & name of i & tab & path of i & tab & hidden of i & linefeed",
    "end repeat",
    "return out",
    "end tell",
];

impl BgSource for LoginItems {
    fn name(&self) -> &'static str {
        "login-items"
    }

    fn kinds(&self) -> &'static [Source] {
        &[Source::LoginItem]
    }

    fn list(&self, host: &dyn Host) -> Result<Vec<Item>, ListError> {
        let mut entries: Vec<(String, String, bool)> = live(host)?
            .into_iter()
            .map(|e| (e.name, e.path, true))
            .collect();
        // Without its undo entries the list is not complete, so that gives a warning.
        let (saved, error) = match undo::saved::<Entry>(host) {
            Ok(saved) => (saved, None),
            Err(message) => (vec![], Some(message)),
        };
        for e in saved {
            if !entries.iter().any(|(name, _, _)| *name == e.name) {
                entries.push((e.name, e.path, false));
            }
        }
        let running = running_apps(host);
        let items = entries
            .into_iter()
            .map(|(name, path, autostart)| {
                let pid = running.get(path.trim_end_matches('/')).copied();
                Item {
                    id: format!("login-item:{name}"),
                    source: Source::LoginItem,
                    name,
                    detail: path,
                    active: Some(pid.is_some()),
                    autostart: Some(autostart),
                    schedule: None,
                    last_exit: None,
                    pid,
                    read_only: None,
                    switches: vec![Switch::Autostart],
                }
            })
            .collect();
        match error {
            None => Ok(items),
            Some(message) => Err(ListError { items, message }),
        }
    }

    fn apply(
        &self,
        host: &dyn Host,
        item: &Item,
        _switch: Switch,
        on: bool,
    ) -> Result<(), ApplyError> {
        if item.autostart == Some(on) {
            return Ok(());
        }
        if on {
            return undo::restoring(host, &item.name, |entry: Option<&Entry>| {
                let entry = entry.ok_or_else(|| {
                    ApplyError::Failed(format!("no saved path for {}", item.name))
                })?;
                tell_system_events(
                    host,
                    &format!(
                        "make login item at end with properties {{path:\"{}\", hidden:{}}}",
                        escape(&entry.path),
                        entry.hidden
                    ),
                )
            });
        }
        // `Item` has no hidden flag, so read it again from System Events.
        let entry = live(host)
            .map_err(ApplyError::Failed)?
            .into_iter()
            .find(|e| e.name == item.name)
            .ok_or_else(|| ApplyError::Failed(format!("{} is not a login item", item.name)))?;
        undo::saving(host, &entry, || {
            tell_system_events(
                host,
                &format!("delete login item \"{}\"", escape(&item.name)),
            )
        })
    }
}

fn tell_system_events(host: &dyn Host, command: &str) -> Result<(), ApplyError> {
    let script = format!("tell application \"System Events\" to {command}");
    let out = host.run("osascript", &["-e", &script], None);
    if out.status != 0 {
        return Err(ApplyError::Failed(error_text("osascript", &out)));
    }
    Ok(())
}

/// Makes text safe inside an AppleScript string.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// A login item as System Events gives it, or as its undo entry keeps it.
#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    path: String,
    /// Old entries have no `hidden`: they read as false.
    #[serde(default)]
    hidden: bool,
}

impl undo::Entry for Entry {
    const LIST: &'static str = "login_items";
    fn name(&self) -> &str {
        &self.name
    }
}

/// The login items in System Events now.
fn live(host: &dyn Host) -> Result<Vec<Entry>, String> {
    let args: Vec<&str> = LIST_SCRIPT.iter().flat_map(|l| ["-e", *l]).collect();
    let out = host.run("osascript", &args, None);
    if out.status != 0 {
        return Err(format!("osascript failed: {}", out.stderr.trim()));
    }
    Ok(out
        .stdout
        .lines()
        .filter_map(|l| {
            let mut cols = l.split('\t');
            Some(Entry {
                name: cols.next()?.to_string(),
                path: cols.next()?.to_string(),
                hidden: cols.next() == Some("true"),
            })
        })
        .collect())
}

/// One `ps` call. Gives app path -> pid of the process in `<app>/Contents/MacOS/`.
fn running_apps(host: &dyn Host) -> HashMap<String, u32> {
    let out = host.run("ps", &["-axo", "pid=,comm="], None);
    let mut apps = HashMap::new();
    for line in out.stdout.lines() {
        let Some((pid, comm)) = line.trim_start().split_once(' ') else {
            continue;
        };
        if let (Ok(pid), Some((app, _))) = (pid.parse(), comm.trim().split_once("/Contents/MacOS/"))
        {
            apps.entry(app.to_string()).or_insert(pid);
        }
    }
    apps
}
