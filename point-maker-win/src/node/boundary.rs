// SPDX-License-Identifier: Apache-2.0
//! Optional, untrusted right siblings for a cut through a pruned PMMR.
//! Only uses public outputs already retained in a producer's changes.bin.
//! No wallet data, receipt changes, live-bit decisions or network backfills.
use super::*;
use bridge::{hash, nodes};
use state::Hash;

pub(super) const KIND: u8 = 0x62;
pub(super) const REQUEST: usize = 32 + 32 + 5 * 8;
const MAX: u64 = 1 << 27; // same leaf bound as M6
type Pair = [Hash; 2];

/// The fixed part of a validated M6 state body. Called only on Points::open
/// results, after open_point has bound both peak lists to the receipt.
fn peaks(p: &Points) -> Result<(u64, Vec<Pair>)> {
    let mut point = p.ranges.get(8..).context("M6 header")?;
    ranges::field(&mut point)?;
    let mut body = ranges::field(&mut point)?;
    let n = u64::from_be_bytes(split(&mut body, 8)?.try_into()?);
    ensure!((1..=MAX).contains(&n), "leaf count");
    split(&mut body, 8)?;
    let size = n.count_ones() as usize * 32;
    let outputs = split(&mut body, size)?;
    let proofs = split(&mut body, size)?;
    let mut v = Vec::new();
    for (a, b) in outputs.chunks_exact(32).zip(proofs.chunks_exact(32)) {
        v.push([a.try_into()?, b.try_into()?]);
    }
    Ok((n, v))
}

pub(super) struct Index {
    first: u64,
    // Slot i-first is populated when the right child starting at i
    // closes. Incomplete slots cannot be addressed by a valid query.
    right: Vec<Pair>,
}

impl Index {
    fn append(&mut self, stack: &mut Vec<Pair>, item: &[u8]) -> Result<()> {
        let i = self.end();
        ensure!(i < MAX, "index ceiling");
        let mut child = ranges::leaf_hashes(i, item);
        self.right.push([[0; 32]; 2]);
        let mut pos = nodes(i);
        let mut width = 1;
        while i & width != 0 {
            let start = i + 1 - width;
            if start >= self.first {
                self.right[(start - self.first) as usize] = child;
            }
            let left = stack.pop().context("missing peak")?;
            pos += 1;
            for j in 0..2 {
                child[j] = hash(&[&pos.to_be_bytes(), &left[j], &child[j]]);
            }
            width *= 2;
        }
        stack.push(child);
        Ok(())
    }

    fn build(base: &Points, tip: &Points, mut delta: &[u8]) -> Result<Self> {
        let (first, mut stack) = peaks(base)?;
        let (end, expected) = peaks(tip)?;
        let count = tip
            .state
            .height()
            .checked_sub(BASE)
            .context("before base")?;
        ensure!(
            base.state.height() == BASE && end > first && end - first <= (delta.len() / 710) as u64,
            "inconsistent index endpoints"
        );
        let mut index = Self {
            first,
            right: Vec::new(),
        };
        index.right.try_reserve_exact((end - first) as usize)?;
        for _ in 0..count {
            let (_, outputs) = ranges::block(&mut delta)?;
            for item in outputs.chunks_exact(710) {
                ensure!(index.end() < end, "extra indexed output");
                index.append(&mut stack, item)?;
            }
        }
        ensure!(
            delta.is_empty() && index.end() == end && stack == expected,
            "index does not match verified M6 peaks"
        );
        Ok(index)
    }

    pub(super) fn prepare(base: &Points, tip: &Points, delta: &[u8]) -> Option<Self> {
        if tip.state.height() == BASE {
            return None;
        }
        match Self::build(base, tip, delta) {
            Ok(index) => {
                event(
                    "boundary_index",
                    json!({"first":index.first,"end":index.end(),
                    "height":tip.state.height(),"bytes":index.right.len()*64}),
                );
                Some(index)
            }
            Err(e) => {
                event("boundary_unavailable", json!({"reason":e.to_string()}));
                None
            }
        }
    }

    fn end(&self) -> u64 {
        self.first + self.right.len() as u64
    }

    fn witness(&self, cut: Cut) -> Result<Vec<u8>> {
        let size = cut.size()?;
        ensure!(
            self.first <= cut.n && cut.end() <= self.end(),
            "not indexed"
        );
        let mut out = Vec::with_capacity(size);
        let mut i = cut.n;
        while i < cut.end() {
            let pair = &self.right[(i - self.first) as usize];
            for (tree, &(_, stop)) in cut.spans.iter().enumerate() {
                if i < stop {
                    out.extend(pair[tree]);
                }
            }
            i += low_bit(i);
        }
        Ok(out)
    }

    pub(super) fn respond(&self, id: &Hash, req: &[u8; REQUEST]) -> Result<Vec<u8>> {
        ensure!(
            &req[..32] == id && req[32..64] != [0; 32],
            "wrong generation or context"
        );
        let cut = Cut {
            n: num(req, 64),
            spans: [(num(req, 72), num(req, 80)), (num(req, 88), num(req, 96))],
        };
        let mut response = binding(req).to_vec();
        response.extend(self.witness(cut)?);
        Ok(response)
    }
}

fn low_bit(i: u64) -> u64 {
    i & i.wrapping_neg()
}

#[derive(Copy, Clone)]
pub(super) struct Cut {
    pub n: u64,
    pub spans: [(u64, u64); 2],
}

impl Cut {
    fn end(self) -> u64 {
        self.spans[0].1.max(self.spans[1].1)
    }

    pub(super) fn size(self) -> Result<usize> {
        ensure!((1..MAX).contains(&self.n), "invalid cut");
        let mut size = 0;
        for (l, s) in self.spans {
            if (l, s) == (self.n, self.n) {
                continue;
            }
            ensure!(l < self.n && self.n < s && s <= MAX, "not crossing");
            let w = s - l;
            ensure!(w.is_power_of_two() && l % w == 0, "misaligned subtree");
            let mut i = self.n;
            while i < s {
                i += low_bit(i);
                size += 32;
            }
            ensure!(i == s, "incomplete cover");
        }
        ensure!(size != 0, "no crossing");
        Ok(size)
    }

    pub(super) fn request(self, id: &[u8], context: &[u8]) -> Result<[u8; REQUEST]> {
        self.size()?;
        ensure!(
            id.len() == 32 && context.len() == 32 && context != [0; 32],
            "context digest"
        );
        let mut req = id.to_vec();
        req.extend(context);
        req.extend(self.n.to_be_bytes());
        for (l, s) in self.spans {
            req.extend(l.to_be_bytes());
            req.extend(s.to_be_bytes());
        }
        Ok(req.try_into().unwrap())
    }
}

pub(super) fn binding(req: &[u8; REQUEST]) -> Hash {
    Sha256::new()
        .chain_update(b"GSZK\x02\x01")
        .chain_update([KIND])
        .chain_update(req)
        .finalize()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent recursive implementation, including the absolute PMMR
    // node index. Compare both asymmetric covers for every cut of 64 leaves.
    fn tree(first: u64, width: u64, which: usize, rows: &[[u8; 710]]) -> Hash {
        let at = (nodes(first) + 2 * width - 2).to_be_bytes();
        if width == 1 {
            let row = &rows[first as usize];
            if which == 0 {
                hash(&[&at, &row[1..35]])
            } else {
                hash(&[&at, &675u64.to_be_bytes(), &row[35..]])
            }
        } else {
            let m = width / 2;
            hash(&[
                &at,
                &tree(first, m, which, rows),
                &tree(first + m, m, which, rows),
            ])
        }
    }

    #[test]
    fn all_crossings_with_a_non_aligned_base() {
        let mut rows = [[0; 710]; 64];
        for (i, row) in rows.iter_mut().enumerate() {
            row[1] = (i % 2) as u8;
            row[5] = i as u8;
            row[97] = (64 - i) as u8;
        }
        let first = 5;
        let mut stack: Vec<Pair> = [(0, 4), (4, 1)]
            .into_iter()
            .map(|(i, w)| [tree(i, w, 0, &rows), tree(i, w, 1, &rows)])
            .collect();
        let mut index = Index {
            first,
            right: vec![],
        };
        for row in &rows[first as usize..] {
            index.append(&mut stack, row).unwrap();
        }
        assert_eq!(stack, vec![[tree(0, 64, 0, &rows), tree(0, 64, 1, &rows)]]);
        for n in first..64 {
            let mut intervals = vec![(n, n)];
            for w in [2, 4, 8, 16, 32, 64] {
                let l = n / w * w;
                if l < n {
                    intervals.push((l, l + w));
                }
            }
            for &a in &intervals {
                for &b in &intervals {
                    let cut = Cut { n, spans: [a, b] };
                    let mut expected = vec![];
                    let mut i = n;
                    while i < cut.end() {
                        let w = 1 << i.trailing_zeros();
                        for (j, (_, end)) in [a, b].into_iter().enumerate() {
                            if i < end {
                                expected.extend(tree(i, w, j, &rows));
                            }
                        }
                        i += w;
                    }
                    if expected.is_empty() {
                        assert!(index.witness(cut).is_err());
                    } else {
                        assert_eq!(index.witness(cut).unwrap(), expected);
                    }
                }
            }
        }
    }

    #[test]
    fn refuses_invalid_or_unavailable_cuts() {
        let index = Index {
            first: 5,
            right: vec![[[1; 32]; 2]; 9],
        };
        for (n, l, s) in [
            (0, 0, 1),
            (3, 2, 4),
            (5, 4, 16),
            (5, 5, 6),
            (5, 3, 7),
            (5, 4, 7),
            (5, 6, 7),
            (5, 4, 5),
            (5, 0, u64::MAX),
            (u64::MAX, 0, 1),
        ] {
            assert!(index
                .witness(Cut {
                    n,
                    spans: [(l, s), (n, n)]
                })
                .is_err());
        }
        let request = Cut {
            n: 5,
            spans: [(4, 6), (5, 5)],
        }
        .request(&[1; 32], &[2; 32])
        .unwrap();
        assert!(index.respond(&[2; 32], &request).is_err());
        assert_eq!(index.respond(&[1; 32], &request).unwrap().len(), 64);
        assert_eq!(
            Cut {
                n: 1,
                spans: [(0, MAX); 2]
            }
            .size()
            .unwrap(),
            27 * 64
        );
    }

    #[test]
    fn mainnet_3631283_known_answer() {
        // Historic geometry only. No receipt below the Mainnet floor is loaded.
        let n = 8_774_167u64;
        let mut index = Index {
            first: n,
            right: vec![],
        };
        // Left siblings are irrelevant to right-child hashes.
        let mut stack = vec![[[0; 32]; 2]; n.count_ones() as usize];
        for row in include_bytes!("testdata/3631284-3631292.outputs").chunks_exact(710) {
            index.append(&mut stack, row).unwrap();
        }
        let cut = Cut {
            n,
            spans: [(8_774_144, 8_774_176); 2],
        };
        let proof = index.witness(cut).unwrap();
        assert_eq!(proof.len(), 128);
        assert_eq!(
            sha(&proof),
            "7f86c1adbfce8a104efac169921909696000378f3faadd75aa98ef232a395aa1"
        );
    }
}
