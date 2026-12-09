#!/usr/bin/env bash
# Assemble the release archive of the generators from this tree, after
#   generators/setup.sh cpu
# and with an r0vm built for NVIDIA at M3-prover/from-scratch/cuda/build/cuda/tools/bin/r0vm
# (generators/setup.sh cuda, or a copy of one) and its bundle in generators/build/bundle-cuda.
#
#   generators/make-package.sh <version> <output folder>
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
version="${1:?usage: make-package.sh <version> <output folder>}"
mkdir -p "${2:?usage: make-package.sh <version> <output folder>}"
out="$(cd "$2" && pwd)"
name="GSZKR-generators-$version"
stage="$out/$name"
rm -rf "$stage"; mkdir -p "$stage"
git -C "$root" archive HEAD | tar -x -C "$stage"
built=(
    generators/build/cpu/bin/r0vm
    M3-prover/from-scratch/cuda/build/cuda/tools/bin/r0vm
    M2-programs/build/host/release/extend
    M2-programs/build/host/release/research-grin-batch-receipt
    M2-programs/build/batch.elf M2-programs/build/join.elf
    M4-verifier/build/release/grin-history-verify
    M5-kernel-proof/build/host/release/kprove
    M5-kernel-proof/build/verify/release/grin-kernel-verify
    M6-rangeproof-proof/build/host/release/rprove
    M6-rangeproof-proof/build/verify/release/grin-rangeproof-verify
)
for file in "${built[@]}"; do
    [ -f "$root/$file" ] || { echo "missing: $file"; exit 1; }
    mkdir -p "$stage/$(dirname "$file")"; cp "$root/$file" "$stage/$file"
done
for variant in cpu cuda; do
    [ -d "$here/build/bundle-$variant" ] || { echo "missing: generators/build/bundle-$variant"; exit 1; }
    cp -r "$here/build/bundle-$variant" "$stage/generators/build/"
    rm "$stage/generators/build/bundle-$variant/r0vm"          # the same file as the r0vm above: a link, not a copy
done
ln -s ../cpu/bin/r0vm "$stage/generators/build/bundle-cpu/r0vm"
ln -s ../../../M3-prover/from-scratch/cuda/build/cuda/tools/bin/r0vm "$stage/generators/build/bundle-cuda/r0vm"
(cd "$stage" && bash generators/place-programs.sh > /dev/null)
for variant in cpu cuda; do (cd "$stage/generators/build/bundle-$variant" && sha256sum --check --quiet SHA256SUMS.txt); done
{
    echo "GSZKR generators $version, built $(date -u +%F) from commit $(git -C "$root" rev-parse HEAD)"
    echo "Linux x86-64, $(ldd --version | head -1)"
    echo "r0vm for NVIDIA: $(cat "$root/M3-prover/from-scratch/cuda/build/cuda/ARCH" 2>/dev/null || echo sm_89)"
    echo
    (cd "$stage" && sha256sum "${built[@]}")
} > "$stage/generators/build/BUILT.txt"
(cd "$out" && tar -czf "$name-linux-x64.tar.gz" "$name" && sha256sum "$name-linux-x64.tar.gz" > "$name-SHA256SUMS.txt")
rm -rf "$stage"
ls -la "$out/$name-linux-x64.tar.gz"; cat "$out/$name-SHA256SUMS.txt"
