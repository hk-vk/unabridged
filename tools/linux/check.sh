#!/bin/sh
# Compile the workspace for Linux in Docker and run the tests that don't
# need a display. Cargo's registry and target directory are cached in
# volumes so only the first run is slow.
#
# usage: tools/linux/check.sh [cargo args, default: check --workspace]
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
image=unabridged-linux

if ! docker image inspect "$image" >/dev/null 2>&1; then
    docker build -t "$image" -f "$root/tools/linux/Dockerfile" "$root"
fi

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
