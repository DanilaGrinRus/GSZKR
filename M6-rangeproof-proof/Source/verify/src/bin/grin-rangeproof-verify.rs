//! grin-rangeproof-verify <receipt container or point file> [<output_mmr_size> <output_root hex> <range_proof_root hex>]
use std::{env, fs, process::ExitCode, time::Instant};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..32).map(|i| u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()).collect();
    bytes?.try_into().ok()
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 1 && args.len() != 4 {
        eprintln!("usage: grin-rangeproof-verify <receipt container> [<output_mmr_size> <output_root> <range_proof_root>]");
        return ExitCode::from(2);
    }
    let bytes = match fs::read(&args[0]) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{}: {error}", args[0]);
            return ExitCode::from(2);
        }
    };
    let start = Instant::now();
    let result = if bytes.starts_with(b"GRINRPT1") {
        grin_rangeproof_verify::open_point(&bytes).map(|point| point.outputs)
    } else {
        grin_rangeproof_verify::verify(&bytes)
    };
    let outputs = match result {
        Ok(outputs) => outputs,
        Err(error) => {
            println!("INVALID: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("VALID range proof {}", if bytes.starts_with(b"GRINRPT1") { "point (receipt, output peaks, bitmap)" } else { "receipt" });
    println!("image_id          {}", hex(&grin_rangeproof_verify::JOIN_IMAGE));
    println!("leaves            {}", outputs.leaves());
    println!("unspent           {}", outputs.unspent());
    println!("output_mmr_size   {}", outputs.output_mmr_size());
    println!("output_root (v3+) {}", hex(&outputs.output_root()));
    println!("range_proof_root  {}", hex(&outputs.range_proof_root()));
    println!("verify_ms         {:.1}", start.elapsed().as_secs_f64() * 1000.0);
    if args.len() == 4 {
        let (Ok(size), Some(output_root), Some(proof_root)) = (args[1].parse::<u64>(), unhex(&args[2]), unhex(&args[3]))
        else {
            eprintln!("the header fields are a number and two hashes of 64 hex digits");
            return ExitCode::from(2);
        };
        if !outputs.matches_header(size, &output_root, &proof_root) {
            println!("NOT THE STATE OF THAT HEADER");
            return ExitCode::FAILURE;
        }
        println!("matches the header fields given");
    }
    ExitCode::SUCCESS
}
