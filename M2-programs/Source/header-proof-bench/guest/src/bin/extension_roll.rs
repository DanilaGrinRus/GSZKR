#![no_main]

#[path = "../extension_format.rs"]
mod format;
#[path = "../roll_format.rs"]
mod roll;

use risc0_zkvm::guest::env;

const LEGACY_IMAGE: [u32; 8] = include!(env!("BENCH_MIGRATION_ID_RS"));
const BATCH_IMAGE: [u32; 8] = include!(env!("BENCH_CHILD_ID_RS"));
const ANCHOR: &[u8; format::STATE_LEN] = include_bytes!(env!("BENCH_ANCHOR_STATE"));

risc0_zkvm::guest::entry!(main);

fn main() {
    let mut mode = [0u8];
    let mut image = [0; roll::IMAGE_BYTES];
    env::read_slice(&mut mode);
    env::read_slice(&mut image);

    let mut end = [0; format::STATE_LEN];
    match mode[0] {
        0 => {
            let mut legacy = [0; format::JOURNAL_LEN];
            env::read_slice(&mut legacy);
            env::verify(LEGACY_IMAGE, &legacy).unwrap();
            assert_eq!(format::start(&legacy), ANCHOR, "wrong release anchor");
            end.copy_from_slice(format::end(&legacy));
        }
        1 => {
            let mut parent = [0; roll::JOURNAL_LEN];
            let mut next = [0; format::JOURNAL_LEN];
            env::read_slice(&mut parent);
            env::read_slice(&mut next);

            assert_eq!(&parent[..roll::MAGIC.len()], roll::MAGIC);
            assert_eq!(&parent[roll::MAGIC.len()..roll::CONTENT_OFFSET], &image, "parent image mismatch");
            let words: [u32; 8] = core::array::from_fn(|index| {
                u32::from_le_bytes(image[4 * index..4 * index + 4].try_into().unwrap())
            });
            env::verify(words, &parent).unwrap();
            env::verify(BATCH_IMAGE, &next).unwrap();
            let (start, boundary) = parent[roll::CONTENT_OFFSET..].split_at(format::STATE_LEN);
            assert_eq!(start, ANCHOR, "wrong release anchor");
            assert_eq!(boundary, format::start(&next), "discontinuous checkpoints");
            end.copy_from_slice(format::end(&next));
        }
        _ => panic!("unsupported rolling operation"),
    }

    // The external verifier binds this claim to the independently known ImageID.
    let mut journal = [0; roll::JOURNAL_LEN];
    journal[..roll::MAGIC.len()].copy_from_slice(roll::MAGIC);
    journal[roll::MAGIC.len()..roll::CONTENT_OFFSET].copy_from_slice(&image);
    journal[roll::CONTENT_OFFSET..roll::CONTENT_OFFSET + format::STATE_LEN].copy_from_slice(ANCHOR);
    journal[roll::CONTENT_OFFSET + format::STATE_LEN..].copy_from_slice(&end);
    env::commit_slice(&journal);
}
