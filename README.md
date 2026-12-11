# GSZKR wallet base

A minimal base for a Grin wallet, made to check that a node accepts a ZK
history point (grin-rfcs#96): the stock `grin-wallet` and a Grin node that
starts its header chain from that point instead of genesis. The node then downloads the state from the network and validates it
itself. From an empty disk to a working wallet takes 5 to 35 minutes and 165 MB
to 1.8 GB, depending on the mode chosen.

Russian version: `README.ru.md`. What was run and what was not: `TESTED.md`.
The proof programs, the point generators and the standalone node patches are on
the `main` branch of this repository.

## What this branch is for

A working way to check that a Grin node accepts a history point: build it,
start it, and watch the node sync from the point and the wallet work on top of
it. That is all it is meant to be for now.

The changes are kept as small as possible on purpose. The wallet is untouched,
the node gets one patch, and the rest is a thin layer in `shim/`. Reviewers see
exactly what the point changes in Grin, and nothing else.

If the community accepts the approach (grin-rfcs#96), the next step is a full
base for wallets, built properly where this branch does the minimum, and not
this compiled checker grown bigger.

## What is in this branch

These are files, not forks or submodules: everything needed to build is here.

| Path | What | From |
|---|---|---|
| `upstream/grin-wallet/` | `grin-wallet`, not one file changed | `mimblewimble/grin-wallet`, `staging`, commit `bd63ebb` |
| `upstream/grin-wallet/grin/` | the Grin node with `patches/node.patch` applied | `mimblewimble/grin`, `staging`, commit `b8904f9` |
| `upstream/grin-wallet/grin/store/heed`, `.../tor/arti` | the node's two submodules, as files | commits in `grin/SUBMODULES.txt` |
| `shim/` | this project's own code: the layer between the wallet and the node | new |
| `zk-verify/` | verifiers of the header receipt, the kernel receipt and the range proof receipt | `main`: `M4-verifier`, `M5-kernel-proof`, `M6-rangeproof-proof` |
| `patches/node.patch` | every change made to the node, as one patch | new |
| `patches/examples/` | example patches, not applied in the build | new |
| `points/history.gsz` | the Mainnet history point, height 4 134 220 (250 KB) | `main` |

The wallet's files are untouched. Everything this project adds on the wallet
side lives in `shim/`, which builds two programs:

* `gszkr-wallet` - the commands of `grin-wallet`, unchanged;
* `gszkr-node` - the patched node as its own program, with the usual HTTP API
  for the wallet on `127.0.0.1:3413`.

The points are compiled into both programs from `points/` at build time. There
is no setting that takes a point from a file or from the network.

## What is original and what is changed

**The wallet is the original.** `upstream/grin-wallet/` is `mimblewimble/grin-wallet`, branch
`staging`, commit `bd63ebb`, with not one line changed (compared with a fresh export of
that commit).

**The node is the original with one patch.** `upstream/grin-wallet/grin/` is
`mimblewimble/grin`, branch `staging`, commit `b8904f9`, plus `patches/node.patch`. What
the patch changes:

| | Original node | This node |
|---|---|---|
| Headers | from genesis, 1.7 GB | from a ZK history point, 250 KB |
| Old headers | all kept | its own anchor 2 880 blocks below the head; headers below it are dropped |
| State download | everything | four modes: `full`, `light`, `minimal`, `gszk` |
| Old kernels | downloaded and verified | a kernel receipt can stand for them |
| Old range proofs | downloaded and verified | a range proof receipt can stand for them; a wallet scan gets the ones it needs on request |
| Dumps | none | kernels and range proofs to a file, for making the receipts |
| HTTP API | always on | can be off, for a node inside the wallet process |

Networking, consensus, validation of new blocks and the transaction pool are the
original code. Without a point and receipts (`receipts` without them, or Testnet) the
node behaves as the original.

**New code** is in `shim/`: starting the node, the settings in `gszkr.toml`, the anchor
record signed with a key from the wallet seed, the test page. And in `zk-verify/`: the
three receipt verifiers from the `main` branch of this repository.

**Not from GrinSight.** No code of the GrinSight wallet is here. Shared with it are the
history point file (the receipt of grin-rfcs#96, whose name starts with `GrinSight-`)
and the order of the `gszk` state download, which was written anew in the node patch.

## Build and try

A Windows build is in the [releases](https://github.com/DanilaGrinRus/GSZKR/releases): unpack, double-click
`GSZKR Mainnet (English).cmd`. Its launchers and read-me are in `windows-ready/`. To build it yourself:

Linux (or WSL 2):

```
./build.sh
./init-wallet.sh -s gszk            # new wallet in ~/gszkr-wallet
./run-node.sh                       # leave it running
shim/target/release/gszkr-wallet --top_level_dir ~/gszkr-wallet info    # another terminal
```

Windows (PowerShell):

```
.\build.ps1
.\init-wallet.ps1 -State gszk
.\run-node.ps1
shim\target\release\gszkr-wallet.exe --top_level_dir $env:USERPROFILE\gszkr-wallet info
```

Needed on Debian/Ubuntu: `build-essential cmake git clang llvm pkg-config
libssl-dev libsqlite3-dev libncurses5-dev libncursesw5-dev zlib1g-dev` and Rust
(`rustup`). On Windows: Rust with the MSVC toolchain, Visual Studio Build Tools with
C++ and CMake, and a `libclang.dll` (LLVM's installer, or any `clang` in PATH).

## Node and wallet: two programs or one

Two programs, over HTTP (the default, as upstream). `gszkr-node` runs and
syncs; `gszkr-wallet` talks to it at `check_node_api_http_addr` from
`grin-wallet.toml`, as it would to any Grin node.

One program. With `embedded_node = true` in `gszkr.toml` next to
`grin-wallet.toml` (`init-wallet.sh -e`), every wallet command starts the node
inside the wallet process, waits until it is synced and then runs. No HTTP
between the two. A wallet that stays up (`listen`, `owner_api`) keeps the node
running.

## Receipts

`receipts` in `gszkr.toml` says which receipts the node relies on. A receipt replaces a
download and a check of the node's own.

| `receipts` | Headers | Old kernels | Old range proofs |
|---|---|---|---|
| `"headers"` | header receipt | by the node, as `state` says | by the node, as `state` says |
| `"kernels"` | from genesis, as an ordinary node | kernel receipt | by the node, as `state` says |
| `"headers+kernels"` | header receipt | kernel receipt | by the node, as `state` says |
| `"all"` (default) | header receipt | kernel receipt | range proof receipt |

The receipts are files in `points/`, built into the programs: `history.gsz`,
`kernels.gskpoint`, `rangeproofs.gsrpt`. A receipt that is asked for and is not in the
build is left out: the node does that part itself, as `state` says, and prints what it
uses at start, for example

```
receipts:    headers (no kernel receipt in this build; no range proof receipt in this build)
```

Where this stands:

* only the header receipt exists for Mainnet, so every mode with `headers` in it runs
  today as `"headers"`, and `"kernels"` runs as an ordinary node from genesis;
* a kernel receipt is read by the node, next to the header receipt or alone. Alone
  (`"kernels"`), the headers are synced from genesis, and before the state is
  downloaded the node finds the header the receipt ends at and checks the receipt
  against it. Behind both paths are only the node's own tests (a receipt for other
  kernels is refused; a kernel MMR starts from a receipt's peaks; with a receipt alone
  the node starts from genesis and refuses to bind it to a header it is not of), never
  a real sync: there is no kernel receipt for a real chain.
* the range proof receipt is read by the node (`points/rangeproofs.gsrpt`: the receipt
  with the output peaks and the bitmap of unspent outputs it commits to, about 1.4 MB
  for Mainnet). With it the node does not download the range proofs of outputs created
  before the receipt's header; it checks that its output MMR starts with the leaves the
  receipt walked and that every output it holds as unspent from before that header is
  one the receipt checked; the range proofs of later outputs it downloads and verifies.
  Behind this: the node's test on the demo point (verified; refused with a bit of the
  bitmap, a byte of the peaks or of the receipt changed), and a Mainnet sync of a test
  build that acts as if a point ended 5 000 leaves before the state (the tail of the
  range proofs downloaded in several segments and verified). The two checks against a
  receipt have never run on a real chain: there is no receipt to run them with.

The setting is read when a node folder is first filled. A folder that already holds a
chain keeps the way it was started.

## State modes

`state` in `gszkr.toml` says how much of the chain state the node downloads.
All modes take the headers from the built-in point and validate every block
after the state in full.

| `state` | Not downloaded | Start to ready | On disk | Restart |
|---|---|---|---|---|
| `full` (default) | nothing: a full node's fast sync | 28-35 min | 1.8 GB | 9-32 s |
| `light` | kernel history | 19 min 46 s | 694 MB | 11 s |
| `minimal` | kernel history, old range proofs | 12-14 min | 167 MB | 7 s |
| `gszk` | same as `minimal`, fetched in larger segments | 4 min 52 s | 168 MB | 9 s |

Mainnet, 9 December 2026, one PC (16 cores), one or two runs per mode.

What a mode gives up:

* `full` checks what a stock node checks after a fast sync: every range proof
  of the unspent outputs, every kernel signature, the kernel sum.
* `light` does not download the kernels from before the state. Their
  signatures and the kernel sum are therefore not checked by this node; it
  relies on the proof of work above the state for them. The kernel MMR root in
  the header is still matched.
* `minimal` and `gszk` also do not download the range proofs of outputs older
  than the last segment. The output set and its root are matched against the
  header; that the old outputs hold valid range proofs rests on proof of work.
  When a wallet scan reaches such outputs, the node fetches their range proofs
  from peers for the scan and does not keep them.

A kernel receipt and a range-proof receipt (`M5`, `M6` on `main`) are the way
to get the checks back without the download. Neither exists for Mainnet yet:
both need weeks of GPU time.

## The anchor

Once synced, the node keeps moving its own starting point forward: it verifies
the headers from the point on, and sets an anchor 2880 blocks (about two days)
below the head. Headers below the anchor are dropped; the header folder stays
under half a megabyte.

The anchor record is signed with a key derived from the wallet seed, so only
the owner of the wallet can write one. If the record is missing or does not
verify, the node drops its data and builds everything again from the built-in
point. It never takes an anchor from anywhere else. A wrong wallet password
touches nothing.

`gszkr-node --no-anchor` runs without an anchor and keeps every header from
the point.

## Settings

The node is set up by one file, `gszkr.toml`. Every line in it is optional; a file with
a line the program does not know is refused, with the name of the line.

**Where the file is**

| How the node runs | File |
|---|---|
| its own program (`gszkr-node --dir <node folder>`, `run-node.sh`) | `<node folder>/gszkr.toml`; with the scripts, `<wallet folder>/node/gszkr.toml` |
| inside the wallet (`embedded_node = true`) | `<wallet folder>/gszkr.toml`, next to `grin-wallet.toml` |
| the ready Windows folder | `wallet\node\gszkr.toml`, and `wallet-testnet\node\gszkr.toml` for Testnet |

**How to change a setting:** stop the node (Ctrl+C), edit the file in a text editor,
start the node again. `init-wallet.sh -s <state>` writes the first version of the file.

**What can be set**

| Line | Values | Default | Takes effect |
|---|---|---|---|
| `receipts = "all"` | `"headers"`, `"kernels"`, `"headers+kernels"`, `"all"`: which receipts to rely on (see Receipts) | `"all"` | on a new node folder |
| `state = "full"` | `"full"`, `"light"`, `"minimal"`, `"gszk"`: how much of the state to download (see State modes) | `"full"` | on a new node folder |
| `anchor_depth = 2880` | blocks below the head at which the node sets its anchor | `2880` | at the next move of the anchor |
| `p2p_port = 3414` | port for other nodes | `3414` (Testnet `13414`) | at the next start |
| `api_http_addr = "127.0.0.1:3413"` | where the wallet finds the node; `gszkr-node` only. Must be the `check_node_api_http_addr` of `grin-wallet.toml` | `127.0.0.1:3413` (Testnet `127.0.0.1:13413`) | at the next start |
| `node_dir = "data"` | folder for the node's data, relative to the file | the node folder itself; `embedded_node` for a node inside the wallet | at the next start |
| `skip_proven_kernels = false` | with a kernel receipt in the build: `false` downloads the old kernels anyway, `true` never does | not set: skipped when the receipt allows it | on a new node folder |
| `embedded_node = true` | `gszkr-wallet` only: run the node inside the wallet process | `false` | at the next wallet command |

**Changing `receipts` or `state` of a node that already has a chain.** These two are read
when the node folder is first filled, and a folder that holds a chain keeps the way it
was started. To change them: stop the node, delete the folder `chain_data` in the node
folder (and the files `anchor` and `anchor.next` next to it, if there), edit
`gszkr.toml`, start the node. It syncs again from the point. The wallet is another
folder and is not touched.

**On the command line** of `gszkr-node` (these are not in the file):

| Option | What |
|---|---|
| `--dir <folder>` | the node folder (default `~/.gszkr/node`) |
| `--wallet-dir <folder>` | the wallet whose seed signs the anchor record; its password is asked for |
| `--pass <password>` | the wallet password, instead of the question |
| `--no-anchor` | keep no anchor: every header from the point is held |
| `--testnet` | Testnet: no receipts, an ordinary node from genesis |
| `--ui [port]`, `--open` | the test page (port 3420 unless given); `--open` also opens it in the browser |
| `--dump-range-proofs <file>`, `--dump-kernels <file>`, `--dump-receipts <folder>` | write the input of the receipts once synced, and stop |

## Commands

Scripts (Linux; the `.ps1` files take the same options as `-Dir`, `-State`, `-Embedded`, `-Recover`):

```
./build.sh                                   # both programs into shim/target/release
./init-wallet.sh [-d DIR] [-s full|light|minimal|gszk] [-e] [-r]
./run-node.sh [-d DIR]                       # the node of that wallet; Ctrl+C stops it
GSZKR_PASSWORD=... ./init-wallet.sh ...      # unattended: no password prompt (also for run-node.sh)
```

The wallet: every command of `grin-wallet`, with the same options.

```
W="shim/target/release/gszkr-wallet --top_level_dir $HOME/gszkr-wallet"
$W help                                      # the full list
$W info                                      # balance
$W address                                   # this wallet's Slatepack address
$W send -d <address> <amount>                # then receive / finalize on the two sides
$W receive   $W finalize   $W invoice   $W pay   $W cancel -i <id>
$W txs       $W outputs
$W scan [--start_height N]                   # look for this wallet's outputs on the chain
$W listen    $W owner_api                    # stay up; with the node inside, it stays up too
$W init [-r]                                 # new wallet / from a recovery phrase (init-wallet.sh does this)
```

The node as its own program:

```
N=shim/target/release/gszkr-node
$N --dir <node folder> --wallet-dir <wallet folder>      # asks for the wallet password (anchor)
$N --dir <node folder> --wallet-dir <wallet folder> --pass <password>
$N --dir <node folder> --no-anchor                       # no anchor: every header from the point is kept
$N --dir <node folder> --no-anchor --dump-range-proofs <file>
        # state "full" or "light": once synced, write the unspent outputs with their range proofs and
        # the spent subtrees at the head of the chain (input of the range proof receipt, M6 on main), and stop
$N --dir <node folder> --no-anchor --testnet            # Testnet: no receipts, an ordinary node from genesis;
        # HTTP API on 127.0.0.1:13413, where a wallet started with --testnet looks for it
$N --dir <node folder> --no-anchor --dump-kernels <file>
        # state "full": once synced, write every kernel at the head of the chain (input of the kernel receipt, M5)
$N --dir <node folder> --no-anchor --dump-receipts <folder>
        # state "full": once synced, wait for a block that leaves an even number of kernels, then write
        # kernels.dump and rangeproofs.dump at that one header: the same endpoint for both receipts
```

Assemble this tree again from the two upstream repositories (what `patches/node.patch` is for):

```
git clone https://github.com/mimblewimble/grin-wallet && git -C grin-wallet checkout bd63ebbcaa009414189401605b9d609520d67381
git clone --recursive https://github.com/mimblewimble/grin grin-wallet/grin && git -C grin-wallet/grin checkout b8904f956b9f93711180f1a1ba10a3003382cb72
git -C grin-wallet/grin submodule update --init --recursive
git -C grin-wallet/grin apply /path/to/patches/node.patch
```

## Test page

For first tests there is a plain web page: the node's state, and the wallet's everyday
commands as buttons (balance, address, transactions, outputs, scan, send, receive,
finalize, cancel).

```
./run-node.sh -u                 # Windows: .\run-node.ps1 -Ui
# or: gszkr-node --dir <node folder> --wallet-dir <wallet folder> --ui [port, default 3420] [--open]
```

With `--open` the node also opens the page in the default browser.

The node prints the address to open, `http://127.0.0.1:3420/?t=...`. It is a bench, not
a wallet interface: every button runs `gszkr-wallet` as the command line would and shows
what it printed. The page is served on 127.0.0.1 only, and a request without the token
of its address is refused. The wallet password is the one typed at the node's start; it
is passed to the wallet program on its command line, as with `-p` by hand.

## Building your own wallet on it

`shim` is a library as well (`gszkr_shim`):

```rust
use gszkr_shim::node::{EmbeddedNode, NodeSettings, StateKind};

let mut settings = NodeSettings::new("my_wallet/node");
settings.state = StateKind::Gszk;
settings.anchor_key = Some(gszkr_shim::seed::anchor_key(wallet_data_dir, password)?);
let node = EmbeddedNode::start(settings)?;          // verifies the point, starts syncing
node.wait_synced(|status| println!("{}", status), || false);
let client = node.client();                         // implements libwallet::NodeClient
// give `client` to the wallet where an HTTPNodeClient would go
node.update_anchor()?;
node.stop();
```

`node.status()` gives the sync state, the two heights and the peer count for a
progress display. Changes for your wallet go into `shim/`; the upstream files
stay as they are, so a newer `grin-wallet` can be dropped in.

## What a wallet sees differently

A node that started from a point holds no headers below it (and, with an
anchor, none below the anchor). For the wallet this means:

* an unspent output created below that height is reported at the lowest held
  height, not at its real one, which this node does not know. A restore finds
  the output and its value; only the height shown is a floor;
* a kernel from below it is reported the same way: "at or before";
* in `light`, `minimal` and `gszk`, kernels from before the state are not
  held, so a lookup of such a kernel finds nothing.

Transactions made after the state are not affected.

## License

Apache License 2.0, as the two upstream projects (`upstream/grin-wallet/LICENSE`).
