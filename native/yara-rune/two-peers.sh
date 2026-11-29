#!/usr/bin/env bash
# Two disposable daemons joined over loopback TCP, for trying the native client and its live test.
# Usage: bash two-peers.sh DIR   (DIR is created; nothing else is touched). Ctrl+C stops both.
# The daemon is the one bundled with the Electron build; set RETICULUMD to use another.
set -euo pipefail
dir=$1
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
bin=${RETICULUMD:-$repo/dist/linux-unpacked/resources/bin/reticulumd}
[ -x "$bin" ] || { echo "reticulumd not found at $bin; set RETICULUMD" >&2; exit 1; }
[ -f "$repo/public/index.html" ] || { echo "Build the frontend first (npm run build-frontend): the daemon serves it" >&2; exit 1; }
mkdir -p "$dir/a" "$dir/b" && chmod 700 "$dir/a" "$dir/b"
[ -f "$dir/a/config.toml" ] || printf 'display_name = "Peer A"\n\n[[interfaces]]\ntype = "TCPServerInterface"\nenabled = true\nname = "Loopback server"\nhost = "127.0.0.1"\nport = 47428\n' > "$dir/a/config.toml"
[ -f "$dir/b/config.toml" ] || printf 'display_name = "Peer B"\n\n[[interfaces]]\ntype = "TCPClientInterface"\nenabled = true\nname = "Loopback client"\ntarget_host = "127.0.0.1"\ntarget_port = 47428\n' > "$dir/b/config.toml"
run() { # peer port; the RPC socket goes in the runtime dir because socket paths must stay short
  "$bin" --db "$dir/$1/reticulum.db" --identity "$dir/$1/identity" --config "$dir/$1/config.toml" \
    --rpc-unix "${XDG_RUNTIME_DIR:-/tmp}/yara-peer-$1-$$.sock" --meshchat-bind "127.0.0.1:$2" --meshchat-assets "$repo/public" > "$dir/$1/log.txt" 2>&1 &
}
run a 9441
run b 9442
trap 'kill $(jobs -p) 2>/dev/null' EXIT
hash() { curl -sf "127.0.0.1:$1/api/v1/config" | sed -E 's/.*"lxmf_address_hash":"([0-9a-f]+)".*/\1/'; }
for _ in $(seq 40); do hash 9441 >/dev/null && hash 9442 >/dev/null && break; sleep 0.5; done
for p in 9441 9442; do curl -sf "127.0.0.1:$p/api/v1/announce" > /dev/null; done
echo "Peer A: 127.0.0.1:9441 ($(hash 9441))"
echo "Peer B: 127.0.0.1:9442 ($(hash 9442))"
echo "Window: cargo run -- --daemon 127.0.0.1:9441"
echo "Live test: YARA_TEST_DAEMON_A=127.0.0.1:9441 YARA_TEST_DAEMON_B=127.0.0.1:9442 YARA_TEST_PEER_A=$(hash 9441) YARA_TEST_PEER_B=$(hash 9442) cargo test -- --ignored"
wait
