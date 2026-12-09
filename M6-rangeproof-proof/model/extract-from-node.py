#!/usr/bin/env python3
"""Take real (commitment, range proof) pairs from the data of a synced Grin node.

    extract-from-node.py <chain_data folder> <count> <vector file>

Reads txhashset/output/pmmr_data.bin (34 bytes a record: features, commitment)
and txhashset/rangeproof/pmmr_data.bin (683 bytes a record: length u64, proof).
The two files hold the same leaves in the same order. Pairs are taken evenly
across the files, and every one must pass the model, or nothing is written:
that is also the check that the records were paired right.
"""
import os
import sys

from rangeproof_model import generators, verify


def pairs(outputs, proofs, n, count, shift_out, shift_proof, gens):
    step = max(1, n // count)
    lines = []
    with open(outputs, "rb") as fo, open(proofs, "rb") as fp:
        for i in range(count):
            at = i * step
            fo.seek((at + shift_out) * 34)
            fp.seek((at + shift_proof) * 683)
            commitment = fo.read(34)[1:]
            record = fp.read(683)
            length = int.from_bytes(record[:8], "big")
            proof = record[8:8 + length]
            if length > 675 or not verify(commitment, proof, gens):
                print("record %d does not pass the model (shift %d/%d)" % (at, shift_out, shift_proof))
                return []
            lines.append(commitment.hex() + " " + proof.hex())
    return lines


def main():
    folder, count, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    outputs = os.path.join(folder, "txhashset", "output", "pmmr_data.bin")
    proofs = os.path.join(folder, "txhashset", "rangeproof", "pmmr_data.bin")
    n_out, n_proof = os.path.getsize(outputs) // 34, os.path.getsize(proofs) // 683
    print("records: %d outputs, %d range proofs" % (n_out, n_proof))
    gens = generators()
    # The two files can differ by a few records (one was compacted or flushed
    # at another moment). Then the pairs are looked for from the start of the
    # files and, if that fails, from their end. The model decides.
    shifts = [(0, 0)] if n_out == n_proof else [(0, 0), (max(0, n_out - n_proof), max(0, n_proof - n_out))]
    lines = []
    for shift_out, shift_proof in shifts:
        lines = pairs(outputs, proofs, min(n_out, n_proof), count, shift_out, shift_proof, gens)
        if lines:
            break
    if not lines:
        # the difference is somewhere in the middle: the start of the files still pairs
        lines = pairs(outputs, proofs, count * 4, count, 0, 0, gens)
    if not lines:
        sys.exit("no way of pairing the records passes the model")
    open(out, "w").write("\n".join(lines) + "\n")
    print("written %d pairs to %s" % (count, out))


if __name__ == "__main__":
    main()
