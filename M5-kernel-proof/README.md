# M5 (experiment) — a second receipt, for kernels

> This folder documents the original small experiment. For Mainnet points and the newer pinned images see [Point Maker 0.4.8](../point-maker-win/README.md) and [`node-guests`](../node-guests/README.md).

**Status at the time of this experiment: a working small example with measurements. Not part of the funded milestones and not reviewed. This example covers 49 kernels.**

The header proof (M2–M4) shows that the header chain is valid. It says nothing about the coins. A node that
fast-syncs also checks the signature of every kernel since genesis and that the sum of all kernel excesses matches
the unspent outputs: no coins out of thin air. Today that takes all 6.4 million kernels, about 0.7 GB.

The idea here is a **second, independent receipt**, so the header program and its pinned image stay as they are:

- a kernel program checks every kernel in the order of the kernel MMR: the signature is valid, the kernel is
  appended to the MMR, its excess is added to a running sum;
- its journal commits, for a position in the kernel MMR: `number of kernels | MMR root | sum of excesses | hash of the peaks`;
- the header of the endpoint names `kernel_root` and `kernel_mmr_size`, and that header is covered by the header
  receipt. A wallet compares the two, takes the sum from the kernel receipt, and checks it against the unspent
  outputs it has downloaded anyway. Kernels after the endpoint it fetches and checks itself.

Range proofs are not covered here: they are the subject of a third receipt, `../M6-rangeproof-proof`.

## Results (9 Dec 2026, RTX 4070 12 GB, r0vm 3.1.0, segments of 2^20 cycles)

| Run | Kernels | Cycles per kernel | Segments | Time | Receipt |
|---|---|---|---|---|---|
| leaf, Mainnet genesis kernel | 1 | 424 056 | 1 | 2.5 s | 223 662 B |
| leaf, `mixed` | 48 | 382 044 | 19 | 83.2 s (1.73 s per kernel) | 223 662 B |
| leaf, `bench-1024` | 1 024 | 380 413 | 396 | 1 785 s (1.74 s per kernel) | 223 662 B |
| join of two receipts | — | 20 882 cycles in all | 1 | 2.4 s | 223 726 B |
| verification on a CPU | — | — | — | 12 to 23 ms | — |

The whole example (`demo.sh`): three leaves (the genesis kernel, then 24 + 24 generated ones), two joins, the second
with a join receipt as its left child. The result is one receipt for 49 kernels from the empty state, in a kernel
point file of 224 093 bytes (`demo/kernels-demo-49.gskpoint`). The standalone verifier accepts it and refuses the
same file with one byte changed in the receipt, in the peaks or in the image ID. Logs are in `measurements/`.

Image IDs of the pinned programs (`../generators/programs`, `measurements/*.id`): leaf `242753f4…6e0e5828`, join
`79a088de…b8ebedf9`. The measurements of 9 December were made with an earlier build of the same sources (leaf
`dd55f8b2…`, join `26577492…`, the IDs in their logs); the build is not reproducible yet, so the programs were
fixed as files on 10 December, the verifier was pinned to them and the 49-kernel example was made again with them
(`measurements/demo.log`).

**Read across to the real chain (an estimate, not a measurement).** Mainnet had 6 449 995 kernels at height
4 115 520. At 380 000 cycles each that is about 2.5 × 10^12 cycles: about 130 days on one RTX 4070, so a cluster
job. One kernel costs about as much as 1.5 current headers (a header is about 244 000 cycles).

## What is here

| Path | What |
|---|---|
| `model/kernel_model.py` | the rules in Python, with plain secp256k1 arithmetic |
| `model/make-vectors.py`, `split.py`, `plan-demo.py` | inputs and expected journals, including negative cases, splits and the demo plan |
| `model/check-dump.py`, `run-receipt.py` | a node's kernel dump against its header; a receipt from a dump, in steps that can be resumed |
| `vectors/` | `genesis` (the real Mainnet genesis kernel), `mixed` (48 kernels of all four kinds), `bench-1024`, 11 inputs that must be refused |
| `Source/kernel-core` | the same rules in Rust, no zkVM in it; `cargo test` compares it with the Python journals |
| `Source/guest` | the leaf program `kernel_batch`: reads an input, calls `kernel-core`, commits the journal |
| `Source/join` | the recursive program `kernel_join`: joins two neighbouring ranges; a child is a leaf receipt or a join receipt |
| `Source/host` | `kprove`: pack, execute, prove, join, verify with a local `r0vm` |
| `Source/verify` | `grin-kernel-verify`: standalone verifier of a kernel receipt, with the join image pinned; no Grin code |
| `build.sh`, `measure.sh`, `measure-join.sh`, `demo.sh` | build and measure |
| `demo/`, `measurements/` | the 49-kernel point file and the logs of the runs above |

Formats:

- input of the leaf: `count u16 | kernels so far u64 | peaks u8 | peaks | sum 33 bytes | count × kernel`;
- a kernel is the 114 bytes Grin hashes: `features u8 | fee u64 | lock u64 | excess 33 | signature 64`;
- a state is `kernels u64 | MMR root 32 | sum of excesses 33 | hash of the peaks 32` (105 bytes);
- journal of the leaf: `GRINK01\0 | state before | state after`;
- journal of the join: `GRINKR1\0 | image ID of the join program | start state | end state`;
- receipt container: `GRINKP1\0 | join journal | receipt`;
- kernel point file: `GRINKPT1 | length u32 | container | peaks u8 | peaks`.

The verifier accepts a receipt only if it starts at the empty state, so that it covers every kernel from the first.

## What is verified

- The Python model reproduces `kernel_root` of the Mainnet genesis header from the genesis kernel and accepts its
  signature. This fixes the leaf hash, the message, the byte order of the signature and the reading of a commitment
  as a key against real data.
- The Rust rules give the same journals as the Python model on all vectors and refuse all 11 negative inputs
  (`cd Source/kernel-core && cargo test --release`).
- In the zkVM the leaf program commits the journals the Python model computed, on all three vectors, and stops on
  all 11 negative inputs. The join program commits the planned journals. Every receipt above was verified.

- **Real kernels from a node.** A node of the `wallet-base` branch, synced to Mainnet height 4 142 541, wrote all
  6 479 170 kernels (739 MB). The model builds the kernel MMR over them and arrives at the header's
  `kernel_mmr_size` and `kernel_root`; 8 signatures spread over the dump pass the model. The first four batches of
  8 kernels were proved and joined by `model/run-receipt.py` (stopped after two, continued): 385 000 to 396 000
  cycles and 1.7 to 1.9 s a kernel, the same as the generated ones; the joined receipt verifies.

## What is not

- The vectors and the demo use one real kernel, the genesis one; the others are generated here and signed with
  throwaway keys. From a real node's dump only the first 32 kernels were proved (see below).
- No receipt for the real kernel history. That is a cluster job (see the estimate).
- No independent review. The signature rule follows `secp256k1_aggsig_verify_single` of secp256k1-zkp as
  `TxKernel::verify` calls it; a reviewer should compare `Source/kernel-core/src/lib.rs` with it.
- The image IDs are not reproducible builds yet: unlike `M2-programs`, there is no path remapping here.
- Nothing has been done to lower the cycle count. A known place: three field square roots per kernel (reading the
  excess as a point, and two "is this y a square" tests). The host can supply the roots as hints, and the program
  then checks each with one multiplication.

## A receipt from a node's kernels

The node is the one of the `wallet-base` branch, in state `full`:

```
gszkr-node --dir <node folder> --no-anchor --dump-kernels kernels.dump       # all kernels at the head, once synced
gszkr-node --dir <node folder> --no-anchor --dump-receipts <folder>          # kernels.dump and rangeproofs.dump at
        # one header with an even number of kernels: the same endpoint for this receipt and the range proof one (M6)
python3 model/check-dump.py kernels.dump 8        # its MMR root against the header; 8 signatures by the model
```

A node can start its kernel MMR from a receipt only at an even number of kernels, which is why `--dump-receipts`
waits for such a block.

The receipt, in steps that can be stopped and resumed (`model/run-receipt.py`): it proves every batch, joins the
receipts pairwise into one, and leaves a folder for each finished step; the same command line continues after a
stop. At the end of a whole run it writes the kernel point file `kernels.gskpoint`.

```
export RISC0_SERVER_PATH=/path/to/r0vm-with-cuda
cd model
python3 run-receipt.py ../kernels.dump ../build/run --plan-only                  # how many batches and joins
python3 run-receipt.py ../kernels.dump ../build/run --batch 8 --count 4          # a test: the first 4 batches of 8
python3 run-receipt.py ../kernels.dump ../build/run                              # everything (months on one card)
python3 run-receipt.py ../kernels.dump ../build/run --first 3000 --count 500     # one machine's share
```

The state at the start of a batch depends on every kernel before it; the first run that needs it computes it on
the CPU and keeps it in `build/run/plan/`.

## Measure

```sh
(cd ../M2-programs && ./reproduce.sh)                 # once: installs the guest compiler
./build.sh
../generators/place-programs.sh                       # back to the pinned programs, see below
export RISC0_SERVER_PATH=<r0vm 3.1.0>
./measure.sh                                          # cycles per kernel, on the CPU
RISC0_SERVER_PATH=<r0vm built with CUDA> ./measure.sh prove     # seconds per kernel on the GPU
RISC0_SERVER_PATH=<r0vm built with CUDA> ./demo.sh              # the 49-kernel receipt, about 2 minutes on the GPU
```

`build.sh` uses the RISC Zero toolchain `grin-history-197` that `M2-programs/reproduce.sh` installs; another
installed RISC Zero toolchain can be named with `TOOLCHAIN=...`.

`build.sh` compiles the two programs again, and the build is not reproducible yet: your `kernel_batch.elf` and
`kernel_join.elf` can have other image IDs than the pinned ones. A receipt made with them is a valid proof, but
`grin-kernel-verify` and the node, which pin the join image of `../generators/programs`, refuse it, and so does
the last step of `demo.sh`. `../generators/place-programs.sh` puts the pinned programs back into `build/`.
`../generators/setup.sh` does all of this without compiling the programs at all.
