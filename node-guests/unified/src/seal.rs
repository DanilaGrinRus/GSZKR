// SPDX-License-Identifier: Apache-2.0
//! Final receipt. Pin both child programs independently of the host.
//! The end is any height from header version 3 on. The receipt says that this
//! chain follows the rules from genesis, not that it is the one with the most
//! work: the verifier compares the end and its work with its own knowledge.
//! An update also resolves the previous sealed point and its exact bitmap cut.
#[path = "../../../point-maker-win/src/node/bridge.rs"]
#[allow(dead_code)]
mod bridge;
#[path = "layout.rs"]
#[allow(dead_code)]
mod layout;
#[path = "recursion.rs"]
mod recursion;
use layout::{CLOSED, WIDTH};
use recursion::{num, pair, read, verify};
use risc0_zkvm::guest::env;
const GENESIS: &[u8; 224] = include_bytes!("../../../point-maker-win/src/node/s0.bin");
fn pinned(n: &[u8], o: &[u8], h: &[u8]) {
    assert_eq!(h.len(), 247 + (42 * h[246] as usize).div_ceil(8));
    assert!(u16::from_be_bytes(h[..2].try_into().unwrap()) >= 3);
    assert_eq!(n[..8], h[2..10]);
    assert_eq!(n[8..40], bridge::hash(&[&h[247..]]));
    assert_eq!(n[40..48], h[226..234]);
    assert_eq!(n[112..144], bridge::hash(&[h]));
    assert_eq!(n[152..160], h[218..226]);
    assert_eq!(n[160..192], h[146..178]);
    let count = num(o);
    assert!((1..=1 << 27).contains(&count));
    assert!(num(&o[104..]) <= count);
    assert_eq!(bridge::nodes(count), num(&h[210..]));
    assert_eq!(
        bridge::hash(&[&h[210..218], &o[8..40], &o[72..104]]),
        h[82..114]
    );
    assert_eq!(o[40..72], h[114..146]);
}
// The production entry point passes None. A separate test-only binary can
// seed a conditional run at the archived public state. Its ID and tag differ.
pub fn seal(fixture: Option<&[u8; 401]>) {
    let image = read::<32>();
    let tag = if fixture.is_some() {
        b"GSLAB901"
    } else {
        layout::ROOT
    };
    let mode = read::<1>()[0];
    let (a, b) = pair::<WIDTH>(
        include_bytes!(concat!(env!("UNIFIED"), "/unified_join.pin")),
        layout::JOIN,
        include_bytes!(concat!(env!("UNIFIED"), "/unified_leaf.pin")),
        layout::LEAF,
    );
    assert_eq!(&a[CLOSED..], &[0; 34]);
    assert_eq!(&b[CLOSED..], &[0; 34]);
    let (c, d) = pair::<144>(
        include_bytes!(concat!(env!("UNIFIED"), "/rangeproof_join.pin")),
        b"GRINRR1\0",
        include_bytes!(concat!(env!("UNIFIED"), "/rangeproof_leaf.pin")),
        b"GRINRP1\0",
    );
    match mode {
        0 => {
            assert!(fixture.is_none());
            assert_eq!(&a[..224], GENESIS);
            assert_eq!(a[224..CLOSED], [0; 33]);
            assert_eq!(c[..112], [0; 112]);
            assert_eq!(
                c[112..],
                bridge::hash(&[b"GRIN range proof checkpoint v1", &[0u8; 160]])
            );
        }
        1 | 2 => {
            let mut previous = [0; 401];
            if mode == 1 {
                let j = read::<{ layout::JOURNAL }>();
                assert_eq!(&j[..8], tag);
                assert_eq!(j[8..40], image);
                verify(&image, &j);
                previous.copy_from_slice(&j[40..]);
            } else {
                previous.copy_from_slice(fixture.expect("no checkpoint shortcuts"));
            }
            assert!(num(&a[40..]) < num(&b[40..]));
            assert_eq!(a[..CLOSED], previous[..CLOSED]);
            let len = u32::from_be_bytes(read::<4>()) as usize;
            assert!(len <= bridge::MAX);
            let mut witness = vec![0; len];
            env::read_slice(&mut witness);
            bridge::check(&previous[CLOSED..], &c, &witness).expect("unauthenticated old spend");
        }
        _ => panic!("unknown proof mode"),
    }
    let n = u16::from_be_bytes(read::<2>()) as usize;
    assert!((400..=578).contains(&n));
    let mut tip = vec![0; n];
    env::read_slice(&mut tip);
    pinned(&b, &d, &tip);
    let mut out = tag.to_vec();
    out.extend(image);
    out.extend(&b[..CLOSED]);
    out.extend(d);
    env::commit_slice(&out);
}
