#!/usr/bin/env bash
# Build r0vm 3.1.0 with CUDA for one GPU generation.
#
#   CUDA_ARCH=sm_89 ./build-r0vm.sh      # RTX 40xx, L4 (default)
#   CUDA_ARCH=sm_120 ./build-r0vm.sh     # RTX 50xx
#
# Needs: Linux x86-64, rustup, python3, protoc (3.21 or newer), libclang, an
# NVIDIA driver with libcuda, and network access (CUDA archives from NVIDIA,
# crates from crates.io). The result is ./build/cuda/tools/bin/r0vm.
# A build for one generation does not run on another: build for the cards you
# will prove on and try it there with a short job before starting a long run.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
arch="${CUDA_ARCH:-sm_89}"
[ "${1:-}" = "--reuse-toolkit" ] || python3 prepare-cuda.py
stand="$PWD/build/cuda"
export CUDA_HOME="$stand/toolkit" CUDA_PATH="$stand/toolkit"
export PATH="$CUDA_HOME/bin:$PATH"
[ -e "$CUDA_HOME/lib64" ] || ln -s lib "$CUDA_HOME/lib64"
driver=""
for dir in /usr/lib/wsl/lib /usr/lib/x86_64-linux-gnu /usr/lib64; do
    if [ -e "$dir/libcuda.so" ] || [ -e "$dir/libcuda.so.1" ]; then driver="$dir"; break; fi
done
[ -n "$driver" ] || { echo "libcuda not found: install the NVIDIA driver first"; exit 1; }
mkdir -p "$stand/driver/lib64" "$stand/driver-cache"
[ -e "$driver/libcuda.so" ] && ln -sfn "$driver/libcuda.so" "$stand/driver/lib64/libcuda.so" \
    || ln -sfn "$driver/libcuda.so.1" "$stand/driver/lib64/libcuda.so"
export CUDA_LIBRARY_PATH="$stand/driver:$CUDA_HOME"
export LD_LIBRARY_PATH="$CUDA_HOME/lib:$driver${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export LIBRARY_PATH="$CUDA_HOME/lib:$stand/driver/lib64:$driver${LIBRARY_PATH:+:$LIBRARY_PATH}"
export CUDA_CACHE_PATH="$stand/driver-cache"
export CARGO_TARGET_DIR="$stand/target" CARGO_INCREMENTAL=0
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export NVCC_APPEND_FLAGS="-arch=$arch"
nvcc --version
cargo install --locked --version 3.1.0 --features cuda,disable-dev-mode --root "$stand/tools" risc0-r0vm
"$stand/tools/bin/r0vm" --version
echo "built for $arch: $stand/tools/bin/r0vm"
