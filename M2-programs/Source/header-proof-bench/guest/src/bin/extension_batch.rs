#![no_main]

#[path = "../extension_format.rs"]
mod format;
#[path = "../modern.rs"]
mod modern;

use risc0_zkvm::guest::env;

risc0_zkvm::guest::entry!(main);

fn summary(state: &modern::State) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(format::STATE_LEN);
    state.write_tip(&mut bytes);
    bytes.extend(state.total_work().to_be_bytes());
    bytes.extend(state.root());
    bytes.extend(state.continuation_commitment());
    bytes
}

fn main() {
    let mut settings = [0; 3];
    env::read_slice(&mut settings);
    let count = u16::from_be_bytes([settings[0], settings[1]]);
    assert!((1..=1_024).contains(&count));
    let peak_count = usize::from(settings[2]);
    assert!((1..=32).contains(&peak_count));

    let mut checkpoint = vec![0; 2 * modern::HEADER_LEN + 32 * peak_count];
    env::read_slice(&mut checkpoint);
    let mut state = modern::State::from_checkpoint(&checkpoint);
    let from = summary(&state);
    for _ in 0..count {
        let mut header = [0; modern::HEADER_LEN];
        env::read_slice(&mut header);
        state.extend(header);
    }
    env::commit_slice(&format::journal(&from, &summary(&state)));
}
