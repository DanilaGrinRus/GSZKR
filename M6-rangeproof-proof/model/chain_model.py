#!/usr/bin/env python3
"""The chain-bound range proof program, in plain Python.

The program walks the leaves of Grin's output MMR in order, a batch at a time.
An item of a batch is either

    an unspent output:  features | commitment | range proof
        the proof must be valid for the commitment; the output is appended to
        the output MMR, the proof to the range proof MMR, bit 1 to the bitmap;
    a pruned subtree:   height | its hash in the output MMR | its hash in the
        range proof MMR
        2^height spent leaves at once; bits 0 go to the bitmap.

After the last leaf the state names three roots a Grin header commits to:

    range_proof_root = range proof MMR root
    output_root      = H(output_mmr_size | output MMR root | bitmap root)     (header version 3 and up)

The bitmap root is what ties "unspent" to the chain: an unspent output passed
off as pruned (to skip its range proof) changes the bitmap, and with it
output_root. So a receipt whose end state matches a header says: every output
unspent at that header has a valid range proof.

Hashes are BLAKE2b-256 as in Grin: a leaf is H(position | data), a parent is
H(position | left | right), positions count MMR nodes from 0. The bitmap
accumulator is an MMR over 1024-bit chunks (chain/src/txhashset/bitmap_accumulator.rs):
chunks up to the last one with a set bit, empty ones in between included.
"""
import hashlib

from rangeproof_model import generators, verify_all

CHUNK_BITS = 1024
CHUNK_BYTES = CHUNK_BITS // 8
PROOF = 675
LEAF_MAGIC = b"GRINRP1\0"
STATE = 8 + 32 + 32 + 32 + 8 + 32
ZERO = bytes(32)


def h(*parts):
    return hashlib.blake2b(b"".join(parts), digest_size=32).digest()


def u64(value):
    return value.to_bytes(8, "big")


def nodes(leaves):
    """MMR nodes in a tree of that many leaves."""
    return 2 * leaves - bin(leaves).count("1")


class Mmr:
    """Peaks of an MMR to which leaves and whole subtrees are appended."""

    def __init__(self, leaves=0, peaks=()):
        if len(peaks) != bin(leaves).count("1"):
            raise ValueError("a peak for every set bit of the leaf count")
        self.leaves, self.peaks = leaves, list(peaks)

    def push_subtree(self, height, node):
        """Append a full subtree of 2^height leaves whose root hash is `node`."""
        if self.leaves % (1 << height):
            raise ValueError("a subtree of that height does not start here")
        position = nodes(self.leaves) + (2 << height) - 2
        pending = self.leaves >> height
        while pending & 1:
            position += 1
            node = h(u64(position), self.peaks.pop(), node)
            pending >>= 1
        self.peaks.append(node)
        self.leaves += 1 << height

    def push_leaf(self, data):
        self.push_subtree(0, h(u64(nodes(self.leaves)), data))

    def root(self):
        if not self.peaks:
            return ZERO
        size = u64(nodes(self.leaves))
        root = self.peaks[-1]
        for peak in reversed(self.peaks[:-1]):
            root = h(size, peak, root)
        return root


class State:
    def __init__(self):
        self.outputs, self.proofs = Mmr(), Mmr()
        self.chunks = Mmr()          # bitmap chunks appended so far
        self.empty = 0               # whole empty chunks not appended yet
        self.partial = bytearray(CHUNK_BYTES)
        self.unspent = 0

    @property
    def leaves(self):
        return self.outputs.leaves

    def _close_chunk(self):
        if any(self.partial):
            for _ in range(self.empty):
                self.chunks.push_leaf(bytes(CHUNK_BYTES))
            self.chunks.push_leaf(bytes(self.partial))
            self.empty = 0
            self.partial = bytearray(CHUNK_BYTES)
        else:
            self.empty += 1

    def _bits(self, count, value):
        """Append `count` equal bits; the leaf count is moved by the caller."""
        at = self.leaves % CHUNK_BITS
        while count:
            if at == 0 and not value and count >= CHUNK_BITS:
                self.empty += count // CHUNK_BITS      # whole empty chunks at once
                count %= CHUNK_BITS
                continue
            take = min(CHUNK_BITS - at, count)
            if value:
                for bit in range(at, at + take):
                    self.partial[bit // 8] |= 0x80 >> (bit % 8)
            at += take
            count -= take
            if at == CHUNK_BITS:
                self._close_chunk()
                at = 0

    def push_unspent(self, features, commitment, proof):
        if features not in (0, 1) or len(commitment) != 33 or len(proof) != PROOF:
            raise ValueError("malformed output")
        self._bits(1, True)
        self.outputs.push_leaf(bytes([features]) + commitment)
        self.proofs.push_leaf(u64(len(proof)) + proof)
        self.unspent += 1

    def push_pruned(self, height, output_hash, proof_hash):
        if height > 62 or self.leaves % (1 << height):
            raise ValueError("a subtree of that height does not start here")
        self._bits(1 << height, False)
        self.outputs.push_subtree(height, output_hash)
        self.proofs.push_subtree(height, proof_hash)

    def bitmap_root(self):
        chunks = Mmr(self.chunks.leaves, self.chunks.peaks)
        if any(self.partial):
            for _ in range(self.empty):
                chunks.push_leaf(bytes(CHUNK_BYTES))
            chunks.push_leaf(bytes(self.partial))
        return chunks.root()

    def body(self):
        """Everything the next batch needs: the input of a leaf starts with it."""
        return b"".join([
            u64(self.leaves), u64(self.unspent), *self.outputs.peaks, *self.proofs.peaks,
            u64(self.chunks.leaves), *self.chunks.peaks, u64(self.empty), bytes(self.partial)])

    def committed(self):
        """The 144 bytes a journal carries for a state."""
        return b"".join([
            u64(self.leaves), self.outputs.root(), self.proofs.root(), self.bitmap_root(), u64(self.unspent),
            h(b"GRIN range proof checkpoint v1", self.body())])

    def output_root(self):
        """What a header of version 3 or later names as output_root."""
        return h(u64(nodes(self.leaves)), self.outputs.root(), self.bitmap_root())


def unspent_item(features, commitment, proof):
    return bytes([0, features]) + commitment + proof


def pruned_item(height, output_hash, proof_hash):
    return bytes([1, height]) + output_hash + proof_hash


def apply(state, items, gens):
    """Apply a batch to `state`; ValueError if the program would stop."""
    pairs = []
    at = 0
    count = 0
    while at < len(items):
        kind = items[at]
        if kind == 0:
            item = items[at:at + 2 + 33 + PROOF]
            if len(item) != 2 + 33 + PROOF:
                raise ValueError("short item")
            state.push_unspent(item[1], item[2:35], item[35:])
            pairs.append((item[2:35], item[35:]))
        elif kind == 1:
            item = items[at:at + 66]
            if len(item) != 66:
                raise ValueError("short item")
            state.push_pruned(item[1], item[2:34], item[34:])
        else:
            raise ValueError("unknown kind of item")
        at += len(item)
        count += 1
    if count == 0:
        raise ValueError("empty batch")
    if pairs and not verify_all(pairs, gens):
        raise ValueError("a range proof is not valid")
    return count


def load(body):
    """A state from its body, and how many bytes that took; ValueError if it cannot be a state."""
    def take(count):
        nonlocal at
        part = body[at:at + count]
        if len(part) != count:
            raise ValueError("short state")
        at += count
        return part

    def peaks(leaves):
        return [take(32) for _ in range(bin(leaves).count("1"))]

    at = 0
    state = State()
    leaves = int.from_bytes(take(8), "big")
    state.unspent = int.from_bytes(take(8), "big")
    state.outputs = Mmr(leaves, peaks(leaves))
    state.proofs = Mmr(leaves, peaks(leaves))
    chunks = int.from_bytes(take(8), "big")
    state.chunks = Mmr(chunks, peaks(chunks))
    state.empty = int.from_bytes(take(8), "big")
    state.partial = bytearray(take(CHUNK_BYTES))
    if leaves >= 1 << 62 or state.unspent > leaves or chunks + state.empty != leaves // CHUNK_BITS:
        raise ValueError("the counts of the state do not fit together")
    for bit in range(leaves % CHUNK_BITS, CHUNK_BITS):
        if state.partial[bit // 8] & (0x80 >> (bit % 8)):
            raise ValueError("a bit beyond the leaves done")
    return state, at


def run_input(data, gens):
    """What the leaf program does with an input: its journal, or ValueError."""
    if len(data) < 4 or int.from_bytes(data[:4], "big") != len(data) - 4:
        raise ValueError("input length")
    state, at = load(data[4:])
    at += 4
    if len(data) < at + 4:
        raise ValueError("short input")
    count = int.from_bytes(data[at:at + 4], "big")
    before = state.committed()
    if apply(state, data[at + 4:], gens) != count:
        raise ValueError("item count")
    return LEAF_MAGIC + before + state.committed()


def leaf_input(state, items, count):
    """Input of the leaf program: state body | item count u32 | items, with its length in front."""
    data = state.body() + count.to_bytes(4, "big") + items
    return len(data).to_bytes(4, "big") + data


def leaf(state, items, gens):
    """Run one batch: (input, journal). `state` is moved to the end state."""
    import copy
    before = copy.deepcopy(state)
    count = apply(state, items, gens)
    return leaf_input(before, items, count), LEAF_MAGIC + before.committed() + state.committed()


POINT_MAGIC = b"GRINRPT1"
CONTAINER_MAGIC = b"GRINRC1\0"
JOIN_JOURNAL = 8 + 32 + 2 * STATE


def bitmap_of(state_items):
    """Bitmap of unspent leaves (bit i of byte i // 8, highest bit first) from a walk's items."""
    bits, leaves = bytearray(), 0
    for item in state_items:
        count = 1 if item[0] == 0 else 1 << item[1]
        if item[0] == 0:
            while len(bits) <= leaves // 8:
                bits.append(0)
            bits[leaves // 8] |= 0x80 >> (leaves % 8)
        leaves += count
    bits.extend(bytes((leaves + 7) // 8 - len(bits)))
    return bytes(bits[:(leaves + 7) // 8])


def bitmap_root(bitmap, leaves):
    """Root of Grin's bitmap accumulator over the first `leaves` bits of `bitmap`."""
    chunks = [bitmap[i:i + CHUNK_BYTES].ljust(CHUNK_BYTES, b"\0") for i in range(0, (leaves + 7) // 8, CHUNK_BYTES)]
    while chunks and not any(chunks[-1]):
        chunks.pop()
    mmr = Mmr()
    for chunk in chunks:
        mmr.push_leaf(chunk)
    return mmr.root()


def check_parts(committed, body, bitmap):
    """What a point file adds to a receipt: the state body and the bitmap behind the
    committed end state. Returns the state; ValueError if they are not the ones committed."""
    if h(b"GRIN range proof checkpoint v1", body) != committed[112:]:
        raise ValueError("the state body is not the one the receipt commits to")
    state, used = load(body)
    if used != len(body) or state.committed() != committed:
        raise ValueError("the state body does not give the committed state")
    if len(bitmap) != (state.leaves + 7) // 8 or (state.leaves % 8 and bitmap[-1] & (0xff >> (state.leaves % 8))):
        raise ValueError("the bitmap is not as long as the walk")
    if bitmap_root(bitmap, state.leaves) != committed[72:104]:
        raise ValueError("the bitmap is not the one the receipt commits to")
    if sum(bin(byte).count("1") for byte in bitmap) != state.unspent:
        raise ValueError("the bitmap does not hold as many unspent outputs")
    return state


def make_point(container, body, bitmap):
    """`GRINRPT1 | container length u32 | container | body length u32 | body | bitmap`."""
    if container[:8] != CONTAINER_MAGIC or len(container) <= 8 + JOIN_JOURNAL:
        raise ValueError("not a receipt container")
    check_parts(container[8 + 40 + STATE:8 + JOIN_JOURNAL], body, bitmap)
    return POINT_MAGIC + len(container).to_bytes(4, "big") + container + len(body).to_bytes(4, "big") + body + bitmap


if __name__ == "__main__":
    # The Mainnet genesis block has one output. Its header (version 1) names
    # the two MMR roots directly; this fixes both leaf hashes against real data.
    commitment, proof = (bytes.fromhex(part) for part in open("../vectors/genesis.vector").read().split())
    state = State()
    apply(state, unspent_item(1, commitment, proof), generators())
    assert state.outputs.root().hex() == "fa7566d275006c6c467876758f2bc87e4cebd2020ae9cf9f294c6217828d6872"
    assert state.proofs.root().hex() == "1b7fff259aee3edfb5867c4775e4e1717826b843cda6685e5140442ece7bfc2e"
    print("genesis: output_root and range_proof_root of the Mainnet genesis header reproduced")
