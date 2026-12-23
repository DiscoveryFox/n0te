//! pkg F3 (1.0): friends in the engine. [`n0te_friends`] knows who and what, [`n0te_friends_net`]
//! carries it over relays and Drive; here are the connections between devices, the person's own
//! devices, files, and what the apps ask for ([`Engine::friends`] and the rest of `api`).
//!
//! Two promises, both tested in `tests/friends.rs`:
//!
//! * **Quiet.** While there is no friend and no code somebody could use there is no connection,
//!   no timer, no request to anybody, and the endpoint doesn't answer to friends at all. Who
//!   never used friends has no folder, no thread, nothing.
//! * **Apart.** The sync only ever drops a note into a channel ([`Part::tell`]). Friends have a
//!   thread (the [`hub`]), a driver and a runtime of their own; when they hang, break or panic,
//!   notebooks open and sync as ever.
//!
//! Kept in `<root>/sync/friends/` (this user only): `person/` (`n0te_friends`: the keys, friends,
//! conversations), `net/` (the driver's notes), `files/`, `notes.json`. A profile that gave way to
//! that of another own device lies beside it as `friends-old-<time>`.

mod alone;
mod api;
mod command;
mod files;
mod hub;
mod links;
mod notes;
mod study;

pub use alone::friends_alone;

use std::sync::mpsc::Sender;
use std::sync::{Condvar, Weak};

use n0te_core::friends::{News, PausedDevice, Removed, Twin};
use n0te_friends::{ChatId, DeviceId, FileOffer, Friends, Millis, PersonId};
use n0te_friends_net::{Clock, Net, Pace, Relay, drive::Store};
use serde::{Deserialize, Serialize};

use super::*;
use hub::Cmd;
use notes::Notes;

/// An older n0te doesn't know this and hangs up.
pub(super) const ALPN: &[u8] = b"n0te/friends/1";

/// For tests and tools: other relays, another clock. Real ones by default.
#[derive(Clone, Default)]
pub struct FriendsOptions {
    pub relays: Option<Vec<Relay>>,
    pub pace: Option<Pace>,
    pub clock: Option<Clock>,
    /// A Drive in place of the linked one.
    pub store: Option<Arc<dyn Store>>,
    /// Where files shared from Drive are read.
    pub shared: Option<Vec<String>>,
    /// Nothing by itself until the app says it is in front ([`Engine::friends_awake`]): phones
    /// and tablets.
    pub asleep: bool,
}

impl FriendsOptions {
    /// How the driver is to run. `local`: an engine that stays on this machine (tests) talks to
    /// nobody it wasn't told of.
    fn config(&self, dir: &Path, local: bool) -> n0te_friends_net::Config {
        let mut c = n0te_friends_net::Config::new(&dir.join("net"));
        if local {
            (c.relays, c.shared, c.local) = (vec![], vec![], true);
        }
        let o = self.clone();
        c.local |= o.relays.is_some();
        c.relays = o.relays.unwrap_or(c.relays);
        c.pace = o.pace.unwrap_or(c.pace);
        c.clock = o.clock.unwrap_or(c.clock);
        c.shared = o.shared.unwrap_or(c.shared);
        c
    }
}

/// What the person's own devices say to each other ([`Live::Friends`]).
#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Ours {
    /// "This device has a friends profile", and is `device` on its list. `weight`: 2 with friends, 1 with a code somebody may
    /// use, 0 with nothing in it.
    Here { person: PersonId, device: DeviceId, name: String, weight: u8, friends: u32 },
    /// "Take me on": a device without one, or whose own gives way (`n0te_friends::NewDevice`).
    Entry { entry: Vec<u8> },
    /// The profile, with its keys and conversations, in pieces.
    Bundle { n: u32, of: u32, bytes: Vec<u8> },
    /// "No": it was taken off the profile, or there are too many.
    No,
    /// A sealed parcel.
    Parcel(Vec<u8>),
    /// A friend wants a file that isn't on the device that heard of it.
    Wanted { person: PersonId, offer: FileOffer },
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // A panic elsewhere must not take the rest along.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// How far the apps are, for a hub that starts later.
#[derive(Debug, Clone, Default)]
struct Around {
    awake: bool,
    online: bool,
    metered: bool,
    /// What the person has open, if n0te is in use here: a notebook's title and the place in it.
    here: Option<(Option<String>, Option<String>)>,
}

/// The engine's friends part ([`Inner::friends`]).
pub(super) struct Part {
    dir: PathBuf,
    opts: FriendsOptions,
    local_only: bool,
    inner: std::sync::OnceLock<Weak<Inner>>,
    hub: Mutex<Option<Sender<Cmd>>>,
    run: Mutex<Option<Arc<Run>>>,
    opened: Condvar,
    /// Why friends don't work here ([`n0te_core::friends::trouble`]).
    trouble: Mutex<&'static str>,
    around: Mutex<Around>,
    closed: AtomicBool,
    paused: Mutex<notes::Paused>,
    /// Pages waiting for their notes ([`Engine::friends_notes`]).
    asking: AtomicU64,
}

/// Friends that are open.
pub(super) struct Run {
    pub friends: Arc<Mutex<Friends>>,
    pub net: Net,
    links: Arc<links::Links>,
    notes: Mutex<Notes>,
    dir: PathBuf,
    hub: Sender<Cmd>,
    rt: tokio::runtime::Handle,
    clock: Clock,
    /// Who shows that they are there, and since when that is known.
    there: Mutex<HashMap<PersonId, There>>,
    typing: Mutex<HashMap<(ChatId, PersonId), Millis>>,
    /// Files on their way here or to friends: bytes so far.
    moving: Mutex<HashMap<[u8; 32], u64>>,
    twin: Mutex<Option<Twin>>,
    /// Held while the user's own word on a device is carried out and noted.
    taking: Mutex<()>,
    drive: AtomicBool,
    removed: AtomicBool,
}

#[derive(Debug, Clone, Default)]
struct There {
    open: String,
    place: String,
    at: Millis,
}

/// How long a word about being there counts (it is said again every [`AGAIN`]).
const THERE: Millis = 11 * n0te_friends::MINUTE;
const AGAIN: Duration = Duration::from_secs(5 * 60);
const TYPING: Millis = 8_000;

/// The sentence for an error of `n0te_friends`.
fn plain(e: n0te_friends::Error) -> Error {
    use n0te_friends::Error as E;
    Error::Invalid(
        match e {
            E::NotACode => "Das ist kein Freundescode von n0te.",
            E::Expired => "Der Code ist abgelaufen. Lass dir einen neuen geben.",
            E::Yourself => "Das ist dein eigener Code.",
            E::Blocked => "Du hast diese Person blockiert.",
            E::TooBig => "Das ist zu groß für eine Nachricht. Schick es als Datei.",
            E::TooMany => "Mehr gehen nicht.",
            E::Empty => "Da ist noch nichts drin.",
            E::NotAllowed => "Das geht hier nicht.",
            E::NoDevice => "Dafür gibt es kein Gerät.",
            E::Unknown => "Das gibt es nicht mehr.",
            E::Changed => "Die Datei hat sich inzwischen geändert.",
            E::Newer => "Dafür braucht n0te ein Update.",
            E::KeyDamaged => "Der Freunde-Schlüssel dieses Geräts ist beschädigt.",
            E::InUse => "Freunde sind schon in einem anderen n0te offen.",
            E::Io(_) => "n0te kann hier gerade nichts speichern.",
            _ => "Das ließ sich nicht lesen.",
        }
        .into(),
    )
}

/// Everybody on the list, this device too.
fn own_ids(f: &Friends) -> HashSet<String> {
    f.my_card().devices.iter().map(|d| d.id.to_string()).collect()
}

/// [`notes::Paused`], in `<root>/sync`.
const PAUSED: &str = "friends-paused.json";

fn hex(b: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(b)
}

fn node(e: &n0te_friends::Endpoint) -> String {
    // (As iroh writes its ids.)
    hex(e)
}

fn endpoint(node: &str) -> Option<n0te_friends::Endpoint> {
    Some(*parse_id(node).ok()?.as_bytes())
}

impl Part {
    pub fn new(root: &Path, opts: FriendsOptions, local_only: bool) -> Part {
        let around = Around { awake: !opts.asleep, online: true, ..Around::default() };
        Part {
            dir: root.join("sync").join("friends"),
            opts,
            local_only,
            inner: std::sync::OnceLock::new(),
            hub: Mutex::new(None),
            run: Mutex::new(None),
            opened: Condvar::new(),
            trouble: Mutex::new(""),
            around: Mutex::new(around),
            // (A n0te without friends: as if they were closed for good; the disk stays as it is.)
            closed: AtomicBool::new(!n0te_core::friends::enabled()),
            // (Without friends sync rests with nobody.)
            paused: Mutex::new(if n0te_core::friends::enabled() { notes::Paused::read(&root.join("sync").join(PAUSED)) } else { notes::Paused::default() }),
            asking: AtomicU64::new(0),
        }
    }

    fn person(&self) -> PathBuf {
        self.dir.join("person")
    }

    /// Somebody used friends on this device.
    fn exists(&self) -> bool {
        n0te_core::friends::enabled() && Friends::exists(&self.person())
    }

    /// With the engine: opens what is there, on a thread of its own.
    pub fn begin(&self, inner: &Arc<Inner>) {
        let _ = self.inner.set(Arc::downgrade(inner));
        if self.exists() {
            self.tell(Cmd::Open);
        }
    }

    /// A note for the friends' own thread. Never waits, whatever happens there. While nobody uses
    /// friends most of them mean nothing and are dropped.
    fn tell(&self, c: Cmd) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        let mut hub = lock(&self.hub);
        if hub.is_none() && c.starts() {
            *hub = self.inner.get().and_then(|i| hub::start(i.clone()));
        }
        if let Some(tx) = &*hub {
            let _ = tx.send(c);
        }
    }

    // What the sync drops here:

    pub fn own_up(&self, e: EndpointId) {
        self.tell(Cmd::OwnUp(*e.as_bytes()));
    }
    pub fn own_down(&self, e: EndpointId) {
        self.tell(Cmd::OwnDown(*e.as_bytes()));
    }
    pub fn paired(&self, id: &str) {
        // (By hand, so it is the user's: nothing rests with it any more.)
        if self.is_paused(id)
            && let Some(inner) = self.inner.get().and_then(Weak::upgrade)
        {
            self.pause(&inner, |p| {
                p.devices.remove(id);
                if p.all {
                    p.by_hand.insert(id.to_string());
                }
            });
        }
        endpoint(id).into_iter().for_each(|e| self.tell(Cmd::Paired(e)));
    }
    pub fn unpaired(&self, id: &str) {
        endpoint(id).into_iter().for_each(|e| self.tell(Cmd::Unpaired(e)));
    }
    /// A connection on [`ALPN`]. (It only comes while friends are open.)
    pub fn incoming(&self, conn: Connection) {
        self.tell(Cmd::Incoming(conn));
    }
    pub fn network(&self) {
        self.tell(Cmd::Network);
    }
    pub fn metered(&self, metered: bool) {
        self.around(|a| a.metered = metered);
    }
    pub fn cloud(&self) {
        self.tell(Cmd::Cloud);
    }
    /// What this device is doing (core `together::Now`), as far as friends may see it.
    pub fn now(&self, n: &n0te_core::together::Now) {
        let here = (!n.closed).then(|| match &n.place {
            Some(p) => (Some(p.title.clone()), (p.page > 0).then(|| format!("Seite {}", p.page))),
            None => (None, None),
        });
        if lock(&self.around).here != here {
            self.around(|a| a.here = here);
        }
    }

    fn around(&self, f: impl FnOnce(&mut Around)) {
        f(&mut lock(&self.around));
        self.tell(Cmd::Around);
    }

    /// The open friends, if they are.
    fn run(&self) -> Option<Arc<Run>> {
        lock(&self.run).clone()
    }

    /// Whether sync rests with this own device.
    pub fn is_paused(&self, id: &str) -> bool {
        lock(&self.paused).has(id)
    }

    /// Changes with whom sync rests; connections end or are looked for at once.
    fn pause(&self, inner: &Arc<Inner>, f: impl FnOnce(&mut notes::Paused)) {
        let (was, now) = {
            let mut p = lock(&self.paused);
            let was = p.clone();
            f(&mut p);
            if *p == was {
                return;
            }
            let file = self.dir.with_file_name(PAUSED);
            let how = serde_json::to_vec(&*p).map_err(std::io::Error::other).and_then(|b| n0te_core::store::write_atomic(&file, &b).map_err(std::io::Error::other));
            if how.is_err() || n0te_platform::fs::make_private(&file).is_err() {
                n0te_platform::diag::error("friends", "the pause was not written");
            }
            (was, p.clone())
        };
        inner.pause_changed(|id| was.has(id), |id| now.has(id));
    }

    fn set_trouble(&self, t: &'static str) {
        *lock(&self.trouble) = t;
        // (Under the lock the waiters check it with.)
        let _run = lock(&self.run);
        self.opened.notify_all();
    }

    fn set_run(&self, r: Option<Arc<Run>>) {
        *lock(&self.run) = r;
        self.opened.notify_all();
    }

    /// The open friends; waits while they are being opened. Not for the sync's threads.
    fn get(&self) -> Result<Arc<Run>> {
        if let Some(r) = self.run() {
            return Ok(r);
        }
        if !self.exists() {
            return Err(Error::Invalid("Du hast noch kein Freunde-Profil.".into()));
        }
        // Another try each time somebody asks.
        *lock(&self.trouble) = "";
        self.tell(Cmd::Open);
        let end = Instant::now() + Duration::from_secs(15);
        let mut run = lock(&self.run);
        loop {
            if let Some(r) = &*run {
                return Ok(r.clone());
            }
            let t = *lock(&self.trouble);
            let left = end.saturating_duration_since(Instant::now());
            if !t.is_empty() || left.is_zero() || self.closed.load(Ordering::SeqCst) {
                return Err(Error::Invalid(n0te_core::friends::trouble(t, false).title));
            }
            run = self.opened.wait_timeout(run, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// With the engine's end: everything is written down and the folder is free again.
    pub fn stop(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let Some(tx) = lock(&self.hub).take() else { return };
        let (done, wait) = std::sync::mpsc::channel();
        let _ = tx.send(Cmd::Stop(done));
        let _ = wait.recv_timeout(Duration::from_secs(4));
        self.opened.notify_all();
    }
}

impl Run {
    pub fn now(&self) -> Millis {
        (self.clock)()
    }

    /// Changes something in the friends.
    pub fn change<T>(&self, f: impl FnOnce(&mut Friends, Millis) -> n0te_friends::Result<T>) -> Result<T> {
        let r = f(&mut lock(&self.friends), self.now());
        self.net.poke();
        let _ = self.hub.send(Cmd::Look);
        r.map_err(plain)
    }

    pub fn read<T>(&self, f: impl FnOnce(&Friends) -> T) -> T {
        f(&lock(&self.friends))
    }

    /// Changes the notes; they are written soon.
    fn note<T>(&self, f: impl FnOnce(&mut Notes) -> T) -> T {
        let r = f(&mut lock(&self.notes));
        let _ = self.hub.send(Cmd::Noted);
        r
    }

    /// The friend a device belongs to.
    pub fn person_of(&self, e: &n0te_friends::Endpoint) -> Option<PersonId> {
        self.read(|f| f.friends().into_iter().find(|p| f.friend(p).is_some_and(|c| c.has_endpoint(e))))
    }

    /// Somebody in a group with us who isn't a friend.
    pub fn mate_of(&self, e: &n0te_friends::Endpoint) -> Option<PersonId> {
        self.read(|f| f.groups().into_iter().flat_map(|g| g.members).map(|m| m.0).find(|p| f.friend(p).is_some_and(|c| c.has_endpoint(e))))
    }

    /// The connections with a friend's devices.
    fn links_of(&self, p: &PersonId) -> Vec<Arc<links::Link>> {
        let on: Vec<_> = self.read(|f| f.friend(p).map(|c| c.devices.iter().map(|d| d.endpoint).collect()).unwrap_or_default());
        on.iter().filter_map(|e| self.links.get(e)).filter(|l| !l.stranger.load(Ordering::Relaxed)).collect()
    }

    fn say(&self, n: News) {
        let _ = self.hub.send(Cmd::Say(n));
    }
}

impl Inner {
    /// The session with an own device.
    fn friends_session(&self, e: &n0te_friends::Endpoint) -> Option<Arc<Session>> {
        let id = EndpointId::from_bytes(e).ok()?;
        self.sessions.lock().ok()?.get(&own_key(id)).filter(|s| s.kind == Kind::Own).cloned()
    }

    /// Something from an own device. (Guests and hosts never get here.)
    pub(super) fn on_friends(&self, s: &Session, data: Vec<u8>) {
        if self.like_048 {
            return;
        }
        self.friends.tell(Cmd::Own { from: *s.peer.as_bytes(), data });
    }
}
