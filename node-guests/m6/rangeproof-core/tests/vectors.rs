//! The Rust rules against the Python model: every vector file is
//! `commitment proof` in hex, one pair per line; files named `*.bad.vector`
//! hold sets that must be refused.
use grin_rangeproof_core::verify_all;
use std::fs;

fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn read(path: &str) -> Vec<(Vec<u8>, Vec<u8>)> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| {
            let mut parts = line.split_whitespace();
            (hex(parts.next().unwrap()), hex(parts.next().unwrap()))
        })
        .collect()
}

fn check(pairs: &[(Vec<u8>, Vec<u8>)]) -> bool {
    let refs: Vec<(&[u8], &[u8])> = pairs.iter().map(|(c, p)| (&c[..], &p[..])).collect();
    verify_all(&refs)
}

#[test]
fn the_range_proof_of_the_mainnet_genesis_output() {
    let pairs = read("../../../M6-rangeproof-proof/vectors/genesis.vector");
    assert_eq!(pairs.len(), 1);
    assert!(check(&pairs));
    // three at once, and the same three with one bad one among them
    let three = vec![pairs[0].clone(), pairs[0].clone(), pairs[0].clone()];
    assert!(check(&three));
    // every changed byte is refused
    let (commitment, proof) = &pairs[0];
    for at in (0..proof.len()).step_by(7) {
        let mut bad = proof.clone();
        bad[at] ^= 1;
        assert!(!check(&[(commitment.clone(), bad.clone())]), "proof changed at byte {} was accepted", at);
        if at % 49 == 0 {
            let mut set = three.clone();
            set[1].1 = bad;
            assert!(!check(&set), "a set with a proof changed at byte {} was accepted", at);
        }
    }
    for at in 0..commitment.len() {
        let mut bad = commitment.clone();
        bad[at] ^= 1;
        assert!(!check(&[(bad, proof.clone())]), "commitment changed at byte {} was accepted", at);
    }
    assert!(!check(&[(commitment.clone(), proof[..674].to_vec())]));
    assert!(check(&[]));
}

#[test]
fn every_vector_file_agrees_with_the_model() {
    let mut seen = 0;
    for entry in fs::read_dir("../../../M6-rangeproof-proof/vectors").unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".vector") {
            continue;
        }
        let pairs = read(path.to_str().unwrap());
        assert_eq!(check(&pairs), !name.ends_with(".bad.vector"), "{}", name);
        seen += 1;
    }
    assert!(seen >= 1);
}

/// The chain-bound program against the model: `chain-*.input` with an
/// `.expected` journal must give exactly that journal; one without must be
/// refused.
#[test]
fn every_chain_input_agrees_with_the_model() {
    use grin_rangeproof_core::chain::{header_output_root, run_leaf, State, STATE};
    let (mut accepted, mut refused) = (0, 0);
    for entry in fs::read_dir("../../../M6-rangeproof-proof/vectors").unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if !name.starts_with("chain-") || !name.ends_with(".input") {
            continue;
        }
        let journal = run_leaf(&fs::read(&path).unwrap());
        match fs::read(path.with_extension("expected")) {
            Ok(expected) => {
                assert_eq!(journal.map(|j| j.to_vec()), Some(expected), "{}", name);
                accepted += 1;
            }
            Err(_) => {
                assert!(journal.is_none(), "{} was accepted", name);
                refused += 1;
            }
        }
    }
    assert!(accepted >= 10 && refused >= 12, "{} accepted, {} refused", accepted, refused);

    // The first batch of a walk starts at the empty state, and the genesis
    // output alone gives the two roots of the Mainnet genesis header.
    let journal = run_leaf(&fs::read("../../../M6-rangeproof-proof/vectors/chain-genesis.input").unwrap()).unwrap();
    assert_eq!(journal[8..8 + STATE], State::empty().committed());
    let end: [u8; STATE] = journal[8 + STATE..].try_into().unwrap();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{:02x}", b)).collect::<String>();
    assert_eq!(hex(&end[8..40]), "fa7566d275006c6c467876758f2bc87e4cebd2020ae9cf9f294c6217828d6872");
    assert_eq!(hex(&end[40..72]), "1b7fff259aee3edfb5867c4775e4e1717826b843cda6685e5140442ece7bfc2e");
    let _ = header_output_root(&end);
}
