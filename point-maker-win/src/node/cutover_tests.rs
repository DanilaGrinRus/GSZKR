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
    LocalProver::new("cutover-tests").execute(b.build().unwrap(), elf)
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
    let header = succinct::decode(&h[284..end]).unwrap();
    let kernel = succinct::decode(&w[off+492..]).unwrap();
    for (file, correct, wrong) in [
        ("node/cut_header.elf", &header, &kernel),
        ("node/cut_kernel.elf", &kernel, &header),
    ] {
        let elf = bytes(file);
        let mut input = risc0_binfmt::compute_image_id(&elf).unwrap().as_bytes().to_vec();
        input.push(2);
        assert!(accepts(&elf, &input, Some(correct)));
        assert!(!accepts(&elf, &input, None));
        assert!(!accepts(&elf, &input, Some(wrong)));
        input[32] = 1;
        input.extend(&correct.journal.bytes);
        assert!(!accepts(&elf, &input, Some(correct)));
        input[32] = 0;
        assert!(!accepts(&elf, &input, Some(correct)));
    }
}

#[test]
fn manual_boundary_requires_exact_migrated_state() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = root.join("assets/node");
    let raw = fs::read(data.join("base.gsz")).unwrap();
    let (state, _) = History::open(&raw).unwrap();
    let join = fs::read(data.join("cut_header.elf")).unwrap();
    let point = data.join("base.gsz");
    assert!(boundary_receipt(&point,&state,&join).is_ok());
    assert!(boundary_receipt(&point,&History::genesis().unwrap(),&join).is_err());
    let old = root.join("assets/legacy/base.gsz");
    assert!(boundary_receipt(&old,&state,&join).is_err());
}
