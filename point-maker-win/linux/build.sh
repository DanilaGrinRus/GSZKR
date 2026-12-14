#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Arguments: output directory, GSZKR generators 0.1.0 tar.gz, extracted Point Check sources.
set -euo pipefail
dest=$(realpath -m "$1")
archive=$(realpath "$2")
check=$(realpath "$3")
cd "$(dirname "$0")/.."
mkdir -p "$dest/data" "$dest/runtime"
cp VERIFY.html linux/START.txt "$dest/"
cp ../generators/programs/{kernel_batch.elf,kernel_join.elf} "$dest/data/"
cp assets/{base62.gspoint,base62.gskpoint,early.headers,early.kernels,batch.elf,join.elf,GrinSight-Mainnet-4134220.gsz} "$dest/data"
echo "c7b8bc9e8ab8dfdfe33ad5800d623d7e8f37c2c1c6d280b95d4f1fa8a4d49d57  $archive" | sha256sum -c -
base=GSZKR-generators-0.1.0
tar -xOzf "$archive" "$base/generators/build/cpu/bin/r0vm" > "$dest/runtime/r0vm-cpu"
tar -xOzf "$archive" "$base/M3-prover/from-scratch/cuda/build/cuda/tools/bin/r0vm" > "$dest/runtime/r0vm-cuda"
tar -xOzf "$archive" "$base/M4-verifier/build/release/grin-history-verify" > "$dest/runtime/verify"
cargo build --release --locked
cp target/release/point-worker "$dest/runtime/"
cargo build --manifest-path ../M5-kernel-proof/Source/verify/Cargo.toml --locked --release
cp ../M5-kernel-proof/Source/verify/target/release/grin-kernel-verify "$dest/runtime/verify-kernels"
cargo build --release --locked --manifest-path "$check/point-check/Cargo.toml"
cp "$check/point-check/target/release/gszkr-check" "$dest/runtime/check"
chmod +x "$dest/runtime/"*
(cd "$dest" && sha256sum runtime/{check,point-worker,r0vm-cpu,r0vm-cuda,verify} data/{early.headers,early.kernels,base62.gspoint,base62.gskpoint,kernel_batch.elf,kernel_join.elf,batch.elf,GrinSight-Mainnet-4134220.gsz,join.elf}) > linux/src/pins.txt
cargo build --manifest-path linux/Cargo.toml --release --locked
cp linux/target/release/point-driver "$dest/runtime/"
printf '#define DRIVER_SHA "%s"\n' "$(sha256sum "$dest/runtime/point-driver" | cut -d' ' -f1)" > linux/driver.h
gcc -Wall -Wextra -Wno-unused-parameter -O2 -fstack-protector-strong -D_FORTIFY_SOURCE=2 linux/launcher.c -o "$dest/GSZKR-Point-Maker" $(pkg-config --cflags --libs gtk+-3.0)
