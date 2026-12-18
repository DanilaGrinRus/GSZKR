//! Pack, execute and prove the range proof program with a local r0vm.
//!
//!   rprove pack <guest binary> <packed program>            prints the image ID
//!   rprove execute <program> <input> <expected journal>    no proof; prints cycles
//!   rprove prove <program> <input> <expected journal> <new folder>
//!   rprove join <join program> <leaf program> <left journal> <left receipt>
//!               <right journal> <right receipt> <expected journal> <new folder>
//!   rprove verify <program> <journal> <receipt>             on the CPU; prints the time
//!
//! <program> is the measuring program (rangeproof_batch: input `count u16 |
//! pairs`) or the leaf program (rangeproof_leaf: input `length u32 | state |
//! items`); which one is told from the expected journal.
//!
//! r0vm 3.1.0 is taken from RISC0_SERVER_PATH. In every mode the journal must
//! equal the expected one, which the Python model computed.
use anyhow::{bail, ensure, Context, Result};
use risc0_binfmt::{compute_image_id, ProgramBinary};
use risc0_zkvm::{Executor, ExecutorEnv, ExternalProver, InnerReceipt, Prover, ProverOpts, Receipt};
use std::{fs, path::Path, time::Instant};

const PAIR: usize = 33 + 675;

/// Range proofs an input holds, told from the journal it must give.
fn count(input: &[u8], expected: &[u8]) -> Result<usize> {
    if expected.starts_with(b"GRINRP1\0") {
        // leaf program: unspent outputs after minus before (state: ... | unspent u64 at 104 | ...)
        ensure!(expected.len() == 8 + 2 * 144, "length of a leaf journal");
        let unspent = |state: &[u8]| u64::from_be_bytes(state[104..112].try_into().unwrap());
        return Ok((unspent(&expected[152..]) - unspent(&expected[8..152])).max(1) as usize);
    }
    ensure!(input.len() > 2, "short input");
    let proofs = usize::from(u16::from_be_bytes([input[0], input[1]]));
    ensure!(input.len() == 2 + proofs * PAIR, "input length");
    Ok(proofs)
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
    let proofs = count(&input, &expected)?;
    let server = std::env::var_os("RISC0_SERVER_PATH").unwrap_or_else(|| "r0vm".into());
    let prover = ExternalProver::new("local-r0vm", server);
    let env = ExecutorEnv::builder().segment_limit_po2(20).write_slice(&input).build()?;
    let start = Instant::now();
    let Some(out) = out else {
        let info = prover.execute(env, &program)?;
        ensure!(info.journal.bytes == expected, "the program's journal differs from the expected one");
        let cycles = info.cycles();
        println!(
            "execute_s={:.3} proofs={proofs} segments={} user_cycles={cycles} cycles_per_proof={}",
            start.elapsed().as_secs_f64(),
            info.segments.len(),
            cycles / proofs as u64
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
    fs::write(folder.join("rangeproofs.receipt"), &bytes)?;
    fs::write(folder.join("journal.bin"), &info.receipt.journal.bytes)?;
    println!(
        "prove_s={elapsed:.3} proofs={proofs} seconds_per_proof={:.4} segments={} total_cycles={} user_cycles={} \
         paging_cycles={} reserved_cycles={} cycles_per_proof={} receipt_bytes={}",
        elapsed / proofs as f64,
        info.stats.segments,
        info.stats.total_cycles,
        info.stats.user_cycles,
        info.stats.paging_cycles,
        info.stats.reserved_cycles,
        info.stats.user_cycles / proofs as u64,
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
        let branch = journal.starts_with(b"GRINRR1\0");
        builder.add_assumption(load(receipt, &journal, if branch { &join } else { &leaf })?);
        input.push(u8::from(branch));
        input.extend_from_slice(&journal);
    }
    let expected = fs::read(expected)?;
    ensure!(
        expected.len() == 8 + 32 + 2 * 144 && expected[8..40] == *image.as_bytes(),
        "the expected journal names another program"
    );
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
    fs::write(folder.join("rangeproofs.receipt"), &bytes)?;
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["pack", raw, out] => pack(raw, out),
        ["execute", program, input, expected] => run(program, input, expected, None),
        ["prove", program, input, expected, out] => run(program, input, expected, Some(out)),
        ["join", ref rest @ ..] => join(rest),
        ["verify", program, journal, receipt] => verify(program, journal, receipt),
        _ => bail!("usage: rprove pack|execute|prove|join|verify ... (see the top of main.rs)"),
    }
}
