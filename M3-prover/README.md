# M3 — prover

Tools that produce and extend the ZK history proof of the Grin header chain ([grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96)), using the programs of `../M2-programs`.

## Status

| Item | State |
|---|---|
| Receipts from the original prover verify against the rebuilt program | yes (heights 32 and 40) |
| Planning an extension of an existing point | yes, `tools/extend-point.py` |
| Extending the Mainnet receipt | **done once**, by the author on an RTX 4070: 4 134 220 → 4 134 284 in 98 s. The new point is accepted by the standalone verifier of `../M4-verifier` |
| Extension by a third party on their own hardware | not done yet. This is the acceptance test of M3 |
| Cluster scripts (`cluster/`) | as used for the first Mainnet receipt; not rerun for this package |
| A run from genesis without the author's stand (`from-scratch/`) | tools written and checked on the first 4 096 Mainnet headers (`from-scratch/selftest.py`); a full run has not been done with them |

## Commands

The prover is the binary `extend` driving `r0vm` 3.1.0. Its source is in `../M2-programs/Source/header-proof-bench/host`, and `../M2-programs/reproduce.sh` builds it to `../M2-programs/build/host/release/extend`.

| Command | What it does |
|---|---|
| `extend batch <batch.elf> <input> <expected journal> [out dir]` | run the leaf program; with an output directory, prove it |
| `extend history-join <join.elf> <batch.elf> <left journal> <left receipt> <right journal> <right receipt> <expected journal> <out dir>` | join two neighbouring receipts |
| `extend verify-history <join.elf> <journal> <receipt> <height>` | verify a receipt from genesis to a height |

**Extending an existing point:**

```sh
python3 tools/extend-point.py <point file> <new headers> <out dir> [headers per leaf]
BUNDLE=<dir with extend, batch.elf, join.elf> bash <out dir>/plan.sh     # on the GPU machine
```

`extend-point.py` reads a point file (receipt plus context, as wallets ship it) and the headers after its endpoint. It writes the input and expected journal of every leaf, the journal after every join, the context of the new endpoint, and `plan.sh` with the prover commands in order. Every journal is computed in Python, independently of the programs. The prover refuses a receipt whose journal differs, so an error in that model cannot produce a wrong proof; it can only make the run fail.

`./demo/run.sh` shows the parts that need no GPU (output of the last run in `demo/expected-output.log`; run `../M2-programs/reproduce.sh` first):

1. receipts made by the original prover for heights 32 and 40 verify against the rebuilt `history_join`;
2. an extension of the point at height 40 by headers 41 – 48 is planned, and each leaf input executes with the planned journal;
3. the context of the Mainnet point at height 4 134 220 reproduces its endpoint in the Python model.

**Cluster run.** `cluster/` holds the scripts used for the first Mainnet receipt, as they were: a queue of leaf jobs over SSH workers (`run-hf1-queue.py`), input preparation, and the run book (`HF1-START.ru.md`, in Russian). They were not rerun for this package.

**Measured extension** (8 Dec 2026, RTX 4070 12 GB, `tools/extend-mainnet.sh`, log in `demo/mainnet-extension/log.txt`):

| Step | Time |
|---|---|
| Leaf: 64 headers after 4 134 220 (22 segments, 23 M cycles) | 94.8 s |
| Join with the existing Mainnet receipt | 2.5 s |
| New receipt | 223 754 bytes, same size as before |

That is about 1.5 s per current header on this card, so six months of headers (about 262 000) would take roughly 110 hours on one RTX 4070. This is an extrapolation from one 64-header run.

**Hardware.** The first receipt took 27 hours on 20 RTX 5090 and 10 Nvidia L4. With segments of 2²⁰ cycles the prover needs about 10 GB of RAM per process on CPU. A leaf of 1 024 early headers (mostly Cuckaroo29) is about 1.2 billion cycles; a leaf of 1 024 current headers (Cuckatoo32) is about 0.25 billion.

## Layout

```
tools/extend.sh              extend the newest point in a folder on the local GPU
tools/extend-point.py        plan an extension of a point
tools/fetch-after-point.py   download the headers after a point from Grin peers
tools/peer.py                a minimal client of the Grin peer protocol (handshake, headers)
tools/latest-point.py        pick the newest point in a folder
tools/extend-mainnet.sh      the script of the measured Mainnet extension (expects the author's GPU stand)
from-scratch/                a run from genesis: headers, jobs, bundle, CUDA r0vm, packing, self-test
demo/                        checks that need no GPU; demo/mainnet-extension is the measured run
cluster/                     the queue (run-hf1-queue.py) and the scripts and run book of the original cluster run
```

`tools/extend-mainnet.sh` relies on the author's stand (its CUDA `r0vm` and bundle) and is included as the record of the measured run. `tools/extend.sh` does the same work without the stand: it takes the bundle made by `from-scratch/3-make-bundle.sh` and downloads headers with `tools/peer.py`. It has not been run on a GPU in this form yet.

The guides are in the root of the package: `HOW-TO-EXTEND-A-POINT.md` and `HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md`. In `cluster/`, only `run-hf1-queue.py` and `test-hf1-queue.py` are used by those guides; `prepare-hf1.py`, `prepare-history-continuation.py`, `assemble-hf1-kit.py`, `build-hf1-prover.sh` and the `check-*.sh` scripts refer to files of the author's stand and are kept as the record of the original run.
