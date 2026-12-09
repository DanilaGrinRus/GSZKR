#![no_main]

#[path = "../extension_format.rs"]
mod format;

use risc0_zkvm::guest::env;

const BATCH_IMAGE: [u32; 8] = include!(env!("BENCH_CHILD_ID_RS"));
const ANCHOR: &[u8; format::STATE_LEN] = include_bytes!(env!("BENCH_ANCHOR_STATE"));

risc0_zkvm::guest::entry!(main);

fn main() {
    let mut first = [0; format::JOURNAL_LEN];
    let mut second = [0; format::JOURNAL_LEN];
    env::read_slice(&mut first);
    env::read_slice(&mut second);

    env::verify(BATCH_IMAGE, &first).unwrap();
    env::verify(BATCH_IMAGE, &second).unwrap();
    assert_eq!(format::start(&first), ANCHOR, "wrong release anchor");
    assert_eq!(format::end(&first), format::start(&second), "discontinuous checkpoints");

    env::commit_slice(&format::journal(ANCHOR, format::end(&second)));
}
