"""Test vectors for the leaf header verification program (history_batch).

Reads the era windows of fixtures/era-calibration (62 context headers and 256
checked headers each, taken from a Mainnet chain archive), and writes for the
production leaf program:

  vectors/<name>.input     guest input: count u16 | peaks u8 | context u8 | peaks | headers
  vectors/<name>.expected  the journal the guest must commit, computed here in Python

It also writes negative cases: one changed field per rule, with the assertion
the guest must fail on. The journal is computed independently of the guest;
only the header layout and the hash domain are shared.
"""
from hashlib import blake2b
import json
from pathlib import Path
import sys

HEADER_PREFIX = 247
CONTEXT = 62
DOMAIN = b"GRIN history checkpoint v1"


def digest(*parts):
    h = blake2b(digest_size=32)
    for part in parts:
        h.update(part)
    return h.digest()


def number(header, offset):
    return int.from_bytes(header[offset:offset + 8], "big")


def word(value):
    return value.to_bytes(8, "big")


def header_id(header):
    return digest(header[HEADER_PREFIX:])


def nodes(leaves):
    return 2 * leaves - bin(leaves).count("1")


def root(leaves, peaks):
    if not peaks:
        return bytes(32)
    right, *rest = reversed(peaks)
    for peak in rest:
        right = digest(word(nodes(leaves)), peak, right)
    return right


def append(header, peaks):
    height = number(header, 2)
    if height and header[50:82] != root(height, peaks):
        raise ValueError(f"previous MMR root does not match at {height}")
    position = nodes(height)
    insertion = digest(word(position), header[HEADER_PREFIX:])
    pending = height
    while pending & 1:
        position += 1
        insertion = digest(word(position), peaks.pop(), insertion)
        pending >>= 1
    peaks.append(insertion)


def summary(frames, peaks):
    tip = frames[-1]
    h = blake2b(digest_size=32)
    h.update(DOMAIN)
    h.update(tip)
    if number(frames[0], 2) == 0 and len(frames) < CONTEXT:
        # The window still starts at genesis: its own row comes first.
        first = frames[0]
        h.update(first[10:18] + first[226:234] + first[234:238] + bytes([first[246] == 29]))
    for previous, current in zip(frames, frames[1:]):
        h.update(current[10:18])                                       # timestamp
        h.update(word(number(current, 226) - number(previous, 226)))   # work of the block
        h.update(current[234:238])                                     # secondary scaling
        h.update(bytes([current[246] == 29]))                          # secondary PoW
    for peak in peaks:
        h.update(peak)
    return (tip[2:10] + header_id(tip) + tip[226:234]
            + root(number(tip, 2) + 1, peaks) + h.digest())


def parse(data):
    """Input of the calibration program: count u16 | peaks u8 | peaks | headers."""
    count = int.from_bytes(data[:2], "big")
    peak_count = data[2]
    offset = 3
    peaks = [data[offset + 32 * i:offset + 32 * (i + 1)] for i in range(peak_count)]
    offset += 32 * peak_count
    frames = []
    while offset < len(data):
        width = HEADER_PREFIX + (42 * data[offset + 246] + 7) // 8
        frames.append(data[offset:offset + width])
        offset += width
    if len(frames) != CONTEXT + count:
        raise ValueError("unexpected number of headers")
    return count, peaks, frames


def build(count, before_context, frames):
    """Guest input and expected journal for `count` headers after the context."""
    frames = frames[:CONTEXT + count]
    peaks = list(before_context)
    for header in frames[:CONTEXT]:
        append(header, peaks)
    before = summary(frames[:CONTEXT], peaks)
    for header in frames[CONTEXT:]:
        append(header, peaks)
    after = summary(frames[-CONTEXT:], peaks)
    guest_input = (count.to_bytes(2, "big") + bytes([len(before_context), CONTEXT])
                   + b"".join(before_context) + b"".join(frames))
    return guest_input, b"GRINX01\0" + before + after


def flip(frames, index, offset, bit=1):
    changed = list(frames)
    header = bytearray(changed[index])
    header[offset] ^= bit
    changed[index] = bytes(header)
    return changed


def raw_input(count, before_context, frames):
    return (count.to_bytes(2, "big") + bytes([len(before_context), CONTEXT])
            + b"".join(before_context) + b"".join(frames[:CONTEXT + count]))


def same_as_parent(frames, index, start, end):
    changed = list(frames)
    changed[index] = frames[index][:start] + frames[index - 1][start:end] + frames[index][end:]
    return changed


def secondary_after_hf4(frames):
    changed = list(frames)
    header = bytearray(frames[CONTEXT][:HEADER_PREFIX + (42 * 29 + 7) // 8])
    header[246] = 29
    changed[CONTEXT] = bytes(header)
    return changed


# One changed field per rule; the guest must stop with the given message.
# Fields under the proof of work (parent hash, previous root, timestamp) cannot
# be changed in a checked header without also breaking its PoW, and the PoW is
# checked first. Their rules are therefore exercised on a context header, which
# goes through the same code (`State::add`) without a PoW check.
C = CONTEXT          # first checked header
K = 30               # a context header
NEGATIVES = [
    ("height",            lambda f: flip(f, C, 9),                    "height"),
    ("version",           lambda f: flip(f, C, 1),                    "version"),
    ("mmr-growth",        lambda f: same_as_parent(f, C, 210, 218),   "outputs > prior_outputs"),
    ("total-work",        lambda f: flip(f, C, 233),                  "difficulty"),
    ("proof-bytes",       lambda f: flip(f, C, 250),                  "insufficient work"),
    ("field-under-pow",   lambda f: flip(f, C, 100),                  "POW"),
    ("edge-bits",         lambda f: flip(f, C, 246, 0x40),            "edge bits"),
    ("ctx-parent-hash",   lambda f: flip(f, K, 20),                   "parent hash"),
    ("ctx-previous-root", lambda f: flip(f, K, 60),                   "previous MMR root"),
    ("ctx-timestamp",     lambda f: same_as_parent(f, K, 10, 18),     "timestamp"),
]
ONLY_BEFORE_HF4 = [("secondary-scaling", lambda f: flip(f, C, 237), "secondary scaling")]
ONLY_AFTER_HF4 = [("secondary-pow", secondary_after_hf4, "secondary PoW after HF4")]
CENTRE = {"hf1-c32": 430_112, "hf3-c31": 786_379}


def main():
    source = Path(sys.argv[1])
    out = Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    count = int(sys.argv[3]) if len(sys.argv) > 3 else 8
    cases = json.loads((source / "cases.json").read_text())
    index = []
    for case in cases:
        name = case["name"]
        _, peaks, frames = parse((source / f"{name}.input").read_bytes())
        # Keep the checked headers that cross the era boundary in the window.
        first = number(frames[CONTEXT], 2)
        start = 0
        for boundary in (262_080, 524_160, 786_240, 1_048_320, CENTRE.get(name, 0)):
            if first < boundary <= first + 255:
                start = boundary - first - count // 2
        shifted = frames[start:]
        before = list(peaks)
        for header in frames[:start]:
            append(header, before)
        guest_input, expected = build(count, before, shifted)
        (out / f"{name}.input").write_bytes(guest_input)
        (out / f"{name}.expected").write_bytes(expected)
        checked = shifted[CONTEXT:CONTEXT + count]
        kinds = sorted({f"v{int.from_bytes(h[:2], 'big')}-c{h[246]}" for h in checked})
        index.append({"name": name, "first": number(checked[0], 2), "last": number(checked[-1], 2),
                      "headers": count, "kinds": kinds})
        if name in ("hf1-boundary", "hf4-mid"):
            extra = ONLY_BEFORE_HF4 if name == "hf1-boundary" else ONLY_AFTER_HF4
            for label, change, expect in NEGATIVES + extra:
                bad = change(shifted)
                (out / f"{name}.bad-{label}.input").write_bytes(raw_input(count, before, bad))
                index.append({"name": f"{name}.bad-{label}", "valid_journal": f"{name}.expected",
                              "must_fail_with": expect})
    if len(sys.argv) > 4:
        # The first headers of Mainnet: frames with a two-byte length prefix.
        data = Path(sys.argv[4]).read_bytes()
        frames, offset = [], 0
        while len(frames) < 1 + count:
            width = int.from_bytes(data[offset:offset + 2], "big")
            frames.append(data[offset + 2:offset + 2 + width])
            offset += 2 + width

        def genesis_case(frames):
            peaks = []
            append(frames[0], peaks)
            before = summary(frames[:1], peaks)
            for header in frames[1:]:
                append(header, peaks)
            after = summary(frames[-CONTEXT:], peaks)
            return (count.to_bytes(2, "big") + bytes([0, 1]) + b"".join(frames),
                    b"GRINX01\0" + before + after)

        guest_input, expected = genesis_case(frames)
        (out / "genesis.input").write_bytes(guest_input)
        (out / "genesis.expected").write_bytes(expected)
        index.append({"name": "genesis", "first": 1, "last": count, "headers": count,
                      "kinds": sorted({f"v1-c{h[246]}" for h in frames[1:]})})
        wrong = flip(frames, 0, 100)
        (out / "genesis.bad-genesis.input").write_bytes(
            count.to_bytes(2, "big") + bytes([0, 1]) + b"".join(wrong))
        index.append({"name": "genesis.bad-genesis", "valid_journal": "genesis.expected",
                      "must_fail_with": "wrong Mainnet genesis"})
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")
    print(f"{len(index)} cases written to {out}")


if __name__ == "__main__":
    main()
