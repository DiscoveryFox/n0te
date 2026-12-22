//! One task and one connection per relay. A relay that is down or busy is left alone for a while,
//! longer each time; work for it fails at once meanwhile, so that others are tried.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use n0te_friends::Millis;
use rand::Rng;
use rustls::ClientConfig;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, timeout};

use crate::address::Relay;
use crate::driver::Msg;
use crate::nostr::Found;
use crate::session::{Asked, Group, Kept, Session, clock_secs};
use crate::socket::{Trouble, connect};
use crate::{Clock, Pace};

/// How far back the line begins: other clocks are a little off, and it may have been down.
const LINE_BACK: u64 = 3600;
/// So often a relay may say yes and keep nothing before it isn't used for sending for a day.
const FORGIVEN: u32 = 3;
const DAY: Millis = 86_400_000;
/// So many times `Pace::quiet` a line has to hold before the relay counts as good again: one that
/// always hangs up right away would be called again every few seconds.
const HELD: u32 = 3;

#[derive(Debug)]
pub(crate) enum Work {
    Publish { item: [u8; 16], address: [u8; 32], wires: Vec<Vec<u8>> },
    Ask { groups: Vec<Group>, budget: usize },
    /// Stay on the line for these (none: hang up).
    Line(Vec<[u8; 32]>),
    /// Another network: what is connected now is dead.
    Renew,
}

#[derive(Debug)]
pub(crate) enum Note {
    Sent { relay: Relay, item: [u8; 16], kept: Option<Kept> },
    Asked { relay: Relay, groups: Vec<Group>, answer: Option<Asked> },
    Heard(Vec<Found>),
    /// Out of reach or cut off. It has forgotten its line; the driver gives it one again.
    Lost(Relay),
    /// Something about its state changed; `line`: it is on the line since just now.
    Changed { line: bool },
}

/// How a relay is doing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Health {
    failures: u32,
    rest_until: Millis,
    /// The rest was asked for by the relay: a new network doesn't end it.
    slow: bool,
    forgot: u32,
    closed_until: Millis,
    pub connected: bool,
    pub line: bool,
    pub last_ok: Millis,
    pub trouble: String,
    pub clock_wrong: bool,
    /// Its clock minus ours, in seconds.
    pub offset: Option<i64>,
    /// When it said so, by our clock.
    pub told: Millis,
}

impl Health {
    fn rests(&self, now: Millis) -> Option<Millis> {
        // (Longer than any rest: the clock has been put right since.)
        self.rest_until.checked_sub(now).filter(|r| *r > 0 && *r <= DAY)
    }
    /// Whether it can be asked now.
    pub(crate) fn there(&self, now: Millis) -> bool {
        self.rests(now).is_none()
    }
    /// Whether it did what it should when it was last needed (or never was).
    pub(crate) fn steady(&self) -> bool {
        self.failures == 0
    }
    /// Whether it takes something now.
    pub(crate) fn takes(&self, now: Millis) -> bool {
        self.there(now) && !self.closed_until.checked_sub(now).is_some_and(|r| r > 0 && r <= DAY)
    }
    pub(crate) fn back_at(&self, now: Millis) -> Option<Millis> {
        self.rests(now).map(|r| now + r)
    }

    fn went_well(&mut self, now: Millis) {
        (self.failures, self.rest_until, self.slow, self.last_ok, self.clock_wrong) = (0, 0, false, now, false);
        if self.forgot == 0 && self.closed_until == 0 {
            self.trouble.clear();
        }
    }

    fn failed(&mut self, t: &Trouble, pace: &Pace, now: Millis) {
        self.failures += 1;
        self.slow = *t == Trouble::Slow;
        self.clock_wrong = *t == Trouble::Clock;
        self.trouble = t.text();
        let (first, most) = if self.slow { pace.rest_slow } else { pace.rest };
        let r = first.saturating_mul(1 << (self.failures - 1).min(16)).min(most);
        // Not everybody at the same moment.
        self.rest_until = now + r.as_millis() as Millis * rand::rng().random_range(100..=120) / 100;
    }

    fn kept(&mut self, k: Kept, now: Millis) {
        match k {
            Kept::Yes => (self.forgot, self.closed_until) = (0, 0),
            Kept::Forgot => {
                self.forgot += 1;
                self.trouble = "nimmt an, behält aber nichts".into();
                if self.forgot >= FORGIVEN {
                    (self.forgot, self.closed_until) = (0, now + DAY);
                }
            }
            Kept::Closed => {
                self.trouble = "nimmt von uns nichts an".into();
                self.closed_until = now + DAY;
            }
            Kept::No | Kept::Never => {}
        }
    }
}

struct Entry {
    tx: UnboundedSender<Work>,
    task: tokio::task::JoinHandle<()>,
    health: Arc<Mutex<Health>>,
    own: Arc<AtomicBool>,
}

/// All relays in use.
pub(crate) struct Pool {
    pub rt: Handle,
    pub tls: Arc<ClientConfig>,
    pub pace: Pace,
    pub clock: Clock,
    pub out: Sender<Msg>,
    /// The world's clock minus ours in seconds, for relays that don't say what time it is.
    pub offset: Arc<AtomicI64>,
    entries: BTreeMap<Relay, Entry>,
}

impl Pool {
    pub(crate) fn new(rt: Handle, tls: Arc<ClientConfig>, pace: Pace, clock: Clock, out: Sender<Msg>) -> Pool {
        Pool { rt, tls, pace, clock, out, offset: Arc::default(), entries: BTreeMap::new() }
    }

    /// Gives a relay something to do. `own`: the user wrote it down.
    pub(crate) fn give(&mut self, relay: &Relay, own: bool, work: Work) {
        if self.entries.get(relay).is_none_or(|e| e.task.is_finished()) {
            let health = self.entries.remove(relay).map(|e| e.health).unwrap_or_default();
            let (tx, rx) = unbounded_channel();
            let own = Arc::new(AtomicBool::new(own));
            let one = One { relay: relay.clone(), own: own.clone(), offset: self.offset.clone(), tls: self.tls.clone(), pace: self.pace.clone(), clock: self.clock.clone(), out: self.out.clone(), health: health.clone(), rx };
            let task = self.rt.spawn(one.run());
            self.entries.insert(relay.clone(), Entry { tx, task, health, own });
        }
        let e = &self.entries[relay];
        e.own.store(own, Relaxed);
        let _ = e.tx.send(work);
    }

    pub(crate) fn health(&self, relay: &Relay) -> Health {
        self.entries.get(relay).map(|e| e.health.lock().unwrap().clone()).unwrap_or_default()
    }

    /// Connections begin anew.
    pub(crate) fn renew(&self) {
        self.entries.values().for_each(|e| drop(e.tx.send(Work::Renew)));
    }

    /// Another network: what was out of reach may be there now.
    pub(crate) fn wake_up(&mut self) {
        for e in self.entries.values() {
            let mut h = e.health.lock().unwrap();
            if !h.slow {
                (h.failures, h.rest_until) = (0, 0);
            }
        }
    }

    pub(crate) fn close(&mut self) {
        for (_, e) in std::mem::take(&mut self.entries) {
            e.task.abort();
        }
    }
}

struct One {
    relay: Relay,
    own: Arc<AtomicBool>,
    offset: Arc<AtomicI64>,
    tls: Arc<ClientConfig>,
    pace: Pace,
    clock: Clock,
    out: Sender<Msg>,
    health: Arc<Mutex<Health>>,
    rx: UnboundedReceiver<Work>,
}

impl One {
    fn tell(&self, n: Note) {
        let _ = self.out.send(Msg::Relay(n));
    }

    fn change(&self, line: bool, f: impl FnOnce(&mut Health)) {
        f(&mut self.health.lock().unwrap());
        self.tell(Note::Changed { line });
    }

    fn fail(&self, w: Work) {
        match w {
            Work::Publish { item, .. } => self.tell(Note::Sent { relay: self.relay.clone(), item, kept: None }),
            Work::Ask { groups, .. } => self.tell(Note::Asked { relay: self.relay.clone(), groups, answer: None }),
            Work::Line(_) | Work::Renew => {}
        }
    }

    fn failed(&self, t: &Trouble, queue: &mut VecDeque<Work>, line: &mut Vec<[u8; 32]>) {
        n0te_platform::diag::log("freunde", format!("Relay {}: {}", self.relay, t.text()));
        let now = (self.clock)();
        {
            let mut h = self.health.lock().unwrap();
            (h.connected, h.line) = (false, false);
            h.failed(t, &self.pace, now);
        }
        queue.drain(..).for_each(|w| self.fail(w));
        line.clear();
        self.tell(Note::Lost(self.relay.clone()));
    }

    async fn run(mut self) {
        let mut queue: VecDeque<Work> = VecDeque::new();
        let mut line: Vec<[u8; 32]> = vec![];
        loop {
            // (Not connected: nothing to renew.)
            queue.retain(|w| !matches!(w, Work::Renew));
            if queue.is_empty() && line.is_empty() {
                // Nothing to do: no connection, no timer.
                match self.rx.recv().await {
                    None => return,
                    Some(w) => take(w, &mut queue, &mut line),
                }
                continue;
            }
            let now = (self.clock)();
            let rests = self.health.lock().unwrap().rests(now);
            if rests.is_some() {
                // The driver looks for another one, and comes back when the rest is over: it has
                // the letters, which go before the line.
                queue.drain(..).for_each(|w| self.fail(w));
                line.clear();
                continue;
            }
            let (ws, date) = match connect(&self.relay, &self.tls, self.own.load(Relaxed), &self.pace).await {
                Ok(x) => x,
                Err(t) => {
                    self.failed(&t, &mut queue, &mut line);
                    continue;
                }
            };
            let ours = clock_secs(&self.clock);
            let offset = date.map(|d| d as i64 - ours as i64);
            self.change(false, |h| {
                h.connected = true;
                if offset.is_some() {
                    (h.offset, h.told) = (offset, ours * 1000);
                }
            });
            let (relay, pace, clock, world) = (self.relay.clone(), self.pace.clone(), self.clock.clone(), self.offset.clone());
            let mut s = Session::new(ws, &relay, &pace, &clock, offset, &world);
            let r = self.serve(&mut s, &mut queue, &mut line).await;
            self.pass_on(&mut s);
            s.close().await;
            match r {
                Ok(true) => self.change(false, |h| (h.connected, h.line) = (false, false)),
                Ok(false) => return,
                Err(t) => self.failed(&t, &mut queue, &mut line),
            }
        }
    }

    /// Works until there is nothing left to do (true) or nobody left to do it for (false).
    async fn serve(&mut self, s: &mut Session<'_>, queue: &mut VecDeque<Work>, line: &mut Vec<[u8; 32]>) -> Result<bool, Trouble> {
        let mut on: Vec<[u8; 32]> = vec![];
        let since = Instant::now();
        loop {
            while let Ok(w) = self.rx.try_recv() {
                take(w, queue, line);
            }
            self.pass_on(s);
            if let Some(w) = queue.pop_front() {
                if matches!(w, Work::Renew) {
                    return Ok(true);
                }
                self.work(s, w).await?;
                let now = (self.clock)();
                self.health.lock().unwrap().went_well(now);
                continue;
            }
            if *line != on {
                s.listen_to(line, s.now().saturating_sub(LINE_BACK)).await?;
                on = line.clone();
                let up = !on.is_empty();
                self.change(up, |h| h.line = up);
                continue;
            }
            if line.is_empty() {
                // Answers to what just came often go out a moment later.
                match timeout(self.pace.linger, self.rx.recv()).await {
                    Ok(None) => return Ok(false),
                    Err(_) => return Ok(true),
                    Ok(Some(w)) => take(w, queue, line),
                }
                continue;
            }
            tokio::select! {
                w = self.rx.recv() => match w {
                    None => return Ok(false),
                    Some(w) => take(w, queue, line),
                },
                r = s.listen() => {
                    let now = (self.clock)();
                    let mut h = self.health.lock().unwrap();
                    if since.elapsed() > self.pace.quiet * HELD {
                        h.went_well(now);
                    } else if r.is_ok() {
                        h.last_ok = now;
                    }
                    drop(h);
                    r?;
                }
            }
        }
    }

    fn pass_on(&self, s: &mut Session<'_>) {
        if !s.heard.is_empty() {
            self.tell(Note::Heard(std::mem::take(&mut s.heard)));
        }
    }

    async fn work(&mut self, s: &mut Session<'_>, w: Work) -> Result<(), Trouble> {
        let late = || Trouble::Down("dauert zu lange".into());
        match w {
            Work::Publish { item, address, wires } => {
                let r = timeout(self.pace.visit, s.publish(&address, &wires)).await.unwrap_or_else(|_| Err(late()));
                let kept = r.as_ref().ok().copied();
                if let Some(k) = kept {
                    let now = (self.clock)();
                    self.health.lock().unwrap().kept(k, now);
                }
                self.tell(Note::Sent { relay: self.relay.clone(), item, kept });
                r.map(|_| ())
            }
            Work::Ask { groups, budget } => {
                let r = timeout(self.pace.visit * 2, s.ask(&groups, budget)).await.unwrap_or_else(|_| Err(late()));
                let (answer, r) = match r {
                    Ok(a) => (Some(a), Ok(())),
                    Err(t) => (None, Err(t)),
                };
                self.tell(Note::Asked { relay: self.relay.clone(), groups, answer });
                r
            }
            Work::Line(_) | Work::Renew => Ok(()),
        }
    }
}

fn take(w: Work, queue: &mut VecDeque<Work>, line: &mut Vec<[u8; 32]>) {
    match w {
        Work::Line(l) => *line = l,
        // Comes first.
        Work::Renew => queue.push_front(w),
        w => queue.push_back(w),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rests_grow_and_end() {
        let pace = Pace::default();
        let mut h = Health::default();
        assert!(h.there(0) && h.takes(0));
        let mut before = 0;
        for n in 1..20 {
            h.failed(&Trouble::Down("x".into()), &pace, 1000);
            let r = h.rests(1000).unwrap();
            assert!(r >= before * 8 / 10 && r <= 3_600_000 * 12 / 10, "{n}: {r}");
            before = r;
        }
        assert!(!h.there(1000) && h.there(1000 + before));
        h.went_well(5);
        assert!(h.there(5));
        h.failed(&Trouble::Slow, &pace, 1000);
        assert!(h.rests(1000).unwrap() >= 15 * 60_000);
        // The clock was years ahead and has been put right.
        h.failed(&Trouble::Slow, &pace, 100 * DAY);
        assert!(h.there(1000));
    }

    #[test]
    fn who_keeps_nothing_gets_nothing() {
        let mut h = Health::default();
        h.kept(Kept::Forgot, 0);
        h.kept(Kept::Forgot, 0);
        assert!(h.takes(0));
        h.kept(Kept::Yes, 0);
        for _ in 0..FORGIVEN {
            h.kept(Kept::Forgot, 0);
        }
        assert!(!h.takes(10) && h.there(10), "still asked, not used for sending");
        assert!(h.takes(DAY + 10), "a new chance");
        h.kept(Kept::Closed, 0);
        assert!(!h.takes(10));
    }
}
