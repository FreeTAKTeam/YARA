#!/usr/bin/env bash
# Prints the Fabric (FreeTAKTeam/LXMF-rs) ref YARA builds against: $FABRIC_REF if set (to rebuild an
# old release exactly), otherwise Fabric's latest release tag.
set -euo pipefail
if [ -n "${FABRIC_REF:-}" ]; then echo "$FABRIC_REF"; exit 0; fi
repo=FreeTAKTeam/LXMF-rs
if ref=$(gh api "repos/$repo/releases/latest" --jq .tag_name 2>/dev/null) && [ -n "$ref" ]; then
  echo "$ref"; exit 0
fi
# No gh (or no auth): the highest version tag, skipping release candidates and peeled ^{} entries.
ref=$(git ls-remote --tags --sort=-v:refname "https://github.com/$repo.git" \
  | awk '{sub("refs/tags/", "", $2)} $2 !~ /-rc|\^\{\}/ {print $2; exit}')
[ -n "$ref" ] || { echo "fabric-ref.sh: could not find a Fabric release tag" >&2; exit 1; }
echo "$ref"
