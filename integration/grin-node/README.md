# Grin node: starting from a ZK history point

> **10 December 2026.** The node work goes on in the branch [`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base): one patch with what these three do, plus the state modes, the node's own anchor, a range proof receipt and a kernel receipt without a history point, and the wallet next to it. The three patches here stay as they were measured.

Three patches for the Grin node, to be applied in order. Each one is a
complete variant: stop after any of them and the node builds and works.

Base: `mimblewimble/grin`, branch `staging`, commit
`b8904f956b9f93711180f1a1ba10a3003382cb72` (version 5.5.2 in `Cargo.toml`).
Everything is behind the cargo feature `history-point`; a build without it is
the stock node.

| Variant | Patches | What the node skips | Status |
|---|---|---|---|
| 1. Headers | `0001` | downloading and checking headers from genesis | runs on Mainnet |
| 2. Headers + kernel receipt | `0001` `0002` | also re-checking the signatures of the kernels the receipt covers | builds, tested on the refusal path only |
| 3. Final | `0001` `0002` `0003` | also downloading those kernels at all | builds, mechanism tested, never run on the network |

## What you need

* Linux: git, Rust (`rustup`), a C compiler, clang, cmake, pkg-config.
  Debian/Ubuntu: `sudo apt install build-essential cmake git clang llvm
  pkg-config libssl-dev libncurses5-dev libncursesw5-dev zlib1g-dev`.
* Windows: Git, Rust with the MSVC toolchain, LLVM, Visual Studio Build Tools
  with "Desktop development with C++". `build-node.ps1` prints the `winget`
  lines for whatever is missing.
* The whole repository on disk, not this folder alone: the node is built with
  the two verifiers from `M4-verifier` and `M5-kernel-proof`.
* About 6 GB of disk for the build and about 5 GB for a fully synced chain.
* Network access to GitHub and crates.io for the build.
* A history point file. The Mainnet one is in `M3-prover/demo`. For the kernel
  features of variants 2 and 3 also a kernel point for the endpoint of that
  history point; none exists for Mainnet yet.

## Build and run with the scripts

Linux:

```
./build-node.sh 1        # or 2, 3
./run-node.sh 1          # Mainnet, the point from this repository
./run-node.sh 3 --kernel-point /path/to/kernels.gskpoint
```

Windows (PowerShell):

```
.\build-node.ps1 -Variant 1
.\run-node.ps1 -Variant 1
.\run-node.ps1 -Variant 3 -KernelPoint C:\path\kernels.gskpoint
```

The build goes to `~/gszkr-node` (`%USERPROFILE%\gszkr-node`): the Grin
sources at the base commit, one source tree per variant, one shared `target`,
the binaries in `bin`. `run-node` keeps the chain data in
`data-variant-<N>` there, writes the point into `grin-server.toml` and starts
the node with a plain log. It uses the standard Grin ports, so stop any other
Grin node on the machine first. Ctrl+C stops it; the same command continues.

The Linux scripts were run on Ubuntu under WSL 2. The Windows scripts follow
them step for step; a native Windows build has not been run by the author.

## Build by hand

```
git clone https://github.com/mimblewimble/grin && cd grin
git checkout b8904f956b9f93711180f1a1ba10a3003382cb72
git submodule update --init --recursive
git apply 0001-history-point-headers.patch
git apply 0002-history-point-kernel-receipt.patch        # variants 2 and 3
git apply 0003-history-point-skip-proven-kernels.patch   # variant 3
cargo build --release --features history-point
```

As written, the patches take the verifiers (`grin-history-verify`,
`grin-kernel-verify`) from `https://github.com/DanilaGrinRus/GSZKR` through
cargo; the scripts point them at this copy of the repository instead.

## Configure by hand

In `grin-server.toml`, section `[server]`:

```toml
history_point = "/path/to/GrinSight-Mainnet-4134220.gsz"
# variants 2 and 3:
kernel_point = "/path/to/kernels.gskpoint"
# variant 3 only:
skip_proven_kernels = true
```

A point is used only by a node that has no headers yet. A point or a receipt
that does not verify stops the node; there is no silent fallback.

## What was measured

All of it locally, on one PC (16 cores, RTX 4070), 9 December 2026. These are
small sanity runs, not benchmarks.

Variant 1, live on Mainnet with the point at height 4 134 220 (250 318 bytes):

* the node verified the point and had a header chain at 4 134 220 in under a
  second after start;
* run A: headers reached the tip and PIBD started 7 seconds after start;
  1.7 GB of state was on disk when the run was stopped at 15 minutes. This
  run logged an error every 10 seconds from the PIBD progress report, which
  looked for a header below the point; fixed in the patch as published;
* run B: the new parallel header sync of `staging` (PIHD) got no answer from
  its single eligible peer for two minutes, the node fell back to the old
  header sync by itself, and PIBD started 2 min 24 s after start. No errors in
  the log in 6 minutes;
* neither run was left to finish the state download and the final validation.

Variant 2: the demo kernel receipt in this repository (49 kernels, not the
Mainnet history) verifies and is then refused, as it must be, because it is not
about the endpoint of the history point. A receipt for the whole Mainnet kernel
history has not been made, so the accepting path has not been run. Proving cost
measured for the kernel program: about 380 000 cycles per kernel, 1.73 s per
kernel on the GPU above (see `M5-kernel-proof`).

Variant 3: a test starts a kernel MMR from peaks, checks its root, restarts and
finds it again. Nothing more: there is no full receipt to run it with.

## What a node started from a point does not have

* headers below the first context header of the point (about 60 below the
  endpoint): it cannot serve them to peers or answer API calls about them;
* variant 3: the kernels below the endpoint.

Details and the list of touched code paths: `doc/history_point.md` inside the
patched tree.
