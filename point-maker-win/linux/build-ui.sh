#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
dest=$(realpath "$1")
cd "$(dirname "$0")/.."
unset CARGO_TARGET_DIR
(cd "$dest" && sha256sum runtime/{check,point-worker,r0vm-cpu,r0vm-cuda,verify} data/{early.headers,early.kernels,base62.gspoint,base62.gskpoint,kernel_batch.elf,kernel_join.elf,batch.elf,GrinSight-Mainnet-4134220.gsz,join.elf}) > linux/src/pins.txt
(cd "$dest" && sha256sum runtime/{point-worker,r0vm-cpu,r0vm-cuda,verify} data/{batch.elf,join.elf} data/node/*) > linux/src/node-pins.txt
cargo build --manifest-path linux/Cargo.toml --release --locked

cp linux/target/release/point-driver "$dest/runtime/"
printf '#define DRIVER_SHA "%s"\n' "$(sha256sum "$dest/runtime/point-driver" | cut -d' ' -f1)" > linux/driver.h
gcc -Wall -Wextra -Wno-unused-parameter -O2 -fstack-protector-strong -D_FORTIFY_SOURCE=2 linux/launcher.c -o "$dest/GSZKR-Point-Maker" $(pkg-config --cflags --libs gtk+-3.0)
