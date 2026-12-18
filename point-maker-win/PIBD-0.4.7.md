# GSZKR Point Maker 0.4.7 · Grin Mainnet PIBD

[По-русски](#результат-на-mainnet) · 18 December 2026 UTC · local, unsigned

## Result on Mainnet

Grin 5.5.2 at `b8904f956b9f93711180f1a1ba10a3003382cb72`, Linux x86-64 under WSL 2, release build with `history-point`, patches 0001 through 0003 and the local 0.4.7 verifiers. Each sync attempt started in a separate empty directory with the same Mainnet header and kernel receipts at 4,149,903. The node used outbound Grin connections and loopback listeners. No wallet was involved.

**First run (pi1).** The candidate at `c450e58` reached final PIBD state validation, then failed the kernel sum check and started another download. I stopped it. The M5 journal encodes the aggregate excess as a compressed SEC1 public key. Copying its 33 bytes into a Grin commitment produced `InvalidCommit`. The failure was in the optional variant 3 integration.

**Correction.** Patch 0003 parses the key and uses Grin's `Commitment::from_pubkey` to convert the same curve point, including when restoring the seed. A neutral sum or an odd number of kernels selects normal kernel download with the verified receipt. No receipt or guest change was necessary. The balance checks still include supply and the total kernel offset.

| Corrected run (pi3) | Observation |
|---|---|
| Initial state | Header floor 4,149,842. Endpoint 4,149,903. The kernel receipt covers 6,487,110 signatures. |
| Archive target | 4,152,240 · `0001b635b9c6e633818277537e9b5d2170a319dd9ab420580e2238df5c16a7df` |
| Distinct segments requested | 19 bitmap, 4,613 output, 4,613 range proof and 2 kernel segments (3,167 and 3,168). Three kernel requests including one repeat. |
| State validation | Kernel roots over 2,337 headers, all three MMRs, total kernel sums, 354,998 range proofs, and 2,564 further kernel signatures through kernel 6,489,674. |
| Timing | 13 min 03 s for segment download. 15 min 56 s from PIBD start through validation. First sampled fully synced body tip 18 min 48 s after launch. |
| Chain tip | 4,155,654 with 8 of 8 peer heights matching. The node accepted blocks 4,155,655 and 4,155,656 in sequence. |
| Recorded body hash at 4,155,656 | `0000ab6a8fd22fb8d0491e635cfcfc1aae568efb79dd76caf31465961ec9fbdc` |
| Second validation | Grin owner API `validate_chain(false)` returned success at 4,155,656 in 160.473 s. Grin checked 355,304 range proofs and 6,245 signatures beyond the receipt. |
| Reopen (pi2) | Same binary and database without the three point options. The body tip was 4,155,657 before connecting to any peer. All eight peers then matched at `no_sync`. All recorded anchor and successor hashes matched. The seed and marker checksums were unchanged. |

One PIBD start and one completion on the corrected run. No restart, abort or txhashset ZIP fallback. Disk usage after restart was about 687 MiB for chain_data, including about 1.1 MiB for the kernel directory (Linux `du -sh`). The log shows repeated segment requests and ignored unsolicited replies. Both the initial and reopened nodes advertised `PEER_LIST | TX_KERNEL_HASH | PIBD_HIST | PIHD_HIST`. The four history service flags discussed in the review were absent. Grin still sets its legacy PIBD_HIST bit.

**Separate header check.** The first pass obtained two replies. After the test node stopped, the retry obtained the third. mainnet.grin-coffee.com, main.seed.grin.raubritter.org, main-seed.grin.money returned byte-identical sequences of 5,753 headers from three IPv4 /24s. M4 validated each sequence from 4,149,903 to 4,155,656. The final hash and cumulative work (2,381,321,294,823,647) matched the Grin body tip. SHA-256 of the length-prefixed stream is `9ca58f5dadca0031d48a22db1d87f02975766f4effb1a656eca85611d195e088`. This is agreement between observed sources, without any assumption about operator independence.

## Additional checks and reproduction

* At 4,149,903 and 4,149,904 a separate Grin balance test used 354,185 and 354,186 public UTXO commitments reconstructed from the packaged dump and deltas. Both encodings of the SEC1 prefix were exercised. Direct copying failed in both cases. Conversion passed both. Removing one output from each in-memory test vector failed as expected.
* All 22 Grin chain library tests and the capability test passed with and without the feature. With it enabled, the integration tests checked start, rejection of mismatched receipts and reopen at 4,149,868, 4,149,903 and 4,149,904. The last case has 6,487,111 kernels and selected normal kernel download.
* Both packaged applications passed 16 repeat checks each, including transfers to and from 0.4.6 on loopback. A separate two-peer test exercised failover. Linux worker tests passed 19 cases with one optional network test skipped in this repeat.
* The one-header Linux CPU retry finished in 1,360.187 s after an earlier 850 s harness timeout. The point at 4,134,221 passed verification on Windows and Linux and the check node accepted header 4,134,222. This is separate from the Grin PIBD run.

For the network test, follow the Grin integration guide, variant 3, using the matching `.gsz` and `.gskpoint` from the 4149903 folder in a fresh data directory. Use `skip_proven_kernels = true`. Observe the archive selected by current peers, wait for `PIBD completed`, `no_sync` and a subsequent block. Request `validate_chain` with `[false]` through the local owner API. After a clean shutdown, remove the three added point settings and reopen that same directory. Heights, peers and time will vary. See the separate GSZKR-Point-Maker-0.4.7-PIBD-evidence.zip archive for the offline replay script, receipts, saved headers, test code, API observations and log excerpts.

The live run covers one seeded variant 3 Linux node, with Grin verifying the range proofs itself. It did not consume an M6 shortcut, replay every historical body from genesis, sync the odd-count path over the network, test a native Windows Grin node or advertise a public DHT service.

## Результат на Mainnet

В первом прогоне на `c450e58` Grin отклонил итоговую сумму ядер и перезапустил PIBD. В патче 0003 сумма M5 копировалась как готовый Pedersen commitment. Теперь узел разбирает сжатый публичный ключ SEC1 и преобразует его через `Commitment::from_pubkey`. Проверки эмиссии, суммы UTXO и суммарного смещения сохранены. На двух реальных наборах пересчёт прошёл. Если убрать один выход из каждого тестового вектора, Grin отклоняет оба результата.

Исправленный узел стартовал с пустой базы и пары точек на 4 149 903. До архивной высоты 4 152 240 ему понадобились два разных сегмента ядер. Он проверил все 354 998 доказательств диапазона и подписи 2 564 ядер сверх 6 487 110, покрытых квитанцией. PIBD завершился с одной попытки без перехода на ZIP. Повторные запросы отдельных сегментов были.

Через 18 мин 48 с высота узла 4 155 654 совпала с высотами всех восьми пиров. Следом узел принял блоки 4 155 655 и 4 155 656. На высоте 4 155 656 дополнительный вызов `validate_chain(false)` завершился успешно за 160,473 с. Три источника из разных /24 дали одинаковые 5 753 заголовка. Проверка M4 подтвердила хеш и накопленную работу до той же вершины. После штатной остановки узел открыл ту же базу без параметров точек, сохранил ограничения раздачи и показал высоту 4 155 657 ещё до подключения к пирам. Все восемь пиров подтвердили эту высоту. Повторный PIBD не потребовался. Каталог chain_data занял около 687 МиБ, из них ядра заняли около 1,1 МиБ.

Это один замер на Linux в WSL 2, с чётным числом ядер и обычной проверкой доказательств диапазонов в Grin. Для нечётного числа ядер проверены выбор режима, запуск и повторное открытие. Полный сетевой цикл этого варианта и нативной Windows-ноды не проводился. Время одного испытания не даёт оценки ускорения относительно обычной ноды. Повторная проверка архива сверяет квитанции, заголовки и согласованность журналов. Для воспроизведения загрузки состояния нужен отдельный сетевой запуск.
