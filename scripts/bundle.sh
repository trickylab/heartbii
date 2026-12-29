#!/bin/bash
# Usage: scripts/bundle.sh [rust target]
# Builds target/heartbii.app: a menu bar app with no Dock icon, signed ad hoc, not notarized.
set -euo pipefail
cd "$(dirname "$0")/.."

target=${1:-}
# One minimum for both processors: the default for Intel is older.
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --locked ${target:+--target "$target"}
version=$(cargo pkgid)
version=${version##*[#@]}

app=target/heartbii.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "target/${target:+$target/}release/heartbii" "$app/Contents/MacOS/heartbii"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>heartbii</string>
	<key>CFBundleIdentifier</key><string>lab.tricky.heartbii</string>
	<key>CFBundleExecutable</key><string>heartbii</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>$version</string>
	<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
	<key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
echo "$app"
