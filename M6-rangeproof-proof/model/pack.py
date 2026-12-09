#!/usr/bin/env python3
"""Turn vector files into inputs of the measuring program.

    pack.py <vector file> <output prefix> [count]

A vector file holds `commitment proof` in hex, one pair per line. Writes
<prefix>.input (count u16 | pairs) and, if the model accepts every pair,
<prefix>.expected (the journal). With `count` the pairs are repeated or cut to
that number (for measurements).
"""
import hashlib
import sys

from rangeproof_model import generators, verify_all

MAGIC = b"GRINRP0\0"


def main():
    path, prefix = sys.argv[1], sys.argv[2]
    pairs = [tuple(bytes.fromhex(part) for part in line.split()) for line in open(path) if line.strip()]
    if len(sys.argv) > 3:
        count = int(sys.argv[3])
        pairs = (pairs * (count // len(pairs) + 1))[:count]
    body = b"".join(commitment + proof for commitment, proof in pairs)
    open(prefix + ".input", "wb").write(len(pairs).to_bytes(2, "big") + body)
    if verify_all(pairs, generators()):
        journal = MAGIC + len(pairs).to_bytes(4, "big") + hashlib.sha256(body).digest()
        open(prefix + ".expected", "wb").write(journal)
        print(prefix, len(pairs), "pairs: valid")
    else:
        print(prefix, len(pairs), "pairs: REFUSED by the model (no .expected written)")


if __name__ == "__main__":
    main()
