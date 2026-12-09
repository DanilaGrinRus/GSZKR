#!/usr/bin/env bash
# Build everything the three generators need, from the sources of this package.
#
#   generators/setup.sh cpu            no video card: r0vm on the processor
#   generators/setup.sh cuda           NVIDIA RTX 40xx, L4 (sm_89)
#   generators/setup.sh cuda sm_120    NVIDIA RTX 50xx
#
# Linux or WSL 2, x86-64. Needs rustup, python3, a C compiler, protoc and network
# access (the RISC Zero toolchain, crates.io; for cuda also NVIDIA's archives and the
# NVIDIA driver).
#
# The programs of the kernel and range proof receipts are NOT rebuilt here: their
# image IDs depend on the build and are pinned in the verifiers, so the files in
# generators/programs are used as they are.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
variant="${1:-}"
case "$variant" in cpu|cuda) ;; *) sed -n 2,7p "${BASH_SOURCE[0]}"; exit 1 ;; esac
arch="${2:-sm_89}"
step() { echo; echo "== $*"; }

step "1. header programs and the prover (M2-programs/reproduce.sh)"
(cd "$root/M2-programs" && bash reproduce.sh)

step "2. r0vm 3.1.0, $variant"
if [ "$variant" = cuda ]; then
    (cd "$root/M3-prover/from-scratch" && CUDA_ARCH="$arch" bash cuda/build-r0vm.sh)
    r0vm="$root/M3-prover/from-scratch/cuda/build/cuda/tools/bin/r0vm"
else
    CARGO_TARGET_DIR="$here/build/cpu/target" cargo install --locked --version 3.1.0 \
        --features disable-dev-mode --root "$here/build/cpu" risc0-r0vm
    r0vm="$here/build/cpu/bin/r0vm"
fi
"$r0vm" --version

step "3. the bundle for the header receipt"
rm -rf "$here/build/bundle-$variant"
(cd "$root/M3-prover/from-scratch" && bash 3-make-bundle.sh "$r0vm" "$here/build/bundle-$variant")

step "4. host tools and verifiers"
for m in M5-kernel-proof M6-rangeproof-proof; do
    CARGO_TARGET_DIR="$root/$m/build/host" cargo build --locked --release --manifest-path "$root/$m/Source/host/Cargo.toml"
done
CARGO_TARGET_DIR="$root/M5-kernel-proof/build/verify" cargo build --locked --release \
    --manifest-path "$root/M5-kernel-proof/Source/verify/Cargo.toml"
# the range proof verifier has no lock file: it is built from a copy, so the tree stays as it is
m6="$root/M6-rangeproof-proof"
rm -rf "$m6/build/verify-src" && mkdir -p "$m6/build/verify-src/Source" && cp -r "$m6/Source/verify" "$m6/build/verify-src/Source/verify"
ln -sfn "$m6/vectors" "$m6/build/verify-src/vectors"
CARGO_TARGET_DIR="$m6/build/verify" cargo build --release --manifest-path "$m6/build/verify-src/Source/verify/Cargo.toml"
CARGO_TARGET_DIR="$root/M4-verifier/build" cargo build --release \
    --manifest-path "$root/M4-verifier/Source/chain/history-verify/Cargo.toml"

step "5. the pinned programs"
bash "$here/place-programs.sh"

echo
echo "done. Next:  source generators/use.sh $variant  &&  generators/test.sh"
