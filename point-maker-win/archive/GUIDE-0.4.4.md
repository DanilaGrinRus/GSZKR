# GSZKR Point Maker 0.4.4 · Grin Mainnet

[English](#english) · [Журнал испытаний](../TEST-0.4.4-RU.md)

## Что изменилось в 0.4.4

При расходе старого выхода узел использует прежнее доказательство M6. Он доказывает переход карты неизрасходованных выходов и проверяет новые выходы. Повторно доказывать диапазон сумм у всех старых выходов не требуется. Правила M3, M5 и M5.1 сохранены. Полный узел и кошелёк по-прежнему самостоятельно проверяют выбранную ветвь, суммы, продолжение и принадлежность монет.

**Совместимость.** В окне есть две высоты. GSZKR v2 показывает самый свежий комплект для версии 0.4.4. Строка GrinSight v1 показывает последнюю совместимую высоту. Если она отстаёт, старый клиент не получит новую M6. Для этого нужна отдельная поддержка в GrinSight. Подменять старый файл .gsrpoint новым вручную нельзя.

## Запуск узла

После распаковки запустите программу и нажмите **«Обновлять и раздавать»**. При каждом запуске узел нужно включить вручную. Он проверяет последний полный комплект и отвечает на запросы по адресу, указанному в окне. Пока идёт расчёт, остаётся доступен предыдущий набор. После проверки нового комплекта узел переключает раздачу и через 10 минут снова проверяет цель. Закрытие окна узла останавливает работу. [Оценки времени для RTX 4070](../ESTIMATES-0.4.4.md)

1. Распакуйте архив полностью. Оставьте рядом с программой папки **data**, **runtime** и **licenses**. В Windows x64 откройте **GSZKR-Point-Maker.exe**. В Linux x64 запустите **./GSZKR-Point-Maker**. Для окна нужны .NET Framework 4.8 или GTK 3 соответственно.
2. Нажмите **«Обновлять и раздавать»** вверху. Никакие файлы выбирать не нужно. Поля ручного режима ниже не задают высоту узла. Действует только выбор вычислителя. Авто выбирает CUDA на устройстве 0 с compute capability 8.9, иначе CPU. На CPU расчёт может идти очень долго. Оставьте запас места для сохранённых поколений и кеша.
3. В окне появятся проверенная высота и адрес. Для получения всех четырёх новых файлов используйте команду receive на втором компьютере. В GrinSight с поддержкой GSZKR v1 включите приём и укажите этот адрес как источник, если версия позволяет ввести его вручную. В журнале отправителя появятся выдача каталога и отдельные передачи. Получатель решает, подходят ли ему высота и ветвь. Если у него уже есть эта пара, он может запросить только M6 или ничего.

**Локальная сеть** выбрана при каждом запуске программы. Узел слушает частный IPv4 на основном маршруте, TCP 19451. Допускаются адреса с теми же первыми тремя октетами. Если частного адреса нет, доступ остаётся на 127.0.0.1 только для этой машины. Виртуальная машина или VPN могут изменить выбор интерфейса.

**Интернет** включается до старта. В Windows нажмите LAN, в Linux поставьте галочку «Интернет». Тогда узел слушает все IPv4-интерфейсы. Любой достигший порта клиент может скачать публичные доказательства и расходовать ваш исходящий трафик. Для связи нужен доступный извне адрес или DNS и TCP 19451. Адрес 0.0.0.0 означает все интерфейсы и не годится для подключения. Программа не меняет брандмауэр, не пробрасывает порты, не обходит NAT и не регистрирует адрес в каталогах. Передайте адрес получателю самостоятельно. Не включайте этот режим в недоверенной сети без необходимости.

Для загрузки блоков нужны DNS и исходящие Grin P2P-соединения по TCP 3414. Пиры видят IP. Для входящих соединений GSZKR v1 и v2 используют отдельный порт, без шифрования. Это специализированный узел выдачи доказательств. Он не обслуживает обычные запросы блоков Grin, транзакции или кошельки. Ключи и профиль не требуются.

## Какие файлы обновляются

| Файл | Проверка | Передача |
|---|---|---|
| .gsz · M3 | История заголовков, PoW, контекст и корень истории. M4 повторно проверяет результат | Да |
| .gskpoint · M5 | Подписи ядер, сумма excess, размер и корень дерева ядер | Да |
| .gsk51 · M5.1 | История дерева ядер на цепочке заголовков, точная копия M5 внутри | GSZKR v2 и 0.4.3. В GrinSight v1 запроса нет |
| .gsrpoint · M6 | Rangeproofs выходов, неизрасходованных на выбранной высоте, корни PMMR и битовая карта | Новая M6 только по v2. По v1 выдаётся совместимое поколение |

Готовая база имеет высоту **4 149 868**. При старте программа проверяет доказательства RISC Zero по закреплённым идентификаторам программ, общий заголовок и сохранённое продолжение. Сначала она открывает раздачу последнего проверенного набора. Затем опрашивает Mainnet. Требуются минимум три разных IP и большинство ответов в пределах трёх блоков от медианы.

Цель узла совпадает с расчётом высоты архива GrinSight. Из медианы вычитаются 2 880 блоков, результат округляется вниз до кратного 720. Например, при вершине 4 152 989 цель равна 4 150 080. Ориентир «−5 100» остался в ручном режиме заголовков и ядер. Для M6 важна карта выходов на высоте архива, более старая карта её не доказывает. Медиана служит для планирования и сама по себе не подтверждает цепь. Проверка повторяется каждые десять минут после окончания прохода. Когда цель уже пройдена, расчёт пропускается.

Проход сохраняет M3, M5 и M5.1 шагами до 64 блоков. Снимок M6 обновляется по расходам и новым выходам, проверяются оба корня. При работе с M6 узел восстанавливает прежние деревья по локальному снимку, проверяет расход по старым позициям и доказывает добавленные записи. Для предыдущих выходов можно только снимать биты. Даже при таком обновлении долгая пауза может потребовать нескольких дней вычислений. Срок обновления не гарантирован. Проверенные части сохраняются для продолжения.

**Остановить** или закрытие окна прекращает расчёт и раздачу. При следующем нажатии программа проверит завершённые файлы и возобновит работу. Во время вычисления или при отказе сети сохраняется раздача предыдущего набора. При расхождении ветвей автоматической замены исходной базы нет.

**Открыть папку** ведёт в каталог узла. В Windows это `%LOCALAPPDATA%\GSZKR\Points\Node`, в Linux обычно `~/.local/share/GSZKR/Points/Node`. Каталоги с номером высоты содержат завершённые наборы. Сохраняйте рядом changes.bin и changes.sha256 для последующих обновлений. Лимит журнала изменений одного поколения составляет 512 МиБ. Автоматического удаления старых поколений нет. Сетевой сервер отдаёт только четыре проверенных доказательства из памяти. Файлы из work, m6 и .stage-* не раздаются.

Команда `--node preview N` загружает от 1 до 64 блоков от встроенной базы, пересчитывает изменения выходов и сверяет их с заголовком. Доказательства при этом не создаются. В Windows для режима узла на CUDA используется размер сегмента 2^19 тактов, чтобы снизить потребление видеопамяти. Для остальных режимов оставлено 2^20.

## Независимая проверка

* Сравните SHA-256 скачанного архива с контрольным файлом из доверенного источника. Контрольная сумма из того же архива помогает обнаружить повреждение при копировании. Сборка экспериментальная и без цифровой подписи.
* Сравните высоту и хеш с независимой синхронизированной нодой Grin. Сравните размер и корень дерева ядер, размер дерева выходов, корни выходов и rangeproofs. Для 4 149 901 значения приведены в журнале испытаний.
* На второй машине запросите каталог и файлы клиентом GSZKR. Приём байтов и проверка SHA-256 подтверждают передачу. Доказательства дополнительно должен проверить получатель. Пример такого клиента есть в исходниках, в test_node.py. Верификаторы GrinSight использовались отдельно при испытании.
* Встроенная проверка всех четырёх файлов выполняется командой ниже. Передайте путь к любому из четырёх файлов. Верификатор найдёт остальные по имени. VERIFY.html описывает прежние учебные режимы. Они используют другую версию M5 и не подходят для проверки сетевого набора.

### Получить весь набор на втором компьютере

В команде **receive** ниже замените 192.168.1.10 на IPv4 узла. Нужен запущенный узел 0.4.4 и **новое** имя папки. Клиент проверит каталог, размеры, SHA-256, четыре доказательства и их связь с заголовком. При отказе он не публикует недостающие файлы. Для повторной раздачи полученного комплекта передайте **serve** адрес и путь к файлу .gsz. Для сервера 0.4.3 используйте receive-v1. При явном запуске serve только с новым комплектом v2 совместимая высота v1 отсутствует. В режиме run предыдущий совместимый набор остаётся доступен. Работа по обновлению требует ещё и локального состояния. По сети оно не передаётся.

## English

Extract the archive, launch the app and click **Update and share** each time you start it. The node verifies the last complete set and serves it on request while proving. It switches to the new set after verification and checks the target again after ten minutes. Closing the node window stops the service. [RTX 4070 estimates](../ESTIMATES-0.4.4.md#english)

**New in 0.4.4.** M6 now proves that old live bits can only be cleared, then verifies new records with the original guest. The transition receipt uses its own pinned image. The app shows two heights. GSZKR v2 clients get the latest complete set. Current GrinSight and GSZKR 0.4.3 clients see the most recent compatible v1 set, which may be older. A GrinSight update is needed to consume v2. Do not manually replace v1 points. Branch selection, chain validation, sums and wallet scanning still apply.

Extract the whole archive. Open **GSZKR-Point-Maker.exe** on Windows x64 or **./GSZKR-Point-Maker** on Linux x64. Keep the data, runtime and licenses folders beside the launcher. Windows needs .NET Framework 4.8. The Linux GUI needs GTK 3. Click **Update and share**. The node uses its own Mainnet seed at **4,149,868** and the device selector. The old manual modes keep their sample points and original M5 image. Auto selects CUDA for device 0 with compute capability 8.9, otherwise CPU.

The default listener uses the private IPv4 on the default route, TCP 19451, and accepts only peers in the same /24. If unavailable, only this PC can connect. The optional **Internet** setting binds all IPv4 interfaces and exposes public proof downloads to anyone who can reach that port. Provide peers with your reachable IP or DNS name. The app does not configure inbound routing, traverse NAT or advertise itself automatically. Grin peers can see your IP. The proof service uses direct TCP without encryption. No wallet, private keys, wallet RPC or Grin block service are involved.

A compatible GrinSight client can request M3 (headers), M5 (kernel signatures and excess sum) and M6 (range proofs of unspent outputs) over GSZKR v1. GSZKR 0.4.3 and 0.4.4 support a separate request for M5.1 (kernel history, containing the exact M5). Four files must pass verification at the same boundary before the node switches to a new generation. Compare the header hash and PMMR fields with an independent full node. The receiver must verify all receipts and select the chain independently. A completed transfer alone does not activate a point.

The node polls after each ten-minute idle interval. The goal is the peer median minus 2,880 rounded down to a multiple of 720, matching the GrinSight archive calculation. Manual headers + kernels still suggest a 5,100-block margin. The previously verified set stays online during updates. The node checkpoints history every 64 blocks or less. The transition avoids reproving old range proofs. Long updates can still take days. Closing the status window stops the node. Restart to resume. Keep changes.bin and changes.sha256 with each generation. There is a 512 MiB cumulative change log limit. Old generations are retained.

Use `--node preview N` to fetch 1 to 64 blocks from the bundled base and check the output changes against the header without generating proofs. Windows CUDA node mode uses 2^19 cycles per segment to reduce GPU memory usage. The other modes keep 2^20.

## CLI

Windows PowerShell, from the package directory, using the CPU verifier and optional CUDA prover

```powershell
.\runtime\cpu.exe --node check .\data\node\base.gsz
.\runtime\cpu.exe --node inventory
.\runtime\cpu.exe --node preview 1
.\runtime\cpu.exe --node receive 192.168.1.10:19451 .\received
.\runtime\cpu.exe --node serve 127.0.0.1:19451
.\runtime\cuda.exe --node once cuda .\one-block - 4149869
.\runtime\cuda.exe --node run cuda .\node-state lan auto
```

Linux x64, from the package directory

```sh
./runtime/point-worker --node check data/node/base.gsz
./runtime/point-worker --node inventory
./runtime/point-worker --node preview 1
./runtime/point-worker --node receive 192.168.1.10:19451 ./received
./runtime/point-worker --node serve 127.0.0.1:19451
./runtime/point-worker --node once cuda ./one-block - 4149869
./runtime/point-worker --node run cuda ./node-state lan auto
```

For **receive** use a running GSZKR 0.4.4 node’s IP and a new folder. This downloads and checks all four public proofs, including the M5.1 extension. You can serve this set by passing its .gsz file to **serve**. Updating a set requires the separate local state. Use receive-v1 for GSZKR 0.4.3 sources. An explicit serve command for a v2-only set has no fallback. In run mode the most recent verified v1-compatible generation remains available. Run each example separately. Stop a continuous command with Ctrl+C. Use cpu instead of cuda for a CPU run, and cpu.exe on Windows. The optional argument after the serve address selects a local set by filename. The run command also accepts a specific IP:port instead of lan. An explicit address disables the /24 filter. Use 127.0.0.1 for private tests. CLI commands run the worker directly. Check the package hashes first. The node uses ordinary Mainnet peers for input, while the proof listener serves GSZKR v1 and v2. There is no fee, account or cloud prover requirement.
