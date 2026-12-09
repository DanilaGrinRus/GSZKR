//! Historical Grin Mainnet cycle verifiers for the experimental guest.
//! The caller checks each header version, difficulty and height.

use blake2::{digest::consts::U32, Blake2b, Digest};

#[allow(dead_code)]
#[path = "../../../vendor/grin/core/src/pow/siphash.rs"]
mod grin_siphash;
use grin_siphash::siphash_block;

#[path = "era_pow_upstream/cuckaroo.rs"]
mod cuckaroo;
#[path = "era_pow_upstream/cuckarood.rs"]
mod cuckarood;
#[path = "era_pow_upstream/cuckaroom.rs"]
mod cuckaroom;
#[path = "era_pow_upstream/cuckarooz.rs"]
mod cuckarooz;
#[path = "era_pow_upstream/cuckatoo.rs"]
mod cuckatoo;

const POW_OFFSET: usize = 246;
const PROOF_SIZE: usize = 42;

struct Proof {
    nonces: [u64; PROOF_SIZE],
}

impl Proof {
    fn proof_size(&self) -> usize {
        self.nonces.len()
    }
}

enum Error {
    Verification(String),
}

struct CycleParams {
    proof_size: usize,
    siphash_keys: [u64; 4],
    edge_mask: u64,
    node_mask: u64,
}

impl CycleParams {
    fn sipnode(&self, edge: u64, partition: u64) -> Result<u64, Error> {
        Ok(grin_siphash::siphash24(&self.siphash_keys, 2 * edge + partition) & self.node_mask)
    }
}

struct CycleContext {
    params: CycleParams,
}

type VerifyCycle = fn(&CycleContext, &Proof) -> Result<(), Error>;

impl CycleContext {
    fn verify(keys: [u64; 4], version: u16, edge_bits: u8, proof: &Proof) -> Result<(), Error> {
        let (node_bits, verify): (u8, VerifyCycle) = match (edge_bits, version) {
            (29, 1) => (29, Self::cuckaroo),
            (29, 2) => (28, Self::cuckarood),
            (29, 3) => (29, Self::cuckaroom),
            (29, 4) => (30, Self::cuckarooz),
            (31..=63, 1..=5) => (edge_bits, Self::cuckatoo),
            _ => return Err(Error::Verification("unsupported Grin PoW variant".to_owned())),
        };
        let context = Self {
            params: CycleParams {
                proof_size: PROOF_SIZE,
                siphash_keys: keys,
                edge_mask: (1 << edge_bits) - 1,
                node_mask: (1 << node_bits) - 1,
            },
        };
        verify(&context, proof)
    }
}

fn siphash_keys(pre_pow: &[u8]) -> [u64; 4] {
    let hash = Blake2b::<U32>::digest(pre_pow);
    core::array::from_fn(|i| u64::from_le_bytes(hash[i * 8..(i + 1) * 8].try_into().unwrap()))
}

// Wire nonces are bit-packed least-significant bit first. A nonce can
// straddle up to nine bytes when edge_bits is larger than 57.
fn read_nonce(packed: &[u8], index: usize, width: usize) -> u64 {
    let bit = index * width;
    let byte = bit / 8;
    let shift = bit % 8;
    let needed = (shift + width).div_ceil(8);
    let mut value = [0; 8];
    let copied = needed.min(value.len());
    value[..copied].copy_from_slice(&packed[byte..byte + copied]);
    let low = u64::from_le_bytes(value) >> shift;
    let high = if needed > copied {
        u64::from(packed[byte + copied]) << (64 - shift)
    } else {
        0
    };
    (low | high) & ((1u64 << width) - 1)
}

pub fn check_cycle(header: &[u8]) {
    let version = u16::from_be_bytes(header[..2].try_into().unwrap());
    let edge_bits = header[POW_OFFSET];
    assert!(edge_bits == 29 || (31..=63).contains(&edge_bits), "invalid edge bits");
    let packed = &header[POW_OFFSET + 1..];
    let count = PROOF_SIZE * usize::from(edge_bits);
    assert_eq!(packed.len(), count.div_ceil(8), "invalid proof length");
    let final_bits = count % 8;
    if final_bits != 0 {
        assert_eq!(packed[packed.len() - 1] >> final_bits, 0, "invalid proof padding");
    }

    let proof = Proof {
        nonces: core::array::from_fn(|i| read_nonce(packed, i, usize::from(edge_bits))),
    };
    if let Err(Error::Verification(message)) =
        CycleContext::verify(siphash_keys(&header[..POW_OFFSET]), version, edge_bits, &proof)
    {
        panic!("{message}");
    }
}

#[cfg(test)]
#[path = "era_pow_upstream/vector_tests.rs"]
mod vector_tests;
