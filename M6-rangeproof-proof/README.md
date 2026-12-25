# M6 (experiment) — a third receipt, for range proofs

> This folder documents the original small experiment. For Mainnet points and the newer pinned images see [Point Maker 0.4.8](../point-maker-win/README.md) and [`node-guests`](../node-guests/README.md).

**Status at the time of this experiment: a working small example with measurements. Not part of the funded milestones and not reviewed. This example covers 48 real Mainnet range proofs placed in a made-up tree.**

The header proof (M2–M4) shows that the header chain is valid. The kernel receipt (M5) covers kernel signatures and
the kernel sum. What is left of a fast sync is the range proofs: a node checks one for every unspent output,
353 349 of them on Mainnet at height 4 142 393 (9 December 2026), 675 bytes each. A node that skips them (the `minimal` and `gszk` state
modes of the wallet base) relies on proof of work for the claim that no old output hides a negative value.

The idea here is a **third, independent receipt** that gives that check back without the download:

- a program walks the leaves of the output MMR in order. For an unspent output it checks the range proof against
  the commitment and appends the output and the proof to the two MMRs; spent leaves it passes as pruned subtrees,
  by their two hashes. It also builds the bitmap of unspent leaves the way Grin does;
- at the end the state names three roots: output MMR, range proof MMR, bitmap. A Grin header commits to exactly
  these: `range_proof_root`, and `output_root = H(output_mmr_size | output MMR root | bitmap root)`;
- so a receipt whose end state matches a header says: **every output unspent at that header has a valid range
  proof**. An unspent output cannot be passed off as spent to skip its proof: the bitmap would change, and
  `output_root` with it. The header itself comes from the header receipt.

Outputs created after that header a node checks itself, as it does today.

## Results (9 Dec 2026, RTX 4070 12 GB, r0vm 3.1.0, segments of 2^20 cycles)

Range proofs alone (measuring program `rangeproof_batch`, real Mainnet proofs, all checked in one multi-scalar
multiplication):

| In one run | Cycles per range proof | Proving time | Per range proof |
|---|---|---|---|
| 1 | 16 609 752 | not proved | — |
| 8 | 4 211 973 | 146 s | 18.2 s |
| 48 | 2 740 632 | 506 s | 10.5 s |

A run costs about 14 million cycles whatever its size, and about 2.45 million cycles (9 s) for each further proof.

The receipt itself (`demo.sh`): 48 real Mainnet (commitment, range proof) pairs as the unspent outputs of a tree of
3 000 leaves, walked in three leaves and joined twice, the second join with a join receipt as its left child.

| Step | Range proofs | Cycles per range proof | Segments | Time | Receipt |
|---|---|---|---|---|---|
| leaf 1 | 17 | 3 431 451 | 60 | 260 s | 223 818 B |
| leaf 2 | 16 | 3 494 935 | 57 | 207 s | 223 818 B |
| leaf 3 | 15 | 3 568 078 | 55 | 202 s | 223 818 B |
| join of two receipts | — | about 20 500 cycles in all | 1 | 2.4 s | 223 882 B |
| verification on a CPU | — | — | — | 18 to 32 ms | — |

The result is one receipt for 3 000 leaves from the empty state, in a container of 224 218 bytes. The standalone
verifier accepts it together with the three header fields of the plan, says "not the state of that header" when
one of the fields is another, and refuses the container with one byte changed. Walking the MMRs and the bitmap
adds under 1 % to the cost of the range proofs (genesis output alone: 16 718 568 cycles against 16 609 752).

Image IDs of this build: leaf `9aec8d32…c5016249`, join `03e1cdb5…3459697a`.

Real batches (the dump of a Mainnet node at height 4 142 393, cut by `model/plan-run.py`): 353 349 unspent outputs
and 1 070 230 spent subtrees among 9 435 609 leaves.

| Batch | Unspent outputs | Spent subtrees | Cycles per range proof | Run |
|---|---|---|---|---|
| 1024-0 (oldest leaves) | 1 024 | 4 153 | 2 590 404 | executed, 65 s |
| 1024-86 | 1 024 | 3 453 | 2 579 307 | executed |
| 1024-172 | 1 024 | 3 695 | 2 582 992 | executed |
| 1024-258 | 1 024 | 3 863 | 2 586 138 | executed |
| 1024-343 | 1 024 | 67 | 2 522 850 | executed |
| 1024-345 (last) | 69 | 0 | 2 723 589 | executed |
| 64-2760 | 64 | 214 | 2 795 596 | proved: 703 s, 181 segments, 11.0 s per range proof |

In batches of 1 024 a range proof with its two leaves costs about 2.52 million cycles and a spent subtree about
17 000. The journals are the ones the model computed.

**Read across to the real chain (an estimate from these runs).** 353 349 range proofs and 1 070 230 subtrees are
about 9.1 × 10^11 cycles, about 920 000 segments. At the 3.88 s a segment of the proved batch that is about 41 days
on one RTX 4070; the kernel receipt is about 130 days. A batch of 1 024 is about 2 675 segments, 2.9 hours on that
card: batches of that size were executed, not proved, so whether one run of that length goes through is not
tested. The 345 joins add about 15 minutes.

## Commands

Everything runs on Linux or WSL 2 from this folder. Needed: Python 3, Rust (`rustup`), the RISC Zero guest
toolchain and `r0vm` 3.1.0 (`../M2-programs/reproduce.sh` installs both; for proving, an `r0vm` built with CUDA).

The rules, with no zkVM (seconds):

```
cd model
python3 chain_model.py                 # the genesis header's two roots from the genesis output
python3 make-chain-vectors.py          # writes ../vectors/chain-*.input and .expected
cd ../Source/rangeproof-core
cargo test --release                   # the Rust rules against the Python journals
```

Build the programs, the host tool and the verifier:

```
./build.sh                             # TOOLCHAIN=<name> ./build.sh for another RISC Zero toolchain
cat build/rangeproof_leaf.id build/rangeproof_join.id
```

Measure:

```
export RISC0_SERVER_PATH=/path/to/r0vm
./measure.sh                           # execute only: cycles, journals against the model, refusals
./measure.sh prove                     # also prove vectors/mainnet-48 on the GPU
PROVE="mainnet-8 mainnet-48" ./measure.sh prove
```

The whole small receipt, three leaves and two joins, then the standalone verifier:

```
./demo.sh                              # uses vectors/mainnet-48.vector, else the genesis pair
./demo.sh path/to/other.vector
```

Single steps with the host tool:

```
R=build/host/release/rprove
$R execute build/rangeproof_leaf.elf  <input> <expected journal>
$R prove   build/rangeproof_leaf.elf  <input> <expected journal> <new folder>
$R join    build/rangeproof_join.elf build/rangeproof_leaf.elf \
           <left journal> <left receipt> <right journal> <right receipt> <expected journal> <new folder>
$R verify  build/rangeproof_join.elf  <journal> <receipt>
```

Verify a receipt container, alone or against a header's three fields:

```
V=build/verify/release/grin-rangeproof-verify
$V demo/rangeproofs-demo.gsrpoint
$V demo/rangeproofs-demo.gsrpoint $(cat demo/header.txt)      # output_mmr_size output_root range_proof_root
```

That verifier has the join image of your own build pinned, so it accepts `demo/rangeproofs-demo.gsrpoint` only if
your build gives the image IDs in `measurements/`.

Real data from a node (the node is the one of the `wallet-base` branch, state `full` or `light`):

```
python3 model/extract-from-node.py <node>/chain_data 48 vectors/mainnet-48.vector    # 48 real pairs, each checked
(cd model && python3 pack.py ../vectors/mainnet-48.vector ../vectors/mainnet-48)      # input + journal for measure.sh
gszkr-node --dir <node folder> --no-anchor --dump-range-proofs rangeproofs.dump       # the whole walk, once synced
gszkr-node --dir <node folder> --no-anchor --dump-receipts <folder>                   # state "full": this dump and the
        # kernel dump (M5) at one header with an even number of kernels, the same endpoint for both receipts
python3 model/check-dump.py rangeproofs.dump 16     # its three roots against the header; 16 proofs by the model
```

A receipt from a dump, in steps that can be stopped and resumed (`model/run-receipt.py`): it proves every batch,
joins the receipts pairwise into one, and leaves a folder for each finished step; the same command line continues
after a stop.

```
export RISC0_SERVER_PATH=/path/to/r0vm-with-cuda
cd model
python3 run-receipt.py ../rangeproofs.dump ../build/run --batch 256 --plan-only      # how many batches and joins
python3 run-receipt.py ../rangeproofs.dump ../build/run --batch 8 --count 4          # a test: the first 4 batches of 8
python3 run-receipt.py ../rangeproofs.dump ../build/run --batch 256                  # everything (weeks on one card)
python3 run-receipt.py ../rangeproofs.dump ../build/run --batch 256 --first 300 --count 100   # one machine's share
cd ..
```

A point file for a node, from a receipt and the dump it was made from:

```
(cd model && python3 make-point.py ../demo/rangeproofs-demo.gsrpoint ../build/demo-*/plan/tree.dump ../demo/rangeproofs-demo.gsrpt)
$V demo/rangeproofs-demo.gsrpt $(cat demo/header.txt)
```

Cut single batches by hand:

```
(cd model && python3 plan-run.py ../rangeproofs.dump 1024 ../build/run)              # the plan: batches and joins
(cd model && python3 plan-run.py ../rangeproofs.dump 1024 ../build/run 0,172)        # write batch-0 and batch-172
$R execute build/rangeproof_leaf.elf build/run/batch-0.input build/run/batch-0.expected
```

## What is here

| Path | What |
|---|---|
| `model/rangeproof_model.py` | Grin's range proof verification in Python, with plain secp256k1 arithmetic |
| `model/chain_model.py` | the walk over the MMRs and the bitmap, in Python |
| `model/make-chain-vectors.py`, `plan-demo.py`, `plan-run.py`, `run-receipt.py`, `make-point.py`, `pack.py`, `extract-from-node.py`, `check-dump.py`, `make-generators.py` | inputs and expected journals, the demo plan, real pairs from a synced node, a node's dump against its header, the generator table |
| `vectors/` | `genesis` (the real Mainnet genesis output), 10 `chain-*` walks with journals, 12 `chain-*.bad` inputs that must be refused |
| `Source/rangeproof-core` | the same rules in Rust, no zkVM in it; `cargo test` compares it with the Python journals |
| `Source/guest` | `rangeproof_batch` (measuring: proofs only) and `rangeproof_leaf` (one batch of the walk) |
| `Source/join` | the recursive program `rangeproof_join`: joins two neighbouring stretches; a child is a leaf receipt or a join receipt |
| `Source/host` | `rprove`: pack, execute, prove, join, verify with a local `r0vm` |
| `Source/verify` | `grin-rangeproof-verify`: standalone verifier with the join image pinned; no Grin code |
| `build.sh`, `measure.sh`, `demo.sh` | build and measure |

Formats:

- a range proof is the 675 bytes of secp256k1-zkp's Bulletproof; a commitment is 33 bytes;
- an item of a batch is `0 | features u8 | commitment 33 | proof 675` (unspent output) or
  `1 | height u8 | hash in the output MMR 32 | hash in the range proof MMR 32` (2^height spent leaves);
- a state body is `leaves u64 | unspent u64 | output peaks | range proof peaks | bitmap chunks u64 | bitmap peaks |
  empty chunks pending u64 | current chunk 128`;
- input of the leaf: `length u32 | state body | item count u32 | items`;
- a committed state is `leaves u64 | output MMR root 32 | range proof MMR root 32 | bitmap root 32 | unspent u64 |
  hash of the state body 32` (144 bytes);
- journal of the leaf: `GRINRP1\0 | state before | state after`;
- journal of the join: `GRINRR1\0 | image ID of the join program | start state | end state`;
- receipt container: `GRINRC1\0 | join journal | receipt`;
- point file, what a node takes: `GRINRPT1 | container length u32 | container | body length u32 | state body |
  bitmap of unspent leaves`. The body gives the node the peaks of the output MMR at the end of the walk, to see
  that its own output MMR starts with the same leaves; the bitmap, which outputs had their range proof checked.
  Both are checked against the receipt's end state (`open_point`). For Mainnet the bitmap is about 1.2 MB.

The verifier accepts a receipt only if it starts at the empty state, so that it covers every leaf from the first.

## What is verified

- The Python model accepts the range proof of the Mainnet genesis output and 48 more real Mainnet range proofs
  taken from a synced node. It refuses the genesis proof with any one byte changed, and a set of 8 with
  one byte changed in one proof.
- The model reproduces `output_root` and `range_proof_root` of the Mainnet genesis header from the genesis output.
  This fixes both leaf hashes against real data.
- The model's incremental MMRs (with pruned subtrees) and its bitmap accumulator give the same roots as a plain
  leaf-by-leaf construction that follows Grin's `BitmapAccumulator::init` line by line, on seven trees.
- The Rust rules give the same journals as the Python model on all `chain-*` vectors and refuse all 12 negative
  inputs (`cd Source/rangeproof-core && cargo test --release`).
- **The whole walk agrees with the real chain.** A node synced to Mainnet height 4 142 393 (header version 5)
  wrote its dump: 353 349 unspent outputs with range proofs and 1 070 230 spent subtrees, 9 435 609 leaves. The
  model walked it and arrived at the header's `output_mmr_size` (18 871 202), `range_proof_root` and `output_root`,
  the last with the bitmap of unspent outputs in it. 16 range proofs spread over the dump pass the model.
- In the zkVM the leaf program commits the journals the Python model computed and stops on all 12 negative inputs.
  The join program commits the planned journals. Every receipt above was verified.

## What is not

- No receipt was made from the real dump. Seven of its batches ran in the zkVM (six of 1 024 outputs executed,
  one of 64 proved); the rest only the model walked. The demo receipt is over a made-up tree.
- Every unspent output of the dump has a range proof of 675 bytes (the node refuses to write another length).
- No extension of a receipt to a later header.
- `run-receipt.py` was run on the first four batches of 8 outputs of the real dump: stopped after two, continued
  to four, run again with nothing left to do; the joined receipt verifies. A whole run was not made.
- The node of the `wallet-base` branch reads a point file and acts on it (see its README), but its two checks
  against a receipt have run only in a test on the demo point, never on a real chain.
- Each measurement is one run on one machine.
