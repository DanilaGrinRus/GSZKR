//! Standalone verifier of a range proof receipt. No Grin code in it.
//!
//! A receipt container is `GRINRC1\0 | join journal (328) | receipt`; a point file is a
//! container with the output peaks and the bitmap of unspent leaves next to it (`open_point`). A valid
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
    /// The state body or the bitmap of a point file is not what the receipt commits to.
    Parts(&'static str),
}

impl fmt::Display for VerifyError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format => out.write_str("not a range proof receipt container"),
            Self::Image => out.write_str("the journal names another program than the pinned one"),
            Self::NotFromTheFirstLeaf => out.write_str("the receipt does not start at the first leaf"),
            Self::Proof(error) => write!(out, "the receipt does not verify: {error}"),
            Self::Parts(what) => write!(out, "range proof point: {what}"),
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
    // Reject non-succinct (e.g., nested CompositeReceipt) and impossible seal
    // lengths before invoking bincode, and read via Cursor so bincode 1.3
    // enforces the byte budget and rejects trailing bytes.
    if receipt.len() < 12 {
        return Err(VerifyError::Format);
    }
    if receipt[..4] != 1u32.to_le_bytes() {
        return Err(VerifyError::Proof("not a succinct receipt".into()));
    }
    let seal_words = u64::from_le_bytes(receipt[4..12].try_into().expect("8 bytes"));
    if seal_words == 0 || seal_words > ((receipt.len() - 12) / 4) as u64 {
        return Err(VerifyError::Format);
    }
    let mut cursor = std::io::Cursor::new(receipt);
    let receipt: Receipt = bincode::Options::deserialize_from(
        bincode::Options::with_limit(
            bincode::Options::with_fixint_encoding(bincode::DefaultOptions::new()),
            MAX_RECEIPT as u64,
        ),
        &mut cursor,
    )
    .map_err(|error| VerifyError::Proof(error.to_string()))?;
    if cursor.position() != cursor.get_ref().len() as u64 {
        return Err(VerifyError::Format);
    }
    if !matches!(receipt.inner, InnerReceipt::Succinct(_)) {
        return Err(VerifyError::Proof("not a succinct receipt".into()));
    }
    receipt.verify(image_words()).map_err(|error| VerifyError::Proof(error.to_string()))?;
    if receipt.journal.bytes != journal {
        return Err(VerifyError::Proof("the receipt carries another journal".into()));
    }
    Ok(VerifiedOutputs(journal[40 + STATE..].try_into().expect("a state")))
}

/// What a node needs next to a receipt, checked against it.
#[derive(Clone, Debug)]
pub struct RangeProofPoint {
    /// The receipt's end state.
    pub outputs: VerifiedOutputs,
    /// Peaks of the output MMR at the end of the walk, left to right. A node whose own
    /// output MMR holds these hashes at these places starts with the same leaves.
    pub output_peaks: Vec<[u8; 32]>,
    /// Which of the leaves were unspent: bit `i` is the highest bit of byte `i / 8` first.
    /// Every one of them has a range proof the receipt checked.
    pub bitmap: Vec<u8>,
}

impl RangeProofPoint {
    /// Whether leaf number `leaf` (from 0) was unspent, and so has a checked range proof.
    pub fn covers(&self, leaf: u64) -> bool {
        leaf < self.outputs.leaves() && self.bitmap[(leaf / 8) as usize] & (0x80 >> (leaf % 8)) != 0
    }
}

/// Peaks of an MMR as leaves are appended to it.
struct Peaks {
    leaves: u64,
    peaks: Vec<[u8; 32]>,
}

impl Peaks {
    fn nodes(leaves: u64) -> u64 {
        2 * leaves - u64::from(leaves.count_ones())
    }

    fn push(&mut self, data: &[u8]) {
        let mut position = Self::nodes(self.leaves);
        let mut node = hash(&[&position.to_be_bytes(), data]);
        let mut pending = self.leaves;
        while pending & 1 == 1 {
            position += 1;
            let left = self.peaks.pop().expect("a peak for every set bit");
            node = hash(&[&position.to_be_bytes(), &left, &node]);
            pending >>= 1;
        }
        self.peaks.push(node);
        self.leaves += 1;
    }

    fn root(&self) -> [u8; 32] {
        let Some((last, left)) = self.peaks.split_last() else {
            return [0; 32];
        };
        let size = Self::nodes(self.leaves).to_be_bytes();
        left.iter().rev().fold(*last, |right, peak| hash(&[&size, peak, &right]))
    }
}

/// Root of Grin's bitmap accumulator over a bitmap: an MMR over its 1024-bit chunks, up
/// to the last chunk with a set bit.
fn bitmap_root(bitmap: &[u8]) -> [u8; 32] {
    let mut chunks: Vec<[u8; 128]> = bitmap
        .chunks(128)
        .map(|part| {
            let mut chunk = [0u8; 128];
            chunk[..part.len()].copy_from_slice(part);
            chunk
        })
        .collect();
    while chunks.last().map_or(false, |chunk| chunk.iter().all(|byte| *byte == 0)) {
        chunks.pop();
    }
    let mut mmr = Peaks { leaves: 0, peaks: Vec::new() };
    for chunk in &chunks {
        mmr.push(chunk);
    }
    mmr.root()
}

/// Check a state body and a bitmap against the committed end state of a receipt, and
/// take the output peaks from the body.
///
/// The body is `leaves u64 | unspent u64 | output peaks | range proof peaks | ...`
/// (see `rangeproof-core`); its hash is the last field of the committed state.
fn check_parts(state: &VerifiedOutputs, body: &[u8], bitmap: &[u8]) -> Result<Vec<[u8; 32]>, VerifyError> {
    if hash(&[STATE_DOMAIN, body]) != state.0[112..] {
        return Err(VerifyError::Parts("the state body is not the one the receipt commits to"));
    }
    let leaves = state.leaves();
    let peaks = leaves.count_ones() as usize;
    if body.len() < 16 + 32 * peaks || body[..8] != leaves.to_be_bytes() || body[8..16] != state.unspent().to_be_bytes() {
        return Err(VerifyError::Parts("the state body does not start with the committed counts"));
    }
    let output_peaks: Vec<[u8; 32]> =
        body[16..16 + 32 * peaks].chunks_exact(32).map(|peak| peak.try_into().expect("32 bytes")).collect();
    // The peaks must bag to the committed root of the output MMR.
    let bagged = Peaks { leaves, peaks: output_peaks.clone() }.root();
    if bagged != state.output_pmmr_root() {
        return Err(VerifyError::Parts("the output peaks do not give the committed root"));
    }
    let bytes = usize::try_from((leaves + 7) / 8).map_err(|_| VerifyError::Format)?;
    if bitmap.len() != bytes || (leaves % 8 != 0 && bitmap[bytes - 1] & (0xff >> (leaves % 8)) != 0) {
        return Err(VerifyError::Parts("the bitmap is not as long as the walk"));
    }
    if bitmap_root(bitmap) != state.bitmap_root() {
        return Err(VerifyError::Parts("the bitmap is not the one the receipt commits to"));
    }
    let set: u64 = bitmap.iter().map(|byte| u64::from(byte.count_ones())).sum();
    if set != state.unspent() {
        return Err(VerifyError::Parts("the bitmap does not hold as many unspent outputs"));
    }
    Ok(output_peaks)
}

/// Verify a range proof point file:
/// `GRINRPT1 | container length u32 | container | body length u32 | state body | bitmap`.
pub fn open_point(bytes: &[u8]) -> Result<RangeProofPoint, VerifyError> {
    let take = |from: usize| -> Result<(usize, usize), VerifyError> {
        let length = bytes.get(from..from + 4).ok_or(VerifyError::Format)?;
        let length = u32::from_be_bytes(length.try_into().expect("4 bytes")) as usize;
        let end = (from + 4).checked_add(length).filter(|end| *end <= bytes.len()).ok_or(VerifyError::Format)?;
        Ok((from + 4, end))
    };
    if bytes.len() < 12 || &bytes[..8] != b"GRINRPT1" {
        return Err(VerifyError::Format);
    }
    let (container_from, container_to) = take(8)?;
    let outputs = verify(&bytes[container_from..container_to])?;
    let (body_from, body_to) = take(container_to)?;
    let bitmap = &bytes[body_to..];
    let output_peaks = check_parts(&outputs, &bytes[body_from..body_to], bitmap)?;
    Ok(RangeProofPoint { outputs, output_peaks, bitmap: bitmap.to_vec() })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_empty_state_is_the_one_of_the_programs() {
        // chain-genesis.expected: GRINRP1\0 | state before | state after
        let journal = std::fs::read("../../vectors/chain-genesis.expected").unwrap();
        assert_eq!(journal[8..8 + super::STATE], super::empty_state());
    }

    /// vectors/parts-*.bin: committed state | body length u32 | body | bitmap, from the model.
    #[test]
    fn the_parts_of_a_point_are_checked_against_the_committed_state() {
        for name in ["parts-two-chunks", "parts-empty-chunks"] {
            let data = std::fs::read(format!("../../vectors/{name}.bin")).unwrap();
            let state = super::VerifiedOutputs(data[..super::STATE].try_into().unwrap());
            let length = u32::from_be_bytes(data[super::STATE..super::STATE + 4].try_into().unwrap()) as usize;
            let (body, bitmap) = data[super::STATE + 4..].split_at(length);
            let peaks = super::check_parts(&state, body, bitmap).expect(name);
            assert_eq!(peaks.len(), state.leaves().count_ones() as usize);
            // any one bit of the bitmap, any one byte of the body
            for at in (0..bitmap.len()).step_by(41) {
                let mut bad = bitmap.to_vec();
                bad[at] ^= 0x80;
                assert!(super::check_parts(&state, body, &bad).is_err(), "{name}: bitmap byte {at}");
            }
            for at in (0..body.len()).step_by(29) {
                let mut bad = body.to_vec();
                bad[at] ^= 1;
                assert!(super::check_parts(&state, &bad, bitmap).is_err(), "{name}: body byte {at}");
            }
            assert!(super::check_parts(&state, body, &bitmap[..bitmap.len() - 1]).is_err());
        }
    }

    #[test]
    fn nested_composite_receipt_is_rejected_without_stack_overflow() {
        let mut container = Vec::with_capacity(8 + super::JOURNAL + 4 + 40_000 * 24);
        container.extend_from_slice(b"GRINRC1\0");
        container.extend_from_slice(b"GRINRR1\0");
        container.extend_from_slice(&super::JOIN_IMAGE);
        container.extend_from_slice(&super::empty_state());
        container.extend_from_slice(&super::empty_state());
        container.extend_from_slice(&0u32.to_le_bytes()); // InnerReceipt::Composite
        for _ in 0..40_000 {
            container.extend_from_slice(&0u64.to_le_bytes());
            container.extend_from_slice(&1u64.to_le_bytes());
            container.extend_from_slice(&0u32.to_le_bytes());
            container.extend_from_slice(&0u32.to_le_bytes());
        }
        assert!(matches!(super::verify(&container), Err(super::VerifyError::Proof(_))));
    }
}
