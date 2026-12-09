#!/usr/bin/env bash
# Measure the range proof program.
#
#   RISC0_SERVER_PATH=<r0vm 3.1.0> ./measure.sh            execute only (CPU): cycle counts
#   RISC0_SERVER_PATH=<r0vm with CUDA> ./measure.sh prove  also prove on the GPU
#
# Every run compares the program's journal with the one of the Python model.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
: "${RISC0_SERVER_PATH:?set RISC0_SERVER_PATH to r0vm 3.1.0}"
unset RISC0_DEV_MODE
rprove="build/host/release/rprove"
[ -f build/rangeproof_leaf.elf ] || { echo "run ./build.sh first"; exit 1; }
# chain-* inputs are for the leaf program, the others for the measuring program
program_of() { case "$1" in chain-*) echo build/rangeproof_leaf.elf ;; *) echo build/rangeproof_batch.elf ;; esac; }
log="build/measure-$(date +%Y%m%d-%H%M%S).log"
{
    echo "== $(date -u +%FT%TZ)  batch $(cat build/rangeproof_batch.id)  leaf $(cat build/rangeproof_leaf.id)  $("$RISC0_SERVER_PATH" --version)"
    echo "-- execute (no proof)"
    for input in vectors/*.input; do
        name="$(basename "$input" .input)"
        [ -f "vectors/$name.expected" ] || continue
        printf '%-32s ' "$name"
        "$rprove" execute "$(program_of "$name")" "$input" "vectors/$name.expected"
    done
    echo "-- inputs the program must refuse"
    for input in vectors/*.input; do
        name="$(basename "$input" .input)"
        [ -f "vectors/$name.expected" ] && continue
        other=vectors/genesis.expected; case "$name" in chain-*) other=vectors/chain-genesis.expected ;; esac
        if "$rprove" execute "$(program_of "$name")" "$input" "$other" 2>&1 | grep -q "journal differs\|execute_s="; then
            echo "ACCEPTED (wrong): $name"; exit 1
        fi
        echo "refused: $name"
    done
    if [ "${1:-}" = prove ]; then
        command -v nvidia-smi >/dev/null && nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader
        for name in ${PROVE:-mainnet-48}; do
            echo "-- prove $name"
            "$rprove" prove "$(program_of "$name")" "vectors/$name.input" "vectors/$name.expected" "build/proof-$name-$(date +%H%M%S)"
        done
    fi
} 2>&1 | tee "$log"
