#!/usr/bin/env python3
"""Make a kernel receipt from a node's kernel dump, in steps that can be stopped and resumed.

    run-receipt.py <dump file> <work folder> [--batch N] [--first A] [--count C] [--plan-only]

    --batch N     kernels per batch (default 1024, at most 65535)
    --first A     first batch to do (default 0)
    --count C     how many batches from there (default: all the rest)
    --plan-only   prove nothing: print the plan

Needs ../build (./build.sh) and RISC0_SERVER_PATH. For every batch of the
range it proves the leaf program, then joins the receipts pairwise, as a
balanced tree, into one. Every finished step leaves a folder in the work
folder (leaf-N, join-A-B) with its receipt; a step whose folder is there with
the journal the model expects is not done again, so the same command line
continues after a stop. Several machines can share the work: give each its
own --first / --count over a copy of the dump, collect the leaf-N folders in
one work folder, and run once more there for the joins.

The state at the start of a batch (kernel count, MMR peaks, sum of excesses)
comes from all the kernels before it. It is computed once and kept in
<work folder>/plan/states.bin: about a quarter of an hour for the whole of
Mainnet on the first run that needs the last batch.

The result of a range that starts at batch 0 is a receipt from the empty
state; when the range is the whole dump, also the kernel point file
kernels.gskpoint, which the standalone verifier and a node take.
"""
import argparse
import shutil
import subprocess
import sys
import time
from pathlib import Path

from kernel_model import KERNEL, P, add, append, compressed, excess_point, nodes, root, state

HERE = Path(__file__).resolve().parent
BUILD = HERE.parent / "build"
KPROVE = BUILD / "host/release/kprove"
LEAF, JOIN = BUILD / "kernel_batch.elf", BUILD / "kernel_join.elf"
LEAF_MAGIC, JOIN_MAGIC = b"GRINK01\0", b"GRINKR1\0"
RECORD = 8 + 1 + 64 * 32 + 33      # kernels so far | peak count | peaks, padded | sum


def pack_state(leaves, peaks, total):
    point = bytes(33) if total is None else compressed(total)
    return leaves.to_bytes(8, "big") + bytes([len(peaks)]) + b"".join(peaks).ljust(64 * 32, b"\0") + point


def unpack_state(record):
    leaves, count = int.from_bytes(record[:8], "big"), record[8]
    peaks = [record[9 + 32 * i:41 + 32 * i] for i in range(count)]
    point = record[9 + 64 * 32:]
    return leaves, peaks, (None if not any(point) else sec_point(point))


def sec_point(point):
    """A curve point from its compressed form (02/03 | x)."""
    x = int.from_bytes(point[1:], "big")
    y = pow(x * x * x + 7, (P + 1) // 4, P)
    return (x, y if y % 2 == point[0] % 2 else P - y)


def states_up_to(dump_path, per_batch, last, work):
    """States at the start of batches 0..last (inclusive), from the cache file where it has them."""
    total_kernels = (Path(dump_path).stat().st_size - 88) // KERNEL
    cache = work / "plan" / f"states-{per_batch}.bin"
    cache.parent.mkdir(parents=True, exist_ok=True)
    have = cache.read_bytes() if cache.exists() else b""
    have = have[:len(have) // RECORD * RECORD]
    records = [have[i:i + RECORD] for i in range(0, len(have), RECORD)]
    if not records:
        records = [pack_state(0, [], None)]
    if len(records) <= last:
        leaves, peaks, total = unpack_state(records[-1])
        started = time.time()
        with open(dump_path, "rb") as dump, open(cache, "wb") as out:
            out.write(b"".join(records))
            dump.seek(88 + leaves * KERNEL)
            while len(records) <= last and leaves < total_kernels:
                for _ in range(min(per_batch, total_kernels - leaves)):
                    kernel = dump.read(KERNEL)
                    append(kernel, leaves, peaks)
                    total = add(total, excess_point(kernel[17:50]))
                    leaves += 1
                records.append(pack_state(leaves, peaks, total))
                out.write(records[-1])
                if len(records) % 200 == 0:
                    out.flush()
                    print(f"states: {leaves} of {total_kernels} kernels, {time.time() - started:.0f} s", flush=True)
    return records, total_kernels


def committed(record):
    return state(*unpack_state(record))


def leaf_input(dump_path, record, count):
    leaves, peaks, _ = unpack_state(record)
    with open(dump_path, "rb") as dump:
        dump.seek(88 + leaves * KERNEL)
        kernels = dump.read(count * KERNEL)
    return count.to_bytes(2, "big") + record[:8] + bytes([len(peaks)]) + b"".join(peaks) + record[9 + 64 * 32:] + kernels


def done(folder, journal):
    try:
        return (folder / "journal.bin").read_bytes() == journal and (folder / "kernels.receipt").stat().st_size > 0
    except OSError:
        return False


def step(folder, journal, command, log):
    if done(folder, journal):
        return
    if folder.exists():
        shutil.rmtree(folder)
    expected = folder.parent / "plan" / (folder.name + ".expected")
    expected.write_bytes(journal)
    started = time.time()
    result = subprocess.run([str(part) for part in command(expected, folder)], capture_output=True, text=True)
    line = (result.stdout.strip().splitlines() or [""])[-1]
    with open(log, "a") as out:
        out.write(f"{time.strftime('%F %T')} {folder.name} exit={result.returncode} {time.time() - started:.0f}s {line}\n")
    if result.returncode != 0 or not done(folder, journal):
        sys.stderr.write(result.stderr[-2000:])
        raise SystemExit(f"{folder.name} failed; run the same command again to continue")
    print(f"{folder.name}: {line}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("dump"), parser.add_argument("work")
    parser.add_argument("--batch", type=int, default=1024)
    parser.add_argument("--first", type=int, default=0)
    parser.add_argument("--count", type=int, default=1 << 60)
    parser.add_argument("--plan-only", action="store_true")
    args = parser.parse_args()
    if not 0 < args.batch < 65536:
        raise SystemExit("--batch: 1 to 65535")
    work = Path(args.work)
    with open(args.dump, "rb") as dump:
        head = dump.read(88)
    if head[:8] != b"GRINKD01":
        raise SystemExit("not a kernel dump")
    height, size, header_root = int.from_bytes(head[8:16], "big"), int.from_bytes(head[48:56], "big"), head[56:88]
    total_kernels = (Path(args.dump).stat().st_size - 88) // KERNEL
    batches = -(-total_kernels // args.batch)
    last = min(batches, args.first + args.count)
    print(f"header {height}: {total_kernels} kernels ({'even' if total_kernels % 2 == 0 else 'ODD: a node cannot start its kernel MMR from this receipt'}) "
          f"in {batches} batches of up to {args.batch}; this run: batches {args.first}..{last - 1}, "
          f"{last - args.first} leaves and {max(0, last - args.first - 1)} joins")
    if nodes(total_kernels) != size:
        raise SystemExit("the dump does not hold as many kernels as its header names")
    if args.plan_only or last <= args.first:
        return
    for needed in (KPROVE, LEAF, JOIN):
        if not needed.exists():
            raise SystemExit(f"{needed} is missing: run ./build.sh")
    records, _ = states_up_to(args.dump, args.batch, last, work)
    if last == batches:
        leaves, peaks, _ = unpack_state(records[last])
        if root(leaves, peaks) != header_root:
            raise SystemExit("the kernels of the dump do not give the kernel_root of its header")
        print("the kernels of the dump give the header's kernel_root")
    image = bytes.fromhex((BUILD / "kernel_join.id").read_text().strip())
    log = work / "log.txt"
    plan = work / "plan"

    def journal_file(child):
        path = plan / (child[0].name + ".expected")
        path.write_bytes(child[1])
        return path

    def leaf(n):
        journal = LEAF_MAGIC + committed(records[n]) + committed(records[n + 1])
        folder = work / f"leaf-{n}"
        if not done(folder, journal):
            count = min(args.batch, total_kernels - n * args.batch)
            (plan / f"leaf-{n}.input").write_bytes(leaf_input(args.dump, records[n], count))
            step(folder, journal, lambda expected, out: [KPROVE, "prove", LEAF, plan / f"leaf-{n}.input", expected, out], log)
            (plan / f"leaf-{n}.input").unlink(missing_ok=True)
        return folder, journal

    def tree(a, b):
        if b - a == 1:
            return leaf(a)
        middle = a + (b - a + 1) // 2
        left, right = tree(a, middle), tree(middle, b)
        journal = JOIN_MAGIC + image + committed(records[a]) + committed(records[b])
        folder = work / f"join-{a}-{b - 1}"
        step(folder, journal, lambda expected, out: [
            KPROVE, "join", JOIN, LEAF, journal_file(left), left[0] / "kernels.receipt",
            journal_file(right), right[0] / "kernels.receipt", expected, out], log)
        return folder, journal

    for n in range(args.first, last):
        leaf(n)
    folder, journal = tree(args.first, last)
    print(f"receipt for batches {args.first}..{last - 1}: {folder / 'kernels.receipt'}")
    if args.first == 0 and last == batches and last > 1:
        _, peaks, _ = unpack_state(records[last])
        container = b"GRINKP1\0" + journal + (folder / "kernels.receipt").read_bytes()
        point = b"GRINKPT1" + len(container).to_bytes(4, "big") + container + bytes([len(peaks)]) + b"".join(peaks)
        out = work / "kernels.gskpoint"
        out.write_bytes(point)
        print(f"kernel point: {out} ({len(point)} bytes) for the header at height {height}")
        verifier = BUILD / "verify/release/grin-kernel-verify"
        if verifier.exists():
            subprocess.run([str(verifier), str(out)], check=True)


if __name__ == "__main__":
    main()
