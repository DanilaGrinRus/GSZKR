//! Pack, execute and prove the kernel program with a local r0vm.
//!
//!   kprove pack <guest binary> <packed program>            prints the image ID
//!   kprove execute <program> <input> <expected journal>    no proof; prints cycles
//!   kprove prove <program> <input> <expected journal> <new folder>
//!   kprove join <join program> <leaf program> <left journal> <left receipt>
//!               <right journal> <right receipt> <expected journal> <new folder>
//!   kprove verify <program> <journal> <receipt>             on the CPU; prints the time
//!
//! r0vm 3.1.0 is taken from RISC0_SERVER_PATH. In every mode the journal must
//! equal the expected one, which the Python model computed.
use anyhow::{bail, ensure, Context, Result};
use risc0_binfmt::{compute_image_id, ProgramBinary};
use risc0_zkvm::{Executor, ExecutorEnv, ExternalProver, InnerReceipt, Prover, ProverOpts, Receipt};
use std::{fs, path::Path, time::Instant};

const KERNEL: usize = 114;

fn count(input: &[u8]) -> Result<usize> {
    ensure!(input.len() > 11, "short input");
    let kernels = usize::from(u16::from_be_bytes([input[0], input[1]]));
    ensure!(input.len() == 11 + 32 * usize::from(input[10]) + 33 + kernels * KERNEL, "input length");
    Ok(kernels)
}

fn pack(raw: &str, out: &str) -> Result<()> {
    let binary = ProgramBinary::new(&fs::read(raw)?, risc0_zkos_v1compat::V1COMPAT_ELF).encode();
    let id = compute_image_id(&binary)?;
    fs::write(out, binary)?;
    println!("{id}");
    Ok(())
}

fn run(program: &str, input: &str, expected: &str, out: Option<&str>) -> Result<()> {
    let program = fs::read(program)?;
    let input = fs::read(input)?;
    let expected = fs::read(expected)?;
    let kernels = count(&input)?;
    let server = std::env::var_os("RISC0_SERVER_PATH").unwrap_or_else(|| "r0vm".into());
    let prover = ExternalProver::new("local-r0vm", server);
    let env = ExecutorEnv::builder().segment_limit_po2(20).write_slice(&input).build()?;
    let start = Instant::now();
    let Some(out) = out else {
        let info = prover.execute(env, &program)?;
        ensure!(info.journal.bytes == expected, "the program's journal differs from the expected one");
        let cycles = info.cycles();
        println!(
            "execute_s={:.3} kernels={kernels} segments={} user_cycles={cycles} cycles_per_kernel={}",
            start.elapsed().as_secs_f64(),
            info.segments.len(),
            cycles / kernels as u64
        );
        return Ok(());
    };
    let info = prover.prove_with_opts(env, &program, &ProverOpts::succinct())?;
    let elapsed = start.elapsed().as_secs_f64();
    ensure!(matches!(info.receipt.inner, InnerReceipt::Succinct(_)), "expected a succinct receipt");
    info.receipt.verify(compute_image_id(&program)?).context("receipt verification")?;
    ensure!(info.receipt.journal.bytes == expected, "the receipt's journal differs from the expected one");
    let bytes = bincode::serialize(&info.receipt)?;
    let folder = Path::new(out);
    fs::create_dir(folder)?;
    fs::write(folder.join("kernels.receipt"), &bytes)?;
    fs::write(folder.join("journal.bin"), &info.receipt.journal.bytes)?;
    println!(
        "prove_s={elapsed:.3} kernels={kernels} seconds_per_kernel={:.4} segments={} total_cycles={} user_cycles={} \
         paging_cycles={} reserved_cycles={} cycles_per_kernel={} receipt_bytes={}",
        elapsed / kernels as f64,
        info.stats.segments,
        info.stats.total_cycles,
        info.stats.user_cycles,
        info.stats.paging_cycles,
        info.stats.reserved_cycles,
        info.stats.user_cycles / kernels as u64,
        bytes.len()
    );
    Ok(())
}

/// A receipt from a file, checked against the program it must come from and the journal it must carry.
mod succinct;

fn receipt_bytes(path: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    const LIMIT: u64 = 2 << 20;
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT, "receipt too large");
    Ok(bytes)
}

fn load(path: &str, journal: &[u8], program: &[u8]) -> Result<Receipt> {
    let receipt: Receipt = succinct::decode(&receipt_bytes(path)?).map_err(anyhow::Error::msg)?;
    ensure!(matches!(receipt.inner, InnerReceipt::Succinct(_)), "expected a succinct receipt");
    receipt.verify(compute_image_id(program)?).context("receipt verification")?;
    ensure!(receipt.journal.bytes == journal, "the receipt carries another journal");
    Ok(receipt)
}

fn join(args: &[&str]) -> Result<()> {
    let [join, leaf, left_journal, left_receipt, right_journal, right_receipt, expected, out] = args else {
        bail!("join takes two programs, two journal and receipt pairs, the expected journal and a new folder");
    };
    let (join, leaf) = (fs::read(join)?, fs::read(leaf)?);
    let image = compute_image_id(&join)?;
    let mut input = image.as_bytes().to_vec();
    let mut builder = ExecutorEnv::builder();
    for (journal, receipt) in [(left_journal, left_receipt), (right_journal, right_receipt)] {
        let journal = fs::read(journal)?;
        let branch = journal.starts_with(b"GRINKR1\0");
        builder.add_assumption(load(receipt, &journal, if branch { &join } else { &leaf })?);
        input.push(u8::from(branch));
        input.extend_from_slice(&journal);
    }
    let expected = fs::read(expected)?;
    ensure!(expected.len() == 250 && expected[8..40] == *image.as_bytes(), "the expected journal names another program");
    let env = builder.segment_limit_po2(20).write_slice(&input).build()?;
    let server = std::env::var_os("RISC0_SERVER_PATH").unwrap_or_else(|| "r0vm".into());
    let start = Instant::now();
    let info = ExternalProver::new("local-r0vm", server).prove_with_opts(env, &join, &ProverOpts::succinct())?;
    let elapsed = start.elapsed().as_secs_f64();
    ensure!(matches!(info.receipt.inner, InnerReceipt::Succinct(_)), "expected a succinct receipt");
    info.receipt.verify(image).context("receipt verification")?;
    ensure!(info.receipt.journal.bytes == expected, "the receipt's journal differs from the expected one");
    let bytes = bincode::serialize(&info.receipt)?;
    let folder = Path::new(out);
    fs::create_dir(folder)?;
    fs::write(folder.join("kernels.receipt"), &bytes)?;
    fs::write(folder.join("journal.bin"), &info.receipt.journal.bytes)?;
    println!(
        "join_s={elapsed:.3} segments={} total_cycles={} user_cycles={} receipt_bytes={}",
        info.stats.segments, info.stats.total_cycles, info.stats.user_cycles, bytes.len()
    );
    Ok(())
}

fn verify(program: &str, journal: &str, receipt: &str) -> Result<()> {
    let (program, journal) = (fs::read(program)?, fs::read(journal)?);
    let raw = receipt_bytes(receipt)?;
    let start = Instant::now();
    let receipt: Receipt = succinct::decode(&raw).map_err(anyhow::Error::msg)?;
    ensure!(matches!(receipt.inner, InnerReceipt::Succinct(_)), "expected a succinct receipt");
    receipt.verify(compute_image_id(&program)?).context("receipt verification")?;
    ensure!(receipt.journal.bytes == journal, "the receipt carries another journal");
    println!("verify_ms={:.3} receipt_bytes={}", start.elapsed().as_secs_f64() * 1000.0, raw.len());
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["pack", raw, out] => pack(raw, out),
        ["execute", program, input, expected] => run(program, input, expected, None),
        ["prove", program, input, expected, out] => run(program, input, expected, Some(out)),
        ["join", rest @ ..] => join(rest),
        ["verify", program, journal, receipt] => verify(program, journal, receipt),
        _ => bail!("use pack, execute, prove, join or verify; see the top of Source/host/src/main.rs"),
    }
}
