#![no_main]
// SPDX-License-Identifier: Apache-2.0
//! Brings a finished walk to a later block: outputs spent since then leave the
//! sum, new ones join it. Journal: `GSBLU001 | this image | start | end`.
#[path = "../input.rs"]
mod input;
use gszkr_balance_core::{run_cut, JOIN, LEAF, STATE, UPDATE};
use input::{field, hint, named, plain, read, stretch};
risc0_zkvm::guest::entry!(main);
const LEAF_IMAGE: &[u8; 32] = include_bytes!(concat!(env!("UNIFIED"), "/balance_leaf.pin"));
const JOIN_IMAGE: &[u8; 32] = include_bytes!(concat!(env!("UNIFIED"), "/balance_join.pin"));
fn main() {
    input::version();
    let image = read::<32>();
    let (start, old) = stretch(match read::<1>() {
        [1] => named::<{ 2 * STATE }>(JOIN, JOIN_IMAGE),
        [2] => named(UPDATE, &image),
        _ => panic!("previous receipt"),
    });
    let (from, end) = stretch(match read::<1>() {
        [0] => plain::<{ 2 * STATE }>(LEAF, LEAF_IMAGE),
        [1] => named(JOIN, JOIN_IMAGE),
        _ => panic!("suffix receipt"),
    });
    let data = field(64 * 1024 * 1024);
    let cut = run_cut(&old, &data, &mut hint).expect("a spend is not in the old state");
    assert_eq!(cut, from, "the suffix begins elsewhere");
    input::commit(UPDATE, &image, [&start, &end]);
}
