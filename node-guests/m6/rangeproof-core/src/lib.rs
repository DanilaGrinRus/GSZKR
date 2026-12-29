//! Verification of Grin range proofs, as plain Rust with no zkVM in it.
//!
//! A Grin range proof is a Bulletproof of secp256k1-zkp: 675 bytes, proving
//! that the value in a Pedersen commitment is in 0..2^64. That library has its
//! own generators, transcript and point encoding; this crate follows its C
//! source (`modules/bulletproofs`) step by step. The same rules are written
//! independently in `model/rangeproof_model.py`, and the tests compare the
//! two on the range proof of the Mainnet genesis output and on vectors.
//!
//! Many proofs are checked by one multi-scalar multiplication, as the library
//! itself does for several proofs: the scalars of the 128 shared generators,
//! of G and of H are sums over the proofs, each proof weighted by a
//! randomizer that is a hash of all of them. The proofs are all valid when the
//! result is the point at infinity.
// Only the tuned BLAKE2b rounds are not plain Rust.
#![deny(unsafe_code)]

extern crate alloc;

#[allow(unsafe_code)]
mod b2;
pub mod chain;
mod generators;

use alloc::vec::Vec;
use k256::{
    elliptic_curve::{
        ff::{Field, PrimeField},
        sec1::{EncodedPoint, FromEncodedPoint},
    },
    AffinePoint, FieldBytes, FieldElement, Scalar, Secp256k1,
};
#[cfg(not(target_os = "zkvm"))]
use k256::{ProjectivePoint, elliptic_curve::{group::Group, ops::LinearCombinationExt}};
#[cfg(target_os = "zkvm")]
mod msm;
use sha2::{Digest, Sha256};

/// Bytes of one range proof.
pub const PROOF: usize = 675;
/// Bytes of a Pedersen commitment.
pub const COMMITMENT: usize = 33;
/// Bits of the range.
const N: usize = 64;
/// Rounds of the inner product argument: floor_lg(2 * 64 / 4).
const LG: usize = 5;
/// Where the inner product argument starts: taux, mu, four packed points.
const INNER: usize = 64 + 1 + 4 * 32;

/// The value generator of Grin's Pedersen commitments, x | y.
const H: [u8; 64] = [
    0x50, 0x92, 0x9b, 0x74, 0xc1, 0xa0, 0x49, 0x54, 0xb7, 0x8b, 0x4b, 0x60, 0x35, 0xe9, 0x7a, 0x5e,
    0x07, 0x8a, 0x5a, 0x0f, 0x28, 0xec, 0x96, 0xd5, 0x47, 0xbf, 0xee, 0x9a, 0xce, 0x80, 0x3a, 0xc0,
    0x31, 0xd3, 0xc6, 0x86, 0x39, 0x73, 0x92, 0x6e, 0x04, 0x9e, 0x63, 0x7c, 0xb1, 0xb5, 0xf4, 0x0a,
    0x36, 0xda, 0xc2, 0x8a, 0xf1, 0x76, 0x69, 0x68, 0xc3, 0x0c, 0x23, 0x13, 0xf3, 0xa3, 0x89, 0x04,
];
/// The y of H is not a square (checked by a test).
const H_Y_IS_SQUARE: bool = false;

type Hash = [u8; 32];

fn sha(parts: &[&[u8]]) -> Hash {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

fn field_bytes(bytes: &[u8]) -> FieldBytes {
    let array: [u8; 32] = bytes.try_into().expect("32 bytes");
    array.into()
}

fn point_xy(x: &[u8], y: &[u8]) -> Option<AffinePoint> {
    let encoded = EncodedPoint::<Secp256k1>::from_affine_coordinates(&field_bytes(x), &field_bytes(y), false);
    Option::from(AffinePoint::from_encoded_point(&encoded))
}

/// A point with the knowledge of whether its y is a square, which the
/// transcript hashes. For the points of a proof that comes with the encoding.
#[derive(Clone, Copy)]
struct Marked {
    point: AffinePoint,
    x: Hash,
    y_is_square: bool,
}

#[cfg(not(target_os = "zkvm"))]
fn square_y(x: &[u8]) -> Option<FieldElement> {
    let fx: FieldElement = Option::from(FieldElement::from_bytes(&field_bytes(x)))?;
    let rhs = (fx.square() * fx + FieldElement::from(7u64)).normalize();
    Option::from(rhs.sqrt())
}

/// Untrusted auxiliary data for the prover, never included in the transcript.
#[cfg(not(target_os = "zkvm"))]
pub fn witnesses(input: &[u8], leaf: bool) -> Option<Vec<u8>> {
    let pairs = if leaf {
        chain::walk(input)?.1
    } else {
        let count = u16::from_be_bytes(input.get(..2)?.try_into().ok()?) as usize;
        if input.len() != 2 + count * (COMMITMENT + PROOF) { return None; }
        input[2..].chunks_exact(COMMITMENT + PROOF).map(|p| p.split_at(COMMITMENT)).collect()
    };
    let mut out = Vec::with_capacity(pairs.len() * 15 * 32);
    for (commitment, proof) in pairs {
        let points = &proof[65..INNER];
        let lr = &proof[INNER + 5 * 32 + 2..];
        for x in core::iter::once(&commitment[1..]).chain(points.chunks_exact(32)).chain(lr.chunks_exact(32)) {
            let w: FieldElement = Option::from(square_y(x)?.normalize().sqrt())?;
            out.extend_from_slice(&w.normalize().to_bytes());
        }
    }
    Some(out)
}

/// If w is supplied by the host, check w² as the square y coordinate.
/// secp256k1 has p = 3 mod 4, so only one of ±y is square. SEC1 decoding
/// below enforces canonical x and y² = x³ + 7. The sign comes from the proof.
fn xquad(x: &[u8], negate: bool) -> Option<Marked> {
    #[cfg(not(target_os = "zkvm"))]
    let y = square_y(x)?;
    #[cfg(target_os = "zkvm")]
    let y = {
        let mut bytes = [0u8; 32];
        risc0_zkvm::guest::env::read_slice(&mut bytes);
        let w: FieldElement = Option::from(FieldElement::from_bytes(&field_bytes(&bytes)))?;
        w.square().normalize()
    };
    let y = if negate { y.negate(1) } else { y }.normalize();
    Some(Marked {
        point: point_xy(x, &y.to_bytes())?,
        x: x.try_into().ok()?,
        y_is_square: !negate,
    })
}

/// Point `i` of `n` packed as sign bits, then x coordinates.
fn packed_point(data: &[u8], i: usize, n: usize) -> Option<Marked> {
    let bits = (n + 7) / 8;
    let x = data.get(bits + 32 * i..bits + 32 * i + 32)?;
    xquad(x, data[i / 8] & (1 << (i % 8)) != 0)
}

/// `secp256k1_bulletproof_update_commit`.
fn update_commit(commit: &Hash, left: &Marked, right: &Marked) -> Hash {
    let parity = (u8::from(!left.y_is_square) << 1) + u8::from(!right.y_is_square);
    sha(&[commit, &[parity], &left.x, &right.x])
}

/// A scalar that must be below the group order and not zero.
fn scalar(bytes: &[u8]) -> Option<Scalar> {
    let value: Scalar = Option::from(Scalar::from_repr(field_bytes(bytes)))?;
    (!bool::from(value.is_zero())).then_some(value)
}

/// One proof up to the multi-scalar multiplication.
struct Prepared {
    v: AffinePoint,
    a: AffinePoint,
    s: AffinePoint,
    t1: AffinePoint,
    t2: AffinePoint,
    lr: [AffinePoint; 2 * LG],
    y: Scalar,
    z: Scalar,
    x: Scalar,
    t: Scalar,
    ab: [Scalar; 4],
    xi: [Scalar; LG],
    xip: Scalar,
    randomizer61: Scalar,
    p_offs: Scalar,
    commit: Hash,
}

fn prepare(commitment: &[u8], proof: &[u8], h: &Marked) -> Option<Prepared> {
    if proof.len() != PROOF || commitment.len() != COMMITMENT || commitment[0] & 0xfe != 8 {
        return None;
    }
    let v = xquad(&commitment[1..], commitment[0] & 1 == 1)?;
    let points = &proof[64..];
    let zero = [0u8; 32];
    let mut commit = update_commit(&zero, &v, h);
    let a = packed_point(points, 0, 4)?;
    let s = packed_point(points, 1, 4)?;
    commit = update_commit(&commit, &a, &s);
    let y = scalar(&commit)?;
    commit = update_commit(&commit, &a, &s);
    let z = scalar(&commit)?;
    let t1 = packed_point(points, 2, 4)?;
    let t2 = packed_point(points, 3, 4)?;
    commit = update_commit(&commit, &t1, &t2);
    let x = scalar(&commit)?;
    commit = sha(&[&commit, &proof[..64]]);
    let randomizer61 = scalar(&sha(&[&commit]))?;
    let taux = scalar(&proof[0..32])?;
    let mu = scalar(&proof[32..64])?;
    let inner = &proof[INNER..];
    let t = scalar(&inner[0..32])?;
    let mut ab = [Scalar::ZERO; 4];
    for (j, value) in ab.iter_mut().enumerate() {
        *value = scalar(&inner[32 + 32 * j..64 + 32 * j])?;
    }
    let lr = &inner[32 + 4 * 32..];
    let mut proof_commit = sha(&[&commit, &inner[0..32]]);
    let xip = scalar(&proof_commit)?;
    let mut xi = [Scalar::ZERO; LG];
    for (j, value) in xi.iter_mut().enumerate() {
        let (l, r) = (2 * j, 2 * j + 1);
        let bit = |i: usize| u8::from(lr[i / 8] & (1 << (i % 8)) != 0);
        let parity = 2 * bit(l) + bit(r);
        proof_commit = sha(&[
            &proof_commit,
            &[parity],
            &lr[2 + 32 * l..2 + 32 * l + 32],
            &lr[2 + 32 * r..2 + 32 * r + 32],
        ]);
        *value = scalar(&proof_commit)?;
    }
    let mut lr_points = [AffinePoint::IDENTITY; 2 * LG];
    for (i, point) in lr_points.iter_mut().enumerate() {
        *point = packed_point(lr, i, 2 * LG)?.point;
    }
    Some(Prepared {
        v: v.point,
        a: a.point,
        s: s.point,
        t1: t1.point,
        t2: t2.point,
        lr: lr_points,
        y,
        z,
        x,
        t,
        ab,
        xi,
        xip,
        randomizer61,
        p_offs: mu + taux * randomizer61,
        commit,
    })
}

/// Tag of the journal of the measuring program: `MAGIC | count u32 | SHA-256 of the pairs`.
pub const MAGIC: &[u8; 8] = b"GRINRP0\0";
/// Bytes of that journal.
pub const JOURNAL: usize = 8 + 4 + 32;

/// The measuring program: `count u16 | count × (commitment 33 | proof 675)`,
/// big endian. Returns the journal if every proof is valid.
///
/// This journal only names the set that was checked. Binding the set to the
/// chain (the range proof MMR and the bitmap of unspent outputs in a header)
/// is the next step and is not here.
pub fn run(input: &[u8]) -> Option<[u8; JOURNAL]> {
    let count = usize::from(u16::from_be_bytes([*input.first()?, *input.get(1)?]));
    let pairs = input.get(2..)?;
    if count == 0 || pairs.len() != count * (COMMITMENT + PROOF) {
        return None;
    }
    let refs: Vec<(&[u8], &[u8])> =
        pairs.chunks_exact(COMMITMENT + PROOF).map(|pair| pair.split_at(COMMITMENT)).collect();
    if !verify_all(&refs) {
        return None;
    }
    let mut journal = [0u8; JOURNAL];
    journal[..8].copy_from_slice(MAGIC);
    journal[8..12].copy_from_slice(&(count as u32).to_be_bytes());
    journal[12..].copy_from_slice(&sha(&[pairs]));
    Some(journal)
}

/// Whether every (commitment, range proof) pair is valid.
///
/// Anything malformed makes the answer `false` for the whole set: a
/// commitment or proof of the wrong length, an x that is on no curve point, a
/// scalar that is zero or not below the group order.
pub fn verify_all(pairs: &[(&[u8], &[u8])]) -> bool {
    verify(pairs).unwrap_or(false)
}

// Montgomery's trick. All factors are nonzero by scalar(), and the
// inversion of the product fails closed if any future input is zero.
fn batch_invert(values: &mut [[Scalar; 5]]) -> Option<()> {
    let mut prefixes = Vec::with_capacity(values.len() * 5);
    let mut product = Scalar::ONE;
    for x in values.iter().flatten() {
        prefixes.push(product);
        product *= x;
    }
    let mut inv: Scalar = Option::from(product.invert())?;
    for (x, prefix) in values.iter_mut().flatten().rev().zip(prefixes.into_iter().rev()) {
        let next = inv * *x;
        *x = inv * prefix;
        inv = next;
    }
    Some(())
}

fn verify(pairs: &[(&[u8], &[u8])]) -> Option<bool> {
    if pairs.is_empty() {
        return Some(true);
    }
    let h = Marked {
        point: point_xy(&H[..32], &H[32..])?,
        x: H[..32].try_into().ok()?,
        y_is_square: H_Y_IS_SQUARE,
    };
    let mut prepared = Vec::with_capacity(pairs.len());
    let mut seed = Sha256::new();
    for (commitment, proof) in pairs {
        let one = prepare(commitment, proof, &h)?;
        seed.update(&proof[INNER..]);
        seed.update(one.commit);
        seed.update(one.p_offs.to_bytes());
        prepared.push(one);
    }
    let mut seed: Hash = seed.finalize().into();

    let mut gen_scalars = [Scalar::ZERO; 2 * N];
    let mut g_scalar = Scalar::ZERO;
    let mut h_scalar = Scalar::ZERO;
    // The parts of the exponents that are the same for all G and for all H.
    let mut every_g = Scalar::ZERO;
    let mut every_h = Scalar::ZERO;
    let mut terms: Vec<(AffinePoint, Scalar)> = Vec::with_capacity(2 * N + 2 + 15 * prepared.len());
    for _ in 0..2 * N + 2 {
        terms.push((AffinePoint::IDENTITY, Scalar::ZERO));
    }

    let mut weights = Vec::with_capacity(prepared.len());
    let mut inverses = Vec::with_capacity(prepared.len());
    for p in &prepared {
        seed = sha(&[&seed]);
        let randomizer = scalar(&seed)?;
        weights.push(randomizer);
        let last = p.xi.iter().fold(randomizer, |v, x| v * x);
        inverses.push([p.y, p.ab[0], p.ab[1], p.ab[2], last]);
    }
    batch_invert(&mut inverses)?;
    for ((p, randomizer), [yinv, a, b, c, d]) in prepared.iter().zip(weights).zip(inverses) {
        let negz = -p.z;
        let r61 = p.randomizer61;

        // inner_product_verify_impl
        let negprod = p.t - (p.ab[0] * p.ab[2] + p.ab[1] * p.ab[3]);
        g_scalar += (p.xip * negprod + p.p_offs) * randomizer;
        let mut xsq = [Scalar::ZERO; LG];
        for (j, value) in p.xi.iter().enumerate() {
            xsq[j] = value.square();
        }
        let mut abinv = [a, b, c, d];
        let xsqinv_mask = -abinv[0] * abinv[3];
        for j in [3usize, 2, 1] {
            let prev = if j == 2 { j - 1 } else { j & (j - 1) };
            abinv[j - 1] = abinv[prev] * p.ab[j];
        }
        let mut xcache = [Scalar::ZERO; 8];
        xcache[0] = xsqinv_mask * (randomizer * p.ab[0]).square();
        let mut xsqinv = [Scalar::ZERO; LG];
        let mut xsqinvy = [Scalar::ZERO; LG];

        // the two callbacks over the generators
        let g_exponent = negz * randomizer;
        let z_randomized = p.z * randomizer;
        every_g += g_exponent;
        every_h += z_randomized;
        let mut zsq = Scalar::ZERO;
        for idx in 0..2 * N {
            let cache_idx = idx.count_ones() as usize;
            let ctz = idx.trailing_zeros() as usize;
            if cache_idx > 0 {
                if idx % (N / 2) == 0 {
                    let abinv_idx = idx / (N / 2) - 1;
                    let prev_cache_idx;
                    if idx == N {
                        let mut yv = yinv;
                        prev_cache_idx = (idx - 1).count_ones() as usize;
                        for j in 0..ctz - 1 {
                            xsqinvy[j] = xsqinv[j] * yv;
                            yv = yv.square();
                        }
                        abinv[2] *= yv;
                    } else {
                        prev_cache_idx = cache_idx - 1;
                    }
                    xcache[cache_idx] = xcache[prev_cache_idx] * abinv[abinv_idx];
                } else if idx < N {
                    xcache[cache_idx] = xcache[cache_idx - 1] * xsq[ctz];
                } else {
                    xcache[cache_idx] = xcache[cache_idx - 1] * xsqinvy[ctz];
                }
            }
            let term = xcache[cache_idx];
            if idx < N / 2 && cache_idx == LG - 1 {
                xsqinv[(!idx).trailing_zeros() as usize] = xcache[cache_idx] * xsqinv_mask;
            }
            gen_scalars[idx] += term;
            if idx >= N {
                if idx == N {
                    zsq = p.z.square() * randomizer;
                }
                gen_scalars[idx] += zsq;
                zsq = (zsq * yinv).double();
            }
        }

        for real in 0..2 * LG {
            let sc = if real % 2 == 0 { xsq[real / 2] } else { xsqinv[real / 2] };
            terms.push((p.lr[real].into(), sc * randomizer));
        }

        // the extra points of the range proof: H (summed), then A, S, T1, T2, V
        let zz = p.z.square();
        // 1 + y + ... + y^63 = product (1 + y^(2^i)), including y=1.
        let mut yn = Scalar::ONE;
        let mut power = p.y;
        for _ in 0..N.trailing_zeros() {
            yn *= Scalar::ONE + power;
            power = power.square();
        }
        let twon = Scalar::from(u64::MAX);
        let h_term = ((p.z - zz) * yn + twon * (zz * negz) - p.t) * r61;
        h_scalar += h_term * randomizer;
        terms.push((p.a.into(), randomizer));
        terms.push((p.s.into(), p.x * randomizer));
        terms.push((p.t1.into(), p.x * r61 * randomizer));
        terms.push((p.t2.into(), p.x.square() * r61 * randomizer));
        terms.push((p.v.into(), zz * r61 * randomizer));
    }

    for (idx, sc) in gen_scalars.iter_mut().enumerate() {
        *sc += if idx < N { every_g } else { every_h };
        let bytes = &generators::GENERATORS[idx];
        terms[idx] = (point_xy(&bytes[..32], &bytes[32..])?.into(), *sc);
    }
    terms[2 * N] = (AffinePoint::GENERATOR, g_scalar);
    terms[2 * N + 1] = (h.point.into(), h_scalar);

    #[cfg(target_os = "zkvm")]
    { is_zero(&terms) }
    #[cfg(not(target_os = "zkvm"))]
    {
        let reference: Vec<_> = terms.into_iter().map(|(p,s)| (ProjectivePoint::from(p),s)).collect();
        Some(bool::from(ProjectivePoint::lincomb_ext(&reference[..]).is_identity()))
    }
}

/// Is the sum of the terms the point at infinity? The points are moved to the
/// accelerator's little-endian words only after k256 has checked them.
#[cfg(target_os = "zkvm")]
fn is_zero(terms: &[(AffinePoint, Scalar)]) -> Option<bool> {
    use k256::elliptic_curve::sec1::ToEncodedPoint;
    let words = |bytes: &[u8]| -> [u32; 8] {
        core::array::from_fn(|i| u32::from_be_bytes(bytes[28 - 4 * i..32 - 4 * i].try_into().unwrap()))
    };
    let mut points = Vec::with_capacity(terms.len());
    let mut scalars = Vec::with_capacity(terms.len());
    for (point, scalar) in terms {
        let xy = point.to_encoded_point(false);
        let xy = xy.as_bytes();
        if xy.len() != 65 || xy[0] != 4 {
            return Some(false);
        }
        points.push(msm::Point::new_unchecked(words(&xy[1..33]), words(&xy[33..65])));
        scalars.push(words(&scalar.to_bytes()));
    }
    Some(msm::sum(&points, &scalars).is_identity())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_y_of_h_is_not_a_square() {
        let y: FieldElement = Option::from(FieldElement::from_bytes(&field_bytes(&H[32..]))).unwrap();
        assert_eq!(bool::from(y.sqrt().is_some()), H_Y_IS_SQUARE);
    }
}
