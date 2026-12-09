#!/usr/bin/env bash
# Build the kernel program and its host tool.
#
#   ./build.sh            with RISC Zero's accelerated k256 and sha2 (the default)
#   PLAIN=1 ./build.sh    without them, to see what the acceleration is worth
#
# Run ../M2-programs/reproduce.sh once before: it installs the RISC Zero guest
# compiler this script uses (toolchain "grin-history-197"; another installed RISC Zero
# toolchain can be named with TOOLCHAIN=...). Needs network
# access for crates.io and for the two git repositories of the patched crates.
# Results: build/kernel_batch.elf, build/kernel_join.elf, their .id files, build/host/release/kprove
# (with PLAIN=1: build/plain/...).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
here="$PWD"
toolchain="${TOOLCHAIN:-grin-history-197}"
rustup toolchain list | grep -q "^$toolchain" || { echo "toolchain $toolchain is not installed: run ../M2-programs/reproduce.sh first"; exit 1; }
flags='-C passes=lower-atomic -C link-arg=-Ttext=0x00200800 -C link-arg=--fatal-warnings -C panic=abort --cfg getrandom_backend="custom"'
out="$here/build"
source_dir="$here/Source"
options=(--locked
    --config 'patch.crates-io.k256.git="https://github.com/risc0/RustCrypto-elliptic-curves"'
    --config 'patch.crates-io.k256.tag="k256/v0.13.4-risczero.1"'
    --config 'patch.crates-io.crypto-bigint.git="https://github.com/risc0/RustCrypto-crypto-bigint"'
    --config 'patch.crates-io.crypto-bigint.tag="v0.5.5-risczero.0"'
    --config 'patch.crates-io.sha2.git="https://github.com/risc0/RustCrypto-hashes"'
    --config 'patch.crates-io.sha2.tag="sha2-v0.10.9-risczero.0"')
if [ "${PLAIN:-0}" = 1 ]; then
    out="$here/build/plain"
    source_dir="$out/Source"
    mkdir -p "$out"
    rm -rf -- "$source_dir"
    cp -r -- "$here/Source" "$source_dir"
    rm -f -- "$source_dir/guest/Cargo.lock"            # the lock file names the patched crates
    options=()
fi
mkdir -p "$out"
# risc0-build normally sets this; the accelerated crates refuse to compile without it.
[ "${PLAIN:-0}" = 1 ] || export RISC0_FEATURE_bigint2=1
(cd "$source_dir/guest" && CARGO_TARGET_DIR="$out/guest" CARGO_INCREMENTAL=0 RUSTFLAGS="$flags" \
    cargo +"$toolchain" "${options[@]}" build --release --target riscv32im-risc0-zkvm-elf --bin kernel_batch)
CARGO_TARGET_DIR="$here/build/host" cargo build --locked --release --manifest-path "$here/Source/host/Cargo.toml"
"$here/build/host/release/kprove" pack "$out/guest/riscv32im-risc0-zkvm-elf/release/kernel_batch" "$out/kernel_batch.elf" \
    | tee "$out/kernel_batch.id"
# The join program has the image ID of the leaf program compiled in.
python3 - "$out/kernel_batch.id" "$out/leaf-image.rs" <<'PY'
import sys
identifier = bytes.fromhex(open(sys.argv[1]).read().strip())
words = [int.from_bytes(identifier[i:i + 4], "little") for i in range(0, 32, 4)]
open(sys.argv[2], "w").write(repr(words) + "\n")
PY
(cd "$source_dir/join" && KERNEL_LEAF_ID_RS="$out/leaf-image.rs" CARGO_TARGET_DIR="$out/join" CARGO_INCREMENTAL=0 \
    RUSTFLAGS="$flags" cargo +"$toolchain" build --locked --release --target riscv32im-risc0-zkvm-elf --bin kernel_join)
"$here/build/host/release/kprove" pack "$out/join/riscv32im-risc0-zkvm-elf/release/kernel_join" "$out/kernel_join.elf" \
    | tee "$out/kernel_join.id"
echo "programs: $out/kernel_batch.elf $out/kernel_join.elf"
