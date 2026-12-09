#!/usr/bin/env bash
# Prove two halves of an input with the leaf program, join them, and verify the result on the CPU.
#
#   RISC0_SERVER_PATH=<r0vm with CUDA> ./measure-join.sh [name of a vector, default mixed]
#
# The result is one receipt for the whole input, made of two leaf receipts by the recursive program.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
: "${RISC0_SERVER_PATH:?set RISC0_SERVER_PATH to r0vm 3.1.0 built with CUDA}"
unset RISC0_DEV_MODE
name="${1:-mixed}"
kprove="build/host/release/kprove"
leaf="build/kernel_batch.elf"; join="build/kernel_join.elf"
work="build/join-$name-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$work"
{
    echo "== $(date -u +%FT%TZ)  leaf $(cat build/kernel_batch.id)  join $(cat build/kernel_join.id)"
    command -v nvidia-smi >/dev/null && nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader
    (cd model && python3 split.py "../vectors/$name.input" 2 "$(cat ../build/kernel_join.id)" "../$work/parts")
    for part in 00 01; do
        echo "-- leaf $part"
        "$kprove" prove "$leaf" "$work/parts/part-$part.input" "$work/parts/part-$part.expected" "$work/leaf-$part"
    done
    echo "-- join"
    "$kprove" join "$join" "$leaf" \
        "$work/parts/part-00.expected" "$work/leaf-00/kernels.receipt" \
        "$work/parts/part-01.expected" "$work/leaf-01/kernels.receipt" \
        "$work/parts/join-01.expected" "$work/joined"
    echo "-- verify the joined receipt on the CPU"
    "$kprove" verify "$join" "$work/parts/join-01.expected" "$work/joined/kernels.receipt"
    echo "-- a receipt must not verify against another journal"
    if "$kprove" verify "$join" "$work/parts/part-00.expected" "$work/joined/kernels.receipt" >/dev/null 2>&1; then
        echo "ACCEPTED (wrong)"; exit 1
    fi
    echo "refused"
} 2>&1 | tee "$work/log.txt"
echo "log: $work/log.txt"
