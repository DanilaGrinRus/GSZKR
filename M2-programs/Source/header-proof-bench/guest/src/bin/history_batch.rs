#![no_main]

// Mainnet header proof for consecutive windows. The start commitment must
// be supplied by the caller when interpreting a receipt.
use std::collections::VecDeque;

use blake2::{digest::consts::U32, Blake2b, Digest};
use risc0_zkvm::guest::env;

#[path = "../era_pow.rs"]
mod era_pow;
#[path = "../extension_format.rs"]
mod format;

const HEADER_PREFIX: usize = 247;
const FORK_INTERVAL: u64 = 262_080;
const CONTEXT: usize = 62;
const DMA_ROWS: usize = CONTEXT - 1;
const MAX_HEIGHT: u64 = u64::MAX / BLOCK_WEIGHT - 1;
const GENESIS: &[u8] =
    include_bytes!("../../../../research-genesis-receipt/guest/src/mainnet-genesis.bin");
const INITIAL_SECONDARY_SCALE: u64 = (2 << (29 - 24)) * 29;
const BLOCK_WEIGHT: u64 = 40_000;
type Hash = [u8; 32];

risc0_zkvm::guest::entry!(main);

fn hash(parts: &[&[u8]]) -> Hash {
    let mut hasher = Blake2b::<U32>::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_be_bytes(bytes[offset..offset + 8].try_into().unwrap())
}

fn nodes(leaves: u64) -> u64 {
    2 * leaves - u64::from(leaves.count_ones())
}

fn root(leaves: u64, peaks: &[Hash]) -> Hash {
    let Some((last, left)) = peaks.split_last() else {
        return [0; 32];
    };
    let size = nodes(leaves).to_be_bytes();
    left.iter().rev().fold(*last, |right, peak| hash(&[&size, peak, &right]))
}

fn leaf_count(size: u64, bound: u64) -> u64 {
    let (mut low, mut high) = (0, bound);
    assert!(size <= nodes(high));
    while low < high {
        let middle = low + (high - low) / 2;
        if nodes(middle) < size {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    assert_eq!(size, nodes(low), "invalid MMR size");
    low
}

struct Header {
    wire: Vec<u8>,
    id: Hash,
}

impl Header {
    fn read() -> Self {
        let mut prefix = [0; HEADER_PREFIX];
        env::read_slice(&mut prefix);
        let bits = usize::from(prefix[246]);
        assert!(bits == 29 || (31..=63).contains(&bits), "edge bits");
        let mut wire = Vec::with_capacity(HEADER_PREFIX + (42 * bits).div_ceil(8));
        wire.extend(prefix);
        wire.resize(HEADER_PREFIX + (42 * bits).div_ceil(8), 0);
        env::read_slice(&mut wire[HEADER_PREFIX..]);
        let id = hash(&[&wire[HEADER_PREFIX..]]);
        Self { wire, id }
    }

    fn height(&self) -> u64 {
        u64_at(&self.wire, 2)
    }

    fn timestamp(&self) -> u64 {
        // Grin 5.5.2 reads a signed i64 limited to Chrono dates. Mainnet
        // genesis is positive and every successor must be strictly later.
        let time = u64_at(&self.wire, 10);
        assert!(time <= 8_210_266_790_400, "timestamp outside Grin bounds");
        time
    }

    fn total_work(&self) -> u64 {
        u64_at(&self.wire, 226)
    }

    fn scaling(&self) -> u32 {
        u32::from_be_bytes(self.wire[234..238].try_into().unwrap())
    }

    fn secondary(&self) -> bool {
        self.wire[246] == 29
    }
}

#[derive(Clone, Copy)]
struct Row {
    time: u64,
    work: u64,
    scaling: u32,
    secondary: bool,
}

struct State {
    tip: Header,
    rows: VecDeque<Row>,
    peaks: Vec<Hash>,
}

impl State {
    fn read(peak_count: usize, context_count: usize) -> Self {
        let mut peaks = Vec::with_capacity(32);
        for _ in 0..peak_count {
            let mut peak = [0; 32];
            env::read_slice(&mut peak);
            peaks.push(peak);
        }
        let tip = Header::read();
        let first = tip.height();
        assert!(first <= MAX_HEIGHT - (context_count as u64 - 1));
        assert!(context_count == CONTEXT || first == 0, "truncated difficulty context");
        assert_eq!(peak_count, first.count_ones() as usize);
        let mut state = Self {
            tip,
            rows: VecDeque::with_capacity(DMA_ROWS),
            peaks,
        };
        if first == 0 {
            assert_eq!(&state.tip.wire[..], GENESIS, "wrong Mainnet genesis");
            state.rows.push_back(Row {
                time: state.tip.timestamp(),
                work: state.tip.total_work(),
                scaling: state.tip.scaling(),
                secondary: state.tip.secondary(),
            });
        }
        Self::add_peak(&state.tip, &mut state.peaks);
        for _ in 1..context_count {
            state.add(Header::read());
        }
        state
    }

    fn add_peak(header: &Header, peaks: &mut Vec<Hash>) {
        let height = header.height();
        if height > 0 {
            assert_eq!(&header.wire[50..82], &root(height, peaks), "previous MMR root");
        }
        let mut position = nodes(height);
        let mut peak = hash(&[&position.to_be_bytes(), &header.wire[HEADER_PREFIX..]]);
        for _ in 0..height.trailing_ones() {
            position += 1;
            let left = peaks.pop().expect("missing prefix peak");
            peak = hash(&[&position.to_be_bytes(), &left, &peak]);
        }
        peaks.push(peak);
    }

    fn add(&mut self, header: Header) {
        assert_eq!(header.height(), self.tip.height() + 1, "height");
        assert_eq!(&header.wire[18..50], &self.tip.id, "parent hash");
        assert!(header.timestamp() > self.tip.timestamp(), "timestamp");
        let work = header.total_work().checked_sub(self.tip.total_work()).expect("total work");
        assert!(work > 0);
        Self::add_peak(&header, &mut self.peaks);
        if self.rows.len() == DMA_ROWS {
            self.rows.pop_front();
        }
        self.rows.push_back(Row {
            time: header.timestamp(),
            work,
            scaling: header.scaling(),
            secondary: header.secondary(),
        });
        self.tip = header;
    }

    fn difficulty(&self, height: u64, version: u16) -> (u64, u32) {
        let latest = *self.rows.back().unwrap();
        if version == 5 {
            let interval = latest.time - self.rows[DMA_ROWS - 2].time;
            let work = latest.work.checked_mul(14_400).unwrap() / (14_340 + interval);
            return (work.max(16_384), 0);
        }

        let real_count = self.rows.len();
        let missing = (DMA_ROWS - real_count) as u64;
        let missing_work = missing.saturating_sub(1);
        let preceding = self.rows.get(real_count.saturating_sub(2));
        let interval = if real_count > 1 {
            latest.time - preceding.unwrap().time
        } else {
            60
        };
        let oldest_time = self.rows[0].time.saturating_sub(missing.saturating_mul(interval));
        let (work, scaling, secondary) = self.rows.iter().skip(usize::from(missing == 0)).fold(
            (missing_work * latest.work, missing_work * INITIAL_SECONDARY_SCALE, missing_work),
            |(work, scale, secondary), row| {
                (work + row.work, scale + u64::from(row.scaling), secondary + u64::from(row.secondary))
            },
        );
        let elapsed = latest.time - oldest_time;
        let adjusted = (elapsed.checked_add(7_200).expect("elapsed") / 3).clamp(1_800, 7_200);
        let target = 90 - height / 11_648;
        let target_count = 60 * target;
        let adjusted_count = ((100 * secondary + 12 * target_count) / 13)
            .clamp(target_count / 2, target_count * 2);
        let scaling = (scaling * target / adjusted_count.max(1)).max(13);
        ((work * 60 / adjusted).max(3), u32::try_from(scaling).unwrap())
    }

    fn advance(&mut self, header: Header) {
        let height = header.height();
        assert_eq!(height, self.tip.height() + 1, "height");
        assert!(height <= MAX_HEIGHT);
        let version = u16::try_from((1 + height / FORK_INTERVAL).min(5)).unwrap();
        assert_eq!(&header.wire[..2], &version.to_be_bytes(), "version");
        assert!(!header.secondary() || version < 5, "secondary PoW after HF4");

        let bound = (height + 1) * BLOCK_WEIGHT;
        let outputs = leaf_count(u64_at(&header.wire, 210), bound);
        let kernels = leaf_count(u64_at(&header.wire, 218), bound);
        let prior_outputs = leaf_count(u64_at(&self.tip.wire, 210), bound);
        let prior_kernels = leaf_count(u64_at(&self.tip.wire, 218), bound);
        assert!(outputs > prior_outputs && kernels > prior_kernels);
        assert!(21 * (outputs - prior_outputs) + 3 * (kernels - prior_kernels) <= BLOCK_WEIGHT);
        assert!(21 * outputs + 3 * kernels <= bound);

        let (work, scaling) = self.difficulty(height, version);
        assert_eq!(header.total_work().checked_sub(self.tip.total_work()), Some(work), "difficulty");
        if version < 5 {
            assert_eq!(header.scaling(), scaling, "secondary scaling");
        }
        let bits = header.wire[246];
        let scale = if header.secondary() {
            u64::from(scaling)
        } else {
            let expiry = if bits == 31 && height >= 524_160 {
                1 + (height - 524_160) / 10_080
            } else {
                0
            };
            (2u64 << (bits - 24)) * u64::from(bits).saturating_sub(expiry)
        };
        let hash_work = u64_at(&header.id, 0).max(1);
        assert!((u128::from(scale) << 64) >= u128::from(work) * u128::from(hash_work), "insufficient work");
        era_pow::check_cycle(&header.wire);
        self.add(header);
    }

    fn summary(&self) -> [u8; format::STATE_LEN] {
        let mut hasher = Blake2b::<U32>::new();
        hasher.update(b"GRIN history checkpoint v1");
        hasher.update(&self.tip.wire);
        for row in &self.rows {
            hasher.update(row.time.to_be_bytes());
            hasher.update(row.work.to_be_bytes());
            hasher.update(row.scaling.to_be_bytes());
            hasher.update([u8::from(row.secondary)]);
        }
        for peak in &self.peaks {
            hasher.update(peak);
        }

        let mut result = [0; format::STATE_LEN];
        result[..8].copy_from_slice(&self.tip.height().to_be_bytes());
        result[8..40].copy_from_slice(&self.tip.id);
        result[40..48].copy_from_slice(&self.tip.total_work().to_be_bytes());
        result[48..80].copy_from_slice(&root(self.tip.height() + 1, &self.peaks));
        result[80..].copy_from_slice(&hasher.finalize());
        result
    }
}

fn main() {
    let mut config = [0u8; 4];
    env::read_slice(&mut config);
    let count = u16::from_be_bytes(config[..2].try_into().unwrap());
    assert!((1..=1024).contains(&count));
    let peak_count = usize::from(config[2]);
    assert!(peak_count <= 32);
    let context_count = usize::from(config[3]);
    assert!((1..=CONTEXT).contains(&context_count));
    let mut state = State::read(peak_count, context_count);
    let before = state.summary();
    for _ in 0..count {
        state.advance(Header::read());
    }
    env::commit_slice(&format::journal(&before, &state.summary()));
}
