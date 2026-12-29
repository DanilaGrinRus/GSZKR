#!/usr/bin/env bash
# Run a node built by build-node.sh on Mainnet, starting from a history point.
#
#   ./run-node.sh <1|2|3|4> [--point FILE] [--listen ADDRESS:PORT] [--kernel-point FILE]
#                 [--kernel-history FILE] [--work DIR] [--data DIR] [--tui]
#
#   --point         history point file; default: the Mainnet point shipped in
#                   this repository (M3-prover/demo)
#   --kernel-point  kernel receipt for the endpoint of that point; needed for
#                   the kernel features of variants 2 and 3
#   --kernel-history  signed kernel history (.gsk51) for the same endpoint;
#                   variant 3 downloads all kernels without it
#   --listen        variant 4 only: hand the point to wallets on this address,
#                   for example 127.0.0.1:3425; off by default
#   --work          work dir given to build-node.sh (default ~/gszkr-node)
#   --data          node data dir (default <work>/data-variant-<N>)
#   --tui           keep Grin's text UI (default: plain log on the terminal)
#
# The data dir is separate from any Grin node you already run, but the ports
# are the standard ones (3413-3415): stop the other node first.
# Stop with Ctrl+C. Run again with the same arguments to continue.
set -euo pipefail

V="${1:-}"
case "$V" in 1|2|3|4) shift ;; *) sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;; esac
HERE="$(cd "$(dirname "$0")" && pwd)"
PKG="$(cd "$HERE/../.." && pwd)"
WORK="$HOME/gszkr-node"; DATA=""; KPOINT=""; KHIST=""; LISTEN=""; TUI=false
# Variant 4 without --point uses the point it was built with.
POINT=""
[ "$V" = 4 ] || POINT="$PKG/M3-prover/demo/GrinSight-Mainnet-4134220.gsz"
while [ $# -gt 0 ]; do
    case "$1" in
        --point) POINT="$2"; shift 2 ;;
        --kernel-point) KPOINT="$2"; shift 2 ;;
        --kernel-history) KHIST="$2"; shift 2 ;;
        --listen) LISTEN="$2"; shift 2 ;;
        --work) WORK="$2"; shift 2 ;;
        --data) DATA="$2"; shift 2 ;;
        --tui) TUI=true; shift ;;
        *) echo "unknown argument: $1"; exit 2 ;;
    esac
done
BIN="$WORK/bin/grin-variant-$V"
[ -x "$BIN" ] || { echo "Not built yet: $BIN"; echo "Run: $HERE/build-node.sh $V"; exit 1; }
if [ -n "$POINT" ]; then
    [ -f "$POINT" ] || { echo "No such point file: $POINT"; exit 1; }
    POINT="$(cd "$(dirname "$POINT")" && pwd)/$(basename "$POINT")"
fi
[ -z "$LISTEN" ] || [ "$V" = 4 ] || { echo "--listen belongs to variant 4"; exit 2; }
if [ -n "$KPOINT" ]; then
    [ "$V" != 1 ] && [ "$V" != 4 ] || { echo "Variant $V does not take a kernel point"; exit 2; }
    [ -f "$KPOINT" ] || { echo "No such kernel point file: $KPOINT"; exit 1; }
    KPOINT="$(cd "$(dirname "$KPOINT")" && pwd)/$(basename "$KPOINT")"
elif [ "$V" != 1 ] && [ "$V" != 4 ]; then
    echo "No --kernel-point given: variant $V will run as variant 1 does."
    echo "Use --point and --kernel-point with matching data/node/base.gsz and base.gskpoint files."
fi
if [ -n "$KHIST" ]; then
    [ "$V" = 3 ] && [ -n "$KPOINT" ] || { echo "--kernel-history belongs to variant 3 with --kernel-point"; exit 2; }
    [ -f "$KHIST" ] || { echo "No such kernel history file: $KHIST"; exit 1; }
    KHIST="$(cd "$(dirname "$KHIST")" && pwd)/$(basename "$KHIST")"
elif [ "$V" = 3 ] && [ -n "$KPOINT" ]; then
    echo "No --kernel-history given: the node will download all kernels."
    echo "Use the matching data/node/base.gsk51 file."
fi
DATA="${DATA:-$WORK/data-variant-$V}"
mkdir -p "$DATA"; cd "$DATA"

# --- configuration: made once, the point lines are rewritten on every run
[ -f grin-server.toml ] || "$BIN" server config >/dev/null
sed -i '/^history_point = /d; /^history_point_listen = /d; /^kernel_point = /d; /^kernel_history = /d; /^skip_proven_kernels = /d' grin-server.toml
add=""
[ -z "$POINT" ] || add="history_point = \"$POINT\""
[ -z "$LISTEN" ] || add="$add\nhistory_point_listen = \"$LISTEN\""
[ -z "$KPOINT" ] || add="$add\nkernel_point = \"$KPOINT\""
[ -z "$KHIST" ] || add="$add\nkernel_history = \"$KHIST\""
[ -z "$KPOINT" ] || [ "$V" != 3 ] || add="$add\nskip_proven_kernels = true"
sed -i "s#^\[server\]\$#[server]\n$add#" grin-server.toml
sed -i "s/^run_tui = .*/run_tui = $TUI/" grin-server.toml
[ -z "$POINT" ] || grep -q '^history_point = ' grin-server.toml || { echo "could not write the point into grin-server.toml"; exit 1; }

echo "node:  $BIN"
echo "data:  $DATA   (log: $DATA/grin-server.log)"
echo "point: ${POINT:-built in}"
[ -z "$LISTEN" ] || echo "point for wallets: $LISTEN"
[ -z "$KPOINT" ] || echo "kernel point: $KPOINT"
[ -z "$KHIST" ] || echo "kernel history: $KHIST"
echo
exec "$BIN" server run
