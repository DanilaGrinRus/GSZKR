//! Historical Grin Mainnet cycle verifiers for the experimental guest.
//! The caller checks each header version, difficulty and height.

use blake2::{digest::consts::U32, Blake2b, Digest};

#[allow(dead_code)]
#[path = "siphash.rs"]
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
        if matches!(edge_bits,31|32) { return context.small(proof); }
        verify(&context, proof)
    }
}

fn siphash_keys(pre_pow: &[u8]) -> [u64; 4] {
    let hash = Blake2b::<U32>::digest(pre_pow);
    core::array::from_fn(|i| u64::from_le_bytes(hash[i * 8..(i + 1) * 8].try_into().unwrap()))
}

// Wire nonces are bit-packed least-significant bit first. A nonce can
// straddle up to nine bytes when edge_bits is larger than 57.
// Each iteration only reads the bytes not consumed by earlier nonces.
// The final partial byte remains zero-padded by the caller's check.
fn unpack(packed:&[u8], bits:u8)->[u64;PROOF_SIZE] {
    if bits==32 {
        let mut raw=[0u8;168];
        raw[..168].copy_from_slice(packed);
        let words:[u32;42]=core::array::from_fn(|i|u32::from_le_bytes(raw[i*4..i*4+4].try_into().unwrap()));
        return [
            (words[0]) as u64,
            (words[1]) as u64,
            (words[2]) as u64,
            (words[3]) as u64,
            (words[4]) as u64,
            (words[5]) as u64,
            (words[6]) as u64,
            (words[7]) as u64,
            (words[8]) as u64,
            (words[9]) as u64,
            (words[10]) as u64,
            (words[11]) as u64,
            (words[12]) as u64,
            (words[13]) as u64,
            (words[14]) as u64,
            (words[15]) as u64,
            (words[16]) as u64,
            (words[17]) as u64,
            (words[18]) as u64,
            (words[19]) as u64,
            (words[20]) as u64,
            (words[21]) as u64,
            (words[22]) as u64,
            (words[23]) as u64,
            (words[24]) as u64,
            (words[25]) as u64,
            (words[26]) as u64,
            (words[27]) as u64,
            (words[28]) as u64,
            (words[29]) as u64,
            (words[30]) as u64,
            (words[31]) as u64,
            (words[32]) as u64,
            (words[33]) as u64,
            (words[34]) as u64,
            (words[35]) as u64,
            (words[36]) as u64,
            (words[37]) as u64,
            (words[38]) as u64,
            (words[39]) as u64,
            (words[40]) as u64,
            (words[41]) as u64,
        ];
    }
    if bits==29 {
        let mut raw=[0u8;168];
        raw[..153].copy_from_slice(packed);
        let words:[u32;42]=core::array::from_fn(|i|u32::from_le_bytes(raw[i*4..i*4+4].try_into().unwrap()));
        return [
            ((words[0]) & 0x1fffffff) as u64,
            ((words[0] >> 29 | words[1] << 3) & 0x1fffffff) as u64,
            ((words[1] >> 26 | words[2] << 6) & 0x1fffffff) as u64,
            ((words[2] >> 23 | words[3] << 9) & 0x1fffffff) as u64,
            ((words[3] >> 20 | words[4] << 12) & 0x1fffffff) as u64,
            ((words[4] >> 17 | words[5] << 15) & 0x1fffffff) as u64,
            ((words[5] >> 14 | words[6] << 18) & 0x1fffffff) as u64,
            ((words[6] >> 11 | words[7] << 21) & 0x1fffffff) as u64,
            ((words[7] >> 8 | words[8] << 24) & 0x1fffffff) as u64,
            ((words[8] >> 5 | words[9] << 27) & 0x1fffffff) as u64,
            ((words[9] >> 2) & 0x1fffffff) as u64,
            ((words[9] >> 31 | words[10] << 1) & 0x1fffffff) as u64,
            ((words[10] >> 28 | words[11] << 4) & 0x1fffffff) as u64,
            ((words[11] >> 25 | words[12] << 7) & 0x1fffffff) as u64,
            ((words[12] >> 22 | words[13] << 10) & 0x1fffffff) as u64,
            ((words[13] >> 19 | words[14] << 13) & 0x1fffffff) as u64,
            ((words[14] >> 16 | words[15] << 16) & 0x1fffffff) as u64,
            ((words[15] >> 13 | words[16] << 19) & 0x1fffffff) as u64,
            ((words[16] >> 10 | words[17] << 22) & 0x1fffffff) as u64,
            ((words[17] >> 7 | words[18] << 25) & 0x1fffffff) as u64,
            ((words[18] >> 4 | words[19] << 28) & 0x1fffffff) as u64,
            ((words[19] >> 1) & 0x1fffffff) as u64,
            ((words[19] >> 30 | words[20] << 2) & 0x1fffffff) as u64,
            ((words[20] >> 27 | words[21] << 5) & 0x1fffffff) as u64,
            ((words[21] >> 24 | words[22] << 8) & 0x1fffffff) as u64,
            ((words[22] >> 21 | words[23] << 11) & 0x1fffffff) as u64,
            ((words[23] >> 18 | words[24] << 14) & 0x1fffffff) as u64,
            ((words[24] >> 15 | words[25] << 17) & 0x1fffffff) as u64,
            ((words[25] >> 12 | words[26] << 20) & 0x1fffffff) as u64,
            ((words[26] >> 9 | words[27] << 23) & 0x1fffffff) as u64,
            ((words[27] >> 6 | words[28] << 26) & 0x1fffffff) as u64,
            ((words[28] >> 3) & 0x1fffffff) as u64,
            ((words[29]) & 0x1fffffff) as u64,
            ((words[29] >> 29 | words[30] << 3) & 0x1fffffff) as u64,
            ((words[30] >> 26 | words[31] << 6) & 0x1fffffff) as u64,
            ((words[31] >> 23 | words[32] << 9) & 0x1fffffff) as u64,
            ((words[32] >> 20 | words[33] << 12) & 0x1fffffff) as u64,
            ((words[33] >> 17 | words[34] << 15) & 0x1fffffff) as u64,
            ((words[34] >> 14 | words[35] << 18) & 0x1fffffff) as u64,
            ((words[35] >> 11 | words[36] << 21) & 0x1fffffff) as u64,
            ((words[36] >> 8 | words[37] << 24) & 0x1fffffff) as u64,
            ((words[37] >> 5 | words[38] << 27) & 0x1fffffff) as u64,
        ];
    }
    if bits==31 {
        let mut raw=[0u8;168];
        raw[..163].copy_from_slice(packed);
        let words:[u32;42]=core::array::from_fn(|i|u32::from_le_bytes(raw[i*4..i*4+4].try_into().unwrap()));
        return [
            ((words[0]) & 0x7fffffff) as u64,
            ((words[0] >> 31 | words[1] << 1) & 0x7fffffff) as u64,
            ((words[1] >> 30 | words[2] << 2) & 0x7fffffff) as u64,
            ((words[2] >> 29 | words[3] << 3) & 0x7fffffff) as u64,
            ((words[3] >> 28 | words[4] << 4) & 0x7fffffff) as u64,
            ((words[4] >> 27 | words[5] << 5) & 0x7fffffff) as u64,
            ((words[5] >> 26 | words[6] << 6) & 0x7fffffff) as u64,
            ((words[6] >> 25 | words[7] << 7) & 0x7fffffff) as u64,
            ((words[7] >> 24 | words[8] << 8) & 0x7fffffff) as u64,
            ((words[8] >> 23 | words[9] << 9) & 0x7fffffff) as u64,
            ((words[9] >> 22 | words[10] << 10) & 0x7fffffff) as u64,
            ((words[10] >> 21 | words[11] << 11) & 0x7fffffff) as u64,
            ((words[11] >> 20 | words[12] << 12) & 0x7fffffff) as u64,
            ((words[12] >> 19 | words[13] << 13) & 0x7fffffff) as u64,
            ((words[13] >> 18 | words[14] << 14) & 0x7fffffff) as u64,
            ((words[14] >> 17 | words[15] << 15) & 0x7fffffff) as u64,
            ((words[15] >> 16 | words[16] << 16) & 0x7fffffff) as u64,
            ((words[16] >> 15 | words[17] << 17) & 0x7fffffff) as u64,
            ((words[17] >> 14 | words[18] << 18) & 0x7fffffff) as u64,
            ((words[18] >> 13 | words[19] << 19) & 0x7fffffff) as u64,
            ((words[19] >> 12 | words[20] << 20) & 0x7fffffff) as u64,
            ((words[20] >> 11 | words[21] << 21) & 0x7fffffff) as u64,
            ((words[21] >> 10 | words[22] << 22) & 0x7fffffff) as u64,
            ((words[22] >> 9 | words[23] << 23) & 0x7fffffff) as u64,
            ((words[23] >> 8 | words[24] << 24) & 0x7fffffff) as u64,
            ((words[24] >> 7 | words[25] << 25) & 0x7fffffff) as u64,
            ((words[25] >> 6 | words[26] << 26) & 0x7fffffff) as u64,
            ((words[26] >> 5 | words[27] << 27) & 0x7fffffff) as u64,
            ((words[27] >> 4 | words[28] << 28) & 0x7fffffff) as u64,
            ((words[28] >> 3 | words[29] << 29) & 0x7fffffff) as u64,
            ((words[29] >> 2 | words[30] << 30) & 0x7fffffff) as u64,
            ((words[30] >> 1) & 0x7fffffff) as u64,
            ((words[31]) & 0x7fffffff) as u64,
            ((words[31] >> 31 | words[32] << 1) & 0x7fffffff) as u64,
            ((words[32] >> 30 | words[33] << 2) & 0x7fffffff) as u64,
            ((words[33] >> 29 | words[34] << 3) & 0x7fffffff) as u64,
            ((words[34] >> 28 | words[35] << 4) & 0x7fffffff) as u64,
            ((words[35] >> 27 | words[36] << 5) & 0x7fffffff) as u64,
            ((words[36] >> 26 | words[37] << 6) & 0x7fffffff) as u64,
            ((words[37] >> 25 | words[38] << 7) & 0x7fffffff) as u64,
            ((words[38] >> 24 | words[39] << 8) & 0x7fffffff) as u64,
            ((words[39] >> 23 | words[40] << 9) & 0x7fffffff) as u64,
        ];
    }
    let mut out=[0u64;PROOF_SIZE];
    let mask=(1u64<<bits)-1;
    let mut low=0u64;
    let mut avail=0u32;
    let mut cursor=0;
    for v in &mut out {
        let mut value=low;
        let mut pending=bits as u32-avail;
        let mut shift=avail;
        while pending>=8 {
            value|=(packed[cursor] as u64)<<shift;
            cursor+=1;
            pending-=8;
            shift+=8;
        }
        avail=0;low=0;
        if pending!=0 {
            let byte=packed[cursor] as u64;cursor+=1;
            value|=byte<<shift;
            low=byte>>pending;
            avail=8-pending;
        }
        *v=value & mask;
    }
    assert_eq!(cursor,packed.len());
    out
}

#[cfg(test)]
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
        nonces: unpack(packed,edge_bits),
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


// Cuckatoo with 31/32-bit edges only. Full endpoint equality is checked after
// bucketing. A collision in the bucket index alone never matches a vertex.
impl CycleContext {
    #[inline(never)]
    fn small(&self, proof: &Proof) -> Result<(), Error> {
        let mask = self.params.edge_mask;
        assert!(mask == 0x7fff_ffff || mask == 0xffff_ffff);
        assert_eq!(self.params.node_mask,mask);
        let mut first = [84u32;128];
        let mut vertex = [0u32;84];
        let mut mate = [84u32;84];
        let mut parity = [1u32;2];
        for (n,&nonce) in proof.nonces.iter().enumerate() {
            if nonce > mask || (n!=0 && nonce<=proof.nonces[n-1]) {
                return Err(Error::Verification("invalid edge order or width".to_owned()));
            }
            for side in 0..2 {
                let i=2*n+side;
                let edge=2*(nonce as u32 as u64)+side as u64;
                let node=grin_siphash::siphash24(&self.params.siphash_keys,edge) as u32 & mask as u32;
                parity[side]^=node;
                vertex[i]=node;
                let mut slot=side*64+((node as usize >> 1)&63);
                loop {
                    let j=first[slot] as usize;
                    if j==84 {
                        first[slot]=i as u32;
                        break;
                    }
                    let diff=vertex[j]^node;
                    if diff<=1 {
                        if diff==0 || mate[j]!=84 {
                            return Err(Error::Verification("duplicate or branch".to_owned()));
                        }
                        mate[i]=j as u32;
                        mate[j]=i as u32;
                        break;
                    }
                    // At most 42 occupants in a partition of 64 slots.
                    slot=side*64+((slot+1)&63);
                }
            }
        }
        if parity != [0,0] {return Err(Error::Verification("endpoint xor".to_owned()));}
        let mut i=0;
        for step in 1..=PROOF_SIZE {
            let j=mate[i] as usize;
            if j==84 {return Err(Error::Verification("unpaired endpoint".to_owned()));}
            i=j^1;
            if (i==0)!=(step==PROOF_SIZE) {
                return Err(Error::Verification("wrong cycle length".to_owned()));
            }
        }
        Ok(())
    }
}
