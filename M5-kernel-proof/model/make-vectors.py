#!/usr/bin/env python3
"""Inputs and expected journals for the kernel program.

usage: make-vectors.py <output folder> [kernels in the benchmark input, default 1024]

Writes <name>.input and <name>.expected (the journal the program must commit),
and <name>.bad.input for inputs on which the program must stop.

  genesis        the one real Mainnet kernel, from the empty state; its MMR root
                 is the kernel_root of the Mainnet genesis header
  mixed          48 generated kernels of all four kinds after the genesis kernel
  bench-N        N generated kernels after the genesis kernel, for measuring

Generated kernels are signed here with throwaway keys by the rules of
kernel_model.py; they are not on any chain. They cost the program the same
work as real ones: one signature check, one MMR append, one point addition.
"""
from hashlib import sha256
from pathlib import Path
import random
import sys

from kernel_model import (COINBASE, G, HEIGHT_LOCKED, N, NO_RECENT_DUPLICATE, P, PLAIN, add, advance, compressed,
                          is_square, message, mul, state)

GENESIS_KERNEL = bytes([COINBASE]) + bytes(16) + bytes.fromhex(
    "096385d86c5cfda718aa0b7295be0adf7e5ac051edfe130593a2a257f09f78a3b1"
    "50d029ab1ce0fa793cc0d5e86fc76f69121636a56b21ba71ba640c2a486a2a14"
    "43fdbcb2e4f615a8fd1216b3293ffada50844b43f40b6c1bbcfbd4a6e96775ed")
GENESIS_KERNEL_ROOT = "e8bb096a73cbe6e099968965f5342fc1702ee2802802902286dcf0f279e326bf"


def commitment(point):
    return bytes([8 if is_square(point[1]) else 9]) + point[0].to_bytes(32, "big")


def sign(rng, kind, fee=0, lock=0):
    head = bytes([kind]) + fee.to_bytes(8, "big") + lock.to_bytes(8, "big")
    secret = rng.randrange(1, N)
    key = mul(secret, G)
    nonce = rng.randrange(1, N)
    point = mul(nonce, G)
    if not is_square(point[1]):
        nonce = N - nonce
    body = head + commitment(key)
    r_x = point[0].to_bytes(32, "big")
    e = int.from_bytes(sha256(r_x + compressed(key) + message(body + bytes(64))).digest(), "big")
    return body + r_x + ((nonce + e * secret) % N).to_bytes(32, "big")


def kernels(rng, count):
    result = []
    for index in range(count):
        kind = (COINBASE, PLAIN, PLAIN, HEIGHT_LOCKED, COINBASE, NO_RECENT_DUPLICATE, PLAIN, COINBASE)[index % 8]
        fee = 0 if kind == COINBASE else rng.randrange(1, 1 << 40)
        lock = {HEIGHT_LOCKED: rng.randrange(1, 1 << 32), NO_RECENT_DUPLICATE: rng.randrange(1, 10_080)}.get(kind, 0)
        result.append(sign(rng, kind, fee, lock))
    return result


def encode(leaves, peaks, total, batch):
    point = bytes(33) if total is None else compressed(total)
    return (len(batch).to_bytes(2, "big") + leaves.to_bytes(8, "big") + bytes([len(peaks)]) + b"".join(peaks)
            + point + b"".join(batch))


def case(out, name, leaves, peaks, total, batch):
    before = state(leaves, peaks, total)
    data = encode(leaves, peaks, total, batch)
    peaks = list(peaks)
    leaves, total = advance(batch, leaves, peaks, total)
    (out / f"{name}.input").write_bytes(data)
    (out / f"{name}.expected").write_bytes(b"GRINK01\0" + before + state(leaves, peaks, total))
    print(f"{name}: {len(batch)} kernels, {len(data)} bytes")
    return leaves, peaks, total


def main():
    out = Path(sys.argv[1])
    bench = int(sys.argv[2]) if len(sys.argv) > 2 else 1024
    out.mkdir(parents=True, exist_ok=True)
    rng = random.Random(20261209)

    leaves, peaks, total = case(out, "genesis", 0, [], None, [GENESIS_KERNEL])
    assert state(leaves, peaks, total)[8:40].hex() == GENESIS_KERNEL_ROOT, "genesis kernel root"
    mixed = kernels(rng, 48)
    case(out, "mixed", leaves, peaks, total, mixed)
    case(out, f"bench-{bench}", leaves, peaks, total, kernels(rng, bench))

    def bad(name, change):
        batch = [bytearray(kernel) for kernel in mixed[:8]]
        change(batch)
        (out / f"{name}.bad.input").write_bytes(encode(leaves, peaks, total, [bytes(kernel) for kernel in batch]))

    def flip(index, offset):
        def change(batch):
            batch[index][offset] ^= 1
        return change

    bad("signature-s", flip(5, 113))
    bad("signature-r", flip(5, 60))
    bad("fee-under-signature", flip(1, 8))
    bad("lock-under-signature", flip(3, 16))
    bad("excess-sign-bit", flip(2, 17))
    bad("excess-x", flip(2, 40))
    bad("coinbase-with-fee", flip(0, 8))
    bad("plain-with-lock", flip(1, 16))
    bad("unknown-kind", lambda batch: batch[0].__setitem__(0, 4))
    wrong_sum = bytearray(encode(leaves, peaks, total, mixed[:8]))
    wrong_sum[11 + 32 * len(peaks)] = 5
    (out / "start-sum-not-a-point.bad.input").write_bytes(bytes(wrong_sum))
    (out / "peaks-do-not-fit.bad.input").write_bytes(encode(leaves + 2, peaks, total, mixed[:8]))
    print("negative cases written")


if __name__ == "__main__":
    main()
