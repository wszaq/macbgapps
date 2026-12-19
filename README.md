# macbgapps

A macOS menu bar app (Tauri 2, Rust) and a CLI. They list what runs in the background on this Mac: user LaunchAgents, Docker containers and the Colima VM, cron jobs, Login Items, and the system agents and daemons (read-only). Each item has an Active switch (running now) and, where it makes sense, an Autostart switch (starts at login or boot). Both front ends are thin shells over one core library (`Inventory`).

## Requirements

- macOS, Rust toolchain (`cargo`).
- Optional: `docker` and `colima` (Homebrew). The app and CLI also search `/opt/homebrew/bin` and `/usr/local/bin`, so they work when the app starts from Finder.
- For `scripts/smoke.sh`: `python3`.
- Login Items need the Automation permission for System Events. macOS asks on first use.

## Run the app

```
cargo run -p macbgapps-app
```

Or build and copy the binary:

```
cargo build --release -p macbgapps-app
cp target/release/macbgapps-app /usr/local/bin/
```

The icon sits in the menu bar. Click it for the popover with the switches. Each change asks for confirmation first.

## CLI

```
cargo run -p macbgapps-cli -- <command>      # or target/debug/macbgapps
macbgapps list [--json] [--source <source>]
macbgapps set <id> <active|autostart> <on|off> [--yes]
```

Sources: `launch-agent`, `system-agent`, `system-daemon`, `container`, `colima`, `cron`, `login-item`.

Ids: `<source>:<name>`, for example `launch-agent:com.example.job`, `container:redis`, `colima:default`, `cron:<10 hex digits>`, `login-item:Plaud`. Run `list` to see them.

| Source | Active | Autostart |
|---|---|---|
| launch-agent | bootout / bootstrap | `launchctl disable` / `enable` |
| container | `docker stop` / `start` | `docker update --restart no` / `unless-stopped` |
| colima | `colima stop` / `start` | none |
| cron | comment the line out (`#macbgapps-off# `) | none |
| login-item | read-only | delete / re-create the login item |
| system-agent, system-daemon | read-only (needs admin) | read-only |

A system agent shows `active`, `pid` and `last_exit` from `launchctl list`, because it loads in your gui domain. A system daemon has these as null: it lives in the system domain, and to read that needs admin rights.

`list --json` prints `{"items":[...],"warnings":[...]}`. A source that fails to list gives a warning, not an error. An item has `id`, `source`, `name`, `detail`, `active`, `autostart` (true, false or null), `schedule`, `last_exit`, `pid`, `read_only` and `switches`.

Exit codes of `set`: 0 ok, 1 the action failed (the command error is printed), 2 usage error, unknown id, or an item or switch that cannot be changed, 3 declined at the prompt. `list` exits 0, or 2 on a usage error.

Examples:

```
macbgapps list --json --source container
macbgapps set launch-agent:com.example.job active off          # asks y/n
macbgapps set launch-agent:com.example.job autostart off --yes # no prompt
```

## Where files live

All under `~/Library/Application Support/macbgapps/`:

- `actions.log`: one JSON line per action (time, id, switch, old, new, ok, error).
- `backups/`: a copy of the crontab (`crontab-<UTC time>`) before each cron change.
- `state.json`: what the app needs to undo a change, for example the path of a deleted login item.

## Safety

- Every `set` asks y/n unless you pass `--yes`. The app always confirms.
- System agents and daemons in `/Library` are read-only: changing them needs admin rights, and v1 has no privileged helper. Login Item Active is read-only because the app, not the item, owns the process.
- Never test a control action on a real job (`com.aurora.*`, `com.wszaq.*`, your crontab, your login items). Use the throwaway agent of the smoke script, label prefix `com.macbgapps.test.`.
- If a test starts Colima, stop it again.

## Tests

```
cargo test --workspace                                  # core (fixtures, temp HOME) and CLI tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
scripts/smoke.sh                                        # live, needs a GUI login session
```

`scripts/smoke.sh` builds the CLI, writes `~/Library/LaunchAgents/com.macbgapps.test.sleeper.plist` (`/bin/sleep 3600`), loads it, then switches Active off/on and Autostart off/on. After each step it checks `launchctl` and `list --json`. It prints PASS or FAIL per step and exits 1 on any FAIL (2 if it refuses to run). A trap always boots the agent out, runs `launchctl enable` and deletes the plist. It refuses any label that does not start with `com.macbgapps.test.`. After a run, `launchctl print-disabled gui/$UID` may still list the label as `enabled`: that is harmless, launchctl keeps the entry. The run also adds lines to `actions.log`.
