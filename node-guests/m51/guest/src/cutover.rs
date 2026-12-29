// SPDX-License-Identifier: MIT OR Apache-2.0
// The 3.2.0 boundary requires a NEW join over the bounded leaves from
// genesis. Constants constrain the outcome, never substitute for a receipt.
use blake2::{digest::consts::U32, Blake2b, Digest};
use risc0_zkvm::guest::env;

const HEIGHT: u64 = 4_149_868;
const CONTEXT: &[u8; 2144] = include_bytes!(concat!(env!("CUTOVER"), "/context.bin"));
const TIP: usize = 415;

fn number(b: &[u8]) -> u64 {
    u64::from_be_bytes(b[..8].try_into().unwrap())
}
fn image_id(image: &[u8]) -> [u32; 8] {
    core::array::from_fn(|i| u32::from_le_bytes(image[i*4..i*4+4].try_into().unwrap()))
}
fn digest(b: &[u8]) -> [u8; 32] {
    Blake2b::<U32>::digest(b).into()
}
fn check_boundary(end: &[u8]) {
    let tip = &CONTEXT[..TIP];
    assert_eq!(number(end), HEIGHT);
    assert_eq!(number(&tip[2..]), HEIGHT);
    assert_eq!(digest(&tip[247..]), end[8..40]);
    assert_eq!(tip[226..234], end[40..48]);
    let mut hash = Blake2b::<U32>::new();
    hash.update(b"GRIN history checkpoint v1");
    hash.update(CONTEXT);
    assert_eq!(hash.finalize()[..], end[80..112]);
    let mut last = 0;
    for row in CONTEXT[TIP..TIP+61*21].chunks_exact(21) {
        let time = number(row);
        assert!(time > last && time <= 8_210_266_790_400);
        last = time;
    }
    assert_eq!(last, number(&tip[10..]));
    if end.len() == 224 {
        assert_eq!(digest(tip), end[112..144]);
        assert_eq!(tip[218..226], end[152..160]);
        assert_eq!(tip[146..178], end[160..192]);
    }
}

// Mode 1 extends a pinned parent. Mode 2 anchors the joint proof once.
// Mode 3 extracts the header statement from the same full M5.1 history.
// The consumer pins the outer image and the matching ID in the journal.
pub fn run<const J: usize, const L: usize>(
    anchor: &[u8; J], leaf_image: [u32; 8], leaf_tag: &[u8; 8],
    source: [u32; 8], genesis: &[u8; 224],
) {
    let n = (J - 40) / 2;
    assert!(L == 8 + 2*n && (n == 112 || n == 224));
    let mut image = [0u8; 32];
    let mut mode = [0u8; 1];
    env::read_slice(&mut image);
    env::read_slice(&mut mode);
    let mut journal = *anchor;
    match mode[0] {
        2 if n == 224 => {
            let mut joint = [0u8; 488];
            env::read_slice(&mut joint);
            assert_eq!(image_id(&joint[8..40]), source);
            assert_eq!(&joint[..8], b"G51JM01\0");
            assert_eq!(&joint[40..264], genesis);
            assert_eq!(&joint[40..], &anchor[40..]);
            env::verify(source, &joint[..]).unwrap();
            check_boundary(&joint[264..]);
        }
        3 if n == 112 => {
            let mut joint = [0u8; 488];
            env::read_slice(&mut joint);
            let header = crate::projection::project(source, genesis, &joint, &image, HEIGHT);
            assert_eq!(header[..8], anchor[..8]);
            assert_eq!(header[40..152], anchor[40..152]);
            journal.copy_from_slice(&header);
        }
        1 => {
            let mut left = [0u8; J];
            env::read_slice(&mut left);
            assert_eq!(left[..8], anchor[..8]);
            assert_eq!(left[8..40], image);
            assert_eq!(left[40..40+n], anchor[40..40+n]);
            env::verify(image_id(&image), &left[..]).unwrap();
            let mut right = [0u8; L];
            env::read_slice(&mut mode);
            assert_eq!(mode, [0]);
            env::read_slice(&mut right);
            assert_eq!(&right[..8], leaf_tag);
            env::verify(leaf_image, &right[..]).unwrap();
            assert_eq!(left[40+n..], right[8..8+n]);
            let from = number(&right[8..]);
            assert!(from >= HEIGHT && number(&right[8+n..]) > from);
            journal[40+n..].copy_from_slice(&right[8+n..]);
        }
        _ => panic!("unsupported history mode"),
    }
    journal[8..40].copy_from_slice(&image);
    env::commit_slice(&journal[..]);
}
