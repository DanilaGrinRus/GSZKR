#!/usr/bin/env bash
# Rebuild the two header verification programs and compare their image IDs
# with the ones pinned in wallets (expected/IMAGES.txt).
#
# Needs: Linux x86-64, rustup with a stable toolchain, curl, python3, and
# network access once (toolchain release and crates.io).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
root="$PWD"
work="${WORK:-$root/build}"
mkdir -p "$work"

# 1. The RISC Zero guest compiler, release r0.1.97.0 (rustc e638c6cfe).
toolchain="$work/risc0-rust-1.97.0"
if [ ! -x "$toolchain/bin/rustc" ]; then
    archive="$work/rust-toolchain.tar.gz"
    curl -sSL --fail -o "$archive" \
        https://github.com/risc0/rust/releases/download/r0.1.97.0/rust-toolchain-x86_64-unknown-linux-gnu.tar.gz
    echo "TOOLCHAIN_SHA256  $archive" | sed "s/TOOLCHAIN_SHA256/$(cat "$root/expected/TOOLCHAIN.sha256")/" | sha256sum --check --quiet
    mkdir -p "$toolchain" && tar -xzf "$archive" -C "$toolchain"
fi
"$toolchain/bin/rustc" --version | grep -q 'e638c6cfe' || { echo "unexpected guest compiler"; exit 1; }
rustup toolchain link grin-history-197 "$toolchain" >/dev/null

# 2. Dependencies at the locked versions. Their paths end up in the program
#    (panic locations), so they are remapped to the paths of the original build.
vendor="$work/vendor"
# Reproduce the original pinned images. The bounded-time revision has
# different IDs. See node-guests/reproduce.sh for both revisions.
guest="$work/pinned/header-proof-bench/guest"
mkdir -p "$work/pinned"
cp -r "$root/Source"/{vendor,research-genesis-receipt} "$work/pinned/"
mkdir -p "$guest"
cp -r "$root/Source/header-proof-bench/guest/." "$guest/"
cp "$guest/src/bin/history_batch.rs.v1" "$guest/src/bin/history_batch.rs"
if [ ! -d "$vendor" ]; then
    (cd "$guest" && cargo vendor --locked --versioned-dirs "$vendor" >/dev/null 2>&1)
fi
config="$work/cargo-config.toml"
printf '[source.crates-io]\nreplace-with = "vendored-sources"\n[source.vendored-sources]\ndirectory = "%s"\n' "$vendor" > "$config"
registry=/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f
flags="-C passes=lower-atomic -C link-arg=-Ttext=0x00200800 -C link-arg=--fatal-warnings -C panic=abort --cfg getrandom_backend=\"custom\" --remap-path-prefix=$vendor=$registry"

build_guest() {
    local name="$1"; shift
    (cd "$guest" && CARGO_TARGET_DIR="$work/guest" CARGO_INCREMENTAL=0 RUSTFLAGS="$flags" \
        cargo +grin-history-197 --config "$config" build --offline --locked --release \
        --target riscv32im-risc0-zkvm-elf --bin "$name" "$@" 2>&1 | grep -E '^error|Finished' || true)
}

# 3. The packer (adds the RISC Zero kernel and prints the image ID).
CARGO_TARGET_DIR="$work/host" cargo build --locked --release --features producer \
    --manifest-path "$root/Source/header-proof-bench/host/Cargo.toml" 2>&1 | grep -E '^error|Finished' || true
packer="$work/host/release/research-grin-batch-receipt"

# 4. Leaf program, then the recursive program with the leaf's image ID built in.
build_guest history_batch
batch_id=$("$packer" pack "$work/guest/riscv32im-risc0-zkvm-elf/release/history_batch" "$work/batch.elf")
python3 - "$batch_id" "$work/leaf-image.rs" <<'PY'
import sys
identifier = bytes.fromhex(sys.argv[1])
words = [int.from_bytes(identifier[i:i + 4], "little") for i in range(0, 32, 4)]
open(sys.argv[2], "w").write(repr(words) + "\n")
PY
export BENCH_HISTORY_LEAF_ID_RS="$work/leaf-image.rs"
build_guest history_join --features history
join_id=$("$packer" pack "$work/guest/riscv32im-risc0-zkvm-elf/release/history_join" "$work/join.elf")

# 5. Compare.
status=0
check() {
    local name="$1" id="$2" file="$3"
    local want_id want_sha have_sha
    want_id=$(awk -v n="$name" '$1==n {print $3}' "$root/expected/IMAGES.txt")
    want_sha=$(awk -v n="$name" '$1==n {print $5}' "$root/expected/IMAGES.txt")
    have_sha=$(sha256sum "$file" | cut -d' ' -f1)
    if [ "$id" = "$want_id" ] && [ "$have_sha" = "$want_sha" ]; then
        echo "MATCH     $name  $id"
    else
        echo "MISMATCH  $name  got $id ($have_sha), want $want_id ($want_sha)"; status=1
    fi
}
check history_batch "$batch_id" "$work/batch.elf"
check history_join "$join_id" "$work/join.elf"
exit $status
