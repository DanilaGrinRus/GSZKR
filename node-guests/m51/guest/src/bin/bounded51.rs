#![no_main]
// Run the exact header code of M3, including the reference PoW and MMR.
// Only the transport differs. Every header also advances the kernel PMMR.
#[path = "../../../../../M2-programs/Source/header-proof-bench/guest/src/era_pow.rs"]
mod era_pow;
#[path = "../../../../../M2-programs/Source/header-proof-bench/guest/src/b2.rs"]
mod b2;
#[path = "../extension_format.rs"]
mod format;
#[path = "../joint_kernels.rs"]
mod kernels;
include!("../../../../../M2-programs/Source/header-proof-bench/guest/src/history_rules.rs");

fn main() {
    let (count, mut state) = read_start();
    let mut len = [0u8; 4];
    env::read_slice(&mut len);
    let len = u32::from_be_bytes(len) as usize;
    assert!(len <= 8 * 1024 * 1024, "split at block boundary");
    let mut body = vec![0u8; len];
    env::read_slice(&mut body);
    let n = leaf_count(u64_at(&state.tip.wire, 218), (state.tip.height() + 1) * BLOCK_WEIGHT);
    let (peaks, mut input) = body.split_at(n.count_ones() as usize * 32);
    let mut tree = kernels::Tree {
        n,
        p: peaks.chunks_exact(32).map(|x| x.try_into().unwrap()).collect(),
    };
    let before = tree.summary(&state);
    for _ in 0..count {
        let bits = usize::from(input[246]);
        assert!(bits == 29 || (31..=63).contains(&bits));
        let (wire, rest) = input.split_at(247 + (42 * bits).div_ceil(8));
        input = rest;
        state.advance(Header { wire: wire.to_vec(), id: hash(&[&wire[247..]]) });
        let end = leaf_count(u64_at(&state.tip.wire, 218), (state.tip.height() + 1) * BLOCK_WEIGHT);
        tree.add(&state, &mut input, end);
        tree.check(&state);
    }
    assert!(input.is_empty(), "extra kernel data");
    env::commit_slice(&format::journal(&before, &tree.summary(&state)));
}
