# What was run

All on one PC (16 cores, RTX 4070), WSL 2 (Debian) unless Windows is named, Grin Mainnet
unless Testnet is named, 9 and 10 December 2026. Test wallets were new and empty. Each line is one run unless said.

## Run and passed

* Build of `gszkr-wallet` and `gszkr-node` on Linux.
* `upstream/grin-wallet` compared with a fresh export of commit `bd63ebb`: no
  difference.
* Node tests in `grin/chain/tests/history_point.rs` (start from a point, kernel
  MMR from peaks, anchor moves, a kernel receipt for other kernels is refused).
* Sync from an empty disk to an answered `info`, node inside the wallet:
  `full` (two runs, 28 min 12 s and 35 min 14 s), `light` (19 min 46 s),
  `minimal` (two runs, 12 min 26 s and 13 min 33 s), `gszk` (4 min 52 s).
* Restart of a synced wallet in each mode: 7 to 32 s.
* Anchor: set at 4 138 560 with the head near 4 142 000; header folder 428 KB
  afterwards. Wrong password: nothing changed. Anchor record changed by hand:
  data dropped and built again from the point.
* `scan --start_height` 20 000 blocks below the head, with range proofs fetched
  on demand: `gszk` 18 min, `minimal` 30 min; state size unchanged after it.
* Node and wallet as two programs over HTTP, `gszk`: node synced in 4 min 22 s,
  165 MB; `info` answered; the same scan took 3 min 44 s.

* The three scripts, from a clean clone of commit `2811901`: `build.sh` (1 min 22 s
  with the crates already downloaded); `init-wallet.sh -s gszk` and `run-node.sh`,
  node synced in 3 min 58 s and `info` answered over HTTP; `init-wallet.sh -e -s
  gszk`, `info` answered in 5 min 52 s with the node inside the wallet.
  `run-node.sh` refuses a folder with no wallet and a wallet that runs its own node.

* `gszkr-node --dump-range-proofs` on a freshly synced node in state `light`, Mainnet
  height 4 142 393: 353 349 unspent outputs and 1 070 230 spent subtrees written in
  2.9 s (322 MB); the three roots a model computes from the file are the ones of
  that header (`M6-rangeproof-proof/model/check-dump.py` on `main`).

* `receipts` in `gszkr.toml`, on a build with the header receipt only: `"all"`,
  `"headers"` and `"headers+kernels"` start from the history point and say which
  receipts are left out; `"kernels"` starts as an ordinary node from genesis (first
  45 s of each watched, not a full sync); another value is refused.

* Range proof point in the node. Node test on the demo point (3 000 leaves, 48 checked
  range proofs): verified; refused with a bit of the bitmap, a byte of the peaks or of
  the receipt changed; not the state of the Mainnet genesis header. A test build
  (`--features rp-selftest`, `GRIN_RP_SELFTEST_LEAVES=5000`, state `gszk`) synced to
  Mainnet: range proof folder 7.4 MB instead of 462 MB, no segment asked twice, the
  range proofs from that leaf on verified, `header/rangeproof_tail` written.

* Kernel receipt without a history point, node test on the demo receipt (49 kernels):
  the node starts from genesis with the receipt on record, refuses to bind it to a
  chain that has no header ending at 49 kernels, restarts the same way; a receipt with
  one byte changed is refused.

* `gszkr-node --dump-receipts` on a freshly synced node in state `full`: both dumps at
  Mainnet height 4 142 541, where the kernel count is even: 6 479 170 kernels and 353 429
  unspent outputs with 1 070 277 spent subtrees. A model arrives at that header's
  `kernel_root`, `output_root` and `range_proof_root` from the two files.

* Windows, native (Rust MSVC, Visual Studio Build Tools 2022, libclang from the clang
  in PATH): `build.ps1` from a clone of the branch, 2 min 22 s with the crates already
  downloaded; `init-wallet.ps1 -State gszk`; the node synced to Mainnet in 5 min 44 s
  (184 MB) and set its anchor; `gszkr-wallet.exe info` answered over HTTP. The first try
  failed at linking (`sqlite3.lib`): the Windows build now compiles the SQLite that
  comes with the crate.

* A wallet with coins, on Testnet (10 December 2026, Linux, node and wallet as two
  programs over HTTP, `gszkr-node --testnet`, state `gszk`, no receipts): the node synced
  from genesis in 25 min (3 373 480 headers, 3.3 GB) and restarted in 40 s; three
  wallets restored from recovery phrases (`init -r`) and scanned (2.5 min the first, 3 s
  the next two); one held 2.3535 test coins. `send` 0.25 to the address of another,
  `receive`, `finalize`: the transaction was posted and, three blocks later, the sender
  showed 2.0805 in total and the receiver 0.25.

* Test page (`gszkr-node --ui`), Linux, by `curl`: the page is served; a request without
  the token, or with another `Host`, gets 403; balance, address and transaction list of
  an empty Mainnet wallet come back; an unknown command, a malformed address or amount
  and a text that is no Slatepack message are refused before the wallet is run. The
  page was not opened in a browser by the author of these lines, and send, receive and
  finalize were not pressed through it.

## Not run

* Coins on Mainnet: no send or receive there; the Mainnet scans above walked the outputs
  of empty wallets. With coins the wallet was tried on Testnet only, where the node runs
  without a history point.
* On Windows: `run-node.ps1` itself (the node was started directly), the node inside
  the wallet, a scan.
* A build with a kernel point or a range proof point: there is none for Mainnet. So the
  node's two checks of its state against a range proof receipt (output peaks, bitmap)
  never ran on a real chain. No sync was ever made with a kernel receipt, with or without the header receipt.
* Long runs (days), reorgs deeper than a few blocks, a node offline for longer
  than the anchor depth.

## Known

* `connected_peers: failed to get peers lock` appears in the log at shutdown.
  The command had already finished; the cause was not looked into.
* The scan over HTTP was about five times faster than with the node inside the
  wallet. One run each; the reason is not known yet.
