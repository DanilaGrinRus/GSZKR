#![no_main]

#[path = "../era_pow.rs"]
mod era_pow;
#[path = "../b2.rs"]
mod b2;
#[path = "../extension_format.rs"]
mod format;
include!("../history_rules.rs");

fn main() {
    let (count, mut state) = read_start();
    let before = state.summary();
    for _ in 0..count {
        state.advance(Header::read());
    }
    env::commit_slice(&format::journal(&before, &state.summary()));
}
