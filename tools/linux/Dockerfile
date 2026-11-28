# Linux build environment for compile checks and tests.
#
# Build:  docker build -t unabridged-linux -f tools/linux/Dockerfile .
# Check:  tools/linux/check.sh
#
# The GUI itself needs a real Linux session (a VM) to run; this environment
# compiles the workspace and runs the tests that don't need a display.
FROM ubuntu:24.04

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential clang pkg-config cmake git curl ca-certificates \
    libssl-dev libfontconfig-dev libwayland-dev wayland-protocols \
    libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libxcb-xkb-dev \
    libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libasound2-dev libdbus-1-dev libzstd-dev \
    libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
    gstreamer1.0-plugins-good gstreamer1.0-plugins-bad \
    gstreamer1.0-libav gstreamer1.0-tools ffmpeg \
    libvulkan-dev glslc \
    xvfb mesa-vulkan-drivers dbus-x11 fonts-dejavu \
    && rm -rf /var/lib/apt/lists/*

# rust-toolchain.toml pins the version; rustup reads it in the workdir.
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none --profile minimal
ENV PATH="/root/.cargo/bin:$PATH"

WORKDIR /work
