#!/bin/sh
# Installs or updates Unabridged on macOS or Linux:
#
#   curl -fsSL https://github.com/hk-vk/unabridged/releases/latest/download/install.sh | sh
#
# macOS: the latest zip into /Applications. Linux: the latest tarball into
# ~/.local/unabridged.app, with `unabridged` in ~/.local/bin and a menu
# entry. Everything runs inside main, so a cut-off download runs nothing.
set -eu

repo="hk-vk/unabridged"

main() {
    tmp="$(mktemp -d "${TMPDIR:-/tmp}/unabridged-XXXXXX")"
    trap 'rm -rf "$tmp"' EXIT
    [ -n "${UNABRIDGED_BUNDLE:-}" ] || command -v curl >/dev/null ||
        fail "curl is needed to download Unabridged."
    case "$(uname -s)" in
        Darwin) macos ;;
        Linux) linux ;;
        *) fail "Unabridged is for macOS, Linux and Windows. On Windows, see the README." ;;
    esac
}

fail() {
    echo "Error: $*" >&2
    exit 1
}

# The download URL of the latest release's asset whose name matches $1.
latest() {
    url="$(curl -fsSL "https://api.github.com/repos/$repo/releases/latest" |
        sed -n 's/.*"browser_download_url": *"\([^"]*\)".*/\1/p' |
        grep -E "/$1\$" | head -1)" || true
    [ -n "$url" ] || fail "no download for this computer in the latest release."
    echo "$url"
}

fetch() {
    echo "Downloading $(basename "$1")"
    curl -fL --progress-bar -o "$2" "$1"
}

macos() {
    fetch "$(latest 'Unabridged-[0-9.]+\.zip')" "$tmp/Unabridged.zip"
    ditto -x -k "$tmp/Unabridged.zip" "$tmp"
    if pgrep -xq Unabridged; then
        echo "Quitting Unabridged to update it"
        osascript -e 'quit app "Unabridged"' || true
        sleep 2
    fi
    rm -rf /Applications/Unabridged.app
    ditto "$tmp/Unabridged.app" /Applications/Unabridged.app
    # Not notarized: clear the download flag, as Homebrew does for the cask,
    # so Gatekeeper doesn't block the first launch.
    xattr -dr com.apple.quarantine /Applications/Unabridged.app 2>/dev/null || true
    echo "Unabridged is in Applications."
    open -a /Applications/Unabridged.app
}

linux() {
    arch="$(uname -m)"
    # UNABRIDGED_BUNDLE installs a tarball already on this computer.
    if [ -n "${UNABRIDGED_BUNDLE:-}" ]; then
        cp "$UNABRIDGED_BUNDLE" "$tmp/unabridged.tar.gz"
    else
        fetch "$(latest "Unabridged-[0-9.]+-linux-$arch\\.tar\\.gz")" "$tmp/unabridged.tar.gz"
    fi
    app="$HOME/.local/unabridged.app"
    rm -rf "$app"
    mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
    tar -xzf "$tmp/unabridged.tar.gz" -C "$HOME/.local"
    ln -sf "$app/bin/unabridged" "$HOME/.local/bin/unabridged"
    sed -e "s|^Exec=unabridged|Exec=$app/bin/unabridged|" \
        -e "s|^Icon=unabridged|Icon=$app/share/icons/hicolor/1024x1024/apps/unabridged.png|" \
        "$app/share/applications/unabridged.desktop" \
        >"$HOME/.local/share/applications/unabridged.desktop"
    command -v update-desktop-database >/dev/null &&
        update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true

    missing="$(ldd "$app/bin/unabridged" 2>/dev/null | sed -n 's/^[[:space:]]*\(.*\) => not found$/\1/p')"
    if [ -n "$missing" ]; then
        echo "Warning: these libraries are missing, and Unabridged won't start without them:"
        echo "$missing" | sed 's/^/  /'
    fi
    # Audible books are AAC: GStreamer plays them with its libav plugin.
    if ! command -v gst-inspect-1.0 >/dev/null || ! gst-inspect-1.0 avdec_aac >/dev/null 2>&1; then
        echo "Warning: GStreamer can't play AAC here. Install its plugins, for example:"
        echo "  Debian/Ubuntu: sudo apt install gstreamer1.0-plugins-good gstreamer1.0-libav"
        echo "  Fedora:        sudo dnf install gstreamer1-plugins-good gstreamer1-plugin-libav"
        echo "  Arch:          sudo pacman -S gst-plugins-good gst-libav"
    fi

    echo "Unabridged is installed. Open it from your apps menu, or run 'unabridged'."
    case ":$PATH:" in
        *":$HOME/.local/bin:"*) ;;
        *) echo "To run it from a terminal, add ~/.local/bin to your PATH." ;;
    esac
}

main "$@"
