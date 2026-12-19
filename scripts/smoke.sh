#!/usr/bin/env bash
# Live smoke test of the macbgapps CLI on a throwaway LaunchAgent.
#
# It creates ~/Library/LaunchAgents/<label>.plist (/bin/sleep 3600), loads it, and
# switches Active and Autostart off and on with `macbgapps set --yes`. After each step it
# checks `launchctl` and `macbgapps list --json --source launch-agent`.
# Only the test label is touched. A label that does not start with
# com.macbgapps.test. is refused.
#
# Usage:   scripts/smoke.sh
# Exit:    0 all steps passed, 1 a step failed, 2 refused or missing tool
# Env:     SMOKE_LABEL  other test label (must start with com.macbgapps.test.)
set -euo pipefail

LABEL="${SMOKE_LABEL:-com.macbgapps.test.sleeper}"
case "$LABEL" in
  com.macbgapps.test.*) ;;
  *) echo "refused: label '$LABEL' must start with com.macbgapps.test." >&2; exit 2 ;;
esac
command -v python3 >/dev/null || { echo "python3 is required" >&2; exit 2; }
command -v cargo >/dev/null || { echo "cargo is required" >&2; exit 2; }

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
DOMAIN="gui/$(id -u)"
TARGET="$DOMAIN/$LABEL"
BIN="$ROOT/target/debug/macbgapps"
ID="launch-agent:$LABEL"
FAILS=0

cleanup() {
  launchctl bootout "$TARGET" >/dev/null 2>&1 || true
  launchctl enable "$TARGET" >/dev/null 2>&1 || true
  rm -f "$PLIST"
}
trap cleanup EXIT

pass() { echo "PASS  $1"; }
fail() { echo "FAIL  $1"; FAILS=$((FAILS + 1)); }

loaded() { launchctl print "$TARGET" >/dev/null 2>&1; }
disabled() { [[ "$(launchctl print-disabled "$DOMAIN")" == *"\"$LABEL\" => disabled"* ]]; }
# Prints "<active> <autostart>" of the test item, e.g. "true false".
state() {
  "$BIN" list --json --source launch-agent | python3 -c '
import json, sys
label = sys.argv[1]
for i in json.load(sys.stdin)["items"]:
    if i["id"] == "launch-agent:" + label:
        print(str(i["active"]).lower(), str(i["autostart"]).lower())
        break
else:
    print("missing missing")
' "$LABEL"
}
# step <name> <switch> <on|off> <launchctl check> <want active> <want autostart>
step() {
  local name="$1" sw="$2" st="$3" check="$4" want_active="$5" want_auto="$6"
  if ! "$BIN" set "$ID" "$sw" "$st" --yes >/dev/null; then
    fail "$name: macbgapps set failed"
    return
  fi
  if $check; then pass "$name: launchctl"; else fail "$name: launchctl check"; fi
  local got
  got="$(state)"
  if [ "$got" = "$want_active $want_auto" ]; then
    pass "$name: list --json ($got)"
  else
    fail "$name: list --json gave '$got', want '$want_active $want_auto'"
  fi
}
not_loaded() { ! loaded; }
not_disabled() { ! disabled; }

echo "build"
(cd "$ROOT" && cargo build -q -p macbgapps-cli)

echo "setup $LABEL"
cleanup
mkdir -p "$(dirname "$PLIST")"
cat >"$PLIST" <<PLISTEOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key><array><string>/bin/sleep</string><string>3600</string></array>
  <key>RunAtLoad</key><true/>
</dict>
</plist>
PLISTEOF
launchctl bootstrap "$DOMAIN" "$PLIST"
if loaded && [ "$(state)" = "true true" ]; then pass "setup: loaded, active on, autostart on"; else fail "setup: agent is not loaded as expected"; fi

step "active off"    active    off not_loaded   false true
step "active on"     active    on  loaded       true  true
step "autostart off" autostart off disabled     true  false
step "autostart on"  autostart on  not_disabled true  true

if [ "$FAILS" -eq 0 ]; then echo "ALL PASS"; else echo "$FAILS FAILED"; exit 1; fi
