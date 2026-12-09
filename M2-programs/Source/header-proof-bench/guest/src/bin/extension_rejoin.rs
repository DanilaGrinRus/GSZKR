#![no_main]

#[path = "../extension_format.rs"]
mod format;

use risc0_zkvm::guest::env;

const PREVIOUS_JOIN_IMAGE: [u32; 8] = include!(env!("BENCH_PARENT_ID_RS"));
const BATCH_IMAGE: [u32; 8] = include!(env!("BENCH_CHILD_ID_RS"));
const ANCHOR: &[u8; format::STATE_LEN] = include_bytes!(env!("BENCH_ANCHOR_STATE"));

risc0_zkvm::guest::entry!(main);

fn main() {
    let mut previous = [0; format::JOURNAL_LEN];
    let mut next = [0; format::JOURNAL_LEN];
    env::read_slice(&mut previous);
    env::read_slice(&mut next);

    env::verify(PREVIOUS_JOIN_IMAGE, &previous).unwrap();
    env::verify(BATCH_IMAGE, &next).unwrap();
    assert_eq!(format::start(&previous), ANCHOR, "wrong release anchor");
    assert_eq!(
        format::end(&previous),
        format::start(&next),
        "discontinuous checkpoints"
    );

    env::commit_slice(&format::journal(ANCHOR, format::end(&next)));
}
