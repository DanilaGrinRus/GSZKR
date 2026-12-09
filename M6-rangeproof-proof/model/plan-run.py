#!/usr/bin/env python3
"""Cut a node's range proof dump into batches for the leaf program.

    plan-run.py <dump file> <unspent outputs per batch> <output folder> [batch numbers, e.g. 0,172,344]

Walks the dump with the model (range proofs are not verified here: the leaf
program does that) and closes a batch each time it holds the given number of
unspent outputs; spent subtrees go with the unspent output that follows them.
Without batch numbers it only prints the plan. With them it writes, for each,
batch-N.input and batch-N.expected: the input of the leaf program and the
journal it must commit.
"""
import sys
from pathlib import Path

from chain_model import LEAF_MAGIC, PROOF, State, leaf_input


def items_of(dump):
    while True:
        kind = dump.read(2)
        if not kind:
            return
        body = dump.read(33 + PROOF if kind[0] == 0 else 64)
        yield kind + body


def push(state, item):
    if item[0] == 0:
        state.push_unspent(item[1], item[2:35], item[35:])
    else:
        state.push_pruned(item[1], item[2:34], item[34:])


def main():
    path, per_batch, out = sys.argv[1], int(sys.argv[2]), Path(sys.argv[3])
    wanted = {int(n) for n in sys.argv[4].split(",")} if len(sys.argv) > 4 else set()
    out.mkdir(parents=True, exist_ok=True)
    state = State()
    batch, items, unspent, subtrees = 0, [], 0, 0
    before = None
    sizes = []

    def close():
        nonlocal batch, items, unspent, subtrees, before
        sizes.append((unspent, subtrees))
        if batch in wanted:
            (out / f"batch-{batch}.input").write_bytes(leaf_input(before, b"".join(items), len(items)))
            (out / f"batch-{batch}.expected").write_bytes(LEAF_MAGIC + before.committed() + state.committed())
            print(f"batch {batch}: {unspent} unspent outputs, {subtrees} spent subtrees, leaves {before.leaves}..{state.leaves}")
        batch, items, unspent, subtrees, before = batch + 1, [], 0, 0, None

    with open(path, "rb") as dump:
        head = dump.read(122)
        if head[:8] != b"GRINRPD1":
            raise SystemExit("not a range proof dump")
        import copy
        for item in items_of(dump):
            if before is None:
                before = copy.deepcopy(state) if batch in wanted else state
            push(state, item)
            if batch in wanted:
                items.append(item)
            if item[0] == 0:
                unspent += 1
            else:
                subtrees += 1
            if unspent == per_batch:
                close()
        if unspent or subtrees:
            close()
    total_unspent = sum(u for u, _ in sizes)
    total_subtrees = sum(s for _, s in sizes)
    print(f"{len(sizes)} batches of up to {per_batch} unspent outputs: {total_unspent} unspent outputs, "
          f"{total_subtrees} spent subtrees, {state.leaves} leaves; joins needed: {len(sizes) - 1}")
    print(f"spent subtrees per batch: least {min(s for _, s in sizes)}, most {max(s for _, s in sizes)}")


if __name__ == "__main__":
    main()
