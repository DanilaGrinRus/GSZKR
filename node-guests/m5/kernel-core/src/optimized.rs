use super::*;
// The host suggests a fourth root w of x^3+7. Its square selects square y.
// SEC1 uncompressed point decoding checks canonical x,y and y^2 = x^3+7.
// The host cannot choose the other sign because -1 is nonsquare in secp256k1.
fn hinted_point(x: &[u8], w: &[u8], neg: bool) -> Option<AffinePoint> {
    use k256::elliptic_curve::sec1::FromEncodedPoint;
    let w: FieldElement = Option::from(FieldElement::from_bytes(&field_bytes(w)))?;
    let mut y = w.square().normalize();
    if neg { y = (-y).normalize(); }
    let enc = k256::EncodedPoint::from_affine_coordinates(&field_bytes(x), &y.to_bytes(), false);
    Option::from(AffinePoint::from_encoded_point(&enc))
}

fn terms(k: &[u8], h: &[u8]) -> Option<(AffinePoint, AffinePoint, Scalar, Scalar)> {
    if k.len()!=KERNEL || h.len()!=64 || k[17]&0xfe!=8 || k[50..82].iter().all(|x|*x==0) { return None; }
    let key = hinted_point(&k[18..50], &h[..32], k[17]&1!=0)?;
    let r = hinted_point(&k[50..82], &h[32..], false)?;
    let s: Scalar = Option::from(Scalar::from_repr(field_bytes(&k[82..])))?;
    let mut c=Sha256::new();
    c.update(&k[50..82]);
    c.update(key.to_encoded_point(true).as_bytes());
    c.update(message(k)?);
    let e: Scalar = Option::from(Scalar::from_repr(c.finalize()))?;
    Some((key,r,s,e))
}

// Only after k256 SEC1 decoding has checked both coordinates and curve membership.
// The RISC Zero acceleration library uses least-significant 32-bit limb first.
use risc0_bigint2::ec;
type Fast=ec::AffinePoint<8,ec::Secp256k1Curve>;

fn words(b:&[u8])->[u32;8] {
    core::array::from_fn(|i| u32::from_be_bytes(b[(7-i)*4..(8-i)*4].try_into().unwrap()))
}
fn checked_point(p: AffinePoint) -> Fast {
    let ep=p.to_encoded_point(false);
    let bytes=ep.as_bytes();
    if bytes==[0] {return Fast::IDENTITY;}
    assert_eq!(bytes.len(),65);
    Fast::new_unchecked(words(&bytes[1..33]),words(&bytes[33..65]))
}
fn join_sum(p:Fast)->Option<ProjectivePoint> {
    use k256::elliptic_curve::sec1::FromEncodedPoint;
    let Some(xy)=p.as_u32s() else {return Some(ProjectivePoint::IDENTITY);};
    let mut enc=[0u8;65];
    enc[0]=4;
    for c in 0..2 {
        for i in 0..8 {
            let offset=1+c*32+(7-i)*4;
            enc[offset..offset+4].copy_from_slice(&xy[c][i].to_be_bytes());
        }
    }
    let affine: AffinePoint=Option::from(AffinePoint::from_encoded_point(&k256::EncodedPoint::from_bytes(enc).ok()?))?;
    Some(affine.into())
}
#[inline]
fn add_to(x:&mut Fast,y:&Fast) {
    let mut out=Fast::IDENTITY;
    x.add(y,&mut out);
    *x=out;
}
fn times(p:Fast,s:Scalar)->Fast {
    if s==Scalar::ZERO {return Fast::IDENTITY;}
    let mut out=Fast::IDENTITY;
    p.mul(&words(&s.to_bytes()),&mut out);
    out
}
// Test variant only. All weights are bound to the whole ordered batch of full
// 114-byte kernels. Do not use this experiment as an audited consensus rule.
pub(super) fn batch(state: &mut Kernels, kernels: &[u8], hints:&[u8])->Option<()> {
    let mut pre=Sha256::new();
    pre.update(b"GSZKR M5 batch experiment 1");
    pre.update(state.leaves.to_be_bytes());
    pre.update((kernels.len() as u64).to_be_bytes());
    pre.update(kernels);
    let seed=pre.finalize();
    let mut total=Scalar::ZERO;
    let mut pairs=Vec::with_capacity(2*kernels.len()/KERNEL);
    let mut sum=Fast::IDENTITY;
    for (i,(k,h)) in kernels.chunks_exact(KERNEL).zip(hints.chunks_exact(64)).enumerate() {
        let (key,r,s,e)=terms(k,h)?;
        let mut digest=Sha256::new();
        digest.update(seed);
        digest.update((i as u32).to_be_bytes());
        let weight: Scalar=Option::from(Scalar::from_repr(digest.finalize()))?;
        if weight==Scalar::ZERO {return None;}
        total += weight*s;
        let a=checked_point(key);
        pairs.push((a,(weight*e).to_bytes()));
        pairs.push((checked_point(r),weight.to_bytes()));
        state.append_hash(k);
        add_to(&mut sum,&a);
    }
    state.total+=join_sum(sum)?;
    // Unsigned radix-16 for short batches or radix-256 otherwise.
    // The independent generator multiplication stays in the accelerated library.
    let mut right=Fast::IDENTITY;
    let width: usize=if pairs.len()<400 {4} else {8};
    let mut buckets=vec![Fast::IDENTITY;1<<width];
    for col in 0..(256/width) {
        if col!=0 {for _ in 0..width {let mut d=Fast::IDENTITY;right.double(&mut d);right=d;}}
        buckets.fill(Fast::IDENTITY);
        for (pt,scalar) in &pairs {
            let digit=if width==8 {scalar[col] as usize} else {
                ((scalar[col/2]>>(4*(1-col%2)))&0xf) as usize
            };
            if digit!=0 {add_to(&mut buckets[digit],pt);}
        }
        let mut cumulative=Fast::IDENTITY;
        for b in buckets[1..].iter().rev() {
            add_to(&mut cumulative,b);
            add_to(&mut right,&cumulative);
        }
    }
    (times(checked_point(AffinePoint::GENERATOR),total).as_u32s() == right.as_u32s()).then_some(())
}
