"""Read the pinned public Mainnet archive without writing out its LMDB member."""
from collections import Counter, defaultdict
from hashlib import blake2b, sha256
import json
from pathlib import Path
from struct import Struct
import sys
import tarfile

OUTPUT = Path(__file__).resolve().parent
POINT = OUTPUT.parents[1] / "Source/chain/headers/points/main.json"
ARCHIVE_SHA256 = "d299ac83f9c079c56283bcef17203e7160349d40e3cca6d69a0aa81ad54cacc0"
MEMBER = "chain_data/multi_lmdb/data.mdb"
HF = 262_080
LOOKBACK = 62
BATCH = 256
PAGE_SIZE = 4096
PAGE_HEADER = Struct("<QHHHH")
NODE_HEADER = Struct("<IHH")
U16 = Struct("<H")
WIRE_HEIGHT = Struct(">HQ")
ZERO_HASH = bytes(32)


def digest(value):
    return blake2b(value, digest_size=32).digest()


def word(value):
    return value.to_bytes(8, "big")


def version(height):
    return min(5, height // HF + 1)


def mmr_size(leaves):
    return 2 * leaves - leaves.bit_count()


def mmr_root(leaves, peaks):
    result = peaks[-1]
    for peak in reversed(peaks[:-1]):
        result = digest(word(mmr_size(leaves)) + peak + result)
    return result


def records(stream, size, limit):
    pages, remainder = divmod(size, PAGE_SIZE)
    if remainder:
        raise ValueError("Unexpected LMDB page alignment")
    for position in range(pages):
        page = stream.read(PAGE_SIZE)
        if len(page) != PAGE_SIZE:
            raise ValueError(f"Premature end at page {position}")
        address, _, flags, lower, upper = PAGE_HEADER.unpack_from(page)
        if address != position or flags != 2 or not 16 <= lower <= upper <= PAGE_SIZE:
            continue
        for offset in range(16, lower, U16.size):
            node = U16.unpack_from(page, offset)[0]
            if not upper <= node <= PAGE_SIZE - NODE_HEADER.size:
                continue
            width, node_flags, key_width = NODE_HEADER.unpack_from(page, node)
            key_at = node + NODE_HEADER.size
            value_at = key_at + key_width
            if key_width != 32 or node_flags or not 400 <= width <= 579 or value_at + width > PAGE_SIZE:
                continue
            ver, height = WIRE_HEIGHT.unpack_from(page, value_at)
            if height > limit or ver != version(height):
                continue
            edge = page[value_at + 246]
            if edge != 29 and not 31 <= edge <= 63:
                continue
            if width != 247 + (42 * edge + 7) // 8:
                continue
            key = page[key_at:value_at]
            wire = page[value_at:value_at + width]
            if key == digest(wire[247:]):
                yield height, key, edge, wire


def describe(counts):
    return [dict(version=ver, edge_bits=edge, count=count) for (ver, edge), count in sorted(counts.items())]


def main():
    archive = Path(sys.argv[1])
    checksum = sha256()
    with archive.open("rb") as source:
        while chunk := source.read(1_048_576):
            checksum.update(chunk)
    if checksum.hexdigest() != ARCHIVE_SHA256:
        raise ValueError("Different public archive")
    point = json.loads(POINT.read_bytes())
    limit = point["height"]
    windows = {
        "hf0-mid": HF // 2, "hf0-last": HF - BATCH,
        "hf1-boundary": HF - BATCH // 2, "hf1-mid": HF + HF // 2, "hf1-c32": 430_096,
        "hf1-last": 2 * HF - BATCH,
        "hf2-boundary": 2 * HF - BATCH // 2, "hf2-mid": 2 * HF + HF // 2,
        "hf2-last": 3 * HF - BATCH,
        "hf3-boundary": 3 * HF - BATCH // 2, "hf3-c31": 786_368, "hf3-mid": 3 * HF + HF // 2,
        "hf3-last": 4 * HF - BATCH,
        "hf4-boundary": 4 * HF - BATCH // 2, "hf4-early": 4 * HF + 8_192,
        "hf4-mid": (4 * HF + limit) // 2,
    }
    wanted = {h for start in windows.values() for h in range(start - LOOKBACK, start + BATCH)}
    wanted_peaks = defaultdict(list)
    for name, start in windows.items():
        wanted_peaks[start - LOOKBACK - 1].append((name, "before_context"))
        wanted_peaks[start - 1].append((name, "before_batch"))

    keys, parents, leaves = (bytearray((limit + 1) * 32) for _ in range(3))
    edges = bytearray(limit + 1)
    alternatives, raw = {}, {}
    physical_records = 0
    with tarfile.open(archive, mode="r|gz") as stream:
        for member in stream:
            if member.name == MEMBER and member.isfile():
                break
        else:
            raise ValueError("Chain LMDB member missing")
        with stream.extractfile(member) as database:
            for height, key, edge, wire in records(database, member.size, limit):
                physical_records += 1
                slot = slice(height * 32, (height + 1) * 32)
                parent = wire[18:50]
                if keys[slot] == key:
                    if parents[slot] != parent or edges[height] != edge:
                        raise ValueError(f"Conflicting header metadata at {height}")
                else:
                    leaf = digest(word(mmr_size(height)) + wire[247:])
                    if keys[slot] == ZERO_HASH:
                        keys[slot], parents[slot], leaves[slot], edges[height] = key, parent, leaf, edge
                    elif alternatives.setdefault((height, key), (parent, leaf, edge)) != (parent, leaf, edge):
                        raise ValueError(f"Conflicting alternate header at {height}")
                if height in wanted and raw.setdefault((height, key), wire) != wire:
                    raise ValueError(f"Conflicting wire headers at {height}")

    anchor, genesis = bytes(point["header_hash"]), bytes(point["genesis"])
    tip = anchor
    canonical = {}
    totals = Counter()
    for height in range(limit, -1, -1):
        slot = slice(height * 32, (height + 1) * 32)
        if keys[slot] == tip:
            parent = bytes(parents[slot])
        else:
            try:
                parent, leaves[slot], edges[height] = alternatives[height, tip]
            except KeyError as error:
                raise ValueError(f"Missing canonical header at {height}") from error
        if height in wanted:
            canonical[height] = raw[height, tip]
        if height == 0 and (tip != genesis or parent != ZERO_HASH):
            raise ValueError("Canonical history terminates at a different genesis")
        totals[version(height), edges[height]] += 1
        tip = parent

    saved_peaks = defaultdict(dict)
    peaks = []
    for height in range(limit + 1):
        if height and height in canonical and canonical[height][50:82] != mmr_root(height, peaks):
            raise ValueError(f"Wrong prev_root at {height}")
        leaf = bytes(leaves[height * 32:(height + 1) * 32])
        position = mmr_size(height)
        merged = height
        while merged & 1:
            position += 1
            leaf = digest(word(position) + peaks.pop() + leaf)
            merged >>= 1
        peaks.append(leaf)
        for name, field in wanted_peaks.get(height, ()):
            saved_peaks[name][field] = [peak.hex() for peak in peaks]
    if peaks != list(map(bytes, point["peaks"])):
        raise ValueError("Rebuilt PMMR peaks differ from the embedded point")

    total = 0
    inventory = {}
    for name, start in windows.items():
        context, end = start - LOOKBACK, start + BATCH - 1
        payload = b"".join(
            len(canonical[height]).to_bytes(2, "big") + canonical[height]
            for height in range(context, end + 1)
        )
        total += len(payload)
        if total >= 9_000_000:
            raise ValueError("Cumulative fixture size exceeded")
        path = OUTPUT / f"{name}.bin"
        if path.exists():
            if path.read_bytes() != payload:
                raise ValueError(f"Existing sample differs: {path}")
        else:
            path.write_bytes(payload)
        mix = Counter((version(height), edges[height]) for height in range(start, end + 1))
        inventory[name] = dict(
            file=path.name, first_context=context, first_batch=start, last_batch=end,
            sha256=sha256(payload).hexdigest(), size=len(payload), batch_counts=describe(mix),
            **saved_peaks[name],
        )
    manifest = dict(
        archive=archive.name, archive_bytes=archive.stat().st_size, archive_member=MEMBER,
        archive_member_bytes=member.size, archive_sha256=ARCHIVE_SHA256, anchor_height=limit,
        anchor_hash=anchor.hex(), genesis=genesis.hex(), counts_include_genesis=True,
        canonical_counts=describe(totals), alternate_header_records=len(alternatives),
        physical_header_records_including_duplicates=physical_records, windows=inventory, window_bytes=total,
    )
    target = OUTPUT / "manifest.json"
    temporary = target.with_suffix(".partial")
    temporary.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temporary.replace(target)
    print(manifest["canonical_counts"])
    print(f"windows={len(inventory)} bytes={total}")


if __name__ == "__main__":
    main()
