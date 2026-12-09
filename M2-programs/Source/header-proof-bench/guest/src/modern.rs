//! Bounded Mainnet v5/Cuckatoo32 relation for the archived continuation.

use blake2::{digest::consts::U32, Blake2b, Digest};

#[allow(dead_code)]
#[path = "../../../vendor/grin/core/src/pow/siphash.rs"]
mod grin_siphash;

pub const HEADER_LEN: usize = 415;
type Header = [u8; HEADER_LEN];
type Hash = [u8; 32];
const EDGES: usize = 42;
const ENDPOINTS: usize = 2 * EDGES;
const GRAPH_WEIGHT: u64 = 16_384;
const MAX_WEIGHT: u64 = 40_000;
const WTEMA_HALF_LIFE: u64 = 14_400;
const HEIGHT: u64 = 4_115_520;

fn digest(parts: &[&[u8]]) -> Hash {
    let mut hash = Blake2b::<U32>::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}

fn field(header: &Header, offset: usize) -> u64 {
    u64::from_be_bytes(header[offset..offset + 8].try_into().unwrap())
}

fn id(header: &Header) -> Hash {
    digest(&[&header[247..]])
}

fn size(leaves: u64) -> u64 {
    2 * leaves - u64::from(leaves.count_ones())
}

fn leaf_count(nodes: u64, max_leaves: u64) -> u64 {
    assert!(nodes <= size(max_leaves));
    let (mut low, mut high) = (0, max_leaves);
    while low < high {
        let middle = low + (high - low) / 2;
        if size(middle) < nodes {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    assert_eq!(size(low), nodes);
    low
}

fn check_weight(previous: &Header, header: &Header, height: u64) {
    let max_leaves = (height + 1) * MAX_WEIGHT;
    let outputs = leaf_count(field(header, 210), max_leaves);
    let kernels = leaf_count(field(header, 218), max_leaves);
    let added_outputs = outputs
        .checked_sub(leaf_count(field(previous, 210), max_leaves))
        .unwrap();
    let added_kernels = kernels
        .checked_sub(leaf_count(field(previous, 218), max_leaves))
        .unwrap();
    assert!(added_outputs > 0 && added_kernels > 0);
    assert!(21 * added_outputs + 3 * added_kernels <= MAX_WEIGHT);
    assert!(21 * outputs + 3 * kernels <= max_leaves);
}

fn check_cycle(header: &Header) {
    let key = digest(&[&header[..246]]);
    let keys = core::array::from_fn(|i| {
        u64::from_le_bytes(key[8 * i..8 * (i + 1)].try_into().unwrap())
    });
    let mut values = [0u32; ENDPOINTS];
    let mut links = [ENDPOINTS; ENDPOINTS];
    let mut buckets = [[ENDPOINTS; 64]; 2];
    let mut last = None;
    for (edge, raw) in header[247..].chunks_exact(4).enumerate() {
        let nonce = u64::from(u32::from_le_bytes(raw.try_into().unwrap()));
        assert!(last.is_none_or(|before| before < nonce));
        last = Some(nonce);
        for (side, table) in buckets.iter_mut().enumerate() {
            let position = 2 * edge + side;
            let value = grin_siphash::siphash24(&keys, 2 * nonce + side as u64) as u32;
            let bucket = ((value >> 1) & 63) as usize;
            values[position] = value;
            links[position] = table[bucket];
            table[bucket] = position;
        }
    }
    let mut current = 0;
    let mut seen = [false; EDGES];
    for _ in 0..EDGES {
        assert!(!seen[current / 2], "cycle ends early");
        seen[current / 2] = true;
        let value = values[current];
        let mut candidate = buckets[current % 2][((value >> 1) & 63) as usize];
        let mut partner = None;
        while candidate != ENDPOINTS {
            if candidate != current && values[candidate] >> 1 == value >> 1 {
                assert!(partner.replace(candidate).is_none(), "branch in cycle");
                assert_eq!(values[candidate], value ^ 1, "invalid endpoint parity");
            }
            candidate = links[candidate];
        }
        current = partner.expect("unpaired endpoint") ^ 1;
    }
    assert_eq!(current, 0, "cycle does not close");
}

pub struct State {
    older: Header,
    tip: Header,
    peaks: Vec<Hash>,
}

impl State {
    pub fn start(anchor: &[u8]) -> Self {
        let state = Self::from_checkpoint(anchor);
        assert_eq!(state.height(), HEIGHT);
        state
    }

    pub fn from_checkpoint(anchor: &[u8]) -> Self {
        let (older, rest) = anchor.split_at(HEADER_LEN);
        let (tip, raw_peaks) = rest.split_at(HEADER_LEN);
        let state = Self {
            older: older.try_into().unwrap(),
            tip: tip.try_into().unwrap(),
            peaks: raw_peaks
                .chunks_exact(32)
                .map(|peak| peak.try_into().unwrap())
                .collect(),
        };
        let height = state.height();
        assert!((1..u64::from(u32::MAX)).contains(&height));
        assert_eq!(raw_peaks.len(), 32 * (height + 1).count_ones() as usize);
        assert_eq!(field(&state.older, 2) + 1, height);
        assert_eq!(&state.tip[18..50], &id(&state.older), "checkpoint preceding link");
        state
    }

    pub fn height(&self) -> u64 {
        field(&self.tip, 2)
    }

    pub fn continuation_commitment(&self) -> Hash {
        let mut hash = Blake2b::<U32>::new();
        hash.update(b"GrinSight benchmark continuation v1\0");
        hash.update(self.older);
        hash.update(self.tip);
        for peak in &self.peaks {
            hash.update(peak);
        }
        hash.finalize().into()
    }

    pub fn total_work(&self) -> u64 {
        field(&self.tip, 226)
    }

    pub fn write_tip(&self, journal: &mut Vec<u8>) {
        journal.extend(&self.tip[2..10]);
        journal.extend(id(&self.tip));
    }

    pub fn root(&self) -> Hash {
        let position = size(field(&self.tip, 2) + 1).to_be_bytes();
        let mut peaks = self.peaks.iter().rev();
        let first = *peaks.next().unwrap();
        peaks.fold(first, |right, left| digest(&[&position, left, &right]))
    }

    pub fn advance(&mut self, header: Header) {
        let height = field(&header, 2);
        assert!((HEIGHT + 1..=HEIGHT + 8).contains(&height));
        self.extend(header);
    }

    pub fn extend(&mut self, header: Header) {
        let height = field(&header, 2);
        assert_eq!(height, self.height() + 1, "height");
        assert_eq!(&header[..2], &5u16.to_be_bytes(), "version");
        assert_eq!(header[246], 32, "edge bits");
        assert_eq!(&header[18..50], &id(&self.tip), "parent hash");
        assert_eq!(&header[50..82], &self.root(), "previous MMR root");
        assert!(field(&header, 10) > field(&self.tip, 10), "timestamp");

        check_weight(&self.tip, &header, height);
        let interval = field(&self.tip, 10).checked_sub(field(&self.older, 10)).unwrap();
        assert!(interval > 0);
        let last_work = self.total_work().checked_sub(field(&self.older, 226)).unwrap();
        assert!(last_work > 0);
        let work = field(&header, 226).checked_sub(self.total_work()).unwrap();
        let next = last_work.checked_mul(WTEMA_HALF_LIFE).unwrap()
            / (WTEMA_HALF_LIFE - 60).checked_add(interval).unwrap();
        assert_eq!(work, next.max(GRAPH_WEIGHT), "WTEMA");
        let hash_work = u64::from_be_bytes(id(&header)[..8].try_into().unwrap()).max(1);
        assert!((u128::from(GRAPH_WEIGHT) << 64) >= u128::from(work) * u128::from(hash_work));
        check_cycle(&header);

        let mut position = size(height);
        let mut peak = digest(&[&position.to_be_bytes(), &header[247..]]);
        for _ in 0..height.trailing_ones() {
            position += 1;
            let left = self.peaks.pop().unwrap();
            peak = digest(&[&position.to_be_bytes(), &left, &peak]);
        }
        self.peaks.push(peak);
        self.older = std::mem::replace(&mut self.tip, header);
    }
}
