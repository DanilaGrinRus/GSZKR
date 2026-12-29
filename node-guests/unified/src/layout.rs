// SPDX-License-Identifier: Apache-2.0
// Shared by the guest programs, host and verifier. All numbers are big-endian.
pub const LEAF: &[u8; 8] = b"GSUKL001";
pub const JOIN: &[u8; 8] = b"GSUKJ001";
pub const ROOT: &[u8; 8] = b"GSALL001";
pub const CLOSED: usize = 224 + 33;
pub const WIDTH: usize = CLOSED + 2 + 32;
pub const JOURNAL: usize = 40 + CLOSED + 144;
pub const MAX_BLOCKS: u64 = 1024;
pub const K: usize = 114;
pub const GROUP: usize = 1024;
/// A state names how many of its last kernels still wait for the signature
/// check, and commits to them. No rule depends on the height: where a batch
/// leaves off is the choice of the prover, a finished point has none waiting.
pub fn state(wcn: &[u8], sum: &[u8], pending: &[u8]) -> [u8; WIDTH] {
    use sha2::{Digest, Sha256};
    let mut result = [0; WIDTH];
    result[..224].copy_from_slice(wcn);
    result[224..CLOSED].copy_from_slice(sum);
    assert_eq!(pending.len() % K, 0);
    assert!(pending.len() < GROUP * K);
    if !pending.is_empty() {
        result[CLOSED..CLOSED + 2].copy_from_slice(&((pending.len() / K) as u16).to_be_bytes());
        let mut h = Sha256::new();
        h.update(b"GSZKR unverified kernel tail v1");
        h.update(&result[144..152]);
        h.update(&result[CLOSED..CLOSED + 2]);
        h.update(pending);
        result[CLOSED + 2..].copy_from_slice(&h.finalize());
    }
    result
}
