#!/bin/sh
# Packs a release build into dist/Unabridged-<version>-linux-<arch>.tar.gz,
# laid out the way Zed ships Linux: unabridged.app/bin, share/applications,
# share/icons. tools/install.sh unpacks it into ~/.local.
#
#   cargo build --release -p better-audible && tools/linux/bundle.sh 0.3.2
set -eu
cd "$(dirname "$0")/../.."
version="${1:?usage: bundle.sh <version>}"
arch="$(uname -m)"
app=dist/unabridged.app
rm -rf "$app"
mkdir -p "$app/bin" "$app/share/applications" "$app/share/icons/hicolor/1024x1024/apps" \
    "$app/share/doc/unabridged"
install -m755 target/release/better-audible "$app/bin/unabridged"
strip "$app/bin/unabridged"
install -m644 assets/linux/unabridged.desktop "$app/share/applications/unabridged.desktop"
install -m644 assets/macos/AppIcon.png "$app/share/icons/hicolor/1024x1024/apps/unabridged.png"
install -m644 LICENSE THIRD-PARTY.md "$app/share/doc/unabridged/"
install -m644 crates/tinyasr/LICENSE "$app/share/doc/unabridged/TinyASR-LICENSE"
install -m644 crates/speech/assets/SILERO-LICENSE "$app/share/doc/unabridged/Silero-LICENSE"
archive="dist/Unabridged-$version-linux-$arch.tar.gz"
tar -C dist -czf "$archive" unabridged.app
echo "$archive"
