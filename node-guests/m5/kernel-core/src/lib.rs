//! What the kernel program checks, as plain Rust with no zkVM in it.
//!
//! A kernel comes in the fixed 114-byte form Grin hashes it in:
//! `features u8 | fee u64 | lock u64 | excess 33 | signature 64`.
//! For every kernel, in the order of the kernel MMR:
//!
//! 1. the signature is a valid Grin single signature of the kernel's message
//!    under its excess taken as a public key (`secp256k1_aggsig_verify_single`
//!    with the key also hashed into the challenge, as `TxKernel::verify` does);
//! 2. the kernel is appended to the kernel MMR;
//! 3. its excess is added to the running sum.
//!
//! The same rules are written independently in `model/kernel_model.py`; the
//! tests here compare the two on the Mainnet genesis kernel and on vectors.
#![forbid(unsafe_code)]

use blake2::{digest::consts::U32, Blake2b, Digest};
use k256::{
    elliptic_curve::{
        ff::PrimeField,
        group::Group,
        ops::LinearCombination,
        point::{AffineCoordinates, DecompressPoint},
        sec1::ToEncodedPoint,
        subtle::Choice,
    },
    AffinePoint, FieldBytes, FieldElement, ProjectivePoint, Scalar,
};
use sha2::Sha256;

/// Bytes of one kernel.
pub const KERNEL: usize = 114;
/// Bytes of a committed state.
pub const STATE: usize = 105;
/// Tag of the journal: `MAGIC | state before | state after`.
pub const MAGIC: &[u8; 8] = b"GRINK01\0";
/// Bytes of the journal.
pub const JOURNAL: usize = 8 + 2 * STATE;

/// A 32-byte hash.
pub type Hash = [u8; 32];

fn hash(parts: &[&[u8]]) -> Hash {
    let mut hasher = Blake2b::<U32>::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn field_bytes(bytes: &[u8]) -> FieldBytes {
    let array: [u8; 32] = bytes.try_into().expect("32 bytes");
    array.into()
}

fn nodes(leaves: u64) -> u64 {
    2 * leaves - u64::from(leaves.count_ones())
}

fn is_square(value: &FieldElement) -> bool {
    bool::from(value.sqrt().is_some())
}

fn y_of(point: &AffinePoint) -> Option<FieldElement> {
    let encoded = point.to_encoded_point(false);
    Option::from(FieldElement::from_bytes(encoded.y()?))
}

/// A Pedersen commitment as a curve point: the point with this x whose y is
/// a square, negated when bit 0 of the first byte is set.
pub fn excess_point(commitment: &[u8]) -> Option<AffinePoint> {
    if commitment.len() != 33 || commitment[0] & 0xfe != 8 {
        return None;
    }
    let x = field_bytes(&commitment[1..]);
    let point: AffinePoint = Option::from(AffinePoint::decompress(&x, Choice::from(0)))?;
    let negate = is_square(&y_of(&point)?) == (commitment[0] & 1 == 1);
    Some(if negate { -point } else { point })
}

/// The 32-byte message a kernel signs (`KernelFeatures::kernel_sig_msg`).
pub fn message(kernel: &[u8]) -> Option<Hash> {
    signed_fields(kernel).map(|parts| hash(&parts))
}

/// The fields whose hash is the message of a kernel.
pub fn signed_fields(kernel: &[u8]) -> Option<[&[u8]; 3]> {
    let (kind, fee, lock) = (&kernel[..1], &kernel[1..9], &kernel[9..17]);
    let zero = |bytes: &[u8]| bytes.iter().all(|byte| *byte == 0);
    match kind[0] {
        0 if zero(lock) => Some([kind, fee, &[]]),
        1 if zero(fee) && zero(lock) => Some([kind, &[], &[]]),
        2 => Some([kind, fee, lock]),
        3 if zero(&lock[..6]) => Some([kind, fee, &lock[6..]]),
        _ => None,
    }
}

/// The signature check of one kernel; returns the excess as a point.
pub fn verified_excess(kernel: &[u8]) -> Option<AffinePoint> {
    if kernel.len() != KERNEL {
        return None;
    }
    let key = excess_point(&kernel[17..50])?;
    let text = message(kernel)?;
    let (r_x, s) = (&kernel[50..82], &kernel[82..114]);
    if r_x.iter().all(|byte| *byte == 0) {
        return None;
    }
    let s: Scalar = Option::from(Scalar::from_repr(field_bytes(s)))?;
    let mut challenge = Sha256::new();
    challenge.update(r_x);
    challenge.update(key.to_encoded_point(true).as_bytes());
    challenge.update(text);
    let e: Scalar = Option::from(Scalar::from_repr(challenge.finalize()))?;
    // sG - eP must be the point R with the signature's x and a square y.
    let point = ProjectivePoint::lincomb(&ProjectivePoint::GENERATOR, &s, &ProjectivePoint::from(key), &-e);
    if bool::from(point.is_identity()) {
        return None;
    }
    let point = point.to_affine();
    (point.x()[..] == *r_x && is_square(&y_of(&point)?)).then_some(key)
}

/// A position in the kernel MMR with the sum of the excesses so far.
#[derive(Clone)]
pub struct Kernels {
    leaves: u64,
    peaks: Vec<Hash>,
    total: ProjectivePoint,
}

impl Kernels {
    /// The state from its parts: the number of kernels, the MMR peaks and the
    /// sum of excesses in compressed form (33 zero bytes before the first).
    pub fn new(leaves: u64, peaks: Vec<Hash>, total: &[u8]) -> Option<Self> {
        if peaks.len() != leaves.count_ones() as usize || total.len() != 33 {
            return None;
        }
        let total = if total.iter().all(|byte| *byte == 0) {
            ProjectivePoint::IDENTITY
        } else if total[0] & 0xfe == 2 {
            let x = field_bytes(&total[1..]);
            let point: AffinePoint = Option::from(AffinePoint::decompress(&x, Choice::from(total[0] & 1)))?;
            ProjectivePoint::from(point)
        } else {
            return None;
        };
        // No kernels means no sum; with kernels a zero sum is still possible in principle.
        (leaves > 0 || bool::from(total.is_identity())).then_some(Self { leaves, peaks, total })
    }

    /// Checks one kernel and applies it; `false` if the kernel is not valid.
    pub fn push(&mut self, kernel: &[u8]) -> bool {
        let Some(excess) = verified_excess(kernel) else {
            return false;
        };
        self.total += excess;
        self.append_hash(kernel);
        true
    }

    fn append_hash(&mut self,kernel:&[u8]) {
        let mut position = nodes(self.leaves);
        let mut node = hash(&[&position.to_be_bytes(), kernel]);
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

    /// The root of the kernel MMR, as a header names it.
    pub fn root(&self) -> Hash {
        let Some((last, left)) = self.peaks.split_last() else {
            return [0; 32];
        };
        let size = nodes(self.leaves).to_be_bytes();
        left.iter().rev().fold(*last, |right, peak| hash(&[&size, peak, &right]))
    }

    /// The committed state: `leaves u64 | MMR root | sum of excesses | hash of the peaks`.
    pub fn state(&self) -> [u8; STATE] {
        let mut out = [0u8; STATE];
        out[..8].copy_from_slice(&self.leaves.to_be_bytes());
        out[8..40].copy_from_slice(&self.root());
        if !bool::from(self.total.is_identity()) {
            out[40..73].copy_from_slice(self.total.to_affine().to_encoded_point(true).as_bytes());
        }
        let mut peaks = Blake2b::<U32>::new();
        peaks.update(b"GRIN kernel checkpoint v1");
        for peak in &self.peaks {
            peaks.update(peak);
        }
        out[73..].copy_from_slice(&peaks.finalize());
        out
    }
}

/// Runs a whole input and returns the journal, or `None` where the program must stop.
///
/// Input: `count u16 | leaves u64 | peaks u8 | peaks | sum 33 | count kernels`.
pub fn run(input: &[u8]) -> Option<[u8; JOURNAL]> {
    let count = usize::from(u16::from_be_bytes(input.get(..2)?.try_into().ok()?));
    let leaves = u64::from_be_bytes(input.get(2..10)?.try_into().ok()?);
    let peak_count = usize::from(*input.get(10)?);
    let peaks_end = 11 + 32 * peak_count;
    let peaks = input.get(11..peaks_end)?.chunks_exact(32).map(|peak| peak.try_into().unwrap()).collect();
    let mut state = Kernels::new(leaves, peaks, input.get(peaks_end..peaks_end + 33)?)?;
    let kernels = input.get(peaks_end + 33..)?;
    if count == 0 || kernels.len() != count * KERNEL {
        return None;
    }
    let mut journal = [0u8; JOURNAL];
    journal[..8].copy_from_slice(MAGIC);
    journal[8..8 + STATE].copy_from_slice(&state.state());
    for kernel in kernels.chunks_exact(KERNEL) {
        if !state.push(kernel) {
            return None;
        }
    }
    journal[8 + STATE..].copy_from_slice(&state.state());
    Some(journal)
}

// The native build retains the individual reference checker. The RISC-V program
// receives two checked field witnesses per signature, after all 114-byte records.
#[cfg(target_os="zkvm")]
mod optimized;
#[cfg(target_os = "zkvm")]
mod msm;
#[cfg(target_os="zkvm")]
pub fn run_hinted(input: &[u8]) -> Option<[u8; JOURNAL]> {
    let count = usize::from(u16::from_be_bytes(input.get(..2)?.try_into().ok()?));
    let leaves = u64::from_be_bytes(input.get(2..10)?.try_into().ok()?);
    let peak_count = usize::from(*input.get(10)?);
    let peaks_end = 11 + 32 * peak_count;
    let peaks = input.get(11..peaks_end)?.chunks_exact(32).map(|peak| peak.try_into().unwrap()).collect();
    let mut state = Kernels::new(leaves, peaks, input.get(peaks_end..peaks_end + 33)?)?;
    let kernels = input.get(peaks_end + 33..)?;
    if count == 0 || kernels.len() != count * (KERNEL+64) || leaves > (u64::MAX>>1) - count as u64 {
        return None;
    }
    let mut journal = [0u8; JOURNAL];
    journal[..8].copy_from_slice(MAGIC);
    journal[8..8 + STATE].copy_from_slice(&state.state());
    let (kernels, hints)=kernels.split_at(count*KERNEL);
    optimized::batch(&mut state,kernels,hints)?;
    journal[8 + STATE..].copy_from_slice(&state.state());
    Some(journal)
}

// Available only to the native preflight planner, never to the guest.
#[cfg(not(target_os = "zkvm"))]
impl Kernels {
    pub fn frontier(&self) -> &[Hash] {
        &self.peaks
    }
}
