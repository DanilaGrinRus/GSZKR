#![no_main]
#[path = "../cutover.rs"]
mod cutover;
risc0_zkvm::guest::entry!(main);
fn main() {
    cutover::run::<264, 232>(
        include_bytes!(concat!(env!("CUTOVER"), "/header.bin")),
        include!(concat!(env!("CUTOVER"), "/bounded_batch.rs")),
        b"GRINX01\0",
    );
}
