"""Checks 2 and 3 of the publishing rules (grin-rfcs#96 §6.4) over the Grin peer protocol.

usage: check-point-peers.py <point file> [peer IP ...]

Asks ordinary Mainnet peers for the headers that follow the point's endpoint E,
with the message nodes use to sync. A peer whose chain contains E answers with
headers that link to E; one whose chain does not, answers with none that do.
A point passes if NEED peers each return at least DEPTH linked headers: then E
is on the chain they follow, and at least DEPTH blocks below its tip.

Peers are found through the network's seed names; addresses given on the
command line are tried first. Environment: NEED (default 3), DEPTH (5100),
TRIES (12 peers at most).
"""
import importlib.util
import os
from pathlib import Path
import struct
import sys

TOOLS = Path(__file__).resolve().parent.parent / "M3-prover" / "tools"


def load(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), TOOLS / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


if len(sys.argv) < 2:
    raise SystemExit(__doc__)
need, depth, tries = (int(os.environ.get(k, d)) for k, d in (("NEED", 3), ("DEPTH", 5100), ("TRIES", 12)))
peer, ep = load("peer"), load("extend-point")
journal, _, peaks, frames = ep.read_point(Path(sys.argv[1]).read_bytes())
for header in frames:
    ep.model.append(header, peaks)
tip = frames[-1]
if ep.model.summary(frames[-62:], peaks) != journal[-112:]:
    raise SystemExit("FAIL: the context does not reproduce the endpoint")
point = {
    "genesis": journal[48:80],
    "height": ep.model.number(tip, 2),
    "total_work": ep.model.number(tip, 226),
    "header_hash": ep.model.header_id(tip),
    "peaks": list(peaks),
}
print(f"endpoint  height {point['height']}  header_hash {point['header_hash'].hex()}")

confirmed, other, shallow = [], [], []
for number, ip in enumerate(peer.peers(sys.argv[2:])):
    if number >= tries or len(confirmed) >= need:
        break
    count = 0
    try:
        for _ in peer.stream(ip, point):
            count += 1
            if count >= depth:
                break
    except (OSError, ValueError, struct.error) as error:
        if count < depth:
            print(f"  {ip:<16} stopped after {count} headers ({type(error).__name__}: {error})")
            continue
    if count >= depth:
        confirmed.append(ip)
        print(f"  {ip:<16} continues E, at least {depth} headers after it")
    elif count == 0:
        other.append(ip)
        print(f"  {ip:<16} has no headers after E: another chain, or not synced")
    else:
        shallow.append(ip)
        print(f"  {ip:<16} only {count} headers after E")

print(f"confirmed by {len(confirmed)} of {need} needed; other chain {len(other)}; too shallow {len(shallow)}")
if other:
    print("WARNING: some peers do not continue E; look at them before publishing")
if len(confirmed) < need:
    if shallow and not other:
        raise SystemExit(f"FAIL: E is less than {depth} blocks below the tip of the peers")
    raise SystemExit("FAIL: not enough peers confirm E")
