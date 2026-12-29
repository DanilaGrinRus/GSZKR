// SPDX-License-Identifier: Apache-2.0
// Windows host implementation of GSZKR M3's wire model. All work and MMR
// commitments are recomputed independently of the RISC Zero guests.
use anyhow::{ensure, Context, Result};
use blake2::{digest::consts::U32, Blake2b, Digest};
use std::collections::VecDeque;

pub type Hash = [u8; 32];
pub const GENESIS: &[u8; 400] = include_bytes!("../assets/mainnet-genesis.bin");
pub const INITIAL: &[u8; 112] = include_bytes!("../assets/history-genesis-state.bin");
pub const CUTOVER: u64 = 4_149_868;
pub const IMAGE: &str = "719b95bf2dba837fec2a0384f821e0394f68db1ca8af95f798d3ca7d15ee7f44";
pub const DEMO_IMAGE: &str = "6b9f4e42af90b062661557ec809478ae00f4972c7e31e8037563bfbb7bced455";
pub const GEN_HASH: &str = "40adad0aec27797b48840aa9e00472015c21baea118ce7a2ff1a82c0f8f5bf82";
pub const ANCHORS: &[(usize, &str)] = &[
    (
        62,
        "00000aae555da4eab5a955eaf4b9ac3ca9bd9daccdaad018db2c623b0d9b2215",
    ),
    (
        64,
        "0000259dfbf81efb2a8af86e4bc2f7f4b4fd49567e1fbcaa43cf2a83a09cae29",
    ),
    (
        80,
        "000012384fbf6aa2046e1e7b85021ed82081a7e3744891b9b6d7ea83a5b85db3",
    ),
    (
        96,
        "00000ab61a8daf2c84f69b9260d12fc14c6a60d16750438440f9787353863c99",
    ),
    (
        128,
        "000022c62104fb7e787c8c2bf17d0f122574cc70f84ace0b9510773b40630932",
    ),
    (
        256,
        "00001487b438da8f1d6db287b4bdeff1b2d972f851133dd9edc152cc93d0d134",
    ),
];
pub fn split<'a>(data: &mut &'a [u8], len: usize) -> Result<&'a [u8]> {
    let (a, b) = data.split_at_checked(len).context("short frame")?;
    *data = b;
    Ok(a)
}
pub fn framed(data: &mut &[u8]) -> Result<Vec<u8>> {
    let n = u16::from_be_bytes(split(data, 2)?.try_into()?) as usize;
    let header = split(data, n)?;
    ensure!(width(header)? == n, "invalid header length");
    Ok(header.to_vec())
}
pub fn width(h: &[u8]) -> Result<usize> {
    let bits = *h.get(246).context("short header")? as usize;
    ensure!(bits == 29 || (31..=63).contains(&bits), "invalid edge bits");
    Ok(247 + (42 * bits).div_ceil(8))
}
pub fn wire(h: &[u8], buf: &mut Vec<u8>) {
    buf.extend((h.len() as u16).to_be_bytes());
    buf.extend(h);
}
fn hash(parts: &[&[u8]]) -> Hash {
    let mut b = Blake2b::<U32>::new();
    for part in parts {
        b.update(part);
    }
    b.finalize().into()
}
pub fn id(h: &[u8]) -> Hash {
    hash(&[&h[247..]])
}
pub fn num(h: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(h[at..at + 8].try_into().unwrap())
}
fn nodes(n: u64) -> u64 {
    2 * n - u64::from(n.count_ones())
}
fn root(n: u64, peaks: &[Hash]) -> Hash {
    let pos = nodes(n).to_be_bytes();
    peaks
        .iter()
        .rev()
        .copied()
        .reduce(|r, l| hash(&[&pos, &l, &r]))
        .unwrap_or_default()
}
#[derive(Clone, Default)]
pub struct History {
    // MMR peaks immediately BEFORE each retained header.
    window: VecDeque<(Vec<u8>, Vec<Hash>)>,
    peaks: Vec<Hash>,
}
impl History {
    /// Check the base whenever the authenticated 62-header window covers it.
    pub fn agrees_with(&self, height: u64, hash: &str, work: u64) -> bool {
        self.window.iter().find(|(h, _)| num(h,2) == height)
            .is_none_or(|(h, _)| hex::encode(id(h)) == hash && num(h,226) == work)
    }
    pub fn genesis() -> Result<Self> {
        let mut state = Self::default();
        state.push(GENESIS)?;
        ensure!(
            hex::encode(id(GENESIS)) == GEN_HASH && state.summary() == INITIAL,
            "genesis mismatch"
        );
        Ok(state)
    }
    pub fn tip(&self) -> &[u8] {
        &self.window.back().unwrap().0
    }
    pub fn height(&self) -> u64 {
        num(self.tip(), 2)
    }
    pub fn work(&self) -> u64 {
        num(self.tip(), 226)
    }
    pub fn mmr(&self) -> Hash {
        root(self.height() + 1, &self.peaks)
    }
    pub fn push(&mut self, h: &[u8]) -> Result<()> {
        ensure!(h.len() == width(h)?, "header length");
        ensure!(num(h, 10) <= 8_210_266_790_400, "timestamp outside Grin bounds");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
        ensure!(
            on_time(num(h, 10), now.as_secs()),
            "block {} is dated in the future; check the clock of this computer",
            num(h, 2)
        );
        let height = num(h, 2);
        ensure!(
            height < u64::MAX / 2 && height.count_ones() as usize == self.peaks.len(),
            "MMR shape"
        );
        if !self.window.is_empty() {
            ensure!(
                height == self.height() + 1 && h[18..50] == id(self.tip()),
                "unlinked header"
            );
            ensure!(num(h, 10) > num(self.tip(), 10), "non-increasing time");
            ensure!(num(h, 226) > self.work(), "non-increasing work");
        }
        ensure!(
            height == 0 || h[50..82] == root(height, &self.peaks),
            "incorrect previous MMR root"
        );
        if self.window.len() == 62 {
            self.window.pop_front();
        }
        self.window.push_back((h.to_vec(), self.peaks.clone()));
        let mut pos = nodes(height);
        let mut next = hash(&[&pos.to_be_bytes(), &h[247..]]);
        for _ in 0..height.trailing_ones() {
            pos += 1;
            next = hash(&[
                &pos.to_be_bytes(),
                &self.peaks.pop().context("missing peak")?,
                &next,
            ]);
        }
        self.peaks.push(next);
        Ok(())
    }
    pub fn summary(&self) -> Vec<u8> {
        let mut b = Blake2b::<U32>::new();
        b.update(b"GRIN history checkpoint v1");
        b.update(self.tip());
        let mut work = 0;
        for (i, (h, _)) in self.window.iter().enumerate() {
            let current = num(h, 226);
            if i > 0 || (num(h, 2) == 0 && self.window.len() < 62) {
                b.update(&h[10..18]);
                b.update((current - work).to_be_bytes());
                b.update(&h[234..238]);
                b.update([u8::from(h[246] == 29)]);
            }
            work = current;
        }
        for p in &self.peaks {
            b.update(p);
        }
        [
            &self.tip()[2..10],
            &id(self.tip()),
            &self.tip()[226..234],
            &self.mmr(),
            &b.finalize()[..],
        ]
        .concat()
    }
    pub(super) fn context(&self, framing: bool) -> Vec<u8> {
        let peaks = &self.window.front().unwrap().1;
        let mut out = vec![peaks.len() as u8, self.window.len() as u8];
        for p in peaks {
            out.extend(p);
        }
        for (h, _) in &self.window {
            if framing {
                wire(h, &mut out)
            } else {
                out.extend(h)
            }
        }
        out
    }
    pub fn batch(&mut self, fresh: &[Vec<u8>]) -> Result<(Vec<u8>, Vec<u8>)> {
        ensure!(!fresh.is_empty() && fresh.len() <= 128, "batch size");
        let mut input = (fresh.len() as u16).to_be_bytes().to_vec();
        input.extend(self.context(false));
        let mut journal = b"GRINX01\0".to_vec();
        journal.extend(self.summary());
        for h in fresh {
            self.push(h)?;
            input.extend(h);
        }
        journal.extend(self.summary());
        Ok((input, journal))
    }
    pub fn image(&self) -> &'static str {
        if self.height() >= CUTOVER { IMAGE } else { DEMO_IMAGE }
    }
    pub fn journal(&self) -> Vec<u8> {
        let mut j = b"GRINR01\0".to_vec();
        j.extend(hex::decode(self.image()).unwrap());
        j.extend(INITIAL);
        j.extend(self.summary());
        j
    }
    pub fn pack(&self, proof: &[u8]) -> Vec<u8> {
        let mut raw = b"GRINPT1\0".to_vec();
        raw.extend(((8 + 264 + proof.len()) as u32).to_be_bytes());
        raw.extend(b"GRINGP1\0");
        raw.extend(self.journal());
        raw.extend(proof);
        raw.extend(b"GRINCTX1");
        raw.extend(self.context(true));
        raw
    }
    pub fn open(mut raw: &[u8]) -> Result<(Self, &[u8])> {
        ensure!(split(&mut raw, 8)? == b"GRINPT1\0", "point format");
        let size = u32::from_be_bytes(split(&mut raw, 4)?.try_into()?) as usize;
        let mut proof = split(&mut raw, size)?;
        ensure!(
            split(&mut proof, 8)? == b"GRINGP1\0" && split(&mut raw, 8)? == b"GRINCTX1",
            "point tags"
        );
        let journal = split(&mut proof, 264)?;
        ensure!(
            !proof.is_empty() && proof.len() <= 2 * 1024 * 1024,
            "receipt size"
        );
        let state = Self::from_context(raw)?;
        ensure!(journal == state.journal(), "context mismatch");
        Ok((state, proof))
    }

    pub(super) fn from_context(mut raw: &[u8]) -> Result<Self> {
        let nums = split(&mut raw, 2)?;
        ensure!(nums[0] <= 63 && nums[1] == 62, "invalid context");
        let mut state = Self::default();
        for _ in 0..nums[0] {
            state.peaks.push(split(&mut raw, 32)?.try_into()?);
        }
        for _ in 0..62 {
            state.push(&framed(&mut raw)?)?;
        }
        ensure!(
            raw.is_empty() && state.height() >= 62,
            "context mismatch"
        );
        Ok(state)
    }
}

/// Grin's future time limit, 5 minutes. The proof cannot know the time. One
/// block with a far date would bring the difficulty of a fork to the minimum.
fn on_time(time: u64, now: u64) -> bool {
    time <= now.saturating_add(300)
}

#[test]
fn blocks_from_the_future_are_refused() {
    assert!(on_time(1_000, 700) && !on_time(1_001, 700));
    let mut state = History::genesis().unwrap();
    let mut next = state.tip().to_vec();
    next[2..10].copy_from_slice(&1u64.to_be_bytes());
    next[10..18].copy_from_slice(&8_000_000_000_000u64.to_be_bytes());
    let error = state.push(&next).unwrap_err().to_string();
    assert!(error.contains("dated in the future"), "{error}");
}
