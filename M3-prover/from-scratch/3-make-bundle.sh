#!/usr/bin/env bash
# Collect what a prover machine needs into one folder (the "bundle").
#
#   ./3-make-bundle.sh <r0vm built with CUDA> <output folder>
#
# Run ../../M2-programs/reproduce.sh first. Takes its results (WORK, default
# ../../M2-programs/build), packs both programs again and compares their image
# IDs with ../../M2-programs/expected/IMAGES.txt. A bundle whose programs differ
# from the pinned ones is refused unless ALLOW_OTHER_IMAGE=1 is set: its proofs
# would not be accepted by wallets that pin the published image.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
m2="$here/../../M2-programs"
work="$(cd "${WORK:-$m2/build}" && pwd)"
r0vm="${1:?usage: 3-make-bundle.sh <r0vm> <output folder>}"
out="${2:?usage: 3-make-bundle.sh <r0vm> <output folder>}"
packer="$work/host/release/research-grin-batch-receipt"
guests="$work/guest/riscv32im-risc0-zkvm-elf/release"
for file in "$packer" "$work/host/release/extend" "$guests/history_batch" "$guests/history_join" "$r0vm"; do
    [ -f "$file" ] || { echo "missing: $file (run M2-programs/reproduce.sh first)"; exit 1; }
done
"$r0vm" --version | grep -q '3\.1\.0' || { echo "r0vm must be version 3.1.0"; exit 1; }
mkdir -p "$out"
"$packer" pack "$guests/history_batch" "$out/batch.elf" > "$out/batch.id"
"$packer" pack "$guests/history_join" "$out/join.elf" > "$out/join.id"
for name in batch join; do
    want=$(awk -v n="history_$name" '$1==n {print $3}' "$m2/expected/IMAGES.txt")
    have=$(tr -d '[:space:]' < "$out/$name.id")
    if [ "$have" != "$want" ]; then
        echo "history_$name: image $have, pinned $want"
        [ "${ALLOW_OTHER_IMAGE:-0}" = 1 ] || { echo "refused; set ALLOW_OTHER_IMAGE=1 if the change is intended"; exit 1; }
    fi
done
cp -- "$work/host/release/extend" "$out/extend"
cp -- "$r0vm" "$out/r0vm"
cp -- "$m2/Source/header-proof-bench/guest/src/history-genesis-state.bin" "$out/genesis.state"
chmod +x "$out/extend" "$out/r0vm"
(cd "$out" && sha256sum -- batch.elf batch.id extend genesis.state join.elf join.id r0vm > SHA256SUMS.txt)
echo "bundle in $out:"; cat "$out/SHA256SUMS.txt"
