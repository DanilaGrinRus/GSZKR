// SPDX-License-Identifier: Apache-2.0
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{self, BufRead, Read, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: i32) {
    STOP.store(true, Ordering::Relaxed);
}
fn digest(path: &Path) -> Result<String> {
    let mut sha = Sha256::new();
    io::copy(&mut File::open(path)?, &mut sha)?;
    Ok(hex::encode(sha.finalize()))
}
fn has_cuda() -> bool {
    ["/usr/bin/nvidia-smi", "/usr/lib/wsl/lib/nvidia-smi"]
        .iter()
        .any(|file| {
            Command::new(file)
                .args([
                    "--query-gpu=compute_cap",
                    "--format=csv,noheader",
                    "-i",
                    "0",
                ])
                .output()
                .is_ok_and(|o| {
                    o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "8.9"
                })
        })
}
struct Job {
    root: PathBuf,
    dir: tempfile::TempDir,
    log: Vec<Value>,
    gui: bool,
    saved: Option<PathBuf>,
}
impl Job {
    fn emit(&mut self, e: Value) {
        if self.gui {
            let val = |k: &str| {
                e.get(k)
                    .map(Value::to_string)
                    .unwrap_or_default()
                    .trim_matches('"')
                    .to_owned()
            };
            let t = &e["traffic"];
            let bytes = |key: &str| t[key].as_u64().unwrap_or(0);
            println!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                val("event"),
                val("height"),
                val("first"),
                val("last"),
                val("device"),
                val("file"),
                val("code"),
                val("peer"),
                bytes("header_bytes"),
                bytes("received_bytes"),
                bytes("sent_bytes"),
                bytes("all_bytes"),
                t["complete"] == true
            );
        } else {
            println!("{e}");
        }
        let _ = io::stdout().flush();
        if e["event"] != "node_waiting" {
            self.log.push(e);
        }
    }
    fn get(&self, ev: &str) -> Result<&Value> {
        self.log
            .iter()
            .rev()
            .find(|e| e["event"] == ev)
            .with_context(|| format!("missing {ev}"))
    }
    fn call(&mut self, node: bool, args: &[&str]) -> Result<i32> {
        let exe = self.root.join(if node {
            "runtime/check"
        } else {
            "runtime/point-worker"
        });
        let mut child = Command::new(exe)
            .args(args)
            .current_dir(self.dir.path())
            .process_group(0)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.dir.path())
            .env("TMPDIR", self.dir.path())
            .env(
                "RAYON_NUM_THREADS",
                thread::available_parallelism()?.get().min(12).to_string(),
            )
            .env("LC_ALL", "C.UTF-8")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        let (tx, rx) = mpsc::channel();
        let output = child.stdout.take().unwrap();
        thread::spawn(move || {
            for s in io::BufReader::new(output).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&s) {
                    if v["event"].is_string() && tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let start = Instant::now();
        let timeout = Duration::from_secs(if node { 145 } else { 90600 });
        let mut stage = Instant::now();
        let mut fetching = false;
        loop {
            if STOP.load(Ordering::Relaxed)
                || start.elapsed() > timeout
                || (fetching && stage.elapsed().as_secs() > 66)
            {
                // The child leads a private process group containing only this job.
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                child.wait()?;
                bail!("stopped or timed out");
            }
            match rx.recv_timeout(Duration::from_millis(150)) {
                Ok(mut v) => {
                    if node {
                        v["event"] = json!(format!("node_{}", v["event"].as_str().unwrap()));
                    }
                    fetching = v["event"] == "fetch";
                    stage = Instant::now();
                    self.emit(v)
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    if let Some(status) = child.try_wait()? {
                        return Ok(status.code().unwrap_or(1));
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
    fn run(&mut self, args: &[String]) -> Result<i32> {
        let out = PathBuf::from(&args[2]);
        let n = args[3].parse::<u64>()?;
        let dev = match args[4].as_str() {
            "auto" => {
                if has_cuda() {
                    "cuda"
                } else {
                    "cpu"
                }
            }
            "cuda" => "cuda",
            "cpu" => "cpu",
            _ => bail!("device"),
        };
        let online = match args[5].as_str() {
            "live" => true,
            "local" => false,
            _ => bail!("mode"),
        };
        let mode = match args.get(6).map(String::as_str) {
            Some("--genesis") => "genesis",
            None => "bundled",
            _ => "custom",
        };
        ensure!(
            if mode == "genesis" {
                [62, 64, 80, 96, 128, 256].contains(&n)
            } else {
                (1..=64).contains(&n)
            },
            "range"
        );
        self.emit(json!({"event":"begin","version":"0.3.0","source":mode,"headers":n,"network_check":online,"device":dev}));
        let mut pins = 0;
        for line in include_str!("pins.txt").lines() {
            let (sha, path) = line.split_once("  ").context("pin")?;
            if path.starts_with("runtime/r0vm-") && !path.ends_with(dev) {
                continue;
            }
            if path.ends_with(".gsz") && mode != "bundled" {
                continue;
            }
            ensure!(
                digest(&self.root.join(path))? == sha,
                "checksum mismatch {path}"
            );
            pins += 1;
        }
        ensure!(pins == if mode == "bundled" { 7 } else { 6 }, "pin count");
        if mode == "custom" {
            let p = Path::new(&args[6]);
            let file = fs::symlink_metadata(p)?;
            ensure!(
                file.is_file() && (12..=3 * 1024 * 1024).contains(&file.len()),
                "input"
            );
            let mut data = Vec::new();
            File::open(p)?
                .take(3 * 1024 * 1024 + 1)
                .read_to_end(&mut data)?;
            ensure!(data.len() <= 3 * 1024 * 1024, "input");
            fs::write(self.dir.path().join("input.gsz"), data)?;
        }
        ensure!(
            self.call(false, &[&args[3], dev, mode])? == 0,
            "worker failed"
        );
        let result = self.get("result")?.clone();
        let header = self.get("headers")?;
        let h = result["height"].as_u64().context("height")?;
        let base = self.get("base")?;
        ensure!(
            base["mode"] == mode
                && base["height"].as_u64().and_then(|x| x.checked_add(n)) == Some(h)
                && header["first"] == h - n + 1
                && header["last"] == h
                && header["count"] == n
                && header["hash"] == result["hash"]
                && self.get("device")?["device"] == dev
                && header["source"] == "Grin Mainnet P2P",
            "worker output"
        );
        let path = self.dir.path().join("result.gspoint");
        ensure!(digest(&path)? == result["sha256"], "file digest");
        fs::create_dir_all(&out)?;
        let mut part = tempfile::NamedTempFile::new_in(&out)?;
        io::copy(&mut File::open(&path)?, &mut part)?;
        part.as_file().sync_all()?;
        ensure!(
            digest(part.path())? == result["sha256"] && !STOP.load(Ordering::Relaxed),
            "copy"
        );
        let file = (1..10_000)
            .map(|i| {
                if i == 1 {
                    format!("GrinSight-Mainnet-{h}.gspoint")
                } else {
                    format!("GrinSight-Mainnet-{h}-{i}.gspoint")
                }
            })
            .find(|s| !out.join(s).exists() && !out.join(format!("{s}.json")).exists())
            .context("output folder")?;
        part.persist_noclobber(out.join(&file))?;
        self.saved = Some(out.join(&file));
        self.emit(json!({"event":"saved","file":file}));
        let status = self.call(
            true,
            if online {
                &["result.gspoint", "--timeout", "90"]
            } else {
                &["result.gspoint", "--offline"]
            },
        )?;
        let node = self.get("node_started")?;
        let proof = self.get("node_proof")?;
        let done = &self.get("node_done")?["status"];
        ensure!(
            node["hash"] == result["hash"]
                && node["height"] == h
                && node["peers"] == 0
                && node["work"] == proof["work"]
                && proof["root"] == result["root"]
                && self.get("node_input")?["sha256"] == result["sha256"]
                && self.get("node_input")?["image"] == result["image"],
            "node mismatch"
        );
        if online {
            if status == 2 && done == "incomplete" {
                return Ok(2);
            }
            let next = self.get("node_successor")?;
            ensure!(
                status == 0
                    && done == "live"
                    && next["height"] == h + 1
                    && next["prev_hash"] == result["hash"]
                    && next["prev_root"] == result["root"],
                "successor mismatch"
            );
        } else {
            ensure!(status == 2 && done == "offline", "offline check");
        }
        Ok(0)
    }
}
fn execute() -> Result<i32> {
    let args: Vec<_> = env::args().collect();
    if !matches!(args.len(), 6 | 7) || !matches!(args[1].as_str(), "--json" | "--gui") {
        eprintln!("--json OUTPUT COUNT auto|cpu|cuda live|local [--genesis|POINT]");
        return Ok(64);
    }
    unsafe {
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
    }
    let root = env::current_exe()?
        .parent()
        .and_then(Path::parent)
        .context("install dir")?
        .to_path_buf();
    let mut job = Job {
        root,
        dir: tempfile::tempdir()?,
        log: vec![],
        gui: args[1] == "--gui",
        saved: None,
    };
    let code = job.run(&args).unwrap_or_else(|e| {
        eprintln!("{e:#}");
        if STOP.load(Ordering::Relaxed) {
            3
        } else {
            1
        }
    });
    let tmp = std::mem::replace(&mut job.dir, tempfile::tempdir()?);
    if tmp.close().is_ok() {
        job.emit(json!({"event":"node_cleaned"}))
    } else {
        job.emit(json!({"event":"cleanup_warning"}))
    }
    job.emit(json!({"event":"finish","code":code,"saved":job.saved.is_some()}));
    if let Some(path) = job.saved {
        let mut f = File::create_new(path.with_extension("gspoint.json"))?;
        serde_json::to_writer_pretty(&mut f, &job.log)?;
        f.write_all(b"\n")?;
    }
    Ok(code)
}
fn main() {
    std::process::exit(execute().unwrap_or_else(|e| {
        eprintln!("{e:#}");
        1
    }));
}
