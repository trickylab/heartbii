#!/bin/bash
# Builds target/heartbii.app: a menu bar app with no Dock icon, signed ad hoc for this Mac only.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release

app=target/heartbii.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/release/heartbii "$app/Contents/MacOS/heartbii"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>heartbii</string>
	<key>CFBundleIdentifier</key><string>lab.tricky.heartbii</string>
	<key>CFBundleExecutable</key><string>heartbii</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>0.1.0</string>
	<key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
echo "$app"
