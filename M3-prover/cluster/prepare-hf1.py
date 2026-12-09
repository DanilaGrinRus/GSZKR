"""Prepare HF1 proof jobs from the pinned public archive and rehearsal fixtures."""
import argparse
from collections import deque
from hashlib import sha256
from itertools import islice
import json
from pathlib import Path
from runpy import run_path
from stat import S_ISREG
import tarfile

ROOT = Path(__file__).resolve().parent
FIXTURES = ROOT / "fixtures" / "era-archive"
POINT = ROOT / "Source" / "chain" / "headers" / "points" / "main.json"
GENESIS = ROOT / "Source" / "research-genesis-receipt" / "guest" / "src" / "mainnet-genesis.bin"
FIRST_HEADERS = ROOT / "Source" / "chain" / "headers" / "tests" / "mainnet" / "first-4100-headers.bin"
ARCHIVE = ROOT.parents[2] / "TestChains" / "mainnet-chain-20261128.tar.gz"
PUBLISHED = ROOT / "build" / "hf1-input"
REHEARSAL = ROOT / "build" / "hf1-rehearsal"
HF1 = 262_080
CONTEXT = 62
MAX_JOB = 1024
ZERO_HASH = bytes(32)
MAX_STAND_BYTES = 10_000_000_000

fixture_tools = run_path(str(ROOT / "prepare-era-calibration.py"))
archive_tools = run_path(str(FIXTURES / "extract.py"))
append = fixture_tools["append"]
digest = fixture_tools["digest"]
header_id = fixture_tools["header_id"]
nodes = fixture_tools["nodes"]
number = fixture_tools["number"]
read_frames = fixture_tools["read_frames"]
root = fixture_tools["root"]
word = fixture_tools["word"]


def sha(value):
    return sha256(value).hexdigest()


def put(path, value):
    if path.exists():
        if path.read_bytes() != value:
            raise ValueError(f"Existing file differs: {path}")
        return
    pending = path.with_suffix(path.suffix + ".partial")
    with pending.open("wb") as stream:
        stream.write(value)
    pending.replace(path)


def stand_bytes():
    total = 0
    for entry in ROOT.rglob("*"):
        try:
            attributes = entry.lstat()
        except FileNotFoundError:
            continue  # Other jobs on the stand can replace temporary build files.
        if S_ISREG(attributes.st_mode):
            total += attributes.st_size
    return total


def extract_headers(archive, stop):
    """Keep only the requested initial wire headers and verify the whole pinned prefix."""
    checksum = sha256()
    with archive.open("rb") as stream:
        while block := stream.read(1_048_576):
            checksum.update(block)
    if checksum.hexdigest() != archive_tools["ARCHIVE_SHA256"]:
        raise ValueError("Different Mainnet archive")
    point = json.loads(POINT.read_bytes())
    limit = point["height"]
    if not 0 < stop <= limit:
        raise ValueError("Target outside the pinned Mainnet range")
    anchor_headers = list(map(bytes, point["context"]))
    context = {number(header, 2): header for header in anchor_headers}
    keys, parents, leaves = (bytearray((limit + 1) * 32) for _ in range(3))
    alternatives = {}
    early = [None] * (stop + 1)
    archived_context = {}
    with tarfile.open(archive, mode="r|gz") as stream:
        for member in stream:
            if member.name == archive_tools["MEMBER"] and member.isfile():
                break
        else:
            raise ValueError("Chain LMDB member missing")
        with stream.extractfile(member) as data:
            for height, key, _, wire in archive_tools["records"](data, member.size, limit):
                slot = slice(height * 32, (height + 1) * 32)
                parent = wire[18:50]
                if keys[slot] == key:
                    if parents[slot] != parent or (height <= stop and early[height] != wire):
                        raise ValueError(f"Conflicting duplicate record at {height}")
                else:
                    leaf = digest(word(nodes(height)), wire[247:])
                    if keys[slot] == ZERO_HASH:
                        keys[slot], parents[slot], leaves[slot] = key, parent, leaf
                        if height <= stop:
                            early[height] = wire
                    else:
                        record = parent, leaf, wire if height <= stop else None
                        if alternatives.setdefault((height, key), record) != record:
                            raise ValueError(f"Conflicting alternate record at {height}")
                if height in context and header_id(context[height]) == key:
                    if context[height] != wire:
                        raise ValueError(f"Archive record differs from pinned context at {height}")
                    archived_context[height] = key

    tip, genesis = bytes(point["header_hash"]), bytes(point["genesis"])
    exact_genesis = GENESIS.read_bytes()
    if header_id(exact_genesis) != genesis:
        raise ValueError("Full genesis header differs from pinned point")
    for height in range(limit, -1, -1):
        slot = slice(height * 32, (height + 1) * 32)
        if height in context and archived_context.get(height) != tip:
            raise ValueError(f"Archived context differs from canonical history at {height}")
        if keys[slot] == tip:
            parent = bytes(parents[slot])
        else:
            try:
                parent, leaves[slot], wire = alternatives[height, tip]
            except KeyError as error:
                raise ValueError(f"Missing canonical header at {height}") from error
            if height <= stop:
                early[height] = wire
        if height == 0 and (tip != genesis or parent != ZERO_HASH or early[0] != exact_genesis):
            raise ValueError("Canonical history terminates at a different genesis")
        tip = parent

    peaks = []
    for height in range(limit + 1):
        selected = early[height] if height <= stop else context.get(height)
        if height and selected is not None and selected[50:82] != root(height, peaks):
            raise ValueError(f"Previous PMMR root differs at {height}")
        leaf = bytes(leaves[height * 32:(height + 1) * 32])
        position = nodes(height)
        pending = height
        while pending & 1:
            position += 1
            leaf = digest(word(position), peaks.pop(), leaf)
            pending >>= 1
        peaks.append(leaf)
    if peaks != list(map(bytes, point["peaks"])):
        raise ValueError("Rebuilt PMMR peaks differ from pinned release point")
    print(f"Verified canonical range 0..{limit}; target {stop}", flush=True)
    return early


def summary(tip, rows, peaks):
    height = number(tip, 2)
    if len(rows) != min(CONTEXT - 1, height + 1):
        raise ValueError(f"Invalid difficulty window at {height}")
    return (tip[2:10] + header_id(tip) + tip[226:234] + root(height + 1, peaks)
            + digest(b"GRIN history checkpoint v1", tip, b"".join(rows), b"".join(peaks)))


def advance(frames, initial_peaks):
    """Yield checked frame, preceding peaks, rows, and ending peaks in height order."""
    peaks = list(initial_peaks)
    rows = deque(maxlen=CONTEXT - 1)
    previous = None
    for frame in frames:
        height = number(frame, 2)
        before = tuple(peaks)
        if previous is not None:
            if height != number(previous, 2) + 1 or frame[18:50] != header_id(previous):
                raise ValueError(f"Unlinked header at {height}")
            work = number(frame, 226) - number(previous, 226)
        elif height == 0:
            if frame != GENESIS.read_bytes() or frame[18:50] != ZERO_HASH:
                raise ValueError("Mismatched full genesis header")
            work = number(frame, 226)
        else:
            work = None
        if work is not None:
            if work <= 0:
                raise ValueError(f"Non-increasing cumulative work at {height}")
            rows.append(frame[10:18] + word(work) + frame[234:238] + bytes([frame[246] == 29]))
        if height:
            append(frame, peaks)
        else:
            if peaks:
                raise ValueError("Genesis must start with no PMMR peaks")
            peaks.append(digest(word(0), frame[247:]))
        yield frame, before, rows, peaks
        previous = frame


def package(output, frames, initial_peaks, first, last, batch, next_header=None):
    if not 1 <= batch <= MAX_JOB or not 1 <= first <= last:
        raise ValueError("Invalid queue range")
    context = deque(maxlen=CONTEXT)
    job = []
    entries = []
    first_state = previous_end = None
    proof_inputs_bytes = 0
    output.mkdir(parents=True, exist_ok=True)

    for frame, before, rows, peaks in advance(frames, initial_peaks):
        height = number(frame, 2)
        if first <= height <= last:
            if not job:
                job_first = height
                inputs = tuple(context)
                if len(inputs) != min(CONTEXT, job_first):
                    raise ValueError(f"Invalid preceding context for {job_first}")
                job_start = previous_end
                if first_state is None:
                    first_state = job_start
            job.append(frame)
            if len(job) == batch or height == last:
                job_end = summary(frame, rows, peaks)
                start_peaks = inputs[0][1]
                encoded = (len(job).to_bytes(2, "big") + bytes([len(start_peaks), len(inputs)])
                           + b"".join(start_peaks) + b"".join(header for header, _ in inputs) + b"".join(job))
                expected = b"GRINX01\0" + job_start + job_end
                name = f"b{len(entries):04}"
                input_path, journal_path = f"{name}.input", f"{name}.expected"
                proof_inputs_bytes += len(encoded) + len(expected)
                put(output / input_path, encoded)
                put(output / journal_path, expected)
                entries.append(dict(name=name, first=job_first, last=height, input=input_path,
                                    journal=journal_path, input_sha256=sha(encoded),
                                    journal_sha256=sha(expected)))
                previous_end = job_end
                job.clear()
        elif height + 1 == first:
            previous_end = summary(frame, rows, peaks)
        context.append((frame, before))

    if not entries or entries[0]["first"] != first or entries[-1]["last"] != last or job:
        raise ValueError("Incomplete proof queue")
    if next_header is not None and (number(next_header, 2) != last + 1
                                    or next_header[18:50] != previous_end[8:40]
                                    or next_header[50:82] != previous_end[48:80]):
        raise ValueError("Endpoint does not match the independently pinned next header")
    put(output / "start.state", first_state)
    put(output / "end.state", previous_end)
    manifest = dict(schema="grin-history-queue-v1", first=first, last=last, jobs=entries)
    encoded = (json.dumps(manifest, indent=2) + "\n").encode("utf-8")
    put(output / "manifest.json", encoded)
    print(f"{output.name}: {first}..{last}, jobs={len(entries)}, input_bytes={proof_inputs_bytes}, "
          f"manifest_sha256={sha(encoded)} start_sha256={sha(first_state)} end_sha256={sha(previous_end)}",
          flush=True)


def rehearsal():
    early = list(islice(read_frames(FIRST_HEADERS.read_bytes()), 41))
    package(REHEARSAL, early[:33], [], 1, 32, 8)
    package(REHEARSAL / "extend", early, [], 33, 40, 8)
    windows = json.loads((FIXTURES / "manifest.json").read_bytes())["windows"]
    for index in range(1, 5):
        name = f"hf{index}"
        metadata = windows[f"{name}-boundary"]
        original = (FIXTURES / metadata["file"]).read_bytes()
        if sha(original) != metadata["sha256"]:
            raise ValueError(f"Fixture SHA-256 mismatch for {name}")
        frames = list(read_frames(original))
        start = index * HF1 - 16
        end = start + 31
        prefix = [bytes.fromhex(peak) for peak in metadata["before_context"]]
        package(REHEARSAL / name, frames[:end - metadata["first_context"] + 1], prefix, start, end, 8)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, default=ARCHIVE)
    parser.add_argument("--batch-size", type=int, choices=(256, MAX_JOB), default=MAX_JOB)
    parser.add_argument("--rehearsal-only", action="store_true")
    args = parser.parse_args()
    output = PUBLISHED if args.batch_size == MAX_JOB else PUBLISHED.with_name("hf1-input-256")
    estimated_input_bytes = (HF1 + (HF1 // args.batch_size + 1) * CONTEXT) * 415 + 2_000_000
    remaining = 3_000_000 if args.rehearsal_only else estimated_input_bytes
    if (output / "manifest.json").exists() and not args.rehearsal_only:
        remaining = 3_000_000
    if stand_bytes() + remaining > MAX_STAND_BYTES:
        raise ValueError("Preparing proof inputs could exceed the 10 GB stand limit")
    rehearsal()
    if not args.rehearsal_only:
        boundary = json.loads((FIXTURES / "manifest.json").read_bytes())["windows"]["hf1-boundary"]
        witness = (FIXTURES / boundary["file"]).read_bytes()
        if sha(witness) != boundary["sha256"]:
            raise ValueError("HF1 boundary fixture differs")
        next_header = next(frame for frame in read_frames(witness) if number(frame, 2) == HF1)
        headers = extract_headers(args.archive, HF1 - 1)
        package(output, headers, [], 1, HF1 - 1, args.batch_size, next_header)


if __name__ == "__main__":
    main()
