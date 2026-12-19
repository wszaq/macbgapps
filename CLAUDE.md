# CLAUDE.md

macbgapps: a Rust (Tauri 2) menu bar app for macOS. It lists what runs in the background and gives on/off toggles to start, stop and autostart it.

## Build and test

- `cargo test --workspace`: the core library tests (fixtures, temp HOME) and the CLI tests.
- `cargo run -p macbgapps-cli -- list --json`: live inventory of this Mac.
- `cargo run -p macbgapps-app`: the menu bar app (Tauri 2, no tauri CLI, no npm). The front end is static files in `app/ui/`. `python3 app/icons/make_icons.py` writes the icons.

## Safety

- Never test a control action on a real `com.aurora.*` or `com.wszaq.*` job. Use a throwaway LaunchAgent with the label prefix `com.macbgapps.test.`.
- If a test starts Colima, stop it again.

## UI check of the tray popover

Test the popover yourself after a UI change. Tools: `agent-desktop` and macOS built-ins.
- The tray icon reacts only to a real click: `agent-desktop --headed mouse-click --xy <x>,12`. Get x from System Events: `position of menu bar item 1 of menu bar 2` of the app process (select it by pid, because a second copy may run).
- Read the screen with `agent-desktop screenshot --screen 0 <png>`, then crop with `sips`. `screencapture` from the agent starts a macOS permission prompt.
- The WebKit accessibility tree is often empty, so use screenshots to read the UI.
- System Events `frontmost` is always false for this Accessory app. Use `lsappinfo front`. Before a `keystroke`, make sure that the app pid is in front. If not, the text goes to another app.
- Use a `com.macbgapps.test.*` agent only. Remove it after the check: bootout, `launchctl enable`, delete the plist.

## Agent skills

### Issue tracker

Issues and specs are GitHub issues on `wszaq/macbgapps`. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
