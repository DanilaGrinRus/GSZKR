// SPDX-License-Identifier: Apache-2.0
use crate::history::{id, num, split, width, History, GEN_HASH};
use anyhow::{bail, ensure, Context, Result};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, Weak,
    },
    thread,
    time::{Duration, Instant},
};
const SEEDS: [&str; 8] = [
    "mainnet-seed.grinnode.live",
    "grincoin.org",
    "main.gri.mw",
    "mainnet.grinffindor.org",
    "main-seed.grin.money",
    "mainnet.grin-coffee.com",
    "main.seed.grin.raubritter.org",
    "mainnet.fountainoffairfortune.it",
];
const PORT: u16 = 3414;
const MAGIC: &[u8] = b"a=";
fn public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    a > 0
        && a < 224
        && !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !matches!(
            (a, b, c),
            (100, 64..=127, _) | (192, 0, 0) | (192, 88, 99) | (198, 18..=19, _)
        )
}
// A seed may resolve to the same IP as another seed. Identify the accepted
// connection by its slot, not its address. Count only successful socket I/O.
#[derive(Default, Debug, Clone, Copy)]
struct Bytes {
    rx: u64,
    tx: u64,
}
struct Connection {
    addr: SocketAddr,
    socket: Weak<TcpStream>,
    counts: mpsc::Receiver<Bytes>,
}
pub struct Download {
    pub headers: Vec<Vec<u8>>,
    pub peer: SocketAddr,
    pub transfer: serde_json::Value,
}
fn traffic(sessions: Vec<Connection>, selected: usize, used: u64) -> serde_json::Value {
    use serde_json::json;
    // Wake all other in-flight reads before taking the final counts. A
    // stalled resolver / connect cannot register after the gate is closed.
    for entry in &sessions {
        if let Some(stream) = entry.socket.upgrade() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
    let end = Instant::now() + Duration::from_secs(2);
    let mut all = Bytes::default();
    let mut accepted = Bytes::default();
    let mut complete = true;
    let mut rows = Vec::new();
    for (index, entry) in sessions.into_iter().enumerate() {
        let Ok(n) = entry
            .counts
            .recv_timeout(end.saturating_duration_since(Instant::now()))
        else {
            complete = false;
            rows.push(json!({"peer":entry.addr.to_string(),"selected":false,"complete":false}));
            continue;
        };
        if index == selected {
            accepted = n;
        }
        all.rx += n.rx;
        all.tx += n.tx;
        rows.push(
            json!({"peer":entry.addr.to_string(), "selected":index==selected, "complete":true,
                         "received_bytes":n.rx,"sent_bytes":n.tx}),
        );
    }
    json!({"scope":"header_fetch","header_bytes":used,
        "received_bytes":accepted.rx,"sent_bytes":accepted.tx,
        "total_bytes":accepted.rx+accepted.tx,"complete":complete,
        "all_received_bytes":all.rx,"all_sent_bytes":all.tx,"all_bytes":all.rx+all.tx,
        "connections":rows})
}
struct Peer {
    sock: Arc<TcpStream>,
    bytes: Bytes,
    end: Instant,
    stopped: Arc<AtomicBool>,
    budget: usize,
}
impl Peer {
    fn send(&mut self, kind: u8, data: &[u8]) -> Result<()> {
        let frame = [MAGIC, &[kind], &(data.len() as u64).to_be_bytes(), data].concat();
        let mut src = &frame[..];
        while !src.is_empty() {
            ensure!(!self.stopped.load(Ordering::Relaxed), "stopped");
            let n = (&*self.sock).write(src)?;
            ensure!(n > 0, "closed peer");
            self.bytes.tx += n as u64;
            src = &src[n..];
        }
        Ok(())
    }
    fn exact(&mut self, mut dst: &mut [u8]) -> Result<()> {
        while !dst.is_empty() {
            ensure!(!self.stopped.load(Ordering::Relaxed), "stopped");
            let left = self
                .end
                .checked_duration_since(Instant::now())
                .context("peer timeout")?;
            self.sock
                .set_read_timeout(Some(left.min(Duration::from_secs(10))))?;
            let got = (&*self.sock).read(dst)?;
            self.bytes.rx += got as u64;
            ensure!(got > 0, "closed peer");
            dst = &mut dst[got..];
        }
        Ok(())
    }
    fn receive(&mut self, kind: u8, state: &History) -> Result<Vec<u8>> {
        for _ in 0..64 {
            let mut h = [0; 11];
            self.exact(&mut h)?;
            let n = num(&h, 3) as usize;
            ensure!(
                &h[..2] == MAGIC
                    && n <= (if kind == 11 {
                        2 * 1024 * 1024
                    } else {
                        512 * 1024
                    })
                    && n <= self.budget,
                "invalid frame"
            );
            self.budget -= n;
            let mut body = vec![0; n];
            self.exact(&mut body)?;
            if h[2] == 3 {
                self.send(
                    4,
                    &[state.work().to_be_bytes(), state.height().to_be_bytes()].concat(),
                )?;
            } else if h[2] == kind {
                return Ok(body);
            }
        }
        bail!("unexpected responses")
    }
    fn handshake(&mut self, ip: Ipv4Addr, state: &History) -> Result<u32> {
        use std::hash::{BuildHasher, Hasher};
        let agent = b"GSZKR Point Maker 0.4.3";
        let nonce = std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish();
        let mut hello = 1000u32.to_be_bytes().to_vec();
        hello.extend(0u32.to_be_bytes());
        hello.extend(nonce.to_be_bytes());
        hello.extend(state.work().to_be_bytes());
        hello.extend([0; 8]);
        hello.extend(ip.octets());
        hello.extend(PORT.to_be_bytes());
        hello.extend((agent.len() as u64).to_be_bytes());
        hello.extend(agent);
        let genesis = hex::decode(GEN_HASH)?;
        hello.extend(&genesis);
        self.sock.set_write_timeout(Some(Duration::from_secs(5)))?;
        self.send(1, &hello)?;
        let shake = self.receive(2, &state)?;
        ensure!(
            (56..=1024).contains(&shake.len()) && shake.ends_with(&genesis),
            "wrong network"
        );
        ensure!(
            u32::from_be_bytes(shake[..4].try_into()?) >= 3,
            "old protocol"
        );
        Ok(u32::from_be_bytes(shake[4..8].try_into()?))
    }
    fn fetch(&mut self, ip: Ipv4Addr, state: History, count: usize) -> Result<Vec<Vec<u8>>> {
        self.handshake(ip, &state)?;
        self.headers(state, count)
    }
    fn headers(&mut self, mut state: History, count: usize) -> Result<Vec<Vec<u8>>> {
        let mut selected = Vec::new();
        while selected.len() < count {
            let mut locator = vec![1];
            locator.extend(id(state.tip()));
            self.send(7, &locator)?;
            let body = self.receive(9, &state)?;
            let mut data = &body[..];
            let n = u16::from_be_bytes(split(&mut data, 2)?.try_into()?);
            ensure!((1..=512).contains(&n), "header count");
            let before = selected.len();
            for _ in 0..n {
                let len = width(data)?;
                let h = split(&mut data, len)?;
                if selected.len() == before && num(h, 2) <= state.height() {
                    continue;
                }
                if selected.len() < count {
                    state.push(h)?;
                    selected.push(h.to_vec());
                }
            }
            ensure!(
                data.is_empty() && selected.len() > before,
                "incomplete range"
            );
        }
        Ok(selected)
    }
}
pub fn fetch(state: &History, count: usize, anchor: Option<&'static str>) -> Result<Download> {
    retry("headers", || fetch_once(state, count, anchor))
}
fn fetch_once(state: &History, count: usize, anchor: Option<&'static str>) -> Result<Download> {
    let sessions = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let end = Instant::now() + Duration::from_secs(60);
    let (send, recv) = mpsc::channel();
    for seed in SEEDS {
        let tx = send.clone();
        let state = state.clone();
        let stop = stop.clone();
        let sessions = sessions.clone();
        thread::spawn(move || {
            let Ok(rows) = (seed, PORT).to_socket_addrs() else {
                return;
            };
            for ip in rows
                .filter_map(|row| match row {
                    SocketAddr::V4(a) if public(*a.ip()) => Some(*a.ip()),
                    _ => None,
                })
                .take(3)
            {
                if stop.load(Ordering::Relaxed) || Instant::now() >= end {
                    return;
                }
                let Ok(sock) =
                    TcpStream::connect_timeout(&(ip, PORT).into(), Duration::from_secs(6))
                else {
                    continue;
                };
                let sock = Arc::new(sock);
                let Ok(addr) = sock.peer_addr() else { continue };
                let (done, counts) = mpsc::channel();
                let slot = {
                    let mut list = sessions.lock().unwrap();
                    if stop.load(Ordering::Relaxed) || Instant::now() >= end {
                        return;
                    }
                    list.push(Connection {
                        addr,
                        socket: Arc::downgrade(&sock),
                        counts,
                    });
                    list.len() - 1
                };
                let mut peer = Peer {
                    sock,
                    bytes: Bytes::default(),
                    end,
                    stopped: stop.clone(),
                    budget: 2 * 1024 * 1024,
                };
                let response = peer.fetch(ip, state.clone(), count);
                let _ = done.send(peer.bytes);
                drop(peer);
                if let Ok(v) = response {
                    if let Some(pin) = anchor {
                        if hex::encode(id(v.last().unwrap())) != pin {
                            continue;
                        }
                    }
                    let _ = tx.send((slot, addr, v));
                    return;
                }
            }
        });
    }
    drop(send);
    let result = recv.recv_timeout(end.saturating_duration_since(Instant::now()));
    let sessions = {
        let mut list = sessions.lock().unwrap();
        stop.store(true, Ordering::Relaxed);
        std::mem::take(&mut *list)
    };
    let (selected, peer, headers) =
        result.context("no peers supplied a linked Mainnet range within the time limit")?;
    let used = headers.iter().map(|h| h.len() as u64).sum();
    Ok(Download {
        headers,
        peer,
        transfer: traffic(sessions, selected, used),
    })
}

type Contact = (Ipv4Addr, Peer, u32, u64);
/// Something for the next question, dropped by itself when none comes.
struct Kept<T>(Mutex<Option<(Instant, T)>>);
impl<T: Send> Kept<T> {
    const fn new() -> Self {
        Self(Mutex::new(None))
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<(Instant, T)>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn put(&'static self, value: T, life: Duration) {
        let since = Instant::now();
        let old = self.lock().replace((since, value));
        drop(old);
        thread::spawn(move || {
            thread::sleep(life);
            let mut kept = self.lock();
            let gone = if kept.as_ref().is_some_and(|(s, _)| *s == since) { kept.take() } else { None };
            drop(kept);
            drop(gone);
        });
    }
    fn take(&self) -> Option<T> {
        self.lock().take().map(|(_, v)| v)
    }
}
/// Connections that the next question may use. A peer that has just been left
/// refuses a new connection for some 20 seconds, so one set serves the height,
/// the headers and the blocks of a step. They must not stay open longer: a peer
/// refuses a second connection for as long as it has the first.
static OPEN: Kept<Vec<Contact>> = Kept::new();
fn keep_open(peers: Vec<Contact>) {
    OPEN.put(peers, Duration::from_secs(8));
}
fn still_open() -> Vec<Contact> {
    OPEN.take().unwrap_or_default()
}
/// `node_tip` that leaves its connections open for `headers` and `bodies`.
pub fn tip_and_stay() -> Result<u64> {
    retry("tip", || {
        let rx = contacts(&History::genesis()?);
        let mut peers = vec![];
        let mut end = Instant::now() + Duration::from_secs(12);
        while let Ok(p) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            peers.push(p);
            if peers.len() == 3 {
                end = end.min(Instant::now() + Duration::from_secs(2));
            }
        }
        let heights: Vec<(Ipv4Addr, u64)> = peers.iter().map(|p| (p.0, p.3)).collect();
        let height = agreed(&heights, is_own)?;
        let samples: Vec<u64> = heights.iter().map(|h| h.1).collect();
        super::event("tip", serde_json::json!({"height":height,"peers":samples.len(),"own_node":heights.iter().any(|h| is_own(h.0)),"samples":samples}));
        keep_open(peers);
        Ok(height)
    })
}
/// `count` headers after `state` from a connection that is open, else from new ones.
pub fn headers(state: &History, count: usize) -> Result<Vec<Vec<u8>>> {
    let mut peers = still_open();
    if peers.is_empty() {
        peers = contacts(state).into_iter().take(ENOUGH).collect();
    }
    let mut found = None;
    while let Some((ip, mut p, caps, tip)) = peers.pop() {
        p.end = Instant::now() + Duration::from_secs(12);
        p.budget = 4 * 1024 * 1024;
        if tip >= state.height() + count as u64 {
            if let Ok(hs) = p.headers(state.clone(), count) {
                peers.push((ip, p, caps, tip));
                found = Some(hs);
                break;
            }
        }
    }
    keep_open(peers);
    match found {
        Some(hs) => Ok(hs),
        None => Ok(fetch(state, count, None)?.headers),
    }
}

/// The full node of whoever runs this program. Its blocks are checked like those
/// of any other peer, but it needs no two others beside it.
static OWN: Mutex<Option<SocketAddrV4>> = Mutex::new(None);
pub fn own_node(at: Option<SocketAddrV4>) {
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = at;
}
fn is_own(ip: Ipv4Addr) -> bool {
    OWN.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|own| *own.ip() == ip)
}
/// Other peers are asked for only by the first contacts, and only so many are tried.
const ASKED: usize = 2;
const MORE: usize = 16;
/// With that many contacts nobody else is called.
const ENOUGH: usize = 6;

/// The answer to `GetPeerAddrs`. Whoever sends it chooses the addresses, so only
/// public ones with the port of Mainnet are kept: this program calls nobody else.
fn addresses(body: &[u8]) -> Result<Vec<Ipv4Addr>> {
    let mut rem = body;
    let n = u32::from_be_bytes(split(&mut rem, 4)?.try_into()?);
    ensure!(n <= 256, "address count");
    let mut out = vec![];
    for _ in 0..n {
        let v4 = split(&mut rem, 1)?[0] == 0;
        let ip = split(&mut rem, if v4 { 4 } else { 16 })?;
        let port = u16::from_be_bytes(split(&mut rem, 2)?.try_into()?);
        if v4 && port == PORT {
            let ip = Ipv4Addr::new(ip[0], ip[1], ip[2], ip[3]);
            if public(ip) && !out.contains(&ip) {
                out.push(ip);
            }
        }
    }
    ensure!(rem.is_empty(), "trailing addresses");
    Ok(out)
}
struct Search {
    state: History,
    end: Instant,
    found: AtomicUsize,
    asked: AtomicUsize,
    more: AtomicUsize,
    seen: Mutex<std::collections::HashSet<Ipv4Addr>>,
}
impl Search {
    /// Connects, and with `ask` learns other addresses on the way. A node that is
    /// still loading the chain has no height to offer, but it does know peers.
    fn dial(self: &Arc<Self>, to: SocketAddrV4, tx: &mpsc::Sender<Contact>, own: bool) -> Result<()> {
        let left = self.end.checked_duration_since(Instant::now()).context("search is over")?;
        let sock = Arc::new(TcpStream::connect_timeout(&to.into(), left.min(Duration::from_secs(4)))?);
        let mut peer = Peer {
            sock,
            bytes: Bytes::default(),
            end: self.end,
            stopped: Arc::new(AtomicBool::new(false)),
            budget: 1024 * 1024,
        };
        let state = &self.state;
        let caps = peer.handshake(*to.ip(), state)?;
        if own || self.asked.fetch_add(1, Ordering::SeqCst) < ASKED {
            // Whoever does not answer that is still a peer.
            peer.end = self.end.min(Instant::now() + Duration::from_secs(3));
            peer.send(5, &0u32.to_be_bytes())?;
            for ip in peer.receive(6, state).and_then(|b| addresses(&b)).unwrap_or_default() {
                self.call(ip, tx);
            }
            peer.end = self.end;
        }
        peer.send(3, &[state.work().to_be_bytes(), state.height().to_be_bytes()].concat())?;
        let pong = peer.receive(4, state)?;
        ensure!(pong.len() == 16 && num(&pong, 0) > 0, "pong");
        let tip = num(&pong, 8);
        ensure!(tip >= 5100 && tip <= i64::MAX as u64, "tip");
        self.found.fetch_add(1, Ordering::SeqCst);
        let _ = tx.send((*to.ip(), peer, caps, tip));
        Ok(())
    }
    /// Tries an address somebody has named, in the background.
    fn call(self: &Arc<Self>, ip: Ipv4Addr, tx: &mpsc::Sender<Contact>) {
        if !self.seen.lock().unwrap().insert(ip) || self.more.fetch_add(1, Ordering::SeqCst) >= MORE {
            return;
        }
        let (search, tx) = (self.clone(), tx.clone());
        thread::spawn(move || {
            if search.found.load(Ordering::SeqCst) < ENOUGH {
                let _ = search.dial(SocketAddrV4::new(ip, PORT), &tx, false);
            }
        });
    }
}
// Advisory heights only. Never use a peer's reported height as proof.
//
// A Grin node closes a second connection from an address it already knows. A full
// node on this computer, or behind the same router, holds the well-known peers,
// so the station has to learn others: from that node or from whoever answers.
fn contacts(state: &History) -> mpsc::Receiver<Contact> {
    let own = *OWN.lock().unwrap_or_else(|e| e.into_inner());
    search(state, own, &SEEDS)
}
fn search(state: &History, own: Option<SocketAddrV4>, seeds: &'static [&'static str]) -> mpsc::Receiver<Contact> {
    let (tx, rx) = mpsc::channel();
    let search = Arc::new(Search {
        state: state.clone(),
        end: Instant::now() + Duration::from_secs(12),
        found: AtomicUsize::new(0),
        asked: AtomicUsize::new(0),
        more: AtomicUsize::new(0),
        seen: Mutex::default(),
    });
    if let Some(own) = own {
        let (search, tx) = (search.clone(), tx.clone());
        thread::spawn(move || {
            let _ = search.dial(own, &tx, true);
        });
    }
    for seed in seeds {
        let (search, tx) = (search.clone(), tx.clone());
        thread::spawn(move || {
            let Ok(rows) = (*seed, PORT).to_socket_addrs() else {
                return;
            };
            for addr in rows.take(4) {
                let SocketAddr::V4(a) = addr else { continue };
                if !public(*a.ip()) || !search.seen.lock().unwrap().insert(*a.ip()) {
                    continue;
                }
                if Instant::now() >= search.end {
                    return;
                }
                let _ = search.dial(a, &tx, false);
            }
        });
    }
    rx
}
/// The height most peers name. Three strangers have to agree. Without them the
/// own node is enough: a wrong height only makes the station wait.
fn agreed(peers: &[(Ipv4Addr, u64)], own: impl Fn(Ipv4Addr) -> bool) -> Result<u64> {
    let strangers: Vec<u64> = peers.iter().filter(|p| !own(p.0)).map(|p| p.1).collect();
    match peers.iter().find(|p| own(p.0)) {
        Some(p) if strangers.len() < 3 => Ok(p.1),
        _ => median(strangers),
    }
}
fn median(mut heights: Vec<u64>) -> Result<u64> {
    ensure!(heights.len() >= 3, "need three Mainnet peers");
    heights.sort_unstable();
    let mid = heights[heights.len() / 2];
    let close = heights.iter().filter(|h| h.abs_diff(mid) <= 3).count();
    ensure!(
        close >= 3 && close * 2 > heights.len(),
        "Mainnet heights disagree"
    );
    Ok(mid)
}
// Inbound peers can remain registered until Grin's next peer cleanup
// (up to 20 s). Allow one delayed retry, never a tight reconnect loop.
fn retry<T>(operation: &str, mut request: impl FnMut() -> Result<T>) -> Result<T> {
    let start = Instant::now();
    match request() {
        Err(_) if start.elapsed() < Duration::from_secs(22) => {
            super::event(
                "retry",
                serde_json::json!({"operation":operation,"seconds":22}),
            );
            thread::sleep(Duration::from_secs(22));
            request()
        }
        result => result,
    }
}
pub fn tip() -> Result<u64> {
    retry("tip", || read_tip(false))
}
pub fn node_tip() -> Result<u64> {
    retry("tip", || read_tip(true))
}
fn read_tip(node: bool) -> Result<u64> {
    let rx = contacts(&History::genesis()?);
    let mut heights = vec![];
    let mut end = Instant::now() + Duration::from_secs(12);
    while let Ok((_, _, _, h)) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        heights.push(h);
        if heights.len() == 3 {
            end = end.min(Instant::now() + Duration::from_secs(2));
        }
    }
    let height = median(heights.clone())?;
    super::event(
        "tip",
        serde_json::json!({"height":height,"target":if node {crate::node::archive(height)} else {height.saturating_sub(5100)},"peers":heights.len(),"samples":heights}),
    );
    Ok(height)
}

// Protocol v3+ strips input features and omits unused kernel fields.
// Restore the fixed serialization used for the kernel MMR.
pub struct Block {
    pub kernels: Vec<u8>,
    pub inputs: Vec<[u8; 33]>,
    // Canonical M6 unspent records (tag, features, commitment, proof).
    pub outputs: Vec<Vec<u8>>,
}
pub(super) fn decode(body: &[u8], header: &[u8]) -> Result<Block> {
    let mut rem = body;
    ensure!(split(&mut rem, header.len())? == header, "wrong block");
    let counts = split(&mut rem, 24)?;
    let (ins, outs, ks) = (num(counts, 0), num(counts, 8), num(counts, 16));
    ensure!(
        ins <= 40000
            && outs <= 40000
            && (1..=40000).contains(&ks)
            && ins + 21 * outs + 3 * ks <= 40000,
        "body weight"
    );
    let inputs = split(&mut rem, ins as usize * 33)?
        .chunks_exact(33)
        .map(|c| c.try_into().unwrap())
        .collect();
    let mut outputs = Vec::new();
    for _ in 0..outs {
        let mut item = vec![0];
        item.extend(split(&mut rem, 34)?);
        let len = num(split(&mut rem, 8)?, 0);
        ensure!(len <= 5134, "output proof size");
        item.extend(split(&mut rem, len as usize)?);
        outputs.push(item);
    }
    let mut raw = Vec::new();
    for _ in 0..ks {
        let mut k = [0u8; 114];
        k[0] = split(&mut rem, 1)?[0];
        if k[0] != 1 {
            k[1..9].copy_from_slice(split(&mut rem, 8)?);
        }
        match k[0] {
            0 | 1 => (),
            2 => k[9..17].copy_from_slice(split(&mut rem, 8)?),
            3 => k[15..17].copy_from_slice(split(&mut rem, 2)?),
            _ => bail!("kernel features"),
        }
        k[17..].copy_from_slice(split(&mut rem, 97)?);
        raw.extend(k);
    }
    ensure!(rem.is_empty(), "trailing block data");
    Ok(Block {
        kernels: raw,
        inputs,
        outputs,
    })
}

pub struct Archive<'a> {
    state: &'a History,
    peers: mpsc::Receiver<(Ipv4Addr, Peer, u32, u64)>,
    current: Option<Peer>,
}
impl<'a> Archive<'a> {
    pub fn new(state: &'a History) -> Self {
        Self {
            state,
            peers: contacts(state),
            current: None,
        }
    }
    pub fn kernels(&mut self, h: &[u8], accept: impl Fn(&[u8]) -> Result<()>) -> Result<Vec<u8>> {
        Ok(self.block(h, |b| accept(&b.kernels))?.kernels)
    }
    pub fn block(&mut self, h: &[u8], accept: impl Fn(&Block) -> Result<()>) -> Result<Block> {
        let mut next = false;
        retry("archive", || {
            if next {
                *self = Self::new(self.state);
            }
            next = true;
            self.download(h, &accept)
        })
    }
    fn download(&mut self, h: &[u8], accept: impl Fn(&Block) -> Result<()>) -> Result<Block> {
        let height = num(h, 2);
        let end = Instant::now() + Duration::from_secs(45);
        loop {
            let mut p = if let Some(p) = self.current.take() {
                p
            } else {
                let (_, p, caps, tip) = self
                    .peers
                    .recv_timeout(end.saturating_duration_since(Instant::now()))
                    .with_context(|| {
                        format!("no archive peer supplied verified kernels for block {height}")
                    })?;
                if tip < height || (caps & 32 == 0 && tip - height > 9_000) {
                    continue;
                }
                p
            };
            let peer = p.sock.peer_addr()?.to_string();
            p.end = end.min(Instant::now() + Duration::from_secs(14));
            p.budget = 3 * 1024 * 1024;
            let before = p.bytes;
            let mut request = || -> Result<Block> {
                p.send(10, &id(h))?;
                let raw = decode(&p.receive(11, self.state)?, h)?;
                accept(&raw)?;
                Ok(raw)
            };
            let result = request();
            super::event(
                "archive",
                serde_json::json!({"height":height,"peer":peer,"accepted":result.is_ok(),
                "received_bytes":p.bytes.rx-before.rx,"sent_bytes":p.bytes.tx-before.tx}),
            );
            if let Ok(raw) = result {
                self.current = Some(p);
                return Ok(raw);
            }
            if Instant::now() >= end {
                bail!("archive timeout at {height}")
            }
        }
    }
}

/// Requests one peer may have open. An answer takes most of a second, whatever its size.
const WINDOW: usize = 8;
/// A Grin node bans a peer that sends more than 500 messages a minute.
const SPACING: Duration = Duration::from_millis(160);
/// Without any answer for that long a peer is left alone.
const SILENCE: Duration = Duration::from_secs(12);

/// Bodies of `headers` from all peers at once, in any order. `keep` gets the
/// ones `accept` lets through. Returns the places nobody has filled.
pub fn bodies(
    state: &History,
    headers: &[Vec<u8>],
    mut wanted: Vec<usize>,
    accept: impl Fn(usize, &Block) -> Result<()> + Sync,
    keep: impl Fn(usize, Block) + Sync,
) -> Vec<usize> {
    wanted.reverse();
    let left = AtomicUsize::new(wanted.len());
    let work = Mutex::new(wanted);
    let good = Mutex::new(vec![]);
    for round in 0..4 {
        if left.load(Ordering::SeqCst) == 0 {
            break;
        }
        if round > 0 {
            // A peer forgets a closed connection only after some 20 seconds.
            thread::sleep(Duration::from_secs(22));
        }
        thread::scope(|scope| {
            let known = if round == 0 { still_open() } else { vec![] };
            let peers: Box<dyn Iterator<Item = Contact>> = if known.is_empty() {
                Box::new(contacts(state).into_iter())
            } else {
                Box::new(known.into_iter())
            };
            for (ip, mut p, caps, tip) in peers {
                let (work, left, accept, keep, good) = (&work, &left, &accept, &keep, &good);
                scope.spawn(move || {
                    let serves = |i: usize| {
                        let height = num(&headers[i], 2);
                        tip >= height && (caps & 32 != 0 || tip - height <= 9_000)
                    };
                    let mut open: Vec<usize> = vec![];
                    let (mut sent, mut heard) = (Instant::now() - SPACING, Instant::now());
                    let end = (|| -> Result<()> {
                        while left.load(Ordering::SeqCst) > 0 {
                            if open.len() < WINDOW && sent.elapsed() >= SPACING {
                                let next = {
                                    let mut list = work.lock().unwrap();
                                    list.iter().rposition(|&i| serves(i)).map(|at| list.remove(at))
                                };
                                if let Some(i) = next {
                                    if open.is_empty() {
                                        heard = Instant::now();
                                    }
                                    open.push(i);
                                    p.end = Instant::now() + SILENCE;
                                    p.send(10, &id(&headers[i]))?;
                                    sent = Instant::now();
                                    continue;
                                }
                            }
                            if open.is_empty() {
                                // Another peer may still give a block back.
                                thread::sleep(Duration::from_millis(50));
                                continue;
                            }
                            // Look for an answer, but not longer than until the next request.
                            let wait = if open.len() < WINDOW { SPACING } else { SILENCE };
                            p.sock.set_read_timeout(Some(wait.max(Duration::from_millis(20))))?;
                            match p.sock.peek(&mut [0; 1]) {
                                Ok(0) => bail!("closed peer"),
                                Ok(_) => {}
                                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                                    ensure!(heard.elapsed() < SILENCE, "silent peer");
                                    continue;
                                }
                                Err(e) => return Err(e.into()),
                            }
                            p.end = Instant::now() + SILENCE;
                            p.budget = 3 * 1024 * 1024;
                            let body = p.receive(11, state)?;
                            heard = Instant::now();
                            let at = open
                                .iter()
                                .position(|&i| body.starts_with(&headers[i]))
                                .context("a block that was not asked for")?;
                            let i = open[at];
                            let b = decode(&body, &headers[i])?;
                            accept(i, &b)?;
                            open.swap_remove(at);
                            keep(i, b);
                            left.fetch_sub(1, Ordering::SeqCst);
                        }
                        Ok(())
                    })();
                    // Whatever this peer still owes goes to the others.
                    work.lock().unwrap().extend(open.iter());
                    if end.is_ok() && open.is_empty() {
                        good.lock().unwrap().push((ip, p, caps, tip));
                    }
                });
            }
        });
    }
    keep_open(good.into_inner().unwrap());
    work.into_inner().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A node on this computer: answers as Grin does, with the height it is told.
    fn node(height: u64, addresses: Vec<u8>) -> (SocketAddrV4, mpsc::Receiver<Vec<u8>>) {
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let SocketAddr::V4(at) = door.local_addr().unwrap() else { unreachable!() };
        let (tx, asked) = mpsc::channel();
        thread::spawn(move || {
            let mut s = door.accept().unwrap().0;
            let mut kinds = vec![];
            let mut head = [0; 11];
            while s.read_exact(&mut head).is_ok() {
                let mut body = vec![0; num(&head, 3) as usize];
                s.read_exact(&mut body).unwrap();
                kinds.push(head[2]);
                let (kind, body) = match head[2] {
                    1 => {
                        let mut shake = 1000u32.to_be_bytes().to_vec();
                        shake.extend([0; 40]);
                        shake.extend(hex::decode(GEN_HASH).unwrap());
                        (2, shake)
                    }
                    3 => (4, [9u64.to_be_bytes(), height.to_be_bytes()].concat()),
                    5 => (6, addresses.clone()),
                    _ => continue,
                };
                s.write_all(&[MAGIC, &[kind], &(body.len() as u64).to_be_bytes(), &body].concat()).unwrap();
            }
            let _ = tx.send(kinds);
        });
        (at, asked)
    }
    fn listed(rows: &[([u8; 4], u16)]) -> Vec<u8> {
        let mut out = (rows.len() as u32).to_be_bytes().to_vec();
        for (ip, port) in rows {
            out.push(0);
            out.extend(ip);
            out.extend(port.to_be_bytes());
        }
        out
    }
    #[test]
    fn the_own_node_is_enough_and_is_asked_for_others() {
        let state = History::genesis().unwrap();
        // It names itself and a private address: nobody there is called.
        let (at, asked) = node(4_170_000, listed(&[([127, 0, 0, 1], 3414), ([192, 168, 1, 1], 3414)]));
        let begin = Instant::now();
        let all: Vec<_> = search(&state, Some(at), &[]).into_iter().collect();
        assert_eq!(all.iter().map(|p| (p.0, p.3)).collect::<Vec<_>>(), [(Ipv4Addr::LOCALHOST, 4_170_000)]);
        assert!(begin.elapsed() < Duration::from_secs(3));
        drop(all);
        assert_eq!(asked.recv().unwrap(), [1, 5, 3]);
        // A node that is still loading has no height to offer.
        let (at, _) = node(0, listed(&[]));
        assert_eq!(search(&state, Some(at), &[]).into_iter().count(), 0);
        // Nobody listens there: the search ends at once.
        let free = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1);
        assert_eq!(search(&state, Some(free), &[]).into_iter().count(), 0);
    }
    #[test]
    fn a_stranger_cannot_choose_whom_this_program_calls() {
        let good = [([1, 2, 3, 4], 3414), ([1, 2, 3, 4], 3414), ([5, 6, 7, 8], 3414)];
        assert_eq!(addresses(&listed(&good)).unwrap(), [Ipv4Addr::new(1, 2, 3, 4), Ipv4Addr::new(5, 6, 7, 8)]);
        for (ip, port) in [([1, 2, 3, 4], 80), ([1, 2, 3, 4], 13414), ([127, 0, 0, 1], 3414), ([10, 0, 0, 1], 3414), ([192, 168, 0, 1], 3414), ([169, 254, 1, 1], 3414), ([224, 0, 0, 1], 3414), ([0, 0, 0, 0], 3414)] {
            assert!(addresses(&listed(&[(ip, port)])).unwrap().is_empty(), "{ip:?}:{port}");
        }
        let mut six = 1u32.to_be_bytes().to_vec();
        six.push(1);
        six.extend([0x20; 16]);
        six.extend(3414u16.to_be_bytes());
        assert!(addresses(&six).unwrap().is_empty());
        let row = listed(&good);
        assert!(addresses(&row[..row.len() - 1]).is_err() && addresses(&[&row[..], &[0]].concat()).is_err());
        assert!(addresses(&257u32.to_be_bytes()).is_err() && addresses(&[]).is_err());
    }
    #[test]
    fn three_strangers_or_the_own_node_decide_the_height() {
        let ip = |n| Ipv4Addr::new(1, 1, 1, n);
        let own = |a: Ipv4Addr| a == ip(9);
        assert!(agreed(&[(ip(1), 70), (ip(2), 70)], own).is_err());
        assert_eq!(agreed(&[(ip(1), 70), (ip(2), 71), (ip(3), 70)], own).unwrap(), 70);
        assert_eq!(agreed(&[(ip(9), 65)], own).unwrap(), 65);
        assert_eq!(agreed(&[(ip(1), 90), (ip(9), 65), (ip(2), 91)], own).unwrap(), 65);
        // An own node that lags does not hold the others back.
        assert_eq!(agreed(&[(ip(1), 90), (ip(9), 65), (ip(2), 91), (ip(3), 90)], own).unwrap(), 90);
        assert!(agreed(&[], own).is_err());
    }
    #[test]
    fn connections_are_closed_when_no_question_follows() {
        static KEPT: Kept<TcpStream> = Kept::new();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let link = || {
            let ours = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let theirs = listener.accept().unwrap().0;
            theirs.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
            (ours, theirs)
        };
        let closed = |s: &mut TcpStream| matches!(s.read(&mut [0; 1]), Ok(0));
        let (ours, mut theirs) = link();
        KEPT.put(ours, Duration::from_millis(100));
        assert!(closed(&mut theirs), "the peer sees the end");
        assert!(KEPT.take().is_none());
        // One that was taken in time, and one that came after it, live on.
        let ((a, mut a2), (b, mut b2)) = (link(), link());
        KEPT.put(a, Duration::from_millis(100));
        let a = KEPT.take().unwrap();
        KEPT.put(b, Duration::from_secs(60));
        assert!(!closed(&mut a2) && !closed(&mut b2));
        drop((a, KEPT.take()));
        assert!(closed(&mut a2) && closed(&mut b2));
    }
    #[test]
    fn peer_agreement_and_frames() {
        assert!(median(vec![100, 100]).is_err());
        assert!(median(vec![100, 102, 109]).is_err());
        assert_eq!(median(vec![104, 102, 103, 999]).unwrap(), 104);
        let mut frame = vec![0; 24];
        frame[23] = 1;
        frame.push(1);
        frame.extend([0; 97]);
        assert_eq!(decode(&frame, &[]).unwrap().kernels.len(), 114);
        frame.push(0);
        assert!(decode(&frame, &[]).is_err());
        frame[0] = 255;
        assert!(decode(&frame, &[]).is_err());
    }
    #[test]
    #[ignore = "requires public Grin archive peers and GSZKR_HEADER_VECTOR"]
    fn mainnet_archive_samples() -> Result<()> {
        crate::START.get_or_init(Instant::now);
        let bytes = std::fs::read(std::env::var("GSZKR_HEADER_VECTOR")?)?;
        let mut data = &bytes[..];
        let mut state = History::genesis()?;
        for i in 0..=1449 {
            let h = crate::history::framed(&mut data)?;
            if i == 257 || i == 1449 {
                let raw = Archive::new(&state).kernels(&h, |raw| {
                    let n = i + raw.len() as u64 / 114;
                    ensure!(
                        num(&h, 218) == 2 * n - u64::from(n.count_ones()),
                        "MMR size"
                    );
                    for k in raw.chunks_exact(114) {
                        ensure!(grin_kernel_core::verified_excess(k).is_some(), "signature");
                    }
                    Ok(())
                })?;
                assert_eq!(raw.len() == 114, i == 257);
                println!("Mainnet {i} verified {} signatures", raw.len() / 114);
            }
            if i != 0 {
                state.push(&h)?;
            }
        }
        Ok(())
    }
    #[test]
    fn counts_framing_and_partial_reads() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (sock, _) = listener.accept().unwrap();
        let mut p = Peer {
            sock: Arc::new(sock),
            bytes: Bytes::default(),
            end: Instant::now() + Duration::from_secs(3),
            stopped: Arc::new(AtomicBool::new(false)),
            budget: 1024,
        };
        p.send(7, &[1; 33]).unwrap();
        let mut buf = [0; 44];
        client.read_exact(&mut buf).unwrap();
        assert_eq!(p.bytes.tx, 44);
        client
            .write_all(&[b'a', b'=', 9, 0, 0, 0, 0, 0, 0, 0, 7, 1, 2])
            .unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        assert!(p.exact(&mut [0; 18]).is_err());
        assert_eq!(p.bytes.rx, 13);
    }
    #[test]
    fn duplicate_addresses_and_incomplete_sessions() {
        let make = |n: Option<Bytes>| {
            let (tx, counts) = mpsc::channel();
            if let Some(n) = n {
                tx.send(n).unwrap();
            }
            Connection {
                addr: "127.0.0.1:3414".parse().unwrap(),
                socket: Weak::new(),
                counts,
            }
        };
        let other = Some(Bytes { rx: 9, tx: 6 });
        let chosen = Some(Bytes { rx: 300, tx: 7 });
        let v = traffic(vec![make(other), make(chosen)], 1, 200);
        assert_eq!(v["total_bytes"], 307);
        assert_eq!(v["all_bytes"], 322);
        assert_eq!(v["complete"], true);
        assert_eq!(v["connections"][0]["selected"], false);
        assert_eq!(v["connections"][1]["selected"], true);
        let partial = traffic(vec![make(chosen), make(None)], 0, 200);
        assert_eq!(partial["complete"], false);
        assert_eq!(partial["all_bytes"], 307);
    }
}
