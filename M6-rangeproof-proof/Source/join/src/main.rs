#![no_main]

// Recursive program of the range proof receipt: joins two neighbouring
// stretches of a walk over the output MMR into one. A child is either a
// receipt of the leaf program (rangeproof_leaf) or a receipt of this program
// itself. The end state of the left child must be the start state of the
// right one.
//
// Journal: GRINRR1\0 | image ID of this program (32) | start state (144) | end state (144).
// A verifier accepts a receipt only if that image ID is the one it pins.
use risc0_zkvm::guest::env;

const LEAF_IMAGE: [u32; 8] = include!(env!("RANGEPROOF_LEAF_ID_RS"));
const STATE: usize = 144;
const LEAF_MAGIC: &[u8; 8] = b"GRINRP1\0";
const JOIN_MAGIC: &[u8; 8] = b"GRINRR1\0";
const LEAF_JOURNAL: usize = 8 + 2 * STATE;
const JOIN_JOURNAL: usize = 8 + 32 + 2 * STATE;
type State = [u8; STATE];

risc0_zkvm::guest::entry!(main);

fn child(image: &[u8; 32]) -> (State, State) {
    let mut kind = [0u8];
    env::read_slice(&mut kind);
    let (start, end): (State, State) = match kind[0] {
        0 => {
            let mut leaf = [0u8; LEAF_JOURNAL];
            env::read_slice(&mut leaf);
            assert_eq!(&leaf[..8], LEAF_MAGIC);
            env::verify(LEAF_IMAGE, &leaf).unwrap();
            (leaf[8..8 + STATE].try_into().unwrap(), leaf[8 + STATE..].try_into().unwrap())
        }
        1 => {
            let mut branch = [0u8; JOIN_JOURNAL];
            env::read_slice(&mut branch);
            assert_eq!(&branch[..8], JOIN_MAGIC);
            assert_eq!(&branch[8..40], image);
            let words: [u32; 8] = core::array::from_fn(|index| {
                u32::from_le_bytes(image[4 * index..4 * index + 4].try_into().unwrap())
            });
            env::verify(words, &branch).unwrap();
            (branch[40..40 + STATE].try_into().unwrap(), branch[40 + STATE..].try_into().unwrap())
        }
        _ => panic!("invalid kind of range proof receipt"),
    };
    let from = u64::from_be_bytes(start[..8].try_into().unwrap());
    let to = u64::from_be_bytes(end[..8].try_into().unwrap());
    assert!(from < to, "empty or reversed stretch of leaves");
    (start, end)
}

fn main() {
    let mut image = [0u8; 32];
    env::read_slice(&mut image);
    let (start, left_end) = child(&image);
    let (right_start, end) = child(&image);
    assert_eq!(left_end, right_start, "the stretches of leaves do not meet");

    let mut journal = [0u8; JOIN_JOURNAL];
    journal[..8].copy_from_slice(JOIN_MAGIC);
    journal[8..40].copy_from_slice(&image);
    journal[40..40 + STATE].copy_from_slice(&start);
    journal[40 + STATE..].copy_from_slice(&end);
    env::commit_slice(&journal);
}
