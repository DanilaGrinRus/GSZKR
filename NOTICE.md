# Third-party code in this repository

Included so that the programs and the verifier build in place. Each keeps its own licence.

| Where | What | Licence |
|---|---|---|
| `M4-verifier/Source/vendor/grin` | Grin 5.5.2 (core, chain, keychain, p2p, store, util), used by the context check of the verifier | Apache-2.0 |
| `M2-programs/Source/vendor/grin/core/src/pow/siphash.rs` | Grin's SipHash, one line changed (see `M2-programs/README.md`) | Apache-2.0 |
| `M2-programs/Source/header-proof-bench/guest/src/era_pow_upstream` | the Cuckoo cycle `verify` functions of Grin at commit `dbaff34`, 6 to 9 lines changed per file | Apache-2.0 |

Grin is copyright of The Grin Developers; its licence text is `LICENSE-APACHE`.

Point Maker includes selected Apache-2.0 crates from RISC Zero and SPPARK
in [point-maker-win/vendor](point-maker-win/vendor). See [VENDOR.patch](point-maker-win/VENDOR.patch)
for the Windows portability changes. The release packages include the Rust dependency
inventory and third-party notices under licenses/. Other crates are fetched at build
time with versions pinned in Cargo.lock. Each retains its own licence.

Mainnet headers in `vectors/`, `vectors-source/` and `demo/` are public chain data.
