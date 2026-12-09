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

//! A Grin node inside the wallet process.
//!
//! [`EmbeddedNode::start`] runs the node in this process, with its REST APIs
//! off, and [`EmbeddedNode::client`] gives a `NodeClient` that makes the same
//! calls the wallet's HTTP client makes, directly.

use grin_api as api;
use grin_chain as chain;
use grin_core as core;
use grin_servers as servers;
use grin_util as util;
use grin_wallet_libwallet as libwallet;

use self::chain::SyncStatus;
use self::core::core::hash::Hashed;
use self::core::core::{Transaction, TxKernel};
use self::core::global::{self, ChainTypes};
use self::libwallet::{NodeClient, NodeVersionInfo};
use self::util::secp::pedersen;
use self::util::ToHex;
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// How to run the node.
#[derive(Clone, Debug)]
pub struct NodeSettings {
	/// Folder for the node's data. One node per folder.
	pub dir: PathBuf,
	/// Which chain.
	pub chain_type: ChainTypes,
	/// A history point. Used only by a node that has no headers yet.
	/// `NodeSettings::new` puts the one built into the program here.
	pub history_point: Option<Vec<u8>>,
	/// A kernel point for the endpoint of the history point, likewise.
	pub kernel_point: Option<Vec<u8>>,
	/// A range proof point file (a receipt for the range proofs of the
	/// outputs unspent at a header): the node then does not download the
	/// range proofs from before that header.
	pub rangeproof_point: Option<Vec<u8>>,
	/// With a kernel point: whether not to download the kernels it covers.
	/// `None`: the node does so when the receipt allows it.
	pub skip_proven_kernels: Option<bool>,
	/// The kind of state the node downloads. Fixed when the state is first
	/// downloaded. Everything after the state is validated in full whatever
	/// the choice.
	pub state: StateKind,
	/// Port for the node's p2p listener; the Grin default when `None`.
	pub p2p_port: Option<u16>,
	/// Address for the node's HTTP APIs (what a wallet's
	/// `check_node_api_http_addr` points at). `None`: no HTTP, the node is
	/// reached through [`EmbeddedNode::client`] only.
	pub api_http_addr: Option<String>,
	/// Key for the node's anchor record, derived from the wallet seed. With
	/// it the node keeps an anchor (see [`EmbeddedNode::update_anchor`]) and
	/// refuses, at start, node data that does not match it.
	pub anchor_key: Option<[u8; 32]>,
	/// How far below the chain head the anchor is set, in blocks.
	pub anchor_depth: u64,
}

impl NodeSettings {
	/// Two days of blocks: the depth at which the node itself takes the
	/// state as final when it fast-syncs.
	pub const DEFAULT_ANCHOR_DEPTH: u64 = 2880;

	/// A Mainnet node in this folder that starts from the points built into
	/// the program. What it skips follows from them: with the history point,
	/// the headers from genesis; with a kernel point too, the old kernels.
	pub fn new<P: Into<PathBuf>>(dir: P) -> NodeSettings {
		NodeSettings {
			dir: dir.into(),
			chain_type: ChainTypes::Mainnet,
			history_point: Some(crate::points::HISTORY_POINT.to_vec()),
			kernel_point: crate::points::KERNEL_POINT.map(|p| p.to_vec()),
			rangeproof_point: crate::points::RANGEPROOF_POINT.map(|p| p.to_vec()),
			skip_proven_kernels: None,
			state: StateKind::Full,
			p2p_port: None,
			api_http_addr: None,
			anchor_key: None,
			anchor_depth: NodeSettings::DEFAULT_ANCHOR_DEPTH,
		}
	}

	/// Run on Testnet. The receipts built into the program are of Mainnet, so
	/// none is used: an ordinary node, from genesis, with Testnet's ports.
	pub fn for_testnet(&mut self) {
		self.chain_type = ChainTypes::Testnet;
		self.history_point = None;
		self.kernel_point = None;
		self.rangeproof_point = None;
		self.p2p_port.get_or_insert(13414);
	}

	/// Rely on these receipts only, as far as the program has them. Returns
	/// what the node will use and a note for each receipt left out.
	///
	/// The kernel receipt without the header receipt: the headers are synced
	/// from genesis, and the node checks the receipt against the header it
	/// ends at before it downloads the state.
	pub fn set_receipts(&mut self, asked: Receipts) -> Result<(Receipts, Vec<&'static str>), String> {
		let (have, notes) = asked.available();
		self.history_point = have.headers.then(|| crate::points::HISTORY_POINT.to_vec());
		self.kernel_point = match have.kernels {
			true => crate::points::KERNEL_POINT.map(|p| p.to_vec()),
			false => None,
		};
		self.rangeproof_point = match have.range_proofs {
			true => crate::points::RANGEPROOF_POINT.map(|p| p.to_vec()),
			false => None,
		};
		Ok((have, notes))
	}
}

/// Which receipts the node relies on. A receipt replaces a download and a
/// check of the node's own: the header receipt, the headers below the
/// history point; the kernel receipt, the kernels it covers; the range proof
/// receipt, the range proofs of the outputs unspent at its header.
///
/// The receipts are built into the program (`../points` at build time). One
/// that is asked for and is not in the build is left out, and the node does
/// that part itself, as `StateKind` says: see [`Receipts::available`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receipts {
	/// The header receipt: start the header chain from the history point.
	pub headers: bool,
	/// The kernel receipt.
	pub kernels: bool,
	/// The range proof receipt.
	pub range_proofs: bool,
}

impl Receipts {
	/// Every receipt there is.
	pub const ALL: Receipts = Receipts {
		headers: true,
		kernels: true,
		range_proofs: true,
	};

	/// From the setting: "headers", "kernels", "headers+kernels" or "all".
	pub fn parse(text: &str) -> Option<Receipts> {
		let none = Receipts {
			headers: false,
			kernels: false,
			range_proofs: false,
		};
		match text {
			"headers" => Some(Receipts { headers: true, ..none }),
			"kernels" => Some(Receipts { kernels: true, ..none }),
			"headers+kernels" => Some(Receipts {
				headers: true,
				kernels: true,
				..none
			}),
			"all" => Some(Receipts::ALL),
			_ => None,
		}
	}

	/// What this program can use of them, and for each receipt left out, why.
	pub fn available(self) -> (Receipts, Vec<&'static str>) {
		let mut notes = vec![];
		let mut have = self;
		if self.kernels && crate::points::KERNEL_POINT.is_none() {
			have.kernels = false;
			notes.push("no kernel receipt in this build");
		}
		if self.range_proofs && crate::points::RANGEPROOF_POINT.is_none() {
			have.range_proofs = false;
			notes.push("no range proof receipt in this build");
		}
		(have, notes)
	}
}

impl fmt::Display for Receipts {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let names: Vec<&str> = [
			(self.headers, "headers"),
			(self.kernels, "kernels"),
			(self.range_proofs, "range proofs"),
		]
		.iter()
		.filter(|(on, _)| *on)
		.map(|(_, name)| *name)
		.collect();
		if names.is_empty() {
			write!(f, "none (an ordinary node, from genesis)")
		} else {
			write!(f, "{}", names.join(", "))
		}
	}
}

/// How much of the state as of its own starting height the node downloads
/// and checks for itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateKind {
	/// Everything: outputs, range proofs, the whole kernel history.
	Full,
	/// No kernel history (about 0.7 GB) and no check of the old kernel
	/// signatures. The node relies on the proof of work for "no coins were
	/// created in the past".
	Light,
	/// As `Light`, and no range proofs of outputs created before the state
	/// (about 0.24 GB) either. When the wallet needs them (it is restored from
	/// a seed, or asked to scan) they alone are fetched from peers, checked
	/// against the header, kept in memory for the search and never written to
	/// disk. The state stays as it is.
	Minimal,
	/// The same state as `Minimal`, fetched the way GrinSight fetches it:
	/// outputs in large segments, more requests in flight.
	Gszk,
}

impl StateKind {
	fn level(self) -> u8 {
		match self {
			StateKind::Full => 0,
			StateKind::Light => 1,
			StateKind::Minimal => 2,
			StateKind::Gszk => 3,
		}
	}
}

/// Where the node is.
#[derive(Clone, Debug)]
pub struct NodeStatus {
	/// The node's own sync status.
	pub sync: SyncStatus,
	/// Height of the header chain.
	pub header_height: u64,
	/// Height of the validated chain.
	pub height: u64,
	/// Connected peers.
	pub peers: u32,
}

impl NodeStatus {
	/// The node has validated the chain up to the network's tip.
	pub fn is_synced(&self) -> bool {
		self.sync == SyncStatus::NoSync && self.height > 0
	}
}

impl fmt::Display for NodeStatus {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let what = match self.sync {
			SyncStatus::NoSync => "synced".to_string(),
			SyncStatus::Initial | SyncStatus::AwaitingPeers(_) => "waiting for peers".to_string(),
			SyncStatus::HeaderSync { .. } => "headers".to_string(),
			SyncStatus::BodySync { .. } => "blocks".to_string(),
			other => format!("state: {:?}", other),
		};
		write!(
			f,
			"{} | headers {} | chain {} | peers {}",
			what, self.header_height, self.height, self.peers
		)
	}
}

/// A running node. Dropping it without `stop` leaves the node threads running
/// until the process ends.
pub struct EmbeddedNode {
	server: servers::Server,
	settings: NodeSettings,
}

/// The anchor record: the height of the lowest header the node holds and the
/// hash of that header, with a MAC under a key from the wallet seed.
///
/// The header at that height commits (through `prev_root`) to every header
/// below it, and the node re-checks the headers above it at start, so these
/// two values pin the whole header chain on disk. Only the wallet that
/// validated the chain can write the record; nothing from outside can
/// replace it. When the record is missing or does not match, the node data
/// is dropped and the chain is built again from the history point.
mod anchor {
	use std::fs;
	use std::path::{Path, PathBuf};

	pub type Anchor = (u64, String);

	fn mac(key: &[u8; 32], anchor: &Anchor) -> String {
		let text = format!("GSZKR anchor v1 {} {}", anchor.0, anchor.1);
		let hash = blake2_rfc::blake2b::blake2b(32, key, text.as_bytes());
		hash.as_bytes().iter().map(|b| format!("{:02x}", b)).collect()
	}

	pub fn paths(dir: &Path) -> [PathBuf; 2] {
		[dir.join("anchor"), dir.join("anchor.next")]
	}

	/// The records on disk whose MAC is good (the current one, and the one
	/// written just before an anchor move, if the move was interrupted).
	pub fn read(dir: &Path, key: &[u8; 32]) -> Vec<Anchor> {
		let mut found = vec![];
		for path in paths(dir) {
			let Ok(text) = fs::read_to_string(&path) else {
				continue;
			};
			let words: Vec<&str> = text.split_whitespace().collect();
			if let [height, hash, tag] = words[..] {
				if let Ok(height) = height.parse::<u64>() {
					let anchor = (height, hash.to_string());
					if mac(key, &anchor) == tag {
						found.push(anchor);
					}
				}
			}
		}
		found
	}

	pub fn write(path: &Path, key: &[u8; 32], anchor: &Anchor) -> Result<(), String> {
		let text = format!("{} {} {}\n", anchor.0, anchor.1, mac(key, anchor));
		fs::write(path, text).map_err(|e| format!("anchor record {:?}: {}", path, e))
	}
}

impl EmbeddedNode {
	/// Start the node. Returns once it is running; it then syncs in the
	/// background (see `status`, `wait_synced`).
	///
	/// A history point or a kernel point that does not verify is an error:
	/// the node does not fall back to a sync from genesis by itself.
	pub fn start(settings: NodeSettings) -> Result<EmbeddedNode, String> {
		let Some(key) = settings.anchor_key else {
			return EmbeddedNode::run(settings);
		};
		if settings.history_point.is_none() {
			// From genesis the node holds every header: nothing to anchor.
			return EmbeddedNode::run(settings);
		}
		std::fs::create_dir_all(&settings.dir)
			.map_err(|e| format!("embedded node folder {:?}: {}", settings.dir, e))?;
		let chain_data = settings.dir.join("chain_data");
		let [current, next] = anchor::paths(&settings.dir);
		let reset = |why: &str| -> Result<(), String> {
			warn!("embedded node: {}; building again from the history point", why);
			for path in [&current, &next] {
				let _ = std::fs::remove_file(path);
			}
			if chain_data.exists() {
				std::fs::remove_dir_all(&chain_data)
					.map_err(|e| format!("removing {:?}: {}", chain_data, e))?;
			}
			Ok(())
		};

		// Node data without a valid anchor record is not used.
		let mut records = anchor::read(&settings.dir, &key);
		if records.is_empty() && chain_data.exists() {
			reset("node data without a valid anchor record")?;
		}
		for attempt in 0..2 {
			let node = EmbeddedNode::run(settings.clone())?;
			let held = node
				.server
				.chain
				.verify_held_headers()
				.map(|(height, hash)| (height, hash.to_hex()));
			match held {
				Ok(held) if held.0 > 0 && (records.is_empty() || records.contains(&held)) => {
					// A fresh start from the point (the receipt was verified
					// just now), or the chain this wallet anchored.
					anchor::write(&current, &key, &held)?;
					let _ = std::fs::remove_file(&next);
					return Ok(node);
				}
				other => {
					node.stop();
					if attempt == 1 {
						return Err(format!(
							"embedded node: the header chain does not match the anchor ({:?})",
							other
						));
					}
					reset("the header chain on disk does not match the anchor record")?;
					records.clear();
				}
			}
		}
		unreachable!()
	}

	/// Move the anchor up to `anchor_depth` blocks below the chain head, if
	/// the node is synced and that is above the current anchor. The headers
	/// below it are folded into the header MMR peaks and dropped; the node
	/// validated each of them itself. Returns the new anchor height.
	pub fn update_anchor(&self) -> Result<Option<u64>, String> {
		if self.settings.history_point.is_none() {
			// From genesis the node holds every header: no anchor.
			return Ok(None);
		}
		let Some(key) = self.settings.anchor_key else {
			return Ok(None);
		};
		if !self.status().is_synced() {
			return Ok(None);
		}
		let chain = &self.server.chain;
		let Some(height) = chain.header_anchor_candidate(self.settings.anchor_depth) else {
			return Ok(None);
		};
		let header = chain
			.get_header_by_height(height)
			.map_err(|e| format!("anchor: header at {}: {}", height, e))?;
		let [current, next] = anchor::paths(&self.settings.dir);
		let record = (height, header.hash().to_hex());
		// The new record first: if the move is interrupted, either record
		// matches what is on disk.
		anchor::write(&next, &key, &record)?;
		chain
			.advance_header_floor(height)
			.map_err(|e| format!("anchor: {}", e))?;
		anchor::write(&current, &key, &record)?;
		let _ = std::fs::remove_file(&next);
		Ok(Some(height))
	}

	fn run(settings: NodeSettings) -> Result<EmbeddedNode, String> {
		// What the node binary sets at startup. The wallet has set the chain
		// type and the fee base already; these calls keep what is set.
		global::init_global_chain_type(settings.chain_type);
		global::init_global_nrd_enabled(settings.chain_type != ChainTypes::Mainnet);
		global::init_global_accept_fee_base(global::DEFAULT_ACCEPT_FEE_BASE);

		std::fs::create_dir_all(&settings.dir)
			.map_err(|e| format!("embedded node folder {:?}: {}", settings.dir, e))?;
		let path = |p: &PathBuf| p.to_string_lossy().into_owned();

		let mut config = servers::ServerConfig::default();
		global::init_global_future_time_limit(config.future_time_limit);
		config.db_root = path(&settings.dir.join("chain_data"));
		config.chain_type = settings.chain_type;
		// The node reads its points from files: they are written from what
		// this program holds on every start.
		let point_file = |name: &str, bytes: &Option<Vec<u8>>| -> Result<Option<String>, String> {
			let file = settings.dir.join(name);
			match bytes {
				Some(bytes) => {
					std::fs::write(&file, bytes).map_err(|e| format!("{:?}: {}", file, e))?;
					Ok(Some(path(&file)))
				}
				None => {
					let _ = std::fs::remove_file(&file);
					Ok(None)
				}
			}
		};
		config.history_point = point_file("history.gsz", &settings.history_point)?;
		config.kernel_point = point_file("kernels.gskpoint", &settings.kernel_point)?;
		config.rangeproof_point = point_file("rangeproofs.gsrpt", &settings.rangeproof_point)?;
		config.skip_proven_kernels = settings.skip_proven_kernels;
		config.light_state = Some(settings.state.level());
		match &settings.api_http_addr {
			// The node's own HTTP APIs, for a wallet in another process. The
			// Foreign API (what a wallet uses) is open on that address, as it
			// has no call that changes the node; the Owner API gets a secret.
			Some(addr) => {
				config.api_http_addr = addr.clone();
				let secret = settings.dir.join(".api_secret");
				if !secret.exists() {
					let mut bytes = [0u8; 20];
					ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
						.map_err(|_| "no randomness for the API secret".to_string())?;
					let text: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
					std::fs::write(&secret, text).map_err(|e| format!("{:?}: {}", secret, e))?;
				}
				config.api_secret_path = Some(path(&secret));
				config.foreign_api_secret_path = None;
			}
			// Nothing listens for HTTP: the wallet calls the node directly.
			None => {
				config.disable_api = Some(true);
				config.api_secret_path = None;
				config.foreign_api_secret_path = None;
			}
		}
		config.run_tui = Some(false);
		config.stratum_mining_config = None;
		if let Some(port) = settings.p2p_port {
			config.p2p_config.port = port;
		}

		// The node takes a channel for stopping its REST APIs; none run here.
		let api_chan = tokio::sync::mpsc::channel::<()>(1);
		let server = servers::Server::new(config, None, None, api_chan)
			.map_err(|e| format!("embedded node: {:?}", e))?;
		// For the states without old range proofs: how the node answers a
		// wallet that lists outputs with their proofs.
		let chain = Arc::downgrade(&server.chain);
		let peers = server.p2p.peers.clone();
		server.chain.set_outputs_page_provider(Box::new(move |start, max, end| {
			let chain = chain
				.upgrade()
				.ok_or_else(|| chain::Error::Other("the node has stopped".to_string()))?;
			fetch_outputs_page(&chain, &peers, start, max, end)
		}));
		info!("embedded node started in {:?}", settings.dir);
		Ok(EmbeddedNode { server, settings })
	}

	/// Where the node is now.
	pub fn status(&self) -> NodeStatus {
		NodeStatus {
			sync: self.server.sync_state.status(),
			header_height: self.server.header_head().map(|t| t.height).unwrap_or(0),
			height: self.server.head().map(|t| t.height).unwrap_or(0),
			peers: self.server.peer_count(),
		}
	}

	/// Block until the node is synced or `give_up` says to stop waiting.
	/// `progress` is called when the status line changes. Returns whether the
	/// node is synced.
	pub fn wait_synced<P, G>(&self, mut progress: P, give_up: G) -> bool
	where
		P: FnMut(&NodeStatus),
		G: Fn() -> bool,
	{
		let mut last = String::new();
		loop {
			let status = self.status();
			let line = status.to_string();
			if line != last {
				progress(&status);
				last = line;
			}
			if status.is_synced() {
				return true;
			}
			if give_up() {
				return false;
			}
			thread::sleep(Duration::from_secs(2));
		}
	}

	/// Write to `path` what a range proof receipt (M6) is made from: the
	/// header at the head of the chain and, in the order of the output MMR,
	/// every unspent output with its range proof and every spent subtree as
	/// its two hashes. Returns (header height, unspent outputs, subtrees).
	/// For a node in the `Full` or `Light` state: the others do not hold
	/// the old range proofs.
	pub fn range_proof_dump(&self, path: &std::path::Path) -> Result<(u64, u64, u64), String> {
		use std::io::Write;
		let file = std::fs::File::create(path).map_err(|e| format!("{}: {}", path.display(), e))?;
		let mut out = std::io::BufWriter::with_capacity(1 << 20, file);
		let done = self
			.server
			.chain
			.range_proof_dump(&mut out)
			.map_err(|e| e.to_string())?;
		out.flush().map_err(|e| format!("{}: {}", path.display(), e))?;
		Ok(done)
	}

	/// Write to `path` what a kernel receipt (M5) is made from: the header at
	/// the head of the chain and every kernel in the order of the kernel
	/// MMR. Returns (header height, kernels). For a node in the `Full` state.
	pub fn kernel_dump(&self, path: &std::path::Path) -> Result<(u64, u64), String> {
		use std::io::Write;
		let file = std::fs::File::create(path).map_err(|e| format!("{}: {}", path.display(), e))?;
		let mut out = std::io::BufWriter::with_capacity(1 << 20, file);
		let done = self.server.chain.kernel_dump(&mut out).map_err(|e| e.to_string())?;
		out.flush().map_err(|e| format!("{}: {}", path.display(), e))?;
		Ok(done)
	}

	/// Both dumps at one header with an even number of kernels, into
	/// `dir/kernels.dump` and `dir/rangeproofs.dump`: one endpoint for the
	/// kernel receipt and the range proof receipt. `None`, with nothing
	/// kept, while the head has an odd number of kernels: try again after
	/// the next block. Returns (header height, kernels, unspent outputs,
	/// spent subtrees). For a node in the `Full` state.
	pub fn receipt_dumps(&self, dir: &std::path::Path) -> Result<Option<(u64, u64, u64, u64)>, String> {
		use std::io::Write;
		std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
		let paths = [dir.join("kernels.dump"), dir.join("rangeproofs.dump")];
		let open = |path: &std::path::Path| {
			std::fs::File::create(path)
				.map(|file| std::io::BufWriter::with_capacity(1 << 20, file))
				.map_err(|e| format!("{}: {}", path.display(), e))
		};
		let (mut kernels, mut range_proofs) = (open(&paths[0])?, open(&paths[1])?);
		let done = self
			.server
			.chain
			.receipt_dumps(&mut kernels, &mut range_proofs, true)
			.map_err(|e| e.to_string())?;
		kernels.flush().map_err(|e| e.to_string())?;
		range_proofs.flush().map_err(|e| e.to_string())?;
		if done.is_none() {
			for path in &paths {
				let _ = std::fs::remove_file(path);
			}
		}
		Ok(done)
	}

	/// A node client for the wallet. It stays usable while the node runs.
	pub fn client(&self) -> EmbeddedNodeClient {
		EmbeddedNodeClient {
			chain: self.server.chain.clone(),
			tx_pool: self.server.tx_pool.clone(),
			sync_state: self.server.sync_state.clone(),
			version_info: None,
		}
	}

	/// Stop the node and wait for its threads.
	pub fn stop(self) {
		self.server.stop();
	}
}

/// The wallet's view of the node in this process: the node's Foreign API,
/// called directly.
#[derive(Clone)]
pub struct EmbeddedNodeClient {
	chain: Arc<chain::Chain>,
	tx_pool: servers::ServerTxPool,
	sync_state: Arc<chain::SyncState>,
	version_info: Option<NodeVersionInfo>,
}

fn failed<E: fmt::Display>(call: &str, e: E) -> libwallet::Error {
	let report = format!("embedded node, {}: {}", call, e);
	error!("{}", report);
	libwallet::Error::ClientCallback(report)
}

// The node's Foreign API over this node. (A macro, so that the pool adapter
// types of the node need no name here.)
macro_rules! foreign {
	($client:expr) => {
		api::Foreign::new(
			Arc::downgrade(&$client.chain),
			Arc::downgrade(&$client.tx_pool),
			Arc::downgrade(&$client.sync_state),
		)
	};
}

/// Unspent outputs with their range proofs, for a node that did not take the
/// old range proofs with its state (`Minimal`, `Gszk`): the outputs come from
/// the node's state, the proofs it does not hold are fetched from peers for
/// the time of the search. See `chain::old_rangeproofs`. This is what the
/// node's own `unspent_outputs_by_pmmr_index` calls in those states, so the
/// HTTP API and the in-process client answer alike.
///
/// Returns (last index retrieved, highest index, outputs).
fn fetch_outputs_page(
	chain: &chain::Chain,
	peers: &grin_p2p::Peers,
	start_index: u64,
	max_count: u64,
	max_index: Option<u64>,
) -> Result<(u64, u64, Vec<grin_core::core::Output>), chain::Error> {
	use chain::old_rangeproofs::{OldRangeProofs, SEGMENT_HEIGHT};
	use grin_core::core::SegmentIdentifier;
	use std::collections::{BTreeSet, HashMap};
	use std::time::Instant;

	const AHEAD: u64 = 32; // segments asked for beyond the ones needed now
	const PER_PEER: usize = 4; // requests in flight to one peer
	const ANSWER: Duration = Duration::from_secs(20); // then another peer is asked
	const GIVE_UP: Duration = Duration::from_secs(50); // under the wallet's HTTP timeout

	let max = std::cmp::min(max_count, 10_000);
	let started = Instant::now();
	// (segment, when asked, of whom)
	let mut asked: HashMap<u64, (Instant, std::net::SocketAddr)> = HashMap::new();
	loop {
		// The header peers serve the state at now. If it moves during the
		// search, what was held is dropped and asked for again.
		let header = chain.old_rangeproofs_open()?;
		let (last, highest, outputs) =
			chain.unspent_output_ids_by_pmmr_index(start_index, max, max_index);
		let covered = |pos0: u64| pos0 < header.output_mmr_size;
		let needed: BTreeSet<u64> = outputs
			.iter()
			.filter(|(pos0, _)| covered(*pos0) && chain.local_rangeproof(*pos0).is_none())
			.map(|(pos0, _)| OldRangeProofs::segment_of(*pos0))
			.collect();
		let missing: Vec<u64> = needed
			.iter()
			.copied()
			.filter(|idx| !chain.old_rangeproofs(|held| held.has(*idx)).unwrap_or(false))
			.collect();

		if missing.is_empty() {
			let mut page = Vec::with_capacity(outputs.len());
			for (pos0, id) in outputs {
				let proof = chain
					.local_rangeproof(pos0)
					.or_else(|| chain.old_rangeproofs(|held| held.get(pos0)).flatten());
				let Some(proof) = proof else {
					// Spent while the page was put together, or created
					// after the header and already gone: not unspent now.
					continue;
				};
				page.push(grin_core::core::Output::new(id.features, id.commit, proof));
			}
			chain.old_rangeproofs(|held| held.release_below(start_index.saturating_sub(1)));
			return Ok((last, highest, page));
		}
		if started.elapsed() > GIVE_UP {
			return Err(chain::Error::Other(format!(
				"no peer gave range proof segment {} in time",
				missing[0]
			)));
		}

		// Ask for what is missing, and for the segments after it: the
		// search goes on from here.
		let total = SegmentIdentifier::count_segments_required(header.output_mmr_size, SEGMENT_HEIGHT)
			as u64;
		let first = missing[0];
		let mut wanted: Vec<u64> = missing.clone();
		wanted.extend((first + 1..std::cmp::min(first + AHEAD, total)).filter(|i| !needed.contains(i)));
		asked.retain(|idx, (when, _)| {
			when.elapsed() < ANSWER && !chain.old_rangeproofs(|held| held.has(*idx)).unwrap_or(false)
		});
		let peers: Vec<_> = peers
			.iter()
			.connected()
			.with_capabilities(grin_p2p::Capabilities::PIBD_HIST_1)
			.into_iter()
			.collect();
		for idx in wanted {
			if asked.contains_key(&idx)
				|| chain.old_rangeproofs(|held| held.has(idx)).unwrap_or(false)
			{
				continue;
			}
			let load = |addr: std::net::SocketAddr| asked.values().filter(|(_, a)| *a == addr).count();
			let Some(peer) = peers
				.iter()
				.filter(|p| load(p.info.addr.0) < PER_PEER)
				.min_by_key(|p| load(p.info.addr.0))
			else {
				break;
			};
			chain.old_rangeproofs(|held| held.want(idx));
			let id = SegmentIdentifier {
				height: SEGMENT_HEIGHT,
				idx,
			};
			if peer.send_rangeproof_segment_request(header.hash(), id).is_ok() {
				asked.insert(idx, (Instant::now(), peer.info.addr.0));
			}
		}
		thread::sleep(Duration::from_millis(100));
	}
}

impl NodeClient for EmbeddedNodeClient {
	fn node_url(&self) -> &str {
		"embedded"
	}
	fn set_node_url(&mut self, _node_url: &str) {}
	fn node_api_secret(&self) -> Option<String> {
		None
	}
	fn set_node_api_secret(&mut self, _node_api_secret: Option<String>) {}

	fn post_tx(&self, tx: &Transaction, fluff: bool) -> Result<(), libwallet::Error> {
		foreign!(self)
			.push_transaction(tx.clone(), Some(fluff))
			.map_err(|e| failed("push_transaction", e))
	}

	fn get_version_info(&mut self) -> Option<NodeVersionInfo> {
		if self.version_info.is_none() {
			let version = foreign!(self).get_version().ok()?;
			self.version_info = Some(NodeVersionInfo {
				node_version: version.node_version,
				block_header_version: version.block_header_version,
				verified: Some(true),
			});
		}
		self.version_info.clone()
	}

	fn get_chain_tip(&self) -> Result<(u64, String), libwallet::Error> {
		let tip = foreign!(self).get_tip().map_err(|e| failed("get_tip", e))?;
		Ok((tip.height, tip.last_block_pushed))
	}

	fn get_kernel(
		&mut self,
		excess: &pedersen::Commitment,
		min_height: Option<u64>,
		max_height: Option<u64>,
	) -> Result<Option<(TxKernel, u64, u64)>, libwallet::Error> {
		match foreign!(self)
			.get_kernel(excess.0.as_ref().to_hex(), min_height, max_height)
		{
			Ok(k) => Ok(Some((k.tx_kernel, k.height, k.mmr_index))),
			Err(api::Error::NotFound) => Ok(None),
			Err(e) => Err(failed("get_kernel", e)),
		}
	}

	fn get_outputs_from_node(
		&self,
		wallet_outputs: Vec<pedersen::Commitment>,
	) -> Result<HashMap<pedersen::Commitment, (String, u64, u64)>, libwallet::Error> {
		let mut found = HashMap::new();
		let foreign = foreign!(self);
		for chunk in wallet_outputs.chunks(500) {
			let commits = chunk.iter().map(|c| c.as_ref().to_hex()).collect();
			let outputs = foreign
				.get_outputs(Some(commits), None, None, Some(false), Some(false))
				.map_err(|e| failed("get_outputs", e))?;
			for out in outputs {
				let height = out.block_height.ok_or_else(|| {
					failed("get_outputs", format!("no block height for {:?}", out.commit))
				})?;
				found.insert(
					out.commit,
					(out.commit.as_ref().to_hex(), height, out.mmr_index),
				);
			}
		}
		Ok(found)
	}

	fn get_outputs_by_pmmr_index(
		&self,
		start_index: u64,
		end_index: Option<u64>,
		max_outputs: u64,
	) -> Result<
		(
			u64,
			u64,
			Vec<(pedersen::Commitment, pedersen::RangeProof, bool, u64, u64)>,
		),
		libwallet::Error,
	> {
		let listing = foreign!(self)
			.get_unspent_outputs(start_index, end_index, max_outputs, Some(true))
			.map_err(|e| failed("get_unspent_outputs", e))?;
		let mut outputs = Vec::with_capacity(listing.outputs.len());
		for out in listing.outputs.into_iter().filter(|out| !out.spent) {
			let is_coinbase = matches!(out.output_type, api::OutputType::Coinbase);
			let range_proof = out
				.range_proof()
				.map_err(|e| failed("get_unspent_outputs", format!("range proof: {}", e)))?;
			let height = out.block_height.ok_or_else(|| {
				failed(
					"get_unspent_outputs",
					format!("no block height for {:?}", out.commit),
				)
			})?;
			outputs.push((out.commit, range_proof, is_coinbase, height, out.mmr_index));
		}
		Ok((listing.highest_index, listing.last_retrieved_index, outputs))
	}

	fn height_range_to_pmmr_indices(
		&self,
		start_height: u64,
		end_height: Option<u64>,
	) -> Result<(u64, u64), libwallet::Error> {
		let listing = foreign!(self)
			.get_pmmr_indices(start_height, end_height)
			.map_err(|e| failed("get_pmmr_indices", e))?;
		Ok((listing.last_retrieved_index, listing.highest_index))
	}
}
