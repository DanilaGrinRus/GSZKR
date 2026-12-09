#!/usr/bin/env python3
"""Plan a small kernel receipt that starts at the empty state, as a real one must.

usage: plan-demo.py <image ID of the join program, hex> <output folder>

Three leaves: the Mainnet genesis kernel alone, then the 48 kernels of the
`mixed` vector in two halves. Two joins: (genesis + first half), then that
with the second half. The second join has a join receipt as its left child,
so the recursion is exercised.

Writes leaf-N.input / leaf-N.expected, join-1.expected, join-2.expected and
peaks.bin: the peaks of the kernel MMR at the end (count u8 | peaks).
"""
from pathlib import Path
import sys

from kernel_model import KERNEL, advance, compressed, state

HERE = Path(__file__).resolve().parent


def kernels_of(name):
    data = (HERE.parent / "vectors" / f"{name}.input").read_bytes()
    count = int.from_bytes(data[:2], "big")
    body = data[11 + 32 * data[10] + 33:]
    return [body[i * KERNEL:(i + 1) * KERNEL] for i in range(count)]


def main():
    image, out = bytes.fromhex(sys.argv[1]), Path(sys.argv[2])
    if len(image) != 32:
        raise SystemExit("the image ID is 32 bytes in hex")
    out.mkdir(parents=True, exist_ok=True)
    mixed = kernels_of("mixed")
    leaves, peaks, total = 0, [], None
    empty = state(leaves, peaks, total)
    for number, batch in enumerate((kernels_of("genesis"), mixed[:24], mixed[24:]), 1):
        before = state(leaves, peaks, total)
        point = bytes(33) if total is None else compressed(total)
        encoded = (len(batch).to_bytes(2, "big") + leaves.to_bytes(8, "big") + bytes([len(peaks)])
                   + b"".join(peaks) + point + b"".join(batch))
        leaves, total = advance(batch, leaves, peaks, total)
        after = state(leaves, peaks, total)
        (out / f"leaf-{number}.input").write_bytes(encoded)
        (out / f"leaf-{number}.expected").write_bytes(b"GRINK01\0" + before + after)
        if number > 1:
            (out / f"join-{number - 1}.expected").write_bytes(b"GRINKR1\0" + image + empty + after)
    (out / "peaks.bin").write_bytes(bytes([len(peaks)]) + b"".join(peaks))
    print(f"{leaves} kernels from the empty state; root {after[8:40].hex()}; sum {after[40:73].hex()}")


if __name__ == "__main__":
    main()
