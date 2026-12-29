# GSZKR: ZK proofs of the Grin chain history

One file of about 250 KB shows that every Grin Mainnet header from genesis to a chosen block follows the rules, proof of work included. A wallet or a node checks it in about 20 ms instead of downloading 1.7 GB of headers. Two more proofs cover the kernels and the range proofs. The format of the header proof is proposed in [grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96).

[Русский](README.ru.md) · [Telegram](https://t.me/grinsightwallet) · [X](https://x.com/GrinSightWallet) · [Download Point Maker 0.4.9](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.9) · [Check a proof](#check-a-proof) · [What is not done](#what-is-not-done)

**Experimental.** There has been no full independent review of the proof programs. You need no wallet and no keys for anything here.

**Security: proofs of RISC Zero 3.1.0 can be forged.** The advisory [GHSA-2hwm-f3w3-mqh4](https://github.com/risc0/risc0/security/advisories/GHSA-2hwm-f3w3-mqh4) of 15 December 2026 covers every version before 3.2.0, and so Point Maker up to 0.4.9, the verifier in `M4-verifier` and the patched Grin node in this branch. `VALID` from them does not by itself prove the history. Do not take points from people you do not trust, and compare the endpoint with your own fully synced node. The [test station and node 0.5.0T](https://github.com/DanilaGrinRus/GSZKR/releases/tag/station-0.5.0T) use the fixed RISC Zero 3.2.0.

## What a proof says and what it does not

| Proof | What it shows |
|---|---|
| M3, headers | every header from genesis to the endpoint follows the header rules, proof of work included |
| M5 and M5.1, kernels | the signatures of all kernels up to the endpoint, their sum and their place in the chain |
| M6, range proofs | every unspent output of the endpoint has a valid range proof |

A proof cannot show that its chain is the one with the most work today. Compare the endpoint with several independent nodes, as the wallet and the node do.

## Test release: point station and measurements on RISC Zero 3.2.0

A program that extends the point once a day by itself and serves it to wallets. [Test release 0.5.0T for Linux](https://github.com/DanilaGrinRus/GSZKR/releases/tag/station-0.5.0T), together with a Grin node that starts from such a point. No outside review yet. [Point station](docs/STATION.md) · [Measurements by card](docs/MEASUREMENTS-3.2.0.md) · [Test point 4,169,700 with coin balance](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-4169700)

## Where it is used

- **[GrinSight](https://github.com/DanilaGrinRus/GrinSight)**, a Grin wallet. It ships with a proof and checks it offline. It contains the verifier only.
- **Grin node**, through the patches in [`integration/grin-node`](integration/grin-node/README.md). The node starts from the endpoint of a proof.

## Choose what you need

| I want to | Start here |
|---|---|
| Check a proof | [below](#check-a-proof) |
| Make points and share them | [Point Maker 0.4.9](point-maker-win/README.md), an application for Windows and Linux · [guide](point-maker-win/GUIDE-0.4.9.md#english) |
| Run a Grin node from a point | [`integration/grin-node`](integration/grin-node/README.md) · [Mainnet sync report](point-maker-win/PIBD-0.4.7.md) |
| Build the verifier into my program | [`M4-verifier`](M4-verifier/README.md) |
| Move a point to a newer height | [HOW-TO-EXTEND-A-POINT.md](HOW-TO-EXTEND-A-POINT.md) |
| Make a point from genesis | [HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md](HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md) |
| Rebuild the proof programs byte for byte | [`node-guests`](node-guests/README.md) |

## Check a proof

You need Linux x86-64 (WSL works) and Rust from `rustup`.

```sh
git clone https://github.com/DanilaGrinRus/GSZKR && cd GSZKR/M4-verifier/Source/chain/history-verify
cargo build --release
./target/release/grin-history-verify ../../../../M3-prover/demo/mainnet-extension/GrinSight-Mainnet-4134284.gspoint
```

`VALID` and exit code 0 mean that every check passed. Mind the security note at the top: a proof of RISC Zero 3.1.0 can be forged. The verifier uses no network and has no settings: the identifiers of the proof programs and the genesis block are compiled in.

To repeat the author's other checks:

```sh
cd M2-programs && ./reproduce.sh          # about 4 minutes; must print two MATCH lines
export RISC0_SERVER_PATH=$(which r0vm)    # r0vm 3.1.0
python3 tools/run-vectors.py build/host/release/extend build/batch.elf vectors   # ALL PASS
cd ../M3-prover && ./demo/run.sh          # checks that need no GPU
python3 from-scratch/selftest.py          # ALL PASS
```

## Folders

| Folder | What is in it |
|---|---|
| [`point-maker-win`](point-maker-win/README.md) | Point Maker for Windows and Linux: makes, checks, updates and shares points |
| [`node-guests`](node-guests/README.md) | sources of the proof programs in use since height 4,149,868, with their identifiers and a build script |
| [`M2-programs`](M2-programs/README.md) | the first two header programs, with test vectors for every era |
| [`M3-prover`](M3-prover/README.md) | the header prover: extending a point, cluster scripts, a demonstration |
| [`M4-verifier`](M4-verifier/README.md) | the standalone verifier: a library and a command |
| [`M5-kernel-proof`](M5-kernel-proof/README.md), [`M6-rangeproof-proof`](M6-rangeproof-proof/README.md) | the first small experiments with kernels and range proofs, and their verifiers |
| [`integration/grin-node`](integration/grin-node/README.md) | three patches for the Grin node, build and run scripts |
| [`generators`](generators/README.md) | all commands for the three proofs in order, a switch between provers |
| `RFC` | a copy of the text of grin-rfcs#96; the pull request has the current text |
| `point-maker` | the engine of Point Maker's manual modes |

[VARIANTS.md](VARIANTS.md) compares the three ways a node can use the proofs. The branch [`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base) holds an earlier joint build of a Grin node and wallet.

## What others have checked

[whiteblackman](https://github.com/DanilaGrinRus/GSZKR/issues/2) reviewed releases 0.4.5 to 0.4.8. For 0.4.6 they rebuilt all 13 programs byte for byte, matched all 14 identifiers and checked 5,100 further headers from three independent sources. The faults they reported are listed there together with the answers. Five more, found in 0.4.8, are in [issue #4](https://github.com/DanilaGrinRus/GSZKR/issues/4) and fixed in 0.4.9.

## What is not done

- There has been no full independent review of the program logic. The main place is the function `difficulty` in `history_batch.rs`.
- Nobody but the author has reported extending a point on their own hardware.
- There is no test vector at height 826,560 and there are no Testnet vectors.
- A run from genesis with the tools of `M3-prover/from-scratch` has not been done in full. The table at the end of the [guide](HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md) lists what was checked.
- `M3-prover/tools/extend.sh` has not been run on a GPU in its present form.
- There are no measurements on phones.
- Point Maker and the verifier in this branch have not been moved to RISC Zero 3.2.0 yet.

## Earlier versions

Every version is on the [releases page](https://github.com/DanilaGrinRus/GSZKR/releases). [CHANGELOG.md](CHANGELOG.md) lists the commits of each version. Guides and test logs of 0.4.2 to 0.4.8 are in [`point-maker-win/archive`](point-maker-win/archive/README.md).

## Licence

The code of this project is offered under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your choice. [NOTICE.md](NOTICE.md) lists the third-party code and its licences.
