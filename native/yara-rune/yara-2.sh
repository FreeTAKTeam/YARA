#!/usr/bin/env bash
# YARA 2.0 (alpha): the native client on your YARA profile.
#
# - If YARA is already running (its daemon answers on 127.0.0.1:9337), the native window opens on it,
#   beside the YARA 1.x window: both show the same messages.
# - Otherwise this starts the bundled daemon on your profile exactly as YARA 1.x's launcher does,
#   opens the native window, and stops the daemon when the window closes.
#
# Your profile must already exist: run YARA 1.x once to create it (or to import from MeshChat).
# RUST_POC_STATE_DIR and RUST_POC_BIND choose another profile folder and port, as for YARA 1.x.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=${RUST_POC_STATE_DIR:-$HOME/.yara}
bind=${RUST_POC_BIND:-127.0.0.1:9337}
host=${bind%:*}
port=${bind##*:}
up() { (exec 3<>"/dev/tcp/$host/$port") 2>/dev/null; }

if up; then
  exec "$here/yara-rune" --daemon "$bind" "$@"
fi

# The selected identity profile, as YARA 1.x's identity manager records it.
active=default
if [ -f "$root/identity-profiles.json" ]; then
  active=$(sed -n 's/.*"active"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$root/identity-profiles.json" | head -1)
fi
[[ "$active" =~ ^(default|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$ ]] || { echo "YARA's identity profile list is invalid: $root/identity-profiles.json" >&2; exit 1; }
profile=$root
[ "$active" = default ] || profile="$root/profiles/$active"
for f in identity managed-config.toml; do
  [ -f "$profile/$f" ] || { echo "No YARA profile in $profile (missing $f). Run YARA 1.x once to create it, then start YARA 2 again." >&2; exit 1; }
done

"$here/reticulumd" --db "$profile/reticulum.db" --identity "$profile/identity" --config "$profile/managed-config.toml" \
  --rpc-unix "$root/rpc.sock" --meshchat-bind "$bind" --meshchat-assets "$here/public" &
daemon=$!
trap 'kill "$daemon" 2>/dev/null; wait "$daemon" 2>/dev/null' EXIT
for _ in $(seq 150); do up && break; kill -0 "$daemon" 2>/dev/null || { echo "The daemon stopped while starting." >&2; exit 1; }; sleep 0.1; done
up || { echo "The daemon did not answer on $bind." >&2; exit 1; }
"$here/yara-rune" --daemon "$bind" "$@"
