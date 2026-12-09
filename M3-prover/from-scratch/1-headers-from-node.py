#!/usr/bin/env python3
"""Take the Mainnet headers 1..E out of the database of a stopped Grin node.

usage: 1-headers-from-node.py <data.mdb or a folder that holds it> <E> <hash of header E> <output file>

The LMDB file is read page by page; LMDB itself is not needed. A record counts
as a header only if its key ends with the hash of its value, so stale pages and
other tables are skipped. The chain is then walked back from the header you
named to the pinned genesis, and written out in order. Every header written is
linked to its parent and extends the header MMR named in the next header.

Nothing here checks proof of work: the proof does. What this step fixes is
WHICH chain is proven, and that is decided by the hash you pass. Compare it
with a block explorer and with nodes of two different operators first.
"""
from array import array
from pathlib import Path
from struct import Struct
import sys

from common import GENESIS, PREFIX, model, width

PAGE = 4096
PAGE_HEADER = Struct("<QHHHH")
NODE_HEADER = Struct("<IHH")
U16 = Struct("<H")
HF = 262_080


def version(height):
    return min(5, height // HF + 1)


def records(stream, size, limit):
    """Yield (height, hash, parent, offset in file, length) of header records."""
    pages, rest = divmod(size, PAGE)
    if rest:
        raise ValueError("the file is not a whole number of 4096-byte pages")
    for position in range(pages):
        page = stream.read(PAGE)
        if len(page) != PAGE:
            raise ValueError(f"the file ends early at page {position}")
        address, _, flags, lower, upper = PAGE_HEADER.unpack_from(page)
        if address != position or flags != 2 or not 16 <= lower <= upper <= PAGE:
            continue                                   # not a leaf page
        for slot in range(16, lower, U16.size):
            node = U16.unpack_from(page, slot)[0]
            if not upper <= node <= PAGE - NODE_HEADER.size:
                continue
            length, node_flags, key_length = NODE_HEADER.unpack_from(page, node)
            key_at = node + NODE_HEADER.size
            value_at = key_at + key_length
            # Key: the header hash, bare or after a short table prefix.
            if not 32 <= key_length <= 34 or node_flags or not 400 <= length <= 579 or value_at + length > PAGE:
                continue
            value = page[value_at:value_at + length]
            height = int.from_bytes(value[2:10], "big")
            if height > limit or int.from_bytes(value[:2], "big") != version(height):
                continue
            edge = value[246]
            if (edge != 29 and not 31 <= edge <= 63) or length != width(edge):
                continue
            key = page[value_at - 32:value_at]
            if key == model.header_id(value):
                yield height, key, value[18:50], position * PAGE + value_at, length


def locate(path):
    if path.is_file():
        return path
    found = sorted(path.rglob("data.mdb"), key=lambda item: item.stat().st_size, reverse=True)
    if not found:
        raise SystemExit(f"no data.mdb under {path}")
    return found[0]


def main():
    if len(sys.argv) != 5:
        raise SystemExit(__doc__)
    database = locate(Path(sys.argv[1]))
    end = int(sys.argv[2])
    end_hash = bytes.fromhex(sys.argv[3])
    out = Path(sys.argv[4])
    if end < 1 or len(end_hash) != 32:
        raise SystemExit("give the height and the 32-byte hash of the endpoint")
    if out.exists():
        raise SystemExit(f"{out} already exists")
    genesis = GENESIS.read_bytes()

    count = end + 1
    keys, parents = bytearray(count * 32), bytearray(count * 32)
    offsets, lengths = array("Q", bytes(8 * count)), array("H", bytes(2 * count))
    others = {}                                        # headers of other branches at a height
    seen = 0
    print(f"reading {database} ({database.stat().st_size} bytes)", flush=True)
    with database.open("rb") as stream:
        for height, key, parent, offset, length in records(stream, database.stat().st_size, end):
            seen += 1
            at = slice(height * 32, height * 32 + 32)
            if lengths[height] == 0:
                keys[at], parents[at], offsets[height], lengths[height] = key, parent, offset, length
            elif keys[at] != key:
                others[height, key] = (parent, offset, length)
    print(f"{seen} header records, {len(others)} on other branches", flush=True)

    # Walk back from the named endpoint: this selects the chain.
    tip = end_hash
    for height in range(end, -1, -1):
        at = slice(height * 32, height * 32 + 32)
        if lengths[height] == 0 or keys[at] != tip:
            try:
                parent, offsets[height], lengths[height] = others[height, tip]
            except KeyError:
                raise SystemExit(f"the database has no header {tip.hex()} at height {height}; "
                                 "is the node synced past the endpoint, and is the hash right?")
            keys[at], parents[at] = tip, parent
        tip = bytes(parents[at])
    if bytes(keys[:32]) != model.header_id(genesis) or tip != bytes(32):
        raise SystemExit("the chain does not end at the pinned Mainnet genesis")

    # Write in order, checking the links and the header MMR on the way.
    peaks, previous = [], None
    pending = out.with_name(out.name + ".partial")
    with database.open("rb") as stream, pending.open("wb") as target:
        for height in range(count):
            stream.seek(offsets[height])
            header = stream.read(lengths[height])
            if model.header_id(header) != bytes(keys[height * 32:height * 32 + 32]):
                raise SystemExit(f"the database changed while reading (height {height}); stop the node")
            if height == 0:
                if header != genesis:
                    raise SystemExit("the genesis header differs from the pinned one")
            elif (model.number(header, 2) != height or header[18:50] != model.header_id(previous)
                  or model.number(header, 226) <= model.number(previous, 226)):
                raise SystemExit(f"header {height} does not follow its parent")
            model.append(header, peaks)                # also checks the previous MMR root
            if height:
                target.write(len(header).to_bytes(2, "big") + header)
            previous = header
            if height % 500_000 == 0:
                print(f"  {height}", flush=True)
    pending.replace(out)
    print(f"wrote headers 1..{end} to {out} ({out.stat().st_size} bytes)")
    print(f"endpoint {end} {model.header_id(previous).hex()} total work {model.number(previous, 226)}")


if __name__ == "__main__":
    main()
