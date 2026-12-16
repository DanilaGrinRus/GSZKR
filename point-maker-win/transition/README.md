# GSZKR 0.4.4 · Incremental M6

The M6 property at a boundary is that every output marked live has a valid range proof. The header authenticates the output PMMR, bitmap and rangeproof PMMR. When an old output is spent, range proofs for all other old live outputs are already covered. This guest keeps that coverage without proving the old suffix again.

## Verified statement

1. Verify the previous receipt under the pinned M6 v1 join image, or under the same transition image as the enclosing journal. Every recursive step increases the number of leaves. The external verifier requires the initial state in the outer journal to be the canonical empty state. An arbitrary suffix cannot be used as a genesis proof.
2. Verify one new suffix under the pinned original leaf or join image. That image verifies the range proofs for new live outputs and carries forward the two trees and bitmap. Outputs added and spent within the same interval can be represented by their position-dependent hashes, as in M6 v1.
3. Authenticate both state bodies at the cut using the state digests in the two verified journals. Check the same leaf count, output peaks, proof peaks and both PMMR roots. A change at an old position can only clear an existing bit. Rebuild the bitmap peaks over 1,024-bit pages from a common set of aligned subtrees and opened changed pages. Check the old and replacement partial pages, zero padding, deferred empty pages and exact decrease of the live count.
4. Commit the previous initial state and the suffix end under the new journal domain. The host verifies the receipt, complete bitmap, peaks, output count and roots against M3. M5 and M5.1 are checked separately at the same header. The point cannot determine which chain a receiving node should follow.

For equal leaf counts the two authenticated states at the cut have identical positions in the two PMMRs. By induction each surviving old bit refers to an output already proved valid. Newly set live bits can only come from the verified suffix. Clearing a bit by itself does not establish a legitimate spend. The final state still needs the authenticated header, and the receiving node still performs branch selection, sum checks and its own validation of chain state. No owner keys enter this proof.

## Format

All lengths and positions below are big endian. The initial 32 bytes carry the transition image ID. A 328-byte previous join or transition journal follows. The suffix selector is 0 for a 296-byte leaf journal and 1 for a 328-byte original join journal. A u32 length and that many witness bytes complete the input. Both child receipts are RISC Zero assumptions discharged during proving.

The witness starts with two u32 length-prefixed state bodies. Then each token either opens a page (0, 128 old bytes, 128 replacement bytes), or shares an aligned subtree (height + 1, 32 bytes of subtree hash). A shared subtree occupies the same interval on both sides. No token can cross the retained page boundary. When the tree shrinks, the last retained full page must be opened and nonempty, and every dropped page must open to zero on the new side. Empty trailing partial pages have the same convention as the original M6. Witnesses are local prover inputs.

The new outer magic is **GRINRPT2**, container **GRINRC2** plus NUL, journal **GRINRT1** plus NUL. The public journal is 328 bytes. It carries the image ID, 144-byte initial state and 144-byte final state. File length prefixes and the external state body and bitmap retain their original encoding. A v1 image is never accepted in place of a v2 image.

## Reproduce

Use Linux with the RISC Zero guest toolchain listed in [the input notes](../NODE-INPUTS-0.4.4.md). Run `bash point-maker-win/transition/reproduce.sh` from a checkout. The script builds the locked guest, packages it with the repository's rprove packer and checks both its image ID and the complete ELF. Set RPROVE to a prebuilt compatible packer if available. Tests of the shared bitmap logic are in src/node/transition.rs. The integration checks are test_transition.py and test_bitmap.py.

This is an experimental prover and verifier. The new guest and protocol have not been independently audited.

## Check a saved transition with rprove

From the point-maker-win directory, put the two extracted fields in a temporary folder. Set POINT to the path of a v2 .gsrpoint. Use the rprove executable built above and compare the program ID and ELF digest against NODE-INPUTS-0.4.4.md.

```bash
tmp=$(mktemp -d)
python3 - "$POINT" "$tmp" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]).read_bytes()
d = Path(sys.argv[2])
assert p[:8] == b'GRINRPT2'
c = p[12:12+int.from_bytes(p[8:12], 'big')]
assert c[:8] == b'GRINRC2\0' and c[8:16] == b'GRINRT1\0' and len(c) > 336
(d/'journal.bin').write_bytes(c[8:336])
(d/'proof.bin').write_bytes(c[336:])
PY
"$RPROVE" verify assets/node/transition.elf "$tmp/journal.bin" "$tmp/proof.bin"
```

This verifies only the recursive receipt. Also run the kit's `--node check` against the matching .gsz to check all four files, including the bitmap and header binding.
