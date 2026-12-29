#![no_main]
#[path = "../seal.rs"]
mod seal;
risc0_zkvm::guest::entry!(main);
fn main() {
    seal::seal(None)
}
