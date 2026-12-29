// SPDX-License-Identifier: Apache-2.0
//! Update the public Mainnet output witness. A spent commitment becomes
//! a height-zero subtree with BOTH original position-dependent hashes.
use super::proof::{hint, pair, Programs};
use super::state::State;
use super::*;
use std::collections::{HashMap, HashSet};

pub(super) fn record(delta: &mut Vec<u8>, blocks: &[peers::Block]) {
    for b in blocks {
        delta.extend((b.inputs.len() as u32).to_be_bytes());
        delta.extend((b.outputs.len() as u32).to_be_bytes());
        for c in &b.inputs {
            delta.extend(c);
        }
        for item in &b.outputs {
            delta.extend(item);
        }
    }
}
fn length(raw: &mut &[u8]) -> Result<usize> {
    Ok(u32::from_be_bytes(split(raw, 4)?.try_into()?) as usize)
}
pub(super) fn field<'a>(raw: &mut &'a [u8]) -> Result<&'a [u8]> {
    let n = length(raw)?;
    Ok(split(raw, n)?)
}
// Shared framing for the ledger and the optional PMMR index.
pub(super) fn block<'a>(delta: &mut &'a [u8]) -> Result<(&'a [u8], &'a [u8])> {
    let ins = length(delta)?;
    let outs = length(delta)?;
    ensure!(ins <= 40000 && (1..=1904).contains(&outs), "delta size");
    let inputs = split(delta, 33 * ins)?;
    let outputs = split(delta, 710 * outs)?;
    ensure!(
        outputs.chunks_exact(710).all(|r| r[0] == 0 && r[1] <= 1),
        "invalid output"
    );
    Ok((inputs, outputs))
}
fn meta(h: &[u8]) -> Vec<u8> {
    let mut m = b"GRINRPD1".to_vec();
    m.extend(&h[2..10]);
    m.extend(id(h));
    m.extend(&h[..2]);
    m.extend(&h[210..218]);
    m.extend(&h[82..146]);
    m
}
pub(super) fn leaf_hashes(i: u64, item: &[u8]) -> [state::Hash; 2] {
    let pos = bridge::nodes(i).to_be_bytes();
    [
        bridge::hash(&[&pos, &item[1..35]]),
        bridge::hash(&[&pos, &675u64.to_be_bytes(), &item[35..]]),
    ]
}
fn pruned(i: u64, item: &[u8]) -> Vec<u8> {
    let [output, proof] = leaf_hashes(i, item);
    let mut out = vec![1, 0];
    out.extend(output);
    out.extend(proof);
    out
}
pub(super) struct Ledger {
    items: Vec<u8>,
    ends: Vec<usize>,
    live: HashMap<[u8; 33], u64>,
    spent: HashSet<u64>,
    count: u64,
    /// Height and block of the snapshot in the file, before any `apply`.
    pub height: u64,
    hash: [u8; 32],
}
impl Ledger {
    fn index(&mut self, at: usize) -> Result<()> {
        let r = &self.items[at..];
        let n = match r.first() {
            Some(0) if r.len() >= 710 && r[1] <= 1 => {
                ensure!(
                    self.live.insert(r[2..35].try_into()?, self.count).is_none(),
                    "duplicate live commitment"
                );
                self.count += 1;
                710
            }
            Some(1) if r.len() >= 66 && r[1] < 32 => {
                self.count += 1 << r[1];
                66
            }
            _ => anyhow::bail!("bad M6 record"),
        };
        self.ends.push(at + n);
        Ok(())
    }
    /// Any snapshot in the format GRINRPD1. The file is not trusted: `check`
    /// recomputes both MMR from it and compares the roots with a header.
    pub(super) fn open(file: &Path) -> Result<Self> {
        let items = read(file, 2 << 30)?;
        ensure!(items.len() > 122 && &items[..8] == b"GRINRPD1", "output snapshot");
        let mut d = Self {
            height: num(&items, 8),
            hash: items[16..48].try_into()?,
            items,
            ends: vec![122],
            live: HashMap::new(),
            spent: HashSet::new(),
            count: 0,
        };
        while *d.ends.last().unwrap() < d.items.len() {
            d.index(*d.ends.last().unwrap())?;
        }
        Ok(d)
    }
    /// The snapshot as it is now, in the same format, for the block `h`.
    pub(super) fn save(&self, h: &[u8], file: &Path) -> Result<()> {
        use std::io::Write;
        self.check(h)?;
        let mut out = std::io::BufWriter::new(File::create_new(file)?);
        out.write_all(&meta(h))?;
        let mut pos = 0;
        for i in 0..self.ends.len() - 1 {
            let item = &self.items[self.ends[i]..self.ends[i + 1]];
            if item[0] == 0 && self.spent.contains(&pos) {
                out.write_all(&pruned(pos, item))?;
            } else {
                out.write_all(item)?;
            }
            pos += if item[0] == 0 { 1 } else { 1 << item[1] };
        }
        out.into_inner()?.sync_all()?;
        Ok(())
    }
    pub(super) fn count(&self) -> u64 {
        self.count
    }
    /// First leaf of every record.
    pub(super) fn starts(&self) -> Vec<u64> {
        let mut at = 0;
        self.ends[..self.ends.len() - 1]
            .iter()
            .map(|&p| {
                let start = at;
                at += if self.items[p] == 0 { 1 } else { 1 << self.items[p + 1] };
                start
            })
            .collect()
    }
    /// Record `i` as it was stored, and whether it was spent since.
    pub(super) fn entry(&self, i: usize, start: u64) -> (&[u8], bool) {
        (&self.items[self.ends[i]..self.ends[i + 1]], self.spent.contains(&start))
    }
    /// Outputs among the first `leaves` that were unspent in `old_bits` and are
    /// spent now. What was spent earlier, after the snapshot but before
    /// `old_bits`, is not in the old balance and must not be taken out again.
    pub(super) fn spent_since(&self, old_bits: &[u8], leaves: u64) -> Vec<(u64, &[u8])> {
        self.starts()
            .into_iter()
            .enumerate()
            .take_while(|(_, leaf)| *leaf < leaves)
            .filter(|(_, leaf)| old_bits.get((leaf / 8) as usize).is_some_and(|b| b & (0x80 >> (leaf % 8)) != 0))
            .map(|(i, leaf)| (leaf, self.entry(i, leaf)))
            .filter(|(_, (raw, spent))| raw[0] == 0 && *spent)
            .map(|(leaf, (raw, _))| (leaf, raw))
            .collect()
    }
    /// The bitmap of unspent outputs, without a header to compare it with.
    pub(super) fn bits(&self) -> Result<Vec<u8>> {
        let mut bits = vec![0; self.count.div_ceil(8) as usize];
        for &i in self.live.values() {
            bits[i as usize / 8] |= 0x80 >> (i % 8);
        }
        Ok(bits)
    }
    /// Test aid: become the later snapshot `to`, but keep the bytes of the
    /// outputs that it has pruned meanwhile.
    pub(super) fn follow(&mut self, to: &Self) -> Result<()> {
        let old = self.count;
        for (i, start) in to.starts().into_iter().enumerate() {
            if start >= old {
                let at = self.items.len();
                self.items.extend(to.entry(i, start).0);
                self.index(at)?;
            }
        }
        let gone: Vec<_> = self
            .live
            .iter()
            .filter(|(c, i)| to.live.get(*c) != Some(i))
            .map(|(c, i)| (*c, *i))
            .collect();
        for (c, i) in gone {
            self.live.remove(&c);
            self.spent.insert(i);
        }
        ensure!(self.count == to.count && self.live.len() == to.live.len(), "snapshots of different chains");
        Ok(())
    }
    pub(super) fn is_of(&self, h: &[u8]) -> bool {
        self.height == num(h, 2) && self.hash == id(h)[..]
    }
    pub(super) fn apply(&mut self, mut delta: &[u8], count: u64) -> Result<u64> {
        let mut first = self.count;
        for _ in 0..count {
            let (inputs, outputs) = block(&mut delta)?;
            for c in inputs.chunks_exact(33) {
                let i = self.live.remove(c).context("missing or spent input")?;
                self.spent.insert(i);
                first = first.min(i);
            }
            for r in outputs.chunks_exact(710) {
                let at = self.items.len();
                self.items.extend(r);
                self.index(at)?;
            }
        }
        ensure!(delta.is_empty(), "trailing delta");
        Ok(first)
    }
    fn step(
        &self,
        i: usize,
        s: &mut State,
        mut bitmap: Option<&mut [u8]>,
        mut leaf: Option<&mut Input>,
    ) -> Result<()> {
        let bytes = &self.items[self.ends[i]..self.ends[i + 1]];
        let pos = s.leaves();
        let hashes;
        let item = if bytes[0] == 0 && self.spent.contains(&pos) {
            hashes = pruned(pos, bytes);
            &hashes[..]
        } else {
            bytes
        };
        if item[0] == 0 {
            if let Some(bits) = bitmap.as_mut() {
                bits[pos as usize / 8] |= 0x80 >> (pos % 8);
            }
            s.push_unspent(item[1], &item[2..35], &item[35..])
                .context("M6 leaf")?;
        } else {
            s.push_pruned(item[1], item[2..34].try_into()?, item[34..66].try_into()?)
                .context("M6 subtree")?;
        }
        if let Some(b) = leaf.as_mut() {
            b.push(item)?;
        }
        Ok(())
    }
    pub(super) fn check(&self, h: &[u8]) -> Result<Vec<u8>> {
        let mut bits = vec![0; self.count.div_ceil(8) as usize];
        let mut s = State::empty();
        for i in 0..self.ends.len() - 1 {
            self.step(i, &mut s, Some(&mut bits), None)?;
        }
        let j = s.committed();
        ensure!(
            s.leaves() == self.count
                && num(&j, 104) == self.live.len() as u64
                && num(h, 210) == self.count * 2 - u64::from(self.count.count_ones())
                && state::header_output_root(&j) == h[82..114]
                && j[40..72] == h[114..146],
            "M6 snapshot differs from M3, refusing to prove"
        );
        Ok(bits)
    }
}
struct Input {
    before: [u8; 144],
    body: Vec<u8>,
    raw: Vec<u8>,
    hints: Vec<u8>,
    count: u32,
    unspent: u32,
}
impl Input {
    fn new(s: &State) -> Self {
        Self {
            before: s.committed(),
            body: s.body(),
            raw: vec![],
            hints: vec![],
            count: 0,
            unspent: 0,
        }
    }
    fn push(&mut self, item: &[u8]) -> Result<()> {
        self.count += 1;
        self.raw.extend(item);
        if item[0] == 0 {
            self.unspent += 1;
            let proof = &item[35..];
            hint(&item[3..35], &mut self.hints)?;
            for x in proof[65..193]
                .chunks_exact(32)
                .chain(proof[355..].chunks_exact(32))
            {
                hint(x, &mut self.hints)?;
            }
        }
        Ok(())
    }
    fn finish(self, s: &State) -> (Vec<u8>, Vec<u8>) {
        let mut input = ((self.body.len() + 4 + self.raw.len()) as u32)
            .to_be_bytes()
            .to_vec();
        input.extend(self.body);
        input.extend(self.count.to_be_bytes());
        input.extend(self.raw);
        input.extend(self.hints);
        let mut j = state::LEAF_MAGIC.to_vec();
        j.extend(self.before);
        j.extend(s.committed());
        (input, j)
    }
}
// The snapshot is public. Cached receipts are hints only: check both states,
// the pinned image and the seal before using any proof as an assumption.
struct Cached<'a> {
    j: &'a [u8],
    proof: &'a [u8],
}
impl Cached<'_> {
    fn start(&self) -> u64 {
        num(self.j, self.j.len() - 288)
    }
    fn end(&self) -> u64 {
        num(self.j, self.j.len() - 144)
    }
    fn load(&self, p: &Programs) -> Result<Receipt> {
        load_proof(
            self.proof,
            self.j,
            if self.j.len() == 328 { &p.rj } else { &p.r },
        )
    }
}
fn cached<'a>(mut raw: &'a [u8], seed: &'a [u8], prev: &'a [u8]) -> Result<Vec<Cached<'a>>> {
    let mut list = vec![];
    while !raw.is_empty() {
        let j = field(&mut raw)?;
        ensure!(matches!(j.len(), 296 | 328), "prefix journal");
        list.push(Cached {
            j,
            proof: field(&mut raw)?,
        });
    }
    for b in [seed, prev] {
        let c = field(&mut &b[8..])?;
        list.push(Cached {
            j: &c[8..336],
            proof: &c[336..],
        });
    }
    Ok(list)
}

fn pack(s: &State, bitmap: &[u8], r: &Receipt) -> Result<Vec<u8>> {
    let v2 = r.journal.bytes.starts_with(bridge::DOMAIN);
    let mut b = if v2 { b"GRINRC2\0" } else { b"GRINRC1\0" }.to_vec();
    b.extend(&r.journal.bytes);
    b.extend(bincode::serialize(r)?);
    let mut point = if v2 { b"GRINRPT2" } else { b"GRINRPT1" }.to_vec();
    point.extend((b.len() as u32).to_be_bytes());
    point.extend(b);
    let body = s.body();
    point.extend((body.len() as u32).to_be_bytes());
    point.extend(body);
    point.extend(bitmap);
    Ok(point)
}
/// An output or range proof that is not even a pair of curve points.
#[derive(Debug)]
pub(super) struct BadLeaf(String);
impl std::fmt::Display for BadLeaf {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.0)
    }
}
impl std::error::Error for BadLeaf {}

pub(super) struct Plan<'a> {
    pub cache: &'a Path,
    pub previous: &'a Points,
    pub ledger: Ledger,
    pub changed: u64,
    pub header: &'a [u8],
}
impl Plan<'_> {
    pub fn make(&self, programs: &Programs, prover: &dyn Prover) -> Result<Vec<u8>> {
        let old = self.previous;
        let height = num(self.header, 2);
        let d = &self.ledger;
        let changed = self.changed;
        let previous = m6::open_point(&old.ranges)?;
        let boundary = previous.outputs().leaves();
        let transition = changed < boundary || old.ranges.starts_with(b"GRINRPT2");
        if changed < boundary {
            ensure!(
                previous.covers(changed),
                "spend absent from previous bitmap"
            );
        }
        event(
            "snapshot",
            json!({"height":height,"unspent":d.live.len(),"leaves":d.count,"first_changed":changed}),
        );
        let bitmap = d.check(self.header)?;
        // Rebuild the old prefix from local public data with spending
        // applied. Only newly appended leaves require new Bulletproof work.
        let mut s = State::empty();
        let mut i = 0;
        while s.leaves() < boundary {
            ensure!(i + 1 < d.ends.len(), "short M6 prefix");
            d.step(i, &mut s, None, None)?;
            i += 1;
        }
        ensure!(s.leaves() == boundary && d.count > boundary, "bad M6 cut");
        let mut merged = None;
        let bridge = if transition {
            Some(transition::Prepared::new(
                programs,
                &old.ranges,
                &s,
                &bitmap,
            )?)
        } else {
            // All previous leaves have identical status. This exact prefix
            // can still be extended by a compatible v1 join.
            let c = field(&mut &old.ranges[8..])?;
            ensure!(
                c.len() > 336 && c[192..336] == s.committed(),
                "previous M6 prefix mismatch"
            );
            merged = Some(load_proof(&c[336..], &c[8..336], &programs.rj)?);
            None
        };
        event(
            "prefix",
            json!({"leaves":s.leaves(),"total":d.count,"remaining_outputs":d.live.len() as u64-num(&s.committed(),104)}),
        );
        fs::create_dir_all(self.cache)?;
        while i + 1 < d.ends.len() {
            let mut input = Input::new(&s);
            while i + 1 < d.ends.len() && input.unspent < 128 && input.count < 8192 {
                d.step(i, &mut s, None, Some(&mut input))
                    .map_err(|e| BadLeaf(format!("output {}: {e:#}", s.leaves())))?;
                i += 1;
            }
            let (buf, j) = input.finish(&s);
            let file = self.cache.join(sha(&j));
            let cached = read(&file, LIMIT)
                .ok()
                .and_then(|v| load_proof(&v, &j, &programs.r).ok());
            event(
                "proving",
                json!({"part":"M6","height":height,"leaves":s.leaves(),"total":d.count,"cached":cached.is_some()}),
            );
            let r = if let Some(r) = cached {
                r
            } else {
                let r = prove(prover, &programs.r, &buf, &j, vec![])?;
                save(&file, &bincode::serialize(&r)?)?;
                r
            };
            merged = Some(match merged {
                None => r,
                Some(left) => pair(prover, &programs.rj, left, r, b"GRINRR1\0", 144)?,
            });
        }
        let suffix = merged.context("empty range")?;
        let final_receipt = if let Some(t) = bridge {
            t.seal(programs, prover, suffix)?
        } else {
            suffix
        };
        let result = pack(&s, &bitmap, &final_receipt)?;
        let p = m6::open_point(&result)?;
        ensure!(
            p.outputs().matches_header(
                num(self.header, 210),
                self.header[82..114].try_into()?,
                self.header[114..146].try_into()?
            ),
            "wrong M6 endpoint"
        );
        Ok(result)
    }
}

/// 351 batches at height 4,169,700 take 79 MB. Room for five times as many.
const PREFIXES: usize = 400_000_000;

pub(super) fn rebuild(
    d: &Ledger,
    bitmap: &[u8],
    series: &mut rebuild::Series<'_>,
    proofs: bool,
) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
    let mut s = State::empty();
    let mut prefixes = Vec::new();
    let mut i = 0;
    while i + 1 < d.ends.len() {
        let mut input = Input::new(&s);
        while i + 1 < d.ends.len() && input.unspent < 1024 && input.count < 8192 {
            d.step(i, &mut s, None, Some(&mut input))?;
            i += 1;
        }
        let (v, j) = input.finish(&s);
        series.emit(&v, &j, Some(&mut prefixes))?;
    }
    ensure!(s.leaves() == d.count, "short rangeproof walk");
    // Known before anything is proved: a batch keeps its journal and receipt.
    ensure!(
        series.count as usize * 230_000 <= PREFIXES,
        "too many output batches for the prefix cache"
    );
    if !proofs {
        return Ok(None);
    }
    ensure!(
        prefixes.len() <= PREFIXES,
        "prefix cache exceeds kit limit"
    );
    Ok(Some((pack(&s, bitmap, series.finished()?)?, prefixes)))
}

// Produce public, reproducible pilot inputs on the real Mainnet PMMR.
// No receipt is accepted here. Rehash the entire pinned snapshot first.
pub(super) fn sample_inputs(root: &Path, dest: &Path) -> Result<()> {
    let d = Ledger::open(&root.join("data/node/rangeproofs.dump"))?;
    let ctx = include_bytes!("anchor-context.bin");
    let tip = &ctx[ctx.len() - 415..];
    ensure!(
        num(tip, 2) == BASE && hex::encode(id(tip)) == BASE_HASH,
        "snapshot header"
    );
    d.check(tip)?;
    fs::create_dir(dest)?;
    for n in [8, 16, 48, 128, 1024] {
        let mut state = State::empty();
        let mut input = Input::new(&state);
        for i in 0..d.ends.len() - 1 {
            d.step(i, &mut state, None, Some(&mut input))?;
            if input.unspent == n {
                break;
            }
        }
        ensure!(input.unspent == n, "short snapshot");
        let records = input.count;
        let (v, j) = input.finish(&state);
        save(&dest.join(format!("walk-{n}.input")), &v)?;
        save(&dest.join(format!("walk-{n}.expected")), &j)?;
        event(
            "sample",
            json!({"unspent":n,"leaves":state.leaves(),"items":records,"bytes":v.len()}),
        );
    }
    Ok(())
}

// Explicit offline kit check. Verify every stored subtree against its own
// guest, and independently reconstruct both endpoints from the public dump.
// Pin after the 3.2 prefix rebuild. A 3.1 cache must never pass inventory.
const PREFIX_SHA256: Option<&str> = None;
pub(super) fn inventory(root: &Path, seed: &Points, p: &Programs) -> Result<()> {
    let d = Ledger::open(&root.join("data/node/rangeproofs.dump"))?;
    let bits = d.check(seed.state.tip())?;
    ensure!(seed.ranges.ends_with(&bits), "seed bitmap");
    let raw = read(&root.join("data/node/prefixes.bin"), PREFIXES)?;
    ensure!(Some(sha(&raw)).as_deref() == PREFIX_SHA256, "prefix cache");
    let entries = cached(&raw, &seed.ranges, &seed.ranges)?;
    let mut endpoints = HashMap::new();
    for item in &entries {
        item.load(p)?;
        let n = item.j.len();
        endpoints.insert(item.start(), &item.j[n - 288..n - 144]);
        endpoints.insert(item.end(), &item.j[n - 144..]);
    }
    let mut s = State::empty();
    for i in 0..d.ends.len() {
        if let Some(expected) = endpoints.remove(&s.leaves()) {
            ensure!(s.committed() == expected, "cached state mismatch");
        }
        if i + 1 < d.ends.len() {
            d.step(i, &mut s, None, None)?;
        }
    }
    ensure!(endpoints.is_empty(), "bad boundaries");
    event(
        "inventory",
        json!({"leaves":d.count,"unspent":d.live.len(),"prefixes":entries.len()-2}),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn output(v: u8) -> Vec<u8> {
        let mut o = vec![v; 710];
        o[..2].copy_from_slice(&[0, 1]);
        o
    }
    fn snapshot() -> Ledger {
        let mut d = Ledger {
            items: output(7),
            ends: vec![0],
            live: HashMap::new(),
            spent: HashSet::new(),
            count: 0,
            height: 0,
            hash: [0; 32],
        };
        d.index(0).unwrap();
        d
    }
    fn changes() -> Vec<u8> {
        let mut delta = vec![];
        record(
            &mut delta,
            &[peers::Block {
                inputs: vec![[7; 33]],
                outputs: vec![output(9)],
                kernels: vec![],
            }],
        );
        delta
    }
    #[test]
    fn spending_old_output_preserves_both_mmr_leaves_and_only_clears_its_bit() {
        let mut d = snapshot();
        let mut live = State::empty();
        d.step(0, &mut live, None, None).unwrap();
        assert_eq!(d.apply(&changes(), 1).unwrap(), 0);
        d.step(1, &mut live, None, None).unwrap();
        let mut pruned = State::empty();
        let mut bits = [0];
        for i in 0..2 {
            d.step(i, &mut pruned, Some(&mut bits), None).unwrap();
        }
        let a = live.committed();
        let b = pruned.committed();
        assert_eq!(&a[..72], &b[..72]);
        assert_ne!(&a[72..104], &b[72..104]);
        assert_eq!(num(&b, 104), 1);
        assert_eq!(bits, [0x40]);
        assert!(d.apply(&changes(), 1).is_err());
    }
    #[test]
    fn a_second_extension_takes_out_only_what_was_spent_after_the_first() {
        let block = |spent: u8, new: &[u8]| {
            let mut delta = vec![];
            let outputs = new.iter().map(|v| output(*v)).collect();
            record(&mut delta, &[peers::Block { inputs: vec![[spent; 33]], outputs, kernels: vec![] }]);
            delta
        };
        let gone = |d: &Ledger, bits: &[u8], leaves| d.spent_since(bits, leaves).iter().map(|(l, r)| (*l, r[2])).collect::<Vec<_>>();
        let mut d = snapshot();
        let (bits, leaves) = (d.bits().unwrap(), d.count());
        d.apply(&block(7, &[9, 11]), 1).unwrap();
        assert_eq!(gone(&d, &bits, leaves), [(0, 7)]);
        let (bits, leaves) = (d.bits().unwrap(), d.count());
        assert_eq!(gone(&d, &bits, leaves), []);
        // 9 came after the snapshot. 13 is made and spent within the second part.
        d.apply(&block(9, &[13]), 1).unwrap();
        d.apply(&block(13, &[15]), 1).unwrap();
        assert_eq!(gone(&d, &bits, leaves), [(1, 9)]);
    }
    #[test]
    fn unknown_duplicate_and_truncated_deltas_are_refused() {
        let mut delta = changes();
        delta[8] = 0;
        assert!(snapshot().apply(&delta, 1).is_err());
        let mut delta = changes();
        delta.pop();
        assert!(snapshot().apply(&delta, 1).is_err());
        let mut duplicate = vec![];
        record(
            &mut duplicate,
            &[peers::Block {
                inputs: vec![],
                outputs: vec![output(7)],
                kernels: vec![],
            }],
        );
        assert!(snapshot().apply(&duplicate, 1).is_err());
        assert!(snapshot().apply(&changes(), 0).is_err());
    }
    fn branch_ledger(compact: bool) -> Ledger {
        let mut d = snapshot();
        let a = leaf_hashes(0, &output(1));
        let b = leaf_hashes(1, &output(2));
        d.items = if compact {
            let mut r = vec![1, 1];
            for j in 0..2 {
                r.extend(bridge::hash(&[&2u64.to_be_bytes(), &a[j], &b[j]]));
            }
            r
        } else {
            [pruned(0, &output(1)), pruned(1, &output(2))].concat()
        };
        d.items.extend(output(7));
        d.items.extend(output(8));
        d.count = 0;
        d.live.clear();
        d.ends = vec![0];
        while *d.ends.last().unwrap() < d.items.len() {
            d.index(*d.ends.last().unwrap()).unwrap();
        }
        d
    }
    fn replay(d: &Ledger, n: u64) -> (State, Vec<u8>) {
        let mut bits = vec![0; n.div_ceil(8) as usize];
        let mut s = State::empty();
        for i in 0..d.ends.len() - 1 {
            if s.leaves() == n {
                break;
            }
            d.step(i, &mut s, Some(&mut bits), None).unwrap();
        }
        assert_eq!(s.leaves(), n);
        (s, bits)
    }
    #[test]
    fn old_spend_next_to_pruned_subtree_preserves_both_roots() {
        let mut a = branch_ledger(false);
        let mut b = branch_ledger(true);
        let (before, bits) = replay(&a, 4);
        assert_eq!(before.committed(), replay(&b, 4).0.committed());
        assert_eq!(bits, [0x30]);
        for d in [&mut a, &mut b] {
            assert_eq!(d.apply(&changes(), 1).unwrap(), 2);
            let (cut, new) = replay(d, 4);
            assert_eq!(new, [0x10]);
            let proof = transition::witness(4, &before.body(), &cut.body(), &bits, &new).unwrap();
            assert_eq!(
                bridge::check(&before.committed(), &cut.committed(), &proof),
                Some(1)
            );
        }
        assert_eq!(replay(&a, 5).0.committed(), replay(&b, 5).0.committed());
        for i in [2, 34] {
            let mut wrong = branch_ledger(true);
            wrong.items[i] ^= 1;
            assert_ne!(replay(&wrong, 4).0.committed(), before.committed());
        }
    }
    #[test]
    fn reorg_from_parent_restores_old_output_discards_orphan_and_replays() {
        let mut lost = branch_ledger(true);
        lost.apply(&changes(), 1).unwrap();
        let mut other = vec![];
        record(
            &mut other,
            &[peers::Block {
                inputs: vec![[8; 33]],
                outputs: vec![output(10)],
                kernels: vec![],
            }],
        );
        let mut won = branch_ledger(true);
        won.apply(&other, 1).unwrap();
        assert!(won.live.contains_key(&[7; 33]) && !won.live.contains_key(&[9; 33]));
        let (a, old) = replay(&lost, 4);
        let (b, new) = replay(&won, 4);
        assert!(transition::witness(4, &a.body(), &b.body(), &old, &new)
            .ok()
            .and_then(|w| bridge::check(&a.committed(), &b.committed(), &w))
            .is_none());
        assert!(lost.apply(&changes(), 1).is_err());
        won.apply(&changes(), 1).unwrap();
        let mut replayed = branch_ledger(false);
        other.extend(changes());
        replayed.apply(&other, 2).unwrap();
        assert_eq!(
            replay(&won, 6).0.committed(),
            replay(&replayed, 6).0.committed()
        );
        assert_eq!(replay(&won, 6).1, [0x0c]);
        assert!(won.apply(&changes(), 1).is_err());
    }
}

impl Ledger {
    // Reconstruct the cut in leaf coordinates. A pruned subtree is indivisible.
    pub(super) fn suffix(
        &self,
        previous: &[u8],
        side: &[u8],
        tip: &[u8],
        series: &mut rebuild::Series<'_>,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let bitmap = self.check(tip)?;
        let n = num(previous, 0);
        let mut rest = side;
        let body = field(&mut rest)?;
        let mut s = State::empty();
        let mut i = 0;
        while s.leaves() < n {
            ensure!(i + 1 < self.ends.len(), "missing rangeproof prefix");
            self.step(i, &mut s, None, None)?;
            i += 1;
        }
        ensure!(s.leaves() == n && self.count > n, "invalid or pruned cut");
        let witness = transition::witness(n, body, &s.body(), rest, &bitmap)?;
        let removed = bridge::check(previous, &s.committed(), &witness)
            .context("invalid prefix transition")?;
        event(
            "cut",
            json!({"prefix":n,"removed":removed,"witness_bytes":witness.len()}),
        );
        while i + 1 < self.ends.len() {
            let mut part = Input::new(&s);
            while i + 1 < self.ends.len() && part.unspent < 1024 && part.count < 8192 {
                self.step(i, &mut s, None, Some(&mut part))?;
                i += 1;
            }
            let (buf, j) = part.finish(&s);
            series.emit(&buf, &j, None)?;
        }
        ensure!(s.leaves() == self.count, "missing rangeproof suffix");
        let mut new_side = vec![];
        proof::field(&s.body(), &mut new_side);
        new_side.extend(bitmap);
        Ok((witness, new_side))
    }
}
