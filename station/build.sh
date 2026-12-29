#!/usr/bin/env bash
# Builds a station folder: build.sh OUT. Provers are added with make-prover.sh
set -euo pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd); cd "$(dirname "$0")/.."
target=${CARGO_TARGET_DIR:-$PWD/target-station}; export CARGO_TARGET_DIR=$target
cargo build --release --locked --manifest-path point-maker-win/Cargo.toml --bin point-worker
cargo build --release --locked --manifest-path M4-verifier/Source/chain/history-verify/Cargo.toml --bin grin-history-verify
mkdir -p "$out/runtime" "$out/provers" "$out/data"
cp "$target/release/point-worker" "$out/runtime/point-worker"
cp "$target/release/grin-history-verify" "$out/runtime/verify"
cp -R point-maker-win/assets/. "$out/data/"
echo "$out"
