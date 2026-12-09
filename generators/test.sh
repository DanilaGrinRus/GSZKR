#!/usr/bin/env bash
# A short run of the generators with the prover chosen by use.sh: small proofs, each
# checked. It shows that the build works on this machine and how fast it is.
#
#   source generators/use.sh [cuda|cpu|zluda <folder>]
#   generators/test.sh            one kernel: 1 segment (seconds on a card, a minute on a processor)
#   generators/test.sh all        also one range proof (17 segments) and four early headers (5 segments):
#                                 two minutes on an RTX 4070, an hour or more on a processor
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
[ -n "${RISC0_SERVER_PATH:-}" ] || source "$here/use.sh" auto      # not chosen yet: NVIDIA if it answers, else the processor
unset RISC0_DEV_MODE
work="$here/build/test-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$work"
timed() { local name="$1"; shift; local t0; t0=$(date +%s%N); "$@" > "$work/$name.log" 2>&1 \
    || { tail -5 "$work/$name.log"; echo "FAILED: $name (log: $work/$name.log)"; exit 1; }
    awk -v n="$name" -v a="$t0" -v b="$(date +%s%N)" 'BEGIN { printf "%-34s %7.1f s\n", n, (b - a) / 1e9 }'; }
echo "r0vm: $RISC0_SERVER_PATH"
command -v nvidia-smi >/dev/null 2>&1 && nvidia-smi --query-gpu=name --format=csv,noheader 2>/dev/null | head -1 || true

k="$root/M5-kernel-proof"; kp="$k/build/host/release/kprove"
timed "kernels: prove 1 kernel" "$kp" prove "$k/build/kernel_batch.elf" "$k/vectors/genesis.input" "$k/vectors/genesis.expected" "$work/kernel"

if [ "${1:-}" = all ]; then
    r="$root/M6-rangeproof-proof"; rp="$r/build/host/release/rprove"
    timed "range proofs: prove 1 proof" "$rp" prove "$r/build/rangeproof_leaf.elf" "$r/vectors/chain-genesis.input" "$r/vectors/chain-genesis.expected" "$work/rangeproof"
    : "${BUNDLE:?first:  source generators/use.sh}"
    m3="$root/M3-prover"
    python3 "$m3/tools/extend-point.py" "$m3/demo/point-40.gspoint" "$m3/demo/headers-41-48.bin" "$work/headers" 4 > "$work/headers-plan.log"
    first="$(ls "$work/headers"/leaf-*.input | head -1)"
    timed "headers: prove 4 headers" "$BUNDLE/extend" batch "$BUNDLE/batch.elf" "$first" "${first%.input}.expected" "$work/headers-leaf"
fi
echo "all proofs made and checked by the tools. Working files: $work"
