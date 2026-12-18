//! RFC 7693 BLAKE2b-256 specializations for PMMR.
pub type Words=[u64;4];
pub fn decode(raw:&[u8])->Words {
    assert_eq!(raw.len(),32);
    core::array::from_fn(|i| u64::from_le_bytes(raw[8*i..8*i+8].try_into().unwrap()))
}
pub fn encode(x:Words)->[u8;32] {
    let mut b=[0;32];
    for (chunk,w) in b.chunks_exact_mut(8).zip(x){chunk.copy_from_slice(&w.to_le_bytes());}
    b
}
const IV:[u64;8]=[
    0x6a09e667f3bcc908,0xbb67ae8584caa73b,0x3c6ef372fe94f82b,0xa54ff53a5f1d36f1,
    0x510e527fade682d1,0x9b05688c2b3e6c1f,0x1f83d9abfb41bd6b,0x5be0cd19137e2179,
];
#[inline(never)]
pub fn parent(index:u64,left:&Words,right:&Words)->Words{
    // Position serialized big-endian, then interpreted by BLAKE2b as little-endian.
    let m=[index.swap_bytes(),left[0],left[1],left[2],left[3],
           right[0],right[1],right[2],right[3],0,0,0,0,0,0,0];
    let mut h=IV;
    h[0]^=0x01010020;
    let mut v=[h[0],h[1],h[2],h[3],h[4],h[5],h[6],h[7],IV[0],IV[1],IV[2],IV[3],IV[4]^72,IV[5],!IV[6],IV[7]];
    macro_rules! g{
        ($a:literal,$b:literal,$c:literal,$d:literal,$x:expr,$y:expr)=>{{
            v[$a]=v[$a].wrapping_add(v[$b]).wrapping_add($x);
            v[$d]=(v[$d]^v[$a]).rotate_right(32);
            v[$c]=v[$c].wrapping_add(v[$d]);
            v[$b]=(v[$b]^v[$c]).rotate_right(24);
            v[$a]=v[$a].wrapping_add(v[$b]).wrapping_add($y);
            v[$d]=(v[$d]^v[$a]).rotate_right(16);
            v[$c]=v[$c].wrapping_add(v[$d]);
            v[$b]=(v[$b]^v[$c]).rotate_right(63);
        }}
    }
    macro_rules! r{
        ($($i:literal),*)=>{{
            let w=[$(m[$i]),*];
            g!(0,4,8,12,w[0],w[1]);g!(1,5,9,13,w[2],w[3]);g!(2,6,10,14,w[4],w[5]);g!(3,7,11,15,w[6],w[7]);
            g!(0,5,10,15,w[8],w[9]);g!(1,6,11,12,w[10],w[11]);g!(2,7,8,13,w[12],w[13]);g!(3,4,9,14,w[14],w[15]);
        }}
    }
    r!(0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15);
    r!(14,10,4,8,9,15,13,6,1,12,0,2,11,7,5,3);
    r!(11,8,12,0,5,2,15,13,10,14,3,6,7,1,9,4);
    r!(7,9,3,1,13,12,11,14,2,6,5,10,4,0,15,8);
    r!(9,0,5,7,2,4,10,15,14,1,11,12,6,8,3,13);
    r!(2,12,6,10,0,11,8,3,4,13,7,5,15,14,1,9);
    r!(12,5,1,15,14,13,4,10,0,7,6,3,9,2,8,11);
    r!(13,11,7,14,12,1,3,9,5,0,15,4,8,6,2,10);
    r!(6,15,14,9,11,3,0,8,12,2,13,7,1,4,10,5);
    r!(10,2,8,4,7,6,1,5,15,11,9,14,3,12,13,0);
    r!(0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15);
    r!(14,10,4,8,9,15,13,6,1,12,0,2,11,7,5,3);
    [h[0]^v[0]^v[8],h[1]^v[1]^v[9],h[2]^v[2]^v[10],h[3]^v[3]^v[11]]
}
