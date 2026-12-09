#!/usr/bin/env bash
# Extend the Mainnet history receipt from height 4 134 220 by COUNT headers on
# the local GPU. Run inside WSL from anywhere:  bash extend-mainnet.sh [COUNT]
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
stand="$(dirname "$here")"
count="${1:-64}"
cd "$stand"
source ./cuda-env.sh
export RISC0_SERVER_PATH="$cuda_stand/tools/bin/r0vm" RAYON_NUM_THREADS="${RAYON_NUM_THREADS:-12}"
unset RISC0_DEV_MODE
bundle="$stand/build/hf1-bundle"
point="$here/GrinSight-Mainnet-4134220.gspoint"
headers="$here/headers-after-4134220-$count.bin"
run="$here/run-$(date +%Y%m%d-%H%M%S)"
mkdir "$run"
{
    echo "== $(date -u +%FT%TZ)  extension by $count headers"
    /usr/lib/wsl/lib/nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader
    "$RISC0_SERVER_PATH" --version
    (cd "$bundle" && sha256sum --check --quiet SHA256SUMS.txt) && echo "bundle matches SHA256SUMS (batch.elf, join.elf, extend, r0vm)"
    [ -f "$headers" ] || python3 -B "$here/fetch-after-point.py" "$point" "$count" "$headers"
    python3 -B "$here/extend-point.py" "$point" "$headers" "$run/plan" 1024
    start=$(date +%s)
    (cd "$run/plan" && BUNDLE="$bundle" bash plan.sh)
    echo "proving and joining took $(( $(date +%s) - start )) s"
    python3 -B - "$run" <<'PY'
import hashlib, sys
from pathlib import Path
run = Path(sys.argv[1]); plan = run / "plan"
last = sorted(plan.glob("step-*.expected"))[-1]
journal = last.read_bytes()
receipt = (plan / last.stem / "history.receipt").read_bytes()
container = b"GRINGP1\0" + journal + receipt
data = b"GRINPT1\0" + len(container).to_bytes(4, "big") + container + (plan / "new-context.bin").read_bytes()
height = int.from_bytes(journal[-112:-104], "big")
out = run / f"GrinSight-Mainnet-{height}.gspoint"
out.write_bytes(data)
print(f"NEW POINT {out.name}: height {height}, hash {journal[-104:-72].hex()}")
print(f"  {len(data)} bytes, receipt {len(receipt)} bytes, sha256 {hashlib.sha256(data).hexdigest()}")
PY
    echo "DONE: $run"
} 2>&1 | tee "$run/log.txt"
