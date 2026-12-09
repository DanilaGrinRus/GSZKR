#!/usr/bin/env python3
"""Verification of a Grin range proof, in plain arithmetic.

Grin's range proofs are the Bulletproofs of secp256k1-zkp (Andrew Poelstra,
2018): one 64-bit proof, 675 bytes, with that library's own generators,
transcript and point encoding. This file follows the C source step by step
(modules/bulletproofs/rangeproof_impl.h and inner_product_impl.h); the two
callbacks of the C code that produce the terms of the final multi-scalar
multiplication are kept as they are there, state included, so that the order
of operations is the same.

A proof is valid when the sum of all scalar * point terms is the point at
infinity.
"""
import hashlib
import hmac

P = 2**256 - 2**32 - 977
N = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
G = (0x79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798,
     0x483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8)
# The value generator of Grin's Pedersen commitments.
H = (0x50929B74C1A04954B78B4B6035E97A5E078A5A0F28EC96D547BFEE9ACE803AC0,
     0x31D3C6863973926E049E637CB1B5F40A36DAC28AF1766968C30C2313F3A38904)
NBITS = 64
PROOF = 675
LG = 5            # rounds of the inner product argument: floor_lg(2 * 64 / 4)
GENERATORS = 256  # the library is asked for 256; a 64-bit proof uses 0..63 and 128..191


def sha(*parts):
    return hashlib.sha256(b"".join(parts)).digest()


# ---- curve ----------------------------------------------------------------

def add(a, b):
    if a is None:
        return b
    if b is None:
        return a
    if a[0] == b[0]:
        if (a[1] + b[1]) % P == 0:
            return None
        slope = 3 * a[0] * a[0] * pow(2 * a[1], -1, P) % P
    else:
        slope = (b[1] - a[1]) * pow(b[0] - a[0], -1, P) % P
    x = (slope * slope - a[0] - b[0]) % P
    return x, (slope * (a[0] - x) - a[1]) % P


def mul(k, point):
    k %= N
    out = None
    while k:
        if k & 1:
            out = add(out, point)
        point = add(point, point)
        k >>= 1
    return out


def neg(point):
    return point[0], (-point[1]) % P


def is_square(value):
    return pow(value, (P - 1) // 2, P) in (0, 1)


def sqrt(value):
    """(is a square, the root that is itself a square) as secp256k1_fe_sqrt."""
    root = pow(value, (P + 1) // 4, P)
    return root * root % P == value % P, root


def xquad(x):
    """The point with this x whose y is a square (secp256k1_ge_set_xquad)."""
    ok, y = sqrt((x * x * x + 7) % P)
    return (x, y) if ok else None


# ---- generators -----------------------------------------------------------

def shallue_van_de_woestijne(t):
    c = 0x0A2D2BA93507F1DF233770C2A797962CC61F6D15DA14ECD47D8D27AE1CD5F852
    d = 0x851695D49A83F8EF919BB86153CBCB16630FB68AED0A766A3EC693D68E6AFA40
    wn = c * t % P
    wd = (t * t + 8) % P
    x1n = (d * wd - t * wn) % P
    x2n = (-(x1n + wd)) % P
    x3d = wn * wn % P
    x3n = (wd * wd + x3d) % P
    jinv = pow(x3d * wd % P, -1, P)
    x1 = x1n * x3d % P * jinv % P
    x2 = x2n * x3d % P * jinv % P
    x3 = x3n * wd % P * jinv % P
    alpha, y1 = sqrt((x1 ** 3 + 7) % P)
    beta, y2 = sqrt((x2 ** 3 + 7) % P)
    _, y3 = sqrt((x3 ** 3 + 7) % P)
    if alpha:
        x, y = x1, y1
    elif beta:
        x, y = x2, y2
    else:
        x, y = x3, y3
    if t & 1:
        y = (-y) % P
    return x, y


def generator(key32):
    """secp256k1_generator_generate."""
    first = shallue_van_de_woestijne(int.from_bytes(sha(b"1st generation: ", key32), "big"))
    second = shallue_van_de_woestijne(int.from_bytes(sha(b"2nd generation: ", key32), "big"))
    return add(first, second)


def generators(count=GENERATORS):
    """secp256k1_bulletproof_generators_create: an RFC 6979 stream seeded with G."""
    seed = G[0].to_bytes(32, "big") + G[1].to_bytes(32, "big")
    v, k = b"\x01" * 32, b"\x00" * 32
    k = hmac.new(k, v + b"\x00" + seed, hashlib.sha256).digest()
    v = hmac.new(k, v, hashlib.sha256).digest()
    k = hmac.new(k, v + b"\x01" + seed, hashlib.sha256).digest()
    v = hmac.new(k, v, hashlib.sha256).digest()
    out = []
    for i in range(count):
        if i:
            k = hmac.new(k, v + b"\x00", hashlib.sha256).digest()
            v = hmac.new(k, v, hashlib.sha256).digest()
        v = hmac.new(k, v, hashlib.sha256).digest()
        out.append(generator(v))
    return out


# ---- encodings ------------------------------------------------------------

def commitment_point(commitment):
    """A 33-byte Pedersen commitment as a point (secp256k1_pedersen_commitment_load)."""
    point = xquad(int.from_bytes(commitment[1:], "big"))
    if point is None:
        return None
    return neg(point) if commitment[0] & 1 else point


def packed_point(data, i, n):
    """Point i of n packed as sign bits, then x coordinates (…_deserialize_point)."""
    bits = (n + 7) // 8
    point = xquad(int.from_bytes(data[bits + 32 * i:bits + 32 * i + 32], "big"))
    if point is None:
        return None
    return neg(point) if data[i // 8] & (1 << (i % 8)) else point


def update_commit(commit, left, right):
    parity = ((not is_square(left[1])) << 1) + (not is_square(right[1]))
    return sha(commit, bytes([parity]), left[0].to_bytes(32, "big"), right[0].to_bytes(32, "big"))


def scalar(data):
    """A scalar that must be below the group order and not zero."""
    value = int.from_bytes(data, "big")
    return value if 0 < value < N else None


def popcount(x):
    return bin(x).count("1")


def ctz(x):
    return (x & -x).bit_length() - 1 if x else 0


# ---- verification ---------------------------------------------------------

class Refused(Exception):
    pass


def need(value, why):
    if value is None:
        raise Refused(why)
    return value


def prepare(commitment, proof):
    """One proof up to the multi-scalar multiplication: its points and the
    scalars the callbacks start from (rangeproof_verify_impl, and the per-proof
    part of inner_product_verify_impl that does not need the randomizer)."""
    if len(proof) != PROOF or len(commitment) != 33 or commitment[0] & 0xFE != 8:
        raise Refused("form")
    n, lg = NBITS, LG
    v_pt = need(commitment_point(commitment), "commitment is not a point")
    commit = update_commit(b"\x00" * 32, v_pt, H)
    a_pt = need(packed_point(proof[64:], 0, 4), "A")
    s_pt = need(packed_point(proof[64:], 1, 4), "S")
    commit = update_commit(commit, a_pt, s_pt)
    y = need(scalar(commit), "y")
    commit = update_commit(commit, a_pt, s_pt)
    z = need(scalar(commit), "z")
    t1 = need(packed_point(proof[64:], 2, 4), "T1")
    t2 = need(packed_point(proof[64:], 3, 4), "T2")
    commit = update_commit(commit, t1, t2)
    x = need(scalar(commit), "x")
    commit = sha(commit, proof[:64])
    randomizer61 = need(scalar(sha(commit)), "randomizer61")
    taux = need(scalar(proof[0:32]), "taux")
    mu = need(scalar(proof[32:64]), "mu")
    inner = proof[64 + 128 + 1:]
    t = need(scalar(inner[0:32]), "t")
    ab = [need(scalar(inner[32 + 32 * j:64 + 32 * j]), "a/b") for j in range(4)]
    lr = inner[32 + 4 * 32:]
    proof_commit = sha(commit, inner[0:32])
    xip = need(scalar(proof_commit), "inner x")
    xi = []
    for j in range(lg):
        lidx, ridx = 2 * j, 2 * j + 1
        parity = 2 * bool(lr[lidx // 8] & (1 << (lidx % 8))) + bool(lr[ridx // 8] & (1 << (ridx % 8)))
        proof_commit = sha(proof_commit, bytes([parity]),
                           lr[2 + 32 * lidx:2 + 32 * lidx + 32], lr[2 + 32 * ridx:2 + 32 * ridx + 32])
        xi.append(need(scalar(proof_commit), "x_i"))
    return {
        "v": v_pt, "a": a_pt, "s": s_pt, "t1": t1, "t2": t2,
        "lr": [need(packed_point(lr, i, 2 * lg), "L/R") for i in range(2 * lg)],
        "y": y, "z": z, "x": x, "t": t, "ab": ab, "xi": xi, "xip": xip,
        "randomizer61": randomizer61,
        "p_offs": (mu + taux * randomizer61) % N,
        "inner": inner, "commit": commit,
    }


def terms(prepared, gens):
    """Every (scalar, point) of the one multi-scalar multiplication that
    checks all the proofs, as the C code's callbacks produce them for several
    proofs with shared generators. The scalars of the 128 generators, of G and
    of H are sums over the proofs; each proof is weighted by a randomizer that
    is a hash of all of them."""
    n, lg = NBITS, LG
    seed = sha(*[sha_part for p in prepared
                 for sha_part in (p["inner"], p["commit"], p["p_offs"].to_bytes(32, "big"))])
    gen_scalars = [0] * (2 * n)
    g_scalar = 0
    h_scalar = 0
    out = []
    for p in prepared:
        seed = sha(seed)
        randomizer = need(scalar(seed), "randomizer")
        y, z, x, t, ab, xi = p["y"], p["z"], p["x"], p["t"], list(p["ab"]), p["xi"]
        r61 = p["randomizer61"]
        yinv = pow(y, -1, N)
        negz = (-z) % N

        # inner_product_verify_impl
        dot = t
        negprod = (dot - (ab[0] * ab[2] + ab[1] * ab[3])) % N
        g_scalar = (g_scalar + (p["xip"] * negprod + p["p_offs"]) % N * randomizer) % N
        xsq = [value * value % N for value in xi]
        last = randomizer
        for value in xi:
            last = last * value % N
        abinv = [pow(ab[0], -1, N), pow(ab[1], -1, N), pow(ab[2], -1, N), pow(last, -1, N)]
        xsqinv_mask = (-abinv[0]) % N * abinv[3] % N
        for j in (3, 2, 1):
            prev = j - 1 if j == 2 else j & (j - 1)
            abinv[j - 1] = abinv[prev] * ab[j] % N
        xcache = [0] * 8
        xcache[0] = xsqinv_mask * pow(randomizer * ab[0], 2, N) % N
        xsqinv = [0] * lg
        xsqinvy = [0] * lg

        # the two callbacks over the generators
        g_exponent = negz * randomizer % N
        z_randomized = z * randomizer % N
        zsq = 0
        for idx in range(2 * n):
            cache_idx = popcount(idx)
            if cache_idx > 0:
                if idx % (n // 2) == 0:
                    abinv_idx = idx // (n // 2) - 1
                    if idx == n:
                        yv = yinv
                        prev_cache_idx = popcount(idx - 1)
                        for j in range(ctz(idx) - 1):
                            xsqinvy[j] = xsqinv[j] * yv % N
                            yv = yv * yv % N
                        abinv[2] = abinv[2] * yv % N
                    else:
                        prev_cache_idx = cache_idx - 1
                    xcache[cache_idx] = xcache[prev_cache_idx] * abinv[abinv_idx] % N
                elif idx < n:
                    xcache[cache_idx] = xcache[cache_idx - 1] * xsq[ctz(idx)] % N
                else:
                    xcache[cache_idx] = xcache[cache_idx - 1] * xsqinvy[ctz(idx)] % N
            term = xcache[cache_idx]
            if idx < n // 2 and cache_idx == lg - 1:
                xsqinv[ctz(~idx)] = xcache[cache_idx] * xsqinv_mask % N
            if idx < n:
                offset = g_exponent
            else:
                if idx == n:
                    zsq = z * z % N * randomizer % N
                offset = (zsq + z_randomized) % N
                zsq = zsq * yinv % N * 2 % N
            gen_scalars[idx] = (gen_scalars[idx] + term + offset) % N

        for real in range(2 * lg):
            sc = xsq[real // 2] if real % 2 == 0 else xsqinv[real // 2]
            out.append((sc * randomizer % N, p["lr"][real]))

        # the extra points of the range proof: H (summed), then A, S, T1, T2, V
        zz = z * z % N
        yn, twon = 0, 0
        for _ in range(n):
            yn = (yn * y + 1) % N
            twon = (twon * 2 + 1) % N
        h = ((z - zz) * yn + twon * (zz * negz % N) - t) % N * r61 % N
        h_scalar = (h_scalar + h * randomizer) % N
        out.append((randomizer, p["a"]))
        out.append((x * randomizer % N, p["s"]))
        out.append((x * r61 % N * randomizer % N, p["t1"]))
        out.append((x * x % N * r61 % N * randomizer % N, p["t2"]))
        out.append((zz * r61 % N * randomizer % N, p["v"]))
    fixed = [(gen_scalars[idx], gens[idx] if idx < n else gens[GENERATORS // 2 + idx - n])
             for idx in range(2 * n)]
    return fixed + [(g_scalar, G), (h_scalar, H)] + out


def verify_all(pairs, gens):
    """Whether every (commitment, proof) pair is valid: one multi-scalar
    multiplication for all of them."""
    try:
        total = None
        for sc, pt in terms([prepare(c, p) for c, p in pairs], gens):
            total = add(total, mul(sc, pt))
        return total is None
    except Refused:
        return False


def verify(commitment, proof, gens):
    return verify_all([(commitment, proof)], gens)


if __name__ == "__main__":
    import sys
    import time
    gens = generators()
    import os
    here = os.path.dirname(os.path.abspath(__file__))
    path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "..", "vectors", "genesis.vector")
    for line in open(path):
        commitment, proof = (bytes.fromhex(part) for part in line.split())
        start = time.time()
        good = verify(commitment, proof, gens)
        bad = bytearray(proof)
        bad[100] ^= 1
        print("valid" if good else "REFUSED", "| changed proof:",
              "refused" if not verify(commitment, bytes(bad), gens) else "ACCEPTED",
              "| %.1f s" % (time.time() - start))
