#!/usr/bin/env bash
# Measure the kernel program.
#
#   RISC0_SERVER_PATH=<r0vm 3.1.0> ./measure.sh           execute only (CPU, a few minutes): cycle counts
#   RISC0_SERVER_PATH=<r0vm with CUDA> ./measure.sh prove  also prove on the GPU: seconds per kernel
#
# PLAIN=1 measures the build made by PLAIN=1 ./build.sh.
# Every run compares the program's journal with the one of the Python model.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
: "${RISC0_SERVER_PATH:?set RISC0_SERVER_PATH to r0vm 3.1.0}"
unset RISC0_DEV_MODE
build="build"; [ "${PLAIN:-0}" = 1 ] && build="build/plain"
kprove="build/host/release/kprove"
program="$build/kernel_batch.elf"
[ -f "$program" ] || { echo "run ./build.sh first"; exit 1; }
log="$build/measure-$(date +%Y%m%d-%H%M%S).log"
{
    echo "== $(date -u +%FT%TZ)  image $(cat "$build/kernel_batch.id")  $("$RISC0_SERVER_PATH" --version)"
    echo "-- execute (no proof)"
    for name in genesis mixed bench-1024; do
        printf '%-12s ' "$name"
        "$kprove" execute "$program" "vectors/$name.input" "vectors/$name.expected"
    done
    echo "-- inputs the program must refuse"
    for input in vectors/*.bad.input; do
        if "$kprove" execute "$program" "$input" vectors/mixed.expected >/dev/null 2>&1; then
            echo "ACCEPTED (wrong): $input"; exit 1
        fi
        echo "refused: $(basename "$input")"
    done
    if [ "${1:-}" = prove ]; then
        command -v nvidia-smi >/dev/null && nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader
        for name in mixed bench-1024; do
            echo "-- prove $name"
            out="$build/proof-$name-$(date +%H%M%S)"
            "$kprove" prove "$program" "vectors/$name.input" "vectors/$name.expected" "$out"
        done
    fi
} 2>&1 | tee "$log"
echo "log: $log"
