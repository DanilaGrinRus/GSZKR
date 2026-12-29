// SPDX-License-Identifier: Apache-2.0
//! Sparse bitmap witness and recursion. No old commitment or range proof
//! is needed in the guest. Unchanged full chunks share a single hash per
//! maximal aligned subtree. New outputs use the original M6 image.
use super::*;
use state::State;

fn subtree(chunks: &[u8], at: u64, height: u8) -> [u8; 32] {
    if height == 0 {
        return bridge::hash(&[&bridge::nodes(at).to_be_bytes(), chunks]);
    }
    let n = 1u64 << (height - 1);
    let (l, r) = chunks.split_at(n as usize * 128);
    let pos = bridge::nodes(at) + (2u64 << height) - 2;
    bridge::hash(&[
        &pos.to_be_bytes(),
        &subtree(l, at, height - 1),
        &subtree(r, at + n, height - 1),
    ])
}

fn full_bits(bits: &[u8], n: u64) -> Result<&[u8]> {
    let b = bits
        .get(..(n / 1024) as usize * 128)
        .context("short bitmap")?;
    Ok(&b[..b
        .chunks_exact(128)
        .rposition(|c| c.iter().any(|x| *x != 0))
        .map_or(0, |i| 128 * (i + 1))])
}

pub(super) fn witness(n: u64, a: &[u8], b: &[u8], old: &[u8], new: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for body in [a, b] {
        out.extend(u32::try_from(body.len())?.to_be_bytes());
        out.extend(body);
    }
    let left = full_bits(old, n)?;
    let right = full_bits(new, n)?;
    ensure!(right.len() <= left.len(), "bitmap gained an old page");
    let keep = right.len() / 128;
    let mut i = 0;
    let common = if right.len() == left.len() {
        keep
    } else {
        keep.saturating_sub(1)
    };
    while i < left.len() / 128 {
        let at = 128 * i;
        if i < common && left[at..at + 128] == right[at..at + 128] {
            let mut depth = 0;
            while depth < 17 {
                let size = 2usize << depth;
                let end = at + 128 * size;
                if i % size != 0 || i + size > common || left[at..end] != right[at..end] {
                    break;
                }
                depth += 1;
            }
            out.push(depth + 1);
            let width = 1 << depth;
            out.extend(subtree(&left[at..at + 128 * width], i as u64, depth));
            i += width;
        } else {
            out.push(0);
            out.extend(&left[at..at + 128]);
            // The packed bitmap may have new outputs in its partial page.
            // Only complete pages below n appear in this stream.
            out.extend(&new[at..at + 128]);
            i += 1;
        }
    }
    Ok(out)
}

pub(super) struct Prepared {
    proof: Vec<u8>,
    previous: Receipt,
    cut: [u8; 144],
}
impl Prepared {
    pub(super) fn new(
        programs: &proof::Programs,
        old: &[u8],
        cut: &State,
        new_bits: &[u8],
    ) -> Result<Self> {
        // old comes from Points::open. Check the boundaries and pinned
        // receipt again before feeding it into a recursive proof.
        let mut rest = old.get(8..).context("M6 previous")?;
        fn field<'a>(raw: &mut &'a [u8]) -> Result<&'a [u8]> {
            let count = u32::from_be_bytes(split(raw, 4)?.try_into()?) as usize;
            split(raw, count)
        }
        let container = field(&mut rest)?;
        let old_body = field(&mut rest)?;
        ensure!(container.len() > 336, "missing M6 receipt");
        let elf = if old.starts_with(b"GRINRPT2") {
            &programs.rt
        } else {
            &programs.rj
        };
        let previous = load_proof(&container[336..], &container[8..336], elf)?;
        let old_state = &previous.journal.bytes[184..];
        let proof = witness(cut.leaves(), old_body, &cut.body(), rest, new_bits)?;
        let cut = cut.committed();
        let spent =
            bridge::check(old_state, &cut, &proof).context("invalid M6 bitmap transition")?;
        event(
            "transition",
            json!({"prefix":num(&cut,0),"removed":spent,"witness_bytes":proof.len(),"recursive":old.starts_with(b"GRINRPT2")}),
        );
        Ok(Self {
            proof,
            previous,
            cut,
        })
    }
    pub(super) fn seal(
        self,
        programs: &proof::Programs,
        prover: &dyn Prover,
        suffix: Receipt,
    ) -> Result<Receipt> {
        let mut input = m6::TRANSITION_IMAGE.to_vec();
        input.extend(&self.previous.journal.bytes);
        let mut j = bridge::DOMAIN.to_vec();
        j.extend(m6::TRANSITION_IMAGE);
        j.extend(&self.previous.journal.bytes[40..184]);
        let right = &suffix.journal.bytes;
        let branch = right.starts_with(b"GRINRR1\0");
        let off = if branch { 40 } else { 8 };
        ensure!(
            right.len() == off + 288 && right[off..off + 144] == self.cut,
            "wrong M6 suffix"
        );
        j.extend(&right[off + 144..]);
        input.push(u8::from(branch));
        input.extend(right);
        input.extend(u32::try_from(self.proof.len())?.to_be_bytes());
        input.extend(self.proof);
        prove(
            prover,
            &programs.rt,
            &input,
            &j,
            vec![self.previous, suffix],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The same output/rangeproof leaves on both sides. Only their bitmap
    // differs. The real leaf guest checks curve points in the integration test.
    fn state(n: u64, bits: &[u8]) -> State {
        let mut s = State::empty();
        for i in 0..n {
            let pos = bridge::nodes(i).to_be_bytes();
            let cm = [(i % 211) as u8; 33];
            let proof = [(i % 251) as u8; 675];
            if bits[(i / 8) as usize] & (128 >> (i % 8)) != 0 {
                s.push_unspent(0, &cm, &proof).unwrap();
            } else {
                s.push_pruned(
                    0,
                    bridge::hash(&[&pos, &[0], &cm]),
                    bridge::hash(&[&pos, &675u64.to_be_bytes(), &proof]),
                )
                .unwrap();
            }
        }
        s
    }
    fn exercise(n: u64, old: &[u8], new: &[u8], expected: Option<u64>) {
        let a = state(n, old);
        let b = state(n, new);
        let proof = witness(n, &a.body(), &b.body(), old, new);
        if let Ok(proof) = proof {
            let check = |w: &[u8]| bridge::check(&a.committed(), &b.committed(), w);
            assert_eq!(check(&proof), expected);
            if expected.is_some() {
                assert!(check(&[&proof[..], &[0]].concat()).is_none());
                for i in [0, 6, proof.len() / 2, proof.len() - 1] {
                    let mut bad = proof.clone();
                    bad[i] ^= 1;
                    assert!(check(&bad).is_none(), "accepted change at {i}");
                    assert!(check(&proof[..i]).is_none());
                }
                let mut swapped = b.committed();
                swapped[41] ^= 1;
                assert!(bridge::check(&a.committed(), &swapped, &proof).is_none());
            }
        } else {
            assert_eq!(expected, None)
        }
    }

    #[test]
    fn changes_in_peaks_partial_and_dropped_pages() {
        let mut old = vec![0u8; 128 * 15 + 1];
        for i in [0, 1, 2, 4, 7, 10, 13, 14, 15] {
            old[i * 128] = 0x80
        }
        let n = 1024 * 15 + 1;
        exercise(n, &old, &old, Some(0));
        let mut new = old.clone();
        for i in [0, 10, 15] {
            new[i * 128] = 0
        }
        exercise(n, &old, &new, Some(3));
        for i in [14, 13] {
            new[i * 128] = 0
        }
        exercise(n, &old, &new, Some(5));
        exercise(n, &old, &vec![0; old.len()], Some(9));
        exercise(n, &new, &old, None);
    }
    #[test]
    fn no_old_bit_can_be_revived_even_at_equal_count() {
        exercise(7, &[0x80], &[0x40], None);
        exercise(7, &[0x80], &[0], Some(1));
        let a = vec![0x33; 256];
        let mut b = a.clone();
        b[0] = 0x55;
        exercise(2048, &a, &b, None);
        b[0] = 0;
        exercise(2048, &a, &b, Some(4));
    }
    #[test]
    fn deferred_pages_and_padding() {
        let mut a = vec![0; 385];
        a[128] = 0x01;
        a[384] = 0x80;
        let mut b = a.clone();
        b[384] = 0;
        exercise(3073, &a, &b, Some(1));
        b[384] = 0x7f; // bits outside the old prefix belong to the suffix
        exercise(3073, &a, &b, Some(1));
        b[256] = 0x10;
        exercise(3073, &a, &b, None);
    }
}
