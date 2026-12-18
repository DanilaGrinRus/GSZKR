//! grin-kernel-verify <kernel point file or receipt container>
use std::{env, fs, io::Read, process::ExitCode, time::Instant};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn main() -> ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: grin-kernel-verify <kernel point file or receipt container>");
        return ExitCode::from(2);
    };
    let bytes = match fs::File::open(&path).and_then(|file| {
        let mut bytes = Vec::new();
        file.take(grin_kernel_verify::node::MAX_POINT_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    }) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{path}: {error}");
            return ExitCode::from(2);
        }
    };
    let start = Instant::now();
    use grin_kernel_verify::{self as original, node};
    let point = bytes.starts_with(b"GRINKPT1");
    let kind = if point { "point (receipt + peaks)" } else { "receipt" };
    let off = if point { 28 } else { 16 };
    // Dispatch only between the two compiled pins. Never retry on failed verification.
    let (image, result) = if bytes.get(off..off+32) == Some(&node::JOIN_IMAGE) {
        let r = if point { node::open_point(&bytes).map(|p| p.kernels) } else { node::verify(&bytes) };
        (node::JOIN_IMAGE, r.map(|k| (k.kernels(),k.root(),k.sum())).map_err(|e|e.to_string()))
    } else {
        let r = if point { original::open_point(&bytes).map(|p| p.kernels) } else { original::verify(&bytes) };
        (original::JOIN_IMAGE, r.map(|k| (k.kernels(),k.root(),k.sum())).map_err(|e|e.to_string()))
    };
    match result {
        Ok(kernels) => {
            println!("VALID kernel {kind}");
            println!("image_id   {}", hex(&image));
            println!("kernels    {}", kernels.0);
            println!("mmr_root   {}", hex(&kernels.1));
            println!("excess_sum {}", hex(&kernels.2));
            println!("verify_ms  {:.1}", start.elapsed().as_secs_f64() * 1000.0);
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("INVALID: {error}");
            ExitCode::FAILURE
        }
    }
}
