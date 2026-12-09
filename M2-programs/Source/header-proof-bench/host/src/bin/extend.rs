use anyhow::{bail, ensure, Context, Result};
use bincode::Options;
use risc0_binfmt::compute_image_id;
use risc0_zkvm::{Executor, ExecutorEnv, ExternalProver, InnerReceipt, Prover, ProverOpts, Receipt};
use std::{fs, io::Read, path::Path, time::Instant};

#[path = "../../../guest/src/roll_format.rs"]
mod roll;

const JOURNAL_LEN: usize = 232;
const MAX_RECEIPT: usize = 2 * 1024 * 1024;
const MAX_ELF: usize = 4 * 1024 * 1024;
const MAX_INPUT: usize = 4 + 32 * 32 + (1_024 + 62) * 578;
const MAX_SESSION_CYCLES: u64 = 2 * 1024 * 1024 * 1024;
const HISTORY_GENESIS: &[u8; 112] = include_bytes!("../../../guest/src/history-genesis-state.bin");

fn read(path: &str, max: usize) -> Result<Vec<u8>> {
    let mut contents = Vec::new();
    fs::File::open(path)
        .with_context(|| format!("open {path}"))?
        .take(max as u64 + 1)
        .read_to_end(&mut contents)?;
    ensure!(contents.len() <= max, "oversized input {path}");
    Ok(contents)
}

fn journal(path: &str) -> Result<Vec<u8>> {
    let contents = read(path, roll::JOURNAL_LEN)?;
    ensure!(
        (contents.len() == JOURNAL_LEN && contents.starts_with(b"GRINX01\0"))
            || (contents.len() == roll::JOURNAL_LEN && contents.starts_with(roll::MAGIC)),
        "invalid journal {path}"
    );
    Ok(contents)
}

fn verify(receipt: &Receipt, expected: &[u8], elf: &[u8]) -> Result<()> {
    ensure!(matches!(receipt.inner, InnerReceipt::Succinct(_)), "expected succinct receipt");
    let image = compute_image_id(elf)?;
    receipt.verify(image).context("receipt verification")?;
    ensure!(receipt.journal.bytes == expected, "journal mismatch");
    if expected.starts_with(roll::MAGIC) {
        ensure!(
            &expected[roll::MAGIC.len()..roll::CONTENT_OFFSET] == image.as_bytes(),
            "journal image ID does not match the verified program"
        );
    }
    Ok(())
}

fn load(path: &str, expected: &[u8], elf: &[u8]) -> Result<Receipt> {
    let bytes = read(path, MAX_RECEIPT)?;
    let receipt = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_RECEIPT as u64)
        .reject_trailing_bytes()
        .deserialize(&bytes)?;
    verify(&receipt, expected, elf)?;
    Ok(receipt)
}

fn prover() -> Result<ExternalProver> {
    let server = std::env::var_os("RISC0_SERVER_PATH").context("RISC0_SERVER_PATH required")?;
    Ok(ExternalProver::new("cuda-r0vm", server))
}

fn run(
    elf: &[u8],
    input: &[u8],
    expected: &[u8],
    assumptions: Vec<Receipt>,
    output: Option<&str>,
) -> Result<()> {
    let prover = prover()?;
    let mut builder = ExecutorEnv::builder();
    builder.segment_limit_po2(20).session_limit(Some(MAX_SESSION_CYCLES)).write_slice(input);
    for receipt in assumptions {
        builder.add_assumption(receipt);
    }
    let env = builder.build()?;
    let start = Instant::now();
    if let Some(output) = output {
        let info = prover.prove_with_opts(env, elf, &ProverOpts::succinct())?;
        let seconds = start.elapsed().as_secs_f64();
        verify(&info.receipt, expected, elf)?;
        let bytes = bincode::serialize(&info.receipt)?;
        ensure!(bytes.len() <= MAX_RECEIPT, "oversized receipt");
        let directory = Path::new(output);
        fs::create_dir(directory)?;
        fs::write(directory.join("history.receipt"), &bytes)?;
        fs::write(directory.join("journal.bin"), expected)?;
        println!(
            "prove_s={seconds:.3} segments={} user_cycles={} total_cycles={} receipt_bytes={}",
            info.stats.segments, info.stats.user_cycles, info.stats.total_cycles, bytes.len()
        );
    } else {
        let info = prover.execute(env, elf)?;
        ensure!(info.journal.bytes == expected, "execution journal mismatch");
        println!("execute_s={:.3} total_cycles={}", start.elapsed().as_secs_f64(), info.cycles());
    }
    Ok(())
}

fn compose(join_elf: &str, parent_elf: &str, batch_elf: &str, args: &[String]) -> Result<()> {
    let [a_journal, a_receipt, b_journal, b_receipt, expected, output] = args else {
        bail!("expected two journal/receipt pairs, an expected journal and an output directory");
    };
    let first = journal(a_journal)?;
    let second = journal(b_journal)?;
    let proofs = vec![
        load(a_receipt, &first, &read(parent_elf, MAX_ELF)?)?,
        load(b_receipt, &second, &read(batch_elf, MAX_ELF)?)?,
    ];
    run(
        &read(join_elf, MAX_ELF)?,
        &[first, second].concat(),
        &journal(expected)?,
        proofs,
        Some(output),
    )
}

fn roll_input(mode: u8, image: &[u8], journals: &[&[u8]]) -> Vec<u8> {
    let mut input = vec![mode];
    input.extend_from_slice(image);
    for journal in journals {
        input.extend_from_slice(journal);
    }
    input
}

fn roll_import(
    elf: &str, legacy: &str, parent: &str, receipt: &str, expected: &str, out: &str,
) -> Result<()> {
    let elf = read(elf, MAX_ELF)?;
    let parent = journal(parent)?;
    let proof = load(receipt, &parent, &read(legacy, MAX_ELF)?)?;
    let image = compute_image_id(&elf)?;
    let input = roll_input(0, image.as_bytes(), &[&parent]);
    run(&elf, &input, &journal(expected)?, vec![proof], Some(out))
}

fn roll_extend(elf: &str, batch: &str, args: &[String]) -> Result<()> {
    let [a_journal, a_receipt, b_journal, b_receipt, expected, output] = args else {
        bail!("expected the rolling parent, a batch and the expected rolling journal");
    };
    let elf = read(elf, MAX_ELF)?;
    let first = journal(a_journal)?;
    let second = journal(b_journal)?;
    let proofs = vec![
        load(a_receipt, &first, &elf)?,
        load(b_receipt, &second, &read(batch, MAX_ELF)?)?,
    ];
    let image = compute_image_id(&elf)?;
    let input = roll_input(1, image.as_bytes(), &[&first, &second]);
    run(&elf, &input, &journal(expected)?, proofs, Some(output))
}

fn history_join(elf: &str, batch: &str, args: &[String]) -> Result<()> {
    let [left_journal, left_receipt, right_journal, right_receipt, expected, output] = args else {
        bail!("expected two history journal/receipt pairs, the combined journal and an output directory");
    };
    let branch_elf = read(elf, MAX_ELF)?;
    let leaf_elf = read(batch, MAX_ELF)?;
    let image = compute_image_id(&branch_elf)?;
    let mut input = image.as_bytes().to_vec();
    let mut proofs = Vec::with_capacity(2);
    for (journal_path, receipt_path) in [(left_journal, left_receipt), (right_journal, right_receipt)] {
        let claim = journal(journal_path)?;
        let branch = claim.starts_with(roll::MAGIC);
        let child_elf = if branch { &branch_elf } else { &leaf_elf };
        proofs.push(load(receipt_path, &claim, child_elf)?);
        input.push(u8::from(branch));
        input.extend_from_slice(&claim);
    }
    let expected = journal(expected)?;
    ensure!(expected.starts_with(roll::MAGIC), "expected a recursive history journal");
    run(&branch_elf, &input, &expected, proofs, Some(output))
}

fn history_verify(elf: &str, expected: &str, proof: &str, height: &str) -> Result<()> {
    let target: u64 = height.parse().context("invalid target height")?;
    ensure!(target > 0, "expected a height after genesis");
    let expected = journal(expected)?;
    ensure!(expected.starts_with(roll::MAGIC), "expected a recursive history journal");
    let split = roll::CONTENT_OFFSET + HISTORY_GENESIS.len();
    ensure!(&expected[roll::CONTENT_OFFSET..split] == HISTORY_GENESIS, "history does not start at Mainnet genesis");
    ensure!(&expected[split..split + 8] == target.to_be_bytes(), "wrong final height");
    load(proof, &expected, &read(elf, MAX_ELF)?)?;
    println!("Mainnet header history verified from genesis to {target}");
    Ok(())
}

fn test_roll_id(elf: &str, legacy: &str, parent: &str, receipt: &str) -> Result<()> {
    let elf = read(elf, MAX_ELF)?;
    let parent = journal(parent)?;
    let proof = load(receipt, &parent, &read(legacy, MAX_ELF)?)?;
    let actual = compute_image_id(&elf)?;
    let mut different = actual.as_bytes().to_vec();
    different[0] ^= 1;
    let input = roll_input(0, &different, &[&parent]);
    let env = ExecutorEnv::builder()
        .segment_limit_po2(20)
        .write_slice(&input)
        .add_assumption(proof)
        .build()?;
    let info = prover()?.prove_with_opts(env, &elf, &ProverOpts::succinct())?;
    info.receipt.verify(actual)?;
    let expected = [roll::MAGIC.as_slice(), &different, &parent[8..]].concat();
    ensure!(info.receipt.journal.bytes == expected, "test did not produce the planned journal");
    let error = verify(&info.receipt, &expected, &elf)
        .err()
        .context("verifier accepted the wrong embedded image ID")?;
    ensure!(error.to_string() == "journal image ID does not match the verified program", "{error}");
    println!("embedded image ID mismatch rejected");
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, elf, input, expected, rest @ ..] if cmd == "batch" && rest.len() <= 1 => {
            run(
                &read(elf, MAX_ELF)?, &read(input, MAX_INPUT)?, &journal(expected)?,
                Vec::new(), rest.first().map(String::as_str),
            )
        }
        [cmd, join, batch, paths @ ..] if cmd == "join" => compose(join, batch, batch, paths),
        [cmd, join, parent, batch, paths @ ..] if cmd == "join-from" => {
            compose(join, parent, batch, paths)
        }
        [cmd, elf, legacy, parent, receipt, expected, out] if cmd == "roll-import" => {
            roll_import(elf, legacy, parent, receipt, expected, out)
        }
        [cmd, elf, batch, paths @ ..] if cmd == "roll-extend" => roll_extend(elf, batch, paths),
        [cmd, elf, legacy, parent, receipt] if cmd == "test-roll-id" => {
            test_roll_id(elf, legacy, parent, receipt)
        }
        [cmd, elf, batch, paths @ ..] if cmd == "history-join" => history_join(elf, batch, paths),
        [cmd, elf, expected, proof, height] if cmd == "verify-history" => {
            history_verify(elf, expected, proof, height)
        }
        [cmd, elf, expected, proof] if cmd == "verify" => {
            let expected = journal(expected)?;
            let elf = read(elf, MAX_ELF)?;
            let start = Instant::now();
            load(proof, &expected, &elf)?;
            println!("verify_ms={:.3}", start.elapsed().as_secs_f64() * 1000.0);
            Ok(())
        }
        _ => bail!("expected batch, join, join-from, roll-import, roll-extend, test-roll-id, history-join, verify-history or verify"),
    }
}
