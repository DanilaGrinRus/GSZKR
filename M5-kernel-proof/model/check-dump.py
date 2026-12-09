#!/usr/bin/env python3
"""Check a kernel dump of a node against the header it names.

    check-dump.py <dump file> [signatures to verify, default 0]

The dump (gszkr-node --dump-kernels, or --dump-receipts) holds a header's
kernel_mmr_size and kernel_root and every kernel in the order of the kernel
MMR. This builds the MMR over them with the model and compares its root with
the header's. Signatures are not verified here unless a number is given: then
that many kernels, spread over the dump, are checked with the model (slow).
"""
import sys
import time

from kernel_model import KERNEL, append, nodes, root, signature_valid


def main():
    path = sys.argv[1]
    sample = int(sys.argv[2]) if len(sys.argv) > 2 else 0
    started = time.time()
    kinds = [0, 0, 0, 0]
    with open(path, "rb") as dump:
        head = dump.read(8 + 8 + 32 + 8 + 32)
        if len(head) != 88 or head[:8] != b"GRINKD01":
            raise SystemExit("not a kernel dump")
        height = int.from_bytes(head[8:16], "big")
        size = int.from_bytes(head[48:56], "big")
        print("header %d %s" % (height, head[16:48].hex()))
        leaves, peaks = 0, []
        chosen = []
        while True:
            block = dump.read(KERNEL * 4096)
            if not block:
                break
            if len(block) % KERNEL:
                raise SystemExit("the dump ends inside a kernel")
            for at in range(0, len(block), KERNEL):
                kernel = block[at:at + KERNEL]
                append(kernel, leaves, peaks)
                if kernel[0] < 4:
                    kinds[kernel[0]] += 1
                if sample and leaves % 9973 == 0:
                    chosen.append(kernel)
                leaves += 1
    print("%d kernels (plain %d, coinbase %d, height locked %d, no recent duplicate %d), %s number, %.0f s"
          % (leaves, *kinds, "an even" if leaves % 2 == 0 else "AN ODD", time.time() - started))
    ok = True
    for name, ours, theirs in (("kernel_mmr_size", nodes(leaves), size), ("kernel_root", root(leaves, peaks).hex(), head[56:88].hex())):
        same = ours == theirs
        ok = ok and same
        print("%-16s %s  %s" % (name, "matches the header" if same else "DIFFERS", ours))
        if not same:
            print("%-16s header:             %s" % ("", theirs))
    if sample and chosen:
        step = max(1, len(chosen) // sample)
        chosen = chosen[::step][:sample]
        started = time.time()
        valid = all(signature_valid(kernel) for kernel in chosen)
        ok = ok and valid
        print("%d signatures spread over the dump: %s, %.0f s" % (len(chosen), "valid" if valid else "NOT VALID", time.time() - started))
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
