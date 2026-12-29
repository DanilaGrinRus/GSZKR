//! Point files (`GRINPT1`): a receipt container followed by the context of
//! grin-rfcs#96 §4. Opening a point verifies the receipt, rebuilds the header
//! verifier at the endpoint and checks the context commitment.
use crate::{verify, VerifiedEndpoint, VerifyError, MAX_CONTAINER_BYTES};
use blake2::blake2b::Blake2b;
use fly_chain_headers::{
    genesis::{GenesisError, GenesisVerifier},
    hash_bytes,
    peaks::Peaks,
    read_header,
    rules::ahead_of,
    write_header, Net, MAX_HEADER_LEN,
};
use grin_core::core::{hash::Hash, BlockHeader};
use std::{error::Error, fmt};

const POINT_MAGIC: &[u8; 8] = b"GRINPT1\0";
const CONTEXT_MAGIC: &[u8; 8] = b"GRINCTX1";
const CONTEXT_HEADERS: usize = 62;
pub const UNIFIED_IMAGE: [u8; 32] = *include_bytes!("unified.id");
pub use crate::BALANCED_IMAGE;
const MAX_PEAKS: usize = 64;
const CONTEXT_DOMAIN: &[u8] = b"GRIN history checkpoint v1";
const MAX_CONTEXT_BYTES: usize = 10 + 32 * MAX_PEAKS + CONTEXT_HEADERS * (2 + MAX_HEADER_LEN);
pub const MAX_POINT_BYTES: usize = 12 + MAX_CONTAINER_BYTES + MAX_CONTEXT_BYTES;

#[derive(Debug)]
pub enum PointError {
    Format,
    Proof(VerifyError),
    Context,
    /// Too little work, or another block at a known height.
    Chain,
    Future,
    Consensus(GenesisError),
}

impl fmt::Display for PointError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format => out.write_str("invalid GPU point format"),
            Self::Proof(error) => write!(out, "GPU point receipt: {error}"),
            Self::Context => out.write_str("resume context does not match the verified receipt"),
            Self::Chain => out.write_str("the point does not reach the known Mainnet work"),
            Self::Future => out.write_str("the last block is dated in the future"),
            Self::Consensus(error) => {
                write!(out, "resume context fails consensus checks: {error:?}")
            }
        }
    }
}

impl Error for PointError {}

fn take<'a>(bytes: &mut &'a [u8], size: usize) -> Result<&'a [u8], PointError> {
    let (value, rest) = bytes.split_at_checked(size).ok_or(PointError::Format)?;
    *bytes = rest;
    Ok(value)
}

fn read_u16(bytes: &mut &[u8]) -> Result<usize, PointError> {
    let encoded = take(bytes, 2)?.try_into().map_err(|_| PointError::Format)?;
    Ok(usize::from(u16::from_be_bytes(encoded)))
}

fn read_context(
    mut raw: &[u8],
    endpoint: &VerifiedEndpoint,
) -> Result<GenesisVerifier, PointError> {
    if raw.len() > MAX_CONTEXT_BYTES || take(&mut raw, 8)? != CONTEXT_MAGIC {
        return Err(PointError::Format);
    }
    let counts = take(&mut raw, 2)?;
    let peak_count = usize::from(counts[0]);
    let header_count = usize::from(counts[1]);
    let size = endpoint.height().saturating_add(1);
    if peak_count > MAX_PEAKS || header_count as u64 != size.min(CONTEXT_HEADERS as u64) {
        return Err(PointError::Context);
    }
    let first = size - header_count as u64;
    let (peak_bytes, _) = take(&mut raw, 32 * peak_count)?.as_chunks::<32>();
    let peaks = peak_bytes
        .iter()
        .map(|bytes| Hash::from_vec(bytes))
        .collect();
    let peaks = Peaks::from_parts(first, peaks).map_err(|_| PointError::Context)?;

    Net::Main.enter();
    let mut headers = Vec::with_capacity(header_count);
    for _ in 0..header_count {
        let len = read_u16(&mut raw)?;
        let encoded = take(&mut raw, len)?;
        let header = read_header(encoded).ok_or(PointError::Format)?;
        if write_header(&header).as_deref() != Some(encoded) {
            return Err(PointError::Format);
        }
        headers.push(header);
    }
    if !raw.is_empty() || headers.first().is_none_or(|header| header.height != first) {
        return Err(PointError::Context);
    }
    // A Grin header hash covers only the proof of work; the other fields are
    // bound to it by the PoW itself. Checking the PoW of every context header
    // binds all of their bytes to the committed hash chain, so no field of the
    // context can be changed without failing here.
    for header in headers.iter().filter(|header| header.height > 0) {
        grin_core::pow::verify_size(header).map_err(|_| PointError::Context)?;
    }

    // At a non-genesis boundary the oldest header supplies the preceding
    // cumulative work for the next row. Its own difficulty is dropped from
    // the 61-row consensus window before the verifier can be used.
    let verifier =
        GenesisVerifier::resume_local(Net::Main, &headers, peaks, (first > 0).then_some(0))
            .map_err(PointError::Consensus)?;
    let tip = verifier.tip();
    if tip.height != endpoint.height()
        || hash_bytes(tip) != endpoint.header_hash()
        || tip.total_difficulty().to_num() != endpoint.total_work()
        || verifier.peaks().root().as_bytes() != endpoint.header_root()
    {
        return Err(PointError::Context);
    }

    let mut hasher = Blake2b::new(32);
    hasher.update(CONTEXT_DOMAIN);
    hasher.update(&write_header(tip).ok_or(PointError::Format)?);
    let mut previous = 0;
    for (index, header) in headers.iter().enumerate() {
        let total = header.total_difficulty().to_num();
        if first == 0 && header_count < CONTEXT_HEADERS || index > 0 {
            let timestamp =
                u64::try_from(header.timestamp.timestamp()).map_err(|_| PointError::Context)?;
            let work = total.checked_sub(previous).ok_or(PointError::Context)?;
            hasher.update(&timestamp.to_be_bytes());
            hasher.update(&work.to_be_bytes());
            hasher.update(&header.pow.secondary_scaling.to_be_bytes());
            hasher.update(&[u8::from(header.pow.is_secondary())]);
        }
        previous = total;
    }
    for peak in verifier.peaks().hashes() {
        hasher.update(peak.as_bytes());
    }
    if hasher.finalize().as_bytes() != endpoint.context_commitment() {
        return Err(PointError::Context);
    }
    Ok(verifier)
}

/// The point file proves the prefix. Each appended header is checked with the
/// same consensus code as the ordinary verification from genesis.
#[derive(Clone)]
pub struct VerifiedPoint {
    endpoint: VerifiedEndpoint,
    verifier: GenesisVerifier,
}

impl VerifiedPoint {
    /// Verify a point and refuse one whose last block is dated further ahead of
    /// `now` (Unix seconds) than Grin's future time limit, 5 minutes. The proof
    /// itself cannot know the time: with a far date a private fork gets the
    /// lowest difficulty after one block. A client must also compare the
    /// endpoint and its work with its own best chain.
    pub fn open_at(bytes: &[u8], now: u64) -> Result<Self, PointError> {
        let point = Self::open(bytes)?;
        Net::Main.enter();
        if ahead_of(point.tip(), now) {
            return Err(PointError::Future);
        }
        Ok(point)
    }

    /// As `open_at` without a clock. For callers that check the time themselves.
    pub fn open(mut bytes: &[u8]) -> Result<Self, PointError> {
        if bytes.len() > MAX_POINT_BYTES || take(&mut bytes, 8)? != POINT_MAGIC {
            return Err(PointError::Format);
        }
        let length = take(&mut bytes, 4)?
            .try_into()
            .map_err(|_| PointError::Format)?;
        let length = usize::try_from(u32::from_be_bytes(length)).map_err(|_| PointError::Format)?;
        if length > MAX_CONTAINER_BYTES {
            return Err(PointError::Format);
        }
        let receipt = take(&mut bytes, length)?;
        let endpoint = verify(receipt).map_err(PointError::Proof)?;
        let verifier = read_context(bytes, &endpoint)?;
        Ok(Self { endpoint, verifier })
    }

    /// `open_unified` with the clock check of `open_at`.
    pub fn open_unified_at(bytes: &[u8], now: u64) -> Result<Self, PointError> {
        let point = Self::open_unified(bytes)?;
        Net::Main.enter();
        if ahead_of(point.tip(), now) {
            return Err(PointError::Future);
        }
        Ok(point)
    }

    /// A separate, explicitly selected input. Never treat a legacy point as a
    /// unified receipt or infer a trust anchor from the supplied journal.
    pub fn open_unified(bytes: &[u8]) -> Result<Self, PointError> {
        Self::open_as(bytes, b"GSALL001", UNIFIED_IMAGE)
    }

    /// A point that is also balanced. Never accepts one that is not.
    pub fn open_balanced(bytes: &[u8]) -> Result<Self, PointError> {
        Self::open_as(bytes, b"GSFUL001", BALANCED_IMAGE)
    }

    /// `open_balanced` with the clock check of `open_at`.
    pub fn open_balanced_at(bytes: &[u8], now: u64) -> Result<Self, PointError> {
        let point = Self::open_balanced(bytes)?;
        Net::Main.enter();
        if ahead_of(point.tip(), now) {
            return Err(PointError::Future);
        }
        Ok(point)
    }

    fn open_as(mut bytes: &[u8], tag: &[u8; 8], image: [u8; 32]) -> Result<Self, PointError> {
        if bytes.len() > MAX_POINT_BYTES {
            return Err(PointError::Format);
        }
        let n = u32::from_be_bytes(take(&mut bytes, 4)?.try_into().unwrap()) as usize;
        let endpoint = crate::unified(take(&mut bytes, n)?, tag, image).map_err(|e| match e {
            VerifyError::Proof => PointError::Proof(e),
            VerifyError::Endpoint => PointError::Chain,
            _ => PointError::Format,
        })?;
        let verifier = read_context(bytes, &endpoint)?;
        Ok(Self { endpoint, verifier })
    }
    pub fn endpoint(&self) -> &VerifiedEndpoint {
        &self.endpoint
    }

    pub fn tip(&self) -> &BlockHeader {
        self.verifier.tip()
    }

    /// An untrusted context header is never returned through this API.
    pub fn append(&mut self, raw_header: &[u8], now: u64) -> Result<(), PointError> {
        Net::Main.enter();
        let header = read_header(raw_header).ok_or(PointError::Format)?;
        if write_header(&header).as_deref() != Some(raw_header) {
            return Err(PointError::Format);
        }
        self.verifier
            .push(&header, now)
            .map_err(PointError::Consensus)
    }
}

#[cfg(test)]
#[test]
fn work_floor() {
    let (h, w, id) = (4_149_868, 2_380_867_795_415_769, *include_bytes!("known-block.id"));
    use crate::above_known_block;
    assert!(above_known_block(h, &id, w));
    assert!(!above_known_block(h, &[0; 32], w));
    assert!(!above_known_block(h, &id, w + 1));
    assert!(!above_known_block(h - 1, &id, w + 1));
    assert!(!above_known_block(h + 1, &id, w));
    assert!(above_known_block(h + 1, &[0; 32], w + 1));
}

#[cfg(test)]
#[test]
#[ignore = "requires GSZKR_QA archive transition fixtures"]
fn conditional_context_and_production_separation() {
    let qa = std::path::PathBuf::from(std::env::var_os("GSZKR_QA").unwrap());
    let id: [u8; 32] = *include_bytes!("../../../../../pilot049/unified/lab_seal.pin");
    assert_ne!(id, UNIFIED_IMAGE);
    for (tag, height) in [("a", 4149902), ("b", 4149904)] {
        let input = std::fs::read(qa.join(format!("{tag}-m4.input"))).unwrap();
        assert!(VerifiedPoint::open_unified(&input).is_err());
        let mut bytes = input.as_slice();
        let n = u32::from_be_bytes(take(&mut bytes, 4).unwrap().try_into().unwrap()) as usize;
        let r = crate::succinct::decode(take(&mut bytes, n).unwrap()).unwrap();
        r.verify(id).unwrap();
        assert!(r.verify(UNIFIED_IMAGE).is_err());
        let j = &r.journal.bytes;
        assert_eq!(&j[..8], b"GSLAB901");
        assert_eq!(j[8..40], id);
        let endpoint = VerifiedEndpoint {
            authenticated: j[40..152].try_into().unwrap(),
        };
        assert_eq!(endpoint.height(), height);
        let v = read_context(bytes, &endpoint).unwrap();
        assert_eq!(v.tip().height, height);
        assert!(read_context(&bytes[..bytes.len() - 1], &endpoint).is_err());
    }
}
