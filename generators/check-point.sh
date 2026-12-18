#!/usr/bin/env bash
# The publishing rules of grin-rfcs#96 §6.4, variant A: three checks a point must pass
# before it is published or put into a wallet, whoever made it.
#
#   generators/check-point.sh <point.gspoint> [peer IP ...]
#
#   1. the standalone verifier accepts the point (receipt and context);
#   2. at least 3 Mainnet peers follow a chain that contains its endpoint E;
#   3. E is at least 5 100 blocks below the tip of those peers.
#
# Needs the verifier (generators/setup.sh, or the release archive) and python3 with
# network access to ordinary Grin nodes (port 3414). NEED, DEPTH and TRIES change 2 and 3.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
point="${1:?usage: generators/check-point.sh <point.gspoint> [peer IP ...]}"
shift
verifier="$root/M4-verifier/build/release/grin-history-verify"
[ -x "$verifier" ] || { echo "no verifier at $verifier: run generators/setup.sh first, or use the release archive"; exit 2; }

echo "== 1. receipt and context"
if ! out="$("$verifier" "$point" 2>&1)"; then echo "$out"; echo "FAIL: the verifier refused the point"; exit 1; fi
echo "$out"
grep -q '^VALID point' <<<"$out" || { echo "FAIL: a point file (receipt and context) is needed, not a bare receipt"; exit 1; }

echo
echo "== 2 and 3. on the public chain, deep enough"
GSZKR_VERIFY="$verifier" python3 "$here/check-point-peers.py" "$point" "$@"

echo
echo "PASS"
sha256sum "$point"
