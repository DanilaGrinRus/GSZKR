# GSZKR 0.4.9 program reproduction

The pinned images in IMAGES.txt are built on RISC Zero 3.2.0. Use a Linux x86-64 host, rustc 1.99.1 for the host and the guest toolchain identified by rustc +risc0 (e638c6cfe). Run the following from the repository root with a new output directory outside the source tree.

~~~sh
bash node-guests/reproduce.sh "$(mktemp -d)"
~~~

The builder copies sources into its own tree and keeps the M5 and M6 path dependencies inside their guest workspaces. This prevents their original absolute paths from changing the images. It only reads the historical pinned files as templates for the public statements. A receipt for the old verifier never enters the proof graph. The genesis and boundary public states are also checked against the files in point-maker-win/src/node.

The benchmark-only pilot_projection image has a separate ID and accepts the fresh genesis join directly for small test heights. Only cut_header is trusted for Mainnet at and above 4,149,868. See [the offline rebuild](../pilot049/README.md).
