#!/usr/bin/env bash
# Create a wallet and the settings of its node.
#
#   ./init-wallet.sh [-d DIR] [-s full|light|minimal|gszk] [-e] [-r]
#
#   -d  wallet folder                        (default ~/gszkr-wallet)
#   -s  how much of the state the node downloads   (default full; see README.md)
#   -e  run the node inside the wallet process, no HTTP
#       (default: the node is its own program, DIR/node, started by run-node.sh)
#   -r  restore from a recovery phrase instead of making a new one
#
# Asks for a new password and prints the recovery phrase: write it down.
# For unattended runs the password can be given in GSZKR_PASSWORD.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
DIR="$HOME/gszkr-wallet"; STATE=full; EMBEDDED=0; INIT_ARGS=()
while getopts "d:s:er" opt; do
    case "$opt" in
        d) DIR="$OPTARG" ;;
        s) STATE="$OPTARG" ;;
        e) EMBEDDED=1 ;;
        r) INIT_ARGS+=("-r") ;;
        *) sed -n '2,14p' "$0"; exit 1 ;;
    esac
done
case "$STATE" in full|light|minimal|gszk) ;; *) echo "-s: full, light, minimal or gszk"; exit 1 ;; esac
BIN="$HERE/shim/target/release/gszkr-wallet"
[ -x "$BIN" ] || { echo "Not built yet. Run: $HERE/build.sh"; exit 1; }
[ ! -f "$DIR/grin-wallet.toml" ] || { echo "There is a wallet in $DIR already."; exit 1; }
mkdir -p "$DIR"
PASS_ARGS=(); [ -z "${GSZKR_PASSWORD:-}" ] || PASS_ARGS=(-p "$GSZKR_PASSWORD")
"$BIN" "${PASS_ARGS[@]}" --top_level_dir "$DIR" init "${INIT_ARGS[@]}"
[ -f "$DIR/grin-wallet.toml" ] || { echo "init did not leave $DIR/grin-wallet.toml"; exit 1; }
echo
echo "Wallet: $DIR"
if [ "$EMBEDDED" = 1 ]; then
    printf 'embedded_node = true\nstate = "%s"\n' "$STATE" > "$DIR/gszkr.toml"
    echo "The node runs inside the wallet and keeps its data in $DIR/embedded_node."
    echo "Every command starts it and waits until it is synced:"
    echo "  $BIN --top_level_dir $DIR info"
else
    mkdir -p "$DIR/node"
    printf 'state = "%s"\n' "$STATE" > "$DIR/node/gszkr.toml"
    echo "The node is a separate program with its data in $DIR/node. Start it and leave it running:"
    echo "  $HERE/run-node.sh -d $DIR"
    echo "then, in another terminal:"
    echo "  $BIN --top_level_dir $DIR info"
fi
