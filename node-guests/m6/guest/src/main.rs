#![no_main]

// Measuring program of the range proof receipt: checks a set of Grin range
// proofs and commits their number and a hash of the set. All rules are in
// grin-rangeproof-core; this file only moves bytes.
use grin_rangeproof_core::{run, COMMITMENT, PROOF};
use risc0_zkvm::guest::env;

risc0_zkvm::guest::entry!(main);

fn main() {
    // count u16, then the (commitment, proof) pairs.
    let mut input = vec![0u8; 2];
    env::read_slice(&mut input);
    let count = usize::from(u16::from_be_bytes([input[0], input[1]]));
    input.resize(2 + count * (COMMITMENT + PROOF), 0);
    env::read_slice(&mut input[2..]);
    let journal = run(&input).expect("a range proof in the set is not valid");
    env::commit_slice(&journal);
}
