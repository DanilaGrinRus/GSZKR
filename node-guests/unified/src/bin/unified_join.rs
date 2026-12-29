#![no_main]
// SPDX-License-Identifier: Apache-2.0
#[path = "../layout.rs"]
#[allow(dead_code)]
mod layout;
#[path = "../recursion.rs"]
mod recursion;
use layout::{JOIN, LEAF, WIDTH};
use recursion::{pair, read};
use risc0_zkvm::guest::env;
risc0_zkvm::guest::entry!(main);
fn main() {
    let image = read::<32>();
    let child = || {
        pair::<WIDTH>(
            &image,
            JOIN,
            include_bytes!(concat!(env!("UNIFIED"), "/unified_leaf.pin")),
            LEAF,
        )
    };
    let (a, b) = child();
    let (c, d) = child();
    assert_eq!(b, c, "history, excess or pending signatures disagree");
    let mut j = JOIN.to_vec();
    j.extend(image);
    j.extend(a);
    j.extend(d);
    env::commit_slice(&j);
}
