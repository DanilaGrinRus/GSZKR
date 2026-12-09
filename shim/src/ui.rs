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

//! A plain web page for first tests: the node's state, and the wallet's
//! everyday commands as buttons. `gszkr-node --ui` serves it.
//!
//! It is a test bench, not a wallet interface. The page is served on
//! 127.0.0.1 only. Every wallet action runs the `gszkr-wallet` program next
//! to this one, as the command line would, and shows what it printed. The
//! address of the page carries a token made at start; a request without it
//! is refused, so another page open in the same browser cannot act here.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

const PAGE: &str = include_str!("ui.html");

/// What the page needs from the program that serves it.
pub struct Ui {
	/// The wallet folder (`--top_level_dir` of the wallet commands).
	pub wallet_dir: PathBuf,
	/// The wallet password.
	pub password: String,
	/// Run the wallet with `--testnet`.
	pub testnet: bool,
	/// The node's status line, kept current by the caller.
	pub status: Arc<Mutex<String>>,
	/// What the node was started with, for the top of the page.
	pub about: String,
}

/// A token for the page's address.
pub fn new_token() -> Result<String, String> {
	use ring::rand::{SecureRandom, SystemRandom};
	let mut bytes = [0u8; 16];
	SystemRandom::new()
		.fill(&mut bytes)
		.map_err(|_| "no random bytes for the page token".to_string())?;
	Ok(bytes.iter().map(|b| format!("{:02x}", b)).collect())
}

/// Serve the page on 127.0.0.1:`port` in a thread of its own.
pub fn serve(port: u16, token: String, ui: Ui) -> Result<(), String> {
	let listener = TcpListener::bind(("127.0.0.1", port))
		.map_err(|e| format!("the test page cannot listen on 127.0.0.1:{}: {}", port, e))?;
	let ui = Arc::new(ui);
	// One wallet command at a time: the wallet locks its own files.
	let busy = Arc::new(Mutex::new(()));
	thread::Builder::new()
		.name("gszkr-ui".to_string())
		.spawn(move || {
			for stream in listener.incoming().flatten() {
				let (ui, token, busy) = (ui.clone(), token.clone(), busy.clone());
				let _ = thread::Builder::new()
					.name("gszkr-ui-request".to_string())
					.spawn(move || {
						let _ = handle(stream, &ui, &token, &busy);
					});
			}
		})
		.map_err(|e| format!("the test page thread: {}", e))?;
	Ok(())
}

/// Open an address in the default browser. Nothing happens if there is none.
pub fn open_in_browser(url: &str) {
	#[cfg(windows)]
	let started = Command::new("cmd").args(["/C", "start", "", url]).spawn();
	#[cfg(target_os = "macos")]
	let started = Command::new("open").arg(url).spawn();
	#[cfg(all(unix, not(target_os = "macos")))]
	let started = Command::new("xdg-open").arg(url).spawn();
	let _ = started;
}

fn respond(stream: &mut TcpStream, code: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
	write!(
		stream,
		"HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
		code,
		kind,
		body.len()
	)?;
	stream.write_all(body)
}

fn handle(mut stream: TcpStream, ui: &Ui, token: &str, busy: &Mutex<()>) -> std::io::Result<()> {
	let mut reader = BufReader::new(stream.try_clone()?);
	let mut first = String::new();
	reader.read_line(&mut first)?;
	let mut words = first.split_whitespace();
	let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
	let (mut length, mut sent_token, mut host_ok) = (0usize, String::new(), false);
	loop {
		let mut line = String::new();
		if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
			break;
		}
		if let Some((name, value)) = line.split_once(':') {
			let value = value.trim();
			match name.to_ascii_lowercase().as_str() {
				"content-length" => length = value.parse().unwrap_or(0),
				"x-gszkr-token" => sent_token = value.to_string(),
				// A page of another site that resolves to this machine has another Host.
				"host" => host_ok = value.starts_with("127.0.0.1:") || value.starts_with("localhost:"),
				_ => {}
			}
		}
	}
	if !host_ok {
		return respond(&mut stream, "403 Forbidden", "text/plain", b"not for this host");
	}
	if method == "GET" && (path == "/" || path.starts_with("/?")) {
		return respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes());
	}
	if sent_token != token {
		return respond(&mut stream, "403 Forbidden", "text/plain", b"open the page by the address printed at start");
	}
	if method == "GET" && path == "/api/status" {
		let body = serde_json::json!({
			"status": ui.status.lock().map(|s| s.clone()).unwrap_or_default(),
			"about": ui.about,
			"wallet": ui.wallet_dir.display().to_string(),
			"testnet": ui.testnet,
		});
		return respond(&mut stream, "200 OK", "application/json", body.to_string().as_bytes());
	}
	if method == "POST" && path == "/api/wallet" && length <= 64 * 1024 {
		let mut body = vec![0u8; length];
		reader.read_exact(&mut body)?;
		let answer = match serde_json::from_slice::<serde_json::Value>(&body) {
			Ok(request) => {
				let _one_at_a_time = busy.lock();
				match wallet(ui, &request) {
					Ok((ok, output)) => serde_json::json!({ "ok": ok, "output": output }),
					Err(e) => serde_json::json!({ "ok": false, "output": e }),
				}
			}
			Err(e) => serde_json::json!({ "ok": false, "output": format!("request: {}", e) }),
		};
		return respond(&mut stream, "200 OK", "application/json", answer.to_string().as_bytes());
	}
	respond(&mut stream, "404 Not Found", "text/plain", b"not found")
}

/// Run one wallet command and give back what it printed.
fn wallet(ui: &Ui, request: &serde_json::Value) -> Result<(bool, String), String> {
	let text = |name: &str| request.get(name).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
	let command = text("command");
	let slatepack_file = ui.wallet_dir.join("ui-in.slatepack");
	// What the page pasted, for the commands that read a Slatepack message.
	let pasted = |message: String| -> Result<String, String> {
		if !message.contains("BEGINSLATEPACK") || !message.contains("ENDSLATEPACK") {
			return Err("paste the whole Slatepack message, from BEGINSLATEPACK to ENDSLATEPACK".to_string());
		}
		std::fs::write(&slatepack_file, message).map_err(|e| format!("{}: {}", slatepack_file.display(), e))?;
		Ok(slatepack_file.to_string_lossy().into_owned())
	};
	let arguments: Vec<String> = match command.as_str() {
		"info" | "address" | "txs" | "outputs" | "scan" => vec![command.clone()],
		"send" => {
			let (to, amount) = (text("to"), text("amount"));
			if amount.is_empty() || !amount.chars().all(|c| c.is_ascii_digit() || c == '.') {
				return Err("the amount is a number, such as 1.5".to_string());
			}
			if !to.chars().all(|c| c.is_ascii_alphanumeric()) || !(to.starts_with("grin1") || to.starts_with("tgrin1")) {
				return Err("the recipient is a Slatepack address (grin1... or tgrin1...)".to_string());
			}
			vec!["send".into(), "-m".into(), "-d".into(), to, amount]
		}
		"receive" => vec!["receive".into(), "-m".into(), "-i".into(), pasted(text("slatepack"))?],
		"finalize" => vec!["finalize".into(), "-i".into(), pasted(text("slatepack"))?],
		"cancel" => {
			let id = text("id");
			if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
				return Err("the transaction is given by its number in the list".to_string());
			}
			vec!["cancel".into(), "-i".into(), id]
		}
		other => return Err(format!("no such command here: {:?}", other)),
	};
	let program = std::env::current_exe()
		.map_err(|e| e.to_string())?
		.with_file_name(if cfg!(windows) { "gszkr-wallet.exe" } else { "gszkr-wallet" });
	let mut run = Command::new(&program);
	if ui.testnet {
		run.arg("--testnet");
	}
	let output = run
		.arg("-p")
		.arg(&ui.password)
		.arg("--top_level_dir")
		.arg(&ui.wallet_dir)
		.args(&arguments)
		.output()
		.map_err(|e| format!("{}: {}", program.display(), e))?;
	let _ = std::fs::remove_file(&slatepack_file);
	let mut printed = String::from_utf8_lossy(&output.stdout).into_owned();
	// The wallet logs to stderr as well; keep what tells of a failure.
	for line in String::from_utf8_lossy(&output.stderr).lines() {
		if !output.status.success() || line.contains("rror") {
			printed.push_str(line);
			printed.push('\n');
		}
	}
	Ok((output.status.success(), printed))
}
