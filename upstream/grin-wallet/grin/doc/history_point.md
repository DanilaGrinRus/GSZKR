# Starting a node from a ZK history point

An example, against the `staging` branch of the node (commit `b8904f9`, 6 Dec 2026), of how a node can use the history proof of [grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96).
It is not a finished feature: see "What is not done".

## What it does

A new node downloads and checks about 1.7 GB of headers before anything else. A history point is a file of about
250 KB: a receipt that proves a pinned program checked every Mainnet header from genesis to an endpoint, and the 62
headers before and including that endpoint. With it the node starts its header chain at the endpoint.

```
grin-server.toml:   history_point = "/path/GrinSight-Mainnet-4134220.gsz"
build:              cargo build --release --features history-point
```

The option matters only for a node with no headers yet. A node that already has headers ignores it. A point that
fails any check stops the start with an error; there is no silent fallback to an unverified state.

## What changes in the code

| Where | What |
|---|---|
| `chain/src/history_point.rs` (new) | reads the point, verifies the receipt (`grin-history-verify`, receipt only: no Grin code in it), checks the context with this node's own types, and seeds the header MMR |
| `chain/src/txhashset/txhashset.rs` | `HeaderExtension::seed_peaks`: starts an empty header MMR from peaks, each added as a pruned subtree, the way PIBD adds pruned parts of the output MMR |
| `chain/src/chain.rs` | `Chain::init_with_history_point`; the header MMR is opened as prunable for a node started from a point; `validate_kernel_history` stops at the lowest header held |
| `servers/` | the `history_point` setting, passed to the chain |
| `Cargo.toml` files | the optional feature `history-point` |

Nothing changes for a node built or run without the feature and the setting. No consensus rule changes: every header
after the endpoint goes through the same `pipe` as before, with the 62 context headers as its previous headers and
difficulty window.

## The checks, in order

1. The receipt verifies against the pinned image ID and the pinned Mainnet genesis.
2. The node is on Mainnet.
3. The context headers parse, are in canonical form, are linked by `prev_hash`, and each passes the proof of work.
4. The last one is the endpoint of the receipt: height, hash, total work.
5. The hash of the context (timestamps, work per block, secondary scaling, the MMR peaks after the endpoint) is the
   one the receipt commits to.
6. The header MMR built from the peaks and the 62 headers has the root the receipt commits to. Nothing is written
   before this passes.

What the proof does not say is that this chain has the most work. That is still decided by the peers, as today:
header sync continues from the endpoint and follows the chain with the most work.

## What a node started this way does not have

Headers below the first context header it holds (endpoint minus 61, or minus 60 when that height is odd: the
header MMR can be started at an even number of leaves only). So:

- `validate_kernel_history` checks the kernel root of every header above that height, not back to genesis. Below
  it the kernel MMR is bound by the kernel root in the lowest header only.
- It cannot serve old headers to peers, and its locator has no entries below that height.
- API calls for an old header by height fail.

## The kernel receipt

A second, independent receipt can come with the point (`kernel_point = "/path/....gskpoint"`): a kernel program
checked the signature of every kernel from the first and added up their excesses. It commits to the number of
kernels, the root of the kernel MMR over exactly those, and the sum.

`history_point::open_kernels` verifies it (`grin-kernel-verify`: pinned program, receipt starts at the first kernel)
and requires that it ends exactly where the endpoint header says the kernel MMR ends, with the root that header
names. The endpoint header is covered by the header receipt, so the two receipts are tied together there.

With it the node does not verify those signatures again. Before skipping them, `Extension::verify_kernel_signatures`
recomputes the root of its own kernel MMR over the first N kernels and requires the root of the receipt: the receipt
must be about the kernels this node holds. The kernels are still downloaded, and the kernel sum is still computed
over all of them. Not downloading them is a further step with deeper changes to PIBD.

There is no kernel receipt for the real chain yet: making one is a cluster job. The code path can be exercised
only up to the refusal of a receipt that is about other kernels (the 49-kernel example of the reference package).

## What is not done

- **Not run against the live network.** It compiles and the point of the reference package passes `open`; a full
  sync from a point has not been completed with this patch.
- Not audited for every place that walks headers back to genesis. `validate_kernel_history` and the locator are
  handled; others (compaction, some API calls, rebuilding indexes) have to be checked one by one.
- No test in the node's test suite.
- The verifier crate is a git dependency of the author's repository; for a real integration it would be vendored
  or published.

## Not downloading the proven kernels (experimental)

```toml
[server]
history_point = "/path/to/point.gsz"
kernel_point = "/path/to/kernels.gskpoint"
skip_proven_kernels = true
```

With this the kernels the receipt covers are never downloaded. The kernel MMR
starts from the peaks in the kernel point file (they are bound to the receipt,
and must bag to the kernel root of the endpoint header), and the kernel sum
starts from the sum the receipt proves. PIBD asks for kernel segments from the
endpoint on.

Status: it compiles, and the mechanism (a kernel MMR that starts from peaks and
survives a restart) has a test. It has never been run against the network,
because no kernel receipt for the whole Mainnet history exists yet.

What such a node cannot do:

* serve kernel segments below the endpoint to other nodes, or look up a kernel
  from before the endpoint (`get_kernel` for an old excess finds nothing);
* rewind the kernel MMR below the endpoint, so the endpoint has to be at or
  below the PIBD archive header (checked);
* start from a receipt for an odd number of kernels (the prover has to end at
  a header with an even kernel count).

## A node inside a wallet

`disable_api = true` in `[server]` (or `ServerConfig::disable_api`) starts the
node without its REST APIs, for a program that links the node and calls it
directly: `grin_api::Foreign::new` over `Server::chain`, `Server::tx_pool` and
`Server::sync_state` gives the same calls a wallet makes over HTTP.

What a wallet sees from a node that started from a point:

* an unspent output created before the point is reported at the height of the
  lowest header held, not at its real height (the real one is not known);
* the same for a kernel from before the point: "at or before that height";
* `get_pmmr_indices` for a range that starts below the lowest header held is
  widened to start at the first output, so a scan sees more, never less;
* with `skip_proven_kernels`, kernels from before the endpoint are not found.

## The node's own anchor

A history point gets old: a node that starts from it validates every header
after it. Once it has, it can keep the result the same way the point does.
`Chain::advance_header_floor(height)` folds the headers below `height` into
the peaks of the header MMR and drops them; the node then holds headers from
`height` on, exactly as after a start from a point at that height. Nothing is
taken on trust: the node validated each of those headers itself.

* `Chain::header_anchor_candidate(depth)` names the height to use: at least
  `depth` blocks below the validated head, not above the header the state is
  served from, and even.
* There is no way back below an anchor, so chain compaction uses the anchor as
  its horizon when the anchor is above the usual one-week horizon.
* `Chain::verify_held_headers()` re-checks what is on disk: the pruned part of
  the header MMR bags to the `prev_root` of the floor header, the headers
  above it are linked and each has a valid proof of work. It returns the floor
  and the hash of the floor header, so that a program which keeps an
  authenticated record of those two can refuse a header chain that was
  swapped on disk.

An anchor is not a proof for anyone else. It holds for the node that made it.

## Light state

```toml
[server]
light_state = 1     # or 2
```

For a node that has no state yet. It does not download the kernel history
(about 0.7 GB on Mainnet in December 2026) and does not verify the old kernel
signatures.

* The kernel MMR is built from its last segment alone. The proof of that
  segment holds the roots of everything to the left of it, and the result has
  to be the kernel MMR the archive header names, so the MMR itself is not taken
  on trust.
* The sum of the old kernel excesses is taken from the UTXO set (what it has to
  be for the chain to balance at the archive header) instead of being checked
  against it. From that header on the sums are checked block by block.
* Outputs and range proofs are downloaded and verified as usual.

What such a node does not do: check for itself that no coins were created in
the history before its state. It relies on the proof of work for that, as a
node that trusts the UTXO set of the most-work chain. A kernel receipt gives
that check back without the download, and a node given one ignores this
setting.

### Level 2: no old range proofs either

With `light_state = 2` the node also does not download the range proofs of
outputs created before its state (about 0.24 GB), and does not verify them. The
range proof MMR is built from its last segment in the same way, bound to the
root in the archive header. Range proofs of blocks after the state are verified
as usual.

What is given up in addition: the node does not check for itself that the old
unspent outputs hold no negative amounts.

A wallet needs the old range proofs for one thing: finding its outputs when it
is restored from a seed. The node's state is not touched for that. The proofs
are fetched for the time of the search: `Chain::old_rangeproofs_open()` names
the header peers serve the state at now; segments of the range proof MMR at
that header are asked of peers, and each is checked against the range proof
root of that header with the bitmap of outputs unspent at it
(`old_rangeproofs`). Only the leaves that check reads are kept, in memory, and
let go as the search moves on. Nothing is written to disk. Sending the requests
is left to the program that embeds the node.

The kind of state is fixed when the state is first downloaded (files
`header/light_state_pending`, then `header/light_state`).

### Level 3: as GrinSight downloads

`light_state = 3` takes the same state as level 2 and differs only in how it
is fetched: output segments are asked for at height 15 (32 768 leaves; peers
serve up to that), sixteen times fewer requests than at the default height 11,
and up to 32 requests are kept in flight.
