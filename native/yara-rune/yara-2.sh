#!/usr/bin/env bash
# YARA 2.0 (alpha): starts the native client, which runs its bundled daemon on your YARA profile and
# stops it when YARA closes (src/local.rs). If YARA 1.x is already running on 127.0.0.1:9337, the
# window shares its daemon instead. RUST_POC_STATE_DIR and RUST_POC_BIND choose another profile
# folder and port, as for YARA 1.x.
# On macOS this is the executable of "YARA 2.app" (Contents/MacOS), with the web assets in Contents/Resources.
set -euo pipefail
# Follow links (~/.local/bin/yara-2 -> the installed copy) to the folder holding the client and daemon.
self=$0
while [ -L "$self" ]; do
  link=$(readlink "$self")
  case $link in /*) self=$link ;; *) self=$(dirname "$self")/$link ;; esac
done
here=$(cd "$(dirname "$self")" && pwd)
# Raspberry Pi 4/5 (the V3D GPU, Mesa's v3dv driver) draws the window garbled or without glyphs
# (issue #6), so render with Mesa's CPU Vulkan driver there, if installed, unless the person chose an
# adapter. YARA_GPU=1 tries the GPU anyway.
if [ -z "${WGPU_ADAPTER_NAME:-}" ] && [ "${YARA_GPU:-0}" != 1 ] && [ -d /sys/bus/platform/drivers/v3d ] \
  && ls /usr/share/vulkan/icd.d/lvp_icd.*.json > /dev/null 2>&1; then
  export WGPU_ADAPTER_NAME=llvmpipe
fi

# Shown in a window when started from the desktop (no terminal to read stderr), and always on stderr.
tell() {
  echo "YARA 2: $1" >&2
  [ -t 2 ] && return
  if command -v zenity > /dev/null; then zenity --error --title="YARA 2" --no-markup --text="$1" 2> /dev/null
  elif command -v kdialog > /dev/null; then kdialog --title "YARA 2" --error "$1" 2> /dev/null
  elif command -v osascript > /dev/null; then osascript -e 'on run a' -e 'display alert "YARA 2" message (item 1 of a) as critical' -e 'end run' "$1" > /dev/null 2>&1
  elif command -v notify-send > /dev/null; then notify-send -u critical "YARA 2" "$1"
  fi || true
}

# Linux needs a Vulkan loader and driver (YARA draws with wgpu's Vulkan backend only) and ALSA; without
# them the window can't open. Prints what is missing and how to install it; nothing when all is there.
missing() {
  [ "$(uname -s)" = Linux ] || return 0
  local ldc=$(command -v ldconfig || echo /sbin/ldconfig) need=
  if [ -x "$ldc" ]; then
    local libs=$("$ldc" -p 2> /dev/null)
    grep -q 'libvulkan\.so\.1 ' <<< "$libs" || need+="- the Vulkan loader (libvulkan.so.1)"$'\n'
    grep -q 'libasound\.so\.2 ' <<< "$libs" || need+="- ALSA (libasound.so.2)"$'\n'
  fi
  # Look where the loader does; a driver override in the environment is the person's own choice.
  local icd= f
  for f in /usr/share/vulkan/icd.d/*.json /usr/local/share/vulkan/icd.d/*.json /etc/vulkan/icd.d/*.json \
    "${XDG_DATA_HOME:-$HOME/.local/share}"/vulkan/icd.d/*.json; do
    [ -e "$f" ] && icd=1
  done
  [ -n "$icd${VK_ICD_FILENAMES:-}${VK_DRIVER_FILES:-}${VK_ADD_DRIVER_FILES:-}" ] || need+="- a Vulkan driver (Mesa's, or your GPU vendor's)"$'\n'

  [ -z "$need" ] && return 0
  printf 'YARA 2 needs:\n%s\nInstall them with your package manager, for example:\n  Debian, Ubuntu, Raspberry Pi OS: sudo apt install libvulkan1 mesa-vulkan-drivers libasound2\n  Fedora: sudo dnf install vulkan-loader mesa-vulkan-drivers alsa-lib\n  Arch: sudo pacman -S vulkan-icd-loader vulkan-swrast alsa-lib\n' "$need"
}

if [ "${1:-}" = --check-deps ]; then
  m=$(missing); [ -z "$m" ] && { echo "YARA 2: all dependencies found."; exit 0; }
  echo "$m"; exit 1
fi
m=$(missing)
[ -n "$m" ] && { tell "$m"; exit 1; }

# In a terminal the client's own errors are readable: run it as before.
[ -t 2 ] && exec "$here/yara-rune" "$@"
# From the desktop, keep the last of its error output so a failed start (no GPU adapter, a lost display)
# is shown instead of the window silently never appearing.
log=$(mktemp "${TMPDIR:-/tmp}/yara-2.XXXXXX")
trap 'rm -f "$log"' EXIT
status=0
{ "$here/yara-rune" "$@" 2>&1 1>&3 3>&- | tee "$log" >&2; } 3>&1 || status=$?
[ "$status" = 0 ] || tell "YARA 2 stopped (exit $status):"$'\n\n'"$(tail -n 15 "$log")"
exit "$status"
