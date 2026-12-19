# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.1.0] - 2026-12-20

### Added

- Menu bar app (Tauri 2) and `macbgapps` CLI over one core library.
- Sources: user LaunchAgents, `/Library` agents and daemons (read-only), Docker containers, the Colima VM, cron lines and Login Items.
- Active and Autostart switches with confirmation, `actions.log`, crontab backup and saved Login Item paths.
- `scripts/install-login.sh` to start the app at login.
- `scripts/smoke.sh` live test on a throwaway LaunchAgent.
