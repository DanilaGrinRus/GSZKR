"""Python model of the kernel proof: what the kernel program must check and commit.

A kernel is taken in the fixed 114-byte form Grin hashes it in:
    features u8 | fee u64 | lock u64 | excess 33 bytes | signature 64 bytes
(fee and lock are zero where the kind of kernel has none; for a no-recent-
duplicate kernel the last two bytes of lock hold the relative height).

For every kernel, in the order of the kernel MMR:
  1. the signature is a valid Grin single signature of the kernel's message
     under its excess taken as a public key;
  2. the kernel is appended to the kernel MMR;
  3. its excess is added to the running sum.
"""
from hashlib import blake2b, sha256

P = 2**256 - 2**32 - 977
N = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
G = (0x79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798,
     0x483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8)
KERNEL = 114
PLAIN, COINBASE, HEIGHT_LOCKED, NO_RECENT_DUPLICATE = 0, 1, 2, 3


def digest(*parts):
    h = blake2b(digest_size=32)
    for part in parts:
        h.update(part)
    return h.digest()


def word(value):
    return value.to_bytes(8, "big")


# --- secp256k1, affine, None is the point at infinity -----------------------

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
    result = None
    while k:
        if k & 1:
            result = add(result, point)
        point = add(point, point)
        k >>= 1
    return result


def is_square(value):
    return pow(value, (P - 1) // 2, P) == 1


def lift_square_y(x):
    """The point with this x whose y is a quadratic residue (secp256k1_ge_set_xquad)."""
    y = pow((x * x * x + 7) % P, (P + 1) // 4, P)
    if y * y % P != (x * x * x + 7) % P:
        raise ValueError("x is not on the curve")
    return x, y if is_square(y) else P - y


def excess_point(commitment):
    """A Pedersen commitment as a curve point: bit 0 of the first byte negates the square-y point."""
    if len(commitment) != 33 or commitment[0] not in (8, 9):
        raise ValueError("not a commitment")
    x = int.from_bytes(commitment[1:], "big")
    if x >= P:
        raise ValueError("x out of range")
    x, y = lift_square_y(x)
    return x, P - y if commitment[0] & 1 else y


def compressed(point):
    return bytes([2 + (point[1] & 1)]) + point[0].to_bytes(32, "big")


# --- the kernel rules -----------------------------------------------------

def message(kernel):
    """The 32-byte message a kernel signs (KernelFeatures::kernel_sig_msg)."""
    kind, fee, lock = kernel[0], kernel[1:9], kernel[9:17]
    if kind == PLAIN and lock == bytes(8):
        return digest(bytes([kind]), fee)
    if kind == COINBASE and fee + lock == bytes(16):
        return digest(bytes([kind]))
    if kind == HEIGHT_LOCKED:
        return digest(bytes([kind]), fee, lock)
    if kind == NO_RECENT_DUPLICATE and lock[:6] == bytes(6):
        return digest(bytes([kind]), fee, lock[6:])
    raise ValueError("unknown kind of kernel or non-zero unused field")


def signature_valid(kernel):
    """secp256k1_aggsig_verify_single with the excess as key and as key in the hash."""
    try:
        key = excess_point(kernel[17:50])
        text = message(kernel)
    except ValueError:
        return False
    r_x = int.from_bytes(kernel[50:82], "big")
    s = int.from_bytes(kernel[82:114], "big")
    if r_x >= P or s >= N or kernel[50:82] == bytes(32):
        return False
    e = int.from_bytes(sha256(kernel[50:82] + compressed(key) + text).digest(), "big")
    if e >= N:
        return False
    point = add(mul(s, G), mul(N - e, key))            # sG - eP must be R
    return point is not None and point[0] == r_x and is_square(point[1])


def nodes(leaves):
    return 2 * leaves - bin(leaves).count("1")


def root(leaves, peaks):
    if not peaks:
        return bytes(32)
    right, *rest = reversed(peaks)
    for peak in rest:
        right = digest(word(nodes(leaves)), peak, right)
    return right


def append(kernel, leaves, peaks):
    """Add the kernel as leaf number `leaves` (from 0) to the kernel MMR."""
    position = nodes(leaves)
    node = digest(word(position), kernel)
    pending = leaves
    while pending & 1:
        position += 1
        node = digest(word(position), peaks.pop(), node)
        pending >>= 1
    peaks.append(node)


def state(leaves, peaks, total):
    """The 105 bytes the program commits for a position in the kernel MMR:
    leaves u64 | MMR root | sum of excesses (33 bytes, zero before the first) | hash of the peaks."""
    point = bytes(33) if total is None else compressed(total)
    return word(leaves) + root(leaves, peaks) + point + digest(b"GRIN kernel checkpoint v1", *peaks)


def advance(kernels, leaves, peaks, total):
    """Check and apply kernels; returns the new (leaves, total). Raises on a bad kernel."""
    for kernel in kernels:
        if len(kernel) != KERNEL or not signature_valid(kernel):
            raise ValueError(f"kernel {leaves} is not valid")
        append(kernel, leaves, peaks)
        total = add(total, excess_point(kernel[17:50]))
        leaves += 1
    return leaves, total
