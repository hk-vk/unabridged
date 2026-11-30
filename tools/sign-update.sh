#!/bin/sh
# Writes <file>.sig: the file's Ed25519 signature, base64, made with the
# Sparkle update key in $SPARKLE_PRIVATE_KEY (base64; its first 32 bytes are
# the seed). The Windows and Linux updaters check it against
# assets/macos/sparkle-public-key.txt before installing anything.
#
#   SPARKLE_PRIVATE_KEY=... tools/sign-update.sh dist/Unabridged-0.3.3-windows-x64-setup.exe
set -eu
cd "$(dirname "$0")/.."
file="${1:?usage: sign-update.sh <file>}"
: "${SPARKLE_PRIVATE_KEY:?SPARKLE_PRIVATE_KEY is not set}"
key="$(mktemp)"
trap 'rm -f "$key"' EXIT
# PKCS#8 wrapping of a raw Ed25519 seed, so openssl can sign with it.
{
    printf '302e020100300506032b657004220420' | xxd -r -p
    printf '%s' "$SPARKLE_PRIVATE_KEY" | base64 -d | head -c 32
} >"$key"
public="$(openssl pkey -inform DER -in "$key" -pubout -outform DER | tail -c 32 | base64)"
if [ "$public" != "$(tr -d '\n' <assets/macos/sparkle-public-key.txt)" ]; then
    echo "SPARKLE_PRIVATE_KEY doesn't match assets/macos/sparkle-public-key.txt" >&2
    exit 1
fi
openssl pkeyutl -sign -rawin -keyform DER -inkey "$key" -in "$file" | base64 | tr -d '\n' >"$file.sig"
echo "$file.sig"
