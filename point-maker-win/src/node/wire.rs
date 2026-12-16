// SPDX-License-Identifier: Apache-2.0
//! GSZKR v1, GrinSight's read-only public point protocol. Never serve filesystem paths.
use super::*;
use std::{
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, RwLock,
    },
    thread,
    time::Duration,
};
const MAGIC: &[u8] = b"GSZK\x01\x01";
// GSZKR 0.4.3 extension only. Legacy catalogs and requests are unchanged.
const WCN: u8 = 0x51;
const REQUEST: Duration = Duration::from_secs(2);
const SEND: Duration = Duration::from_secs(20);

pub struct Offer {
    id: [u8; 32],
    catalog: Vec<u8>,
    point: Arc<Points>,
}

fn part(bytes: &[u8]) -> Vec<u8> {
    let mut b = (bytes.len() as u32).to_be_bytes().to_vec();
    b.extend(Sha256::digest(bytes));
    b
}
impl Offer {
    pub(super) fn new(p: Arc<Points>) -> Self {
        let mut meta = hex::decode(IMAGE).unwrap();
        meta.extend(m5::JOIN_IMAGE);
        meta.extend(p.state.height().to_be_bytes());
        meta.extend(id(p.state.tip()));
        meta.extend(p.state.work().to_be_bytes());
        meta.extend(part(&p.headers));
        meta.extend(part(&p.kernels));
        let id: [u8; 32] = Sha256::new()
            .chain_update(MAGIC)
            .chain_update(&meta)
            .finalize()
            .into();
        let mut catalog = MAGIC.to_vec();
        catalog.extend([0x81, 1]);
        catalog.extend(id);
        catalog.extend(meta);
        Self {
            id,
            catalog,
            point: p,
        }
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
        ensure!(&request[..6] == MAGIC, "protocol");
        let kind = request[6];
        let mut frame = MAGIC.to_vec();
        let body: &[u8] = match kind {
            1 => {
                frame.clone_from(&self.catalog);
                &[]
            }
            3 | 5 | 6 | WCN => {
                let mut id = [0; 32];
                receive(&mut id)?;
                ensure!(id == self.id, "stale offer");
                let bytes = match kind {
                    3 => &self.point.headers,
                    5 => &self.point.kernels,
                    WCN => &self.point.wcn,
                    _ => &self.point.ranges,
                };
                frame.push(kind | 0x80);
                if kind == 6 || kind == WCN {
                    frame.extend(part(bytes));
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
        event(
            "sent",
            json!({"part":kind,"height":self.point.state.height(),"bytes":frame.len()+body.len()}),
        );
        Ok(())
    }
}

// Download one generation. Only the local verifier, never the catalog, decides
// whether a set can leave the staging directory. No file names come from peers.
fn request(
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
    peer.write_all(&[MAGIC, &[kind], pair].concat())?;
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
        frame.starts_with(MAGIC) && frame.get(6) == Some(&(kind | 0x80)),
        "bad or unsupported response {kind:#x}"
    );
    Ok(frame)
}

pub(super) fn receive(addr: SocketAddr, out: &Path, tools: &Path) -> Result<()> {
    ensure!(!out.try_exists()?, "choose a new directory");
    let deadline = Instant::now() + Duration::from_secs(90);
    let cat = request(addr, 1, &[], 224, deadline)?;
    ensure!(cat.len() == 224 && cat[7] == 1, "missing catalog");
    let pair = &cat[8..40];
    ensure!(
        cat[40..72] == hex::decode(IMAGE)?
            && cat[72..104] == m5::JOIN_IMAGE
            && Sha256::new()
                .chain_update(MAGIC)
                .chain_update(&cat[40..])
                .finalize()
                .as_slice()
                == pair,
        "wrong catalog"
    );
    let height = num(&cat, 104);
    ensure!(height >= BASE, "unsupported boundary");
    let mut files = vec![];
    for (kind, ext) in [(3, "gsz"), (5, "gskpoint"), (6, "gsrpoint"), (WCN, "gsk51")] {
        let frame = request(addr, kind, pair, LIMIT + 79, deadline)?;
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
        let verified = Offer::new(Points::open(&stem, tools)?);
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

pub(super) type Published = Arc<RwLock<Arc<Offer>>>;
fn local_ip() -> Option<std::net::Ipv4Addr> {
    // Route lookup only. UDP connect sends no packet.
    let route = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    route.connect("192.0.2.1:9").ok()?;
    match route.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
        _ => None,
    }
}
fn same_lan(local: SocketAddr, remote: SocketAddr) -> bool {
    match (local, remote) {
        (SocketAddr::V4(a), SocketAddr::V4(b)) => {
            a.ip().octets()[..3] == b.ip().octets()[..3]
                && (a.ip().is_private() || a.ip().is_loopback())
        }
        _ => false,
    }
}
pub(super) fn start(addr: &str, point: Arc<Points>) -> Result<Published> {
    let lan = addr == "lan";
    let bind = if lan {
        SocketAddr::from((local_ip().unwrap_or(std::net::Ipv4Addr::LOCALHOST), 19451))
    } else {
        addr.parse()?
    };
    let listener = TcpListener::bind(bind)?;
    let bound = listener.local_addr()?;
    let current = Arc::new(RwLock::new(Arc::new(Offer::new(point))));
    let shared = current.clone();
    thread::Builder::new().spawn(move || {
        let active = Arc::new(AtomicUsize::new(0));
        for accept in listener.incoming() {
            let Ok(stream) = accept else {
                thread::sleep(Duration::from_millis(250));
                continue;
            };
            if lan && !stream.peer_addr().is_ok_and(|peer| same_lan(bound, peer)) {
                continue;
            }
            if active.load(Ordering::Relaxed) >= 8 {
                continue;
            }
            let snapshot = shared.read().unwrap().clone();
            let count = active.clone();
            active.fetch_add(1, Ordering::Relaxed);
            if thread::Builder::new()
                .spawn(move || {
                    let _ = snapshot.reply(stream);
                    count.fetch_sub(1, Ordering::Relaxed);
                })
                .is_err()
            {
                active.fetch_sub(1, Ordering::Relaxed);
            }
        }
    })?;
    event(
        "serving",
        json!({"listen":bound.to_string(),"protocol":"GSZKR v1","height":current.read().unwrap().point.state.height()}),
    );
    Ok(current)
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
