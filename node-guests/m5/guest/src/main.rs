#![no_main]

// Leaf program of the kernel proof: checks a run of consecutive kernels and
// commits the state of the kernel MMR and the sum of excesses before and after.
// All rules are in grin-kernel-core; this file only moves bytes.
use grin_kernel_core::{run_hinted as run, KERNEL};
use risc0_zkvm::guest::env;

risc0_zkvm::guest::entry!(main);

fn main() {
    // count u16 | leaves u64 | peaks u8, then the peaks, the sum and the kernels.
    let mut input = vec![0u8; 11];
    env::read_slice(&mut input);
    let count = usize::from(u16::from_be_bytes([input[0], input[1]]));
    let rest = 32 * usize::from(input[10]) + 33 + count * (KERNEL+64);
    input.resize(11 + rest, 0);
    env::read_slice(&mut input[11..]);
    let journal = run(&input).expect("the kernels are not valid from this state");
    env::commit_slice(&journal);
}
