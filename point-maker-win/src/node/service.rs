// SPDX-License-Identifier: Apache-2.0
use super::*;
use proof::{HistorySet, Programs};
use std::time::Duration;
const DELTA_LIMIT: usize = 512 * 1024 * 1024;

/// Blocks that can never become a point, however often they are tried: their
/// headers commit to outputs or range proofs that are not valid. A failed
/// prover is another matter, it may work the next time.
#[derive(Debug)]
struct Rejected(String);
impl std::fmt::Display for Rejected {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "these blocks cannot be proved: {}", self.0)
    }
}
impl std::error::Error for Rejected {}

/// The program itself refused its input, or the host could not prepare it.
/// The input is public and always the same for these blocks.
pub(super) fn permanent(e: &anyhow::Error) -> bool {
    e.downcast_ref::<ranges::BadLeaf>().is_some()
        || e.chain().any(|c| c.to_string().contains("Guest panicked"))
}

/// Hashes of the headers at which a chain was rejected, one per line.
struct Refused(PathBuf);
impl Refused {
    fn check(&self, header: &[u8]) -> Result<()> {
        let hash = hex::encode(id(header));
        let known = fs::read_to_string(&self.0).unwrap_or_default();
        ensure!(
            !known.lines().any(|line| line == hash),
            "a peer offers the chain with the rejected block {hash}"
        );
        Ok(())
    }
    /// Remember the chain and set its finished steps aside, so that the next
    /// attempt starts from fresh blocks and not from the same dead end.
    fn add(&self, dir: &Path, header: &[u8]) -> Result<()> {
        let mut known = fs::read_to_string(&self.0).unwrap_or_default();
        known.push_str(&hex::encode(id(header)));
        known.push('\n');
        save(&self.0, known.as_bytes())?;
        let work = dir.join("work");
        if work.try_exists()? {
            let mut n = 1;
            while dir.join(format!("rejected-work-{n}")).try_exists()? {
                n += 1;
            }
            fs::rename(&work, dir.join(format!("rejected-work-{n}")))?;
        }
        match fs::remove_file(dir.join("pending")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}
pub(super) fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let partial = path.with_extension(format!("part-{}", std::process::id()));
    let mut file = File::create(&partial)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(partial, path)?;
    Ok(())
}
fn stem(dir: &Path, height: u64) -> PathBuf {
    dir.join(format!("GrinSight-Mainnet-{height}"))
}
fn read_changes(folder: &Path) -> Result<Vec<u8>> {
    let delta = read(&folder.join("changes.bin"), DELTA_LIMIT)?;
    ensure!(read(&folder.join("changes.sha256"), 64)? == sha(&delta).as_bytes(), "changes");
    Ok(delta)
}

// Standalone --node serve also accepts a plain set without producer data.
pub(super) fn adjacent(prefix: &Path, base: &Path, tools: &Path, tip: &Points) -> Option<boundary::Index> {
    let dir = prefix.parent()?;
    if tip.state.height() == BASE || !dir.join("changes.bin").exists() {
        return None;
    }
    match read_changes(dir).and_then(|delta| Ok((Points::open(base, tools)?, delta))) {
        Ok((seed, delta)) => boundary::Index::prepare(&seed, tip, &delta),
        Err(e) => {
            event("boundary_unavailable", json!({"reason":e.to_string()}));
            None
        }
    }
}
fn restore(dir: &Path, tools: &Path, seed: &Arc<Points>) -> Result<(Arc<Points>, Vec<u8>)> {
    let mut list = vec![];
    for e in fs::read_dir(dir)? {
        let e = e?;
        if !e.file_type()?.is_dir() {
            continue;
        }
        if let Ok(h) = e.file_name().to_string_lossy().parse::<u64>() {
            if h > BASE {
                list.push(h);
            }
        }
    }
    list.sort_unstable();
    for h in list.into_iter().rev() {
        let folder = dir.join(h.to_string());
        let load = || -> Result<_> {
            let delta = read_changes(&folder)?;
            let p = Points::open(&stem(&folder, h), tools)?;
            ensure!(
                p.state.height() == h && p.state.work() > seed.state.work(),
                "generation"
            );
            Ok((p, delta))
        };
        match load() {
            Ok(set) => return Ok(set),
            Err(err) => event("rejected", json!({"height":h,"reason":err.to_string()})),
        }
    }
    Ok((seed.clone(), vec![]))
}
// Restart the v1 listener from the most recent compatible verified set.
// Do not send a v2 receipt to an unmodified GrinSight client.
fn compatible(
    dir: &Path,
    tools: &Path,
    latest: &Points,
    seed: &Arc<Points>,
) -> Result<Option<Arc<Points>>> {
    if latest.ranges.starts_with(b"GRINRPT1") {
        return Ok(None);
    }
    let mut heights = vec![];
    for item in fs::read_dir(dir)? {
        let entry = item?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        if let Ok(h) = entry.file_name().to_string_lossy().parse::<u64>() {
            if h > BASE && h < latest.state.height() {
                heights.push(h)
            }
        }
    }
    heights.sort_unstable();
    for h in heights.into_iter().rev() {
        let path = stem(&dir.join(h.to_string()), h);
        let mut magic = [0; 8];
        if File::open(path.with_extension("gsrpoint"))
            .and_then(|mut f| f.read_exact(&mut magic))
            .is_err()
            || &magic != b"GRINRPT1"
        {
            continue;
        }
        if let Ok(p) = Points::open(&path, tools) {
            if p.state.height() == h
                && p.state.work() > seed.state.work()
                && p.state.work() < latest.state.work()
            {
                return Ok(Some(p));
            }
        }
    }
    Ok(Some(seed.clone()))
}
fn write_history(path: &Path, p: &HistorySet) -> Result<()> {
    for (ext, data) in [
        ("gsz", &p.headers),
        ("gskpoint", &p.kernels),
        ("gsk51", &p.wcn),
    ] {
        save(&path.with_extension(ext), data)?;
    }
    Ok(())
}
fn resume(dir: &Path, tools: &Path, base: &HistorySet, end: u64) -> Result<(HistorySet, Vec<u8>)> {
    let prefix = dir.join("step");
    let headers = read(&prefix.with_extension("gsz"), LIMIT)?;
    let kernels = read(&prefix.with_extension("gskpoint"), LIMIT)?;
    let wcn = read(&prefix.with_extension("gsk51"), LIMIT)?;
    let delta = read(&dir.join("changes.bin"), DELTA_LIMIT)?;
    let proof = read(&dir.join("done"), 64)?;
    ensure!(
        proof
            == sha(&[base.headers.as_slice(), &headers, &kernels, &wcn, &delta].concat())
                .as_bytes(),
        "checkpoint mismatch"
    );
    let state = History::open(&headers)?.0;
    verify_m4(tools, &prefix.with_extension("gsz"), &state)?;
    ensure!(
        state.height() == end && state.work() > base.state.work(),
        "height or work"
    );
    kernel_state(&kernels, state.tip())?;
    proof::local_wcn(&state, &wcn, &kernels)?;
    Ok((
        HistorySet {
            headers,
            kernels,
            wcn,
            state,
        },
        delta,
    ))
}
struct Job<'a> {
    tools: &'a Path,
    programs: &'a Programs,
    prover: &'a dyn Prover,
    dir: &'a Path,
}
impl Job<'_> {
    /// The local file of changes is full. Finish the point at the last step
    /// that fits; without one, only a kit with a newer base point helps.
    fn full(&self, old: &Points, h: &HistorySet) -> Result<u64> {
        let height = h.state.height();
        ensure!(
            height > old.state.height(),
            "the local changes since the base point have reached their limit; install a kit with a newer base point"
        );
        event("changes-limit", json!({"height":height}));
        Ok(height)
    }
    fn update(&self, old: &Points, prior: &[u8], mut goal: u64) -> Result<(Arc<Points>, Vec<u8>)> {
        let refused = Refused(self.dir.join("refused.txt"));
        let mut h = HistorySet {
            headers: old.headers.clone(),
            state: old.state.clone(),
            kernels: old.kernels.clone(),
            wcn: old.wcn.clone(),
        };
        let mut changes = vec![];
        let mut ledger = ranges::Ledger::open(self.tools.parent().unwrap())?;
        ledger.apply(prior, old.state.height() - BASE)?;
        ledger.check(old.state.tip())?;
        let mut changed = u64::MAX;
        while h.state.height() < goal {
            let count = (goal - h.state.height()).min(64) as usize;
            let end = h.state.height() + count as u64;
            let folder = self
                .dir
                .join("work")
                .join(format!("{}-{end}", hex::encode(id(h.state.tip()))));
            let room = DELTA_LIMIT - (prior.len() + changes.len()).min(DELTA_LIMIT);
            let (next, delta) = if let Ok(saved) = resume(&folder, self.tools, &h, end) {
                if saved.1.len() > room {
                    goal = self.full(old, &h)?;
                    break;
                }
                changed = changed.min(ledger.apply(&saved.1, count as u64)?);
                ledger.check(saved.0.state.tip())?;
                event("resumed", json!({"height":end}));
                saved
            } else {
                let (headers, blocks) = fetch(&h.state, &h.kernels, count)?;
                for header in &headers {
                    refused.check(header)?;
                }
                let mut delta = vec![];
                ranges::record(&mut delta, &blocks);
                // Before any proof is paid for, and before a checkpoint exists.
                if delta.len() > room {
                    goal = self.full(old, &h)?;
                    break;
                }
                // Do not turn an invalid archive body into a persistent checkpoint.
                changed = changed.min(ledger.apply(&delta, count as u64)?);
                ledger.check(headers.last().context("missing step header")?)?;
                let next = h.extend(self.programs, self.prover, &headers, &blocks)?;
                fs::create_dir_all(&folder)?;
                write_history(&folder.join("step"), &next)?;
                save(&folder.join("changes.bin"), &delta)?;
                let done = sha(&[
                    h.headers.as_slice(),
                    &next.headers,
                    &next.kernels,
                    &next.wcn,
                    &delta,
                ]
                .concat());
                save(&folder.join("done"), done.as_bytes())?;
                event("checkpoint", json!({"height":end,"target":goal}));
                (next, delta)
            };
            h = next;
            changes.extend(delta);
        }
        let raw = ranges::Plan {
            cache: &self.dir.join("m6"),
            previous: old,
            ledger,
            changed,
            header: h.state.tip(),
        }
        .make(self.programs, self.prover);
        let raw = match raw {
            Err(e) if permanent(&e) => {
                refused.add(self.dir, h.state.tip())?;
                return Err(Rejected(format!("{e:#}")).into());
            }
            other => other?,
        };
        let stage = self.dir.join(format!(".stage-{goal}"));
        fs::create_dir_all(&stage)?;
        let path = stem(&stage, goal);
        write_history(&path, &h)?;
        save(&path.with_extension("gsrpoint"), &raw)?;
        let full = [prior, &changes].concat();
        save(&stage.join("changes.bin"), &full)?;
        save(&stage.join("changes.sha256"), sha(&full).as_bytes())?;
        let p = Points::open(&path, self.tools)?;
        ensure!(
            p.state.height() == goal && p.state.work() > old.state.work(),
            "refusing rollback"
        );
        let dest = self.dir.join(goal.to_string());
        if dest.exists() {
            let bad = self.dir.join(format!(
                "rejected-{goal}-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_secs()
            ));
            fs::rename(&dest, bad)?;
        }
        fs::rename(&stage, &dest)?;
        #[cfg(unix)]
        File::open(self.dir)?.sync_all()?;
        Ok((p, full))
    }
}
pub(super) fn run(
    tools: &Path,
    programs: &Programs,
    prover: &dyn Prover,
    dir: &Path,
    addr: &str,
    goal: &str,
    once: bool,
) -> Result<()> {
    fs::create_dir_all(dir)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("node.lock"))?;
    lock.try_lock()
        .context("another job is using this folder")?;
    let seed = Points::open(&tools.parent().unwrap().join("data/node/base"), tools)?;
    let (mut current, mut prior) = restore(dir, tools, &seed)?;
    let server = if once {
        None
    } else {
        Some(wire::start(
            addr,
            current.clone(),
            compatible(dir, tools, &current, &seed)?,
            Some(dir),
            boundary::Index::prepare(&seed, &current, &prior),
        )?)
    };
    let manual = if goal == "auto" {
        None
    } else {
        Some(goal.parse::<u64>()?)
    };
    let job = Job {
        tools,
        programs,
        prover,
        dir,
    };
    loop {
        let mut tick = || -> Result<()> {
            let tip = peers::node_tip()?;
            let target = manual.unwrap_or_else(|| archive(tip));
            ensure!(target < tip, "need a confirmed header below the tip");
            let height = current.state.height();
            event("target", json!({"height":height,"target":target,"tip":tip}));
            if target > height {
                let pending = dir.join("pending");
                let active = if manual.is_none() {
                    read(&pending, 20)
                        .ok()
                        .and_then(|b| String::from_utf8(b).ok()?.parse::<u64>().ok())
                        .filter(|n| *n > height && *n <= target)
                        .unwrap_or(target)
                } else {
                    target
                };
                save(&pending, active.to_string().as_bytes())?;
                let (new, changes) = job.update(&current, &prior, active)?;
                if let Some(server) = &server {
                    let index = boundary::Index::prepare(&seed, &new, &changes);
                    server.update(new.clone(), index);
                }
                current = new;
                prior = changes;
                let active = current.state.height();
                event(
                    "published",
                    json!({"height":active,"serving":server.is_some(),"folder":dir.join(active.to_string())}),
                );
            } else {
                event("current", json!({"height":height,"target":target}));
            }
            Ok(())
        };
        let result = tick();
        if once {
            return result;
        }
        if let Err(e) = result {
            event(
                "retrying",
                json!({"height":current.state.height(),"reason":format!("{e:#}"),"seconds":600}),
            );
        }
        std::thread::sleep(Duration::from_secs(600));
    }
}

#[test]
fn a_rejected_chain_does_not_block_the_next_attempt() {
    let dir = std::env::temp_dir().join(format!("gszkr-refused-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("work/step")).unwrap();
    save(&dir.join("pending"), b"4150000").unwrap();
    let refused = Refused(dir.join("refused.txt"));
    let genesis = History::genesis().unwrap();
    refused.check(genesis.tip()).unwrap();
    refused.add(&dir, genesis.tip()).unwrap();
    // The checkpoint is set aside, not deleted, and the target is free again.
    assert!(!dir.join("work").exists() && !dir.join("pending").exists());
    assert!(dir.join("rejected-work-1/step").exists());
    assert!(refused.check(genesis.tip()).is_err());
    // Twice in a row, with nothing left to set aside.
    refused.add(&dir, genesis.tip()).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_a_refusal_by_the_program_is_permanent() {
    let gpu = anyhow::anyhow!("out of memory").context("proof failed");
    assert!(!permanent(&gpu));
    let guest = anyhow::anyhow!("Guest panicked: range proof").context("proof failed");
    assert!(permanent(&guest));
}
