//! Digest words that are not reduced field elements used to abort the process
//! inside RISC Zero (issue #4). They have to be an ordinary refusal.
#[test]
#[ignore = "the shipped example was proved with RISC Zero 3.1.0; the shared decoder is tested in M4-verifier"]
fn words_outside_the_field_are_refused_without_a_panic() {
    let point = include_bytes!("../../../demo/kernels-demo-49.gskpoint");
    grin_kernel_verify::open_point(point).expect("the shipped example");
    let end = 12 + u32::from_be_bytes(point[8..12].try_into().unwrap()) as usize;
    for at in end - 700..end - 3 {
        let mut bad = point.to_vec();
        bad[at..at + 4].fill(0xff);
        assert!(grin_kernel_verify::open_point(&bad).is_err(), "bytes at {at}");
    }
}
