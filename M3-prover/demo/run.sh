#!/usr/bin/env bash
# What can be checked without a GPU, using the programs rebuilt by ../reproduce.sh.
# Needs r0vm 3.1.0 (RISC0_SERVER_PATH) for the execution steps.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
W="${WORK:-$PWD/../../M2-programs/build}"
E="$W/host/release/extend"
: "${RISC0_SERVER_PATH:?set RISC0_SERVER_PATH to r0vm 3.1.0}"
unset RISC0_DEV_MODE

echo "1. Receipts made by the original prover verify against the rebuilt recursive program"
"$E" verify-history "$W/join.elf" rehearsal/history-0-32.journal rehearsal/history-0-32.receipt 32
"$E" verify-history "$W/join.elf" rehearsal/history-0-40.journal rehearsal/history-0-40.receipt 40

echo "2. Plan an extension of the point at height 40 by headers 41..48, four per leaf"
rm -rf "$W/demo-extension"
python3 ../tools/extend-point.py point-40.gspoint headers-41-48.bin "$W/demo-extension" 4

echo "3. Execute each leaf (no proving): the program's journal must equal the planned one"
for input in "$W"/demo-extension/leaf-*.input; do
    "$E" batch "$W/batch.elf" "$input" "${input%.input}.expected"
done

echo "4. The context of the Mainnet point reproduces its endpoint in the Python model"
python3 - <<'PY'
import importlib.util
from pathlib import Path
spec = importlib.util.spec_from_file_location("ep", "../tools/extend-point.py")
ep = importlib.util.module_from_spec(spec); spec.loader.exec_module(ep)
journal, _, peaks, frames = ep.read_point(Path("GrinSight-Mainnet-4134220.gsz").read_bytes())
for header in frames:
    ep.model.append(header, peaks)
assert ep.model.summary(frames[-62:], peaks) == journal[-112:]
print("Mainnet endpoint", ep.model.number(frames[-1], 2), "reproduced")
PY
echo "To prove: run $W/demo-extension/plan.sh on a machine with a GPU prover."
