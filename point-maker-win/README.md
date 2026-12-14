# GSZKR Point Maker 0.3.0

Windows x64 and Linux x86-64 packages are separate. The launcher, native worker,
M4 verifier, Point Check and data travel together. No runtime package manager,
download of executables or system Python is used. Peers supply the selected Grin
Mainnet headers and, when enabled, the successor after node start.

[Download binaries, checksums and test evidence](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.3.0) · [Full build source bundle](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.3.0/GSZKR-Point-Maker-0.3.0-source.zip)

## Verify a point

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
Use +1 for the CPU test. From genesis has a minimum of 62 headers.

## Command line

Capture stdout as JSON lines. Use an explicit local output folder.

```text
GSZKR-Point-Maker.exe --json points 1 cpu live
GSZKR-Point-Maker.exe --json points 62 auto live --genesis
./GSZKR-Point-Maker --json points 1 cpu live
./runtime/point-driver --json points 62 cuda live --genesis
./runtime/point-driver --json points 1 auto live points/GrinSight-Mainnet-62.gspoint
```

COUNT ranges from 1 to 64 in extension mode. A custom full point can be a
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
- data contains the sample proof and two immutable RISC Zero guest programs.
  The genesis header and its initial state are constants in the proving worker.
  No downloaded test ranges are embedded. From genesis omits the sample.
- The root launcher checks SHA-256 pins before use. Linux checks the driver
  first, then the driver checks the workers and selected inputs. A checksum
  mismatch indicates a damaged or mismatched package. These are unsigned test
  binaries. Do not mix files from separate releases.
- Runs use temporary work directories and a fresh Grin node. The node checks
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

Use the attached GSZKR-Point-Maker-0.3.0-source.zip for the rebuild instructions
below. If building from a repository checkout, extract the dependencies folder
from that same asset into the checkout root. GitHub's automatic source archives
do not include those release dependencies.

Build in a fresh shell. Keep the sibling M4-verifier folder and point-maker-win
folder together. The source ZIP includes the prior Point Check sources, including
its local Grin patch, in dependencies/GSZKR-Point-Check-source.zip.
The Point Check Windows binary is pinned by SHA-256. Its Windows rebuild
instructions are in that archive. Do not reuse a runtime manifest after a rebuild.

Windows build machines need Rust stable MSVC x64, VS 2022 x64 C++ tools,
Windows SDK, .NET Framework 4.8, clang-cl and CUDA Toolkit 12.9. Open a VS
x64 developer PowerShell. For publication, use a neutral source path outside
your personal profile. CUDA can embed absolute source paths in diagnostic
messages. The Windows build remaps the profile path in Rust when custom
Rust flags are absent. Inspect the built files before distribution. Pass the directory containing the app-local MSVC
runtime DLLs as CrtDir. For example from the source archive root run

```powershell
.\point-maker-win\build-native.ps1 -PointCheck .\dependencies\GSZKR-Point-Check.exe -BuildDir .\windows -CrtDir "$env:VCToolsRedistDir\x64\Microsoft.VC143.CRT"
```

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
bash point-maker-win/linux/build.sh linux-out GSZKR-generators-0.1.0-linux-x64.tar.gz node-source
```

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
