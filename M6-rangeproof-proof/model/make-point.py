#!/usr/bin/env python3
"""Make a range proof point file: the receipt, and what a node needs next to it.

    make-point.py <receipt container> <dump file> <point file>

The receipt (a container, as run-receipt.py or demo.sh leaves it) says that
the walk of the dump ends in a state with three roots. A node also needs two
things the receipt only commits to by hash, and the walk of the dump gives
them: the peaks of the output MMR at the end of the walk, to see that its own
output MMR starts with the same leaves; and the bitmap of the leaves that
were unspent, to see that every output it holds as unspent from before that
point is one of those. Both are checked here against the receipt's end state.
"""
import sys

from chain_model import PROOF, State, make_point


def main():
    container, dump_path, out = open(sys.argv[1], "rb").read(), sys.argv[2], sys.argv[3]
    state, items = State(), []
    with open(dump_path, "rb") as dump:
        if dump.read(122)[:8] != b"GRINRPD1":
            raise SystemExit("not a range proof dump")
        while True:
            kind = dump.read(2)
            if not kind:
                break
            body = dump.read(33 + PROOF if kind[0] == 0 else 64)
            if kind[0] == 0:
                state.push_unspent(kind[1], body[:33], body[33:])
            else:
                state.push_pruned(kind[1], body[:32], body[32:])
            items.append(kind[:2] if kind[0] else b"\0\0")
    from chain_model import bitmap_of
    point = make_point(container, state.body(), bitmap_of(items))
    open(out, "wb").write(point)
    print("%s: %d bytes (receipt %d, state %d, bitmap %d); %d leaves, %d unspent"
          % (out, len(point), len(container), len(state.body()), (state.leaves + 7) // 8, state.leaves, state.unspent))


if __name__ == "__main__":
    main()
