// SPDX-License-Identifier: Apache-2.0
use risc0_zkvm::guest::env;
pub fn read<const N: usize>() -> [u8; N] {
    let mut buf = [0; N];
    env::read_slice(&mut buf);
    buf
}
pub fn verify(id: &[u8; 32], j: &[u8]) {
    let words =
        core::array::from_fn(|i| u32::from_le_bytes(id[4 * i..4 * i + 4].try_into().unwrap()));
    env::verify(words, j).unwrap();
}
pub fn num(b: &[u8]) -> u64 {
    u64::from_be_bytes(b[..8].try_into().unwrap())
}
pub fn pair<const N: usize>(
    id: &[u8; 32],
    tag: &[u8; 8],
    leaf: &[u8; 32],
    leaf_tag: &[u8; 8],
) -> ([u8; N], [u8; N]) {
    let mut prefix = Vec::new();
    let image = match read::<1>()[0] {
        0 => {
            assert_eq!(&read::<8>(), leaf_tag);
            prefix.extend(leaf_tag);
            leaf
        }
        1 => {
            assert_eq!(&read::<8>(), tag);
            assert_eq!(&read::<32>(), id);
            prefix.extend(tag);
            prefix.extend(id);
            id
        }
        _ => panic!("receipt kind"),
    };
    let a = read::<N>();
    let b = read::<N>();
    assert!(num(&a) < num(&b));
    prefix.extend(a);
    prefix.extend(b);
    verify(image, &prefix);
    (a, b)
}
