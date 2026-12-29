// SPDX-License-Identifier: Apache-2.0
//! Reuse the original M5 signature check and its complete transcript.
//! joint_kernels::Tree already hashed these exact records and checked every header.
use grin_kernel_core::{signed_fields, KERNEL};
use k256::{
    elliptic_curve::{
        ff::PrimeField,
        group::Group,
        sec1::{FromEncodedPoint, ToEncodedPoint},
    },
    AffinePoint, FieldBytes, FieldElement, ProjectivePoint, Scalar,
};
use sha2::{Digest, Sha256};
#[path = "../../m5/kernel-core/src/optimized.rs"]
mod optimized;
#[path = "../../m5/kernel-core/src/msm.rs"]
mod msm;
fn message(kernel: &[u8]) -> Option<[u8; 32]> {
    signed_fields(kernel).map(|parts| crate::b2::hash(&parts))
}
fn field_bytes(b: &[u8]) -> FieldBytes {
    <[u8; 32]>::try_from(b).unwrap().into()
}
struct Kernels {
    leaves: u64,
    total: ProjectivePoint,
}
impl Kernels {
    // The M5 adapter advances only the signature cursor. The PMMR is owned by Tree.
    fn append_hash(&mut self, k: &[u8]) {
        assert_eq!(k.len(), KERNEL);
        self.leaves = self.leaves.checked_add(1).unwrap();
    }
}
pub fn verify(first: u64, prev: [u8; 33], raw: &[u8], size: usize) -> [u8; 33] {
    let total = if prev == [0; 33] {
        ProjectivePoint::IDENTITY
    } else {
        assert!(matches!(prev[0], 2 | 3));
        let enc = k256::EncodedPoint::from_bytes(prev).unwrap();
        ProjectivePoint::from(AffinePoint::from_encoded_point(&enc).unwrap())
    };
    assert!(first != 0 || bool::from(total.is_identity()));
    let mut cursor = Kernels {
        leaves: first,
        total,
    };
    assert_eq!(raw.len() % KERNEL, 0);
    for batch in raw.chunks(size * KERNEL) {
        let mut hints = vec![0u8; batch.len() / KERNEL * 64];
        risc0_zkvm::guest::env::read_slice(&mut hints);
        optimized::batch(&mut cursor, batch, &hints).expect("M5 signature batch");
    }
    assert_eq!(cursor.leaves, first + (raw.len() / KERNEL) as u64);
    let mut out = [0; 33];
    if !bool::from(cursor.total.is_identity()) {
        out.copy_from_slice(cursor.total.to_affine().to_encoded_point(true).as_bytes());
    }
    out
}
