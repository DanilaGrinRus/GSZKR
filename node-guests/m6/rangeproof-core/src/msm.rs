//! Pippenger for public verification inputs. Only checked, finite k256
//! points are converted to the accelerator's little-endian word order.
use super::*;
use k256::elliptic_curve::sec1::ToEncodedPoint;
use risc0_bigint2::ec;
type Point = ec::AffinePoint<8, ec::Secp256k1Curve>;

fn words(bytes: &[u8]) -> [u32; 8] {
    core::array::from_fn(|i| u32::from_be_bytes(bytes[28-4*i..32-4*i].try_into().unwrap()))
}

#[inline]
fn add(a: &mut Point, b: &Point) {
    let mut out = Point::IDENTITY;
    a.add(b, &mut out);
    *a = out;
}

pub(super) fn is_zero(terms: Vec<(AffinePoint, Scalar)>) -> bool {
    let width: usize = match terms.len() {
        0..=350 => 5, 351..=900 => 6, 901..=2000 => 7,
        2001..=5000 => 8, 5001..=11000 => 9, _ => 10,
    };
    let mask = (1usize << width) - 1;
    let mut pairs = Vec::with_capacity(terms.len());
    for (point, scalar) in terms {
        let xy = point.to_encoded_point(false);
        let b = xy.as_bytes();
        if b.len() != 65 || b[0] != 4 { return false; }
        let p = Point::new_unchecked(words(&b[1..33]), words(&b[33..65]));
        let mut limbs = [0u32; 9];
        limbs[..8].copy_from_slice(&words(&scalar.to_bytes()));
        pairs.push((p,limbs));
    }
    let mut buckets = vec![Point::IDENTITY; mask + 1];
    let mut result = Point::IDENTITY;
    for col in (0..256usize.div_ceil(width)).rev() {
        if col != 255 / width {
            for _ in 0..width {
                let mut next = Point::IDENTITY;
                result.double(&mut next);
                result = next;
            }
        }
        buckets.fill(Point::IDENTITY);
        let shift = (col * width) % 32;
        let index = (col * width) / 32;
        for (pt, limbs) in &pairs {
            let window = u64::from(limbs[index]) | (u64::from(limbs[index+1]) << 32);
            let digit = ((window >> shift) as usize) & mask;
            if digit != 0 { add(&mut buckets[digit], pt); }
        }
        let mut running = Point::IDENTITY;
        for item in buckets[1..].iter().rev() {
            add(&mut running, item);
            add(&mut result, &running);
        }
    }
    result.as_u32s().is_none()
}
