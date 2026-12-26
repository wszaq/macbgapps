//! The user crontab: `crontab -l`. An entry has an Active switch only.
//! Switching off puts `#macbgapps-off# ` in front of the line.

use std::collections::HashMap;
use std::io::Write;

use super::{error_text, BgSource, ListError};
use crate::{appdata, ApplyError, Host, Item, Source, Switch};

const OFF: &str = "#macbgapps-off# ";

pub(crate) struct Cron;

impl BgSource for Cron {
    fn name(&self) -> &'static str {
        "cron"
    }

    fn kinds(&self) -> &'static [Source] {
        &[Source::Cron]
    }

    fn list(&self, host: &dyn Host) -> Result<Vec<Item>, ListError> {
        Ok(entries(&read(host)?).into_iter().map(|(_, i)| i).collect())
    }

    fn apply(
        &self,
        host: &dyn Host,
        item: &Item,
        _switch: Switch,
        on: bool,
    ) -> Result<(), ApplyError> {
        let old = read(host).map_err(ApplyError::Failed)?;
        // `Host` puts this character in place of bytes that are not UTF-8. Writing it back would
        // destroy the original text, and the backup would not have it either.
        if old.contains(char::REPLACEMENT_CHARACTER) {
            return Err(ApplyError::Failed(
                "the crontab has text that is not UTF-8: change it with `crontab -e`".into(),
            ));
        }
        let Some((index, entry)) = entries(&old).into_iter().find(|(_, i)| i.id == item.id) else {
            return Ok(());
        };
        if entry.active == Some(on) {
            return Ok(());
        }
        let mut lines: Vec<String> = old.lines().map(str::to_string).collect();
        lines[index] = if on {
            entry.detail
        } else {
            format!("{OFF}{}", entry.detail)
        };
        backup(host, &old)
            .map_err(|e| ApplyError::Failed(format!("crontab backup failed: {e}")))?;
        let out = host.run("crontab", &["-"], Some(&(lines.join("\n") + "\n")));
        if out.status != 0 {
            return Err(ApplyError::Failed(error_text("crontab -", &out)));
        }
        Ok(())
    }
}

/// The crontab text. A user with no crontab has an empty one.
fn read(host: &dyn Host) -> Result<String, String> {
    let out = host.run("crontab", &["-l"], None);
    if out.status == 0 {
        Ok(out.stdout)
    } else if out.stderr.contains("no crontab for") {
        Ok(String::new())
    } else {
        Err(format!("crontab -l failed: {}", out.stderr.trim()))
    }
}

/// Copies the crontab text to `backups/crontab-<UTC timestamp>` in the app data folder.
fn backup(host: &dyn Host, text: &str) -> std::io::Result<()> {
    let dir = appdata::dir(host).join("backups");
    std::fs::create_dir_all(&dir)?;
    let stamp = appdata::timestamp().replace(['-', ':'], "");
    // Two changes in one second must not overwrite the first backup.
    for n in 0.. {
        let name = if n == 0 {
            format!("crontab-{stamp}")
        } else {
            format!("crontab-{stamp}-{n}")
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))
        {
            Ok(mut file) => return file.write_all(text.as_bytes()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// The line without our marker, and whether the marker was there.
fn split_marker(line: &str) -> (&str, bool) {
    match line.strip_prefix(OFF) {
        Some(text) => (text, true),
        None => (line, false),
    }
}

/// The entries of a crontab, each with its line index. A line that is the same
/// as an earlier entry line gets its copy number in the id, so each id is unique.
fn entries(crontab: &str) -> Vec<(usize, Item)> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut out = Vec::new();
    for (index, line) in crontab.lines().enumerate() {
        let Some(mut item) = parse(line) else {
            continue;
        };
        let text = split_marker(line).0;
        let copy = seen.entry(text).or_insert(0);
        if *copy > 0 {
            item.id = id_of(&format!("{text}\n{copy}"));
        }
        *copy += 1;
        out.push((index, item));
    }
    out
}

/// Stable id from the line text without the marker: FNV-1a, 40 bits in hex.
fn id_of(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("cron:{:010x}", hash & 0xff_ffff_ffff)
}

fn is_env_line(text: &str) -> bool {
    let Some((name, _)) = text.split_once('=') else {
        return false;
    };
    let name = name.trim_end();
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Splits an entry into its schedule and its command.
fn split_entry(text: &str) -> Option<(String, String)> {
    let text = text.trim();
    let count = if text.starts_with('@') { 1 } else { 5 };
    let mut rest = text;
    let mut fields = Vec::new();
    for _ in 0..count {
        let end = rest.find(char::is_whitespace)?;
        fields.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    (!rest.is_empty()).then(|| (fields.join(" "), rest.to_string()))
}

fn parse(line: &str) -> Option<Item> {
    let (text, off) = split_marker(line);
    if !off && (text.trim().is_empty() || text.trim_start().starts_with('#')) {
        return None;
    }
    if is_env_line(text.trim_start()) {
        return None;
    }
    let (schedule, command) = split_entry(text)?;
    Some(Item {
        id: id_of(text),
        source: Source::Cron,
        name: command,
        detail: text.to_string(),
        active: Some(!off),
        autostart: None,
        schedule: Some(schedule),
        last_exit: None,
        pid: None,
        read_only: None,
        switches: vec![Switch::Active],
    })
}
