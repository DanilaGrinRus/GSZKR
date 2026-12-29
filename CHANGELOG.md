# GSZKR · Changelog / История изменений

[English](README.md) · [Русский](README.ru.md) · [Branch `versions`: one commit per version / Ветка `versions`: одна версия — один коммит](https://github.com/DanilaGrinRus/GSZKR/commits/versions)

The newest version comes first. The test point and the station are in the branch `station-3.2.0`, not in `main`. An earlier joint build of a node and a wallet has its own branch, [`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base).

Самая новая версия сверху. Тестовая точка и станция лежат в ветке `station-3.2.0`, а не в `main`. У прежней совместной сборки ноды и кошелька своя ветка, [`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base).

## GSZKR Station and Grin node 0.5.0T — test build for Linux, RISC Zero 3.2.0 · 2026-12-29

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/station-0.5.0T) · [station-0.5.0T](https://github.com/DanilaGrinRus/GSZKR/tree/station-0.5.0T) · [point-4169700 → station-0.5.0T](https://github.com/DanilaGrinRus/GSZKR/compare/point-4169700...station-0.5.0T) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/44ef7a241f54f391cbd95abede516d47e1aa353a)

<details><summary>Коммиты / Commits: 5</summary>

- [`958db0b6`](https://github.com/DanilaGrinRus/GSZKR/commit/958db0b69fb7) Test package 0.5.0T of the station and the node for Linux
- [`54c015e7`](https://github.com/DanilaGrinRus/GSZKR/commit/54c015e75795) Self-audit of the node: twelve fixes; a look at the point no longer counts as a broken transfer
- [`24b231e4`](https://github.com/DanilaGrinRus/GSZKR/commit/24b231e494bd) Node from a point: wait for a state whose next blocks can check the age of coinbases
- [`7198d47a`](https://github.com/DanilaGrinRus/GSZKR/commit/7198d47accf7) Station beside an own Grin node; the node serves the point behind the same limits; the prover ends with the station
- [`467c8f0f`](https://github.com/DanilaGrinRus/GSZKR/commit/467c8f0f49ab) Docs: the first real extension by a station, the point 4169700

</details>

## GSZKR point 4,169,700 with coin balance — test, RISC Zero 3.2.0 · 2026-12-29

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-4169700) · [point-4169700](https://github.com/DanilaGrinRus/GSZKR/tree/point-4169700) · [point-maker-0.4.9 → point-4169700](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.4.9...point-4169700) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/384653832b3ca3cea1f4d6bfaa224dbf52512a00)

<details><summary>Коммиты / Commits: 8</summary>

- [`b3bc01a2`](https://github.com/DanilaGrinRus/GSZKR/commit/b3bc01a28eee) Check a point with a coin balance; one proof can be made on another computer
- [`aa4dfe79`](https://github.com/DanilaGrinRus/GSZKR/commit/aa4dfe7998d2) Station: stop a prover that hangs, run the Metal trial only by hand
- [`3d712039`](https://github.com/DanilaGrinRus/GSZKR/commit/3d712039e87f) Station on a Mac: share the port of the local network, choose Metal, test it everywhere
- [`ab60fd7f`](https://github.com/DanilaGrinRus/GSZKR/commit/ab60fd7f0c44) Station: close idle peer connections, fix the package check, compiler settings for Windows
- [`93f4e74f`](https://github.com/DanilaGrinRus/GSZKR/commit/93f4e74f5a84) Station for Linux: service, installer, package, checked on Ubuntu 22.04
- [`4b65e0a2`](https://github.com/DanilaGrinRus/GSZKR/commit/4b65e0a2ba3d) Station: window for Linux, settings file, keep the test fixture next to the test
- [`67ee11ca`](https://github.com/DanilaGrinRus/GSZKR/commit/67ee11ca2442) Point station: test build on RISC Zero 3.2.0 with the coin balance, picks the card, replaceable provers, limits for the open internet
- [`a512c0fc`](https://github.com/DanilaGrinRus/GSZKR/commit/a512c0fc6b08) Docs: point station and RISC Zero 3.2.0 measurements by card (test build)

</details>

## GSZKR Point Maker 0.4.9 — blocks from the future, damaged proofs and endless retries · 2026-12-28

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.9) · [point-maker-0.4.9](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.4.9) · [point-maker-0.4.8 → point-maker-0.4.9](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.4.8...point-maker-0.4.9) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/06999470dbb82aa08f078df4c70519d1f858e2bd)

<details><summary>Коммиты / Commits: 6</summary>

- [`238d5c6b`](https://github.com/DanilaGrinRus/GSZKR/commit/238d5c6bc173) Point Maker 0.4.9: guide, test log and links
- [`8f5a5092`](https://github.com/DanilaGrinRus/GSZKR/commit/8f5a50928c2d) Point Maker 0.4.9: pin the rebuilt Point Check
- [`b41f93e1`](https://github.com/DanilaGrinRus/GSZKR/commit/b41f93e1477d) Point Maker 0.4.9: version numbers
- [`d13c9959`](https://github.com/DanilaGrinRus/GSZKR/commit/d13c99599a44) Refuse blocks from the future, survive damaged receipts, unblock retries, protect the first node start (#4)
- [`b648e1fd`](https://github.com/DanilaGrinRus/GSZKR/commit/b648e1fdd830) Grin variant 3: keep a seeded kernel MMR and stop serving state it lacks
- [`1e29a99e`](https://github.com/DanilaGrinRus/GSZKR/commit/1e29a99e2354) New front page, guides of earlier versions moved to an archive

</details>

## GSZKR Point Maker 0.4.8 — PMMR boundary hashes for older M6 checkpoints · 2026-12-18

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.8) · [point-maker-0.4.8](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.4.8) · [point-maker-0.4.7 → point-maker-0.4.8](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.4.7...point-maker-0.4.8) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/8a9fd6fa3b7991aba99440b85ab054ee39d537fb)

- [`5f8f1fc1`](https://github.com/DanilaGrinRus/GSZKR/commit/5f8f1fc1224d) Publish the Point Maker 0.4.8 guide, release links and final test results
- [`8223333d`](https://github.com/DanilaGrinRus/GSZKR/commit/8223333d7dcb) Point Maker 0.4.8: serve PMMR boundary hashes for older M6 points

## GSZKR Point Maker 0.4.7 — Mainnet PIBD, verification and peer discovery · 2026-12-18

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.7) · [point-maker-0.4.7](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.4.7) · [point-maker-0.4.6 → point-maker-0.4.7](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.4.6...point-maker-0.4.7) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/53ba82e83792776512041b40863e4527ac33e87b)

<details><summary>Коммиты / Commits: 4</summary>

- [`9830cab0`](https://github.com/DanilaGrinRus/GSZKR/commit/9830cab055d0) Publish the Point Maker 0.4.7 test log and Mainnet PIBD results
- [`44b3f369`](https://github.com/DanilaGrinRus/GSZKR/commit/44b3f369e74c) Grin variant 3: convert the M5 excess sum before PIBD validation
- [`c450e58c`](https://github.com/DanilaGrinRus/GSZKR/commit/c450e58c70f0) Point Maker 0.4.7: fix tip handling, receipt checks and peer discovery
- [`6e529b8c`](https://github.com/DanilaGrinRus/GSZKR/commit/6e529b8cc578) Link the Point Maker 0.4.6 release and explain how to upgrade from 0.4.5

</details>

## GSZKR Point Maker 0.4.6 — Mainnet proof migration and peer verification · 2026-12-18

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.6) · [point-maker-0.4.6](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.4.6) · [point-maker-0.4.5 → point-maker-0.4.6](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.4.5...point-maker-0.4.6) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/783c6aa053b830fd248f6ae8a8dd6ae73757a39b)

<details><summary>Коммиты / Commits: 5</summary>

- [`f188a2e8`](https://github.com/DanilaGrinRus/GSZKR/commit/f188a2e886db) Document cutover compatibility and the 35-block cross-platform Mainnet trial
- [`7befc962`](https://github.com/DanilaGrinRus/GSZKR/commit/7befc962b8d3) Migrate M2 and M5.1 at Mainnet 4149868 by verified composition (GSZKR #2)
- [`acdf859f`](https://github.com/DanilaGrinRus/GSZKR/commit/acdf859fddd0) Document 0.4.6 acceptance, portable points, pruning and legacy wallet recovery
- [`3388f6d5`](https://github.com/DanilaGrinRus/GSZKR/commit/3388f6d5c6ad) Build Point Check from patched source and ship the 0.4.6 Windows and Linux launchers
- [`92c58094`](https://github.com/DanilaGrinRus/GSZKR/commit/92c58094a74a) Verify succinct receipts and peer continuations, reproduce Mainnet guests (GSZKR #2)

</details>

## GSZKR Point Maker 0.4.5 — Automatic peer discovery for Grin Mainnet · 2026-12-16

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.5) · [point-maker-0.4.5](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.4.5) · [point-maker-0.4.4 → point-maker-0.4.5](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.4.4...point-maker-0.4.5) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/7638c36974738cb72efb53e262b70d36f1a4cecd)

- [`1cdb3ed7`](https://github.com/DanilaGrinRus/GSZKR/commit/1cdb3ed77ae0) Point Maker 0.4.5: discover proof nodes and optionally start at desktop sign-in

## GSZKR Point Maker 0.4.4 — Incremental M6 for Grin Mainnet · 2026-12-16

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.4) · [point-maker-0.4.4](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.4.4) · [point-maker-0.4.3 → point-maker-0.4.4](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.4.3...point-maker-0.4.4) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/9fe3a0f3f3dbd02121ea27fb9ecd3abd57357463)

- [`656db8d0`](https://github.com/DanilaGrinRus/GSZKR/commit/656db8d025c5) Publish Point Maker 0.4.4 timing scenarios and explain how sharing starts
- [`85597a43`](https://github.com/DanilaGrinRus/GSZKR/commit/85597a432957) Point Maker 0.4.4: prove M6 bitmap changes and reuse verified range proofs

## GSZKR Point Maker 0.4.3 — Grin Mainnet proof node · 2026-12-16

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.3) · [point-maker-0.4.3](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.4.3) · [point-maker-0.4.2 → point-maker-0.4.3](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.4.2...point-maker-0.4.3) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/488c0a0d611f6d4a5954033c71ac50d1ad28a4bd)

- [`80a251ab`](https://github.com/DanilaGrinRus/GSZKR/commit/80a251abd112) Document 0.4.3 downloads and separate measured timings from M6 estimates
- [`69f370ee`](https://github.com/DanilaGrinRus/GSZKR/commit/69f370eec9d4) Point Maker 0.4.3: update and serve verified Mainnet proof sets

## GSZKR Point Maker 0.4.2 — Grin Mainnet · 2026-12-14

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.2) · [point-maker-0.4.2](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.4.2) · [point-maker-0.3.0 → point-maker-0.4.2](https://github.com/DanilaGrinRus/GSZKR/compare/point-maker-0.3.0...point-maker-0.4.2) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/25803b77fbaf2572bf665a5a1344a773eff9af26)

- [`8910539d`](https://github.com/DanilaGrinRus/GSZKR/commit/8910539d5508) Release GSZKR Point Maker 0.4.2 for Windows and Linux

## GSZKR Point Maker 0.3.0 — Grin Mainnet · 2026-12-14

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.3.0) · [point-maker-0.3.0](https://github.com/DanilaGrinRus/GSZKR/tree/point-maker-0.3.0) · [generators-0.1.0 → point-maker-0.3.0](https://github.com/DanilaGrinRus/GSZKR/compare/generators-0.1.0...point-maker-0.3.0) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/67bbacc6dd5724b78023204a31412e71e5bb4e11)

<details><summary>Коммиты / Commits: 8</summary>

- [`f0762b0e`](https://github.com/DanilaGrinRus/GSZKR/commit/f0762b0e2ccf) Ship GSZKR Point Maker 0.3.0 for Windows and Linux
- [`d498a523`](https://github.com/DanilaGrinRus/GSZKR/commit/d498a52340fd) Vendor RISC Zero and SPPARK crates for the native Windows prover
- [`4347408c`](https://github.com/DanilaGrinRus/GSZKR/commit/4347408c5ddc) Check 2 in the wallet: SHOULD, and in wallet-base still an example patch
- [`99396236`](https://github.com/DanilaGrinRus/GSZKR/commit/9939623634f3) generators/check-point.sh: the three checks of a point before it is published
- [`3f30f4b6`](https://github.com/DanilaGrinRus/GSZKR/commit/3f30f4b6619c) RFC: same text as grin-rfcs#96 (threat model extended)
- [`1e2a9048`](https://github.com/DanilaGrinRus/GSZKR/commit/1e2a9048c236) RFC: same text as grin-rfcs#96 (6-month estimate covers headers and kernels)
- [`1cc8dcf6`](https://github.com/DanilaGrinRus/GSZKR/commit/1cc8dcf6b8d7) RFC: same text as grin-rfcs#96 after its update of 11 December
- [`dc06751c`](https://github.com/DanilaGrinRus/GSZKR/commit/dc06751c0e26) M5 README: after build.sh, put the pinned programs back

</details>

## GSZKR generators 0.1.0 · 2026-12-09

[Release / Выпуск](https://github.com/DanilaGrinRus/GSZKR/releases/tag/generators-0.1.0) · [generators-0.1.0](https://github.com/DanilaGrinRus/GSZKR/tree/generators-0.1.0) · [одним коммитом / in one commit](https://github.com/DanilaGrinRus/GSZKR/commit/3e7e8fae494fd4b17db7bfb275f52427808561ce)

<details><summary>Коммиты / Commits: 9</summary>

- [`3f96365a`](https://github.com/DanilaGrinRus/GSZKR/commit/3f96365a2c33) generators: tested on an RTX 4070, the release archive described
- [`77a0093e`](https://github.com/DanilaGrinRus/GSZKR/commit/77a0093e1fd3) generators/: the three point generators in one place; the kernel programs fixed as files
- [`95aa768e`](https://github.com/DanilaGrinRus/GSZKR/commit/95aa768ec0b3) Docs: the node and the wallet are in the branch wallet-base; M5, M6 and integration rows brought up to date
- [`5ae5f6db`](https://github.com/DanilaGrinRus/GSZKR/commit/5ae5f6db5cb8) M5: a node's kernel dump checked against its header, a receipt in resumable steps
- [`008dff69`](https://github.com/DanilaGrinRus/GSZKR/commit/008dff690e90) M6: point file for a node (receipt, output peaks, bitmap of unspent leaves)
- [`87d1f2c6`](https://github.com/DanilaGrinRus/GSZKR/commit/87d1f2c6c81f) M6: a node's dump checked against its header, real batches measured, resumable run
- [`cc676ab5`](https://github.com/DanilaGrinRus/GSZKR/commit/cc676ab53e21) M6 (experiment): a third receipt, for range proofs
- [`5dd18f1f`](https://github.com/DanilaGrinRus/GSZKR/commit/5dd18f1f5079) Three variants: kernel receipt experiment, Grin node patches, build and run scripts
- [`540baa17`](https://github.com/DanilaGrinRus/GSZKR/commit/540baa178105) ZK proof of the Grin header history: programs, prover, verifier

</details>
