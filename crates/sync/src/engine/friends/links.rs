//! Connections with friends' devices, on an ALPN of their own (an older n0te doesn't answer it),
//! and the way over the sessions with own devices.
//!
//! On a connection everything goes on one-way streams, one thing each: a sealed parcel, the
//! address this device can be reached at, or a file the other side asked for. Every byte from the
//! other end is a stranger's as far as this file is concerned: sizes and times are limited here,
//! what a parcel is worth is for `n0te_friends` to say.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, ConnectionError, RecvStream};
use iroh::{EndpointAddr, TransportAddr};
use n0te_friends::parcel::MAX_PARCEL;
use n0te_friends::{Dispatch, Endpoint, Outcome, Target, Way, WayKind};
use n0te_friends_net::{Net, Road};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;

use super::hub::Cmd;
use super::{Inner, Ours, files};
use crate::proto::{self, Live, Msg};

/// The kinds of streams.
const PARCEL: u8 = 1;
const ADDRESS: u8 = 2;
pub(super) const FILE: u8 = 3;

const ADDRESS_MAX: usize = 4 << 10;
/// What someone may send without being throttled, and how much a second after that.
const BURST: f64 = 16.0 * 1024.0 * 1024.0;
const RATE: f64 = 512.0 * 1024.0;
/// What someone who isn't a friend yet may send: a request is far smaller.
const STRANGER_PARCELS: u32 = 8;
const STRANGER_MAX: usize = 256 << 10;
/// How long they may take to become one.
const STRANGER_TIME: Duration = Duration::from_secs(60);
const STEP: Duration = Duration::from_secs(30);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) struct Link {
    pub id: Endpoint,
    pub conn: Connection,
    /// This side dialled.
    pub mine: bool,
    /// Not known here (yet): someone with a code of ours.
    pub stranger: AtomicBool,
    pub since: Instant,
    parcels: AtomicU32,
    slots: Arc<Semaphore>,
}

impl Link {
    pub fn new(conn: Connection, mine: bool, stranger: bool) -> Arc<Link> {
        Arc::new(Link {
            id: *conn.remote_id().as_bytes(),
            conn,
            mine,
            stranger: AtomicBool::new(stranger),
            since: Instant::now(),
            parcels: AtomicU32::new(0),
            slots: Arc::new(Semaphore::new(8)),
        })
    }

    /// "wifi" (the same network), "direct", or "relay" (iroh's), as it runs now.
    pub fn line(&self) -> &'static str {
        let paths = self.conn.paths();
        match paths.iter().find(|p| p.is_selected()).map(|p| p.remote_addr().clone()) {
            Some(TransportAddr::Ip(a)) if near(&a.ip()) => "wifi",
            Some(TransportAddr::Ip(_)) => "direct",
            _ => "relay",
        }
    }
}

/// Whether an address is of the network here (Tailscale and the like aren't).
fn near(ip: &std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(a) => a.is_private() || a.is_link_local() || a.is_loopback(),
        std::net::IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(a) => near(&a.into()),
            None => a.is_loopback() || a.is_unicast_link_local() || a.is_unique_local(),
        },
    }
}

/// All connections, and what goes over them.
pub(super) struct Links {
    me: Endpoint,
    inner: Weak<Inner>,
    hub: Sender<Cmd>,
    rt: Handle,
    net: OnceLock<Net>,
    map: Mutex<HashMap<Endpoint, Arc<Link>>>,
    /// Own devices that are connected and on the same friends profile.
    own: Mutex<HashSet<Endpoint>>,
    /// Devices something waits for that aren't connected.
    wanted: Mutex<HashSet<Endpoint>>,
}

impl Links {
    pub fn new(me: Endpoint, inner: Weak<Inner>, hub: Sender<Cmd>, rt: Handle) -> Arc<Links> {
        Arc::new(Links { me, inner, hub, rt, net: OnceLock::new(), map: Mutex::default(), own: Mutex::default(), wanted: Mutex::default() })
    }
    pub fn set_net(&self, net: Net) {
        let _ = self.net.set(net);
    }

    pub fn get(&self, e: &Endpoint) -> Option<Arc<Link>> {
        lock(&self.map).get(e).cloned()
    }
    /// Connections with people known here.
    pub fn all(&self) -> Vec<Arc<Link>> {
        lock(&self.map).values().cloned().collect()
    }
    pub fn strangers(&self) -> usize {
        lock(&self.map).values().filter(|l| l.stranger.load(Ordering::Relaxed)).count()
    }
    pub fn own(&self) -> HashSet<Endpoint> {
        lock(&self.own).clone()
    }
    /// An own device came or went. True: something changed.
    pub fn set_own(&self, e: Endpoint, there: bool) -> bool {
        let mut own = lock(&self.own);
        if there { own.insert(e) } else { own.remove(&e) }
    }
    pub fn take_wanted(&self) -> HashSet<Endpoint> {
        std::mem::take(&mut lock(&self.wanted))
    }

    /// Takes a new connection on, unless the one there is to stay: of two that crossed each
    /// other, both sides keep the one the smaller id dialled.
    pub fn add(self: &Arc<Self>, new: Arc<Link>) -> bool {
        let by = |l: &Link| if l.mine { self.me } else { l.id };
        {
            let mut map = lock(&self.map);
            if let Some(old) = map.get(&new.id).filter(|o| o.conn.close_reason().is_none()) {
                if by(old) != by(&new) && by(old) < by(&new) {
                    new.conn.close(2u32.into(), b"duplicate");
                    return false;
                }
                old.conn.close(2u32.into(), b"duplicate");
            }
            map.insert(new.id, new.clone());
        }
        let me = self.clone();
        self.rt.spawn(async move { me.run(new).await });
        true
    }

    pub fn close(&self, e: &Endpoint, why: &'static [u8]) {
        if let Some(l) = lock(&self.map).get(e) {
            l.conn.close(3u32.into(), why);
        }
    }
    pub fn close_all(&self, why: &'static [u8]) {
        for l in lock(&self.map).values() {
            l.conn.close(0u32.into(), why);
        }
    }

    /// Reads until the connection ends.
    async fn run(self: Arc<Self>, link: Arc<Link>) {
        self.read(&link).await;
        // (Nothing happens if the other end closed it.)
        link.conn.close(0u32.into(), b"bye");
        let no = matches!(link.conn.close_reason(), Some(ConnectionError::ApplicationClosed(c)) if c.error_code == 3u32.into());
        let mut map = lock(&self.map);
        // (Another one may have taken its place.)
        let last = map.get(&link.id).is_some_and(|l| Arc::ptr_eq(l, &link));
        if last {
            map.remove(&link.id);
        }
        drop(map);
        let _ = self.hub.send(Cmd::Ended { id: link.id, last, lived: link.since.elapsed(), no });
    }

    async fn read(&self, link: &Arc<Link>) -> Option<()> {
        let mut left = Allowance::new();
        loop {
            let mut s = link.conn.accept_uni().await.ok()?;
            let mut kind = [0u8; 1];
            tokio::time::timeout(STEP, s.read_exact(&mut kind)).await.ok()?.ok()?;
            let stranger = link.stranger.load(Ordering::Relaxed);
            if stranger && link.since.elapsed() > STRANGER_TIME {
                return None;
            }
            match kind[0] {
                PARCEL => {
                    let max = if stranger { STRANGER_MAX } else { MAX_PARCEL };
                    if stranger && link.parcels.fetch_add(1, Ordering::Relaxed) >= STRANGER_PARCELS {
                        return None;
                    }
                    let b = tokio::time::timeout(STEP * 2, s.read_to_end(max)).await.ok()?.ok()?;
                    left.take(b.len()).await;
                    self.net.get()?.got(link.id, b);
                }
                ADDRESS => {
                    let b = tokio::time::timeout(STEP, s.read_to_end(ADDRESS_MAX)).await.ok()?.ok()?;
                    left.take(ADDRESS_MAX).await;
                    if let Ok(addr) = postcard::from_bytes::<EndpointAddr>(&b)
                        && *addr.id.as_bytes() == link.id
                        && !stranger
                    {
                        let _ = self.hub.send(Cmd::Where(addr));
                    }
                }
                FILE if !stranger => self.take_file(link, s),
                // Something a later n0te says.
                _ => drop(s.stop(0u32.into())),
            }
        }
    }

    /// A file comes beside the parcels, so that a long one doesn't hold them up.
    fn take_file(&self, link: &Arc<Link>, s: RecvStream) {
        if let Some(inner) = self.inner.upgrade()
            && let Some(run) = inner.friends.run()
        {
            let from = link.id;
            self.rt.spawn(async move { files::take(run, from, s).await });
        }
    }

    /// Tells the other end where this device can be reached (also without the internet, in the
    /// same network).
    pub fn tell_where(&self, link: &Arc<Link>, addr: EndpointAddr) {
        let Ok(b) = postcard::to_allocvec(&addr) else { return };
        if b.len() <= ADDRESS_MAX {
            let conn = link.conn.clone();
            self.rt.spawn(async move { send(&conn, ADDRESS, &b).await });
        }
    }

    fn done(&self, ticket: u64, how: Outcome) {
        if let Some(n) = self.net.get() {
            n.sent(ticket, how);
        }
    }

    /// To an own device, over its session.
    pub fn to_own(&self, e: &Endpoint, m: Msg) {
        if let Some(s) = self.inner.upgrade().and_then(|i| i.friends_session(e)) {
            s.send(m);
        }
    }

    /// A sealed parcel over the session with an own device.
    fn over_session(&self, d: &Dispatch) -> bool {
        let own = lock(&self.own).clone();
        let Some(inner) = d.to.endpoints.iter().find(|e| own.contains(*e)).and_then(|_| self.inner.upgrade()) else { return false };
        for e in d.to.endpoints.iter().filter(|e| own.contains(*e)) {
            if let Some(s) = inner.friends_session(e) {
                for w in &d.wires {
                    s.send(ours(&Ours::Parcel(w.clone())));
                }
                return true;
            }
        }
        false
    }
}

/// A message of the friends' own to an own device.
pub(super) fn ours(m: &Ours) -> Msg {
    Msg::Live(proto::encode(&Live::Friends { data: proto::encode(m) }))
}

/// One thing on a stream of its own. True: the other end has all of it.
async fn send(conn: &Connection, kind: u8, data: &[u8]) -> bool {
    let go = async {
        let mut s = conn.open_uni().await.ok()?;
        s.write_all(&[kind]).await.ok()?;
        s.write_all(data).await.ok()?;
        s.finish().ok()?;
        s.stopped().await.ok()?.is_none().then_some(())
    };
    tokio::time::timeout(STEP * 2, go).await.ok().flatten().is_some()
}

/// Everything here as `n0te_friends` sees it: one way, open or not.
pub(super) struct Direct(pub Arc<Links>);

impl Road for Direct {
    fn ways(&self) -> Vec<Box<dyn Way>> {
        vec![Box::new(Direct(self.0.clone()))]
    }
    fn send(&self, d: Dispatch) {
        let me = &self.0;
        if me.over_session(&d) {
            return me.done(d.ticket, Outcome::Handed);
        }
        let link = {
            let map = lock(&me.map);
            d.to.endpoints.iter().find_map(|e| map.get(e).cloned())
        };
        let Some(link) = link else { return me.done(d.ticket, Outcome::Failed) };
        let me = me.clone();
        me.rt.clone().spawn(async move {
            let _slot = link.slots.acquire().await;
            let mut ok = true;
            for w in &d.wires {
                ok = ok && send(&link.conn, PARCEL, w).await;
            }
            me.done(d.ticket, if ok { Outcome::Handed } else { Outcome::Failed });
        });
    }
}

impl Way for Direct {
    fn id(&self) -> String {
        "direct".into()
    }
    fn kind(&self) -> WayKind {
        WayKind::Direct
    }
    fn limit(&self) -> usize {
        MAX_PARCEL
    }
    fn delay(&self) -> n0te_friends::Millis {
        0
    }
    fn reaches(&self, to: &Target) -> bool {
        let me = &self.0;
        if to.endpoints.iter().any(|e| lock(&me.own).contains(e) || lock(&me.map).contains_key(e)) {
            return true;
        }
        // Someone waits for this: worth a try to connect.
        let mut wanted = lock(&me.wanted);
        let before = wanted.len();
        if before < 64 {
            wanted.extend(&to.endpoints);
        }
        if before == 0 && !wanted.is_empty() {
            let _ = me.hub.send(Cmd::Wanted);
        }
        false
    }
}

/// How much someone may still send: a generous start, then a steady trickle. Who sends more
/// waits (the stream isn't read on).
struct Allowance {
    left: f64,
    at: Instant,
}

impl Allowance {
    fn new() -> Allowance {
        Allowance { left: BURST, at: Instant::now() }
    }
    /// How long to wait after `n` more bytes.
    fn charge(&mut self, n: usize, passed: Duration) -> Duration {
        self.left = (self.left + passed.as_secs_f64() * RATE).min(BURST) - n.max(1024) as f64;
        Duration::from_secs_f64((-self.left / RATE).max(0.0))
    }
    async fn take(&mut self, n: usize) {
        let passed = std::mem::replace(&mut self.at, Instant::now()).elapsed();
        let wait = self.charge(n, passed);
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_network_is_told_from_the_rest() {
        for (a, yes) in [("192.168.2.7", true), ("10.0.0.4", true), ("127.0.0.1", true), ("fe80::1", true), ("fd12::1", true), ("::ffff:192.168.0.1", true), ("100.100.1.2", false), ("8.8.8.8", false), ("2a02::1", false)] {
            assert_eq!(near(&a.parse().unwrap()), yes, "{a}");
        }
    }

    #[test]
    fn a_flood_is_slowed_down() {
        let mut a = Allowance::new();
        assert!((0..16).all(|_| a.charge(1 << 20, Duration::ZERO).is_zero()));
        assert_eq!(a.charge(1 << 20, Duration::ZERO), Duration::from_secs(2));
        assert!(a.charge(1024, Duration::from_secs(60)).is_zero());
        // Many tiny ones count too.
        assert!((0..100_000).map(|_| a.charge(1, Duration::ZERO)).max().unwrap() > Duration::from_secs(60));
    }
}
