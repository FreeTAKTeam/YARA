#!/usr/bin/env bash
# Applies YARA's patches/*.patch to a Fabric (LXMF-rs) checkout, skipping any that is already upstream.
# Usage: bash scripts/apply-fabric-patches.sh LXMF_RS_DIR
set -euo pipefail
patches=$(cd "$(dirname "$0")/../patches" && pwd)
cd "${1:?usage: apply-fabric-patches.sh LXMF_RS_DIR}"
for p in "$patches"/*.patch; do
  if git apply --check "$p" 2>/dev/null; then
    git apply "$p" && echo "applied $(basename "$p")"
  elif git apply --check -R "$p" 2>/dev/null; then
    echo "already upstream: $(basename "$p")"
  else
    echo "::error::$(basename "$p") neither applies nor is already in Fabric $(git describe --tags --always): refresh the patch" >&2
    git apply --check "$p"
    exit 1
  fi
done
