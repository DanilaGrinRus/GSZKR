#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Run with the risc0 Rust toolchain and the repository's M6 host packer.
set -euo pipefail
here=$(cd "$(dirname "$0")"/.. && pwd)
repo=$(dirname "$here")
rprove=${RPROVE:-"$repo/M6-rangeproof-proof/build/host/release/rprove"}
if [[ ! -x "$rprove" ]]; then
  cargo build --locked --release --manifest-path "$repo/M6-rangeproof-proof/Source/host/Cargo.toml" --target-dir "$repo/M6-rangeproof-proof/build/host"
fi
cd "$here/transition"
export CARGO_INCREMENTAL=0
export RUSTFLAGS="-C passes=lower-atomic -C link-arg=-Ttext=0x00200800 -C link-arg=--fatal-warnings -C panic=abort --cfg getrandom_backend=\"custom\" --remap-path-prefix=$here=/gszkr --remap-path-prefix=$HOME/.cargo=/cargo"
export CARGO_TARGET_DIR="$here/transition/target"
cargo +risc0 build --release --locked --target riscv32im-risc0-zkvm-elf
out="$CARGO_TARGET_DIR/transition.elf"
id=$("$rprove" pack "$CARGO_TARGET_DIR/riscv32im-risc0-zkvm-elf/release/gszkr-m6-transition" "$out")
[[ "$id" == "df6f256b475196aaf0bb4d37fd0c794a6af7979f9ea5e029a0c8eae6dfdd168f" ]]
cmp "$out" "$here/assets/node/transition.elf"
echo "Transition ELF matches. Image ID $id"
