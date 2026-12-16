// SPDX-License-Identifier: Apache-2.0
//! Common to the zkVM and native planner. Two authenticated M6 states at
//! the SAME leaf count may differ only by 1 -> 0 bitmap changes. The left
//! receipt covers the prefix. The right receipt proves the appended suffix.
use blake2::{digest::consts::U32, Blake2b, Digest};
type Hash = [u8; 32];
pub const DOMAIN: &[u8; 8] = b"GRINRT1\0";
pub const MAX: usize = 36 * 1024 * 1024;

pub fn hash(parts: &[&[u8]]) -> Hash {
    let mut h = Blake2b::<U32>::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}
pub fn nodes(n: u64) -> u64 {
    2 * n - u64::from(n.count_ones())
}

fn take<'a>(p: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (a, b) = p.split_at_checked(n)?;
    *p = b;
    Some(a)
}
fn count(p: &mut &[u8]) -> Option<u64> {
    Some(u64::from_be_bytes(take(p, 8)?.try_into().ok()?))
}

struct Body<'a> {
    n: u64,
    live: u64,
    trees: &'a [u8],
    full: u64,
    chunks: &'a [u8],
    partial: &'a [u8],
}
impl<'a> Body<'a> {
    fn read(src: &mut &'a [u8], state: &[u8]) -> Option<Self> {
        let len = u32::from_be_bytes(take(src, 4)?.try_into().ok()?) as usize;
        if len > 6304 || state.len() != 144 {
            return None;
        }
        let mut b = take(src, len)?;
        if hash(&[b"GRIN range proof checkpoint v1", b]) != state[112..] {
            return None;
        }
        let n = count(&mut b)?;
        let live = count(&mut b)?;
        if !(1..=1 << 27).contains(&n)
            || live > n
            || state[..8] != n.to_be_bytes()
            || state[104..112] != live.to_be_bytes()
        {
            return None;
        }
        let trees = take(&mut b, 64 * n.count_ones() as usize)?;
        let full = count(&mut b)?;
        if full > n / 1024 {
            return None;
        }
        let chunks = take(&mut b, 32 * full.count_ones() as usize)?;
        if count(&mut b)? != n / 1024 - full || b.len() != 128 {
            return None;
        }
        let tail = (n % 1024) as usize;
        if (tail..1024).any(|i| b[i / 8] & (128 >> (i % 8)) != 0) {
            return None;
        }
        Some(Self {
            n,
            live,
            trees,
            full,
            chunks,
            partial: b,
        })
    }
}

#[derive(Default)]
struct Peaks {
    n: u64,
    stack: Vec<Hash>,
}
impl Peaks {
    fn push(&mut self, height: u8, mut h: Hash) -> Option<()> {
        let width = 1u64 << height;
        if self.n % width != 0 {
            return None;
        }
        let mut pos = nodes(self.n) + 2 * width - 2;
        let mut q = self.n >> height;
        while q & 1 != 0 {
            pos += 1;
            h = hash(&[&pos.to_be_bytes(), &self.stack.pop()?, &h]);
            q >>= 1;
        }
        self.stack.push(h);
        self.n += width;
        Some(())
    }
    fn matches(&self, b: &Body) -> bool {
        self.n == b.full && self.stack.concat() == b.chunks
    }
}
fn removed(a: &[u8], b: &[u8]) -> Option<u64> {
    let mut count = 0;
    for (&x, &y) in a.iter().zip(b) {
        if y & !x != 0 {
            return None;
        }
        count += u64::from((x ^ y).count_ones());
    }
    Some(count)
}

/// Unchanged subtrees are shared at exactly the same positions. An opened
/// chunk contains its old and replacement bytes. If the new bitmap ends
/// earlier, all dropped chunks must be opened and shown to be zero after
/// the change. The last retained full chunk must be nonempty.
pub fn check(old: &[u8], cut: &[u8], mut proof: &[u8]) -> Option<u64> {
    if proof.len() > MAX {
        return None;
    }
    let a = Body::read(&mut proof, old)?;
    let b = Body::read(&mut proof, cut)?;
    if a.n != b.n || a.trees != b.trees || old[..72] != cut[..72] || b.full > a.full {
        return None;
    }
    let mut spent = removed(a.partial, b.partial)?;
    let (mut left, mut right) = (Peaks::default(), Peaks::default());
    while left.n < a.full {
        let at = left.n;
        let tag = take(&mut proof, 1)?[0];
        if tag == 0 {
            let x = take(&mut proof, 128)?;
            let y = take(&mut proof, 128)?;
            spent += removed(x, y)?;
            let pos = nodes(at).to_be_bytes();
            left.push(0, hash(&[&pos, x]))?;
            if at < b.full {
                if at + 1 == b.full && y.iter().all(|v| *v == 0) {
                    return None;
                }
                right.push(0, hash(&[&pos, y]))?;
            } else if y.iter().any(|v| *v != 0) {
                return None;
            }
        } else {
            let height = tag - 1;
            if height > 17 || at + (1u64 << height) > b.full {
                return None;
            }
            if a.full != b.full && at + (1u64 << height) == b.full {
                return None;
            }
            let h = take(&mut proof, 32)?.try_into().ok()?;
            left.push(height, h)?;
            right.push(height, h)?;
        }
    }
    if !proof.is_empty()
        || !left.matches(&a)
        || !right.matches(&b)
        || a.live.checked_sub(spent)? != b.live
    {
        return None;
    }
    Some(spent)
}
