// SPDX-License-Identifier: MIT OR Apache-2.0
// GrinSight 8803546 kernel-verify. Local M5.1 verification.
//! WCN Mainnet M5.1. This module authenticates the PMMR history only.
//! The caller binds the full M3 header and checks the M5 peaks and excess.
use crate::node::{open_point, KernelPoint};
use blake2::{digest::consts::U32, Blake2b, Digest};
pub const IMAGE: [u8; 32] = [77, 24, 12, 178, 192, 183, 22, 93, 136, 52, 154, 123, 86, 202, 135, 156, 133, 38, 129, 156, 251, 0, 49, 8, 64, 182, 43, 12, 147, 147, 64, 104];
const GENESIS: &[u8; 224] = include_bytes!("genesis51.bin");
const MAX: usize = 2 << 20;
pub const LIMIT: usize = 20 + 488 + 2 * MAX;
type Checked<T> = Result<T, &'static str>;
fn field<'a>(r: &mut &'a [u8], max: usize) -> Checked<&'a [u8]> {
    let (len, data) = r.split_at_checked(4).ok_or("length")?;
    let n = u32::from_be_bytes(len.try_into().unwrap()) as usize;
    if n == 0 || n > max {
        return Err("length");
    }
    let (val, tail) = data.split_at_checked(n).ok_or("truncated")?;
    *r = tail;
    Ok(val)
}
pub fn digest(data: &[u8]) -> [u8; 32] {
    Blake2b::<U32>::digest(data).into()
}
fn proof(raw: &[u8], j: &[u8]) -> Checked<()> {
    let r = crate::succinct::decode(raw)?;
    if r.journal.bytes != j {
        return Err("receipt");
    }
    crate::succinct::verify(&r, IMAGE).map_err(|_| "proof")
}

/// Values derived from the verified M3, never from the candidate journal.
pub struct Header<'a> {
    pub height: u64,
    pub hash: [u8; 32],
    pub work: u64,
    pub root: [u8; 32],
    pub context: [u8; 32],
    pub wire: &'a [u8],
    pub size: u64,
    pub kernels: &'a [u8],
}

/// Return the checked M5 and the exact range containing it, without
/// allocating a second copy or exposing an unchecked parser to the caller.
pub fn verify(raw: &[u8], h: Header<'_>) -> Checked<(KernelPoint, std::ops::Range<usize>)> {
    std::panic::catch_unwind(|| verify_inner(raw, h)).map_err(|_| "invalid")?
}

fn verify_inner(mut raw: &[u8], h: Header<'_>) -> Checked<(KernelPoint, std::ops::Range<usize>)> {
    if raw.len() > LIMIT || !raw.starts_with(b"G51PM01\0") {
        return Err("format");
    }
    raw = &raw[8..];
    let inner = field(&mut raw, MAX)?;
    let j = field(&mut raw, 488)?;
    let r = field(&mut raw, MAX)?;
    if !raw.is_empty()
        || j.len() != 488
        || &j[..8] != b"G51JM01\0"
        || j[8..40] != IMAGE
        || &j[40..264] != GENESIS
    {
        return Err("journal");
    }
    let end = &j[264..];
    if h.height == 0
        || end[..8] != h.height.to_be_bytes()
        || end[8..40] != h.hash
        || end[40..48] != h.work.to_be_bytes()
        || end[48..80] != h.root
        || end[80..112] != h.context
        || end[112..144] != digest(h.wire)
    {
        return Err("M3 binding");
    }
    let kp = open_point(inner).map_err(|_| "M5")?;
    let k = &kp.kernels;
    let n = k.kernels();
    let size = n.checked_mul(2).ok_or("size")? - u64::from(n.count_ones());
    if n == 0
        || size != h.size
        || k.root() != h.kernels
        || n.to_be_bytes() != end[144..152]
        || end[152..160] != size.to_be_bytes()
        || end[160..192] != k.root()
        || end[192..] != k.peaks_commitment()
    {
        return Err("M5 binding");
    }
    proof(r, j)?;
    Ok((kp, 12..12 + inner.len()))
}
