use std::path::PathBuf;

use macbgapps_core::{ApplyError, FixtureHost, Host, Inventory, Item, Source, Switch, Warning};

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
    assert_eq!(
        listing.warnings,
        vec![launch_agents_warning(
            "launchctl list failed: Input/output error"
        )]
    );
    // The plist that was scanned still lists, with its state unknown.
    let keeper = item(&listing.items, "launch-agent:com.example.keeper");
    assert_eq!(keeper.active, None);
    assert_eq!(keeper.switches, vec![Switch::Active, Switch::Autostart]);
}

#[test]
fn a_failing_print_disabled_keeps_the_agents_and_their_loaded_state() {
    let host = fixture("print-disabled-fails");
    let listing = Inventory::new(&host).list(None);
    assert_eq!(
        listing.warnings,
        vec![launch_agents_warning(
            "launchctl print-disabled gui/501 failed: Input/output error"
        )]
    );
    let keeper = item(&listing.items, "launch-agent:com.example.keeper");
    assert_eq!(keeper.active, Some(true));
    assert_eq!(keeper.pid, Some(1038));
    assert_eq!(keeper.autostart, None);
}

fn launch_agents_warning(message: &str) -> Warning {
    Warning {
        source: "launch-agents".into(),
        message: message.into(),
    }
}

#[test]
fn list_of_one_source_runs_only_that_source() {
    let host = fixture("basic");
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

fn commands(host: &FixtureHost) -> Vec<String> {
    host.calls().into_iter().map(|c| c.command).collect()
}

// The `control` fixture answers `launchctl list` and `print-disabled` twice:
// before the change (keeper loaded, paused autostart off) and after it
// (weekly loaded, keeper autostart off, paused autostart on).

#[test]
fn active_off_boots_the_agent_out_and_returns_the_new_state() {
    let host = fixture("control");
    let now = Inventory::new(&host)
        .apply("launch-agent:com.example.keeper", Switch::Active, false)
        .unwrap();
    assert!(commands(&host).contains(&"launchctl bootout gui/501/com.example.keeper".to_string()));
    assert_eq!(now.active, Some(false));
}

#[test]
fn active_on_bootstraps_the_plist_file_even_when_its_name_differs_from_the_label() {
    let host = fixture("control");
    let now = Inventory::new(&host)
        .apply("launch-agent:com.example.weekly", Switch::Active, true)
        .unwrap();
    let plist = host.home().join("Library/LaunchAgents/weekly-job.plist");
    assert!(commands(&host).contains(&format!("launchctl bootstrap gui/501 {}", plist.display())));
    assert_eq!((now.active, now.pid), (Some(true), Some(77)));
}

#[test]
fn autostart_off_disables_the_label_in_launchd() {
    let host = fixture("control");
    let now = Inventory::new(&host)
        .apply("launch-agent:com.example.keeper", Switch::Autostart, false)
        .unwrap();
    assert!(commands(&host).contains(&"launchctl disable gui/501/com.example.keeper".to_string()));
    assert_eq!(now.autostart, Some(false));
}

#[test]
fn autostart_on_enables_the_label_in_launchd() {
    let host = fixture("control");
    let now = Inventory::new(&host)
        .apply("launch-agent:com.example.paused", Switch::Autostart, true)
        .unwrap();
    assert!(commands(&host).contains(&"launchctl enable gui/501/com.example.paused".to_string()));
    assert_eq!(now.autostart, Some(true));
}

fn log_lines(host: &FixtureHost) -> Vec<serde_json::Value> {
    let path = host
        .home()
        .join("Library/Application Support/macbgapps/actions.log");
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn a_successful_action_appends_one_json_line_to_the_action_log() {
    let host = fixture("control");
    let inv = Inventory::new(&host);
    inv.apply("launch-agent:com.example.keeper", Switch::Active, false)
        .unwrap();
    let lines = log_lines(&host);
    assert_eq!(lines.len(), 1);
    // UTC as YYYY-MM-DDTHH:MM:SSZ.
    let time = lines[0]["time"].as_str().unwrap();
    let shape: String = time
        .chars()
        .map(|c| if c.is_ascii_digit() { 'd' } else { c })
        .collect();
    assert_eq!(shape, "dddd-dd-ddTdd:dd:ddZ", "{time}");
    let without_time = |mut v: serde_json::Value| {
        v.as_object_mut().unwrap().remove("time");
        v
    };
    assert_eq!(
        without_time(lines[0].clone()),
        serde_json::json!({"id": "launch-agent:com.example.keeper", "switch": "active",
            "old": true, "new": false, "ok": true, "error": null})
    );
}

#[test]
fn a_failed_command_returns_its_stderr_and_logs_ok_false() {
    let host = fixture("control-fails");
    let inv = Inventory::new(&host);
    let err = inv
        .apply("launch-agent:com.example.keeper", Switch::Active, false)
        .unwrap_err();
    assert_eq!(
        err,
        ApplyError::Failed("Boot-out failed: 5: Input/output error".into())
    );
    inv.apply("launch-agent:com.example.keeper", Switch::Active, false)
        .unwrap_err();
    let lines = log_lines(&host);
    assert_eq!(lines.len(), 2, "each action appends a line");
    assert_eq!(lines[0]["ok"], false);
    assert_eq!(lines[0]["old"], true);
    assert_eq!(lines[0]["new"], false);
    assert_eq!(lines[0]["error"], "Boot-out failed: 5: Input/output error");
}

#[test]
fn a_failed_command_without_stderr_reports_its_exit_status() {
    let host = fixture("control-fails");
    let err = Inventory::new(&host)
        .apply("launch-agent:com.example.keeper", Switch::Autostart, false)
        .unwrap_err();
    assert_eq!(
        err,
        ApplyError::Failed("launchctl disable failed with status 1".into())
    );
}

#[test]
fn a_refused_action_runs_no_command_and_writes_no_log() {
    let host = fixture("control");
    Inventory::new(&host)
        .apply("launch-agent:com.nope", Switch::Active, false)
        .unwrap_err();
    assert!(log_lines(&host).is_empty());
}

// Docker and Colima.

#[test]
fn lists_containers_with_state_restart_policy_and_last_exit() {
    let host = fixture("docker");
    let listing = Inventory::new(&host).list(Some(Source::Container));
    assert_eq!(listing.warnings, vec![]);
    let items = listing.items;
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        ["container:web", "container:worker", "container:cache"]
    );

    let web = item(&items, "container:web");
    assert_eq!(web.source, Source::Container);
    assert_eq!(web.name, "web");
    assert_eq!(web.detail, "nginx:1.27, Up 2 hours");
    assert_eq!(
        (web.active, web.autostart, web.last_exit),
        (Some(true), Some(true), None)
    );
    assert_eq!(web.switches, vec![Switch::Active, Switch::Autostart]);
    assert_eq!(web.read_only, None);

    let worker = item(&items, "container:worker");
    assert_eq!(
        (worker.active, worker.autostart, worker.last_exit),
        (Some(false), Some(false), Some(1))
    );
    assert_eq!(item(&items, "container:cache").autostart, Some(true));
}

#[test]
fn listing_containers_reads_all_restart_policies_in_one_docker_inspect() {
    let host = fixture("docker");
    Inventory::new(&host).list(Some(Source::Container));
    assert_eq!(
        commands(&host),
        [
            "docker ps -a --format {{json .}}",
            "docker inspect --format {{.Name}} {{.HostConfig.RestartPolicy.Name}} web worker cache",
            "colima status"
        ]
    );
}

#[test]
fn a_container_that_docker_inspect_cannot_find_has_unknown_autostart() {
    // `docker inspect` exits 1 for a missing name but still prints the others.
    let host = fixture("docker-inspect-partial");
    let listing = Inventory::new(&host).list(Some(Source::Container));
    assert_eq!(listing.warnings, vec![]);
    let autostart = |id: &str| item(&listing.items, id).autostart;
    assert_eq!(autostart("container:web"), Some(true));
    assert_eq!(autostart("container:worker"), None);
    assert_eq!(autostart("container:cache"), Some(true));
}

#[test]
fn a_down_docker_daemon_gives_no_containers_and_no_warning() {
    let host = fixture("docker-down");
    let listing = Inventory::new(&host).list(None);
    let docker: Vec<&Item> = listing
        .items
        .iter()
        .filter(|i| i.source == Source::Container)
        .collect();
    assert!(docker.is_empty());
    assert!(
        !listing.warnings.iter().any(|w| w.source == "docker"),
        "{:?}",
        listing.warnings
    );
    let vm = item(&listing.items, "colima:default");
    assert_eq!(vm.detail, "Docker daemon down");
}

#[test]
fn a_down_daemon_is_also_known_by_the_error_text_of_docker_29() {
    let host = fixture("docker-down-29");
    let listing = Inventory::new(&host).list(Some(Source::Colima));
    assert_eq!(listing.warnings, vec![]);
    let vm = item(&listing.items, "colima:default");
    assert_eq!(vm.detail, "Docker daemon down");
}

// Cron source. The `cron` fixture crontab has comments, env lines, a blank
// line, three active entries and one entry that is switched off by our marker.

const SYNC: &str = "cron:b5627077af";
const WEEKLY: &str = "cron:818135d681";

#[test]
fn lists_cron_entries_and_skips_comments_blank_and_env_lines() {
    let host = fixture("cron");
    let listing = Inventory::new(&host).list(Some(Source::Cron));
    assert_eq!(listing.warnings, vec![]);
    let ids: Vec<&str> = listing.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, [SYNC, "cron:816d5b9452", "cron:34b78f8547", WEEKLY]);
    let sync = item(&listing.items, SYNC);
    assert_eq!(sync.source, Source::Cron);
    assert_eq!(sync.name, "/opt/sync.sh --quiet");
    assert_eq!(sync.schedule.as_deref(), Some("*/15 * * * *"));
    assert_eq!(
        (sync.active, sync.autostart, &sync.switches),
        (Some(true), None, &vec![Switch::Active])
    );
}

#[test]
fn colima_is_active_when_colima_status_exits_0() {
    let up = fixture("docker");
    let items = Inventory::new(&up).list(Some(Source::Colima)).items;
    let vm = item(&items, "colima:default");
    assert_eq!(vm.source, Source::Colima);
    assert_eq!((vm.active, vm.autostart), (Some(true), None));
    assert_eq!(vm.switches, vec![Switch::Active]);

    let down = fixture("docker-down");
    let items = Inventory::new(&down).list(Some(Source::Colima)).items;
    assert_eq!(item(&items, "colima:default").active, Some(false));
}

#[test]
fn any_other_docker_ps_failure_is_a_warning_and_colima_stays_listed() {
    let host = fixture("docker-ps-fails");
    // Only the docker module lists Colima, so its warning is the only one.
    let listing = Inventory::new(&host).list(Some(Source::Colima));
    let vm = item(&listing.items, "colima:default");
    assert_eq!(vm.active, Some(true));
    assert_eq!(
        listing.warnings,
        vec![Warning {
            source: "docker".into(),
            message: "docker ps failed: permission denied".into()
        }]
    );
}

// The `docker-control` fixture answers each lookup, then the re-list after
// the change. web: running, restart "always" -> stopped, "no". worker: the
// reverse. The batch `docker inspect` has two answers (list, re-list). The
// per-name `docker inspect` has one answer: the old policy that autostart reads.
// Colima: running -> stopped.

#[test]
fn active_off_stops_the_container_and_returns_the_new_state() {
    let host = fixture("docker-control");
    let now = Inventory::new(&host)
        .apply("container:web", Switch::Active, false)
        .unwrap();
    assert!(commands(&host).contains(&"docker stop web".to_string()));
    assert_eq!(now.active, Some(false));
}

#[test]
fn active_on_starts_the_container() {
    let host = fixture("docker-control");
    let now = Inventory::new(&host)
        .apply("container:worker", Switch::Active, true)
        .unwrap();
    assert!(commands(&host).contains(&"docker start worker".to_string()));
    assert_eq!(now.active, Some(true));
}

fn notes(host: &FixtureHost) -> Vec<(String, String)> {
    log_lines(host)
        .iter()
        .filter_map(|l| {
            Some((
                l["id"].as_str()?.to_string(),
                l["note"].as_str()?.to_string(),
            ))
        })
        .collect()
}

#[test]
fn cron_specials_and_marker_lines_are_entries() {
    let host = fixture("cron");
    let items = Inventory::new(&host).list(Some(Source::Cron)).items;
    let boot = item(&items, "cron:816d5b9452");
    assert_eq!(boot.schedule.as_deref(), Some("@reboot"));
    assert_eq!(boot.name, "/opt/boot.sh");
    let daily = item(&items, "cron:34b78f8547");
    assert_eq!(daily.schedule.as_deref(), Some("@daily"));
    assert_eq!(daily.name, "FOO=1 /opt/clean.sh");
    let weekly = item(&items, WEEKLY);
    assert_eq!(weekly.active, Some(false));
    assert_eq!(weekly.schedule.as_deref(), Some("30 3 * * 1"));
}

#[test]
fn no_crontab_for_user_is_an_empty_list_not_a_warning() {
    let host = fixture("cron-empty");
    let listing = Inventory::new(&host).list(Some(Source::Cron));
    assert_eq!((listing.items, listing.warnings), (vec![], vec![]));
}

// The cron fixtures answer `crontab -l` three times: for the lookup, for the
// read inside apply, and for the list after the change.

fn crontab_stdin(host: &FixtureHost) -> Vec<String> {
    host.calls()
        .into_iter()
        .filter(|c| c.command == "crontab -")
        .map(|c| c.stdin.unwrap())
        .collect()
}

#[test]
fn autostart_off_sets_restart_no_and_notes_the_old_policy_in_the_log() {
    let host = fixture("docker-control");
    let now = Inventory::new(&host)
        .apply("container:web", Switch::Autostart, false)
        .unwrap();
    assert!(commands(&host).contains(&"docker update --restart no web".to_string()));
    assert_eq!(now.autostart, Some(false));
    assert_eq!(
        notes(&host),
        [(
            "container:web".to_string(),
            "old restart policy: always".to_string()
        )]
    );
    // The normal action line is still there, and the note line is not it.
    let actions = log_lines(&host)
        .into_iter()
        .filter(|l| l["note"].is_null())
        .count();
    assert_eq!(actions, 1);
}

#[test]
fn autostart_on_sets_restart_unless_stopped() {
    let host = fixture("docker-control");
    let now = Inventory::new(&host)
        .apply("container:worker", Switch::Autostart, true)
        .unwrap();
    assert!(commands(&host).contains(&"docker update --restart unless-stopped worker".to_string()));
    assert_eq!(now.autostart, Some(true));
    assert_eq!(
        notes(&host),
        [(
            "container:worker".to_string(),
            "old restart policy: no".to_string()
        )]
    );
}

#[test]
fn cron_off_comments_the_line_and_keeps_its_id() {
    let host = fixture("cron");
    let now = Inventory::new(&host)
        .apply(SYNC, Switch::Active, false)
        .unwrap();
    assert_eq!((now.id.as_str(), now.active), (SYNC, Some(false)));
    let expected = "# Old backup job moved to launchd\n\
        MAILTO=me@example.com\nPATH=/usr/local/bin:/usr/bin\n\n\
        #macbgapps-off# */15 * * * * /opt/sync.sh --quiet\n\
        @reboot /opt/boot.sh\n@daily FOO=1 /opt/clean.sh\n\
        #macbgapps-off# 30 3 * * 1 /opt/weekly.sh\n";
    assert_eq!(crontab_stdin(&host), [expected]);
}

#[test]
fn cron_on_removes_the_marker() {
    let host = fixture("cron-on");
    let now = Inventory::new(&host)
        .apply(WEEKLY, Switch::Active, true)
        .unwrap();
    assert_eq!((now.id.as_str(), now.active), (WEEKLY, Some(true)));
    let sent = &crontab_stdin(&host)[0];
    assert!(sent.contains("\n30 3 * * 1 /opt/weekly.sh\n"), "{sent}");
    assert!(!sent.contains("weekly.sh\n#macbgapps"), "{sent}");
    assert_eq!(sent.matches("#macbgapps-off#").count(), 0, "{sent}");
}

#[test]
fn cron_change_copies_the_old_crontab_to_a_backup_file_first() {
    let host = fixture("cron");
    Inventory::new(&host)
        .apply(SYNC, Switch::Active, false)
        .unwrap();
    let dir = host
        .home()
        .join("Library/Application Support/macbgapps/backups");
    let files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    let name = files[0].file_name().unwrap().to_str().unwrap();
    // crontab-YYYYMMDDTHHMMSSZ is 24 characters
    assert!(
        name.starts_with("crontab-20") && name.ends_with('Z') && name.len() == 24,
        "{name}"
    );
    let saved = std::fs::read_to_string(&files[0]).unwrap();
    assert!(
        saved.contains("*/15 * * * * /opt/sync.sh --quiet\n"),
        "{saved}"
    );
    assert!(!saved.contains("#macbgapps-off# */15"), "{saved}");
    assert!(
        saved.contains("#macbgapps-off# 30 3"),
        "backup must be the old text"
    );
}

#[test]
fn colima_active_off_runs_colima_stop() {
    let host = fixture("docker-control");
    let now = Inventory::new(&host)
        .apply("colima:default", Switch::Active, false)
        .unwrap();
    assert!(commands(&host).contains(&"colima stop".to_string()));
    assert_eq!(now.active, Some(false));
}

#[test]
fn colima_active_on_runs_colima_start() {
    let host = fixture("docker-control");
    let _ = Inventory::new(&host).apply("colima:default", Switch::Active, true);
    assert!(commands(&host).contains(&"colima start".to_string()));
}

#[test]
fn colima_has_no_autostart_switch() {
    let host = fixture("docker");
    let err = Inventory::new(&host)
        .apply("colima:default", Switch::Autostart, true)
        .unwrap_err();
    assert!(matches!(err, ApplyError::Unsupported(_)), "{err:?}");
}

#[test]
fn a_failed_docker_command_returns_its_stderr() {
    let host = fixture("docker-control");
    let err = Inventory::new(&host)
        .apply("container:cache", Switch::Active, false)
        .unwrap_err();
    assert_eq!(
        err,
        ApplyError::Failed("Error response from daemon: cannot stop cache".into())
    );
}

#[test]
fn two_cron_changes_in_one_second_keep_two_backups() {
    let host = fixture("cron");
    let inv = Inventory::new(&host);
    inv.apply(SYNC, Switch::Active, false).unwrap();
    // The fixture answers a third and later calls with the changed text,
    // so this second change sees SYNC already off and then switches WEEKLY on.
    inv.apply(WEEKLY, Switch::Active, true).unwrap();
    let dir = host
        .home()
        .join("Library/Application Support/macbgapps/backups");
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 2);
}

#[test]
fn a_cron_item_already_in_the_wanted_state_writes_nothing() {
    let host = fixture("cron");
    Inventory::new(&host)
        .apply(WEEKLY, Switch::Active, false)
        .unwrap();
    assert_eq!(crontab_stdin(&host), Vec::<String>::new());
    assert!(!host
        .home()
        .join("Library/Application Support/macbgapps/backups")
        .exists());
}

#[test]
fn a_failed_crontab_write_returns_its_stderr_and_logs_ok_false() {
    let host = fixture("cron-fails");
    let err = Inventory::new(&host)
        .apply(SYNC, Switch::Active, false)
        .unwrap_err();
    assert_eq!(
        err,
        ApplyError::Failed("crontab: installing new crontab failed".into())
    );
    let lines = log_lines(&host);
    assert_eq!(
        (lines.len(), &lines[0]["ok"]),
        (1, &serde_json::json!(false))
    );
}

// Slice: /Library agents and daemons (read-only).

#[test]
fn lists_library_agents_and_daemons_as_read_only() {
    let host = fixture("library");
    let items = Inventory::new(&host).list(Some(Source::SystemAgent)).items;
    assert_eq!(items.len(), 1);
    let agent = item(&items, "system-agent:com.vendor.updater");
    assert_eq!(agent.detail, "/Library/Vendor/updater --check");
    assert_eq!(agent.schedule.as_deref(), Some("every 1h"));
    assert_eq!(agent.read_only.as_deref(), Some("needs admin"));
    assert_eq!(agent.switches, vec![]);
    // /Library agents load in the gui domain, so `launchctl list` has them.
    assert_eq!(
        (agent.active, agent.pid, agent.last_exit),
        (Some(true), Some(412), Some(0))
    );

    let items = Inventory::new(&host).list(Some(Source::SystemDaemon)).items;
    let daemon = item(&items, "system-daemon:com.vendor.helper");
    assert_eq!(daemon.source, Source::SystemDaemon);
    assert_eq!(daemon.schedule.as_deref(), Some("at load"));
    assert_eq!(daemon.read_only.as_deref(), Some("needs admin"));
    // Daemons live in the system domain: no state for them.
    assert_eq!(
        (daemon.active, daemon.pid, daemon.last_exit),
        (None, None, None)
    );
    assert_eq!(commands(&host), ["launchctl list", "launchctl list"]);
}

#[test]
fn a_read_only_item_refuses_set_and_runs_no_change_command() {
    let host = fixture("library");
    let err = Inventory::new(&host)
        .apply("system-daemon:com.vendor.helper", Switch::Active, false)
        .unwrap_err();
    assert_eq!(
        err,
        ApplyError::Unsupported("system-daemon:com.vendor.helper is read-only: needs admin".into())
    );
    assert_eq!(commands(&host), ["launchctl list"], "only the lookup runs");
    assert!(log_lines(&host).is_empty());
}

// Slice: Login Items. The `login-items*` fixtures answer one osascript call
// per list: "name<TAB>path" lines, and `ps` for running apps. `login-items`
// and `login-items-on` answer osascript twice (before and after the change).

fn state_json(host: &FixtureHost) -> serde_json::Value {
    let path = host
        .home()
        .join("Library/Application Support/macbgapps/state.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into())).unwrap()
}

#[test]
fn lists_login_items_with_path_running_state_and_saved_items() {
    let host = fixture("login-items");
    let items = Inventory::new(&host).list(Some(Source::LoginItem)).items;
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "login-item:Recorder",
            "login-item:Chat, Helper",
            "login-item:Pinger",
            "login-item:Old App"
        ]
    );
    let plaud = item(&items, "login-item:Recorder");
    assert_eq!(plaud.detail, "/Applications/Recorder.app");
    assert_eq!(
        (plaud.active, plaud.pid, plaud.autostart),
        (Some(true), Some(991), Some(true))
    );
    assert_eq!(plaud.switches, vec![Switch::Autostart]);
    assert_eq!(plaud.read_only, None);
    let nod = item(&items, "login-item:Pinger");
    assert_eq!((nod.active, nod.pid), (Some(false), None));
    // A comma in the name does not split it.
    assert_eq!(
        item(&items, "login-item:Chat, Helper").detail,
        "/Applications/Chat Helper.app"
    );
    // An item that we removed stays listed from state.json, with autostart off.
    let old = item(&items, "login-item:Old App");
    assert_eq!(old.detail, "/Applications/Old App.app");
    assert_eq!((old.autostart, old.active), (Some(false), Some(false)));
    // One osascript call reads all login items, one `ps` call the running apps.
    let ran = commands(&host);
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert!(ran[0].starts_with("osascript ") && ran[0].contains("System Events"));
    assert!(ran[0].contains("login items") && ran[0].contains("path of i"));
    assert_eq!(ran[1], "ps -axo pid=,comm=");
}

#[test]
fn a_login_items_failure_becomes_a_warning() {
    let host = fixture("login-items-denied");
    let listing = Inventory::new(&host).list(Some(Source::LoginItem));
    assert_eq!(listing.items, vec![]);
    assert_eq!(listing.warnings.len(), 1);
    assert_eq!(listing.warnings[0].source, "login-items");
    assert!(listing.warnings[0].message.contains("-1743"));
}

#[test]
fn login_item_autostart_off_saves_the_path_then_deletes_the_item() {
    let host = fixture("login-items");
    let now = Inventory::new(&host)
        .apply("login-item:Pinger", Switch::Autostart, false)
        .unwrap();
    assert_eq!(
        commands(&host)
            .iter()
            .filter(|c| c.contains("delete login item"))
            .collect::<Vec<_>>(),
        ["osascript -e tell application \"System Events\" to delete login item \"Pinger\""]
    );
    assert_eq!(
        state_json(&host),
        serde_json::json!({"login_items": [
            {"name": "Old App", "path": "/Applications/Old App.app"},
            {"name": "Pinger", "path": "/Applications/Pinger.app", "hidden": true}]})
    );
    assert_eq!(
        (now.autostart, now.detail.as_str()),
        (Some(false), "/Applications/Pinger.app")
    );
    assert_eq!(log_lines(&host)[0]["id"], "login-item:Pinger");
}

#[test]
fn login_item_autostart_on_makes_it_from_the_saved_path_and_clears_the_state() {
    let host = fixture("login-items-on");
    let now = Inventory::new(&host)
        .apply("login-item:Pinger", Switch::Autostart, true)
        .unwrap();
    assert!(commands(&host).contains(&"osascript -e tell application \"System Events\" to make login item at end with properties {path:\"/Applications/Pinger.app\", hidden:true}".to_string()));
    assert_eq!(state_json(&host), serde_json::json!({"login_items": []}));
    assert_eq!(now.autostart, Some(true));
}

#[test]
fn a_failed_login_item_delete_keeps_the_item_and_leaves_no_saved_copy() {
    let host = fixture("login-items-fail");
    let err = Inventory::new(&host)
        .apply("login-item:Pinger", Switch::Autostart, false)
        .unwrap_err();
    assert!(
        matches!(&err, ApplyError::Failed(t) if t.contains("-1728")),
        "{err:?}"
    );
    assert_eq!(state_json(&host), serde_json::json!({"login_items": []}));
}

#[test]
fn a_login_item_has_no_active_switch() {
    let host = fixture("login-items");
    let err = Inventory::new(&host)
        .apply("login-item:Recorder", Switch::Active, false)
        .unwrap_err();
    assert!(matches!(err, ApplyError::Unsupported(_)));
    assert!(!commands(&host).iter().any(|c| c.contains("delete")));
}

#[test]
fn login_item_autostart_off_on_an_item_that_is_already_off_keeps_its_saved_entry() {
    let host = fixture("login-items");
    let now = Inventory::new(&host)
        .apply("login-item:Old App", Switch::Autostart, false)
        .unwrap();
    assert_eq!(now.autostart, Some(false));
    assert!(
        !commands(&host).iter().any(|c| c.contains("login item \"")),
        "{:?}",
        commands(&host)
    );
    assert_eq!(
        state_json(&host),
        serde_json::json!({"login_items": [
            {"name": "Old App", "path": "/Applications/Old App.app"}]})
    );
}

#[test]
fn a_failed_login_item_delete_keeps_a_saved_entry_that_was_there_before() {
    // `login-items-fail-saved` has Pinger in the live list and an older Pinger in state.json.
    let host = fixture("login-items-fail-saved");
    Inventory::new(&host)
        .apply("login-item:Pinger", Switch::Autostart, false)
        .unwrap_err();
    assert_eq!(
        state_json(&host),
        serde_json::json!({"login_items": [
            {"name": "Pinger", "path": "/Applications/Old Pinger.app", "hidden": false}]})
    );
}

#[test]
fn login_item_autostart_off_stops_before_the_delete_when_state_json_cannot_be_saved() {
    let host = fixture("login-items");
    // A folder in the place of state.json makes the save fail.
    let state = host
        .home()
        .join("Library/Application Support/macbgapps/state.json");
    std::fs::remove_file(&state).unwrap();
    std::fs::create_dir(&state).unwrap();
    let err = Inventory::new(&host)
        .apply("login-item:Pinger", Switch::Autostart, false)
        .unwrap_err();
    assert!(
        matches!(&err, ApplyError::Failed(t) if t.contains("state.json")),
        "{err:?}"
    );
    assert!(
        !commands(&host)
            .iter()
            .any(|c| c.contains("delete login item")),
        "{:?}",
        commands(&host)
    );
}

#[test]
fn login_item_autostart_off_refuses_to_overwrite_a_state_json_that_does_not_parse() {
    // A corrupt state.json holds undo data that we cannot read. Rewriting it would lose it.
    for bad in ["{ not json", "[]", ""] {
        let host = fixture("login-items");
        let state = host
            .home()
            .join("Library/Application Support/macbgapps/state.json");
        std::fs::write(&state, bad).unwrap();
        let err = Inventory::new(&host)
            .apply("login-item:Pinger", Switch::Autostart, false)
            .unwrap_err();
        assert!(
            matches!(&err, ApplyError::Failed(t) if t.contains("state.json")),
            "{bad:?}: {err:?}"
        );
        assert_eq!(std::fs::read_to_string(&state).unwrap(), bad);
        assert!(
            !commands(&host)
                .iter()
                .any(|c| c.contains("delete login item")),
            "{bad:?}: {:?}",
            commands(&host)
        );
    }
}

#[test]
fn saving_state_json_leaves_no_temp_file_behind() {
    let host = fixture("login-items");
    Inventory::new(&host)
        .apply("login-item:Pinger", Switch::Autostart, false)
        .unwrap();
    let dir = host.home().join("Library/Application Support/macbgapps");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["actions.log", "state.json"]);
}

// The `cron-dup` crontab has the same line twice. It answers `crontab -l`
// for the list in the test, the lookup, the read in apply and the list after.

#[test]
fn identical_cron_lines_get_different_ids_and_apply_changes_the_right_one() {
    let host = fixture("cron-dup");
    let inv = Inventory::new(&host);
    let ids: Vec<String> = inv
        .list(Some(Source::Cron))
        .items
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    let now = inv.apply(&ids[1], Switch::Active, false).unwrap();
    assert_eq!(
        crontab_stdin(&host),
        ["0 * * * * /opt/ping.sh\n#macbgapps-off# 0 * * * * /opt/ping.sh\n"]
    );
    assert_eq!(
        (now.id.as_str(), now.active),
        (ids[1].as_str(), Some(false))
    );
}

#[test]
fn a_quote_and_a_backslash_in_a_login_item_name_are_escaped_for_applescript() {
    let host = fixture("login-items-escape");
    Inventory::new(&host)
        .apply(r#"login-item:My "App" \ x"#, Switch::Autostart, false)
        .unwrap();
    assert!(
        commands(&host).contains(
            &r#"osascript -e tell application "System Events" to delete login item "My \"App\" \\ x""#
                .to_string()
        ),
        "{:?}",
        commands(&host)
    );
}

#[test]
fn a_failed_launchctl_list_keeps_the_library_items_and_gives_a_warning() {
    let host = fixture("library-launchctl-fails");
    let listing = Inventory::new(&host).list(Some(Source::SystemAgent));
    let agent = item(&listing.items, "system-agent:com.vendor.updater");
    assert_eq!(agent.active, None);
    assert_eq!(
        listing.warnings,
        vec![Warning {
            source: "library".into(),
            message: "launchctl list failed: Input/output error".into()
        }]
    );
}

// Undo entries in state.json. In the `docker-restore` fixture, web has `on-failure:3`,
// cache has `always`, and worker was switched off earlier: its `on-failure:5` is saved.
// The file also holds the undo entry of a login item, which a container change must keep.

fn old_app() -> serde_json::Value {
    serde_json::json!([{"name": "Old App", "path": "/Applications/Old App.app"}])
}

fn docker_updates(host: &FixtureHost) -> Vec<String> {
    let mut ran = commands(host);
    ran.retain(|c| c.starts_with("docker update"));
    ran
}

#[test]
fn container_autostart_off_saves_the_restart_policy_with_its_retry_count() {
    let host = fixture("docker-restore");
    Inventory::new(&host)
        .apply("container:web", Switch::Autostart, false)
        .unwrap();
    assert_eq!(docker_updates(&host), ["docker update --restart no web"]);
    assert_eq!(
        state_json(&host),
        serde_json::json!({"login_items": old_app(), "restart_policies": [
            {"name": "worker", "policy": "on-failure:5"},
            {"name": "web", "policy": "on-failure:3"}]})
    );
}

#[test]
fn container_autostart_on_restores_the_saved_restart_policy_and_forgets_it() {
    let host = fixture("docker-restore");
    let now = Inventory::new(&host)
        .apply("container:worker", Switch::Autostart, true)
        .unwrap();
    assert_eq!(
        docker_updates(&host),
        ["docker update --restart on-failure:5 worker"]
    );
    assert_eq!(now.autostart, Some(true));
    assert_eq!(
        state_json(&host),
        serde_json::json!({"login_items": old_app(), "restart_policies": []})
    );
}

#[test]
fn container_autostart_that_is_already_in_the_wanted_state_changes_nothing() {
    let host = fixture("docker-restore");
    let before = state_json(&host);
    let inv = Inventory::new(&host);
    // `on` must not turn `always` into `unless-stopped`.
    inv.apply("container:cache", Switch::Autostart, true)
        .unwrap();
    assert_eq!(docker_updates(&host), Vec::<String>::new());

    // `off` must not replace the saved policy with `no`.
    let host = fixture("docker-restore");
    Inventory::new(&host)
        .apply("container:worker", Switch::Autostart, false)
        .unwrap();
    assert_eq!(docker_updates(&host), Vec::<String>::new());
    assert_eq!(state_json(&host), before);
}

#[test]
fn a_failed_restart_policy_change_leaves_no_saved_policy() {
    let host = fixture("docker-restore");
    let before = state_json(&host);
    let err = Inventory::new(&host)
        .apply("container:cache", Switch::Autostart, false)
        .unwrap_err();
    assert_eq!(
        err,
        ApplyError::Failed("Error response from daemon: cannot update cache".into())
    );
    assert_eq!(state_json(&host), before);
}

#[test]
fn a_state_json_that_does_not_parse_stops_a_restart_policy_change() {
    for (id, on) in [("container:web", false), ("container:worker", true)] {
        let host = fixture("docker-restore");
        let state = host
            .home()
            .join("Library/Application Support/macbgapps/state.json");
        std::fs::write(&state, "{ not json").unwrap();
        let err = Inventory::new(&host)
            .apply(id, Switch::Autostart, on)
            .unwrap_err();
        assert!(
            matches!(&err, ApplyError::Failed(t) if t.contains("state.json")),
            "{id}: {err:?}"
        );
        assert_eq!(docker_updates(&host), Vec::<String>::new());
        assert_eq!(std::fs::read_to_string(&state).unwrap(), "{ not json");
    }
}

#[test]
fn a_state_json_that_does_not_parse_gives_a_warning_and_the_live_login_items_still_list() {
    let host = fixture("login-items");
    let state = host
        .home()
        .join("Library/Application Support/macbgapps/state.json");
    std::fs::write(&state, "{ not json").unwrap();
    let listing = Inventory::new(&host).list(Some(Source::LoginItem));
    assert_eq!(listing.items.len(), 3);
    assert_eq!(listing.warnings.len(), 1);
    assert_eq!(listing.warnings[0].source, "login-items");
    assert!(listing.warnings[0].message.contains("state.json"));
}

#[test]
fn a_crontab_that_is_not_utf8_is_never_written_back() {
    let host = fixture("cron-not-utf8");
    let error = Inventory::new(&host)
        .apply(SYNC, Switch::Active, false)
        .unwrap_err();
    assert!(error.to_string().contains("not UTF-8"), "{error}");
    assert!(!commands(&host).contains(&"crontab -".to_string()));
}
