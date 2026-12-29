// SPDX-License-Identifier: Apache-2.0
//! One history proof plus a verified M3 projection. M5 and M6 stay independent.
use super::*;
use k256::{FieldBytes, FieldElement};

pub(super) struct Programs {
    pub h: Vec<u8>,
    pub hj: Vec<u8>,
    pub k: Vec<u8>,
    pub kj: Vec<u8>,
    pub w: Vec<u8>,
    pub from_genesis: Vec<u8>,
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
                "020d69ba6f42608a8a0aab890bc98e14f8f176ca1bc3df33d9f7b6abe815af00",
                &hex::decode("2525f12298b6c43e8d99cf646ed9e4d14ebdb25f3be04a3a8a5eb6716125301c")?,
            )?,
            hj: load(
                "node/cut_header.elf",
                "a69d7f206912041296e473ca8cb9df3b166f7c4d9a6249612e0e9145f6d3c538",
                &hex::decode(IMAGE)?,
            )?,
            k: load(
                "node/kernel_batch.elf",
                "9765f0c074ffdb732d4c8490af7d7ae7b7fddd387fae67e9059d80bb30b82a5e",
                &hex::decode("1939b65e0e8b84b13f8916e1a806acb6bb5382579b1d6901a5b0326cf75d7565")?,
            )?,
            kj: load(
                "node/kernel_join.elf",
                "a79512f7c413552667d050f5acdde656d676745ad0027da2793935c4e61815c5",
                &m5::JOIN_IMAGE,
            )?,
            w: load(
                "node/bounded51.elf",
                "fc185a899da14ea624ae634e4f412817ea8fd8b2fc6f170d56f8779ef42e2a6c",
                &hex::decode("375da7978e33b127124a1998e84b1264119764ee0d6619de69dbd70344c05006")?,
            )?,
            from_genesis: load(
                "node/join51.elf",
                "c837f47fcb0a62e0ef8f2d329769f72c55c32cbb7c0055305b1ca7f77690de6b",
                &hex::decode("42f4fa0847df9081d3627abdb12b780e63bb76301ec71fb17bbcf665b44dd8a2")?,
            )?,
            wj: load(
                "node/cut_kernel.elf",
                "1207702a41fce564837aff6e4e597c74c9dc3ca6179e4a4b569f42ae02d4594c",
                &history51::IMAGE,
            )?,
            r: load(
                "node/rangeproof_leaf.elf",
                "66a48cc6c40227ad32e017efb3487740bab0e7a8c46b1a0f8d9cca6d570a03f6",
                &hex::decode("be100e951ec2cc8d51b6515a981341c1accd4e1514615156a21907d148f4b13d")?,
            )?,
            rt: load(
                "node/transition.elf",
                "52340965078367837a736332b31bf4535be5a571e1101c0b0922848827fc6cd0",
                &m6::TRANSITION_IMAGE,
            )?,
            rj: load(
                "node/rangeproof_join.elf",
                "fe54dd69702b73eb451096a6a8dab368b3da90abf34d094afb9202a76e82c173",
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

pub(super) fn wcn_state(s: &History, k: &Kernels) -> Vec<u8> {
    let mut end = s.summary().to_vec();
    end.extend(history51::digest(s.tip()));
    end.extend(&k.state()[..8]);
    end.extend(&s.tip()[218..226]);
    end.extend(k.root());
    end.extend(&k.state()[73..105]);
    end
}
pub(super) fn field(data: &[u8], out: &mut Vec<u8>) {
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
        ensure!(
            !headers.is_empty() && headers.len() == blocks.len() && headers.len() <= 128,
            "history batch size"
        );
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

        // Retain the independent host's complete header walk, the previous
        // M3 proof, M5/M5.1 binding and previous continuation checks.
        s.batch(headers)?;
        load_proof(
            History::open(&self.headers)?.1,
            &base.journal(),
            &programs.hj,
        )?;
        local_wcn(base, &self.wcn, &self.kernels)?;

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
        let receipt = project_header(prover, programs, w, &s.journal())?;
        let headers = s.pack(&bincode::serialize(&receipt)?);
        Ok(Self {
            state: s,
            headers,
            kernels,
            wcn,
        })
    }
}

// No host-selected source images. The guest authenticates a complete
// anchored 224-byte history, then commits exactly the two M3 states.
fn project_header(
    prover: &dyn Prover,
    p: &Programs,
    w: Receipt,
    expected: &[u8],
) -> Result<Receipt> {
    let j = &w.journal.bytes;
    ensure!(
        j.len() == 488 && &j[..8] == b"G51JM01\0" && j[8..40] == history51::IMAGE,
        "joint identity"
    );
    ensure!(
        expected.len() == 264 && expected[40..152] == j[40..152] && expected[152..] == j[264..376],
        "joint history and header state disagree"
    );
    succinct::verify(&w, history51::IMAGE).map_err(anyhow::Error::msg)?;
    let mut input = risc0_binfmt::compute_image_id(&p.hj)?.as_bytes().to_vec();
    input.push(3);
    input.extend(j);
    event("proving", json!({"part":"M3","height":num(expected,152)}));
    prove(prover, &p.hj, &input, expected, vec![w])
}

// The former 3.1 migration is deliberately unavailable. All three proofs
// must have been recomputed using 3.2.0. The reference bytes only specify
// the expected public statement and the continuation data, never an assumption.
pub(super) fn anchor(
    tools: &Path,
    p: &Programs,
    prover: &dyn Prover,
    src: &Path,
    dest: &Path,
) -> Result<()> {
    ensure!(!dest.try_exists()?, "anchor requires a new directory");
    let k = read(&src.join("base.gskpoint"), LIMIT)?;
    let r = read(&src.join("base.gsrpoint"), LIMIT)?;
    let ctx = include_bytes!("anchor-context.bin");
    let tip = &ctx[ctx.len() - 415..];
    let state = kernel_state(&k, tip)?;
    let joint_end = &include_bytes!("anchor51.bin")[264..];
    ensure!(
        state.state()[73..] == joint_end[192..],
        "wrong base kernel peaks"
    );
    ensure!(
        m6::open_point(&r)?.outputs().matches_header(
            num(tip, 210),
            tip[82..114].try_into()?,
            tip[114..146].try_into()?
        ),
        "wrong base M6 snapshot"
    );
    let joint_id: [u8; 32] = risc0_binfmt::compute_image_id(&p.from_genesis)?
        .as_bytes()
        .try_into()?;
    let mut joint = include_bytes!("anchor51.bin").to_vec();
    joint[8..40].copy_from_slice(&joint_id);
    let proof =
        succinct::decode(&read(&src.join("joint.bin"), LIMIT)?).map_err(anyhow::Error::msg)?;
    ensure!(
        proof.journal.bytes == joint,
        "expected full joint history to the Mainnet boundary"
    );
    succinct::verify(&proof, joint_id).map_err(anyhow::Error::msg)?;
    let mut input = history51::IMAGE.to_vec();
    input.push(2);
    input.extend(&joint);
    joint[8..40].copy_from_slice(&history51::IMAGE);
    let w = prove(prover, &p.wj, &input, &joint, vec![proof])?;
    let mut wcn = b"G51PM01\0".to_vec();
    field(&k, &mut wcn);
    field(&joint, &mut wcn);
    field(&bincode::serialize(&w)?, &mut wcn);
    let mut j = b"GRINR01\0".to_vec();
    j.extend(hex::decode(IMAGE)?);
    j.extend(&joint[40..152]);
    j.extend(&joint[264..376]);
    let m3 = project_header(prover, p, w, &j)?;
    let mut inner = b"GRINGP1\0".to_vec();
    inner.extend(j);
    inner.extend(bincode::serialize(&m3)?);
    let mut headers = b"GRINPT1\0".to_vec();
    field(&inner, &mut headers);
    headers.extend(include_bytes!("anchor-context.bin"));
    let (state, _) = History::open(&headers)?;
    ensure!(
        state.height() == BASE && boundary(BASE, &id(state.tip()), state.work()),
        "anchor endpoint"
    );
    let point = Points::validate(tools, headers, k, r, wcn)?;
    gszkr_point_file::directory(dest, |stage| {
        point.write_file(&stage.join("base.gszkr"))?;
        Ok(())
    })?;
    event("anchored", json!({"height":BASE,"network":false}));
    Ok(())
}
