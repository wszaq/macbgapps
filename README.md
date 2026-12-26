# macbgapps

[![CI](https://github.com/wszaq/macbgapps/actions/workflows/ci.yml/badge.svg)](https://github.com/wszaq/macbgapps/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

See and control what runs in the background on your Mac, from the menu bar.

macbgapps is a macOS menu bar app and a CLI, written in Rust (Tauri 2). It lists your LaunchAgents, Docker containers and the Colima VM, cron jobs, Login Items, and the system agents and daemons. Each item has an **Active** switch (running now) and, where it makes sense, an **Autostart** switch (starts at login or boot). Every change asks for confirmation, writes a log line, and backs up what it edits.

<p align="center"><img src="docs/screenshot.png" alt="The macbgapps popover with LaunchAgent rows and Active and Autostart switches" width="380"></p>

## Features

- One list of everything that runs in the background, grouped by source, with a filter.
- Switches for user LaunchAgents, Docker containers, the Colima VM, cron lines and Login Items.
- Schedule, PID and last exit code of each LaunchAgent at a glance. A failed job shows its exit code in red.
- The same core library drives the app and the `macbgapps` CLI, with `--json` output for scripts.
- Safe by default: confirm before each change, an action log, a crontab backup before each cron edit, and the saved path of each Login Item and restart policy of each container that you switch off, so you can switch it on again.
- System agents and daemons in `/Library` are shown read-only, because a change needs admin rights.

## Requirements

- macOS. Tested on macOS 27 on Apple silicon.
- A Rust toolchain ([rustup](https://rustup.rs)). No Node.js or Tauri CLI is needed.
- Optional: `docker` and `colima` (Homebrew). The app also searches `/opt/homebrew/bin` and `/usr/local/bin`, so it finds them when it starts at login.
- Login Items need the Automation permission for System Events. macOS asks on first use.

## Install

```sh
git clone https://github.com/wszaq/macbgapps.git
cd macbgapps
scripts/install-login.sh
```

The script builds a release binary, copies it to `~/Library/Application Support/macbgapps/bin/`, and loads the LaunchAgent `com.macbgapps.app`. The app then starts at each login. It restarts after a crash, but not after you choose **Quit macbgapps**. Run the script again after `git pull` to install the new build. To remove it:

```sh
scripts/install-login.sh --uninstall
```

To run the app once without installing it: `cargo run -p macbgapps-app`.

## Use the app

Click the icon in the menu bar. The popover lists the items by source. Type in **Filter** to narrow the list. Click a switch, read the confirmation, and choose **Proceed**. If the action fails, the row shows the error and the switch goes back. The list refreshes every 5 seconds while the popover is open. Right-click the icon for **Refresh** and **Quit macbgapps**.

## Use the CLI

```sh
cargo install --path crates/cli        # installs `macbgapps` into ~/.cargo/bin
macbgapps list [--json] [--source <source>]
macbgapps set <id> <active|autostart> <on|off> [--yes]
```

Sources: `launch-agent`, `system-agent`, `system-daemon`, `container`, `colima`, `cron`, `login-item`.

Ids have the form `<source>:<name>`, for example `launch-agent:com.example.job`, `container:redis`, `colima:default`, `cron:<10 hex digits>` or `login-item:Notes`. Run `list` to see them.

```sh
macbgapps list --json --source container
macbgapps set launch-agent:com.example.job active off          # asks y/n
macbgapps set launch-agent:com.example.job autostart off --yes # no prompt
```

`list --json` prints `{"items":[...],"warnings":[...]}`. A source that cannot be read, or that gives no answer in 30 seconds, gives a warning, not an error. Each item has `id`, `source`, `name`, `detail`, `active`, `autostart` (true, false or null), `schedule`, `last_exit`, `pid`, `read_only` and `switches`.

Exit codes of `set`: 0 ok, 1 the action failed (the error is printed), 2 usage error, unknown id, or a switch that the item does not have, 3 declined at the prompt. If the command worked but the item still shows the old state, for example a container that stops again at once, `set` prints a warning and exits 0. `list` exits 0, or 2 on a usage error.

## What each switch does

| Source | Active | Autostart |
|---|---|---|
| launch-agent | `launchctl bootout` / `bootstrap` | `launchctl disable` / `enable` (the plist file is not changed) |
| container | `docker stop` / `start` | `docker update --restart no` / the restart policy it had before (`unless-stopped` if none was saved) |
| colima | `colima stop` / `start` | none |
| cron | comments the line out with `#macbgapps-off# ` / removes the marker | none |
| login-item | read-only | deletes / re-creates the Login Item |
| system-agent, system-daemon | read-only (needs admin) | read-only |

A system agent shows `active`, `pid` and `last_exit` from `launchctl list`, because it loads in your GUI domain. A system daemon runs in the system domain, which needs admin rights to read, so these fields are null.

## Files

All files are in `~/Library/Application Support/macbgapps/`:

- `actions.log`: one JSON line per action (time, id, switch, old, new, ok, error).
- `backups/`: a copy of the crontab (`crontab-<UTC time>`) before each cron change.
- `state.json`: what the app needs to undo a change, for example the path of a deleted Login Item or the restart policy of a container.
- `bin/macbgapps-app`: the binary that `install-login.sh` installs.

## How it works

The workspace has three crates:

- `crates/core` (`macbgapps-core`): the `Inventory` facade and one module per source. All system access goes through a `Host` trait (run a command, home folder, uid), so the tests run on recorded command output in `crates/core/tests/fixtures/`.
- `crates/cli` (`macbgapps`): a thin CLI over `Inventory`.
- `app` (`macbgapps-app`): a Tauri 2 tray app. The front end is plain HTML, CSS and JavaScript in `app/ui/`.

## Development

```sh
cargo test --workspace                                 # core and CLI tests on fixtures
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
scripts/smoke.sh                                       # live test, needs a GUI login session
scripts/readme-screenshot.sh                           # re-render docs/screenshot.png from demo data
```

`scripts/smoke.sh` creates a throwaway LaunchAgent `com.macbgapps.test.sleeper` (`/bin/sleep 3600`), switches it with the CLI, and checks `launchctl` after each step. It refuses any label that does not start with `com.macbgapps.test.` and always removes the agent at the end.

Never test a switch on a job that you depend on. Use a `com.macbgapps.test.*` agent instead.

See [CONTRIBUTING.md](CONTRIBUTING.md) to send a change and [SECURITY.md](SECURITY.md) to report a security problem.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
