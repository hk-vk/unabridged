#!/bin/sh
# Prints the GitHub release notes for an Android tag (android-v<version>):
# its section from android/app/src/main/assets/whats_new.md, install steps,
# APK SHA-256 checksums, and commits since the previous android-v* tag.
#
# usage: tools/android-release-notes.sh android-v0.1.0 [apk1 apk2 ...]
set -eu

tag=${1:?usage: tools/android-release-notes.sh android-v<version> [apk ...]}
shift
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
# The app shows a bold title and plain text for each change, and its tests insist
# on it. Checked here too, so a release stops in seconds instead of minutes.
bad=$(printf '%s\n' "$notes" | grep '^- ' | grep -vE '^- \*\*[^*]+\*\* +[^* ]' || true)
bad="$bad$(printf '%s\n' "$notes" | grep -E '^- \*\*[^*]+\*\*.*\*\*' || true)"
if [ -n "$bad" ]; then
    printf 'error: each change needs one bold title, then text without bold:\n%s\n' "$bad" >&2
    exit 1
fi
previous=$(git describe --tags --abbrev=0 --match 'android-v*' "$tag^" 2>/dev/null || true)

printf '%s\n\n' "$(printf '%s\n' "$notes" | sed -e '/./,$!d')"
cat <<NOTES
## Install on Android

Download the APK for your phone (Android 8.0 or later) and open it to install:

- **Most phones (64-bit):** \`Unabridged-$version-android-arm64.apk\`
- **Older 32-bit phones:** \`Unabridged-$version-android-armv7.apk\`

- First time installing: Android asks once to allow installing apps from your browser or Files app.
- Updating from an earlier Unabridged release: open **Settings** inside Unabridged to download and install the update in-app — it picks the right build for your phone and keeps your library, downloads and reading places.
NOTES
if [ "$#" -gt 0 ]; then
    printf '\n## Checksums (SHA-256)\n\n'
    for apk in "$@"; do
        [ -f "$apk" ] || continue
        if command -v sha256sum >/dev/null 2>&1; then
            sum=$(sha256sum "$apk" | cut -d' ' -f1)
        else
            sum=$(shasum -a 256 "$apk" | cut -d' ' -f1)
        fi
        printf -- '- `%s`: `%s`\n' "$(basename "$apk")" "$sum"
    done
fi
if [ -n "$previous" ]; then
    commits=$(git log --no-merges --reverse --format='- %s (%h)' "$previous..$tag" -- android crates)
    if [ -n "$commits" ]; then
        printf '\n## Commits\n\n%s\n' "$commits"
        printf '\nFull list of changes: %s/compare/%s...%s\n' "$repo_url" "$previous" "$tag"
    fi
fi
