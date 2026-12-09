# GSZKR — ZK proof of the Grin header history

Programs, prover and standalone verifier for the proof specified in [grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96): one receipt of about 250 KB shows that every Grin Mainnet header from genesis to an endpoint passes the header rules, proof of work included. A wallet checks it in about 20 ms and does not download 1.7 GB of headers.

State of 9 December 2026. Russian version of this file: `README.ru.md`.

| Folder | What it is | State |
|---|---|---|
| `M2-programs` | The two RISC Zero programs that check headers: the leaf `history_batch` and the recursive `history_join` (its image `8a6b7979…` is pinned in the wallet). A reproduction script and test vectors | The images reproduce byte for byte. 17 windows over all eras and 23 negative tests pass |
| `M3-prover` | The prover: planning the extension of a point, cluster scripts, a demonstration | The Mainnet receipt was extended from 4 134 220 to 4 134 284 in 98 s on an RTX 4070. A third-party repeat has not been done yet |
| `M4-verifier` | The standalone verifier (crate and CLI) with the code needed to build it | 8 tests on the real point pass; it accepts the new point 4 134 284 |
| `RFC` | The text of the RFC (grin-rfcs #96) as of the day the package was assembled | a copy; the PR is the current text |
| `M5-kernel-proof` | Experiment: a second receipt, for kernels (signatures and the sum of excesses) | A 49-kernel example with measurements; no receipt for the real chain |
| `M6-rangeproof-proof` | Experiment: a third receipt, for range proofs (every unspent output of a header has a valid one) | An example on 48 real range proofs with measurements; no receipt for the real chain |
| `integration/grin-node` | Three patches for the Grin node (`staging`), build and run scripts for Linux and Windows | Variant 1 runs on Mainnet; variants 2 and 3 build and have tests |

The three variants side by side, with requirements, scripts and measurements: `VARIANTS.md`.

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
