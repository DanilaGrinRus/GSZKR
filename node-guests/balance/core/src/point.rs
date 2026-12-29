// SPDX-License-Identifier: Apache-2.0
//! Curve points of public data. Every point is checked to be on the curve by
//! k256 before it is added. Outside the zkVM the sums are plain k256.
use k256::{
    elliptic_curve::{
        ff::PrimeField,
        sec1::{EncodedPoint, FromEncodedPoint, ToEncodedPoint},
    },
    AffinePoint, FieldElement, ProjectivePoint, Scalar, Secp256k1,
};

/// The value generator of Grin's Pedersen commitments, x | y.
const H: [u8; 64] = [
    0x50, 0x92, 0x9b, 0x74, 0xc1, 0xa0, 0x49, 0x54, 0xb7, 0x8b, 0x4b, 0x60, 0x35, 0xe9, 0x7a, 0x5e,
    0x07, 0x8a, 0x5a, 0x0f, 0x28, 0xec, 0x96, 0xd5, 0x47, 0xbf, 0xee, 0x9a, 0xce, 0x80, 0x3a, 0xc0,
    0x31, 0xd3, 0xc6, 0x86, 0x39, 0x73, 0x92, 0x6e, 0x04, 0x9e, 0x63, 0x7c, 0xb1, 0xb5, 0xf4, 0x0a,
    0x36, 0xda, 0xc2, 0x8a, 0xf1, 0x76, 0x69, 0x68, 0xc3, 0x0c, 0x23, 0x13, 0xf3, 0xa3, 0x89, 0x04,
];
/// A point as 33 bytes: SEC1 compressed, or all zero for infinity.
pub type Packed = [u8; 33];

fn affine(x: &[u8; 32], y: &[u8; 32]) -> Option<AffinePoint> {
    let point = EncodedPoint::<Secp256k1>::from_affine_coordinates(x.into(), y.into(), false);
    Option::from(AffinePoint::from_encoded_point(&point))
}

/// Coordinates of a commitment `8 or 9 | x`. Of the two points with this x,
/// 8 names the one whose y is a square. The host supplies w and y = w^2 proves
/// that y is one: -1 is not a square here, so only one of the two can pass.
fn open(commitment: &[u8], w: [u8; 32], negate: bool) -> Option<([u8; 32], [u8; 32])> {
    if commitment.len() != 33 || commitment[0] & 0xfe != 8 {
        return None;
    }
    let x: [u8; 32] = commitment[1..].try_into().ok()?;
    let w: FieldElement = Option::from(FieldElement::from_bytes(&w.into()))?;
    let mut y = w.square().normalize();
    if (commitment[0] == 9) != negate {
        y = y.negate(1).normalize();
    }
    let y: [u8; 32] = y.to_bytes().into();
    affine(&x, &y)?;
    Some((x, y))
}

/// The w of `open`, for the prover. `None` if there is no such point.
#[cfg(not(target_os = "zkvm"))]
pub fn witness(x: &[u8]) -> Option<[u8; 32]> {
    let x: [u8; 32] = x.try_into().ok()?;
    let x: FieldElement = Option::from(FieldElement::from_bytes(&x.into()))?;
    let y: FieldElement = Option::from((x.square() * x + FieldElement::from(7u64)).normalize().sqrt())?;
    let y = y.normalize();
    // Exactly one of y and -y has a root.
    let w: Option<FieldElement> = Option::<FieldElement>::from(y.sqrt()).or_else(|| Option::from(y.negate(1).normalize().sqrt()));
    Some(w?.normalize().to_bytes().into())
}

fn unpack(point: &Packed) -> Option<ProjectivePoint> {
    if *point == [0; 33] {
        return Some(ProjectivePoint::IDENTITY);
    }
    if !matches!(point[0], 2 | 3) {
        return None;
    }
    let point = EncodedPoint::<Secp256k1>::from_bytes(point).ok()?;
    Option::<AffinePoint>::from(AffinePoint::from_encoded_point(&point)).map(Into::into)
}

fn pack(point: ProjectivePoint) -> Packed {
    let mut out = [0; 33];
    let point = point.to_affine().to_encoded_point(true);
    if point.as_bytes().len() == 33 {
        out.copy_from_slice(point.as_bytes());
    }
    out
}

/// A running sum of commitments.
#[cfg(not(target_os = "zkvm"))]
pub struct Sum(ProjectivePoint);
#[cfg(not(target_os = "zkvm"))]
impl Sum {
    pub fn new(start: &Packed) -> Option<Self> {
        unpack(start).map(Self)
    }
    pub fn add(&mut self, commitment: &[u8], w: [u8; 32], negate: bool) -> Option<()> {
        let (x, y) = open(commitment, w, negate)?;
        self.0 += affine(&x, &y)?;
        Some(())
    }
    pub fn packed(&self) -> Packed {
        pack(self.0)
    }
}

/// The same on the elliptic curve accelerator. Its `add` covers infinity,
/// equal and opposite points and refuses results that are not reduced.
#[cfg(target_os = "zkvm")]
pub struct Sum {
    at: usize,
    pair: [Fast; 2],
}
#[cfg(target_os = "zkvm")]
type Fast = risc0_bigint2::ec::AffinePoint<8, risc0_bigint2::ec::Secp256k1Curve>;
#[cfg(target_os = "zkvm")]
impl Sum {
    fn fast(x: &[u8], y: &[u8]) -> Fast {
        let words = |b: &[u8]| core::array::from_fn(|i| u32::from_be_bytes(b[28 - 4 * i..32 - 4 * i].try_into().unwrap()));
        Fast::new_unchecked(words(x), words(y))
    }
    pub fn new(start: &Packed) -> Option<Self> {
        let point = unpack(start)?.to_affine().to_encoded_point(false);
        let first = match point.as_bytes() {
            b if b.len() == 65 => Self::fast(&b[1..33], &b[33..]),
            _ => Fast::IDENTITY,
        };
        Some(Self { at: 0, pair: [first, Fast::IDENTITY] })
    }
    pub fn add(&mut self, commitment: &[u8], w: [u8; 32], negate: bool) -> Option<()> {
        let (x, y) = open(commitment, w, negate)?;
        let [a, b] = &mut self.pair;
        let (value, spare) = if self.at == 0 { (&*a, b) } else { (&*b, a) };
        value.add(&Self::fast(&x, &y), spare);
        self.at ^= 1;
        Some(())
    }
    pub fn packed(&self) -> Packed {
        let mut out = [0; 33];
        if let Some([x, y]) = self.pair[self.at].as_u32s() {
            out[0] = 2 + (y[0] & 1) as u8;
            for (part, word) in out[1..].chunks_exact_mut(4).zip(x.iter().rev()) {
                part.copy_from_slice(&word.to_be_bytes());
            }
        }
        out
    }
}

/// `outputs = kernels + offset * G + value * H`.
pub fn balanced(outputs: &Packed, kernels: &Packed, offset: &[u8; 32], value: u64) -> Option<bool> {
    let offset: Scalar = Option::from(Scalar::from_repr((*offset).into()))?;
    let h: ProjectivePoint = affine(H[..32].try_into().ok()?, H[32..].try_into().ok()?)?.into();
    let right = unpack(kernels)? + ProjectivePoint::GENERATOR * offset + h * Scalar::from(value);
    Some(pack(right) == *outputs)
}
