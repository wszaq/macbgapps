use assert_cmd::Command;
use predicates::prelude::*;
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
fn the_fixture_hook_prints_a_notice_on_stderr() {
    macbgapps("basic")
        .args(["list", "--json"])
        .assert()
        .success()
        .stderr(contains("MACBGAPPS_FIXTURE_DIR is set"));
}

#[test]
fn list_json_reports_a_failing_source_as_a_warning() {
    let v = json_of(macbgapps("launchctl-fails").args(["list", "--json"]));
    assert_eq!(
        v["warnings"],
        json!([{"source": "launch-agents", "message": "launchctl list failed: Input/output error"}])
    );
    // The scanned plist still lists, with its state unknown.
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    assert_eq!(v["items"][0]["active"], Value::Null);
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

const KEEPER: &str = "launch-agent:com.example.keeper";
const BOOTOUT: &str = "launchctl bootout gui/501/com.example.keeper";

/// Runs the CLI on a fixture and gives the commands that the fixture Host ran.
fn run_set(fixture: &str, args: &[&str], stdin: &str) -> (assert_cmd::assert::Assert, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let calls = dir.path().join("calls.jsonl");
    let assert = macbgapps(fixture)
        .env("MACBGAPPS_FIXTURE_CALLS", &calls)
        .arg("set")
        .args(args)
        .write_stdin(stdin)
        .assert();
    let ran = std::fs::read_to_string(&calls)
        .unwrap_or_default()
        .lines()
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap()["command"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    (assert, ran)
}

#[test]
fn set_with_yes_runs_the_command_without_a_prompt() {
    let (assert, ran) = run_set("control", &[KEEPER, "active", "off", "--yes"], "");
    assert.success().stdout(contains(
        "launch-agent:com.example.keeper active is now off",
    ));
    assert!(ran.contains(&BOOTOUT.to_string()), "{ran:?}");
}

#[test]
fn set_without_yes_shows_the_action_and_runs_it_on_y() {
    let (assert, ran) = run_set("control", &[KEEPER, "active", "off"], "y\n");
    assert
        .success()
        .stdout(contains("launch-agent:com.example.keeper"))
        .stdout(contains("active"))
        .stdout(contains("off"))
        .stdout(contains("[y/N]"));
    assert!(ran.contains(&BOOTOUT.to_string()), "{ran:?}");
}

#[test]
fn set_without_yes_accepts_yes_in_any_case() {
    let (assert, ran) = run_set("control", &[KEEPER, "active", "off"], "YES\n");
    assert.success();
    assert!(ran.contains(&BOOTOUT.to_string()), "{ran:?}");
}

#[test]
fn set_declined_at_the_prompt_exits_3_and_runs_nothing() {
    for answer in ["n\n", "\n", "maybe\n", ""] {
        let (assert, ran) = run_set("control", &[KEEPER, "active", "off"], answer);
        assert.code(3);
        assert!(!ran.contains(&BOOTOUT.to_string()), "{answer:?}: {ran:?}");
    }
}

#[test]
fn set_with_an_unknown_id_exits_2_without_a_prompt() {
    let (assert, ran) = run_set(
        "control",
        &["launch-agent:com.nope", "active", "off"],
        "y\n",
    );
    assert
        .code(2)
        .stderr(contains("unknown item id: launch-agent:com.nope"))
        .stdout(predicates::str::contains("[y/N]").not());
    assert!(!ran.iter().any(|c| c.contains("bootout")), "{ran:?}");
}

#[test]
fn set_with_a_bad_switch_or_state_is_a_usage_error() {
    run_set("control", &[KEEPER, "sleep", "off", "--yes"], "")
        .0
        .code(2);
    run_set("control", &[KEEPER, "active", "maybe", "--yes"], "")
        .0
        .code(2);
}

#[test]
fn set_that_fails_exits_1_and_prints_the_command_error() {
    let (assert, _) = run_set("control-fails", &[KEEPER, "active", "off", "--yes"], "");
    assert
        .code(1)
        .stderr(contains("Boot-out failed: 5: Input/output error"));
}

#[test]
fn help_documents_the_set_command() {
    macbgapps("basic")
        .arg("--help")
        .assert()
        .success()
        .stdout(contains("macbgapps set"));
}

#[test]
fn list_json_source_container_prints_the_containers_only() {
    let v = json_of(macbgapps("docker").args(["list", "--json", "--source", "container"]));
    assert_eq!(v["warnings"], json!([]));
    let ids: Vec<&str> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["container:web", "container:worker", "container:cache"]
    );
    assert_eq!(
        v["items"][1],
        json!({
            "id": "container:worker",
            "source": "container",
            "name": "worker",
            "detail": "example/worker:3, Exited (1) 3 days ago",
            "active": false,
            "autostart": false,
            "schedule": null,
            "last_exit": 1,
            "pid": null,
            "read_only": null,
            "switches": ["active", "autostart"]
        })
    );
}

#[test]
fn list_source_cron_shows_the_fixture_crontab() {
    let v = json_of(macbgapps("cron").args(["list", "--json", "--source", "cron"]));
    assert_eq!(v["warnings"], json!([]));
    assert_eq!(v["items"].as_array().unwrap().len(), 4);
    assert_eq!(
        v["items"][0],
        json!({
            "id": "cron:b5627077af",
            "source": "cron",
            "name": "/opt/sync.sh --quiet",
            "detail": "*/15 * * * * /opt/sync.sh --quiet",
            "active": true,
            "autostart": null,
            "schedule": "*/15 * * * *",
            "last_exit": null,
            "pid": null,
            "read_only": null,
            "switches": ["active"]
        })
    );
}

#[test]
fn list_with_the_docker_daemon_down_shows_colima_off_and_no_warning() {
    let v = json_of(macbgapps("docker-down").args(["list", "--json", "--source", "colima"]));
    assert_eq!(v["warnings"], json!([]));
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    assert_eq!(v["items"][0]["id"], "colima:default");
    assert_eq!(v["items"][0]["active"], false);
    let v = json_of(macbgapps("docker-down").args(["list", "--json", "--source", "container"]));
    assert_eq!(
        (v["items"].clone(), v["warnings"].clone()),
        (json!([]), json!([]))
    );
}

#[test]
fn set_stops_a_container() {
    let (assert, ran) = run_set(
        "docker-control",
        &["container:web", "active", "off", "--yes"],
        "",
    );
    assert
        .success()
        .stdout(contains("container:web active is now off"));
    assert!(ran.contains(&"docker stop web".to_string()), "{ran:?}");
}

#[test]
fn set_does_not_say_on_when_the_container_stopped_again() {
    let args = ["container:job", "active", "on", "--yes"];
    let (assert, ran) = run_set("docker-start-exits", &args, "");
    assert
        .success()
        .stdout(contains("is now on").not())
        .stderr(contains("container:job active still shows off"));
    assert!(ran.contains(&"docker start job".to_string()), "{ran:?}");
}

#[test]
fn set_cron_off_with_yes_writes_the_crontab_through_stdin() {
    // The CLI looks the item up for the prompt too, so `cron-cli` answers
    // `crontab -l` four times: lookup, lookup, read, list.
    let dir = tempfile::tempdir().unwrap();
    let calls = dir.path().join("calls.jsonl");
    macbgapps("cron-cli")
        .env("MACBGAPPS_FIXTURE_CALLS", &calls)
        .args(["set", "cron:b5627077af", "active", "off", "--yes"])
        .assert()
        .success()
        .stdout(contains("cron:b5627077af active is now off"));
    let write = std::fs::read_to_string(&calls)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .find(|c| c["command"] == "crontab -")
        .expect("crontab - was not run");
    assert!(write["stdin"]
        .as_str()
        .unwrap()
        .contains("#macbgapps-off# */15 * * * * /opt/sync.sh --quiet\n"));
}

#[test]
fn set_cron_autostart_is_refused_because_cron_has_no_such_switch() {
    macbgapps("cron")
        .args(["set", "cron:b5627077af", "autostart", "off", "--yes"])
        .assert()
        .code(2)
        .stderr(contains("no Autostart switch"));
}

#[test]
fn list_json_source_login_item_prints_login_items_from_osascript() {
    let v = json_of(macbgapps("login-items").args(["list", "--json", "--source", "login-item"]));
    assert_eq!(v["warnings"], json!([]));
    assert_eq!(v["items"].as_array().unwrap().len(), 4);
    assert_eq!(
        v["items"][0],
        json!({
            "id": "login-item:Recorder",
            "source": "login-item",
            "name": "Recorder",
            "detail": "/Applications/Recorder.app",
            "active": true,
            "autostart": true,
            "schedule": null,
            "last_exit": null,
            "pid": 991,
            "read_only": null,
            "switches": ["autostart"]
        })
    );
}

#[test]
fn list_json_source_system_daemon_shows_the_read_only_reason() {
    let v = json_of(macbgapps("library").args(["list", "--json", "--source", "system-daemon"]));
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    assert_eq!(v["items"][0]["read_only"], "needs admin");
    assert_eq!(v["items"][0]["switches"], json!([]));
}

#[test]
fn set_on_a_read_only_item_exits_2_without_a_prompt_or_change_command() {
    let (assert, ran) = run_set(
        "library",
        &["system-daemon:com.vendor.helper", "active", "off"],
        "y\n",
    );
    assert
        .code(2)
        .stderr(contains("is read-only: needs admin"))
        .stdout(predicates::str::contains("[y/N]").not());
    assert_eq!(ran, ["launchctl list"], "only the lookup runs");
}
