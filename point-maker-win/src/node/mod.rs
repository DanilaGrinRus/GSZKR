// SPDX-License-Identifier: Apache-2.0
//! Mainnet proof node. Its images are deliberately independent of the 0.4.2 examples.
use super::*;
use grin_kernel_core::Kernels;
use std::{fs, sync::Arc};
mod boundary;
mod bridge;
mod discovery;
#[cfg(all(windows, test))]
mod cutover_tests;
mod history51;
use grin_kernel_verify::node as m5;
#[path = "../../../M6-rangeproof-proof/Source/verify/src/node.rs"]
mod m6;
mod proof;
mod ranges;
mod service;
mod state;
pub(crate) mod status;
mod transition;
mod wire;
use service::save;

const LIMIT: usize = 3 * 1024 * 1024;
const BASE: u64 = CUTOVER;
pub(super) fn header_programs(root: &Path) -> Result<(Vec<u8>,Vec<u8>)> {
    let p = proof::Programs::open(root)?;
    Ok((p.h, p.hj))
}
const BASE_WORK: u64 = 2_380_867_795_415_769;
const BASE_HASH: &str = "0002ffdfdaa5798397117efe944ec90325cbe38b6ef62806868ccf02bea6ec1f";

// A work floor is a sanity bound, not proof of ancestry. The network
// client only saves a verified candidate. Activation needs the local chain.
fn boundary(height: u64, hash: &[u8], work: u64) -> bool {
    if height == BASE {
        return work == BASE_WORK && hex::encode(hash) == BASE_HASH;
    }
    height > BASE && work > BASE_WORK
}

#[test]
fn mainnet_floor_is_strict() {
    let hash = hex::decode(BASE_HASH).unwrap();
    assert!(boundary(BASE,&hash,BASE_WORK));
    assert!(!boundary(BASE,&[0;32],BASE_WORK));
    assert!(!boundary(BASE-1,&hash,BASE_WORK+1));
    assert!(!boundary(BASE+1,&hash,BASE_WORK));
    assert!(boundary(BASE+1,&hash,BASE_WORK+1));
}

struct Points {
    headers: Vec<u8>,
    kernels: Vec<u8>,
    ranges: Vec<u8>,
    wcn: Vec<u8>,
    state: History,
}
fn kernel_state(v: &[u8], h: &[u8]) -> Result<Kernels> {
    let kp = m5::open_point(v)?;
    let k = kp.kernels;
    kernels::bound(k.kernels(), k.root(), h)?;
    let s = Kernels::new(k.kernels(), kp.peaks, &k.sum()).context("M5 invalid continuation")?;
    ensure!(
        s.root() == k.root() && s.state().as_slice() == &v[165..270],
        "M5 peaks or excess"
    );
    Ok(s)
}
impl Points {
    fn open(prefix: &Path, tools: &Path) -> Result<Arc<Self>> {
        let path = prefix.with_extension("gsz");
        let headers = read(&path, LIMIT)?;
        let kernels = read(&prefix.with_extension("gskpoint"), LIMIT)?;
        let ranges = read(&prefix.with_extension("gsrpoint"), LIMIT)?;
        let (state, proof) = History::open(&headers)?;
        let join = data(
            tools.parent().unwrap(),
            "node/cut_header.elf",
            "433196e852c24df1bbce6400c3632139f5fb5cfdbb005860a42ed82e9cc4d1c6",
        )?;
        ensure!(
            hex::encode(risc0_binfmt::compute_image_id(&join)?.as_bytes()) == IMAGE,
            "M3 program"
        );
        verify_m4(tools, &path, &state)?;
        load_proof(proof, &state.journal(), &join)?;
        let h = state.tip();
        ensure!(
            boundary(state.height(), &id(h), state.work()) && state.agrees_with(BASE, BASE_HASH, BASE_WORK),
            "Mainnet boundary"
        );
        ensure!(
            u16::from_be_bytes(h[..2].try_into()?) >= 3,
            "need header v3+"
        );
        let k = kernel_state(&kernels, h)?;
        let wcn = read(&prefix.with_extension("gsk51"), LIMIT)?;
        proof::local_wcn(&state, &wcn, &kernels)?;
        let p = m6::open_point(&ranges)?;
        let out = p.outputs();
        ensure!(
            out.matches_header(num(h, 210), h[82..114].try_into()?, h[114..146].try_into()?),
            "M6 does not match M3"
        );
        event(
            "verified",
            json!({"height":state.height(),"hash":hex::encode(id(h)),"work":state.work(),
            "kernels":num(&k.state(),0),"unspent":out.unspent(),"leaves":out.leaves(),
            "sha256":[sha(&headers),sha(&kernels),sha(&ranges),sha(&wcn)]}),
        );
        Ok(Arc::new(Self {
            headers,
            kernels,
            ranges,
            wcn,
            state,
        }))
    }
}

fn fetch(
    base: &History,
    kernels: &[u8],
    count: usize,
) -> Result<(Vec<Vec<u8>>, Vec<peers::Block>)> {
    let mut s = kernel_state(kernels, base.tip())?;
    let fresh = peers::fetch(base, count, None)?;
    ensure!(fresh.headers.len() == count, "incomplete headers");
    event(
        "headers",
        json!({"peer":fresh.peer.to_string(),"first":base.height()+1,"last":base.height()+count as u64,"traffic":fresh.transfer}),
    );
    let mut archive = peers::Archive::new(base);
    let mut blocks = vec![];
    for h in &fresh.headers {
        let block = archive.block(h, |b| {
            ensure!(
                !b.outputs.is_empty() && b.outputs.iter().all(|o| o.len() == 710 && o[1] <= 1),
                "M6 output"
            );
            kernels::append(&mut s.clone(), &b.kernels, h)
        })?;
        kernels::append(&mut s, &block.kernels, h)?;
        event(
            "block",
            json!({"height":num(h,2),"hash":hex::encode(id(h)),"inputs":block.inputs.len(),"outputs":block.outputs.len(),"kernels":block.kernels.len()/114}),
        );
        blocks.push(block);
    }
    Ok((fresh.headers, blocks))
}
pub(super) fn run(args: &[String]) -> Result<()> {
    let exe = env::current_exe()?;
    let tools = exe.parent().context("runtime")?;
    let root = tools.parent().context("package")?;
    let base = root.join("data/node/base");
    let programs = proof::Programs::open(root)?;
    match args {
        [op] if op=="inventory"=>{
            let seed=Points::open(&base,tools)?;
            ranges::inventory(root,&seed,&programs)?;
        }
        [op,path] if op=="check"=>{Points::open(Path::new(path),tools)?;}
        [op,n] if op=="preview"=>{
            let n=n.parse::<usize>()?;
            ensure!((1..=64).contains(&n),"preview supports 1..64 blocks");
            let p=Points::open(&base,tools)?;
            let (headers,blocks)=fetch(&p.state,&p.kernels,n)?;
            let mut d=ranges::Ledger::open(root)?;
            let mut changes=vec![];
            ranges::record(&mut changes,&blocks);
            let first=d.apply(&changes,n as u64)?;
            d.check(headers.last().context("empty preview")?)?;
            event("preview",json!({"height":BASE+n as u64,"first_changed":first,"spends":blocks.iter().map(|b| b.inputs.len()).sum::<usize>()}));
        }
        [op] if op=="sample"=>{
            let points=Points::open(&base,tools)?;
            fetch(&points.state,&points.kernels,1)?;
        }
        [op,scope] if op=="find"=>discovery::find(scope,None,tools)?,
        [op,scope,out] if op=="receive" && matches!(scope.as_str(),"lan"|"internet"|"local")=>discovery::find(scope,Some(Path::new(out)),tools)?,
        [op,addr,out] if op=="receive" || op=="receive-v1"=>wire::receive(addr.parse()?,Path::new(out),tools,op=="receive-v1")?,
        [op,addr,n,lo,so,lr,sr,ctx] if op=="boundary"=>{
            let cut=boundary::Cut {n:n.parse()?,spans:[(lo.parse()?,so.parse()?),(lr.parse()?,sr.parse()?)]};
            wire::get_boundary(addr.parse()?,cut,&hex::decode(ctx)?)?;
        }
        [op,listen,..] if op=="serve" && args.len()<=3=>{
            let prefix=args.get(2).map(Path::new).unwrap_or(&base);
            let p=Points::open(prefix,tools)?;
            let index=service::adjacent(prefix,&base,tools,&p);
            let _server=wire::start(listen,p,None,None,index)?;
            loop{std::thread::park()}
        }
        [op,dev,dir] if op=="migrate" => {
            ensure!(matches!(dev.as_str(),"cpu"|"cuda"),"device");
            #[cfg(windows)]
            let prover={
                ensure!(cfg!(feature="cuda")== (dev=="cuda"),"device mismatch");
                risc0_zkvm::LocalProver::new("windows")
            };
            #[cfg(target_os="linux")]
            let prover=risc0_zkvm::ExternalProver::new("linux",tools.join(format!("r0vm-{dev}")));
            proof::migrate(tools, &programs, &prover, Path::new(dir))?;
        }
        [op,dev,dir,addr,goal] if op=="run"||op=="once"=>{
            ensure!(matches!(dev.as_str(),"cpu"|"cuda"),"device");
            #[cfg(windows)]
            let prover={
                ensure!(cfg!(feature="cuda")== (dev=="cuda"),"device mismatch");
                risc0_zkvm::LocalProver::new("windows")
            };
            #[cfg(target_os="linux")]
            let prover=risc0_zkvm::ExternalProver::new("linux",tools.join(format!("r0vm-{dev}")));
            return service::run(tools,&programs,&prover,Path::new(dir),addr,goal,op=="once");
        }
        _=>anyhow::bail!("--node check STEM | inventory | sample | preview N | find lan|internet|local | receive ADDRESS|lan|internet|local NEW_DIRECTORY | receive-v1 ADDRESS NEW_DIRECTORY | boundary ADDRESS N LO SO LR SR CONTEXT_HEX | serve ADDRESS [STEM] | run|once cpu|cuda DIRECTORY ADDRESS auto|HEIGHT")
    }
    Ok(())
}

pub(super) fn archive(tip: u64) -> u64 {
    tip.saturating_sub(2880) / 720 * 720
}

#[test]
fn choose_mainnet_archive() {
    assert_eq!(archive(4152980), 4150080);
    assert_eq!(archive(4152959), 4149360);
    assert_eq!(archive(2880), 0);
    assert_eq!(archive(1), 0);
}
