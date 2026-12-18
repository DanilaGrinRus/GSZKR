//! The Rust rules against the journals computed by the Python model.
use grin_kernel_core::run;
use std::{fs, path::PathBuf};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../M5-kernel-proof/vectors")
}

#[test]
fn journals_equal_the_python_model() {
    let mut good = 0;
    for entry in fs::read_dir(folder()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if name.ends_with(".bad.input") || !name.ends_with(".input") {
            continue;
        }
        let expected = fs::read(path.with_extension("expected")).unwrap();
        let journal = run(&fs::read(&path).unwrap()).unwrap_or_else(|| panic!("{name}: refused"));
        assert_eq!(journal.as_slice(), expected.as_slice(), "{name}");
        good += 1;
    }
    assert!(good >= 3, "vectors are missing");
}

#[test]
fn bad_inputs_are_refused() {
    let mut bad = 0;
    for entry in fs::read_dir(folder()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if name.ends_with(".bad.input") {
            assert!(run(&fs::read(&path).unwrap()).is_none(), "{name}: accepted");
            bad += 1;
        }
    }
    assert!(bad >= 11, "negative vectors are missing");
}

#[test]
fn the_genesis_kernel_gives_the_genesis_kernel_root() {
    let journal = run(&fs::read(folder().join("genesis.input")).unwrap()).unwrap();
    let after = &journal[8 + 105..];
    assert_eq!(&after[..8], &1u64.to_be_bytes());
    let root: String = after[8..40].iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(root, "e8bb096a73cbe6e099968965f5342fc1702ee2802802902286dcf0f279e326bf");
}
