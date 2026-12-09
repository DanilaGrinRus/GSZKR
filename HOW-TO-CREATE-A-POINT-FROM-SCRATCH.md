# How to create a point from scratch (from genesis)

The full path from nothing to a point file that the verifier and a wallet accept. Everything needed is in this package or is downloaded from public sources; nothing from the author's machine is required. Paths below are relative to the root of the package.

If you already have a point and need a newer one, see `HOW-TO-EXTEND-A-POINT.md`: that takes minutes on one card.

**State on 9 December 2026.** Steps 1, 1b, 2 and 4 are checked by the test `M3-prover/from-scratch/selftest.py` on the first 4 096 Mainnet headers: the jobs come out byte for byte the same as in the original run. Nobody has done a full run by this document on other hardware yet. What exactly has not been checked is listed at the end.

## When a point from scratch is needed

- the header verification program was changed (a different image ID): old receipts do not work with a new program;
- you want to reproduce the existing point independently and trust nobody;
- the existing receipt is lost or in doubt.

## What you get

A file `GrinSight-Mainnet-<height>.gspoint` (a wallet builds in the same file with the extension `.gsz`):

```
GRINPT1\0 | length (4 bytes) | container | context
container = GRINGP1\0 | journal (264 bytes) | receipt (about 224 KB)
context   = GRINCTX1 | MMR peaks | the 62 headers before the endpoint
```

The size does not depend on the height: the point at 4 134 220 is 250 318 bytes.

## What it costs

Numbers of the original run (4–5 December 2026, endpoint 4 134 220):

| Part | Headers | Jobs of 1 024 | Hardware | Amount |
|---|---|---|---|---|
| Before the first hard fork | 1 – 262 079 | 256 | 10 Nvidia L4 | 232.5 L4-hours; quote $93–111 for a 30–36 h window |
| After it | 262 080 – 4 134 220 | 3 782 | 20 RTX 5090 | 27 h; quote $268.10 with disks |

These are rental quotes of that day, not the final charge. Early jobs (mostly Cuckaroo29) cost about 1.2 billion cycles per 1 024 headers, current ones (Cuckatoo32) about 0.25 billion. On a single RTX 4070 the whole history would take about two months of continuous work, by estimate.

## What you need

**A coordinator machine:** Linux x86-64 (WSL is fine), glibc 2.39+, `rustup`, `python3` 3.12+, `curl`, OpenSSH. Disk: about 2 GB for the headers file and about 2.5 GB for the jobs; more for the node database if you take the headers from a node.

**Downloaded:**

| What | Where from | Who downloads it |
|---|---|---|
| RISC Zero guest compiler `r0.1.97.0` and the Cargo dependencies | RISC Zero on GitHub, crates.io | `M2-programs/reproduce.sh`, with a SHA-256 check |
| CUDA 12.9.1 (compiler and runtime) and the sources of `r0vm` 3.1.0 | NVIDIA's manifest, crates.io | `M3-prover/from-scratch/cuda/build-r0vm.sh`, with SHA-256 checks |
| Mainnet headers from 1 to the endpoint | your own Grin node or ordinary nodes of the network | step 1 or 1b |

You also need `protoc` 3.21+ and `libclang` (distribution packages) and an NVIDIA driver on the machines with cards.

**GPUs:** your own or rented, reachable over SSH. Any provider.

## The steps

Commands are run from `M3-prover/from-scratch` unless said otherwise.

### 0. Check the tools

```sh
python3 selftest.py        # must end with the line ALL PASS
```

This needs no GPU, no network and no node.

### 1. Build the programs and compare the images

```sh
cd ../../M2-programs && ./reproduce.sh
```

It must print two `MATCH` lines:

```
history_batch  0cd51b0b486a33b4cb633b157b92838f1bfa2bb0f3a33d6efb1bea4503755639
history_join   8a6b7979c2d26e891a41c7fed254e5785f6421e21c406496266e7b4e7c277cf7
```

With a different ID do not go on: no wallet with the pinned image would accept such a point. If the program was changed on purpose, see step 9.

### 2. Build `r0vm` with CUDA and the bundle for the cards

```sh
CUDA_ARCH=sm_89 cuda/build-r0vm.sh                 # RTX 40xx and L4; for RTX 50xx use CUDA_ARCH=sm_120
./3-make-bundle.sh cuda/build/cuda/tools/bin/r0vm bundle
```

`r0vm` is built for one generation of cards: a build for the 4070 and the L4 does not run on a 5090. If your cards are of different generations, make a bundle for each and keep them in separate worker lists. `3-make-bundle.sh` packs both programs again, compares the IDs with the pinned ones and puts into `bundle/` everything a machine with a card needs: `extend`, `r0vm`, `batch.elf`, `join.elf`, `join.id`, `SHA256SUMS.txt`.

### 3. Choose the endpoint and get the headers

**The height E:** the current tip minus **5 100 blocks**. The point has to be older than the state archive and the coinbase maturity window, and the margin protects against a reorganisation.

**The hash of header E:** take it from a block explorer and compare it with nodes of two different operators. The proof checks the work and all the rules, but which chain is proven is decided by this hash. This is the one check nobody does for you.

The headers come one of two ways. Both give the same file.

**Way A, from your own node.** Sync a Grin node past E and stop it.

```sh
python3 1-headers-from-node.py <the node's data folder or its data.mdb> <E> <hash of E> headers.bin
```

The script reads the database file page by page (LMDB itself is not needed), takes only records whose key equals the hash of the header, walks back from the named hash to genesis and writes the headers in order.

**Way B, without a node of your own.**

```sh
python3 1b-headers-from-peers.py <E> <hash of E> headers.bin
```

It downloads about 1.7 GB from ordinary nodes with the same message nodes use to sync. An interrupted run continues with the same command. At the end the hash of header E must equal the one you named, otherwise the file is not accepted.

Either way every header is linked to the previous one and extends the header MMR; the chain starts at the genesis built into the program.

### 4. Cut the jobs

```sh
python3 2-prepare-batches.py headers.bin jobs
```

This gives `jobs/bNNNN.input` and `jobs/bNNNN.expected` for every job, `jobs/manifest.json` for the queue and `jobs/context.bin` for step 8. The journals are computed by a Python model (`tools/make-vectors.py`), independently of the programs. The prover refuses a receipt whose journal differs, so an error in the model cannot produce a wrong proof; it can only stop the run.

Compare the last lines of the output, the endpoint hash and the total work, with a block explorer.

### 5. Rehearsal without renting

```sh
python3 ../cluster/run-hf1-queue.py plan --manifest jobs/manifest.json --bundle bundle --state state
bundle/extend batch bundle/batch.elf jobs/b0000.input jobs/b0000.expected      # execution without proving
```

The second command needs `RISC0_SERVER_PATH=bundle/r0vm` and executes the first job on the CPU: the program's journal must equal the computed one. Repeat it for a job from the middle and for the last one. What does not match here will not match on the cluster either, only there it costs money.

### 6. Leaves

**On one machine with a card** (no SSH):

```sh
python3 ../cluster/run-hf1-queue.py prove --manifest jobs/manifest.json --bundle bundle --state state --gpu 0
```

**On rented machines:** copy `workers.example.json` to `workers.json`, enter your slots (for a machine with several cards: the same address with different GPU indices), compare the servers' SSH keys with the rental data.

```sh
# one job on one card: measure time and memory before switching the others on
python3 ../cluster/run-hf1-queue.py prove --manifest jobs/manifest.json --bundle bundle --state state --workers workers.json --worker gpu-01 --job b0000

# all the rest
python3 ../cluster/run-hf1-queue.py prove --manifest jobs/manifest.json --bundle bundle --state state --workers workers.json
```

- After an interruption run the same command with the same `state`: finished receipts are checked again, only the missing ones are computed.
- A job gets 9 000 seconds and two attempts by default (`--timeout`, `--attempts`).
- Only receipts accepted by the check on the coordinator go to `state/leaves/`; bad ones go to `state/rejected/`.
- Keep a copy of `state` outside the rented machines.
- The queue does not switch machines off: stop the rental yourself.

### 7. Joins and acceptance

```sh
python3 ../cluster/run-hf1-queue.py join   --manifest jobs/manifest.json --bundle bundle --state state --gpu 0
python3 ../cluster/run-hf1-queue.py verify --manifest jobs/manifest.json --bundle bundle --state state
bundle/extend verify-history bundle/join.elf state/final.expected state/final.receipt <E>
```

Neighbouring ranges are joined in pairs by the one recursive image until a single receipt is left. One card is enough for the joins. The last two commands run on a CPU and must exit with code 0.

The check that must refuse: the same `verify-history` with the height `E+1` must answer `wrong final height`.

Record the SHA-256 and the size of `state/final.receipt`, the duration, the number of retries and the actual charge.

### 8. Pack and verify the point

```sh
python3 4-pack-point.py state/final.expected state/final.receipt jobs/context.bin points
cd ../../M4-verifier/Source/chain/history-verify && cargo build --release
./target/release/grin-history-verify ../../../../M3-prover/from-scratch/points/GrinSight-Mainnet-<E>.gspoint
```

`4-pack-point.py` compares the context with the journal before writing. The standalone verifier must print `VALID point (receipt + context)`, the height E, `image_id 8a6b7979…` and `header_hash`. Compare `header_hash` with the hash of step 3.

### 9. Build it into the wallet

As in `HOW-TO-EXTEND-A-POINT.md`, steps 4 and 5. If the program was changed and the image ID is new, also:

- pin the new ID in the wallet's `gpu-point/src/receipt.rs` and in `M4-verifier`;
- update `M2-programs/expected/IMAGES.txt` and the IDs in the RFC;
- remember that wallets with the old image will not accept the new point, and new ones will not accept the old point.

## What this path does not check

- That the headers come from the main chain with the most work. That is the hash of step 3, by hand.
- The rule "a header is not from the future": it is about the moment a node received the header and is not part of the proof (RFC §7).
- The logic of the programs themselves. There has been no independent review; the main place is the function `difficulty` in `history_batch.rs`.

## What has not been checked in the tools themselves

| What | State |
|---|---|
| Steps 1, 1b, 2, 4 on the first 4 096 headers | checked, `selftest.py` |
| Step 1 on a real node database | **not checked.** The page parsing is taken from the script of the original run, which read one archive of 28 November 2026; it has not been run on the database of an ordinary fresh node. If the script finds no headers, use way B |
| Step 1b on the whole history | **not checked.** The same code downloads headers for extensions (thousands of them); 4 million from genesis have not been downloaded |
| `cuda/build-r0vm.sh` | reworked from the author's script (the tie to WSL removed, a choice of card generation added); not run in this form |
| `3-make-bundle.sh` | not run: it needs a built `r0vm` |
| The queue `run-hf1-queue.py` with one manifest for the whole history | the original run went in two parts; `plan` passes on one manifest, a full run was not done this way |

If you find a disagreement, trust the checks and not the document: every job is compared with an independently computed journal, and the result is checked by `verify-history` and by the standalone verifier.
