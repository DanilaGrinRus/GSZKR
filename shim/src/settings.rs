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

//! This layer's own settings: a file `gszkr.toml`.
//!
//! * In the node folder, for `gszkr-node`: the node as its own program, with
//!   the wallet talking to it over HTTP as it talks to any Grin node.
//! * Next to `grin-wallet.toml`, for `gszkr-wallet` with `embedded_node =
//!   true`: the node inside the wallet process, no HTTP.
//!
//! The wallet's configuration file and its format are left alone.
//!
//! ```toml
//! embedded_node = true
//! # optional:
//! # receipts = "all"             # which receipts to rely on: "headers", "kernels",
//! #                               # "headers+kernels" or "all"; one that is not in
//! #                               # this build is left out and the node does that
//! #                               # part itself, as `state` says
//! # state = "full"                # or "light" (no kernel history), "minimal" (also no
//! #                               # old range proofs; a restore fetches just those), or
//! #                               # "gszk" (as minimal, downloaded as GrinSight does)
//! # node_dir = "embedded_node"
//! # anchor_depth = 2880
//! # p2p_port = 3414
//! # api_http_addr = "127.0.0.1:3413"   # gszkr-node: where the wallet finds the node
//! # skip_proven_kernels = false   # with a built-in kernel point: download the old kernels anyway
//! ```
//!
//! There is no setting for a point file: the points are built into the
//! program (`../points` at build time), and none is taken from outside.

use crate::node::{NodeSettings, Receipts, StateKind};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

/// Name of the settings file.
pub const SETTINGS_FILE: &str = "gszkr.toml";

/// What `gszkr.toml` holds.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
	/// `gszkr-wallet` only: run the node inside the wallet process. Without
	/// it the wallet talks to a node over HTTP, as upstream.
	#[serde(default)]
	pub embedded_node: bool,
	/// With a built-in kernel point: whether not to download the kernels it
	/// covers. Not set: done when the receipt allows it.
	pub skip_proven_kernels: Option<bool>,
	/// Which receipts to rely on: "headers", "kernels", "headers+kernels" or
	/// "all" (default). See `Receipts`.
	pub receipts: Option<String>,
	/// The kind of state: "full" (default), "light", "minimal" or "gszk". See
	/// `StateKind` for what the node does not check in the last two.
	pub state: Option<String>,
	/// Folder for the node's data; `embedded_node` next to the file by default.
	pub node_dir: Option<PathBuf>,
	/// How far below the chain head the node sets its anchor, in blocks.
	pub anchor_depth: Option<u64>,
	/// The node's p2p port.
	pub p2p_port: Option<u16>,
	/// `gszkr-node` only: address of the node's HTTP APIs, which the wallet's
	/// `check_node_api_http_addr` points at. Default 127.0.0.1:3413.
	pub api_http_addr: Option<String>,
}

impl Settings {
	/// Read `gszkr.toml` from the wallet's top folder. No file: the defaults,
	/// which leave the embedded node off.
	pub fn load(top_dir: &Path) -> Result<Settings, String> {
		let path = top_dir.join(SETTINGS_FILE);
		match fs::read_to_string(&path) {
			Ok(text) => {
				let settings: Settings =
					toml::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e))?;
				if let Some(text) = settings.receipts.as_deref() {
					if Receipts::parse(text).is_none() {
						return Err(format!(
							"{}: receipts = {:?} (expected \"headers\", \"kernels\", \"headers+kernels\" or \"all\")",
							path.display(),
							text
						));
					}
				}
				match settings.state.as_deref() {
					None | Some("full") | Some("light") | Some("minimal") | Some("gszk") => {
						Ok(settings)
					}
					Some(other) => Err(format!(
						"{}: state = {:?} (expected \"full\", \"light\", \"minimal\" or \"gszk\")",
						path.display(),
						other
					)),
				}
			}
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
			Err(e) => Err(format!("{}: {}", path.display(), e)),
		}
	}

	/// The node settings these give, with paths taken relative to `top_dir`.
	/// The anchor key is not set here: it comes from the wallet seed.
	/// The receipts asked for.
	pub fn receipts(&self) -> Receipts {
		self.receipts
			.as_deref()
			.and_then(Receipts::parse)
			.unwrap_or(Receipts::ALL)
	}

	pub fn node_settings(&self, top_dir: &Path) -> NodeSettings {
		let at = |p: &PathBuf| top_dir.join(p);
		let mut node = NodeSettings::new(match &self.node_dir {
			Some(dir) => at(dir),
			None => top_dir.join("embedded_node"),
		});
		node.skip_proven_kernels = self.skip_proven_kernels;
		node.state = match self.state.as_deref() {
			Some("light") => StateKind::Light,
			Some("minimal") => StateKind::Minimal,
			Some("gszk") => StateKind::Gszk,
			_ => StateKind::Full,
		};
		node.p2p_port = self.p2p_port;
		if let Some(depth) = self.anchor_depth {
			node.anchor_depth = depth;
		}
		node
	}
}
