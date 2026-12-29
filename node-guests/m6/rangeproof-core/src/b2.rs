// SPDX-License-Identifier: Apache-2.0
//! BLAKE2b-256 (RFC 7693, no key) tuned for the RISC Zero cycle table.
//!
//! In the zkVM xor, or and right shifts take two cycles, additions, left
//! shifts, comparisons and multiplications take one. A right shift by 32-n is
//! therefore the high half of a product with 2^n, the two parts of a rotation
//! are added (they never overlap), and a top bit is read with a signed
//! comparison. `b2_gen.py` writes the rounds this way and allocates registers.
//! Outside the zkVM the rounds are plain Rust. node-guests/check compares both
//! with the `blake2` crate.
#![allow(dead_code)]

pub type Hash = [u8; 32];

const IV: [u64; 8] = [
    0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
    0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
];
/// Digest of 32 bytes, no key, fanout and depth 1.
const H0: u64 = IV[0] ^ 0x0101_0020;

const SIGMA: [[u8; 16]; 12] = [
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
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
];

#[cfg(target_os = "zkvm")]
core::arch::global_asm!(include_str!("b2.s"));
#[cfg(target_os = "zkvm")]
extern "C" {
    /// Twelve rounds over the sixteen little-endian words of `v`.
    fn b2_rounds(v: *mut u64, m: *const u64);
}
#[cfg(target_os = "zkvm")]
fn rounds(v: &mut [u64; 16], m: &[u64; 16]) {
    // SAFETY: the routine reads and writes exactly these two arrays, needs
    // word alignment and restores every register the caller expects.
    unsafe { b2_rounds(v.as_mut_ptr(), m.as_ptr()) }
}

#[cfg(not(target_os = "zkvm"))]
fn rounds(v: &mut [u64; 16], m: &[u64; 16]) {
    let mut g = |a: usize, b: usize, c: usize, d: usize, x: u64, y: u64| {
        v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
        v[d] = (v[d] ^ v[a]).rotate_right(32);
        v[c] = v[c].wrapping_add(v[d]);
        v[b] = (v[b] ^ v[c]).rotate_right(24);
        v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
        v[d] = (v[d] ^ v[a]).rotate_right(16);
        v[c] = v[c].wrapping_add(v[d]);
        v[b] = (v[b] ^ v[c]).rotate_right(63);
    };
    for s in &SIGMA {
        let w = |i: usize| m[usize::from(s[i])];
        g(0, 4, 8, 12, w(0), w(1));
        g(1, 5, 9, 13, w(2), w(3));
        g(2, 6, 10, 14, w(4), w(5));
        g(3, 7, 11, 15, w(6), w(7));
        g(0, 5, 10, 15, w(8), w(9));
        g(1, 6, 11, 12, w(10), w(11));
        g(2, 7, 8, 13, w(12), w(13));
        g(3, 4, 9, 14, w(14), w(15));
    }
}

/// One block that is not the last one.
fn middle(h: &mut [u64; 8], m: &[u64; 16], total: u64) {
    let mut v = [
        h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7],
        IV[0], IV[1], IV[2], IV[3], IV[4] ^ total, IV[5], IV[6], IV[7],
    ];
    rounds(&mut v, m);
    for i in 0..8 {
        h[i] ^= v[i] ^ v[i + 8];
    }
}

/// The last block: only the 32 bytes of the digest are needed.
fn last(h: &[u64; 8], m: &[u64; 16], total: u64) -> [u64; 4] {
    let mut v = [
        h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7],
        IV[0], IV[1], IV[2], IV[3], IV[4] ^ total, IV[5], !IV[6], IV[7],
    ];
    rounds(&mut v, m);
    core::array::from_fn(|i| h[i] ^ v[i] ^ v[i + 8])
}

const START: [u64; 8] = [H0, IV[1], IV[2], IV[3], IV[4], IV[5], IV[6], IV[7]];

fn words(raw: &Hash) -> [u64; 4] {
    core::array::from_fn(|i| u64::from_le_bytes(raw[8 * i..8 * i + 8].try_into().unwrap()))
}
fn bytes(w: [u64; 4]) -> Hash {
    let mut out = [0; 32];
    for (to, from) in out.chunks_exact_mut(8).zip(w) {
        to.copy_from_slice(&from.to_le_bytes());
    }
    out
}

/// Hash of an MMR parent, or of one bagging step with the MMR size as index.
pub fn parent(index: u64, left: &Hash, right: &Hash) -> Hash {
    let (l, r) = (words(left), words(right));
    let m = [index.swap_bytes(), l[0], l[1], l[2], l[3], r[0], r[1], r[2], r[3], 0, 0, 0, 0, 0, 0, 0];
    bytes(last(&START, &m, 72))
}

/// Root of the peaks, right to left. The running value stays in words.
pub fn bag(size: u64, peaks: &[Hash]) -> Hash {
    let Some((first, left)) = peaks.split_last() else {
        return [0; 32];
    };
    let mut m = [0u64; 16];
    m[0] = size.swap_bytes();
    m[5..9].copy_from_slice(&words(first));
    for peak in left.iter().rev() {
        m[1..5].copy_from_slice(&words(peak));
        let next = last(&START, &m, 72);
        m[5..9].copy_from_slice(&next);
    }
    bytes([m[5], m[6], m[7], m[8]])
}

/// Hash of the concatenated parts, any length.
pub fn hash(parts: &[&[u8]]) -> Hash {
    let mut h = START;
    let mut block = [0u64; 16];
    let (mut used, mut total) = (0usize, 0u64);
    for part in parts {
        let mut part = *part;
        while !part.is_empty() {
            if used == 128 {
                total += 128;
                middle(&mut h, &block, total);
                block = [0; 16];
                used = 0;
            }
            let take = part.len().min(128 - used);
            put(&mut block, used, &part[..take]);
            used += take;
            part = &part[take..];
        }
    }
    total += used as u64;
    bytes(last(&h, &block, total))
}

/// Copies bytes into the little-endian words of a block.
fn put(block: &mut [u64; 16], at: usize, data: &[u8]) {
    #[cfg(target_endian = "little")]
    {
        assert!(at <= 128 && data.len() <= 128 - at);
        // SAFETY: 128 initialised bytes without padding; the range was checked.
        let raw = unsafe { core::slice::from_raw_parts_mut(block.as_mut_ptr().cast::<u8>(), 128) };
        raw[at..at + data.len()].copy_from_slice(data);
    }
    #[cfg(target_endian = "big")]
    compile_error!("little-endian only");
}
