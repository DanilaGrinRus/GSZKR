// SPDX-License-Identifier: MIT OR Apache-2.0
// Identical in the three portable verifier source packages. See test_release.py.
use bincode::Options;
use risc0_zkvm::{sha::Digest, InnerReceipt, Receipt};
use std::panic::{catch_unwind, AssertUnwindSafe};

// RISC Zero 3.2.0, bincode 1.3 fixed-width little-endian layout only.
// Do not enter the recursive receipt decoder for any other variant.
pub fn decode(bytes: &[u8]) -> Result<Receipt, &'static str> {
    catch_unwind(|| decode_inner(bytes)).unwrap_or(Err("invalid receipt encoding"))
}

/// Verify an untrusted receipt. RISC Zero asserts that digest words are reduced
/// field elements and panics on others, for example `u32::MAX` in the control
/// inclusion proof. That is a refusal here, not a crash of the caller.
#[allow(dead_code)]
pub fn verify(receipt: &Receipt, image: impl Into<Digest>) -> Result<(), String> {
    let image = image.into();
    match catch_unwind(AssertUnwindSafe(|| receipt.verify(image))) {
        Ok(result) => result.map_err(|error| error.to_string()),
        Err(_) => Err("invalid receipt encoding".into()),
    }
}

fn decode_inner(bytes: &[u8]) -> Result<Receipt, &'static str> {
    if bytes.len() < 12 || bytes.len() > 2 << 20 || bytes[..4] != 1u32.to_le_bytes() {
        return Err("expected bounded succinct receipt");
    }
    let words = u64::from_le_bytes(bytes[4..12].try_into().unwrap());
    if words == 0 || words > ((bytes.len() - 12) / 4) as u64 {
        return Err("invalid seal length");
    }
    // The slice decoder in bincode 1.3 disables its byte limit.
    let mut cursor = std::io::Cursor::new(bytes);
    let receipt: Receipt = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(bytes.len() as u64)
        .deserialize_from(&mut cursor)
        .map_err(|_| "invalid receipt encoding")?;
    if cursor.position() != bytes.len() as u64 || !matches!(receipt.inner, InnerReceipt::Succinct(_)) {
        return Err("invalid receipt framing");
    }
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    #[test]
    fn strict_type_and_size() {
        for b in [&[][..], &[0; 12], &[1; 12], &[0; 32], &[2; 12]] {
            assert!(super::decode(b).is_err());
        }
    }
}
