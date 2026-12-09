#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
read -r run <build/hf1-readiness-latest.txt
elf=build/hf1-bundle/join.elf
tool=build/hf1-bundle/extend
state="$run/genesis"
"$tool" verify-history "$elf" "$state/final.expected" "$state/final.receipt" 32
if "$tool" verify-history "$elf" "$state/final.expected" "$state/final.receipt" 33 >"$run/wrong-height.log" 2>&1; then
    echo 'Expected a refusal for the wrong final height' >&2
    exit 1
fi
grep -F 'wrong final height' "$run/wrong-height.log"
if "$tool" verify-history "$elf" "$run/hf1/final.expected" "$run/hf1/final.receipt" 262087 >"$run/wrong-genesis.log" 2>&1; then
    echo 'Expected a refusal for a verified non-genesis interval' >&2
    exit 1
fi
grep -F 'history does not start at Mainnet genesis' "$run/wrong-genesis.log"
