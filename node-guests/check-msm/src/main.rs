#![no_main]
// SPDX-License-Identifier: Apache-2.0
//! Not a proof program. Every point is a known multiple k of the base point, so
//! the sum of s*P must be (sum of s*k)*G. k256 computes that without msm.rs.
//! Input: seed u64 (little-endian). Journal: number of sums compared.
#[path = "../../m5/kernel-core/src/msm.rs"]
mod msm;
use k256::{
    elliptic_curve::{bigint::U256, group::Group, ops::Reduce, sec1::ToEncodedPoint, PrimeField},
    ProjectivePoint, Scalar,
};
use msm::Point;
use risc0_zkvm::guest::env;
risc0_zkvm::guest::entry!(main);

fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
fn words(bytes: &[u8]) -> [u32; 8] {
    core::array::from_fn(|i| u32::from_be_bytes(bytes[28 - 4 * i..32 - 4 * i].try_into().unwrap()))
}
fn fast(point: &ProjectivePoint) -> Point {
    let encoded = point.to_affine().to_encoded_point(false);
    match encoded.as_bytes() {
        [0] => Point::IDENTITY,
        b => Point::new_unchecked(words(&b[1..33]), words(&b[33..65])),
    }
}
fn modulo(words: &[u32; 8]) -> Scalar {
    let mut bytes = [0u8; 32];
    for (i, w) in words.iter().enumerate() {
        bytes[28 - 4 * i..32 - 4 * i].copy_from_slice(&w.to_be_bytes());
    }
    <Scalar as Reduce<U256>>::reduce(U256::from_be_slice(&bytes))
}

fn main() {
    let mut seed = [0; 8];
    env::read_slice(&mut seed);
    let mut state = u64::from_le_bytes(seed);
    // Multiples: 0, small neighbours, their negatives, and large ones.
    let mut table = vec![(Scalar::ZERO, Point::IDENTITY)];
    for i in 1..=24u64 {
        let k = if i <= 12 { Scalar::from(i) } else {
            let w: [u32; 8] = core::array::from_fn(|_| next(&mut state) as u32);
            modulo(&w)
        };
        let point = ProjectivePoint::GENERATOR * k;
        table.push((k, fast(&point)));
        table.push((-k, fast(&-point)));
    }
    // n - 1 and n, the order of the group, least significant word first.
    let minus_one = words(&(-Scalar::ONE).to_repr());
    let order = [minus_one[0] + 1, minus_one[1], minus_one[2], minus_one[3], minus_one[4], minus_one[5], minus_one[6], minus_one[7]];
    let mut compared = 0u32;
    for count in [1usize, 1, 2, 2, 3, 3, 4, 5, 7, 8, 13, 16, 31, 32, 66, 128, 145, 300, 700, 2048, 15_490] {
        for kind in 0..4u32 {
            // The size of a full range proof batch, once.
            if count > 10_000 && kind > 0 {
                continue;
            }
            let (mut points, mut scalars, mut want) = (Vec::new(), Vec::new(), Scalar::ZERO);
            for i in 0..count {
                let pick = match kind {
                    // the same point again and again, or a point and its negative in turn
                    1 => 1,
                    2 => 1 + i % 2,
                    _ => next(&mut state) as usize % table.len(),
                };
                let scalar: [u32; 8] = match (kind, next(&mut state) % 12) {
                    (2, _) | (_, 0) => [7, 0, 0, 0, 0, 0, 0, 0x8000_0000],
                    (_, 1) => [0; 8],
                    (_, 2) => [1, 0, 0, 0, 0, 0, 0, 0],
                    (_, 3) => [u32::MAX; 8],
                    (_, 4) => minus_one,
                    (_, 5) => order,
                    (_, 6) => {
                        let bit = next(&mut state) as usize % 256;
                        core::array::from_fn(|w| if w == bit / 32 { 1 << (bit % 32) } else { 0 })
                    }
                    _ => core::array::from_fn(|_| next(&mut state) as u32),
                };
                points.push(table[pick].1);
                scalars.push(scalar);
                want += table[pick].0 * modulo(&scalar);
            }
            let got = msm::sum(&points, &scalars);
            let expected = ProjectivePoint::GENERATOR * want;
            assert_eq!(got.is_identity(), bool::from(expected.is_identity()));
            assert_eq!(got.as_u32s(), fast(&expected).as_u32s(), "count {count} kind {kind}");
            compared += 1;
        }
    }
    env::commit_slice(&compared.to_le_bytes());
}
