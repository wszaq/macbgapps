//! The app data folder and the action log in it. Tickets that need more files
//! there (`backups/`, `state.json`) join their names to `dir()`.

use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Host, Switch};

/// `~/Library/Application Support/macbgapps/`. It may not exist yet.
pub(crate) fn dir(host: &dyn Host) -> PathBuf {
    host.home().join("Library/Application Support/macbgapps")
}

/// Appends one JSON line to `actions.log`. It never fails the action: if the
/// log cannot be written, the line is lost and the action result stays.
pub(crate) fn log_action(
    host: &dyn Host,
    id: &str,
    switch: Switch,
    old: Option<bool>,
    new: bool,
    error: Option<&str>,
) {
    let line = serde_json::json!({
        "time": utc(now_secs()),
        "id": id,
        "switch": switch,
        "old": old,
        "new": new,
        "ok": error.is_none(),
        "error": error,
    });
    append_line(host, line);
}

fn append_line(host: &dyn Host, line: serde_json::Value) {
    let dir = dir(host);
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("actions.log"))
    {
        let _ = writeln!(file, "{line}");
    }
}

/// Appends one free-text line (`{"time","id","note"}`) to `actions.log`, for
/// facts that the normal action line cannot hold, like an old restart policy.
pub(crate) fn log_note(host: &dyn Host, id: &str, note: &str) {
    append_line(
        host,
        serde_json::json!({"time": utc(now_secs()), "id": id, "note": note}),
    );
}

/// The current time as `YYYY-MM-DDTHH:MM:SSZ`.
pub(crate) fn timestamp() -> String {
    utc(now_secs())
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Unix seconds as `YYYY-MM-DDTHH:MM:SSZ` (civil-from-days algorithm).
fn utc(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn utc_formats_known_instants() {
        // Values from `date -u -r <secs>`.
        assert_eq!(super::utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::utc(1_709_210_096), "2024-02-29T12:34:56Z");
    }
}
