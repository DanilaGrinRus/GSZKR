// Copyright 2021 The Grin Developers
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

// Test vectors from Grin dbaff34f7751ee23316fbbfe5806b47c546776ca.

use super::{check_cycle, read_nonce, siphash_keys, CycleContext, Proof, PROOF_SIZE};
const CUCKAROOD_HASH: [u64; 4] = [
		0xe2f917b2d79492ed,
		0xf51088eaaa3a07a0,
		0xaf4d4288d36a4fa8,
		0xc8cdfd30a54e0581,
	];
const CUCKAROOD_SOL: [u64; 42] = [
		0x1a9629, 0x1fb257, 0x5dc22a, 0xf3d0b0, 0x200c474, 0x24bd68f, 0x48ad104, 0x4a17170,
		0x4ca9a41, 0x55f983f, 0x6076c91, 0x6256ffc, 0x63b60a1, 0x7fd5b16, 0x985bff8, 0xaae71f3,
		0xb71f7b4, 0xb989679, 0xc09b7b8, 0xd7601da, 0xd7ab1b6, 0xef1c727, 0xf1e702b, 0xfd6d961,
		0xfdf0007, 0x10248134, 0x114657f6, 0x11f52612, 0x12887251, 0x13596b4b, 0x15e8d831,
		0x16b4c9e5, 0x17097420, 0x1718afca, 0x187fc40c, 0x19359788, 0x1b41d3f1, 0x1bea25a7,
		0x1d28df0f, 0x1ea6c4a0, 0x1f9bf79f, 0x1fa005c6,
	];
const CUCKAROOM_HASH: [u64; 4] = [
		0xe4b4a751f2eac47d,
		0x3115d47edfb69267,
		0x87de84146d9d609e,
		0x7deb20eab6d976a1,
	];
const CUCKAROOM_SOL: [u64; 42] = [
		0x04acd28, 0x29ccf71, 0x2a5572b, 0x2f31c2c, 0x2f60c37, 0x317fe1d, 0x32f6d4c, 0x3f51227,
		0x45ee1dc, 0x535eeb8, 0x5e135d5, 0x6184e3d, 0x6b1b8e0, 0x6f857a9, 0x8916a0f, 0x9beb5f8,
		0xa3c8dc9, 0xa886d94, 0xaab6a57, 0xd6df8f8, 0xe4d630f, 0xe6ae422, 0xea2d658, 0xf7f369b,
		0x10c465d8, 0x1130471e, 0x12049efb, 0x12f43bc5, 0x15b493a6, 0x16899354, 0x1915dfca,
		0x195c3dac, 0x19b09ab6, 0x1a1a8ed7, 0x1bba748f, 0x1bdbf777, 0x1c806542, 0x1d201b53,
		0x1d9e6af7, 0x1e99885e, 0x1f255834, 0x1f9c383b,
	];
const CUCKAROOZ_HASH: [u64; 4] = [
		0x34bb4c75c929a2f5,
		0x21df13263aa81235,
		0x37d00939eae4be06,
		0x473251cbf6941553,
	];
const CUCKAROOZ_SOL: [u64; 42] = [
		0x49733a, 0x1d49107, 0x253d2ca, 0x5ad5e59, 0x5b671bd, 0x5dcae1c, 0x5f9a589, 0x65e9afc,
		0x6a59a45, 0x7d9c6d3, 0x7df96e4, 0x8b26174, 0xa17b430, 0xa1c8c0d, 0xa8a0327, 0xabd7402,
		0xacb7c77, 0xb67524f, 0xc1c15a6, 0xc7e2c26, 0xc7f5d8d, 0xcae478a, 0xdea9229, 0xe1ab49e,
		0xf57c7db, 0xfb4e8c5, 0xff314aa, 0x110ccc12, 0x143e546f, 0x17007af8, 0x17140ea2,
		0x173d7c5d, 0x175cd13f, 0x178b8880, 0x1801edc5, 0x18c8f56b, 0x18c8fe6d, 0x19f1a31a,
		0x1bb028d1, 0x1caaa65a, 0x1cf29bc2, 0x1dbde27d,
	];
const CUCKATOO_31: [u64; 42] = [
		0x1128e07, 0xc181131, 0x110fad36, 0x1135ddee, 0x1669c7d3, 0x1931e6ea, 0x1c0005f3,
		0x1dd6ecca, 0x1e29ce7e, 0x209736fc, 0x2692bf1a, 0x27b85aa9, 0x29bb7693, 0x2dc2a047,
		0x2e28650a, 0x2f381195, 0x350eb3f9, 0x3beed728, 0x3e861cbc, 0x41448cc1, 0x41f08f6d,
		0x42fbc48a, 0x4383ab31, 0x4389c61f, 0x4540a5ce, 0x49a17405, 0x50372ded, 0x512f0db0,
		0x588b6288, 0x5a36aa46, 0x5c29e1fe, 0x6118ab16, 0x634705b5, 0x6633d190, 0x6683782f,
		0x6728b6e1, 0x67adfb45, 0x68ae2306, 0x6d60f5e1, 0x78af3c4f, 0x7dde51ab, 0x7faced21,
	];
const CUCKATOO_32: [u64; 42] = [
		0x6da0bbf, 0xb175276, 0xf978803, 0x187bea71, 0x2074a1a6, 0x22270923, 0x2c70b560,
		0x411d193f, 0x417c55d4, 0x4ebbda62, 0x5238584a, 0x545efac9, 0x569e98e1, 0x57040b66,
		0x5e16153e, 0x5e749d2e, 0x60b771c2, 0x68e63420, 0x74a2825e, 0x755790ac, 0x7d5e280f,
		0x7fe4d148, 0x934b32c8, 0x94a0c441, 0x9643fb25, 0x9718e41d, 0x982e6b8b, 0x9c47d21c,
		0xa1f64135, 0xa90e209c, 0xabb868cb, 0xafef989e, 0xb0fc021e, 0xb20a7b56, 0xb5e59931,
		0xb63e46b9, 0xb8823ed5, 0xd11e966c, 0xd95e515d, 0xe0245efe, 0xf3edc79a, 0xfb8a29ce,
	];
const CUCKATOO_33: [u64; 42] = [
		0x7aaf51f,
		0x1434ebf3,
		0x25bcee6e,
		0x2fbddf0b,
		0x322a87b6,
		0x414f6a57,
		0x701a84af,
		0x7c432040,
		0x822b8ee0,
		0x83c9fed3,
		0x89af26b2,
		0xa5bc5d69,
		0xbe924630,
		0xd3146f50,
		0xd4e0f240,
		0xe10e5bdc,
		0x113400ccc,
		0x114a917b2,
		0x118482498,
		0x11deca0f4,
		0x1241c7ff0,
		0x1245f8886,
		0x12a6517e3,
		0x12c1a0edd,
		0x142d988ee,
		0x14637a89b,
		0x15399e735,
		0x1699c1cf9,
		0x16e91ddd4,
		0x17414f603,
		0x18c07384c,
		0x1993cdd97,
		0x19d37ce5b,
		0x1a43455c5,
		0x1aa312c2f,
		0x1b20fe128,
		0x1b7610376,
		0x1bce4d125,
		0x1c4834307,
		0x1c7a2e5b2,
		0x1da840832,
		0x1e4e3da0c,
	];

#[test]
fn detects_corrupted_secondary_proofs_and_wrong_forks() {
    for (version, keys, nonces) in [
        (2, CUCKAROOD_HASH, CUCKAROOD_SOL),
        (3, CUCKAROOM_HASH, CUCKAROOM_SOL),
        (4, CUCKAROOZ_HASH, CUCKAROOZ_SOL),
    ] {
        let proof = Proof { nonces };
        assert!(CycleContext::verify(keys, version, 29, &proof).is_ok());
        assert!(CycleContext::verify(keys, version - 1, 29, &proof).is_err());
        let wrong = Proof { nonces: [0; PROOF_SIZE] };
        assert!(CycleContext::verify(keys, version, 29, &wrong).is_err());
    }
}

#[test]
fn uses_primary_graph_rules_for_31_32_and_33_bit_nonces() {
    for (bits, nonce, nonces) in [
        (31, 99u32, CUCKATOO_31),
        (32, 17u32, CUCKATOO_32),
        (33, 79u32, CUCKATOO_33),
    ] {
        let mut pre_pow = [0; 80];
        pre_pow[76..].copy_from_slice(&nonce.to_le_bytes());
        let keys = siphash_keys(&pre_pow);
        let proof = Proof { nonces };
        assert!(CycleContext::verify(keys, 1, bits, &proof).is_ok());
        pre_pow[76] ^= 1;
        assert!(CycleContext::verify(siphash_keys(&pre_pow), 1, bits, &proof).is_err());
    }
}

#[test]
fn checks_first_mainnet_headers_on_the_wire() {
    let fixture = include_bytes!("../../../../../M2-programs/vectors-source/first-4100-headers.bin");
    let mut pending = &fixture[..];
    let (mut secondary, mut primary) = (0, 0);
    while !pending.is_empty() {
        let width = u16::from_be_bytes(pending[..2].try_into().unwrap()) as usize;
        let header = &pending[2..2 + width];
        check_cycle(header);
        if header[246] == 29 {
            secondary += 1;
        } else {
            primary += 1;
        }
        pending = &pending[2 + width..];
    }
    assert_eq!((secondary, primary), (4_045, 55));
}

#[test]
fn reads_bits_across_all_alignment_boundaries() {
    for width in 29..=63 {
        let mask = (1u64 << width) - 1;
        let mut packed = vec![0u8; (width * PROOF_SIZE).div_ceil(8)];
        for index in 0..PROOF_SIZE {
            let value = mask - index as u64;
            let offset = index * width;
            for bit in 0..width {
                packed[(offset + bit) / 8] |= (((value >> bit) & 1) as u8) << ((offset + bit) % 8);
            }
        }
        for index in 0..PROOF_SIZE {
            assert_eq!(read_nonce(&packed, index, width), mask - index as u64);
        }
    }
}
