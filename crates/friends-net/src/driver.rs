//! [`Net`]: the thread that runs a [`Friends`].
//!
//! It wakes up when something happens (a call, a relay's answer) or when something is due, looks
//! at everything once ([`Driver::turn`]) and sleeps again.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use n0te_friends::parcel::{MAX_PARCEL, RELAY_PIECE};
use n0te_friends::{Dispatch, Endpoint, Error, Event, FileOffer, Friends, Mailbox, Millis, Outcome, PersonId, Received, Target, Way, WayKind};
use tokio::runtime::Handle;

use crate::address::{NONE, Relay};
use crate::drive::{Bad, Done, Job, Store, Worker, lying};
use crate::plan::{self, Address, Asks, When, order};
use crate::relay::{Health, Note, Pool, Work};
use crate::nostr::Found;
use crate::session::{Asked, Group, Kept};
use crate::state::{Disk, Fetch, Give, Lying, Mark, Rest, Seen, State, What, mark};
use crate::{Clock, Pace, RELAYS, system_clock};

const MINUTE: Millis = 60_000;
const HOUR: Millis = 60 * MINUTE;
const DAY: Millis = 24 * HOUR;
/// What a look into the mailboxes may bring per relay; the rest comes next time.
const BUDGET: usize = 8 << 20;
const BUDGET_METERED: usize = 2 << 20;
/// Parcels fetched from friends' Drives per hour.
const FETCH_HOUR: usize = 64 << 20;
const FETCH_HOUR_METERED: usize = 8 << 20;
const FETCHES: usize = 200;
/// How long things lie in Drive if nobody confirms them.
const LIES: Millis = 30 * DAY;
/// From this size on a parcel goes into Drive, if one is linked: more than four pieces at three
/// free relays each would be a lot to ask of them.
const BIG: usize = 4 * (RELAY_PIECE - 100);
/// What a person says among their relays who fetches nothing from friends' Drives.
const NO_DRIVE: &str = "-drive";
/// Relays the user can write down.
pub const OWN_RELAYS: usize = 7;
/// A dispatch that nobody ever answered.
const LOST: Millis = 20 * MINUTE;
/// From how many seconds on a wrong clock is mentioned.
const CLOCK_OFF: i64 = 300;
/// Between two writings of the driver's notes.
const SAVE_PAUSE: Duration = Duration::from_secs(5);

/// How much is done without being asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Nothing by itself: only what is given to it, and [`Net::round`]. For an app in the
    /// background; the system wakes it now and then.
    #[default]
    Asleep,
    /// Connections to a few relays stay open, everything comes at once. For a service on a
    /// computer, an app in the foreground, and "Sofort".
    Awake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    pub online: bool,
    /// Mobile data: files are not put into Drive, and less is fetched at once.
    pub metered: bool,
}

/// News about files going over Drive.
#[derive(Debug, Clone, PartialEq)]
pub enum FileNote {
    Progress { hash: [u8; 32], done: u64, total: u64, giving: bool },
    /// It lies where [`Net::take_file`] was told to put it.
    Here { person: PersonId, hash: [u8; 32], path: PathBuf },
    /// It couldn't be fetched. `gone`: not from this place any more, ask again.
    Failed { person: PersonId, hash: [u8; 32], gone: bool },
    /// A file for a friend lies in Drive (true), or can't be put there.
    Given { person: PersonId, hash: [u8; 32], ok: bool },
}

/// What the app hears. Called from the driver's thread, without any lock held.
pub trait Host: Send + Sync {
    /// Everything [`Friends::events`] says, except what is dealt with here
    /// ([`Event::Lies`], [`Event::FileTaken`]).
    fn event(&self, _: Event) {}
    fn file(&self, _: FileNote) {}
    /// [`Net::status`] changed.
    fn status(&self) {}
}

/// Ways the engine has itself: connections between devices.
pub trait Road: Send + Sync {
    /// Those that are open now.
    fn ways(&self) -> Vec<Box<dyn Way>>;
    /// Sends a dispatch for one of them; [`Net::sent`] says how it went.
    fn send(&self, d: Dispatch);
}

pub struct Config {
    /// Where the driver keeps its notes (a folder of its own).
    pub dir: PathBuf,
    pub relays: Vec<Relay>,
    pub pace: Pace,
    pub clock: Clock,
    pub tls: Arc<rustls::ClientConfig>,
    /// Where files shared from Drive are read.
    pub shared: Vec<String>,
    /// Relays on this machine count too (tests).
    #[doc(hidden)]
    pub local: bool,
}

impl Config {
    pub fn new(dir: &Path) -> Config {
        let mut tls = n0te_cloud::backend::http::tls();
        tls.alpn_protocols = vec![b"http/1.1".to_vec()];
        Config {
            dir: dir.to_path_buf(),
            relays: RELAYS.iter().filter_map(|r| Relay::parse(r)).collect(),
            pace: Pace::default(),
            clock: system_clock(),
            tls: Arc::new(tls),
            shared: n0te_cloud::backend::gdrive::SHARED.iter().map(|s| s.to_string()).collect(),
            local: false,
        }
    }
}

/// What a [`Net::round`] brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Round {
    /// Messages that came in it.
    pub messages: usize,
    /// Own messages that haven't reached everybody.
    pub waiting: usize,
    /// Everything was asked and sent; else the time was up first.
    pub finished: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayState {
    /// Not used so far.
    Unknown,
    Good,
    /// On the line right now.
    Line,
    /// Left alone until then.
    Rests(Millis),
    /// Is asked, but doesn't get anything: it refuses or forgets what it is given.
    OnlyReads,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RelayStatus {
    pub name: String,
    /// The user's own entry.
    pub own: bool,
    pub state: RelayState,
    /// When it last did what it should (0: never since the start).
    pub last_ok: Millis,
    /// What was wrong, in a few words.
    pub trouble: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DriveStatus {
    /// Things of ours lying there now.
    pub things: usize,
    pub bytes: u64,
    /// The account is full or doesn't allow links: not tried again before then.
    pub rests: Option<Millis>,
}

/// For the settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Status {
    pub relays: Vec<RelayStatus>,
    pub drive: DriveStatus,
    /// This device's clock seems to be wrong by so many seconds (else 0).
    pub clock_off: i64,
    /// A mistake in the driver ended it: start it again.
    pub stopped: bool,
}

pub(crate) enum Msg {
    /// Something changed in [`Friends`].
    Poke,
    Relay(Note),
    Drive(Done),
    Got { from: Endpoint, bytes: Vec<u8> },
    Met(Endpoint),
    Sent(u64, Outcome),
    Mode(Mode),
    Network(Network),
    Store(Option<Arc<dyn Store>>),
    Road(Arc<dyn Road>),
    Round(Duration, Sender<Round>),
    Give(Give),
    Take { person: PersonId, offer: FileOffer, place: String, to: PathBuf },
    Stop,
}

struct Inner {
    tx: Sender<Msg>,
    status: Arc<Mutex<Status>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
    }
}

/// Runs a [`Friends`] over the network. Cloning gives another handle; the last one gone stops it.
#[derive(Clone)]
pub struct Net(Arc<Inner>);

impl Net {
    /// Starts it, asleep and online. Nothing happens on the network before there is a friend or
    /// a code. The app may use `friends` itself; after every change it calls [`Net::poke`].
    pub fn start(friends: Arc<Mutex<Friends>>, config: Config, rt: Handle, host: Arc<dyn Host>) -> std::io::Result<Net> {
        let (tx, rx) = channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let driver = Driver::new(friends, config, rt, host, tx.clone(), status.clone());
        let (host, after) = (driver.host.clone(), status.clone());
        let run = move || {
            // A mistake in here ends here: whoever uses this hears of it and nothing else stops.
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| driver.run(&rx))).is_err() {
                after.lock().unwrap_or_else(|e| e.into_inner()).stopped = true;
                host.status();
            }
        };
        let thread = std::thread::Builder::new().name("n0te-friends".into()).spawn(run)?;
        Ok(Net(Arc::new(Inner { tx, status, thread: Mutex::new(Some(thread)) })))
    }

    fn say(&self, m: Msg) {
        let _ = self.0.tx.send(m);
    }

    /// Something changed in [`Friends`] (a message, a friend, a setting): look what to do.
    pub fn poke(&self) {
        self.say(Msg::Poke);
    }
    pub fn mode(&self, m: Mode) {
        self.say(Msg::Mode(m));
    }
    /// Also when the network is another one now, though the values are the same.
    pub fn network(&self, n: Network) {
        self.say(Msg::Network(n));
    }
    /// The user's Drive, if it is linked.
    pub fn drive(&self, s: Option<Arc<dyn Store>>) {
        self.say(Msg::Store(s));
    }
    pub fn road(&self, r: Arc<dyn Road>) {
        self.say(Msg::Road(r));
    }

    /// Bytes from the device `from` at the other end of a connection (its authenticated id).
    pub fn got(&self, from: Endpoint, bytes: Vec<u8>) {
        self.say(Msg::Got { from, bytes });
    }
    /// A connection with this device is open.
    pub fn met(&self, e: Endpoint) {
        self.say(Msg::Met(e));
    }
    /// How a dispatch of a [`Road`] went.
    pub fn sent(&self, ticket: u64, how: Outcome) {
        self.say(Msg::Sent(ticket, how));
    }

    /// Looks into all mailboxes once and sends what waits; returns when that is done or `budget`
    /// is over. For the moments the system gives an app in the background. Blocks (don't hold the
    /// lock on [`Friends`]).
    pub fn round(&self, budget: Duration) -> Round {
        let (tx, rx) = channel();
        self.say(Msg::Round(budget, tx));
        rx.recv_timeout(budget + Duration::from_secs(5)).unwrap_or_default()
    }

    /// How often the system should wake the app for a [`Net::round`]: None while there is nobody
    /// who could write (then it shouldn't at all).
    pub fn wants_waking(friends: &mut Friends, now: Millis) -> Option<Duration> {
        let s = friends.settings();
        let anything = s.on && s.relays;
        (anything && !friends.mailboxes(now).is_empty()).then_some(Duration::from_secs(15 * 60))
    }

    /// A friend asked for a file ([`Event::FileWanted`]): it goes into Drive, sealed, and they
    /// are told. With mobile data it waits. The file has to stay where it is until then.
    pub fn give_file(&self, person: PersonId, offer: FileOffer, path: &Path) {
        self.say(Msg::Give(Give { person, offer, path: path.to_path_buf(), since: 0, tries: 0, next: 0 }));
    }
    /// A file we asked for lies at `place` ([`Event::FileReady`]): fetches it to `to`.
    pub fn take_file(&self, person: PersonId, offer: FileOffer, place: &str, to: &Path) {
        self.say(Msg::Take { person, offer, place: place.into(), to: to.to_path_buf() });
    }

    pub fn status(&self) -> Status {
        self.0.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Stops and waits until everything is written down.
    pub fn stop(&self) {
        self.say(Msg::Stop);
        if let Some(t) = self.0.thread.lock().unwrap().take() {
            let _ = t.join();
        }
    }
}

/// Which relays someone reads who said `hints`.
fn reads(hints: &[String], usual: &[Relay], local: bool) -> Vec<Relay> {
    if hints.iter().all(|h| h == NO_DRIVE) {
        return usual.to_vec();
    }
    // Something we can't read is something we can't reach: no other relay is taken instead, they
    // wouldn't look there.
    hints.iter().filter_map(|h| Relay::read(h, local)).collect()
}

/// The relays as [`Friends::pump`] sees them.
struct RelayWay<'a> {
    relay: &'a Relay,
    all: &'a Orders<'a>,
}

type Cached = HashMap<(Address, Vec<String>), Vec<Relay>>;

struct Orders<'a> {
    usual: &'a [Relay],
    local: bool,
    /// Those that take something now.
    open: HashSet<&'a Relay>,
    /// By address and hints.
    cache: RefCell<Cached>,
}

impl Orders<'_> {
    fn place(&self, relay: &Relay, to: &Target) -> Option<usize> {
        // A group's mailbox is at the usual relays: its members don't know each other's lists.
        let hints: &[String] = if to.person.is_some() { &to.hints } else { &[] };
        let mut c = self.cache.borrow_mut();
        let o = c.entry((to.address, hints.to_vec())).or_insert_with(|| order(&to.address, &reads(hints, self.usual, self.local)));
        o.iter().filter(|r| self.open.contains(r)).position(|r| r == relay)
    }
}

impl Way for RelayWay<'_> {
    fn id(&self) -> String {
        format!("relay:{}", self.relay)
    }
    fn kind(&self) -> WayKind {
        WayKind::Relay
    }
    fn limit(&self) -> usize {
        RELAY_PIECE
    }
    fn delay(&self) -> Millis {
        2000
    }
    fn rank(&self, to: &Target) -> u64 {
        self.all.place(self.relay, to).unwrap_or(99) as u64
    }
    fn reaches(&self, to: &Target) -> bool {
        self.all.place(self.relay, to).is_some()
    }
}

struct DriveWay;

impl Way for DriveWay {
    fn id(&self) -> String {
        "drive".into()
    }
    fn kind(&self) -> WayKind {
        WayKind::Drive
    }
    fn limit(&self) -> usize {
        MAX_PARCEL
    }
    fn least(&self) -> usize {
        BIG
    }
    fn delay(&self) -> Millis {
        20_000
    }
    fn reaches(&self, to: &Target) -> bool {
        !to.hints.iter().any(|h| h == NO_DRIVE)
    }
}

struct Driver {
    friends: Arc<Mutex<Friends>>,
    host: Arc<dyn Host>,
    usual: Vec<Relay>,
    local: bool,
    pace: Pace,
    clock: Clock,
    disk: Disk,
    state: State,
    seen: Seen,
    pool: Pool,
    drive: Worker,
    drive_rests: Millis,
    roads: Vec<Arc<dyn Road>>,
    mode: Mode,
    network: Network,
    /// What is under way over a relay or Drive: its latest ticket, and since when.
    out: HashMap<([u8; 16], String), (u64, Millis)>,
    asking: BTreeSet<(Relay, Address)>,
    /// The look into the mailboxes going on: when it began, and when the one before began
    /// (seconds).
    round: Option<(u64, u64)>,
    /// The latest time under which something was noted as asked.
    stamp: u64,
    /// It has only just begun.
    fresh: bool,
    /// Mailboxes where it found only a part of something.
    broken: BTreeSet<Address>,
    line: BTreeMap<Relay, Vec<Address>>,
    /// The addresses in use at the last turn.
    known: BTreeSet<Address>,
    /// Someone waits for the end of a round: until when, whom to tell, what it brought.
    waiting: Vec<(Instant, Sender<Round>, Round)>,
    /// Bytes fetched from friends' Drives since then.
    fetched: (Millis, usize),
    fetching: HashSet<String>,
    giving: bool,
    removing: HashSet<String>,
    /// Drive didn't let something be removed: not again before then.
    remove_after: Millis,
    /// For the app, once no lock is held.
    notes: Vec<FileNote>,
    /// The connections belong to a network that is gone.
    renew: bool,
    /// Not everything could be asked: the relays for it don't answer.
    stuck: bool,
    /// The world's clock minus this device's in seconds, if that is worth mentioning.
    week_off: i64,
    /// Relays that were only asked for the time.
    second: BTreeSet<Relay>,
    status: Arc<Mutex<Status>>,
    changed: bool,
    dirty: bool,
    seen_dirty: bool,
    saved: Instant,
    /// When to look again at the latest.
    next: Option<Millis>,
}

impl Driver {
    fn new(friends: Arc<Mutex<Friends>>, c: Config, rt: Handle, host: Arc<dyn Host>, tx: Sender<Msg>, status: Arc<Mutex<Status>>) -> Driver {
        let disk = Disk::new(&c.dir);
        let (state, seen) = disk.load();
        let tmp = c.dir.join("tmp");
        let _ = std::fs::remove_dir_all(&tmp);
        let pool = Pool::new(rt, c.tls, c.pace.clone(), c.clock.clone(), tx.clone());
        pool.offset.store(state.offset, Relaxed);
        // (A look right after the last one, by a driver before this: also a new one.)
        let stamp = state.asks.latest();
        Driver {
            friends,
            host,
            usual: c.relays,
            local: c.local,
            pool,
            drive: Worker::new(c.shared, tmp, tx),
            pace: c.pace,
            clock: c.clock,
            disk,
            state,
            seen,
            drive_rests: 0,
            roads: vec![],
            mode: Mode::Asleep,
            network: Network { online: true, metered: false },
            out: HashMap::new(),
            asking: BTreeSet::new(),
            round: None,
            stamp,
            fresh: false,
            broken: BTreeSet::new(),
            line: BTreeMap::new(),
            known: BTreeSet::new(),
            waiting: vec![],
            fetched: (0, 0),
            fetching: HashSet::new(),
            giving: false,
            removing: HashSet::new(),
            remove_after: 0,
            notes: vec![],
            renew: false,
            stuck: false,
            week_off: 0,
            second: BTreeSet::new(),
            status,
            changed: false,
            dirty: false,
            seen_dirty: false,
            saved: Instant::now(),
            next: None,
        }
    }

    fn run(mut self, rx: &Receiver<Msg>) {
        self.turn();
        loop {
            let now = (self.clock)();
            let wait = self.next.map(|n| Duration::from_millis(n.saturating_sub(now).max(20)));
            // Someone's time runs out by the real clock, whatever ours says.
            let end = self.waiting.iter().map(|w| w.0.saturating_duration_since(Instant::now())).min();
            let first = match wait.into_iter().chain(end).min() {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(d) => rx.recv_timeout(d),
            };
            let more = match first {
                Ok(m) => self.take(m) && rx.try_iter().take(1000).collect::<Vec<_>>().into_iter().all(|m| self.take(m)),
                Err(RecvTimeoutError::Timeout) => true,
                Err(RecvTimeoutError::Disconnected) => false,
            };
            if !more {
                break;
            }
            self.turn();
        }
        self.pool.close();
        self.save(true);
    }

    /// Something happened. False: the end.
    fn take(&mut self, m: Msg) -> bool {
        let now = (self.clock)();
        match m {
            Msg::Stop => return false,
            Msg::Poke => {}
            Msg::Relay(n) => self.relay_says(n, now),
            Msg::Drive(d) => self.drive_says(d, now),
            Msg::Got { from, bytes } => {
                let _ = self.friends().receive(&bytes, Some(&from), now);
            }
            Msg::Met(e) => {
                let _ = self.friends().met(&e, now);
            }
            Msg::Sent(ticket, how) => {
                let _ = self.friends().sent(ticket, how, now);
            }
            Msg::Mode(m) => {
                if m == Mode::Awake && self.mode == Mode::Asleep && now / 1000 > self.state.last_round + 60 {
                    self.begin(now);
                }
                self.mode = m;
            }
            Msg::Network(n) => {
                self.network = n;
                if n.online {
                    self.pool.wake_up();
                }
                // Lines of the old network are dead, though nobody says so yet: they begin anew.
                self.renew = true;
                self.second.clear();
            }
            Msg::Store(s) => {
                self.drive.store = s;
                self.drive_rests = 0;
            }
            Msg::Road(r) => self.roads.push(r),
            Msg::Round(budget, tx) => {
                self.waiting.push((Instant::now() + budget, tx, Round::default()));
                self.begin(now);
            }
            Msg::Give(mut g) => {
                g.since = now;
                self.state.gives.retain(|x| (x.person, x.offer.hash) != (g.person, g.offer.hash));
                self.state.gives.push(g);
                self.dirty = true;
            }
            Msg::Take { person, offer, place, to } => self.drive.give(Job::Take { person, offer, place, to }),
        }
        true
    }

    fn friends(&self) -> MutexGuard<'_, Friends> {
        self.friends.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A look into all mailboxes begins.
    fn begin(&mut self, now: Millis) {
        let now = now / 1000;
        let last = match self.state.last_round {
            0 => now,
            t => t.min(now),
        };
        // What was asked earlier in this same second is asked again.
        let from = if self.stamp >= now && self.stamp < now + 60 { self.stamp + 1 } else { now };
        (self.round, self.fresh) = (Some((from, last)), true);
        self.broken.clear();
        self.state.last_round = now;
        self.dirty = true;
    }

    // --- answers ---

    fn relay_says(&mut self, n: Note, now: Millis) {
        match n {
            Note::Sent { relay, item, kept } => {
                let how = match kept {
                    Some(Kept::Yes) => Outcome::Stored,
                    Some(Kept::Never) => Outcome::Refused,
                    _ => Outcome::Failed,
                };
                if let Some((ticket, _)) = self.out.remove(&(item, format!("relay:{relay}"))) {
                    let _ = self.friends().sent(ticket, how, now);
                }
            }
            Note::Asked { relay, groups, answer } => {
                for a in groups.iter().flat_map(|g| &g.addresses) {
                    self.asking.remove(&(relay.clone(), *a));
                }
                let Some(Asked { found, left, at }) = answer else {
                    // What was left from last time stays left.
                    self.rest(&relay, groups.into_iter().filter(|g| g.until.is_some()));
                    return;
                };
                self.stamp = self.round.map_or(0, |r| r.0).max(now / 1000);
                for g in groups.iter().filter(|g| g.until.is_none()) {
                    for a in &g.addresses {
                        self.state.asks.set(&relay, *a, When { here: self.stamp, there: at });
                    }
                }
                self.rest(&relay, left.into_iter());
                self.dirty = true;
                self.wires(found, now);
            }
            Note::Heard(found) => self.wires(found, now),
            // It begins with the letters again, and then the line, if it is still wanted.
            Note::Lost(relay) => {
                if let Some(l) = self.line.get_mut(&relay) {
                    l.clear();
                }
            }
            Note::Changed { line } => {
                // Back after a while: what came in between lies at other relays too.
                if line && self.round.is_none() && now / 1000 > self.state.last_round + 600 {
                    self.begin(now);
                }
            }
        }
    }

    fn rest(&mut self, relay: &Relay, left: impl Iterator<Item = Group>) {
        for g in left {
            self.state.rests.push(Rest { relay: relay.name().into(), since: g.since, until: g.until, addresses: g.addresses });
        }
        let n = self.state.rests.len();
        self.state.rests.drain(..n.saturating_sub(32));
    }

    /// Blocks from relays, the oldest first.
    fn wires(&mut self, found: Vec<Found>, now: Millis) {
        let friends = self.friends.clone();
        let mut f = friends.lock().unwrap_or_else(|e| e.into_inner());
        if !f.settings().on {
            // Just switched off: it is still there when it is switched on again.
            return;
        }
        let mut again: Vec<(Mark, Vec<u8>)> = vec![];
        let mut parts: HashMap<[u8; 16], Address> = HashMap::new();
        for Found { address, wire: w, .. } in found {
            let m = mark(&w);
            if self.seen.has(&m) {
                continue;
            }
            let r = f.receive(&w, None, now);
            match r {
                Ok(Received::Piece(set)) => drop(parts.insert(set, address)),
                Ok(Received::Last(set)) => drop(parts.remove(&set)),
                _ => {}
            }
            match r {
                // Perhaps what makes it readable (a new device's card) comes only after it.
                Err(Error::NotAllowed | Error::Unknown) => again.push((m, w)),
                r => self.remember(m, &r, now),
            }
        }
        self.broken.extend(parts.into_values());
        for (m, w) in again {
            let r = f.receive(&w, None, now);
            self.remember(m, &r, now);
        }
    }

    fn remember(&mut self, m: Mark, r: &n0te_friends::Result<Received>, now: Millis) {
        let secs = now / 1000;
        match r {
            Ok(Received::Done) => self.seen.done(m, secs),
            Ok(Received::Piece(set)) => self.seen.piece(*set, m),
            Ok(Received::Last(set)) => self.seen.whole(set, m, secs),
            // For later: too much at once, or a later n0te can read it.
            Err(Error::TooMany | Error::Newer | Error::Io(_)) => self.seen.for_now(m),
            Err(_) => self.seen.done(m, secs),
        }
        self.seen_dirty = true;
    }

    fn drive_says(&mut self, d: Done, now: Millis) {
        if !matches!(d, Done::Part { .. }) {
            self.drive.open = self.drive.open.saturating_sub(1);
            self.dirty = true;
        }
        let account = matches!(&d, Done::Put { how: Err(Bad::Account), .. } | Done::Give { how: Err(Bad::Account), .. });
        if account {
            self.drive_rests = now + 6 * HOUR;
        }
        match d {
            Done::Put { item, hash, size, how } => {
                let ticket = self.out.remove(&(item, "drive".into())).map(|t| t.0);
                match how {
                    Ok(t) => {
                        for l in self.state.lying.iter_mut().filter(|l| matches!(l.what, What::Parcel { item: i, .. } if i == item)) {
                            l.gone = true;
                        }
                        self.state.lying.push(Lying { names: t.names, place: t.place.clone(), at: now, bytes: t.bytes, what: What::Parcel { item, hash, size }, gone: false });
                        if let Some(ticket) = ticket {
                            let _ = self.friends().placed(ticket, &t.place, hash, size, now);
                        }
                    }
                    Err(_) => {
                        if let Some(ticket) = ticket {
                            let _ = self.friends().sent(ticket, Outcome::Failed, now);
                        }
                    }
                }
            }
            Done::Fetch { place, how } => {
                self.fetching.remove(&place);
                match how {
                    Ok(bytes) => {
                        self.state.fetches.retain(|f| f.place != place);
                        let _ = self.friends().receive(&bytes, None, now);
                    }
                    Err(Bad::Never) => self.state.fetches.retain(|f| f.place != place),
                    Err(_) => {
                        for f in self.state.fetches.iter_mut().filter(|f| f.place == place) {
                            f.tries += 1;
                            f.next = now + ((5 * MINUTE) << f.tries.min(8)).min(DAY);
                        }
                    }
                }
            }
            Done::Give { person, offer, how } => {
                self.giving = false;
                match how {
                    Ok(t) => {
                        let people: Vec<PersonId> = self.state.gives.iter().filter(|g| g.offer.hash == offer.hash && g.offer.key == offer.key).map(|g| g.person).collect();
                        self.state.gives.retain(|g| g.offer.hash != offer.hash || g.offer.key != offer.key);
                        for p in &people {
                            let ok = self.friends().file_ready(p, &offer.hash, &t.place, now).is_ok();
                            self.notes.push(FileNote::Given { person: *p, hash: offer.hash, ok });
                        }
                        self.state.lying.push(Lying { names: t.names, place: t.place, at: now, bytes: t.bytes, what: What::File { hash: offer.hash, key: offer.key, people }, gone: false });
                    }
                    Err(b) => {
                        for g in self.state.gives.iter_mut().filter(|g| g.offer.hash == offer.hash) {
                            g.tries += 1;
                            g.next = now + ((5 * MINUTE) << g.tries.min(8)).min(DAY);
                        }
                        if b == Bad::Never {
                            self.state.gives.retain(|g| g.offer.hash != offer.hash);
                            self.notes.push(FileNote::Given { person, hash: offer.hash, ok: false });
                        }
                    }
                }
            }
            Done::Part { hash, done, total, giving } => self.notes.push(FileNote::Progress { hash, done, total, giving }),
            Done::Take { person, offer, to, how } => {
                if how.is_ok() {
                    let _ = self.friends().file_taken(&person, &offer.hash, now);
                }
                self.notes.push(match how {
                    Ok(()) => FileNote::Here { person, hash: offer.hash, path: to },
                    Err(b) => FileNote::Failed { person, hash: offer.hash, gone: b == Bad::Never },
                });
            }
            Done::Remove { place, ok } => {
                self.removing.remove(&place);
                if ok {
                    self.state.lying.retain(|l| l.place != place);
                } else {
                    self.remove_after = now + HOUR;
                }
            }
            Done::Sweep { ok } => {
                if !ok {
                    self.state.swept = now.saturating_sub(DAY - HOUR);
                }
            }
        }
    }

    // --- one look at everything ---

    fn turn(&mut self) {
        let now = (self.clock)();
        self.next = None;
        let friends = self.friends.clone();
        let mut f = friends.lock().unwrap_or_else(|e| e.into_inner());
        self.hints(&mut f, now);
        let mut events = f.events();
        self.own_part(&mut events, now);
        // (Empty while there is nobody, or everything is switched off.)
        let boxes = if self.network.online && f.settings().relays { f.mailboxes(now) } else { vec![] };
        if self.renew {
            self.pool.renew();
        }
        // Letters before the line: a relay that hangs up on everybody who wants to stay on the
        // line would take them down with it, every time.
        if self.network.online {
            // (Codes that nobody used are cleared away there when they are over.)
            self.send(&mut f, !boxes.is_empty(), now);
        }
        self.look(&f, &boxes, now);
        let mut more = f.events();
        self.own_part(&mut more, now);
        events.append(&mut more);
        let waiting = f.waiting();
        if waiting > 0 || !boxes.is_empty() || !f.friends().is_empty() {
            let n = f.next(now);
            // Asleep, only what is under way is seen through.
            if self.timers() {
                self.by(n);
            }
        }
        self.clear_up(&mut f, !boxes.is_empty(), now);
        self.show(&mut f, now);
        drop(f);
        // Written down before anybody hears of it.
        self.answer(&events, waiting);
        if std::mem::take(&mut self.changed) {
            self.host.status();
        }
        for e in events {
            self.host.event(e);
        }
        for n in std::mem::take(&mut self.notes) {
            self.host.file(n);
        }
        self.save(false);
    }

    /// Asleep, nothing is done later: the system decides when the next look is.
    fn timers(&self) -> bool {
        self.mode == Mode::Awake || !self.waiting.is_empty()
    }

    fn by(&mut self, t: Millis) {
        self.next = Some(self.next.map_or(t, |n| n.min(t)));
    }

    /// Tells friends which relays are read, if it isn't the usual ones.
    fn hints(&self, f: &mut Friends, now: Millis) {
        let s = f.settings();
        if s.rev == 0 {
            // Nobody ever changed a setting here. A new device of someone's that hasn't heard of
            // their settings yet mustn't take back what the others told friends.
            return;
        }
        let mut hints: Vec<String> = if s.on && s.relays { self.own(&s.relay_list).iter().map(|r| r.name().into()).collect() } else { vec![NONE.into()] };
        if !s.drive {
            hints.push(NO_DRIVE.into());
        }
        let _ = f.set_hints(hints, now);
    }

    /// The relays the user wrote down, if any of it can be read. (Friends are told exactly these;
    /// none: everybody means the usual ones.)
    fn own(&self, list: &[String]) -> Vec<Relay> {
        list.iter().filter_map(|r| Relay::read(r, self.local)).take(OWN_RELAYS).collect()
    }

    /// Events that are for the driver.
    fn own_part(&mut self, events: &mut Vec<Event>, now: Millis) {
        events.retain(|e| match e {
            Event::Lies { place, hash, size, .. } => {
                if self.state.fetches.len() < FETCHES && !self.state.fetches.iter().any(|f| f.place == *place) {
                    self.state.fetches.push(Fetch { place: place.clone(), hash: *hash, size: *size, since: now, tries: 0, next: now });
                    self.dirty = true;
                }
                false
            }
            Event::FileTaken { person, hash } => {
                for l in &mut self.state.lying {
                    if let What::File { hash: h, people, .. } = &mut l.what
                        && h == hash
                    {
                        people.retain(|p| p != person);
                        l.gone |= people.is_empty();
                        self.dirty = true;
                    }
                }
                false
            }
            _ => true,
        });
    }

    /// Mailboxes: the look that is going on, and the line.
    fn look(&mut self, f: &Friends, boxes: &[Mailbox], now: Millis) {
        let own = Some(self.own(&f.settings().relay_list)).filter(|o| !o.is_empty()).unwrap_or_else(|| self.usual.clone());
        let secs = now / 1000;
        let world = secs.saturating_add_signed(self.week_off);
        let health: BTreeMap<Relay, Health> = self.usual.iter().chain(&own).map(|r| (r.clone(), self.pool.health(r))).collect();
        let relays = |m: &Mailbox| {
            let mut o = order(&m.address, if m.group { &self.usual } else { &own });
            // One that takes nothing from us probably takes nothing from friends: looked into last.
            o.sort_by_key(|r| health.get(r).is_some_and(|h| h.there(now) && !h.takes(now)));
            o
        };
        let boxes: Vec<plan::Box> = boxes.iter().map(|m| plan::Box { address: m.address, since: m.since / 1000, week: m.week, current: plan::current(m.week, world), relays: relays(m) }).collect();
        let current: BTreeSet<Address> = boxes.iter().filter(|b| b.current).map(|b| b.address).collect();
        if boxes.is_empty() {
            (self.round, self.stuck) = (None, false);
        } else {
            let all: BTreeSet<Address> = boxes.iter().map(|b| b.address).collect();
            self.state.asks.keep(&all);
            self.state.rests.retain(|r| r.addresses.iter().any(|a| all.contains(a)));
        }
        let awake = self.mode == Mode::Awake;
        if awake && !boxes.is_empty() {
            let every = self.pace.round.as_secs().max(1) * if self.network.metered { 3 } else { 1 };
            let due = self.state.last_round + every;
            if secs >= due || self.state.last_round > secs {
                self.begin(now);
            } else if self.round.is_none() && !current.is_subset(&self.known) {
                // Someone new: only their mailboxes, the others were asked not long ago.
                self.round = Some((self.state.last_round, self.state.last_round));
            } else {
                self.by(due * 1000);
            }
        }
        self.known = current;

        let there: BTreeMap<Relay, Option<Millis>> = boxes.iter().flat_map(|b| &b.relays).map(|r| (r.clone(), health.get(r).and_then(|h| h.back_at(now)))).collect();
        let up = |r: &Relay| there.get(r).is_some_and(Option::is_none);
        if let Some((from, last)) = self.round {
            let asks = plan::round(&boxes, &self.state.asks, &self.asking, &self.broken, from, last, &up);
            let budget = if self.network.metered { BUDGET_METERED } else { BUDGET };
            let mut jobs: BTreeMap<Relay, Vec<Group>> = BTreeMap::new();
            for (r, list) in asks {
                // Two questions at most: those asked not long ago, and the others.
                let (new, old): (Vec<_>, Vec<_>) = list.into_iter().partition(|(_, since)| *since + 3 * 86_400 > secs);
                for part in [new, old].into_iter().filter(|p| !p.is_empty()) {
                    let since = part.iter().map(|p| p.1).min().unwrap_or(0);
                    jobs.entry(r.clone()).or_default().push(Group { since, until: None, addresses: part.into_iter().map(|p| p.0).collect() });
                }
            }
            // What was left over last time, once per look.
            if std::mem::take(&mut self.fresh) {
                for rest in std::mem::take(&mut self.state.rests) {
                    match there.keys().find(|r| r.name() == rest.relay && up(r)) {
                        Some(r) => jobs.entry(r.clone()).or_default().push(Group { since: rest.since, until: rest.until, addresses: rest.addresses }),
                        None => self.state.rests.push(rest),
                    }
                }
            }
            if jobs.is_empty() && self.asking.is_empty() {
                // What couldn't be asked stays open until a relay is back.
                self.stuck = boxes.iter().any(|b| b.current && !b.relays.iter().any(|r| self.state.asks.get(r, &b.address).is_some_and(|w| w.here >= from)));
                if !self.stuck {
                    self.round = None;
                }
            }
            for (r, groups) in jobs {
                self.asking.extend(groups.iter().flat_map(|g| &g.addresses).map(|a| (r.clone(), *a)));
                self.give(f, &r, Work::Ask { groups, budget });
            }
        }

        let want = if awake { plan::line(&boxes, &self.line, &up, &|r| health.get(r).is_some_and(Health::steady)) } else { BTreeMap::new() };
        for r in self.line.keys().filter(|r| !want.contains_key(*r)).cloned().collect::<Vec<_>>() {
            self.give(f, &r, Work::Line(vec![]));
        }
        for (r, l) in &want {
            if self.renew || self.line.get(r) != Some(l) {
                self.give(f, r, Work::Line(l.clone()));
            }
        }
        self.line = want;
        self.renew = false;
        if awake && !boxes.is_empty() {
            // A relay that rests is tried again; and the week ends some time.
            there.values().flatten().for_each(|t| self.by(*t));
            self.by(now + HOUR);
        }
    }

    fn give(&mut self, f: &Friends, r: &Relay, w: Work) {
        let own = f.settings().relay_list.iter().any(|h| Relay::read(h, self.local).as_ref() == Some(r));
        self.pool.give(r, own, w);
    }

    /// What has to go out.
    fn send(&mut self, f: &mut Friends, codes: bool, now: Millis) {
        let lost = |t: &Millis| now.abs_diff(*t) > LOST;
        self.out.retain(|_, (_, t)| !lost(t));
        let nobody = f.friends().is_empty() && f.groups().iter().all(|g| g.out) && f.pending().is_empty();
        if nobody && self.roads.is_empty() && !codes {
            return;
        }
        // (Own devices tell each other over their own roads even without friends; nobody else is
        // asked for anything then.)
        let mut relays: BTreeSet<Relay> = BTreeSet::new();
        if !nobody {
            relays.extend(self.usual.iter().cloned());
            relays.extend(f.hints().iter().chain(&f.settings().relay_list).filter_map(|h| Relay::read(h, self.local)));
        }
        let go = self.pump(f, &relays, !nobody, now);
        let full = go.len() >= 256;
        for d in go {
            let key = (d.item, d.way.clone());
            if let Some(name) = d.way.strip_prefix("relay:") {
                // Still under way: only the ticket is new.
                if self.out.insert(key, (d.ticket, now)).is_some() {
                    continue;
                }
                let Some(r) = relays.iter().find(|r| r.name() == name) else { continue };
                self.give(f, r, Work::Publish { item: d.item, address: d.to.address, wires: d.wires });
            } else if d.way == "drive" {
                if self.out.insert(key, (d.ticket, now)).is_some() {
                    continue;
                }
                let lies = self.state.lying.iter().find(|l| !l.gone && matches!(l.what, What::Parcel { item, .. } if item == d.item) && now.abs_diff(l.at) < 3 * DAY);
                if let Some((Lying { place, .. }, What::Parcel { hash, size, .. })) = lies.map(|l| (l, &l.what)) {
                    // It lies there, but nobody fetched it: they are told once more.
                    self.out.remove(&(d.item, d.way));
                    let _ = f.placed(d.ticket, place, *hash, *size, now);
                } else if let Some(wire) = d.wires.into_iter().next() {
                    self.drive.give(Job::Put { item: d.item, wire });
                }
            } else {
                // The first road that has this way.
                match self.roads.iter().find(|r| r.ways().iter().any(|w| w.id() == d.way)) {
                    Some(r) => r.send(d),
                    None => drop(f.sent(d.ticket, Outcome::Failed, now)),
                }
            }
        }
        if full {
            self.by(now);
        }
    }

    /// Asks [`Friends`] what to send over the ways there are.
    fn pump(&self, f: &mut Friends, relays: &BTreeSet<Relay>, drive: bool, now: Millis) -> Vec<Dispatch> {
        let orders = Orders { usual: &self.usual, local: self.local, open: relays.iter().filter(|r| self.pool.health(r).takes(now)).collect(), cache: RefCell::default() };
        let mut ways: Vec<Box<dyn Way + '_>> = vec![];
        for r in &self.roads {
            ways.extend(r.ways());
        }
        for relay in &orders.open {
            ways.push(Box::new(RelayWay { relay, all: &orders }));
        }
        if drive && self.drive.store.is_some() && now >= self.drive_rests.min(now + 6 * HOUR) {
            ways.push(Box::new(DriveWay));
        }
        let ways: Vec<&dyn Way> = ways.iter().map(|w| &**w as &dyn Way).collect();
        f.pump(now, &ways)
    }

    /// Drive: what friends put there for us, what they asked for, and what can go.
    fn clear_up(&mut self, f: &mut Friends, somebody: bool, now: Millis) {
        let s = f.settings().clone();
        let on = s.on && self.network.online;
        let old = self.state.fetches.len();
        self.state.fetches.retain(|x| now < x.since + LIES);
        self.dirty |= old != self.state.fetches.len();
        if now.abs_diff(self.fetched.0) > HOUR {
            self.fetched = (now, 0);
        }
        let most = if self.network.metered { FETCH_HOUR_METERED } else { FETCH_HOUR };
        let mut soon: Vec<Millis> = vec![];
        for x in &self.state.fetches {
            if !on || !s.drive || self.fetching.contains(&x.place) {
                continue;
            }
            if x.next > now && x.next - now <= DAY {
                soon.push(x.next);
            } else if self.fetched.1 + x.size as usize <= most {
                self.fetched.1 += x.size as usize;
                self.fetching.insert(x.place.clone());
                self.drive.give(Job::Fetch { place: x.place.clone(), hash: x.hash, size: x.size });
            } else {
                soon.push(self.fetched.0 + HOUR + 1000);
            }
        }

        let ready = self.drive.store.is_some() && now >= self.drive_rests.min(now + 6 * HOUR);
        self.state.gives.retain(|g| now < g.since + LIES);
        // Another friend had it already: it lies there.
        for i in (0..self.state.gives.len()).rev() {
            let g = &self.state.gives[i];
            let there = self.state.lying.iter_mut().find(|l| !l.gone && now < l.at + LIES / 2 && matches!(&l.what, What::File { hash, key, .. } if (hash, key) == (&g.offer.hash, &g.offer.key)));
            if let Some(l) = there
                && let What::File { people, .. } = &mut l.what
            {
                people.push(g.person);
                let ok = f.file_ready(&g.person, &g.offer.hash, &l.place, now).is_ok();
                self.notes.push(FileNote::Given { person: g.person, hash: g.offer.hash, ok });
                self.state.gives.remove(i);
                self.dirty = true;
            }
        }
        if on && s.drive && ready && !self.network.metered && !self.giving {
            match self.state.gives.iter().find(|g| g.next <= now || g.next - now > DAY) {
                Some(g) => {
                    self.giving = true;
                    self.drive.give(Job::Give { person: g.person, offer: g.offer.clone(), path: g.path.clone() });
                }
                None => soon.extend(self.state.gives.iter().map(|g| g.next).min()),
            }
        }
        if self.timers() {
            soon.into_iter().for_each(|t| self.by(t));
        }

        for l in &mut self.state.lying {
            let over = now.abs_diff(l.at) > LIES || matches!(&l.what, What::Parcel { item, .. } if !f.on_its_way(item));
            if over && !l.gone {
                l.gone = true;
                self.dirty = true;
            }
        }
        if self.network.online && self.drive.store.is_some() {
            if now >= self.remove_after.min(now + HOUR) {
                for l in self.state.lying.iter().filter(|l| l.gone) {
                    if self.removing.insert(l.place.clone()) {
                        self.drive.give(Job::Remove { place: l.place.clone(), names: l.names.clone() });
                    }
                }
            }
            // Things this list doesn't know: of a device that is gone, or from before a crash.
            if somebody && s.drive && now.abs_diff(self.state.swept) > DAY {
                self.state.swept = now;
                self.dirty = true;
                self.drive.give(Job::Sweep { before: (now / 1000).saturating_add_signed(self.state.offset).saturating_sub(32 * DAY / 1000) });
            }
        }
    }

    /// What the settings show.
    fn show(&mut self, f: &mut Friends, now: Millis) {
        let s = f.settings().clone();
        let own = self.own(&s.relay_list);
        let list = if own.is_empty() { self.usual.clone() } else { own.clone() };
        let (mut offsets, mut fresh): (Vec<i64>, Vec<i64>) = Default::default();
        let relays = list
            .iter()
            .map(|r| {
                let h = self.pool.health(r);
                offsets.extend(h.offset);
                fresh.extend(h.offset.filter(|_| now.abs_diff(h.told) < HOUR));
                let state = match h.back_at(now) {
                    Some(t) => RelayState::Rests(t),
                    None if h.line => RelayState::Line,
                    None if !h.takes(now) => RelayState::OnlyReads,
                    None if h.last_ok > 0 || h.connected => RelayState::Good,
                    None => RelayState::Unknown,
                };
                RelayStatus { name: r.name().into(), own: !own.is_empty(), state, last_ok: h.last_ok, trouble: h.trouble }
            })
            .collect();
        // One relay may be wrong, or lie; what counts is what two of them agree on (or the only
        // one the user wants).
        let need = list.len().min(2);
        offsets.sort_unstable();
        if let Some(o) = offsets.get(offsets.len() / 2).filter(|o| offsets.iter().filter(|x| x.abs_diff(**o) < CLOCK_OFF as u64).count() >= need) {
            let o = *o;
            if self.state.offset.abs_diff(o) > CLOCK_OFF as u64 {
                // Relays that don't say what time it is were asked for the wrong time.
                self.state.asks = Asks::default();
                self.renew = true;
                if self.round.is_some() || self.mode == Mode::Awake {
                    self.begin(now);
                }
                self.by(now);
            }
            self.state.offset = o;
            self.pool.offset.store(o, Relaxed);
            let off = if o.abs() > CLOCK_OFF { o } else { 0 };
            if self.week_off.abs_diff(off) > CLOCK_OFF as u64 {
                self.week_off = off;
                f.set_clock_off(off * 1000);
                // The mailboxes in use may be others.
                self.by(now);
            } else if fresh.iter().filter(|x| x.abs_diff(o) < CLOCK_OFF as u64).count() >= need {
                // The core counts the time n0te didn't run only if the clock is known to be right
                // now. (What was said before the clock made a leap is older than an hour then.)
                f.set_clock_off(off * 1000);
            }
        } else if offsets.iter().any(|o| o.abs() > CLOCK_OFF) {
            // One relay says this clock is wrong: another one is asked what time it is.
            let other = list.iter().find(|r| !self.second.contains(*r) && self.pool.health(r).offset.is_none()).cloned();
            if let Some(r) = other.filter(|_| self.network.online) {
                self.second.insert(r.clone());
                self.give(f, &r, Work::Ask { groups: vec![], budget: 0 });
            }
        }
        let (things, bytes) = lying(&self.state.lying);
        let rests = Some(self.drive_rests).filter(|t| *t > now && *t - now <= 6 * HOUR);
        let off = self.week_off;
        let new = Status { relays, drive: DriveStatus { things, bytes, rests }, clock_off: -off, stopped: false };
        let mut old = self.status.lock().unwrap();
        if *old != new {
            *old = new;
            self.changed = true;
        }
    }

    /// Tells those who wait for a round.
    fn answer(&mut self, events: &[Event], waiting: usize) {
        let new = events.iter().filter(|e| matches!(e, Event::Message { .. })).count();
        let done = (self.round.is_none() || self.stuck) && self.asking.is_empty() && self.out.is_empty() && self.drive.open == 0;
        let finished = done && !self.stuck && self.network.online;
        let mut told = false;
        self.waiting.retain_mut(|(end, tx, r)| {
            r.messages += new;
            if !done && *end > Instant::now() {
                return true;
            }
            (r.waiting, r.finished) = (waiting, finished);
            let _ = tx.send(*r);
            told = true;
            false
        });
        if told {
            // The system may end the app right after.
            self.save(true);
        }
    }

    fn save(&mut self, at_once: bool) {
        if !self.dirty && !self.seen_dirty {
            return;
        }
        if !at_once && self.saved.elapsed() < SAVE_PAUSE {
            let t = (self.clock)() + SAVE_PAUSE.as_millis() as Millis;
            return self.by(t);
        }
        self.saved = Instant::now();
        let now = (self.clock)() / 1000;
        let mut r = Ok(());
        if std::mem::take(&mut self.dirty) {
            r = self.disk.save(&self.state);
        }
        if std::mem::take(&mut self.seen_dirty) {
            r = r.and(self.disk.save_seen(&mut self.seen, now));
        }
        if let Err(e) = r {
            n0te_platform::diag::error("freunde", format!("Notizen des Netzes: {e}"));
        }
    }
}
