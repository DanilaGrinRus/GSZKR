# From scratch

Tools for making a point from genesis without the author's stand. The guide is
`HOW-TO-CREATE-A-POINT-FROM-SCRATCH.md` in the root of the package; this file only lists what is here.

| File | What it does |
|---|---|
| `selftest.py` | checks steps 1, 1b, 2 and 4 on the first 4 096 Mainnet headers; needs no GPU, node or network |
| `1-headers-from-node.py` | headers 1..E out of the database file of a stopped Grin node |
| `1b-headers-from-peers.py` | the same headers downloaded from ordinary Grin nodes |
| `2-prepare-batches.py` | cuts the headers into proof jobs and computes every expected journal |
| `3-make-bundle.sh` | collects `extend`, `r0vm`, both programs and their image IDs for the prover machines |
| `4-pack-point.py` | final journal + final receipt + context → a point file |
| `cuda/build-r0vm.sh`, `cuda/prepare-cuda.py` | build `r0vm` 3.1.0 with CUDA for one GPU generation |
| `workers.example.json` | the format of the SSH worker list for `../cluster/run-hf1-queue.py` |
| `common.py` | shared helpers; the model itself is `../tools/make-vectors.py` |

The proving itself is done by `../cluster/run-hf1-queue.py` (`plan`, `prove`, `join`, `verify`).

What is and is not verified is stated in the guide. In short: the Python steps reproduce the first four
jobs of the original Mainnet run byte for byte; the GPU steps and a read of a real node database have
not been run with these files.
