#!/usr/bin/env python3
"""Writes b2.s: the twelve BLAKE2b rounds for the RISC Zero cycle table.

    python3 b2_gen.py > b2.s

fn b2_rounds(v: *mut [u32; 32], m: *const [u32; 32])

One 64-bit word is two registers. 24 registers hold the 32 state words, the
others hold two pointers, two constants and two temporaries. The word whose
next use is the furthest is written back first (Belady), and the order of the
four independent G in every half-round is searched to need the fewest moves.
Shifts right are high products and rotations are sums, see b2.rs.
"""
import itertools
import random

SIGMA = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
]
SIGMA += SIGMA[:2]
COLUMNS = [(0, 4, 8, 12), (1, 5, 9, 13), (2, 6, 10, 14), (3, 7, 11, 15)]
DIAGONALS = [(0, 5, 10, 15), (1, 6, 11, 12), (2, 7, 8, 13), (3, 4, 9, 14)]
STATE = ["gp", "tp", "ra"] + [f"a{i}" for i in range(4, 8)] + [f"t{i}" for i in range(2, 7)] + [f"s{i}" for i in range(12)]
SAVED = ["gp", "tp", "ra"] + [f"s{i}" for i in range(12)]
T, U, C8, C16 = "t0", "t1", "a2", "a3"
assert len(STATE) == 24


def steps(orders):
    for half in range(24):
        table = COLUMNS if half % 2 == 0 else DIAGONALS
        for index in orders[half]:
            words = SIGMA[half // 2][8 * (half % 2) + 2 * index:][:2]
            yield table[index], words


def generate(orders):
    plan = list(steps(orders))
    uses = {word: [] for word in range(16)}
    for at, (group, _) in enumerate(plan):
        for word in group:
            uses[word].append(at)
    code, place, free = [], {}, list(reversed(STATE))
    dirty = set()

    def emit(text):
        code.append(text)

    def following(word, at):
        return next((use for use in uses[word] if use > at), 999)

    def fetch(word, at, group):
        if word in place:
            return
        if len(free) < 2:
            victim = max((w for w in place if w not in group), key=lambda w: following(w, at - 1))
            store(victim)
            free.extend(place.pop(victim))
        lo, hi = free.pop(), free.pop()
        emit(f"lw {lo}, {8 * word}(a0)")
        emit(f"lw {hi}, {8 * word + 4}(a0)")
        place[word] = (lo, hi)

    def store(word):
        if word in dirty:
            lo, hi = place[word]
            emit(f"sw {lo}, {8 * word}(a0)")
            emit(f"sw {hi}, {8 * word + 4}(a0)")
            dirty.discard(word)

    def add(x, y):
        (xl, xh), (yl, yh) = place[x], place[y]
        emit(f"add {xl}, {xl}, {yl}")
        emit(f"sltu {T}, {xl}, {yl}")
        emit(f"add {xh}, {xh}, {yh}")
        emit(f"add {xh}, {xh}, {T}")

    def message(x, word):
        xl, xh = place[x]
        emit(f"lw {T}, {8 * word}(a1)")
        emit(f"lw {U}, {8 * word + 4}(a1)")
        emit(f"add {xl}, {xl}, {T}")
        emit(f"sltu {T}, {xl}, {T}")
        emit(f"add {xh}, {xh}, {U}")
        emit(f"add {xh}, {xh}, {T}")

    def xor(x, y):
        for left, right in zip(place[x], place[y]):
            emit(f"xor {left}, {left}, {right}")

    def swap(x):
        place[x] = place[x][::-1]

    def right(x, scale, left):
        lo, hi = place[x]
        emit(f"mulhu {T}, {lo}, {scale}")
        emit(f"mulhu {U}, {hi}, {scale}")
        emit(f"slli {lo}, {lo}, {left}")
        emit(f"slli {hi}, {hi}, {left}")
        emit(f"add {hi}, {hi}, {T}")
        emit(f"add {lo}, {lo}, {U}")
        swap(x)

    def left1(x):
        lo, hi = place[x]
        emit(f"slt {T}, {hi}, zero")
        emit(f"slt {U}, {lo}, zero")
        emit(f"add {lo}, {lo}, {lo}")
        emit(f"add {hi}, {hi}, {hi}")
        emit(f"add {lo}, {lo}, {T}")
        emit(f"add {hi}, {hi}, {U}")

    for at, (group, (first, second)) in enumerate(plan):
        for word in group:
            fetch(word, at, group)
        a, b, c, d = group
        dirty.update(group)
        add(a, b); message(a, first)
        xor(d, a); swap(d)
        add(c, d)
        xor(b, c); right(b, C8, 8)
        add(a, b); message(a, second)
        xor(d, a); right(d, C16, 16)
        add(c, d)
        xor(b, c); left1(b)
    for word in sorted(dirty):
        store(word)
    return code


def search():
    random.seed(1)
    options = list(itertools.permutations(range(4)))
    best = [options[0]] * 24
    size = len(generate(best))
    for turn in range(2500):
        trial = list(best)
        for _ in range(random.choice((1, 1, 2, 3))):
            trial[random.randrange(24)] = random.choice(options)
        length = len(generate(trial))
        if length <= size:
            best, size = trial, length
    return best


def main():
    body = generate(search())
    frame = 64
    print("# Generated by b2_gen.py. Do not edit.")
    print(".option push\n.option arch, +m\n.option norelax")
    print(".section .text.b2_rounds,\"ax\",@progbits\n.globl b2_rounds\n.p2align 2\n.type b2_rounds,@function\nb2_rounds:")
    print(f"addi sp, sp, -{frame}")
    for index, register in enumerate(SAVED):
        print(f"sw {register}, {4 * index}(sp)")
    print(f"li {C8}, 256\nlui {C16}, 16")
    print("\n".join(body))
    for index, register in enumerate(SAVED):
        print(f"lw {register}, {4 * index}(sp)")
    print(f"addi sp, sp, {frame}\nret\n.size b2_rounds, .-b2_rounds\n.option pop\n.text")


if __name__ == "__main__":
    main()
