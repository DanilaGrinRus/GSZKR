#!/usr/bin/env bash
# Build a Grin node that starts from a ZK history point.
#
#   ./build-node.sh <1|2|3|4> [work dir]
#   POINT=/kit/base.gszkr ./build-node.sh 4      build that point into the node
#
#   1  headers only                      (patch 0001)
#   2  headers + kernel receipt          (patches 0001 0002)
#   3  final: proven kernels not fetched (patches 0001 0002 0003)
#   4  headers from one file base.gszkr, which the node can also hand to
#      wallets (patches 0001 0004)
#
# The work dir (default ~/gszkr-node) gets the Grin sources and the build;
# the binary ends up in <work dir>/bin/grin-variant-<N>.
set -euo pipefail

V="${1:-}"
case "$V" in 1|2|3|4) ;; *) sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;; esac
HERE="$(cd "$(dirname "$0")" && pwd)"
PKG="$(cd "$HERE/../.." && pwd)"
WORK="${2:-$HOME/gszkr-node}"
BASE=b8904f956b9f93711180f1a1ba10a3003382cb72
PATCHES=(0001-history-point-headers.patch 0002-history-point-kernel-receipt.patch 0003-history-point-skip-proven-kernels.patch)

# --- what has to be installed
[ -d "$HOME/.cargo/bin" ] && PATH="$HOME/.cargo/bin:$PATH"
missing=()
for tool in git cargo cc clang cmake pkg-config; do
    command -v "$tool" >/dev/null 2>&1 || missing+=("$tool")
done
if [ "${#missing[@]}" -gt 0 ]; then
    echo "Not found: ${missing[*]}"
    echo "Debian/Ubuntu:"
    echo "  sudo apt install build-essential cmake git clang llvm pkg-config libssl-dev libncurses5-dev libncursesw5-dev zlib1g-dev"
    echo "Rust (cargo):"
    echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    exit 1
fi
for dir in "$PKG/M4-verifier/Source/chain/history-verify" "$PKG/M5-kernel-proof/Source/verify"; do
    [ -f "$dir/Cargo.toml" ] || { echo "Not found: $dir (run this script from a full copy of the repository)"; exit 1; }
done

# --- Grin sources at the base commit
mkdir -p "$WORK/bin"
if [ ! -d "$WORK/grin/.git" ]; then
    git clone https://github.com/mimblewimble/grin "$WORK/grin"
fi
git -C "$WORK/grin" cat-file -e "$BASE^{commit}" 2>/dev/null || git -C "$WORK/grin" fetch origin staging
SRC="$WORK/grin-variant-$V"
if [ ! -e "$SRC/.git" ]; then
    git -C "$WORK/grin" worktree prune
    git -C "$WORK/grin" worktree add --detach "$SRC" "$BASE"
fi
cd "$SRC"
git checkout -q -f "$BASE"
git clean -qfd
git submodule update --init --recursive

# --- patches
CHOSEN=("${PATCHES[@]:0:$V}")
[ "$V" != 4 ] || CHOSEN=("${PATCHES[0]}" 0004-history-point-one-file-and-serve.patch)
for name in "${CHOSEN[@]}"; do
    patch="$HERE/$name"
    git apply --check "$patch" || { echo "Does not apply: $patch"; exit 1; }
    git apply "$patch"
    echo "applied: $(basename "$patch")"
done

# --- the verifiers come from this copy of the repository, not from the network
REPO='git = "https://github.com/DanilaGrinRus/GSZKR"'
sed -i "s#grin-history-verify = { $REPO#grin-history-verify = { path = \"$PKG/M4-verifier/Source/chain/history-verify\"#" chain/Cargo.toml
sed -i "s#grin-kernel-verify = { $REPO#grin-kernel-verify = { path = \"$PKG/M5-kernel-proof/Source/verify\"#" chain/Cargo.toml
if grep -q 'DanilaGrinRus/GSZKR' chain/Cargo.toml; then
    echo "chain/Cargo.toml still points at the network repository"; exit 1
fi

# Separate variants. Their path dependencies have the same package versions but incompatible APIs.
export CARGO_TARGET_DIR="$WORK/target-variant-$V"
FEATURE=history-point
if [ -n "${POINT:-}" ]; then
    [ "$V" = 4 ] || { echo "POINT belongs to variant 4"; exit 2; }
    GRIN_HISTORY_POINT="$(realpath "$POINT")"; export GRIN_HISTORY_POINT; FEATURE=embedded-point
    echo "point built in: $(sha256sum "$GRIN_HISTORY_POINT")"
fi
cargo build --release --features "$FEATURE"
cp "$CARGO_TARGET_DIR/release/grin" "$WORK/bin/grin-variant-$V"
echo
echo "Built: $WORK/bin/grin-variant-$V"
echo "Run:   $HERE/run-node.sh $V"
