// SPDX-License-Identifier: Apache-2.0
//! Independent M3, M5, M5.1 and M6 inputs. The prover never supplies expected journals.
use super::*;
use k256::{FieldBytes, FieldElement};

pub(super) struct Programs {
    pub h: Vec<u8>,
    pub hj: Vec<u8>,
    k: Vec<u8>,
    kj: Vec<u8>,
    w: Vec<u8>,
    wj: Vec<u8>,
    pub r: Vec<u8>,
    pub rj: Vec<u8>,
    pub rt: Vec<u8>,
}
impl Programs {
    pub fn open(root: &Path) -> Result<Self> {
        let load = |file: &str, hash: &str, image: &[u8]| -> Result<Vec<u8>> {
            let elf = data(root, file, hash)?;
            ensure!(
                risc0_binfmt::compute_image_id(&elf)?.as_bytes() == image,
                "wrong program: {file}"
            );
            Ok(elf)
        };
        Ok(Self {
            h: load(
                "batch.elf",
                "c1b91cdc63dfe5bc7a4996203ea7d6147303801a9066d6838680c65a672b4fed",
                &hex::decode("0cd51b0b486a33b4cb633b157b92838f1bfa2bb0f3a33d6efb1bea4503755639")?,
            )?,
            hj: load(
                "join.elf",
                "fd34beb683b2a38b3a91bda49ec575dca0a69b545d9c34b47bed1b05ae73760b",
                &hex::decode(IMAGE)?,
            )?,
            k: load(
                "node/kernel_batch.elf",
                "c35061a00d364b3cf061a69f2136d57178ccb15e939692a65c00b845bd81450c",
                &hex::decode("10ba3852650842e3759fdb1f04f57b6e528411e5dfbc733f18e63ae273e4ed93")?,
            )?,
            kj: load(
                "node/kernel_join.elf",
                "33e9acf4b2d8c857e6dadf05a1b9a3f2ffe284389063f80cff80bb0945ff3407",
                &m5::JOIN_IMAGE,
            )?,
            w: load(
                "node/history51.elf",
                "9e7c16459a05c23600fe07a2c7a16914e6854b450ebfbfab1b2b694a98120bb2",
                &hex::decode("1234fa5a5e44ece8397bc612ef94f04a45b6eb823bcf1ea42c4905bd86be5731")?,
            )?,
            wj: load(
                "node/join51.elf",
                "d9818f585b3cfedfa09ec3804ddb29942b451648a876db0fd5d660cda0f26e57",
                &history51::IMAGE,
            )?,
            r: load(
                "node/rangeproof_leaf.elf",
                "3591646c7ec394cb4d693f342c44e4d6b53d6e70aad887f3d1f56baad18bb088",
                &hex::decode("d0c3220c6e37e7095706be8dc56674a5629955653b589df164602f46d5674b36")?,
            )?,
            rt: load(
                "node/transition.elf",
                "30d047a1893e8e78785bfafb22f745adafcf29b17c284b22e4202c1a515f9dbb",
                &m6::TRANSITION_IMAGE,
            )?,
            rj: load(
                "node/rangeproof_join.elf",
                "e8cea923ec0f60eeaa28daa5166edc7b9200a71323d7b3fdb1eef5cade1f948e",
                &m6::JOIN_IMAGE,
            )?,
        })
    }
}

pub(super) fn hint(x: &[u8], into: &mut Vec<u8>) -> Result<()> {
    let x = Option::<FieldElement>::from(FieldElement::from_bytes(&FieldBytes::from(
        <[u8; 32]>::try_from(x)?,
    )))
    .context("field element")?;
    let y = Option::<FieldElement>::from(
        (x.square() * x + FieldElement::from(7u64))
            .normalize()
            .sqrt(),
    )
    .context("point")?;
    let w = Option::<FieldElement>::from(y.normalize().sqrt()).context("witness")?;
    into.extend(w.normalize().to_bytes());
    Ok(())
}

pub(super) fn pair(
    prover: &dyn Prover,
    elf: &[u8],
    left: Receipt,
    right: Receipt,
    magic: &[u8; 8],
    n: usize,
) -> Result<Receipt> {
    let mut input = risc0_binfmt::compute_image_id(elf)?.as_bytes().to_vec();
    let mut j = magic.to_vec();
    j.extend(&input);
    let mut last = None;
    for child in [&left, &right] {
        let b = &child.journal.bytes;
        let branch = b.starts_with(magic);
        let off = if branch { 40 } else { 8 };
        ensure!(b.len() == off + n * 2, "join journal size");
        if let Some(prev) = last {
            ensure!(&b[off..off + n] == prev, "discontinuous children");
            j.extend(&b[off + n..]);
        } else {
            j.extend(&b[off..off + n]);
        }
        last = Some(&b[off + n..]);
        input.push(u8::from(branch));
        input.extend(b);
    }
    prove(prover, elf, &input, &j, vec![left, right])
}

pub(super) fn local_wcn(s: &History, raw: &[u8], m5: &[u8]) -> Result<()> {
    let h = s.tip();
    let (_, inner) = history51::verify(
        raw,
        history51::Header {
            height: s.height(),
            hash: id(h),
            work: s.work(),
            root: s.mmr(),
            context: s.summary()[80..].try_into()?,
            wire: h,
            size: num(h, 218),
            kernels: &h[146..178],
        },
    )
    .map_err(anyhow::Error::msg)?;
    ensure!(raw[inner] == *m5, "M5.1 embedded point mismatch");
    Ok(())
}

fn wcn_state(s: &History, k: &Kernels) -> Vec<u8> {
    let mut end = s.summary().to_vec();
    end.extend(history51::digest(s.tip()));
    end.extend(&k.state()[..8]);
    end.extend(&s.tip()[218..226]);
    end.extend(k.root());
    end.extend(&k.state()[73..105]);
    end
}
fn field(data: &[u8], out: &mut Vec<u8>) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
}
pub(super) struct HistorySet {
    pub state: History,
    pub headers: Vec<u8>,
    pub kernels: Vec<u8>,
    pub wcn: Vec<u8>,
}
impl HistorySet {
    pub fn extend(
        &self,
        programs: &Programs,
        prover: &dyn Prover,
        headers: &[Vec<u8>],
        blocks: &[peers::Block],
    ) -> Result<Self> {
        let base = &self.state;
        let mut s = base.clone();
        let mut k = kernel_state(&self.kernels, s.tip())?;
        let mut body = k.peaks().concat();
        for (h, b) in headers.iter().zip(blocks) {
            body.extend(h);
            body.extend(&b.kernels);
        }
        ensure!(body.len() <= 8 * 1024 * 1024, "M5.1 step too large");
        let mut input51 = (headers.len() as u16).to_be_bytes().to_vec();
        input51.extend(base.context(false));
        field(&body, &mut input51);
        let mut j51 = b"G51LM01\0".to_vec();
        j51.extend(wcn_state(base, &k));

        let (input, expected) = s.batch(headers)?;
        event("proving", json!({"part":"M3","height":s.height()}));
        let prev = load_proof(
            History::open(&self.headers)?.1,
            &base.journal(),
            &programs.hj,
        )?;
        let leaf = prove(prover, &programs.h, &input, &expected, vec![])?;
        let receipt = pair(prover, &programs.hj, prev, leaf, b"GRINR01\0", 112)?;
        let headers = s.pack(&bincode::serialize(&receipt)?);

        event("proving", json!({"part":"M5","height":s.height()}));
        let v = &self.kernels;
        let end = 12 + u32::from_be_bytes(v[8..12].try_into()?) as usize;
        let mut merged = load_proof(&v[270..end], &v[20..270], &programs.kj)?;
        let raw: Vec<_> = blocks
            .iter()
            .flat_map(|b| b.kernels.iter().copied())
            .collect();
        for chunk in raw.chunks(114 * 64) {
            let mut input = ((chunk.len() / 114) as u16).to_be_bytes().to_vec();
            input.extend(&k.state()[..8]);
            input.push(k.peaks().len() as u8);
            input.extend(k.peaks().concat());
            input.extend(&k.state()[40..73]);
            input.extend(chunk);
            let mut j = b"GRINK01\0".to_vec();
            j.extend(k.state());
            for item in chunk.chunks_exact(114) {
                ensure!(k.push(item), "invalid kernel");
                hint(&item[18..50], &mut input)?;
                hint(&item[50..82], &mut input)?;
            }
            j.extend(k.state());
            let leaf = prove(prover, &programs.k, &input, &j, vec![])?;
            merged = pair(prover, &programs.kj, merged, leaf, b"GRINKR1\0", 105)?;
        }
        let kernels = kernels::pack(&k, &merged)?;
        kernel_state(&kernels, s.tip())?;
        event("proving", json!({"part":"M5.1","height":s.height()}));
        j51.extend(wcn_state(&s, &k));
        let offset = 16 + self.kernels.len();
        let prev = load_proof(
            &self.wcn[offset + 492..],
            &self.wcn[offset..offset + 488],
            &programs.wj,
        )?;
        let leaf = prove(prover, &programs.w, &input51, &j51, vec![])?;
        let w = pair(prover, &programs.wj, prev, leaf, b"G51JM01\0", 224)?;
        let mut wcn = b"G51PM01\0".to_vec();
        field(&kernels, &mut wcn);
        field(&w.journal.bytes, &mut wcn);
        field(&bincode::serialize(&w)?, &mut wcn);
        local_wcn(&s, &wcn, &kernels)?;
        Ok(Self {
            state: s,
            headers,
            kernels,
            wcn,
        })
    }
}
