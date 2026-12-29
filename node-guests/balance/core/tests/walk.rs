// SPDX-License-Identifier: Apache-2.0
//! The walk against the range proof rules as Point Maker states them, and
//! against a plain sum of points.
#[path = "../../../../point-maker-win/src/node/state.rs"]
#[allow(dead_code)]
mod ranges;
use ranges::State as Ranges;
use gszkr_balance_core::*;
use k256::{elliptic_curve::sec1::ToEncodedPoint, ProjectivePoint as P, Scalar};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}
fn hint(x: &[u8]) -> Option<[u8; 32]> {
    witness(x)
}
fn commitment(p: P) -> [u8; 33] {
    let e = p.to_affine().to_encoded_point(false);
    let b = e.as_bytes();
    let mut c = [0; 33];
    c[1..].copy_from_slice(&b[1..33]);
    // 8 if y is a square: w^2 = y or w^2 = -y
    let w = k256::FieldElement::from_bytes(&witness(&b[1..33]).unwrap().into()).unwrap();
    c[0] = if w.square().normalize().to_bytes()[..] == b[33..] { 8 } else { 9 };
    c
}
fn packed(p: P) -> [u8; 33] {
    let mut out = [0; 33];
    let e = p.to_affine().to_encoded_point(true);
    if e.as_bytes().len() == 33 {
        out.copy_from_slice(e.as_bytes());
    }
    out
}
#[derive(Clone)]
struct Output {
    p: P,
    c: [u8; 33],
    f: u8,
    live: bool,
}
fn make(r: &mut Rng, n: usize, live: u64) -> Vec<Output> {
    (0..n)
        .map(|_| {
            let p = P::GENERATOR * Scalar::from(r.next() | 1);
            Output { p, c: commitment(p), f: r.below(2) as u8, live: r.below(100) < live }
        })
        .collect()
}
fn nodes(n: u64) -> u64 {
    2 * n - u64::from(n.count_ones())
}
fn leaf_hash(i: u64, o: &Output) -> [u8; 32] {
    blake(&[&nodes(i).to_be_bytes(), &[o.f], &o.c])
}
/// The plain `blake2` crate, so that a wrong hash cannot hide.
fn blake(parts: &[&[u8]]) -> [u8; 32] {
    use blake2::{digest::consts::U32, Blake2b, Digest};
    let mut h = Blake2b::<U32>::new();
    parts.iter().for_each(|p| h.update(p));
    h.finalize().into()
}
fn subtree(at: u64, all: &[Output]) -> [u8; 32] {
    if all.len() == 1 {
        return leaf_hash(at, &all[0]);
    }
    let (a, b) = all.split_at(all.len() / 2);
    let pos = nodes(at) + 2 * all.len() as u64 - 2;
    blake(&[&pos.to_be_bytes(), &subtree(at, a), &subtree(at + a.len() as u64, b)])
}
/// Items from `from` on; spent stretches become subtrees where that is possible.
fn items(all: &[Output], from: usize, to: usize) -> Vec<u8> {
    let (mut out, mut count, mut i) = (vec![], 0u32, from);
    while i < to {
        if all[i].live {
            out.extend([0, all[i].f]);
            out.extend(all[i].c);
            i += 1;
        } else {
            let mut h = 0u32;
            while i % (2usize << h) == 0 && i + (2usize << h) <= to && all[i..i + (2usize << h)].iter().all(|o| !o.live) {
                h += 1;
            }
            let node = subtree(i as u64, &all[i..i + (1 << h)]);
            out.extend([1, h as u8]);
            out.extend(node);
            i += 1 << h;
        }
        count += 1;
    }
    [&count.to_be_bytes()[..], &out].concat()
}
fn plain(all: &[Output]) -> [u8; 33] {
    packed(all.iter().filter(|o| o.live).fold(P::IDENTITY, |a, o| a + o.p))
}
fn walked(all: &[Output], cuts: &[usize]) -> State {
    let mut s = State::empty();
    let mut from = 0;
    for &to in cuts.iter().chain([&all.len()]) {
        if to > from {
            let body = s.body();
            let part = items(all, from, to);
            let j = run_leaf(&[&(body.len() as u32).to_be_bytes()[..], &body, &part].concat(), &mut hint).unwrap();
            assert_eq!(j[8..8 + STATE], s.committed().unwrap());
            s.walk(&part, &mut hint).unwrap();
            assert_eq!(j[8 + STATE..], s.committed().unwrap());
            assert_eq!(State::read(&s.body()), Some(s.clone()));
            from = to;
        }
    }
    s
}
/// The same leaves in the state of the range proof program.
fn reference(all: &[Output]) -> [u8; 144] {
    let mut s = Ranges::empty();
    let mut i = 0;
    while i < all.len() {
        if all[i].live {
            s.push_unspent(all[i].f, &all[i].c, &[7; 675]).unwrap();
        } else {
            s.push_pruned(0, leaf_hash(i as u64, &all[i]), [9; 32]).unwrap();
        }
        i += 1;
    }
    s.committed()
}
fn agree(s: &State, all: &[Output]) {
    let (mine, theirs) = (s.committed().unwrap(), reference(all));
    assert_eq!(mine[..40], theirs[..40], "leaves and output root");
    assert_eq!(mine[40..72], theirs[72..104], "bitmap root");
    assert_eq!(mine[72..80], theirs[104..112], "count");
    assert_eq!(mine[80..113], plain(all), "sum");
}

#[test]
fn walks_agree_with_the_range_proof_rules_and_a_plain_sum() {
    let mut r = Rng(0x9e3779b97f4a7c15);
    for (n, live) in [(1, 100), (2, 50), (3, 0), (7, 60), (1023, 5), (1024, 3), (1025, 100), (2048, 1), (3500, 10), (5000, 1)] {
        let all = make(&mut r, n, live);
        agree(&walked(&all, &[]), &all);
        let mut cuts: Vec<_> = (0..4).map(|_| r.below(n as u64) as usize).collect();
        cuts.sort();
        agree(&walked(&all, &cuts), &all);
    }
}

fn spend(old: &State, all: &mut [Output], which: &[usize]) -> (Vec<Spend>, Vec<u8>) {
    let spends: Vec<_> = which.iter().map(|&i| Spend { leaf: i as u64, features: all[i].f, commitment: all[i].c }).collect();
    let bits = |all: &[Output]| {
        let mut b = vec![0u8; all.len().div_ceil(8)];
        all.iter().enumerate().filter(|(_, o)| o.live).for_each(|(i, _)| b[i / 8] |= 0x80 >> (i % 8));
        b
    };
    let w = plan(old, &spends, &bits(all), &mut |start, height| Some(subtree(start, &all[start as usize..(start + (1 << height)) as usize]))).unwrap();
    which.iter().for_each(|&i| all[i].live = false);
    (spends, w)
}

#[test]
fn spending_gives_the_state_of_a_walk_without_these_outputs() {
    let mut r = Rng(77);
    for n in [1usize, 2, 5, 1000, 1024, 1025, 2047, 3072, 4100, 6000] {
        for share in [1, 7, 60, 100] {
            let mut all = make(&mut r, n, 40);
            all[0].live = true;
            let old = walked(&all, &[]);
            let which: Vec<_> = (0..n).filter(|&i| all[i].live && r.below(100) < share).collect();
            let before = all.clone();
            let (spends, w) = spend(&old, &mut all, &which);
            let mut new = old.clone();
            new.spend(&spends, &w, &mut hint).unwrap();
            // The bitmap may keep an empty last chunk. More outputs always follow.
            let more = make(&mut r, 40, 100);
            all.extend(more);
            let part = items(&all, n, n + 40);
            let mut after = new.clone();
            after.walk(&part, &mut hint).unwrap();
            agree(&after, &all);
            if which.is_empty() {
                continue;
            }
            let bad = |spends: &[Spend], w: &[u8]| assert!(old.clone().spend(spends, w, &mut hint).is_none());
            // Any changed, missing or additional byte of the witness.
            for i in [0, w.len() / 2, w.len().saturating_sub(1)] {
                if i < w.len() {
                    let mut x = w.clone();
                    x[i] ^= 1;
                    bad(&spends, &x);
                }
            }
            bad(&spends, &[&w[..], &[0]].concat());
            if !w.is_empty() {
                bad(&spends, &w[..w.len() - 1]);
            }
            // Another commitment, other features, another leaf, twice the same one.
            let k = r.below(spends.len() as u64) as usize;
            let mut x = spends.clone();
            x[k].commitment = commitment(P::GENERATOR * Scalar::from(r.next() | 1));
            bad(&x, &w);
            let mut x = spends.clone();
            x[k].commitment[0] ^= 1;
            bad(&x, &w);
            let mut x = spends.clone();
            x[k].features ^= 1;
            bad(&x, &w);
            let mut x = spends.clone();
            x.insert(k, x[k].clone());
            bad(&x, &w);
            let mut x = spends.clone();
            x[k].leaf = n as u64;
            bad(&x, &w);
            // An output that was spent already.
            if let Some(i) = (0..n).find(|&i| !before[i].live) {
                let mut x = spends.clone();
                x.push(Spend { leaf: i as u64, features: before[i].f, commitment: before[i].c });
                x.sort_by_key(|s| s.leaf);
                let mut y = before.clone();
                y[i].live = true;
                let mut wrong = which.clone();
                wrong.push(i);
                wrong.sort();
                let (_, w) = spend(&old, &mut y, &wrong);
                bad(&x, &w);
            }
        }
    }
}

#[test]
fn changed_items_never_give_the_same_journal() {
    let mut r = Rng(5);
    let all = make(&mut r, 300, 50);
    let body = State::empty().body();
    let part = items(&all, 0, 300);
    let input = [&(body.len() as u32).to_be_bytes()[..], &body, &part].concat();
    let good = run_leaf(&input, &mut hint).unwrap();
    for _ in 0..400 {
        let mut x = input.clone();
        let i = r.below(x.len() as u64) as usize;
        x[i] ^= 1 << r.below(8);
        assert_ne!(run_leaf(&x, &mut |x| witness(x).or(Some([1; 32]))), Some(good.clone()), "byte {i}");
    }
    // A witness for the other root, or none, is refused.
    let mut wrong = |x: &[u8]| {
        let w = k256::FieldElement::from_bytes(&witness(x)?.into()).unwrap();
        Some(w.double().normalize().to_bytes().into())
    };
    assert!(run_leaf(&input, &mut wrong).is_none());
    assert!(run_leaf(&input, &mut |_| None).is_none());
}

#[test]
fn equal_and_opposite_points_and_infinity() {
    let p = P::GENERATOR * Scalar::from(12345u64);
    let one = Output { p, c: commitment(p), f: 0, live: true };
    let minus = Output { p: -p, c: commitment(-p), f: 0, live: true };
    agree(&walked(&[one.clone(), one.clone()], &[]), &[one.clone(), one.clone()]);
    let zero = walked(&[one.clone(), minus.clone()], &[1]);
    agree(&zero, &[one.clone(), minus.clone()]);
    assert_eq!(zero.committed().unwrap()[80..113], [0; 33]);
    agree(&walked(&[one.clone(), minus.clone(), one.clone()], &[2]), &[one.clone(), minus, one]);
}

#[test]
fn balance_rule() {
    let (height, offset) = (777u64, Scalar::from(424242u64));
    let hp = {
        let mut x = [0u8; 33];
        // H itself as a commitment: its y is not a square.
        x[0] = 9;
        for i in 0..32 {
            x[1 + i] = u8::from_str_radix(&"50929b74c1a04954b78b4b6035e97a5e078a5a0f28ec96d547bfee9ace803ac0"[2 * i..2 * i + 2], 16).unwrap();
        }
        let y = k256::FieldElement::from_bytes(&witness(&x[1..]).unwrap().into()).unwrap().square().negate(1).normalize();
        let e = k256::EncodedPoint::from_affine_coordinates(x[1..].into(), &y.to_bytes(), false);
        use k256::elliptic_curve::sec1::FromEncodedPoint;
        P::from(k256::AffinePoint::from_encoded_point(&e).unwrap())
    };
    let kernels = P::GENERATOR * Scalar::from(99u64);
    let outputs = kernels + P::GENERATOR * offset + hp * Scalar::from((height + 1) * REWARD);
    let mut header = vec![0u8; 247 + (42usize * 32).div_ceil(8)];
    header[2..10].copy_from_slice(&height.to_be_bytes());
    header[178..210].copy_from_slice(&offset.to_bytes());
    header[246] = 32;
    let build = |header: &[u8], outputs: P, kernels: P| {
        let mut end = [3u8; STATE];
        end[80..113].copy_from_slice(&packed(outputs));
        let mut payload = [3u8; PAYLOAD];
        payload[..8].copy_from_slice(&header[2..10]);
        payload[112..144].copy_from_slice(&blake(&[header]));
        payload[224..257].copy_from_slice(&packed(kernels));
        (payload, end)
    };
    let (payload, end) = build(&header, outputs, kernels);
    assert_eq!(check_point(&payload, &end, &header), Some(()));
    // One nanogrin, one height, another offset, another kernel sum.
    for wrong in [outputs + hp, outputs - hp, outputs + P::GENERATOR, -outputs, P::IDENTITY] {
        let (payload, end) = build(&header, wrong, kernels);
        assert_eq!(check_point(&payload, &end, &header), None);
    }
    let (payload2, end2) = build(&header, outputs, kernels + P::GENERATOR);
    assert_eq!(check_point(&payload2, &end2, &header), None);
    for i in [9, 209] {
        let mut h = header.clone();
        h[i] ^= 1;
        assert_eq!(check_point(&payload, &end, &h), None, "the hash of the header");
        let (payload, end) = build(&h, outputs, kernels);
        assert_eq!(check_point(&payload, &end, &h), None, "the balance");
    }
    // Every field that ties the walk to the point.
    for i in 0..80 {
        let mut x = end;
        x[i] ^= 1;
        assert_eq!(check_point(&payload, &x, &header), None, "state byte {i}");
    }
    assert_eq!(check_point(&payload, &end, &header[..header.len() - 1]), None);
    assert_eq!(check_point(&payload, &end, &[]), None);
}

/// Small walks for the program inside the zkVM, whose sums take another path
/// than the ones above. Run with VECTORS=DIR, then `kprove execute` on each.
#[test]
#[ignore = "writes files for tools-fast/bal_vectors.sh"]
fn vectors_for_the_zkvm() {
    let dir = std::path::PathBuf::from(std::env::var("VECTORS").unwrap());
    let mut r = Rng(0xfeed);
    let p = P::GENERATOR * Scalar::from(12345u64);
    let q = P::GENERATOR * Scalar::from(777u64);
    let one = |p: P| Output { p, c: commitment(p), f: 0, live: true };
    // Before the cut the running sum is what the name says.
    let mut cases = vec![
        ("equal", vec![one(p), one(p), one(q)], 0),
        ("equal-to-the-sum", vec![one(p), one(q), one(p + q)], 0),
        ("opposite", vec![one(p), one(-p)], 0),
        ("opposite-then-more", vec![one(p), one(-p), one(q), one(q), one(-q)], 0),
        ("from-infinity", vec![one(p), one(-p), one(q), one(p)], 2),
        ("to-infinity", vec![one(p), one(q), one(-(p + q))], 2),
        ("doubles-the-start", vec![one(p), one(p)], 1),
    ];
    for i in 0..12 {
        let n = 1 + r.below(3000) as usize;
        let all = make(&mut r, n, [2, 30, 100][i % 3]);
        cases.push(("random", all, r.below(n as u64) as usize));
    }
    for (i, (name, all, cut)) in cases.into_iter().enumerate() {
        let body = walked(&all[..cut], &[]).body();
        let data = [&(body.len() as u32).to_be_bytes()[..], &body, &items(&all, cut, all.len())].concat();
        let mut roots = vec![];
        let journal = run_leaf(&data, &mut |x| {
            let w = witness(x)?;
            roots.extend(w);
            Some(w)
        })
        .unwrap();
        agree(&walked(&all, &[cut]), &all);
        let input = [&VERSION.to_be_bytes()[..], &(data.len() as u32).to_be_bytes(), &data, &roots].concat();
        std::fs::write(dir.join(format!("{i:02}-{name}.in")), &input).unwrap();
        std::fs::write(dir.join(format!("{i:02}-{name}.exp")), journal).unwrap();
        // The root of the other y, and a changed root, must stop the program.
        if !roots.is_empty() {
            let at = input.len() - 32;
            let w = k256::FieldElement::from_bytes(input[at..].into()).unwrap();
            let twice: [u8; 32] = w.double().normalize().to_bytes().into();
            std::fs::write(dir.join(format!("{i:02}-{name}.bad")), [&input[..at], &twice].concat()).unwrap();
        }
    }
}
