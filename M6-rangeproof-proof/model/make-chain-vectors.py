#!/usr/bin/env python3
"""Inputs and expected journals of the chain-bound program, from the model.

    make-chain-vectors.py            writes ../vectors/chain-*.input / .expected

Every unspent output in them is the Mainnet genesis output (the one real pair
kept in this folder); what the cases exercise is the walk over the MMRs and
the bitmap. Before anything is written, the model's incremental MMRs and
bitmap accumulator are compared with a plain leaf-by-leaf construction that
follows Grin's code literally.
"""
import hashlib
import os

from chain_model import (CHUNK_BITS, CHUNK_BYTES, Mmr, State, h, leaf, nodes, pruned_item, run_input, u64,
                         unspent_item)
from rangeproof_model import generators

OUT = "../vectors"
COMMITMENT, PROOF = (bytes.fromhex(part) for part in open(OUT + "/genesis.vector").read().split())
GENS = generators()


def spent_leaf(index):
    """Data of a spent leaf nobody has any more: anything will do."""
    seed = hashlib.sha256(b"spent %d" % index).digest()
    return bytes([index % 2]) + b"\x08" + seed, u64(675) + seed * 21 + seed[:3]


def subtree(leaf_hashes, start, height):
    """Root hash of the full subtree over leaves [start, start + 2^height), the plain way."""
    position = nodes(start) + (2 << height) - 2
    if height == 0:
        return leaf_hashes[start]
    half = 1 << (height - 1)
    return h(u64(position), subtree(leaf_hashes, start, height - 1), subtree(leaf_hashes, start + half, height - 1))


def plain_bitmap_root(unspent, leaves):
    """BitmapAccumulator::init, line by line."""
    chunks = Mmr()
    chunk_idx, chunk = 0, bytearray(CHUNK_BYTES)
    todo = sorted(x for x in unspent if x < leaves)
    i = 0
    while i < len(todo):
        x = todo[i]
        if x < chunk_idx * CHUNK_BITS:
            i += 1
        elif x < (chunk_idx + 1) * CHUNK_BITS:
            bit = x % CHUNK_BITS
            chunk[bit // 8] |= 0x80 >> (bit % 8)
            i += 1
        else:
            chunks.push_leaf(bytes(chunk))
            chunk_idx += 1
            chunk = bytearray(CHUNK_BYTES)
    if any(chunk):
        chunks.push_leaf(bytes(chunk))
    return chunks.root()


def scenario(leaves, unspent, max_height=63):
    """Items for a tree of `leaves` leaves of which `unspent` are unspent, and the plain roots."""
    out_hashes, rp_hashes = [], []
    plain_out, plain_rp = Mmr(), Mmr()
    for index in range(leaves):
        out, rp = (bytes([1]) + COMMITMENT, u64(675) + PROOF) if index in unspent else spent_leaf(index)
        out_hashes.append(h(u64(nodes(index)), out))
        rp_hashes.append(h(u64(nodes(index)), rp))
        plain_out.push_leaf(out)
        plain_rp.push_leaf(rp)
    items, index = [], 0
    while index < leaves:
        if index in unspent:
            items.append(unspent_item(1, COMMITMENT, PROOF))
            index += 1
            continue
        height = 0   # the largest fully spent subtree that starts here
        while (height < max_height and index % (2 << height) == 0 and index + (2 << height) <= leaves
               and not any(index <= x < index + (2 << height) for x in unspent)):
            height += 1
        items.append(pruned_item(height, subtree(out_hashes, index, height), subtree(rp_hashes, index, height)))
        index += 1 << height
    return items, (plain_out.root(), plain_rp.root(), plain_bitmap_root(unspent, leaves))


def write(name, data, journal=None):
    open("%s/chain-%s.input" % (OUT, name), "wb").write(data)
    path = "%s/chain-%s.expected" % (OUT, name)
    if journal is None:
        try:
            run_input(data, GENS)
        except ValueError as why:
            refused = str(why)
        else:
            raise SystemExit("%s is accepted by the model" % name)
        if os.path.exists(path):
            os.remove(path)
        print("%-28s %7d bytes  refused: %s" % (name, len(data), refused))
        return
    assert run_input(data, GENS) == journal, name
    open(path, "wb").write(journal)
    print("%-28s %7d bytes  journal" % (name, len(data)))


def run(name, leaves, unspent, splits=(), max_height=63):
    items, plain = scenario(leaves, set(unspent), max_height)
    state = State()
    cuts = [0] + [len(items) * s // 100 for s in splits] + [len(items)]
    last = None
    for part, (a, b) in enumerate(zip(cuts, cuts[1:])):
        data, journal = leaf(state, b"".join(items[a:b]), GENS)
        write(name if len(cuts) == 2 else "%s-part%d" % (name, part + 1), data, journal)
        last = data, journal
    assert state.leaves == leaves and state.unspent == len(set(unspent))
    assert (state.outputs.root(), state.proofs.root(), state.bitmap_root()) == plain, name
    return items, last


def main():
    # one chunk, two chunks, an empty chunk in between, empty chunks at the end, small subtrees only
    run("genesis", 1, [0])
    run("one-chunk", 700, [0, 5, 699])
    run("chunk-edge", 2600, [1023, 1024, 2500], splits=(40,))
    run("empty-chunk-between", 4096 + 17, [3, 4096 + 16])
    run("empty-chunks-at-end", 8192, [2100], splits=(30, 70))
    run("small-subtrees", 300, [7, 150], max_height=2)
    run("all-spent", 2048, [])

    # inputs the program must refuse
    items, (good, _) = run("refuse-base", 40, [9, 20])
    os.remove(OUT + "/chain-refuse-base.input"); os.remove(OUT + "/chain-refuse-base.expected")

    def bad(name, change):
        data = bytearray(good)
        change(data)
        write(name + ".bad", bytes(data))

    body = len(State().body())
    first_unspent = next(i for i, item in enumerate(items) if item[0] == 0)
    at = 4 + body + 4 + sum(len(item) for item in items[:first_unspent])
    bad("proof-byte", lambda d: d.__setitem__(at + 35 + 300, d[at + 35 + 300] ^ 1))
    bad("commitment-byte", lambda d: d.__setitem__(at + 10, d[at + 10] ^ 1))
    bad("features", lambda d: d.__setitem__(at + 1, 2))
    bad("item-kind", lambda d: d.__setitem__(at, 2))
    bad("item-count", lambda d: d.__setitem__(4 + body + 3, d[4 + body + 3] + 1))
    bad("length", lambda d: d.__setitem__(3, d[3] ^ 1))
    bad("subtree-too-high", lambda d: d.__setitem__(4 + body + 4 + 1, 64))
    bad("trailing-byte", lambda d: d.extend(b"\0"))
    # a start state that cannot be: leaf count without its peaks, bits set beyond the leaves done
    bad("state-peaks", lambda d: d.__setitem__(4 + 7, 1))
    bad("state-partial-bit", lambda d: d.__setitem__(4 + body - 1, 1))
    # a subtree of two leaves after one leaf
    one = State().body() + (2).to_bytes(4, "big") + unspent_item(1, COMMITMENT, PROOF) + pruned_item(1, bytes(32), bytes(32))
    write("subtree-not-aligned.bad", len(one).to_bytes(4, "big") + one)
    # no items at all
    empty = State().body() + (0).to_bytes(4, "big")
    write("empty-batch.bad", len(empty).to_bytes(4, "big") + empty)


if __name__ == "__main__":
    main()
