#![no_main]
// SPDX-License-Identifier: Apache-2.0
#[path = "../../../../M2-programs/Source/header-proof-bench/guest/src/era_pow.rs"]
mod era_pow;
#[path = "../../../../M2-programs/Source/header-proof-bench/guest/src/b2.rs"]
mod b2;
#[path = "../../../m51/guest/src/joint_kernels.rs"]
mod kernels;
#[path = "../layout.rs"]
#[allow(dead_code)]
mod layout;
#[path = "../signed.rs"]
mod signed;
include!("../../../../M2-programs/Source/header-proof-bench/guest/src/history_rules.rs");

fn main() {
    let (count, mut state) = read_start();
    let start = state.tip.height();
    assert!(u64::from(count) <= layout::MAX_BLOCKS);
    let mut raw_len = [0; 4];
    env::read_slice(&mut raw_len);
    let len = u32::from_be_bytes(raw_len) as usize;
    assert!(len <= 8 * 1024 * 1024);
    let mut body = vec![0u8; len];
    env::read_slice(&mut body);
    let n = leaf_count(
        u64_at(&state.tip.wire, 218),
        (state.tip.height() + 1) * BLOCK_WEIGHT,
    );
    let (peaks, mut input) = body.split_at(n.count_ones() as usize * 32);
    let mut tree = kernels::Tree {
        n,
        p: peaks
            .chunks_exact(32)
            .map(|x| x.try_into().unwrap())
            .collect(),
    };
    let before = tree.summary(&state);
    let mut records = Vec::new();
    for _ in 0..count {
        let bits = usize::from(input[246]);
        assert!(bits == 29 || (31..=63).contains(&bits));
        let (wire, rest) = input.split_at(247 + (42 * bits).div_ceil(8));
        input = rest;
        state.advance(Header {
            wire: wire.to_vec(),
            id: hash(&[&wire[247..]]),
        });
        let end = leaf_count(
            u64_at(&state.tip.wire, 218),
            (state.tip.height() + 1) * BLOCK_WEIGHT,
        );
        let old = input;
        tree.add(&state, &mut input, end);
        tree.check(&state);
        // The signature batch takes precisely the bytes consumed by this block's tree update.
        records.extend_from_slice(&old[..old.len() - input.len()]);
    }
    assert!(input.is_empty());
    let after = tree.summary(&state);
    let nk = usize::try_from(tree.n - n).unwrap();
    assert_eq!(nk * 114, records.len());
    // The first signature group includes the genesis kernel. A group cut
    // across two windows is opened against the preceding journal before use.
    use layout::{GROUP, K};
    let mut sum = [0u8; 33];
    env::read_slice(&mut sum);
    // Both counts are the prover's choice. The first is checked against the
    // state before, which commits to it, the second goes into the state after.
    let mut counts = [0u8; 4];
    env::read_slice(&mut counts);
    let waiting = usize::from(u16::from_be_bytes([counts[0], counts[1]]));
    let left = usize::from(u16::from_be_bytes([counts[2], counts[3]]));
    assert!(waiting < GROUP && left < GROUP);
    assert!(waiting as u64 <= n && (start != 0 || waiting == 0));
    let mut carried = vec![0; K * waiting];
    if !carried.is_empty() {
        env::read_slice(&mut carried);
    }
    let from = layout::state(&before, &sum, &carried);
    if start == 0 {
        let genesis = include_bytes!("../../genesis.kernel");
        assert_eq!(n, 1);
        assert_eq!(hash(&[&0u64.to_be_bytes(), genesis]), before[160..192]);
        assert_eq!(sum, [0; 33]);
        carried.extend(genesis);
    }
    let first = n.checked_sub((carried.len() / K) as u64).unwrap();
    carried.extend(records);
    let cut = carried
        .len()
        .checked_sub(K * left)
        .unwrap();
    let (complete, tail) = carried.split_at(cut);
    let total = signed::verify(first, sum, complete, GROUP);
    let mut j = layout::LEAF.to_vec();
    j.extend(from);
    j.extend(layout::state(&after, &total, tail));
    env::commit_slice(&j);
}
