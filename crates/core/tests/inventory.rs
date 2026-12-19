use std::path::PathBuf;

use macbgapps_core::{ApplyError, FixtureHost, Inventory, Item, Source, Switch, Warning};

fn fixture(name: &str) -> FixtureHost {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    FixtureHost::new(&dir).unwrap()
}

fn item<'a>(items: &'a [Item], id: &str) -> &'a Item {
    items
        .iter()
        .find(|i| i.id == id)
        .unwrap_or_else(|| panic!("no item {id}"))
}

#[test]
fn lists_a_user_launch_agent_from_its_plist() {
    let host = fixture("basic");
    let listing = Inventory::new(&host).list(None);
    let keeper = item(&listing.items, "launch-agent:com.example.keeper");
    assert_eq!(keeper.source, Source::LaunchAgent);
    assert_eq!(keeper.name, "com.example.keeper");
    assert_eq!(keeper.detail, "/bin/bash /opt/keeper.sh");
    assert_eq!(keeper.switches, vec![Switch::Active, Switch::Autostart]);
    assert_eq!(keeper.read_only, None);
}

#[test]
fn shows_loaded_state_pid_and_last_exit_from_launchctl_list() {
    let host = fixture("basic");
    let items = Inventory::new(&host).list(None).items;

    let keeper = item(&items, "launch-agent:com.example.keeper");
    assert_eq!(
        (keeper.active, keeper.pid, keeper.last_exit),
        (Some(true), Some(1038), Some(0))
    );

    let nightly = item(&items, "launch-agent:com.example.nightly");
    assert_eq!(
        (nightly.active, nightly.pid, nightly.last_exit),
        (Some(true), None, Some(1))
    );

    let weekly = item(&items, "launch-agent:com.example.weekly");
    assert_eq!(
        (weekly.active, weekly.pid, weekly.last_exit),
        (Some(false), None, None)
    );
}

#[test]
fn autostart_is_off_only_when_launchd_lists_the_label_as_disabled() {
    let host = fixture("basic");
    let items = Inventory::new(&host).list(None).items;
    assert_eq!(
        item(&items, "launch-agent:com.example.paused").autostart,
        Some(false)
    );
    assert_eq!(
        item(&items, "launch-agent:com.example.keeper").autostart,
        Some(true)
    );
    assert_eq!(
        item(&items, "launch-agent:com.example.weekly").autostart,
        Some(true)
    );
}

#[test]
fn skips_backups_disabled_copies_folders_and_other_files() {
    let host = fixture("basic");
    let ids: Vec<String> = Inventory::new(&host)
        .list(None)
        .items
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(
        ids,
        [
            "launch-agent:com.example.busy",
            "launch-agent:com.example.keeper",
            "launch-agent:com.example.nightly",
            "launch-agent:com.example.nolabel",
            "launch-agent:com.example.paused",
            "launch-agent:com.example.weekly",
        ]
    );
}

#[test]
fn schedule_text_covers_interval_calendar_run_at_load_and_keep_alive() {
    let host = fixture("basic");
    let items = Inventory::new(&host).list(None).items;
    let schedule = |id: &str| item(&items, id).schedule.clone();
    assert_eq!(
        schedule("launch-agent:com.example.keeper").as_deref(),
        Some("at load; keep alive")
    );
    assert_eq!(
        schedule("launch-agent:com.example.nightly").as_deref(),
        Some("daily 02:30")
    );
    assert_eq!(
        schedule("launch-agent:com.example.weekly").as_deref(),
        Some("Mon 09:05, Sun 20:00, hourly :15")
    );
    assert_eq!(
        schedule("launch-agent:com.example.paused").as_deref(),
        Some("every 2m; keep alive")
    );
    assert_eq!(schedule("launch-agent:com.example.nolabel"), None);
    assert_eq!(
        schedule("launch-agent:com.example.busy").as_deref(),
        Some("Mon 08:05, Mon 09:05, Mon 10:05 and 2 more")
    );
}

#[test]
fn a_failing_source_becomes_a_warning_and_list_still_returns() {
    let host = fixture("launchctl-fails");
    let listing = Inventory::new(&host).list(None);
    assert_eq!(listing.items, vec![]);
    assert_eq!(
        listing.warnings,
        vec![Warning {
            source: "launch-agents".into(),
            message: "launchctl list failed: Input/output error".into()
        }]
    );
}

#[test]
fn list_of_one_source_runs_only_that_source() {
    let host = fixture("basic");
    let listing = Inventory::new(&host).list(Some(Source::Cron));
    assert_eq!((listing.items, listing.warnings), (vec![], vec![]));
    assert_eq!(host.calls(), vec![]);

    let listing = Inventory::new(&host).list(Some(Source::LaunchAgent));
    assert_eq!(listing.items.len(), 6);
    let commands: Vec<String> = host.calls().into_iter().map(|c| c.command).collect();
    assert_eq!(
        commands,
        ["launchctl list", "launchctl print-disabled gui/501"]
    );
}

#[test]
fn apply_rejects_an_unknown_id() {
    let host = fixture("basic");
    let err = Inventory::new(&host)
        .apply("launch-agent:com.nope", Switch::Active, false)
        .unwrap_err();
    assert_eq!(err, ApplyError::UnknownId("launch-agent:com.nope".into()));
}

#[test]
fn apply_on_a_launch_agent_is_not_supported_yet() {
    let host = fixture("basic");
    let err = Inventory::new(&host)
        .apply("launch-agent:com.example.keeper", Switch::Active, false)
        .unwrap_err();
    assert_eq!(
        err,
        ApplyError::Unsupported("launch-agent:com.example.keeper cannot be changed yet".into())
    );
}
