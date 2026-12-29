// SPDX-License-Identifier: Apache-2.0
// Exercise the shipped zkVM programs directly, outside the importer's SHA pins.
use super::*;
use risc0_zkvm::{Executor, ExitCode, LocalProver};

fn accepts(elf: &[u8], input: &[u8], assumption: Option<&Receipt>) -> bool {
    let mut b = ExecutorEnv::builder();
    b.write_slice(input);
    if let Some(r) = assumption {
        b.add_assumption(r.clone());
    }
    LocalProver::new("cutover-tests")
        .execute(b.build().unwrap(), elf)
        .is_ok_and(|s| s.exit_code == ExitCode::Halted(0) && !s.journal.bytes.is_empty())
}

#[test]
fn cutover_guest_requires_the_specific_proven_statement() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let bytes = |name: &str| fs::read(root.join(name)).unwrap();
    let h = bytes("legacy/base.gsz");
    let w = bytes("legacy/base.gsk51");
    let end = 12 + u32::from_be_bytes(h[8..12].try_into().unwrap()) as usize;
    let off = 16 + u32::from_be_bytes(w[8..12].try_into().unwrap()) as usize;
    // With the original image as well, 3.1 seals are not 3.2 proofs.
    for (file, raw, journal) in [
        ("node/cut_header.elf", &h[284..end], &h[20..284]),
        ("node/cut_kernel.elf", &w[off + 492..], &w[off..off + 488]),
    ] {
        let old_id: [u8; 32] = journal[8..40].try_into().unwrap();
        let old = succinct::decode(raw).unwrap();
        assert!(old.verify(old_id).is_err());
        let elf = bytes(file);
        let mut input = risc0_binfmt::compute_image_id(&elf)
            .unwrap()
            .as_bytes()
            .to_vec();
        input.push(2);
        assert!(!accepts(&elf, &input, None));
        input.extend(journal);
        assert!(!accepts(&elf, &input, None));
        input[32] = 3;
        assert!(!accepts(&elf, &input, None));
        input[32] = 0;
        assert!(!accepts(&elf, &input, None));
    }
}

#[test]
fn header_boundary_requires_a_fresh_point() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = root.join("assets/node");
    let raw = fs::read(data.join("base.gsz")).unwrap();
    assert!(History::open(&raw).is_err());
    let join = fs::read(data.join("cut_header.elf")).unwrap();
    assert!(boundary_receipt(&raw, &History::genesis().unwrap(), &join).is_err());
}
