#!/usr/bin/env python3
"""Make a range proof receipt from a node's dump, in steps that can be stopped and resumed.

    run-receipt.py <dump file> <work folder> [--batch N] [--first A] [--count C] [--plan-only]

    --batch N     unspent outputs per batch (default 256)
    --first A     first batch to do (default 0)
    --count C     how many batches from there (default: all the rest)
    --plan-only   write nothing, prove nothing: print the plan

Needs ../build (./build.sh) and RISC0_SERVER_PATH. For every batch of the
range it proves the leaf program, then joins the receipts pairwise, as a
balanced tree, into one. Every finished step leaves a folder in the work
folder (leaf-N, join-A-B) with its receipt; a step whose folder is there with
the journal the model expects is not done again, so the same command line
continues after a stop. Several machines can share the work: give each its
own --first / --count over a copy of the dump, collect the leaf-N folders in
one work folder, and run once more there for the joins.

The result of a range that starts at batch 0 is a receipt from the empty
state; when the range is the whole dump, also the receipt container
rangeproofs.gsrpoint, checked against the dump's header.
"""
import argparse
import copy
import shutil
import subprocess
import sys
import time
from pathlib import Path

from chain_model import LEAF_MAGIC, PROOF, State, leaf_input, nodes

HERE = Path(__file__).resolve().parent
BUILD = HERE.parent / "build"
RPROVE = BUILD / "host/release/rprove"
LEAF, JOIN = BUILD / "rangeproof_leaf.elf", BUILD / "rangeproof_join.elf"
JOIN_MAGIC = b"GRINRR1\0"


def items_of(dump):
    while True:
        kind = dump.read(2)
        if not kind:
            return
        yield kind + dump.read(33 + PROOF if kind[0] == 0 else 64)


def push(state, item):
    if item[0] == 0:
        state.push_unspent(item[1], item[2:35], item[35:])
    else:
        state.push_pruned(item[1], item[2:34], item[34:])


def plan(path, per_batch, first, count, work):
    """Walk the dump. Returns the header fields, and for every batch its (start, end) committed states;
    writes the inputs of the batches in [first, first + count) that have no finished leaf yet."""
    states, batch, items, unspent = [], 0, [], 0
    state, before = State(), None

    def close():
        nonlocal batch, items, unspent, before
        states.append((before_committed, state.committed()))
        if wanted(batch) and not done(work / f"leaf-{batch}", LEAF_MAGIC + before_committed + state.committed()):
            folder = work / "plan"
            folder.mkdir(parents=True, exist_ok=True)
            (folder / f"leaf-{batch}.input").write_bytes(leaf_input(before, b"".join(items), len(items)))
        batch, items, unspent, before = batch + 1, [], 0, None

    wanted = lambda n: work is not None and first <= n < first + count
    with open(path, "rb") as dump:
        head = dump.read(122)
        if head[:8] != b"GRINRPD1":
            raise SystemExit("not a range proof dump")
        for item in items_of(dump):
            if before is None:
                before_committed = state.committed()
                before = copy.deepcopy(state) if wanted(batch) else state
            push(state, item)
            if wanted(batch):
                items.append(item)
            unspent += item[0] == 0
            if unspent == per_batch:
                close()
        if before is not None:
            close()
    header = dict(height=int.from_bytes(head[8:16], "big"), version=int.from_bytes(head[48:50], "big"),
                  size=int.from_bytes(head[50:58], "big"), output_root=head[58:90], proof_root=head[90:122])
    final = dict(size=nodes(state.leaves), output_root=state.output_root(), proof_root=state.proofs.root(),
                 unspent=state.unspent)
    return header, final, states


def done(folder, journal):
    """Whether this step is finished: its receipt is there with the journal expected."""
    try:
        return (folder / "journal.bin").read_bytes() == journal and (folder / "rangeproofs.receipt").stat().st_size > 0
    except OSError:
        return False


def step(folder, journal, command, log):
    """Run one proving step unless it is finished; half-done folders are cleared first."""
    if done(folder, journal):
        return False
    if folder.exists():
        shutil.rmtree(folder)
    expected = folder.parent / "plan" / (folder.name + ".expected")
    expected.parent.mkdir(parents=True, exist_ok=True)
    expected.write_bytes(journal)
    started = time.time()
    result = subprocess.run([str(part) for part in command(expected, folder)], capture_output=True, text=True)
    line = (result.stdout.strip().splitlines() or [""])[-1]
    with open(log, "a") as out:
        out.write(f"{time.strftime('%F %T')} {folder.name} exit={result.returncode} {time.time() - started:.0f}s {line}\n")
    if result.returncode != 0 or not done(folder, journal):
        sys.stderr.write(result.stderr[-2000:])
        raise SystemExit(f"{folder.name} failed; run the same command again to continue")
    print(f"{folder.name}: {line}", flush=True)
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("dump"), parser.add_argument("work")
    parser.add_argument("--batch", type=int, default=256)
    parser.add_argument("--first", type=int, default=0)
    parser.add_argument("--count", type=int, default=1 << 60)
    parser.add_argument("--plan-only", action="store_true")
    args = parser.parse_args()
    work = Path(args.work)
    header, final, states = plan(args.dump, args.batch, args.first, args.count, None if args.plan_only else work)
    last = min(len(states), args.first + args.count)
    print(f"header {header['height']}: {final['unspent']} unspent outputs in {len(states)} batches of up to {args.batch}; "
          f"this run: batches {args.first}..{last - 1}, {last - args.first} leaves and {max(0, last - args.first - 1)} joins")
    agrees = (final["size"], final["proof_root"]) == (header["size"], header["proof_root"]) and (
        header["version"] < 3 or final["output_root"] == header["output_root"])
    print("the walk of the dump", "arrives at the header's roots" if agrees else "DOES NOT arrive at the header's roots")
    if not agrees:
        raise SystemExit(1)
    if args.plan_only or last <= args.first:
        return
    for needed in (RPROVE, LEAF, JOIN):
        if not needed.exists():
            raise SystemExit(f"{needed} is missing: run ./build.sh")
    image = bytes.fromhex((BUILD / "rangeproof_join.id").read_text().strip())
    log = work / "log.txt"

    def leaf(n):
        journal = LEAF_MAGIC + states[n][0] + states[n][1]
        folder = work / f"leaf-{n}"
        step(folder, journal, lambda expected, out: [RPROVE, "prove", LEAF, work / "plan" / f"leaf-{n}.input", expected, out], log)
        (work / "plan" / f"leaf-{n}.input").unlink(missing_ok=True)
        return folder, journal

    def tree(a, b):
        """Receipt for batches [a, b): a leaf, or the join of its two halves."""
        if b - a == 1:
            return leaf(a)
        middle = a + (b - a + 1) // 2
        left, right = tree(a, middle), tree(middle, b)
        journal = JOIN_MAGIC + image + states[a][0] + states[b - 1][1]
        folder = work / f"join-{a}-{b - 1}"
        step(folder, journal, lambda expected, out: [
            RPROVE, "join", JOIN, LEAF, _journal_file(work, left), left[0] / "rangeproofs.receipt",
            _journal_file(work, right), right[0] / "rangeproofs.receipt", expected, out], log)
        return folder, journal

    # leaves first (the long part), then the joins
    for n in range(args.first, last):
        leaf(n)
    folder, journal = tree(args.first, last)
    print(f"receipt for batches {args.first}..{last - 1}: {folder / 'rangeproofs.receipt'}")
    if args.first == 0 and last == len(states) and last > 1:
        container = work / "rangeproofs.gsrpoint"
        container.write_bytes(b"GRINRC1\0" + journal + (folder / "rangeproofs.receipt").read_bytes())
        verifier = BUILD / "verify/release/grin-rangeproof-verify"
        print(f"container: {container} ({container.stat().st_size} bytes)")
        subprocess.run([str(verifier), str(container), str(header["size"]), header["output_root"].hex(),
                        header["proof_root"].hex()], check=True)


def _journal_file(work, child):
    path = work / "plan" / (child[0].name + ".expected")
    path.write_bytes(child[1])
    return path


if __name__ == "__main__":
    main()
