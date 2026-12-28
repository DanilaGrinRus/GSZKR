//! `grin-history-verify <file>`: check a receipt container (`GRINGP1`) or a
//! point file (`GRINPT1`, receipt plus context) and print the authenticated
//! endpoint. Exit code 0 only if every check passes.

use std::{env, fs::File, io::Read, process::ExitCode};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A clock before 1970 refuses every point.
#[cfg(feature = "context")]
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    #[cfg(feature = "context")]
    if let [path, mode, depth] = args.as_slice() {
        if mode == "--follow" {
            let count = depth.to_str().and_then(|x| x.parse::<usize>().ok());
            return match count.filter(|n| (1..=100_000).contains(n)) {
                Some(n) => match follow(path, n) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(e) => { eprintln!("REJECTED: {e}"); ExitCode::FAILURE }
                },
                None => ExitCode::from(2),
            };
        }
    }
    let [path] = args.as_slice() else {
        eprintln!("usage: grin-history-verify <receipt.gsz | point.gspoint>");
        return ExitCode::from(2);
    };
    #[cfg(feature = "context")]
    let limit = grin_history_verify::context::MAX_POINT_BYTES as u64;
    #[cfg(not(feature = "context"))]
    let limit = grin_history_verify::MAX_CONTAINER_BYTES as u64;
    let mut bytes = Vec::new();
    if let Err(e) = File::open(path).and_then(|f| f.take(limit + 1).read_to_end(&mut bytes)) {
        eprintln!("cannot read {}: {e}", path.to_string_lossy());
        return ExitCode::from(2);
    }

    let (endpoint, kind) = if bytes.starts_with(b"GRINPT1\0") {
        #[cfg(feature = "context")]
        match grin_history_verify::context::VerifiedPoint::open_at(&bytes, now()) {
            Ok(point) => (point.endpoint().clone(), "point (receipt + context)"),
            Err(e) => {
                eprintln!("REJECTED: {e}");
                return ExitCode::FAILURE;
            }
        }
        #[cfg(not(feature = "context"))]
        {
            eprintln!("point files need the `context` feature");
            return ExitCode::from(2);
        }
    } else {
        match grin_history_verify::verify(&bytes) {
            Ok(endpoint) => (endpoint, "receipt only (context not checked)"),
            Err(e) => {
                eprintln!("REJECTED: {e}");
                return ExitCode::FAILURE;
            }
        }
    };

    println!("VALID {kind}");
    println!("image_id            {}", hex(&grin_history_verify::image_for_height(endpoint.height())));
    println!("height              {}", endpoint.height());
    println!("header_hash         {}", hex(&endpoint.header_hash()));
    println!("total_work          {}", endpoint.total_work());
    println!("header_mmr_root     {}", hex(&endpoint.header_root()));
    println!("context_commitment  {}", hex(&endpoint.context_commitment()));
    ExitCode::SUCCESS
}

/// Read exactly N u16-BE length-prefixed Grin headers. Never trust a peer's
/// advertised difficulty, timestamp or work. Each invocation opens the point.
#[cfg(feature = "context")]
fn follow(path: &std::ffi::OsStr, count: usize) -> Result<(), Box<dyn std::error::Error>> {
    use grin_history_verify::context::{MAX_POINT_BYTES, VerifiedPoint};
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX_POINT_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    let now = now();
    let mut point = VerifiedPoint::open_at(&bytes, now)?;
    let mut input = std::io::stdin().lock();
    let mut header = [0; fly_chain_headers::MAX_HEADER_LEN];
    for _ in 0..count {
        let mut len = [0; 2];
        input.read_exact(&mut len)?;
        let raw = header.get_mut(..u16::from_be_bytes(len) as usize).ok_or("header size")?;
        input.read_exact(raw)?;
        point.append(raw, now)?;
    }
    if input.read(&mut [0])? != 0 { return Err("trailing data".into()); }
    println!("VALID continuation {} {}", point.tip().height, point.tip().pow.total_difficulty.to_num());
    Ok(())
}
