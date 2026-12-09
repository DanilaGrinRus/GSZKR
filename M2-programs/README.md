# M2 — header verification programs

The two RISC Zero programs behind the ZK history proof of the Grin header chain ([grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96)), with a reproducible build and test vectors.

## Status

| Item | State |
|---|---|
| Source of both programs | here, unchanged from the build that produced the Mainnet receipt |
| Rebuild gives the pinned image IDs | **yes**, byte for byte, with `./reproduce.sh` |
| Test vectors for every consensus era | 17 valid windows, all pass |
| One negative test per rule | 23 cases, all rejected on the expected check |
| Independent review of the program logic | not done |

## The two programs

The proof is built by two RISC Zero programs (`Source/header-proof-bench/guest/src/bin`):

- **`history_batch`** (leaf), image `0cd51b0b…55639`. It takes a starting state and up to 1 024 consecutive headers, checks every header by the rules of RFC §2, and commits the start and end states.
- **`history_join`** (recursive), image `8a6b7979…7cf7`. This is the image ID wallets pin. It joins two neighbouring ranges into one:
  - each child is either a leaf receipt or a receipt of `history_join` itself;
  - the end state of the left child must equal the start state of the right one;
  - a leaf is verified against the leaf image, which is compiled into `history_join`;
  - a branch is verified against the program's own image ID, which it receives as input and commits to its journal. A wallet accepts a receipt only if that committed ID equals the pinned one.

Extending a proof is one more join: the existing receipt on the left, the new range on the right.

The other files in `guest/src/bin` and `guest/src` (`extension_*`, `historical_batch`, `modern.rs`, `main.rs`) are earlier experiments. They are not part of the two programs but are kept so that `Cargo.toml` stays byte-identical to the original build.

### Where the code comes from

- The Cuckoo cycle verifiers in `era_pow_upstream/` are the `verify` functions of Grin at commit `dbaff34`. Per file, 6 to 9 lines differ from upstream: a header comment, imports and the function signature.
- `Source/vendor/grin/core/src/pow/siphash.rs` is Grin's file with one line changed: the rotation is written as `rotate_left` instead of two shifts, which is equivalent. (The file has CRLF line endings.)
- The header rules, the difficulty adjustment (DMA and wtema) and the header MMR are written for the guest in `history_batch.rs` (301 lines).

## Reproduce the image IDs

```sh
./reproduce.sh
```

```
MATCH     history_batch  0cd51b0b486a33b4cb633b157b92838f1bfa2bb0f3a33d6efb1bea4503755639
MATCH     history_join  8a6b7979c2d26e891a41c7fed254e5785f6421e21c406496266e7b4e7c277cf7
```

It needs Linux x86-64, `rustup`, `curl`, `python3` and network access once. A full run takes about 4 minutes. The script:

1. downloads the RISC Zero guest compiler release `r0.1.97.0` (`rustc 1.97.0-dev e638c6cfe`) and checks its SHA-256;
2. fetches the dependencies at the versions in `Cargo.lock`;
3. builds `history_batch`, packs it and computes its image ID;
4. builds `history_join` with that ID compiled in;
5. compares both image IDs and both file hashes with `expected/IMAGES.txt`.

**The image ID depends on where the dependencies are stored.** Their source paths end up inside the program as panic locations. The original build had them under `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`. Built from any other location, the IDs come out different. The script therefore remaps the paths with `--remap-path-prefix`. The path of this package itself does not matter.

## Test vectors

```sh
export RISC0_SERVER_PATH=$(which r0vm)        # r0vm 3.1.0
python3 tools/run-vectors.py build/host/release/extend build/batch.elf vectors
```

The run executes the leaf program without proving and takes about a minute. The result of the last run is in `expected/vectors.log`.

**Valid windows** (8 Mainnet headers each). The program's journal must equal a journal computed independently in Python (`tools/make-vectors.py`).

| Window | Heights | Covers |
|---|---|---|
| `genesis` | 1 – 8 | start from the pinned genesis |
| `hf0-mid`, `hf0-last` | 131 040…, 261 824… | version 1: Cuckaroo29, Cuckatoo31 |
| `hf1-boundary` | 262 076 – 262 083 | first hard fork: Cuckaroo → Cuckarood |
| `hf1-mid`, `hf1-c32`, `hf1-last` | 393 120…, 430 108…, 523 904… | version 2, including the first Cuckatoo32 header (430 112) |
| `hf2-boundary`, `hf2-mid`, `hf2-last` | 524 156…, 655 200…, 785 984… | Cuckarood → Cuckaroom; start of the C31 phase-out |
| `hf3-boundary`, `hf3-c31`, `hf3-mid`, `hf3-last` | 786 236…, 786 375…, 917 280…, 1 048 064… | Cuckaroom → Cuckarooz; a late Cuckatoo31 header |
| `hf4-boundary`, `hf4-early`, `hf4-mid` | 1 048 316…, 1 056 512…, 2 581 920… | DMA → wtema, end of the secondary PoW |

**Negative cases.** One field is changed; the program must stop on the named check.

| Case | Rule |
|---|---|
| `bad-height` | height is the parent's plus one |
| `bad-version` | version of the era |
| `bad-mmr-growth` | output and kernel MMRs grow |
| `bad-total-work` | difficulty equals the adjustment rule |
| `bad-secondary-scaling` (before HF4) | secondary scaling equals the rule |
| `bad-secondary-pow` (after HF4) | no secondary PoW after HF4 |
| `bad-proof-bytes` | the proof's hash reaches the target |
| `bad-field-under-pow` | the cycle is valid for this header |
| `bad-edge-bits` | allowed graph sizes |
| `bad-ctx-parent-hash`, `bad-ctx-previous-root`, `bad-ctx-timestamp` | parent hash, header MMR root, increasing timestamps |
| `genesis.bad-genesis` | the chain starts at the pinned genesis |

The last three header rules are tested on a context header. In a checked header those fields are under the proof of work, so changing them breaks the PoW first.

The headers come from a Mainnet chain archive (`tools/extract-era-windows.py`, hashes in `vectors-source/archive-manifest.json`) and from the first 4 100 Mainnet headers.

**Not covered yet:**
- a window at height 826 560, where the Cuckatoo31 weight reaches zero;
- a header that passes every rule except "the proof's hash reaches the target" with an otherwise valid cycle (it would have to be mined);
- testnet.

## What reviewers should look at

1. **`history_batch.rs`, function `difficulty`**: the DMA and wtema rules against grin-core's `next_difficulty`. All Mainnet headers up to 4 134 220 pass it, so it does not reject valid headers. Whether it can accept an invalid one is what the review must settle.
2. **`history_join.rs`**: the continuity check and the two ways a child is verified.
3. **The future-time limit is not proven**, by design: it is a rule about when a node received a header (RFC §7).
4. **Two stricter checks than grin-core**: MMR sizes must be exact MMR sizes, and total outputs and kernels are bounded by the chain's cumulative weight. Neither rejects a Mainnet header.

## Layout

```
Source/header-proof-bench/guest/   the two programs (and earlier experiments)
Source/header-proof-bench/host/    the packer and the prover binary (used by M3)
Source/vendor/, Source/research-genesis-receipt/   files the programs include
reproduce.sh, expected/            rebuild and compare
vectors/, vectors-source/, tools/  test vectors and their generator
```
