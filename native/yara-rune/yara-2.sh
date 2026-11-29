#!/usr/bin/env bash
# YARA 2.0 (alpha): the native client on your YARA profile.
#
# - If YARA is already running (its daemon answers on 127.0.0.1:9337), the native window opens on it,
#   beside the YARA 1.x window: both show the same messages.
# - Otherwise this starts the bundled daemon on your profile exactly as YARA 1.x's launcher does,
#   opens the native window beside it (its splash waits for the daemon), and stops the daemon when
#   the window closes. "Restart Now" in the window (exit code 75) stops the daemon and starts both
#   again, on the identity profile chosen in "Manage identities".
#
# First start (no profile yet), as YARA 1.x's first launch does: if exactly one MeshChat profile is
# found, its identity and message history are imported; otherwise a new identity is made. The new
# profile connects to YARA's default R3AKT backbone server. An existing YARA profile is never changed.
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
# Raspberry Pi 4/5 (the V3D GPU, Mesa's v3dv driver) draws the window garbled or without glyphs
# (issue #6), so render with Mesa's CPU Vulkan driver there, if installed, unless the person chose an
# adapter. YARA_GPU=1 tries the GPU anyway.
if [ -z "${WGPU_ADAPTER_NAME:-}" ] && [ "${YARA_GPU:-0}" != 1 ] && [ -d /sys/bus/platform/drivers/v3d ] \
  && ls /usr/share/vulkan/icd.d/lvp_icd.*.json > /dev/null 2>&1; then
  export WGPU_ADAPTER_NAME=llvmpipe
fi
root=${RUST_POC_STATE_DIR:-$HOME/.yara}
bind=${RUST_POC_BIND:-127.0.0.1:9337}
host=${bind%:*}
port=${bind##*:}
up() { (exec 3<>"/dev/tcp/$host/$port") 2>/dev/null; }

if up; then
  exec "$here/yara-rune" --daemon "$bind" "$@"
fi

# Each pass starts the daemon and the window once; "Restart Now" starts another.
while :; do

# The selected identity profile, as YARA 1.x's identity manager records it.
active=default
if [ -f "$root/identity-profiles.json" ]; then
  active=$(sed -n 's/.*"active"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$root/identity-profiles.json" | head -1)
fi
[[ "$active" =~ ^(default|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$ ]] || fail "YARA's identity profile list is invalid: $root/identity-profiles.json"
profile=$root
[ "$active" = default ] || profile="$root/profiles/$active"
if [ "$active" != default ]; then
  for f in identity managed-config.toml; do
    [ -f "$profile/$f" ] || fail "The selected YARA profile in $profile is missing $f. Restore it, or choose another identity in YARA 1.x."
  done
fi

say() {
  echo "$1"
  if [ ! -t 1 ] && command -v notify-send > /dev/null; then notify-send -i org.freetakteam.Yara2 "YARA 2" "$1" 2> /dev/null || true; fi
}

# First start: bring a MeshChat identity and its history in, as YARA 1.x offers to on its first launch.
if [ ! -f "$profile/identity" ] && [ "${YARA_IMPORT_MESHCHAT:-1}" != 0 ]; then
  sources=()
  if [ -n "${YARA_MESHCHAT_IDENTITY:-}" ]; then
    sources=("$YARA_MESHCHAT_IDENTITY")
  else
    for d in "$HOME/.reticulum-meshchat" "$HOME/storage" "$HOME/.reticulum" "$HOME/.reticulum/storage"; do
      [ -f "$d/identity" ] && sources+=("$d/identity")
    done
  fi
  if [ "${#sources[@]}" -gt 1 ]; then
    fail "Several MeshChat profiles were found (${sources[*]}). Start YARA 2 with YARA_MESHCHAT_IDENTITY set to the identity file to import, or YARA_IMPORT_MESHCHAT=0 to start with a new identity."
  fi
  if [ "${#sources[@]}" -eq 1 ]; then
    src=${sources[0]}
    [ "$(wc -c < "$src" | tr -d ' ')" = 64 ] || fail "Invalid MeshChat identity: $src. Expected a 64-byte private identity file."
    mkdir -p "$profile" && chmod 700 "$profile"
    cp "$src" "$profile/identity" && chmod 600 "$profile/identity"
    # Close MeshChat first: its files are only read, never changed; history already present is skipped.
    if ! summary=$("$here/meshchat-import" --source-identity "$src" --identity "$profile/identity" --db "$profile/reticulum.db" 2>&1); then
      rm -f "$profile/identity"
      fail "Importing the MeshChat profile from $src failed: $summary"
    fi
    printf '{"status":"imported","source":"%s","summary":%s}\n' "$src" "$summary" > "$profile/meshchat-import.json"
    imported=$(printf '%s' "$summary" | sed -n 's/.*"imported"[[:space:]]*:[[:space:]]*\([0-9]*\).*/\1/p')
    say "Imported your MeshChat identity from $src with ${imported:-its} messages. MeshChat's files are unchanged."
  fi
fi

# First start: the network settings YARA 1.x gives a new profile (its default R3AKT backbone server).
if [ ! -f "$profile/managed-config.toml" ]; then
  mkdir -p "$profile" && chmod 700 "$profile"
  printf 'display_name = "YARA"\n\n[[interfaces]]\ntype = "BackboneClientInterface"\nenabled = true\nname = "R3AKT Server"\ntarget_host = "134.122.46.48"\ntarget_port = 37428\n' > "$profile/managed-config.toml"
  chmod 600 "$profile/managed-config.toml"
  [ -f "$profile/identity" ] || say "Created your YARA profile with a new identity in $profile."
fi

"$here/reticulumd" --db "$profile/reticulum.db" --identity "$profile/identity" --config "$profile/managed-config.toml" \
  --rpc-unix "$root/rpc.sock" --meshchat-bind "$bind" --meshchat-assets "$assets" &
daemon=$!
trap 'kill "$daemon" 2>/dev/null; wait "$daemon" 2>/dev/null' EXIT
"$here/yara-rune" --daemon "$bind" --managed "$@" &
client=$!
# The window shows its splash meanwhile, for as long as the daemon needs: restoring a large path
# table can take well over 15 s (issue #7). A daemon that stops while starting closes it with the reason.
until up; do
  kill -0 "$client" 2>/dev/null || break
  if ! kill -0 "$daemon" 2>/dev/null; then kill "$client" 2>/dev/null; fail "The daemon stopped while starting."; fi
  sleep 0.1
done
code=0
wait "$client" || code=$?
kill "$daemon" 2>/dev/null || true
wait "$daemon" 2>/dev/null || true
[ "$code" = 75 ] || exit "$code"
done
