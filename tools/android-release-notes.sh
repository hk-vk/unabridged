#!/bin/sh
# Prints the GitHub release notes for an Android tag (android-v<version>):
# its section from android/app/src/main/assets/whats_new.md, install steps,
# APK SHA-256, and commits since the previous android-v* tag.
#
# usage: tools/android-release-notes.sh android-v0.1.0 [path/to/Unabridged-0.1.0-android-arm64.apk]
set -eu

tag=${1:?usage: tools/android-release-notes.sh android-v<version> [apk]}
apk=${2:-}
version=${tag#android-v}
if [ "$version" = "$tag" ]; then
    echo "error: Android release tags must start with android-v (got $tag)" >&2
    exit 1
fi

root=$(git rev-parse --show-toplevel)
repo_url=https://github.com/hk-vk/unabridged
changelog="$root/android/app/src/main/assets/whats_new.md"

notes=$(awk -v v="## $version" '$0 == v { on = 1; next } /^## / { on = 0 } on' "$changelog")
if [ -z "$(printf '%s' "$notes" | tr -d '[:space:]')" ]; then
    echo "error: android/app/src/main/assets/whats_new.md has no section for $version" >&2
    exit 1
fi
previous=$(git describe --tags --abbrev=0 --match 'android-v*' "$tag^" 2>/dev/null || true)

printf '%s\n\n' "$(printf '%s\n' "$notes" | sed -e '/./,$!d')"
cat <<NOTES
## Install on Android

Download **Unabridged-$version-android-arm64.apk** below on your phone (Android 8.0 or later, arm64) and open it to install.

- First time installing: Android asks once to allow installing apps from your browser or Files app.
- Updating from an earlier Unabridged release: open **Settings** inside Unabridged to download and install the update in-app, keeping your library, downloads and reading places.
NOTES
if [ -n "$apk" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
        sum=$(sha256sum "$apk" | cut -d' ' -f1)
    else
        sum=$(shasum -a 256 "$apk" | cut -d' ' -f1)
    fi
    printf '\nSHA-256: `%s`\n' "$sum"
fi
if [ -n "$previous" ]; then
    commits=$(git log --no-merges --reverse --format='- %s (%h)' "$previous..$tag" -- android crates)
    if [ -n "$commits" ]; then
        printf '\n## Commits\n\n%s\n' "$commits"
        printf '\nFull list of changes: %s/compare/%s...%s\n' "$repo_url" "$previous" "$tag"
    fi
fi
