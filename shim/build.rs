// The points this build is made with are part of the program: the history
// point `../points/history.gsz` (required) and, if it is there, a kernel
// point `../points/kernels.gskpoint` for the same endpoint and a range proof
// point `../points/rangeproofs.gsrpt` (M6: the receipt with its output peaks and bitmap). A wallet built
// from this crate takes its points from here and from nowhere else.
use std::env;
use std::fs;
use std::path::Path;

fn main() {
	let points = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../points");
	let history = points.join("history.gsz");
	let kernels = points.join("kernels.gskpoint");
	let range_proofs = points.join("rangeproofs.gsrpt");
	println!("cargo:rerun-if-changed={}", history.display());
	println!("cargo:rerun-if-changed={}", kernels.display());
	println!("cargo:rerun-if-changed={}", range_proofs.display());
	if !history.exists() {
		panic!("no history point at {}", history.display());
	}
	let mut code = format!(
		"/// The history point this build was made with.\npub const HISTORY_POINT: &[u8] = include_bytes!({:?});\n",
		history.canonicalize().unwrap()
	);
	code.push_str("/// The kernel point this build was made with, if any.\n");
	if kernels.exists() {
		code.push_str(&format!(
			"pub const KERNEL_POINT: Option<&[u8]> = Some(include_bytes!({:?}));\n",
			kernels.canonicalize().unwrap()
		));
	} else {
		code.push_str("pub const KERNEL_POINT: Option<&[u8]> = None;\n");
	}
	code.push_str("/// The range proof receipt this build was made with, if any.\n");
	if range_proofs.exists() {
		code.push_str(&format!(
			"pub const RANGEPROOF_POINT: Option<&[u8]> = Some(include_bytes!({:?}));\n",
			range_proofs.canonicalize().unwrap()
		));
	} else {
		code.push_str("pub const RANGEPROOF_POINT: Option<&[u8]> = None;\n");
	}
	fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("points.rs"), code).unwrap();
}
