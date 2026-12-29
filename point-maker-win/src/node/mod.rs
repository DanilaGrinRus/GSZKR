// SPDX-License-Identifier: Apache-2.0
//! Mainnet proof node. Its images are deliberately independent of the 0.4.2 examples.
use super::*;
use grin_kernel_core::Kernels;
use std::{fs, sync::Arc};
mod balance;
mod boundary;
mod bridge;
mod bundle;
mod discovery;
#[cfg(all(windows, test))]
mod cutover_tests;
use grin_kernel_verify::{history51, node as m5};
#[path = "../../../M6-rangeproof-proof/Source/verify/src/node.rs"]
mod m6;
mod proof;
pub(super) fn kernel_hint(x: &[u8], into: &mut Vec<u8>) -> Result<()> { proof::hint(x,into) }
mod ranges;
mod rebuild;
mod device;
pub(crate) mod journal;
pub(crate) mod panel;
mod serve;
mod service;
mod state;
mod station;
pub(crate) mod status;
mod transition;
mod wire;
mod unified;
use service::save;

const LIMIT: usize = gszkr_point_file::PART;
const BASE: u64 = CUTOVER;
pub(super) fn cutover_header(tools: &Path, base: &Path) -> Result<Vec<u8>> {
    // A standalone M3 installation may have just the header checkpoint.
    match base.with_extension("gszkr").symlink_metadata() {
        Ok(_) => Ok(Points::open(&base.with_extension("gszkr"), tools)?.headers.clone()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => read(&base.with_extension("gsz"), LIMIT),
        Err(e) => Err(e.into()),
    }
}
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
    fn validate(
        tools: &Path, headers: Vec<u8>, kernels: Vec<u8>, ranges: Vec<u8>, wcn: Vec<u8>,
    ) -> Result<Arc<Self>> {
        ensure!(
            [&headers, &kernels, &ranges, &wcn]
                .iter()
                .all(|v| !v.is_empty() && v.len() <= LIMIT),
            "point length"
        );
        let (state, proof) = History::open(&headers)?;
        let join = data(
            tools.parent().unwrap(),
            "node/cut_header.elf",
            "a69d7f206912041296e473ca8cb9df3b166f7c4d9a6249612e0e9145f6d3c538",
        )?;
        ensure!(
            hex::encode(risc0_binfmt::compute_image_id(&join)?.as_bytes()) == IMAGE,
            "M3 program"
        );
        verify_m4_bytes(tools, &headers, &state)?;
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
    fetch_checked(base,kernel_state(kernels, base.tip())?,count)
}
fn fetch_checked(base:&History,mut s:Kernels,count:usize)->Result<(Vec<Vec<u8>>,Vec<peers::Block>)>{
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
    if args.first().is_some_and(|a|a=="device") {
        let (mut wish,mut rest,mut trial)=(device::Wish::default(),&args[1..],false);
        if let Some(mode)=rest.first().and_then(|w|device::Wish::mode(w)) {wish.mode=mode;rest=&rest[1..];}
        for a in rest {if a=="try" {trial=true} else if a=="lines" {panel::LINES.store(true,std::sync::atomic::Ordering::Relaxed)} else {ensure!(wish.set(a)?,"unknown setting {a}")}}
        return station::show(tools,wish,trial);
    }
    match args {
        [op,dir] if op=="status" => {panel::show(Path::new(dir)); return Ok(());}
        [op,dir,changes @ ..] if op=="settings" => return panel::set(Path::new(dir),changes),
        // Everything else is in DIR/station.conf
        [op,dir] if op=="station" => {
            let o=panel::load(Path::new(dir))?;
            let s=station::Station{tools,wish:o.wish,tested:Default::default(),dir:Path::new(dir),blocks:"@mainnet"};
            return station::run(&s,&o.listen,&o.settings,false);
        }
        _ => {}
    }
    let programs = proof::Programs::open(root)?;
    match args {
        [op,file,dir] if op=="sample-m5" => rebuild::samples(Path::new(file),Path::new(dir))?,
        [op,dir] if op=="sample-m6" => ranges::sample_inputs(root,Path::new(dir))?,
        [op] if op=="inventory"=>{
            let seed=Points::open(&base,tools)?;
            ranges::inventory(root,&seed,&programs)?;
        }
        [op,stem,out] if op=="pack"=>bundle::pack(tools,Path::new(stem),Path::new(out))?,
        [op,file,out] if op=="unpack"=>bundle::unpack(tools,Path::new(file),Path::new(out))?,
        [op,path] if op=="check"=>{
            let p=Path::new(path);
            if let Some(f)=unified::candidate(p)?{
                // With a coin balance or without: the two are proved by different programs.
                match balance::open(tools,&std::fs::read(&f)?){
                    Ok(_)=>event("checked",json!({"balanced":true})),
                    Err(e)=>{
                        unified::Point::open(tools,&unified::Images::load(root)?,&f)
                            .map_err(|u|anyhow::anyhow!("{u:#}; as a balanced point: {e:#}"))?;
                        event("checked",json!({"balanced":false}));
                    }
                }
            }else{Points::open(p,tools)?;}
        }
        [op,n] if op=="preview"=>{
            let n=n.parse::<usize>()?;
            ensure!((1..=64).contains(&n),"preview supports 1..64 blocks");
            let p=Points::open(&base,tools)?;
            let (headers,blocks)=fetch(&p.state,&p.kernels,n)?;
            let mut d=ranges::Ledger::open(&root.join("data/node/rangeproofs.dump"))?;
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
        [op,src] if op=="preflight" => {
            rebuild::run(tools,&programs,Path::new(src),None,false,None)?;
        }
        [op,src,dst,goal,source] if op=="raw-forward" => {
            rebuild::forward(root,Path::new(src),Path::new(dst),goal.parse()?,source)?;
        }
        [op,src,dir] if op=="export-jobs" => {
            fs::create_dir_all(dir)?;
            rebuild::run(tools,&programs,Path::new(src),None,false,Some(Path::new(dir)))?;
        }
        [op,src,dir] if op=="export-balance" => {
            fs::create_dir_all(dir)?;
            balance::export(root,Path::new(src),Path::new(dir))?;
        }
        [op,from,to,rest @ ..] if op=="rehearse-balance" && rest.len()<=1 => {
            balance::rehearse(root,Path::new(from),Path::new(to),rest.first().map(Path::new))?;
        }
        [op,dev,rest @ ..] if (op=="balance" && rest.len()==2) || (op=="balance-extend" && rest.len()==4) => {
            ensure!(matches!(dev.as_str(),"cpu"|"cuda"),"device");
            #[cfg(windows)]
            let prover={
                ensure!(cfg!(feature="cuda")== (dev=="cuda"),"device mismatch");
                risc0_zkvm::LocalProver::new("windows")
            };
            #[cfg(not(windows))]
            let prover=risc0_zkvm::ExternalProver::new("linux",tools.join(format!("r0vm-{dev}")));
            let p:Vec<_>=rest.iter().map(Path::new).collect();
            match p[..] {
                [src,work] => balance::run(tools,src,&prover,work)?,
                [old,next,raw,dir] => balance::extend(tools,&prover,old,next,raw,dir)?,
                _ => unreachable!(),
            }
        }
        [op,dev,previous,source,count,dir,rest @ ..] if op=="extend" && rest.len()<=1 => {
            ensure!(matches!(dev.as_str(),"cpu"|"cuda"),"device");
            #[cfg(windows)]
            let prover={
                ensure!(cfg!(feature="cuda")== (dev=="cuda"),"device mismatch");
                risc0_zkvm::LocalProver::new("windows")
            };
            #[cfg(not(windows))]
            let prover=risc0_zkvm::ExternalProver::new("linux",tools.join(format!("r0vm-{dev}")));
            unified::extend(tools,&programs,&prover,Path::new(previous),source,count.parse()?,Path::new(dir),rest.first().map(Path::new),&root.join("data/node/rangeproofs.dump"))?;
        }
        [op,dev,src,dir] if op=="anchor" || op=="rebuild" || op=="rebuild-split" => {
            ensure!(matches!(dev.as_str(),"cpu"|"cuda"),"device");
            #[cfg(windows)]
            let prover={
                ensure!(cfg!(feature="cuda")== (dev=="cuda"),"device mismatch");
                risc0_zkvm::LocalProver::new("windows")
            };
            #[cfg(not(windows))]
            let prover=risc0_zkvm::ExternalProver::new("linux",tools.join(format!("r0vm-{dev}")));
            if op == "anchor" {
                proof::anchor(tools, &programs, &prover, Path::new(src), Path::new(dir))?;
            } else {
                rebuild::run(tools,&programs,Path::new(src),Some((&prover,Path::new(dir))),op=="rebuild-split",None)?;
            }
        }
        [op,rest @ ..] if op=="station" => {
            let (mut wish,mut rest)=(device::Wish::default(),rest);
            if let Some(mode)=rest.first().and_then(|w|device::Wish::mode(w)) {wish.mode=mode;rest=&rest[1..];}
            let [dir,listen,rest @ ..]=rest else {anyhow::bail!("station [auto|cuda|cpu] DIRECTORY lan|local|ADDRESS:PORT")};
            let (mut blocks,mut once,mut more)=("@mainnet",false,vec![]);
            for a in rest {
                if a=="once" {once=true}
                else if let Some(folder)=a.strip_prefix("blocks=") {blocks=folder}
                else if !wish.set(a)? {more.push(a.clone())}
            }
            let settings=station::Settings::parse(&more)?;
            let s=station::Station{tools,wish,tested:Default::default(),dir:Path::new(dir),blocks};
            return station::run(&s,listen,&settings,once);
        }
        [op,dev,dir,addr,goal] if op=="run"||op=="once"=>{
            ensure!(matches!(dev.as_str(),"cpu"|"cuda"),"device");
            #[cfg(windows)]
            let prover={
                ensure!(cfg!(feature="cuda")== (dev=="cuda"),"device mismatch");
                risc0_zkvm::LocalProver::new("windows")
            };
            #[cfg(not(windows))]
            let prover=risc0_zkvm::ExternalProver::new("linux",tools.join(format!("r0vm-{dev}")));
            return service::run(tools,&programs,&prover,Path::new(dir),addr,goal,op=="once");
        }
        _=>anyhow::bail!("--node check STEM_OR_FILE | extend cpu|cuda PREVIOUS.gszkr BLOCKS_DIR_OR_@mainnet COUNT NEW_DIR [CURRENT.gszkr] | pack STEM NEW.gszkr | unpack FILE.gszkr NEW_DIRECTORY | raw-forward RAW NEW_RAW HEIGHT BLOCKS_DIR_OR_@mainnet | preflight RAW | export-jobs RAW JOBS | export-balance RAW JOBS | balance cpu|cuda RAW WORK | balance-extend cpu|cuda OLD_BALANCED_DIR NEW_POINT_DIR RAW NEW_DIR | rehearse-balance OLD_RAW NEW_RAW [DIR] | rebuild cpu|cuda RAW WORK | anchor cpu|cuda FRESH_INPUTS NEW_DIRECTORY | inventory | sample-m5 KERNEL_DUMP NEW_DIRECTORY | sample-m6 NEW_DIRECTORY | sample | preview N | find lan|internet|local | receive ADDRESS|lan|internet|local NEW_DIRECTORY | receive-v1 ADDRESS NEW_DIRECTORY | boundary ADDRESS N LO SO LR SR CONTEXT_HEX | serve ADDRESS [STEM_OR_FILE] | run|once cpu|cuda DIRECTORY ADDRESS auto|HEIGHT | station [auto|cuda|cpu] DIRECTORY lan|local|ADDRESS:PORT [every=1440] [depth=60] [hours=2-7] [traffic=5000] [card=N] [segment=18..21] [blocks=DIR] [once] | station DIRECTORY | settings DIRECTORY KEY=VALUE... | status DIRECTORY | device [auto|cuda|cpu] [card=N] [segment=18..21] [try]")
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

#[cfg(test)]
mod proof_epoch_tests {
    use super::*;
    #[test]
    fn pre_320_receipts_are_not_accepted() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/node");
        let bytes = |name: &str| fs::read(root.join(name)).unwrap();
        let h = bytes("base.gsz");
        let k = bytes("base.gskpoint");
        let r = bytes("base.gsrpoint");
        let w = bytes("base.gsk51");
        assert!(History::open(&h).is_err());
        assert!(m5::open_point(&k).is_err());
        assert!(m6::open_point(&r).is_err());
        let off = 16 + u32::from_be_bytes(w[8..12].try_into().unwrap()) as usize;
        let old: [u8;32] = w[off+8..off+40].try_into().unwrap();
        assert_ne!(history51::IMAGE, old);
        let old_receipt = succinct::decode(&w[off+492..]).unwrap();
        assert!(old_receipt.verify(old).is_err());
        let mut swapped = h.clone();
        swapped[28..60].copy_from_slice(&hex::decode(IMAGE).unwrap());
        let (state, raw) = History::open(&swapped).unwrap();
        assert_eq!(state.height(),BASE);
        assert!(load_proof(raw,&state.journal(),&bytes("cut_header.elf")).is_err());
        assert!(proof::local_wcn(&state,&w,&k).is_err());
    }
    #[test]
    fn pinned_anchor_and_programs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/node");
        let w = include_bytes!("anchor51.bin");
        assert_eq!(w.len(),488);
        assert_eq!(&w[40..264],include_bytes!("s0.bin"));
        assert!(boundary(num(w,264),&w[272..304],num(w,304)));
        let mut h = b"GRINPT1\0".to_vec();
        h.extend((273u32).to_be_bytes());
        h.extend(b"GRINGP1\0GRINR01\0");
        h.extend(hex::decode(IMAGE).unwrap());
        h.extend(&w[40..152]);
        h.extend(&w[264..376]);
        h.push(0); // format test only, never passed as a valid seal
        h.extend(include_bytes!("anchor-context.bin"));
        let (state, seal) = History::open(&h).unwrap();
        assert_eq!(state.height(),BASE);
        assert!(load_proof(seal,&state.journal(),&fs::read(root.join("cut_header.elf")).unwrap()).is_err());
        for (file,pin) in [
            ("cut_kernel",history51::IMAGE), ("cut_header",hex::decode(IMAGE).unwrap().try_into().unwrap()),
            ("kernel_join",m5::JOIN_IMAGE), ("rangeproof_join",m6::JOIN_IMAGE), ("transition",m6::TRANSITION_IMAGE),
        ] {
            let elf = fs::read(root.join(format!("{file}.elf"))).unwrap();
            assert_eq!(risc0_binfmt::compute_image_id(&elf).unwrap().as_bytes(), &pin);
        }
    }
}
