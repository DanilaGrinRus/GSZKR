// SPDX-License-Identifier: Apache-2.0
mod history;
mod peers;
use anyhow::{ensure, Context, Result};
use bincode::Options;
use history::*;
use risc0_zkvm::{ExecutorEnv, InnerReceipt, Prover, ProverOpts, Receipt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use std::{
    env,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

static START: OnceLock<Instant> = OnceLock::new();
fn event(name: &str, mut fields: Value) {
    fields["event"] = json!(name);
    fields["ms"] = json!(START.get().unwrap().elapsed().as_millis());
    println!("{fields}");
    let _ = std::io::stdout().flush();
}
fn sha(v: &[u8]) -> String {
    hex::encode(Sha256::digest(v))
}
fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let mut v = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut v)?;
    ensure!(v.len() <= limit, "oversized file");
    Ok(v)
}
fn data(root: &Path, name: &str, expected: &str) -> Result<Vec<u8>> {
    let v = read(&root.join("data").join(name), 3 * 1024 * 1024)?;
    ensure!(sha(&v) == expected, "asset checksum: {name}");
    Ok(v)
}
fn verify_m4(tools: &Path, path: &Path, state: &History) -> Result<()> {
    let mut cmd = Command::new(tools.join(format!("verify{}", env::consts::EXE_SUFFIX)));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd.arg(path).output()?;
    let text = String::from_utf8(out.stdout)?;
    let field = |n: &str| {
        text.lines()
            .find_map(|line| {
                line.split_once(' ')
                    .filter(|(k, _)| *k == n)
                    .map(|(_, v)| v.trim())
            })
            .unwrap_or("")
    };
    ensure!(
        out.status.success()
            && field("VALID") == "point (receipt + context)"
            && field("image_id") == IMAGE
            && field("height") == state.height().to_string()
            && field("total_work") == state.work().to_string()
            && field("header_hash") == hex::encode(id(state.tip()))
            && field("header_mmr_root") == hex::encode(state.mmr()),
        "M4 verification failed"
    );
    Ok(())
}
fn check(receipt: &Receipt, expected: &[u8], elf: &[u8]) -> Result<()> {
    ensure!(
        matches!(receipt.inner, InnerReceipt::Succinct(_)) && receipt.journal.bytes == expected,
        "unexpected proof"
    );
    receipt.verify(risc0_binfmt::compute_image_id(elf)?)?;
    Ok(())
}
fn load_proof(raw: &[u8], j: &[u8], elf: &[u8]) -> Result<Receipt> {
    let r = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(2 * 1024 * 1024)
        .reject_trailing_bytes()
        .deserialize(raw)?;
    check(&r, j, elf)?;
    Ok(r)
}
fn prove(
    prover: &dyn Prover,
    elf: &[u8],
    input: &[u8],
    expected: &[u8],
    assumptions: Vec<Receipt>,
) -> Result<Receipt> {
    let mut build = ExecutorEnv::builder();
    build
        .segment_limit_po2(20)
        .session_limit(Some(2 * 1024 * 1024 * 1024))
        .write_slice(input);
    for proof in assumptions {
        build.add_assumption(proof);
    }
    let info = prover.prove_with_opts(build.build()?, elf, &ProverOpts::succinct())?;
    check(&info.receipt, expected, elf)?;
    Ok(info.receipt)
}
fn run(stage: &mut &'static str) -> Result<()> {
    macro_rules! step {
        ($name:literal,$v:expr) => {{
            *stage = $name;
            event($name, $v);
        }};
    }
    step!(
        "environment",
        json!({"os":env::consts::OS,"arch":env::consts::ARCH})
    );
    let args: Vec<_> = env::args().skip(1).collect();
    let [n, device, mode] = &args[..] else {
        anyhow::bail!("count, device and source required")
    };
    let count: usize = n.parse()?;
    let scratch = mode == "genesis";
    let anchor = if scratch {
        Some(
            ANCHORS
                .iter()
                .find(|(h, _)| *h == count)
                .context("target height")?
                .1,
        )
    } else {
        ensure!(
            matches!(mode.as_str(), "bundled" | "custom") && (1..=64).contains(&count),
            "extension size"
        );
        None
    };
    let exe = env::current_exe()?;
    let tools = exe.parent().context("runtime folder")?;
    let root = tools.parent().context("application folder")?;
    ensure!(matches!(device.as_str(), "cuda" | "cpu"), "device");
    #[cfg(windows)]
    let prover = {
        ensure!(
            cfg!(feature = "cuda") == (device == "cuda"),
            "device mismatch"
        );
        risc0_zkvm::LocalProver::new("windows")
    };
    #[cfg(target_os = "linux")]
    let prover = risc0_zkvm::ExternalProver::new("linux", tools.join(format!("r0vm-{device}")));
    step!(
        "device",
        json!({"device":device,"count":count,"source":"peers","prover":"RISC Zero 3.1.0"})
    );
    step!("checking", json!({}));
    let batch = data(
        root,
        "batch.elf",
        "c1b91cdc63dfe5bc7a4996203ea7d6147303801a9066d6838680c65a672b4fed",
    )?;
    let join = data(
        root,
        "join.elf",
        "fd34beb683b2a38b3a91bda49ec575dca0a69b545d9c34b47bed1b05ae73760b",
    )?;
    ensure!(
        hex::encode(risc0_binfmt::compute_image_id(&join)?.as_bytes()) == IMAGE,
        "history program ID"
    );
    ensure!(
        hex::encode(risc0_binfmt::compute_image_id(&batch)?.as_bytes())
            == "0cd51b0b486a33b4cb633b157b92838f1bfa2bb0f3a33d6efb1bea4503755639",
        "batch program ID"
    );
    let mut children = vec![];
    let (mut state, digest) = if scratch {
        (History::genesis()?, sha(GENESIS))
    } else {
        let path = if mode == "bundled" {
            root.join("data/GrinSight-Mainnet-4134220.gsz")
        } else {
            PathBuf::from("input.gsz")
        };
        let v = read(&path, 3 * 1024 * 1024)?;
        if mode == "bundled" {
            ensure!(
                sha(&v) == "5ddc808eaef69753f9ee217b7cf71b142451db938dc7b9f39fedd4fbb8f1c7dc",
                "sample checksum"
            );
        }
        let (state, raw) = History::open(&v)?;
        verify_m4(tools, &path, &state)?;
        children.push(load_proof(raw, &state.journal(), &join)?);
        (state, sha(&v))
    };
    let h = state.height();
    let target = h + count as u64;
    step!(
        "base",
        json!({"height":h,"hash":hex::encode(id(state.tip())),"sha256":digest,"target":target,"mode":mode})
    );
    step!(
        "fetch",
        json!({"first":h+1,"last":target,"source":"Grin Mainnet P2P"})
    );
    let t = Instant::now();
    let download = peers::fetch(&state, count, anchor)?;
    let fresh = download.headers;
    let mut raw = Vec::new();
    for h in &fresh {
        wire(h, &mut raw);
    }
    let tip = hex::encode(id(fresh.last().context("empty download")?));
    ensure!(
        fresh.len() == count && anchor.is_none_or(|v| tip == v),
        "unexpected range"
    );
    step!(
        "headers",
        json!({"first":h+1,"last":target,"sha256":sha(&raw),"hash":tip,"count":count,"bytes":raw.len(),"peer":download.peer.to_string(),"traffic":download.transfer,"source":"Grin Mainnet P2P","fetch_ms":t.elapsed().as_millis()})
    );
    let begin = Instant::now();
    let parts = if scratch { 2 } else { 1 };
    for (idx, frames) in fresh.chunks_exact(count / parts).enumerate() {
        let first = state.height() + 1;
        let (input, journal) = state.batch(frames)?;
        let last = state.height();
        step!(
            "batch",
            json!({"part":idx+1,"parts":parts,"first":first,"last":last})
        );
        let leaf = prove(&prover, &batch, &input, &journal, vec![])?;
        event(
            "leaf_done",
            json!({"part":idx+1,"first":first,"last":last,"receipt_sha256":sha(&bincode::serialize(&leaf)?)}),
        );
        children.push(leaf);
    }
    step!("join", json!({"leaf_ms":begin.elapsed().as_millis()}));
    ensure!(
        children.len() == 2 && state.height() == target && hex::encode(id(state.tip())) == tip,
        "endpoint"
    );
    let mut input = hex::decode(IMAGE)?;
    let mut previous = &INITIAL[..];
    for c in &children {
        let j = &c.journal.bytes;
        let branch = j.starts_with(b"GRINR01\0");
        let start = if branch { 40 } else { 8 };
        ensure!(&j[start..start + 112] == previous, "broken join");
        previous = &j[start + 112..];
        input.push(u8::from(branch));
        input.extend(j);
    }
    ensure!(previous == state.summary(), "final state mismatch");
    let r = prove(&prover, &join, &input, &state.journal(), children)?;
    let proof_ms = begin.elapsed().as_millis();
    step!("verify", json!({"proof_ms":proof_ms}));
    let result = state.pack(&bincode::serialize(&r)?);
    let (parsed, proof) = History::open(&result)?;
    load_proof(proof, &parsed.journal(), &join)?;
    let path = Path::new("result.gspoint");
    File::create_new(path)?.write_all(&result)?;
    verify_m4(tools, path, &state)?;
    step!(
        "result",
        json!({"height":target,"hash":tip,"root":hex::encode(state.mmr()),"sha256":sha(&result),"size":result.len(),"proof_ms":proof_ms,"image":IMAGE})
    );
    Ok(())
}
fn main() {
    START.set(Instant::now()).unwrap();
    let mut stage = "environment";
    if let Err(e) = run(&mut stage) {
        event(
            "failure",
            json!({"stage":stage,"detail":format!("{e:#}").chars().take(500).collect::<String>()}),
        );
        std::process::exit(1);
    }
}
