# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Fixed

- A command that only reads and hangs, for example `docker ps` with a stuck daemon, is stopped after 30 seconds and gives a warning. Before, one stuck source blocked the whole list, and the open popover started one more list call every 5 seconds.
- Docker: the error text of Docker 29 for a daemon that is down is known, so it gives no warning and Colima shows "Docker daemon down" again.
- Cron: a crontab with text that is not UTF-8 is not changed. Before, a switch replaced those characters, in the backup too.
- CLI: `set` no longer says "is now on" when the item still shows off after the change. It prints a warning.
- `scripts/install-login.sh`: an update waits until the old app is gone and puts the new binary in a new file. Before, the load could fail with error 5 and leave the app off.
- Docker: Autostart on puts back the restart policy that the container had before Autostart off, with its retry count. Before, it always set `unless-stopped`. Autostart on for a container that already has a restart policy no longer replaces that policy. If `state.json` or the current policy cannot be read, the change stops with an error.
- `state.json`: changes that run at the same time, from the app and the CLI, no longer lose each other's saved data.
- Login Items: a `state.json` that does not parse now gives a warning in the list. Before, the switched-off items disappeared without a message.
- Login Items: a `state.json` that does not parse is no longer overwritten, and it is written through a temp file and a rename, so saved Login Items are not lost.
- Docker: the list reads all restart policies with one `docker inspect` call, so a poll no longer starts one process per container.
- App: the popover webview has a Content Security Policy (`default-src 'self'; connect-src ipc: http://ipc.localhost; img-src 'self' data:`) instead of none. `withGlobalTauri` stays on, because `app/ui/app.js` reads `window.__TAURI__`.

## [0.1.0] - 2026-12-20

### Added

- Menu bar app (Tauri 2) and `macbgapps` CLI over one core library.
- Sources: user LaunchAgents, `/Library` agents and daemons (read-only), Docker containers, the Colima VM, cron lines and Login Items.
- Active and Autostart switches with confirmation, `actions.log`, crontab backup and saved Login Item paths.
- `scripts/install-login.sh` to start the app at login.
- `scripts/smoke.sh` live test on a throwaway LaunchAgent.
