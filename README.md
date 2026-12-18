# GSZKR — ZK proof of the Grin header history

## Point Maker 0.4.8 · pruned PMMR boundaries

[Release 0.4.8](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.8) · [Windows x64 ZIP](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-Windows-x64.zip) · [Linux x64 tar.gz](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-SHA256SUMS.txt)

When a Grin peer prunes a spent subtree across an older M6 checkpoint, a GSZKR producer can supply the missing hashes. The receiving client must verify them against authenticated PIBD data. Keep the node directory, including `changes.bin` and `changes.sha256`. Existing 0.4.6 and 0.4.7 sets remain compatible.

[Guide](point-maker-win/GUIDE-0.4.8.md#english) · [GSZKR v2](point-maker-win/NODE-INPUTS-0.4.8.md#optional-pmmr-boundary-request-in-048) · [Test log in Russian](point-maker-win/TEST-0.4.8-RU.md) · [Test data](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-evidence.zip)

## Point Maker 0.4.7 · Mainnet PIBD and peer discovery

[Release 0.4.7](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.7) · [Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-SHA256SUMS.txt)

Keep your 0.4.6 proof sets and changes.bin files. No migration is needed. The checkpoint script now uses the same verifier for both steps, streaming stops cleanly at the tip, and Internet discovery checks up to four peers concurrently with two entries per public IPv4 /24.

The optional Grin integration completed a Mainnet PIBD sync from the proofs at 4,149,903, accepted new blocks and reopened the database without the point settings. The test used variant 3 on Linux and verified range proofs directly in Grin.

[Guide](point-maker-win/GUIDE-0.4.7.md#english) · [Test log (Russian)](point-maker-win/TEST-0.4.7-RU.md) · [Mainnet PIBD report](point-maker-win/PIBD-0.4.7.md) · [Protocol](point-maker-win/NODE-INPUTS-0.4.7.md)

## Point Maker 0.4.6 · Proof verification and peer selection

[Release 0.4.6](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.6) · [Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-SHA256SUMS.txt)

**Upgrading from 0.4.5?** Extract the full kit into a new folder on each computer. Use the migrated base included in the kit. Regenerate any extensions above 4,149,868 from that base.

The node now requires migrated header and kernel history proofs from Mainnet height 4,149,868. The kit contains the migrated base, both public legacy inputs and the sources for all pinned programs. [Rebuild the pinned guests](node-guests/README.md).

Click **Update and share** on two computers. LAN discovery works by default. Internet mode asks before announcing a public endpoint on Mainline DHT. Inbound TCP 19451 is required for public serving. **Get from peer** verifies all four files and saves them separately. The optional sign-in checkbox opens the visible node window. It is disabled by default.

[Guide](point-maker-win/GUIDE-0.4.6.md#english) · [Tests](point-maker-win/TEST-0.4.6-RU.md) · [Protocol](point-maker-win/NODE-INPUTS-0.4.6.md)

## Point Maker 0.4.4 · Incremental M6

[Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-Linux-x64.tar.gz) · [Source](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-source.zip) · [Proofs and logs](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-evidence.zip) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-SHA256SUMS.txt)

On an RTX 4070 one daily update is projected to take **2 h 37 min to 3 h 28 min**, about **11–15% of the day** including network time. A full daily update has yet to be timed. [Estimates and comparison with 0.4.3](point-maker-win/ESTIMATES-0.4.4.md#english)

Click **Update and share** and give recipients your address. The default is LAN. There is no autostart or automatic address announcement.

Experimental build. Verify old bitmap removals and the appended suffix in a recursive receipt. GSZKR v2 serves the updated set. GrinSight v1 continues to receive the last compatible set. [Guide](point-maker-win/GUIDE-0.4.4.md#english) · [Tests](point-maker-win/TEST-0.4.4-RU.md) · [Proof format](point-maker-win/transition/README.md)

## Point Maker 0.4.3 · Mainnet proof node

[Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-Linux-x64.tar.gz) · [Source](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-source.zip) · [Proofs and logs](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-evidence.zip) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-SHA256SUMS.txt) · [Timing estimates](point-maker-win/ESTIMATES-0.4.3.md)

Click **Update and share** to serve verified points and update them from Grin peers. The node builds M3, M5, M5.1 and M6. GSZKR v1 serves M3, M5 and M6 by explicit address. A GSZKR 0.4.3 client can also request M5.1. A spend can require extensive M6 recomputation. [Guide](point-maker-win/GUIDE-0.4.3.md#english) · [Test log](point-maker-win/TEST-0.4.3-RU.md) · [Build](point-maker-win/README.md)

## Point Maker 0.4.2 · Grin Mainnet

[Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.2/GSZKR-Point-Maker-0.4.2-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.2/GSZKR-Point-Maker-0.4.2-Linux-x64.tar.gz) · [Guide](point-maker-win/GUIDE-0.4.2.md) · [Test log (RU)](point-maker-win/TEST-0.4.2-RU.md) · [Test points and logs](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.2/GSZKR-Point-Maker-0.4.2-evidence.zip) · [Checksums](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.2/GSZKR-Point-Maker-0.4.2-SHA256SUMS.txt) · [Build instructions](point-maker-win/README.md)

Extract the complete [package](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.2) and run **GSZKR-Point-Maker**. Choose **1 + 2 → Verify** to check the bundled header and kernel pair offline at height **62**. For a live test choose **+1**, enable the next-header check and click **Create both points**. The node should start at **63** with zero peers and accept header **64**.

Click **Height** to enter a target. The suggested height is 5,100 blocks below the peer-reported tip. Header and kernel points stay in two files. See **VERIFY.html** in the package for independent checks. This is an unsigned test build. No wallet or keys are required.

Programs, prover and standalone verifier for the proof specified in [grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96): one receipt of about 250 KB shows that every Grin Mainnet header from genesis to an endpoint passes the header rules, proof of work included. A wallet checks it in about 20 ms and does not download 1.7 GB of headers.

State of 10 December 2026. Russian version of this file: `README.ru.md`.

| Folder | What it is | State |
|---|---|---|
| `M2-programs` | The two RISC Zero programs that check headers: the leaf `history_batch` and the recursive `history_join` (its image `8a6b7979…` is pinned in the wallet). A reproduction script and test vectors | The images reproduce byte for byte. 17 windows over all eras and 23 negative tests pass |
| `M3-prover` | The prover: planning the extension of a point, cluster scripts, a demonstration | The Mainnet receipt was extended from 4 134 220 to 4 134 284 in 98 s on an RTX 4070. A third-party repeat has not been done yet |
| `M4-verifier` | The standalone verifier (crate and CLI) with the code needed to build it | 8 tests on the real point pass; it accepts the new point 4 134 284 |
| `RFC` | The text of the RFC (grin-rfcs #96) as of the day the package was assembled | a copy; the PR is the current text |
| `M5-kernel-proof` | Experiment: a second receipt, for kernels (signatures and the sum of excesses) | A 49-kernel example with measurements; a node's dump of all 6 479 170 Mainnet kernels agrees with its header, the first 32 of them proved (original experiment, see 0.4.3 above for Mainnet) |
| `M6-rangeproof-proof` | Experiment: a third receipt, for range proofs (every unspent output of a header has a valid one) | A demo receipt on 48 real range proofs; a node's dump of the Mainnet state agrees with its header, 7 real batches measured (original experiment, see 0.4.3 above for Mainnet) |
| `integration/grin-node` | Three patches for the Grin node (`staging`), build and run scripts for Linux and Windows: the first form of the node work | Variant 1 runs on Mainnet; variants 2 and 3 build and have tests. Continued in the branch `wallet-base` (below) |

The three variants side by side, with requirements, scripts and measurements: `VARIANTS.md`.

## The generators in one place: `generators/`

[`generators/`](generators/README.md) has every command for making the three receipts in order, one build
script, a switch between provers (NVIDIA, processor; for AMD Radeon an untested suggestion to try ZLUDA), a
short test and the pinned programs of the kernel and range proof receipts. An archive with everything built
for Linux x86-64 is in the [releases](https://github.com/DanilaGrinRus/GSZKR/releases).

## The node and the wallet: branch `wallet-base`

The branch [`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base) is a build of the Grin node and wallet made to take these receipts: the original `grin-wallet` (`staging`, unchanged), the original node (`staging`) with one patch, and the new code between them. The node starts from the ZK history point, downloads the state in one of four modes, keeps its own anchor, and reads a kernel receipt and a range proof receipt when the build has them; today the build has the header receipt only. There is a Windows build in the [releases](https://github.com/DanilaGrinRus/GSZKR/releases). What is original and what is changed, the settings and what was tested are in that branch's `README.md` and `TESTED.md`.

## Guides

| Document | What it covers |
|---|---|
| `HOW-TO-EXTEND-A-POINT.md` (`КАК-ПРОДЛИТЬ-ТОЧКУ.md`) | moving an existing point to a newer height on one card and building it into the wallet |
| `HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md` (`КАК-СОЗДАТЬ-ТОЧКУ-С-НУЛЯ.md`) | the full run from genesis: headers from your own node or from the network, jobs, a GPU cluster, packing the point |

## How to check it yourself

You need Linux x86-64 (WSL is fine), `rustup`, `curl`, `python3`.

```sh
cd M2-programs && ./reproduce.sh          # ~4 minutes; must print two MATCH lines
export RISC0_SERVER_PATH=$(which r0vm)    # r0vm 3.1.0
python3 tools/run-vectors.py build/host/release/extend build/batch.elf vectors   # ALL PASS
cd ../M3-prover && ./demo/run.sh          # checks that need no GPU
python3 from-scratch/selftest.py          # the from-scratch tools; ALL PASS
cd ../M4-verifier/Source/chain/history-verify && cargo test --release
./target/release/grin-history-verify ../../../../M3-prover/demo/mainnet-extension/GrinSight-Mainnet-4134284.gspoint
```

## What is not done

- There has been no independent review of the program logic. The main place is the function `difficulty` in `history_batch.rs`.
- Nobody but the author has done an extension on their own hardware (the acceptance condition of M3).
- There is no test vector at height 826 560 and no testnet vectors.
- `M3-prover/tools/extend-mainnet.sh` is tied to the author's stand and is kept as the record of the measurement. Its replacement `tools/extend.sh` does not depend on the stand but has not been run on a GPU in the new form.
- A run from genesis with the tools of `M3-prover/from-scratch` has not been done in full. Checked on the first 4 096 headers: getting the headers, cutting the jobs, packing the point. Not checked: reading a real node database, downloading the whole history from the network, building `r0vm` and the bundle. See the table at the end of `HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md`.
- The wallet does not yet check the PoW of the context headers (`M4-verifier` does); the task for it was given separately.
- There are no measurements on phones.

## Licence and third-party code

The code written for this project is offered under MIT or Apache-2.0, at your choice (`LICENSE-MIT`, `LICENSE-APACHE`). Third-party code included so that everything builds in place is listed in `NOTICE.md` with its own licences: copies of Grin (`M4-verifier/Source/vendor/grin`, parts under `M2-programs/Source/vendor` and `era_pow_upstream`) are Apache-2.0.

`M4-verifier/Source/chain/headers` is the header-rules crate of the GrinSight wallet, copied here so that the verifier builds without the wallet.
