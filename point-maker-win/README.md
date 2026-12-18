# GSZKR Point Maker 0.4.8 · Grin Mainnet

## Point Maker 0.4.8 · pruned PMMR boundaries

[Release 0.4.8](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.8) · [Windows x64 ZIP](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-Windows-x64.zip) · [Linux x64 tar.gz](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-SHA256SUMS.txt)

When a Grin peer prunes a spent subtree across an older M6 checkpoint, a GSZKR producer can supply the missing hashes. The receiving client must verify them against authenticated PIBD data. Keep the node directory, including `changes.bin` and `changes.sha256`. Existing 0.4.6 and 0.4.7 sets remain compatible.

[Guide](GUIDE-0.4.8.md#english) · [GSZKR v2](NODE-INPUTS-0.4.8.md#optional-pmmr-boundary-request-in-048) · [Test log in Russian](TEST-0.4.8-RU.md) · [Test data](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-evidence.zip)

## Point Maker 0.4.7 · Mainnet PIBD and peer discovery

[Release 0.4.7](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.7) · [Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-SHA256SUMS.txt)

Keep your 0.4.6 proof sets and changes.bin files. No migration is needed. The checkpoint script now uses the same verifier for both steps, streaming stops cleanly at the tip, and Internet discovery checks up to four peers concurrently with two entries per public IPv4 /24.

The optional Grin integration completed a Mainnet PIBD sync from the proofs at 4,149,903, accepted new blocks and reopened the database without the point settings. The test used variant 3 on Linux and verified range proofs directly in Grin.

[Guide](GUIDE-0.4.7.md#english) · [Test log (Russian)](TEST-0.4.7-RU.md) · [Mainnet PIBD report](PIBD-0.4.7.md) · [Protocol](NODE-INPUTS-0.4.7.md)

## Point Maker 0.4.6 · Proof verification and peer selection

[Release 0.4.6](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.6) · [Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-SHA256SUMS.txt)

**Upgrading from 0.4.5?** Extract the full kit into a new folder on each computer. Use the migrated base included in the kit. Regenerate any extensions above 4,149,868 from that base.

The node now requires migrated header and kernel history proofs from Mainnet height 4,149,868. The kit contains the migrated base, both public legacy inputs and the sources for all pinned programs. [Rebuild the pinned guests](../node-guests/README.md).

Click **Update and share** on two computers. LAN discovery works by default. Internet mode asks before announcing a public endpoint on Mainline DHT. Inbound TCP 19451 is required for public serving. **Get from peer** verifies all four files and saves them separately. The optional sign-in checkbox opens the visible node window. It is disabled by default.

[Guide](GUIDE-0.4.6.md#english) · [Tests](TEST-0.4.6-RU.md) · [Protocol](NODE-INPUTS-0.4.6.md)

## Point Maker 0.4.4 · Incremental M6

[Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-Linux-x64.tar.gz) · [Source](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-source.zip) · [Proofs and logs](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-evidence.zip) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-SHA256SUMS.txt)

On an RTX 4070 one daily update is projected to take **2 h 37 min to 3 h 28 min**, about **11–15% of the day** including network time. A full daily update has yet to be timed. [Estimates and comparison with 0.4.3](ESTIMATES-0.4.4.md#english)

Click **Update and share** and give recipients your address. The default is LAN. There is no autostart or automatic address announcement.

Experimental build. Verify old bitmap removals and the appended suffix in a recursive receipt. GSZKR v2 serves the updated set. GrinSight v1 continues to receive the last compatible set. [Guide](GUIDE-0.4.4.md#english) · [Tests](TEST-0.4.4-RU.md) · [Proof format](transition/README.md)

## Manual modes retained from 0.4.2

This is an unsigned experimental test kit. Choose **Headers**, **Kernels** or
**Both** in the Windows or Linux application. Data and workers stay next to
the launcher. See [START.txt](START.txt) for a one-block test.

| Scope | Built-in base | Output | What is checked |
|---|---:|---|---|
| headers | 4,134,220 | .gspoint | History proof, fresh node start and optional next header |
| kernels | 62 | .gskpoint | Kernel signatures, sum of excesses, kernel MMR root and size against the sample header |
| headers+kernels | 62 | Both files with one stem | Both receipts and the same endpoint, followed by the header-based node check |

## Combined absolute heights

In 1 + 2 click Height. The app shows the median reported Mainnet height
minus 5,100. At least three distinct peer IPs must report similar heights.
Click Height again to refresh the estimate. Check the input before starting.
Enter your own absolute target or use the presets.

At one minute per block, 5,100 blocks are about 85 hours. The normal PIBD
snapshot trails the body tip by 2,880–3,599 blocks. This leaves about 1,500
or more additional blocks for rounding and reorgs. It is a suggested margin.
It cannot guarantee finality or snapshot availability. Peer reports cannot
replace cryptographic verification.

The app compares peer headers through height 256 with the bundled reference.
Above that, it requests full blocks from archival peers, extracts kernels,
verifies signatures and checks MMR size and root at every header. DNS and
outbound TCP 3414 are required. Peers see your IP. Reports contain peer
addresses and traffic. Share the two points without logs for privacy.
Above 256 a standalone offline kernel proof does not establish a height.
Select Both with the matching .gspoint and .gskpoint for header binding.

Millions of blocks can take many months. The target stays fixed during a run.
In Height mode a pair is checkpointed every 64 blocks. After an interruption,
use Choose point and Verify on resume-0.gspoint and resume-1.gspoint if present
in GSZKR-resume-*. Keep each .gskpoint alongside its .gspoint. Resume from
the highest valid pair and enter your target again. Ignore partial next.* files.

The worker takes one verified pair at a time. It caps proving steps at 64
headers and kernel leaves at 64 signatures. The UI confirms long targets.
Reopening an independent kernel point above the reference for extension
requires downloading the header chain from the end of the reference. This
can be expensive. Use a pair for fast resumption. Only combined mode binds
the M5 receipt to a verified M4 history proof. The two files
remain independent. Point Check starts from the header point only, after the
host checks the kernel point. Neither mode tests full state sync, UTXO
balance or range proofs. No wallet or keys are required.

## Recheck any mode offline

Select Headers, Kernels or Both and press **Verify**. Headers accepts a .gsz or .gspoint. Both modes with headers also check offline node startup with zero peers at the proven height. The node closes after verification. For your own pair select its
.gspoint with the matching .gskpoint in the same folder. For a second check
use runtime/verify-kernels (Windows .exe) on the .gskpoint and runtime/verify
on the .gspoint. The standalone M5 verifier verifies the proof and peaks.
It needs an external header to establish the network and endpoint.

## Verify a history point

Open [VERIFY.html](VERIFY.html) locally for the bilingual test guide and optional
offline file comparison. No external script, font or network request is needed.
The page compares the point, its run log and reference fields. Follow the
separate M4 verification and node replay steps even if the fields match.
Include VERIFY.html next to START.txt in both distributions.

## Use the package

On Windows unpack the whole ZIP and run GSZKR-Point-Maker.exe. On a Linux desktop
extract the .tar.gz and run ./GSZKR-Point-Maker. Windows uses .NET Framework 4.8.
The desktop Linux launcher needs GTK 3. The Linux CLI can run directly via
./runtime/point-driver on a headless machine. Linux was tested on Debian 13
x86-64 via WSL 2. CUDA needs an NVIDIA driver and an sm_89 GPU. Auto chooses
CPU if it cannot detect a matching device. Linux uses nvidia-smi for detection.
Use +1 for the CPU test. From genesis starts at height 62 for headers or height 1 for kernels alone.

## Command line

Capture stdout as JSON lines. Use an explicit local output folder.
In combined mode, replace COUNT with --height=N for an absolute target.
Use tip to query peers without generating a proof. Long-run JSON reports
retain the plan, latest checkpoint and last step. Redirect stdout to retain
all steps. The archive event counts block-request traffic separately.

```text
./GSZKR-Point-Maker --json points tip cpu local --scope=headers+kernels
./GSZKR-Point-Maker --json points --height=63 auto live --scope=headers+kernels
GSZKR-Point-Maker.exe --json points --height=63 auto live --scope=headers+kernels
```

Run python test_height.py PACKAGE_DIRECTORY --network for height validation.
For the optional archive test, set GSZKR_HEADER_VECTOR to an absolute path to
M2-programs/vectors-source/first-4100-headers.bin and run
`cargo test --release --locked mainnet_archive_samples -- --ignored --nocapture`.

```text
GSZKR-Point-Maker.exe --json points 1 cpu live
GSZKR-Point-Maker.exe --json points 62 auto live --genesis
./GSZKR-Point-Maker --json points 1 cpu live
./runtime/point-driver --json points 62 cuda live --genesis
./runtime/point-driver --json points 1 auto live points/GrinSight-Mainnet-62.gspoint
```

The optional flag after live/local is --scope=headers, --scope=kernels
or --scope=headers+kernels. Omission selects headers. Use local with
kernels. Replace COUNT with check and use local for offline verification
of headers, kernels or a pair. Example commands for Linux and Windows follow.

```text
./GSZKR-Point-Maker --json points check cpu local --scope=headers
./GSZKR-Point-Maker --json points 1 auto local --scope=kernels --genesis
./GSZKR-Point-Maker --json points 1 auto live --scope=headers+kernels
./GSZKR-Point-Maker --json points check cpu local --scope=headers+kernels points/GrinSight-Mainnet-63.gspoint
GSZKR-Point-Maker.exe --json points 1 auto local --scope=kernels
GSZKR-Point-Maker.exe --json points 1 auto live --scope=headers+kernels
GSZKR-Point-Maker.exe --json points check cpu local --scope=kernels
```

Run python test_kernels.py PACKAGE_DIRECTORY to repeat the offline acceptance
and rejection tests. No proof generation is involved.

For the original header scope, COUNT ranges from 1 to 64 in extension mode. A custom full point can be a
.gsz or .gspoint file. For --genesis use HEIGHT 62, 64, 80, 96, 128 or 256.
The local option instead of live omits the successor check. Every calculation
needs DNS and outbound TCP 3414. The process uses peers for header ranges,
checks height, hash links and MMR roots, then proves the range. It does not
establish consensus among multiple peers or sync the body chain.
Codes 0, 1, 2 and 3 mean success, error, unconfirmed successor and cancellation.
A saved point remains on disk even if the last network step fails.

## Traffic in the headers event

The peer field is the observed remote IP and port of the selected TCP connection.
The first and last heights are inclusive. The checked range always comes from
one connection. The field bytes is the locally framed proof input, including
two length bytes per header. traffic.header_bytes counts only selected raw
headers. traffic.received_bytes, sent_bytes and total_bytes cover the selected
connection. all_received_bytes, all_sent_bytes and all_bytes add up traffic
across all download connections. Each element of traffic.connections records
one connection, including repeated endpoints. Exactly one is marked selected.
When complete is false, all_* are lower bounds. Counters record successful
socket reads and writes, including protocol frames, handshake, pings and
surplus replies. They exclude DNS, TCP/IP overhead, unread kernel buffers and
the independent Point Check session. These observations are local diagnostics
in the JSON report. They are outside the proof and identify no authenticated
party. Distribute the .gspoint by itself to leave the peer addresses private.

Run cargo test --release --locked to check partial I/O and competing connections.

## Layout and trust

- runtime contains the platform-specific workers, verifier and checker.
- data contains history and kernel points, the early Mainnet sample and four pinned guest programs.
  The genesis header and its initial state are constants in the proving worker.
  From genesis starts with no prior receipt.
- The root launcher checks SHA-256 pins before use. Linux checks the driver
  first, then the driver checks the workers and selected inputs. A checksum
  mismatch indicates a damaged or mismatched package. These are unsigned test
  binaries. Do not mix files from separate releases.
- Proving uses temporary directories. Header runs use a fresh Grin node. The node checks
  H before peering, then accepts H+1 only if prev_hash and prev_root match.
  There is no wallet, seed, signing key or transaction support.
- src/history.rs implements the M3 wire model and guest inputs. src/peers.rs
  uses the Mainnet protocol with bounded frames, deadlines and competing
  peers. src/main.rs verifies the original receipt and context, computes a
  leaf for each new range, and joins the two real child receipts with the
  pinned history image. All 112 boundary bytes must agree. Verification uses
  succinct receipts with development mode disabled and an independent M4
  process before the file is saved. Point Check opens the resulting bytes.
- On Windows the Rust worker calls LocalProver in process. The native CUDA
  build enables RISC Zero's rv32im, ZKP and recursion CUDA code. The separate
  Groth16 conversion and GPU Keccak coprocessor are not required by these
  guests. The Linux worker uses the matching original r0vm executables.
- The tag and base revision of GSZKR used as inputs are generators-0.1.0 and
  4347408c5ddc4e5a42f4a48a16ec4b7eadcfa4ca. The guest programs are unchanged.
  SHA-256 of the generators tar.gz is
  c7b8bc9e8ab8dfdfe33ad5800d623d7e8f37c2c1c6d280b95d4f1fa8a4d49d57.

## Rebuild

Use Python 3.10+ to assemble the offline inputs. In the commands below, node-data is either a copy of data/node from a complete 0.4.6 kit or the original Mainnet-4149868 directory with rangeproofs.dump and m6-work. The repository includes the seed and pinned guest programs. The two large public sidecars stay in the application packages. The build script checks their SHA-256 digests. See [input provenance](NODE-INPUTS-0.4.6.md). After assembly run the worker with --node inventory. The launchers do not require Python at runtime.

The source archive includes the patched Point Check source in dependencies/GSZKR-Point-Check-source.zip. From a checkout, recreate it with `python integration/point-check/prepare.py PATH_TO_045_POINT_CHECK_SOURCE_ZIP dependencies`. The original nested ZIP is in the 0.4.5 source archive. Keep the sibling M4, M5, M6 and Point Maker source trees together. Rebuild all tools and regenerate launcher pins after any change. See [guest reproduction](../node-guests/README.md).

Windows build machines need Rust stable MSVC x64, VS 2022 x64 C++ tools,
Windows SDK, .NET Framework 4.8, clang-cl and CUDA Toolkit 12.9. Open a VS
x64 developer PowerShell. For publication, use a neutral source path outside
your personal profile. CUDA can embed absolute source paths in diagnostic
messages. The Windows build remaps the profile path in Rust when custom
Rust flags are absent. Inspect the built files before distribution. Pass the directory containing the app-local MSVC
runtime DLLs as CrtDir. For example from the source archive root run

```powershell
Expand-Archive .\dependencies\GSZKR-Point-Check-source.zip .\node-source
.\node-source\point-check\build.ps1 -BuildDir .\check-target
.\point-maker-win\build-native.ps1 -PointCheck .\check-target\release\GSZKR-Point-Check.exe -BuildDir .\windows -NodeData .\node-data -CrtDir "$env:VCToolsRedistDir\x64\Microsoft.VC143.CRT"
```

The checked-in Point Check pin identifies the tested Windows build. A local build with a different SDK or linker may produce a different executable hash. After independently verifying your own rebuild, set the Point Check SHA-256 in build.ps1 to that local value. Keep the hash check enabled.

Only build.ps1 is needed to recompile the WPF interface from an intact runtime
and data folder. It pins their digests in the UI. Add -QA for the separate
test renderer. Never distribute PointMakerQA.exe.

Linux builds require the GNU C toolchain, pkg-config, GTK 3 development
headers, Rust stable, system development libraries used by Grin, and the
[GSZKR generators](https://github.com/DanilaGrinRus/GSZKR/releases/tag/generators-0.1.0)
archive. Use the unmodified generators tarball. Run from the source root
with CARGO_TARGET_DIR unset.

```sh
unzip dependencies/GSZKR-Point-Check-source.zip -d node-source
bash point-maker-win/linux/build.sh linux-out GSZKR-generators-0.1.0-linux-x64.tar.gz node-source node-data
```

For redistribution use a neutral source tree for all CUDA inputs. The exact unmodified registry source of
risc0-circuit-recursion-sys 4.1.0 can be copied to a neutral folder next to
point-maker-win. In the GPU build copy only, add the following entry under
[patch.crates-io] and refresh the lock file offline before the locked build.
This keeps the Cargo home path out of the CUDA source diagnostics.

```toml
risc0-circuit-recursion-sys = { path = "../risc0-circuit-recursion-sys-4.1.0" }
```


The original kernel_batch.elf (SHA-256
6a4a40da373a67e0cf1aeb303cd2796422c00235d0c03ecd2ba1fb523fe4da03) already
contains the original builder's path. It is the pinned program from GSZKR
commit 4347408. Do not edit the ELF or substitute a different image.

The build scripts produce the application and data files. Include the
corresponding START.txt and license notices when making a distribution.
For a consistency check of a completed live run, python -B
point-maker-win/test_result.py FILE.gspoint.json reads the separate M2/M3 test
vectors in this source package. Python is only used in this optional test.

## Local dependency changes

The vendor folder contains copies of the selected Cargo crates with Windows
portability changes. They use the package versions from the RISC Zero 3.1.0
lockfile. Changes remove the Unix-only actor entry, quote Windows build paths
in generated Rust, adjust C++/CUDA compiler flags, replace the Unix uint alias
and fix NVIDIA host compilation of SPPARK. The proof checks, verifier parameters
and guest image IDs are unchanged. See VENDOR.patch for the source differences.
