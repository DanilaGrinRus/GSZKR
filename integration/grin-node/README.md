# Grin node: starting from a ZK history point

> **10 December 2026.** The node work goes on in the branch [`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base): one patch with what these three do, plus the state modes, the node's own anchor, a range proof receipt and a kernel receipt without a history point, and the wallet next to it. The historical measurements below predate the 0.4.7 capability fixes.

**After 0.4.8** ([issue #4](https://github.com/DanilaGrinRus/GSZKR/issues/4)). A point whose last block is dated more than 5 minutes ahead is refused. The first start writes `header/history_point.pending` before the database and removes it when the marker is on disk. If power fails in between, the node says so and asks for an empty data folder. Earlier builds could mistake such a database for a complete one. Variant 3 skips kernels only with the signed history `base.gsk51` (`--kernel-history`, `kernel_history`), because M5 alone also accepts kernels Grin refuses. Without the file it downloads them.

**Variant 3 after 0.4.8** ([issue #2](https://github.com/DanilaGrinRus/GSZKR/issues/2)). A node that started from a kernel receipt no longer falls back to `txhashset.zip`: it waits for PIBD peers and refuses to replace its state with the archive. Before, the next start counted the kernels below the receipt twice and chain validation failed. The node also drops the legacy PIBD_HIST flag and refuses to serve a state archive or segments. If an earlier build has already switched to the archive, start again from an empty database.

**0.4.7.** The node reads the header floor from the opened database, including on restart. With a nonzero floor it drops HEADER_HIST and BLOCK_HIST. Variant 3 also drops PIBD_HIST_1, TXHASHSET_HIST and BLOCK_HIST when it uses a seeded kernel MMR. A receipt alone does not imply missing data. Build each variant in its own Cargo target to avoid stale artifacts from other variants.

Three patches for the Grin node, to be applied in order. Each one is a
complete variant: stop after any of them and the node builds and works.

Base: `mimblewimble/grin`, branch `staging`, commit
`b8904f956b9f93711180f1a1ba10a3003382cb72` (version 5.5.2 in `Cargo.toml`).
Everything is behind the cargo feature `history-point`; a build without it is
the stock node.

| Variant | Patches | What the node skips | Status |
|---|---|---|---|
| 1. Headers | `0001` | downloading and checking headers from genesis | runs on Mainnet |
| 2. Headers + kernel receipt | `0001` `0002` | also re-checking the signatures of the kernels the receipt covers | Local start and reopen tested at 4,149,903 and 4,149,904 |
| 3. Final | `0001` `0002` `0003` | also skips covered kernel downloads for an even count and non-neutral sum | [Mainnet PIBD, live blocks and restart](../../point-maker-win/PIBD-0.4.7.md) from 4,149,903. Odd count tested locally. |
| 4. One file | `0001` `0004` | headers from `base.gszkr` | see [below](#variant-4-one-point-in-one-file-handed-to-wallets) |

## Variant 4: one point in one file, handed to wallets

Patches `0001` and `0004`. The node takes its headers from a balanced `base.gszkr` (program `2cc64eeb…`, RISC Zero 3.2.0) and can serve that file.

```
POINT=/kit/base.gszkr ./build-node.sh 4        # the point goes into the binary
./run-node.sh 4 --listen 127.0.0.1:3425        # or --point FILE when it is not built in
```

- The file is verified whenever serving starts, a built-in one too. Without a valid receipt the node does not start.
- `history_point_listen` is empty by default and nothing is served. The request and the answer are described at the top of `servers/src/grin/point_server.rs`. The point is not handed out while its block is off the node's best chain. At most 64 clients at a time, two from one IPv4 address or IPv6 /64, 12 files for a client at once and then 12 in an hour, 5 GB in a day for all together. When all places are taken, the connection that has been silent longest is closed. Five broken or silent connections mean ten minutes of pause.
- An archive node does not use a built-in point: it needs every block.
- The node skips no check of kernels, range proofs or the balance because of this point. It takes only the headers from the file; the rest is for the receiver.
- **A young point.** Peers offer the state of a block about two days back. That block has to be at least 1,440 blocks above the first header of the point: the age of a spent coinbase is checked against the header 1,440 blocks earlier. Until then the node follows headers, serves the point and logs how many blocks are left. Variants 1–3 stop syncing with an error when that block is below the point, and do not check the 1,440 blocks.
- **The mistake of the first version.** On 29 December 2026 a node started from the point 4,167,751, loaded and verified the whole state in 29 minutes, and then stopped at block 4,168,088: it had no header to check the age of a spent coinbase and refused the next block. The rule above fixes this. It has a test; a live run to the tip is still to come. For the point 4,169,700 the state can be loaded from block 4,174,560 on, about 1 January 2027.
- Points made with RISC Zero 3.1.0 are not accepted by this build. This now also holds for variants 1–3.

**Self-audit of 29 December 2026.** Our own review, not an outside one, found and fixed twelve mistakes in this patch. The ones that matter to users:

- A wallet that only looked whether there is a new point was counted as a broken transfer. It could be blocked, and the traffic of a day was enough for about 60 wallets. The description now goes out first and the file about a second later: a client who wants the file keeps the connection open. The station had the same mistake.
- Headers were asked for in segments that start below the point. Nobody could verify them, and honest peers were blocked for it.
- grin-wallet could not scan from an early height or check a payment proof with such a node. The API now answers with the first header held for everything below it. Not tried with a real wallet yet.
- Variant 4 refuses the older two-file point `base.gsz`: it has no lower limit for the work, so a private chain could pass.
- An archive node refuses to start from a point, a missing point file no longer stops a node that has started before, and a busy port only switches the serving off.

A point proves that its chain follows the rules, not that it is the main chain. Take it from a source you trust or compare its height and hash with a block explorer. A node started from a point on a fork does not find its way back; it warns about that.

Checked on 29 December 2026 with the real point 4,169,700 ([release](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-4169700)): the node started at that block, served the point 0.2 s later and followed Mainnet headers to the tip with 24 MB of memory. A program built from the code of the GrinSight wallet took the point over the internet and accepted it. Attacks in a closed network, up to 1,500 addresses at once: 12 of 12 wallets still got the point. A stand-in receipt was refused. **Not checked:** the blocks after the state up to the tip, a Windows build.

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
* For headers alone use the example in M3-prover/demo. For variants 2 and 3 provide **base.gsz and base.gskpoint** together from the same 0.4.6 or 0.4.7 data/node folder. Start with a separate, empty database. The M3-prover/demo point is at a different height.

## Build and run with the scripts

Linux:

```
./build-node.sh 1        # or 2, 3
./run-node.sh 1          # Mainnet, the point from this repository
./run-node.sh 3 --point /kit/data/node/base.gsz --kernel-point /kit/data/node/base.gskpoint --kernel-history /kit/data/node/base.gsk51
```

Windows (PowerShell):

```
.\build-node.ps1 -Variant 1
.\run-node.ps1 -Variant 1
.\run-node.ps1 -Variant 3 -Point C:\kit\data\node\base.gsz -KernelPoint C:\kit\data\node\base.gskpoint -KernelHistory C:\kit\data\node\base.gsk51
```

The build goes to `~/gszkr-node` (`%USERPROFILE%\gszkr-node`): the Grin
sources at the base commit, one source tree per variant, a separate Cargo target per variant,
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
history_point = "/kit/data/node/base.gsz"
# variants 2 and 3:
kernel_point = "/kit/data/node/base.gskpoint"
# variant 3 only:
kernel_history = "/kit/data/node/base.gsk51"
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

### 0.4.7 regression checks

A fresh Cargo resolution selected RISC Zero 4.2.0 circuits and rejected valid history. Patch 0001 pins keccak, recursion and rv32im to 4.1.0 for the history-point feature. Patch 0002 selects one of two compiled M5 IDs. Failed verification never retries under the other ID. The peaks, kernel count and header root must match. Variant 3 uses the actual kernel seed state, including on restart.

With an odd kernel count, the last peak needs its actual kernel data. Variant 3 logs the fallback before writing a seed marker and uses the variant 2 download path with the verified receipt. Invalid receipts still fail. Use the 4,149,903 (even) and 4,149,904 (odd) pairs from the evidence archive to exercise both paths. The count refers to kernels, regardless of block height.

Set GRIN_HISTORY_POINT and GRIN_MATCHING_KERNEL_POINT to a matching pair and GRIN_KERNEL_HISTORY to the matching .gsk51 and GRIN_KERNEL_POINT to M5-kernel-proof/demo/kernels-demo-49.gskpoint for the mismatch case. Run these commands in the prepared Grin tree. Variant 1 uses the header file only. These tests cover local initialization and restart. See the separate Mainnet PIBD run below.

~~~sh
cargo test -p grin_servers --lib --features history-point history_point_capabilities
cargo test -p grin_chain --test history_point --features history-point -- --test-threads=1
~~~

### Checking the seeded kernel sum

The M5 journal stores the sum of excess public keys in compressed SEC1 form. Grin uses a different encoding for Pedersen commitments. A direct copy of the 33 bytes produced `InvalidCommit` on a real pair. Variant 3 parses the public key and converts the same curve point with Grin's `Commitment::from_pubkey`. The seed on disk stays in M5 format. A neutral sum, like an odd count, selects the normal kernel download path. Malformed persisted keys fail to open. Neither the reward, offset nor balance rules change.

Run `cargo test -p grin_chain --lib --features history-point kernel_excess_encoding` to exercise both parity bits and cases where SEC1 and commitment sign bits differ. A real Mainnet balance replay is described in the [PIBD report](../../point-maker-win/PIBD-0.4.7.md).

## What a node started from a point does not have

* headers below the first context header of the point (about 60 below the
  endpoint): it cannot serve them to peers or answer API calls about them;
* variant 3 with a seeded kernel MMR lacks kernels below the endpoint.

Details and the list of touched code paths: `doc/history_point.md` inside the
patched tree.
