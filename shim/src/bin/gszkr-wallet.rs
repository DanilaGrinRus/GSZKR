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

//! The stock wallet commands over a node inside this process.
//!
//! This is `grin-wallet`'s own `main`, with one difference: when `gszkr.toml`
//! in the wallet folder says `embedded_node = true`, the node is started here
//! and the wallet is given a client that calls it directly. The command line
//! is the wallet's (its `grin-wallet.yml` is used as it is).

#[macro_use]
extern crate clap;

use clap::App;
use grin_core::global;
use grin_util::init_logger;
use grin_wallet::cmd;
use grin_wallet_config as config;
use grin_wallet_config::ConfigError;
use grin_wallet_impls::HTTPNodeClient;
use gszkr_shim::settings::Settings;
use gszkr_shim::{seed, EmbeddedNode};
use std::env;
use std::io::Write;
use std::path::PathBuf;

fn main() {
	std::process::exit(real_main());
}

fn real_main() -> i32 {
	let yml = load_yaml!("../../../upstream/grin-wallet/src/bin/grin-wallet.yml");
	let version = concat!(env!("CARGO_PKG_VERSION"), " (gszkr shim over grin-wallet)");
	let mut argv: Vec<String> = env::args().collect();
	let mut args = App::from_yaml(yml)
		.version(version)
		.get_matches_from(argv.clone());

	let chain_type = if args.is_present("testnet") {
		global::ChainTypes::Testnet
	} else if args.is_present("usernet") {
		global::ChainTypes::UserTesting
	} else {
		global::ChainTypes::Mainnet
	};

	let mut current_dir = None;
	let mut create_path = false;
	if let Some(d) = args.value_of("top_level_dir") {
		current_dir = Some(PathBuf::from(d));
	}
	if let ("init", Some(init_args)) = args.subcommand() {
		if init_args.is_present("here") {
			current_dir = Some(env::current_dir().unwrap_or_else(|e| {
				panic!("Error creating config file: {}", e);
			}));
		}
		create_path = true;
	}

	let config = match config::initial_setup_wallet(&chain_type, current_dir, create_path) {
		Ok(c) => c,
		Err(ConfigError::PathNotFoundError(m)) => {
			println!(
				"Wallet configuration not found at {}. (Run `gszkr-wallet init` to create a new wallet)",
				m
			);
			return 1;
		}
		Err(e) => {
			println!("Unable to load wallet configuration: {}", e);
			return 1;
		}
	};

	let mut logging_config = config.members.logging.clone().unwrap();
	if let ("cli", _) = args.subcommand() {
		logging_config.log_to_stdout = false
	};
	init_logger(Some(logging_config), None);

	global::init_global_chain_type(*config.members.wallet.chain_type.as_ref().unwrap());
	global::init_global_accept_fee_base(config.members.wallet.accept_fee_base());
	let wallet_config = config.clone().members.wallet;

	let top_dir = config
		.config_file_path
		.parent()
		.map(PathBuf::from)
		.unwrap_or_default();
	let settings = match Settings::load(&top_dir) {
		Ok(s) => s,
		Err(e) => {
			println!("Unable to read the settings: {}", e);
			return 1;
		}
	};

	// `init` only writes files and needs no node.
	if !settings.embedded_node || args.subcommand_name() == Some("init") {
		let timeout = wallet_config.api_request_timeout();
		let node_client =
			HTTPNodeClient::new(&wallet_config.check_node_api_http_addr, None, timeout).unwrap();
		return cmd::wallet_command(&args, config, node_client);
	}

	// The node's anchor is authenticated with a key from the wallet seed, so
	// the password is needed before the node starts. It is asked for once and
	// handed to the command as if it had been given with --pass.
	let password = match args.value_of("pass") {
		Some(p) => p.to_string(),
		None => {
			print!("Password: ");
			let _ = std::io::stdout().flush();
			let password = match rpassword::read_password() {
				Ok(p) => p,
				Err(e) => {
					println!("Unable to read the password: {}", e);
					return 1;
				}
			};
			argv.insert(1, password.clone());
			argv.insert(1, "--pass".to_string());
			args = App::from_yaml(yml).version(version).get_matches_from(argv);
			password
		}
	};
	// The folder with wallet.seed: the wallet's data folder, as configured or
	// (older configuration files name the top folder) `wallet_data` under it.
	let mut wallet_data = PathBuf::from(&wallet_config.data_file_dir);
	if !wallet_data.join(seed::SEED_FILE).exists() {
		wallet_data.push(config::GRIN_WALLET_DIR);
	}
	let mut node_settings = settings.node_settings(&top_dir);
	match node_settings.set_receipts(settings.receipts()) {
		Ok((used, notes)) => eprintln!(
			"node: receipts used: {}{}",
			used,
			if notes.is_empty() {
				String::new()
			} else {
				format!(" ({})", notes.join("; "))
			}
		),
		Err(e) => {
			println!("Unable to start the embedded node: {}", e);
			return 1;
		}
	}
	if chain_type == global::ChainTypes::Testnet {
		// The receipts of this build are of Mainnet.
		node_settings.for_testnet();
		eprintln!("node: Testnet: no receipts, an ordinary node from genesis");
	}
	node_settings.chain_type = global::get_chain_type();
	node_settings.anchor_key = match seed::anchor_key(&wallet_data, &password) {
		Ok(key) => Some(key),
		Err(e) => {
			println!("Unable to open the wallet seed: {}", e);
			return 1;
		}
	};

	eprintln!("Starting the embedded node in {}", node_settings.dir.display());
	let node = match EmbeddedNode::start(node_settings) {
		Ok(node) => node,
		Err(e) => {
			println!("Unable to start the embedded node: {}", e);
			return 1;
		}
	};
	node.wait_synced(|status| eprintln!("node: {}", status), || false);
	match node.update_anchor() {
		Ok(Some(height)) => eprintln!("node: anchor set at height {}", height),
		Ok(None) => {}
		Err(e) => eprintln!("node: anchor not moved: {}", e),
	}
	let exit_code = cmd::wallet_command(&args, config, node.client());
	node.stop();
	exit_code
}
