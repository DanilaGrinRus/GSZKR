#!/usr/bin/env python3
"""Cut one input of the kernel program into consecutive parts, and name the journal of their join.

usage: split.py <input> <parts> <image ID of the join program, hex> <output folder>

Writes part-NN.input / part-NN.expected for the leaf program and, for joining
them left to right, join-NN.expected: the journal of the join of parts 00..NN.
Everything is computed by kernel_model.py.
"""
from pathlib import Path
import sys

from kernel_model import KERNEL, advance, compressed, state


def main():
    data = Path(sys.argv[1]).read_bytes()
    parts, image, out = int(sys.argv[2]), bytes.fromhex(sys.argv[3]), Path(sys.argv[4])
    if len(image) != 32:
        raise SystemExit("the image ID is 32 bytes in hex")
    count = int.from_bytes(data[:2], "big")
    leaves = int.from_bytes(data[2:10], "big")
    peaks = [data[11 + 32 * i:43 + 32 * i] for i in range(data[10])]
    at = 11 + 32 * len(peaks)
    total_bytes, body = data[at:at + 33], data[at + 33:]
    total = None
    if total_bytes != bytes(33):
        from kernel_model import P, lift_square_y
        x, y = lift_square_y(int.from_bytes(total_bytes[1:], "big"))
        total = (x, y if y & 1 == total_bytes[0] & 1 else P - y)
    kernels = [body[i * KERNEL:(i + 1) * KERNEL] for i in range(count)]
    if count % parts:
        raise SystemExit("the kernels do not divide evenly")
    out.mkdir(parents=True, exist_ok=True)
    first = state(leaves, peaks, total)
    step = count // parts
    for index in range(parts):
        batch = kernels[index * step:(index + 1) * step]
        before = state(leaves, peaks, total)
        point = bytes(33) if total is None else compressed(total)
        encoded = (len(batch).to_bytes(2, "big") + leaves.to_bytes(8, "big") + bytes([len(peaks)])
                   + b"".join(peaks) + point + b"".join(batch))
        leaves, total = advance(batch, leaves, peaks, total)
        after = state(leaves, peaks, total)
        (out / f"part-{index:02d}.input").write_bytes(encoded)
        (out / f"part-{index:02d}.expected").write_bytes(b"GRINK01\0" + before + after)
        if index:
            (out / f"join-{index:02d}.expected").write_bytes(b"GRINKR1\0" + image + first + after)
    print(f"{parts} parts of {step} kernels; final state: {leaves} kernels, root {after[8:40].hex()}")


if __name__ == "__main__":
    main()
