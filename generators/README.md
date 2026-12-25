# Generators: making the points

One place for the three programs that make the files ("points") a node of the
[`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base) branch starts from.

| Receipt | What it stands for | Tools | State |
|---|---|---|---|
| headers | every header from genesis: proof of work, difficulty, links ([grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96)) | `M2-programs`, `M3-prover` | a Mainnet receipt exists (height 4 134 220); extending it was done once |
| kernels | every kernel from the first: signature, MMR, sum of excesses | `M5-kernel-proof` | experimental; [Point Maker](../point-maker-win/README.md) makes Mainnet receipts |
| range proofs | every unspent output's range proof, and the output and range proof MMRs | `M6-rangeproof-proof` | experimental; [Point Maker](../point-maker-win/README.md) makes Mainnet receipts |

This folder adds what was missing to use them together: one build script, a switch between provers
(NVIDIA, processor, an experiment for AMD), a short test, the pinned programs, and this page with every
command in order. The tools themselves and their descriptions stay in their folders.

**Linux x86-64 only** (the RISC Zero prover does not run on Windows): on Windows use WSL 2, and
`.\in-wsl.ps1 generators/test.sh` from the root of the package runs a script inside it.

## Which prover

| Your machine | What to use | State |
|---|---|---|
| NVIDIA RTX 40xx, L4 | `cuda` (built for `sm_89`; in the release archive) | tested on an RTX 4070, see below |
| NVIDIA RTX 50xx | `cuda`, built by you: `generators/setup.sh cuda sm_120` | the first header receipt was made on such cards with the author's build; this script was not run for them |
| no video card | `cpu` (in the release archive) | works; about 20 times slower than an RTX 4070 (one kernel: 54.6 s against 2.5 s, 16 cores) |
| AMD Radeon | **try ZLUDA**, see [below](#amd-radeon-try-zluda) | not tested by us |

RISC Zero has GPU provers for NVIDIA (CUDA) and for Apple (Metal) only. There is no prover for AMD cards.

## Start

**From the release archive** (everything built): take `GSZKR-generators-<version>-linux-x64.tar.gz` from the
[releases](https://github.com/DanilaGrinRus/GSZKR/releases), unpack it and

```sh
cd GSZKR-generators-<version>
source generators/use.sh          # NVIDIA if a card answers, else the processor; or: use.sh cuda | cpu
generators/test.sh                # one kernel proved and checked: seconds on a card, a minute on a processor
generators/test.sh all            # also one range proof and four early headers: two minutes on an RTX 4070
```

Needed on the machine: `python3`; for NVIDIA, the driver (the archive brings no NVIDIA files; `r0vm` asks
only for the driver's `libcuda.so.1`). The binaries were built on Debian 13 (glibc 2.41); on an older
system build from the sources.

**From the sources** (a clone of this repository):

```sh
generators/setup.sh cpu           # or: cuda          (RTX 40xx, L4)
                                  #     cuda sm_120   (RTX 50xx)
source generators/use.sh
generators/test.sh                # one kernel proved and checked: seconds on a card, a minute on a processor
generators/test.sh all            # also one range proof and four early headers
```

`setup.sh` needs `rustup`, `python3`, a C compiler, `protoc` and network access. It runs
`M2-programs/reproduce.sh` (the RISC Zero guest compiler; the two header programs, compared with the pinned
image IDs), builds `r0vm` 3.1.0, the header bundle, the host tools and the three standalone verifiers, and
puts the pinned programs in place.

`use.sh` sets two variables for the shell: `RISC0_SERVER_PATH` (the `r0vm` every tool calls) and `BUNDLE`
(the folder the header tools take). Source it in every new shell.

## The programs are pinned

A receipt is accepted only if it was made by the program whose image ID is built into the verifier.

| Program | Image ID | Where it comes from |
|---|---|---|
| headers, leaf `history_batch` | `0cd51b0b…03755639` | rebuilt by `M2-programs/reproduce.sh`, byte for byte |
| headers, join `history_join` | `8a6b7979…7c277cf7` | the same |
| kernels, leaf `kernel_batch` | `242753f4…6e0e5828` | `generators/programs/kernel_batch.elf` |
| kernels, join `kernel_join` | `79a088de…b8ebedf9` | `generators/programs/kernel_join.elf` |
| range proofs, leaf `rangeproof_leaf` | `9aec8d32…c5016249` | `generators/programs/rangeproof_leaf.elf` |
| range proofs, join `rangeproof_join` | `03e1cdb5…3459697a` | `generators/programs/rangeproof_join.elf` |

The header programs are reproducible. The kernel and range proof programs are not yet: their build has no path remapping, and two builds
of the kernel programs on the author's machine have already given different image IDs.
So for these two receipts use the files of `generators/programs` (`setup.sh` and the archive do), not your
own build: a receipt from another build is a valid proof of the same rules, but the verifiers here and the
node would not take it. The sources are `M5-kernel-proof/Source` and `M6-rangeproof-proof/Source`; both
receipts are experimental and their programs may still change, with new IDs.

## 1. The header receipt

Extending the existing Mainnet point to a newer height (the usual job; about 1.5 s a header on an RTX 4070):

```sh
source generators/use.sh
mkdir -p points && cp M3-prover/demo/GrinSight-Mainnet-4134220.gsz points/GrinSight-Mainnet-4134220.gspoint
POINTS=points bash M3-prover/tools/extend.sh +64          # a trial: 64 headers
POINTS=points bash M3-prover/tools/extend.sh 4150000      # up to a height: the tip minus 5 100 blocks
M4-verifier/build/release/grin-history-verify points/GrinSight-Mainnet-4150000.gspoint
```

It downloads the headers from ordinary Grin nodes, proves in batches of 1 024, joins each to the receipt
and writes a new point every 2 048 headers; the same command continues after a stop. The verifier must
print `VALID point (receipt + context)`; compare its `header_hash` with a block explorer. Everything else,
including how the point goes into a wallet: [`HOW-TO-EXTEND-A-POINT.md`](../HOW-TO-EXTEND-A-POINT.md).

A receipt from genesis (a cluster job: the first one took 27 hours on 20 RTX 5090 and 10 L4):
[`HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md`](../HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md). Its step 2 is done by
`setup.sh` (the bundle is `generators/build/bundle-cuda`).

## 2. The dumps for the other two receipts

Both are made from a file a node writes. The node is the one of the `wallet-base` branch, synced in state
`full`:

```sh
gszkr-node --dir <node folder> --no-anchor --dump-receipts dumps
python3 M5-kernel-proof/model/check-dump.py dumps/kernels.dump 8            # the kernel MMR against the header
python3 M6-rangeproof-proof/model/check-dump.py dumps/rangeproofs.dump 16   # three roots against the header
```

`--dump-receipts` writes `kernels.dump` and `rangeproofs.dump` at one header with an even number of kernels,
so both receipts end at the same block. On Mainnet in December 2026 they are 739 MB and 322 MB.

## 3. The kernel receipt

```sh
source generators/use.sh
cd M5-kernel-proof/model
python3 run-receipt.py <dumps>/kernels.dump <run folder> --plan-only              # how many batches and joins
python3 run-receipt.py <dumps>/kernels.dump <run folder> --batch 8 --count 4      # a trial: 32 kernels
python3 run-receipt.py <dumps>/kernels.dump <run folder>                          # everything
../build/verify/release/grin-kernel-verify <run folder>/kernels.gskpoint
```

Every finished step leaves a folder in the run folder, and the same command line continues after a stop.
The result of a whole run is `kernels.gskpoint`.

## 4. The range proof receipt

```sh
source generators/use.sh
cd M6-rangeproof-proof/model
python3 run-receipt.py <dumps>/rangeproofs.dump <run folder> --batch 256 --plan-only
python3 run-receipt.py <dumps>/rangeproofs.dump <run folder> --batch 8 --count 4      # a trial
python3 run-receipt.py <dumps>/rangeproofs.dump <run folder> --batch 256              # everything
python3 make-point.py <run folder>/rangeproofs.gsrpoint <dumps>/rangeproofs.dump <run folder>/rangeproofs.gsrpt
```

`rangeproofs.gsrpt` is the point file a node takes: the receipt, the state it ends at and the bitmap of the
unspent outputs. `M6-rangeproof-proof/build/verify/release/grin-rangeproof-verify <file> <output_mmr_size>
<output_root> <range_proof_root>` checks it against a header's three fields.

## 5. Several machines

`run-receipt.py` of both receipts takes `--first A --count C`: the batches A … A+C-1.

1. Copy the package and the dump to every machine. Print the plan once (`--plan-only`) to see the number of
   batches, and give every machine its own range of batches, with the same `--batch`.
2. On every machine: `python3 run-receipt.py <dump> <run folder> --batch N --first A --count C`.
   It proves its leaves and joins what it can inside its range.
3. Collect the `leaf-*` folders of all machines in one run folder on one machine and run the command there
   without `--first` and `--count`: finished leaves are not proved again, only the joins remain.

For kernels the state at the start of a batch depends on every kernel before it: the first run on a machine
computes it on the processor (about a quarter of an hour for all of Mainnet) and keeps it in the run folder.
Machines of different card generations need their own `r0vm` (`setup.sh cuda sm_89` and `sm_120`); the
receipts they make are joined like any others.

For the header receipt from genesis the queue over SSH workers is `M3-prover/cluster/run-hf1-queue.py`
(the from-scratch guide, steps 5 to 7).

## 6. Into the node

The points are built into the programs of `wallet-base` at build time: copy them to its `points/` folder as
`history.gsz`, `kernels.gskpoint` and `rangeproofs.gsrpt` and build again (its README, "Receipts").

## 7. Checking a point before it is published

A point goes into a wallet release and is used for about a year. Before it is published or built in,
whoever made it runs the same three checks (grin-rfcs#96 §6.4):

```sh
generators/check-point.sh <point.gspoint>
```

1. the standalone verifier accepts it, receipt and context;
2. at least 3 Mainnet peers follow a chain that contains its endpoint E: asked for the headers after E,
   they return headers that link to it;
3. E is at least 5 100 blocks below the tip of those peers.

It prints `PASS` and the SHA-256 of the file. Publish the point with its SHA-256, height and header hash,
and this log. A wallet should repeat check 2 on its own peers (in `wallet-base` this is still an example
patch). The SHA-256 names the file only: two provers of
the same height may produce different bytes, so a point is named by its endpoint.

What it does not catch: an error in the program itself, which a point made by that program carries with
it. That needs review and the test vectors.

Checks 2 and 3 took one minute for the point 4 134 220 (3 of the first 6 peers answered). `NEED`, `DEPTH`
and `TRIES` change their parameters; peer addresses given after the file are tried first.

## How long (one RTX 4070, measured on small runs and multiplied)

| Work | Size on Mainnet, December 2026 | Per unit | Whole |
|---|---|---|---|
| extending the header receipt | 1 440 headers a day | 1.5 s a header | 36 min for a day of blocks |
| kernels | 6.48 million | 1.7 to 1.9 s a kernel | about 130 days |
| range proofs | 353 349 unspent outputs, 9.4 million leaves of the MMR | 3.9 s a segment, 2.5 million cycles a proof | about 41 days |
| a join of two receipts | — | 2.4 s | — |

These are estimates from runs of 32 to 1 024 items, not measurements of a whole run. The kernel and range
proof receipts are cluster jobs.

Run with this package (10 December 2026): `setup.sh cpu` from a clean clone, 6 minutes, both header programs
`MATCH`; the 49-kernel example of `M5-kernel-proof` made again on the RTX 4070 with the pinned programs and
accepted by the standalone verifier; and `test.sh`:

| `generators/test.sh all` | RTX 4070 | processor, 16 cores |
|---|---|---|
| one kernel (1 segment) | 2.7 s | 54.6 s |
| one range proof alone (17 segments) | 70.9 s | stopped after 30 minutes |
| four early headers (5 segments) | 33.6 s | not run |

One range proof alone costs 16.7 million cycles; in batches of 1 024 the cost is 2.5 million each, which is
what the table above counts.

## AMD Radeon: try ZLUDA

There is no RISC Zero prover for AMD cards. If you have a Radeon and no NVIDIA card, the thing to try is
[ZLUDA](https://github.com/vosen/ZLUDA): a layer that runs unmodified CUDA programs on AMD cards. We have no
AMD card and **have not tested this**; ZLUDA is developed for other programs, and the prover may start,
may stop at a function ZLUDA lacks, or may be slow.

```sh
# 1. install AMD's driver and ZLUDA as ZLUDA's own instructions say (native Linux, not WSL)
# 2. put ZLUDA's libraries in front of the system's for this shell and take the NVIDIA build of r0vm:
source generators/use.sh zluda <folder with ZLUDA's libcuda.so>
# 3. the short test; it either makes a proof or shows where it stopped
generators/test.sh
```

`use.sh zluda` only puts that folder first in `LD_LIBRARY_PATH`; if ZLUDA's instructions for your version
name another way to start a program, use theirs with `RISC0_SERVER_PATH` set as above.

A wrong prover cannot make a false point: every receipt is checked by the same verifiers, whatever made it.
The risk is lost time only. If the test passes on your card, tell us the model, the ZLUDA version and the
times it prints (`generators/test.sh all`): that is all it takes to turn this section into a tested one.

## What is here

| File | What |
|---|---|
| `setup.sh` | builds everything from the sources: `cpu`, `cuda`, `cuda sm_120` |
| `use.sh` | chooses the prover for the shell: `cuda`, `cpu`, `zluda <folder>` |
| `test.sh` | one kernel proved; with `all`, also one range proof and four headers; with times |
| `programs/` | the pinned programs of the kernel and range proof receipts, their image IDs, SHA-256 |
| `place-programs.sh` | checks them and puts them where the tools look |
| `check-point.sh`, `check-point-peers.py` | the three checks of a point before it is published |
| `make-package.sh` | assembles the release archive |
| `build/` | results (not in the repository): `cpu/bin/r0vm`, `bundle-cpu`, `bundle-cuda`, test folders |

## What is not done

- No Mainnet receipt for kernels or range proofs: the tools were run on the first batches of real dumps and
  on generated data. A whole run is a cluster job and has not been started.
- `setup.sh cuda` (building `r0vm` with CUDA through `M3-prover/from-scratch/cuda/build-r0vm.sh`) was not
  run in this form; the NVIDIA `r0vm` of the archive is the author's build for `sm_89`, the one all the
  measurements here were made with.
- The archive was assembled from the tree the tests ran in; it was not unpacked and tried on another machine.
- Nothing was run on an RTX 50xx with this package, and nothing on AMD.
- Sharing one receipt between machines was not tried with more than one machine.
- No independent review.
