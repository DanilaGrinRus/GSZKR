//! grin-kernel-verify <kernel point file or receipt container>
use std::{env, fs, process::ExitCode, time::Instant};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn main() -> ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: grin-kernel-verify <kernel point file or receipt container>");
        return ExitCode::from(2);
    };
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{path}: {error}");
            return ExitCode::from(2);
        }
    };
    let start = Instant::now();
    let (kind, result) = if bytes.starts_with(b"GRINKPT1") {
        ("point (receipt + peaks)", grin_kernel_verify::open_point(&bytes).map(|point| point.kernels))
    } else {
        ("receipt", grin_kernel_verify::verify(&bytes))
    };
    match result {
        Ok(kernels) => {
            println!("VALID kernel {kind}");
            println!("image_id   {}", hex(&grin_kernel_verify::JOIN_IMAGE));
            println!("kernels    {}", kernels.kernels());
            println!("mmr_root   {}", hex(&kernels.root()));
            println!("excess_sum {}", hex(&kernels.sum()));
            println!("verify_ms  {:.1}", start.elapsed().as_secs_f64() * 1000.0);
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("INVALID: {error}");
            ExitCode::FAILURE
        }
    }
}
