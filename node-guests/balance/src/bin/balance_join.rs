#![no_main]
// SPDX-License-Identifier: Apache-2.0
//! Joins two neighbouring stretches. Journal: `GSBLJ001 | this image | start | end`.
//! A verifier accepts a receipt only if that image is the one it pins.
#[path = "../input.rs"]
mod input;
use gszkr_balance_core::{JOIN, LEAF, STATE};
use input::{named, plain, read, stretch};
risc0_zkvm::guest::entry!(main);
fn main() {
    let image = read::<32>();
    let child = || {
        stretch(match read::<1>() {
            [0] => {
                assert_eq!(&read::<8>(), LEAF);
                plain::<{ 2 * STATE }>(LEAF, include_bytes!(concat!(env!("UNIFIED"), "/balance_leaf.pin")))
            }
            [1] => {
                assert_eq!(&read::<8>(), JOIN);
                assert_eq!(read::<32>(), image);
                named(JOIN, &image)
            }
            _ => panic!("receipt kind"),
        })
    };
    let (start, middle) = child();
    let (next, end) = child();
    assert_eq!(middle, next, "the stretches of leaves do not meet");
    input::commit(JOIN, &image, [&start, &end]);
}
