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

//! The layer between the stock `grin-wallet` and a Grin node that runs in the
//! same process and starts from a ZK history point (grin-rfcs#96).
//!
//! Everything this project needs from the wallet goes through this crate, so
//! that the wallet's own files stay exactly as upstream has them:
//!
//! * [`node`]: the node in this process and the node client for the wallet;
//! * [`points`]: the history point (and kernel point, if any) built into the
//!   program. What the node skips follows from which of them are there;
//! * [`seed`]: a key from the wallet seed, for the node's anchor record;
//! * [`settings`]: this layer's own settings file, `gszkr.toml`;
//! * the binary `gszkr-wallet`: the stock wallet commands over that node.
//!
//! ```ignore
//! let mut settings = NodeSettings::new("my_wallet/embedded_node");   // with the built-in points
//! settings.anchor_key = Some(seed::anchor_key("my_wallet/wallet_data", "password")?);
//! let node = EmbeddedNode::start(settings)?;      // verifies the point, starts syncing
//! node.wait_synced(|status| eprintln!("{}", status), || false);
//! node.update_anchor()?;
//! let client = node.client();                     // a libwallet::NodeClient
//! // give `client` to the wallet where an HTTPNodeClient would go
//! node.stop();
//! ```

#[macro_use]
extern crate log;

pub mod node;
/// The points built into this program.
pub mod points {
	include!(concat!(env!("OUT_DIR"), "/points.rs"));
}
pub mod seed;
pub mod settings;
pub mod ui;

pub use crate::node::{
	EmbeddedNode, EmbeddedNodeClient, NodeSettings, NodeStatus, Receipts, StateKind,
};
