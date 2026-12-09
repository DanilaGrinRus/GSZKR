#![no_main]

use risc0_zkvm::guest::env;

#[path = "../../../research-batch-receipt/guest/src/state.rs"]
mod early;
mod modern;

const EARLY_START: &[u8] =
    include_bytes!("../../../research-linked-receipt/testdata/checkpoint.bin");
const MODERN_START: &[u8] = include_bytes!("../../../../fixtures/modern-anchor.bin");

risc0_zkvm::guest::entry!(main);

fn main() {
    let mut settings = [0u8; 2];
    env::read_slice(&mut settings);
    let [era, count] = settings;
    assert!((1..=8).contains(&count));
    let mut journal = b"GRINB01\0".to_vec();
    journal.extend(settings);
    match era {
        1 => {
            journal.extend(&EARLY_START[8..16]);
            journal.extend(&EARLY_START[448..480]);
            let mut state = early::State::from_h2(EARLY_START);
            for _ in 0..count {
                let mut header = [0; 400];
                env::read_slice(&mut header);
                state.advance(header);
            }
            let end = state.encode(&[0; 32]);
            journal.extend(&end[40..48]);
            journal.extend(&end[480..520]);
            journal.extend(&end[528..560]);
        }
        5 => {
            let mut state = modern::State::start(MODERN_START);
            state.write_tip(&mut journal);
            for _ in 0..count {
                let mut header = [0; modern::HEADER_LEN];
                env::read_slice(&mut header);
                state.advance(header);
            }
            state.write_tip(&mut journal);
            journal.extend(state.total_work().to_be_bytes());
            journal.extend(state.root());
        }
        _ => panic!("unsupported benchmark era"),
    }
    env::commit_slice(&journal);
}
