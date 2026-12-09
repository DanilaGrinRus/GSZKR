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

//! The node as its own program.
//!
//! A Grin node that starts from the history point built into this program and
//! serves the usual HTTP APIs, so that a wallet (the stock `grin-wallet`, or
//! `gszkr-wallet`) uses it as it uses any Grin node: over
//! `check_node_api_http_addr`.
//!
//!   gszkr-node [--dir DIR] [--wallet-dir DIR | --no-anchor] [--pass PASSWORD]
//!              [--dump-range-proofs FILE | --dump-kernels FILE | --dump-receipts DIR]
//!              [--testnet] [--ui [PORT]] [--open]
//!
//!   --dir         node folder (default ~/.gszkr/node); settings in DIR/gszkr.toml
//!   --wallet-dir  the wallet whose seed signs the node's anchor record
//!                 (default ~/.grin/main); its password is asked for
//!   --no-anchor   keep no anchor: the node holds every header from the point
//!                 on, and its data is not checked against a record at start
//!   --pass        the wallet password (otherwise asked for)
//!   --dump-range-proofs  once synced, write what a range proof receipt (M6)
//!                 is made from to FILE, and stop; for state "full" or "light"
//!   --testnet     Testnet instead of Mainnet: no receipts (they are of Mainnet), an
//!                 ordinary node from genesis; HTTP API on 127.0.0.1:13413
//!   --ui          serve a plain web page for first tests on 127.0.0.1 (port 3420
//!                 unless given): the node's state, and the wallet's everyday
//!                 commands as buttons. Needs the wallet (its password is asked
//!                 for even with --no-anchor). The address is printed at start.
//!   --open        with --ui: also open the page in the default browser
//!   --dump-kernels  once synced, write what a kernel receipt (M5) is made from
//!                 to FILE, and stop; for state "full"
//!   --dump-receipts  once synced, wait for a block that leaves an even number
//!                 of kernels and write both, at that one header, to
//!                 DIR/kernels.dump and DIR/rangeproofs.dump; for state "full"
//!
//! Stop with Ctrl+C.

use grin_core::global;
use grin_util::init_logger;
use grin_util::logger::LoggingConfig;
use gszkr_shim::settings::Settings;
use gszkr_shim::{seed, EmbeddedNode};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn home() -> PathBuf {
	std::env::var_os("HOME")
		.or_else(|| std::env::var_os("USERPROFILE"))
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("."))
}

fn main() {
	std::process::exit(match run() {
		Ok(()) => 0,
		Err(e) => {
			eprintln!("gszkr-node: {}", e);
			1
		}
	});
}

fn run() -> Result<(), String> {
	let mut dir = home().join(".gszkr").join("node");
	let mut wallet_dir = home().join(".grin").join("main");
	let mut anchor = true;
	let mut password: Option<String> = None;
	let mut dump: Option<PathBuf> = None;
	let mut testnet = false;
	let mut ui_port: Option<u16> = None;
	let mut open_page = false;
	let mut dump_kernels: Option<PathBuf> = None;
	let mut dump_receipts: Option<PathBuf> = None;
	let mut args = std::env::args().skip(1);
	while let Some(arg) = args.next() {
		let mut value = |name: &str| args.next().ok_or(format!("{} needs a value", name));
		match arg.as_str() {
			"--dir" => dir = PathBuf::from(value("--dir")?),
			"--wallet-dir" => wallet_dir = PathBuf::from(value("--wallet-dir")?),
			"--pass" => password = Some(value("--pass")?),
			"--no-anchor" => anchor = false,
			"--testnet" => testnet = true,
			"--ui" => ui_port = Some(3420),
			"--open" => open_page = true,
			port if ui_port == Some(3420) && port.parse::<u16>().is_ok() && !port.starts_with('-') => {
				ui_port = port.parse().ok()
			}
			"--dump-range-proofs" => dump = Some(PathBuf::from(value("--dump-range-proofs")?)),
			"--dump-kernels" => dump_kernels = Some(PathBuf::from(value("--dump-kernels")?)),
			"--dump-receipts" => dump_receipts = Some(PathBuf::from(value("--dump-receipts")?)),
			other => {
				return Err(format!(
					"unknown argument {} (see the top of src/bin/gszkr-node.rs)",
					other
				))
			}
		}
	}
	std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;

	let settings = Settings::load(&dir)?;
	let mut node_settings = settings.node_settings(&dir);
	let (mut used, mut notes) = node_settings.set_receipts(settings.receipts())?;
	if testnet {
		node_settings.for_testnet();
		used = gszkr_shim::Receipts {
			headers: false,
			kernels: false,
			range_proofs: false,
		};
		notes = vec!["Testnet: the receipts of this build are of Mainnet"];
	}
	if node_settings.history_point.is_none() {
		// From genesis the node holds every header: there is nothing to anchor.
		anchor = false;
	}
	node_settings.dir = match &settings.node_dir {
		Some(sub) => dir.join(sub),
		None => dir.clone(),
	};
	node_settings.api_http_addr =
		Some(settings.api_http_addr.clone().unwrap_or_else(|| {
			if testnet { "127.0.0.1:13413" } else { "127.0.0.1:3413" }.to_string()
		}));

	// The anchor record is signed with a key from the wallet seed, so that
	// nothing but this wallet's owner can write one.
	let mut wallet_password: Option<String> = None;
	if anchor || ui_port.is_some() {
		let mut wallet_data = wallet_dir.clone();
		if !wallet_data.join(seed::SEED_FILE).exists() {
			wallet_data.push("wallet_data");
		}
		if !wallet_data.join(seed::SEED_FILE).exists() {
			return Err(format!(
				"no wallet seed in {} (give --wallet-dir, or --no-anchor to run without an anchor)",
				wallet_dir.display()
			));
		}
		let password = match password {
			Some(p) => p,
			None => {
				print!("Wallet password (for the node's anchor record): ");
				let _ = std::io::stdout().flush();
				rpassword::read_password().map_err(|e| format!("password: {}", e))?
			}
		};
		// Opening the seed is also the check of the password.
		let key = seed::anchor_key(&wallet_data, &password)?;
		if anchor {
			node_settings.anchor_key = Some(key);
		}
		wallet_password = Some(password);
	}

	init_logger(
		Some(LoggingConfig {
			log_to_stdout: false,
			log_to_file: true,
			log_file_path: dir.join("gszkr-node.log").to_string_lossy().into_owned(),
			log_file_append: true,
			..LoggingConfig::default()
		}),
		None,
	);
	global::init_global_chain_type(node_settings.chain_type);

	let stop = Arc::new(AtomicBool::new(false));
	{
		let stop = stop.clone();
		ctrlc::set_handler(move || stop.store(true, Ordering::SeqCst))
			.map_err(|e| format!("signal handler: {}", e))?;
	}

	println!(
		"receipts:    {}{}",
		used,
		if notes.is_empty() {
			String::new()
		} else {
			format!(" ({})", notes.join("; "))
		}
	);
	println!("node folder: {}", node_settings.dir.display());
	println!("HTTP API:    {}", node_settings.api_http_addr.as_deref().unwrap_or(""));
	println!("log:         {}", dir.join("gszkr-node.log").display());
	let about = format!("receipts: {} · state: {:?}", used, node_settings.state);
	let node = EmbeddedNode::start(node_settings)?;
	let shown_status = Arc::new(std::sync::Mutex::new(String::new()));
	if let (Some(port), Some(password)) = (ui_port, wallet_password) {
		let token = gszkr_shim::ui::new_token()?;
		gszkr_shim::ui::serve(
			port,
			token.clone(),
			gszkr_shim::ui::Ui {
				wallet_dir: wallet_dir.clone(),
				password,
				testnet,
				status: shown_status.clone(),
				about,
			},
		)?;
		let url = format!("http://127.0.0.1:{}/?t={}", port, token);
		println!("test page:   {}", url);
		if open_page {
			gszkr_shim::ui::open_in_browser(&url);
		}
	}

	let mut last_line = String::new();
	let mut told_odd = false;
	let mut last_anchor = Instant::now();
	let mut first_sync = true;
	while !stop.load(Ordering::SeqCst) {
		let status = node.status();
		let line = status.to_string();
		if let Ok(mut shown) = shown_status.lock() {
			*shown = line.clone();
		}
		if line != last_line {
			println!("{}", line);
			last_line = line;
		}
		if let (true, Some(path)) = (status.is_synced(), &dump) {
			let started = Instant::now();
			match node.range_proof_dump(path) {
				Ok((height, unspent, subtrees)) => println!(
					"range proof dump at height {}: {} unspent outputs, {} spent subtrees, {:.1} s, {}",
					height,
					unspent,
					subtrees,
					started.elapsed().as_secs_f64(),
					path.display()
				),
				Err(e) => println!("range proof dump failed: {}", e),
			}
			break;
		}
		if let (true, Some(path)) = (status.is_synced(), &dump_kernels) {
			let started = Instant::now();
			match node.kernel_dump(path) {
				Ok((height, kernels)) => println!(
					"kernel dump at height {}: {} kernels, {:.1} s, {}",
					height,
					kernels,
					started.elapsed().as_secs_f64(),
					path.display()
				),
				Err(e) => println!("kernel dump failed: {}", e),
			}
			break;
		}
		if let (true, Some(dir)) = (status.is_synced(), &dump_receipts) {
			let started = Instant::now();
			match node.receipt_dumps(dir) {
				Ok(Some((height, kernels, unspent, subtrees))) => {
					println!(
						"dumps at height {}: {} kernels, {} unspent outputs, {} spent subtrees, {:.1} s, {}",
						height,
						kernels,
						unspent,
						subtrees,
						started.elapsed().as_secs_f64(),
						dir.display()
					);
					break;
				}
				Ok(None) => {
					if !told_odd {
						println!("the head has an odd number of kernels: waiting for the next block");
						told_odd = true;
					}
				}
				Err(e) => {
					println!("dumps failed: {}", e);
					break;
				}
			}
		}
		// Move the anchor once synced, then every ten minutes.
		if anchor && status.is_synced() && (first_sync || last_anchor.elapsed() > Duration::from_secs(600)) {
			first_sync = false;
			last_anchor = Instant::now();
			match node.update_anchor() {
				Ok(Some(height)) => println!("anchor set at height {}", height),
				Ok(None) => {}
				Err(e) => println!("anchor not moved: {}", e),
			}
		}
		std::thread::sleep(Duration::from_secs(2));
	}
	println!("stopping");
	node.stop();
	Ok(())
}
