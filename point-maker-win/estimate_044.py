"""GSZKR 0.4.4, one update to a fixed target. Python 3.10+, no network or proving.
Use --base <path to data/node/base.gsrpoint> to replay the count of live range proofs.
The 24-hour volume is from the M6 daily report. The other rows use header MMR deltas.
"""
from math import ceil
from pathlib import Path
from hashlib import sha256
from statistics import mean
import argparse

# Days, starting height, new kernels, all appended outputs, still live, M6 batches.
WINDOWS = [
    (1,   4148476,   1519,   1699,  1577,  13),
    (7,   4139839,  10807,  11910,  5779,  46),
    (30,  4106831,  46718,  51396, 12309,  97),
    (180, 3891441, 282730, 313465, 43323, 339),
]
HEIGHT, LEAVES = 4149868, 9444505

def bitmap(path):
    p = path.read_bytes()
    if sha256(p).hexdigest() != '553b07e723926db27a45e2fded508daa9e09c25b2cd9e5b19ed7bf82d9b318db':
        raise ValueError('Expected the original Mainnet 4149868 base.gsrpoint')
    return p[-ceil(LEAVES / 8):]

def tally(bits, added):
    live = count = batches = total = 0
    for i in range(LEAVES - added, LEAVES):
        present = bool(bits[i // 8] & (128 >> (i % 8)))
        live += present
        total += present
        count += 1
        if count == 8192 or live == 128:
            batches += 1
            live = count = 0
    return total, batches + int(count > 0)

# M6 execute.log, batches 12, 175 and 340 each had 1024 live outputs.
# This is a proxy for the cost of a pruned record relative to a live output.
x = [6843, 3656, 1279]
y = [619236568, 559517438, 519124276]
slope = sum((a - mean(x)) * (b - mean(y)) for a, b in zip(x, y)) / sum((a - mean(x))**2 for a in x)
ratio = slope / ((mean(y) - slope * mean(x)) / 1024)

def estimate(blocks, kernels, outputs, live, batches, seconds_per_step=22, factor=1):
    steps = ceil(blocks / 64)
    # Approximate two M5 chunks per full step. One for each partial step in these four examples.
    chunks = 2 * steps - int(blocks % 64 > 0)
    per_block = (67.211 + 65.226 - 41.251 - 36.980) / 32
    per_kernel = (20.880 - 7.548) / 33
    history = (41.251 + 36.980 - per_block) * steps + per_block * blocks
    history += (7.548 - per_kernel) * chunks + per_kernel * kernels
    per_live = (109.863 - 29.705) / 35
    ranges = (29.705 - per_live) * batches + per_live * (live + ratio * (outputs - live))
    return (factor * history + seconds_per_step * steps) / 3600, factor * ranges / 3600

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--base', type=Path)
    parser.add_argument('--step-seconds', type=float, default=60)
    parser.add_argument('--factor', type=float, default=1.25)
    args = parser.parse_args()
    bits = bitmap(args.base) if args.base else None
    print('days blocks kernels outputs live batches history_h m6_h total_h reserve_h')
    for days, start, k, o, l, m in WINDOWS:
        if bits is not None and tally(bits, o) != (l, m):
            raise ValueError('Unexpected bitmap counts')
        b = HEIGHT - start
        h, r = estimate(b, k, o, l, m)
        reserve = sum(estimate(b, k, o, l, m, args.step_seconds, args.factor))
        print(days, b, k, o, l, m, *(round(v, 3) for v in (h, r, h + r, reserve)))
