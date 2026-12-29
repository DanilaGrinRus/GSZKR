// SPDX-License-Identifier: MIT OR Apache-2.0
//! Extract only what was proven. The 224-byte states contain the *whole*
//! 112-byte M3 states, including the difficulty and continuation context.
use risc0_zkvm::guest::env;

pub fn project(
    source: [u32; 8], genesis: &[u8; 224], joint: &[u8; 488],
    image: &[u8; 32], floor: u64,
) -> [u8; 264] {
    assert_eq!(&joint[..8], b"G51JM01\0");
    for (word, bytes) in source.iter().zip(joint[8..40].chunks_exact(4)) {
        assert_eq!(&word.to_le_bytes(), bytes);
    }
    assert_eq!(&joint[40..264], genesis);
    let height = u64::from_be_bytes(joint[264..272].try_into().unwrap());
    assert!(height > 0 && height >= floor);
    env::verify(source, &joint[..]).unwrap();
    let mut out = [0; 264];
    out[..8].copy_from_slice(b"GRINR01\0");
    out[8..40].copy_from_slice(image);
    out[40..152].copy_from_slice(&joint[40..152]);
    out[152..].copy_from_slice(&joint[264..376]);
    out
}
