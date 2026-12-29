// SPDX-License-Identifier: Apache-2.0
//! The sum of all unspent outputs of Grin, and the balance of a finished point.
//!
//! ```text
//! sum of unspent outputs = sum of kernel excesses + total_kernel_offset * G
//!                        + 60 GRIN * (height + 1) * H
//! ```
//!
//! The programs walk the output MMR once more, without the range proofs. An
//! item is an unspent output, or a pruned subtree given by its hash. The state
//! names the output MMR root, the bitmap root and the count of unspent
//! outputs. The last program compares these with the finished GSZKR receipt,
//! so the outputs that are added up are exactly the outputs whose range proofs
//! were checked. The rules of the walk are those of `m6/rangeproof-core`; the
//! tests compare the two.
extern crate alloc;
use alloc::vec::Vec;

#[path = "../../../m6/rangeproof-core/src/b2.rs"]
#[allow(dead_code)]
mod b2;
mod point;
use b2::hash;
#[cfg(not(target_os = "zkvm"))]
pub use point::witness;
use point::{Packed, Sum};

pub type Hash = [u8; 32];
/// `leaves 8 | output MMR root 32 | bitmap root 32 | unspent 8 | sum 33 | hash of the body 32`.
pub const STATE: usize = 8 + 32 + 32 + 8 + 33 + 32;
pub type Committed = [u8; STATE];
pub const LEAF: &[u8; 8] = b"GSBLL001";
pub const JOIN: &[u8; 8] = b"GSBLJ001";
pub const UPDATE: &[u8; 8] = b"GSBLU001";
/// A finished point that is also balanced.
pub const ROOT: &[u8; 8] = b"GSFUL001";
/// The journal of the finished point: `GSALL001 | image 32 | history 257 | outputs 144`.
pub const POINT: usize = 40 + PAYLOAD;
pub const PAYLOAD: usize = 257 + 144;
/// Nanogrin created by every block, the first one included.
pub const REWARD: u64 = 60_000_000_000;
/// The first two bytes of every input.
pub const VERSION: u16 = 1;
const DOMAIN: &[u8] = b"GSZKR output balance v1";
const CHUNK_BITS: u64 = 1024;
const CHUNK: usize = 128;
/// Far above any chain, far below an overflow of positions.
const MAX_LEAVES: u64 = 1 << 40;

/// Gives w for the x of a commitment, see `point::open`. Never trusted.
pub type Hint<'a> = &'a mut dyn FnMut(&[u8]) -> Option<[u8; 32]>;

fn nodes(leaves: u64) -> u64 {
    2 * leaves - u64::from(leaves.count_ones())
}
/// Position of the root of the subtree of 2^height leaves that begins at `start`.
fn position(start: u64, height: u32) -> u64 {
    nodes(start) + (2u64 << height) - 2
}
fn leaf(index: u64, features: u8, commitment: &[u8]) -> Hash {
    hash(&[&nodes(index).to_be_bytes(), &[features], commitment])
}
fn chunk(index: u64, bits: &[u8; CHUNK]) -> Hash {
    hash(&[&nodes(index).to_be_bytes(), bits])
}

#[derive(Clone, PartialEq, Debug)]
struct Mmr {
    leaves: u64,
    peaks: Vec<Hash>,
}
impl Mmr {
    fn push(&mut self, height: u32, mut node: Hash) -> Option<()> {
        let count = 1u64.checked_shl(height)?;
        if count > MAX_LEAVES || self.leaves % count != 0 || self.leaves + count > MAX_LEAVES {
            return None;
        }
        let mut at = position(self.leaves, height);
        let mut pending = self.leaves >> height;
        while pending & 1 == 1 {
            at += 1;
            node = b2::parent(at, &self.peaks.pop()?, &node);
            pending >>= 1;
        }
        self.peaks.push(node);
        self.leaves += count;
        Some(())
    }
    fn root(&self) -> Hash {
        b2::bag(nodes(self.leaves), &self.peaks)
    }
    /// First leaf and height of every peak, left to right.
    fn trees(&self) -> impl Iterator<Item = (u64, u32)> {
        let leaves = self.leaves;
        (0..u64::BITS).rev().filter(move |h| leaves >> h & 1 == 1).map(move |h| (leaves >> h >> 1 << h << 1, h))
    }
}

pub struct Reader<'a>(pub &'a [u8]);
impl<'a> Reader<'a> {
    pub fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(part)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_be_bytes)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_be_bytes)
    }
    pub fn field(&mut self) -> Option<&'a [u8]> {
        let size = self.u32()? as usize;
        self.take(size)
    }
    fn mmr(&mut self) -> Option<Mmr> {
        let leaves = self.u64()?;
        self.peaks(leaves)
    }
    fn peaks(&mut self, leaves: u64) -> Option<Mmr> {
        if leaves > MAX_LEAVES {
            return None;
        }
        Some(Mmr { leaves, peaks: (0..leaves.count_ones()).map(|_| self.array()).collect::<Option<_>>()? })
    }
}

/// Where a walk over the output MMR stands.
#[derive(Clone, PartialEq, Debug)]
pub struct State {
    outputs: Mmr,
    unspent: u64,
    /// Bitmap chunks appended so far.
    chunks: Mmr,
    /// Whole empty chunks not appended yet: they are, once a later chunk has a bit.
    empty: u64,
    partial: [u8; CHUNK],
    sum: Packed,
}

/// An output that is spent after the state it is taken from.
#[derive(Clone)]
pub struct Spend {
    pub leaf: u64,
    pub features: u8,
    pub commitment: Packed,
}

impl State {
    /// The state before the first leaf.
    pub fn empty() -> Self {
        let none = || Mmr { leaves: 0, peaks: Vec::new() };
        Self { outputs: none(), unspent: 0, chunks: none(), empty: 0, partial: [0; CHUNK], sum: [0; 33] }
    }
    pub fn leaves(&self) -> u64 {
        self.outputs.leaves
    }
    pub fn read(body: &[u8]) -> Option<Self> {
        let mut r = Reader(body);
        let leaves = r.u64()?;
        let unspent = r.u64()?;
        let outputs = r.peaks(leaves)?;
        let chunks = r.mmr()?;
        let empty = r.u64()?;
        let partial = r.array::<CHUNK>()?;
        let sum = r.array()?;
        let done = (leaves % CHUNK_BITS) as usize;
        if !r.0.is_empty()
            || unspent > leaves
            || chunks.leaves.checked_add(empty)? != leaves / CHUNK_BITS
            || (done..CHUNK * 8).any(|bit| partial[bit / 8] & (0x80 >> (bit % 8)) != 0)
        {
            return None;
        }
        Some(Self { outputs, unspent, chunks, empty, partial, sum })
    }
    /// Everything the next program needs.
    pub fn body(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(self.outputs.leaves.to_be_bytes());
        out.extend(self.unspent.to_be_bytes());
        self.outputs.peaks.iter().for_each(|p| out.extend(p));
        out.extend(self.chunks.leaves.to_be_bytes());
        self.chunks.peaks.iter().for_each(|p| out.extend(p));
        out.extend(self.empty.to_be_bytes());
        out.extend(self.partial);
        out.extend(self.sum);
        out
    }
    /// Root of the bitmap accumulator as Grin builds it for the leaves so far.
    fn bitmap_root(&self) -> Option<Hash> {
        let mut chunks = self.clone();
        if self.partial != [0; CHUNK] {
            chunks.append(self.partial)?;
        }
        Some(chunks.chunks.root())
    }
    /// The bytes a journal carries for this state.
    pub fn committed(&self) -> Option<Committed> {
        let mut out = [0; STATE];
        out[..8].copy_from_slice(&self.outputs.leaves.to_be_bytes());
        out[8..40].copy_from_slice(&self.outputs.root());
        out[40..72].copy_from_slice(&self.bitmap_root()?);
        out[72..80].copy_from_slice(&self.unspent.to_be_bytes());
        out[80..113].copy_from_slice(&self.sum);
        out[113..].copy_from_slice(&hash(&[DOMAIN, &self.body()]));
        Some(out)
    }
    fn append(&mut self, bits: [u8; CHUNK]) -> Option<()> {
        for _ in 0..core::mem::take(&mut self.empty) {
            self.chunks.push(0, chunk(self.chunks.leaves, &[0; CHUNK]))?;
        }
        self.chunks.push(0, chunk(self.chunks.leaves, &bits))
    }
    /// Append equal bits to the bitmap. Called before the output MMR moves.
    fn bits(&mut self, mut count: u64, value: bool) -> Option<()> {
        let mut at = self.outputs.leaves % CHUNK_BITS;
        while count > 0 {
            if at == 0 && !value && count >= CHUNK_BITS {
                self.empty += count / CHUNK_BITS;
                count %= CHUNK_BITS;
                continue;
            }
            let take = (CHUNK_BITS - at).min(count);
            if value {
                for bit in at..at + take {
                    self.partial[(bit / 8) as usize] |= 0x80 >> (bit % 8);
                }
            }
            at += take;
            count -= take;
            if at == CHUNK_BITS {
                let full = core::mem::replace(&mut self.partial, [0; CHUNK]);
                if full == [0; CHUNK] {
                    self.empty += 1;
                } else {
                    self.append(full)?;
                }
                at = 0;
            }
        }
        Some(())
    }
    fn unspent(&mut self, features: u8, commitment: &[u8]) -> Option<()> {
        if features > 1 {
            return None;
        }
        self.bits(1, true)?;
        self.outputs.push(0, leaf(self.outputs.leaves, features, commitment))?;
        self.unspent += 1;
        Some(())
    }
    fn pruned(&mut self, height: u8, node: Hash) -> Option<()> {
        let count = 1u64.checked_shl(height.into())?;
        if count > MAX_LEAVES || self.outputs.leaves % count != 0 {
            return None;
        }
        self.bits(count, false)?;
        self.outputs.push(height.into(), node)
    }

    /// Walk over `count u32 | items`. An item is `0 | features | commitment`
    /// or `1 | height | hash in the output MMR`.
    pub fn walk(&mut self, items: &[u8], hint: Hint) -> Option<()> {
        let mut r = Reader(items);
        let count = r.u32()?;
        if count == 0 {
            return None;
        }
        let mut sum = Sum::new(&self.sum)?;
        for _ in 0..count {
            match r.array()? {
                [0, features] => {
                    let commitment = r.take(33)?;
                    self.unspent(features, commitment)?;
                    sum.add(commitment, hint(&commitment[1..])?, false)?;
                }
                [1, height] => self.pruned(height, r.array()?)?,
                _ => return None,
            }
        }
        if !r.0.is_empty() {
            return None;
        }
        self.sum = sum.packed();
        Some(())
    }

    /// The same leaves with some outputs spent. `witness` holds the hashes of
    /// the untouched subtrees and the old bytes of the touched bitmap chunks.
    /// Each spent output is found under the old output MMR peaks, its bit under
    /// the old bitmap peaks, and it leaves the bitmap, the count and the sum.
    pub fn spend(&mut self, spends: &[Spend], witness: &[u8], hint: Hint) -> Option<()> {
        if spends.windows(2).any(|w| w[0].leaf >= w[1].leaf) || spends.last().is_some_and(|s| s.leaf >= self.outputs.leaves) {
            return None;
        }
        let mut r = Reader(witness);
        let within = |start: u64, count: u64| {
            let at = |leaf| spends.partition_point(|s| s.leaf < leaf);
            &spends[at(start)..at(start.saturating_add(count))]
        };
        for ((start, height), peak) in self.outputs.trees().zip(&self.outputs.peaks) {
            let part = within(start, 1 << height);
            if !part.is_empty() && outputs(start, height, part, &mut r)? != *peak {
                return None;
            }
        }
        let trees: Vec<_> = self.chunks.trees().collect();
        for ((start, height), peak) in trees.into_iter().zip(self.chunks.peaks.iter_mut()) {
            let part = within(start * CHUNK_BITS, CHUNK_BITS << height);
            if !part.is_empty() {
                let (old, new) = bitmap(start, height, part, &mut r)?;
                if old != *peak {
                    return None;
                }
                *peak = new;
            }
        }
        // What is left lies in chunks not appended yet: these are empty, or partial.
        let rest = within(self.chunks.leaves * CHUNK_BITS, u64::MAX);
        let last = self.outputs.leaves / CHUNK_BITS;
        for s in rest {
            if s.leaf / CHUNK_BITS != last {
                return None;
            }
            clear(&mut self.partial, s.leaf)?;
        }
        if !r.0.is_empty() {
            return None;
        }
        let mut sum = Sum::new(&self.sum)?;
        for s in spends {
            sum.add(&s.commitment, hint(&s.commitment[1..])?, true)?;
        }
        self.sum = sum.packed();
        self.unspent = self.unspent.checked_sub(spends.len() as u64)?;
        Some(())
    }
}

fn clear(bits: &mut [u8; CHUNK], leaf: u64) -> Option<()> {
    let bit = leaf % CHUNK_BITS;
    let (byte, mask) = (&mut bits[(bit / 8) as usize], 0x80u8 >> (bit % 8));
    if *byte & mask == 0 {
        return None;
    }
    *byte ^= mask;
    Some(())
}

/// Hash of an output subtree that holds every one of `spends`.
fn outputs(start: u64, height: u32, spends: &[Spend], r: &mut Reader) -> Option<Hash> {
    let [first, ..] = spends else { return r.array() };
    if height == 0 {
        return (first.features <= 1).then(|| leaf(start, first.features, &first.commitment));
    }
    let middle = start + (1 << (height - 1));
    let (a, b) = spends.split_at(spends.partition_point(|s| s.leaf < middle));
    let left = outputs(start, height - 1, a, r)?;
    let right = outputs(middle, height - 1, b, r)?;
    Some(b2::parent(position(start, height), &left, &right))
}

/// Hashes of a bitmap subtree before and after the bits of `spends` are cleared.
fn bitmap(start: u64, height: u32, spends: &[Spend], r: &mut Reader) -> Option<(Hash, Hash)> {
    if spends.is_empty() {
        let same = r.array()?;
        return Some((same, same));
    }
    if height == 0 {
        let mut bits = r.array::<CHUNK>()?;
        let old = chunk(start, &bits);
        for s in spends {
            clear(&mut bits, s.leaf)?;
        }
        return Some((old, chunk(start, &bits)));
    }
    let middle = start + (1 << (height - 1));
    let (a, b) = spends.split_at(spends.partition_point(|s| s.leaf < middle * CHUNK_BITS));
    let (a, x) = bitmap(start, height - 1, a, r)?;
    let (b, y) = bitmap(middle, height - 1, b, r)?;
    let at = position(start, height);
    Some((b2::parent(at, &a, &b), b2::parent(at, &x, &y)))
}

/// The leaf program on `body length u32 | body | count u32 | items`: `LEAF | before | after`.
pub fn run_leaf(input: &[u8], hint: Hint) -> Option<Vec<u8>> {
    let mut r = Reader(input);
    let mut state = State::read(r.field()?)?;
    let mut journal = LEAF.to_vec();
    journal.extend(state.committed()?);
    state.walk(r.0, hint)?;
    journal.extend(state.committed()?);
    Some(journal)
}

/// The state that follows `end` when some of its outputs are spent, on
/// `body length u32 | body | spends u32 | leaf u64, features, commitment each | witness`.
pub fn run_cut(end: &Committed, input: &[u8], hint: Hint) -> Option<Committed> {
    let mut r = Reader(input);
    let mut state = State::read(r.field()?)?;
    if state.committed()? != *end {
        return None;
    }
    let count = r.u32()?;
    let mut spends = Vec::new();
    for _ in 0..count {
        let leaf = r.u64()?;
        let [features] = r.array()?;
        spends.push(Spend { leaf, features, commitment: r.array()? });
    }
    state.spend(&spends, r.0, hint)?;
    state.committed()
}

/// Is the finished point balanced? `payload` is its journal after the image,
/// `end` the last state of the walk, `header` the whole last header.
pub fn check_point(payload: &[u8; PAYLOAD], end: &Committed, header: &[u8]) -> Option<()> {
    let (history, outputs) = payload.split_at(257);
    // The same leaves, the same output MMR, the same bitmap, the same count.
    if end[..40] != outputs[..40] || end[40..72] != outputs[72..104] || end[72..80] != outputs[104..112] {
        return None;
    }
    // The receipt carries the hash of the whole header: no field can differ.
    if header.len() != 247 + (42 * usize::from(*header.get(246)?)).div_ceil(8)
        || hash(&[header]) != history[112..144]
        || header[2..10] != history[..8]
    {
        return None;
    }
    let height = u64::from_be_bytes(header[2..10].try_into().ok()?);
    let value = height.checked_add(1)?.checked_mul(REWARD)?;
    let balanced = point::balanced(
        end[80..113].try_into().ok()?,
        history[224..].try_into().ok()?,
        header[178..210].try_into().ok()?,
        value,
    )?;
    balanced.then_some(())
}

/// The witness for `State::spend`. `bits` is the old bitmap, highest bit first,
/// `node` gives the hash of an output subtree by its first leaf and height.
#[cfg(not(target_os = "zkvm"))]
pub fn plan(old: &State, spends: &[Spend], bits: &[u8], node: &mut dyn FnMut(u64, u32) -> Option<Hash>) -> Option<Vec<u8>> {
    fn outputs(start: u64, height: u32, s: &[Spend], node: &mut dyn FnMut(u64, u32) -> Option<Hash>, out: &mut Vec<u8>) -> Option<()> {
        if s.is_empty() {
            out.extend(node(start, height)?);
        } else if height > 0 {
            let middle = start + (1 << (height - 1));
            let (a, b) = s.split_at(s.partition_point(|s| s.leaf < middle));
            outputs(start, height - 1, a, node, out)?;
            outputs(middle, height - 1, b, node, out)?;
        }
        Some(())
    }
    fn page(bits: &[u8], index: u64) -> Option<[u8; CHUNK]> {
        let at = usize::try_from(index).ok()? * CHUNK;
        bits.get(at..at + CHUNK)?.try_into().ok()
    }
    fn same(start: u64, height: u32, bits: &[u8]) -> Option<Hash> {
        if height == 0 {
            return Some(chunk(start, &page(bits, start)?));
        }
        let (a, b) = (same(start, height - 1, bits)?, same(start + (1 << (height - 1)), height - 1, bits)?);
        Some(b2::parent(position(start, height), &a, &b))
    }
    fn bitmap(start: u64, height: u32, s: &[Spend], bits: &[u8], out: &mut Vec<u8>) -> Option<()> {
        if s.is_empty() {
            out.extend(same(start, height, bits)?);
        } else if height == 0 {
            out.extend(page(bits, start)?);
        } else {
            let middle = start + (1 << (height - 1));
            let (a, b) = s.split_at(s.partition_point(|s| s.leaf < middle * CHUNK_BITS));
            bitmap(start, height - 1, a, bits, out)?;
            bitmap(middle, height - 1, b, bits, out)?;
        }
        Some(())
    }
    let within = |start: u64, count: u64| {
        let at = |leaf| spends.partition_point(|s| s.leaf < leaf);
        &spends[at(start)..at(start + count)]
    };
    let mut out = Vec::new();
    for (start, height) in old.outputs.trees() {
        let part = within(start, 1 << height);
        if !part.is_empty() {
            outputs(start, height, part, node, &mut out)?;
        }
    }
    for (start, height) in old.chunks.trees() {
        let part = within(start * CHUNK_BITS, CHUNK_BITS << height);
        if !part.is_empty() {
            bitmap(start, height, part, bits, &mut out)?;
        }
    }
    Some(out)
}
