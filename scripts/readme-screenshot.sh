#!/usr/bin/env bash
# Render docs/screenshot.png: the popover UI (app/ui) with the demo data in
# docs/screenshot/mock.js, in headless Google Chrome. No real jobs are shown.
#
# Usage:   scripts/readme-screenshot.sh
# Exit:    0 done, 1 render failed, 2 Chrome not found
# Env:     CHROME  path to the Chrome binary
set -euo pipefail
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
[ -x "$CHROME" ] || { echo "Chrome not found: $CHROME" >&2; exit 2; }
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
cp "$ROOT/app/ui/app.js" "$ROOT/app/ui/style.css" "$ROOT/docs/screenshot/mock.js" "$TMP/"
sed -e 's#<link rel="stylesheet" href="style.css">#&<style>html,body{width:380px;overflow:hidden}</style>#' \
    -e 's#<script src="app.js"></script>#<script src="mock.js"></script><script src="app.js"></script>#' \
    "$ROOT/app/ui/index.html" > "$TMP/index.html"
"$CHROME" --headless=new --disable-gpu --user-data-dir="$TMP/profile" --hide-scrollbars \
  --force-device-scale-factor=2 --window-size=380,580 \
  --screenshot="$ROOT/docs/screenshot.png" "file://$TMP/index.html" >/dev/null 2>&1
[ -s "$ROOT/docs/screenshot.png" ] || exit 1
echo "wrote docs/screenshot.png"
