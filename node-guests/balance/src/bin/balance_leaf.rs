#![no_main]
// SPDX-License-Identifier: Apache-2.0
//! One stretch of the walk over the output MMR. Journal: `GSBLL001 | before | after`.
#[path = "../input.rs"]
mod input;
use risc0_zkvm::guest::env;
risc0_zkvm::guest::entry!(main);
fn main() {
    input::version();
    let data = input::field(64 * 1024 * 1024);
    env::commit_slice(&gszkr_balance_core::run_leaf(&data, &mut input::hint).expect("the stretch is not valid"));
}
