// SPDX-License-Identifier: MIT OR Apache-2.0
// From GrinSight 8803546, Source/chain/kernel-verify. Standalone Mainnet verification only.
//! Standalone verifier of the kernel receipt. No Grin code and no wallet state.
//!
//! A receipt container is `GRINKP1\0 | journal (250 bytes) | receipt`. The
//! journal is the one of the join program:
//! `GRINKR1\0 | image ID (32) | start state (105) | end state (105)`, where a
//! state is `kernels u64 | MMR root (32) | sum of excesses (33) | hash of the peaks (32)`.
//!
//! `verify` accepts a container only if
//! * the receipt is a succinct receipt of the pinned join program,
//! * the journal names that same program,
//! * the start state is the empty one: no kernels, so the receipt covers
//!   every kernel from the first.
//!
//! What it then says: the kernels of the MMR with this root, in MMR order, all
//! carry valid signatures, and their excesses add up to this sum. It does not
//! say that this MMR belongs to any chain: compare `kernels()` and `root()`
//! with `kernel_mmr_size` and `kernel_root` of a header you trust.
#![forbid(unsafe_code)]

use bincode::Options;
use blake2::{digest::consts::U32, Blake2b, Digest};
use risc0_zkvm::{InnerReceipt, Receipt};
use std::fmt;

/// The pinned image ID of the join program.
pub const JOIN_IMAGE: [u8; 32] = [
    195, 244, 5, 208, 96, 81, 10, 230, 237, 239, 47, 128, 76, 103, 57, 58, 57, 122, 255, 36, 205,
    173, 54, 197, 54, 87, 73, 171, 74, 38, 169, 86,
];

const STATE: usize = 105;
const JOURNAL: usize = 8 + 32 + 2 * STATE;
const MAX_RECEIPT: usize = 2 * 1024 * 1024;
/// A container is never longer than this.
pub const MAX_CONTAINER_BYTES: usize = 8 + JOURNAL + MAX_RECEIPT;
/// Container plus the outer framing and at most 64 MMR peaks.
pub const MAX_POINT_BYTES: usize = MAX_CONTAINER_BYTES + 13 + 64 * 32;
const PEAKS_DOMAIN: &[u8] = b"GRIN kernel checkpoint v1";

/// Why a container or a point was refused.
#[derive(Debug)]
pub enum VerifyError {
    /// Not the expected layout.
    Format,
    /// The journal names another program than the pinned one.
    Image,
    /// The receipt does not start at the empty state.
    NotFromTheFirstKernel,
    /// The receipt does not verify, or carries another journal.
    Proof(String),
    /// The peaks of a point are not the ones the receipt commits to.
    Peaks,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format => out.write_str("not a kernel receipt container"),
            Self::Image => out.write_str("the journal names another program than the pinned one"),
            Self::NotFromTheFirstKernel => {
                out.write_str("the receipt does not start at the first kernel")
            }
            Self::Proof(error) => write!(out, "the receipt does not verify: {error}"),
            Self::Peaks => out.write_str("the peaks are not the ones the receipt commits to"),
        }
    }
}

impl std::error::Error for VerifyError {}

/// The end state of a verified receipt.
#[derive(Clone, Debug)]
pub struct VerifiedKernels([u8; STATE]);

impl VerifiedKernels {
    /// How many kernels the receipt covers, from the first.
    pub fn kernels(&self) -> u64 {
        u64::from_be_bytes(self.0[..8].try_into().expect("8 bytes"))
    }
    /// Root of the kernel MMR over exactly those kernels.
    pub fn root(&self) -> [u8; 32] {
        self.0[8..40].try_into().expect("32 bytes")
    }
    /// Sum of their excesses: a compressed secp256k1 point (02/03 | x).
    pub fn sum(&self) -> [u8; 33] {
        self.0[40..73].try_into().expect("33 bytes")
    }
    /// Hash of the MMR peaks after those kernels.
    pub fn peaks_commitment(&self) -> [u8; 32] {
        self.0[73..].try_into().expect("32 bytes")
    }
}

fn empty_state() -> [u8; STATE] {
    let mut state = [0u8; STATE];
    state[73..].copy_from_slice(&Blake2b::<U32>::digest(PEAKS_DOMAIN));
    state
}

fn image_words(image: [u8; 32]) -> [u32; 8] {
    core::array::from_fn(|i| {
        u32::from_le_bytes(image[4 * i..4 * i + 4].try_into().expect("4 bytes"))
    })
}

/// Verify a receipt container.
pub fn verify(container: &[u8]) -> Result<VerifiedKernels, VerifyError> {
    if container.len() <= 8 + JOURNAL
        || container.len() > MAX_CONTAINER_BYTES
        || &container[..8] != b"GRINKP1\0"
    {
        return Err(VerifyError::Format);
    }
    let (journal, receipt) = container[8..].split_at(JOURNAL);
    if &journal[..8] != b"GRINKR1\0" {
        return Err(VerifyError::Format);
    }
    let image = JOIN_IMAGE;
    if journal[8..40] != image {
        return Err(VerifyError::Image);
    }
    if journal[40..40 + STATE] != empty_state() {
        return Err(VerifyError::NotFromTheFirstKernel);
    }
    // Reject non-succinct (e.g., nested CompositeReceipt) and impossible seal
    // lengths before invoking bincode, which otherwise recurses without bound.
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
    // bincode 1.3 disables its limit when decoding a slice. As in the M3
    // verifier, enforce the byte budget through a cursor and require EOF.
    let mut input = std::io::Cursor::new(receipt);
    let receipt: Receipt = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_RECEIPT as u64)
        .deserialize_from(&mut input)
        .map_err(|error| VerifyError::Proof(error.to_string()))?;
    if input.position() != input.get_ref().len() as u64 {
        return Err(VerifyError::Format);
    }
    if !matches!(receipt.inner, InnerReceipt::Succinct(_)) {
        return Err(VerifyError::Proof("not a succinct receipt".into()));
    }
    if receipt.journal.bytes != journal {
        return Err(VerifyError::Proof(
            "the receipt carries another journal".into(),
        ));
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        receipt.verify(image_words(image))
    }))
    .map_err(|_| VerifyError::Proof("invalid receipt encoding".into()))?
    .map_err(|error| VerifyError::Proof(error.to_string()))?;
    Ok(VerifiedKernels(
        journal[40 + STATE..].try_into().expect("a state"),
    ))
}

/// A verified receipt with the peaks of the kernel MMR it ends at.
#[derive(Clone, Debug)]
pub struct KernelPoint {
    /// The verified end state.
    pub kernels: VerifiedKernels,
    /// Peaks of the kernel MMR after those kernels, left to right.
    pub peaks: Vec<[u8; 32]>,
}

/// Verify a kernel point file: `GRINKPT1 | length u32 | container | peaks u8 | peaks`.
pub fn open_point(bytes: &[u8]) -> Result<KernelPoint, VerifyError> {
    if bytes.len() > MAX_POINT_BYTES || bytes.len() < 12 || &bytes[..8] != b"GRINKPT1" {
        return Err(VerifyError::Format);
    }
    let length = u32::from_be_bytes(bytes[8..12].try_into().expect("4 bytes")) as usize;
    let rest = &bytes[12..];
    if length > rest.len() {
        return Err(VerifyError::Format);
    }
    let (container, tail) = rest.split_at(length);
    let kernels = verify(container)?;
    let (&count, peak_bytes) = tail.split_first().ok_or(VerifyError::Format)?;
    if peak_bytes.len() != 32 * usize::from(count)
        || u32::from(count) != kernels.kernels().count_ones()
    {
        return Err(VerifyError::Peaks);
    }
    let mut hasher = Blake2b::<U32>::new();
    hasher.update(PEAKS_DOMAIN);
    hasher.update(peak_bytes);
    if hasher.finalize()[..] != kernels.peaks_commitment() {
        return Err(VerifyError::Peaks);
    }
    let peaks = peak_bytes
        .chunks_exact(32)
        .map(|peak| peak.try_into().expect("32 bytes"))
        .collect();
    Ok(KernelPoint { kernels, peaks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_composite_receipt_is_rejected_without_stack_overflow() {
        let mut container = Vec::with_capacity(8 + JOURNAL + 4 + 40_000 * 24);
        container.extend_from_slice(b"GRINKP1\0");
        container.extend_from_slice(b"GRINKR1\0");
        container.extend_from_slice(&JOIN_IMAGE);
        container.extend_from_slice(&empty_state());
        container.extend_from_slice(&empty_state());
        container.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..40_000 {
            container.extend_from_slice(&0u64.to_le_bytes());
            container.extend_from_slice(&1u64.to_le_bytes());
            container.extend_from_slice(&0u32.to_le_bytes());
            container.extend_from_slice(&0u32.to_le_bytes());
        }
        assert!(matches!(verify(&container), Err(VerifyError::Proof(_))));
    }
}
