#!/usr/bin/env bash
# Start the macbgapps menu bar app at login.
#
# Builds the app in release mode, copies the binary to
#   ~/Library/Application Support/macbgapps/bin/macbgapps-app
# and loads the LaunchAgent com.macbgapps.app (RunAtLoad). The agent
# restarts the app after a crash, but not after "Quit macbgapps".
# Run it again after a code change to install the new build.
#
# Usage:   scripts/install-login.sh              install or update, start now
#          scripts/install-login.sh --uninstall  stop, remove the agent and the binary
# Exit:    0 done, 1 a step failed, 2 usage error
set -euo pipefail

LABEL=com.macbgapps.app
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="$HOME/Library/Application Support/macbgapps/bin"
BIN="$BIN_DIR/macbgapps-app"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
TARGET="gui/$(id -u)/$LABEL"

case "${1:-}" in
  -h|--help) sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  --uninstall)
    launchctl bootout "$TARGET" 2>/dev/null || true
    rm -f "$PLIST" "$BIN"
    echo "removed $LABEL"
    exit 0 ;;
  "") ;;
  *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
esac

(cd "$ROOT" && cargo build -q --release -p macbgapps-app)
launchctl bootout "$TARGET" 2>/dev/null || true
# bootout can return before the old app is gone, and then bootstrap fails with error 5.
for _ in $(seq 50); do
  launchctl print "$TARGET" >/dev/null 2>&1 || break
  sleep 0.2
done
mkdir -p "$BIN_DIR" "$(dirname "$PLIST")"
# A new file, not new content in the old one: macOS remembers the code signature of a file that
# ran, and stops a binary that was overwritten in place.
cp "$ROOT/target/release/macbgapps-app" "$BIN.new"
mv -f "$BIN.new" "$BIN"

cat >"$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key><array><string>$BIN</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Interactive</string>
  <key>LimitLoadToSessionType</key><string>Aqua</string>
</dict>
</plist>
EOF
plutil -lint -s "$PLIST"
launchctl enable "$TARGET"
launchctl bootstrap "gui/$(id -u)" "$PLIST"
echo "installed $LABEL -> $BIN"
