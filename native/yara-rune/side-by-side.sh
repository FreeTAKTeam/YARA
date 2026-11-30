#!/usr/bin/env bash
# The two YARA frontends side by side on ONE daemon and ONE profile: the Electron/Vue app (the
# shipping UI) and this native Rune/Dionysus client. Whatever you do in one shows up in the other.
#
#   bash side-by-side.sh            disposable profile in /tmp: starts the packaged Electron YARA
#                                   (its own daemon), then the native client on the same daemon
#   bash side-by-side.sh --mine     your running YARA (127.0.0.1:9337): starts only the native client
#   PROFILE=dir PORT=9450 bash side-by-side.sh   choose the disposable profile folder and port
#   ELECTRON_FLAGS=--ozone-platform=x11          extra Electron switches (here: force X11)
#
# Ctrl+C closes both. Your own YARA profile (~/.yara) is never touched in the disposable mode.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
(cd "$here" && cargo build --quiet)
native="$here/target/debug/yara-rune"

if [ "${1:-}" = "--mine" ]; then
  curl -sf http://127.0.0.1:9337/api/v1/app/info > /dev/null || { echo "YARA is not running on 127.0.0.1:9337: start it first" >&2; exit 1; }
  exec "$native" --daemon 127.0.0.1:9337
fi

electron="$repo/dist/linux-unpacked/yara-reticulum"
[ -x "$electron" ] || { echo "No packaged YARA at $electron: build it (npm run dist) or use --mine" >&2; exit 1; }
port=${PORT:-9450}
# Short path: the daemon's RPC socket lives in the profile and socket paths are limited to ~100 bytes.
profile=${PROFILE:-$(mktemp -d /tmp/yara-sbs.XXXXXX)}
mkdir -p "$profile"
echo "Profile: $profile (disposable)  Daemon: 127.0.0.1:$port"

# A second Electron YARA needs its own user-data folder, or the single-instance lock hands over to yours.
# A fresh disposable profile: skip the first-launch MeshChat import offer (it would wait for an answer).
YARA_IMPORT_MESHCHAT=0 RUST_POC_STATE_DIR="$profile" RUST_POC_BIND="127.0.0.1:$port" \
  "$electron" --user-data-dir="$profile/electron" ${ELECTRON_FLAGS:-} > "$profile/electron.log" 2>&1 &
trap 'kill $(jobs -p) 2>/dev/null' EXIT
for _ in $(seq 60); do curl -sf "http://127.0.0.1:$port/api/v1/app/info" > /dev/null && break; sleep 0.5; done
curl -sf "http://127.0.0.1:$port/api/v1/app/info" > /dev/null || { echo "The Electron YARA's daemon did not start; see $profile/electron.log" >&2; exit 1; }
"$native" --daemon "127.0.0.1:$port" &
wait
