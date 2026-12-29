// SPDX-License-Identifier: Apache-2.0
mod history;
mod kernels;
mod peers;
mod node;
use anyhow::{ensure, Context, Result};
use grin_kernel_verify::succinct;
use history::*;
use risc0_zkvm::{ExecutorEnv, InnerReceipt, Prover, ProverOpts, Receipt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{atomic::{AtomicU32, Ordering::Relaxed}, OnceLock};
use std::{
    env,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

static SEGMENT_PO2: AtomicU32 = AtomicU32::new(20);
static UI:OnceLock<bool>=OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();
fn event(name: &str, mut fields: Value) {
    fields["event"] = json!(name);
    node::journal::line(&fields);
    if node::panel::LINES.load(Relaxed) {
        node::panel::line(name, &fields);
        return;
    }
    if let Some(&ru)=UI.get(){
        if let Some(msg)=node::status::line(name,&fields,ru){
            println!("{name}\t{}",msg.replace(['\t','\n','\r']," "));
            let _=std::io::stdout().flush();
        }
        return;
    }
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
fn verify_m4_bytes(tools: &Path, headers: &[u8], state: &History) -> Result<()> {
    independent_check(tools, headers, state, "--stdin", state.image())
}
fn independent_check(tools:&Path,headers:&[u8],state:&History,mode:&str,image:&str)->Result<()> {
    use std::process::Stdio;
    let mut cmd = Command::new(tools.join(format!("verify{}", env::consts::EXE_SUFFIX)));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let sent = child.stdin.take().context("M4 stdin")?.write_all(headers);
    let out = child.wait_with_output()?;
    sent?;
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
            && field("image_id") == image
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
    succinct::verify(receipt, risc0_binfmt::compute_image_id(elf)?).map_err(anyhow::Error::msg)
}
fn load_proof(raw: &[u8], j: &[u8], elf: &[u8]) -> Result<Receipt> {
    let r = succinct::decode(raw).map_err(anyhow::Error::msg)?;
    check(&r, j, elf)?;
    Ok(r)
}
/// `GSZKR_FAR` names a script that has one proof made on another computer. It
/// gets a folder with the job and leaves `receipt` in it, which is checked here
/// like any other.
fn far(script: &std::ffi::OsStr, elf: &[u8], input: &[u8], expected: &[u8], assumptions: &[Receipt]) -> Result<Receipt> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = env::temp_dir().join(format!("gszkr-far-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
    std::fs::create_dir(&dir)?;
    std::fs::write(dir.join("elf"), elf)?;
    std::fs::write(dir.join("input"), input)?;
    std::fs::write(dir.join("expected"), expected)?;
    for (i, a) in assumptions.iter().enumerate() {
        std::fs::write(dir.join(format!("assumption-{i}")), bincode::serialize(a)?)?;
    }
    let begun = Instant::now();
    let done = Command::new(script).arg(&dir).status()?;
    ensure!(done.success(), "the other computer made no proof");
    let receipt = load_proof(&read(&dir.join("receipt"), 1 << 24)?, expected, elf)?;
    event("proved", json!({"far":true,"took_ms":begun.elapsed().as_millis() as u64}));
    std::fs::remove_dir_all(&dir)?;
    Ok(receipt)
}
/// The other side: `--far DIR R0VM PO2` makes the proof of a job.
fn far_side(args: &[String]) -> Result<()> {
    let [dir, r0vm, po2] = args else { anyhow::bail!("--far DIR R0VM PO2") };
    let dir = Path::new(dir);
    let get = |n: &str| read(&dir.join(n), 1 << 28);
    let mut assumptions = vec![];
    while dir.join(format!("assumption-{}", assumptions.len())).exists() {
        assumptions.push(succinct::decode(&get(&format!("assumption-{}", assumptions.len()))?).map_err(anyhow::Error::msg)?);
    }
    SEGMENT_PO2.store(po2.parse()?, Relaxed);
    let prover = risc0_zkvm::ExternalProver::new("far", r0vm);
    let receipt = prove(&prover, &get("elf")?, &get("input")?, &get("expected")?, assumptions)?;
    std::fs::write(dir.join("receipt.new"), bincode::serialize(&receipt)?)?;
    std::fs::rename(dir.join("receipt.new"), dir.join("receipt"))?;
    Ok(())
}
fn prove(
    prover: &dyn Prover,
    elf: &[u8],
    input: &[u8],
    expected: &[u8],
    assumptions: Vec<Receipt>,
) -> Result<Receipt> {
    if let Some(script) = env::var_os("GSZKR_FAR") {
        return far(&script, elf, input, expected, &assumptions);
    }
    let mut build = ExecutorEnv::builder();
    build
        .segment_limit_po2(SEGMENT_PO2.load(Relaxed))
        .session_limit(Some(2 * 1024 * 1024 * 1024))
        .write_slice(input);
    for proof in assumptions {
        build.add_assumption(proof);
    }
    let begun = Instant::now();
    let limit = node::journal::Limit::start();
    let done = prover.prove_with_opts(build.build()?, elf, &ProverOpts::succinct());
    let late = limit.finish();
    let info = done.inspect_err(|_| node::journal::prover_failed()).map_err(|e| match late {
        Some(minutes) => e.context(format!("the prover did not finish in {minutes} minutes and was stopped")),
        None => e,
    })?;
    let (s, ms) = (&info.stats, begun.elapsed().as_millis() as u64);
    node::journal::proved(s.segments as u64, s.total_cycles, ms);
    event("proved", json!({"took_ms":ms,"segments":s.segments,"cycles":s.total_cycles,"paging_cycles":s.paging_cycles}));
    check(&info.receipt, expected, elf)?;
    Ok(info.receipt)
}
fn run(stage: &mut &'static str) -> Result<()> {
    let mut args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--far") {
        *stage = "far";
        return far_side(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "--node") {
        *stage = "node";
        // Keep headroom for Windows and the display on 12 GiB CUDA cards.
        // This affects proving memory, never the guest IDs or verifier.
        #[cfg(all(windows,feature="cuda"))]
        SEGMENT_PO2.store(19, Relaxed);
        if args.get(1).is_some_and(|s|s=="gui-ru" || s=="gui-en"){
            let _=UI.set(args.remove(1)=="gui-ru");
        }
        return node::run(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "--tip") {
        *stage = "tip";
        peers::tip()?;
        return Ok(());
    }
    let Some(raw) = args.first().and_then(|v| v.strip_prefix("--height=")) else {
        return step_run(stage, &args);
    };
    *stage = "target";
    ensure!(
        args.len() == 4 && args[3] == "headers+kernels",
        "height requires combined mode"
    );
    let goal = raw.parse::<u64>()?;
    let mut height = match args[2].as_str() {
        "genesis" => 0,
        "bundled" => kernels::BASE,
        "custom" => History::open(&read(Path::new("input.gsz"), 3 * 1024 * 1024)?)?
            .0
            .height(),
        _ => anyhow::bail!("invalid base"),
    };
    ensure!(
        goal >= 62 && goal > height,
        "target must exceed the starting height and be at least 62"
    );
    ensure!(goal <= peers::tip()?, "target above reported Mainnet tip");
    event(
        "plan",
        json!({"height":height,"target":goal,"mode":args[2]}),
    );
    let mut resume = None;
    let mut slot = 0;
    loop {
        let count = (goal - height).min(64);
        args[0] = count.to_string();
        step_run(stage, &args)?;
        height += count;
        if height == goal {
            return Ok(());
        }
        *stage = "checkpoint";
        // Alternate slots. A stopped write leaves the previous verified pair intact.
        if resume.is_none() {
            let out = PathBuf::from(env::var_os("GSZKR_OUTPUT").context("output path")?);
            ensure!(out.is_absolute(), "absolute output path required");
            std::fs::create_dir_all(&out)?;
            let job = env::current_dir()?;
            let folder = out.join(format!(
                "GSZKR-resume-{}",
                job.file_name().context("job")?.to_string_lossy()
            ));
            std::fs::create_dir(&folder)?;
            resume = Some(folder);
        }
        let dir = resume.as_ref().unwrap();
        for (ext, name) in [("gskpoint", "input.gskpoint"), ("gspoint", "input.gsz")] {
            let src = format!("result.{ext}");
            let bytes = read(Path::new(&src), 3 * 1024 * 1024)?;
            let tmp = dir.join(format!("next.{ext}"));
            let mut f = File::create_new(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            drop(f);
            ensure!(read(&tmp, 3 * 1024 * 1024)? == bytes, "checkpoint copy");
            std::fs::rename(tmp, dir.join(format!("resume-{slot}.{ext}")))?;
            std::fs::rename(src, name)?;
        }
        event(
            "checkpoint",
            json!({"height":height,"target":goal,"folder":dir.file_name().unwrap().to_string_lossy(),"file":format!("resume-{slot}.gspoint")}),
        );
        slot ^= 1;
        args[2] = "custom".into();
    }
}
fn boundary_receipt(raw: &[u8], state: &History, join: &[u8]) -> Result<Receipt> {
    ensure!(state.height() == CUTOVER, "wrong transition height");
    let (fixed, proof) = History::open(raw)?;
    ensure!(fixed.journal() == state.journal(), "different cutover state");
    load_proof(proof, &state.journal(), join)
}

fn step_run(stage: &mut &'static str, args: &[String]) -> Result<()> {
    macro_rules! step {
        ($name:literal,$v:expr) => {{
            *stage = $name;
            event($name, $v);
        }};
    }
    step!(
        "environment",
        json!({"version":env!("CARGO_PKG_VERSION").replace("-T","T"),"os":env::consts::OS,"arch":env::consts::ARCH})
    );
    if args.first().is_some_and(|s| s == "--audit-kernels") {
        *stage = "audit";
        ensure!(
            (2..=3).contains(&args.len()),
            "kernel point and optional history point required"
        );
        let exe = env::current_exe()?;
        return kernels::audit(
            exe.parent().and_then(Path::parent).context("app folder")?,
            Path::new(&args[1]),
            args.get(2).map(Path::new),
        );
    }
    let scope = args.get(3).map(String::as_str).unwrap_or("headers");
    ensure!(
        args.len() <= 4 && matches!(scope, "headers" | "kernels" | "headers+kernels"),
        "scope"
    );
    let only = scope == "kernels";
    let with_k = scope != "headers";
    let [n, device, mode, ..] = args else {
        anyhow::bail!("count, device and source required")
    };
    let count: usize = n.parse()?;
    let scratch = mode == "genesis";
    let anchor = if scratch && with_k && (62..=64).contains(&count) {
        ANCHORS.iter().find(|(h, _)| *h == count).map(|(_, a)| *a)
    } else if scratch && only && (1..=2).contains(&count) {
        None
    } else if scratch {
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
    #[cfg(not(windows))]
    let prover = risc0_zkvm::ExternalProver::new("linux", tools.join(format!("r0vm-{device}")));
    step!(
        "device",
        json!({"device":device,"count":count,"source":"peers","prover":"RISC Zero 3.2.0"})
    );
    step!("checking", json!({}));
    let modern = mode == "custom" && !only
        && History::open(&read(Path::new("input.gsz"), 3 * 1024 * 1024)?)?.0.height() >= CUTOVER;
    let (mut batch, mut join, mut image) = if modern {
        let p = node::header_programs(root)?;
        (p.0, p.1, IMAGE)
    } else {
        let batch = data(
            root,
            "batch.elf",
            "020d69ba6f42608a8a0aab890bc98e14f8f176ca1bc3df33d9f7b6abe815af00",
        )?;
        let join = data(
            root,
            "join.elf",
            "1ca78a5530929fd543746aa6ea71cee86bc0cef48ae87562435386f7a421cc35",
        )?;
        ensure!(
            hex::encode(risc0_binfmt::compute_image_id(&join)?.as_bytes()) == DEMO_IMAGE,
            "history program ID"
        );
        ensure!(
            hex::encode(risc0_binfmt::compute_image_id(&batch)?.as_bytes())
                == "2525f12298b6c43e8d99cf646ed9e4d14ebdb25f3be04a3a8a5eb6716125301c",
            "batch program ID"
        );
        (batch, join, DEMO_IMAGE)
    };
    let mut children = vec![];
    let (mut state, digest) = if scratch {
        (History::genesis()?, sha(GENESIS))
    } else if only {
        let p = if mode == "custom" {
            PathBuf::from("input.gskpoint")
        } else {
            root.join("data/base62.gskpoint")
        };
        let bytes = read(&p, 3 * 1024 * 1024)?;
        let k = grin_kernel_verify::open_point(&bytes)?;
        let n = k.kernels.kernels();
        ensure!(
            mode == "custom" || n == kernels::BASE + 1,
            "kernel starting height"
        );
        let state = kernels::recover(root, n, k.kernels.root())?;
        (state, sha(&bytes))
    } else {
        let path = if mode == "bundled" && with_k {
            root.join("data/base62.gspoint")
        } else if mode == "bundled" {
            root.join("data/GrinSight-Mainnet-4134220.gsz")
        } else {
            PathBuf::from("input.gsz")
        };
        let v = read(&path, 3 * 1024 * 1024)?;
        if mode == "bundled" && with_k {
            ensure!(
                sha(&v) == "538f0b1b53755abe95ee9bab874cb9f02962c78805c2b7a7efceb4421ce70f09",
                "checkpoint checksum"
            );
        } else if mode == "bundled" {
            ensure!(
                sha(&v) == "5ddc808eaef69753f9ee217b7cf71b142451db938dc7b9f39fedd4fbb8f1c7dc",
                "sample checksum"
            );
        }
        let (state, raw) = History::open(&v)?;
        verify_m4_bytes(tools, &v, &state)?;
        children.push(load_proof(raw, &state.journal(), &join)?);
        (state, sha(&v))
    };
    let h = state.height();
    let target = h.checked_add(count as u64).context("target overflow")?;
    let crossing = h < CUTOVER && target >= CUTOVER;
    if with_k && mode == "custom" {
        kernels::audit(
            root,
            Path::new("input.gskpoint"),
            if only {
                None
            } else {
                Some(Path::new("input.gsz"))
            },
        )?;
    }
    let reference = if with_k && h <= kernels::EARLY {
        let r = kernels::reference(root)?;
        ensure!(
            r[h as usize] == state.tip(),
            "base outside Mainnet reference"
        );
        Some(r)
    } else {
        None
    };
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
    if let Some(r) = reference.as_ref() {
        ensure!(
            fresh[..(target.min(kernels::EARLY) - h) as usize]
                == r[h as usize + 1..target.min(kernels::EARLY) as usize + 1],
            "peer differs from Mainnet reference"
        );
    }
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
    let base = state.tip().to_vec();
    let material = if with_k {
        *stage = "archive";
        Some(kernels::collect(root, &state, &fresh)?)
    } else {
        None
    };
    if only {
        *stage = "kernels";
        let k = kernels::make(
            root,
            &prover,
            material.as_ref().unwrap(),
            &base,
            fresh.last().unwrap(),
            false,
        )?;
        event("result", k);
        return Ok(());
    }
    let begin = Instant::now();
    let parts = if scratch { 2 } else { 1 };
    for idx in 0..parts {
        let frames = &fresh[idx * count / parts..(idx + 1) * count / parts];
        let first = state.height() + 1;
        let last = first + frames.len() as u64 - 1;
        step!(
            "batch",
            json!({"part":idx+1,"parts":parts,"first":first,"last":last})
        );
        // A historical manual run may straddle H. Prove the bounded prefix
        // from the already verified input. The migrated receipt can replace
        // that prefix only when its entire authenticated state agrees.
        let mut remaining = frames;
        if crossing {
            ensure!(parts == 1 && children.len() == 1, "pre-cutover parent");
            (batch, join) = node::header_programs(root)?;
            image = IMAGE;
            let (prefix, suffix) = frames.split_at((CUTOVER - h) as usize);
            let (input, expected) = state.batch(prefix)?;
            prove(&prover, &batch, &input, &expected, vec![])?;
            let checkpoint = node::cutover_header(tools, &root.join("data/node/base"))?;
            let migrated = boundary_receipt(&checkpoint, &state, &join)?;
            children.clear();
            remaining = suffix;
            if !remaining.is_empty() {
                children.push(migrated);
            } else {
                event("leaf_done", json!({"part":1,"first":first,"last":last,
                    "receipt_sha256":sha(&bincode::serialize(&migrated)?),"cutover":CUTOVER}));
                children.push(migrated);
                continue;
            }
        }
        let (input, journal) = state.batch(remaining)?;
        let leaf = prove(&prover, &batch, &input, &journal, vec![])?;
        event(
            "leaf_done",
            json!({"part":idx+1,"first":first,"last":last,"receipt_sha256":sha(&bincode::serialize(&leaf)?)}),
        );
        children.push(leaf);
    }
    step!("join", json!({"leaf_ms":begin.elapsed().as_millis()}));
    ensure!(
        children.len() == (if crossing && target == CUTOVER { 1 } else { 2 })
            && state.height() == target && hex::encode(id(state.tip())) == tip,
        "endpoint"
    );
    let mut input = hex::decode(image)?;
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
    let r = if crossing && target == CUTOVER {
        children.pop().context("cutover receipt")?
    } else {
        prove(&prover, &join, &input, &state.journal(), children)?
    };
    let proof_ms = begin.elapsed().as_millis();
    step!("verify", json!({"proof_ms":proof_ms}));
    let result = state.pack(&bincode::serialize(&r)?);
    let (parsed, proof) = History::open(&result)?;
    load_proof(proof, &parsed.journal(), &join)?;
    let path = Path::new("result.gspoint");
    File::create_new(path)?.write_all(&result)?;
    verify_m4_bytes(tools, &result, &state)?;
    if let Some(raw) = material {
        *stage = "kernels";
        kernels::make(root, &prover, &raw, &base, state.tip(), true)?;
        kernels::audit(root, Path::new("result.gskpoint"), Some(path))?;
    }
    step!(
        "result",
        json!({"height":target,"hash":tip,"root":hex::encode(state.mmr()),"sha256":sha(&result),"size":result.len(),"proof_ms":proof_ms,"image":image})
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
