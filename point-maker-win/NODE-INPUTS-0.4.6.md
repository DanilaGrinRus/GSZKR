# Mainnet node inputs for 0.4.6

## Peer discovery in 0.4.6

The v1 and v2 proof files and their cryptographic checks are unchanged. Only the new discovery scopes enable announcements. An explicit bind address retains the behavior of 0.4.4. The receive and find commands do not register a proof server. The public network, application and device settings are separate from the wallet.

- LAN emits UDP multicast to 239.255.194.51 port 19452 every 8 seconds, TTL 1. The same-host local scope uses loopback with TTL 0. The packet is exactly 44 bytes. Prefix 47 53 5a 4b 52 01 01 02 is followed by a random 16-byte process identifier and a 20-byte room ID. Only the datagram source IP can be used. The peer TCP port is fixed at 19451. Local candidates must share the private /24, with loopback reserved for local tests.
- Internet uses [Mainline DHT](https://www.bittorrent.org/beps/bep_0005.html) with the [mainline 8.0.1 client](https://docs.rs/mainline/8.0.1/mainline/struct.Dht.html). The room is the first 20 bytes of SHA-256 over the ASCII string GSZKR/Grin-Mainnet/proof-node/v2/tcp/19451. Bootstrap uses the library defaults. No GSZKR index server is required. The client requests entries approximately every 90 seconds and renews successful announcements after about ten minutes. The DHT provides endpoint hints only. Anyone may join. Proof connections are restricted to public IPv4 candidates at TCP 19451, subject to address exclusions in discovery.rs. An announcement does not establish reachability. DHT participants and bootstrap services can observe participation.
- The proof server responds to v2 operation 45 hex with the six-byte v2 prefix, C5 hex, its 16-byte process ID, a big-endian u64 v1 height (zero if absent) and its existing 224-byte v2 catalog. The ID is fresh per process, used to ignore self. There is no long-term node identity or authentication. A successful response establishes protocol reachability. The advertised work and heights are untrusted.
- The in-memory peer table contains at most 48 endpoints. Entries expire 48 seconds after the latest valid LAN hello or 360 seconds after a DHT hello. Probes have a three-second deadline. Candidate processing uses a bounded queue, address cooldown and a single probe worker. Discovery failure does not interrupt proof serving.
- Receiving requires a user action. Candidates are shuffled across network prefixes. Announced work and height carry no priority. A failed offer is removed unless superseded. Attempts use a shared 90-second transfer budget and at most 15 seconds per discovered peer. Internet discovery collects responses for 60 seconds. A server allows eight active transfers with at most two per IP. The subsequent offer must still have the selected pair ID. An interrupted or changed generation is rejected. The four files go through the regular local verifier before a separate directory is published. No remote state is installed into the wallet or the running prover.

## M6 transition

The original program IDs and input file digests below are unchanged. A new recursive guest authenticates the previous M6 and the appended range proof receipt. It checks a sparse witness for removals in the existing bitmap. Its source is in transition/src/main.rs and src/node/bridge.rs. See transition/reproduce.sh for the build. The pinned toolchain used here was rustc 1.97.0-dev (e638c6cfe 2026-07-15) for RISC Zero.

| Program | RISC Zero image ID | SHA-256 |
|---|---|---|
| node/transition.elf | df6f256b475196aaf0bb4d37fd0c794a6af7979f9ea5e029a0c8eae6dfdd168f | 30d047a1893e8e78785bfafb22f745adafcf29b17c284b22e4202c1a515f9dbb |

The v2 handshake starts with bytes 47 53 5a 4b 02 01. The pair ID is recomputed using this prefix. The operations and sizes are otherwise unchanged from v1. A v2 client checks either the old receipt with its original pinned image, or the new GRINRPT2 file with a GRINRC2 container and GRINRT1 journal against the transition image. The remaining fields use the same sizes as v1. The old format is still produced when extending a v1 set without removing pre-existing outputs. A v2 receipt can only be extended with a further v2 transition.

The prefix cache is retained for offline inventory checks. The new incremental prover uses the prior complete receipt and does not read this cache to prove a spend.

## Scope

The example programs in data/ for the original kernel tests still use their original image IDs. The node shares only the header guests with those examples. Its other programs and four starting proofs are in assets/node in the source tree and data/node in the kit. No wallet state is needed.

The public starting point is Grin Mainnet block **4,149,868** with hash `0002ffdfdaa5798397117efe944ec90325cbe38b6ef62806868ccf02bea6ec1f`. The header, kernel and range proof artifacts were taken from the local Mainnet 4,149,868 build. The M5.1 file contains the same M5 and a history receipt for the kernel PMMR. The verifier checks the embedded M5 bytes, the endpoint, the peak commitment and the binding to the header.

## Provenance

* Header programs from the GSZKR Point Maker distribution. M5 uses the GrinSight-compatible kernel build. M5.1 uses the Mainnet kernel-history guest and its recursive join from the mmr-v1 / full-wcn build. M6 uses the Optimized-20261215 build and its corresponding join.
* The host verification modules in M5-kernel-proof/Source/verify/src/node.rs, point-maker-win/src/node/history51.rs and M6-rangeproof-proof/Source/verify/src/node.rs are adapted from GrinSight revision 8803546, Source/chain/kernel-verify and Source/chain/range-verify (MIT OR Apache-2.0). The M6 state code is adapted from the corresponding optimized implementation.
* The node guest sources, lockfiles and reproduction procedure are in `node-guests/`. The compact examples keep their own pins. The standalone M5 and M6 CLIs choose between compiled pins and verify the selected program and the entire point. The original header images remain in use for proof continuity. Rebuilding the bounded-time candidate yields a different image ID.
* The worker checks the exact work and hash at 4,149,868 and strictly higher work above that height. It also checks the base header when it lies inside the authenticated context. Outside that window a set is a candidate only. An integrating wallet must establish membership in its validated chain before adopting it.

## Runtime identifiers

The worker checks the file digest and the computed image ID before use. A verifier must trust its own image IDs independently of the proof server.

| Path under data | RISC Zero image ID |
|---|---|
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
| node/base.gsk51 | 449059 | 8461fb5d26080fbe26731a8b9a65364abe4e4820eac533169a44d511e12416dc |
| node/base.gskpoint | 224349 | 88ac34bff148bd1ea527c0203596239d90eefa96133a686ce3d2d055cf3ffdf1 |
| node/base.gsrpoint | 1405694 | 553b07e723926db27a45e2fded508daa9e09c25b2cd9e5b19ed7bf82d9b318db |
| node/base.gsz | 250350 | e64fd45c86da3bf25ab91ac3fc85d8ce04f5f67cced5c778cd6b29d703188430 |
| node/history51.elf | 358628 | 9e7c16459a05c23600fe07a2c7a16914e6854b450ebfbfab1b2b694a98120bb2 |
| node/join51.elf | 213564 | d9818f585b3cfedfa09ec3804ddb29942b451648a876db0fd5d660cda0f26e57 |
| node/kernel_batch.elf | 308084 | c35061a00d364b3cf061a69f2136d57178ccb15e939692a65c00b845bd81450c |
| node/kernel_join.elf | 213844 | 33e9acf4b2d8c857e6dadf05a1b9a3f2ffe284389063f80cff80bb0945ff3407 |
| node/prefixes.bin | 78015384 | df0229e0fa8e00193d2271a6924562a041c3e57e66366b1265dacb4796ff69f1 |
| node/rangeproof_join.elf | 213680 | e8cea923ec0f60eeaa28daa5166edc7b9200a71323d7b3fdb1eef5cade1f948e |
| node/rangeproof_leaf.elf | 366356 | 3591646c7ec394cb4d693f342c44e4d6b53d6e70aad887f3d1f56baad18bb088 |
| node/rangeproofs.dump | 322261042 | 4e836c641c2b098b5edb1a23c99b7bf1e4f66c83fe1baed9234e9a08d3ef526d |

## Legacy protocol extension

Use the existing GSZKR v1 Mainnet catalog and pair ID. The first six bytes are 47 53 5a 4b 01 01. Request 01 obtains the catalog, 03 the M3 file, 05 the M5 file and 06 the M6 file. GSZKR 0.4.3 additionally accepts request 51 (hex) for M5.1. The request after the six-byte prefix consists of the one-byte operation and the 32-byte pair ID except for the catalog, which has no ID in its request.

The M5.1 reply uses the same framing as M6, with response byte D1. This is followed by a four-byte length, SHA-256, pair ID, repeated length and file bytes. Integers are big endian. The ID authenticates neither a server nor a chain and is unchanged for existing v1 clients. Check the actual receipts and the exact M5 inside M5.1. The caller decides chain selection and whether the M6 boundary matches its archive.
