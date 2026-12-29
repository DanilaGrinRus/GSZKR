#![no_main]
#[path = "../projection.rs"]
mod projection;
#[path = "../cutover.rs"]
mod cutover;
risc0_zkvm::guest::entry!(main);
fn main() {
    cutover::run::<264, 232>(
        include_bytes!(concat!(env!("CUTOVER"), "/header.bin")),
        include!(concat!(env!("CUTOVER"), "/bounded_batch.rs")),
        b"GRINX01\0",
        include!(concat!(env!("CUTOVER"), "/cut_kernel.rs")),
        include_bytes!(concat!(env!("CUTOVER"), "/genesis.bin")),
    );
}
