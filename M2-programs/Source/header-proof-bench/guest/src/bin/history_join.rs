#![no_main]

#[path = "../extension_format.rs"]
mod format;
#[path = "../roll_format.rs"]
mod roll;

use risc0_zkvm::guest::env;

const LEAF_IMAGE: [u32; 8] = include!(env!("BENCH_HISTORY_LEAF_ID_RS"));
type State = [u8; format::STATE_LEN];

risc0_zkvm::guest::entry!(main);

fn child(image: &[u8; 32]) -> (State, State) {
    let mut kind = [0u8];
    env::read_slice(&mut kind);

    let (start, end): (State, State) = match kind[0] {
        0 => {
            let mut leaf = [0; format::JOURNAL_LEN];
            env::read_slice(&mut leaf);
            env::verify(LEAF_IMAGE, &leaf).unwrap();
            (
                format::start(&leaf).try_into().unwrap(),
                format::end(&leaf).try_into().unwrap(),
            )
        }
        1 => {
            let mut branch = [0; roll::JOURNAL_LEN];
            env::read_slice(&mut branch);
            assert_eq!(&branch[..roll::MAGIC.len()], roll::MAGIC);
            assert_eq!(&branch[roll::MAGIC.len()..roll::CONTENT_OFFSET], image);

            let words = core::array::from_fn(|index| {
                u32::from_le_bytes(image[4 * index..4 * index + 4].try_into().unwrap())
            });
            env::verify(words, &branch).unwrap();

            let (start, end) = branch[roll::CONTENT_OFFSET..].split_at(format::STATE_LEN);
            (start.try_into().unwrap(), end.try_into().unwrap())
        }
        _ => panic!("invalid history receipt kind"),
    };
    let start_height = u64::from_be_bytes(start[..8].try_into().unwrap());
    let end_height = u64::from_be_bytes(end[..8].try_into().unwrap());
    assert!(start_height < end_height, "empty or reversed history range");
    (start, end)
}

fn main() {
    let mut image = [0; roll::IMAGE_BYTES];
    env::read_slice(&mut image);
    let (start, left_end) = child(&image);
    let (right_start, end) = child(&image);
    assert_eq!(left_end, right_start, "discontinuous history states");

    // The host compares this embedded ID with the independently provided ELF.
    let mut journal = [0; roll::JOURNAL_LEN];
    journal[..roll::MAGIC.len()].copy_from_slice(roll::MAGIC);
    journal[roll::MAGIC.len()..roll::CONTENT_OFFSET].copy_from_slice(&image);
    let split = roll::CONTENT_OFFSET + format::STATE_LEN;
    journal[roll::CONTENT_OFFSET..split].copy_from_slice(&start);
    journal[split..].copy_from_slice(&end);
    env::commit_slice(&journal);
}
