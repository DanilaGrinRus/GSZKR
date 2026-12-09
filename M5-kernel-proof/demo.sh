#!/usr/bin/env bash
# A complete small kernel receipt: 49 kernels from the empty state, three leaves, two joins.
#
#   RISC0_SERVER_PATH=<r0vm with CUDA> ./demo.sh
#
# Leaves the receipt and a kernel point file in build/demo-<time>/ and verifies the point with the
# standalone kernel verifier (Source/verify), which pins the image ID of the join program.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
: "${RISC0_SERVER_PATH:?set RISC0_SERVER_PATH to r0vm 3.1.0 built with CUDA}"
unset RISC0_DEV_MODE
kprove="build/host/release/kprove"
leaf="build/kernel_batch.elf"; join="build/kernel_join.elf"
work="build/demo-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$work"
{
    echo "== $(date -u +%FT%TZ)  leaf $(cat build/kernel_batch.id)  join $(cat build/kernel_join.id)"
    command -v nvidia-smi >/dev/null && nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader
    (cd model && python3 plan-demo.py "$(cat ../build/kernel_join.id)" "../$work/plan")
    for n in 1 2 3; do
        echo "-- leaf $n"
        "$kprove" prove "$leaf" "$work/plan/leaf-$n.input" "$work/plan/leaf-$n.expected" "$work/leaf-$n"
    done
    echo "-- join 1: leaf 1 + leaf 2"
    "$kprove" join "$join" "$leaf" "$work/plan/leaf-1.expected" "$work/leaf-1/kernels.receipt" \
        "$work/plan/leaf-2.expected" "$work/leaf-2/kernels.receipt" "$work/plan/join-1.expected" "$work/join-1"
    echo "-- join 2: join 1 + leaf 3"
    "$kprove" join "$join" "$leaf" "$work/plan/join-1.expected" "$work/join-1/kernels.receipt" \
        "$work/plan/leaf-3.expected" "$work/leaf-3/kernels.receipt" "$work/plan/join-2.expected" "$work/join-2"
    echo "-- verify on the CPU"
    "$kprove" verify "$join" "$work/plan/join-2.expected" "$work/join-2/kernels.receipt"
    python3 - "$work" <<'PY'
import hashlib, sys
from pathlib import Path
work = Path(sys.argv[1])
journal = (work / "plan/join-2.expected").read_bytes()
receipt = (work / "join-2/kernels.receipt").read_bytes()
container = b"GRINKP1\0" + journal + receipt
point = b"GRINKPT1" + len(container).to_bytes(4, "big") + container + (work / "plan/peaks.bin").read_bytes()
kernels = int.from_bytes(journal[145:153], "big")
out = work / f"kernels-demo-{kernels}.gskpoint"
out.write_bytes(point)
print(f"kernel point {out.name}: {kernels} kernels, {len(point)} bytes, sha256 {hashlib.sha256(point).hexdigest()}")
PY
    if [ -x build/verify/release/grin-kernel-verify ]; then
        echo "-- standalone verifier"
        build/verify/release/grin-kernel-verify "$work"/kernels-demo-*.gskpoint
    fi
} 2>&1 | tee "$work/log.txt"
echo "log: $work/log.txt"
