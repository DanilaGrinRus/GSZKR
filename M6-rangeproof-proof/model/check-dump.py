#!/usr/bin/env python3
"""Check a range proof dump of a node against the header it names.

    check-dump.py <dump file> [range proofs to verify, default 0]

The dump (gszkr-node --dump-range-proofs) holds a header's three fields and,
in the order of the output MMR, every unspent output with its range proof and
every spent subtree as two hashes. This walks it with the model and compares
the three roots it arrives at with the header: output_mmr_size, output_root
(with the bitmap of unspent outputs in it) and range_proof_root.

The range proofs themselves are not verified here unless a number is given:
then that many, spread over the dump, are checked with the model (slow).
"""
import sys
import time

from chain_model import PROOF, State, nodes
from rangeproof_model import generators, verify_all


def main():
    path = sys.argv[1]
    sample = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    started = time.time()
    with open(path, "rb") as dump:
        head = dump.read(8 + 8 + 32 + 2 + 8 + 32 + 32)
        if len(head) != 122 or head[:8] != b"GRINRPD1":
            raise SystemExit("not a range proof dump")
        height = int.from_bytes(head[8:16], "big")
        version = int.from_bytes(head[48:50], "big")
        size = int.from_bytes(head[50:58], "big")
        output_root, proof_root = head[58:90], head[90:122]
        print("header %d (version %d) %s" % (height, version, head[16:48].hex()))
        state = State()
        subtrees, highest = 0, 0
        pairs = []
        while True:
            kind = dump.read(2)
            if not kind:
                break
            if kind[0] == 0:
                body = dump.read(33 + PROOF)
                if len(body) != 33 + PROOF:
                    raise SystemExit("the dump ends inside an item")
                state.push_unspent(kind[1], body[:33], body[33:])
                pairs.append((body[:33], body[33:]))
            elif kind[0] == 1:
                body = dump.read(64)
                if len(body) != 64:
                    raise SystemExit("the dump ends inside an item")
                state.push_pruned(kind[1], body[:32], body[32:])
                subtrees += 1
                highest = max(highest, kind[1])
            else:
                raise SystemExit("unknown kind of item at leaf %d" % state.leaves)
    print("%d leaves: %d unspent outputs, %d spent subtrees (highest 2^%d leaves), %.0f s"
          % (state.leaves, state.unspent, subtrees, highest, time.time() - started))
    ok = True

    def compare(name, ours, theirs):
        nonlocal ok
        same = ours == theirs
        ok = ok and same
        show = lambda v: v.hex() if isinstance(v, bytes) else str(v)
        print("%-18s %s  %s" % (name, "matches the header" if same else "DIFFERS", show(ours)))
        if not same:
            print("%-18s header:             %s" % ("", show(theirs)))

    compare("output_mmr_size", nodes(state.leaves), size)
    compare("range_proof_root", state.proofs.root(), proof_root)
    compare("output_root", state.output_root() if version >= 3 else state.outputs.root(), output_root)
    if sample and pairs:
        step = max(1, len(pairs) // sample)
        chosen = pairs[::step][:sample]
        started = time.time()
        valid = verify_all(chosen, generators())
        ok = ok and valid
        print("%d range proofs spread over the dump: %s, %.0f s" % (len(chosen), "valid" if valid else "NOT VALID", time.time() - started))
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
