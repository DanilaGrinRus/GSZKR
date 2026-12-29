// SPDX-License-Identifier: Apache-2.0
use super::*;
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs public archive blocks, old witness, CUDA and a separate test guest"]
fn live_unified() -> Result<()> {
    START.get_or_init(Instant::now);
    let qa = PathBuf::from(env::var_os("GSZKR_QA").unwrap());
    let root = PathBuf::from(env::var_os("GSZKR_LAB").unwrap());
    let dir = root.join("receipts");
    let prover =
        risc0_zkvm::ExternalProver::new("local", env::var_os("RISC0_SERVER_PATH").unwrap());
    let mut images = Images::load(&root)?;
    images.root = fs::read(qa.join("lab_seal.elf"))?;
    let programs = proof::Programs::open(&root)?;
    let mut d = ranges::Ledger::open(&root.join("data/node/rangeproofs.dump"))?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/node/base");
    let payload = |ext: &str| -> Result<Vec<u8>> {
        let raw = fs::read(base.with_extension(ext))?;
        Ok(raw[12 + u32::from_be_bytes(raw[8..12].try_into()?) as usize..].to_vec())
    };
    let mut h = History::from_context(&payload("gsz")?[8..])?;
    let fixture = include_bytes!("../../../../pilot049/unified/fixture.bin");
    let mut k = Kernels::new(
        num(fixture, 144),
        payload("gskpoint")?[1..]
            .chunks_exact(32)
            .map(|v| v.try_into().unwrap())
            .collect(),
        &fixture[224..257],
    )
    .unwrap();
    let mut side = payload("gsrpoint")?;
    let mut before = fixture[257..].to_vec();
    assert_eq!(wcn_state(&h, &k), fixture[..224]);
    let mut old: Option<Receipt> = None;
    for (tag, last, spent) in [("a", 4149902, 4), ("b", 4149904, 0)] {
        for (kind, elf) in [("h", &images.leaf), ("r", &programs.r)] {
            let name = qa.join(format!("{tag}{kind}.bin"));
            if name.exists() {
                let raw = fs::read(name)?;
                let j = fs::read(qa.join(format!("{tag}{kind}.exp")))?;
                load_proof(&raw, &j, elf)?;
                let id = risc0_binfmt::compute_image_id(elf)?;
                fs::write(dir.join(sha(&[id.as_bytes(), &j].concat())), raw)?;
            }
        }
        d.check(h.tip())?;
        let count = last - h.height();
        let (hs, blocks) = local_blocks(&qa.join("blocks"), h.height(), count as usize)?;
        let mut unlinked = hs[0].clone();
        unlinked[18] ^= 1;
        assert!(h.clone().push(&unlinked).is_err());
        let mut history = rebuild::Series::new(
            "history",
            &images.leaf,
            &images.join,
            JOIN,
            WIDTH,
            Some((&prover, &dir)),
        );
        advance(&mut h, &mut k, &hs, &blocks, &mut history)?;
        let mut delta = vec![];
        ranges::record(&mut delta, &blocks);
        d.apply(&delta, count)?;
        let mut ranges = rebuild::Series::new(
            "ranges",
            &programs.r,
            &programs.rj,
            b"GRINRR1\0",
            144,
            Some((&prover, &dir)),
        );
        let (witness, new_side) = d.suffix(&before, &side, h.tip(), &mut ranges)?;
        let hr = history.take()?;
        let rr = ranges.take()?;
        assert_eq!(hr.journal.bytes, fs::read(qa.join(format!("{tag}h.exp")))?);
        assert_eq!(rr.journal.bytes, fs::read(qa.join(format!("{tag}r.exp")))?);
        let cut = &rr.journal.bytes[8..152];
        assert_eq!(bridge::check(&before, cut, &witness), Some(spent));
        assert!(bridge::check(&before, cut, &witness[..witness.len() - 1]).is_none());
        let t = Instant::now();
        let r = seal(&images, &prover, hr, rr, old.as_ref(), &witness, h.tip())?;
        check(&r, &r.journal.bytes, &images.root)?;
        assert_eq!(
            &r.journal.bytes[40..],
            fs::read(qa.join(format!("{tag}final.exp")))?
        );
        let raw = bincode::serialize(&r)?;
        let mut second = vec![];
        field(&h.context(true), &mut second);
        second.extend(k.peaks().concat());
        let packet = file::encode(Profile::Unified, [&raw, &second, &new_side])?;
        let [rec, ctx, sidecar] = file::decode(Profile::Unified, &packet)?;
        assert!(file::decode(Profile::Point, &packet).is_err());
        load_proof(&rec, &r.journal.bytes, &images.root)?;
        let mut header = &ctx[..];
        let hdr = ranges::field(&mut header)?;
        let resumed = History::from_context(hdr)?;
        assert_eq!(wcn_state(&resumed, &k), r.journal.bytes[40..264]);
        assert_eq!(header, k.peaks().concat());
        let mut bitmap = &sidecar[..];
        let body = ranges::field(&mut bitmap)?;
        let committed = r.journal.bytes[40 + CLOSED..].try_into()?;
        m6::check_continuation(committed, body, bitmap)?;
        let mut changed = bitmap.to_vec();
        changed[0] ^= 128;
        assert!(m6::check_continuation(committed, body, &changed).is_err());
        let mut m4 = vec![];
        field(&raw, &mut m4);
        m4.extend(b"GRINCTX1");
        m4.extend(hdr);
        fs::write(qa.join(format!("{tag}-m4.input")), m4)?;
        fs::write(qa.join(format!("{tag}-fixture.packet")), packet)?;
        println!("verified conditional root height={last} blocks={count} removed={spent} witness={} seal_seconds={:.2} bytes={}",witness.len(),t.elapsed().as_secs_f64(),raw.len());
        fs::write(qa.join(format!("{tag}-root.bin")), raw)?;
        fs::write(qa.join(format!("{tag}-root.exp")), &r.journal.bytes)?;
        assert!(Point::new(
            &root,
            &Images::load(&root)?,
            r.clone(),
            &h,
            &k,
            new_side.clone()
        )
        .is_err());
        before = r.journal.bytes[40 + CLOSED..].to_vec();
        side = new_side;
        old = Some(r);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires raw Mainnet prefix and local r0vm"]
fn batch_unified() -> Result<()> {
    START.get_or_init(Instant::now);
    let qa = PathBuf::from(env::var_os("GSZKR_QA").unwrap());
    let root = PathBuf::from(env::var_os("GSZKR_LAB").unwrap());
    let src = PathBuf::from(env::var_os("GSZKR_INPUTS").unwrap());
    let prover =
        risc0_zkvm::ExternalProver::new("local", env::var_os("RISC0_SERVER_PATH").unwrap());
    let images = Images::load(&root)?;
    let dir = root.join("receipts");
    for limit in [1024, 1] {
        let mut hr = std::io::BufReader::new(File::open(src.join("prefix.headers"))?);
        let mut kr = std::io::BufReader::new(File::open(src.join("plan-6480966.dump"))?);
        hr.read_exact(&mut vec![0; 2 + GENESIS.len()])?;
        kr.read_exact(&mut [0; 88])?;
        let mut raw = [0; K];
        kr.read_exact(&mut raw)?;
        let mut h = History::genesis()?;
        let mut k = Kernels::new(0, vec![], &[0; 33]).unwrap();
        assert!(k.push(&raw));
        let mut c = Cursor::genesis();
        let mut series = rebuild::Series::new(
            "small",
            &images.leaf,
            &images.join,
            JOIN,
            WIDTH,
            Some((&prover, &dir)),
        );
        let mut last = None;
        for i in 1..=2 {
            let (buf, j) = rebuild::joint_batch(
                &mut h,
                &mut k,
                &mut hr,
                &mut kr,
                if limit == 1 { i } else { 2048 },
                Some(&mut c),
            )?;
            assert_eq!(h.height(), i * limit);
            if let Some(p) = last {
                assert_eq!(&j[8..8 + WIDTH], p);
            } else {
                assert_eq!(&j[8..8 + 224], include_bytes!("../s0.bin"));
            }
            last = Some(j[8 + WIDTH..].to_vec());
            println!(
                "batch {} end={} kernels={} pending={}",
                limit,
                h.height(),
                num(&k.state(), 0),
                c.tail.len() / K
            );
            if limit == 1024 {
                fs::write(qa.join(format!("batch{i}.in")), buf)?;
                fs::write(qa.join(format!("batch{i}.exp")), j)?;
            } else {
                series.emit(&buf, &j, None)?;
            }
        }
        if limit == 1 {
            let r = series.take()?;
            assert_eq!(r.journal.bytes[40 + WIDTH..], last.unwrap());
            assert!(!c.closed(&k));
            check(&r, &r.journal.bytes, &images.join)?;
            fs::write(qa.join("join.exp"), &r.journal.bytes)?;
            fs::write(qa.join("join.bin"), bincode::serialize(&r)?)?;
        }
    }
    Ok(())
}

#[test]
fn fork_selection_requires_more_work_and_bounded_windows() {
    assert!(prefer(90, 89).is_err());
    assert!(prefer(90, 90).is_err());
    assert!(prefer(90, 91).is_ok());
    for n in [0, 1025] {
        assert!(local_blocks(Path::new("."), BASE, n).is_err());
    }
}

#[test]
fn pinned_programs_and_genesis_are_identical() {
    let elk = include_bytes!("../../../assets/node/unified_root.elf");
    assert_eq!(
        hex::encode(
            risc0_binfmt::compute_image_id(elk.as_slice())
                .unwrap()
                .as_bytes()
        ),
        ROOT_ID
    );
    assert_eq!(
        hex::encode(include_bytes!(
            "../../../../M4-verifier/Source/chain/history-verify/src/unified.id"
        )),
        ROOT_ID
    );
    assert_eq!(
        include_bytes!("../../../../node-guests/unified/genesis.kernel"),
        &include_bytes!("../../../assets/early.kernels")[..K]
    );
}

#[test]
fn leaves_undo_nodes() {
    for n in (0..3000).chain([6_508_371, 9_467_813, (1 << 40) - 1]) {
        assert_eq!(leaves(bridge::nodes(n)), Some(n));
    }
    // 2 and 5 are not sizes of an MMR.
    assert!(leaves(2).is_none() && leaves(5).is_none());
}
