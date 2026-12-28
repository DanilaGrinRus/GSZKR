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
                "node/bounded_batch.elf",
                "a64934c70d6650e8164620e6f1292b0564f4dff9cc6f01c99354adcab4780be6",
                &hex::decode("e11ba83bbef6031f1aab1bc8600cc4f5c30c91c05a35e5d0f256f78d0a8fb75f")?,
            )?,
            hj: load(
                "node/cut_header.elf",
                "433196e852c24df1bbce6400c3632139f5fb5cfdbb005860a42ed82e9cc4d1c6",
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
                "node/bounded51.elf",
                "3bed1efbb216ef085e26112088e40a5bed95451a5151b0627f6aeb07aed295e5",
                &hex::decode("7884f130589fd57968787c76581b20e955f629d378e8a558414899b751e94fee")?,
            )?,
            wj: load(
                "node/cut_kernel.elf",
                "0e47f971262f27640eab4d0ca29b5d09c296239051caae87acfd547a058df4be",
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

// This is the only legacy import. It has no peer-controlled file names or
// image selection. Never mutate the input, an existing output or a live node.
fn lift(prover: &dyn Prover, elf: &[u8], journal: &[u8], raw: &[u8], old_id: &str) -> Result<Receipt> {
    let pin: [u8;32] = hex::decode(old_id)?.try_into().map_err(|_| anyhow::anyhow!("legacy image"))?;
    ensure!(journal.get(8..40) == Some(pin.as_slice()), "legacy journal ID");
    let receipt = succinct::decode(raw).map_err(anyhow::Error::msg)?;
    ensure!(receipt.journal.bytes == journal, "legacy receipt journal");
    succinct::verify(&receipt, pin).map_err(anyhow::Error::msg)?;
    let mut input = risc0_binfmt::compute_image_id(elf)?.as_bytes().to_vec();
    let mut expected = journal.to_vec();
    expected[8..40].copy_from_slice(&input);
    input.push(2);
    prove(prover, elf, &input, &expected, vec![receipt])
}

pub(super) fn migrate(tools: &Path, p: &Programs, prover: &dyn Prover, dest: &Path) -> Result<()> {
    let root = tools.parent().context("kit root")?;
    ensure!(!dest.try_exists()?, "migration requires a new output folder");
    let h = data(root,"legacy/base.gsz","e64fd45c86da3bf25ab91ac3fc85d8ce04f5f67cced5c778cd6b29d703188430")?;
    let w = data(root,"legacy/base.gsk51","8461fb5d26080fbe26731a8b9a65364abe4e4820eac533169a44d511e12416dc")?;
    let k = data(root,"node/base.gskpoint","88ac34bff148bd1ea527c0203596239d90eefa96133a686ce3d2d055cf3ffdf1")?;
    let r = data(root,"node/base.gsrpoint","553b07e723926db27a45e2fded508daa9e09c25b2cd9e5b19ed7bf82d9b318db")?;
    // Offsets below are for the two immutable, digest-checked files only.
    let end = 12 + u32::from_be_bytes(h[8..12].try_into()?) as usize;
    let off = 16 + k.len();
    ensure!(w[12..off-4] == k && w[off+264..off+376] == h[172..284], "legacy binding");
    event("migration",json!({"part":"M2","height":BASE}));
    let m = lift(prover,&p.hj,&h[20..284],&h[284..end],DEMO_IMAGE)?;
    let mut inner = h[12..20].to_vec();
    inner.extend(&m.journal.bytes);
    inner.extend(bincode::serialize(&m)?);
    let mut headers = h[..8].to_vec();
    field(&inner,&mut headers);
    headers.extend(&h[end..]);
    let (state, _) = History::open(&headers)?;
    ensure!(state.height()==BASE && boundary(BASE,&id(state.tip()),state.work()),"migration endpoint");
    event("migration",json!({"part":"M5.1","height":BASE}));
    let ww = lift(prover,&p.wj,&w[off..off+488],&w[off+492..],
        "071415771d14f388c1030eb761a6bbf6757fca4460e425e894572a721176e7f5")?;
    let mut wcn = w[..8].to_vec();
    field(&k,&mut wcn);
    field(&ww.journal.bytes,&mut wcn);
    field(&bincode::serialize(&ww)?,&mut wcn);
    local_wcn(&state,&wcn,&k)?;

    let stage = dest.with_file_name(format!(".cutover-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let prefix = stage.join("base");
    for (ext, bytes) in [("gsz",headers),("gsk51",wcn),("gskpoint",k),("gsrpoint",r)] {
        save(&prefix.with_extension(ext), &bytes)?;
    }
    Points::open(&prefix,tools)?;
    ensure!(!dest.try_exists()?, "migration destination exists");
    fs::rename(stage,dest)?;
    event("migrated",json!({"height":BASE,"network":false}));
    Ok(())
}
