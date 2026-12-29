// SPDX-License-Identifier: Apache-2.0
//! What a station writes down about its work.
//!
//! ```text
//! DIR/logs/2026-12-29.jsonl   every event with the local time, one file a day
//! DIR/logs/results.csv        one line for every extension, good or failed
//! ```
//!
//! Nothing secret goes through a station, so nothing has to be left out.
use super::*;
use std::{
    path::PathBuf,
    sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, Mutex, OnceLock},
    time::Duration,
};

const KEEP_DAYS: usize = 90;
const HEAD: &str = "finished,from,to,blocks,result,minutes,proving_minutes,proofs,segments,million_cycles,device,program,segment,video_mb_max,load_percent,watt,degrees_max,point_bytes,error\n";
static DIR: OnceLock<PathBuf> = OnceLock::new();
static LINE: Mutex<()> = Mutex::new(());
/// Proofs, segments, cycles and milliseconds since `take`.
static SUMS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static PROVER_FAILED: AtomicBool = AtomicBool::new(false);

pub(super) fn open(dir: &Path) -> Result<()> {
    let logs = dir.join("logs");
    fs::create_dir_all(&logs)?;
    let _ = DIR.set(logs);
    Ok(())
}
fn append(file: &Path, head: &str, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = File::options().create(true).append(true).open(file)?;
    if f.metadata()?.len() == 0 {
        f.write_all(head.as_bytes())?;
    }
    f.write_all(text.as_bytes())
}
fn is_day(name: &str) -> bool {
    name.strip_suffix(".jsonl").is_some_and(|d| d.len() == 10 && chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok())
}
/// Old days go, only files with the name of a day.
fn tidy(logs: &Path) {
    let mut days: Vec<_> = fs::read_dir(logs)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| is_day(n))
        .collect();
    days.sort_unstable();
    let old = days.len().saturating_sub(KEEP_DAYS);
    for n in &days[..old] {
        let _ = fs::remove_file(logs.join(n));
    }
}
/// A full disk must stop neither the proofs nor the hand-out, so errors are dropped.
pub(crate) fn line(fields: &Value) {
    let Some(logs) = DIR.get() else { return };
    let now = chrono::Local::now();
    let mut v = fields.clone();
    v["time"] = json!(now.format("%Y-%m-%dT%H:%M:%S%:z").to_string());
    let _one = LINE.lock();
    let file = logs.join(now.format("%Y-%m-%d.jsonl").to_string());
    let new = !file.exists();
    let _ = append(&file, "", &format!("{v}\n"));
    if new {
        tidy(logs);
    }
}
pub(crate) fn proved(segments: u64, cycles: u64, ms: u64) {
    for (sum, v) in SUMS.iter().zip([1, segments, cycles, ms]) {
        sum.fetch_add(v, Relaxed);
    }
}
/// The sums so far; they begin again at zero.
pub(super) fn taken() -> [u64; 4] {
    [0, 1, 2, 3].map(|i| SUMS[i].swap(0, Relaxed))
}
pub(crate) fn prover_failed() {
    PROVER_FAILED.store(true, Relaxed);
}

/// Minutes that one proof may take, 0 is no limit.
static MINUTES: AtomicU64 = AtomicU64::new(0);
pub(super) fn allow(minutes: u64) {
    MINUTES.store(minutes, Relaxed);
}
/// A prover that hangs would keep a station from ever extending its point again.
/// It is a child of this program: stopped, it makes the proof fail, and the
/// station goes on as after any other failure.
pub(crate) struct Limit(Option<(std::sync::mpsc::Sender<()>, std::thread::JoinHandle<bool>, u64)>);
impl Limit {
    pub(crate) fn start() -> Self {
        let minutes = MINUTES.load(Relaxed);
        Self::new(Duration::from_secs(minutes * 60), minutes)
    }
    fn new(time: Duration, minutes: u64) -> Self {
        if time.is_zero() || cfg!(windows) {
            return Self(None);
        }
        let (stop, stopped) = std::sync::mpsc::channel();
        let watch = std::thread::spawn(move || {
            let late = stopped.recv_timeout(time) == Err(std::sync::mpsc::RecvTimeoutError::Timeout);
            if late {
                let own = std::process::id().to_string();
                // By the whole command line: a prover with its own libraries is started by their loader.
                let _ = std::process::Command::new("pkill").args(["-9", "-P", &own, "-f", "r0vm"]).status();
            }
            late
        });
        Self(Some((stop, watch, minutes)))
    }
    /// The limit, if it was passed.
    pub(crate) fn finish(self) -> Option<u64> {
        let (stop, watch, minutes) = self.0?;
        let _ = stop.send(());
        watch.join().unwrap_or(false).then_some(minutes)
    }
}

/// Ctrl+C and a stopped service end this program at once, and a prover left behind
/// would hold the memory of the card. So both go together. Call it before anything
/// starts a thread: threads take over which signals wait for this one.
#[cfg(unix)]
pub(super) fn end_together() -> Result<()> {
    // SAFETY: the set is initialised by sigemptyset before it is used.
    let set = unsafe {
        let mut set = std::mem::zeroed::<libc::sigset_t>();
        libc::sigemptyset(&mut set);
        for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            libc::sigaddset(&mut set, s);
        }
        ensure!(libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) == 0, "signals");
        set
    };
    std::thread::Builder::new().name("signals".into()).spawn(move || {
        let mut signal = 0;
        // SAFETY: both point to live values of the right type.
        while unsafe { libc::sigwait(&set, &mut signal) } != 0 {}
        let own = std::process::id().to_string();
        let _ = std::process::Command::new("pkill").args(["-9", "-P", &own]).status();
        event("stopped", json!({"signal":signal}));
        std::process::exit(128 + signal);
    })?;
    Ok(())
}

/// Watches one extension from its beginning to `finish`.
pub(super) struct Watch {
    began: Instant,
    choice: device::Choice,
    stop: std::sync::mpsc::Sender<()>,
    peak: std::thread::JoinHandle<[f64; 4]>,
}
/// Largest memory, mean load, mean watts, highest temperature.
fn sum_up(all: &[[f64; 4]]) -> [f64; 4] {
    let n = all.len().max(1) as f64;
    let max = |i: usize| all.iter().map(|s| s[i]).fold(0., f64::max);
    let mean = |i: usize| (all.iter().map(|s| s[i]).sum::<f64>() / n).round();
    [max(0), mean(1), mean(2), max(3)]
}
impl Watch {
    pub(super) fn start(choice: &device::Choice) -> Self {
        let _ = taken();
        PROVER_FAILED.store(false, Relaxed);
        let (stop, stopped) = std::sync::mpsc::channel();
        let uuid = choice.card.as_ref().map(|c| c.uuid.clone());
        let peak = std::thread::spawn(move || {
            let mut all = vec![];
            while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = stopped.recv_timeout(Duration::from_secs(5)) {
                all.extend(uuid.as_deref().and_then(device::sample));
            }
            sum_up(&all)
        });
        Self { began: Instant::now(), choice: choice.clone(), stop, peak }
    }
    /// Writes the line of the table and says whether the prover itself failed.
    pub(super) fn finish(self, from: u64, to: u64, result: std::result::Result<usize, &str>) -> bool {
        let _ = self.stop.send(());
        let [memory, load, watt, heat] = self.peak.join().unwrap_or_default();
        let [proofs, segments, cycles, ms] = taken();
        let minutes = |ms: u64| (ms as f64 / 6000.).round() / 10.;
        let failed = PROVER_FAILED.load(Relaxed);
        let total = minutes(self.began.elapsed().as_millis() as u64);
        let program = self.choice.name();
        event("extension", json!({"from":from,"to":to,"blocks":to-from,"ok":result.is_ok(),"minutes":total,"proving_minutes":minutes(ms),
            "proofs":proofs,"segments":segments,"cycles":cycles,"device":self.choice.title(),"program":program,"risc0":self.choice.build.release(),"segment":self.choice.segment,
            "video_mb_max":memory,"load_percent":load,"watt":watt,"degrees_max":heat,"point_bytes":result.ok(),"error":result.err(),"prover_failed":failed}));
        if let Some(logs) = DIR.get() {
            let row = [
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), from.to_string(), to.to_string(), (to - from).to_string(),
                if result.is_ok() { "ok" } else { "failed" }.into(), total.to_string(), minutes(ms).to_string(), proofs.to_string(),
                segments.to_string(), (cycles / 1_000_000).to_string(), cell(&self.choice.title()), cell(&program), self.choice.segment.to_string(),
                memory.to_string(), load.to_string(), watt.to_string(), heat.to_string(),
                result.map_or(String::new(), |n| n.to_string()), cell(result.err().unwrap_or_default()),
            ];
            let _ = append(&logs.join("results.csv"), HEAD, &(row.join(",") + "\n"));
        }
        failed
    }
}
/// One quoted cell. A text never begins a formula.
fn cell(text: &str) -> String {
    let text = text.replace(['\r', '\n'], " ").replace('"', "\"\"");
    let guard = if text.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
    format!("\"{guard}{text}\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_days_go_and_other_files_stay() {
        let t = tempfile::tempdir().unwrap();
        let first = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        for i in 0..KEEP_DAYS as u64 + 5 {
            fs::write(t.path().join((first + chrono::Days::new(i)).format("%Y-%m-%d.jsonl").to_string()), "x").unwrap();
        }
        for n in ["results.csv", "2020-13-01.jsonl", "2020-01-01.txt", "a.jsonl"] {
            fs::write(t.path().join(n), "x").unwrap();
        }
        tidy(t.path());
        assert!(!t.path().join("2026-01-05.jsonl").exists() && t.path().join("2026-01-06.jsonl").exists());
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), KEEP_DAYS + 4);
    }
    #[cfg(unix)]
    #[test]
    fn a_prover_that_hangs_is_stopped_and_others_are_not() {
        let t = tempfile::tempdir().unwrap();
        let start = |name: &str| {
            let p = t.path().join(name);
            fs::copy("/bin/sleep", &p).unwrap();
            // Another test may fork while the copy is still open for writing.
            (0..50).find_map(|_| std::process::Command::new(&p).arg("20").spawn().ok().or_else(|| { std::thread::sleep(Duration::from_millis(20)); None })).unwrap()
        };
        let (mut hangs, mut other) = (start("r0vm"), start("verify"));
        let limit = Limit::new(Duration::from_millis(200), 7);
        assert!(!hangs.wait().unwrap().success());
        assert_eq!(limit.finish(), Some(7));
        assert!(other.try_wait().unwrap().is_none());
        other.kill().unwrap();
        other.wait().unwrap();
        assert_eq!(Limit::new(Duration::from_secs(60), 1).finish(), None);
        assert_eq!(Limit::new(Duration::ZERO, 0).finish(), None);
    }
    #[test]
    fn a_table_has_one_head_and_whole_cells() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("results.csv");
        append(&f, HEAD, "a\n").unwrap();
        append(&f, HEAD, "b\n").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), format!("{HEAD}a\nb\n"));
        assert_eq!(cell("=1,\"x\"\ny"), "\"'=1,\"\"x\"\" y\"");
        assert_eq!(sum_up(&[[5000., 80., 90., 60.], [5200., 90., 100., 71.]]), [5200., 85., 95., 71.]);
        assert_eq!(sum_up(&[]), [0.; 4]);
    }
}
