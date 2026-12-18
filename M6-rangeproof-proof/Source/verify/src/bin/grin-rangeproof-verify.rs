//! grin-rangeproof-verify <receipt container or point file> [<output_mmr_size> <output_root hex> <range_proof_root hex>]
use std::{env, fs, io::Read, process::ExitCode, time::Instant};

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
    let bytes = match fs::File::open(&args[0]).and_then(|file| {
        let mut bytes = Vec::new();
        file.take(grin_rangeproof_verify::node::MAX_POINT_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    }) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{}: {error}", args[0]);
            return ExitCode::from(2);
        }
    };
    let start = Instant::now();
    use grin_rangeproof_verify::{self as original, node};
    let transition = bytes.starts_with(b"GRINRPT2") || bytes.starts_with(b"GRINRC2\0");
    let point = bytes.starts_with(b"GRINRPT1") || bytes.starts_with(b"GRINRPT2");
    let off = if point { 28 } else { 16 };
    if bytes.len() > node::MAX_POINT_BYTES { return ExitCode::FAILURE; }
    let (image, result) = if transition || bytes.get(off..off+32) == Some(&node::JOIN_IMAGE) {
        let image = if transition { node::TRANSITION_IMAGE } else { node::JOIN_IMAGE };
        let r = if point { node::open_point(&bytes).map(|p| p.outputs().clone()) } else { node::verify(&bytes,transition) };
        (image,r.map(|o| (o.leaves(),o.unspent(),o.output_mmr_size(),o.output_root(),o.range_proof_root())).map_err(|e| e.to_string()))
    } else {
        let r = if point { original::open_point(&bytes).map(|p| p.outputs) } else { original::verify(&bytes) };
        (original::JOIN_IMAGE,r.map(|o| (o.leaves(),o.unspent(),o.output_mmr_size(),o.output_root(),o.range_proof_root())).map_err(|e| e.to_string()))
    };
    let outputs = match result {
        Ok(outputs) => outputs,
        Err(error) => {
            println!("INVALID: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("VALID range proof {}", if point { "point (receipt, output peaks, bitmap)" } else { "receipt" });
    println!("image_id          {}", hex(&image));
    println!("leaves            {}", outputs.0);
    println!("unspent           {}", outputs.1);
    println!("output_mmr_size   {}", outputs.2);
    println!("output_root (v3+) {}", hex(&outputs.3));
    println!("range_proof_root  {}", hex(&outputs.4));
    println!("verify_ms         {:.1}", start.elapsed().as_secs_f64() * 1000.0);
    if args.len() == 4 {
        let (Ok(size), Some(output_root), Some(proof_root)) = (args[1].parse::<u64>(), unhex(&args[2]), unhex(&args[3]))
        else {
            eprintln!("the header fields are a number and two hashes of 64 hex digits");
            return ExitCode::from(2);
        };
        if (outputs.2,outputs.3,outputs.4) != (size,output_root,proof_root) {
            println!("NOT THE STATE OF THAT HEADER");
            return ExitCode::FAILURE;
        }
        println!("matches the header fields given");
    }
    ExitCode::SUCCESS
}
