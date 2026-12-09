use anyhow::{bail, ensure, Context, Result};
use bincode::Options;
use risc0_zkvm::{InnerReceipt, Receipt};
use std::{fs, io::Read, path::Path, time::Instant};

const MAX_PROOF: usize = 2 * 1024 * 1024;
const MAX_ELF: usize = 4 * 1024 * 1024;
const JOURNAL_LEN: usize = 130;

fn read(path: &str, limit: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    fs::File::open(path)?.take(limit as u64 + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= limit, "oversize file");
    Ok(data)
}

fn image_id(hex: &str) -> Result<[u32; 8]> {
    let hex = hex.trim();
    ensure!(hex.len() == 64 && hex.is_ascii(), "bad image ID");
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)?;
    }
    Ok(std::array::from_fn(|i| {
        u32::from_le_bytes(bytes[4 * i..4 * (i + 1)].try_into().unwrap())
    }))
}

fn check_receipt(receipt: &Receipt, expected: &[u8], id: [u32; 8]) -> Result<()> {
    ensure!(matches!(receipt.inner, InnerReceipt::Succinct(_)), "expected real succinct receipt");
    ensure!(expected.len() == JOURNAL_LEN && expected.starts_with(b"GRINB01\0"), "bad journal schema");
    receipt.verify(id).context("receipt verification")?;
    ensure!(receipt.journal.bytes == expected, "journal mismatch");
    Ok(())
}

fn verify(id: &str, expected: &str, proof: &str) -> Result<()> {
    let id = image_id(&fs::read_to_string(id)?)?;
    let expected = read(expected, JOURNAL_LEN)?;
    let raw = read(proof, MAX_PROOF)?;
    let start = Instant::now();
    let proof: Receipt = bincode::DefaultOptions::new().with_fixint_encoding()
        .with_limit(MAX_PROOF as u64).reject_trailing_bytes().deserialize(&raw)?;
    check_receipt(&proof, &expected, id)?;
    println!("verify_ms={:.3} receipt_bytes={}", start.elapsed().as_secs_f64() * 1000.0, raw.len());
    Ok(())
}

#[cfg(feature = "producer")]
mod local {
    use super::*;
    use risc0_binfmt::{compute_image_id, ProgramBinary};
    use risc0_zkvm::{Executor, ExecutorEnv, ExternalProver, Prover, ProverOpts};

    pub fn pack(raw: &str, elf: &str) -> Result<()> {
        let raw = read(raw, MAX_ELF)?;
        let binary = ProgramBinary::new(&raw, risc0_zkos_v1compat::V1COMPAT_ELF).encode();
        let id = compute_image_id(&binary)?;
        fs::write(elf, binary)?;
        println!("{id}");
        Ok(())
    }

    pub fn run(elf: &str, input: &str, expected: &str, out: Option<&str>) -> Result<()> {
        let elf = read(elf, MAX_ELF)?;
        let input = read(input, 2 + 8 * 415)?;
        let expected = read(expected, JOURNAL_LEN)?;
        let server = std::env::var_os("RISC0_SERVER_PATH").unwrap_or_else(|| "r0vm".into());
        let prover = ExternalProver::new("local-r0vm", server);
        let env = ExecutorEnv::builder().segment_limit_po2(20).write_slice(&input).build()?;
        let start = Instant::now();
        if let Some(out) = out {
            let info = prover.prove_with_opts(env, &elf, &ProverOpts::succinct())?;
            let elapsed = start.elapsed();
            let id = image_id(&compute_image_id(&elf)?.to_string())?;
            check_receipt(&info.receipt, &expected, id)?;
            let bytes = bincode::serialize(&info.receipt)?;
            ensure!(bytes.len() <= MAX_PROOF, "oversize receipt");
            let directory = Path::new(out);
            fs::create_dir(directory)?;
            fs::write(directory.join("history.receipt"), &bytes)?;
            fs::write(directory.join("journal.bin"), &info.receipt.journal.bytes)?;
            println!(
                "prove_s={:.3} segments={} total_cycles={} user_cycles={} paging_cycles={} reserved_cycles={} receipt_bytes={} journal_bytes={}",
                elapsed.as_secs_f64(), info.stats.segments, info.stats.total_cycles, info.stats.user_cycles,
                info.stats.paging_cycles, info.stats.reserved_cycles, bytes.len(), expected.len()
            );
        } else {
            let info = prover.execute(env, &elf)?;
            ensure!(info.journal.bytes == expected, "execution journal mismatch");
            println!("execute_s={:.3}", start.elapsed().as_secs_f64());
        }
        Ok(())
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, id, expected, proof] if cmd == "verify" => verify(id, expected, proof),
        #[cfg(feature = "producer")]
        [cmd, raw, elf] if cmd == "pack" => local::pack(raw, elf),
        #[cfg(feature = "producer")]
        [cmd, elf, input, journal] if cmd == "execute" => local::run(elf, input, journal, None),
        #[cfg(feature = "producer")]
        [cmd, elf, input, journal, out] if cmd == "prove" => local::run(elf, input, journal, Some(out)),
        _ => bail!("use pack, execute, prove or verify; see README.ru.md"),
    }
}
