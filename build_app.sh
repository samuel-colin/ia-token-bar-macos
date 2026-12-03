#!/bin/zsh
# Compile en release et assemble build/TokenBar.app (app de barre de menus).
set -euo pipefail
cd "$(dirname "$0")"

APP="build/TokenBar.app"
cargo build --release

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/tokenbar "$APP/Contents/MacOS/TokenBar"
# Icône (régénérable via scripts/icon.sh à partir de assets/icon.svg).
cp assets/TokenBar.icns "$APP/Contents/Resources/TokenBar.icns"

cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>TokenBar</string>
  <key>CFBundleDisplayName</key><string>TokenBar</string>
  <key>CFBundleIdentifier</key><string>dev.tokenbar.rs</string>
  <key>CFBundleExecutable</key><string>TokenBar</string>
  <key>CFBundleIconFile</key><string>TokenBar</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <!-- Pas d'icône dans le Dock -->
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Signature ad hoc pour que Gatekeeper accepte le lancement local.
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true

echo "✅ $APP"
echo "   open \"$APP\"   — ou copiez-la dans /Applications"
