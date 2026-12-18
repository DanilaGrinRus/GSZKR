// SPDX-License-Identifier: Apache-2.0
use super::*;
use proof::{HistorySet, Programs};
use std::time::Duration;
const DELTA_LIMIT: usize = 512 * 1024 * 1024;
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
    fn update(&self, old: &Points, prior: &[u8], goal: u64) -> Result<(Arc<Points>, Vec<u8>)> {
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
            let (next, delta) = if let Ok(saved) = resume(&folder, self.tools, &h, end) {
                changed = changed.min(ledger.apply(&saved.1, count as u64)?);
                ledger.check(saved.0.state.tip())?;
                event("resumed", json!({"height":end}));
                saved
            } else {
                let (headers, blocks) = fetch(&h.state, &h.kernels, count)?;
                let mut delta = vec![];
                ranges::record(&mut delta, &blocks);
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
            ensure!(
                prior.len() + changes.len() + delta.len() <= DELTA_LIMIT,
                "local changes limit"
            );
            changes.extend(delta);
        }
        let raw = ranges::Plan {
            cache: &self.dir.join("m6"),
            previous: old,
            ledger,
            changed,
            header: h.state.tip(),
        }
        .make(self.programs, self.prover)?;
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
