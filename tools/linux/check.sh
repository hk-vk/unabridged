#!/bin/sh
# Compile the workspace for Linux in Docker and run the tests that don't
# need a display. Cargo's registry and target directory are cached in
# volumes so only the first run is slow.
#
# usage: tools/linux/check.sh [cargo args, default: check --workspace]
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
image=unabridged-linux

# Cached layers make this a no-op on most runs; it keeps the image in
# step with the Dockerfile without any manual rebuild.
docker build -q -t "$image" -f "$root/tools/linux/Dockerfile" "$root" >&2

if [ $# -eq 0 ]; then
    set -- check --workspace
fi

exec docker run --rm \
    -v "$root:/work" \
    -v unabridged-linux-registry:/root/.cargo/registry \
    -v unabridged-linux-target:/target \
    -e CARGO_TARGET_DIR=/target \
    -e RUSTFLAGS="-C link-arg=-fuse-ld=mold" \
    "$image" cargo "$@"
