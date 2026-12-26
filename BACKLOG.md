---
title: "macbgapps Backlog"
date: 2026-12-19
type: backlog
project: macbgapps
tags:
  - type/backlog
  - project/macbgapps
status: active
---

# macbgapps Backlog

The v1 work queue is the GitHub spec wszaq/macbgapps#1 and its sub-issues #2 to #8.

## Later

- Change /Library agents and daemons through a privileged helper (out of scope for v1).

## Open after the module changes of 2026-12-21

- Try the Docker Autostart switch against a real Docker daemon. The tests use recorded output only (#11). Done check: off and on puts back `always` and `on-failure:3`.
- Run `scripts/smoke.sh` on a Mac after #10 and #11. It was not run for either change.
- `Inventory::lookup` drops the errors of the listing, so an item of a source that failed to list is reported as an unknown id. Done check: the error names the source failure.
- Run `scripts/install-login.sh` two times in a row on a Mac: the second run must end with the app in the menu bar. The wait for the old app was tested with a stand-in for `launchctl` only.
- An installed app does not update itself. After a pull, run `scripts/install-login.sh` again.
