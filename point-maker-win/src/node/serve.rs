// SPDX-License-Identifier: Apache-2.0
//! GSZKR version 3: one connection, one request, one file.
//!
//! request: `GSZK` 03 01 07
//! answer:  `GSZK` 03 01 87 | program 32 | height u64 | block hash 32 |
//!          total work u64 | length u32 | SHA-256 of the file 32 | file
//!
//! The first 123 bytes, the description, go out alone. A client who has this point
//! already closes the connection then. One who wants the file keeps it open and gets
//! the file about a second later.
//!
//! The file is the balanced point this program has verified itself. No path or
//! name comes from the network. The receiver trusts nothing here either.
//!
//! On the open internet a stranger can only cost traffic and places. Both are
//! bounded, per client and together, and so are the memory for that and the log.
//! Addresses of clients are kept in memory only and are never written down.
use super::*;
use std::{
    collections::HashMap,
    io,
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{Mutex, RwLock},
    thread,
    time::Duration,
};
const REQUEST: &[u8; 7] = b"GSZK\x03\x01\x07";
const ANSWER: &[u8; 7] = b"GSZK\x03\x01\x87";
const ASK: Duration = Duration::from_secs(2);
const SEND: Duration = Duration::from_secs(20);
/// Most wallets only look whether there is something new: they read the
/// description and leave. So it goes out alone, and the file follows if the
/// client is still there after this time.
const LOOK: Duration = Duration::from_secs(1);
/// Length of the description: the answer without the file.
const HEAD: usize = 7 + 32 + 8 + 32 + 8 + 4 + 32;
/// Written at once. The buffer of the system keeps its own size: it takes the
/// file of a slow reader over, and the place is free again.
const PIECE: usize = 64 << 10;
/// A second takes, at most, everything these places can ask for.
const CLIENTS: usize = 64;
const PER_CLIENT: usize = 2;
/// Files for one client: this many at once, and as many again in an hour.
/// A wallet needs one a day, a household or an office behind one address a few.
const FILES: f64 = 12.;
/// Looks at the description for one client, at once and in an hour. A wallet
/// takes six an hour, and many may share an address.
const LOOKS: f64 = 240.;
const HOUR: f64 = 3600.;
/// Silence, garbage or a transfer that does not end, before a client has to wait.
const STRIKES: f64 = 5.;
const BLOCK: Duration = Duration::from_secs(600);
/// Clients remembered. More of them than this in an hour is an attack.
const REMEMBER: usize = 4096;
const REPORT: Duration = Duration::from_secs(600);

pub(super) fn answer(image: &[u8], height: u64, hash: &[u8], work: u64, file: &[u8]) -> Vec<u8> {
    let mut out = ANSWER.to_vec();
    out.extend(image);
    out.extend(height.to_be_bytes());
    out.extend(hash);
    out.extend(work.to_be_bytes());
    out.extend((file.len() as u32).to_be_bytes());
    out.extend(Sha256::digest(file));
    out.extend(file);
    out
}

/// One client by address. An IPv6 user has a whole /64 to choose from.
fn client(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let mut parts = v6.segments();
            parts[4..].fill(0);
            parts.into()
        }
        v4 => v4,
    }
}
struct Client {
    files: f64,
    looks: f64,
    strikes: f64,
    seen: Instant,
    blocked: Option<Instant>,
}
#[derive(Default, Clone, Copy, PartialEq, Debug)]
struct Counts {
    handed: u64,
    looked: u64,
    bytes: u64,
    bad: u64,
    unfinished: u64,
    pushed_out: u64,
    no_place: u64,
    too_often: u64,
    over_traffic: u64,
}
/// A connection. While nothing was asked yet it can be closed for a newcomer.
struct Place {
    id: u64,
    ip: IpAddr,
    silent: Option<TcpStream>,
}
struct Book {
    /// In the order of arrival.
    active: Vec<Place>,
    next: u64,
    clients: HashMap<IpAddr, Client>,
    /// Bytes that may go out now, and how they come back.
    budget: f64,
    filled: Instant,
    counts: Counts,
}
/// Who may come in and what may go out.
#[derive(Clone)]
struct Gate {
    book: Arc<Mutex<Book>>,
    per_day: f64,
}
/// Everything behind a Tor service or a proxy on this computer has this address.
fn shared(ip: IpAddr) -> bool {
    ip.is_loopback()
}
impl Gate {
    fn new(per_day: u64) -> Self {
        let per_day = per_day as f64;
        let book = Book { active: vec![], next: 0, clients: HashMap::new(), budget: per_day / 24., filled: Instant::now(), counts: Counts::default() };
        Self { book: Arc::new(Mutex::new(book)), per_day }
    }
    fn book(&self) -> std::sync::MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// A wallet asks at once, its request comes together with the connection. So
    /// when all places are taken, the one that has been silent longest goes.
    fn enter(&self, ip: IpAddr, stream: Option<&TcpStream>, now: Instant) -> Option<Slot> {
        let ip = client(ip);
        let mut b = self.book();
        if b.clients.get(&ip).and_then(|c| c.blocked).is_some_and(|until| now < until) {
            b.counts.too_often += 1;
            return None;
        }
        let own = if shared(ip) { CLIENTS / 2 } else { PER_CLIENT };
        let taken = |b: &Book| b.active.iter().filter(|p| p.ip == ip).count() >= own;
        // Behind a proxy on this computer one stranger must not shut the others out.
        let crowded = shared(ip) && taken(&b);
        if crowded || (!taken(&b) && b.active.len() >= CLIENTS) {
            let mine = |p: &Place| p.silent.is_some() && (!crowded || p.ip == ip);
            if let Some(i) = b.active.iter().position(mine) {
                if let Some(s) = b.active.remove(i).silent {
                    let _ = s.shutdown(Shutdown::Both);
                }
                b.counts.pushed_out += 1;
            }
        }
        if taken(&b) || b.active.len() >= CLIENTS {
            b.counts.no_place += 1;
            return None;
        }
        let id = b.next;
        b.next += 1;
        b.active.push(Place { id, ip, silent: stream.and_then(|s| s.try_clone().ok()) });
        Some(Slot { gate: self.clone(), ip, id })
    }
    /// After a valid request: one look at the description.
    fn look(&self, ip: IpAddr, now: Instant) -> bool {
        if shared(ip) {
            return true;
        }
        let mut b = self.book();
        let c = b.client(ip, now);
        let fine = c.looks >= 1.;
        if fine {
            c.looks -= 1.;
        } else {
            b.counts.too_often += 1;
        }
        fine
    }
    /// For a client who wants the file: takes one off the client and off the traffic.
    fn allow(&self, ip: IpAddr, bytes: usize, now: Instant) -> bool {
        let mut b = self.book();
        let passed = now.saturating_duration_since(b.filled).as_secs_f64();
        b.budget = (b.budget + passed * self.per_day / 86_400.).min(self.per_day / 24.);
        b.filled = now;
        if !shared(ip) && b.client(ip, now).files < 1. {
            b.counts.too_often += 1;
            return false;
        }
        if b.budget < bytes as f64 {
            b.counts.over_traffic += 1;
            return false;
        }
        b.budget -= bytes as f64;
        if !shared(ip) {
            b.client(ip, now).files -= 1.;
        }
        true
    }
    /// What did not go out does not count as traffic.
    fn give_back(&self, bytes: usize) {
        let mut b = self.book();
        b.budget = (b.budget + bytes as f64).min(self.per_day / 24.);
    }
    fn strike(&self, ip: IpAddr, now: Instant) {
        if shared(ip) {
            return;
        }
        let mut b = self.book();
        let c = b.client(ip, now);
        c.strikes += 1.;
        if c.strikes >= STRIKES {
            c.strikes = 0.;
            c.blocked = Some(now + BLOCK);
        }
    }
    fn count(&self, add: impl FnOnce(&mut Counts)) {
        add(&mut self.book().counts);
    }
    /// One line for many clients, or a flood would fill the disk.
    fn report(&self) {
        let c = std::mem::take(&mut self.book().counts);
        if c != Counts::default() {
            event("traffic", json!({"handed":c.handed,"looked":c.looked,"bytes":c.bytes,"bad_requests":c.bad,"unfinished":c.unfinished,"pushed_out":c.pushed_out,
                "refused_no_place":c.no_place,"refused_too_often":c.too_often,"refused_over_traffic":c.over_traffic}));
        }
    }
}
impl Book {
    fn client(&mut self, ip: IpAddr, now: Instant) -> &mut Client {
        if self.clients.len() >= REMEMBER && !self.clients.contains_key(&ip) {
            // The older half goes at once, so that a flood does not cost a search each time.
            // The common traffic limit still holds for whoever is forgotten.
            let mut seen: Vec<_> = self.clients.values().map(|c| c.seen).collect();
            let (_, middle, _) = seen.select_nth_unstable(REMEMBER / 2);
            let middle = *middle;
            self.clients.retain(|_, c| c.seen > middle);
        }
        let c = self.clients.entry(ip).or_insert(Client { files: FILES, looks: LOOKS, strikes: 0., seen: now, blocked: None });
        let passed = now.saturating_duration_since(c.seen).as_secs_f64() / HOUR;
        c.files = (c.files + passed * FILES).min(FILES);
        c.looks = (c.looks + passed * LOOKS).min(LOOKS);
        c.strikes = (c.strikes - passed * STRIKES).max(0.);
        c.seen = now;
        c
    }
}
struct Slot {
    gate: Gate,
    ip: IpAddr,
    id: u64,
}
impl Slot {
    /// The request is here, from now on the place is safe. False: it is lost already.
    fn keep(&self) -> bool {
        let mut b = self.gate.book();
        let place = b.active.iter_mut().find(|p| p.id == self.id);
        place.map(|p| p.silent = None).is_some()
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.gate.book().active.retain(|p| p.id != self.id);
    }
}
/// Never zero: a zero timeout would mean none.
fn left(end: Instant) -> io::Result<Duration> {
    match end.saturating_duration_since(Instant::now()) {
        d if d.is_zero() => Err(io::ErrorKind::TimedOut.into()),
        d => Ok(d),
    }
}
enum End {
    Handed,
    Looked,
    PushedOut,
    Bad,
    Refused,
    Unfinished,
}
fn asked(s: &mut TcpStream) -> io::Result<bool> {
    let end = Instant::now() + ASK;
    let mut request = [0; REQUEST.len()];
    let mut have = 0;
    while have < request.len() {
        s.set_read_timeout(Some(left(end)?))?;
        match s.read(&mut request[have..])? {
            0 => return Ok(false),
            n => have += n,
        }
    }
    Ok(&request == REQUEST)
}
/// Counts in `sent` what the system has taken.
fn send(s: &mut TcpStream, bytes: &[u8], end: Instant, sent: &mut usize) -> io::Result<()> {
    let mut rest = bytes;
    while !rest.is_empty() {
        s.set_write_timeout(Some(left(end)?))?;
        match s.write(&rest[..rest.len().min(PIECE)])? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            n => {
                *sent += n;
                rest = &rest[n..];
            }
        }
    }
    Ok(())
}
fn reply(mut s: TcpStream, answer: &[u8], slot: &Slot) -> End {
    let good = matches!(asked(&mut s), Ok(true));
    if !slot.keep() {
        return End::PushedOut;
    }
    if !good {
        return End::Bad;
    }
    if !slot.gate.look(slot.ip, Instant::now()) {
        // Without a wait it would only come back at once.
        slot.gate.strike(slot.ip, Instant::now());
        return End::Refused;
    }
    let (head, file) = answer.split_at(HEAD);
    let mut sent = 0;
    if send(&mut s, head, Instant::now() + SEND, &mut sent).is_err() || s.set_read_timeout(Some(LOOK)).is_err() {
        return End::Looked;
    }
    // A client who closes his side has left. One who waits for the file says nothing.
    match s.read(&mut [0; 1]) {
        Ok(0) => return End::Looked,
        Ok(_) => {}
        Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
        Err(_) => return End::Looked,
    }
    if !slot.gate.allow(slot.ip, file.len(), Instant::now()) {
        return End::Refused;
    }
    sent = 0;
    let done = send(&mut s, file, Instant::now() + SEND, &mut sent).and_then(|_| s.shutdown(Shutdown::Write));
    if done.is_ok() {
        return End::Handed;
    }
    slot.gate.give_back(file.len().saturating_sub(sent));
    End::Unfinished
}

/// What is handed out now. Replaced as a whole, a running transfer keeps its own copy.
#[derive(Clone)]
pub(super) struct Offer(Arc<RwLock<Arc<Vec<u8>>>>);
impl Offer {
    pub(super) fn replace(&self, answer: Vec<u8>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(answer);
    }
}

/// The standard library lets only 128 connections wait, a flood fills that.
fn open(bind: SocketAddr) -> io::Result<TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::for_address(bind), Type::STREAM, Some(Protocol::TCP))?;
    // As the standard library does: a restart does not wait for old connections.
    #[cfg(unix)]
    s.set_reuse_address(true)?;
    s.bind(&bind.into())?;
    s.listen(1024)?;
    Ok(s.into())
}

/// `lan` answers only the local network and announces itself there, `local`
/// only this computer. Any other value is an address to listen on.
/// `per_day` is the most bytes that go out in a day.
pub(super) fn start(listen: &str, first: Vec<u8>, per_day: u64) -> Result<(Offer, SocketAddr)> {
    let lan = listen == "lan";
    let bind = match listen {
        "local" => SocketAddr::from((Ipv4Addr::LOCALHOST, discovery::PORT)),
        // The address of a computer may change. Whether a client is near is seen per connection.
        "lan" => SocketAddr::from((Ipv4Addr::UNSPECIFIED, discovery::PORT)),
        // Everybody who can reach this computer. Nothing is announced.
        "internet" => SocketAddr::from((Ipv4Addr::UNSPECIFIED, discovery::PORT)),
        other => other.parse().context("listen: lan, local, internet or ADDRESS:PORT")?,
    };
    let listener = open(bind).with_context(|| format!("cannot listen on {bind}"))?;
    let bound = listener.local_addr()?;
    let offer = Offer(Arc::new(RwLock::new(Arc::new(first))));
    let current = offer.clone();
    let gate = Gate::new(per_day);
    let counts = gate.clone();
    thread::Builder::new().name("point-traffic".into()).spawn(move || loop {
        thread::sleep(REPORT);
        counts.report();
    })?;
    thread::Builder::new().name("point-server".into()).spawn(move || {
        for accept in listener.incoming() {
            let Ok(stream) = accept else {
                thread::sleep(Duration::from_millis(250));
                continue;
            };
            let (Ok(peer), Ok(own)) = (stream.peer_addr(), stream.local_addr()) else { continue };
            if lan && !wire::same_lan(own, peer) {
                continue;
            }
            let Some(slot) = gate.enter(peer.ip(), Some(&stream), Instant::now()) else { continue };
            let answer = current.0.read().unwrap_or_else(|e| e.into_inner()).clone();
            let _ = thread::Builder::new().name("point-client".into()).stack_size(256 << 10).spawn(move || {
                let end = reply(stream, &answer, &slot);
                let (gate, ip) = (&slot.gate, slot.ip);
                match end {
                    End::Handed => gate.count(|c| {
                        c.handed += 1;
                        c.bytes += answer.len() as u64;
                    }),
                    End::Looked => gate.count(|c| c.looked += 1),
                    End::Refused | End::PushedOut => {}
                    End::Bad => {
                        gate.count(|c| c.bad += 1);
                        gate.strike(ip, Instant::now());
                    }
                    End::Unfinished => {
                        gate.count(|c| c.unfinished += 1);
                        gate.strike(ip, Instant::now());
                    }
                }
            });
        }
    })?;
    if lan {
        discovery::announce_lan();
    }
    Ok((offer, bound))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ask(to: SocketAddr, request: &[u8]) -> Vec<u8> {
        let mut s = TcpStream::connect(to).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(request).unwrap();
        let mut out = vec![];
        let _ = s.read_to_end(&mut out);
        out
    }
    #[test]
    fn the_answer_is_the_documented_frame_and_can_be_replaced() {
        let old = answer(&[5; 32], 4_169_700, &[7; 32], 99, b"file");
        assert_eq!(old.len(), 7 + 116 + 4);
        assert_eq!((num(&old, 39), &old[47..79], num(&old, 79)), (4_169_700, &[7u8; 32][..], 99));
        assert_eq!((&old[87..91], &old[91..123], &old[123..]), (&[0u8, 0, 0, 4][..], &Sha256::digest(b"file")[..], &b"file"[..]));
        let (offer, to) = start("127.0.0.1:0", old.clone(), 1 << 30).unwrap();
        assert_eq!(ask(to, REQUEST), old);
        let new = answer(&[5; 32], 4_171_140, &[8; 32], 100, b"newer file");
        offer.replace(new.clone());
        assert_eq!(ask(to, REQUEST), new);
        for at in 0..REQUEST.len() {
            let mut request = *REQUEST;
            request[at] ^= 1;
            assert!(ask(to, &request).is_empty(), "byte {at}");
        }
    }
    #[test]
    fn silent_clients_are_dropped_and_do_not_shut_others_out() {
        let (_offer, to) = start("127.0.0.1:0", answer(&[5; 32], 1, &[7; 32], 1, b"file"), 1 << 30).unwrap();
        let begin = Instant::now();
        let mut silent: Vec<_> = (0..CLIENTS / 2)
            .map(|_| {
                let mut s = TcpStream::connect(to).unwrap();
                s.write_all(b"GSZ").unwrap();
                s
            })
            .collect();
        thread::sleep(Duration::from_millis(300));
        assert!(!ask(to, REQUEST).is_empty(), "the longest silence makes room");
        for s in &mut silent {
            let _ = s.read(&mut [0; 1]);
        }
        assert!(begin.elapsed() < ASK * 2 + LOOK * 2);
        thread::sleep(Duration::from_millis(200));
        assert!(!ask(to, REQUEST).is_empty());
    }
    #[test]
    fn a_look_costs_nothing_and_one_who_waits_gets_the_file() {
        let answer = answer(&[5; 32], 1, &[7; 32], 1, &(0..600_000u32).map(|i| i as u8).collect::<Vec<_>>());
        let (_offer, to) = start("127.0.0.1:0", answer.clone(), 5_000_000_000).unwrap();
        let look = |to: SocketAddr| {
            let mut s = TcpStream::connect(to).unwrap();
            s.write_all(REQUEST).unwrap();
            let mut head = [0; HEAD];
            s.read_exact(&mut head).unwrap();
            assert_eq!(head[..], answer[..HEAD]);
        };
        for _ in 0..30 {
            look(to);
        }
        assert_eq!(ask(to, REQUEST), answer);
    }
    #[test]
    fn who_only_looks_keeps_files_and_is_not_blocked() {
        let (g, begin) = (Gate::new(5_000_000_000), Instant::now());
        let a = ip("192.0.2.1");
        // Twenty wallets behind one address for a day, each every ten minutes.
        for n in 0..20 * 144u64 {
            let now = begin + Duration::from_secs(n * 30);
            assert!(g.enter(a, None, now).is_some() && g.look(a, now), "look {n}");
        }
        let now = begin + Duration::from_secs(86_400);
        assert!(g.allow(a, 560_000, now));
        let left = g.book().budget;
        assert!(g.allow(a, 560_000, now));
        g.give_back(560_000);
        assert_eq!(g.book().budget, left);
        // A flood of looks ends.
        assert_eq!((0..1000).filter(|_| g.look(a, now)).count(), LOOKS as usize);
    }
    fn ip(t: &str) -> IpAddr {
        t.parse().unwrap()
    }
    #[test]
    fn places_are_counted_by_client() {
        let (g, now) = (Gate::new(1 << 30), Instant::now());
        let take = |t: &str| g.enter(ip(t), None, now);
        let first = take("2001:db8:1:2::1");
        let _second = take("2001:db8:1:2:ffff::9");
        assert!(first.is_some() && take("2001:db8:1:2::3").is_none());
        drop(first);
        assert!(take("2001:db8:1:2::3").is_some());
        let (_a, _b) = (take("::ffff:192.0.2.1"), take("192.0.2.1"));
        assert!(take("192.0.2.1").is_none() && take("192.0.2.2").is_some());
        // Many addresses: all places are taken, not one more.
        let held: Vec<_> = (0..200u8).filter_map(|i| take(&format!("198.51.100.{i}"))).collect();
        assert_eq!(held.len() + 3, CLIENTS);
        drop(held);
        assert!(take("203.0.113.1").is_some());
    }
    #[test]
    fn one_client_gets_a_dozen_files_and_then_one_in_five_minutes() {
        let (g, now) = (Gate::new(1 << 40), Instant::now());
        let a = ip("192.0.2.1");
        let got = |at| (0..100).filter(|_| g.allow(a, 340_000, at)).count();
        assert_eq!(got(now), 12);
        assert_eq!(got(now + Duration::from_secs(301)), 1);
        assert!(g.allow(ip("192.0.2.2"), 340_000, now), "another client is not touched");
        assert_eq!(got(now + Duration::from_secs(86_400)), 12);
        // A proxy on this computer speaks for many.
        assert_eq!((0..100).filter(|_| g.allow(ip("127.0.0.1"), 340_000, now)).count(), 100);
    }
    #[test]
    fn all_clients_together_stay_within_the_traffic_of_a_day() {
        let (day, begin) = (1_000_000_000u64, Instant::now());
        let g = Gate::new(day);
        let mut sent = 0u64;
        // Five hundred new addresses every minute for a day.
        for minute in 0..1440u64 {
            for n in 0..500u64 {
                let who = Ipv4Addr::from(0x0b00_0000 + (minute * 500 + n) as u32);
                sent += 340_000 * u64::from(g.allow(who.into(), 340_000, begin + Duration::from_secs(minute * 60)));
            }
        }
        assert!(sent <= day + day / 24 && sent > day * 9 / 10, "{sent}");
        let b = g.book();
        assert!(b.clients.len() <= REMEMBER && b.counts.over_traffic > 0);
    }
    #[test]
    fn garbage_and_silence_make_a_client_wait() {
        let (g, now) = (Gate::new(1 << 30), Instant::now());
        let a = ip("192.0.2.1");
        for _ in 0..4 {
            g.strike(a, now);
        }
        assert!(g.enter(a, None, now).is_some());
        g.strike(a, now);
        assert!(g.enter(a, None, now).is_none() && g.enter(ip("192.0.2.2"), None, now).is_some());
        assert!(g.enter(a, None, now + BLOCK).is_some());
        // One slow transfer an hour is a bad line, not an attack.
        let b = ip("192.0.2.3");
        for hour in 0..24 {
            g.strike(b, now + Duration::from_secs(hour * 3600));
        }
        assert!(g.enter(b, None, now + Duration::from_secs(24 * 3600)).is_some());
    }
    #[test]
    fn a_newcomer_takes_the_place_of_the_longest_silence_but_not_of_a_transfer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (g, now) = (Gate::new(1 << 30), Instant::now());
        let line = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let slots: Vec<_> = (0..CLIENTS as u8).map(|i| g.enter(ip(&format!("198.51.100.{i}")), Some(&line), now).unwrap()).collect();
        assert!(slots[0].keep(), "the first has asked");
        let new = g.enter(ip("203.0.113.1"), Some(&line), now).unwrap();
        assert!(slots[0].keep() && !slots[1].keep() && slots[2].keep() && new.keep());
        assert_eq!(g.book().active.len(), CLIENTS);
        assert!(slots.iter().skip(2).all(Slot::keep));
        assert!(g.enter(ip("203.0.113.2"), Some(&line), now).is_none(), "every place is a transfer");
        drop(slots);
        assert_eq!(g.book().active.len(), 1);
    }
}
