#!/usr/bin/env bash
# Turns a built ClaudeSwitcher binary into ClaudeSwitcher.app, with the logo
# as its icon, and signs it ad hoc so macOS will run it on Apple silicon.
#
#   scripts/package-macos.sh <binary> [out-dir]
#
# Used by the release workflow; works on any Mac with Xcode's command-line
# tools (sips, iconutil, codesign).
set -euo pipefail

BIN="${1:?path to the ClaudeSwitcher binary}"
OUT="${2:-dist}"
HERE="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="$(grep -m1 '^version' "$HERE/Cargo.toml" | cut -d'"' -f2)"
APP="$OUT/ClaudeSwitcher.app"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/ClaudeSwitcher"
chmod +x "$APP/Contents/MacOS/ClaudeSwitcher"

# The icon: every size macOS asks for, from the 1024 px render of the logo.
ICONSET="$(mktemp -d)/icon.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z "$s" "$s" "$HERE/assets/icon-1024.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z "$d" "$d" "$HERE/assets/icon-1024.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/icon.icns"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>ClaudeSwitcher</string>
  <key>CFBundleDisplayName</key>
  <string>ClaudeSwitcher</string>
  <key>CFBundleIdentifier</key>
  <string>com.jpcsousa12.claudeswitcher</string>
  <key>CFBundleExecutable</key>
  <string>ClaudeSwitcher</string>
  <key>CFBundleIconFile</key>
  <string>icon</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSHumanReadableCopyright</key>
  <string>Copyright © 2026 João Sousa. PolyForm Noncommercial 1.0.0.</string>
</dict>
</plist>
EOF

# Ad-hoc signature: no developer certificate is involved, but without any
# signature at all Apple silicon refuses to start the programme.
codesign --force --deep --sign - "$APP"
codesign --verify --verbose=2 "$APP"
echo "built $APP ($VERSION)"
