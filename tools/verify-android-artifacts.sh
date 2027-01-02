#!/bin/sh
# Verifies that a directory of Android dry-run artifacts matches a release tag:
# exact expected APKs and notes, release keystore certificate SHA-256 on both
# APKs (never a debug/preview key), expected per-ABI native libraries with no
# cross-ABI leaks, and matching SHA-256 checksums in notes.md.
#
# usage: tools/verify-android-artifacts.sh <tag> <artifact-dir> <expected-cert-sha256> <apksigner>
set -eu

tag="${1:?usage: verify-android-artifacts.sh <tag> <artifact-dir> <expected-cert-sha256> <apksigner>}"
dir="${2:?usage: verify-android-artifacts.sh <tag> <artifact-dir> <expected-cert-sha256> <apksigner>}"
expected_cert=$(printf '%s' "${3:?missing expected cert sha256}" | tr -d ':' | tr '[:upper:]' '[:lower:]')
apksigner="${4:?missing apksigner path}"

version="${tag#android-v}"
if [ "$version" = "$tag" ]; then
    echo "Android release tag must start with android-v (got $tag)" >&2
    exit 1
fi

arm64_apk="Unabridged-$version-android-arm64.apk"
armv7_apk="Unabridged-$version-android-armv7.apk"

expected=$(printf '%s\n' "$arm64_apk" "$armv7_apk" "notes.md" | sort)
actual=$(find "$dir" -maxdepth 1 -type f -exec basename {} \; | sort)
if [ "$actual" != "$expected" ]; then
    echo "Android artifact file list mismatch for $tag" >&2
    echo "Expected:" >&2
    printf '%s\n' "$expected" >&2
    echo "Actual:" >&2
    printf '%s\n' "$actual" >&2
    exit 1
fi

for f in $expected; do
    if [ ! -s "$dir/$f" ]; then
        echo "Android artifact file is empty: $f" >&2
        exit 1
    fi
done

for pair in "arm64-v8a:arm64" "armeabi-v7a:armv7"; do
    abi="${pair%%:*}"
    arch="${pair##*:}"
    apk="$dir/Unabridged-$version-android-$arch.apk"

    cert_out=$("$apksigner" verify --print-certs "$apk")
    actual_certs=$(printf '%s\n' "$cert_out" \
        | awk '/certificate SHA-256 digest:/ {sub(/^.*certificate SHA-256 digest:[[:space:]]*/, ""); gsub(/[:[:space:]]/, ""); print tolower($0)}' \
        | sort -u)
    if [ "$actual_certs" != "$expected_cert" ]; then
        echo "Signing certificate mismatch for $(basename "$apk"): got '${actual_certs:-none}', expected '$expected_cert'" >&2
        exit 1
    fi

    unzip -l "$apk" | grep -q "lib/$abi/libaudible_android.so"
    unzip -l "$apk" | grep -q "lib/$abi/libaudiobookshelf.so"
    unzip -l "$apk" | grep -q "lib/$abi/libreadalong.so"
    unzip -l "$apk" | grep -q "lib/$abi/libspeech.so"
    if [ "$abi" = "arm64-v8a" ]; then
        unzip -l "$apk" | grep -q "lib/$abi/libreadalong-dotprod.so"
    fi
    other_so=$(unzip -l "$apk" | awk '/\.so$/ {print $4}' | grep -v "^lib/$abi/" || true)
    if [ -n "$other_so" ]; then
        echo "Unexpected cross-ABI native library in $arch APK: $other_so" >&2
        exit 1
    fi

    if command -v sha256sum >/dev/null 2>&1; then
        sum=$(sha256sum "$apk" | cut -d' ' -f1)
    else
        sum=$(shasum -a 256 "$apk" | cut -d' ' -f1)
    fi
    if ! grep -Fq "\`$(basename "$apk")\`: \`$sum\`" "$dir/notes.md"; then
        echo "notes.md missing expected SHA-256 ($sum) for $(basename "$apk")" >&2
        exit 1
    fi
done

echo "Verified Android APKs, release certificate, ABIs, and checksums for $tag."
