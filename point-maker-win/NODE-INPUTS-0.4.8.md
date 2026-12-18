# Mainnet node inputs for 0.4.8

## Cutover

The bundled node already has the migrated base. To reproduce it offline from the two public legacy files plus the unchanged M5 and M6, choose a non-existing output path. Use `runtime/cpu.exe --node migrate cpu reproduced` on Windows or `./runtime/point-worker --node migrate cpu reproduced` on Linux. Verify `reproduced/base.gsz` with the same worker using `--node check`. No server is started.

### What the receipts prove

* Each new join has exactly one base case. In mode 2 it requires a resolved RISC Zero assumption for a fixed old image and its complete fixed journal. The old journal includes the Mainnet genesis and endpoint at height 4,149,868. The 112-byte header state agrees with the first 112 bytes of the 224-byte kernel history state. This is checked when generating the pinned inputs, when migrating and when verifying sets.
* Both joins check the committed header context, including the timestamp of the boundary header and the 61 difficulty rows. M5.1 additionally checks the full header digest, kernel root and size. The initial statement preserves the genesis and endpoint and embeds the new self ID. Attestation is mandatory even though the boundary bytes are compiled in.
* In mode 1 the left child must be a receipt for the same new image, with its own matching embedded image, starting at Mainnet genesis. The right child must be from the fixed bounded leaf. All 112 or 224 bytes must agree at the join, with strictly increasing height. A different predecessor, legacy join, reversed order or unproved checkpoint cannot extend the active chain. Recursion ends at the unique base case. A verifier must check the pinned outer image and embedded ID, exact journal and receipt, genesis and context. A stand-alone receipt alone cannot select the network chain.
* **Why the earlier time check can be tightened this way.** The original linked leaves require strictly increasing unsigned timestamps from a positive genesis. The context commitment binds the complete tip header and difficulty window across joins. A valid boundary time at or below 8,210,266,790,400 seconds bounds every preceding timestamp. Thus elapsed time plus 7,200 is also representable. Both new leaves check the upper bound and use checked addition. This argument relies on the existing receipts, their programs and the binding of the state commitments. It addresses this timestamp discrepancy only. It is not a general remedy for invalid historical checks.
* The cutover fixes one particular Mainnet history. A reorganisation crossing the boundary requires explicit recovery and a new compatible proof chain. A wallet must still select its own best verified chain and retain original live range proofs for recovery. No wallet is upgraded by installing Point Maker.

### Compatibility

The M4 verifier accepts the original image only below height 4,149,868. At or above the boundary it requires cut_header. The node requires cut_kernel for M5.1 and checks the complete M5 bytes, header and M6 roots. M5 and M6 were not recomputed at the boundary. The early examples use the old image below the boundary. To continue modern history use the new node base. Old extensions above the boundary are rejected. Rebuild just the suffix from the new base. The GUI isolates working files under Node-4149868. For CLI operation use a fresh directory.

## Peer discovery in 0.4.8

The transport keeps the v1 and v2 frame sizes. Both require the migrated header ID in the catalog and the new M5.1 ID in the verified receipt. Only the new discovery scopes enable announcements. An explicit bind address retains the behavior of 0.4.4. The receive and find commands do not register a proof server. The public network, application and device settings are separate from the wallet.

- LAN emits UDP multicast to 239.255.194.51 port 19452 every 8 seconds, TTL 1. The same-host local scope uses loopback with TTL 0. The packet is exactly 44 bytes. Prefix 47 53 5a 4b 52 01 01 03 is followed by a random 16-byte process identifier and a 20-byte room ID. Only the datagram source IP can be used. The peer TCP port is fixed at 19451. Local candidates must share the private /24, with loopback reserved for local tests.
- Internet uses [Mainline DHT](https://www.bittorrent.org/beps/bep_0005.html) with the [mainline 8.0.1 client](https://docs.rs/mainline/8.0.1/mainline/struct.Dht.html). The room is the first 20 bytes of SHA-256 over the ASCII string GSZKR/Grin-Mainnet/proof-node/cut-4149868/v2/tcp/19451. Bootstrap uses the library defaults. No GSZKR index server is required. The client requests entries approximately every 90 seconds and renews successful announcements after about ten minutes. The DHT provides endpoint hints only. Anyone may join. Proof connections are restricted to public IPv4 candidates at TCP 19451, subject to address exclusions in discovery.rs. An announcement does not establish reachability. DHT participants and bootstrap services can observe participation.
- The proof server responds to v2 operation 45 hex with the six-byte v2 prefix, C5 hex, its 16-byte process ID, a big-endian u64 v1 height (zero if absent) and its existing 224-byte v2 catalog. The ID is fresh per process, used to ignore self. There is no long-term node identity or authentication. A successful response establishes protocol reachability. The advertised work and heights are untrusted.
- The in-memory peer table contains at most 48 endpoints. Entries expire 48 seconds after the latest valid LAN hello or 360 seconds after a DHT hello. Probes have a three-second deadline. WAN discovery uses four workers sharing a bounded queue and one cooldown table (48 addresses per 60 seconds). Each public IPv4 /24 can occupy at most two slots in a lookup, in the cooldown table and in the live book. Refreshes of existing offers remain possible. LAN discovery uses one worker and a 15-second cooldown without the WAN prefix cap. The room, wire formats and proof IDs are unchanged from 0.4.6. Discovery failure does not interrupt proof serving.
- Receiving requires a user action. Candidates are shuffled across network prefixes. Announced work and height carry no priority. A failed offer is removed unless superseded. Attempts use a shared 90-second transfer budget and at most 15 seconds per discovered peer. Internet discovery collects responses for 60 seconds. A server allows eight active transfers with at most two per IP. The subsequent offer must still have the selected pair ID. An interrupted or changed generation is rejected. The four files go through the regular local verifier before a separate directory is published. No remote state is installed into the wallet or the running prover.

## M6 transition

The M6 image IDs and base file digest are unchanged. A new recursive guest authenticates the previous M6 and the appended range proof receipt. It checks a sparse witness for removals in the existing bitmap. Its source is in transition/src/main.rs and src/node/bridge.rs. See transition/reproduce.sh for the build. The pinned toolchain used here was rustc 1.97.0-dev (e638c6cfe 2026-07-15) for RISC Zero.

| Program | RISC Zero image ID | SHA-256 |
|---|---|---|
| node/transition.elf | df6f256b475196aaf0bb4d37fd0c794a6af7979f9ea5e029a0c8eae6dfdd168f | 30d047a1893e8e78785bfafb22f745adafcf29b17c284b22e4202c1a515f9dbb |

The v2 handshake starts with bytes 47 53 5a 4b 02 01. The pair ID is recomputed using this prefix. The four proof requests keep the v1 sizes. See the optional 0x62 request below. A v2 client checks either the old receipt with its original pinned image, or the new GRINRPT2 file with a GRINRC2 container and GRINRT1 journal against the transition image. The remaining fields use the same sizes as v1. The old format is still produced when extending a v1 set without removing pre-existing outputs. A v2 receipt can only be extended with a further v2 transition.

The prefix cache is retained for offline inventory checks. The new incremental prover uses the prior complete receipt and does not read this cache to prove a spend.

## Scope

The example programs in data/ for the original kernel tests still use their original image IDs. The current node uses its own bounded header and kernel-history programs. The pre-cutover examples have separate historical pins. Its other programs and four starting proofs are in assets/node in the source tree and data/node in the kit. No wallet state is needed.

The public starting point is Grin Mainnet block **4,149,868** with hash `0002ffdfdaa5798397117efe944ec90325cbe38b6ef62806868ccf02bea6ec1f`. The header, kernel and range proof artifacts were taken from the local Mainnet 4,149,868 build. The M5.1 file contains the same M5 and a history receipt for the kernel PMMR. The verifier checks the embedded M5 bytes, the endpoint, the peak commitment and the binding to the header.

## Provenance

* Header programs from the GSZKR Point Maker distribution. M5 uses the GrinSight-compatible kernel build. M5.1 uses the Mainnet kernel-history guest and its recursive join from the mmr-v1 / full-wcn build. M6 uses the Optimized-20261215 build and its corresponding join.
* The host verification modules in M5-kernel-proof/Source/verify/src/node.rs, point-maker-win/src/node/history51.rs and M6-rangeproof-proof/Source/verify/src/node.rs are adapted from GrinSight revision 8803546, Source/chain/kernel-verify and Source/chain/range-verify (MIT OR Apache-2.0). The M6 state code is adapted from the corresponding optimized implementation.
* The node guest sources, lockfiles and reproduction procedure are in `node-guests/`. The compact examples keep their own pins. The standalone M5 and M6 CLIs choose between compiled pins and verify the selected program and the entire point. The historical images identify old artifacts only. Both active joins are built from the audited boundary inputs.
* The worker checks the exact work and hash at 4,149,868 and strictly higher work above that height. It also checks the base header when it lies inside the authenticated context. Outside that window a set is a candidate only. An integrating wallet must establish membership in its validated chain before adopting it.

## Runtime identifiers

The worker checks the file digest and the computed image ID before use. A verifier must trust its own image IDs independently of the proof server.

| Path under data | RISC Zero image ID |
|---|---|
| node/bounded_batch.elf | e11ba83bbef6031f1aab1bc8600cc4f5c30c91c05a35e5d0f256f78d0a8fb75f |
| node/cut_header.elf | 1c99e2d29577e11b24d5b95379068a39bbbeed7d6b5c0c9fb9013e3d54cd1da7 |
| node/bounded51.elf | 7884f130589fd57968787c76581b20e955f629d378e8a558414899b751e94fee |
| node/cut_kernel.elf | 4d180cb2c0b7165d88349a7b56ca879c8526819cfb00310840b62b0c93934068 |
| batch.elf | 0cd51b0b486a33b4cb633b157b92838f1bfa2bb0f3a33d6efb1bea4503755639 |
| join.elf | 8a6b7979c2d26e891a41c7fed254e5785f6421e21c406496266e7b4e7c277cf7 |
| node/kernel_batch.elf | 10ba3852650842e3759fdb1f04f57b6e528411e5dfbc733f18e63ae273e4ed93 |
| node/kernel_join.elf | c3f405d060510ae6edef2f804c67393a397aff24cdad36c5365749ab4a26a956 |
| node/history51.elf | 1234fa5a5e44ece8397bc612ef94f04a45b6eb823bcf1ea42c4905bd86be5731 |
| node/join51.elf | 071415771d14f388c1030eb761a6bbf6757fca4460e425e894572a721176e7f5 |
| node/rangeproof_leaf.elf | d0c3220c6e37e7095706be8dc56674a5629955653b589df164602f46d5674b36 |
| node/rangeproof_join.elf | 3406cc9b92ab4932bc30b5e1f6a7b474c13e320a88a1954bee3d2185b56ac90e |

## Public M6 inputs

The original public GRINRPD1 dump contains the records needed to rebuild the bitmap and both PMMRs (9,444,505 leaves and 354,151 unspent outputs). The prefix cache holds 348 left subtrees of the original proof tree. They allow reuse of a verified, unchanged prefix. A spend invalidates reuse across the changed position. These large files are distributed in both binary kits. For a host rebuild copy the data/node directory from either kit, or supply the original dump with its m6-work directory to node-data.py. The source archive does not duplicate the dump or the cache.

The offline command **--node inventory** checks the four proofs, snapshot, bitmap, prefix receipts and their endpoints. Neither raw output records nor the prefix cache are served.

## Input digests

| File under data | Bytes | SHA-256 |
|---|---:|---|
| batch.elf | 288940 | c1b91cdc63dfe5bc7a4996203ea7d6147303801a9066d6838680c65a672b4fed |
| join.elf | 213660 | fd34beb683b2a38b3a91bda49ec575dca0a69b545d9c34b47bed1b05ae73760b |
| node/bounded_batch.elf | 289356 | a64934c70d6650e8164620e6f1292b0564f4dff9cc6f01c99354adcab4780be6 |
| node/cut_header.elf | 249760 | 433196e852c24df1bbce6400c3632139f5fb5cfdbb005860a42ed82e9cc4d1c6 |
| node/bounded51.elf | 359208 | 3bed1efbb216ef085e26112088e40a5bed95451a5151b0627f6aeb07aed295e5 |
| node/cut_kernel.elf | 251116 | 0e47f971262f27640eab4d0ca29b5d09c296239051caae87acfd547a058df4be |
| legacy/base.gsk51 | 449059 | 8461fb5d26080fbe26731a8b9a65364abe4e4820eac533169a44d511e12416dc |
| legacy/base.gsz | 250350 | e64fd45c86da3bf25ab91ac3fc85d8ce04f5f67cced5c778cd6b29d703188430 |
| node/base.gsk51 | 449059 | 7f7811a077709c8aa31d48b52ef314f6b1c37d81d3581b717e4b2b294e89f9b5 |
| node/base.gskpoint | 224349 | 88ac34bff148bd1ea527c0203596239d90eefa96133a686ce3d2d055cf3ffdf1 |
| node/base.gsrpoint | 1405694 | 553b07e723926db27a45e2fded508daa9e09c25b2cd9e5b19ed7bf82d9b318db |
| node/base.gsz | 250350 | eeb49ce9391bb0ae22d584a7e01dfcf42a690489ac99d07fb6c823c1c1c603ef |
| node/history51.elf | 358628 | 9e7c16459a05c23600fe07a2c7a16914e6854b450ebfbfab1b2b694a98120bb2 |
| node/join51.elf | 213564 | d9818f585b3cfedfa09ec3804ddb29942b451648a876db0fd5d660cda0f26e57 |
| node/kernel_batch.elf | 308084 | c35061a00d364b3cf061a69f2136d57178ccb15e939692a65c00b845bd81450c |
| node/kernel_join.elf | 213844 | 33e9acf4b2d8c857e6dadf05a1b9a3f2ffe284389063f80cff80bb0945ff3407 |
| node/prefixes.bin | 78015384 | df0229e0fa8e00193d2271a6924562a041c3e57e66366b1265dacb4796ff69f1 |
| node/rangeproof_join.elf | 213680 | e8cea923ec0f60eeaa28daa5166edc7b9200a71323d7b3fdb1eef5cade1f948e |
| node/rangeproof_leaf.elf | 366356 | 3591646c7ec394cb4d693f342c44e4d6b53d6e70aad887f3d1f56baad18bb088 |
| node/rangeproofs.dump | 322261042 | 4e836c641c2b098b5edb1a23c99b7bf1e4f66c83fe1baed9234e9a08d3ef526d |

## Legacy protocol extension

Use the existing GSZKR v1 Mainnet catalog layout and recompute the pair ID with the new header program ID. The first six bytes are 47 53 5a 4b 01 01. Request 01 obtains the catalog, 03 the M3 file, 05 the M5 file and 06 the M6 file. GSZKR 0.4.3 additionally accepts request 51 (hex) for M5.1. The request after the six-byte prefix consists of the one-byte operation and the 32-byte pair ID except for the catalog, which has no ID in its request.

The M5.1 reply uses the same framing as M6, with response byte D1. This is followed by a four-byte length, SHA-256, pair ID, repeated length and file bytes. Integers are big endian. The ID authenticates neither a server nor a chain and changes with the migrated header program ID. Pre-cutover clients must be upgraded. Check the actual receipts and the exact M5 inside M5.1. The caller decides chain selection and whether the M6 boundary matches its archive.

## Optional PMMR boundary request in 0.4.8

The listener uses one existing GSZKR v2 TCP connection per request. No new discovery room, proof type, guest image, port, path, v1 operation or catalog field. A pre-0.4.8 source may close without a reply. Fetch the usual 224-byte Mainnet v2 catalog first and validate it. The pair ID at bytes [8,40) selects the producer generation, which can differ from both endpoints of the client's proof.

The client already has a verified M6 at R, a selected archive A on the same checked header chain, the authenticated bitmap at A and both PIBD segment proofs. N is the **leaf count** at R. Coordinates are zero-based leaf indices. All integers below are unsigned big-endian u64. All digests are raw 32-byte values. Compute the context locally with SHA-256 of the following concatenation, with no separators or terminator.

~~~text
ASCII("GSZKR/Mainnet/M6-boundary/1") || height_R || block_hash_R ||
SHA256(complete .gsrpoint at R) || height_A || block_hash_A || leaf_count_A
~~~

Use Grin block header IDs in wire byte order, not the hashes of whole serialized headers. The context is opaque to the producer. It must be nonzero. The request discloses public coordinates and a deterministic identifier. Use only routes and sources allowed by the profile.

| Request offset | Bytes | Value |
|---|---:|---|
| 0 | 7 | 47 53 5a 4b 02 01 62 in hex |
| 7 | 32 | v2 pair ID from the same source |
| 39 | 32 | context |
| 71 | 8 | N |
| 79 | 16 | output L, S |
| 95 | 16 | rangeproof L, S |

Exactly 111 bytes. In either tree use (N,N) for no crossing. Otherwise the requested authenticated, fully spent node spans [L,S), L < N < S, S ≤ leaf_count_A ≤ 2^27, width S-L a power of two dividing L. At least one tree must cross. The producer needs its own verified history of the **new** interval only, from N to the greater S. It need not know the client's R or A. It does not certify the bitmap or check the client's chain selection.

| Reply offset | Bytes | Value |
|---|---:|---|
| 0 | 7 | 47 53 5a 4b 02 01 e2 in hex |
| 7 | 32 | SHA256(all 111 request bytes) |
| 39 | 32 per hash | right siblings in the order below, then EOF |

~~~text
i = N
while i < max(S_output, S_rangeproof):
    w = i & -i
    pos = 2*i - popcount(i) + 2*w - 2
    if i < S_output:     take output PMMR hash at pos
    if i < S_rangeproof: take rangeproof PMMR hash at pos
    i += w
~~~

Reject missing, extra, reordered, malformed or wrong-context data. The client calculates the exact length before connecting. At most 27 steps per tree, 1,728 payload bytes and 1,767 response bytes. No detail on an error, stale ID, missing index or insufficient coverage. Use bounded retries and another allowed source. A sender must never accept file paths or trigger network access or proving from this request.

The reply digest only correlates messages. Independently for each tree, verify the entire crossed interval is spent at A. Combine the aligned suffix of authenticated R peaks covering [L,N) with the received hashes for [N,S) and reproduce the exact parent already proved by PIBD at A. Append the same hashes to a copy of the **full** R frontier. Continue separately from each S to A. Require both complete sets of peaks and roots, including the header's output root with bitmap, and the full UTXO checks. Every old live position must already have been live at R. Natively verify every new live output and its range proof at A. No sampling. Commit only after rechecking chain, generation, profile, endpoints and policy. This extension never authenticates a receipt, ownership or historical spends by itself.

The node reconstructs an index from the existing producer log on startup or publication and compares every resulting output and rangeproof peak to the verified generation. A right child starting at i has unique width lowbit(i). Once complete, its two hashes occupy slot i minus the base leaf count. An unfinished slot can never be requested because the aligned S must be within coverage. The index costs 64 bytes per appended output, plus vector and build overhead. Building it is linear in the retained log and lookup is logarithmic in the subtree width. Spending an output never erases its append hash. The existing 512 MiB change log limit and Mainnet floor at 4,149,868 (9,444,505 leaves) still apply. No calendar retention guarantee. If only four proof files are present, ordinary point serving still works.

For transport diagnostics run `--node boundary ADDRESS N LO SO LR SR CONTEXT_HEX` on a worker, using a literal socket address and the context as 64 hex characters. The result is marked `verified:false`. This command does not select endpoints, check PIBD, or install data. For an independent TCP test run `python -B test_boundary.py KIT PATH_TO_4149904.gsz --save NEW_DIRECTORY` with the full producer evidence including changes.bin and changes.sha256. In the 0.4.8 evidence archive use 4149904 for regenerated-vector/ or reference-0.4.7/4149904 for vector/. The receipt bytes and catalog IDs differ but the requested PMMR hashes agree. The captured vector uses a real M6 at R = 4,149,868, an archive at A = 4,152,240 and an additional simulated pruning of two actually spent siblings. Its hash payload is 64 bytes. The separate historical nine-output fixture under src/node/testdata contains the public Mainnet coinbase outputs of heights 3,631,284 through 3,631,292, in producer format (zero tag, feature, commitment, proof). It tests the 128-byte PMMR calculation only, without accepting a pre-cutover M6.
