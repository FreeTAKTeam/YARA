#!/usr/bin/env bash
# Prints the Fabric (FreeTAKTeam/LXMF-rs) ref YARA builds against: $FABRIC_REF if set (to try another
# version or rebuild an old release exactly), otherwise the release pinned here. To move the pin,
# change it here and check that scripts/apply-fabric-patches.sh still applies every patch.
set -euo pipefail
echo "${FABRIC_REF:-v0.23.0}" # de0d7cf767086aa4515390f24f97613db112078d
