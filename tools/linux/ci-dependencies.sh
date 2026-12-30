#!/bin/sh
# Installs what building Unabridged needs on GitHub's Ubuntu runners, for the
# release and CI workflows alike, and any other packages named as arguments.
#
# Keeps the downloaded packages in ~/.cache/unabridged-debs, which the
# workflows cache, and installs from there without the network when it can.
set -eu
debs="$HOME/.cache/unabridged-debs"
set -- "$@" \
    build-essential clang pkg-config cmake libssl-dev libfontconfig-dev \
    libwayland-dev wayland-protocols libxkbcommon-dev libxkbcommon-x11-dev \
    libxcb1-dev libxcb-xkb-dev libxcb-render0-dev libxcb-shape0-dev \
    libxcb-xfixes0-dev libasound2-dev libdbus-1-dev libzstd-dev \
    libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libvulkan-dev

# The runner image's LLVM libunwind-14-dev blocks libunwind-dev, which
# libgstreamer1.0-dev needs.
sudo apt-get remove -y libunwind-14-dev || true

if ls "$debs"/*.deb >/dev/null 2>&1; then
    if sudo apt-get install -y --no-install-recommends "$debs"/*.deb &&
        dpkg -s "$@" >/dev/null; then
        exit 0
    fi
    echo "The cached packages don't fit this runner, so downloading them."
    rm -rf "$debs"/*
fi

mkdir -p "$debs/partial"
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
    -o Dir::Cache::archives="$debs" -o APT::Keep-Downloaded-Packages=true "$@"
# apt leaves these owned by root, where the cache can't read them.
sudo rm -rf "$debs/partial" "$debs/lock"
sudo chown -R "$(id -u)" "$debs"
