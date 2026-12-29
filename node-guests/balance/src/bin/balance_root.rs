#![no_main]
// SPDX-License-Identifier: Apache-2.0
//! The finished point, also balanced. Verifies the receipt of `unified_root`
//! and the walk that added up its unspent outputs from the first leaf on.
//! Journal: `GSFUL001 | this image | the 401 bytes of the finished point`.
#[path = "../input.rs"]
mod input;
use gszkr_balance_core::{check_point, State, JOIN, PAYLOAD, ROOT, STATE, UPDATE};
use input::{named, read, stretch};
use risc0_zkvm::guest::env;
risc0_zkvm::guest::entry!(main);
fn main() {
    input::version();
    let image = read::<32>();
    let point = named::<PAYLOAD>(b"GSALL001", include_bytes!(concat!(env!("UNIFIED"), "/unified_root.pin")));
    let (start, end) = stretch(match read::<1>() {
        [1] => named::<{ 2 * STATE }>(JOIN, include_bytes!(concat!(env!("UNIFIED"), "/balance_join.pin"))),
        [2] => named(UPDATE, include_bytes!(concat!(env!("UNIFIED"), "/balance_update.pin"))),
        _ => panic!("balance receipt"),
    });
    assert_eq!(start, State::empty().committed().unwrap(), "the walk does not begin at the first leaf");
    let mut header = vec![0; u16::from_be_bytes(read()) as usize];
    env::read_slice(&mut header);
    check_point(&point, &end, &header).expect("outputs, kernels and issuance do not balance");
    input::commit(ROOT, &image, [&point, &[]]);
}
