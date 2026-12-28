# GSZKR Point Maker 0.4.9 · Grin Mainnet

[English](#english) · [Испытания](TEST-0.4.9-RU.md) · [Протокол](NODE-INPUTS-0.4.9.md)

## Что изменилось в 0.4.9

Исправлены ошибки, о которых сообщил [whiteblackman](https://github.com/DanilaGrinRus/GSZKR/issues/4). Доказательства, их программы и формат обмена прежние, пересчёт не нужен. Обновите обе стороны, если обмениваетесь точками.

* **Блоки из будущего.** Программа не принимает заголовки и точки с датой больше чем на 5 минут вперёд, как и нода Grin. **Если часы компьютера сильно отстают, верные блоки тоже будут отклонены:** программа напишет, что нужно проверить часы.
* **Испорченные файлы.** Повреждённое доказательство получает обычный отказ. Раньше проверяющая программа могла аварийно завершиться.
* **Узел больше не повторяет безнадёжный шаг.** Если выходы блоков не проходят проверку, готовые шаги переносятся в папку `rejected-work-1`, а отметка о такой ветке попадает в `refused.txt`. После ошибки видеокарты расчёт по-прежнему продолжается с сохранённого места.
* **Предел журнала 512 МиБ** проверяется до расчёта. Узел закончит точку на последнем блоке, который помещается, и сообщит об этом.

Проверка даты не заменяет сравнение с сетью: перед использованием точки сверьте высоту, хеш и работу со своей лучшей цепью.

**Обновление с 0.4.6–0.4.8.** Закройте старую программу, распакуйте комплект в новую папку, рабочую папку узла сохраните.

## Что появилось в 0.4.8

Узел, который сам обновляет точки, теперь может отдать короткий набор хешей для продолжения старой M6. Это помогает, если пир Grin свернул потраченные выходы по обе стороны границы в один хеш. Выгода зависит от границы и наличия данных. Для новых живых выходов по-прежнему нужны полные rangeproofs и их проверка.

Включите обычную раздачу и сохраните рабочий каталог с `changes.bin` и `changes.sha256`. Дополнительного порта и пересчёта старой истории нет. После проверки деревьев узел показывает доступный диапазон листьев PMMR. При передаче в журнале видны хеши границы и размер ответа в байтах, включая 39 байт служебных данных. У получателя только четырёх файлов по-прежнему работает раздача точек. Для раздачи хешей нужен ещё журнал создавшего их узла.

Для использования хешей кошельку требуется поддержка запроса 0x62 и локальная проверка по сегментам PIBD. Автоматического ускорения в старом клиенте нет. При отсутствии донора остаются архивные блоки, другая пригодная точка или разрешённая полная проверка. Исходная граница Mainnet остаётся на высоте 4 149 868. Поддержка годового интервала зависит от сохранённого журнала, ограниченного 512 МиБ.

При обновлении с 0.4.6, 0.4.7 или 0.4.8 сохраняются четыре файла точки, программы доказательства и формат обмена. Пересчёт не нужен. Распакуйте комплект в отдельную папку и закройте старую программу перед запуском новой. Сохраните рабочую папку узла с файлами changes.bin и changes.sha256 для продолжения собственной работы. В режиме Интернета проверяются до четырёх адресов одновременно. На одну публичную подсеть /24 выделяется до двух мест. На локальную сеть это ограничение не распространяется.

**Если у вас 0.4.5 или старее.** Для узла используйте новый комплект целиком на обеих машинах. Запускать пересчёт от первого блока не нужно. Программа хранит новые результаты в Node-4149868. Старая папка Node остаётся на диске. У CLI укажите отдельную пустую рабочую папку. Поиск узлов отделён от сети 0.4.5. В обозначениях v1 и v2 речь идёт о формате раздачи M6. Для обоих нужны новые идентификаторы M2 и M5.1. Клиент со старыми идентификаторами не сможет принять набор.

Высота перехода равна 4 149 868. Более позднюю точку 0.4.5 нельзя переименовать или перенести заменой ID. Запустите узел от новой комплектной базы, он докажет изменения после неё. Учебные примеры старой истории до перехода сохранены. В ручном режиме при пересечении границы программа проверяет отрезок до неё и сверяет все 112 байт состояния с перенесённой точкой. Полный комплект из четырёх файлов создаёт режим узла. [Порядок независимой проверки](NODE-INPUTS-0.4.9.md#cutover).

Автономные проверяющие программы поставляются рядом с worker. Для проверки файлов узла используйте runtime/verify для .gsz, runtime/verify-kernels для .gskpoint и runtime/verify-ranges для .gsrpoint. В Windows добавьте расширение .exe. Передайте программе полный путь к файлу. Для .gsk51 и общей проверки обязательна команда --node check из инструкции ниже. Сохранённый комплект нельзя автоматически считать лучшей цепью. Свойства и ограничения описаны в журнале испытаний.

## Найти узел и получить комплект

1. Полностью распакуйте архив. Сохраните рядом с программой папки data, runtime и licenses. Откройте GSZKR-Point-Maker.exe в Windows x64 с .NET Framework 4.8 или ./GSZKR-Point-Maker в Linux x64 с GTK 3.
2. На обоих компьютерах выберите одну сеть и нажмите **«Обновлять и раздавать»**. Для первого опыта подойдёт одна локальная сеть. Вручную вводить адрес не нужно. Проверка комплектных файлов и раздача начнутся до расчёта новых точек. Расчёт обновления использует выбранное устройство. Авто выбирает CUDA на совместимой NVIDIA sm_89, иначе CPU. На процессоре большое обновление может занять много времени.
3. В окне узла следите за счётчиком GSZKR. В журнале появятся адрес, высота v2 и совместимая высота v1. Ноль у v1 означает отсутствие старой версии. Доступность пира ещё не подтверждает его доказательства.
4. Нажмите **«Получить от пира»**. Узел перемешает источники и сначала попробует разные подсети. Заявленная работа и высота служат только для справки. Если один источник недоступен или комплект не проходит проверку, узел попробует следующего. На передачу отводится до 15 секунд на источник и до 90 секунд на все попытки. Четыре файла одной версии проверяются вместе. Откройте **«Открыть папку»** и найдите новый каталог Received-… . Он не заменяет локальный расчёт или данные кошелька. Данные для продления по сети не передаются.

**Остановить** или закрытие окна узла прекращает расчёт, раздачу и объявления. Проверенные шаги сохраняются. Во время расчёта доступен предыдущий полный комплект. Адрес ещё может оставаться в распределённом каталоге некоторое время после остановки. Другие клиенты перепроверяют его перед использованием.

## Как выбрать сеть

**LAN по умолчанию.** Программа рассылает короткое объявление раз в восемь секунд на 239.255.194.51, UDP 19452, с TTL 1. Используется частный IPv4 основного маршрута. Для обмена у компьютеров должны совпадать первые три части IPv4. В гостевой Wi-Fi сети изоляция клиентов или блокировка multicast может помешать поиску. Если частного IPv4 нет, узел доступен только на этом ПК. После подключения сети перезапустите узел. Обычное обновление от Grin Mainnet по-прежнему требует интернета, даже в режиме LAN.

**Интернет.** В Windows нажмите LAN для переключения, в Linux поставьте галочку «Интернет». При запуске подтвердите объявление публичного IP и TCP 19451 в Mainline DHT. Узел использует общую группу GSZKR Mainnet и слушает все IPv4-интерфейсы. Другие участники видят ваш IP и факт участия. Включайте режим только если согласны предоставить эти сведения и отдавать публичные файлы. Через DHT узлы узнают адреса, файлы передаются напрямую по TCP, без шифрования. В LAN этот каталог не используется. Старые версии GSZKR и GrinSight автоматически не появятся в списке. Их можно подключать по адресу, как раньше.

Для публичной раздачи нужен доступный извне TCP 19451. Для поиска необходимы DNS и UDP. Программа не меняет маршрутизатор или брандмауэр, не обходит NAT и не использует сервер-посредник для передачи файлов. За CGNAT можно получить комплект у доступного узла, но два недоступных извне компьютера не смогут установить прямое соединение. Успешное объявление не гарантирует входящую связь.

## Автозапуск

По умолчанию выключен. Сначала задайте режим сети и вычислитель, затем поставьте галочку **«Запускать узел при входе»**. Рядом отображаются сохранённые параметры. Для интернет-режима потребуется отдельное подтверждение. При следующем входе текущего пользователя откроется обычное окно обновления и раздачи. Нажимать кнопку повторно не нужно. Вход в графический сеанс обязателен.

Чтобы отключить автозапуск, снимите галочку. Для смены параметров снимите её, выберите другие и поставьте снова. Перед переносом или удалением папки также снимите галочку. Остановка текущего сеанса сохраняет настройку на следующий вход.

Windows использует ярлык GSZKR Point Maker.lnk в папке автозагрузки текущего пользователя. Linux использует запись GSZKR-Point-Maker.desktop в каталоге autostart внутри XDG_CONFIG_HOME, обычно ~/.config/autostart. Нужна среда с поддержкой XDG Autostart. При обнаружении чужой или изменённой записи с тем же именем приложение оставляет её без изменений.

## Какие файлы обновляются

| Файл | Проверка | Передача |
|---|---|---|
| .gsz · M3 | История заголовков, PoW, контекст и корень истории. M4 повторно проверяет результат | Да |
| .gskpoint · M5 | Подписи ядер, сумма excess, размер и корень дерева ядер | Да |
| .gsk51 · M5.1 | История дерева ядер на цепочке заголовков, точная копия M5 внутри | Клиент с поддержкой новых идентификаторов и запроса 0x51 |
| .gsrpoint · M6 | Rangeproofs выходов, неизрасходованных на выбранной высоте, корни PMMR и битовая карта | Новая M6 только по v2. По v1 выдаётся совместимое поколение |

Готовая база имеет высоту **4 149 868**. При старте программа проверяет доказательства RISC Zero по закреплённым идентификаторам программ, общий заголовок и сохранённое продолжение. Сначала она открывает раздачу последнего проверенного набора. Затем опрашивает Mainnet. Требуются минимум три разных IP и большинство ответов в пределах трёх блоков от медианы.

Цель узла совпадает с расчётом высоты архива GrinSight. Из медианы вычитаются 2 880 блоков, результат округляется вниз до кратного 720. Например, при вершине 4 152 989 цель равна 4 150 080. Ориентир «−5 100» остался в ручном режиме заголовков и ядер. Для M6 важна карта выходов на высоте архива, более старая карта её не доказывает. Медиана служит для планирования и сама по себе не подтверждает цепь. Проверка повторяется каждые десять минут после окончания прохода. Когда цель уже пройдена, расчёт пропускается.

Проход сохраняет M3, M5 и M5.1 шагами до 64 блоков. Снимок M6 обновляется по расходам и новым выходам, проверяются оба корня. При работе с M6 узел восстанавливает прежние деревья по локальному снимку, проверяет расход по старым позициям и доказывает добавленные записи. Для предыдущих выходов можно только снимать биты. Даже при таком обновлении долгая пауза может потребовать нескольких дней вычислений. Срок обновления не гарантирован. Проверенные части сохраняются для продолжения.

**Остановить** или закрытие окна прекращает расчёт и раздачу. При следующем нажатии программа проверит завершённые файлы и возобновит работу. Во время вычисления или при отказе сети сохраняется раздача предыдущего набора. При расхождении ветвей автоматической замены исходной базы нет.

**Открыть папку** ведёт в каталог узла. В Windows это `%LOCALAPPDATA%\GSZKR\Points\Node-4149868`, в Linux обычно `~/.local/share/GSZKR/Points/Node-4149868`. Каталоги с номером высоты содержат завершённые наборы. Сохраняйте рядом changes.bin и changes.sha256 для последующих обновлений. Лимит журнала изменений одного поколения составляет 512 МиБ. Автоматического удаления старых поколений нет. Сервер отдаёт четыре проверенных файла и, если журнал достаточен, хеши границы PMMR по отдельному запросу 0x62. Журнал изменений и файлы из work, m6 и .stage-* по сети не передаются.

Команда `--node preview N` загружает от 1 до 64 блоков от встроенной базы, пересчитывает изменения выходов и сверяет их с заголовком. Доказательства при этом не создаются. В Windows для режима узла на CUDA используется размер сегмента 2^19 тактов, чтобы снизить потребление видеопамяти. Для остальных режимов оставлено 2^20.

## Независимая проверка

* Сравните SHA-256 скачанного архива с контрольным файлом из доверенного источника. Контрольная сумма из того же архива помогает обнаружить повреждение при копировании. Сборка экспериментальная и без цифровой подписи.
* Сравните высоту и хеш с независимой синхронизированной нодой Grin. Сравните размер и корень дерева ядер, размер дерева выходов, корни выходов и rangeproofs. Для 4 149 868 сравните хеш с NODE-INPUTS-0.4.9.md.
* На второй машине запросите каталог и файлы клиентом GSZKR. Приём байтов и проверка SHA-256 подтверждают передачу. Доказательства дополнительно должен проверить получатель. Пример такого клиента есть в исходниках, в test_node.py. Поддержку новых идентификаторов в кошельке проверяйте отдельно.
* Встроенная проверка всех четырёх файлов выполняется командой ниже. Передайте путь к любому из четырёх файлов. Верификатор найдёт остальные по имени. VERIFY.html описывает прежние учебные режимы. Они используют другую версию M5 и не подходят для проверки сетевого набора.

## English

**New in 0.4.9.** This release fixes the faults reported by [whiteblackman](https://github.com/DanilaGrinRus/GSZKR/issues/4). The proofs, their programs and the wire formats are unchanged, nothing has to be proved again.

* **Blocks from the future.** Headers and points dated more than 5 minutes ahead are refused, as in a Grin node. **If the clock of your computer runs far behind, valid blocks are refused too.** The message tells you to check the clock.
* **Damaged files.** A damaged proof is an ordinary refusal. The verifier could crash on some of them before.
* **No endless retries.** If the outputs of the blocks cannot be proved, the finished steps move to `rejected-work-1` and the chain is noted in `refused.txt`. After a GPU error the node still continues from its checkpoint.
* **The 512 MiB log limit** is checked before proving. The node finishes the point at the last block that fits and says so.

The date check does not replace the network. Compare the height, hash and work of a point with your own best chain before you use it.

**Upgrading from 0.4.6 to 0.4.8.** Stop the old program, extract the kit into a new folder and keep the node working directory.

**Since 0.4.8** a producer can share a short PMMR witness if a Grin peer has pruned a spent subtree across the older M6 boundary. Enable the usual node mode and retain the producer's changes.bin and changes.sha256. The node checks both peak lists and logs the available leaf interval. The sent byte count includes 39 framing bytes. No extra port or historical reproving is required. Four downloaded files alone still support regular point serving.

Only a client implementing request 0x62 and checking the response against authenticated PIBD data can use the hashes. New live outputs still need native verification. Archive blocks, a different valid point or policy-approved native checking remain alternatives. The Mainnet cutover is unchanged. A full year's availability depends on retained data and the existing 512 MiB log limit.

**Compatibility with 0.4.6 to 0.4.8.** The four proof files, program IDs and wire formats remain compatible. No reproving is needed. Extract the kit into a separate directory and stop the old program before starting this one. Keep the node working directory, including changes.bin and changes.sha256, for local continuation. Internet discovery now checks up to four candidates at once and admits at most two per public IPv4 /24. LAN discovery keeps its existing subnet behaviour.

**Upgrading from 0.4.5 or earlier.** The node kit already contains the migrated state at 4,149,868. Install the full kit on both machines. The GUI uses Node-4149868 and leaves the old Node directory alone. For the CLI, choose a fresh working directory. 0.4.5 sets above the boundary must be regenerated from the included base. The pre-cutover teaching examples stay separate. A manual history run that crosses the boundary proves the segment up to it and checks the complete 112-byte state against the migrated point before continuing. Use node mode for all four files. [To reproduce the cutover](NODE-INPUTS-0.4.9.md#cutover), use an empty destination that does not yet exist.

The package includes runtime/verify for .gsz, runtime/verify-kernels for .gskpoint and runtime/verify-ranges for .gsrpoint. Append .exe on Windows. Pass the file path to the relevant program. Use the worker's --node check command below to include .gsk51 and bind all four proofs to the same header. A locally verified set still requires chain selection before use by a wallet.

**Start.** Extract the complete archive. Keep runtime, data and licenses next to the launcher. Use GSZKR-Point-Maker.exe with .NET Framework 4.8 on Windows x64 or ./GSZKR-Point-Maker with GTK 3 on Linux x64. Select the same network on both machines and click **Update and share**. Auto uses CUDA on a supported NVIDIA sm_89 card or falls back to CPU. Proving can take days. A verified set stays available while the next one is being calculated. Stop or close the node window to stop serving and announcing.

**Get from peer.** Wait for the online count. The log shows responding GSZKR nodes and their advertised v2 and v1 heights. Zero means no v1 set. Click **Get from peer**. The receiver randomizes sources across network prefixes and drops failed offers. It checks all four files, their pinned proof images and header binding before publishing a separate Received-… folder under the node directory. Open folder shows it. Downloads never replace local prover state. A responding peer is not a proof of chain selection. Old clients continue to work by direct address.

**LAN** is the default. It uses UDP multicast 239.255.194.51 port 19452 with TTL 1 every eight seconds and TCP 19451 on the private IPv4 route. The first three IPv4 octets must match. Wi-Fi isolation, VPNs, multicast restrictions and firewalls can prevent discovery. Without a private route the node falls back to loopback. Restart it when LAN is ready. Prover updates still require outbound Grin connections.

**Internet** requires confirmation. The node publishes its public IPv4 address and TCP port on Mainline DHT. Participants can see your IP and participation. The public listener binds all IPv4 interfaces. Discovery requires DNS and UDP. Proof files travel directly over unencrypted TCP. Public serving needs inbound TCP 19451. No router setup, NAT traversal or relay is provided. Two unreachable hosts cannot connect to one another. DHT announcements may outlive the app.

**Start node at sign-in** is off by default. Choose network and device before checking it. Internet mode requires separate consent. At the next desktop sign-in the normal visible update and share window opens. Windows uses a current-user Startup shortcut. Linux uses XDG desktop autostart. Uncheck to remove the entry. Uncheck before moving the program, or uncheck and recheck to change the saved options. Stop only ends the current session.

**Updates and compatibility.** The bundled proofs start at 4,149,868. The update target is the Grin peer median minus 2,880 rounded down to a multiple of 720. The manual 5,100-block suggestion is separate. GSZKR v2 supports incremental M6. Both transfer versions require the new M2 and M5.1 IDs. A v1 request selects the last compatible M6 in run mode. Discovery uses a separate room. Retain changes.bin and changes.sha256 for continuation. A received set alone can be served but cannot resume proving. See [earlier timing scenarios](ESTIMATES-0.4.4.md#english). This is an unsigned experimental kit.

## CLI

Windows PowerShell

```powershell
.\runtime\cpu.exe --node find lan
.\runtime\cpu.exe --node receive lan .\received
.\runtime\cpu.exe --node check .\data\node\base.gsz
.\runtime\cpu.exe --node serve lan
```

Linux

```sh
./runtime/point-worker --node find lan
./runtime/point-worker --node receive lan ./received
./runtime/point-worker --node check data/node/base.gsz
./runtime/point-worker --node serve lan
```

**RU.** Укажите новую папку для receive. В командах выше используйте lan для локальной сети, internet для публичного режима или local для двух процессов на одном ПК. Команды find и receive ищут без публикации сервера. Команды serve и run с аргументом internet публикуют адрес без графического подтверждения. Для ручной раздачи без объявлений по-прежнему доступен явный адрес. Для старого клиента есть receive-v1 с адресом.

**EN.** Choose a new destination for receive. Use lan, internet or local for same-PC testing. The find and receive commands only look for peers. The serve and run commands with the internet keyword opt into public announcements without a GUI prompt. An explicit bind address disables discovery. Use receive-v1 with an explicit address for an older server.

## Проверка обмена на одном ПК / Local exchange test

**RU.** Скачайте и распакуйте в один каталог [исходники](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.9/GSZKR-Point-Maker-0.4.9-source.zip), [данные испытаний](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.9/GSZKR-Point-Maker-0.4.9-evidence.zip) и полный комплект для вашей ОС. Выполните команду из общего каталога. Нужен Python 3.10 или новее. Тест сам запускает и останавливает узел на 127.0.0.1. Он не публикует адрес и не обращается к кошельку.

**EN.** Extract the [source ZIP](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.9/GSZKR-Point-Maker-0.4.9-source.zip), [test evidence](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.9/GSZKR-Point-Maker-0.4.9-evidence.zip) and the full kit for your OS into the same parent folder. Run the matching command there with Python 3.10 or later. This test starts and stops a temporary node on 127.0.0.1 with no public announcement or wallet access.

Windows PowerShell

~~~powershell
python -B ./GSZKR-Point-Maker-0.4.9-source/point-maker-win/test_boundary.py ./GSZKR-Point-Maker-0.4.9-Windows-x64 ./GSZKR-Point-Maker-0.4.9-evidence/4149904/GrinSight-Mainnet-4149904.gsz
~~~

Linux

~~~sh
python3 -B ./GSZKR-Point-Maker-0.4.9-source/point-maker-win/test_boundary.py ./GSZKR-Point-Maker-0.4.9-Linux-x64 ./GSZKR-Point-Maker-0.4.9-evidence/4149904/GrinSight-Mainnet-4149904.gsz
~~~

**RU.** Ожидайте код выхода 0 и строку `PASS 64-byte suffix, response 103`. В примере получены 64 байта хешей и 39 байт служебных данных. Код проверяет передачу и пересчитывает хеши. Для принятия результата в кошельке нужна дополнительная проверка обоих деревьев и bitmap на архиве PIBD.

**EN.** Expect exit code 0 and a line beginning with `PASS 64-byte suffix, response 103`. The example carries 64 bytes of hashes plus 39 framing bytes. The test checks transport and recalculates hashes. A wallet still needs to check the two trees and the bitmap against its PIBD archive.
