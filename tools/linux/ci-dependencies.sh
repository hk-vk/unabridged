#!/bin/sh
# Installs what building Unabridged needs on GitHub's Ubuntu runners, for the
# release and CI workflows alike.
set -eu
sudo apt-get update
# The runner image's LLVM libunwind-14-dev blocks libunwind-dev, which
# libgstreamer1.0-dev needs.
sudo apt-get remove -y libunwind-14-dev || true
sudo apt-get install -y --no-install-recommends \
    build-essential clang pkg-config cmake libssl-dev libfontconfig-dev \
    libwayland-dev wayland-protocols libxkbcommon-dev libxkbcommon-x11-dev \
    libxcb1-dev libxcb-xkb-dev libxcb-render0-dev libxcb-shape0-dev \
    libxcb-xfixes0-dev libasound2-dev libdbus-1-dev libzstd-dev \
    libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libvulkan-dev
