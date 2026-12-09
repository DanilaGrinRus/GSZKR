#!/usr/bin/env python3
"""Download the Mainnet headers 1..E from ordinary Grin nodes, without a node of your own.

usage: 1b-headers-from-peers.py <E> <hash of header E> <output file> [peer IP ...]

An alternative to 1-headers-from-node.py. It asks peers for headers the way a
syncing node does, 512 at a time, starting at the pinned genesis. Each header
must link to the one before it and extend the header MMR. The run can be
interrupted: started again with the same output file, it checks what is
already there and continues. At the end the hash of header E must be the one
you named, otherwise the file is not accepted.

About 1.7 GB for the whole history. This path has been used for a few
thousand current headers only (it is what extensions use); a download from
genesis has not been run yet.
"""
from pathlib import Path
import sys

from common import GENESIS, frames, model

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import peer  # noqa: E402


def main():
    if len(sys.argv) < 4:
        raise SystemExit(__doc__)
    end, end_hash, out = int(sys.argv[1]), bytes.fromhex(sys.argv[2]), Path(sys.argv[3])
    if end < 1 or len(end_hash) != 32:
        raise SystemExit("give the height and the 32-byte hash of the endpoint")
    if out.exists():
        raise SystemExit(f"{out} already exists")
    partial = out.with_name(out.name + ".partial")
    genesis = GENESIS.read_bytes()
    peaks = []
    model.append(genesis, peaks)
    tip, good = genesis, 0
    if partial.exists():                               # continue: re-check what is there
        with partial.open("rb") as stream:
            try:
                for header in frames(stream):
                    if (model.number(header, 2) != model.number(tip, 2) + 1
                            or header[18:50] != model.header_id(tip) or model.number(header, 2) > end):
                        break
                    model.append(header, peaks)
                    tip = header
                    good = stream.tell()
            except ValueError:
                pass
        with partial.open("r+b") as stream:
            stream.truncate(good)
        print(f"continuing after header {model.number(tip, 2)}", flush=True)

    with partial.open("ab") as target:
        while model.number(tip, 2) < end:
            before = model.number(tip, 2)
            for ip in peer.peers(sys.argv[4:]):
                point = dict(genesis=model.header_id(genesis), height=model.number(tip, 2),
                             total_work=model.number(tip, 226), header_hash=model.header_id(tip),
                             peaks=list(peaks))
                try:
                    for header in peer.stream(ip, point):
                        model.append(header, peaks)
                        target.write(len(header).to_bytes(2, "big") + header)
                        tip = header
                        height = model.number(tip, 2)
                        if height % 51_200 == 0:
                            target.flush()
                            print(f"  {height}", flush=True)
                        if height == end:
                            break
                except (OSError, ValueError) as error:
                    print(f"{ip}: {type(error).__name__}: {error} (at {model.number(tip, 2)})", flush=True)
                target.flush()
                if model.number(tip, 2) == end:
                    break
            if model.number(tip, 2) == before:
                raise SystemExit("no peer gave more headers; run the same command again later")
    if model.header_id(tip) != end_hash:
        raise SystemExit(f"header {end} from the peers is {model.header_id(tip).hex()}, not the hash you named; "
                         f"the file stays as {partial.name}")
    partial.replace(out)
    print(f"wrote headers 1..{end} to {out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
