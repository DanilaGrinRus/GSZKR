// SPDX-License-Identifier: Apache-2.0
//! Combined proof. Cached children and local continuation data are untrusted.
use super::*;
use gszkr_point_file::{self as file, Profile};
#[allow(dead_code)]
#[path = "../../../node-guests/unified/src/layout.rs"]
mod layout;
use layout::{CLOSED, GROUP, JOURNAL, K, LEAF, ROOT};
pub(super) use layout::{JOIN, MAX_BLOCKS, WIDTH};
use proof::{field, wcn_state};
use service::DELTA_LIMIT;
const ROOT_ID: &str = "d16096b2e87670ee1ad7c830b34454057335abcf593cc35cc20bbe09fefde0d3";
pub(super) struct Images {
    pub leaf: Vec<u8>,
    pub join: Vec<u8>,
    root: Vec<u8>,
}
impl Images {
    pub(super) fn load(dir: &Path) -> Result<Self> {
        let load = |name: &str, sha: &str, pin: &str| -> Result<Vec<u8>> {
            let elf = data(dir, &format!("node/unified_{name}.elf"), sha)?;
            ensure!(
                hex::encode(risc0_binfmt::compute_image_id(&elf)?.as_bytes()) == pin,
                "unified image: {name}"
            );
            Ok(elf)
        };
        Ok(Self {
            leaf: load(
                "leaf",
                "a58cec4c56fe3eb5162018c7d5b1b90e195962e1b8e8529566b8594a153ad86d",
                "81d808d796676ce1555a944cba6add73149c49534de335e2c746c97476a954cc",
            )?,
            join: load(
                "join",
                "4e3f297d34a9750a22921dd69a3d8c008ddef0afa4d8da656cd89d3bb8ef26a2",
                "9f17bf7bee5904f0c0bc67b80462a71fa97f19ac6a55e4735981fcdc07d11fea",
            )?,
            root: load(
                "root",
                "1bcc1ad8388258184795dd25dbbd879d48de920aaafd45e9a609c40f82429f2a",
                ROOT_ID,
            )?,
        })
    }
}
pub(super) fn candidate(prefix: &Path) -> Result<Option<PathBuf>> {
    if prefix
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("gszlab"))
    {
        return Ok(None);
    }
    let f = if prefix
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("gszkr"))
    {
        prefix.to_path_buf()
    } else {
        prefix.with_extension("gszkr")
    };
    if f.try_exists()? && file::is_unified(&f)? {
        Ok(Some(f))
    } else {
        Ok(None)
    }
}

/// Preserve M5 groups from genesis even if a header batch ends mid-group.
pub(super) struct Cursor {
    sum: [u8; 33],
    tail: Vec<u8>,
}
impl Cursor {
    pub(super) fn genesis() -> Self {
        Self {
            sum: [0; 33],
            tail: vec![],
        }
    }
    pub(super) fn start(&self, h: &History, k: &Kernels) -> Vec<u8> {
        let mut j = LEAF.to_vec();
        j.extend(layout::state(&wcn_state(h, k), &self.sum, &self.tail));
        j
    }
    pub(super) fn finish(
        &mut self,
        h: &History,
        k: &Kernels,
        records: &[u8],
        at_group: Option<[u8; 33]>,
        close: bool,
        input: &mut Vec<u8>,
        j: &mut Vec<u8>,
    ) -> Result<()> {
        input.extend(self.sum);
        input.extend(((self.tail.len() / K) as u16).to_be_bytes());
        let counts = input.len();
        input.extend([0; 2]);
        input.extend(&self.tail);
        if num(j, 8) == 0 {
            self.tail
                .extend(&include_bytes!("../../assets/early.kernels")[..K]);
        }
        self.tail.extend(records);
        // Leave an incomplete group of 1,024 for the next batch, except at the end.
        let waiting = self.tail.len() / K;
        let left = if close {
            0
        } else {
            K * waiting.min((num(&k.state(), 0) % GROUP as u64) as usize)
        };
        input[counts..counts + 2].copy_from_slice(&((left / K) as u16).to_be_bytes());
        let cut = self.tail.len() - left;
        for item in self.tail[..cut].chunks_exact(K) {
            proof::hint(&item[18..50], input)?;
            proof::hint(&item[50..82], input)?;
        }
        if left == 0 {
            self.sum = k.state()[40..73].try_into()?;
        } else if cut > 0 {
            self.sum = at_group.context("missing signed group")?;
        }
        self.tail = self.tail.split_off(cut);
        j.extend(layout::state(&wcn_state(h, k), &self.sum, &self.tail));
        Ok(())
    }
    pub(super) fn closed(&self, k: &Kernels) -> bool {
        self.tail.is_empty() && self.sum == k.state()[40..73]
    }
}

pub(super) struct Point {
    pub receipt: Receipt,
    pub state: History,
    kernels: Kernels,
    side: Vec<u8>,
}
impl Point {
    pub(super) fn new(
        tools: &Path,
        images: &Images,
        receipt: Receipt,
        h: &History,
        k: &Kernels,
        side: Vec<u8>,
    ) -> Result<Self> {
        Self::validate(
            tools,
            images,
            receipt,
            &h.context(true),
            &k.peaks().concat(),
            side,
        )
    }
    /// The same point under the receipt that also proves its balance.
    pub(super) fn balanced(&self, tools: &Path, elf: &[u8], receipt: Receipt) -> Result<Self> {
        ensure!(
            receipt.journal.bytes[40..] == self.receipt.journal.bytes[40..],
            "the balanced receipt names another point"
        );
        Self::validate_as(
            tools,
            (gszkr_balance_core::ROOT, elf, "--balanced-stdin"),
            receipt,
            &self.state.context(true),
            &self.kernels.peaks().concat(),
            self.side.clone(),
        )
    }
    fn validate(
        tools: &Path,
        images: &Images,
        receipt: Receipt,
        context: &[u8],
        peaks: &[u8],
        side: Vec<u8>,
    ) -> Result<Self> {
        ensure!(
            receipt.journal.bytes.get(8..40).map(hex::encode).as_deref() == Some(ROOT_ID),
            "unified root identity"
        );
        Self::validate_as(tools, (ROOT, &images.root, "--unified-stdin"), receipt, context, peaks, side)
    }
    fn validate_as(
        tools: &Path,
        (tag, elf, mode): (&[u8; 8], &[u8], &str),
        receipt: Receipt,
        context: &[u8],
        peaks: &[u8],
        side: Vec<u8>,
    ) -> Result<Self> {
        let image = risc0_binfmt::compute_image_id(elf)?;
        let j = &receipt.journal.bytes;
        ensure!(
            j.len() == JOURNAL && &j[..8] == tag && &j[8..40] == image.as_bytes(),
            "unified root domain"
        );
        check(&receipt, j, elf)?;
        let j = &j[40..];
        let state = History::from_context(context)?;
        let h = state.tip();
        ensure!(
            boundary(state.height(), &id(h), state.work())
                && state.agrees_with(BASE, BASE_HASH, BASE_WORK),
            "Mainnet boundary"
        );
        let n = num(j, 144);
        ensure!(
            peaks.len() == n.count_ones() as usize * 32 && n <= u64::MAX / 2,
            "kernel peaks"
        );
        let p = peaks
            .chunks_exact(32)
            .map(|v| v.try_into().unwrap())
            .collect();
        let kernels = Kernels::new(n, p, &j[224..CLOSED]).context("excess sum")?;
        kernels::bound(n, kernels.root(), h)?;
        ensure!(
            wcn_state(&state, &kernels) == j[..224],
            "history continuation"
        );
        let outputs: &[u8; 144] = j[CLOSED..].try_into()?;
        let mut rest = &side[..];
        let body = ranges::field(&mut rest)?;
        m6::check_continuation(outputs, body, rest)?;
        ensure!(
            bridge::nodes(num(outputs, 0)) == num(h, 210)
                && state::header_output_root(outputs) == h[82..114]
                && outputs[40..72] == h[114..146],
            "output roots"
        );
        let mut raw = Vec::new();
        field(&bincode::serialize(&receipt)?, &mut raw);
        raw.extend(b"GRINCTX1");
        raw.extend(context);
        independent_check(tools, &raw, &state, mode, &hex::encode(image.as_bytes()))?;
        event(
            "verified",
            json!({"height":state.height(),"hash":hex::encode(id(h)),"work":state.work(),"kernels":n,
            "unspent":num(outputs,104),"leaves":num(outputs,0),"unified":true}),
        );
        Ok(Self {
            receipt,
            state,
            kernels,
            side,
        })
    }
    pub(super) fn open(tools: &Path, images: &Images, path: &Path) -> Result<Self> {
        let [raw, continuation, side] = file::open(Profile::Unified, path)?;
        let receipt = succinct::decode(&raw).map_err(anyhow::Error::msg)?;
        let mut peaks = &continuation[..];
        let ctx = ranges::field(&mut peaks)?;
        Self::validate(tools, images, receipt, ctx, peaks, side)
    }
    /// The bytes of a balanced point, with `elf` as its last program.
    pub(super) fn open_balanced(tools: &Path, elf: &[u8], bytes: &[u8]) -> Result<Self> {
        let [raw, continuation, side] = file::decode(Profile::Unified, bytes)?;
        let receipt = succinct::decode(&raw).map_err(anyhow::Error::msg)?;
        let mut peaks = &continuation[..];
        let ctx = ranges::field(&mut peaks)?;
        Self::validate_as(tools, (gszkr_balance_core::ROOT, elf, "--balanced-stdin"), receipt, ctx, peaks, side)
    }
    pub(super) fn install(&self, dir: &Path, name: &str, delta: Option<&[u8]>) -> Result<()> {
        let sum = delta.map(sha);
        match (delta, &sum) {
            (Some(d), Some(s)) => self.install_with(dir, name, &[("changes.bin", d), ("changes.sha256", s.as_bytes())]),
            _ => self.install_with(dir, name, &[]),
        }
    }
    pub(super) fn install_with(&self, dir: &Path, name: &str, more: &[(&str, &[u8])]) -> Result<()> {
        let mut second = Vec::new();
        field(&self.state.context(true), &mut second);
        second.extend(self.kernels.peaks().concat());
        let raw = bincode::serialize(&self.receipt)?;
        file::directory(dir, |stage| {
            file::write_new(
                &stage.join(name).with_extension("gszkr"),
                Profile::Unified,
                [&raw, &second, &self.side],
            )?;
            for (file, bytes) in more {
                save(&stage.join(file), bytes)?;
            }
            Ok(())
        })
    }
}

fn child(
    input: &mut Vec<u8>,
    j: &[u8],
    leaf: &[u8; 8],
    branch: &[u8; 8],
    width: usize,
) -> Result<usize> {
    let offset = if j.starts_with(leaf) {
        8
    } else {
        ensure!(j.starts_with(branch), "child type");
        40
    };
    ensure!(j.len() == offset + 2 * width, "child journal length");
    input.push(u8::from(offset == 40));
    input.extend(j);
    Ok(offset)
}
pub(super) fn seal(
    images: &Images,
    prover: &dyn Prover,
    h: Receipt,
    r: Receipt,
    old: Option<&Receipt>,
    witness: &[u8],
    tip: &[u8],
) -> Result<Receipt> {
    let id = risc0_binfmt::compute_image_id(&images.root)?;
    let mut input = id.as_bytes().to_vec();
    let mode = if old.is_some() { 1 } else { 0 };
    #[cfg(test)]
    let lab = hex::encode(id.as_bytes())
        == "48f7b16dcabbdbcb9fed7def4db8292d2d74c4249452bce5bd9e22c3d9650fa0";
    #[cfg(not(test))]
    let lab = false;
    ensure!(
        lab || hex::encode(id.as_bytes()) == ROOT_ID,
        "root identity"
    );
    let mode = if lab && mode == 0 { 2 } else { mode };
    input.push(mode);
    let mut expected = if lab {
        b"GSLAB901".to_vec()
    } else {
        ROOT.to_vec()
    };
    expected.extend(id.as_bytes());
    let j = &h.journal.bytes;
    let off = child(&mut input, j, LEAF, JOIN, WIDTH)?;
    ensure!(
        j[off + CLOSED..off + WIDTH] == [0; 34] && j[off + WIDTH + CLOSED..] == [0; 34],
        "unverified signatures"
    );
    expected.extend(&j[off + WIDTH..off + WIDTH + CLOSED]);
    let roff = child(
        &mut input,
        &r.journal.bytes,
        b"GRINRP1\0",
        b"GRINRR1\0",
        144,
    )?;
    expected.extend(&r.journal.bytes[roff + 144..]);
    let mut assumptions = vec![h, r];
    if let Some(p) = old {
        check(p, &p.journal.bytes, &images.root)?;
        input.extend(&p.journal.bytes);
        assumptions.push(p.clone());
    }
    if mode != 0 {
        field(witness, &mut input);
    } else {
        ensure!(witness.is_empty(), "unexpected witness");
    }
    wire(tip, &mut input);
    prove(prover, &images.root, &input, &expected, assumptions)
}

/// Upper bound of a stored group of up to 64 downloaded blocks.
pub(super) const STORE: usize = 256 * 1024 * 1024;
/// Blocks on disk: for each block its header, inputs, outputs and kernels.
pub(super) fn frame(hs: &[Vec<u8>], blocks: &[peers::Block]) -> Vec<u8> {
    let mut out = vec![];
    for (h, b) in hs.iter().zip(blocks) {
        field(h, &mut out);
        field(&b.inputs.concat(), &mut out);
        field(&b.outputs.concat(), &mut out);
        field(&b.kernels, &mut out);
    }
    out
}
pub(super) fn unframe(mut raw: &[u8]) -> Result<(Vec<Vec<u8>>, Vec<peers::Block>)> {
    let (mut hs, mut blocks) = (vec![], vec![]);
    while !raw.is_empty() {
        hs.push(ranges::field(&mut raw)?.to_vec());
        let (i, o) = (ranges::field(&mut raw)?, ranges::field(&mut raw)?);
        ensure!(i.len() % 33 == 0 && o.len() % 710 == 0, "stored block");
        blocks.push(peers::Block {
            inputs: i.chunks_exact(33).map(|c| c.try_into().unwrap()).collect(),
            outputs: o.chunks_exact(710).map(|c| c.to_vec()).collect(),
            kernels: ranges::field(&mut raw)?.to_vec(),
        });
    }
    Ok((hs, blocks))
}

pub(super) fn local_blocks(
    folder: &Path,
    start: u64,
    count: usize,
) -> Result<(Vec<Vec<u8>>, Vec<peers::Block>)> {
    ensure!(
        (1..=MAX_BLOCKS as usize).contains(&count),
        "batch size must be 1..1024"
    );
    let mut headers = vec![];
    let mut blocks = vec![];
    let mut bytes = 0;
    for i in 1..=count {
        let n = start.checked_add(i as u64).context("height")?;
        let raw = read(&folder.join(format!("{n}.block")), 8 * 1024 * 1024)?;
        bytes += raw.len();
        ensure!(bytes <= DELTA_LIMIT, "reduce batch size");
        let head = &raw[..width(&raw)?.min(raw.len())];
        ensure!(
            num(head, 2) == n && head.len() == width(head)?,
            "unexpected block"
        );
        let b = peers::decode(&raw, head)?;
        ensure!(
            !b.outputs.is_empty() && b.outputs.iter().all(|o| o.len() == 710 && o[1] <= 1),
            "invalid M6 output"
        );
        blocks.push(b);
        headers.push(head.to_vec());
    }
    Ok((headers, blocks))
}

fn advance(
    h: &mut History,
    k: &mut Kernels,
    hs: &[Vec<u8>],
    blocks: &[peers::Block],
    series: &mut rebuild::Series<'_>,
) -> Result<()> {
    ensure!(
        hs.len() == blocks.len()
            && (1..=MAX_BLOCKS as usize).contains(&hs.len()),
        "incomplete batch"
    );
    let mut cursor = Cursor {
        sum: k.state()[40..73].try_into()?,
        tail: vec![],
    };
    let mut headers = vec![];
    let mut kernels = vec![];
    let mut n = num(&k.state(), 0);
    for (head, b) in hs.iter().zip(blocks) {
        ensure!(
            !b.outputs.is_empty()
                && b.outputs.iter().all(|o| o.len() == 710 && o[1] <= 1)
                && !b.kernels.is_empty()
                && b.kernels.len() % K == 0,
            "incomplete block"
        );
        n += (b.kernels.len() / K) as u64;
        ensure!(bridge::nodes(n) == num(head, 218), "kernel boundary");
        wire(head, &mut headers);
        kernels.extend_from_slice(&b.kernels);
    }
    let mut a = &headers[..];
    let mut b = &kernels[..];
    let goal = h.height().checked_add(hs.len() as u64).context("height")?;
    while h.height() < goal {
        let (input, j) = rebuild::joint_batch(h, k, &mut a, &mut b, goal, Some(&mut cursor))?;
        series.emit(&input, &j, None)?;
    }
    ensure!(
        cursor.closed(k) && a.is_empty() && b.is_empty(),
        "incomplete history"
    );
    Ok(())
}

// Never reuse the losing branch's mutable ledger. Replay from the chosen,
// verified parent and publish into a fresh directory only after all checks.
fn prefer(current_work: u64, candidate_work: u64) -> Result<()> {
    ensure!(
        candidate_work > current_work,
        "candidate has no additional cumulative work"
    );
    Ok(())
}
/// Leaves of an MMR with that many nodes.
fn leaves(size: u64) -> Option<u64> {
    let (mut low, mut high) = (0, size + 1);
    while low < high {
        let mid = low + (high - low) / 2;
        if bridge::nodes(mid) < size { low = mid + 1 } else { high = mid }
    }
    (bridge::nodes(low) == size).then_some(low)
}
/// What can be said about one body without the blocks before it. The kernel
/// and output roots are checked later, in order.
fn plausible(before: &[u8], head: &[u8], b: &peers::Block) -> Result<()> {
    let n = |h: &[u8]| leaves(num(h, 218)).context("kernel MMR size");
    ensure!(
        !b.outputs.is_empty() && b.outputs.iter().all(|o| o.len() == 710 && o[1] <= 1),
        "M6 output"
    );
    ensure!(
        b.kernels.len() % K == 0 && n(before)?.checked_add((b.kernels.len() / K) as u64) == Some(n(head)?),
        "kernel count"
    );
    ensure!(
        b.kernels.chunks_exact(K).all(|k| grin_kernel_core::verified_excess(k).is_some()),
        "kernel signature"
    );
    Ok(())
}
type Slots = Vec<std::sync::Mutex<Option<peers::Block>>>;
/// The hash in the name keeps blocks of a branch that lost apart.
fn body_file(store: &Path, head: &[u8]) -> PathBuf {
    store.join(format!("{}-{}.body", num(head, 2), hex::encode(&id(head)[..8])))
}
/// Bodies of consecutive headers after `h`, from `store` or from several peers at once.
fn gather(h: &History, hs: &[Vec<u8>], store: Option<&Path>) -> Result<Slots> {
    let before = |i: usize| if i == 0 { h.tip() } else { &hs[i - 1] };
    if let Some(d) = store {
        fs::create_dir_all(d)?;
    }
    let slots: Slots = hs.iter().map(|_| Default::default()).collect();
    let mut wanted = vec![];
    for (i, head) in hs.iter().enumerate() {
        let kept = store.and_then(|d| {
            let (mut heads, mut blocks) = unframe(&read(&body_file(d, head), STORE).ok()?).ok()?;
            let (own, b) = (heads.pop()?, blocks.pop()?);
            (heads.is_empty() && own == *head && plausible(before(i), head, &b).is_ok()).then_some(b)
        });
        match kept {
            Some(b) => *slots[i].lock().unwrap() = Some(b),
            None => wanted.push(i),
        }
    }
    if wanted.is_empty() {
        return Ok(slots);
    }
    let (total, kept, begin) = (wanted.len(), hs.len() - wanted.len(), Instant::now());
    let missing = peers::bodies(h, hs, wanted, |i, b| plausible(before(i), &hs[i], b), |i, b| {
        if let Some(d) = store {
            let _ = save(&body_file(d, &hs[i]), &frame(&hs[i..=i], std::slice::from_ref(&b)));
        }
        *slots[i].lock().unwrap() = Some(b);
    });
    event("blocks", json!({"downloaded":total-missing.len(),"of":total,"kept":kept,"took_ms":begin.elapsed().as_millis() as u64}));
    ensure!(missing.is_empty(), "{} of {} blocks were not supplied by any peer", missing.len(), hs.len());
    Ok(slots)
}
fn headers_after(h: &History, count: usize) -> Result<Vec<Vec<u8>>> {
    let hs = peers::headers(h, count)?;
    ensure!(hs.len() == count, "incomplete headers");
    event("headers", json!({"first":h.height()+1,"last":h.height()+count as u64}));
    Ok(hs)
}
/// Bring the next `count` blocks home before they are needed.
pub(super) fn prefetch(h: &History, count: usize, store: &Path) -> Result<()> {
    gather(h, &headers_after(h, count)?, Some(store)).map(drop)
}
/// The next `count` blocks of Mainnet. Bodies are kept in `store`, so that a
/// power cut does not start the download again.
pub(super) fn online(h: &History, k: &Kernels, count: usize, store: Option<&Path>) -> Result<(Vec<Vec<u8>>, Vec<peers::Block>)> {
    let hs = headers_after(h, count)?;
    let before = |i: usize| if i == 0 { h.tip() } else { &hs[i - 1] };
    let slots = gather(h, &hs, store)?;
    let (mut state, mut s, mut bs, mut bytes) = (h.clone(), k.clone(), vec![], 0);
    for (i, head) in hs.iter().enumerate() {
        let mut b = slots[i].lock().unwrap().take().context("block")?;
        if kernels::append(&mut s.clone(), &b.kernels, head).is_err() {
            // Signed, but not the kernels of this block. Ask until one fits.
            if let Some(d) = store {
                let _ = fs::remove_file(body_file(d, head));
            }
            b = peers::Archive::new(&state).block(head, |b| {
                plausible(before(i), head, b)?;
                kernels::append(&mut s.clone(), &b.kernels, head)
            })?;
        }
        kernels::append(&mut s, &b.kernels, head)?;
        state.push(head)?;
        bytes += head.len() + b.kernels.len() + b.inputs.len() * 33 + b.outputs.len() * 710;
        ensure!(bytes <= DELTA_LIMIT, "reduce batch size");
        bs.push(b);
    }
    Ok((hs, bs))
}

pub(super) fn extend(
    tools: &Path,
    programs: &proof::Programs,
    prover: &dyn Prover,
    previous: &Path,
    source: &str,
    count: usize,
    dir: &Path,
    current: Option<&Path>,
    snapshot: &Path,
) -> Result<()> {
    ensure!(
        (1..=MAX_BLOCKS as usize).contains(&count),
        "batch size must be 1..1024"
    );
    ensure!(!dir.try_exists()?, "destination already exists");
    let root = tools.parent().context("package")?;
    let images = Images::load(root)?;
    let Point {
        receipt,
        state: mut h,
        kernels: mut k,
        side,
    } = Point::open(tools, &images, previous)?;
    let floor = if let Some(p) = current {
        let active = Point::open(tools, &images, p)?;
        h.work().max(active.state.work())
    } else {
        h.work()
    };
    let mut d = ranges::Ledger::open(snapshot)?;
    let mut prior = if h.height() == d.height {
        vec![]
    } else {
        service::read_changes(previous.parent().context("no parent")?)?
    };
    d.apply(
        &prior,
        h.height()
            .checked_sub(d.height)
            .context("the output snapshot is newer than the point")?,
    )?;
    d.check(h.tip())?;
    let cache = dir
        .parent()
        .context("destination parent")?
        .join("unified-cache");
    ensure!(cache != dir, "reserved directory");
    fs::create_dir_all(&cache)?;
    let (hs, blocks) = if source == "@mainnet" {
        online(&h, &k, count, Some(&cache.join("blocks")))?
    } else {
        local_blocks(Path::new(source), h.height(), count)?
    };
    let mut delta = vec![];
    ranges::record(&mut delta, &blocks);
    ensure!(
        prior.len() + delta.len() <= DELTA_LIMIT,
        "local changes limit"
    );
    d.apply(&delta, count as u64)?;
    prior.extend(delta);
    let mut preview = h.clone();
    for head in &hs {
        preview.push(head)?;
    }
    prefer(floor, preview.work())?;
    d.check(preview.tip())?;
    let target = Some((prover, cache.as_path()));
    let mut history =
        rebuild::Series::new("history", &images.leaf, &images.join, JOIN, WIDTH, target);
    advance(&mut h, &mut k, &hs, &blocks, &mut history)?;
    let mut range =
        rebuild::Series::new("M6", &programs.r, &programs.rj, b"GRINRR1\0", 144, target);
    let (witness, new_side) = d.suffix(
        &receipt.journal.bytes[40 + CLOSED..],
        &side,
        h.tip(),
        &mut range,
    )?;
    let proof = seal(
        &images,
        prover,
        history.take()?,
        range.take()?,
        Some(&receipt),
        &witness,
        h.tip(),
    )?;
    let next = Point::new(tools, &images, proof, &h, &k, new_side)?;
    prefer(floor, next.state.work())?;
    next.install(
        dir,
        &format!("GrinSight-Mainnet-{}", next.state.height()),
        Some(&prior),
    )?;
    event(
        "extended",
        json!({"unified":true,"height":h.height(),"work":h.work(),"blocks":count,"replay":current.is_some()}),
    );
    Ok(())
}

#[cfg(test)]
mod tests;
