#!/usr/bin/env bash
# A whole small receipt, from the empty state: three leaves, two joins, the
# standalone verifier. Needs ./build.sh and a GPU r0vm.
#
#   RISC0_SERVER_PATH=<r0vm 3.1.0 with CUDA> ./demo.sh [vector file]
#
# The vector file holds real (commitment, range proof) pairs; default
# vectors/mainnet-48.vector (model/extract-from-node.py makes one from a
# synced node), else the genesis pair alone.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
: "${RISC0_SERVER_PATH:?set RISC0_SERVER_PATH to r0vm 3.1.0 built with CUDA}"
unset RISC0_DEV_MODE
rprove="build/host/release/rprove"
leaf="build/rangeproof_leaf.elf"; join="build/rangeproof_join.elf"
[ -f "$join" ] || { echo "run ./build.sh first"; exit 1; }
vector="${1:-vectors/mainnet-48.vector}"; [ -f "$vector" ] || vector=vectors/genesis.vector
work="build/demo-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$work"
{
    echo "== $(date -u +%FT%TZ)  leaf $(cat build/rangeproof_leaf.id)  join $(cat build/rangeproof_join.id)"
    command -v nvidia-smi >/dev/null && nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader
    (cd model && python3 plan-demo.py "$(cat ../build/rangeproof_join.id)" "../$vector" "../$work/plan")
    for n in 1 2 3; do
        echo "-- leaf $n"
        "$rprove" prove "$leaf" "$work/plan/leaf-$n.input" "$work/plan/leaf-$n.expected" "$work/leaf-$n"
    done
    echo "-- join 1: leaf 1 + leaf 2"
    "$rprove" join "$join" "$leaf" "$work/plan/leaf-1.expected" "$work/leaf-1/rangeproofs.receipt" \
        "$work/plan/leaf-2.expected" "$work/leaf-2/rangeproofs.receipt" "$work/plan/join-1.expected" "$work/join-1"
    echo "-- join 2: join 1 + leaf 3"
    "$rprove" join "$join" "$leaf" "$work/plan/join-1.expected" "$work/join-1/rangeproofs.receipt" \
        "$work/plan/leaf-3.expected" "$work/leaf-3/rangeproofs.receipt" "$work/plan/join-2.expected" "$work/join-2"
    echo "-- verify on the CPU"
    "$rprove" verify "$join" "$work/plan/join-2.expected" "$work/join-2/rangeproofs.receipt"
    container="$work/rangeproofs-demo.gsrpoint"
    { printf 'GRINRC1\0'; cat "$work/plan/join-2.expected" "$work/join-2/rangeproofs.receipt"; } > "$container"
    echo "receipt container: $(stat -c %s "$container") bytes, sha256 $(sha256sum "$container" | cut -d' ' -f1)"
    echo "-- standalone verifier, with the header fields of the plan"
    # shellcheck disable=SC2046
    build/verify/release/grin-rangeproof-verify "$container" $(cat "$work/plan/header.txt")
    echo "-- the same with another range_proof_root: must not match"
    read -r size output_root _ < "$work/plan/header.txt"
    if build/verify/release/grin-rangeproof-verify "$container" "$size" "$output_root" "$output_root" | tail -1; then
        echo "ACCEPTED (wrong)"; exit 1
    fi
    echo "-- point file: the receipt with the output peaks and the bitmap of unspent leaves"
    point="$work/rangeproofs-demo.gsrpt"
    (cd model && python3 make-point.py "../$container" "../$work/plan/tree.dump" "../$point")
    # shellcheck disable=SC2046
    build/verify/release/grin-rangeproof-verify "$point" $(cat "$work/plan/header.txt") | sed -n '1p;$p'
    python3 - "$point" <<'PY'
import sys
data = bytearray(open(sys.argv[1], "rb").read())
data[-3] ^= 0x10                      # one leaf more or less in the bitmap
open(sys.argv[1] + ".bad", "wb").write(data)
PY
    if build/verify/release/grin-rangeproof-verify "$point.bad" | head -1; then echo "ACCEPTED (wrong)"; exit 1; fi
    echo "-- one byte of the receipt changed: must be refused"
    python3 - "$container" <<'PY'
import sys
data = bytearray(open(sys.argv[1], "rb").read())
data[len(data) // 2] ^= 1
open(sys.argv[1] + ".bad", "wb").write(data)
PY
    if build/verify/release/grin-rangeproof-verify "$container.bad" | head -1; then echo "ACCEPTED (wrong)"; exit 1; fi
} 2>&1 | tee "$work/log.txt"
echo "log: $work/log.txt"
