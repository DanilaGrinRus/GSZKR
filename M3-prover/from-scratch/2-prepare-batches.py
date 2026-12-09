#!/usr/bin/env python3
"""Cut the headers 1..E into proof jobs and compute every expected journal.

usage: 2-prepare-batches.py <headers file> <output folder> [headers per job, default 1024]

Writes, without proving anything:

  bNNNN.input / bNNNN.expected   input and journal of every leaf program run
  manifest.json                  the job list for cluster/run-hf1-queue.py
  start.state / end.state        the genesis state and the state at E
  context.bin                    the context of the point (step 4 needs it)

The journals are computed by the Python model of tools/make-vectors.py,
independently of the programs. The prover refuses a receipt whose journal
differs, so a mistake here cannot produce a wrong proof; it can only make
the run fail. The headers file is read once, front to back; memory use does
not grow with the length of the chain.
"""
from collections import deque
from hashlib import sha256
import json
from pathlib import Path
import sys

from common import CONTEXT, GENESIS, GENESIS_STATE, frames, model, put


def main():
    if len(sys.argv) not in (3, 4):
        raise SystemExit(__doc__)
    source, out = Path(sys.argv[1]), Path(sys.argv[2])
    per_job = int(sys.argv[3]) if len(sys.argv) == 4 else 1024
    if not 1 <= per_job <= 1024:
        raise SystemExit("a job takes 1 to 1024 headers")
    out.mkdir(parents=True, exist_ok=True)

    genesis = GENESIS.read_bytes()
    peaks = []
    model.append(genesis, peaks)
    # The last CONTEXT headers, each with the MMR peaks as they were before it.
    window = deque([(genesis, ())], maxlen=CONTEXT)
    state = model.summary([genesis], peaks)
    if state != GENESIS_STATE.read_bytes():
        raise SystemExit("the model's genesis state differs from the one built into the program")
    put(out / "start.state", state)

    jobs, entries, total = [], [], 0
    job_context, job_state = None, None
    previous = genesis
    with source.open("rb") as stream:
        for header in frames(stream):
            height = model.number(header, 2)
            if height != model.number(previous, 2) + 1 or header[18:50] != model.header_id(previous):
                raise SystemExit(f"header {height} does not follow the one before it")
            if not jobs:
                job_context, job_state = list(window), state
            before = tuple(peaks)
            model.append(header, peaks)                # checks the previous MMR root
            window.append((header, before))
            jobs.append(header)
            previous = header
            if len(jobs) == per_job:
                state = flush(out, entries, jobs, job_context, job_state, window, peaks)
                total += len(jobs)
                jobs = []
                if len(entries) % 500 == 0:
                    print(f"  {len(entries)} jobs, height {height}", flush=True)
    if jobs:
        state = flush(out, entries, jobs, job_context, job_state, window, peaks)
        total += len(jobs)
    if not entries:
        raise SystemExit("the headers file is empty")

    last = entries[-1]["last"]
    put(out / "end.state", state)
    first_peaks = window[0][1]
    context = (b"GRINCTX1" + bytes([len(first_peaks), len(window)]) + b"".join(first_peaks)
               + b"".join(len(frame).to_bytes(2, "big") + frame for frame, _ in window))
    put(out / "context.bin", context)
    manifest = (json.dumps(dict(schema="grin-history-queue-v1", first=1, last=last, jobs=entries), indent=2)
                + "\n").encode()
    put(out / "manifest.json", manifest)
    print(f"headers 1..{last}: {len(entries)} jobs in {out}")
    print(f"endpoint hash   {model.header_id(previous).hex()}")
    print(f"total work      {model.number(previous, 226)}")
    print(f"manifest sha256 {sha256(manifest).hexdigest()}")
    print(f"end state       {sha256(state).hexdigest()} (sha256)")


def flush(out, entries, jobs, context, state_before, window, peaks):
    state_after = model.summary([frame for frame, _ in window], peaks)
    start_peaks = context[0][1]
    encoded = (len(jobs).to_bytes(2, "big") + bytes([len(start_peaks), len(context)]) + b"".join(start_peaks)
               + b"".join(frame for frame, _ in context) + b"".join(jobs))
    expected = b"GRINX01\0" + state_before + state_after
    name = f"b{len(entries):04d}"
    put(out / f"{name}.input", encoded)
    put(out / f"{name}.expected", expected)
    entries.append(dict(name=name, first=model.number(jobs[0], 2), last=model.number(jobs[-1], 2),
                        input=f"{name}.input", journal=f"{name}.expected",
                        input_sha256=sha256(encoded).hexdigest(), journal_sha256=sha256(expected).hexdigest()))
    return state_after


if __name__ == "__main__":
    main()
