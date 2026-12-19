use assert_cmd::Command;
use predicates::str::contains;
use serde_json::{json, Value};

fn macbgapps(fixture: &str) -> Command {
    let dir = format!(
        "{}/../core/tests/fixtures/{fixture}",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut cmd = Command::cargo_bin("macbgapps").unwrap();
    cmd.env("MACBGAPPS_FIXTURE_DIR", dir);
    cmd
}

fn json_of(cmd: &mut Command) -> Value {
    let out = cmd.assert().success().get_output().stdout.clone();
    serde_json::from_slice(&out).unwrap()
}

#[test]
fn list_json_prints_items_and_warnings() {
    let v = json_of(macbgapps("basic").args(["list", "--json"]));
    assert_eq!(v["warnings"], json!([]));
    assert_eq!(v["items"].as_array().unwrap().len(), 6);
    assert_eq!(
        v["items"][1],
        json!({
            "id": "launch-agent:com.example.keeper",
            "source": "launch-agent",
            "name": "com.example.keeper",
            "detail": "/bin/bash /opt/keeper.sh",
            "active": true,
            "autostart": true,
            "schedule": "at load; keep alive",
            "last_exit": 0,
            "pid": 1038,
            "read_only": null,
            "switches": ["active", "autostart"]
        })
    );
}

#[test]
fn list_json_reports_a_failing_source_as_a_warning() {
    let v = json_of(macbgapps("launchctl-fails").args(["list", "--json"]));
    assert_eq!(
        v,
        json!({"items": [], "warnings": [{"source": "launch-agents", "message": "launchctl list failed: Input/output error"}]})
    );
}

#[test]
fn list_source_filters_items() {
    let v = json_of(macbgapps("basic").args(["list", "--json", "--source", "cron"]));
    assert_eq!(v, json!({"items": [], "warnings": []}));
    let v = json_of(macbgapps("basic").args(["list", "--json", "--source", "launch-agent"]));
    assert_eq!(v["items"].as_array().unwrap().len(), 6);
}

#[test]
fn list_with_an_unknown_source_is_a_usage_error() {
    macbgapps("basic")
        .args(["list", "--source", "nope"])
        .assert()
        .code(2);
}

#[test]
fn list_prints_a_table() {
    macbgapps("basic")
        .arg("list")
        .assert()
        .success()
        .stdout(contains("launch-agent:com.example.keeper"))
        .stdout(contains("1038"))
        .stdout(contains("daily 02:30"));
}

#[test]
fn help_has_examples_and_exit_codes() {
    macbgapps("basic")
        .arg("--help")
        .assert()
        .success()
        .stdout(contains("macbgapps list --json"))
        .stdout(contains("3  declined"));
}
