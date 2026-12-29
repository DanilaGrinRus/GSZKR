#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Arguments: output directory, GSZKR generators 0.1.0 tar.gz, extracted Point Check sources, Mainnet M6 inputs or assembled 0.4.8 data/node.
set -euo pipefail
echo '0.4.9 packaging requires fresh 3.2.0 Mainnet receipts, prefix cache, demo assets and Point Check.' >&2
exit 1
dest=$(realpath -m "$1")
archive=$(realpath "$2")
check=$(realpath "$3")
node=$(realpath "$4")
cd "$(dirname "$0")/.."
mkdir -p "$dest/data" "$dest/runtime"
cp VERIFY.html GUIDE-0.4.8.md TEST-0.4.8-RU.md NODE-INPUTS-0.4.8.md ESTIMATES-0.4.4.md TEST-0.4.4-RU.md estimate_044.py linux/START.txt "$dest/"
cp ../generators/programs/{kernel_batch.elf,kernel_join.elf} "$dest/data/"
cp assets/{base62.gspoint,base62.gskpoint,early.headers,early.kernels,batch.elf,join.elf,GrinSight-Mainnet-4134220.gsz} "$dest/data"
echo "c7b8bc9e8ab8dfdfe33ad5800d623d7e8f37c2c1c6d280b95d4f1fa8a4d49d57  $archive" | sha256sum -c -
base=GSZKR-generators-0.1.0
tar -xOzf "$archive" "$base/generators/build/cpu/bin/r0vm" > "$dest/runtime/r0vm-cpu"
tar -xOzf "$archive" "$base/M3-prover/from-scratch/cuda/build/cuda/tools/bin/r0vm" > "$dest/runtime/r0vm-cuda"
unset CARGO_TARGET_DIR
cargo build --manifest-path ../M4-verifier/Source/chain/history-verify/Cargo.toml --locked --release
cp ../M4-verifier/Source/chain/history-verify/target/release/grin-history-verify "$dest/runtime/verify"
cargo build --manifest-path ../M6-rangeproof-proof/Source/verify/Cargo.toml --locked --release
cp ../M6-rangeproof-proof/Source/verify/target/release/grin-rangeproof-verify "$dest/runtime/verify-ranges"
cargo build --release --locked
cp target/release/point-worker "$dest/runtime/"
cargo build --manifest-path ../M5-kernel-proof/Source/verify/Cargo.toml --locked --release
cp ../M5-kernel-proof/Source/verify/target/release/grin-kernel-verify "$dest/runtime/verify-kernels"
cargo build --release --locked --manifest-path "$check/point-check/Cargo.toml"
cp "$check/point-check/target/release/gszkr-check" "$dest/runtime/check"
chmod +x "$dest/runtime/"*
python3 node-data.py "$dest" "$node"
bash linux/build-ui.sh "$dest"
