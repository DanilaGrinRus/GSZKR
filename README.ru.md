# GSZKR — ZK-доказательство истории заголовков Grin

## Point Maker 0.4.8 · восстановление границы PMMR

[Выпуск 0.4.8](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.8) · [Windows x64 ZIP](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-Windows-x64.zip) · [Linux x64 tar.gz](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-SHA256SUMS.txt)

Если пир Grin свернул потраченные выходы по обе стороны старой точки M6, узел GSZKR с журналом изменений может отдать недостающие хеши. Клиент должен проверить их по данным PIBD. Сохраните рабочую папку узла с файлами `changes.bin` и `changes.sha256`. Комплекты 0.4.6 и 0.4.7 совместимы.

[Инструкция](point-maker-win/GUIDE-0.4.8.md) · [GSZKR v2](point-maker-win/NODE-INPUTS-0.4.8.md#optional-pmmr-boundary-request-in-048) · [Испытания](point-maker-win/TEST-0.4.8-RU.md) · [Материалы испытаний](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.8/GSZKR-Point-Maker-0.4.8-evidence.zip)

## Point Maker 0.4.7 · PIBD в Mainnet и поиск пиров

[Выпуск 0.4.7](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.7) · [Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.7/GSZKR-Point-Maker-0.4.7-SHA256SUMS.txt)

Сохраните комплекты точек 0.4.6 и файлы changes.bin. Пересчёт не нужен. Обе стадии проверки используют один верификатор. Поток заголовков корректно завершается на вершине цепи. Поиск в интернете проверяет до четырёх пиров одновременно и оставляет до двух адресов на публичную подсеть IPv4 /24.

Узел Grin с дополнительными патчами прошёл PIBD в Mainnet от точек на 4 149 903, принял новые блоки и повторно открыл базу без параметров точек. Испытание проведено на Linux с вариантом 3. Доказательства диапазонов проверял сам Grin.

[Инструкция](point-maker-win/GUIDE-0.4.7.md) · [Журнал испытаний](point-maker-win/TEST-0.4.7-RU.md) · [Отчёт PIBD](point-maker-win/PIBD-0.4.7.md#результат-на-mainnet) · [Протокол](point-maker-win/NODE-INPUTS-0.4.7.md)

## Point Maker 0.4.6 · Проверка доказательств и источников

[Выпуск 0.4.6](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.6) · [Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-Linux-x64.tar.gz) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.6/GSZKR-Point-Maker-0.4.6-SHA256SUMS.txt)

**При обновлении с 0.4.5** распакуйте полный комплект в новую папку на каждом компьютере. Используйте перенесённую базу из комплекта. Продления выше 4 149 868 создайте заново от этой базы.

С высоты 4 149 868 узел требует новые доказательства заголовков и истории ядер. В комплекте уже есть перенесённая база, два исходных публичных доказательства и исходники всех закреплённых программ. [Порядок воспроизведения](node-guests/README.md).

Нажмите **«Обновлять и раздавать»** на двух компьютерах. В LAN программа ищет другие узлы автоматически. В режиме «Интернет» после подтверждения она объявляет публичный адрес через Mainline DHT. Для раздачи нужен доступный TCP 19451. Кнопка **«Получить от пира»** проверяет и сохраняет комплект отдельно. Галочка автозапуска включает видимое окно узла при входе пользователя. По умолчанию она снята.

[Инструкция](point-maker-win/GUIDE-0.4.6.md) · [Проверки](point-maker-win/TEST-0.4.6-RU.md) · [Протокол](point-maker-win/NODE-INPUTS-0.4.6.md)

## Point Maker 0.4.4 · Инкрементальная M6

[Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-Linux-x64.tar.gz) · [Исходники](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-source.zip) · [Доказательства и журналы](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-evidence.zip) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.4/GSZKR-Point-Maker-0.4.4-SHA256SUMS.txt)

На RTX 4070 одно обновление за сутки по расчёту занимает **2 ч 37 мин – 3 ч 28 мин**, около **11–15 % суток**. Это оценка времени с учётом сети. Суточного замера пока нет. [Расчёт и сравнение с 0.4.3](point-maker-win/ESTIMATES-0.4.4.md)

Нажмите **«Обновлять и раздавать»** и сообщите адрес получателям. По умолчанию выбрана локальная сеть. Автозапуска и рассылки адреса нет.

Экспериментальная сборка. Узел доказывает изменения карты потраченных выходов и проверяет новые выходы на основе последней полной M6. GSZKR v2 раздаёт обновлённый набор. Для GrinSight v1 сохраняется последняя совместимая высота. [Инструкция](point-maker-win/GUIDE-0.4.4.md) · [Испытания](point-maker-win/TEST-0.4.4-RU.md) · [Формат доказательства](point-maker-win/transition/README.md)

## Point Maker 0.4.3 · Узел доказательств Mainnet

[Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-Linux-x64.tar.gz) · [Исходники](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-source.zip) · [Примеры и журналы](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-evidence.zip) · [SHA-256](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.3/GSZKR-Point-Maker-0.4.3-SHA256SUMS.txt) · [Оценки времени](point-maker-win/ESTIMATES-0.4.3.md#русский)

Нажмите **«Обновлять и раздавать»**. Узел получает данные от пиров Grin, обновляет M3, M5, M5.1 и M6. По GSZKR v1 доступны M3, M5 и M6 по указанному адресу. Клиент GSZKR 0.4.3 дополнительно получает M5.1. Расход старого выхода может потребовать длительного пересчёта M6. [Инструкция](point-maker-win/GUIDE-0.4.3.md) · [Журнал испытаний](point-maker-win/TEST-0.4.3-RU.md) · [Сборка](point-maker-win/README.md)

## Point Maker 0.4.2 · Grin Mainnet

[Windows x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.2/GSZKR-Point-Maker-0.4.2-Windows-x64.zip) · [Linux x64](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.2/GSZKR-Point-Maker-0.4.2-Linux-x64.tar.gz) · [Инструкция](point-maker-win/GUIDE-0.4.2.md) · [Журнал испытаний](point-maker-win/TEST-0.4.2-RU.md) · [Примеры и журналы](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.2/GSZKR-Point-Maker-0.4.2-evidence.zip) · [Контрольные суммы](https://github.com/DanilaGrinRus/GSZKR/releases/download/point-maker-0.4.2/GSZKR-Point-Maker-0.4.2-SHA256SUMS.txt) · [Сборка](point-maker-win/README.md)

Распакуйте [комплект](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-maker-0.4.2) целиком и запустите **GSZKR-Point-Maker**. Выберите **«1 + 2» → «Проверить»** для автономной проверки пары заголовков и ядер на высоте **62**. Для сетевого теста выберите **+1**, включите проверку следующего заголовка и нажмите **«Создать обе точки»**. Нода должна стартовать на **63** с нулём пиров и принять заголовок **64**.

Кнопка **«Высота»** позволяет задать цель. Программа показывает ориентир на 5 100 блоков ниже вершины по данным пиров. Заголовки и ядра сохраняются в двух файлах. Инструкция **VERIFY.html** входит в комплект. Это тестовая сборка без подписи. Кошелёк и ключи не нужны.

Программы, прувер и отдельный верификатор для доказательства из [grin-rfcs#96](https://github.com/mimblewimble/grin-rfcs/pull/96): одна квитанция около 250 КБ показывает, что каждый заголовок Grin Mainnet от genesis до конечной точки проходит правила заголовков, включая доказательство работы. Кошелёк проверяет её примерно за 20 мс и не качает 1,7 ГБ заголовков.

Состояние на 10 декабря 2026. Основная версия этого файла — английская, `README.md`. README внутри папок написаны по-английски.

| Папка | Что это | Состояние |
|---|---|---|
| `M2-programs` | Две программы RISC Zero, которые проверяют заголовки: листовая `history_batch` и рекурсивная `history_join` (её образ `8a6b7979…` закреплён в кошельке). Скрипт воспроизведения, тестовые векторы | Образы воспроизводятся байт в байт. 17 окон по всем эпохам и 23 негативных теста проходят |
| `M3-prover` | Прувер: планирование продления точки, скрипты кластерного запуска, демонстрация | Квитанция основной сети продлена с 4 134 220 до 4 134 284 за 98 с на RTX 4070. Сторонний повтор ещё не сделан |
| `M4-verifier` | Отдельный верификатор (крейт и CLI) с кодом, нужным для сборки | 8 тестов на настоящей точке проходят; новую точку 4 134 284 принимает |
| `RFC` | Текст RFC (grin-rfcs #96) на момент сборки набора | копия; актуальный текст — в PR |
| `M5-kernel-proof` | Эксперимент: вторая квитанция, для ядер (подписи и сумма эксцессов) | Пример на 49 ядер с замерами; выгрузка всех 6 479 170 ядер Mainnet из ноды сходится с заголовком, первые 32 из них доказаны (первоначальный опыт, точки Mainnet см. выше в 0.4.3) |
| `M6-rangeproof-proof` | Эксперимент: третья квитанция, для range proofs (у каждого непотраченного выхода заголовка он корректен) | Демо-квитанция на 48 реальных range proofs; выгрузка состояния Mainnet из ноды сходится с заголовком, замерены 7 реальных пачек (первоначальный опыт, точки Mainnet см. выше в 0.4.3) |
| `integration/grin-node` | Три патча для ноды Grin (`staging`), скрипты сборки и запуска под Linux и Windows: первая форма работы над нодой | Вариант 1 работает на Mainnet; варианты 2 и 3 собираются и имеют тесты. Продолжение - в ветке `wallet-base` (ниже) |

Три варианта рядом, с требованиями, скриптами и замерами: `ВАРИАНТЫ.md`.

## Генераторы в одном месте: `generators/`

В [`generators/`](generators/README.ru.md) — все команды для трёх квитанций по порядку, один скрипт сборки,
переключатель прувера (NVIDIA, процессор; для AMD Radeon — непроверенный совет попробовать ZLUDA), короткий
тест и закреплённые программы квитанций ядер и range proof. Архив со всем собранным под Linux x86-64
лежит в [релизах](https://github.com/DanilaGrinRus/GSZKR/releases).

## Нода и кошелёк: ветка `wallet-base`

Ветка [`wallet-base`](https://github.com/DanilaGrinRus/GSZKR/tree/wallet-base) - сборка ноды и кошелька Grin, готовая принимать эти квитанции: оригинальный `grin-wallet` (`staging`, без изменений), оригинальная нода (`staging`) с одним патчем и новый код между ними. Нода стартует от ZK-точки истории, скачивает состояние в одном из четырёх режимов, держит свой якорь и читает квитанцию ядер и квитанцию range proofs, когда они есть в сборке; сегодня в сборке есть только квитанция заголовков. Сборка под Windows лежит в [релизах](https://github.com/DanilaGrinRus/GSZKR/releases). Что оригинальное и что изменено, настройки и что проверено - в `README.ru.md` и `TESTED.md` этой ветки.

## Руководства

| Документ | О чём |
|---|---|
| `КАК-ПРОДЛИТЬ-ТОЧКУ.md` (`HOW-TO-EXTEND-A-POINT.md`) | перенос готовой точки на более свежую высоту на одной карте и встраивание в кошелёк |
| `КАК-СОЗДАТЬ-ТОЧКУ-С-НУЛЯ.md` (`HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md`) | полный прогон от genesis: заголовки из своей ноды или из сети, задания, кластер GPU, упаковка точки |

## Как проверить самому

Нужен Linux x86-64 (подойдёт WSL), `rustup`, `curl`, `python3`.

```sh
cd M2-programs && ./reproduce.sh          # ~4 минуты; должно вывести два MATCH
export RISC0_SERVER_PATH=$(which r0vm)    # r0vm 3.1.0
python3 tools/run-vectors.py build/host/release/extend build/batch.elf vectors   # ALL PASS
cd ../M3-prover && ./demo/run.sh          # проверки без GPU
python3 from-scratch/selftest.py          # инструменты прогона с нуля; ALL PASS
cd ../M4-verifier/Source/chain/history-verify && cargo test --release
./target/release/grin-history-verify ../../../../M3-prover/demo/mainnet-extension/GrinSight-Mainnet-4134284.gspoint
```

## Что не сделано

- Независимого ревью логики программ не было. Главное место — функция `difficulty` в `history_batch.rs`.
- Продление на чужом железе (условие приёмки M3) никто, кроме автора, не выполнял.
- Нет тестового вектора на высоте 826 560 и векторов тестовой сети.
- `M3-prover/tools/extend-mainnet.sh` завязан на стенд автора и оставлен как запись замера. Его замена `tools/extend.sh` от стенда не зависит, но на GPU в новом виде не запускалась.
- Прогон от genesis инструментами `M3-prover/from-scratch` целиком не выполнялся. Проверены на первых 4 096 заголовках: получение заголовков, нарезка заданий, упаковка точки. Не проверены: чтение настоящей базы ноды, загрузка всей истории из сети, сборка `r0vm` и комплекта. См. таблицу в конце `КАК-СОЗДАТЬ-ТОЧКУ-С-НУЛЯ.md`.
- В кошельке ещё нет проверки PoW заголовков контекста (в `M4-verifier` она есть); задание исполнителю выдано отдельно.
- Замеров на телефонах нет.

## Лицензия и чужой код

Код, написанный для этого проекта, предлагается под MIT или Apache-2.0 на выбор (`LICENSE-MIT`, `LICENSE-APACHE`). Чужой код, включённый для сборки на месте, перечислен в `NOTICE.md` со своими лицензиями: копии Grin (`M4-verifier/Source/vendor/grin`, части в `M2-programs/Source/vendor` и `era_pow_upstream`) — Apache-2.0.

`M4-verifier/Source/chain/headers` — крейт правил заголовков из кошелька GrinSight, скопирован сюда, чтобы верификатор собирался без кошелька.
