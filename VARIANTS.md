# Three variants: what is generated, what the node does with it

> **10 December 2026.** The node work goes on in the branch [`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base): one patch with what these three do, plus the state modes, the node's own anchor, a range proof receipt and a kernel receipt without a history point, and the wallet next to it. The three patches here stay as they were measured.

State of 9 December 2026. Russian version: `ВАРИАНТЫ.md`.

Each variant is a pair: a **generator** that makes a file with a proof, and a
**node patch** that uses the file. Variant 1 works on Mainnet today. Variants 2
and 3 are working code with small local measurements; a kernel receipt for the
whole Mainnet history has not been made (it is a GPU cluster job), so their
node side has not been run on the network.

| | 1. Headers | 2. Headers + kernel receipt | 3. Final |
|---|---|---|---|
| What is proven | every header from genesis passes the header rules, proof of work included | also: every kernel up to the endpoint has a valid signature, and what their excesses sum to | the same two receipts as in 2 |
| Generator | `M2-programs` + `M3-prover` | the same + `M5-kernel-proof` | the same as 2; the kernel receipt has to end at an even number of kernels |
| File the node takes | history point, about 250 KB | history point + kernel point, about 224 KB more | the same as 2 |
| Node patches | `0001` | `0001` `0002` | `0001` `0002` `0003` |
| What the node skips | 1.7 GB of headers and their checking | also re-checking the signatures of the 6.4 million old kernels | also downloading those kernels, about 0.7 GB |
| What the node still downloads and checks itself | the whole state: outputs, range proofs, kernels; every block after the PIBD archive header | the same; kernel signatures only after the endpoint | outputs and range proofs; kernels after the endpoint only |
| State | runs on Mainnet | builds; refusal path tested | builds; mechanism tested |

Range proofs are not covered by any receipt in any variant.

## Requirements

| For | You need |
|---|---|
| Building and running a node (Linux) | git, Rust (`rustup`), a C compiler, clang, cmake, pkg-config; on Debian/Ubuntu the packages printed by `build-node.sh`. About 6 GB of disk for the build, plus the chain data (about 5 GB when fully synced) |
| Building and running a node (Windows) | Git, Rust with the MSVC toolchain, LLVM, Visual Studio Build Tools with C++; `build-node.ps1` prints the `winget` lines |
| Checking a point (no GPU) | Linux x86-64 or WSL 2, `rustup`, `python3` |
| Making or extending a point | the same plus an NVIDIA card with 12 GB, the CUDA toolkit, and `r0vm` 3.1.0 built with CUDA (`M3-prover/from-scratch/cuda`). The provers run on Linux only: on Windows use WSL 2 |
| Network | the node scripts fetch the Grin sources from GitHub and crates from crates.io; a running node needs the usual Grin p2p port |

## Scripts

Linux (and WSL):

```sh
# node, variant N = 1, 2 or 3
integration/grin-node/build-node.sh N
integration/grin-node/run-node.sh N                     # Mainnet, with the point from this repository
integration/grin-node/run-node.sh N --kernel-point kernels.gskpoint

# generator, headers: move the point to a newer height on one card
BUNDLE=<bundle> POINTS=<folder> M3-prover/tools/extend.sh +64
# generator, headers from genesis: see HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md

# generator, kernels: build the two programs, then the 49-kernel example
M5-kernel-proof/build.sh
RISC0_SERVER_PATH=<r0vm with CUDA> M5-kernel-proof/demo.sh
```

Windows (PowerShell):

```powershell
# node, built natively
.\integration\grin-node\build-node.ps1 -Variant 1
.\integration\grin-node\run-node.ps1 -Variant 1

# generators run inside WSL 2
.\in-wsl.ps1 M5-kernel-proof/build.sh
.\in-wsl.ps1 M5-kernel-proof/demo.sh
```

If PowerShell refuses to run scripts:
`powershell -ExecutionPolicy Bypass -File .\integration\grin-node\build-node.ps1 -Variant 1`

`run-node` keeps its data in its own folder, separate from a Grin node you may
already run, but it uses the standard ports: stop the other node first.

## Measurements

One PC, 16 cores, RTX 4070 12 GB. Small local runs, not benchmarks.

| What | Result |
|---|---|
| Header point: extension 4 134 220 → 4 134 284 | 98 s |
| Header point: verification on a CPU | about 20 ms |
| Kernel program: 48 kernels | 83 s (1.73 s per kernel), about 380 000 cycles per kernel |
| Kernel program: 1 024 kernels | 1 785 s |
| Join of two kernel receipts | 2.4 s |
| Kernel point: size, CPU verification | 224 093 bytes, 12 to 23 ms |
| Node, variant 1: from start to a header chain at the point | under a second |
| Node, variant 1: from start to the beginning of the state download | 7 s in one run; 2 min 24 s in another, where the peer did not answer the new parallel header sync |

Estimate, not a measurement: a kernel receipt for all of Mainnet is about
2.5 × 10^12 cycles, roughly twice the header proof.

Details: `integration/grin-node/README.md`, `M5-kernel-proof/README.md`,
`M3-prover/README.md`.
