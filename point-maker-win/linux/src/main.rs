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
    output: PathBuf,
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
                if matches!(
                    e["event"].as_str(),
                    Some("kernel_verified" | "kernel_result")
                ) {
                    val("count")
                } else {
                    val("first")
                },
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
        if e["event"] == "checkpoint" {
            self.log
                .retain(|v| v["event"] == "begin" || v["event"] == "plan");
        }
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
            // Allow only the system WSL driver directory after env_clear.
            .envs(Path::new("/usr/lib/wsl/lib/libcuda.so.1").is_file()
                .then_some(("LD_LIBRARY_PATH", "/usr/lib/wsl/lib")))
            .env("HOME", self.dir.path())
            .env("TMPDIR", self.dir.path())
            .env("GSZKR_OUTPUT", &self.output)
            .env(
                "RAYON_NUM_THREADS",
                thread::available_parallelism()?.get().min(12).to_string(),
            )
            .env("LC_ALL", "C.UTF-8")
            .stdin(if args.first() == Some(&"--node") { Stdio::inherit() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .spawn()?;
        let sharing = args.first() == Some(&"--node");
        let (tx, rx) = mpsc::sync_channel(128);
        let output = child.stdout.take().unwrap();
        thread::spawn(move || {
            for s in io::BufReader::new(output).lines().map_while(Result::ok) {
                if sharing {
                    println!("{s}");
                    let _ = io::stdout().flush();
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(&s) {
                    if v["event"].is_string() && tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let mut start = Instant::now();
        let timeout = Duration::from_secs(if node { 145 } else { 90600 });
        let mut stage = Instant::now();
        let mut fetching = false;
        loop {
            if STOP.load(Ordering::Relaxed)
                || (!sharing && start.elapsed() > timeout)
                || (fetching && stage.elapsed().as_secs() > 110)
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
                    if v["event"] == "checkpoint" || v["event"] == "kernel_batch" {
                        start = Instant::now();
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
    fn audit_history(&mut self, pair: bool) -> Result<()> {
        let sha = digest(&self.dir.path().join("input.gsz"))?;
        let rc = self.call(true, &["input.gsz", "--offline"])?;
        let node = self.get("node_started")?;
        let p = self.get("node_proof")?;
        let input = self.get("node_input")?;
        ensure!(
            rc == 2
                && self.get("node_done")?["status"] == "offline"
                && node["peers"] == 0
                && input["sha256"] == sha
                && input["chain"] == "Grin Mainnet"
                && node["height"].as_u64().is_some_and(|h| h >= 62)
                && node["height"] == p["height"]
                && node["hash"] == p["hash"]
                && p["hash"].as_str().is_some_and(|s| s.len() == 64)
                && p["root"].as_str().is_some_and(|s| s.len() == 64)
                && node["work"] == p["work"],
            "header proof or offline start mismatch"
        );
        if pair {
            let k = self.get("kernel_verified")?;
            ensure!(
                k["height"] == node["height"] && k["hash"] == node["hash"],
                "kernel endpoint mismatch"
            );
        }
        Ok(())
    }
    fn run(&mut self, args: &[String]) -> Result<i32> {
        let out = PathBuf::from(&args[2]);
        let audit = args[3] == "check";
        let tip = args[3] == "tip";
        let target = args[3]
            .strip_prefix("--height=")
            .map(str::parse::<u64>)
            .transpose()?;
        let mut n = if audit || tip || target.is_some() {
            1
        } else {
            args[3].parse::<u64>()?
        };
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
        let (scope, source) = match args.get(6).and_then(|v| v.strip_prefix("--scope=")) {
            Some(s) => (s, 7),
            None => ("headers", 6),
        };
        let pair = scope == "headers+kernels";
        let only = scope == "kernels";
        ensure!(
            args.len() <= source + 1 && (scope == "headers" || only || pair) && !(only && online),
            "invalid scope or live check for kernels"
        );
        let mode = match args.get(source).map(String::as_str) {
            Some("--genesis") => "genesis",
            None => "bundled",
            _ => "custom",
        };
        ensure!(
            if let Some(goal) = target {
                pair && (62..=i64::MAX as u64).contains(&goal)
            } else if mode == "genesis" {
                [62, 64, 80, 96, 128, 256].contains(&n) || only && matches!(n, 1 | 2)
            } else {
                (1..=64).contains(&n)
            },
            "range"
        );
        self.emit(json!({"event":"begin","version":"0.4.7","target":target,"operation":if tip{"tip"}else if audit {"check"}else{"prove"},"scope":scope,"source":mode,"headers":if audit || tip || target.is_some(){0}else{n},"network_check":online,"device":dev}));
        ensure!(
            !audit || (mode != "genesis" && !online),
            "check needs a point and local mode"
        );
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
        ensure!(pins == if mode == "bundled" { 13 } else { 12 }, "pin count");
        if tip {
            ensure!(self.call(false, &["--tip"])? == 0, "no peer agreement");
            ensure!(
                self.get("tip")?["peers"].as_u64().unwrap_or(0) >= 3,
                "no peer agreement"
            );
            return Ok(0);
        }
        if target.is_some() {
            self.output = env::current_dir()?.join(&out);
        }
        if mode == "custom" {
            let file = Path::new(&args[source]);
            for name in if pair {
                vec!["input.gsz", "input.gskpoint"]
            } else if only {
                vec!["input.gskpoint"]
            } else {
                vec!["input.gsz"]
            } {
                let other = file.with_extension("gskpoint");
                let p = if pair && name == "input.gskpoint" {
                    other.as_path()
                } else {
                    file
                };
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
                fs::write(self.dir.path().join(name), data)?;
            }
        }
        if audit {
            if scope == "headers" {
                if mode == "bundled" {
                    fs::copy(
                        self.root.join("data/GrinSight-Mainnet-4134220.gsz"),
                        self.dir.path().join("input.gsz"),
                    )?;
                }
                self.audit_history(false)?;
                return Ok(0);
            }
            if mode == "bundled" {
                fs::copy(
                    self.root.join("data/base62.gskpoint"),
                    self.dir.path().join("input.gskpoint"),
                )?;
                if pair {
                    fs::copy(
                        self.root.join("data/base62.gspoint"),
                        self.dir.path().join("input.gsz"),
                    )?;
                }
            }
            let mut params = vec!["--audit-kernels", "input.gskpoint"];
            if pair {
                params.push("input.gsz");
            }
            ensure!(self.call(false, &params)? == 0, "audit failed");
            let v = self.get("kernel_verified")?;
            ensure!(
                v["paired"] == pair
                    && v["sha256"] == digest(&self.dir.path().join("input.gskpoint"))?,
                "audit result"
            );
            if pair {
                self.audit_history(true)?;
            }
            return Ok(0);
        }
        ensure!(
            self.call(false, &[&args[3], dev, mode, scope])? == 0,
            "worker failed"
        );
        let result = self.get("result")?.clone();
        let header = self.get("headers")?;
        let h = result["height"].as_u64().context("height")?;
        let base = self.get("base")?;
        ensure!(
            if let Some(goal) = target {
                let plan = self.get("plan")?;
                let cp = self.get("checkpoint").ok();
                let from = cp.unwrap_or(plan)["height"]
                    .as_u64()
                    .context("step height")?;
                n = goal.checked_sub(from).context("target below base")?;
                (1..=64).contains(&n)
                    && plan["mode"] == mode
                    && plan["target"] == h
                    && h == goal
                    && base["mode"] == if cp.is_some() { "custom" } else { mode }
            } else {
                base["mode"] == mode
            } && base["height"].as_u64().and_then(|x| x.checked_add(n)) == Some(h)
                && header["first"] == h - n + 1
                && header["last"] == h
                && header["count"] == n
                && header["hash"] == result["hash"]
                && self.get("device")?["device"] == dev
                && header["source"] == "Grin Mainnet P2P",
            "worker output"
        );
        let ext = if only { "gskpoint" } else { "gspoint" };
        let kp = self.dir.path().join("result.gskpoint");
        if pair || only {
            let k = self.get("kernel_result")?;
            ensure!(
                k["height"] == h
                    && k["hash"] == result["hash"]
                    && k["count"].as_u64().unwrap_or(0) >= h + 1
                    && digest(&kp)? == k["sha256"],
                "kernel mismatch"
            );
            if pair {
                let verified = self.get("kernel_verified")?;
                ensure!(
                    verified["paired"] == true && verified["sha256"] == k["sha256"],
                    "pair mismatch"
                );
            }
        }
        let path = self.dir.path().join(format!("result.{ext}"));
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
                    format!("GrinSight-Mainnet-{h}.{ext}")
                } else {
                    format!("GrinSight-Mainnet-{h}-{i}.{ext}")
                }
            })
            .find(|s| {
                !out.join(s).exists()
                    && (!pair || !out.join(s).with_extension("gskpoint").exists())
                    && !out.join(format!("{s}.json")).exists()
            })
            .context("output folder")?;
        let sibling = out.join(&file).with_extension("gskpoint");
        if pair {
            let mut k = tempfile::NamedTempFile::new_in(&out)?;
            io::copy(&mut File::open(kp)?, &mut k)?;
            k.as_file().sync_all()?;
            ensure!(
                digest(k.path())? == self.get("kernel_result")?["sha256"]
                    && !STOP.load(Ordering::Relaxed),
                "kernel copy"
            );
            k.persist_noclobber(&sibling)?;
        }
        if let Err(e) = part.persist_noclobber(out.join(&file)) {
            if pair {
                fs::remove_file(&sibling)?;
            }
            return Err(e.into());
        }
        if pair {
            self.emit(json!({"event":"kernel_saved","file":sibling.file_name().unwrap().to_string_lossy()}));
        }
        self.saved = Some(out.join(&file));
        self.emit(json!({"event":"saved","file":file}));
        if only {
            return Ok(0);
        }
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
    let sharing = args.len() == 6
        && matches!(args[5].as_str(), "lan" | "internet")
        && args[1] == "--proof-node"
        && matches!(args[3].as_str(), "auto" | "cpu")
        && matches!(args[4].as_str(), "gui-ru" | "gui-en");
    if !sharing && (!matches!(args.len(), 6..=8) || !matches!(args[1].as_str(), "--json" | "--gui"))
    {
        eprintln!("--json OUTPUT COUNT|--height=N|tip|check auto|cpu|cuda live|local [--scope=headers|kernels|headers+kernels] [--genesis|POINT]");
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
        output: PathBuf::new(),
    };
    if sharing {
        let dev = if args[3] == "auto" && has_cuda() {
            "cuda"
        } else {
            "cpu"
        };
        for line in include_str!("node-pins.txt").lines() {
            let (sha, path) = line.split_once("  ").context("node pin")?;
            if digest(&job.root.join(path))? != sha {
                println!("failure\tSHA-256 mismatch: {path}");
                return Ok(1);
            }
        }
        println!("device\t{dev}   ·   GSZKR v2");
        ensure!(Path::new(&args[2]).is_absolute(), "absolute node path");
        return job.call(
            false,
            &["--node", &args[4], "run", dev, &args[2], &args[5], "auto"],
        );
    }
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
        let mut f = File::create_new(path.with_extension(
            if path.extension().is_some_and(|e| e == "gskpoint") {
                "gskpoint.json"
            } else {
                "gspoint.json"
            },
        ))?;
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
