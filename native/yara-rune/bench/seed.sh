#!/usr/bin/env bash
# Builds the benchmark data set for bench.py: a disposable YARA profile (/tmp/yb/p) holding one
# conversation of 2,000 delivered messages with a second disposable peer (/tmp/yb/s), over loopback TCP.
# Uses the reticulumd bundled with the Electron build, the same binary both frontends then talk to.
# Leaves the sender daemon running on 127.0.0.1:9461 (bench.py needs it only for the announce it made).
set -euo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
res="$repo/dist/linux-unpacked/resources"
mkdir -p /tmp/yb/p /tmp/yb/s /tmp/yb/out && chmod 700 /tmp/yb/p /tmp/yb/s
printf 'display_name = "Bench Profile"\n\n[[interfaces]]\ntype = "TCPClientInterface"\nenabled = true\nname = "Bench link"\ntarget_host = "127.0.0.1"\ntarget_port = 47430\n' > /tmp/yb/p/managed-config.toml
printf 'display_name = "Bench Sender"\n\n[[interfaces]]\ntype = "TCPServerInterface"\nenabled = true\nname = "Bench server"\nhost = "127.0.0.1"\nport = 47430\n' > /tmp/yb/s/config.toml
run() { "$res/bin/reticulumd" --db "/tmp/yb/$1/reticulum.db" --identity "/tmp/yb/$1/identity" --config "/tmp/yb/$1/$2" \
  --rpc-unix "/tmp/yb/$1/rpc.sock" --meshchat-bind "127.0.0.1:$3" --meshchat-assets "$res/public" > "/tmp/yb/$1/log.txt" 2>&1 & }
run s config.toml 9461
run p managed-config.toml 9460
seeder=$!
for _ in $(seq 60); do curl -sf 127.0.0.1:9460/api/v1/config > /dev/null && curl -sf 127.0.0.1:9461/api/v1/config > /dev/null && break; sleep 0.5; done
hash() { curl -s "127.0.0.1:$1/api/v1/config" | python3 -c 'import json,sys;print(json.load(sys.stdin)["config"]["lxmf_address_hash"])'; }
P=$(hash 9460); S=$(hash 9461); echo "$P $S" > /tmp/yb/hashes
for x in "9460 Bench Profile" "9461 Bench Sender"; do
  curl -s -X PATCH -H 'content-type: application/json' -d "{\"config\":{\"display_name\":\"${x#* }\"}}" "127.0.0.1:${x%% *}/api/v1/config" > /dev/null
  curl -s "127.0.0.1:${x%% *}/api/v1/announce" > /dev/null
done
sleep 3
for i in $(seq 1 2000); do
  if [ $((i % 3)) -eq 0 ]; then from=9460; to=$S; else from=9461; to=$P; fi
  curl -s -o /dev/null -X POST -H 'content-type: application/json' "127.0.0.1:$from/api/v1/lxmf-messages/send" \
    -d "{\"delivery_method\":\"direct\",\"lxmf_message\":{\"destination_hash\":\"$to\",\"content\":\"Bench message $i: status report from the field, all quiet on the northern ridge, next check-in in thirty minutes.\",\"fields\":{}}}"
done
sleep 15
curl -s "127.0.0.1:9460/api/v1/lxmf-messages/conversation/$S?count=5000&order=desc" | python3 -c 'import json,sys,collections;m=json.load(sys.stdin)["lxmf_messages"];print(len(m), "messages", dict(collections.Counter(x["state"] for x in m)))'
kill "$seeder"   # each benchmark run starts its own daemon on this profile
