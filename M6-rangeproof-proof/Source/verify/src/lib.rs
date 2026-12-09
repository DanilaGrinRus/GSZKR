//! Standalone verifier of a range proof receipt. No Grin code in it.
//!
//! A receipt container is `GRINRC1\0 | join journal (328) | receipt`. A valid
//! one says: walking the output MMR from its first leaf to leaf number
//! `leaves`, every output marked unspent has a valid range proof, and the
//! walk ends with these three roots. `matches_header` then compares them with
//! what a Grin header names; the header itself has to come from somewhere
//! trusted, such as the header receipt.
#![forbid(unsafe_code)]

use blake2::{digest::consts::U32, Blake2b, Digest};
use risc0_zkvm::{InnerReceipt, Receipt};
use std::fmt;

/// Image ID of the join program this build accepts.
pub const JOIN_IMAGE: [u8; 32] = include!("image.rs");

const STATE: usize = 144;
const JOURNAL: usize = 8 + 32 + 2 * STATE;
const MAX_RECEIPT: usize = 2 * 1024 * 1024;
/// Largest container this verifier reads.
pub const MAX_CONTAINER_BYTES: usize = 8 + JOURNAL + MAX_RECEIPT;
const STATE_DOMAIN: &[u8] = b"GRIN range proof checkpoint v1";
/// Body of the state before the first leaf: five zero counts and an empty chunk.
const EMPTY_BODY: [u8; 8 + 8 + 8 + 8 + 128] = [0; 160];

#[derive(Debug)]
pub enum VerifyError {
    Format,
    Image,
    NotFromTheFirstLeaf,
    Proof(String),
}

impl fmt::Display for VerifyError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format => out.write_str("not a range proof receipt container"),
            Self::Image => out.write_str("the journal names another program than the pinned one"),
            Self::NotFromTheFirstLeaf => out.write_str("the receipt does not start at the first leaf"),
            Self::Proof(error) => write!(out, "the receipt does not verify: {error}"),
        }
    }
}

impl std::error::Error for VerifyError {}

fn hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Blake2b::<U32>::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

/// The end state of a verified receipt.
#[derive(Clone, Debug)]
pub struct VerifiedOutputs([u8; STATE]);

impl VerifiedOutputs {
    /// Leaves of the output MMR the walk covers, from the first.
    pub fn leaves(&self) -> u64 {
        u64::from_be_bytes(self.0[..8].try_into().expect("8 bytes"))
    }
    /// The same as an MMR size, which is what a header names.
    pub fn output_mmr_size(&self) -> u64 {
        2 * self.leaves() - u64::from(self.leaves().count_ones())
    }
    /// Root of the output MMR.
    pub fn output_pmmr_root(&self) -> [u8; 32] {
        self.0[8..40].try_into().expect("32 bytes")
    }
    /// Root of the range proof MMR: `range_proof_root` of a header.
    pub fn range_proof_root(&self) -> [u8; 32] {
        self.0[40..72].try_into().expect("32 bytes")
    }
    /// Root of the bitmap of unspent outputs.
    pub fn bitmap_root(&self) -> [u8; 32] {
        self.0[72..104].try_into().expect("32 bytes")
    }
    /// Unspent outputs, each with a checked range proof.
    pub fn unspent(&self) -> u64 {
        u64::from_be_bytes(self.0[104..112].try_into().expect("8 bytes"))
    }
    /// `output_root` as a header of version 3 or later names it.
    pub fn output_root(&self) -> [u8; 32] {
        hash(&[&self.output_mmr_size().to_be_bytes(), &self.output_pmmr_root(), &self.bitmap_root()])
    }
    /// Whether this is the state of a header (version 3 or later) with these three fields.
    pub fn matches_header(&self, output_mmr_size: u64, output_root: &[u8; 32], range_proof_root: &[u8; 32]) -> bool {
        self.output_mmr_size() == output_mmr_size
            && self.output_root() == *output_root
            && self.range_proof_root() == *range_proof_root
    }
}

fn empty_state() -> [u8; STATE] {
    let mut state = [0u8; STATE];
    state[112..].copy_from_slice(&hash(&[STATE_DOMAIN, &EMPTY_BODY]));
    state
}

fn image_words() -> [u32; 8] {
    core::array::from_fn(|i| u32::from_le_bytes(JOIN_IMAGE[4 * i..4 * i + 4].try_into().expect("4 bytes")))
}

/// Verify a receipt container against the pinned join program.
pub fn verify(container: &[u8]) -> Result<VerifiedOutputs, VerifyError> {
    if container.len() <= 8 + JOURNAL || container.len() > MAX_CONTAINER_BYTES || &container[..8] != b"GRINRC1\0" {
        return Err(VerifyError::Format);
    }
    let (journal, receipt) = container[8..].split_at(JOURNAL);
    if &journal[..8] != b"GRINRR1\0" {
        return Err(VerifyError::Format);
    }
    if journal[8..40] != JOIN_IMAGE {
        return Err(VerifyError::Image);
    }
    if journal[40..40 + STATE] != empty_state() {
        return Err(VerifyError::NotFromTheFirstLeaf);
    }
    let receipt: Receipt = bincode::deserialize(receipt).map_err(|error| VerifyError::Proof(error.to_string()))?;
    if !matches!(receipt.inner, InnerReceipt::Succinct(_)) {
        return Err(VerifyError::Proof("not a succinct receipt".into()));
    }
    receipt.verify(image_words()).map_err(|error| VerifyError::Proof(error.to_string()))?;
    if receipt.journal.bytes != journal {
        return Err(VerifyError::Proof("the receipt carries another journal".into()));
    }
    Ok(VerifiedOutputs(journal[40 + STATE..].try_into().expect("a state")))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_empty_state_is_the_one_of_the_programs() {
        // chain-genesis.expected: GRINRP1\0 | state before | state after
        let journal = std::fs::read("../../vectors/chain-genesis.expected").unwrap();
        assert_eq!(journal[8..8 + super::STATE], super::empty_state());
    }
}
