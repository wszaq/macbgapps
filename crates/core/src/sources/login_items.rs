//! Login Items, through `osascript` and System Events. Only Autostart changes.
//! Autostart off deletes the login item after it saves `{name, path}` in
//! `state.json`, so Autostart on can make it again. Active (the app runs) is read-only.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::BgSource;
use crate::{appdata, ApplyError, Host, Item, Source, Switch};

pub(crate) struct LoginItems;

/// One call, one line per item: `name<TAB>path`. A comma in a name is safe.
const LIST_SCRIPT: [&str; 7] = [
    "tell application \"System Events\"",
    "set out to \"\"",
    "repeat with i in login items",
    "set out to out & name of i & tab & path of i & linefeed",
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

    fn list(&self, host: &dyn Host) -> Result<Vec<Item>, String> {
        let args: Vec<&str> = LIST_SCRIPT.iter().flat_map(|l| ["-e", *l]).collect();
        let out = host.run("osascript", &args, None);
        if out.status != 0 {
            return Err(format!("osascript failed: {}", out.stderr.trim()));
        }
        let mut entries: Vec<(String, String, bool)> = out
            .stdout
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(n, p)| (n.to_string(), p.to_string(), true))
            .collect();
        for (name, path) in saved(host) {
            if !entries.iter().any(|e| e.0 == name) {
                entries.push((name, path, false));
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
        let before = saved(host)
            .into_iter()
            .find(|(n, _)| *n == item.name)
            .map(|(_, p)| p);
        let script = if on {
            let path = before
                .as_deref()
                .ok_or_else(|| ApplyError::Failed(format!("no saved path for {}", item.name)))?;
            format!(
                "{system_events} make login item at end with properties {{path:\"{}\", hidden:false}}",
                escape(path)
            )
        } else {
            save(host, &item.name, Some(&item.detail))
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
                let _ = save(host, &item.name, before.as_deref());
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

fn state(host: &dyn Host) -> Value {
    std::fs::read_to_string(state_path(host))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({}))
}

/// The login items that we removed: `(name, path)`.
fn saved(host: &dyn Host) -> Vec<(String, String)> {
    state(host)["login_items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some((
                e["name"].as_str()?.to_string(),
                e["path"].as_str()?.to_string(),
            ))
        })
        .collect()
}

/// Saves the path of a removed item (`Some`), or forgets the item (`None`).
/// Other keys in `state.json` stay as they are.
fn save(host: &dyn Host, name: &str, path: Option<&str>) -> std::io::Result<()> {
    let mut all = state(host);
    let mut list: Vec<Value> = all["login_items"].as_array().cloned().unwrap_or_default();
    list.retain(|e| e["name"] != name);
    if let Some(path) = path {
        list.push(json!({"name": name, "path": path}));
    }
    all["login_items"] = Value::Array(list);
    std::fs::create_dir_all(appdata::dir(host))?;
    std::fs::write(
        state_path(host),
        serde_json::to_string_pretty(&all).unwrap(),
    )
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

#[cfg(test)]
mod tests {
    #[test]
    fn escape_protects_quotes_and_backslashes() {
        assert_eq!(super::escape(r#"My "App" \ x"#), r#"My \"App\" \\ x"#);
    }
}
