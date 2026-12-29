# Point station

[Русский](STATION.ru.md) · [Measurements](MEASUREMENTS-3.2.0.md)

**Test build on RISC Zero 3.2.0, no outside review yet.** [Release 0.5.0T for Linux](https://github.com/DanilaGrinRus/GSZKR/releases/tag/station-0.5.0T). On 29 December 2026 it extended a real Mainnet point by itself for the first time: 76 blocks in 8.9 minutes on a GTX 1660 Super with 6 GB. A whole day in one go has not been run yet. The source is in the branch [`station-3.2.0`](https://github.com/DanilaGrinRus/GSZKR/tree/station-3.2.0).

A station keeps one proven point of the Grin chain fresh. Once a day it takes the new blocks from Grin peers, proves them on an NVIDIA card and hands the new point to wallets. A wallet checks the proof itself, so it does not have to trust the station. There are no keys and no coins on it.

## Start

```bash
point-worker --node device            # what the station would use on this computer
point-worker --node device try        # the same, with a small real proof
point-worker --node station DIR lan   # keep the point in DIR fresh, serve the local network
```

`DIR/start` holds the first point: `plain`, `balanced` and `rangeproofs.dump`. Unpack `gszkr-4169700-station-start.tar.gz` from [this release](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-4169700) into `DIR`. Instead of `lan` give `local` for this computer only, or `ADDRESS:PORT` to serve everybody who can reach it.

| Setting | Default | Meaning |
|---|---|---|
| `auto`, `cuda`, `cpu` before `DIR` | `auto` | what proves |
| `every=` | 1440 | blocks between two points, about a day |
| `depth=` | 60 | how far the point stays behind the tip |
| `hours=2-7` | any | local hours in which a proof may begin |
| `traffic=` | 5000 | most megabytes handed out in a day |
| `node=` | `127.0.0.1:3414` | your own Grin node, asked first; `off` to leave it alone |
| `card=` | the best | number of the card in `nvidia-smi` |
| `segment=18..21` | by free memory | smaller needs less video memory and more time |

## The card

The station asks `nvidia-smi` for the cards, takes the prover built for that generation and chooses the segment by the free video memory. If a proof fails, it tries a smaller segment next time. A card with **6 GB** is enough: GTX 16, RTX 20, 30, 40 or 50.

Without such a card the station serves the point it has and says so. A processor is realistic only for tests: a Core i3-12100F would need almost three days for one day of blocks. For a test, or on a very powerful processor, start it with `cpu`. The trial at the start prints how long a day of blocks would take. AMD cards are not supported by RISC Zero 3.2.0.

## Another version of RISC Zero

A prover is a folder. To add one, put it next to the others, the station stays the same:

```text
provers/rtx40/r0vm
provers/rtx40/prover.json
```
```json
{
  "format": 1,
  "risc0": "3.2.0",
  "device": "cuda",
  "generation": "8.9",
  "os": "linux-x86_64",
  "program": "r0vm",
  "sha256": "64 hexadecimal digits",
  "memory_mb": { "18": 3500, "19": 5400, "20": 10500, "21": 22000 },
  "enabled": true
}
```

`generation` is the CUDA compute capability: 7.5 for GTX 16 and RTX 20, 8.6 for RTX 30, 8.9 for RTX 40, 12.0 for RTX 50. The newest suitable prover goes first. Its checksum is compared and it has to make a small proof that passes the same check as in a wallet. If it does not, the station writes why and takes the one before it. `"enabled": false` switches a prover off.

This replaces what computes the proofs. If a new RISC Zero changes the receipts or the proven programs, a new point and an update of the wallets are needed, and the trial refuses such a prover.

## Logs

- `DIR/logs/2026-12-29.jsonl`: every event with the local time, one file a day, 90 days are kept
- `DIR/logs/results.csv`: one line for each extension: blocks, minutes, segments, card, prover, video memory, load, watts, temperature, error
- `DIR/status.json`: what the station is doing now

Addresses of clients are never written down.

## On the open internet

- one address gets 12 files at once and then 12 in an hour, an IPv6 /64 counts as one
- five broken or silent connections: ten minutes of pause
- when all 64 places are taken, the connection that has been silent longest is closed
- all clients together stay within `traffic`
- the request is 7 fixed bytes, no name or path comes from the network

![A point station under attack](images/under-attack.en.png)

The attack ran in a private network on one computer. Over the open internet a wallet's code took the point from a station and from a node, checked it in 37 ms and replaced it by the newer one. A flood from the internet, Windows and home routers have not been tested.

**Beside your own Grin node.** A Grin peer closes a second connection from an address it already knows, so a node and a station behind one address used to get in each other's way. Now the station asks the node on the same computer first and learns other peers from it. If the node runs on another computer, name it: `node=192.168.1.5:3414`. Tested beside a freshly started node; taking the blocks themselves from a fully synced own node has not been tested yet.

## Systems

| System | State |
|---|---|
| Linux x86-64, NVIDIA | builds from source with an installer, a service and a small window, tested on Ubuntu 22.04; no ready package yet |
| Windows x86-64, NVIDIA | compiles, has not been run with a card |
| macOS, Apple Silicon | an option for the curious: it [builds from source](https://github.com/DanilaGrinRus/GSZKR/blob/station-3.2.0/station/README.md) and its tests pass, a proof on Metal has not been confirmed. If you try it, please tell us how long `--node device try` took. Intel Macs can only receive and serve |
