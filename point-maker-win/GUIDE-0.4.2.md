# GSZKR Point Maker 0.4.2 · Grin Mainnet

[English](#english) · [Русский](#russian) · [GitHub Release](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.2)

## English

This unsigned experimental kit checks Grin Mainnet history. No wallet, seed or signing key is required. The temporary node checks headers. Full state sync, UTXO balance and range proofs are outside this test.

1. Download the **Windows x64 ZIP** (.NET Framework 4.8) or **Linux x64 tar.gz** (GTK 3). Compare the SHA-256 digest with the release checksum file. In PowerShell use `Get-FileHash .\GSZKR-Point-Maker-0.4.2-Windows-x64.zip`. On Linux use `sha256sum GSZKR-Point-Maker-0.4.2-Linux-x64.tar.gz`. A matching checksum confirms the downloaded bytes. This release has no developer signature.
2. Extract the entire package. Keep `data` and `runtime` next to `GSZKR-Point-Maker.exe` or `./GSZKR-Point-Maker`. Run the launcher and choose **1 + 2**. Keep **Extend a point** selected.
3. Click **Verify** to check the built-in pair offline. Expect a node start at **62** with **0 peers**. For a live test choose **+1**, enable the next-header check and click **Create both points**. Expect height **63** and acceptance of header **64**. Try only +1 on CPU. Proving can take many minutes.

### Replay the published test

Extract the separate evidence ZIP. In **1 + 2** use **Choose point** to open `GrinSight-Mainnet-257.gspoint` or `GrinSight-Mainnet-258.gspoint`. Keep the identically named `.gskpoint` beside it. **Verify** checks both proofs and the kernel MMR binding, then starts a temporary node at the selected height with zero peers. For header history alone use **1**. For a standalone kernel proof use **2**. A kernel proof alone does not establish the Mainnet height.

Open the bundled **VERIFY.html** locally. Select a `.gspoint` and its `.gspoint.json` together to check the log against the file. The log comparison is separate from proof verification. For an independent check use the M4 and M5 commands in that guide and compare against a synced Grin node. Check the header hash and kernel root at H. At H+1 compare `prev_hash` and `prev_root` with the hash and header MMR root at H.

### Custom height and resuming

**Height** in **1 + 2** asks Mainnet peers for their heights. The app requires at least three closely agreeing IPs and shows the median minus 5,100 blocks (about 85 hours). This places the suggested point before the usual PIBD snapshot, which trails the body tip by 2,880–3,599 blocks. The extra margin allows for reorgs. This estimate cannot guarantee finality or snapshot availability. Edit the field to choose a target above your base. **From genesis** needs at least 62 for a header point.

Above 256 the app requests blocks from archival peers, extracts kernels and checks signatures and the MMR against each header. Allow DNS and outbound TCP 3414. Peers see your IP. Logs include public peer addresses. A long history can take months. In Height mode the app keeps two alternating checkpoint pairs, updated every 64 blocks. After interruption open the output folder, find `GSZKR-resume-*`, verify the available `resume-0.gspoint` and `resume-1.gspoint` files and resume from the highest valid pair. Re-enter the target.

<a id="russian"></a>
## Русский

Это экспериментальная сборка без подписи. Для теста не нужны кошелёк, сид-фраза или ключи. Временная нода проверяет заголовки. Полная синхронизация состояния, баланс UTXO и доказательства диапазонов в тест не входят.

1. Скачайте **Windows x64 ZIP** (.NET Framework 4.8) или **Linux x64 tar.gz** (GTK 3). Сверьте SHA-256 с файлом контрольных сумм выпуска. В PowerShell выполните `Get-FileHash .\GSZKR-Point-Maker-0.4.2-Windows-x64.zip`, в Linux — `sha256sum GSZKR-Point-Maker-0.4.2-Linux-x64.tar.gz`. Совпадение суммы подтверждает целостность файла.
2. Распакуйте комплект целиком. Оставьте папки `data` и `runtime` рядом с программой. Запустите `GSZKR-Point-Maker.exe` или `./GSZKR-Point-Maker`. Выберите **«1 + 2» → «Продлить точку»**.
3. Нажмите **«Проверить»**. Встроенная пара должна пройти проверку без сети. Нода стартует на высоте **62** с **0 пиров**. Для сетевого теста выберите **+1**, включите проверку следующего заголовка и нажмите **«Создать обе точки»**. Ожидайте старт на **63** и приём заголовка **64**. На CPU начните с +1. Даже один блок может потребовать десятков минут.

### Как повторить опубликованный тест

Распакуйте отдельный архив evidence. В режиме **«1 + 2»** нажмите **«Своя точка»** и откройте `GrinSight-Mainnet-257.gspoint` или `GrinSight-Mainnet-258.gspoint`. Рядом оставьте одноимённый файл `.gskpoint`. Нажмите **«Проверить»**. Программа проверит оба доказательства, сверит корень и размер дерева ядер с заголовком и запустит временную ноду на выбранной высоте с нулём пиров. В режиме **«1»** доступны только заголовки, в **«2»** — ядра. Доказательство ядер само по себе не устанавливает высоту Mainnet.

Откройте **VERIFY.html** из комплекта. Выберите одновременно `.gspoint` и соответствующий `.gspoint.json`. Страница сверит файл с журналом. Отдельно проверьте доказательства командами M4 и M5 из инструкции. На независимой синхронизированной ноде Grin сравните хеш заголовка и корень дерева ядер на высоте H. В заголовке H+1 поля `prev_hash` и `prev_root` должны совпасть с хешем заголовка и корнем истории заголовков на H.

### Своя высота и продолжение

В режиме **«1 + 2»** нажмите **«Высота»**. Программа запросит данные у пиров и покажет медиану ответов за вычетом 5 100 блоков (примерно 85 часов). Нужны близкие ответы как минимум с трёх IP. Снимок PIBD обычно отстаёт от вершины цепи блоков на 2 880–3 599 блоков. Рекомендуемая точка предшествует снимку с дополнительным запасом на реорганизации. Финальность и доступность снимка не гарантированы. Введите свою цель выше исходной точки. Для заголовков с нуля нужна высота от 62.

После высоты 256 программа получает блоки у архивных пиров, извлекает ядра, проверяет подписи и сверяет дерево ядер с каждым заголовком. Нужны DNS и исходящий TCP 3414. Пиры видят ваш IP. Журналы содержат адреса публичных пиров. Большой расчёт может занять месяцы. При расчёте по высоте каждые 64 блока по очереди обновляется одна из двух промежуточных пар. После остановки откройте папку результатов и найдите `GSZKR-resume-*`. Проверьте доступные файлы `resume-0.gspoint` и `resume-1.gspoint`. Продолжайте с большей подтверждённой высоты, заново задав цель.
