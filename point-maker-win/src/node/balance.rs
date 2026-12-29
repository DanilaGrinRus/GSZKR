// SPDX-License-Identifier: Apache-2.0
//! The balance of a finished point: all unspent outputs are added up and
//! compared with the kernels and the issuance. The proofs of the point itself
//! are not touched: one more receipt is put around the finished one.
use super::*;
use gszkr_balance_core::{self as core, Spend, State};
use proof::field;
use ranges::Ledger;
use std::path::PathBuf;

const PINS: [(&str, &str, &str); 4] = [
    ("leaf", "28b09b6306464be031adf25d49cb356ee759da8db4ca7430bec189fbfc4b6ef7", "5a193eeb52077f7dd1cc58315ce0db9a2d2094db696b99efa8bc67fbdda9c986"),
    ("join", "279e9fe0493e04344b52da7103906ecba191ef29740dcb11665bae33f91ec52a", "fad84326b496eb91a9dd7246c2fb20f3db4148bda16857e4c95a519148a5f1ca"),
    ("update", "cf8adb2d4633aa858e2f3378863d4f8de10e1a07f7fc380846dccafeca72e25a", "e0ec10e3ae61e5f2e93860ffa3cd84d7487daead8c2a87c114bc7743f183168c"),
    ("root", "319eb5390de06c05529fde7274275e389ce4702cc27446a83bd7ef588b0ed086", "2cc64eeb287228bee319b6cdc2176ebd2e6c80fbe7cd1d10f2ed0aa277217947"),
];
/// Next to a balanced point: the receipt of the walk and its last state.
const WALK: &str = "balance.bin";
const WALK_MAGIC: &[u8; 8] = b"GSBWLK01";
/// Outputs of one proof. A batch takes about as long as one of the history.
const LIVE: usize = 16_384;
const ITEMS: usize = 60_000;

struct Images([Vec<u8>; 4]);
impl Images {
    fn load(root: &Path) -> Result<Self> {
        let mut all = vec![];
        for (name, sha, pin) in PINS {
            let elf = data(root, &format!("node/balance_{name}.elf"), sha)?;
            ensure!(
                hex::encode(risc0_binfmt::compute_image_id(&elf)?.as_bytes()) == pin,
                "balance image: {name}"
            );
            all.push(elf);
        }
        Ok(Self(all.try_into().ok().context("four programs")?))
    }
    fn id(&self, n: usize) -> Result<[u8; 32]> {
        Ok(risc0_binfmt::compute_image_id(&self.0[n])?.as_bytes().try_into()?)
    }
}

/// One record of the snapshot, as the walk sees it.
struct Items<'a> {
    d: &'a Ledger,
    starts: Vec<u64>,
}
impl<'a> Items<'a> {
    fn new(d: &'a Ledger) -> Self {
        Self { d, starts: d.starts() }
    }
    fn walk(&self, i: usize, out: &mut Vec<u8>) -> bool {
        let (raw, spent) = self.d.entry(i, self.starts[i]);
        if raw[0] == 0 && !spent {
            out.extend(&raw[..35]);
            return true;
        }
        out.extend([1, if raw[0] == 0 { 0 } else { raw[1] }]);
        out.extend(self.hash(i));
        false
    }
    /// Hash of a record in the output MMR.
    fn hash(&self, i: usize) -> [u8; 32] {
        let (raw, _) = self.d.entry(i, self.starts[i]);
        if raw[0] == 0 {
            ranges::leaf_hashes(self.starts[i], raw)[0]
        } else {
            raw[2..34].try_into().unwrap()
        }
    }
    /// Hash of a whole subtree. It never lies strictly inside a pruned record:
    /// the record would then hold the live output next to it as well.
    fn node(&self, start: u64, height: u32) -> Option<[u8; 32]> {
        let i = self.starts.binary_search(&start).ok()?;
        let (raw, _) = self.d.entry(i, start);
        let own = if raw[0] == 0 { 0 } else { u32::from(raw[1]) };
        if own == height {
            return Some(self.hash(i));
        }
        let half = height.checked_sub(1)?;
        let (a, b) = (self.node(start, half)?, self.node(start + (1 << half), half)?);
        let at = bridge::nodes(start) + (2u64 << height) - 2;
        Some(bridge::hash(&[&at.to_be_bytes(), &a, &b]))
    }
    /// Prove or export everything from leaf `state.leaves()` to the end.
    fn prove(&self, mut state: State, series: &mut rebuild::Series<'_>) -> Result<State> {
        let mut i = match self.starts.binary_search(&state.leaves()) {
            Ok(i) => i,
            Err(_) => anyhow::bail!("the walk stops inside a pruned subtree"),
        };
        while i < self.starts.len() {
            let (mut items, mut live, mut count) = (vec![0; 4], 0, 0u32);
            while i < self.starts.len() && live < LIVE && (count as usize) < ITEMS {
                live += usize::from(self.walk(i, &mut items));
                count += 1;
                i += 1;
            }
            items[..4].copy_from_slice(&count.to_be_bytes());
            let mut j = core::LEAF.to_vec();
            j.extend(state.committed().context("state")?);
            let mut body = vec![];
            field(&state.body(), &mut body);
            body.extend(&items);
            let mut input = core::VERSION.to_be_bytes().to_vec();
            field(&body, &mut input);
            state
                .walk(&items, &mut |x| {
                    let w = core::witness(x)?;
                    input.extend(w);
                    Some(w)
                })
                .context("invalid output")?;
            j.extend(state.committed().context("state")?);
            series.emit(&input, &j, None)?;
        }
        Ok(state)
    }
}

/// A small real proof that needs no chain: pruned outputs are counted. It shows
/// that a prover starts, fits into the memory and makes receipts that pass the
/// check of the wallets.
pub(super) fn trial(tools: &Path, prover: &dyn Prover) -> Result<()> {
    const ITEMS: u32 = 1000;
    let images = Images::load(tools.parent().context("package")?)?;
    let mut items = ITEMS.to_be_bytes().to_vec();
    for i in 0..ITEMS {
        items.extend([1, 0]);
        items.extend(Sha256::digest(i.to_be_bytes()));
    }
    let mut state = State::empty();
    let mut j = core::LEAF.to_vec();
    j.extend(state.committed().context("state")?);
    let mut body = vec![];
    field(&state.body(), &mut body);
    body.extend(&items);
    let mut input = core::VERSION.to_be_bytes().to_vec();
    field(&body, &mut input);
    state.walk(&items, &mut |x| core::witness(x).inspect(|w| input.extend(w))).context("trial")?;
    j.extend(state.committed().context("state")?);
    prove(prover, &images.0[0], &input, &j, vec![]).map(|_| ())
}

/// The host makes the comparison of the last program before anything is proved.
fn compare(payload: &[u8], state: &State, tip: &[u8]) -> Result<()> {
    core::check_point(payload.try_into()?, &state.committed().context("state")?, tip)
        .context("outputs, kernels and issuance do not balance")
}

fn series<'a>(images: &'a Images, target: rebuild::Target<'a>) -> rebuild::Series<'a> {
    rebuild::Series::new("balance", &images.0[0], &images.0[1], core::JOIN, core::STATE, target)
}

/// Write the inputs of all batches, as `export-jobs` does for the point.
pub(super) fn export(root: &Path, src: &Path, dir: &Path) -> Result<()> {
    let images = Images::load(root)?;
    let d = Ledger::open(&src.join("rangeproofs.dump"))?;
    let mut s = series(&images, None);
    s.export_to(dir);
    let end = Items::new(&d).prove(State::empty(), &mut s)?;
    event(
        "balance-plan",
        json!({"height":d.height,"batches":s.count,"leaves":end.leaves(),"sum":hex::encode(&end.committed().context("state")?[80..113])}),
    );
    Ok(())
}

fn finish(
    tools: &Path,
    images: &Images,
    prover: &dyn Prover,
    point: &unified::Point,
    walk: &Receipt,
    state: &State,
    dir: &Path,
    name: &str,
) -> Result<()> {
    let j = &walk.journal.bytes;
    let (kind, image) = match j.first_chunk::<8>() {
        Some(core::JOIN) => (1, 1),
        Some(core::UPDATE) => (2, 2),
        _ => anyhow::bail!("balance receipt"),
    };
    check(walk, j, &images.0[image])?;
    let end = state.committed().context("state")?;
    ensure!(
        j.len() == 40 + 2 * core::STATE
            && j[8..40] == images.id(image)?
            && j[40..40 + core::STATE] == State::empty().committed().context("state")?
            && j[40 + core::STATE..] == end,
        "the walk belongs to another state"
    );
    let payload = &point.receipt.journal.bytes[40..];
    let tip = point.state.tip();
    compare(payload, state, tip)?;
    let mut input = core::VERSION.to_be_bytes().to_vec();
    input.extend(images.id(3)?);
    input.extend(payload);
    input.push(kind);
    input.extend(&j[40..]);
    wire(tip, &mut input);
    let mut expected = core::ROOT.to_vec();
    expected.extend(images.id(3)?);
    expected.extend(payload);
    event("proving", json!({"part":"balanced point","height":point.state.height()}));
    let receipt = prove(prover, &images.0[3], &input, &expected, vec![point.receipt.clone(), walk.clone()])?;
    let balanced = point.balanced(tools, &images.0[3], receipt)?;
    let mut keep = WALK_MAGIC.to_vec();
    field(j, &mut keep);
    field(&bincode::serialize(walk)?, &mut keep);
    field(&state.body(), &mut keep);
    balanced.install_with(dir, name, &[(WALK, &keep)])?;
    event(
        "balanced",
        json!({"height":point.state.height(),"file":dir.join(name).with_extension("gszkr").display().to_string()}),
    );
    Ok(())
}

/// `WORK/base-set/base.gszkr` becomes `WORK/balanced-set/base.gszkr`.
pub(super) fn run(tools: &Path, src: &Path, prover: &dyn Prover, work: &Path) -> Result<()> {
    let root = tools.parent().context("package")?;
    let images = Images::load(root)?;
    let point = unified::Point::open(tools, &unified::Images::load(root)?, &work.join("base-set/base.gszkr"))?;
    let dir = work.join("balanced-set");
    ensure!(!dir.try_exists()?, "finished set exists");
    let d = Ledger::open(&src.join("rangeproofs.dump"))?;
    ensure!(d.is_of(point.state.tip()), "the output snapshot belongs to another block");
    d.check(point.state.tip())?;
    // Everything is added up first: without a balance nothing is proved.
    let items = Items::new(&d);
    let end = items.prove(State::empty(), &mut series(&images, None))?;
    compare(&point.receipt.journal.bytes[40..], &end, point.state.tip())?;
    let mut s = series(&images, Some((prover, work)));
    let end = items.prove(State::empty(), &mut s)?;
    s.finished()?;
    finish(tools, &images, prover, &point, &s.take()?, &end, &dir, "base")
}

/// A balanced point from its bytes, and the program it is proved with.
pub(super) fn open(tools: &Path, bytes: &[u8]) -> Result<(unified::Point, [u8; 32])> {
    let images = Images::load(tools.parent().context("package")?)?;
    Ok((unified::Point::open_balanced(tools, &images.0[3], bytes)?, images.id(3)?))
}

/// What `balance.bin` holds. Nothing in it is trusted.
fn open_walk(images: &Images, file: &Path) -> Result<(Receipt, State)> {
    let raw = read(file, LIMIT)?;
    ensure!(raw.starts_with(WALK_MAGIC), "balance file");
    let mut rest = &raw[8..];
    let (j, r, body) = (ranges::field(&mut rest)?, ranges::field(&mut rest)?, ranges::field(&mut rest)?);
    ensure!(rest.is_empty() && j.len() == 40 + 2 * core::STATE, "balance file");
    let image = if j.starts_with(core::JOIN) { 1 } else { 2 };
    let receipt = load_proof(r, j, &images.0[image])?;
    let state = State::read(body).context("balance state")?;
    ensure!(state.committed().context("state")? == j[40 + core::STATE..], "balance state");
    Ok((receipt, state))
}

/// Outputs of the old state that are spent now, and the witness of it.
fn cut(items: &Items<'_>, old: &State, old_bits: &[u8]) -> Result<(Vec<Spend>, Vec<u8>)> {
    let mut spends = vec![];
    for (leaf, raw) in items.d.spent_since(old_bits, old.leaves()) {
        spends.push(Spend { leaf, features: raw[1], commitment: raw[2..35].try_into()? });
    }
    let witness = core::plan(old, &spends, old_bits, &mut |start, height| items.node(start, height))
        .context("the snapshot does not hold the spent outputs")?;
    Ok((spends, witness))
}
/// Input of the update program after the receipts, with the state that follows.
fn update(old: &State, spends: &[Spend], witness: &[u8]) -> Result<(Vec<u8>, Vec<u8>, State)> {
    let mut data = vec![];
    field(&old.body(), &mut data);
    data.extend((spends.len() as u32).to_be_bytes());
    for s in spends {
        data.extend(s.leaf.to_be_bytes());
        data.push(s.features);
        data.extend(s.commitment);
    }
    data.extend(witness);
    let (mut next, mut hints) = (old.clone(), vec![]);
    next.spend(spends, witness, &mut |x| {
        let w = core::witness(x)?;
        hints.extend(w);
        Some(w)
    })
    .context("spent outputs")?;
    Ok((data, hints, next))
}

/// The snapshot `base` with all recorded changes up to `height`, and the
/// bitmap as it was at `from`.
pub(super) struct Moved {
    pub ledger: Ledger,
    pub old_bits: Vec<u8>,
}

/// Bring a balanced point to the block of a finished point that extends it.
/// `raw` is the snapshot both start from, `next` a folder made by `extend`.
pub(super) fn extend(tools: &Path, prover: &dyn Prover, previous: &Path, next: &Path, raw: &Path, dir: &Path) -> Result<()> {
    let root = tools.parent().context("package")?;
    let images = Images::load(root)?;
    ensure!(!dir.try_exists()?, "destination already exists");
    let file: PathBuf = fs::read_dir(next)?
        .filter_map(|e| Some(e.ok()?.path()))
        .find(|p| p.extension().is_some_and(|e| e == "gszkr"))
        .context("no point in the folder")?;
    let point = unified::Point::open(tools, &unified::Images::load(root)?, &file)?;
    let (walk, old) = open_walk(&images, &previous.join(WALK))?;
    let moved = replay(raw, &service::read_changes(next)?, &old, point.state.tip())?;
    let cache = dir.parent().context("destination parent")?.join("balance-cache");
    fs::create_dir_all(&cache)?;
    let (receipt, state) = step(&images, prover, &walk, &old, &moved, point.state.tip(), &point.receipt.journal.bytes[40..], &cache)?;
    let name = file.file_stem().and_then(|n| n.to_str()).context("name")?;
    finish(tools, &images, prover, &point, &receipt, &state, dir, name)
}

fn replay(raw: &Path, delta: &[u8], old: &State, tip: &[u8]) -> Result<Moved> {
    let mut d = Ledger::open(&raw.join("rangeproofs.dump"))?;
    let blocks = num(tip, 2).checked_sub(d.height).context("the output snapshot is newer than the point")?;
    let (mut rest, mut done) = (delta, 0);
    // The old state lies between the snapshot and the new point.
    while d.count() < old.leaves() {
        let before = rest;
        ranges::block(&mut rest)?;
        d.apply(&before[..before.len() - rest.len()], 1)?;
        done += 1;
    }
    ensure!(d.count() == old.leaves(), "the balance ends inside a block");
    let old_bits = d.bits()?;
    d.apply(rest, blocks.checked_sub(done).context("height")?)?;
    d.check(tip)?;
    Ok(Moved { ledger: d, old_bits })
}

fn step(
    images: &Images,
    prover: &dyn Prover,
    walk: &Receipt,
    old: &State,
    moved: &Moved,
    tip: &[u8],
    payload: &[u8],
    cache: &Path,
) -> Result<(Receipt, State)> {
    let items = Items::new(&moved.ledger);
    let (spends, witness) = cut(&items, old, &moved.old_bits)?;
    let (data, hints, next) = update(old, &spends, &witness)?;
    let end = items.prove(next.clone(), &mut series(images, None))?;
    compare(payload, &end, tip)?;
    event("spent", json!({"outputs":spends.len(),"witness_bytes":witness.len()}));
    let mut s = series(images, Some((prover, cache)));
    items.prove(next, &mut s)?;
    let suffix = s.take()?;
    let id = images.id(2)?;
    let mut input = core::VERSION.to_be_bytes().to_vec();
    input.extend(id);
    let a = &walk.journal.bytes;
    input.push(if a.starts_with(core::JOIN) { 1 } else { 2 });
    input.extend(&a[40..]);
    let b = &suffix.journal.bytes;
    let off = if b.starts_with(core::LEAF) { 8 } else { 40 };
    input.push(u8::from(off == 40));
    input.extend(&b[off..]);
    field(&data, &mut input);
    input.extend(hints);
    let mut j = core::UPDATE.to_vec();
    j.extend(id);
    j.extend(&a[40..40 + core::STATE]);
    j.extend(end.committed().context("state")?);
    event("proving", json!({"part":"balance update"}));
    Ok((prove(prover, &images.0[2], &input, &j, vec![walk.clone(), suffix])?, end))
}

/// Real blocks through the update rules, without a proof: the state after the
/// old one is spent and extended must be the state of a walk from the start.
pub(super) fn rehearse(root: &Path, from: &Path, to: &Path, out: Option<&Path>) -> Result<()> {
    let images = Images::load(root)?;
    let a = Ledger::open(&from.join("rangeproofs.dump"))?;
    let b = Ledger::open(&to.join("rangeproofs.dump"))?;
    let old = Items::new(&a).prove(State::empty(), &mut series(&images, None))?;
    let direct = Items::new(&b).prove(State::empty(), &mut series(&images, None))?;
    // The later snapshot has lost the commitments of what was spent. Take them from the earlier one.
    let mut merged = Ledger::open(&from.join("rangeproofs.dump"))?;
    let old_bits = merged.bits()?;
    merged.follow(&b)?;
    let items = Items::new(&merged);
    let (spends, witness) = cut(&items, &old, &old_bits)?;
    let (data, hints, next) = update(&old, &spends, &witness)?;
    let end = items.prove(next.clone(), &mut series(&images, None))?;
    ensure!(end.committed() == direct.committed(), "the two walks differ");
    if let Some(dir) = out {
        fs::create_dir_all(dir)?;
        save(&dir.join("update.data"), &data)?;
        save(&dir.join("update.hints"), &hints)?;
        save(&dir.join("old.state"), &old.committed().context("state")?)?;
        save(&dir.join("cut.state"), &next.committed().context("state")?)?;
        save(&dir.join("end.state"), &end.committed().context("state")?)?;
    }
    event(
        "rehearsed",
        json!({"from":a.height,"to":b.height,"spent":spends.len(),"witness_bytes":witness.len(),"end":hex::encode(end.committed().context("state")?)}),
    );
    Ok(())
}
