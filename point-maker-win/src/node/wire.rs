// SPDX-License-Identifier: Apache-2.0
//! GSZKR v1 and v2. Only v2 transports transition receipts. Never serve filesystem paths.
use super::*;
use std::{
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Mutex,
        Arc, RwLock,
    },
    thread,
    time::Duration,
};
const MAGIC: &[u8] = b"GSZK\x01\x01";
const V2: &[u8] = b"GSZK\x02\x01";
const WCN: u8 = 0x51;
const REQUEST: Duration = Duration::from_secs(2);
const SEND: Duration = Duration::from_secs(20);

type Clients = Arc<Mutex<Vec<std::net::IpAddr>>>;
struct Slot(Clients, std::net::IpAddr);
impl Slot {
    fn acquire(clients: &Clients, ip: std::net::IpAddr) -> Option<Self> {
        let ip = ip.to_canonical();
        let mut active = clients.lock().ok()?;
        if active.len() >= 8 || active.iter().filter(|v| **v == ip).count() >= 2 {
            return None;
        }
        active.push(ip);
        Some(Self(clients.clone(), ip))
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        let mut active = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = active.iter().position(|ip| *ip == self.1) {
            active.swap_remove(index);
        }
    }
}
#[test]
fn slots_release_on_drop() {
    let clients = Clients::default();
    let ip = "127.0.0.1".parse().unwrap();
    let first = Slot::acquire(&clients,ip).unwrap();
    let _second = Slot::acquire(&clients,ip).unwrap();
    assert!(Slot::acquire(&clients,ip).is_none());
    drop(first);
    assert!(Slot::acquire(&clients,ip).is_some());
}

pub struct Offer {
    id: [u8; 32],
    catalog: Vec<u8>,
    point: Arc<Points>,
    range_meta: Vec<u8>,
    wcn_meta: Vec<u8>,
}

fn part(bytes: &[u8]) -> Vec<u8> {
    let mut b = (bytes.len() as u32).to_be_bytes().to_vec();
    b.extend(Sha256::digest(bytes));
    b
}
impl Offer {
    fn new(p: Arc<Points>, magic: &[u8]) -> Self {
        let mut meta = hex::decode(IMAGE).unwrap();
        meta.extend(m5::JOIN_IMAGE);
        meta.extend(p.state.height().to_be_bytes());
        meta.extend(id(p.state.tip()));
        meta.extend(p.state.work().to_be_bytes());
        meta.extend(part(&p.headers));
        meta.extend(part(&p.kernels));
        let id: [u8; 32] = Sha256::new()
            .chain_update(magic)
            .chain_update(&meta)
            .finalize()
            .into();
        let mut catalog = magic.to_vec();
        catalog.extend([0x81, 1]);
        catalog.extend(id);
        catalog.extend(meta);
        Self {
            id,
            catalog,
            range_meta: part(&p.ranges),
            wcn_meta: part(&p.wcn),
            point: p,
        }
    }
}
struct Offers {
    v1: Option<Offer>,
    v2: Offer,
    index: Option<boundary::Index>,
}
impl Offers {
    fn new(point: Arc<Points>, fallback: Option<Arc<Points>>, index: Option<boundary::Index>) -> Self {
        let v1 = if point.ranges.starts_with(b"GRINRPT1") {
            Some(point.clone())
        } else {
            fallback.filter(|p| p.ranges.starts_with(b"GRINRPT1"))
        };
        Self {
            v1: v1.map(|p| Offer::new(p, MAGIC)),
            v2: Offer::new(point, V2),
            index,
        }
    }
    fn legacy_height(&self) -> Option<u64> {
        self.v1.as_ref().map(|o| o.point.state.height())
    }
    fn reply(&self, mut socket: TcpStream) -> Result<()> {
        let limit = Instant::now() + REQUEST;
        let mut receive = |mut buf: &mut [u8]| -> Result<()> {
            while !buf.is_empty() {
                socket.set_read_timeout(Some(limit.saturating_duration_since(Instant::now())))?;
                let n = socket.read(buf)?;
                ensure!(n != 0, "short request");
                buf = &mut buf[n..];
            }
            Ok(())
        };
        let mut request = [0; 7];
        receive(&mut request)?;
        let magic = &request[..6];
        let offer = match magic {
            MAGIC => self.v1.as_ref().context("no GSZKR v1 set")?,
            V2 => &self.v2,
            _ => anyhow::bail!("protocol"),
        };
        let kind = request[6];
        let mut frame = magic.to_vec();
        let body: &[u8] = match kind {
            1 => {
                frame.clone_from(&offer.catalog);
                &[]
            }
            discovery::HELLO if magic == V2 => {
                frame.push(discovery::HELLO | 0x80);
                frame.extend(discovery::instance());
                frame.extend(self.legacy_height().unwrap_or(0).to_be_bytes());
                frame.extend(&offer.catalog);
                &[]
            }
            boundary::KIND if magic == V2 => {
                let mut req = [0; boundary::REQUEST];
                receive(&mut req)?;
                let index = self.index.as_ref().context("no boundary data")?;
                frame.push(kind | 0x80);
                frame.extend(index.respond(&offer.id, &req)?);
                &[]
            }
            3 | 5 | 6 | WCN => {
                let mut id = [0; 32];
                receive(&mut id)?;
                ensure!(id == offer.id, "stale offer");
                let bytes = match kind {
                    3 => &offer.point.headers,
                    5 => &offer.point.kernels,
                    WCN => &offer.point.wcn,
                    _ => &offer.point.ranges,
                };
                frame.push(kind | 0x80);
                if kind == 6 || kind == WCN {
                    frame.extend_from_slice(if kind == 6 { &offer.range_meta } else { &offer.wcn_meta });
                }
                frame.extend(id);
                frame.extend((bytes.len() as u32).to_be_bytes());
                bytes
            }
            _ => anyhow::bail!("unsupported request"),
        };
        let limit = Instant::now() + SEND;
        for mut data in [frame.as_slice(), body] {
            while !data.is_empty() {
                socket.set_write_timeout(Some(limit.saturating_duration_since(Instant::now())))?;
                let n = socket.write(data)?;
                ensure!(n != 0, "closed peer");
                data = &data[n..];
            }
        }
        if kind == discovery::HELLO {
            return Ok(());
        }
        event(
            "sent",
            json!({"version":magic[4],"part":kind,"height":offer.point.state.height(),"bytes":frame.len()+body.len()}),
        );
        Ok(())
    }
}

// Download one generation. Only the local verifier, never the catalog, decides
// whether a set can leave the staging directory. No file names come from peers.
fn request(
    magic: &[u8],
    addr: SocketAddr,
    kind: u8,
    pair: &[u8],
    cap: usize,
    deadline: Instant,
) -> Result<Vec<u8>> {
    let remaining = || -> Result<Duration> {
        let d = deadline.saturating_duration_since(Instant::now());
        ensure!(!d.is_zero(), "transfer deadline");
        Ok(d.min(SEND))
    };
    let mut peer = TcpStream::connect_timeout(&addr, remaining()?.min(Duration::from_secs(5)))?;
    peer.set_write_timeout(Some(remaining()?))?;
    peer.write_all(&[magic, &[kind], pair].concat())?;
    let mut frame = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        peer.set_read_timeout(Some(remaining()?))?;
        let n = peer.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ensure!(frame.len() + n <= cap, "oversized frame");
        frame.extend_from_slice(&buf[..n]);
    }
    ensure!(
        frame.starts_with(magic) && frame.get(6) == Some(&(kind | 0x80)),
        "bad or unsupported response {kind:#x}"
    );
    Ok(frame)
}

/// Diagnostic transport only. A matching digest is not an inclusion proof.
pub(super) fn get_boundary(addr: SocketAddr, cut: boundary::Cut, context: &[u8]) -> Result<()> {
    let len = 7 + 32 + cut.size()?;
    ensure!(context.len() == 32 && context != [0;32], "context digest");
    let deadline = Instant::now() + Duration::from_secs(15);
    let cat = request(V2, addr, 1, &[], 224, deadline)?;
    let height = catalog(&cat, V2)?;
    let req = cut.request(&cat[8..40], context)?;
    let frame = request(V2, addr, boundary::KIND, &req, len, deadline)?;
    ensure!(frame.len() == len && frame[7..39] == boundary::binding(&req), "wrong boundary response");
    event("boundary_candidate", json!({"verified":false,"peer":addr.to_string(),
        "source_height":height,"source_id":hex::encode(&cat[8..40]),"context":hex::encode(context),
        "leaves":cut.n,"spans":cut.spans,"bytes":len-39,"hashes":hex::encode(&frame[39..])}));
    Ok(())
}

pub(super) fn receive(addr: SocketAddr, out: &Path, tools: &Path, legacy: bool) -> Result<()> {
    download(addr, out, tools, legacy, None, Instant::now() + Duration::from_secs(90))
}

fn catalog(cat: &[u8], magic: &[u8]) -> Result<u64> {
    ensure!(
        cat.starts_with(magic) && cat.get(6) == Some(&0x81),
        "catalog protocol"
    );
    ensure!(cat.len() == 224 && cat[7] == 1, "missing catalog");
    let pair = &cat[8..40];
    ensure!(
        cat[40..72] == hex::decode(IMAGE)?
            && cat[72..104] == m5::JOIN_IMAGE
            && Sha256::new()
                .chain_update(magic)
                .chain_update(&cat[40..])
                .finalize()
                .as_slice()
                == pair,
        "wrong catalog"
    );
    let height = num(&cat, 104);
    ensure!(boundary(height, &cat[112..144], num(cat, 144)), "unsupported boundary");
    for at in [152, 188] {
        let size = u32::from_be_bytes(cat[at..at + 4].try_into()?) as usize;
        ensure!((1..=LIMIT).contains(&size), "catalog sizes");
    }
    Ok(height)
}

pub(super) fn hello(addr: SocketAddr) -> Result<discovery::Peer> {
    let reply = request(
        V2,
        addr,
        discovery::HELLO,
        &[],
        255,
        Instant::now() + Duration::from_secs(3),
    )?;
    ensure!(
        reply.len() == 255 && reply[7..23] != discovery::instance(),
        "invalid or local hello"
    );
    let cat = &reply[31..];
    let height = catalog(cat, V2)?;
    let legacy = num(&reply, 23);
    ensure!(
        legacy == 0 || (BASE..=height).contains(&legacy),
        "bad legacy height"
    );
    Ok(discovery::Peer {
        addr,
        height,
        legacy,
        work: num(cat, 144),
        pair: cat[8..40].try_into()?,
    })
}

pub(super) fn download(
    addr: SocketAddr,
    out: &Path,
    tools: &Path,
    legacy: bool,
    expected: Option<[u8; 32]>,
    deadline: Instant,
) -> Result<()> {
    let magic = if legacy { MAGIC } else { V2 };
    ensure!(!out.try_exists()?, "choose a new directory");
    let cat = request(magic, addr, 1, &[], 224, deadline)?;
    let height = catalog(&cat, magic)?;
    let pair = &cat[8..40];
    if let Some(id) = expected {
        ensure!(pair == id, "offer changed during download");
    }
    let mut files = vec![];
    for (kind, ext) in [(3, "gsz"), (5, "gskpoint"), (6, "gsrpoint"), (WCN, "gsk51")] {
        let frame = request(magic, addr, kind, pair, LIMIT + 79, deadline)?;
        let start = if kind == 3 || kind == 5 { 7 } else { 43 };
        ensure!(
            frame.len() > start + 36 && frame[start..start + 32] == *pair,
            "wrong generation"
        );
        let bytes = &frame[start + 36..];
        let meta = match kind {
            3 => &cat[152..188],
            5 => &cat[188..224],
            _ => &frame[7..43],
        };
        ensure!(
            bytes.len() <= LIMIT
                && frame[start + 32..start + 36] == meta[..4]
                && part(bytes) == meta,
            "invalid part"
        );
        files.push((ext, bytes.to_vec()));
    }
    let stage = out.with_file_name(format!(
        ".gszkr-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::create_dir(&stage)?;
    let stem = stage.join(format!("GrinSight-Mainnet-{height}"));
    let result = (|| -> Result<()> {
        for (ext, bytes) in &files {
            let mut file = File::create_new(stem.with_extension(ext))?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        let verified = Offer::new(Points::open(&stem, tools)?, magic);
        ensure!(
            !legacy || verified.point.ranges.starts_with(b"GRINRPT1"),
            "unexpected v2 receipt"
        );
        ensure!(verified.catalog == cat, "catalog mismatch");
        ensure!(!out.try_exists()?, "destination already exists");
        fs::rename(&stage, out)?;
        Ok(())
    })();
    if result.is_err() {
        for (ext, _) in files {
            let _ = fs::remove_file(stem.with_extension(ext));
        }
        let _ = fs::remove_dir(stage);
    }
    result?;
    event(
        "received",
        json!({"height":height,"peer":addr.to_string(),"folder":out}),
    );
    Ok(())
}

pub(super) struct Published(Arc<RwLock<Arc<Offers>>>);
impl Published {
    pub(super) fn update(&self, p: Arc<Points>, index: Option<boundary::Index>) {
        let prev = self.0.read().unwrap().v1.as_ref().map(|o| o.point.clone());
        let offers = Offers::new(p, prev, index);
        let h = offers.legacy_height();
        *self.0.write().unwrap() = Arc::new(offers);
        event("legacy", json!({"height":h}));
    }
}
pub(super) fn local_ip() -> Option<std::net::Ipv4Addr> {
    // Route lookup only. UDP connect sends no packet.
    let route = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    route.connect("192.0.2.1:9").ok()?;
    match route.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
        _ => None,
    }
}
pub(super) fn same_lan(local: SocketAddr, remote: SocketAddr) -> bool {
    match (local, remote) {
        (SocketAddr::V4(a), SocketAddr::V4(b)) => {
            a.ip().octets()[..3] == b.ip().octets()[..3]
                && (a.ip().is_private() || a.ip().is_loopback())
        }
        _ => false,
    }
}
pub(super) fn start(
    addr: &str,
    point: Arc<Points>,
    fallback: Option<Arc<Points>>,
    folder: Option<&Path>,
    index: Option<boundary::Index>,
) -> Result<Published> {
    let lan = addr == "lan";
    let bind = if addr == "local" {
        SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, discovery::PORT))
    } else if addr == "internet" {
        SocketAddr::from(([0, 0, 0, 0], discovery::PORT))
    } else if lan {
        let mut selected = local_ip();
        // A login session may open before its Wi-Fi adapter is ready.
        if selected.is_none() && UI.get().is_some() {
            event("waiting_lan", json!({}));
            for _ in 0..30 {
                thread::sleep(Duration::from_secs(1));
                selected = local_ip();
                if selected.is_some() {
                    break;
                }
            }
        }
        SocketAddr::from((
            selected.unwrap_or(std::net::Ipv4Addr::LOCALHOST),
            discovery::PORT,
        ))
    } else {
        addr.parse()?
    };
    let listener = TcpListener::bind(bind)?;
    let bound = listener.local_addr()?;
    let current = Arc::new(RwLock::new(Arc::new(Offers::new(point, fallback, index))));
    let shared = current.clone();
    thread::Builder::new().spawn(move || {
        let active = Clients::default();
        for accept in listener.incoming() {
            let Ok(stream) = accept else {
                thread::sleep(Duration::from_millis(250));
                continue;
            };
            if lan && !stream.peer_addr().is_ok_and(|peer| same_lan(bound, peer)) {
                continue;
            }
            let Ok(addr) = stream.peer_addr() else { continue };
            let Some(slot) = Slot::acquire(&active, addr.ip()) else { continue };
            let snapshot = shared.read().unwrap().clone();
            let _ = thread::Builder::new().spawn(move || {
                let _slot = slot;
                let _ = snapshot.reply(stream);
            });
        }
    })?;
    let stable = current.read().unwrap().clone();
    event("legacy", json!({"height":stable.legacy_height()}));
    event(
        "serving",
        json!({"listen":bound.to_string(),"boundary":stable.index.is_some(),"protocol":"GSZKR v2","v1_height":stable.legacy_height(),"height":stable.v2.point.state.height()}),
    );
    if matches!(addr, "internet" | "local") || lan {
        discovery::serve(addr, bound, folder);
    }
    Ok(Published(current))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lan_is_not_a_wildcard() {
        let ip = "192.168.1.24:19451".parse().unwrap();
        assert!(same_lan(ip, "192.168.1.30:41000".parse().unwrap()));
        for other in [
            "192.168.2.24:1",
            "10.1.2.3:1",
            "127.0.0.1:1",
            "[::1]:1",
            "8.8.8.8:1",
        ] {
            assert!(!same_lan(ip, other.parse().unwrap()));
        }
        assert!(!same_lan(
            "8.8.8.8:5".parse().unwrap(),
            "8.8.8.9:5".parse().unwrap()
        ));
    }
}
