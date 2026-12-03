#!/usr/bin/env bash
# Génère assets/TokenBar.icns à partir de assets/icon.svg (Chrome headless + iconutil).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

printf '<html><body style="margin:0"><img src="%s" width="1024" height="1024"></body></html>' \
  "file://$ROOT/assets/icon.svg" > "$TMP/icon.html"
"$CHROME" --headless --disable-gpu --hide-scrollbars --default-background-color=00000000 \
  --window-size=1024,1024 --screenshot="$TMP/icon_1024.png" "file://$TMP/icon.html" >/dev/null 2>&1

SET="$TMP/TokenBar.iconset"
mkdir -p "$SET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$TMP/icon_1024.png" --out "$SET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$TMP/icon_1024.png" --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o "$ROOT/assets/TokenBar.icns"
cp "$TMP/icon_1024.png" "$ROOT/assets/icon.png"
echo "$ROOT/assets/TokenBar.icns"
