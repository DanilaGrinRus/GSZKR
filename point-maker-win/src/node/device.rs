// SPDX-License-Identifier: Apache-2.0
//! Which card proves, with which build of the prover, in how large segments.
//!
//! By default everything is found out: `nvidia-smi` names the cards, the folder
//! of the program holds one prover per generation, and the free memory gives the
//! segment. Each of the three can be set by hand.
use super::*;
use std::{path::PathBuf, process::{Command, Stdio}};

/// Free MiB that a segment of 2^po2 needs. Measured on 2026-12-29 with 3.2.0:
/// 2^20 took 10.2 GB, 2^19 5.3 to 6.0 GB, 2^18 3.0 to 3.7 GB. 2^21 is an estimate.
const NEEDS: [(u32, u64); 4] = [(21, 22_000), (20, 10_500), (19, 5_400), (18, 3_500)];
pub(super) const SMALLEST: u32 = 18;
pub(super) const LARGEST: u32 = 21;
/// The processor took 10 GB of ordinary memory with 2^20.
const PROCESSOR: u32 = 19;
const NAME: &str = if cfg!(windows) { "cuda" } else { "r0vm-cuda" };
const NAME_METAL: &str = "r0vm-metal";
const NAME_CPU: &str = if cfg!(windows) { "cpu" } else { "r0vm-cpu" };

pub(super) const NO_CARD: &str = "No usable NVIDIA card. A processor is realistic only for tests: an ordinary one needs 2 to 3 days for one day of blocks. The station hands out the point it has and does not extend it. If the processor is a very powerful one, or for a test, start the station with `cpu`.";
pub(super) const NO_CARD_RU: &str = "Подходящая видеокарта NVIDIA не найдена. На процессоре скорее возможны только тесты: обычному нужно 2-3 суток на одни сутки блоков. Станция раздаёт готовую точку и не продлевает её. Если процессор очень мощный или нужна проверка, запустите станцию с параметром `cpu`.";
pub(super) const ON_CPU: &str = "Proving on the processor. This is meant for tests: an ordinary processor needs 2 to 3 days for one day of blocks and falls behind.";
pub(super) const ON_CPU_RU: &str = "Расчёт идёт на процессоре. Это режим для проверки: обычному процессору нужно 2-3 суток на одни сутки блоков, он будет отставать.";

/// Compute capability: 7.5 is GTX 16 and RTX 20, 8.6 RTX 30, 8.9 RTX 40, 12.0 RTX 50.
type Generation = (u32, u32);

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Card {
    pub index: u32,
    pub uuid: String,
    pub name: String,
    pub total: u64,
    pub free: u64,
    pub driver: String,
    pub generation: Option<Generation>,
}
fn by_name(name: &str) -> Option<Generation> {
    let known = [("RTX 50", (12, 0)), ("RTX 40", (8, 9)), ("RTX 30", (8, 6)), ("RTX 20", (7, 5)), ("GTX 16", (7, 5))];
    known.iter().find(|(n, _)| name.contains(n)).map(|(_, g)| *g)
}
impl Card {
    /// `index, uuid, name, total, free, driver[, compute capability]`
    fn parse(line: &str) -> Option<Self> {
        let f: Vec<_> = line.split(',').map(str::trim).collect();
        if !(6..=7).contains(&f.len()) || !f[1].starts_with("GPU-") {
            return None;
        }
        let told = f.get(6).and_then(|v| v.split_once('.')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
        Some(Self {
            index: f[0].parse().ok()?,
            uuid: f[1].into(),
            name: f[2].into(),
            total: f[3].parse().ok()?,
            free: f[4].parse().ok()?,
            driver: f[5].into(),
            generation: told.or_else(|| by_name(f[2])),
        })
    }
}
fn smi(args: &[&str]) -> Option<String> {
    let places: &[&str] = if cfg!(windows) { &["nvidia-smi.exe", r"C:\Windows\System32\nvidia-smi.exe"] } else { &["nvidia-smi", "/usr/bin/nvidia-smi", "/usr/lib/wsl/lib/nvidia-smi"] };
    places.iter().find_map(|p| {
        let mut c = Command::new(p);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let out = c.args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    })
}
pub(super) fn cards() -> Vec<Card> {
    let ask = |more: &str| smi(&[&format!("--query-gpu=index,uuid,name,memory.total,memory.free,driver_version{more}"), "--format=csv,noheader,nounits"]);
    // Drivers before 2022 do not tell the compute capability.
    let text = ask(",compute_cap").or_else(|| ask("")).unwrap_or_default();
    text.lines().filter_map(Card::parse).collect()
}
/// Used MiB, load in percent, watts, degrees.
pub(super) fn sample(uuid: &str) -> Option<[f64; 4]> {
    let text = smi(&["-i", uuid, "--query-gpu=memory.used,utilization.gpu,power.draw,temperature.gpu", "--format=csv,noheader,nounits"])?;
    let v: Vec<f64> = text.lines().next()?.split(',').map(|x| x.trim().parse().unwrap_or(0.)).collect();
    v.try_into().ok()
}

/// One prover. RISC Zero is replaced by adding a folder, not by a new station:
///
/// ```text
/// provers/ANY-NAME/prover.json   the settings below
/// provers/ANY-NAME/r0vm          the program they name
/// ```
/// ```json
/// {"format":1, "risc0":"3.2.0", "device":"cuda", "generation":"8.9",
///  "os":"linux-x86_64", "program":"r0vm", "sha256":"...",
///  "memory_mb":{"18":3500,"19":5400,"20":10500,"21":22000}, "enabled":true}
/// ```
/// `"files":{"lib/libc.so.6":"..."}` names what else the program needs, so that a
/// prover can bring its own libraries and run on an older system.
/// The programs that are proved are not part of it. A prover that makes other
/// receipts than the wallets check does not pass the trial and is not used.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Build {
    pub kind: Kind,
    /// `None`: a single program from an older package, nothing is known about it.
    generation: Option<Generation>,
    pub version: (u32, u32, u32),
    pub program: PathBuf,
    pub sha256: Option<String>,
    /// Other files of the same folder with their checksums.
    files: Vec<(PathBuf, String)>,
    needs: Vec<(u32, u64)>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Cuda,
    Metal,
    Cpu,
}
fn two(text: &str) -> Option<Generation> {
    let (a, b) = text.split_once('.')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}
fn standard() -> Vec<(u32, u64)> {
    NEEDS.to_vec()
}
impl Build {
    fn settings(dir: &Path) -> Result<Option<Self>> {
        let v: Value = serde_json::from_slice(&read(&dir.join("prover.json"), 1 << 16)?).context("prover.json is not JSON")?;
        let word = |k: &str| v[k].as_str().with_context(|| format!("prover.json: \"{k}\" is missing"));
        ensure!(v["format"] == 1, "prover.json: format 1 is expected, a newer station may know this one");
        if v["enabled"] == false {
            return Ok(None);
        }
        let here = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        ensure!(word("os")? == here, "made for {}, this is {here}", word("os")?);
        let kind = match word("device")? {
            "cuda" => Kind::Cuda,
            "metal" => Kind::Metal,
            "cpu" => Kind::Cpu,
            other => anyhow::bail!("unknown device {other}: cuda, metal or cpu"),
        };
        let generation = if kind == Kind::Cuda { Some(two(word("generation")?).context("generation, for example 8.9")?) } else { None };
        let mut n = word("risc0")?.split('.').map(|x| x.parse::<u32>().ok());
        let (Some(Some(a)), Some(Some(b)), Some(Some(c)), None) = (n.next(), n.next(), n.next(), n.next()) else { anyhow::bail!("risc0, for example 3.2.0") };
        let name = word("program")?;
        ensure!(!name.is_empty() && !name.contains(['/', '\\', ':']) && name != "..", "program: a file in the same folder");
        let digits = |s: &str| -> Result<String> {
            let s = s.to_ascii_lowercase();
            ensure!(s.len() == 64 && hex::decode(&s).is_ok(), "sha256: 64 hexadecimal digits");
            Ok(s)
        };
        let sha256 = digits(word("sha256")?)?;
        let mut files = vec![];
        for (name, sum) in v["files"].as_object().into_iter().flatten() {
            let inside = Path::new(name).components().all(|c| matches!(c, std::path::Component::Normal(_)));
            ensure!(inside && !name.is_empty() && !name.contains(['\\', ':']), "files: only files of the same folder");
            files.push((dir.join(name), digits(sum.as_str().unwrap_or_default())?));
        }
        let mut needs = standard();
        if let Some(m) = v["memory_mb"].as_object() {
            needs = m
                .iter()
                .map(|(k, v)| Some((k.parse().ok().filter(|k| (SMALLEST..=LARGEST).contains(k))?, v.as_u64()?)))
                .collect::<Option<Vec<_>>>()
                .context("memory_mb: segment 18 to 21 and free memory in MB")?;
            ensure!(!needs.is_empty(), "memory_mb is empty");
            needs.sort_unstable_by(|a, b| b.cmp(a));
        }
        Ok(Some(Self { kind, generation, version: (a, b, c), program: dir.join(name), sha256: Some(sha256), files, needs }))
    }
    pub(super) fn release(&self) -> String {
        let (a, b, c) = self.version;
        if self.version == (0, 0, 0) { "unknown".into() } else { format!("{a}.{b}.{c}") }
    }
    /// The checksum from the settings, before the program is started.
    pub(super) fn check(&self) -> Result<()> {
        let sum = |p: &Path| -> Result<String> {
            let mut h = Sha256::new();
            std::io::copy(&mut File::open(p)?, &mut h)?;
            Ok(hex::encode(h.finalize()))
        };
        let have = sum(&self.program).context("the program is missing")?;
        ensure!(self.sha256.as_ref().is_none_or(|s| *s == have), "the program is not the one in prover.json: SHA-256 {have}");
        for (file, wanted) in &self.files {
            let have = sum(file).with_context(|| format!("missing: {}", file.display()))?;
            ensure!(have == *wanted, "{} is not the one in prover.json: SHA-256 {have}", file.display());
        }
        Ok(())
    }
}
#[derive(Debug, Default, PartialEq)]
pub(super) struct Builds {
    all: Vec<Build>,
    /// Folders that cannot be used, and why.
    pub refused: Vec<(PathBuf, String)>,
}
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(dir).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())).collect();
    all.sort_unstable();
    all
}
impl Builds {
    /// `provers/` next to the folder of the program, and single programs in it.
    pub(super) fn find(tools: &Path) -> Self {
        let mut b = Self::default();
        for dir in tools.parent().map(|r| entries(&r.join("provers"))).unwrap_or_default() {
            if !dir.join("prover.json").exists() {
                continue;
            }
            match Build::settings(&dir) {
                Ok(new) => b.all.extend(new),
                Err(e) => b.refused.push((dir, format!("{e:#}"))),
            }
        }
        for p in entries(tools) {
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else { continue };
            let name = name.strip_suffix(std::env::consts::EXE_SUFFIX).unwrap_or(name);
            let of = name.strip_prefix(NAME).and_then(|n| n.strip_prefix("-sm_")).and_then(|n| n.parse::<u32>().ok());
            let (kind, generation) = match (name, of) {
                (NAME, _) => (Kind::Cuda, None),
                (NAME_CPU, _) => (Kind::Cpu, None),
                (NAME_METAL, _) => (Kind::Metal, None),
                (_, Some(n)) => (Kind::Cuda, Some((n / 10, n % 10))),
                _ => continue,
            };
            b.all.push(Build { kind, generation, version: (0, 0, 0), program: p, sha256: None, files: vec![], needs: standard() });
        }
        b
    }
    pub(super) fn drop(&mut self, bad: impl Fn(&Path) -> bool) {
        self.all.retain(|b| !bad(&b.program));
    }
    fn newest(&self, kind: Kind) -> Option<&Build> {
        self.all.iter().filter(|b| b.kind == kind).max_by_key(|b| b.version)
    }
    /// Code for X.Y runs on X.Z with Z not below Y, never on another X. A newer
    /// RISC Zero goes first, then the closest generation.
    fn fit(&self, card: Option<Generation>) -> Option<&Build> {
        let cuda = || self.all.iter().filter(|b| b.kind == Kind::Cuda);
        let own = card.and_then(|c| cuda().filter(|b| b.generation.is_some_and(|g| g.0 == c.0 && g.1 <= c.1)).max_by_key(|b| (b.version, b.generation)));
        // A program without a generation is a guess: only when there is no other.
        own.or_else(|| cuda().find(|b| b.generation.is_none()).filter(|_| cuda().all(|b| b.generation.is_none())))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) enum Mode {
    #[default]
    Auto,
    Cuda,
    Cpu,
}
/// What was set by hand. The default sets nothing.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Wish {
    pub mode: Mode,
    pub card: Option<u32>,
    pub segment: Option<u32>,
}
impl Wish {
    pub(super) fn mode(word: &str) -> Option<Mode> {
        Some(match word {
            "auto" => Mode::Auto,
            "cuda" => Mode::Cuda,
            "cpu" => Mode::Cpu,
            _ => return None,
        })
    }
    /// Takes `card=1` and `segment=19`; says whether the word was one of them.
    pub(super) fn set(&mut self, word: &str) -> Result<bool> {
        match word.split_once('=') {
            Some(("card", v)) => self.card = Some(v.parse().context("card=NUMBER, as nvidia-smi counts")?),
            Some(("segment", v)) => {
                let v = v.parse().context("segment")?;
                ensure!((SMALLEST..=LARGEST).contains(&v), "segment: {SMALLEST} to {LARGEST}");
                self.segment = Some(v);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Choice {
    /// `None` is the processor, or the chip of a Mac.
    pub card: Option<Card>,
    pub build: Build,
    pub segment: u32,
}
impl Choice {
    pub(super) fn json(&self) -> Value {
        let program = self.name();
        match &self.card {
            Some(c) => json!({"device":"cuda","card":c.name,"index":c.index,"memory_mb":c.total,"free_mb":c.free,"driver":c.driver,
                "generation":c.generation.map(|(a,b)|format!("{a}.{b}")),"program":program,"risc0":self.build.release(),"segment":self.segment}),
            None => json!({"device":if self.build.kind==Kind::Metal {"metal"} else {"cpu"},"program":program,"risc0":self.build.release(),"segment":self.segment,"threads":std::thread::available_parallelism().map_or(0,usize::from)}),
        }
    }
    pub(super) fn title(&self) -> String {
        let own = if self.build.kind == Kind::Metal { "Apple Metal" } else { "processor" };
        self.card.as_ref().map_or(own.into(), |c| c.name.clone())
    }
    /// `r0vm` alone says nothing, the folder does.
    pub(super) fn name(&self) -> String {
        let part = |p: Option<&Path>| p.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let file = part(Some(&self.build.program));
        if self.build.sha256.is_some() { format!("{}/{file}", part(self.build.program.parent())) } else { file }
    }
    pub(super) fn apply(&self) {
        crate::SEGMENT_PO2.store(self.segment, std::sync::atomic::Ordering::Relaxed);
        if let Some(c) = &self.card {
            if std::env::var("CUDA_VISIBLE_DEVICES").ok().as_deref() != Some(&c.uuid) {
                std::env::set_var("CUDA_VISIBLE_DEVICES", &c.uuid);
            }
        }
    }
    pub(super) fn prover(&self) -> Result<Box<dyn Prover>> {
        #[cfg(windows)]
        {
            ensure!(cfg!(feature = "cuda") == self.card.is_some(), "device mismatch");
            Ok(Box::new(risc0_zkvm::LocalProver::new("windows")))
        }
        #[cfg(not(windows))]
        Ok(Box::new(risc0_zkvm::ExternalProver::new("external", &self.build.program)))
    }
}

/// The best card, or why there is none. `lower` takes that many steps off a
/// segment that was not set by hand: after a proof failed for want of memory.
pub(super) fn choose(wish: &Wish, cards: &[Card], builds: &Builds, lower: u32) -> std::result::Result<Choice, String> {
    select(cfg!(all(target_os = "macos", target_arch = "aarch64")), wish, cards, builds, lower)
}
fn select(apple: bool, wish: &Wish, cards: &[Card], builds: &Builds, lower: u32) -> std::result::Result<Choice, String> {
    if wish.mode == Mode::Cpu {
        let build = builds.newest(Kind::Cpu).cloned().ok_or_else(|| format!("{NAME_CPU} is missing"))?;
        return Ok(Choice { card: None, build, segment: wish.segment.unwrap_or(PROCESSOR) });
    }
    // On a Mac with an Apple chip. NOT VERIFIED: nothing was measured there yet.
    if apple && wish.mode == Mode::Auto {
        let build = builds.newest(Kind::Metal).cloned().ok_or_else(|| format!("{NAME_METAL} is missing"))?;
        return Ok(Choice { card: None, build, segment: wish.segment.unwrap_or(PROCESSOR.saturating_sub(lower).max(SMALLEST)) });
    }
    if cards.is_empty() {
        return Err("nvidia-smi names no card".into());
    }
    let (mut good, mut why) = (vec![], vec![]);
    for c in cards.iter().filter(|c| wish.card.is_none_or(|n| n == c.index)) {
        let Some(build) = builds.fit(c.generation) else {
            why.push(format!("{}: no prover for this generation", c.name));
            continue;
        };
        let room = build.needs.iter().find(|(_, need)| c.free >= *need).map(|(s, _)| *s);
        let Some(segment) = wish.segment.or(room.map(|s| s.saturating_sub(lower).max(SMALLEST))) else {
            why.push(format!("{}: {} MB of video memory are free, {} are needed", c.name, c.free, build.needs.last().map_or(0, |n| n.1)));
            continue;
        };
        good.push(Choice { card: Some(c.clone()), build: build.clone(), segment });
    }
    if good.is_empty() && why.is_empty() {
        why.push(format!("there is no card {}", wish.card.unwrap_or_default()));
    }
    // More memory allows larger segments; among equals the newer generation is faster.
    good.into_iter()
        .max_by_key(|c| c.card.as_ref().map(|k| (c.segment, k.generation, k.free, std::cmp::Reverse(k.index))))
        .ok_or_else(|| why.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    // The same everywhere, also when the tests run on a Mac.
    fn choose(w: &Wish, c: &[Card], b: &Builds, lower: u32) -> std::result::Result<Choice, String> {
        select(false, w, c, b, lower)
    }
    #[test]
    fn a_mac_with_an_apple_chip_takes_metal() {
        let get = |b: &Builds, lower| select(true, &Wish::default(), &[], b, lower).map(|c| (c.build.kind, c.segment, c.title()));
        let b = builds(&["r0vm-metal", "r0vm-cpu"]);
        assert_eq!(get(&b, 0), Ok((Kind::Metal, 19, "Apple Metal".into())));
        assert_eq!(get(&b, 5).unwrap().1, SMALLEST);
        assert!(get(&all(), 0).unwrap_err().contains("r0vm-metal"));
        let own = Wish { mode: Mode::Cpu, ..Wish::default() };
        assert_eq!(select(true, &own, &[], &b, 0).unwrap().build.kind, Kind::Cpu);
    }
    fn card(line: &str) -> Card {
        Card::parse(line).unwrap()
    }
    fn builds(names: &[&str]) -> Builds {
        let t = tempfile::tempdir().unwrap();
        let t = t.path().join("runtime");
        fs::create_dir_all(&t).unwrap();
        for n in names {
            fs::write(t.join(format!("{}{}", n.replace("r0vm-cuda", NAME).replace("r0vm-cpu", NAME_CPU), std::env::consts::EXE_SUFFIX)), "").unwrap();
        }
        Builds::find(&t)
    }
    fn all() -> Builds {
        builds(&["r0vm-cuda-sm_75", "r0vm-cuda-sm_86", "r0vm-cuda-sm_89", "r0vm-cuda-sm_120", "r0vm-cpu", "r0vm-cuda-sm_x", "verify"])
    }
    fn pick(line: &str, b: &Builds) -> std::result::Result<(String, u32), String> {
        choose(&Wish::default(), &[card(line)], b, 0).map(|c| (c.build.program.file_stem().unwrap().to_string_lossy().replace(NAME, ""), c.segment))
    }
    #[test]
    fn every_generation_gets_its_own_program_and_segment() {
        for (line, program, segment) in [
            ("0, GPU-a, NVIDIA GeForce GTX 1660 SUPER, 6144, 5900, 580.1, 7.5", "-sm_75", 19),
            ("0, GPU-a, NVIDIA GeForce RTX 3060, 12288, 12000, 580.1, 8.6", "-sm_86", 20),
            ("0, GPU-a, NVIDIA GeForce RTX 4070, 12282, 10627, 621.47, 8.9", "-sm_89", 20),
            ("0, GPU-a, NVIDIA GeForce RTX 5060 Ti, 8151, 7900, 580.1, 12.0", "-sm_120", 19),
            ("0, GPU-a, NVIDIA GeForce RTX 5090, 32607, 32000, 580.1, 12.0", "-sm_120", 21),
            // An old driver tells no generation, the name does.
            ("0, GPU-a, NVIDIA GeForce RTX 3050, 8192, 4000, 470.1", "-sm_86", 18),
        ] {
            assert_eq!(pick(line, &all()).unwrap(), (program.to_string(), segment), "{line}");
        }
    }
    #[test]
    fn a_program_of_another_generation_is_never_taken() {
        let b = builds(&["r0vm-cuda-sm_86", "r0vm-cuda"]);
        assert_eq!(pick("0, GPU-a, NVIDIA GeForce RTX 4070, 12282, 12000, 621.47, 8.9", &b).unwrap().0, "-sm_86");
        for line in ["0, GPU-a, Tesla V100, 16384, 16000, 580.1, 7.0", "0, GPU-a, A100, 40960, 40000, 580.1, 8.0", "0, GPU-a, NVIDIA GeForce RTX 5080, 16303, 16000, 580.1, 12.0"] {
            assert!(pick(line, &b).unwrap_err().contains("no prover"), "{line}");
        }
        // The kits so far hold one program without a generation.
        assert_eq!(pick("0, GPU-a, NVIDIA GeForce RTX 5080, 16303, 16000, 580.1, 12.0", &builds(&["r0vm-cuda"])).unwrap().0, "");
    }
    #[test]
    fn no_card_a_small_card_and_a_busy_card_say_why() {
        let none = choose(&Wish::default(), &[], &all(), 0).unwrap_err();
        assert!(none.contains("no card"), "{none}");
        let small = pick("0, GPU-a, NVIDIA GeForce RTX 3050 Ti, 4096, 3000, 580.1, 8.6", &all()).unwrap_err();
        assert!(small.contains("3000 MB"), "{small}");
        for bad in ["", "0, GPU-a, X", "x, GPU-a, X, 1, 1, 1, 8.6", "No devices were found"] {
            assert_eq!(Card::parse(bad), None, "{bad}");
        }
    }
    #[test]
    fn the_better_card_is_taken_unless_one_is_named() {
        let two = [card("0, GPU-a, NVIDIA GeForce GTX 1660, 6144, 5900, 580.1, 7.5"), card("1, GPU-b, NVIDIA GeForce RTX 4090, 24564, 24000, 580.1, 8.9")];
        let get = |w: &Wish, lower| choose(w, &two, &all(), lower).map(|c| (c.card.unwrap().index, c.segment));
        let mut w = Wish::default();
        assert_eq!(get(&w, 0), Ok((1, 21)));
        assert_eq!(get(&w, 1), Ok((1, 20)));
        assert_eq!(get(&w, 9), Ok((1, 18)));
        assert!(w.set("card=0").unwrap() && w.set("segment=18").unwrap() && !w.set("every=60").unwrap());
        assert_eq!(get(&w, 0), Ok((0, 18)));
        w.card = Some(7);
        assert!(get(&w, 0).unwrap_err().contains("no card 7"));
        for bad in ["card=x", "segment=17", "segment=22", "segment="] {
            assert!(Wish::default().set(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn the_processor_only_on_request() {
        let w = Wish { mode: Mode::Cpu, ..Wish::default() };
        let c = choose(&w, &[card("0, GPU-a, NVIDIA GeForce RTX 4070, 12282, 12000, 1, 8.9")], &all(), 0).unwrap();
        assert_eq!((c.card, c.segment), (None, 19));
        assert!(choose(&w, &[], &builds(&[]), 0).is_err());
    }
    #[test]
    fn a_new_prover_is_a_folder_with_settings() {
        let t = tempfile::tempdir().unwrap();
        let tools = t.path().join("runtime");
        fs::create_dir_all(&tools).unwrap();
        fs::write(tools.join(format!("{NAME}-sm_89{}", std::env::consts::EXE_SUFFIX)), "old").unwrap();
        let os = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        let good = json!({"format":1,"risc0":"3.2.0","device":"cuda","generation":"8.6","os":os,"program":"r0vm","sha256":sha(b"new"),"memory_mb":{"18":3000,"20":11000}});
        let put = |name: &str, change: &[(&str, Value)]| {
            let (d, mut v) = (t.path().join("provers").join(name), good.clone());
            fs::create_dir_all(&d).unwrap();
            for (k, x) in change {
                v[*k] = x.clone();
            }
            fs::write(d.join("prover.json"), v.to_string()).unwrap();
            fs::write(d.join("r0vm"), "new").unwrap();
        };
        put("a", &[]);
        put("b", &[("risc0", json!("3.10.1"))]);
        put("off", &[("risc0", json!("9.0.0")), ("enabled", json!(false))]);
        let card = [card("0, GPU-a, NVIDIA GeForce RTX 4070, 12282, 10000, 621.47, 8.9")];
        let mut b = Builds::find(&tools);
        assert_eq!(b.refused, []);
        let get = |b: &Builds| choose(&Wish::default(), &card, b, 0).unwrap();
        let first = get(&b);
        // 3.10.1 is newer than 3.2.0; 10000 MB are too few for its 2^20.
        assert_eq!((first.name(), first.build.release(), first.segment), ("b/r0vm".into(), "3.10.1".into(), 18));
        first.build.check().unwrap();
        fs::write(&first.build.program, "changed").unwrap();
        assert!(first.build.check().unwrap_err().to_string().contains("not the one"));
        // It did not work: the one before it, and in the end the old program.
        b.drop(|p| p == first.build.program);
        assert_eq!(get(&b).name(), "a/r0vm");
        b.drop(|p| p.ends_with("a/r0vm"));
        assert!(get(&b).name().starts_with(NAME));
        for (key, bad, says) in [
            ("format", json!(2), "format 1"), ("os", json!("windows-arm"), "made for"), ("device", json!("opencl"), "unknown device"),
            ("generation", json!("8"), "generation"), ("risc0", json!("3.2"), "risc0"), ("program", json!("../r0vm"), "same folder"),
            ("program", json!(".."), "same folder"), ("sha256", json!("12"), "sha256"), ("memory_mb", json!({"17":1}), "memory_mb"), ("program", Value::Null, "missing"),
        ] {
            put("c", &[(key, bad)]);
            let b = Builds::find(&tools);
            assert!(b.refused.len() == 1 && b.refused[0].1.contains(says), "{key}: {:?}", b.refused);
        }
    }
}
