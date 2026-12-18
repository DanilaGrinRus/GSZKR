// SPDX-License-Identifier: Apache-2.0
//! Mainnet proof sources. Announcements are hints, never chain state.
//! An application-level hello must succeed before an address is shown.
//! Only an explicit receive may save an independently verified generation.
use super::*;
use futures_lite::{future::block_on, StreamExt};
use rand::{rngs::OsRng, RngCore};
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use std::{
    collections::HashMap,
    io::BufRead,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    sync::{
        mpsc::{self, SyncSender},
        Mutex,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) const PORT: u16 = 19451;
pub(super) const HELLO: u8 = 0x45;
const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 194, 51);
const UDP: u16 = 19452;
const MAGIC: &[u8] = b"GSZKR\x01\x01\x03";
const ROOM: &[u8] = b"GSZKR/Grin-Mainnet/proof-node/cut-4149868/v2/tcp/19451";
const MAX: usize = 48;

pub(super) fn instance() -> [u8; 16] {
    static ID: OnceLock<[u8; 16]> = OnceLock::new();
    *ID.get_or_init(|| {
        let mut bytes = [0; 16];
        OsRng.fill_bytes(&mut bytes);
        bytes
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Peer {
    pub addr: SocketAddr,
    pub height: u64,
    pub legacy: u64,
    pub work: u64,
    pub pair: [u8; 32],
}
fn public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !ip.is_private()
        && !ip.is_link_local()
        && !ip.is_loopback()
        && !ip.is_documentation()
        && a != 0
        && a < 224
        && !(a == 100 && (64..128).contains(&b))
        && !(a == 198 && (18..=19).contains(&b))
        && !(a == 192 && (b == 0 && c == 0 || b == 88 && c == 99))
}
fn key() -> mainline::Id {
    let id: [u8; 20] = Sha256::digest(ROOM)[..20].try_into().unwrap();
    id.into()
}
fn beacon(id: [u8; 16]) -> Vec<u8> {
    [MAGIC, &id, &Sha256::digest(ROOM)[..20]].concat()
}
fn lan_candidate(
    packet: &[u8],
    src: SocketAddr,
    local: Ipv4Addr,
    me: [u8; 16],
) -> Option<SocketAddr> {
    let expected = beacon(me);
    if packet.len() != expected.len()
        || packet[..8] != *MAGIC
        || packet[8..24] == me
        || packet[24..] != expected[24..]
        || !wire::same_lan(SocketAddr::from((local, PORT)), src)
    {
        return None;
    }
    let SocketAddr::V4(v4) = src else { return None };
    if matches!(v4.ip().octets()[3], 0 | 255) {
        return None;
    }
    Some(SocketAddr::from((*v4.ip(), PORT)))
}

fn multicast(ip: Ipv4Addr, port: u16) -> Result<(UdpSocket, UdpSocket)> {
    let rx = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    rx.set_reuse_address(true)?;
    rx.bind(&SockAddr::from(SocketAddrV4::new(
        Ipv4Addr::UNSPECIFIED,
        port,
    )))?;
    let rx: UdpSocket = rx.into();
    rx.join_multicast_v4(&GROUP, &ip)?;
    rx.set_read_timeout(Some(Duration::from_millis(500)))?;
    let tx = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    tx.bind(&SockAddr::from(SocketAddrV4::new(ip, 0)))?;
    tx.set_multicast_if_v4(&ip)?;
    let tx: UdpSocket = tx.into();
    tx.set_multicast_ttl_v4(if ip.is_loopback() { 0 } else { 1 })?;
    tx.set_multicast_loop_v4(true)?;
    Ok((rx, tx))
}
fn lan(ip: Ipv4Addr, announce: bool, peers: &SyncSender<SocketAddr>) -> Result<()> {
    let (rx, tx) = multicast(ip, UDP)?;
    let data = beacon(instance());
    let mut packet = [0; 128];
    let mut next = Instant::now();
    let mut count = 0;
    loop {
        if Instant::now() >= next {
            if announce {
                tx.send_to(&data, (GROUP, UDP))?;
            }
            count = 0;
            next = Instant::now() + Duration::from_secs(8);
        }
        match rx.recv_from(&mut packet) {
            Ok((n, src)) => {
                count += 1;
                if count > 256 {
                    thread::sleep(Duration::from_millis(80));
                    continue;
                }
                if let Some(addr) = lan_candidate(&packet[..n], src, ip, instance()) {
                    let _ = peers.try_send(addr);
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) => {}
            Err(e) => return Err(e.into()),
        }
    }
}
fn lookup(dht: &mainline::async_dht::AsyncDht, mut consider: impl FnMut(SocketAddrV4)) {
    block_on(async {
        let mut answers = dht.get_peers(key()).take(64);
        let mut remaining = 512usize;
        while let Some(addrs) = answers.next().await {
            for addr in addrs {
                if remaining == 0 {
                    return;
                }
                remaining -= 1;
                if addr.port() == PORT {
                    consider(addr);
                }
            }
        }
    });
}
fn internet(announce: bool, peers: &SyncSender<SocketAddr>) -> Result<()> {
    let dht = mainline::Dht::client()?.as_async();
    ensure!(block_on(dht.bootstrapped()), "DHT unavailable");
    let mut next = Instant::now();
    loop {
        lookup(&dht, |a| {
            if public(*a.ip()) {
                let _ = peers.try_send(a.into());
            }
        });
        if announce && Instant::now() >= next {
            let ok = block_on(dht.announce_peer(key(), Some(PORT))).is_ok();
            event("dht", json!({"announced":ok}));
            next = Instant::now() + Duration::from_secs(if ok { 600 } else { 90 });
        }
        thread::sleep(Duration::from_secs(90));
    }
}

#[derive(Default)]
struct Book {
    live: HashMap<SocketAddr, (Peer, Instant)>,
}
impl Book {
    fn expire(&mut self, now: Instant) -> bool {
        let n = self.live.len();
        self.live.retain(|_, (_, until)| *until > now);
        self.live.len() != n
    }
    fn insert(&mut self, p: Peer, until: Instant) -> bool {
        if self.live.len() >= MAX && !self.live.contains_key(&p.addr) {
            return false;
        }
        let changed = self.live.get(&p.addr).is_none_or(|(old, _)| old != &p);
        self.live.insert(p.addr, (p, until));
        changed
    }
    fn candidates(&self) -> Vec<Peer> {
        let mut list: Vec<_> = self
            .live
            .values()
            .filter(|(_, until)| *until > Instant::now())
            .map(|(p, _)| p.clone())
            .collect();
        // Claimed work is unauthenticated. Spread attempts across networks,
        // then retry other members of each prefix in random order.
        use rand::seq::SliceRandom;
        list.shuffle(&mut OsRng);
        let mut networks = HashMap::new();
        let mut rounds = HashMap::new();
        for peer in &list {
            let prefix = match peer.addr.ip().to_canonical() {
                std::net::IpAddr::V4(ip) => (4, u128::from(u32::from(ip) >> 8)),
                std::net::IpAddr::V6(ip) => (6, u128::from(ip) >> 80),
            };
            let round = networks.entry(prefix).or_insert(0usize);
            rounds.insert(peer.addr, *round);
            *round += 1;
        }
        list.sort_by_key(|p| rounds[&p.addr]);
        list
    }
    fn summary(&self) {
        let list = self.candidates();
        let sample = list.first();
        event(
            "peers",
            json!({"count":list.len(),"height":sample.map(|x|x.height),"peer":sample.map(|x|x.addr.to_string())}),
        );
    }
}
type Shared = Arc<Mutex<Book>>;
fn remember(book: &Shared, p: Peer, ttl: Duration) {
    let mut b = book.lock().unwrap();
    if b.insert(p.clone(), Instant::now() + ttl) {
        event(
            "peer",
            json!({"peer":p.addr.to_string(),"height":p.height,"v1_height":p.legacy,"work":p.work}),
        );
        b.summary();
    }
}
fn start(wan: bool, ip: Option<Ipv4Addr>, announce: bool) -> Result<Shared> {
    let book = Shared::default();
    let (tx, rx) = mpsc::sync_channel::<SocketAddr>(MAX);
    let inner = book.clone();
    let ttl = Duration::from_secs(if wan { 360 } else { 48 });
    let cooldown = Duration::from_secs(if wan { 60 } else { 15 });
    let name = if wan { "DHT" } else { "LAN" };
    event("discovery", json!({"scope":name,"announce":announce}));
    thread::Builder::new().spawn(move || {
        let mut recent = HashMap::new();
        loop {
            let now = Instant::now();
            recent.retain(|_, until| *until > now);
            let mut b = inner.lock().unwrap();
            if b.expire(now) {
                b.summary();
            }
            drop(b);
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(addr) if recent.len() < MAX && !recent.contains_key(&addr) => {
                    recent.insert(addr, now + cooldown);
                    if let Ok(peer) = wire::hello(addr) {
                        remember(&inner, peer, ttl);
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    })?;
    thread::Builder::new().spawn(move || loop {
        let result = if wan {
            internet(announce, &tx)
        } else if let Some(addr) = ip {
            lan(addr, announce, &tx)
        } else {
            Err(anyhow::anyhow!("no private IPv4 route"))
        };
        if let Err(e) = result {
            event(
                "discovery_retry",
                json!({"scope":name,"detail":e.to_string()}),
            );
        }
        thread::sleep(Duration::from_secs(45));
    })?;
    Ok(book)
}
fn fetch_best(book: &Shared, tools: &Path, out: &Path) -> Result<()> {
    ensure!(!out.try_exists()?, "choose a new destination");
    let peers = book.lock().unwrap().candidates();
    ensure!(!peers.is_empty(), "no responding peers");
    let end = Instant::now() + Duration::from_secs(90);
    for p in peers {
        if Instant::now() >= end { break; }
        let deadline = end.min(Instant::now() + Duration::from_secs(15));
        if wire::download(p.addr, out, tools, false, Some(p.pair), deadline).is_ok() {
            return Ok(());
        }
        // Keep a newer offer received while this transfer was in flight.
        let mut b = book.lock().unwrap();
        if b.live.get(&p.addr).is_some_and(|(old,_)| old.pair == p.pair) {
            b.live.remove(&p.addr);
        }
        drop(b);
        event("peer_failed", json!({"peer":p.addr.to_string()}));
        ensure!(!out.try_exists()?, "destination exists");
    }
    anyhow::bail!("no complete verified set")
}
pub(super) fn find(scope: &str, out: Option<&Path>, tools: &Path) -> Result<()> {
    ensure!(
        matches!(scope, "lan" | "internet" | "local"),
        "use lan, internet or local"
    );
    let wan = scope == "internet";
    let book = start(
        wan,
        if wan {
            None
        } else {
            Some(if scope == "local" {
                Ipv4Addr::LOCALHOST
            } else {
                wire::local_ip().context("no LAN interface")?
            })
        },
        false,
    )?;
    let end = Instant::now() + Duration::from_secs(if wan { 60 } else { 14 });
    while Instant::now() < end {
        thread::sleep(Duration::from_millis(200));
    }
    book.lock().unwrap().summary();
    if let Some(dest) = out {
        fetch_best(&book, tools, dest)?;
    }
    Ok(())
}

pub(super) fn serve(scope: &str, bound: SocketAddr, folder: Option<&Path>) {
    let wan = scope == "internet";
    let local = match bound {
        SocketAddr::V4(s) if s.ip().is_private() || scope == "local" && s.ip().is_loopback() => {
            Some(*s.ip())
        }
        _ => None,
    };
    if !wan && local.is_none() {
        event("local_only", json!({}));
        return;
    }
    let Ok(book) = start(wan, local, true) else {
        event(
            "discovery_retry",
            json!({"scope":scope,"detail":"cannot start discovery"}),
        );
        return;
    };
    book.lock().unwrap().summary();
    if UI.get().is_none() {
        return;
    }
    let Some(folder) = folder.map(Path::to_owned) else {
        return;
    };
    let _ = thread::Builder::new().spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if line != "receive" {
                continue;
            }
            let result = (|| -> Result<()> {
                let tools = env::current_exe()?;
                let t = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
                let out = folder.join(format!("Received-{t}"));
                fetch_best(&book, tools.parent().context("runtime")?, &out)
            })();
            event("receive_end", json!({"ok":result.is_ok()}));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loopback_dht_advertises_only_the_proof_port() {
        let net = mainline::Testnet::builder(10)
            .bind_address(Ipv4Addr::LOCALHOST)
            .build()
            .unwrap();
        let client = || {
            mainline::Dht::builder()
                .bootstrap(&net.bootstrap)
                .bind_address(Ipv4Addr::LOCALHOST)
                .build()
                .unwrap()
                .as_async()
        };
        let a = client();
        let b = client();
        block_on(a.announce_peer(key(), Some(PORT))).unwrap();
        let mut results = Vec::new();
        lookup(&b, |x| results.push(x));
        assert!(results.contains(&SocketAddrV4::new(Ipv4Addr::LOCALHOST, PORT)));
        assert!(results.iter().all(|a| !public(*a.ip())));
    }
    #[test]
    fn internet_only_public_addresses() {
        for raw in [
            "0.0.0.0",
            "10.0.0.1",
            "127.0.0.1",
            "192.168.0.2",
            "100.64.0.1",
            "169.254.1.2",
            "172.20.4.4",
            "192.0.2.1",
            "198.18.3.3",
            "224.3.4.5",
            "255.255.255.255",
        ] {
            assert!(!public(raw.parse().unwrap()), "{raw}");
        }
        assert!(public("1.1.1.1".parse().unwrap()));
    }
    #[test]
    fn lan_hints_use_source_only() {
        let src = "192.168.4.5:51233".parse().unwrap();
        let local = "192.168.4.12".parse().unwrap();
        let mut b = beacon([1; 16]);
        let test = |b: &[u8], src| lan_candidate(b, src, local, [0; 16]);
        assert_eq!(test(&b, src), Some("192.168.4.5:19451".parse().unwrap()));
        assert!(test(&beacon([0; 16]), src).is_none());
        assert!(test(&b[..42], src).is_none());
        assert!(test(&b, "192.168.5.10:19452".parse().unwrap()).is_none());
        assert!(test(&b, "192.168.4.255:19452".parse().unwrap()).is_none());
        assert!(test(&b, "1.1.1.1:19452".parse().unwrap()).is_none());
        b[43] ^= 1;
        assert!(test(&b, src).is_none());
    }
    #[test]
    fn expiry_refresh_duplicates_and_order() {
        let mut b = Book::default();
        let t = Instant::now() + Duration::from_secs(60);
        let mut p = Peer {
            addr: "127.0.0.1:19451".parse().unwrap(),
            height: BASE,
            legacy: BASE,
            work: 3,
            pair: [1; 32],
        };
        assert!(b.insert(p.clone(), t));
        assert!(!b.insert(p.clone(), t + Duration::from_secs(2)));
        p.addr = "127.0.0.2:19451".parse().unwrap();
        p.work += 1;
        assert!(b.insert(p.clone(), t));
        assert!(b.candidates().contains(&p));
        let mut other = p.clone();
        other.addr = "192.168.12.1:19451".parse().unwrap();
        other.work = 1;
        assert!(b.insert(other.clone(),t));
        let v=b.candidates();
        assert!(v[..2].contains(&other));
        assert!(b.expire(t));
        assert_eq!(b.live.len(), 1);
        assert!(b.expire(t + Duration::from_secs(2)));
        assert!(b.live.is_empty());
    }
    #[test]
    fn multicast_on_loopback() {
        let ip = Ipv4Addr::LOCALHOST;
        let (a, tx) = multicast(ip, 0).unwrap();
        let port = a.local_addr().unwrap().port();
        let (b, _) = multicast(ip, port).unwrap();
        let msg = beacon([17; 16]);
        tx.send_to(&msg, (GROUP, port)).unwrap();
        let mut buf = [0; 128];
        let (n, src) = b.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], msg);
        assert_eq!(
            lan_candidate(&buf[..n], src, ip, [1; 16]),
            Some(SocketAddr::from((ip, PORT)))
        );
    }
}
