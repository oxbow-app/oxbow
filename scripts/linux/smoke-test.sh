#!/usr/bin/env bash
# Starts a built AppImage on a virtual display and checks what can be checked without a person: the app stays up,
# its MCP bridge lands on a stable path, and an agent reaches the app through it, open or closed. Leaves a screenshot
# in tmp/linux/. From the host:
#   scripts/linux/run.sh dbus-run-session -- scripts/linux/smoke-test.sh <file.AppImage>
set -euo pipefail

# A copy without the AppImage magic bytes in its ELF header, which stop it from running under emulation.
appimage=/tmp/Oxbow.AppImage
cp "$1" "$appimage"
printf '\0\0\0' | dd of="$appimage" bs=1 seek=8 conv=notrunc 2>/dev/null
data_dir="$HOME/.local/share/dev.oxbow.desktop"
bridge="$data_dir/bin/oxbow-mcp"
screenshot="tmp/linux/smoke-$(uname -m).png"
initialize='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke-test","version":"1"}}}'

wait_for() {
  local description="$1" tries="$2"
  shift 2
  for _ in $(seq "$tries"); do
    if "$@" >/dev/null 2>&1; then
      echo "ok: $description"
      return 0
    fi
    sleep 1
  done
  echo "FAILED: $description" >&2
  return 1
}

# Keeps stdin open until the reply had time to arrive, as an agent does. The bridge is stopped by the timeout, so
# only its output says how it went.
handshake() {
  local reply
  reply="$({ echo "$initialize"; sleep 20; } | timeout --foreground 20 "$bridge" --socket "$data_dir/mcp.sock" || true)"
  echo "$reply" | grep -q '"serverInfo"' || { echo "FAILED: no handshake; the bridge said: $reply" >&2; return 1; }
}

export DISPLAY=:99 WEBKIT_DISABLE_COMPOSITING_MODE=1
Xvfb :99 -screen 0 1280x800x24 &
mkdir -p "$HOME/.local/share/keyrings" "$HOME/.cache"
echo -n smoke | gnome-keyring-daemon --unlock --replace --daemonize --components=secrets >/dev/null 2>&1
echo -n value | secret-tool store --label=smoke oxbow smoke
[ "$(secret-tool lookup oxbow smoke)" = value ]
echo "ok: Secret Service answers"

chmod +x "$appimage"
"$appimage" >/tmp/oxbow.log 2>&1 &

wait_for "the app is running" 30 pgrep -x Oxbow
wait_for "the bridge is on a stable path" 30 test -x "$bridge"
wait_for "the link to the AppImage is next to it" 5 test -f "$data_dir/bin/Oxbow"
[ "$(readlink "$data_dir/bin/Oxbow")" = "$appimage" ]
echo "ok: the link points to the AppImage"
wait_for "the socket is listening" 15 test -S "$data_dir/mcp.sock"

sleep 15
mkdir -p "$(dirname "$screenshot")"
import -window root "$screenshot"
echo "screenshot: $screenshot"
pgrep -x Oxbow >/dev/null
echo "ok: the app is still running"

handshake
echo "ok: handshake through the bridge with the app open"

pkill -x Oxbow
wait_for "the app closed" 15 sh -c '! pgrep -x Oxbow'
handshake
echo "ok: the bridge opened the closed app and got a handshake"
pgrep -x Oxbow >/dev/null
echo "ok: the app it opened stays up"

# An agent in a terminal: the app must not depend on that terminal. Its login shell is interactive, and one in a
# background process group of the terminal stops itself and the whole group.
pkill -x Oxbow
wait_for "the app closed" 15 sh -c '! pgrep -x Oxbow'
export -f handshake
export initialize bridge data_dir
SHELL=/bin/bash script -qec 'bash -c handshake' /dev/null
echo "ok: the bridge opened the closed app from a terminal and got a handshake"
pkill -x Oxbow || true
