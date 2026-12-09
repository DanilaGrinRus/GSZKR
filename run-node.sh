#!/usr/bin/env bash
# Run the node of a wallet made by init-wallet.sh (without -e).
#
#   ./run-node.sh [-d DIR] [-u]     DIR: the wallet folder (default ~/gszkr-wallet)
#                                   -u: also serve the test page (its address is printed)
#
# Asks for the wallet password: the node's anchor record is signed with a key
# from the wallet seed. The node listens for the wallet on 127.0.0.1:3413.
# Ctrl+C stops it. For unattended runs the password can be given in GSZKR_PASSWORD.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
DIR="$HOME/gszkr-wallet"
UI=()
while getopts "d:u" opt; do
    case "$opt" in d) DIR="$OPTARG" ;; u) UI=(--ui) ;; *) sed -n '2,10p' "$0"; exit 1 ;; esac
done
BIN="$HERE/shim/target/release/gszkr-node"
[ -x "$BIN" ] || { echo "Not built yet. Run: $HERE/build.sh"; exit 1; }
[ -f "$DIR/grin-wallet.toml" ] || { echo "No wallet in $DIR. Run: $HERE/init-wallet.sh -d $DIR"; exit 1; }
[ ! -f "$DIR/gszkr.toml" ] || ! grep -q '^embedded_node *= *true' "$DIR/gszkr.toml" || {
    echo "This wallet runs the node inside itself ($DIR/gszkr.toml): there is no separate node to start."; exit 1; }
mkdir -p "$DIR/node"
PASS_ARGS=(); [ -z "${GSZKR_PASSWORD:-}" ] || PASS_ARGS=(--pass "$GSZKR_PASSWORD")
exec "$BIN" --dir "$DIR/node" --wallet-dir "$DIR" "${PASS_ARGS[@]}" "${UI[@]}"
