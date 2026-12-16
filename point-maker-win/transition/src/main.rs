#![no_main]
// SPDX-License-Identifier: Apache-2.0
//! Recursive M6 transition. All ancestors trace to a v1 join; the
//! application requires the journal to start with the canonical empty state.
#[path = "../../src/node/bridge.rs"]
mod bridge;
use risc0_zkvm::guest::env;
risc0_zkvm::guest::entry!(main);
const JOIN: [u8; 32] = [
    52, 6, 204, 155, 146, 171, 73, 50, 188, 48, 181, 225, 246, 167, 180, 116, 193, 62, 50, 10, 136,
    161, 149, 75, 238, 61, 33, 133, 181, 106, 201, 14,
];
const LEAF: [u8; 32] = [
    208, 195, 34, 12, 110, 55, 231, 9, 87, 6, 190, 141, 197, 102, 116, 165, 98, 153, 85, 101, 59,
    88, 157, 241, 100, 96, 47, 70, 213, 103, 75, 54,
];
fn read<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    env::read_slice(&mut b);
    b
}
fn verify(image: [u8; 32], data: &[u8]) {
    let words: [u32; 8] =
        core::array::from_fn(|i| u32::from_le_bytes(image[4 * i..4 * i + 4].try_into().unwrap()));
    env::verify(words, data).unwrap();
}
fn main() {
    // Parent and child must both name the actual transition image. The
    // outer verifier pins that image independently of any supplied witness.
    let image = read::<32>();
    let old = read::<328>();
    if &old[..8] == bridge::DOMAIN {
        assert_eq!(old[8..40], image);
        verify(image, &old);
    } else {
        assert_eq!(&old[..8], b"GRINRR1\0");
        assert_eq!(old[8..40], JOIN);
        verify(JOIN, &old);
    }
    let mut suffix = [0u8; 328];
    let at = match read::<1>()[0] {
        0 => {
            env::read_slice(&mut suffix[32..]);
            assert_eq!(&suffix[32..40], b"GRINRP1\0");
            verify(LEAF, &suffix[32..]);
            40
        }
        1 => {
            env::read_slice(&mut suffix);
            assert_eq!(&suffix[..8], b"GRINRR1\0");
            assert_eq!(suffix[8..40], JOIN);
            verify(JOIN, &suffix);
            40
        }
        _ => panic!("unknown suffix"),
    };
    let n = u32::from_be_bytes(read::<4>()) as usize;
    assert!(n <= bridge::MAX);
    let mut proof = vec![0u8; n];
    env::read_slice(&mut proof);
    bridge::check(&old[184..], &suffix[at..184], &proof).expect("bitmap transition");
    let past = u64::from_be_bytes(old[184..192].try_into().unwrap());
    let end = u64::from_be_bytes(suffix[184..192].try_into().unwrap());
    assert!(past < end && end <= 1 << 27);
    let mut result = old;
    result[..8].copy_from_slice(bridge::DOMAIN);
    result[8..40].copy_from_slice(&image);
    result[184..].copy_from_slice(&suffix[184..]);
    env::commit_slice(&result);
}
