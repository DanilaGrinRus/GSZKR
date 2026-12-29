// SPDX-License-Identifier: Apache-2.0
//! Sum of scalar multiples for public verification inputs, shared by the
//! kernel and the range proof programs.
//!
//! The method is Pippenger's with unsigned windows. What is tuned is memory:
//! a sum is written into a spare slot that then becomes the bucket, so no
//! point is copied back, and the digits are cut from the scalars once, so a
//! pass over the points does not page the scalars in again.
use risc0_bigint2::ec;

pub type Point = ec::AffinePoint<8, ec::Secp256k1Curve>;

/// A value and a spare place for the next one.
struct Turn {
    at: usize,
    pair: [Point; 2],
}
impl Turn {
    fn new() -> Self {
        Self { at: 0, pair: [Point::IDENTITY; 2] }
    }
    fn get(&self) -> &Point {
        &self.pair[self.at]
    }
    fn split(&mut self) -> (&Point, &mut Point) {
        let [a, b] = &mut self.pair;
        if self.at == 0 { (a, b) } else { (b, a) }
    }
    fn add(&mut self, other: &Point) {
        let (value, spare) = self.split();
        value.add(other, spare);
        self.at ^= 1;
    }
    fn double(&mut self) {
        let (value, spare) = self.split();
        value.double(spare);
        self.at ^= 1;
    }
}

fn windows(width: usize) -> usize {
    256usize.div_ceil(width)
}

/// The width with the least estimated work. A step over a point costs about
/// one and a half times an addition of buckets because the point is paged in.
fn width(points: usize) -> usize {
    (3..=10).min_by_key(|w| windows(*w) * (3 * points + (4 << w))).unwrap()
}

/// The sum of `scalars[i] * points[i]`, scalars least significant word first.
/// Points must be on the curve and in canonical form, as for `ec::AffinePoint`.
pub fn sum(points: &[Point], scalars: &[[u32; 8]]) -> Point {
    assert_eq!(points.len(), scalars.len());
    let (count, width) = (points.len(), width(points.len()));
    let (columns, mask) = (windows(width), (1u32 << width) - 1);
    let mut digits = vec![0u16; columns * count];
    for (i, scalar) in scalars.iter().enumerate() {
        let mut bit = 0;
        for column in digits.chunks_exact_mut(count) {
            let (word, shift) = (bit / 32, bit % 32);
            let mut value = scalar[word] >> shift;
            if shift + width > 32 && word < 7 {
                value |= scalar[word + 1] << (32 - shift);
            }
            column[i] = (value & mask) as u16;
            bit += width;
        }
    }
    // slot[d] is the place of bucket d, 0 if it is empty. Place 0 is the spare
    // one at first; places are handed out in the order of use.
    let mut places = vec![Point::IDENTITY; (1 << width) + 1];
    let mut slot = vec![0u16; 1 << width];
    let mut result = Turn::new();
    for (index, column) in digits.chunks_exact(count).enumerate().rev() {
        if index + 1 != columns {
            for _ in 0..width {
                result.double();
            }
        }
        slot.fill(0);
        let (mut spare, mut used) = (1usize, 1usize);
        for (point, digit) in points.iter().zip(column) {
            let digit = usize::from(*digit);
            if digit == 0 {
                continue;
            }
            let place = usize::from(slot[digit]);
            if place == 0 {
                used += 1;
                places[used] = *point;
                slot[digit] = used as u16;
            } else {
                let [old, new] = places.get_disjoint_mut([place, spare]).unwrap();
                old.add(point, new);
                slot[digit] = spare as u16;
                spare = place;
            }
        }
        let mut running = Turn::new();
        for place in slot[1..].iter().rev() {
            if *place != 0 {
                running.add(&places[usize::from(*place)]);
            }
            if !running.get().is_identity() {
                result.add(running.get());
            }
        }
    }
    *result.get()
}
