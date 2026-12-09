"""Plan the extension of a verified point to a newer height.

usage: extend-point.py <point file> <new headers> <output dir> [headers per leaf]

  point file    "GRINPT1" file: receipt container followed by its context
                (the file wallets ship, e.g. GrinSight-Mainnet-4134220.gsz)
  new headers   consecutive headers after the point's endpoint, each preceded
                by its two-byte big-endian length (Grin wire encoding)

Writes, without proving anything:

  previous.journal / previous.receipt   the point's receipt, split for the prover
  leaf-NNNN.input / leaf-NNNN.expected  input and journal of every leaf program run
  step-NNNN.expected                    journal after joining leaf NNNN
  new-context.bin                       context for the new endpoint
  plan.sh                               the prover commands, in order

Every journal is computed here in Python, independently of the guest programs.
The prover refuses a receipt whose journal differs, so a mistake in this model
cannot produce a wrong proof; it can only make the run fail.
"""
import importlib.util
from pathlib import Path
import sys

spec = importlib.util.spec_from_file_location("model", Path(__file__).with_name("make-vectors.py"))
model = importlib.util.module_from_spec(spec)
spec.loader.exec_module(model)

CONTEXT = model.CONTEXT
JOURNAL = 264


def read_point(data):
    if data[:8] != b"GRINPT1\0":
        raise ValueError("not a point file (GRINPT1)")
    length = int.from_bytes(data[8:12], "big")
    container, context = data[12:12 + length], data[12 + length:]
    if container[:8] != b"GRINGP1\0" or context[:8] != b"GRINCTX1":
        raise ValueError("unexpected container or context tag")
    journal, receipt = container[8:8 + JOURNAL], container[8 + JOURNAL:]
    peak_count, header_count = context[8], context[9]
    offset = 10
    peaks = [context[offset + 32 * i:offset + 32 * (i + 1)] for i in range(peak_count)]
    offset += 32 * peak_count
    frames = []
    for _ in range(header_count):
        width = int.from_bytes(context[offset:offset + 2], "big")
        frames.append(context[offset + 2:offset + 2 + width])
        offset += 2 + width
    if offset != len(context):
        raise ValueError("trailing bytes in the context")
    return journal, receipt, peaks, frames


def read_frames(data):
    frames, offset = [], 0
    while offset < len(data):
        width = int.from_bytes(data[offset:offset + 2], "big")
        frames.append(data[offset + 2:offset + 2 + width])
        offset += 2 + width
    return frames


def main():
    point, headers, out = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
    per_leaf = int(sys.argv[4]) if len(sys.argv) > 4 else 1024
    if not 1 <= per_leaf <= 1024:
        raise ValueError("a leaf takes 1 to 1024 headers")
    journal, receipt, start_peaks, frames = read_point(point.read_bytes())
    endpoint = journal[-112:]
    height = model.number(frames[-1], 2)

    # Peaks before every frame, so any later window can start from its own.
    before = [list(start_peaks)]
    peaks = list(start_peaks)
    for header in frames:
        model.append(header, peaks)
        before.append(list(peaks))
    window = frames[-CONTEXT:]
    if model.summary(window, peaks) != endpoint:
        raise ValueError("the context does not reproduce the endpoint of the receipt")
    print(f"point: height {height}, context reproduces the endpoint")

    fresh = read_frames(headers.read_bytes())
    if not fresh or model.number(fresh[0], 2) != height + 1:
        raise ValueError(f"new headers must start at {height + 1}")
    for previous, current in zip([frames[-1]] + fresh, fresh):
        if (model.number(current, 2) != model.number(previous, 2) + 1
                or current[18:50] != model.header_id(previous)):
            raise ValueError(f"headers are not linked at {model.number(current, 2)}")
    for header in fresh:
        frames.append(header)
        model.append(header, peaks)
        before.append(list(peaks))

    out.mkdir(parents=True)
    (out / "previous.journal").write_bytes(journal)
    (out / "previous.receipt").write_bytes(receipt)
    plan = ["#!/usr/bin/env bash",
            "# Run where a GPU prover is available. BUNDLE holds extend, batch.elf, join.elf;",
            "# RISC0_SERVER_PATH points at r0vm 3.1.0 built with CUDA.",
            "set -euo pipefail", 'B="${BUNDLE:?}"', ""]
    known = len(frames) - len(fresh)            # frames up to the old endpoint
    left_journal, left_receipt = "previous.journal", "previous.receipt"
    for leaf, start in enumerate(range(known, len(frames), per_leaf)):
        count = min(per_leaf, len(frames) - start)
        first = max(0, start - CONTEXT)
        context = frames[first:start]
        state_before = model.summary(context[-CONTEXT:], before[start])
        state_after = model.summary(frames[:start + count][-CONTEXT:], before[start + count])
        peaks_before = before[first]
        guest_input = (count.to_bytes(2, "big") + bytes([len(peaks_before), len(context)])
                       + b"".join(peaks_before) + b"".join(frames[first:start + count]))
        name = f"leaf-{leaf:04d}"
        (out / f"{name}.input").write_bytes(guest_input)
        (out / f"{name}.expected").write_bytes(b"GRINX01\0" + state_before + state_after)
        step = f"step-{leaf:04d}"
        (out / f"{step}.expected").write_bytes(journal[:-112] + state_after)
        plan += [f'"$B/extend" batch "$B/batch.elf" {name}.input {name}.expected {name}',
                 f'"$B/extend" history-join "$B/join.elf" "$B/batch.elf" {left_journal} {left_receipt} '
                 f'{name}.expected {name}/history.receipt {step}.expected {step}',
                 ""]
        left_journal, left_receipt = f"{step}.expected", f"{step}/history.receipt"
    final = model.number(frames[-1], 2)
    plan += [f'"$B/extend" verify-history "$B/join.elf" {left_journal} {left_receipt} {final}']
    (out / "plan.sh").write_text("\n".join(plan) + "\n")

    # Context of the new endpoint, in the layout of the point file.
    tail = frames[-CONTEXT:]
    start_of_tail = len(frames) - len(tail)
    context = (b"GRINCTX1" + bytes([len(before[start_of_tail]), len(tail)])
               + b"".join(before[start_of_tail])
               + b"".join(len(h).to_bytes(2, "big") + h for h in tail))
    (out / "new-context.bin").write_bytes(context)
    print(f"{leaf + 1} leaf run(s), {len(fresh)} headers, new endpoint {final}: see {out}/plan.sh")


if __name__ == "__main__":
    main()
