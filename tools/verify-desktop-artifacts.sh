#!/bin/sh
# Verifies that a directory of desktop dry-run artifacts matches a release tag
# completely: version files, expected assets (with no stray files), appcast URL
# and size, notes.md SHA-256, and Ed25519 update signatures.
#
# usage: tools/verify-desktop-artifacts.sh <tag> <owner/repo> <artifact-dir>
set -eu

tag="${1:?usage: verify-desktop-artifacts.sh <tag> <owner/repo> <artifact-dir>}"
repo="${2:?usage: verify-desktop-artifacts.sh <tag> <owner/repo> <artifact-dir>}"
dir="${3:?usage: verify-desktop-artifacts.sh <tag> <owner/repo> <artifact-dir>}"
version="${tag#v}"
if [ "$version" = "$tag" ]; then
    echo "Desktop release tag must start with v (got $tag)" >&2
    exit 1
fi

root=$(cd "$(dirname "$0")/.." && pwd)

# Check Cargo.toml and Info.plist still match the tag version.
python3 - "$root" "$version" "$tag" <<'PY'
import plistlib, re, sys
from pathlib import Path

root = Path(sys.argv[1])
version, tag = sys.argv[2], sys.argv[3]
cargo_text = (root / "Cargo.toml").read_text()
m = re.search(r'^version\s*=\s*"([^"]+)"', cargo_text, re.M)
cargo_ver = m.group(1) if m else ""
with (root / "assets/macos/Info.plist").open("rb") as f:
    plist_ver = plistlib.load(f).get("CFBundleShortVersionString", "")
if cargo_ver != version or plist_ver != version:
    sys.stderr.write(
        f"Info.plist says {plist_ver} and Cargo.toml says {cargo_ver}, but tag is {tag}\n"
    )
    sys.exit(1)
PY

# Verify exact expected files are present and non-empty, with no stray files.
zip_file="Unabridged-$version.zip"
win_zip="Unabridged-$version-windows-x64.zip"
win_exe="Unabridged-$version-windows-x64-setup.exe"
win_sig="$win_exe.sig"
linux_tar="Unabridged-$version-linux-x86_64.tar.gz"
linux_sig="$linux_tar.sig"

expected=$(printf '%s\n' \
    "$zip_file" \
    "appcast.xml" \
    "notes.md" \
    "$win_zip" \
    "$win_exe" \
    "$win_sig" \
    "install.ps1" \
    "$linux_tar" \
    "$linux_sig" \
    "install.sh" | sort)

actual=$(find "$dir" -maxdepth 1 -type f -exec basename {} \; | sort)
if [ "$actual" != "$expected" ]; then
    echo "Artifact file list mismatch for $tag" >&2
    echo "Expected:" >&2
    printf '%s\n' "$expected" >&2
    echo "Actual:" >&2
    printf '%s\n' "$actual" >&2
    exit 1
fi

for f in $expected; do
    if [ ! -s "$dir/$f" ]; then
        echo "Artifact file is empty: $f" >&2
        exit 1
    fi
done

# Verify notes.md matches the macOS zip SHA-256.
if command -v sha256sum >/dev/null 2>&1; then
    zip_sha=$(sha256sum "$dir/$zip_file" | cut -d' ' -f1)
else
    zip_sha=$(shasum -a 256 "$dir/$zip_file" | cut -d' ' -f1)
fi
if ! grep -Fq "SHA-256: \`$zip_sha\`" "$dir/notes.md"; then
    echo "notes.md does not contain expected SHA-256 ($zip_sha) for $zip_file" >&2
    exit 1
fi

# Verify appcast.xml URL, version, byte length, and extract its Ed25519 signature.
sparkle_sig=$(python3 - "$dir/appcast.xml" "$dir/$zip_file" "$repo" "$tag" "$version" <<'PY'
import os, sys, xml.etree.ElementTree as ET

appcast, zip_path, repo, tag, version = sys.argv[1:6]
ns = {"sparkle": "http://www.andymatuschak.org/xml-namespaces/sparkle"}
tree = ET.parse(appcast)
items = tree.findall("./channel/item")
if len(items) != 1:
    sys.stderr.write(f"Expected 1 item in appcast.xml, found {len(items)}\n")
    sys.exit(1)
item = items[0]
short_ver = item.findtext("sparkle:shortVersionString", default="", namespaces=ns)
if short_ver != version:
    sys.stderr.write(f"appcast.xml shortVersionString is {short_ver!r}, expected {version!r}\n")
    sys.exit(1)
enc = item.find("enclosure")
if enc is None:
    sys.stderr.write("appcast.xml missing enclosure\n")
    sys.exit(1)
expected_url = f"https://github.com/{repo}/releases/download/{tag}/Unabridged-{version}.zip"
if enc.attrib.get("url") != expected_url:
    sys.stderr.write(f"appcast.xml url is {enc.attrib.get('url')!r}, expected {expected_url!r}\n")
    sys.exit(1)
expected_len = str(os.path.getsize(zip_path))
if enc.attrib.get("length") != expected_len:
    sys.stderr.write(f"appcast.xml length is {enc.attrib.get('length')!r}, expected {expected_len!r}\n")
    sys.exit(1)
sig = enc.attrib.get(f"{{{ns['sparkle']}}}edSignature", "")
if not sig:
    sys.stderr.write("appcast.xml missing sparkle:edSignature\n")
    sys.exit(1)
print(sig)
PY
)

# Cryptographically verify Ed25519 signatures for macOS (appcast), Windows, and Linux.
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# SubjectPublicKeyInfo DER wrapper for a raw 32-byte Ed25519 public key.
{
    printf '302a300506032b6570032100' | xxd -r -p
    tr -d '[:space:]' <"$root/assets/macos/sparkle-public-key.txt" | base64 -d
} >"$tmp/pub.der"

verify_ed25519() {
    file="$1"
    sig_b64="$2"
    printf '%s' "$sig_b64" | tr -d '[:space:]' | base64 -d >"$tmp/sig.bin"
    if ! openssl pkeyutl -verify -rawin -pubin -keyform DER -inkey "$tmp/pub.der" \
        -sigfile "$tmp/sig.bin" -in "$file" >/dev/null 2>&1; then
        echo "Ed25519 signature verification failed for $(basename "$file")" >&2
        exit 1
    fi
}

verify_ed25519 "$dir/$zip_file" "$sparkle_sig"
verify_ed25519 "$dir/$win_exe" "$(cat "$dir/$win_sig")"
verify_ed25519 "$dir/$linux_tar" "$(cat "$dir/$linux_sig")"

echo "Verified all desktop artifacts and Ed25519 signatures for $tag."
