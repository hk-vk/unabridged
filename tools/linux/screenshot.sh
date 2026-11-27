#!/bin/sh
# Launch the app on a virtual display inside the Linux container and
# capture the screen. Usage: tools/linux/screenshot.sh out.png [click-x click-y]
# The optional click happens 7s in, the capture 2s later, so popovers show.
set -e
OUT="${1:-/tmp/linuxshot/screen.png}"
SCRIPT=$(mktemp /tmp/guishot.XXXXXX.sh)
cat > "$SCRIPT" <<INNER
export DEBIAN_FRONTEND=noninteractive
command -v xdotool >/dev/null 2>&1 || { apt-get update >/dev/null 2>&1; apt-get install -y xdotool >/dev/null 2>&1; }
export DISPLAY=:99 XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p /tmp/xdg && chmod 700 /tmp/xdg
Xvfb :99 -screen 0 1280x800x24 2>/dev/null &
sleep 1
dbus-launch --sh-syntax > /tmp/dbusenv 2>/dev/null && . /tmp/dbusenv
/target/debug/better-audible > /tmp/applog 2>&1 &
APP_PID=\$!
sleep 7
if [ -n "$2" ]; then xdotool mousemove "$2" "$3" click 1; sleep 2; fi
ffmpeg -y -f x11grab -video_size 1280x800 -i :99 -frames:v 1 /out/screen.png 2>/dev/null
kill \$APP_PID 2>/dev/null
cat /tmp/applog
INNER
mkdir -p "$(dirname "$OUT")"
docker run --rm -v "$PWD:/work" -v "$SCRIPT:/tmp/guishot.sh:ro" \
  -v unabridged-linux-registry:/root/.cargo/registry \
  -v unabridged-linux-target:/target \
  -v "$(cd "$(dirname "$OUT")" && pwd):/out" \
  -e CARGO_TARGET_DIR=/target unabridged-linux sh /tmp/guishot.sh
rm -f "$SCRIPT"
cp "$(dirname "$OUT")/screen.png" "$OUT" 2>/dev/null || mv "$(dirname "$OUT")/screen.png" "$OUT"
echo "Saved to $OUT"
