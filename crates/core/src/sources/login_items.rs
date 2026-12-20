//! Login Items, through `osascript` and System Events. Only Autostart changes.
//! Autostart off deletes the login item after it saves `{name, path, hidden}` in
//! `state.json`, so Autostart on can make it again. Active (the app runs) is read-only.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{BgSource, ListError};
use crate::{appdata, ApplyError, Host, Item, Source, Switch};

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
        for e in saved(host) {
            if !entries.iter().any(|(name, _, _)| *name == e.name) {
                entries.push((e.name, e.path, false));
            }
        }
        let running = running_apps(host);
        Ok(entries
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
            .collect())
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
        let system_events = "tell application \"System Events\" to";
        let before = saved(host).into_iter().find(|e| e.name == item.name);
        let script = if on {
            let entry = before
                .as_ref()
                .ok_or_else(|| ApplyError::Failed(format!("no saved path for {}", item.name)))?;
            format!(
                "{system_events} make login item at end with properties {{path:\"{}\", hidden:{}}}",
                escape(&entry.path),
                entry.hidden
            )
        } else {
            // `Item` has no hidden flag, so read it again from System Events.
            let entry = live(host)
                .map_err(ApplyError::Failed)?
                .into_iter()
                .find(|e| e.name == item.name)
                .ok_or_else(|| ApplyError::Failed(format!("{} is not a login item", item.name)))?;
            save(host, &item.name, Some(&entry))
                .map_err(|e| ApplyError::Failed(format!("saving state.json failed: {e}")))?;
            format!(
                "{system_events} delete login item \"{}\"",
                escape(&item.name)
            )
        };
        let out = host.run("osascript", &["-e", &script], None);
        if out.status != 0 {
            if !on {
                // Put back what was saved before this call, or nothing.
                // The delete error is the one to report.
                let _ = save(host, &item.name, before.as_ref());
            }
            return Err(ApplyError::Failed(out.stderr.trim().to_string()));
        }
        if on {
            // The item is back. A saved entry that stays is harmless: the live item wins in `list`.
            let _ = save(host, &item.name, None);
        }
        Ok(())
    }
}

/// Makes text safe inside an AppleScript string.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

fn state_path(host: &dyn Host) -> PathBuf {
    appdata::dir(host).join("state.json")
}

/// The content of `state.json`: an empty object if the file does not exist.
/// A file that exists but cannot be read or parsed is an error: it may hold undo data.
fn state(host: &dyn Host) -> Result<Value, String> {
    let path = state_path(host);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({})),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(all) if all.is_object() => Ok(all),
        Ok(_) => Err(format!("{} is not a JSON object", path.display())),
        Err(e) => Err(format!("{} does not parse: {e}", path.display())),
    }
}

/// A login item as System Events gives it, or as `state.json` keeps it.
#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    path: String,
    /// Old entries have no `hidden`: they read as false.
    #[serde(default)]
    hidden: bool,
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

/// The login items that we removed.
fn saved(host: &dyn Host) -> Vec<Entry> {
    let Ok(all) = state(host) else {
        return vec![];
    };
    all["login_items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Entry::deserialize(e).ok())
        .collect()
}

/// Saves a removed item (`Some`), or forgets the item (`None`).
/// Other keys in `state.json` stay as they are. A `state.json` that does not parse stays
/// as it is, and the save fails. The write goes to a temp file first, so a crash keeps the old file.
fn save(host: &dyn Host, name: &str, entry: Option<&Entry>) -> std::io::Result<()> {
    let mut all =
        state(host).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let mut list: Vec<Value> = all["login_items"].as_array().cloned().unwrap_or_default();
    list.retain(|e| e["name"] != name);
    if let Some(entry) = entry {
        list.push(json!(entry));
    }
    all["login_items"] = Value::Array(list);
    std::fs::create_dir_all(appdata::dir(host))?;
    let path = state_path(host);
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, serde_json::to_string_pretty(&all).unwrap())?;
    std::fs::rename(&temp, &path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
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
