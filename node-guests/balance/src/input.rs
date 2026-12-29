// SPDX-License-Identifier: Apache-2.0
use gszkr_balance_core::{Committed, STATE, VERSION};
use risc0_zkvm::guest::env;
pub fn read<const N: usize>() -> [u8; N] {
    let mut buf = [0; N];
    env::read_slice(&mut buf);
    buf
}
pub fn version() {
    assert_eq!(read::<2>(), VERSION.to_be_bytes());
}
#[allow(dead_code)]
pub fn field(limit: usize) -> Vec<u8> {
    let size = u32::from_be_bytes(read()) as usize;
    assert!(size <= limit, "input too long");
    let mut buf = vec![0; size];
    env::read_slice(&mut buf);
    buf
}
/// The square roots that follow the input. They are checked where they are used.
#[allow(dead_code)]
pub fn hint(_: &[u8]) -> Option<[u8; 32]> {
    Some(read())
}
fn verify(id: &[u8; 32], journal: &[u8]) {
    let words = core::array::from_fn(|i| u32::from_le_bytes(id[4 * i..4 * i + 4].try_into().unwrap()));
    env::verify(words, journal).unwrap();
}
/// A verified receipt whose journal is `tag | bytes`.
#[allow(dead_code)]
pub fn plain<const N: usize>(tag: &[u8; 8], image: &[u8; 32]) -> [u8; N] {
    let body = read::<N>();
    verify(image, &[&tag[..], &body].concat());
    body
}
/// A verified receipt whose journal is `tag | its own image | bytes`.
#[allow(dead_code)]
pub fn named<const N: usize>(tag: &[u8; 8], image: &[u8; 32]) -> [u8; N] {
    let body = read::<N>();
    verify(image, &[&tag[..], image, &body].concat());
    body
}
/// Both states of a stretch that is not empty.
#[allow(dead_code)]
pub fn stretch(body: [u8; 2 * STATE]) -> (Committed, Committed) {
    let (a, b): (Committed, Committed) = (body[..STATE].try_into().unwrap(), body[STATE..].try_into().unwrap());
    assert!(a[..8] < b[..8], "empty or reversed stretch of leaves");
    (a, b)
}
#[allow(dead_code)]
pub fn commit(tag: &[u8; 8], image: &[u8; 32], parts: [&[u8]; 2]) {
    env::commit_slice(&[&tag[..], image, parts[0], parts[1]].concat());
}
