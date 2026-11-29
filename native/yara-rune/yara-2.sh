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
# On macOS this is the executable of "YARA 2.app" (Contents/MacOS), with the web assets in Contents/Resources.
set -euo pipefail
# Follow links (~/.local/bin/yara-2 -> the installed copy) to the folder holding the client and daemon.
self=$0
while [ -L "$self" ]; do
  link=$(readlink "$self")
  case $link in /*) self=$link ;; *) self=$(dirname "$self")/$link ;; esac
done
here=$(cd "$(dirname "$self")" && pwd)
assets=$here/public
[ -d "$assets" ] || assets=$here/../Resources/public
# Started from Finder or a desktop menu there is no terminal: show the reason in a dialog where possible.
fail() {
  echo "$1" >&2
  if [ ! -t 2 ]; then
    if command -v osascript > /dev/null; then
      osascript -e 'on run argv' -e 'display alert "YARA 2" message (item 1 of argv)' -e 'end run' "$1" > /dev/null 2>&1 || true
    elif command -v notify-send > /dev/null; then
      notify-send -i org.freetakteam.Yara2 "YARA 2" "$1" 2> /dev/null || true
    fi
  fi
  exit 1
}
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
[[ "$active" =~ ^(default|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$ ]] || fail "YARA's identity profile list is invalid: $root/identity-profiles.json"
profile=$root
[ "$active" = default ] || profile="$root/profiles/$active"
for f in identity managed-config.toml; do
  [ -f "$profile/$f" ] || fail "No YARA profile in $profile (missing $f). Run YARA 1.x once to create it, then start YARA 2 again."
done

"$here/reticulumd" --db "$profile/reticulum.db" --identity "$profile/identity" --config "$profile/managed-config.toml" \
  --rpc-unix "$root/rpc.sock" --meshchat-bind "$bind" --meshchat-assets "$assets" &
daemon=$!
trap 'kill "$daemon" 2>/dev/null; wait "$daemon" 2>/dev/null' EXIT
for _ in $(seq 150); do up && break; kill -0 "$daemon" 2>/dev/null || fail "The daemon stopped while starting."; sleep 0.1; done
up || fail "The daemon did not answer on $bind."
"$here/yara-rune" --daemon "$bind" "$@"
