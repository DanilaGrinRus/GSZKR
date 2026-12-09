"""Download the headers that follow a point's endpoint from ordinary Grin Mainnet peers.

usage: fetch-after-point.py <point file> <count> <output file> [peer IP ...]

Every header must link to the previous one and extend the header MMR of the
point (tools/peer.py). Peers are found through the network's seed names;
addresses given on the command line are tried first.
"""
import importlib.util
from pathlib import Path
import struct
import sys

HERE = Path(__file__).resolve().parent


def load(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


peer, ep = load("peer"), load("extend-point")
if len(sys.argv) < 4:
    raise SystemExit(__doc__)
point_file, count, out = Path(sys.argv[1]), int(sys.argv[2]), Path(sys.argv[3])
journal, _, peaks, frames = ep.read_point(point_file.read_bytes())
for header in frames:
    ep.model.append(header, peaks)
tip = frames[-1]
if ep.model.summary(frames[-62:], peaks) != journal[-112:]:
    raise SystemExit("the context does not reproduce the endpoint")
point = {
    "genesis": journal[48:80],
    "height": ep.model.number(tip, 2),
    "total_work": ep.model.number(tip, 226),
    "header_hash": ep.model.header_id(tip),
    "peaks": list(peaks),
}
if out.exists():
    raise SystemExit(f"{out} already exists")
for ip in peer.peers(sys.argv[4:]):
    try:
        headers = peer.download(ip, point, {}, count)
    except (OSError, ValueError) as error:
        print(f"{ip}: {type(error).__name__}: {error}", flush=True)
        continue
    out.write_bytes(b"".join(struct.pack(">H", len(h)) + h for h in headers))
    print(f"{ip}: saved {len(headers)} headers after {point['height']}")
    break
else:
    raise SystemExit("no peer returned the headers")
