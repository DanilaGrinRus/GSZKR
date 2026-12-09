# How to extend a point and build it into the wallet

An extension moves an existing point to a newer height. You need a machine with an NVIDIA card (Linux or WSL) and this package; nothing from the author's machine is required. Paths are relative to the root of the package.

## 0. Once: make the bundle

```sh
cd M2-programs && ./reproduce.sh                           # two MATCH lines
cd ../M3-prover/from-scratch
CUDA_ARCH=sm_89 cuda/build-r0vm.sh                         # RTX 40xx and L4; for RTX 50xx use CUDA_ARCH=sm_120
./3-make-bundle.sh cuda/build/cuda/tools/bin/r0vm bundle
mkdir -p points && cp ../demo/GrinSight-Mainnet-4134220.gsz points/GrinSight-Mainnet-4134220.gspoint
```

`points/` must hold at least one point: the extension starts from the newest. Here the point of the package is used.

## 1. Choose the height

Take the current height of the network (a block explorer or the wallet itself) and subtract **5 100 blocks**.

The reason: the wallet starts directly from the point only when the point is older than the state archive and the coinbase maturity window (about 5 040 blocks, roughly 3.5 days). If the point is fresher, a new installation starts from the old release point and downloads extra headers. The margin also protects against reorganisations: a point on a dropped branch would make the wallet unusable.

## 2. Extend

From `M3-prover/from-scratch`:

```sh
BUNDLE=bundle POINTS=points bash ../tools/extend.sh 4150000
```

Instead of `4150000` put the height from step 1. For a trial you can use `+64` (extend by 64 headers).

The script itself:

- takes the newest point from `points/`;
- downloads headers from ordinary Grin nodes and checks that they connect (`tools/peer.py`);
- proves on the GPU in batches of 1 024 headers and joins each batch to the receipt;
- after every 2 048 headers puts a finished new point into `points/`.

**Time** on an RTX 4070: about 1.5 s per header, so 2 048 headers take about 50 minutes, a day of the network (1 440) about 36 minutes, half a year about 110 hours. This is extrapolated from one measurement of 64 headers.

**If it was interrupted** (sleep, a failure, a node did not answer): run the same command again. It continues from the last finished point; no more than one chunk is lost.

The logs of every chunk are in `runs/<date>-from-<height>/log.txt` next to `points/`.

## 3. Check the point independently

Build the standalone verifier once:

```sh
cd M4-verifier/Source/chain/history-verify && cargo build --release
```

After that check every new point like this:

```sh
./target/release/grin-history-verify <path to points>/GrinSight-Mainnet-4150000.gspoint
```

It must print `VALID point (receipt + context)`, the right height and `image_id 8a6b7979…`. Compare `header_hash` with a block explorer at that height. This is the only check the program does not do for you: that the point lies on the real chain and not on a stray branch of the node the headers came from.

## 4. Build it into the wallet

In the sources of the GrinSight wallet (`Source/chain/fly-chain/src/node/`):

1. Copy the new point next to the old one **with the extension `.gsz`**:
   `GrinSight-Mainnet-4150000.gsz`.
2. In `zerorisk.rs`:
   - the file name in `include_bytes!("GrinSight-Mainnet-….gsz")`;
   - in the test next to it: `Some(4_134_220)` → the new height.
3. Delete the old `.gsz` file from the folder.
4. Nothing else in the code has to change: the image ID and the genesis are pinned in `gpu-point/src/receipt.rs` and stay the same.
5. Update the height in the texts: README (`starts at height …`), the site, the measurements table of the RFC.

Find the places in the code by searching for `RELEASE_RECEIPT` and for the previous height (`4_134_220`).

## 5. Check the wallet before a release

1. `cargo test` for `fly-chain` and `gpu-point`: the `zerorisk` tests must pass with the new height.
2. **A new profile on Mainnet:** the history status must show the new proof height, and the wallet must reach the tip of the network.
3. **An existing profile:** install the build over the old one. By the code (`install_release_store`) the built-in point is installed only on the first start, and an existing profile stays on its previous point and its own anchor. That is normal, but make sure it opens and syncs.
4. Android: the same on a phone.

## What the script does not do

- It does not check that the downloaded headers are the main chain with the most work. The PoW and all rules are checked in the proof, but the branch is chosen by you (steps 1 and 3).
- It does not touch the wallet: building the point in is done by hand, step 4.

## What has not been checked

`tools/extend.sh`, `tools/peer.py` and `tools/fetch-after-point.py` of this package were rewritten so as not to depend on the author's stand. The header download is checked by a test against an imitated node (`from-scratch/selftest.py`); on the live network and with a GPU they have not been run in the new form. The measured extension 4 134 220 → 4 134 284 was made with the earlier script `tools/extend-mainnet.sh`, which is kept as a record.

## Files

```
M3-prover/tools/extend.sh              the main command
M3-prover/tools/extend-point.py        the extension plan (batch inputs, expected journals)
M3-prover/tools/fetch-after-point.py   downloading headers from nodes
M3-prover/tools/peer.py                a client of the Grin node protocol
M3-prover/tools/latest-point.py        choosing the newest point
M3-prover/tools/extend-mainnet.sh      the script of the first measured extension, a record
M3-prover/from-scratch/                building r0vm and the bundle, packing the point
```
