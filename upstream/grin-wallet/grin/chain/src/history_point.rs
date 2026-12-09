// Copyright 2026 The Grin Developers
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

//! Starting the header chain from a ZK history point (grin-rfcs#96).
//!
//! A point file holds a receipt and a context. The receipt proves that the
//! pinned header program checked every Mainnet header from genesis to an
//! endpoint, and commits to the endpoint: its height, hash, total work, the
//! root of the header MMR and a hash of the context. The context is the peaks
//! of the header MMR before the last 62 headers, and those 62 headers.
//!
//! With that a node can skip the header download from genesis:
//!
//! 1. the receipt is verified (`grin-history-verify`, no Grin code in it);
//! 2. the context is checked against the endpoint, here, with this node's own
//!    types: the headers are linked, each has a valid proof of work, the last
//!    one is the endpoint, and the context hash is the committed one;
//! 3. the header MMR is started from the peaks, the 62 headers are applied and
//!    saved, and the MMR root must be the committed one;
//! 4. header sync goes on from the endpoint as usual. Every later header is
//!    validated by the unchanged pipeline; the 62 headers give it the previous
//!    header and the difficulty window.
//!
//! What the node then does not have is the headers below the first context
//! header. See `Chain::validate_kernel_history` and the notes in
//! `doc/history_point.md` for what that touches.
//!
//! A kernel receipt (`KernelPoint`, `open_kernels`) may come with the point: a
//! second, independent receipt about the kernels up to the same endpoint.

use crate::core::core::hash::Hash;
use crate::core::core::BlockHeader;
use crate::core::pow;
use crate::error::Error;
use crate::store::ChainStore;
use crate::txhashset::{self, PMMRHandle};
use crate::types::Tip;
use crate::util::ToHex;
use std::fs;
use std::path::Path;

/// Headers in the context of a point (fewer only below height 61).
pub const CONTEXT_HEADERS: usize = 62;

/// A history point that passed every check of `open`.
pub struct HistoryPoint {
	/// Height of the lowest header the node will hold in its header MMR.
	/// Always even: see `HeaderExtension::seed_peaks`.
	pub first: u64,
	/// Peaks of the header MMR before the header at `first`.
	pub peaks: Vec<Hash>,
	/// The context headers from `first` on, the endpoint last.
	pub headers: Vec<BlockHeader>,
	/// The context header below `first`, when the context starts at an odd
	/// height. It is saved, so that it can be found by hash as the parent of
	/// the header at `first`, but it is under a pruned peak of the header MMR.
	pub below: Option<BlockHeader>,
	/// Root of the header MMR after the endpoint, as the receipt commits it.
	pub root: Hash,
	/// The kernel receipt that came with the point, once `open_kernels`
	/// verified it against the endpoint header.
	pub kernels: Option<KernelPoint>,
}

impl HistoryPoint {
	/// The endpoint header.
	pub fn tip(&self) -> &BlockHeader {
		self.headers.last().expect("a point has at least one header")
	}
}

/// What a verified kernel receipt says (a second, independent receipt). The
/// kernel program checks the signature of every kernel in the order of the
/// kernel MMR and adds up the excesses. Its journal names:
///
/// * `kernels`: how many kernels it covers, from the first,
/// * `root`: the root of the kernel MMR over exactly those kernels,
/// * `sum`: the sum of their excesses.
///
/// `kernels` and `root` have to be `kernel_mmr_size` and `kernel_root` of the
/// endpoint header, which the header receipt covers: `open_kernels` checks it.
/// What a node does with it:
///
/// * it does not verify the signatures of those kernels again
///   (`Extension::verify_kernel_signatures`), after checking that its own
///   kernel MMR starts with exactly those kernels;
/// * with `skip_proven_kernels`: the kernel sum starts from `sum` and the
///   kernel MMR from `peaks`; those kernels are never downloaded.
#[derive(Clone, Debug)]
pub struct KernelPoint {
	/// Number of kernels covered.
	pub kernels: u64,
	/// Root of the kernel MMR over those kernels.
	pub root: Hash,
	/// Sum of their excesses, as a compressed curve point (02/03 | x).
	pub sum: [u8; 33],
	/// Peaks of the kernel MMR over those kernels.
	pub peaks: Vec<Hash>,
}

/// What a verified range proof point says (a third, independent receipt).
/// The range proof program walked the output MMR up to `leaves` leaves and
/// checked the range proof of every output that was unspent there; the header
/// with that `output_mmr_size` names the roots the walk arrived at.
///
/// What a node does with it, when it downloads a state at a later header:
///
/// * it does not download the range proofs of outputs below `leaves`;
/// * it checks that its own output MMR starts with the same leaves
///   (`output_peaks`), and that every output it holds as unspent below
///   `leaves` is one the receipt checked (`bitmap`);
/// * the range proofs of the outputs from `leaves` on it downloads and
///   verifies itself.
#[derive(Clone, Debug)]
pub struct RangeProofPoint {
	/// Leaves of the output MMR the receipt covers, from the first.
	pub leaves: u64,
	/// The header fields the receipt stands for.
	pub output_mmr_size: u64,
	/// `output_root` of that header (version 3 or later).
	pub output_root: Hash,
	/// `range_proof_root` of that header.
	pub range_proof_root: Hash,
	/// Peaks of the output MMR at `leaves`, left to right.
	pub output_peaks: Vec<Hash>,
	/// Bit `i` (highest bit of byte `i / 8` first): leaf `i` was unspent, and
	/// its range proof was checked.
	pub bitmap: Vec<u8>,
	/// Hash of the point file, for the marker.
	pub digest: Hash,
	/// Never set for a point that came from a file: a test build's stand-in
	/// (feature `rp-selftest`), with no receipt behind it to check against.
	pub unchecked: bool,
}

impl RangeProofPoint {
	/// Whether leaf `leaf` (from 0) is an output whose range proof the receipt checked.
	pub fn covers(&self, leaf: u64) -> bool {
		leaf < self.leaves && self.bitmap[(leaf / 8) as usize] & (0x80 >> (leaf % 8)) != 0
	}

	/// Whether this is the state of that header.
	pub fn is_of(&self, header: &BlockHeader) -> bool {
		header.version >= crate::core::core::HeaderVersion(3)
			&& header.output_mmr_size == self.output_mmr_size
			&& header.output_root == self.output_root
			&& header.range_proof_root == self.range_proof_root
	}
}

/// Without the `history-point` feature a range proof point cannot be verified.
#[cfg(not(feature = "history-point"))]
pub fn open_rangeproofs(_bytes: &[u8]) -> Result<RangeProofPoint, Error> {
	Err(Error::Other(
		"a range proof point was given, but this node was built without the history-point feature"
			.to_string(),
	))
}

/// Verify a range proof point file: the receipt from the pinned program,
/// from the first leaf, with the output peaks and the bitmap it commits to
/// (`grin-rangeproof-verify`). Whether it is the state of a header of this
/// chain is for the caller to check (`RangeProofPoint::is_of`).
#[cfg(feature = "history-point")]
pub fn open_rangeproofs(bytes: &[u8]) -> Result<RangeProofPoint, Error> {
	let point = grin_rangeproof_verify::open_point(bytes)
		.map_err(|e| Error::Other(format!("range proof point: {}", e)))?;
	Ok(RangeProofPoint {
		leaves: point.outputs.leaves(),
		output_mmr_size: point.outputs.output_mmr_size(),
		output_root: Hash::from_vec(&point.outputs.output_root()),
		range_proof_root: Hash::from_vec(&point.outputs.range_proof_root()),
		output_peaks: point.output_peaks.iter().map(|peak| Hash::from_vec(peak)).collect(),
		bitmap: point.bitmap,
		digest: Hash::from_vec(blake2::blake2b::blake2b(32, &[], bytes).as_bytes()),
		unchecked: false,
	})
}

/// What a node that started from a point keeps about it, in the marker file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
	/// Height of the lowest header held.
	pub first: u64,
	/// Kernels covered by a kernel receipt, with the MMR root over them.
	pub kernels: Option<(u64, Hash)>,
	/// Set when the kernel MMR itself was started from the receipt, so that
	/// those kernels are not held: the height of the receipt's endpoint
	/// (`ENDPOINT_NOT_FOUND_YET` for a node that had no headers then).
	pub seeded: Option<u64>,
}

/// For a kernel receipt taken without a history point: the header it ends
/// at is not known before the headers are synced.
pub const ENDPOINT_NOT_FOUND_YET: u64 = u64::MAX;

/// What a node that started from a point recorded, if it did.
/// The file is three lines at most: the floor, then `kernels <count> <root>`,
/// then `seeded <height>`.
pub fn read_marker(marker: &Path) -> Result<Option<Marker>, Error> {
	let unreadable = || Error::Other("unreadable history_point marker".to_string());
	let text = match fs::read_to_string(marker) {
		Ok(text) => text,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
		Err(e) => return Err(Error::Other(format!("history_point marker: {}", e))),
	};
	let mut lines = text.lines();
	let first = lines
		.next()
		.and_then(|line| line.trim().parse().ok())
		.ok_or_else(unreadable)?;
	let kernels = match lines.next() {
		None => None,
		Some(line) => {
			let mut words = line.split_whitespace();
			let (Some("kernels"), Some(count), Some(root), None) =
				(words.next(), words.next(), words.next(), words.next())
			else {
				return Err(unreadable());
			};
			let count = count.parse().map_err(|_| unreadable())?;
			let root = Hash::from_hex(root).map_err(|_| unreadable())?;
			Some((count, root))
		}
	};
	let seeded = match lines.next() {
		None => None,
		Some(line) => {
			let mut words = line.split_whitespace();
			let (Some("seeded"), Some(height), None) = (words.next(), words.next(), words.next())
			else {
				return Err(unreadable());
			};
			Some(height.parse().map_err(|_| unreadable())?)
		}
	};
	if lines.next().is_some() || (seeded.is_some() && kernels.is_none()) {
		return Err(unreadable());
	}
	Ok(Some(Marker {
		first,
		kernels,
		seeded,
	}))
}

/// Record what the node started from.
pub fn write_marker(marker: &Path, record: &Marker) -> Result<(), Error> {
	let mut text = format!("{}\n", record.first);
	if let Some((count, root)) = record.kernels {
		text.push_str(&format!("kernels {} {}\n", count, root.to_hex()));
		if let Some(height) = record.seeded {
			text.push_str(&format!("seeded {}\n", height));
		}
	}
	fs::write(marker, text).map_err(|e| Error::Other(format!("history_point marker: {}", e)))
}

/// What a node in light state keeps about it (file `light_state` next to the
/// history point marker): the height it took the state at, the first position
/// of the kernel MMR that holds a kernel, and what the excesses of the absent
/// kernels were taken to sum to, and the level (1 or 2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightState {
	/// Height of the header the state was taken at.
	pub height: u64,
	/// First position of the kernel MMR with a kernel in it.
	pub kernels_from: u64,
	/// Assumed sum of the excesses of the kernels that are not held.
	pub sum: [u8; 33],
	/// 1: no kernel history. 2: also no range proofs from before the state.
	/// 3: as 2, downloaded in larger pieces, old range proofs on request.
	pub level: u8,
}

/// Read the light state record, if there is one.
pub fn read_light_state(path: &Path) -> Result<Option<LightState>, Error> {
	let unreadable = || Error::Other("unreadable light_state".to_string());
	let text = match fs::read_to_string(path) {
		Ok(text) => text,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
		Err(e) => return Err(Error::Other(format!("light_state: {}", e))),
	};
	let words: Vec<&str> = text.split_whitespace().collect();
	let [height, kernels_from, sum, level] = words[..] else {
		return Err(unreadable());
	};
	let sum: [u8; 33] = crate::util::from_hex(sum)
		.ok()
		.and_then(|b| b.try_into().ok())
		.ok_or_else(unreadable)?;
	Ok(Some(LightState {
		height: height.parse().map_err(|_| unreadable())?,
		kernels_from: kernels_from.parse().map_err(|_| unreadable())?,
		sum,
		level: level.parse().ok().filter(|l| (1..=3).contains(l)).ok_or_else(unreadable)?,
	}))
}

/// Write the light state record.
pub fn write_light_state(path: &Path, state: &LightState) -> Result<(), Error> {
	let text = format!(
		"{} {} {} {}\n",
		state.height,
		state.kernels_from,
		state.sum.to_hex(),
		state.level
	);
	fs::write(path, text).map_err(|e| Error::Other(format!("light_state: {}", e)))
}

/// Root of an MMR with this many leaves and these peaks.
pub fn bag_peaks(leaves: u64, peaks: &[Hash]) -> Option<Hash> {
	use crate::core::core::pmmr;
	use crate::core::ser::PMMRIndexHashable;

	let size = pmmr::insertion_to_pmmr_index(leaves);
	if pmmr::peaks(size).len() != peaks.len() {
		return None;
	}
	let mut bagged: Option<Hash> = None;
	for peak in peaks.iter().rev() {
		bagged = Some(match bagged {
			None => *peak,
			Some(right) => (*peak, right).hash_with_index(size),
		});
	}
	bagged
}

/// Keep what a kernel MMR started from a receipt needs to be started again
/// (PIBD resets the txhashset when it fails): the sum, then the peaks.
pub fn write_kernel_seed(path: &Path, point: &KernelPoint) -> Result<(), Error> {
	let mut text = format!("{}\n", point.sum.to_hex());
	for peak in &point.peaks {
		text.push_str(&format!("{}\n", peak.to_hex()));
	}
	fs::write(path, text).map_err(|e| Error::Other(format!("kernel_seed: {}", e)))
}

/// Read the file `write_kernel_seed` wrote. The peaks must bag to the root the
/// marker holds, which is the root the verified receipt named.
pub fn read_kernel_seed(path: &Path, kernels: u64, root: Hash) -> Result<KernelPoint, Error> {
	let unreadable = || Error::Other("unreadable kernel_seed".to_string());
	let text = fs::read_to_string(path).map_err(|e| Error::Other(format!("kernel_seed: {}", e)))?;
	let mut lines = text.lines();
	let sum_bytes = lines
		.next()
		.and_then(|line| crate::util::from_hex(line.trim()).ok())
		.ok_or_else(unreadable)?;
	let sum: [u8; 33] = sum_bytes.try_into().map_err(|_| unreadable())?;
	let mut peaks = vec![];
	for line in lines {
		peaks.push(Hash::from_hex(line.trim()).map_err(|_| unreadable())?);
	}
	if bag_peaks(kernels, &peaks) != Some(root) {
		return Err(Error::Other(
			"kernel_seed: the peaks are not those of the kernel receipt".to_string(),
		));
	}
	Ok(KernelPoint {
		kernels,
		root,
		sum,
		peaks,
	})
}

/// Verify a kernel point file against the endpoint header of a history point.
#[cfg(not(feature = "history-point"))]
pub fn open_kernels(_bytes: &[u8], _endpoint: Option<&BlockHeader>) -> Result<KernelPoint, Error> {
	Err(Error::Other(
		"a kernel point was given, but this node was built without the history-point feature"
			.to_string(),
	))
}

/// Verify a kernel point file against the endpoint header of a history point.
///
/// The receipt must come from the pinned kernel program and start at the first
/// kernel (`grin-kernel-verify`). It must end exactly where the endpoint
/// header says the kernel MMR ends, with the root that header names.
#[cfg(feature = "history-point")]
pub fn open_kernels(bytes: &[u8], endpoint: Option<&BlockHeader>) -> Result<KernelPoint, Error> {
	let point = grin_kernel_verify::open_point(bytes)
		.map_err(|e| Error::Other(format!("kernel point: {}", e)))?;
	let kernels = point.kernels.kernels();
	let root = Hash::from_vec(&point.kernels.root());
	// Without a history point there is no endpoint header yet: the header
	// the receipt ends at is looked up once the headers are synced
	// (`Chain::resolve_kernel_floor`).
	if let Some(endpoint) = endpoint {
		check_kernels_end(kernels, root, endpoint)?;
	}
	Ok(KernelPoint {
		kernels,
		root,
		sum: point.kernels.sum(),
		peaks: point.peaks.iter().map(|peak| Hash::from_vec(peak)).collect(),
	})
}

/// A kernel receipt has to end exactly where a header says the kernel MMR
/// ends, with the root that header names.
pub fn check_kernels_end(kernels: u64, root: Hash, endpoint: &BlockHeader) -> Result<(), Error> {
	use crate::core::core::pmmr;
	if kernels != pmmr::n_leaves(endpoint.kernel_mmr_size) || root != endpoint.kernel_root {
		return Err(Error::Other(format!(
			"kernel point: the receipt covers {} kernels with root {}, the endpoint header at {} names {} with root {}",
			kernels,
			root,
			endpoint.height,
			pmmr::n_leaves(endpoint.kernel_mmr_size),
			endpoint.kernel_root
		)));
	}
	Ok(())
}

/// Start an empty header MMR from the point and save its headers.
/// The MMR root after the endpoint must be the one the receipt commits to;
/// nothing is written otherwise.
pub fn seed(
	store: &ChainStore,
	header_pmmr: &mut PMMRHandle<BlockHeader>,
	point: &HistoryPoint,
) -> Result<(), Error> {
	let mut batch = store.batch()?;
	txhashset::header_extending(header_pmmr, &mut batch, |ext, batch| {
		ext.seed_peaks(point.first, &point.peaks)?;
		if let Some(header) = &point.below {
			batch.save_block_header(header)?;
		}
		for header in &point.headers {
			batch.save_block_header(header)?;
			ext.apply_header(header)?;
		}
		if ext.root()? != point.root {
			return Err(Error::Other(
				"history point: the header MMR root differs from the receipt".to_string(),
			));
		}
		Ok(())
	})?;
	batch.save_header_head(&Tip::from_header(point.tip()))?;
	batch.commit()?;
	Ok(())
}

/// Verify a point file and return what the node needs from it.
#[cfg(not(feature = "history-point"))]
pub fn open(
	_bytes: &[u8],
	_genesis: &BlockHeader,
	_pow_verifier: fn(&BlockHeader) -> Result<(), pow::Error>,
) -> Result<HistoryPoint, Error> {
	Err(Error::Other(
		"a history point was given, but this node was built without the history-point feature"
			.to_string(),
	))
}

/// Verify a point file and return what the node needs from it.
#[cfg(feature = "history-point")]
pub fn open(
	bytes: &[u8],
	genesis: &BlockHeader,
	pow_verifier: fn(&BlockHeader) -> Result<(), pow::Error>,
) -> Result<HistoryPoint, Error> {
	use crate::core::core::hash::Hashed;
	use crate::core::ser::{self, ProtocolVersion};
	use blake2::blake2b::Blake2b;

	fn bad(what: &str) -> Error {
		Error::Other(format!("history point: {}", what))
	}
	fn take<'a>(bytes: &mut &'a [u8], size: usize) -> Result<&'a [u8], Error> {
		if bytes.len() < size {
			return Err(bad("the file is cut short"));
		}
		let (value, rest) = bytes.split_at(size);
		*bytes = rest;
		Ok(value)
	}

	// GRINPT1\0 | length u32 | receipt container | context
	let mut rest = bytes;
	if take(&mut rest, 8)? != b"GRINPT1\0" {
		return Err(bad("not a point file"));
	}
	let mut length = [0u8; 4];
	length.copy_from_slice(take(&mut rest, 4)?);
	let container = take(&mut rest, u32::from_be_bytes(length) as usize)?;

	// 1. The receipt: pinned image, pinned genesis, succinct proof.
	let endpoint = grin_history_verify::verify(container)
		.map_err(|e| bad(&format!("the receipt does not verify: {}", e)))?;

	// 2. The context: GRINCTX1 | peaks u8 | headers u8 | peaks | [length u16 | header]
	if take(&mut rest, 8)? != b"GRINCTX1" {
		return Err(bad("no context"));
	}
	let counts = take(&mut rest, 2)?;
	let (peak_count, header_count) = (counts[0] as usize, counts[1] as usize);
	let size = endpoint.height().saturating_add(1);
	if header_count == 0 || header_count as u64 != size.min(CONTEXT_HEADERS as u64) {
		return Err(bad("wrong number of context headers"));
	}
	let first = size - header_count as u64;
	if first == 0 {
		// Below height 61 a node may as well sync from genesis.
		return Err(bad("the endpoint is too close to genesis to start from"));
	}
	let peaks: Vec<Hash> = take(&mut rest, 32 * peak_count)?
		.chunks(32)
		.map(Hash::from_vec)
		.collect();

	let mut headers: Vec<BlockHeader> = Vec::with_capacity(header_count);
	let mut tip_bytes: &[u8] = &[];
	for _ in 0..header_count {
		let mut length = [0u8; 2];
		length.copy_from_slice(take(&mut rest, 2)?);
		let raw = take(&mut rest, u16::from_be_bytes(length) as usize)?;
		let header: BlockHeader = ser::deserialize_default(&mut &raw[..])
			.map_err(|_| bad("a context header does not parse"))?;
		// Only the canonical bytes: the context hash below is over what was read.
		if ser::ser_vec(&header, ProtocolVersion::local()).ok().as_deref() != Some(raw) {
			return Err(bad("a context header is not in canonical form"));
		}
		if let Some(previous) = headers.last() {
			if header.height != previous.height + 1 || header.prev_hash != previous.hash() {
				return Err(bad("the context headers are not linked"));
			}
		} else if header.height != first {
			return Err(bad("the context starts at the wrong height"));
		}
		// A header hash covers only the proof of work; the proof of work binds
		// the rest of the header. So every context header has to pass it.
		pow_verifier(&header).map_err(|_| bad("a context header has no valid proof of work"))?;
		headers.push(header);
		tip_bytes = raw;
	}
	if !rest.is_empty() {
		return Err(bad("bytes after the context"));
	}

	let tip = headers.last().expect("at least one header");
	if tip.height != endpoint.height()
		|| tip.hash().as_bytes()[..] != endpoint.header_hash()[..]
		|| tip.total_difficulty().to_num() != endpoint.total_work()
	{
		return Err(bad("the context does not end at the endpoint of the receipt"));
	}
	// The pinned program proves Mainnet history only.
	if genesis.hash() != crate::core::genesis::genesis_main().hash() {
		return Err(bad("the receipt is for Mainnet, this node is on another chain"));
	}

	// The context hash of grin-rfcs#96: the endpoint header, then for every
	// header after the first its timestamp, its own work, its secondary
	// scaling and whether its proof is secondary, then the MMR peaks after
	// the endpoint (computed here from the peaks before the context).
	let mut rows = Blake2b::new(32);
	rows.update(b"GRIN history checkpoint v1");
	rows.update(tip_bytes);
	let mut previous = 0u64;
	for (index, header) in headers.iter().enumerate() {
		let total = header.total_difficulty().to_num();
		if index > 0 {
			let timestamp = u64::try_from(header.timestamp.timestamp())
				.map_err(|_| bad("a context header has a time before 1970"))?;
			let work = total
				.checked_sub(previous)
				.ok_or_else(|| bad("the total work goes down in the context"))?;
			rows.update(&timestamp.to_be_bytes());
			rows.update(&work.to_be_bytes());
			rows.update(&header.pow.secondary_scaling.to_be_bytes());
			rows.update(&[u8::from(header.pow.is_secondary())]);
		}
		previous = total;
	}
	let after = peaks_after(first, &peaks, &headers)?;
	for peak in &after {
		rows.update(peak.as_bytes());
	}
	if rows.finalize().as_bytes()[..] != endpoint.context_commitment()[..] {
		return Err(bad("the context is not the one the receipt commits to"));
	}

	// The header MMR can be started at an even number of leaves only. A
	// context that starts at an odd height has its first header folded into
	// the peaks; the node then holds one header fewer in its MMR.
	let (first, peaks, below) = if first % 2 == 1 {
		let folded = peaks_after(first, &peaks, &headers[..1])?;
		(first + 1, folded, Some(headers.remove(0)))
	} else {
		(first, peaks, None)
	};
	if headers.is_empty() {
		return Err(bad("the context is too short"));
	}

	Ok(HistoryPoint {
		first,
		peaks,
		headers,
		below,
		root: Hash::from_vec(&endpoint.header_root()),
		kernels: None,
	})
}

/// The peaks of the header MMR after the context headers, from the peaks
/// before them: the plain MMR append, in memory.
#[cfg(feature = "history-point")]
fn peaks_after(first: u64, before: &[Hash], headers: &[BlockHeader]) -> Result<Vec<Hash>, Error> {
	use crate::core::core::pmmr;
	use crate::core::ser::PMMRIndexHashable;

	if before.len() != first.count_ones() as usize {
		return Err(Error::Other(
			"history point: wrong number of header MMR peaks".to_string(),
		));
	}
	let mut peaks = before.to_vec();
	for header in headers {
		let leaves = header.height;
		let mut pos = pmmr::insertion_to_pmmr_index(leaves);
		let mut node = header.hash_with_index(pos);
		let mut pending = leaves;
		while pending & 1 == 1 {
			pos += 1;
			let left = peaks.pop().expect("a peak for every set bit");
			node = (left, node).hash_with_index(pos);
			pending >>= 1;
		}
		peaks.push(node);
	}
	Ok(peaks)
}
