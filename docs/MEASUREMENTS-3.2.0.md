# Measurements on RISC Zero 3.2.0

[Русский](MEASUREMENTS-3.2.0.ru.md) · [Point station](STATION.md)

29 December 2026, test build, real Mainnet blocks and real receipts.

![One day of Grin on ordinary cards](images/day-by-card.en.png)
![6 GB of video memory is enough](images/video-memory.en.png)

| Computer | Segment | 925 blocks | 48 outputs | Video memory | Memory |
|---|---|---:|---:|---:|---:|
| RTX 5060 Ti 8 GB, Ryzen 5 5500 | 2^19 | 1,098 s | 102 s | 6.0 GB | 1.4 GB |
| same | 2^18 | | 163 s | 3.7 GB | 1.1 GB |
| RTX 3060 12 GB, Core i3-12100F | 2^20 | 1,230 s | 115 s | 10.2 GB | 1.5 GB |
| same | 2^19 | | 146 s | 5.6 GB | 1.2 GB |
| GTX 1660 Super 6 GB, Core i7-8700 | 2^19 | 2,120 s | 194 s | 5.3 GB | 1.5 GB |
| same | 2^18 | | 290 s | 3.0 GB | 1.2 GB |

The processor Core i3-12100F took 1,555 s and 10.1 GB of memory for 8 segments of 2^20. The RTX 3060 took 32 s for the same.

**How a day is calculated.** 1,440 blocks with about 1,580 new outputs and the balance are about 1,230 segments of 2^20. The batch of 925 blocks has 314. RTX 5080 and RTX 5090 use the average of the running job, 1.41 s and 0.90 s for a segment. No card has proved a whole day yet, so expect a difference.

On the GTX 1660 Super the trial proof of the station estimated 2.1 hours for a day, the batch gives 2.3.

## The first real extension by a station

GTX 1660 Super, segment 2^19, from block 4,169,700 to 4,169,776: 76 blocks, 82 new outputs, 26 spent ones.

| Part | Time |
|---|---:|
| headers and kernels | 210 s |
| range proofs of the new outputs | 281 s |
| balance and the closing proofs | 33 s |
| **all, with download and checks** | **8.9 min** |

5.1 GB of video memory, 85 W on average. A small batch of outputs costs almost as much as a full one, so a short step is dearer for a block than a whole day.
