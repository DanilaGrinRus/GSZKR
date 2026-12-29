// SPDX-License-Identifier: Apache-2.0
//! Early reference plus archive kernels, checked against each linked header.
use super::*;
use grin_kernel_core::{Kernels, KERNEL};
use grin_kernel_verify::{open_point, JOIN_IMAGE};

pub const BASE: u64 = 62;
pub const EARLY: u64 = 256;

pub fn reference(root: &Path) -> Result<Vec<Vec<u8>>> {
    let bytes = data(
        root,
        "early.headers",
        "b2b349535a2ec6aeae8699ba15a6191365ecddcbb0d16851226e25faf655c176",
    )?;
    let mut raw = &bytes[..];
    let mut headers = vec![];
    let mut check = History::genesis()?;
    for height in 0..=EARLY {
        let h = framed(&mut raw)?;
        if height == 0 {
            ensure!(h == GENESIS, "wrong network")
        } else {
            check.push(&h)?;
        }
        if let Some((_, anchor)) = ANCHORS.iter().find(|(n, _)| *n as u64 == height) {
            ensure!(hex::encode(id(&h)) == *anchor, "Mainnet anchor");
        }
        headers.push(h);
    }
    ensure!(raw.is_empty(), "trailing reference data");
    Ok(headers)
}

pub(super) fn bound(n: u64, root: [u8; 32], h: &[u8]) -> Result<()> {
    ensure!(
        n > 0
            && n <= u64::MAX / 2
            && h.len() >= 226
            && num(h, 218) == 2 * n - u64::from(n.count_ones())
            && h[146..178] == root,
        "kernel MMR size or root differs from header"
    );
    Ok(())
}

fn verify(bytes: &[u8], h: &[u8]) -> Result<grin_kernel_verify::KernelPoint> {
    let p = open_point(bytes)?;
    bound(p.kernels.kernels(), p.kernels.root(), h)?;
    Ok(p)
}

pub fn audit(root: &Path, path: &Path, history: Option<&Path>) -> Result<()> {
    let bytes = read(path, 3 * 1024 * 1024)?;
    let point = open_point(&bytes)?;
    let n = point.kernels.kernels();
    ensure!(n >= 2 && n <= u64::MAX / 2, "kernel count");
    let header = if let Some(file) = history {
        let raw = read(file, 3 * 1024 * 1024)?;
        let (s, r) = History::open(&raw)?;
        let join = if s.height() >= CUTOVER { crate::node::header_programs(root)?.1 } else { data(
            root,
            "join.elf",
            "fd34beb683b2a38b3a91bda49ec575dca0a69b545d9c34b47bed1b05ae73760b",
        )? };
        load_proof(r, &s.journal(), &join)?;
        Some(s.tip().to_vec())
    } else if n <= EARLY + 1 {
        Some(reference(root)?[n as usize - 1].clone())
    } else {
        None
    };
    if let Some(h) = &header {
        bound(n, point.kernels.root(), h)?;
    }
    let height = header.as_ref().map(|h| num(h, 2));
    let hash = header.as_ref().map(|h| hex::encode(id(h)));
    event(
        "kernel_verified",
        json!({"height":height,"count":n,"hash":hash,"root":hex::encode(point.kernels.root()),"sum":hex::encode(point.kernels.sum()),"sha256":sha(&bytes),"paired":history.is_some()}),
    );
    Ok(())
}

pub(super) fn pack(state: &Kernels, receipt: &Receipt) -> Result<Vec<u8>> {
    let mut container = b"GRINKP1\0".to_vec();
    container.extend(&receipt.journal.bytes);
    container.extend(bincode::serialize(receipt)?);
    let mut out = b"GRINKPT1".to_vec();
    out.extend((container.len() as u32).to_be_bytes());
    out.extend(container);
    out.push(state.peaks().len() as u8);
    for hash in state.peaks() {
        out.extend(hash);
    }
    Ok(out)
}

// Recover a header context for an independent kernel receipt. Kernel count
// alone does not identify a height once blocks contain multiple kernels.
pub fn recover(root: &Path, n: u64, hash: [u8; 32]) -> Result<History> {
    ensure!((2..=u64::MAX / 2).contains(&n), "invalid kernel count");
    let size = 2 * n - u64::from(n.count_ones());
    let mut state = History::genesis()?;
    for h in reference(root)?.iter().take(n as usize).skip(1) {
        state.push(h)?;
    }
    while num(state.tip(), 218) < size {
        let current = state.height();
        let count = (n - 1).saturating_sub(current).min(512);
        ensure!(count > 0, "kernel count mismatch");
        let range = peers::fetch(&state, count as usize, None)
            .or_else(|_| peers::fetch(&state, 1, None))?;
        for h in range.headers {
            state.push(&h)?;
            if num(state.tip(), 218) >= size {
                break;
            }
        }
    }
    bound(n, hash, state.tip())?;
    Ok(state)
}

pub(super) fn append(state: &mut Kernels, raw: &[u8], h: &[u8]) -> Result<()> {
    ensure!(!raw.is_empty() && raw.len() % KERNEL == 0, "kernel length");
    for k in raw.chunks_exact(KERNEL) {
        ensure!(state.push(k), "kernel signature at block {}", num(h, 2));
    }
    bound(num(&state.state(), 0), state.root(), h)
}

pub fn collect(root: &Path, base: &History, fresh: &[Vec<u8>]) -> Result<Vec<u8>> {
    let start = base.height();
    let early = data(
        root,
        "early.kernels",
        "3aa3c9c4f517ef5fd493086e603b505acef3510cc92296a1aba36f2d13995441",
    )?;
    let mut raw = Vec::new();
    let mut archive = None;
    let mut state = if start == 0 {
        let mut s = Kernels::new(0, vec![], &[0; 33]).unwrap();
        raw.extend(&early[..KERNEL]);
        append(&mut s, &raw, base.tip())?;
        s
    } else {
        let p = verify(&input_point(root, start)?, base.tip())?;
        Kernels::new(p.kernels.kernels(), p.peaks, &p.kernels.sum()).context("invalid peaks")?
    };
    for h in fresh {
        let height = num(h, 2);
        let block = if height <= EARLY {
            let i = height as usize * KERNEL;
            early[i..i + KERNEL].to_vec()
        } else {
            archive
                .get_or_insert_with(|| peers::Archive::new(base))
                .kernels(h, |k| append(&mut state.clone(), k, h))?
        };
        append(&mut state, &block, h)?;
        raw.extend(block);
    }
    Ok(raw)
}
fn input_point(root: &Path, start: u64) -> Result<Vec<u8>> {
    if Path::new("input.gskpoint").exists() {
        read(Path::new("input.gskpoint"), 3 * 1024 * 1024)
    } else {
        ensure!(start == BASE, "missing kernel point");
        read(&root.join("data/base62.gskpoint"), 3 * 1024 * 1024)
    }
}
pub fn make(
    root: &Path,
    prover: &dyn Prover,
    raw: &[u8],
    base: &[u8],
    h: &[u8],
    paired: bool,
) -> Result<Value> {
    let start = num(base, 2);
    let target = num(h, 2);
    let leaf = data(
        root,
        "node/kernel_batch.elf",
        "9765f0c074ffdb732d4c8490af7d7ae7b7fddd387fae67e9059d80bb30b82a5e",
    )?;
    let join = data(
        root,
        "node/kernel_join.elf",
        "a79512f7c413552667d050f5acdde656d676745ad0027da2793935c4e61815c5",
    )?;
    ensure!(
        hex::encode(risc0_binfmt::compute_image_id(&leaf)?.as_bytes())
            == "1939b65e0e8b84b13f8916e1a806acb6bb5382579b1d6901a5b0326cf75d7565"
            && risc0_binfmt::compute_image_id(&join)?.as_bytes() == JOIN_IMAGE,
        "wrong kernel programs"
    );
    let mut state = Kernels::new(0, vec![], &[0; 33]).context("empty state")?;
    let empty = state.state();
    let mut children = vec![];
    let mut first = 0;
    if start != 0 {
        let bytes = input_point(root, start)?;
        let p = verify(&bytes, base)?;
        first = p.kernels.kernels() as usize;
        state = Kernels::new(first as u64, p.peaks, &p.kernels.sum()).context("invalid peaks")?;
        ensure!(state.state().as_slice() == &bytes[165..270], "kernel state");
        let end = 12 + u32::from_be_bytes(bytes[8..12].try_into()?) as usize;
        children.push(load_proof(&bytes[270..end], &bytes[20..270], &join)?);
    }
    let initial = first;
    let last = first + raw.len() / KERNEL;
    event(
        "kernel_input",
        json!({"first":first,"last":last-1,"count":last-first,"bytes":raw.len(),"source":if target<=EARLY{"bundled Mainnet kernels"}else if start<EARLY{"reference + archive"}else{"Mainnet archive"},"sha256":sha(raw)}),
    );
    let now = Instant::now();
    // Keep each guest run small even for a single transaction-heavy block.
    while first < last {
        let end = if first == 0 {
            (last / 2).min(64)
        } else {
            (first + 64).min(last)
        };
        ensure!(end > first, "empty leaf");
        let mut input = ((end - first) as u16).to_be_bytes().to_vec();
        input.extend((first as u64).to_be_bytes());
        input.push(state.peaks().len() as u8);
        for p in state.peaks() {
            input.extend(p);
        }
        input.extend(&state.state()[40..73]);
        let mut journal = b"GRINK01\0".to_vec();
        journal.extend(state.state());
        for i in first..end {
            let pos = (i - initial) * KERNEL;
            let k = &raw[pos..pos + KERNEL];
            ensure!(state.push(k), "kernel signature at {i}");
            input.extend(k);
        }
        for item in raw[(first-initial)*KERNEL..(end-initial)*KERNEL].chunks_exact(KERNEL) {
            node::kernel_hint(&item[18..50], &mut input)?;
            node::kernel_hint(&item[50..82], &mut input)?;
        }
        journal.extend(state.state());
        event("kernel_batch", json!({"first":first,"last":end-1}));
        children.push(prove(prover, &leaf, &input, &journal, vec![])?);
        first = end;
        if children.len() == 1 {
            continue;
        }
        let mut input = JOIN_IMAGE.to_vec();
        for c in &children {
            let j = &c.journal.bytes;
            input.push(u8::from(j.starts_with(b"GRINKR1\0")));
            input.extend(j);
        }
        let mut journal = b"GRINKR1\0".to_vec();
        journal.extend(JOIN_IMAGE);
        journal.extend(empty);
        journal.extend(state.state());
        event("kernel_join", json!({}));
        let joined = prove(
            prover,
            &join,
            &input,
            &journal,
            std::mem::take(&mut children),
        )?;
        children.push(joined);
    }
    let receipt = children.pop().context("missing joined kernels")?;
    let bytes = pack(&state, &receipt)?;
    let p = verify(&bytes, h)?;
    let out = Path::new("result.gskpoint");
    File::create_new(out)?.write_all(&bytes)?;
    let result = json!({"height":target,"count":last,"hash":hex::encode(id(h)),"root":hex::encode(p.kernels.root()),"mmr_size":num(h,218),"sum":hex::encode(p.kernels.sum()),"sha256":sha(&bytes),"size":bytes.len(),"image":hex::encode(JOIN_IMAGE),"proof_ms":now.elapsed().as_millis(),"paired":paired});
    event("kernel_result", result.clone());
    Ok(result)
}
