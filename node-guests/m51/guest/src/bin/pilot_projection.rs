#![no_main]
// Benchmark only. The production cut_header image never trusts this image.
#[path = "../projection.rs"]
mod projection;
use risc0_zkvm::guest::env;
risc0_zkvm::guest::entry!(main);
fn main() {
    let mut id = [0; 32];
    let mut joint = [0; 488];
    let mut mode = [0u8];
    env::read_slice(&mut id);
    env::read_slice(&mut mode);
    assert_eq!(mode, [3]);
    env::read_slice(&mut joint);
    let out = projection::project(
        include!(concat!(env!("CUTOVER"), "/join51.rs")),
        include_bytes!(concat!(env!("CUTOVER"), "/genesis.bin")), &joint, &id, 1,
    );
    env::commit_slice(&out[..]);
}
