#!/usr/bin/env bash
# Build the two programs of the wallet base.
#   ./build.sh
# Gives shim/target/release/gszkr-wallet and shim/target/release/gszkr-node.
# The points in points/ are built into both programs.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
[ -d "$HOME/.cargo/bin" ] && PATH="$HOME/.cargo/bin:$PATH"
missing=()
for tool in cargo cc clang cmake pkg-config; do
    command -v "$tool" >/dev/null 2>&1 || missing+=("$tool")
done
if command -v pkg-config >/dev/null 2>&1; then
    pkg-config --exists openssl 2>/dev/null || missing+=("libssl-dev")
    pkg-config --exists sqlite3 2>/dev/null || missing+=("libsqlite3-dev")
fi
if [ "${#missing[@]}" -gt 0 ]; then
    echo "Not found: ${missing[*]}"
    echo "Debian/Ubuntu:"
    echo "  sudo apt install build-essential cmake git clang llvm pkg-config libssl-dev libsqlite3-dev libncurses5-dev libncursesw5-dev zlib1g-dev"
    echo "Rust (cargo):"
    echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    exit 1
fi
[ -f "$HERE/points/history.gsz" ] || { echo "No history point at $HERE/points/history.gsz"; exit 1; }
( cd "$HERE/shim" && cargo build --release )
echo
echo "Built: $HERE/shim/target/release/gszkr-wallet"
echo "       $HERE/shim/target/release/gszkr-node"
echo "Next:  ./init-wallet.sh"
