# База кошелька GSZKR

База, на которой можно построить кошелёк Grin: штатный `grin-wallet` и нода
Grin, которая начинает цепочку заголовков не с генезиса, а с ZK-точки истории
(grin-rfcs#96). Дальше нода сама скачивает состояние из сети и сама его
проверяет. От пустого диска до работающего кошелька проходит от 5 до 35 минут
и от 165 МБ до 1,8 ГБ, в зависимости от выбранного режима.

Английская версия: `README.md`. Что запускалось, а что нет: `TESTED.md`.
Программы доказательств, генераторы точек и отдельные патчи ноды лежат в ветке
`main` этого репозитория.

## Что в этой ветке

Это файлы, а не форки и не подмодули: всё нужное для сборки лежит здесь.

| Путь | Что | Откуда |
|---|---|---|
| `upstream/grin-wallet/` | `grin-wallet`, ни один файл не изменён | `mimblewimble/grin-wallet`, `staging`, коммит `bd63ebb` |
| `upstream/grin-wallet/grin/` | нода Grin с наложенным `patches/node.patch` | `mimblewimble/grin`, `staging`, коммит `b8904f9` |
| `upstream/grin-wallet/grin/store/heed`, `.../tor/arti` | два подмодуля ноды, файлами | коммиты в `grin/SUBMODULES.txt` |
| `shim/` | собственный код проекта: прокладка между кошельком и нодой | новое |
| `zk-verify/` | проверка квитанции заголовков и квитанции ядер | `main`: `M4-verifier`, `M5-kernel-proof` |
| `patches/node.patch` | все изменения ноды одним патчем | новое |
| `points/history.gsz` | точка истории Mainnet, высота 4 134 220 (250 КБ) | `main` |

Файлы кошелька не тронуты. Всё, что проект добавляет со стороны кошелька,
лежит в `shim/`. Из него собираются две программы:

* `gszkr-wallet` - команды `grin-wallet` без изменений;
* `gszkr-node` - патченная нода отдельной программой, с обычным HTTP API для
  кошелька на `127.0.0.1:3413`.

Точки встраиваются в обе программы из `points/` при сборке. Настройки, которая
брала бы точку из файла или из сети, нет.

## Собрать и попробовать

Linux (или WSL 2):

```
./build.sh
./init-wallet.sh -s gszk            # новый кошелёк в ~/gszkr-wallet
./run-node.sh                       # оставить работать
shim/target/release/gszkr-wallet --top_level_dir ~/gszkr-wallet info    # в другом терминале
```

Windows (PowerShell):

```
.\build.ps1
.\init-wallet.ps1 -State gszk
.\run-node.ps1
shim\target\release\gszkr-wallet.exe --top_level_dir $env:USERPROFILE\gszkr-wallet info
```

Для Debian/Ubuntu нужны: `build-essential cmake git clang llvm pkg-config
libssl-dev libsqlite3-dev libncurses5-dev libncursesw5-dev zlib1g-dev` и Rust
(`rustup`). Для Windows: Rust с набором MSVC, LLVM, CMake, Visual Studio Build
Tools с C++.

## Нода и кошелёк: две программы или одна

Две программы, по HTTP (по умолчанию, как в оригинале). `gszkr-node` работает
и синхронизируется; `gszkr-wallet` обращается к ней по адресу
`check_node_api_http_addr` из `grin-wallet.toml`, как к любой ноде Grin.

Одна программа. Если в `gszkr.toml` рядом с `grin-wallet.toml` стоит
`embedded_node = true` (`init-wallet.sh -e`), каждая команда кошелька запускает
ноду внутри процесса кошелька, ждёт синхронизации и затем выполняется. HTTP
между ними нет. Кошелёк, который остаётся запущенным (`listen`, `owner_api`),
держит ноду работающей.

## Режимы состояния

`state` в `gszkr.toml` задаёт, какую часть состояния цепи нода скачивает. Во
всех режимах заголовки берутся от встроенной точки, а каждый блок после
состояния проверяется полностью.

| `state` | Не скачивается | До готовности | На диске | Перезапуск |
|---|---|---|---|---|
| `full` (по умолчанию) | ничего: быстрая синхронизация полной ноды | 28-35 мин | 1,8 ГБ | 9-32 с |
| `light` | история ядер | 19 мин 46 с | 694 МБ | 11 с |
| `minimal` | история ядер, старые range proofs | 12-14 мин | 167 МБ | 7 с |
| `gszk` | то же, что `minimal`, крупными сегментами | 4 мин 52 с | 168 МБ | 9 с |

Mainnet, 9 декабря 2026, один ПК (16 ядер), один-два прогона на режим.

От чего режим отказывается:

* `full` проверяет то же, что штатная нода после быстрой синхронизации: все
  range proofs непотраченных выходов, все подписи ядер, сумму ядер.
* `light` не скачивает ядра, созданные до состояния. Их подписи и сумму ядер
  эта нода поэтому не проверяет и полагается на proof of work поверх состояния.
  Корень MMR ядер из заголовка при этом сверяется.
* `minimal` и `gszk` дополнительно не скачивают range proofs выходов старше
  последнего сегмента. Набор выходов и его корень сверяются с заголовком; то,
  что у старых выходов корректные range proofs, держится на proof of work.
  Когда scan кошелька доходит до таких выходов, нода запрашивает их range
  proofs у соседей для этого scan и у себя не оставляет.

Квитанция ядер и квитанция range proofs (`M5`, `M6` в `main`) возвращают эти
проверки без скачивания. Для Mainnet ни одной из них пока нет: обе требуют
недель работы видеокарты.

## Якорь

После синхронизации нода сама двигает свою точку старта вперёд: проверяет
заголовки от точки и ставит якорь на 2880 блоков (около двух суток) ниже
вершины. Заголовки ниже якоря удаляются; папка заголовков занимает меньше
половины мегабайта.

Запись якоря подписана ключом, выведенным из сида кошелька, поэтому записать
её может только владелец кошелька. Если записи нет или подпись не сходится,
нода удаляет свои данные и строит всё заново от встроенной точки. Якорь
ниоткуда больше не берётся. Неверный пароль кошелька ничего не меняет.

`gszkr-node --no-anchor` работает без якоря и хранит все заголовки от точки.

## Настройки

`gszkr.toml`, все строки необязательны. Для `gszkr-node` файл лежит в папке
ноды; для кошелька с нодой внутри - рядом с `grin-wallet.toml`.

```toml
embedded_node = true            # только gszkr-wallet: нода внутри кошелька
state = "full"                  # "full", "light", "minimal" или "gszk"
node_dir = "embedded_node"      # где нода хранит данные
anchor_depth = 2880             # блоков ниже вершины
p2p_port = 3414
api_http_addr = "127.0.0.1:3413"   # только gszkr-node
skip_proven_kernels = false     # при встроенной точке ядер: всё равно скачать старые ядра
```

`gszkr-node [--dir ПАПКА] [--wallet-dir ПАПКА | --no-anchor] [--pass ПАРОЛЬ] [--dump-range-proofs ФАЙЛ]`

## Команды

Скрипты (Linux; у `.ps1` те же параметры: `-Dir`, `-State`, `-Embedded`, `-Recover`):

```
./build.sh                                   # обе программы в shim/target/release
./init-wallet.sh [-d ПАПКА] [-s full|light|minimal|gszk] [-e] [-r]
./run-node.sh [-d ПАПКА]                     # нода этого кошелька; Ctrl+C останавливает
GSZKR_PASSWORD=... ./init-wallet.sh ...      # без вопроса о пароле (так же для run-node.sh)
```

Кошелёк: все команды `grin-wallet` с теми же параметрами.

```
W="shim/target/release/gszkr-wallet --top_level_dir $HOME/gszkr-wallet"
$W help                                      # полный список
$W info                                      # баланс
$W address                                   # Slatepack-адрес этого кошелька
$W send -d <адрес> <сумма>                   # затем receive / finalize на двух сторонах
$W receive   $W finalize   $W invoice   $W pay   $W cancel -i <id>
$W txs       $W outputs
$W scan [--start_height N]                   # поиск выходов этого кошелька в цепи
$W listen    $W owner_api                    # остаются запущенными; нода внутри кошелька тоже
$W init [-r]                                 # новый кошелёк / из фразы восстановления (это делает init-wallet.sh)
```

Нода отдельной программой:

```
N=shim/target/release/gszkr-node
$N --dir <папка ноды> --wallet-dir <папка кошелька>      # спросит пароль кошелька (якорь)
$N --dir <папка ноды> --wallet-dir <папка кошелька> --pass <пароль>
$N --dir <папка ноды> --no-anchor                        # без якоря: хранятся все заголовки от точки
$N --dir <папка ноды> --no-anchor --dump-range-proofs <файл>
        # состояние "full" или "light": после синхронизации записать непотраченные выходы с их range proofs
        # и потраченные поддеревья на вершине цепи (вход квитанции range proofs, M6 в main) и остановиться
```

Собрать это дерево заново из двух исходных репозиториев (для этого и лежит `patches/node.patch`):

```
git clone https://github.com/mimblewimble/grin-wallet && git -C grin-wallet checkout bd63ebbcaa009414189401605b9d609520d67381
git clone --recursive https://github.com/mimblewimble/grin grin-wallet/grin && git -C grin-wallet/grin checkout b8904f956b9f93711180f1a1ba10a3003382cb72
git -C grin-wallet/grin submodule update --init --recursive
git -C grin-wallet/grin apply /путь/к/patches/node.patch
```

## Как строить свой кошелёк

`shim` - это ещё и библиотека (`gszkr_shim`):

```rust
use gszkr_shim::node::{EmbeddedNode, NodeSettings, StateKind};

let mut settings = NodeSettings::new("my_wallet/node");
settings.state = StateKind::Gszk;
settings.anchor_key = Some(gszkr_shim::seed::anchor_key(wallet_data_dir, password)?);
let node = EmbeddedNode::start(settings)?;          // проверяет точку, начинает синхронизацию
node.wait_synced(|status| println!("{}", status), || false);
let client = node.client();                         // реализует libwallet::NodeClient
// `client` отдаётся кошельку там, где стоял бы HTTPNodeClient
node.update_anchor()?;
node.stop();
```

`node.status()` отдаёт состояние синхронизации, две высоты и число соседей для
индикатора. Изменения под свой кошелёк вносятся в `shim/`; файлы оригинала
остаются как есть, так что новую версию `grin-wallet` можно положить поверх.

## Что кошелёк видит иначе

У ноды, стартовавшей от точки, нет заголовков ниже неё (а с якорем - ниже
якоря). Для кошелька это значит:

* непотраченный выход, созданный ниже этой высоты, показывается на самой
  нижней хранимой высоте, а не на настоящей, которую нода не знает.
  Восстановление находит выход и его сумму; нижней границей является только
  показанная высота;
* ядро ниже этой высоты показывается так же: «на этой высоте или раньше»;
* в `light`, `minimal` и `gszk` ядра, созданные до состояния, не хранятся, и
  поиск такого ядра ничего не находит.

Транзакций, сделанных после состояния, это не касается.

## Лицензия

Apache License 2.0, как у обоих исходных проектов (`upstream/grin-wallet/LICENSE`).
