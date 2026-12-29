// SPDX-License-Identifier: Apache-2.0
//! SipHash-2-4 as Grin's proof of work uses it, for the RISC Zero cycle table
//! (see b2.rs). The results are those of `core/src/pow/siphash.rs` of Grin.

/// Rotation left by n < 32 of a 64-bit word; scale is 2^n.
#[cfg(target_os = "zkvm")]
#[inline(always)]
fn left(x: u64, n: u32, scale: u32) -> u64 {
    #[inline(always)]
    fn high(x: u32, scale: u32) -> u32 {
        let out;
        // SAFETY: a register-only instruction without side effects.
        unsafe {
            core::arch::asm!("mulhu {o}, {x}, {s}", o = lateout(reg) out, x = in(reg) x, s = in(reg) scale,
                options(pure, nomem, nostack, preserves_flags))
        };
        out
    }
    let (l, h) = (x as u32, (x >> 32) as u32);
    let low = (l << n).wrapping_add(high(h, scale));
    let top = (h << n).wrapping_add(high(l, scale));
    u64::from(low) | (u64::from(top) << 32)
}
#[cfg(not(target_os = "zkvm"))]
fn left(x: u64, n: u32, _: u32) -> u64 {
    x.rotate_left(n)
}

struct State(u64, u64, u64, u64);

impl State {
    #[inline(always)]
    fn round<const E: u32>(&mut self) {
        self.0 = self.0.wrapping_add(self.1);
        self.2 = self.2.wrapping_add(self.3);
        self.1 = left(self.1, 13, 1 << 13) ^ self.0;
        self.3 = left(self.3, 16, 1 << 16) ^ self.2;
        self.0 = self.0.rotate_left(32);
        self.2 = self.2.wrapping_add(self.1);
        self.0 = self.0.wrapping_add(self.3);
        self.1 = left(self.1, 17, 1 << 17) ^ self.2;
        self.3 = left(self.3, E, 1 << E) ^ self.0;
        self.2 = self.2.rotate_left(32);
    }
    #[inline(always)]
    fn hash<const E: u32>(&mut self, nonce: u64) {
        self.3 ^= nonce;
        self.round::<E>();
        self.round::<E>();
        self.0 ^= nonce;
        self.2 ^= 0xff;
        self.round::<E>();
        self.round::<E>();
        self.round::<E>();
        self.round::<E>();
    }
    #[inline(always)]
    fn digest(&self) -> u64 {
        self.0 ^ self.1 ^ self.2 ^ self.3
    }
}

#[inline(never)]
pub fn siphash24(v: &[u64; 4], nonce: u64) -> u64 {
    let mut state = State(v[0], v[1], v[2], v[3]);
    state.hash::<21>(nonce);
    state.digest()
}

/// The 64 chained hashes of a block, as `siphash_block` of Grin: the hash of
/// `nonce` xored with the hashes after it (with the last one only, unless
/// `xor_all`). Hashes that do not enter the result are not extracted.
#[inline(never)]
fn block<const E: u32>(v: &[u64; 4], nonce: u64, xor_all: bool) -> u64 {
    let (first, wanted) = (nonce & !63, nonce & 63);
    let mut state = State(v[0], v[1], v[2], v[3]);
    let mut i = 0;
    while i < wanted {
        state.hash::<E>(first + i);
        i += 1;
    }
    state.hash::<E>(first + wanted);
    let mut xor = state.digest();
    i = wanted + 1;
    while i < 64 {
        state.hash::<E>(first + i);
        if xor_all || i == 63 {
            xor ^= state.digest();
        }
        i += 1;
    }
    xor
}

pub fn siphash_block(v: &[u64; 4], nonce: u64, rot_e: u8, xor_all: bool) -> u64 {
    match rot_e {
        21 => block::<21>(v, nonce, xor_all),
        25 => block::<25>(v, nonce, xor_all),
        _ => panic!("rotation"),
    }
}
