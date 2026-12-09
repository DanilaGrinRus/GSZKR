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

//! Range proofs of old outputs, fetched when asked for.
//!
//! A node whose state was taken without the range proofs of the outputs that
//! existed before it (light state, levels 2 and 3) cannot give a wallet those
//! proofs, and a wallet restored from a seed needs them to find its outputs.
//! They are then fetched for the time of the search: segments of the range
//! proof MMR at the header peers serve the state at now, each checked against
//! the range proof root in that header with the bitmap of the outputs unspent
//! at it. Nothing is written to disk, and what has been read is let go.

use crate::core::core::hash::Hash;
use crate::core::core::pmmr;
use crate::core::core::{BlockHeader, Segment, SegmentIdentifier};
use crate::error::Error;
use crate::util::secp::pedersen::RangeProof;
use croaring::Bitmap;
use std::collections::{HashMap, HashSet};

/// Height of the segments asked for (2048 leaves).
pub const SEGMENT_HEIGHT: u8 = crate::pibd_params::RANGEPROOF_SEGMENT_HEIGHT;

/// The proofs held for one search.
pub struct OldRangeProofs {
	header: BlockHeader,
	bitmap: Bitmap,
	wanted: HashSet<u64>,
	done: HashSet<u64>,
	proofs: HashMap<u64, RangeProof>,
}

impl OldRangeProofs {
	/// For segments at `header`, with the bitmap of the outputs unspent at it.
	pub fn new(header: BlockHeader, bitmap: Bitmap) -> OldRangeProofs {
		OldRangeProofs {
			header,
			bitmap,
			wanted: HashSet::new(),
			done: HashSet::new(),
			proofs: HashMap::new(),
		}
	}

	/// The header the segments are asked at.
	pub fn header(&self) -> &BlockHeader {
		&self.header
	}

	/// The segment that holds the leaf at this position of the MMR.
	pub fn segment_of(pos0: u64) -> u64 {
		pmmr::n_leaves(pos0 + 1).saturating_sub(1) >> SEGMENT_HEIGHT
	}

	/// Whether a leaf at this position is covered by the header at all (an
	/// output created after it is not, and its proof is in the node's own state).
	pub fn covers(&self, pos0: u64) -> bool {
		pos0 < self.header.output_mmr_size
	}

	/// Note that this segment has been asked for. False if it is here already.
	pub fn want(&mut self, idx: u64) -> bool {
		if self.done.contains(&idx) {
			return false;
		}
		self.wanted.insert(idx);
		true
	}

	/// Whether this segment has arrived.
	pub fn has(&self, idx: u64) -> bool {
		self.done.contains(&idx)
	}

	/// A segment from a peer. Taken only if it was asked for, at this header;
	/// kept only if it passes the node's own check against the range proof
	/// root of the header. Only the leaves that check reads are kept: those
	/// of outputs unspent at the header. Returns whether the segment was
	/// meant for this search (and so is not one for the state download).
	pub fn accept(&mut self, hash: Hash, segment: &Segment<RangeProof>) -> Result<bool, Error> {
		use crate::core::core::hash::Hashed;
		let id: SegmentIdentifier = segment.identifier();
		if hash != self.header.hash() || id.height != SEGMENT_HEIGHT || !self.wanted.contains(&id.idx)
		{
			return Ok(false);
		}
		segment.validate(
			self.header.output_mmr_size,
			Some(&self.bitmap),
			self.header.range_proof_root,
		)?;
		for (pos0, proof) in segment.leaf_iter() {
			if let Some(leaf) = pmmr::pmmr_leaf_to_insertion_index(pos0) {
				if self.bitmap.contains(leaf as u32) {
					self.proofs.insert(pos0, proof.clone());
				}
			}
		}
		self.wanted.remove(&id.idx);
		self.done.insert(id.idx);
		Ok(true)
	}

	/// The proof of the output at this position, if its segment has arrived.
	pub fn get(&self, pos0: u64) -> Option<RangeProof> {
		self.proofs.get(&pos0).cloned()
	}

	/// Let go of everything below this position: the search has moved past it.
	pub fn release_below(&mut self, pos0: u64) {
		self.proofs.retain(|p, _| *p >= pos0);
	}

	/// Number of proofs held.
	pub fn held(&self) -> usize {
		self.proofs.len()
	}
}
