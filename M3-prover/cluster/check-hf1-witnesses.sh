#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
source ./cuda-env.sh
bundle="$PWD/build/hf1-bundle"
export RISC0_SERVER_PATH="$bundle/r0vm" RAYON_NUM_THREADS=12 TMPDIR="$PWD/build/scratch"
unset RISC0_DEV_MODE
(
    cd "$bundle"
    sha256sum --check --quiet SHA256SUMS.txt
)
cmp "$bundle/genesis.state" build/hf1-rehearsal/start.state
cmp "$bundle/genesis.state" build/hf1-input/start.state
for set in build/hf1-rehearsal build/hf1-rehearsal/{hf1,hf2,hf3,hf4,extend}; do
    for input in "$set"/*.input; do
        printf 'execute=%s\n' "$input"
        "$bundle/extend" batch "$bundle/batch.elf" "$input" "${input%.input}.expected"
    done
done
# Include one full input near genesis, one interior window and the shortened last batch.
for base in b0000 b0128 b0255; do
    input="build/hf1-input/$base.input"
    printf 'execute=%s\n' "$input"
    "$bundle/extend" batch "$bundle/batch.elf" "$input" "${input%.input}.expected"
done
