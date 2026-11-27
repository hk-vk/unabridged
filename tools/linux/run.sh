#!/bin/sh
# Run the app inside Docker against a virtual X display, with software
# Vulkan. This is not a substitute for a real Linux desktop — fonts, input
# methods, compositing and audio routing are all approximations — but it
# smokes out windowing and startup failures without a VM.
#
# usage: tools/linux/run.sh [extra cargo run args]
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
image=unabridged-linux

docker build -q -t "$image" -f "$root/tools/linux/Dockerfile" "$root" >&2

exec docker run --rm -it \
    -v "$root:/work" \
    -v unabridged-linux-registry:/root/.cargo/registry \
    -v unabridged-linux-target:/target \
    -e CARGO_TARGET_DIR=/target \
    -e RUSTFLAGS="-C link-arg=-fuse-ld=mold" \
    "$image" sh -c '
        Xvfb :99 -screen 0 1400x900x24 >/dev/null 2>&1 &
        export DISPLAY=:99 XDG_RUNTIME_DIR=/tmp/xdg
        mkdir -p "$XDG_RUNTIME_DIR"
        dbus-launch --sh-syntax > /tmp/dbus.env
        . /tmp/dbus.env
        export DBUS_SESSION_BUS_ADDRESS
        cargo run -p better-audible "$@"
    ' -- "$@"
