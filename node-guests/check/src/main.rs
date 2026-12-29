#![no_main]
// SPDX-License-Identifier: Apache-2.0
//! Not a proof program: compares the tuned hashes with the crate `blake2` and
//! with Grin's own SipHash in the same machine that runs the proof programs.
//! Input: seed u64 (little-endian). Journal: the number of comparisons and a
//! digest of all results, so that two builds can also be compared.
#[path = "../../../M2-programs/Source/header-proof-bench/guest/src/b2.rs"]
mod b2;
#[path = "../../../M2-programs/Source/vendor/grin/core/src/pow/siphash.rs"]
#[allow(dead_code)]
mod plain;
#[path = "../../../M2-programs/Source/header-proof-bench/guest/src/sip.rs"]
mod sip;
use blake2::{digest::consts::U32, Blake2b, Digest};
use risc0_zkvm::guest::env;
risc0_zkvm::guest::entry!(main);

struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        // Extreme words show carry and sign errors sooner than random ones.
        match z >> 61 {
            0 => 0,
            1 => u64::MAX,
            2 => 0x8000_0000_8000_0000,
            3 => 0x7fff_ffff_ffff_ffff,
            _ => z ^ (z >> 31),
        }
    }
    fn hash(&mut self) -> [u8; 32] {
        let mut out = [0; 32];
        for word in out.chunks_exact_mut(8) {
            word.copy_from_slice(&self.next().to_le_bytes());
        }
        out
    }
}

fn reference(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Blake2b::<U32>::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn main() {
    let mut seed = [0; 8];
    env::read_slice(&mut seed);
    let mut random = Random(u64::from_le_bytes(seed));
    let mut all = Blake2b::<U32>::new();
    let mut count = 0u32;
    let mut same = |left: &[u8], right: &[u8]| {
        assert_eq!(left, right);
        all.update(left);
        count += 1;
    };
    let mut data = Vec::new();
    while data.len() < 600 {
        data.extend(random.next().to_le_bytes());
    }
    // Every length around the block borders, whole and in unaligned parts.
    for length in (0..=20).chain(100..=140).chain(240..=262).chain(376..=390).chain([511, 512, 513]) {
        let text = &data[length % 7..][..length];
        same(&b2::hash(&[text]), &reference(&[text]));
        let (a, b) = text.split_at(length / 3);
        let (b, c) = b.split_at(b.len() / 2);
        same(&b2::hash(&[a, b, &[], c]), &reference(&[text]));
    }
    let mut peaks = Vec::new();
    for _ in 0..40 {
        let (index, left, right) = (random.next(), random.hash(), random.hash());
        same(&b2::parent(index, &left, &right), &reference(&[&index.to_be_bytes(), &left, &right]));
        peaks.push(left);
    }
    for length in [0, 1, 2, 3, 11, 22, 32] {
        let size = random.next();
        let want = match peaks[..length].split_last() {
            None => [0; 32],
            Some((last, rest)) => rest.iter().rev().fold(*last, |right, left| reference(&[&size.to_be_bytes(), left, &right])),
        };
        same(&b2::bag(size, &peaks[..length]), &want);
    }
    for _ in 0..200 {
        let keys = core::array::from_fn(|_| random.next());
        let nonce = random.next();
        same(&sip::siphash24(&keys, nonce).to_le_bytes(), &plain::siphash24(&keys, nonce).to_le_bytes());
    }
    for turn in 0..70u64 {
        let keys = core::array::from_fn(|_| random.next());
        let nonce = (random.next() & !63) | (turn % 64);
        for rotation in [21, 25] {
            for all in [false, true] {
                let want = plain::siphash_block(&keys, nonce, rotation, all);
                same(&sip::siphash_block(&keys, nonce, rotation, all).to_le_bytes(), &want.to_le_bytes());
            }
        }
    }
    let mut journal = count.to_le_bytes().to_vec();
    journal.extend(all.finalize());
    env::commit_slice(&journal);
}
