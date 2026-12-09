#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
export PATH="/root/.cargo/bin:$PATH"
bench="$PWD/Source/header-proof-bench"
out="$PWD/build/hf1-bundle"
compile="$PWD/build/hf1-compile"
guest_target="$PWD/build/bench/guest"
host_target="$PWD/build/bench/host"
packer="$host_target/release/research-grin-batch-receipt"
mkdir -p "$out" "$compile"
export CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
export BENCH_HISTORY_LEAF_ID_RS="$compile/leaf-image.rs"

guest_build() {
    local name="$1"
    shift
    CARGO_TARGET_DIR="$guest_target" \
    RUSTFLAGS='-C passes=lower-atomic -C link-arg=-Ttext=0x00200800 -C link-arg=--fatal-warnings -C panic=abort --cfg getrandom_backend="custom"' \
    cargo +risc0 build --offline --locked --manifest-path "$bench/guest/Cargo.toml" \
        --release --target riscv32im-risc0-zkvm-elf --bin "$name" "$@"
}
guest_binary() {
    printf '%s/riscv32im-risc0-zkvm-elf/release/%s\n' "$guest_target" "$1"
}

guest_build history_batch
"$packer" pack "$(guest_binary history_batch)" "$out/batch.elf" | tee "$out/batch.id"
python3 - "$out/batch.id" "$BENCH_HISTORY_LEAF_ID_RS" <<'PY'
from pathlib import Path
import sys

identifier = bytes.fromhex(Path(sys.argv[1]).read_text().strip())
if len(identifier) != 32:
    raise ValueError("Wrong leaf image ID length")
words = [int.from_bytes(identifier[index:index + 4], "little") for index in range(0, 32, 4)]
Path(sys.argv[2]).write_text(repr(words) + "\n")
PY
guest_build history_join --features history
"$packer" pack "$(guest_binary history_join)" "$out/join.elf" | tee "$out/join.id"
CARGO_TARGET_DIR="$host_target" cargo build --offline --locked --manifest-path "$bench/host/Cargo.toml" \
    --release --features producer --bin extend
cp -- "$host_target/release/extend" "$out/extend"
cp -- "$PWD/build/cuda/tools/bin/r0vm" "$out/r0vm"
cp -- "$bench/guest/src/history-genesis-state.bin" "$out/genesis.state"
(
    cd "$out"
    sha256sum -- batch.elf batch.id extend genesis.state join.elf join.id r0vm > SHA256SUMS.txt
    sha256sum --check --quiet SHA256SUMS.txt
)
