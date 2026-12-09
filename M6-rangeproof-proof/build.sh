#!/usr/bin/env bash
# Build the range proof program and its host tool.
#
#   ./build.sh            with RISC Zero's accelerated k256 and sha2
#
# Run ../M2-programs/reproduce.sh once before: it installs the RISC Zero guest
# compiler this script uses (toolchain "grin-history-197"; another installed
# RISC Zero toolchain can be named with TOOLCHAIN=...). Needs network access
# for crates.io and for the git repositories of the patched crates.
# Results in build/: rangeproof_batch.elf (measuring program), rangeproof_leaf.elf and
# rangeproof_join.elf (the receipt), their .id files, host/release/rprove,
# verify/release/grin-rangeproof-verify (with the join image of this build pinned).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
here="$PWD"
toolchain="${TOOLCHAIN:-grin-history-197}"
rustup toolchain list | grep -q "^$toolchain" || { echo "toolchain $toolchain is not installed: run ../M2-programs/reproduce.sh first"; exit 1; }
flags='-C passes=lower-atomic -C link-arg=-Ttext=0x00200800 -C link-arg=--fatal-warnings -C panic=abort --cfg getrandom_backend="custom"'
out="$here/build"
options=(
    --config 'patch.crates-io.k256.git="https://github.com/risc0/RustCrypto-elliptic-curves"'
    --config 'patch.crates-io.k256.tag="k256/v0.13.4-risczero.1"'
    --config 'patch.crates-io.crypto-bigint.git="https://github.com/risc0/RustCrypto-crypto-bigint"'
    --config 'patch.crates-io.crypto-bigint.tag="v0.5.5-risczero.0"'
    --config 'patch.crates-io.sha2.git="https://github.com/risc0/RustCrypto-hashes"'
    --config 'patch.crates-io.sha2.tag="sha2-v0.10.9-risczero.0"')
mkdir -p "$out"
# risc0-build normally sets this; the accelerated crates refuse to compile without it.
export RISC0_FEATURE_bigint2=1
rprove="$here/build/host/release/rprove"
guest="$out/guest/riscv32im-risc0-zkvm-elf/release"
(cd "$here/Source/guest" && CARGO_TARGET_DIR="$out/guest" CARGO_INCREMENTAL=0 RUSTFLAGS="$flags" \
    cargo +"$toolchain" "${options[@]}" build --release --target riscv32im-risc0-zkvm-elf --bin rangeproof_batch --bin rangeproof_leaf)
CARGO_TARGET_DIR="$here/build/host" cargo build --release --manifest-path "$here/Source/host/Cargo.toml"
"$rprove" pack "$guest/rangeproof_batch" "$out/rangeproof_batch.elf" | tee "$out/rangeproof_batch.id"
"$rprove" pack "$guest/rangeproof_leaf" "$out/rangeproof_leaf.elf" | tee "$out/rangeproof_leaf.id"
# The join program has the image ID of the leaf program compiled in.
words() { # <.id file> <as u32 words | as bytes> <out>
    python3 - "$1" "$2" "$3" <<'PY'
import sys
identifier = bytes.fromhex(open(sys.argv[1]).read().strip())
if sys.argv[2] == "words":
    value = [int.from_bytes(identifier[i:i + 4], "little") for i in range(0, 32, 4)]
else:
    value = list(identifier)
open(sys.argv[3], "w").write(repr(value) + "\n")
PY
}
words "$out/rangeproof_leaf.id" words "$out/leaf-image.rs"
(cd "$here/Source/join" && RANGEPROOF_LEAF_ID_RS="$out/leaf-image.rs" CARGO_TARGET_DIR="$out/join" CARGO_INCREMENTAL=0 \
    RUSTFLAGS="$flags" cargo +"$toolchain" build --release --target riscv32im-risc0-zkvm-elf --bin rangeproof_join)
"$rprove" pack "$out/join/riscv32im-risc0-zkvm-elf/release/rangeproof_join" "$out/rangeproof_join.elf" \
    | tee "$out/rangeproof_join.id"
# The verifier pins the join image of this build (a copy of the sources, so the tree stays as it is).
rm -rf "$out/verify-src" && mkdir -p "$out/verify-src/Source" && cp -r "$here/Source/verify" "$out/verify-src/Source/verify"
ln -sfn "$here/vectors" "$out/verify-src/vectors"
{ echo "// Image ID of the join program of this build."; words "$out/rangeproof_join.id" bytes /dev/stdout; } \
    > "$out/verify-src/Source/verify/src/image.rs"
CARGO_TARGET_DIR="$out/verify" cargo build --release --manifest-path "$out/verify-src/Source/verify/Cargo.toml"
echo "programs: $out/rangeproof_batch.elf $out/rangeproof_leaf.elf $out/rangeproof_join.elf"
