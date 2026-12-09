"""Prepare consecutive proof inputs and extract a bounded, verifiable resume section."""

import argparse
from collections import deque
import json
from pathlib import Path
from runpy import run_path

ROOT = Path(__file__).resolve().parent
hf1 = run_path(str(ROOT / "prepare-hf1.py"))
queue = run_path(str(ROOT / "run-hf1-queue.py"))


def unpack(data):
    if len(data) < 4:
        raise ValueError("Truncated witness")
    count = int.from_bytes(data[:2], "big")
    peak_count, context_count = data[2:4]
    if not 1 <= count <= 1024 or not 1 <= context_count <= 62 or peak_count > 64:
        raise ValueError("Invalid witness counts")
    cursor = 4 + peak_count * 32
    peaks = [data[start:start+32] for start in range(4, cursor, 32)]
    frames = []
    for _ in range(count + context_count):
        if cursor + 247 > len(data):
            raise ValueError("Truncated witness header")
        bits = data[cursor + 246]
        if bits != 29 and not 31 <= bits <= 63:
            raise ValueError("Invalid witness PoW size")
        end = cursor + 247 + (42 * bits + 7) // 8
        if end > len(data):
            raise ValueError("Truncated witness PoW")
        frames.append(data[cursor:end])
        cursor = end
    if cursor != len(data):
        raise ValueError("Unexpected bytes after witness")
    return peaks, frames


def resume_section(manifest, out):
    jobs, _ = queue["read_manifest"](manifest.resolve())
    job = jobs[-1]
    peaks, headers = unpack(job.witness.read_bytes())
    window = deque(maxlen=62)
    for tip, before, rows, final_peaks in hf1["advance"](headers, peaks):
        window.append((tip, before))
    expected_end = queue["checkpoints"](job.statement)[1]
    if hf1["summary"](tip, rows, final_peaks) != expected_end:
        raise ValueError("Resume context differs from the planned proof journal")
    first_peaks = window[0][1]
    data = b"GRINCTX1" + bytes([len(first_peaks), len(window)]) + b"".join(first_peaks)
    data += b"".join(len(frame).to_bytes(2, "big") + frame for frame, _ in window)
    hf1["put"](out, data)
    print(f"Resume context {job.last}: {len(window)} headers, {len(data)} bytes", flush=True)


def prepare(first, last, out, tail=None, target_hash=None):
    if not hf1["HF1"] <= first <= last or out.exists():
        raise ValueError("Expected an unused work directory and a range after the HF1 prefix")
    if not out.resolve().is_relative_to(ROOT / "build"):
        raise ValueError("Inputs must stay inside the bounded stand")
    batches = (last - first + 1024) // 1024
    estimate = (last - first + 1 + batches * 62) * 579 + 2_000_000
    if hf1["stand_bytes"]() + estimate > hf1["MAX_STAND_BYTES"]:
        raise ValueError("Preparing the range might exceed the 10 GB stand limit")
    if tail is None:
        headers = hf1["extract_headers"](hf1["ARCHIVE"], last + 1)
        next_header = headers.pop()
    else:
        point = json.loads(hf1["POINT"].read_bytes())
        pinned_height = point["height"]
        if last <= pinned_height or tail.stat().st_size > 40_000_000 or target_hash is None:
            raise ValueError("Expected a bounded public tail and its pinned endpoint hash")
        successor = list(hf1["read_frames"](tail.read_bytes()))
        if (len(successor) != last - pinned_height
                or successor[0][18:50] != bytes(point["header_hash"])
                or hf1["number"](successor[-1], 2) != last
                or hf1["header_id"](successor[-1]) != target_hash):
            raise ValueError("Public tail does not connect the archived point to the pinned target")
        headers = hf1["extract_headers"](hf1["ARCHIVE"], pinned_height)
        headers.extend(successor)
        next_header = None
    hf1["package"](out, headers, [], first, last, 1024, next_header)
    resume_section(out / "manifest.json", out / "resume.context")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    context = commands.add_parser("context")
    context.add_argument("manifest", type=Path)
    context.add_argument("out", type=Path)
    stage = commands.add_parser("prepare")
    stage.add_argument("first", type=int)
    stage.add_argument("last", type=int)
    stage.add_argument("out", type=Path)
    stage.add_argument("--tail", type=Path)
    stage.add_argument("--target-hash", type=bytes.fromhex)
    args = parser.parse_args()
    if args.command == "context":
        resume_section(args.manifest, args.out)
    else:
        if (args.tail is None) != (args.target_hash is None):
            parser.error("give both the live tail file and its pinned target hash")
        prepare(args.first, args.last, args.out, args.tail, args.target_hash)


if __name__ == "__main__":
    main()
