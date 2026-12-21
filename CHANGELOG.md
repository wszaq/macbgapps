# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Fixed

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
