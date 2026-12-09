#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

(
    cd build
    sha256sum -c hf1-launch-kit.tar.gz.sha256
)
work="$(mktemp -d build/hf1-package-check.XXXXXX)"
tar -xzf build/hf1-launch-kit.tar.gz -C "$work"
cd "$work"
sha256sum -c SHA256SUMS.txt >checks.log
printf 'checksummed_files=%s\n' "$(wc -l < checks.log)"
test -x bundle/extend
test -x bundle/r0vm
python3 run-hf1-queue.py plan --manifest input/manifest.json --bundle bundle --state state --workers workers.example.json
python3 run-hf1-queue.py plan --manifest smoke/manifest.json --bundle bundle --state smoke-state
