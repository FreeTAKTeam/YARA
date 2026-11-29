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
exec "$here/yara-rune" "$@"
