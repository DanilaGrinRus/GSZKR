// SPDX-License-Identifier: Apache-2.0
//! The station: keeps one balanced point fresh by itself and hands it to wallets.
//!
//! ```text
//! DIR/start/{plain,balanced}/*.gszkr   where a new station begins
//! DIR/start/rangeproofs.dump           the outputs at that block
//! DIR/points/HEIGHT/{plain,balanced}   finished points, the last two are kept
//! DIR/work                             receipts of the step in progress
//! DIR/base.gszkr                       the newest point, for a node or a copy
//! DIR/status.json                      what it is doing, for a window or a person
//! DIR/logs                             every event by day, and a table of results
//! ```
//!
//! A point is replaced only by a finished one that passed the same checks as
//! in a wallet. Until then, and whatever fails, the old one is handed out.
use super::*;
use std::{net::SocketAddrV4, path::PathBuf, time::Duration};

const PAUSE: u64 = 600;
const PAUSE_MAX: u64 = 6 * 3600;
/// Blocks brought home in advance, at most. 4096 headers fit in one answer of a peer.
const FOLLOW: u64 = 4096;
/// Failures in a row after which the finished steps are thrown away, and after
/// which the point before the last one is tried: the chain may have moved on
/// without the block that a step or the last point ends with.
const DROP_STEPS: u32 = 3;
const STEP_BACK: u32 = 6;

#[derive(Debug, PartialEq, Clone)]
pub(super) struct Settings {
    /// Blocks between two points. 1440 is about a day.
    every: u64,
    /// The last block of a point lies this deep, so that the chain keeps it.
    depth: u64,
    /// Local hours in which a proof may begin. `22-6` goes over midnight.
    hours: Option<(u32, u32)>,
    /// Megabytes that may be handed out in a day.
    traffic: u64,
    /// The P2P address of an own full node, asked first. Without one there is nobody
    /// at the usual address, and nothing is lost.
    node: Option<SocketAddrV4>,
}
/// Where a Grin node on this computer listens.
const NODE: SocketAddrV4 = SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 3414);
impl Settings {
    pub(super) fn parse(args: &[String]) -> Result<Self> {
        let mut s = Self { every: 1440, depth: 60, hours: None, traffic: 5000, node: Some(NODE) };
        for a in args {
            let (key, value) = a.split_once('=').context("settings look like every=1440")?;
            match key {
                "every" => s.every = value.parse().context("every")?,
                "depth" => s.depth = value.parse().context("depth")?,
                "traffic" => s.traffic = value.parse().context("traffic")?,
                "node" if value == "off" => s.node = None,
                "node" => s.node = Some(value.parse().context("node: off or ADDRESS:PORT, for example 192.168.1.5:3414")?),
                "hours" => {
                    let (a, b) = value.split_once('-').context("hours=FROM-TO")?;
                    let (a, b): (u32, u32) = (a.parse()?, b.parse()?);
                    ensure!(a < 24 && b < 24 && a != b, "hours are 0 to 23");
                    s.hours = Some((a, b));
                }
                _ => anyhow::bail!("unknown setting {key}"),
            }
        }
        ensure!((60..=20_160).contains(&s.every), "every: 60 to 20160 blocks");
        ensure!((100..=1_000_000).contains(&s.traffic), "traffic: 100 to 1000000 MB a day");
        ensure!((10..=2880).contains(&s.depth), "depth: 10 to 2880 blocks");
        Ok(s)
    }
    fn open_now(&self, hour: u32) -> bool {
        match self.hours {
            None => true,
            Some((a, b)) if a < b => (a..b).contains(&hour),
            Some((a, b)) => hour >= a || hour < b,
        }
    }
    /// The height to go to, if it is time. A step that was begun is finished at
    /// any hour; a station that lags by two periods does not wait for the hour.
    fn goal(&self, height: u64, tip: u64, begun: Option<u64>, hour: u32) -> Option<u64> {
        let target = tip.saturating_sub(self.depth);
        if let Some(b) = begun.filter(|b| (height + 1..=target).contains(b)) {
            return Some(b);
        }
        let behind = target.saturating_sub(height);
        (behind >= 2 * self.every || behind >= self.every && self.open_now(hour)).then_some(target)
    }
}
fn pause(failures: u32) -> u64 {
    (PAUSE << failures.saturating_sub(1).min(6)).min(PAUSE_MAX)
}

fn only_point(dir: &Path) -> Result<PathBuf> {
    let mut found = vec![];
    for e in fs::read_dir(dir).with_context(|| format!("{}", dir.display()))? {
        let p = e?.path();
        if p.extension().is_some_and(|e| e == "gszkr") {
            found.push(p);
        }
    }
    ensure!(found.len() == 1, "{}: one point expected", dir.display());
    Ok(found.remove(0))
}

/// A finished point: the plain one is what the next step continues, the
/// balanced one is what wallets get.
struct Generation {
    dir: PathBuf,
    plain: PathBuf,
    height: u64,
    hash: Vec<u8>,
    work: u64,
    time: u64,
    state: History,
    file: Vec<u8>,
    image: [u8; 32],
}
impl Generation {
    fn open(tools: &Path, dir: &Path) -> Result<Self> {
        let images = unified::Images::load(tools.parent().context("package")?)?;
        let plain = only_point(&dir.join("plain"))?;
        let own = unified::Point::open(tools, &images, &plain)?;
        let file = read(&only_point(&dir.join("balanced"))?, gszkr_point_file::MAX_FILE)?;
        let (point, image) = balance::open(tools, &file)?;
        ensure!(point.state.tip() == own.state.tip(), "the two receipts name different blocks");
        ensure!(dir.join("balanced/balance.bin").is_file(), "no data to continue the balance");
        let h = point.state.tip();
        Ok(Self {
            dir: dir.into(),
            plain,
            height: point.state.height(),
            hash: id(h).to_vec(),
            work: point.state.work(),
            time: num(h, 10),
            state: point.state.clone(),
            file,
            image,
        })
    }
    fn answer(&self) -> Vec<u8> {
        serve::answer(&self.image, self.height, &self.hash, self.work, &self.file)
    }
}

/// Finished heights, the newest first. Anything that is not a height is left alone.
fn heights(points: &Path) -> Result<Vec<u64>> {
    let mut all = vec![];
    for e in fs::read_dir(points)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            if let Some(h) = e.file_name().to_str().and_then(|n| n.parse::<u64>().ok().filter(|h| h.to_string() == n)) {
                all.push(h);
            }
        }
    }
    all.sort_unstable_by(|a, b| b.cmp(a));
    Ok(all)
}

pub(super) struct Tested {
    program: PathBuf,
    changed: Option<std::time::SystemTime>,
    card: Option<String>,
    segment: Option<u32>,
}
/// Million cycles of a day of blocks: 1440 blocks, 1580 outputs and the balance.
/// From the measurements of 2026-12-29, good for "minutes or days", not more.
const DAY: f64 = 1290.;

pub(super) struct Station<'a> {
    pub tools: &'a Path,
    pub wish: device::Wish,
    /// Provers that passed the trial, with the largest segment, and those that did not.
    pub tested: std::cell::RefCell<Vec<Tested>>,
    pub dir: &'a Path,
    /// `@mainnet`, or a folder with block files.
    pub blocks: &'a str,
}
impl Station<'_> {
    fn points(&self) -> PathBuf {
        self.dir.join("points")
    }
    fn work(&self) -> PathBuf {
        self.dir.join("work")
    }
    fn device(&self, lower: u32) -> std::result::Result<device::Choice, String> {
        let cards = if self.wish.mode == device::Mode::Cpu { vec![] } else { device::cards() };
        let mut builds = device::Builds::find(self.tools);
        let changed = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
        loop {
            // A program that was replaced meanwhile gets a new chance.
            builds.drop(|p| self.tested.borrow().iter().any(|t| t.segment.is_none() && t.program == p && t.changed == changed(p)));
            let mut choice = device::choose(&self.wish, &cards, &builds, lower)?;
            let (program, uuid) = (choice.build.program.clone(), choice.card.as_ref().map(|c| c.uuid.clone()));
            let stamp = changed(&program);
            let known = self.tested.borrow().iter().any(|t| t.program == program && t.changed == stamp && t.card == uuid && t.segment.is_some_and(|s| s >= choice.segment));
            if known {
                return Ok(choice);
            }
            let least = if self.wish.segment.is_some() { choice.segment } else { device::SMALLEST };
            let tested = |segment| Tested { program: program.clone(), changed: stamp, card: uuid.clone(), segment };
            // A wrong file does not get better with a smaller segment.
            if let Err(e) = choice.build.check() {
                event("prover_failed", json!({"program":choice.name(),"risc0":choice.build.release(),"reason":format!("{e:#}")}));
                self.tested.borrow_mut().push(tested(None));
                continue;
            }
            loop {
                match self.trial(&choice) {
                    Ok(()) => {
                        self.tested.borrow_mut().push(tested(Some(choice.segment)));
                        return Ok(choice);
                    }
                    Err(e) => event("prover_failed", json!({"program":choice.name(),"risc0":choice.build.release(),"segment":choice.segment,"reason":format!("{e:#}")})),
                }
                if choice.segment <= least {
                    self.tested.borrow_mut().push(tested(None));
                    break;
                }
                choice.segment -= 1;
            }
        }
    }
    /// A small proof before a prover is trusted with hours of work.
    fn trial(&self, choice: &device::Choice) -> Result<()> {
        choice.apply();
        let _ = journal::taken();
        // Measured: 43 s on a GTX 1660 Super, 26 minutes on a Core i3.
        journal::allow(if choice.build.kind == device::Kind::Cpu { 240 } else { 20 });
        balance::trial(self.tools, &*choice.prover()?)?;
        let [_, segments, cycles, ms] = journal::taken();
        let hours = DAY * ms as f64 / (cycles as f64 / 1e6).max(1.) / 3.6e6;
        event("prover_ready", json!({"program":choice.name(),"risc0":choice.build.release(),"on":choice.title(),"segment":choice.segment,
            "segments":segments,"cycles":cycles,"took_ms":ms,"hours_for_a_day_about":(hours*10.).round()/10.}));
        Ok(())
    }
    fn begun(&self) -> Option<u64> {
        String::from_utf8(read(&self.work().join("goal"), 20).ok()?).ok()?.parse().ok()
    }
    /// All points that pass every check, the newest first. `start` is the last resort.
    fn restore(&self) -> Result<Vec<Generation>> {
        let mut good = vec![];
        for h in heights(&self.points())? {
            match Generation::open(self.tools, &self.points().join(h.to_string())) {
                Ok(g) if g.height == h => good.push(g),
                Ok(_) => event("rejected", json!({"height":h,"reason":"another height inside"})),
                Err(e) => event("rejected", json!({"height":h,"reason":format!("{e:#}")})),
            }
        }
        if good.len() < 2 {
            match Generation::open(self.tools, &self.dir.join("start")) {
                Ok(g) if good.iter().all(|o| o.height > g.height) => good.push(g),
                Ok(_) => {}
                Err(e) if good.is_empty() => return Err(e.context("no point to begin with")),
                Err(e) => event("rejected", json!({"height":"start","reason":format!("{e:#}")})),
            }
        }
        Ok(good)
    }
    /// The next point after `from`. With `newest`, `from` is an older point and
    /// the result must have more work than the newest one.
    fn advance(&self, prover: &dyn Prover, from: &Generation, newest: Option<&Generation>, goal: u64) -> Result<Generation> {
        let (work, start) = (self.work(), self.dir.join("start"));
        let snapshot = start.join("rangeproofs.dump");
        fs::create_dir_all(&work)?;
        save(&work.join("goal"), goal.to_string().as_bytes())?;
        let root = self.tools.parent().context("package")?;
        let (images, programs) = (unified::Images::load(root)?, proof::Programs::open(root)?);
        let (mut plain, mut height) = (from.plain.clone(), from.height);
        while height < goal {
            let count = (goal - height).min(u64::from(unified::MAX_BLOCKS));
            height += count;
            let next = work.join(format!("plain-{}-{height}", from.height));
            if next.try_exists()? {
                let kept = only_point(&next).and_then(|p| unified::Point::open(self.tools, &images, &p));
                match kept {
                    Ok(p) if p.state.height() == height => event("resumed", json!({"height":height})),
                    _ => remove(&work, &next)?,
                }
            }
            if !next.try_exists()? {
                unified::extend(
                    self.tools,
                    &programs,
                    prover,
                    &plain,
                    self.blocks,
                    count as usize,
                    &next,
                    // Only the end has to beat the newest point, a step on the way cannot.
                    newest.filter(|_| height == goal).map(|g| g.plain.as_path()),
                    &snapshot,
                )?;
            }
            plain = only_point(&next)?;
        }
        let balanced = work.join(format!("balanced-{}-{goal}", from.height));
        remove(&work, &balanced)?;
        let last = plain.parent().context("step")?;
        balance::extend(self.tools, prover, &from.dir.join("balanced"), last, &start, &balanced).context("balance")?;
        let done = self.points().join(goal.to_string());
        if done.try_exists()? {
            // It did not pass the checks at the start, or it lost to a longer chain.
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
            fs::rename(&done, self.points().join(format!("rejected-{goal}-{t}")))?;
        }
        gszkr_point_file::directory(&done, |stage| {
            fs::rename(last, stage.join("plain"))?;
            fs::rename(&balanced, stage.join("balanced"))?;
            Ok(())
        })?;
        let new = Generation::open(self.tools, &done)?;
        ensure!(new.height == goal && new.work > newest.unwrap_or(from).work, "no additional work");
        Ok(new)
    }
    /// New blocks come home as they appear, so that a step begins at once and
    /// does not depend on peers that still keep blocks of last week.
    fn follow(&self, from: &Generation, tip: u64, depth: u64) {
        let count = tip.saturating_sub(depth).saturating_sub(from.height).min(FOLLOW);
        if count == 0 || self.blocks != "@mainnet" {
            return;
        }
        if let Err(e) = unified::prefetch(&from.state, count as usize, &self.work().join("unified-cache/blocks")) {
            event("follow_later", json!({"reason":format!("{e:#}")}));
        }
    }
    /// After a point is out: the work folder and the points before the last two.
    fn tidy(&self) -> Result<()> {
        let work = self.work();
        if work.try_exists()? {
            for e in fs::read_dir(&work)? {
                remove(&work, &e?.path())?;
            }
        }
        for h in heights(&self.points())?.into_iter().skip(2) {
            remove(&self.points(), &self.points().join(h.to_string()))?;
        }
        Ok(())
    }
    fn drop_steps(&self) -> Result<()> {
        for e in fs::read_dir(self.work())? {
            let p = e?.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if name == "goal" || name.starts_with("plain-") || name.starts_with("balanced-") {
                remove(&self.work(), &p)?;
            }
        }
        Ok(())
    }
}
/// Deletes one entry directly inside `parent`, never what a link leads to.
fn remove(parent: &Path, entry: &Path) -> Result<()> {
    ensure!(entry.parent() == Some(parent), "not in the folder");
    match entry.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(m) if m.is_dir() => Ok(fs::remove_dir_all(entry)?),
        Ok(_) => Ok(fs::remove_file(entry)?),
    }
}

struct Status<'a> {
    file: PathBuf,
    listen: String,
    settings: &'a Settings,
}
impl Status<'_> {
    fn write(&self, state: &str, g: &Generation, more: Value) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut v = json!({"state":state,"height":g.height,"hash":hex::encode(&g.hash),"work":g.work,
            "block_time":g.time,"listen":self.listen,"every":self.settings.every,"written":now});
        if let (Some(v), Some(more)) = (v.as_object_mut(), more.as_object()) {
            v.extend(more.clone());
        }
        // A full disk must not stop the hand-out.
        if let Err(e) = save(&self.file, v.to_string().as_bytes()) {
            event("status_unwritten", json!({"reason":e.to_string()}));
        }
    }
}

/// What to say again when it changes. The free memory changes all the time.
fn told(d: &std::result::Result<device::Choice, String>) -> String {
    match d {
        Ok(c) => format!("{} {} {}", c.title(), c.build.program.display(), c.segment),
        Err(_) => "none".into(),
    }
}
fn report(wish: &device::Wish, d: &std::result::Result<device::Choice, String>) {
    match d {
        Err(why) => event("no_card", json!({"reason":why,"message":device::NO_CARD,"message_ru":device::NO_CARD_RU})),
        Ok(c) => {
            let mut v = c.json();
            v["chosen"] = json!(if wish.mode == device::Mode::Auto { "auto" } else { "by hand" });
            if c.build.kind == device::Kind::Cpu {
                v["message"] = json!(device::ON_CPU);
                v["message_ru"] = json!(device::ON_CPU_RU);
            }
            event("device", v);
        }
    }
}
/// `--node device`: the cards, the provers and what a station would take here.
/// With `trial`, a small proof is made too.
pub(super) fn show(tools: &Path, wish: device::Wish, trial: bool) -> Result<()> {
    let (cards, builds) = (device::cards(), device::Builds::find(tools));
    refused(&builds);
    for c in &cards {
        event("card", json!({"index":c.index,"name":c.name,"memory_mb":c.total,"free_mb":c.free,"driver":c.driver,"generation":c.generation.map(|(a,b)|format!("{a}.{b}"))}));
    }
    let choice = if trial {
        Station { tools, wish: wish.clone(), tested: Default::default(), dir: Path::new("."), blocks: "" }.device(0)
    } else {
        device::choose(&wish, &cards, &builds, 0)
    };
    report(&wish, &choice);
    Ok(())
}
fn refused(builds: &device::Builds) {
    for (dir, why) in &builds.refused {
        event("prover_refused", json!({"folder":dir.display().to_string(),"reason":why}));
    }
}

pub(super) fn run(s: &Station<'_>, listen: &str, settings: &Settings, once: bool) -> Result<()> {
    #[cfg(unix)]
    journal::end_together()?;
    fs::create_dir_all(s.points())?;
    journal::open(s.dir)?;
    let lock = File::options().create(true).truncate(false).read(true).write(true).open(s.dir.join("station.lock"))?;
    lock.try_lock().context("another station uses this folder")?;
    peers::own_node(settings.node);
    let mut all = s.restore()?;
    let (offer, bound) = serve::start(listen, all[0].answer(), settings.traffic * 1_000_000)?;
    let status = Status { file: s.dir.join("status.json"), listen: bound.to_string(), settings };
    save(&s.dir.join("base.gszkr"), &all[0].file)?;
    event("serving", json!({"protocol":"GSZKR v3","listen":bound.to_string(),"height":all[0].height}));
    let (mut failures, mut lower) = (0u32, 0u32);
    refused(&device::Builds::find(s.tools));
    let mut last = s.device(lower);
    report(&s.wish, &last);
    loop {
        let now = s.device(lower);
        if told(&now) != told(&last) {
            report(&s.wish, &now);
        }
        last = now;
        let device = last.as_ref().map_or_else(|why| json!({"device":"none","reason":why,"message":device::NO_CARD,"message_ru":device::NO_CARD_RU}), |c| c.json());
        status.write("waiting", &all[0], json!({"failures":failures,"proves_on":device}));
        let mut tick = || -> Result<Option<Generation>> {
            let tip = if s.blocks == "@mainnet" { peers::tip_and_stay()? } else { newest_file(s.blocks)? + settings.depth };
            let hour = chrono::Timelike::hour(&chrono::Local::now());
            let newest = &all[0];
            let Some(goal) = settings.goal(newest.height, tip, s.begun(), hour) else {
                event("current", json!({"height":newest.height,"tip":tip,"next":newest.height+settings.every+settings.depth}));
                s.follow(newest, tip, settings.depth);
                return Ok(None);
            };
            let Ok(choice) = &last else {
                if once {
                    anyhow::bail!("no usable card");
                }
                return Ok(None);
            };
            let back = failures >= STEP_BACK && failures % 2 == 0 && all.len() > 1;
            let (from, over) = if back { (&all[1], Some(newest)) } else { (newest, None) };
            event("target", json!({"from":from.height,"height":newest.height,"target":goal,"tip":tip}));
            status.write("proving", newest, json!({"goal":goal,"tip":tip,"failures":failures,"proves_on":device}));
            choice.apply();
            let prover = choice.prover()?;
            // The largest batch takes 40 minutes on a GTX 1660 Super.
            journal::allow(if choice.build.kind == device::Kind::Cpu { 0 } else { 360 });
            let watch = journal::Watch::start(choice);
            let done = s.advance(&*prover, from, over, goal);
            let reason = done.as_ref().err().map(|e| format!("{e:#}"));
            let result = match (&done, &reason) {
                (Ok(g), _) => Ok(g.file.len()),
                (_, why) => Err(why.as_deref().unwrap_or_default()),
            };
            if watch.finish(from.height, goal, result) && choice.build.kind != device::Kind::Cpu && s.wish.segment.is_none() && choice.segment > device::SMALLEST {
                lower += 1;
                event("smaller_segment", json!({"was":choice.segment,"next":choice.segment-1}));
            }
            done.map(Some)
        };
        let wait = match tick() {
            Ok(None) => {
                failures = 0;
                PAUSE
            }
            Ok(Some(new)) => {
                failures = 0;
                offer.replace(new.answer());
                save(&s.dir.join("base.gszkr"), &new.file)?;
                event("published", json!({"height":new.height,"bytes":new.file.len()}));
                all.insert(0, new);
                all.truncate(2);
                if let Err(e) = s.tidy() {
                    event("untidy", json!({"reason":format!("{e:#}")}));
                }
                if once {
                    status.write("waiting", &all[0], json!({"failures":0}));
                    return Ok(());
                }
                // The peers of this step refuse a new connection for some 20 seconds.
                30
            }
            Err(e) => {
                failures += 1;
                let (reason, wait) = (format!("{e:#}"), pause(failures));
                event("retrying", json!({"height":all[0].height,"reason":reason,"failures":failures,"seconds":wait}));
                status.write("failed", &all[0], json!({"error":reason,"failures":failures,"retry_seconds":wait}));
                if once {
                    return Err(e);
                }
                if failures % DROP_STEPS == 0 {
                    let _ = s.drop_steps();
                }
                std::thread::sleep(Duration::from_secs(wait));
                continue;
            }
        };
        std::thread::sleep(Duration::from_secs(wait));
    }
}
/// The highest `HEIGHT.block` of a folder.
fn newest_file(dir: &str) -> Result<u64> {
    let mut top = 0;
    for e in fs::read_dir(dir)? {
        let p = e?.path();
        if p.extension().is_some_and(|e| e == "block") {
            top = top.max(p.file_stem().and_then(|n| n.to_str()).and_then(|n| n.parse().ok()).unwrap_or(0));
        }
    }
    Ok(top)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings(text: &str) -> Result<Settings> {
        Settings::parse(&text.split_whitespace().map(String::from).collect::<Vec<_>>())
    }
    #[test]
    fn settings_are_bounded() {
        assert_eq!(settings("").unwrap(), Settings { every: 1440, depth: 60, hours: None, traffic: 5000, node: Some(NODE) });
        assert_eq!(settings("every=720 depth=100 hours=22-6").unwrap(), Settings { every: 720, depth: 100, hours: Some((22, 6)), traffic: 5000, node: Some(NODE) });
        assert_eq!(settings("node=off").unwrap().node, None);
        assert_eq!(settings("node=192.168.1.5:3414").unwrap().node, Some("192.168.1.5:3414".parse().unwrap()));
        for bad in ["every", "every=", "every=0", "every=59", "every=20161", "depth=9", "depth=2881", "hours=1", "hours=3-3", "hours=0-24", "traffic=0", "traffic=99", "hour=1-2", "every=-1", "node=", "node=here", "node=192.168.1.5"] {
            assert!(settings(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn a_period_an_hour_and_an_interrupted_step_decide() {
        let s = settings("hours=2-7").unwrap();
        let h = 4_169_700;
        let tip = |behind: u64| h + behind + 60;
        assert_eq!(s.goal(h, tip(1439), None, 3), None);
        assert_eq!(s.goal(h, tip(1440), None, 3), Some(h + 1440));
        assert_eq!(s.goal(h, tip(1500), None, 1), None);
        assert_eq!(s.goal(h, tip(1500), None, 7), None);
        // Days were missed: do not wait for the night.
        assert_eq!(s.goal(h, tip(2880), None, 12), Some(h + 2880));
        // Begun before a power cut: the same goal, at any hour, or nothing of it can be used again.
        assert_eq!(s.goal(h, tip(1700), Some(h + 1440), 12), Some(h + 1440));
        // A goal from another life is ignored.
        assert_eq!(s.goal(h, tip(10), Some(h), 3), None);
        assert_eq!(s.goal(h, tip(10), Some(h + 11), 3), None);
        assert_eq!(s.goal(h, 0, None, 3), None);
        let night = settings("hours=22-6").unwrap();
        let open: Vec<_> = (0..24).filter(|x| night.open_now(*x)).collect();
        assert_eq!(open, [0, 1, 2, 3, 4, 5, 22, 23]);
    }
    #[test]
    fn pauses_grow_and_stop_growing() {
        assert_eq!([1, 2, 3, 4, 5, 6, 7, 60].map(pause), [600, 1200, 2400, 4800, 9600, 19200, 21600, 21600]);
    }
    #[test]
    fn only_heights_are_points_and_only_the_folder_is_touched() {
        let t = tempfile::tempdir().unwrap();
        for n in ["10", "9", "011", "rejected-12-1", ".gszkr-x", "+7", "13.part"] {
            fs::create_dir(t.path().join(n)).unwrap();
        }
        fs::write(t.path().join("99"), "a file").unwrap();
        assert_eq!(heights(t.path()).unwrap(), [10, 9]);
        remove(t.path(), &t.path().join("9")).unwrap();
        remove(t.path(), &t.path().join("9")).unwrap();
        assert!(remove(t.path(), &t.path().join("10/x")).is_err() && remove(t.path(), t.path()).is_err());
        assert_eq!(heights(t.path()).unwrap(), [10]);
    }
}
