#![no_main]
use risc0_zkvm::guest::env;
#[path="../era_pow.rs"] mod era_pow;
risc0_zkvm::guest::entry!(main);
fn main(){
    let mut word=[0;2];
    env::read_slice(&mut word);
    let n=u16::from_be_bytes(word);
    assert!((1..=1604).contains(&n));
    let mut bytes=[0u8; 600];
    for _ in 0..n{
        let mut len=[0;2];
        env::read_slice(&mut len);
        let w=&mut bytes[..usize::from(u16::from_be_bytes(len))];
        env::read_slice(w);
        era_pow::check_cycle(w);
    }
    // Timing harness only. Never used as a receipt program.
    env::commit_slice(&word);
}
