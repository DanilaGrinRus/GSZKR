#!/usr/bin/env python3
"""Plan a small range proof receipt that starts at the empty state, as a real one must.

usage: plan-demo.py <image ID of the join program, hex> <vector file> <output folder>

The vector file holds real (commitment, range proof) pairs, one per line. They
are placed as the unspent outputs of a made-up output MMR of 3000 leaves (the
spent leaves in between are pruned subtrees with made-up hashes), and the walk
over it is cut into three leaves. Two joins: (leaf 1 + leaf 2), then that with
leaf 3, so the second join has a join receipt as its left child.

Writes leaf-N.input / leaf-N.expected, join-1.expected, join-2.expected,
header.txt (the three header fields the final state stands for) and tree.dump
(the made-up tree in the format of a node's dump).
"""
import hashlib
import sys
from pathlib import Path

from chain_model import LEAF_MAGIC, State, apply, leaf_input, nodes, pruned_item, unspent_item
from rangeproof_model import generators

LEAVES = 3000
JOIN_MAGIC = b"GRINRR1\0"


def main():
    image, vector, out = bytes.fromhex(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
    if len(image) != 32:
        raise SystemExit("the image ID is 32 bytes in hex")
    pairs = [tuple(bytes.fromhex(part) for part in line.split()) for line in vector.read_text().splitlines() if line.strip()]
    out.mkdir(parents=True, exist_ok=True)
    # where the unspent outputs sit: spread over the tree, the same every time
    places = sorted({int.from_bytes(hashlib.sha256(b"place %d" % i).digest()[:4], "big") % LEAVES for i in range(4 * len(pairs))})
    places = dict(zip(places[::max(1, len(places) // len(pairs))][:len(pairs)], pairs))
    assert len(places) == len(pairs)
    items, index = [], 0
    while index < LEAVES:
        if index in places:
            items.append(unspent_item(index % 2, *places[index]))
            index += 1
            continue
        height = 0
        while (index % (2 << height) == 0 and index + (2 << height) <= LEAVES
               and not any(index <= place < index + (2 << height) for place in places)):
            height += 1
        seed = hashlib.sha256(b"pruned %d %d" % (index, height)).digest()
        items.append(pruned_item(height, seed, hashlib.sha256(seed).digest()))
        index += 1 << height

    gens = generators()
    state = State()
    empty = state.committed()
    cuts = [0, len(items) // 3, 2 * len(items) // 3, len(items)]
    for number, (a, b) in enumerate(zip(cuts, cuts[1:]), 1):
        before = state.committed()
        data = leaf_input(state, b"".join(items[a:b]), b - a)
        apply(state, b"".join(items[a:b]), gens)
        after = state.committed()
        (out / f"leaf-{number}.input").write_bytes(data)
        (out / f"leaf-{number}.expected").write_bytes(LEAF_MAGIC + before + after)
        if number > 1:
            (out / f"join-{number - 1}.expected").write_bytes(JOIN_MAGIC + image + empty + after)
    assert state.leaves == LEAVES and state.unspent == len(pairs)
    header = f"{nodes(state.leaves)} {state.output_root().hex()} {state.proofs.root().hex()}"
    (out / "header.txt").write_text(header + "\n")
    # the made-up tree in the format of a node's dump (header height 0, version 5)
    (out / "tree.dump").write_bytes(
        b"GRINRPD1" + bytes(8 + 32) + (5).to_bytes(2, "big") + nodes(state.leaves).to_bytes(8, "big")
        + state.output_root() + state.proofs.root() + b"".join(items))
    print(f"{state.unspent} unspent outputs among {state.leaves} leaves, {len(items)} items; header fields: {header}")


if __name__ == "__main__":
    main()
