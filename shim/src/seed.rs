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

//! A key from the wallet seed.
//!
//! The node's anchor record is authenticated with a key only the holder of
//! the wallet seed can derive. The wallet keeps its seed in `wallet.seed`,
//! encrypted with the password; the wallet's own code for reading it is not
//! public, so the same few steps are done here: PBKDF2-HMAC-SHA512 (100
//! rounds) over the password and the salt, then ChaCha20-Poly1305. The seed
//! itself never leaves this module: only a hash of it under a fixed label.

use ring::{aead, pbkdf2};
use serde::Deserialize;
use std::fs;
use std::num::NonZeroU32;
use std::path::Path;

/// The file the wallet keeps its encrypted seed in.
pub const SEED_FILE: &str = "wallet.seed";

#[derive(Deserialize)]
struct EncryptedSeed {
	encrypted_seed: String,
	salt: String,
	nonce: String,
}

fn from_hex(text: &str) -> Result<Vec<u8>, String> {
	if text.len() % 2 != 0 {
		return Err("seed file: odd hex length".to_string());
	}
	(0..text.len())
		.step_by(2)
		.map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| "seed file: not hex".to_string()))
		.collect()
}

/// The key for the anchor record of the wallet in `wallet_data_dir` (the
/// folder that holds `wallet.seed`). Fails on a wrong password, and then
/// nothing has been touched.
pub fn anchor_key<P: AsRef<Path>>(wallet_data_dir: P, password: &str) -> Result<[u8; 32], String> {
	let path = wallet_data_dir.as_ref().join(SEED_FILE);
	let text = fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
	let file: EncryptedSeed =
		serde_json::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e))?;
	let mut seed = from_hex(&file.encrypted_seed)?;
	let salt = from_hex(&file.salt)?;
	let nonce: [u8; 12] = from_hex(&file.nonce)?
		.get(..12)
		.and_then(|n| n.try_into().ok())
		.ok_or("seed file: short nonce")?;

	let mut key = [0u8; 32];
	pbkdf2::derive(
		pbkdf2::PBKDF2_HMAC_SHA512,
		NonZeroU32::new(100).unwrap(),
		&salt,
		password.as_bytes(),
		&mut key,
	);
	let opening_key = aead::LessSafeKey::new(
		aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &key).map_err(|_| "seed key")?,
	);
	let seed = opening_key
		.open_in_place(
			aead::Nonce::assume_unique_for_key(nonce),
			aead::Aad::empty(),
			&mut seed,
		)
		.map_err(|_| "wrong password (the wallet seed did not decrypt)".to_string())?;

	let hash = blake2_rfc::blake2b::blake2b(32, seed, b"GSZKR embedded node anchor v1");
	let mut out = [0u8; 32];
	out.copy_from_slice(hash.as_bytes());
	for byte in seed.iter_mut() {
		*byte = 0;
	}
	Ok(out)
}
