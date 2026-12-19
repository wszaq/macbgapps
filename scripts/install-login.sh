#!/usr/bin/env bash
# Start the macbgapps menu bar app at login.
#
# Builds the app in release mode, copies the binary to
#   ~/Library/Application Support/macbgapps/bin/macbgapps-app
# and loads the LaunchAgent com.aurora.macbgapps (RunAtLoad). The agent
# restarts the app after a crash, but not after "Quit macbgapps".
# Run it again after a code change to install the new build.
#
# Usage:   scripts/install-login.sh              install or update, start now
#          scripts/install-login.sh --uninstall  stop, remove the agent and the binary
# Exit:    0 done, 1 a step failed, 2 usage error
set -euo pipefail

LABEL=com.aurora.macbgapps
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="$HOME/Library/Application Support/macbgapps/bin"
BIN="$BIN_DIR/macbgapps-app"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
TARGET="gui/$(id -u)/$LABEL"

case "${1:-}" in
  -h|--help) sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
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
mkdir -p "$BIN_DIR" "$(dirname "$PLIST")"
cp "$ROOT/target/release/macbgapps-app" "$BIN"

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
