#![no_main]
#[path = "../cutover.rs"]
mod cutover;
risc0_zkvm::guest::entry!(main);
fn main() {
    cutover::run::<488, 456>(
        include_bytes!(concat!(env!("CUTOVER"), "/kernel.bin")),
        include!(concat!(env!("CUTOVER"), "/bounded51.rs")),
        b"G51LM01\0",
    );
}
