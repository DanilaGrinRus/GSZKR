#!/usr/bin/env bash
# Put the pinned programs of generators/programs where the tools look for them
# (M5-kernel-proof/build, M6-rangeproof-proof/build), after checking their SHA-256.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
(cd "$here/programs" && sha256sum --check --quiet SHA256SUMS.txt)
mkdir -p "$root/M5-kernel-proof/build" "$root/M6-rangeproof-proof/build"
cp "$here"/programs/kernel_* "$root/M5-kernel-proof/build/"
cp "$here"/programs/rangeproof_* "$root/M6-rangeproof-proof/build/"
for id in "$here"/programs/*.id; do printf '%-22s %s\n' "$(basename "$id" .id)" "$(cat "$id")"; done
