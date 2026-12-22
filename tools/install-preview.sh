#!/bin/sh
# Install "Unabridged Preview" in ~/Applications: a second copy of the app with
# unreleased features on. It has its own bundle identifier and data folder, so
# it starts signed out and never touches the main app or its library.
#
# usage: tools/install-preview.sh
#
# FEATURES picks the Cargo features (default local-import).
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
name="Unabridged Preview"
app="$HOME/Applications/$name.app"
identity="Better Audible Local Signing"

# Shares the main build folder: a second one took 3 GB. Cargo rebuilds the app
# when the data folder changes, and install-app.sh always builds first.
UNABRIDGED_DATA_FOLDER="$name" cargo build \
    --manifest-path "$root/Cargo.toml" -p better-audible \
    --features "${FEATURES:-local-import}"

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
plist="$app/Contents/Info.plist"
cp "$root/assets/macos/Info.plist" "$plist"
/usr/libexec/PlistBuddy \
    -c "Set :CFBundleDisplayName $name" \
    -c "Set :CFBundleName $name" \
    -c "Set :CFBundleIdentifier engineering.better-audible.local-files" "$plist"
cp "$root/assets/macos/AppIcon.icns" "$root/assets/macos/AppIcon-light.icns" \
    "$app/Contents/Resources/"
cp "$root/target/debug/better-audible" "$app/Contents/MacOS/better-audible.new"
mv -f "$app/Contents/MacOS/better-audible.new" "$app/Contents/MacOS/better-audible"
if [ -f "$root/target/debug/ba-transcribe" ]; then
    cp "$root/target/debug/ba-transcribe" "$app/Contents/MacOS/ba-transcribe"
fi
if security find-certificate -c "$identity" >/dev/null 2>&1; then
    codesign --force --deep --sign "$identity" "$app"
else
    codesign --force --deep --sign - "$app"
fi
codesign --verify "$app"
echo "Installed $app"
