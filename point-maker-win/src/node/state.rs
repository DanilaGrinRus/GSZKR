// SPDX-License-Identifier: MIT OR Apache-2.0
// M6 host planner adapted from rangeproof-core 20261215. No proof acceptance here.
//! The chain-bound program: range proofs checked along Grin's output MMR.
//!
//! A batch walks the leaves of the output MMR in order. An item is either an
//! unspent output with its range proof, or a pruned subtree (2^height spent
//! leaves) given by its two hashes. After the last leaf the state names the
//! roots a Grin header commits to:
//!
//! ```text
//! range_proof_root = range proof MMR root
//! output_root      = H(output_mmr_size | output MMR root | bitmap root)
//! ```
//!
//! The bitmap root is what ties "unspent" to the chain: an unspent output
//! passed off as pruned changes the bitmap, and with it `output_root`.
//!
//! The same rules are written independently in `model/chain_model.py`; the
//! tests compare the two on every file `vectors/chain-*`.
const PROOF: usize = 675;
use blake2::{digest::consts::U32, Blake2b, Digest};

/// Bits in a chunk of Grin's bitmap accumulator.
const CHUNK_BITS: u64 = 1024;
const CHUNK_BYTES: usize = 128;
/// Bytes a journal carries for a state:
/// `leaves u64 | output MMR root | range proof MMR root | bitmap root | unspent u64 | hash of the state body`.
pub const STATE: usize = 8 + 32 + 32 + 32 + 8 + 32;
/// First bytes of the leaf program's journal.
pub const LEAF_MAGIC: &[u8; 8] = b"GRINRP1\0";
pub type Hash = [u8; 32];

fn hash(parts: &[&[u8]]) -> Hash {
    let mut hasher = Blake2b::<U32>::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

/// MMR nodes in a tree of that many leaves.
fn nodes(leaves: u64) -> u64 {
    2 * leaves - u64::from(leaves.count_ones())
}

/// Peaks of an MMR to which leaves and whole subtrees are appended.
#[derive(Clone)]
struct Mmr {
    leaves: u64,
    peaks: Vec<Hash>,
}

impl Mmr {
    fn push_subtree(&mut self, height: u8, mut node: Hash) -> Option<()> {
        if height > 62 || self.leaves >= 1 << 62 || self.leaves % (1u64 << height) != 0 {
            return None;
        }
        let mut position = nodes(self.leaves) + (2u64 << height) - 2;
        let mut pending = self.leaves >> height;
        while pending & 1 == 1 {
            position += 1;
            let left = self.peaks.pop()?;
            node = hash(&[&position.to_be_bytes(), &left, &node]);
            pending >>= 1;
        }
        self.peaks.push(node);
        self.leaves += 1u64 << height;
        Some(())
    }

    fn push_leaf(&mut self, parts: &[&[u8]]) -> Option<()> {
        let position = nodes(self.leaves).to_be_bytes();
        let mut hasher = Blake2b::<U32>::new();
        hasher.update(position);
        for part in parts {
            hasher.update(part);
        }
        self.push_subtree(0, hasher.finalize().into())
    }

    fn root(&self) -> Hash {
        let Some((last, left)) = self.peaks.split_last() else {
            return [0; 32];
        };
        let size = nodes(self.leaves).to_be_bytes();
        left.iter()
            .rev()
            .fold(*last, |right, peak| hash(&[&size, peak, &right]))
    }
}

/// Where a walk over the output MMR stands.
#[derive(Clone)]
pub struct State {
    outputs: Mmr,
    proofs: Mmr,
    /// Bitmap chunks appended so far.
    chunks: Mmr,
    /// Whole empty chunks not appended yet: they are, once a later chunk has a bit.
    empty: u64,
    partial: [u8; CHUNK_BYTES],
    unspent: u64,
}

impl State {
    /// The state before the first leaf.
    pub fn empty() -> State {
        let none = || Mmr {
            leaves: 0,
            peaks: Vec::new(),
        };
        State {
            outputs: none(),
            proofs: none(),
            chunks: none(),
            empty: 0,
            partial: [0; CHUNK_BYTES],
            unspent: 0,
        }
    }

    /// Leaves walked so far.
    pub fn leaves(&self) -> u64 {
        self.outputs.leaves
    }

    pub fn body(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.leaves().to_be_bytes());
        out.extend_from_slice(&self.unspent.to_be_bytes());
        for peak in self.outputs.peaks.iter().chain(&self.proofs.peaks) {
            out.extend_from_slice(peak);
        }
        out.extend_from_slice(&self.chunks.leaves.to_be_bytes());
        for peak in &self.chunks.peaks {
            out.extend_from_slice(peak);
        }
        out.extend_from_slice(&self.empty.to_be_bytes());
        out.extend_from_slice(&self.partial);
        out
    }

    fn close_chunk(&mut self) -> Option<()> {
        if self.partial.iter().any(|byte| *byte != 0) {
            for _ in 0..self.empty {
                self.chunks.push_leaf(&[&[0u8; CHUNK_BYTES]])?;
            }
            let chunk = self.partial;
            self.chunks.push_leaf(&[&chunk])?;
            self.empty = 0;
            self.partial = [0; CHUNK_BYTES];
        } else {
            self.empty += 1;
        }
        Some(())
    }

    /// Append `count` equal bits to the bitmap. Called before the MMRs move.
    fn bits(&mut self, mut count: u64, value: bool) -> Option<()> {
        let mut at = self.leaves() % CHUNK_BITS;
        while count > 0 {
            if at == 0 && !value && count >= CHUNK_BITS {
                self.empty += count / CHUNK_BITS;
                count %= CHUNK_BITS;
                continue;
            }
            let take = (CHUNK_BITS - at).min(count);
            if value {
                for bit in at..at + take {
                    self.partial[(bit / 8) as usize] |= 0x80 >> (bit % 8);
                }
            }
            at += take;
            count -= take;
            if at == CHUNK_BITS {
                self.close_chunk()?;
                at = 0;
            }
        }
        Some(())
    }

    pub fn push_unspent(&mut self, features: u8, commitment: &[u8], proof: &[u8]) -> Option<()> {
        if features > 1 {
            return None;
        }
        self.bits(1, true)?;
        self.outputs.push_leaf(&[&[features], commitment])?;
        self.proofs
            .push_leaf(&[&(PROOF as u64).to_be_bytes(), proof])?;
        self.unspent += 1;
        Some(())
    }

    pub fn push_pruned(&mut self, height: u8, output: Hash, proof: Hash) -> Option<()> {
        if height > 62 || self.leaves() % (1u64 << height) != 0 {
            return None;
        }
        self.bits(1u64 << height, false)?;
        self.outputs.push_subtree(height, output)?;
        self.proofs.push_subtree(height, proof)
    }

    /// Root of the bitmap accumulator as Grin builds it for the leaves so far.
    pub fn bitmap_root(&self) -> Hash {
        let mut chunks = self.chunks.clone();
        if self.partial.iter().any(|byte| *byte != 0) {
            for _ in 0..self.empty {
                chunks.push_leaf(&[&[0u8; CHUNK_BYTES]]);
            }
            chunks.push_leaf(&[&self.partial]);
        }
        chunks.root()
    }

    /// The bytes a journal carries for this state.
    pub fn committed(&self) -> [u8; STATE] {
        let mut out = [0u8; STATE];
        out[..8].copy_from_slice(&self.leaves().to_be_bytes());
        out[8..40].copy_from_slice(&self.outputs.root());
        out[40..72].copy_from_slice(&self.proofs.root());
        out[72..104].copy_from_slice(&self.bitmap_root());
        out[104..112].copy_from_slice(&self.unspent.to_be_bytes());
        out[112..].copy_from_slice(&hash(&[b"GRIN range proof checkpoint v1", &self.body()]));
        out
    }
}

/// What a header of version 3 or later names as `output_root`, from a committed state.
pub fn header_output_root(state: &[u8; STATE]) -> Hash {
    let leaves = u64::from_be_bytes(state[..8].try_into().expect("8 bytes"));
    hash(&[&nodes(leaves).to_be_bytes(), &state[8..40], &state[72..104]])
}
