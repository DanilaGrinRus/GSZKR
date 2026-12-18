#![no_main]

// Leaf program of the range proof receipt: one batch of a walk over Grin's
// output MMR. All rules are in grin-rangeproof-core (chain.rs); this file
// only moves bytes.
//
// Journal: GRINRP1\0 | state before (144) | state after (144).
use grin_rangeproof_core::chain::run_leaf;
use risc0_zkvm::guest::env;

risc0_zkvm::guest::entry!(main);

fn main() {
    // length u32, then that many bytes: state body | item count u32 | items.
    let mut input = vec![0u8; 4];
    env::read_slice(&mut input);
    let length = u32::from_be_bytes([input[0], input[1], input[2], input[3]]) as usize;
    assert!(length <= 64 * 1024 * 1024, "input too long");
    input.resize(4 + length, 0);
    env::read_slice(&mut input[4..]);
    let journal = run_leaf(&input).expect("the batch is not valid");
    env::commit_slice(&journal);
}
