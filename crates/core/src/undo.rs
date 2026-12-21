//! Undo entries: what a source needs to put back a setting that it switched off.
//! They are in `state.json` in the app data folder, one list per kind of entry.
//!
//! `saving` and `restoring` own the order of the steps: an entry is saved before the change
//! that needs it, and forgotten only after the change that puts it back.
//! A `state.json` that cannot be read or parsed is never overwritten, and it stops the
//! change, because it may hold entries that we would lose.

use std::path::PathBuf;

use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

use crate::{appdata, ApplyError, Host};

/// One kind of undo entry.
pub(crate) trait Entry: Serialize + DeserializeOwned {
    /// The key of its list in `state.json`.
    const LIST: &'static str;
    /// The name of the item. Its JSON field must be `name`. A list has one entry per name.
    fn name(&self) -> &str;
}

/// All saved entries of one kind.
pub(crate) fn saved<E: Entry>(host: &dyn Host) -> Result<Vec<E>, String> {
    Ok(entries(&read(host)?))
}

/// Saves `entry`, then runs `change`. If the save fails, `change` does not run.
/// If `change` fails, what was saved before under this name comes back.
pub(crate) fn saving<E: Entry>(
    host: &dyn Host,
    entry: &E,
    change: impl FnOnce() -> Result<(), ApplyError>,
) -> Result<(), ApplyError> {
    let before: Option<E> = find(host, entry.name())?;
    store(host, entry.name(), Some(entry)).map_err(ApplyError::Failed)?;
    change().inspect_err(|_| {
        // The error of the change is the one to report.
        let _ = store(host, entry.name(), before.as_ref());
    })
}

/// Runs `change` with the saved entry of this name, and forgets the entry if it succeeds.
pub(crate) fn restoring<E: Entry>(
    host: &dyn Host,
    name: &str,
    change: impl FnOnce(Option<&E>) -> Result<(), ApplyError>,
) -> Result<(), ApplyError> {
    let entry: Option<E> = find(host, name)?;
    change(entry.as_ref())?;
    if entry.is_some() {
        // An entry that stays is harmless: the next `saving` replaces it.
        let _ = store::<E>(host, name, None);
    }
    Ok(())
}

fn find<E: Entry>(host: &dyn Host, name: &str) -> Result<Option<E>, ApplyError> {
    let all = saved::<E>(host).map_err(ApplyError::Failed)?;
    Ok(all.into_iter().find(|e| e.name() == name))
}

fn entries<E: Entry>(all: &Value) -> Vec<E> {
    all[E::LIST]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| E::deserialize(e).ok())
        .collect()
}

fn path(host: &dyn Host) -> PathBuf {
    appdata::dir(host).join("state.json")
}

/// The content of `state.json`: an empty object if the file does not exist.
fn read(host: &dyn Host) -> Result<Value, String> {
    let path = path(host);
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

/// Replaces the entry of this name (`Some`), or forgets it (`None`). All other content stays.
fn store<E: Entry>(host: &dyn Host, name: &str, entry: Option<&E>) -> Result<(), String> {
    let mut all = read(host)?;
    let mut list: Vec<Value> = all[E::LIST].as_array().cloned().unwrap_or_default();
    list.retain(|e| e["name"] != name);
    if let Some(entry) = entry {
        list.push(json!(entry));
    }
    all[E::LIST] = Value::Array(list);
    write(host, &all).map_err(|e| format!("saving state.json failed: {e}"))
}

/// Writes to a temp file first, so a crash keeps the old file.
fn write(host: &dyn Host, all: &Value) -> std::io::Result<()> {
    std::fs::create_dir_all(appdata::dir(host))?;
    let path = path(host);
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, format!("{all:#}"))?;
    std::fs::rename(&temp, &path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}
