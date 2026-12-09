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

//! A node with no headers starts from a real Mainnet history point.
//! Needs the point file: GRIN_HISTORY_POINT=<path> cargo test --features history-point --test history_point
#![cfg(feature = "history-point")]

use grin_chain as chain;
use grin_core as core;

use self::chain::types::NoopAdapter;
use self::chain::Chain;
use self::core::core::hash::Hashed;
use self::core::global::{self, ChainTypes};
use self::core::{genesis, pow};
use std::sync::Arc;
use std::{env, fs};

fn start(dir: &str, point: Option<&[u8]>) -> Result<Chain, chain::Error> {
	start_with_kernels(dir, point, None)
}

fn start_with_kernels(
	dir: &str,
	point: Option<&[u8]>,
	kernels: Option<&[u8]>,
) -> Result<Chain, chain::Error> {
	Chain::init_with_history_point(
		dir.to_string(),
		Arc::new(NoopAdapter {}),
		genesis::genesis_main(),
		pow::verify_size,
		false,
		None,
		point,
		kernels,
		None,
		0,
	)
}

/// The mechanism under `skip_proven_kernels`: a kernel MMR that starts from
/// peaks. It needs no receipt, so any hashes serve as peaks here.
#[test]
fn a_kernel_mmr_starts_from_peaks() {
	use crate::chain::history_point::bag_peaks;
	use crate::chain::store::ChainStore;
	use crate::chain::txhashset::{self, PMMRHandle, TxHashSet};
	use crate::core::core::hash::Hash;
	use crate::core::core::BlockHeader;
	use crate::core::ser::ProtocolVersion;
	use std::path::Path;

	global::set_local_chain_type(ChainTypes::AutomatedTesting);
	let dir = "target/.kernel_seed_test";
	let _ = fs::remove_dir_all(dir);
	// Six kernels: an MMR of size 10 with two peaks.
	let peaks: Vec<Hash> = vec![1u8.hash(), 2u8.hash()];
	let root = bag_peaks(6, &peaks).unwrap();
	assert!(bag_peaks(6, &peaks[..1]).is_none());
	{
		let store = Arc::new(ChainStore::new(dir, None).unwrap());
		let mut header_pmmr = PMMRHandle::<BlockHeader>::new(
			Path::new(dir).join("header").join("header_head"),
			false,
			ProtocolVersion(1),
			None,
		)
		.unwrap();
		let mut trees = TxHashSet::open_with(dir.to_string(), store.clone(), None, true).unwrap();
		// The txhashset works against a chain head: any header will do.
		{
			let header = BlockHeader::default();
			let mut batch = store.batch().unwrap();
			batch.save_block_header(&header).unwrap();
			let tip = crate::chain::types::Tip::from_header(&header);
			batch.save_body_head(&tip).unwrap();
			batch.save_header_head(&tip).unwrap();
			batch.commit().unwrap();
		}
		// A good seed is taken (and rolled back here), so the refusals below
		// are about the count and the root.
		txhashset::extending_readonly(&mut header_pmmr, &mut trees, |ext, _| {
			ext.extension.seed_kernel_peaks(6, &peaks, root)
		})
		.unwrap();
		assert_eq!(trees.kernel_mmr_size(), 0);
		let mut batch = store.batch().unwrap();
		// Not at an odd count, not with the wrong root; nothing is kept then.
		for (leaves, peaks, root) in [(7, &peaks[..], root), (6, &peaks[..], 3u8.hash())] {
			assert!(txhashset::extending(&mut header_pmmr, &mut trees, &mut batch, |ext, _| {
				ext.extension.seed_kernel_peaks(leaves, peaks, root)
			})
			.is_err());
			assert_eq!(trees.kernel_mmr_size(), 0);
		}
		txhashset::extending(&mut header_pmmr, &mut trees, &mut batch, |ext, _| {
			ext.extension.seed_kernel_peaks(6, &peaks, root)
		})
		.unwrap();
		batch.commit().unwrap();
		assert_eq!(trees.kernel_mmr_size(), 10);
		assert_eq!(trees.roots().unwrap().kernel_root, root);
	}
	// And it is still there after a restart.
	{
		let store = Arc::new(ChainStore::new(dir, None).unwrap());
		let trees = TxHashSet::open_with(dir.to_string(), store, None, true).unwrap();
		assert_eq!(trees.kernel_mmr_size(), 10);
		assert_eq!(trees.roots().unwrap().kernel_root, root);
	}
	fs::remove_dir_all(dir).unwrap();
	println!("kernel MMR seeded from peaks");
}

#[test]
fn a_node_starts_from_a_history_point() {
	let Ok(path) = env::var("GRIN_HISTORY_POINT") else {
		eprintln!("skipped: set GRIN_HISTORY_POINT to a point file");
		return;
	};
	global::set_local_chain_type(ChainTypes::Mainnet);
	let point = fs::read(path).unwrap();
	let dir = "target/.history_point_test";
	let _ = fs::remove_dir_all(dir);

	let (height, hash) = {
		let chain = start(dir, Some(&point)).unwrap();
		let head = chain.header_head().unwrap();
		assert!(head.height > 61);
		// The endpoint and the context headers before it are held, down to an
		// even height; nothing below.
		let lowest = (head.height - 61) + (head.height - 61) % 2;
		assert_eq!(chain.get_header_by_height(head.height).unwrap().hash(), head.hash());
		assert!(chain.get_header_by_height(lowest).is_ok());
		assert!(chain.get_header_by_height(lowest - 1).is_err());
		assert!(chain.get_header_by_height(0).is_err());
		// Every held header has its parent, by hash: the difficulty window is whole.
		let lowest_header = chain.get_header_by_height(lowest).unwrap();
		assert_eq!(chain.get_previous_header(&lowest_header).is_ok(), lowest != head.height - 61);
		// The body of the chain is still at genesis: state sync comes next.
		assert_eq!(chain.head().unwrap().height, 0);
		let fork_point = chain.fork_point().unwrap();
		assert_eq!(fork_point.height, 0);
		assert!(chain.check_txhashset_needed(&fork_point).unwrap());
		// A locator names only headers that are held.
		let asked = [head.height, head.height - 1, lowest, lowest - 1, head.height - 100, 0];
		assert_eq!(chain.get_locator_hashes(head, &asked).unwrap().len(), 3);
		(head.height, head.hash())
	};

	// The node's own anchor: fold the lowest 20 headers held into the peaks.
	// (The mechanism only; where a node may put an anchor is decided by
	// `advance_header_floor`, which needs a synced state.)
	{
		let chain = start(dir, None).unwrap();
		let floor = chain.header_floor();
		assert_eq!(floor, (height - 61) + (height - 61) % 2);
		let (f, first) = chain.verify_held_headers().unwrap();
		assert_eq!((f, first), (floor, chain.get_header_by_height(floor).unwrap().hash()));
		assert!(chain.advance_header_floor(floor + 20).is_err(), "no state yet");
		assert!(chain.fold_headers_below(floor + 21).is_err(), "odd height");
		chain.fold_headers_below(floor + 20).unwrap();
		assert_eq!(chain.header_floor(), floor + 20);
		assert!(chain.get_header_by_height(floor + 19).is_err());
		let new_first = chain.get_header_by_height(floor + 20).unwrap();
		assert!(chain.get_previous_header(&new_first).is_ok());
		assert_eq!(chain.header_head().unwrap().hash(), hash);
		assert_eq!(chain.verify_held_headers().unwrap(), (floor + 20, new_first.hash()));
		println!("anchor set at {} (was {})", floor + 20, floor);
	}
	{
		let chain = start(dir, None).unwrap();
		assert_eq!(chain.header_floor(), height - 61 + (height - 61) % 2 + 20);
		assert_eq!(chain.header_head().unwrap().hash(), hash);
		chain.verify_held_headers().unwrap();
		// and once more, on top of the first anchor
		let floor = chain.header_floor();
		chain.fold_headers_below(floor + 10).unwrap();
		chain.verify_held_headers().unwrap();
		assert!(chain.get_header_by_height(floor + 9).is_err());
		assert!(chain.get_header_by_height(floor + 10).is_ok());
	}

	// A restart finds the same header chain, with or without the point given.
	for again in [None, Some(&point[..])] {
		let chain = start(dir, again).unwrap();
		let head = chain.header_head().unwrap();
		assert_eq!((head.height, head.hash()), (height, hash));
		assert!(chain.get_header_by_height(height - 62).is_err());
		assert!(chain.get_header_by_height(height - 20).is_ok());
	}
	fs::remove_dir_all(dir).unwrap();

	// A point with one changed byte is refused, wherever the byte is, and leaves no header chain.
	for at in [20, point.len() / 2, point.len() - 300, point.len() - 1] {
		let mut bad = point.clone();
		bad[at] ^= 1;
		assert!(start(dir, Some(&bad)).is_err(), "a point changed at byte {} was accepted", at);
		fs::remove_dir_all(dir).unwrap();
	}
	println!("started from height {} {}", height, hash);

	// A kernel receipt has to be about the endpoint of the history point. The
	// small demo receipt (49 kernels) verifies, but it is not about this chain.
	if let Ok(path) = env::var("GRIN_KERNEL_POINT") {
		let kernels = fs::read(path).unwrap();
		let error = start_with_kernels(dir, Some(&point), Some(&kernels))
			.err()
			.expect("a kernel receipt for other kernels was accepted")
			.to_string();
		assert!(error.contains("the receipt covers 49 kernels"), "{}", error);
		assert!(start(dir, None).is_err() || start(dir, None).unwrap().header_head().unwrap().height == 0);
		let _ = fs::remove_dir_all(dir);
		// With one byte changed it does not even verify.
		let mut bad = kernels.clone();
		let at = bad.len() - 40;
		bad[at] ^= 1;
		let error = start_with_kernels(dir, Some(&point), Some(&bad)).err().unwrap().to_string();
		assert!(error.contains("kernel point"), "{}", error);
		let _ = fs::remove_dir_all(dir);
		println!("kernel receipt for other kernels refused");
	}
}

/// A kernel receipt without a history point: the node starts from genesis as
/// any node, with the receipt on record; the header the receipt ends at is
/// looked for when the headers are there. The demo receipt covers 49 kernels
/// (an odd number: the kernel MMR is not started from it).
#[test]
fn a_kernel_receipt_alone_starts_from_genesis() {
	let Ok(path) = env::var("GRIN_KERNEL_POINT") else {
		println!("GRIN_KERNEL_POINT is not set: skipped");
		return;
	};
	global::set_local_chain_type(ChainTypes::Mainnet);
	let dir = "target/.history_point_kernels_alone";
	let _ = fs::remove_dir_all(dir);
	let kernels = fs::read(path).unwrap();
	{
		let chain = start_with_kernels(dir, None, Some(&kernels)).unwrap();
		assert_eq!(chain.header_floor(), 0);
		assert_eq!(chain.header_head().unwrap().height, 0);
		// Only the genesis header so far: no header ends at 49 kernels.
		let error = chain.resolve_kernel_floor().err().expect("bound to a header it is not of").to_string();
		assert!(error.contains("the receipt covers 49 kernels"), "{}", error);
		println!("kernel receipt alone: started from genesis; {}", error);
	}
	// A restart reads the record: still an ordinary header chain from genesis.
	{
		let chain = start_with_kernels(dir, None, None).unwrap();
		assert_eq!(chain.header_floor(), 0);
		assert!(chain.resolve_kernel_floor().is_err());
	}
	// With one byte changed the receipt does not verify, and nothing starts.
	let _ = fs::remove_dir_all(dir);
	let mut bad = kernels.clone();
	let at = bad.len() - 40;
	bad[at] ^= 1;
	assert!(start_with_kernels(dir, None, Some(&bad)).is_err());
	let _ = fs::remove_dir_all(dir);
}

/// A range proof point (GSZKR M6) is verified with its output peaks and its
/// bitmap; whether it is the state of a header is a separate check. The demo
/// point is over a made-up tree, so it is the state of no header of a chain.
#[test]
fn a_range_proof_point_is_verified_and_is_of_no_other_header() {
	let Ok(path) = env::var("GRIN_RANGEPROOF_POINT") else {
		println!("GRIN_RANGEPROOF_POINT is not set: skipped");
		return;
	};
	global::set_local_chain_type(ChainTypes::Mainnet);
	let bytes = fs::read(path).unwrap();
	let point = chain::history_point::open_rangeproofs(&bytes).unwrap();
	let covered = (0..point.leaves).filter(|leaf| point.covers(*leaf)).count();
	println!(
		"range proof point: {} leaves, {} with a checked range proof, {} output peaks",
		point.leaves,
		covered,
		point.output_peaks.len()
	);
	assert_eq!(point.output_peaks.len() as u32, point.leaves.count_ones());
	assert!(covered > 0 && !point.covers(point.leaves) && !point.unchecked);
	assert!(!point.is_of(&genesis::genesis_main().header));

	// One leaf more or less in the bitmap, one byte of the peaks, one of the receipt.
	for at in [bytes.len() - 3, bytes.len() - point.bitmap.len() - 100, bytes.len() / 2] {
		let mut bad = bytes.clone();
		bad[at] ^= 0x10;
		let error = chain::history_point::open_rangeproofs(&bad)
			.err()
			.expect("a changed range proof point was accepted");
		println!("refused: {}", error);
	}
}
