// Copyright 2021 The Grin Developers
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Simple implementation of the siphash 2-4 hashing function from
//! Jean-Philippe Aumasson and Daniel J. Bernstein.

// Parameters to the siphash block algorithm. Used by Cuckaroo but can be
// seen as a generic way to derive a hash within a block of them.
const SIPHASH_BLOCK_BITS: u64 = 6;
const SIPHASH_BLOCK_SIZE: u64 = 1 << SIPHASH_BLOCK_BITS;
const SIPHASH_BLOCK_MASK: u64 = SIPHASH_BLOCK_SIZE - 1;

// helper macro for left rotation
macro_rules! rotl {
	($num:expr, $shift:expr) => {
		$num = $num.rotate_left($shift as u32);
	};
}

/// Utility function to compute a single siphash 2-4 based on a seed and
/// a nonce
#[inline(always)]
pub fn siphash24(v: &[u64; 4], nonce: u64) -> u64 {
	let mut siphash = SipHash24::new(v);
	siphash.hash(nonce, 21); // 21 is standard rotation constant
	siphash.digest()
}

/// Builds a block of siphash values by repeatedly hashing from the nonce
/// truncated to its closest block start, up to the end of the block. Returns
/// the resulting hash at the nonce's position.
// RISC-V 32: specialize both rotations. The hash state is carried through
// every nonce of this block, including the unused prefix.
#[inline(always)]
pub fn siphash_block(v: &[u64; 4], nonce: u64, rot_e: u8, xor_all: bool) -> u64 {
    match (rot_e,xor_all) {
        (21,false) => stream::<21,false>(v,nonce),
        (25,false) => stream::<25,false>(v,nonce),
        (21,true)  => stream::<21,true>(v,nonce),
        _ => panic!("unsupported SipHash parameters"),
    }
}
#[inline(never)]
fn stream<const R:u8,const ALL:bool>(v:&[u64;4],nonce:u64)->u64 {
    if nonce<=u32::MAX as u64 {
        let first=(nonce as u32)&!63;
        let target=nonce as u32;
        let mut state=SipHash24::new(v);
        let mut out=0;
        for i in first..(first|63) {
            state.hash(i as u64,R);
            if if ALL { i>=target } else { i==target } {
                out ^= state.digest();
            }
        }
        state.hash((first|63) as u64,R);
        return out ^ state.digest();
    }
    let first=nonce & !SIPHASH_BLOCK_MASK;
    let wanted=nonce & SIPHASH_BLOCK_MASK;
    let mut state=SipHash24::new(v);
    let mut out=0;
    for i in 0..SIPHASH_BLOCK_SIZE {
        state.hash(first+i,R);
        if if ALL { i>=wanted } else { i==wanted || i==SIPHASH_BLOCK_MASK } {
            out ^= state.digest();
        }
    }
    out
}
/// Implements siphash 2-4 specialized for a 4 u64 array key and a u64 nonce
/// that can be used for a single or multiple repeated hashing.
///
/// The siphash structure is represented by a vector of four 64-bits words
/// that we simply reference by their position. A hashing round consists of
/// a series of arithmetic operations on those words, while the resulting
/// hash digest is an xor of xor on them.
///
/// Note that this implementation is only secure if it's already fed words
/// output from a previous hash function (in our case blake2).
pub struct SipHash24(u64, u64, u64, u64);

impl SipHash24 {
	/// Create a new siphash context
	#[inline(always)]
    pub fn new(v: &[u64; 4]) -> SipHash24 {
		SipHash24(v[0], v[1], v[2], v[3])
	}

	/// One siphash24 hashing, consisting of 2 and then 4 rounds
	#[inline(always)]
    pub fn hash(&mut self, nonce: u64, rot_e: u8) {
		self.3 ^= nonce;
		self.round(rot_e);
		self.round(rot_e);

		self.0 ^= nonce;
		self.2 ^= 0xff;

		self.round(rot_e);
        self.round(rot_e);
        self.round(rot_e);
        self.round(rot_e);

	}

	/// Resulting hash digest
	#[inline(always)]
    pub fn digest(&self) -> u64 {
		(self.0 ^ self.1) ^ (self.2 ^ self.3)
	}

	#[inline(always)]
    fn round(&mut self, rot_e: u8) {
		self.0 = self.0.wrapping_add(self.1);
		self.2 = self.2.wrapping_add(self.3);
		rotl!(self.1, 13);
		rotl!(self.3, 16);
		self.1 ^= self.0;
		self.3 ^= self.2;
		rotl!(self.0, 32);
		self.2 = self.2.wrapping_add(self.1);
		self.0 = self.0.wrapping_add(self.3);
		rotl!(self.1, 17);
		rotl!(self.3, rot_e);
		self.1 ^= self.2;
		self.3 ^= self.0;
		rotl!(self.2, 32);
	}
}

#[cfg(test)]
mod test {
	use super::*;

	#[test]
	fn hash_some() {
		assert_eq!(siphash24(&[1, 2, 3, 4], 10), 928382149599306901);
		assert_eq!(siphash24(&[1, 2, 3, 4], 111), 10524991083049122233);
		assert_eq!(siphash24(&[9, 7, 6, 7], 12), 1305683875471634734);
		assert_eq!(siphash24(&[9, 7, 6, 7], 10), 11589833042187638814);
	}

	#[test]
	fn hash_block() {
		assert_eq!(
			siphash_block(&[1, 2, 3, 4], 10, 21, false),
			1182162244994096396
		);
		assert_eq!(
			siphash_block(&[1, 2, 3, 4], 123, 21, false),
			11303676240481718781
		);
		assert_eq!(
			siphash_block(&[9, 7, 6, 7], 12, 21, false),
			4886136884237259030
		);
	}
}
