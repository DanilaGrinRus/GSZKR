// SPDX-License-Identifier: Apache-2.0
//! Offline rebuild only. No peer, Web API, wallet or previous receipt is required.
//! Preflight follows the same framing and host checks, without a prover.
use super::*;
use proof::{field, hint, wcn_state, Programs};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};

pub(super) type Target<'a> = Option<(&'a dyn Prover, &'a Path)>;
const STATEMENT: &[u8; 488] = include_bytes!("anchor51.bin");

/// The cache is untrusted. Accept only a succinct receipt for the exact
/// journal computed locally and the statically pinned guest.
fn cached(
    dir: &Path,
    elf: &[u8],
    expected: &[u8],
    make: impl FnOnce() -> Result<Receipt>,
) -> Result<Receipt> {
    let id = risc0_binfmt::compute_image_id(elf)?;
    let file = dir.join(sha(&[id.as_bytes(), expected].concat()));
    if file.try_exists()? {
        match read(&file, LIMIT).and_then(|raw| load_proof(&raw, expected, elf)) {
            Ok(r) => return Ok(r),
            // Proving again may take long on the home card. Never do it silently.
            Err(e) => event("receipt-rejected", json!({"file":file.display().to_string(),"why":e.to_string()})),
        }
    }
    let r = make()?;
    check(&r, expected, elf)?;
    save(&file, &bincode::serialize(&r)?)?;
    Ok(r)
}

/// Waits for a receipt that is made elsewhere. It is checked like any other
/// one in the cache, and nothing is proved here instead of a wrong one.
fn arrived(dir: &Path, elf: &[u8], expected: &[u8]) -> Result<Receipt> {
    let id = risc0_binfmt::compute_image_id(elf)?;
    let file = dir.join(sha(&[id.as_bytes(), expected].concat()));
    if !file.try_exists()? {
        event("waiting", json!({"file":file.display().to_string()}));
        while !file.try_exists()? {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    load_proof(&read(&file, LIMIT)?, expected, elf)
}

pub(super) struct Series<'a> {
    name: &'static str,
    leaf: &'a [u8],
    join: &'a [u8],
    magic: &'static [u8; 8],
    n: usize,
    target: Target<'a>,
    prev: Option<Receipt>,
    /// First and last state so far, when the joins are made elsewhere.
    folded: Option<(Vec<u8>, Vec<u8>)>,
    pub count: u64,
    /// Write the inputs of the leaves here instead of proving them.
    export: Option<&'a Path>,
}
impl<'a> Series<'a> {
    pub(super) fn new(
        name: &'static str,
        leaf: &'a [u8],
        join: &'a [u8],
        magic: &'static [u8; 8],
        n: usize,
        target: Target<'a>,
    ) -> Self {
        Self {
            name,
            leaf,
            join,
            magic,
            n,
            target,
            prev: None,
            folded: None,
            count: 0,
            export: None,
        }
    }
    pub(super) fn export_to(&mut self, dir: &'a Path) {
        self.export = Some(dir);
    }
    pub(super) fn emit(
        &mut self,
        input: &[u8],
        j: &[u8],
        prefix: Option<&mut Vec<u8>>,
    ) -> Result<()> {
        let n = self.n;
        ensure!(
            j.len() == 8 + 2 * n && num(j, 8 + n) > num(j, 8),
            "bad interval"
        );
        self.count += 1;
        if let Some(dir) = self.export {
            // The name is the key under which `cached` will look the receipt up.
            let id = risc0_binfmt::compute_image_id(self.leaf)?;
            let key = sha(&[id.as_bytes(), j].concat());
            if !dir.join(format!("{key}.in")).try_exists()? {
                save(&dir.join(format!("{key}.exp")), j)?;
                save(&dir.join(format!("{key}.in")), input)?;
            }
            event(
                "job",
                json!({"part":self.name,"batch":self.count,"first":num(j,8),"end":num(j,8+n),
                    "key":key,"image":hex::encode(id.as_bytes()),"bytes":input.len()}),
            );
            return Ok(());
        }
        let Some((prover, dir)) = self.target else {
            return Ok(());
        };
        if self.elsewhere() {
            // Only the ends are kept here. The one receipt for all of it is
            // looked up in `whole` under the journal made of these two states.
            let (first, last) = self
                .folded
                .take()
                .unwrap_or_else(|| (j[8..8 + n].to_vec(), j[8..8 + n].to_vec()));
            ensure!(last == j[8..8 + n], "gap between batches");
            self.folded = Some((first, j[8 + n..].to_vec()));
            if let Some(buf) = prefix {
                let leaf = arrived(dir, self.leaf, j)?;
                field(j, buf);
                field(&bincode::serialize(&leaf)?, buf);
            }
            return Ok(());
        }
        let leaf = cached(dir, self.leaf, j, || {
            event(
                "proving",
                json!({"part":self.name,"batch":self.count,"first":num(j,8),"end":num(j,8+n)}),
            );
            prove(prover, self.leaf, input, j, vec![])
        })?;
        if let Some(buf) = prefix {
            field(j, buf);
            field(&bincode::serialize(&leaf)?, buf);
        }
        let Some(left) = self.prev.take() else {
            self.prev = Some(leaf);
            return Ok(());
        };
        let a = &left.journal.bytes;
        let offset = if a.starts_with(self.magic) { 40 } else { 8 };
        ensure!(
            a.len() == offset + 2 * n && a[offset + n..] == j[8..8 + n],
            "gap between batches"
        );
        let mut expected = self.magic.to_vec();
        expected.extend(risc0_binfmt::compute_image_id(self.join)?.as_bytes());
        expected.extend(&a[offset..offset + n]);
        expected.extend(&j[8 + n..]);
        self.prev = Some(cached(dir, self.join, &expected, || {
            proof::pair(prover, self.join, left, leaf, self.magic, n)
        })?);
        Ok(())
    }
    /// The folder `fold` in the cache says that `rebuild320/fold.py` joins the
    /// receipts as a tree. The balance has few batches and is joined here.
    fn elsewhere(&self) -> bool {
        self.name != "balance" && self.target.is_some_and(|(_, dir)| dir.join("fold").is_dir())
    }
    /// The same check as for joins made here: pinned program, own journal.
    fn whole(&mut self) -> Result<()> {
        let (Some((first, last)), Some((_, dir))) = (self.folded.take(), self.target) else {
            return Ok(());
        };
        let mut expected = self.magic.to_vec();
        expected.extend(risc0_binfmt::compute_image_id(self.join)?.as_bytes());
        expected.extend(first);
        expected.extend(last);
        self.prev = Some(arrived(&dir.join("fold"), self.join, &expected)?);
        Ok(())
    }
    pub(super) fn take(mut self) -> Result<Receipt> {
        self.whole()?;
        self.prev.context("empty proof series")
    }
    pub(super) fn finished(&mut self) -> Result<&Receipt> {
        self.whole()?;
        ensure!(self.count >= 2, "full rebuild requires a join");
        self.prev.as_ref().context("receipt missing")
    }
}

fn read_header(r: &mut impl Read) -> Result<Vec<u8>> {
    let mut n = [0; 2];
    r.read_exact(&mut n)?;
    let n = u16::from_be_bytes(n) as usize;
    ensure!((400..=578).contains(&n), "header length");
    let mut h = vec![0; n];
    r.read_exact(&mut h)?;
    ensure!(width(&h)? == n, "header framing");
    Ok(h)
}
fn read_kernel(k: &mut Kernels, r: &mut impl Read) -> Result<[u8; 114]> {
    let mut raw = [0; 114];
    r.read_exact(&mut raw)?;
    ensure!(
        k.push(&raw),
        "kernel signature or encoding at {}",
        num(&k.state(), 0)
    );
    Ok(raw)
}
fn kernel_input(k: &Kernels, count: u16) -> (Vec<u8>, Vec<u8>) {
    let mut input = count.to_be_bytes().to_vec();
    input.extend(&k.state()[..8]);
    input.push(k.peaks().len() as u8);
    input.extend(k.peaks().concat());
    input.extend(&k.state()[40..73]);
    let mut j = b"GRINK01\0".to_vec();
    j.extend(k.state());
    (input, j)
}
fn kernel_batch(k: &mut Kernels, r: &mut impl Read, count: u16) -> Result<(Vec<u8>, Vec<u8>)> {
    let (mut input, mut j) = kernel_input(k, count);
    let mut hints = Vec::new();
    for _ in 0..count {
        let raw = read_kernel(k, r)?;
        hint(&raw[18..50], &mut hints)?;
        hint(&raw[50..82], &mut hints)?;
        input.extend(raw);
    }
    input.extend(hints);
    j.extend(k.state());
    Ok((input, j))
}

// Never split a kernel list in a joint leaf. A block has at most 13,326
// kernels. Flush before the next block if the worst case would exceed 8 MiB.
pub(super) fn joint_batch(
    h: &mut History,
    k: &mut Kernels,
    headers: &mut impl Read,
    kernels: &mut impl Read,
    goal: u64,
    mut signed: Option<&mut unified::Cursor>,
) -> Result<(Vec<u8>, Vec<u8>)> {
    ensure!(goal > h.height(), "empty joint batch");
    let mut body = k.peaks().concat();
    let mut j = match signed.as_ref() {
        Some(c) => c.start(h, k),
        None => [b"G51LM01\0".as_slice(), &wcn_state(h, k)].concat(),
    };
    let mut input = vec![0u8; 2];
    input.extend(h.context(false));
    let start = h.height();
    let limit = if signed.is_some() {
        unified::MAX_BLOCKS
    } else {
        512
    };
    let mut records = Vec::new();
    let mut sum = None;
    while h.height() < goal
        && h.height() - start < limit
        // Stop after a complete block on busy stretches, keeping room for signature batches.
        && (signed.is_none() || records.len() < 4096 * 114)
        && body.len() + 578 + 13326 * 114 <= 8 * 1024 * 1024
    {
        let wire = read_header(headers)?;
        h.push(&wire)?;
        // A known block on the way keeps a rebuild off a foreign chain.
        ensure!(
            h.height() != BASE || boundary(BASE, &id(&wire), h.work()),
            "another chain at height {BASE}"
        );
        body.extend(&wire);
        let end = num(&wire, 218);
        let before = num(&k.state(), 0);
        let nodes = |n: u64| 2 * n - u64::from(n.count_ones());
        ensure!(
            nodes(before) < end && end <= nodes(before + 13326),
            "kernel count"
        );
        let mut n = before;
        while nodes(n) < end {
            let raw = read_kernel(k, kernels)?;
            body.extend(raw);
            n += 1;
            if signed.is_some() {
                records.extend(raw);
                if n % 1024 == 0 {
                    sum = Some(k.state()[40..73].try_into()?);
                }
            }
        }
        kernels::bound(n, k.root(), &wire)?;
    }
    input[..2].copy_from_slice(&((h.height() - start) as u16).to_be_bytes());
    field(&body, &mut input);
    if let Some(c) = signed.as_mut() {
        c.finish(h, k, &records, sum, h.height() == goal, &mut input, &mut j)?;
    } else {
        j.extend(wcn_state(h, k));
    }
    Ok((input, j))
}

/// Cost controls only. These are leaves, never an accepted M5 point.
pub(super) fn samples(src: &Path, dir: &Path) -> Result<()> {
    let mut file = BufReader::new(File::open(src)?);
    let mut meta = [0u8; 88];
    file.read_exact(&mut meta)?;
    ensure!(&meta[..8] == b"GRINKD01", "kernel dump");
    fs::create_dir(dir)?;
    for n in [48u16, 1024] {
        file.seek(SeekFrom::Start(88))?;
        let mut k = empty()?;
        let (input, j) = kernel_batch(&mut k, &mut file, n)?;
        let early = include_bytes!("../../assets/early.kernels");
        let size = (n as usize * 114).min(early.len());
        ensure!(
            input[44..44 + size] == early[..size],
            "wrong Mainnet prefix"
        );
        save(&dir.join(format!("first-{n}.input")), &input)?;
        save(&dir.join(format!("first-{n}.expected")), &j)?;
    }
    Ok(())
}

fn empty() -> Result<Kernels> {
    Kernels::new(0, vec![], &[0; 33]).context("kernel genesis")
}

/// `prefix.headers` and `kernels.dump` that end at the same block.
struct Raw {
    headers: BufReader<File>,
    kernels: BufReader<File>,
    tip: Vec<u8>,
    count: u64,
}
impl Raw {
    /// Both readers stand behind their genesis: headers after the first header,
    /// kernels before the first kernel.
    fn open(src: &Path) -> Result<Self> {
        let mut kernels = BufReader::new(File::open(src.join("kernels.dump"))?);
        let mut meta = [0u8; 88];
        kernels.read_exact(&mut meta)?;
        let mut headers = BufReader::new(File::open(src.join("prefix.headers"))?);
        let mut tail = vec![0; 2 * (2 + 578)];
        headers.seek(SeekFrom::End(-(tail.len() as i64)))?;
        headers.read_exact(&mut tail)?;
        // The length of the last header follows from the kernel file's block hash.
        let tip = (400..=578)
            .map(|n| &tail[tail.len() - n - 2..])
            .find(|t| {
                u16::from_be_bytes([t[0], t[1]]) as usize == t.len() - 2
                    && width(&t[2..]).is_ok_and(|w| w == t.len() - 2)
                    && id(&t[2..])[..] == meta[16..48]
            })
            .context("headers and kernels end at different blocks")?[2..]
            .to_vec();
        let size = kernels.get_ref().metadata()?.len();
        ensure!(size > 88 && (size - 88) % 114 == 0, "kernel dump length");
        let count = (size - 88) / 114;
        ensure!(
            &meta[..8] == b"GRINKD01"
                && meta[8..16] == tip[2..10]
                && meta[48..56] == tip[218..226]
                && meta[56..] == tip[146..178]
                && num(&tip, 218) == bridge::nodes(count),
            "incomplete kernel dump"
        );
        ensure!(
            boundary(num(&tip, 2), &id(&tip), num(&tip, 226)),
            "a point ends at {BASE} or later and has more work"
        );
        headers.rewind()?;
        ensure!(read_header(&mut headers)? == GENESIS, "wrong genesis");
        Ok(Self {
            headers,
            kernels,
            tip,
            count,
        })
    }
}

/// The output snapshot next to the other files, or the one of the kit.
fn snapshot(root: &Path, src: &Path) -> Result<PathBuf> {
    let own = src.join("rangeproofs.dump");
    Ok(if own.try_exists()? {
        own
    } else {
        root.join("data/node/rangeproofs.dump")
    })
}

/// Moves the three public files to a later block: `raw-forward RAW NEW HEIGHT SOURCE`.
/// Downloaded blocks are kept in NEW.blocks, so a broken download continues.
/// All three roots of the new block are recomputed before anything is written.
pub(super) fn forward(root: &Path, src: &Path, dst: &Path, goal: u64, source: &str) -> Result<()> {
    ensure!(!dst.try_exists()?, "destination already exists");
    let mut raw = Raw::open(src)?;
    let mut h = History::genesis()?;
    while h.height() < num(&raw.tip, 2) {
        h.push(&read_header(&mut raw.headers)?)?;
    }
    ensure!(h.tip() == raw.tip, "header chain");
    let mut peaks: Vec<[u8; 32]> = vec![];
    for i in 0..raw.count {
        let mut record = [0; 114];
        raw.kernels.read_exact(&mut record)?;
        let mut pos = bridge::nodes(i);
        let mut node = bridge::hash(&[&pos.to_be_bytes(), &record]);
        for _ in 0..i.trailing_ones() {
            pos += 1;
            node = bridge::hash(&[&pos.to_be_bytes(), &peaks.pop().context("peak")?, &node]);
        }
        peaks.push(node);
    }
    // The sum of the old excesses is not needed here and is left at zero.
    let mut k = Kernels::new(raw.count, peaks, &[0; 33]).context("kernel peaks")?;
    kernels::bound(raw.count, k.root(), h.tip())?;
    let mut d = ranges::Ledger::open(&snapshot(root, src)?)?;
    ensure!(d.is_of(h.tip()), "the output snapshot belongs to another block");
    ensure!(goal > h.height(), "the files already reach {}", h.height());
    let store = dst.with_extension("blocks");
    fs::create_dir_all(&store)?;
    let (mut heads, mut records) = (vec![], vec![]);
    while h.height() < goal {
        let count = (goal - h.height()).min(64) as usize;
        let file = store.join(format!("{}-{count}", h.height() + 1));
        let kept = read(&file, unified::STORE).ok().and_then(|b| unified::unframe(&b).ok());
        let fresh = kept.is_none();
        let (hs, blocks) = match kept {
            Some(pair) => pair,
            None if source == "@mainnet" => unified::online(&h, &k, count, None)?,
            None => unified::local_blocks(Path::new(source), h.height(), count)?,
        };
        ensure!(hs.len() == count && blocks.len() == count, "incomplete blocks");
        for (head, b) in hs.iter().zip(&blocks) {
            h.push(head)?;
            if let Err(e) = kernels::append(&mut k, &b.kernels, head) {
                // One bad peer must not block the download for good.
                let file = Path::new(source).join(format!("{}.block", h.height()));
                if fresh && file.is_file() {
                    fs::rename(&file, file.with_extension("bad"))?;
                    anyhow::bail!("bad body of block {}, set aside; run fetch-blocks.py again: {e}", h.height());
                }
                return Err(e);
            }
            heads.extend((head.len() as u16).to_be_bytes());
            heads.extend(head);
            records.extend(&b.kernels);
        }
        let mut delta = vec![];
        ranges::record(&mut delta, &blocks);
        d.apply(&delta, count as u64)?;
        if fresh {
            save(&file, &unified::frame(&hs, &blocks))?;
        }
        event("forward", json!({"height":h.height(),"goal":goal,"stored":!fresh}));
    }
    let tip = h.tip();
    ensure!(
        boundary(goal, &id(tip), h.work()),
        "another chain or too little work"
    );
    d.check(tip)?;
    let part = dst.with_extension("part");
    fs::create_dir(&part).context("remove the unfinished .part folder first")?;
    fs::copy(src.join("prefix.headers"), part.join("prefix.headers"))?;
    let mut f = fs::OpenOptions::new().append(true).open(part.join("prefix.headers"))?;
    f.write_all(&heads)?;
    f.sync_all()?;
    let mut f = std::io::BufWriter::new(File::create_new(part.join("kernels.dump"))?);
    f.write_all(b"GRINKD01")?;
    f.write_all(&tip[2..10])?;
    f.write_all(&id(tip))?;
    f.write_all(&tip[218..226])?;
    f.write_all(&tip[146..178])?;
    raw.kernels.seek(SeekFrom::Start(88))?;
    std::io::copy(&mut raw.kernels, &mut f)?;
    f.write_all(&records)?;
    f.into_inner()?.sync_all()?;
    d.save(tip, &part.join("rangeproofs.dump"))?;
    fs::rename(&part, dst)?;
    event("moved", json!({"height":goal,"hash":hex::encode(id(tip)),"work":h.work()}));
    Ok(())
}

pub(super) fn run(
    tools: &Path,
    programs: &Programs,
    src: &Path,
    target: Target<'_>,
    legacy: bool,
    export: Option<&Path>,
) -> Result<()> {
    ensure!(export.is_none() || (target.is_none() && !legacy), "export takes no prover");
    let root = tools.parent().context("runtime")?;
    // The end of the rebuild is wherever the three public files end.
    let Raw {
        mut headers,
        mut kernels,
        tip,
        count: n,
    } = Raw::open(src)?;
    let (tip, height) = (&tip[..], num(&tip, 2));
    let (hr, kr) = (&mut headers, &mut kernels);
    ensure!(
        !legacy || height == BASE,
        "the split profile ends at {BASE} only"
    );
    let d = ranges::Ledger::open(&snapshot(root, src)?)?;
    ensure!(d.is_of(tip), "the output snapshot belongs to another block");
    let bitmap = d.check(tip)?;
    if let Some((_, dir)) = target {
        ensure!(!dir.join("base-set").try_exists()?, "finished set exists");
        fs::create_dir_all(dir)?;
    }
    if !legacy {
        let images = unified::Images::load(root)?;
        let mut history = Series::new(
            "M3+M5+M5.1",
            &images.leaf,
            &images.join,
            unified::JOIN,
            unified::WIDTH,
            target,
        );
        history.export = export;
        let mut k = empty()?;
        let genesis = read_kernel(&mut k, kr)?;
        ensure!(
            &genesis
                == include_bytes!("../../assets/early.kernels")
                    .first_chunk::<114>()
                    .unwrap(),
            "wrong genesis kernel"
        );
        kernels::bound(1, k.root(), GENESIS)?;
        let mut cursor = unified::Cursor::genesis();
        let mut h = History::genesis()?;
        ensure!(
            wcn_state(&h, &k) == *include_bytes!("s0.bin"),
            "unified genesis"
        );
        while h.height() < height {
            let (input, j) = joint_batch(&mut h, &mut k, hr, kr, height, Some(&mut cursor))?;
            history.emit(&input, &j, None)?;
        }
        ensure!(
            hr.read(&mut [0])? == 0
                && kr.read(&mut [0])? == 0
                && h.tip() == tip
                && (height != BASE || wcn_state(&h, &k) == STATEMENT[264..])
                && cursor.closed(&k),
            "full signed history endpoint"
        );
        let mut range = Series::new("M6", &programs.r, &programs.rj, b"GRINRR1\0", 144, target);
        range.export = export;
        let result = ranges::rebuild(&d, &bitmap, &mut range, target.is_some())?;
        event(
            "plan",
            json!({"height":height,"kernels":n,"combined":history.count,"M6":range.count,"proved":target.is_some()}),
        );
        if let Some((prover, dir)) = target {
            let (r, prefixes) = result.context("missing M6")?;
            m6::open_point(&r)?;
            let mut side = &r[8..];
            ranges::field(&mut side)?;
            let proof = unified::seal(
                &images,
                prover,
                history.take()?,
                range.take()?,
                None,
                &[],
                h.tip(),
            )?;
            let point = unified::Point::new(tools, &images, proof, &h, &k, side.to_vec())?;
            save(&dir.join("prefixes.bin"), &prefixes)?;
            point.install(&dir.join("base-set"), "base", None)?;
            event(
                "rebuilt",
                json!({"height":height,"file":"base-set/base.gszkr","unified":true,"network":false}),
            );
        }
        return Ok(());
    }
    let mut history = Series::new(
        "M5.1",
        &programs.w,
        &programs.from_genesis,
        b"G51JM01\0",
        224,
        target,
    );
    let mut k = empty()?;
    read_kernel(&mut k, kr)?;
    kernels::bound(1, k.root(), GENESIS)?;
    let mut h = History::genesis()?;
    while h.height() < BASE {
        let (input, j) = joint_batch(&mut h, &mut k, hr, kr, BASE, None)?;
        history.emit(&input, &j, None)?;
    }
    ensure!(
        hr.read(&mut [0u8])? == 0 && kr.read(&mut [0u8])? == 0,
        "trailing history data"
    );
    ensure!(
        wcn_state(&h, &k) == STATEMENT[264..] && h.tip() == tip,
        "wrong joint statement"
    );
    kr.seek(SeekFrom::Start(88))?;
    let mut kernel = Series::new("M5", &programs.k, &programs.kj, b"GRINKR1\0", 105, target);
    let mut s = empty()?;
    let mut remain = n;
    while remain > 0 {
        let count = remain.min(1024) as u16;
        let (input, j) = kernel_batch(&mut s, kr, count)?;
        kernel.emit(&input, &j, None)?;
        remain -= u64::from(count);
    }
    ensure!(
        k.state() == s.state() && k.peaks() == s.peaks(),
        "M5 and M5.1 disagree"
    );
    let mut ranges = Series::new("M6", &programs.r, &programs.rj, b"GRINRR1\0", 144, target);
    let result = ranges::rebuild(&d, &bitmap, &mut ranges, target.is_some())?;
    event(
        "plan",
        json!({"height":BASE,"kernels":n,"M5.1":history.count,"M5":kernel.count,"M6":ranges.count,"proved":target.is_some()}),
    );
    if let Some((prover, dir)) = target {
        let (r, prefixes) = result.context("missing M6")?;
        let kp = kernels::pack(&s, kernel.finished()?)?;
        m5::open_point(&kp)?;
        m6::open_point(&r)?;
        let merged = history.finished()?;
        ensure!(
            merged.journal.bytes[40..] == STATEMENT[40..],
            "wrong history endpoint"
        );
        save(&dir.join("joint.bin"), &bincode::serialize(merged)?)?;
        save(&dir.join("base.gskpoint"), &kp)?;
        save(&dir.join("base.gsrpoint"), &r)?;
        save(&dir.join("prefixes.bin"), &prefixes)?;
        proof::anchor(tools, programs, prover, dir, &dir.join("base-set"))?;
        event(
            "rebuilt",
            json!({"height":BASE,"prefix_sha256":sha(&prefixes),"network":false}),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_two_joint_leaves_match_independent_mainnet_vectors() {
        let mut headers = &include_bytes!("../../assets/early.headers")[..];
        let mut kernels = &include_bytes!("../../assets/early.kernels")[..];
        assert_eq!(read_header(&mut headers).unwrap(), GENESIS);
        let mut h = History::genesis().unwrap();
        let mut k = empty().unwrap();
        read_kernel(&mut k, &mut kernels).unwrap();
        let v = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pilot049/vectors");
        for i in 1..=2 {
            let (input, j) =
                joint_batch(&mut h, &mut k, &mut headers, &mut kernels, i, None).unwrap();
            let base = v.join(format!("m51-{}-{i}", i - 1));
            assert_eq!(input, fs::read(base.with_extension("in")).unwrap());
            assert_eq!(j, fs::read(base.with_extension("expected")).unwrap());
        }
        let mut k2 = empty().unwrap();
        let mut raw = &include_bytes!("../../assets/early.kernels")[..];
        let (input, j) = kernel_batch(&mut k2, &mut raw, 3).unwrap();
        assert_eq!(input.len(), 44 + 3 * (114 + 64));
        assert_eq!(k.state(), k2.state());
        assert_eq!(&j[113..], &k.state());
    }
    #[test]
    fn a_broken_coinbase_stops_the_planner() {
        let mut headers = &include_bytes!("../../assets/early.headers")[..];
        let _ = read_header(&mut headers).unwrap();
        let mut raw = include_bytes!("../../assets/early.kernels").to_vec();
        raw[225] ^= 1;
        let mut kernels = raw.as_slice();
        let mut k = empty().unwrap();
        read_kernel(&mut k, &mut kernels).unwrap();
        assert!(joint_batch(
            &mut History::genesis().unwrap(),
            &mut k,
            &mut headers,
            &mut kernels,
            1,
            None
        )
        .is_err());
    }
}
