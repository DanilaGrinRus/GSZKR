#!/usr/bin/env bash
# Build the pinned Point Maker guests, including the original 0.4.5 images.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
out=$(realpath -m "${1:-$root/node-guests/build}")
mkdir -p "$out"
rustc +"${TOOLCHAIN:-risc0}" --version | grep -q 'e638c6cfe' || { echo 'unexpected RISC Zero guest compiler' >&2; exit 1; }
export CARGO_INCREMENTAL=0 RISC0_FEATURE_bigint2=1
export CARGO_TARGET_DIR="$out/target"
target=riscv32im-risc0-zkvm-elf
flags='-C passes=lower-atomic -C link-arg=-Ttext=0x00200800 -C link-arg=--fatal-warnings -C panic=abort --cfg getrandom_backend="custom"'
opts=(
 --config 'patch.crates-io.k256.git="https://github.com/risc0/RustCrypto-elliptic-curves"'
 --config 'patch.crates-io.k256.tag="k256/v0.13.4-risczero.1"'
 --config 'patch.crates-io.crypto-bigint.git="https://github.com/risc0/RustCrypto-crypto-bigint"'
 --config 'patch.crates-io.crypto-bigint.tag="v0.5.5-risczero.0"'
 --config 'patch.crates-io.sha2.git="https://github.com/risc0/RustCrypto-hashes"'
 --config 'patch.crates-io.sha2.tag="sha2-v0.10.9-risczero.0"')
if [[ -z ${PACKER:-} ]]; then
 cargo build --locked --release --manifest-path M5-kernel-proof/Source/host/Cargo.toml
 PACKER=$out/target/release/kprove
fi
guest() {
 local path=$1 name=$2 file=$3 remap=$4
 shift 4
 (cd "$path" && RUSTFLAGS="$flags $remap" cargo +"${TOOLCHAIN:-risc0}" build "$@" --release --locked --target "$target" --bin "$name")
 "$PACKER" pack "$CARGO_TARGET_DIR/$target/release/$name" "$out/$file.elf" | tee "$out/$file.id"
 python3 - "$out/$file" <<'PY'
import struct,sys,pathlib
p=pathlib.Path(sys.argv[1])
p.with_suffix('.rs').write_text(str(list(struct.unpack('<8I',bytes.fromhex(p.with_suffix('.id').read_text().strip()))))+'\n')
PY
}
# Verify both the historical ID and the corrected candidate, without
# silently replacing the header pin on existing recursive chains.
guest_src=M2-programs/Source/header-proof-bench/guest
m2="$out/header-v1/header-proof-bench/guest"
mkdir -p "$out/header-v1"
cp -r "$root/M2-programs/Source"/{vendor,research-genesis-receipt} "$out/header-v1/"
mkdir -p "$m2"
cp -r "$guest_src/src" "$guest_src/Cargo.toml" "$guest_src/Cargo.lock" "$m2/"
cp "$m2/src/bin/history_batch.rs.v1" "$m2/src/bin/history_batch.rs"
guest "$m2" history_batch batch ''
export BENCH_HISTORY_LEAF_ID_RS="$out/batch.rs"
guest "$m2" history_join join '' --features history
for f in batch join; do
 cmp "$out/$f.elf" "point-maker-win/assets/$f.elf"
 echo "PASS $f"
done
export CARGO_TARGET_DIR="$out/bounded-target"
guest "$guest_src" history_batch bounded_batch ''
export BENCH_HISTORY_LEAF_ID_RS="$out/bounded_batch.rs"
guest "$guest_src" history_join bounded_join '' --features history
export CARGO_TARGET_DIR="$out/target"
# Rebuild the migration joins with the original public journals and
# the two bounded leaves. Both root proofs must still be verified by zkVM.
export CUTOVER="$out"
python3 node-guests/cutover.py "$out"
guest node-guests/m51/guest bounded51 bounded51 ''
guest node-guests/m51/guest cut_header cut_header ''
guest node-guests/m51/guest cut_kernel cut_kernel ''
# Cargo 1.97 hashes absolute paths for dependencies outside each guest workspace.
# Recreate the original paths in a disposable Linux filesystem. Never overwrite
# a previous build. A pre-mounted copy is accepted only after a recursive diff.
k=/tmp/zerorisk-m5.PIeWb5sk
r=/tmp/grinsight-m6-opt-4149868
prepare() {
 local original=$1 inputs=$2
 if [[ ! -e $original && ! -L $original ]]; then
   mkdir -m 700 "$original"
   cp -r "$inputs" "$original/Source"
 fi
 [[ -d "$original/Source" && ! -L $original && ! -L $original/Source && -O $original ]] || exit 1
 for folder in "$inputs"/*; do
   diff -qr "$folder" "$original/Source/$(basename "$folder")"
 done
}
prepare "$k" node-guests/m5
prepare "$r" node-guests/m6
m5="--remap-path-prefix=$k=/m5"
m6="--remap-path-prefix=$r=/m6"
guest "$k"/Source/guest kernel_batch kernel_batch "$m5" "${opts[@]}"
export KERNEL_LEAF_ID_RS="$out/kernel_batch.rs"
guest "$k"/Source/join kernel_join kernel_join "$m5"
guest node-guests/m51/guest batch51 history51 ''
export M51_LEAF="$out/history51.rs"
guest node-guests/m51/guest join51 join51 ''
guest "$r"/Source/guest rangeproof_leaf rangeproof_leaf "$m6" "${opts[@]}"
export RANGEPROOF_LEAF_ID_RS="$out/rangeproof_leaf.rs"
guest "$r"/Source/join rangeproof_join rangeproof_join "$m6"
guest point-maker-win/transition gszkr-m6-transition transition "--remap-path-prefix=$root/point-maker-win=/gszkr --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
for name in bounded_batch cut_header bounded51 cut_kernel kernel_batch kernel_join history51 join51 rangeproof_leaf rangeproof_join transition; do
 cmp "$out/$name.elf" "$root/point-maker-win/assets/node/$name.elf"
 echo "PASS $name"
done
while read -r name expected; do
 test "$(cat "$out/$name.id")" = "$expected" || { echo "Image mismatch $name" >&2; exit 1; }
done < node-guests/IMAGES.txt
echo "PASS all image IDs"
