// SPDX-License-Identifier: Apache-2.0
use crate::history::{id, num, split, width, History, GEN_HASH};
use anyhow::{bail, ensure, Context, Result};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, Ordering},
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
                &h[..2] == MAGIC && n <= 512 * 1024 && n <= self.budget,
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
    fn fetch(&mut self, ip: Ipv4Addr, mut state: History, count: usize) -> Result<Vec<Vec<u8>>> {
        use std::hash::{BuildHasher, Hasher};
        let agent = b"GSZKR Point Maker 0.3";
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

#[cfg(test)]
mod tests {
    use super::*;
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
