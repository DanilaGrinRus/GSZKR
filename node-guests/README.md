# Reproducing the GSZKR 0.4.6 proof programs

The verifier accepts a proof for a pinned program. To inspect which program produced a statement, rebuild it and compare it with the pin in your own source tree. The proof server supplies no trust anchors.

## Clean Linux x86-64 build

Use a fresh disposable Linux environment with no previous build directories under /tmp. Install Git, Python 3, a C/C++ build toolchain, rustup and stable Rust. The reference environment used Rust 1.99.1 for host tools, the RISC Zero guest compiler r0.1.97.0 (e638c6cfe) and /root/.cargo for the original registry paths. Guest code can include source locations. Keep the original Cargo home inside the disposable build environment. No GPU, wallet, node secrets or blockchain database are required.

From the root of the source archive, with an installed RISC Zero guest toolchain named risc0, run

~~~sh
rustc +risc0 --version
bash node-guests/reproduce.sh
~~~

Alternatively, M2-programs/reproduce.sh installs the pinned toolchain after checking its SHA-256. In that case use TOOLCHAIN=grin-history-197 for the second command. The first build needs access to the registry and the pinned RISC Zero Git dependencies. For repeated builds an existing complete Cargo cache and CARGO_NET_OFFLINE=true suffice. Do not copy in prebuilt target trees.

The script builds the kprove packer and the leaf and recursive guest pairs. It passes rebuilt leaf IDs into the corresponding joins. Cargo hashes the absolute paths of sibling dependencies outside their workspaces. The old M5 and M6 images consequently require the paths /tmp/zerorisk-m5.PIeWb5sk/Source and /tmp/grinsight-m6-opt-4149868/Source. The script creates copies there in an empty environment and compares existing sources before reuse. Do not run it on a shared host. The original test used a private mount namespace with copies from this tree.

Successful completion requires byte equality with all nine shipped program files and a match for every line of [IMAGES.txt](IMAGES.txt). The results go to node-guests/build by default. The optimized Mainnet guest sources are separate from the older demonstration programs in M5-kernel-proof and M6-rangeproof-proof. The M6 transition source is in point-maker-win/transition.

## Timestamp revision

The archived M2 source history_batch.rs.v1 reproduces the existing recursive chain. The corrected history_batch.rs checks the maximum Mainnet timestamp representable by Grin 5.5.2 and uses checked addition. The last two programs called bounded_batch and bounded_join are migration candidates. Their expected IDs are listed separately. The package continues to use the original nine program IDs.

For point acceptance the original guest requires strictly increasing times from a positive Mainnet genesis, and M4 parses the authenticated endpoint through Grin. A timestamp above the native bound cannot be followed by a smaller valid timestamp. The worker also checks the bound locally. Bare receipt verification alone does not parse the endpoint header. Require a complete context before any chain operation.

Activating the new M2 program requires a separately versioned proof chain, rebuilt evidence and an explicit verifier migration. Do not relabel existing proofs. A future M5.1 revision must also coordinate its header checks with that migration.

## Independent verification

The standalone binaries accept both the original example pins and the exact node pins by explicit dispatch. The original library entry points retain their original semantics. Node callers use the node modules in the M5 and M6 verifier crates. Check the complete four-file set with the worker to bind the individual statements to a common header.

~~~sh
python3 point-maker-win/test_release.py KIT EVIDENCE/4149902/GrinSight-Mainnet-4149902.gsz
GSZKR_VERIFY=KIT/runtime/verify python3 generators/check-point-peers.py EVIDENCE/4149902/GrinSight-Mainnet-4149902.gsz
~~~

The second command contacts ordinary public Mainnet peers. Each accepted continuation goes through M4. A successful run provides evidence for the publication check in RFC 96 §6.4. A wallet still has to validate its best chain independently.
