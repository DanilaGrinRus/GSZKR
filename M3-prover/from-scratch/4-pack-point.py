#!/usr/bin/env python3
"""Put the final journal, the final receipt and the context into one point file.

usage: 4-pack-point.py <final.expected> <final.receipt> <context.bin> <output folder>

The layout is the one wallets ship and the verifier of ../../M4-verifier reads:

  GRINPT1\\0 | length u32 | GRINGP1\\0 | journal (264 bytes) | receipt | GRINCTX1 ...

Before writing, the context is checked against the journal with the Python
model: its headers must reproduce the endpoint state the receipt commits to.
This does not verify the receipt. Run grin-history-verify on the result.
"""
from hashlib import sha256
from pathlib import Path
import sys

from common import CONTEXT, model


def main():
    if len(sys.argv) != 5:
        raise SystemExit(__doc__)
    journal, receipt, context = (Path(item).read_bytes() for item in sys.argv[1:4])
    folder = Path(sys.argv[4])
    if len(journal) != 264:
        raise SystemExit("the journal of the recursive program is 264 bytes")
    if context[:8] != b"GRINCTX1":
        raise SystemExit("not a context file (GRINCTX1)")
    peak_count, header_count = context[8], context[9]
    at = 10 + 32 * peak_count
    peaks = [context[10 + 32 * i:10 + 32 * (i + 1)] for i in range(peak_count)]
    headers = []
    for _ in range(header_count):
        length = int.from_bytes(context[at:at + 2], "big")
        headers.append(context[at + 2:at + 2 + length])
        at += 2 + length
    if at != len(context):
        raise SystemExit("trailing bytes in the context")
    for header in headers:
        model.append(header, peaks)
    if model.summary(headers[-CONTEXT:], peaks) != journal[-112:]:
        raise SystemExit("the context does not reproduce the endpoint of the journal")

    container = b"GRINGP1\0" + journal + receipt
    point = b"GRINPT1\0" + len(container).to_bytes(4, "big") + container + context
    height = int.from_bytes(journal[-112:-104], "big")
    folder.mkdir(parents=True, exist_ok=True)
    out = folder / f"GrinSight-Mainnet-{height}.gspoint"
    if out.exists():
        raise SystemExit(f"{out} already exists")
    out.write_bytes(point)
    print(f"{out.name}: height {height}, header hash {journal[-104:-72].hex()}")
    print(f"  {len(point)} bytes, receipt {len(receipt)} bytes, sha256 {sha256(point).hexdigest()}")


if __name__ == "__main__":
    main()
