#!/usr/bin/env bash
# Build the pinned Point Maker guests, 3.2.0 only. Production never accepts the pilot image.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
out=$(realpath -m "${1:?provide a new directory outside the repository}")
[[ $out != "$root" && $out != "$root"/* ]] || exit 2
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
 cargo build --locked --release --manifest-path pilot049/Cargo.toml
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
repo="$root"
# Build from a clean directory. Do not carry any prior compiler products.
mkdir "$out/src"
mkdir -p "$out/src/src/node"
cp -r "$repo"/{M2-programs,node-guests} "$out/src/"
cp -r "$repo/point-maker-win/transition" "$out/src/"
cp "$repo/point-maker-win/src/node/bridge.rs" "$out/src/src/node/"
cd "$out/src"
root=$PWD
m2=M2-programs/Source/header-proof-bench/guest
guest "$m2" history_batch bounded_batch ''
export BENCH_HISTORY_LEAF_ID_RS="$out/bounded_batch.rs"
guest "$m2" history_join bounded_join '' --features history
guest node-guests/m51/guest bounded51 bounded51 ''
export M51_LEAF="$out/bounded51.rs"
guest node-guests/m51/guest join51 join51 ''
export CUTOVER="$out"
python3 "$repo/node-guests/cutover.py" "$out"
cp "$repo/point-maker-win/src/node/s0.bin" "$out/genesis.bin"
guest node-guests/m51/guest cut_kernel cut_kernel ''
guest node-guests/m51/guest cut_header cut_header ''
guest node-guests/m51/guest pilot_projection pilot_projection ''
# Keep path dependencies inside the temporary guest workspaces. Cargo
# hashes an external path into metadata even when rustc remaps debug paths.
for pair in m5/kernel-core m6/rangeproof-core; do
  p=node-guests/${pair%/*}/guest
  cp -r "node-guests/$pair" "$p/"
  sed -i 's|path = "../|path = "|g' "$p/Cargo.toml"
done
k="--remap-path-prefix=$root/node-guests/m5=/m5"
r="--remap-path-prefix=$root/node-guests/m6=/m6"
guest node-guests/m5/guest kernel_batch kernel_batch "$k" "${opts[@]}"
export KERNEL_LEAF_ID_RS="$out/kernel_batch.rs"
guest node-guests/m5/join kernel_join kernel_join "$k"
guest node-guests/m6/guest rangeproof_leaf rangeproof_leaf "$r" "${opts[@]}"
export RANGEPROOF_LEAF_ID_RS="$out/rangeproof_leaf.rs"
guest node-guests/m6/join rangeproof_join rangeproof_join "$r"
guest transition gszkr-m6-transition transition "--remap-path-prefix=$root/transition=/gszkr --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
# The combined proof depends on the signed-history leaf and both M6 images.
export UNIFIED="$out"
mkdir -p "$root/point-maker-win/src/node"
cp "$repo"/point-maker-win/src/node/{bridge.rs,s0.bin,anchor51.bin} "$root/point-maker-win/src/node/"
pin_image() {
 python3 -c 'from pathlib import Path; import sys; p=Path(sys.argv[1]); p.with_suffix(".pin").write_bytes(bytes.fromhex(p.read_text()))' "$out/$1.id"
}
pin_image rangeproof_leaf
pin_image rangeproof_join
# Cargo includes external path dependency identities in code generation.
# Build the exact same M5 core inside this temporary workspace.
cp -r node-guests/m5/kernel-core node-guests/unified/
sed -i 's|path="../m5/kernel-core"|path="kernel-core"|' node-guests/unified/Cargo.toml
unified_flags="--remap-path-prefix=$root=/unified --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
for name in unified_leaf unified_join unified_root; do
 guest node-guests/unified "$name" "$name" "$unified_flags" "${opts[@]}"
 pin_image "$name"
done
cmp "$out/unified_root.pin" "$repo/M4-verifier/Source/chain/history-verify/src/unified.id"
# The balance of a finished point. Depends on nothing but the pinned unified root.
for name in balance_leaf balance_join balance_update balance_root; do
 guest node-guests/balance "$name" "$name" "--remap-path-prefix=$root=/gszkr --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" "${opts[@]}"
 pin_image "$name"
done
cmp "$out/balance_root.pin" "$repo/M4-verifier/Source/chain/history-verify/src/balanced.id"
if [[ ${GSZKR_TEST_FIXTURE:-0} == 1 ]]; then
 cp "$repo"/pilot049/unified/{fixture.bin,lab_seal.rs} node-guests/unified/src/bin/
 guest node-guests/unified lab_seal lab_seal "$unified_flags" "${opts[@]}"
 pin_image lab_seal
 cmp "$out/lab_seal.pin" "$repo/pilot049/unified/lab_seal.pin"
fi
while read -r name expected; do
 test "$(cat "$out/$name.id")" = "$expected" || { echo "Image mismatch $name" >&2; exit 1; }
 case "$name" in
  bounded_batch) cmp "$out/$name.elf" "$repo/point-maker-win/assets/batch.elf" ;;
  bounded_join) cmp "$out/$name.elf" "$repo/point-maker-win/assets/join.elf" ;;
  pilot_projection) echo "PASS benchmark-only $name"; continue ;;
 esac
 if [[ $name != bounded_join ]]; then
   cmp "$out/$name.elf" "$repo/point-maker-win/assets/node/$name.elf"
 fi
 echo "PASS $name"
done < "$repo/node-guests/IMAGES.txt"
