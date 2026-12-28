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
    ensure!(outputs.chunks_exact(710).all(|r| r[0] == 0 && r[1] <= 1), "invalid output");
    Ok((inputs, outputs))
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
    pub(super) fn open(root: &Path) -> Result<Self> {
        let items = read(&root.join("data/node/rangeproofs.dump"), 322_261_042)?;
        ensure!(
            sha(&items) == "4e836c641c2b098b5edb1a23c99b7bf1e4f66c83fe1baed9234e9a08d3ef526d",
            "wrong Mainnet snapshot"
        );
        let mut d = Self {
            items,
            ends: vec![122],
            live: HashMap::new(),
            spent: HashSet::new(),
            count: 0,
        };
        while *d.ends.last().unwrap() < d.items.len() {
            d.index(*d.ends.last().unwrap())?;
        }
        ensure!(
            d.count == 9444505 && d.live.len() == 354151,
            "wrong output inventory"
        );
        Ok(d)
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

// Explicit offline kit check. Verify every stored subtree against its own
// guest, and independently reconstruct both endpoints from the public dump.
pub(super) fn inventory(root: &Path, seed: &Points, p: &Programs) -> Result<()> {
    let d = Ledger::open(root)?;
    let bits = d.check(seed.state.tip())?;
    ensure!(seed.ranges.ends_with(&bits), "seed bitmap");
    let raw = read(&root.join("data/node/prefixes.bin"), 80_000_000)?;
    ensure!(
        sha(&raw) == "df0229e0fa8e00193d2271a6924562a041c3e57e66366b1265dacb4796ff69f1",
        "prefix cache"
    );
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
}
