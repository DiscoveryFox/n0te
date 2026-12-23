//! The friends' own thread. It hears from everybody through one channel (the sync, the
//! connections, the driver, the apps), decides whom to connect to, brings the profile to own
//! devices, and tells the apps what happened. Between two notes it sleeps; with nobody to reach
//! it sleeps for ever.

use std::panic::AssertUnwindSafe;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::UNIX_EPOCH;

use iroh::endpoint::Connection;
use n0te_friends::{Endpoint as Node, Event as Told, NewDevice, OsRandom, Signal};
use n0te_friends_net::{FileNote, Host, Mode, Network};

use super::links::{Direct, Link, Links, ours};
use super::*;

/// A note for the hub.
pub(super) enum Cmd {
    /// Open what is there.
    Open,
    /// A new profile.
    Create { name: String, colour: u32, done: Sender<Result<()>> },
    /// This device gives its profile up: for the one of an own device, or for none.
    GiveUp { take: Option<Node>, done: Sender<Result<()>> },
    /// Sessions with own devices.
    OwnUp(Node),
    OwnDown(Node),
    Own { from: Node, data: Vec<u8> },
    /// An own device was paired, or forgotten.
    Paired(Node),
    Unpaired(Node),
    /// Somebody connects.
    Incoming(Connection),
    Dialled { id: Node, how: std::result::Result<Connection, bool> },
    /// `lived`: how long it was open; `no`: the other end doesn't want it.
    Ended { id: Node, last: bool, lived: Duration, no: bool },
    /// A stranger's time is up.
    Stranger(Node),
    /// Something waits for a device that isn't connected.
    Wanted,
    Where(EndpointAddr),
    /// A conversation is being looked at: its people are wanted now.
    Talk(ChatId),
    /// From the driver.
    Told(Told),
    File(FileNote),
    Status,
    /// The app changed something in the friends.
    Look,
    Noted,
    Say(News),
    /// The app or the network changed ([`Around`]).
    Around,
    Network,
    Cloud,
    /// A test version's copy of the profile was taken out of this vault, or not (`None`).
    Swept(Option<String>),
    /// The own devices changed.
    Me,
    /// Tests: whether anything is due, ever.
    Idle(Sender<bool>),
    Stop(Sender<()>),
}

impl Cmd {
    /// Whether it matters although nobody uses friends here.
    pub fn starts(&self) -> bool {
        matches!(self, Cmd::Open | Cmd::Create { .. } | Cmd::Own { .. })
    }
}

/// Devices kept connected at most, and tried at once.
const LINKS: usize = 64;
const DIALS: usize = 4;
const STRANGERS: usize = 4;
/// Pieces a profile travels in, and how many are taken.
const PIECE: usize = 4 << 20;
const PIECES: u32 = 128;
/// How long after pairing by hand a device that was on the profile before may come onto it anew.
const BY_HAND: Duration = Duration::from_secs(600);
/// Between two "something changed" for the apps.
const QUIET: Duration = Duration::from_millis(250);

pub(super) fn start(inner: Weak<Inner>) -> Option<Sender<Cmd>> {
    let (tx, rx) = channel();
    let mine = tx.clone();
    let go = move || {
        let i = inner.clone();
        let mut hub = Hub::new(inner, mine);
        // Whatever goes wrong in here ends here.
        if std::panic::catch_unwind(AssertUnwindSafe(|| hub.run(&rx))).is_err() {
            n0te_platform::diag::error("friends", "stopped by a panic");
            if let Some(i) = i.upgrade() {
                i.friends.set_run(None);
                i.friends.set_trouble("stopped");
                (i.emit)(Event::Friends { news: News::Changed });
            }
            let _ = std::panic::catch_unwind(AssertUnwindSafe(|| hub.close()));
        }
    };
    std::thread::Builder::new().name("n0te-friends-hub".into()).spawn(go).ok()?;
    Some(tx)
}

/// A device to connect to.
struct Dial {
    next: Instant,
    tries: u32,
    busy: bool,
    /// Something waits for it (else it is only nice to have).
    wanted: bool,
    /// Once more as soon as the running try has failed.
    anew: bool,
}
impl Dial {
    /// Another network, or a better address: now, and from the beginning. A try that is running
    /// (perhaps still the old way) has to fail first; without `anew` the device would then rest
    /// for up to an hour.
    fn anew(&mut self) {
        (self.next, self.tries, self.anew) = (Instant::now(), 0, self.busy);
    }
    /// The running try is over.
    fn over(&mut self, failed: bool) {
        self.busy = false;
        let wait = if std::mem::take(&mut self.anew) && failed { Duration::ZERO } else { pause(self.tries, self.wanted) };
        self.next = Instant::now() + wait;
    }
}

/// How long until the next try. Things that wait are tried sooner; who isn't there for long is
/// asked for once an hour.
fn pause(tries: u32, wanted: bool) -> Duration {
    let s: u64 = match (wanted, tries) {
        (true, 0..=1) => 10,
        (true, 2) => 60,
        (true, 3) | (false, 0..=1) => 5 * 60,
        (_, 2..=4) => 15 * 60,
        (_, 5..=6) => 30 * 60,
        _ => 3600,
    };
    // Not everybody at the same moment.
    Duration::from_millis(s * rand::Rng::random_range(&mut rand::rng(), 850..1150))
}

/// Another own device, as it told.
struct Theirs {
    person: PersonId,
    device: DeviceId,
    name: String,
    weight: u8,
    friends: u32,
}

/// The profile on its way here.
struct Joining {
    from: Node,
    new: Option<NewDevice>,
    parts: Vec<Vec<u8>>,
}

struct Hub {
    inner: Weak<Inner>,
    tx: Sender<Cmd>,
    run: Option<Arc<Run>>,
    rt: Option<tokio::runtime::Runtime>,
    /// Own devices with a session.
    own: HashMap<Node, Option<Theirs>>,
    joining: Option<Joining>,
    /// The user said: this device takes the profile of that one.
    take: Option<Node>,
    /// Paired after this device was taken off the profile: the user lets it in again.
    let_in: HashSet<Node>,
    /// Paired by hand a moment ago ([`BY_HAND`]): may come (back) onto this profile.
    by_hand: HashMap<Node, Instant>,
    said: Option<(PersonId, String, u8, u32)>,
    dials: HashMap<Node, Dial>,
    /// Connections that ended as soon as they stood, in a row.
    short: HashMap<Node, u32>,
    around: Around,
    /// The friends part answers to others.
    listens: bool,
    /// The Drive the driver has (the account).
    drive: Option<String>,
    shown: bool,
    again: Option<Instant>,
    /// Somebody else has the folder open (a look in the background, usually): tried again then,
    /// and how often still.
    busy: Option<(Instant, u32)>,
    /// Looking for a test version's copy of the profile in the cloud, and when again.
    sweeping: bool,
    sweep: Option<Instant>,
    changed: bool,
    told: Option<Instant>,
    noted: bool,
    written: Instant,
}

/// The driver's news, on into the channel.
struct Ears(Mutex<Sender<Cmd>>);

impl Host for Ears {
    fn event(&self, e: Told) {
        let _ = lock(&self.0).send(Cmd::Told(e));
    }
    fn file(&self, n: FileNote) {
        let _ = lock(&self.0).send(Cmd::File(n));
    }
    fn status(&self) {
        let _ = lock(&self.0).send(Cmd::Status);
    }
}

/// What a profile weighs when two meet.
fn weight(f: &Friends, now: Millis) -> u8 {
    if !f.friends().is_empty() || !f.groups().is_empty() {
        2
    } else {
        u8::from(!f.pending().is_empty() || f.expects_strangers(now))
    }
}

impl Hub {
    fn new(inner: Weak<Inner>, tx: Sender<Cmd>) -> Hub {
        Hub {
            inner,
            tx,
            run: None,
            rt: None,
            own: HashMap::new(),
            joining: None,
            take: None,
            let_in: HashSet::new(),
            by_hand: HashMap::new(),
            said: None,
            dials: HashMap::new(),
            short: HashMap::new(),
            around: Around::default(),
            listens: false,
            drive: None,
            shown: false,
            again: None,
            busy: None,
            sweeping: false,
            sweep: None,
            changed: false,
            told: None,
            noted: false,
            written: Instant::now(),
        }
    }

    fn run(&mut self, rx: &Receiver<Cmd>) {
        loop {
            let first = match self.wait() {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(d) => rx.recv_timeout(d),
            };
            match first {
                Ok(c) => {
                    // Taken together: the apps hear of it once.
                    for c in std::iter::once(c).chain(rx.try_iter().take(500)) {
                        if let Cmd::Stop(done) = c {
                            self.close();
                            let _ = done.send(());
                            return;
                        }
                        self.take(c);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return self.close(),
            }
            if self.inner.strong_count() == 0 {
                return self.close();
            }
            self.turn();
        }
    }

    /// Until something is due; None: nothing is, ever.
    fn wait(&self) -> Option<Duration> {
        let now = Instant::now();
        let dial = self.may_dial().then(|| self.dials.values().filter(|d| !d.busy).map(|d| d.next).min()).flatten();
        let tell = self.changed.then(|| self.told.map_or(now, |t| t + QUIET));
        let write = self.noted.then_some(self.written + Duration::from_secs(5));
        [dial, tell, write, self.again, self.sweep, self.busy.map(|b| b.0)].into_iter().flatten().min().map(|t| t.saturating_duration_since(now))
    }

    fn may_dial(&self) -> bool {
        let busy = self.dials.values().filter(|d| d.busy).count();
        self.run.is_some() && self.around.awake && self.around.online && busy < DIALS
    }

    fn turn(&mut self) {
        let now = Instant::now();
        if self.may_dial() {
            self.dial(now);
        }
        if self.busy.is_some_and(|b| b.0 <= now) {
            self.open();
        }
        if self.again.is_some_and(|t| t <= now) {
            self.show(true);
        }
        if self.sweep.is_some_and(|t| t <= now) {
            self.sweep();
        }
        if self.changed && self.told.is_none_or(|t| t + QUIET <= now) {
            (self.changed, self.told) = (false, Some(now));
            self.emit(News::Changed);
        }
        if self.noted && self.written + Duration::from_secs(5) <= now {
            self.write();
        }
    }

    fn emit(&self, news: News) {
        if let Some(i) = self.inner.upgrade() {
            (i.emit)(Event::Friends { news });
        }
    }

    fn write(&mut self) {
        self.noted = false;
        self.written = Instant::now();
        if let Some(run) = &self.run {
            let notes = lock(&run.notes).clone();
            if !notes.write(&run.dir.join("notes.json")) {
                n0te_platform::diag::error("friends", "notes not written");
            }
        }
    }

    // --- opening and closing ---

    fn open(&mut self) {
        if self.run.is_some() {
            return;
        }
        let Some(inner) = self.inner.upgrade() else { return };
        let part = &inner.friends;
        if !part.exists() {
            return;
        }
        let left = self.busy.take().map_or(20, |b| b.1);
        match Friends::open(&part.person(), Box::new(OsRandom)) {
            Ok(f) => self.start(&inner, f),
            Err(e) => {
                if matches!(e, n0te_friends::Error::InUse) && left > 0 {
                    self.busy = Some((Instant::now() + Duration::from_secs(3), left - 1));
                }
                n0te_platform::diag::error("friends", format!("open: {e}"));
                part.set_trouble(match e {
                    n0te_friends::Error::InUse => "busy",
                    n0te_friends::Error::Newer => "newer",
                    n0te_friends::Error::TooOld => "old",
                    n0te_friends::Error::Io(_) => "disk",
                    _ => "key",
                });
            }
        }
        self.changed = true;
    }

    fn start(&mut self, inner: &Arc<Inner>, friends: Friends) {
        let part = &inner.friends;
        let how = || -> std::io::Result<(tokio::runtime::Runtime, Arc<Run>)> {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).max_blocking_threads(4).enable_all().thread_name("n0te-friends-net").build()?;
            let c = part.opts.config(&part.dir, part.local_only);
            let clock = c.clock.clone();
            let friends = Arc::new(Mutex::new(friends));
            let ears = Arc::new(Ears(Mutex::new(self.tx.clone())));
            let net = Net::start(friends.clone(), c, rt.handle().clone(), ears)?;
            let links = Links::new(*inner.ep.id().as_bytes(), Arc::downgrade(inner), self.tx.clone(), rt.handle().clone());
            links.set_net(net.clone());
            net.road(Arc::new(Direct(links.clone())));
            let mut notes = Notes::read(&part.dir.join("notes.json"));
            notes.tidy(clock());
            // (Said again if it still is so: this n0te may be the newer one by now.)
            notes.newer.clear();
            let run = Run {
                friends,
                net,
                links,
                notes: Mutex::new(notes),
                dir: part.dir.clone(),
                hub: self.tx.clone(),
                rt: rt.handle().clone(),
                clock,
                there: Mutex::default(),
                typing: Mutex::default(),
                moving: Mutex::default(),
                twin: Mutex::default(),
                taking: Mutex::default(),
                drive: AtomicBool::new(false),
                removed: AtomicBool::new(false),
            };
            Ok((rt, Arc::new(run)))
        }();
        match how {
            Ok((rt, run)) => {
                // Sessions that stood before anybody used friends here.
                for s in inner.sessions.lock().map(|s| s.values().filter(|s| s.kind == Kind::Own).map(|s| *s.peer.as_bytes()).collect::<Vec<_>>()).unwrap_or_default() {
                    self.own.entry(s).or_insert(None);
                }
                self.rt = Some(rt);
                self.run = Some(run.clone());
                *lock(&part.trouble) = "";
                part.set_run(Some(run));
                (self.drive, self.said) = (None, None);
                if let Some(run) = &self.run {
                    files::tidy(run);
                }
                self.me_changed();
                self.around();
                self.cloud();
                self.look();
            }
            Err(e) => {
                n0te_platform::diag::error("friends", format!("start: {e}"));
                part.set_trouble("disk");
            }
        }
    }

    fn close(&mut self) {
        if self.noted {
            self.write();
        }
        self.listen(false);
        if let Some(i) = self.inner.upgrade() {
            i.friends.set_run(None);
        }
        if let Some(run) = self.run.take() {
            run.links.close_all(b"bye");
            run.net.stop();
        }
        self.dials.clear();
        (self.again, self.busy, self.sweep, self.sweeping) = (None, None, None, false);
        if let Some(rt) = self.rt.take() {
            rt.shutdown_background();
        }
    }

    /// Whether the endpoint answers to friends at all.
    fn listen(&mut self, on: bool) {
        if self.listens != on
            && let Some(i) = self.inner.upgrade()
        {
            self.listens = on;
            i.ep.set_alpns(if on { vec![crate::proto::ALPN.to_vec(), ALPN.to_vec()] } else { vec![crate::proto::ALPN.to_vec()] });
        }
    }

    // --- what it hears ---

    fn take(&mut self, c: Cmd) {
        match c {
            Cmd::Open => self.open(),
            Cmd::Create { name, colour, done } => {
                let _ = done.send(self.create(&name, colour));
            }
            Cmd::GiveUp { take, done } => {
                let _ = done.send(self.give_up(take));
            }
            Cmd::OwnUp(e) => {
                self.own.insert(e, None);
                if let Some(h) = self.here() {
                    self.to_own(&e, &h);
                }
            }
            Cmd::OwnDown(e) => {
                self.own.remove(&e);
                if self.joining.as_ref().is_some_and(|j| j.from == e) {
                    self.joining = None;
                }
                if let Some(run) = &self.run {
                    self.changed |= run.links.set_own(e, false);
                }
                self.twins();
            }
            Cmd::Own { from, data } => self.from_own(from, &data),
            Cmd::Paired(e) => {
                self.by_hand.retain(|_, t| t.elapsed() < BY_HAND);
                self.by_hand.insert(e, Instant::now());
                // (It may have asked in vain before.)
                if let Some(h) = self.here().filter(|_| self.own.contains_key(&e)) {
                    self.to_own(&e, &h);
                }
                if let Some(run) = self.run.clone() {
                    self.noted |= lock(&run.notes).gone.remove(&node(&e));
                    if run.removed.load(Ordering::Relaxed) {
                        self.let_in.insert(e);
                        self.meet(e);
                    }
                }
            }
            Cmd::Unpaired(e) => self.unpaired(e),
            Cmd::Incoming(conn) => self.incoming(conn),
            Cmd::Dialled { id, how } => self.dialled(id, how),
            Cmd::Ended { id, last, lived, no } => self.ended(id, last, lived, no),
            Cmd::Stranger(e) => {
                if let Some(run) = &self.run
                    && run.links.get(&e).is_some_and(|l| l.stranger.load(Ordering::Relaxed))
                {
                    run.links.close(&e, b"late");
                }
            }
            Cmd::Wanted => self.wanted(),
            Cmd::Where(addr) => {
                if let Some(run) = &self.run {
                    if let Some(d) = self.dials.get_mut(addr.id.as_bytes()) {
                        d.anew();
                    }
                    lock(&run.notes).addrs.insert(addr.id.to_string(), addr);
                    self.noted = true;
                }
            }
            Cmd::Talk(chat) => self.talk(&chat),
            Cmd::Told(e) => self.told(e),
            Cmd::File(n) => {
                if let Some(run) = self.run.clone() {
                    files::told(&run, n);
                }
            }
            Cmd::Status => self.status(),
            Cmd::Look => {
                self.look();
                self.changed = true;
            }
            Cmd::Noted => self.noted = true,
            Cmd::Say(n) => self.emit(n),
            Cmd::Around => self.around(),
            Cmd::Network => {
                self.around();
                self.sooner();
            }
            Cmd::Cloud => self.cloud(),
            Cmd::Swept(vault) => self.swept(vault),
            Cmd::Me => {
                self.me_changed();
                self.look();
            }
            Cmd::Idle(tx) => {
                // (What was just heard and is about to be told doesn't count.)
                let (changed, noted) = (std::mem::take(&mut self.changed), std::mem::take(&mut self.noted));
                let _ = tx.send(self.wait().is_none() && !self.listens);
                (self.changed, self.noted) = (changed, noted);
            }
            Cmd::Stop(_) => {}
        }
    }

    /// The app went to the back or came to the front, the network changed, something was opened.
    fn around(&mut self) {
        let Some(inner) = self.inner.upgrade() else { return };
        let new = lock(&inner.friends.around).clone();
        let Some(run) = self.run.clone() else {
            self.around = new;
            return;
        };
        let instant = lock(&run.notes).instant;
        let awake = new.awake || instant;
        let woke = awake && !self.around.awake;
        let moved = new.here != self.around.here;
        self.around = Around { awake, ..new };
        run.net.mode(if awake { Mode::Awake } else { Mode::Asleep });
        run.net.network(Network { online: self.around.online, metered: self.around.metered });
        if !awake {
            // Said properly, so friends don't see somebody who isn't there.
            run.links.close_all(b"asleep");
        }
        if woke {
            self.sooner();
        }
        if moved {
            self.show(false);
        }
    }

    /// The linked Drive, if there is one.
    fn cloud(&mut self) {
        let (Some(run), Some(inner)) = (self.run.clone(), self.inner.upgrade()) else { return };
        let part = &inner.friends;
        let (id, store): (Option<String>, Option<Arc<dyn Store>>) = match (&part.opts.store, inner.cloud.get()) {
            (Some(s), _) => (Some("test".into()), Some(s.clone())),
            (None, Some(c)) if !part.local_only => match c.drive() {
                Some((id, d)) => (Some(id), Some(Arc::new(d))),
                None => (None, None),
            },
            _ => (None, None),
        };
        if id != self.drive {
            run.drive.store(store.is_some(), Ordering::Relaxed);
            run.net.drive(store);
            (self.drive, self.changed) = (id, true);
            if self.drive.is_some() {
                files::give_all(&run);
            }
        }
        self.sweep();
    }

    /// The driver has something new to show, or stopped.
    fn status(&mut self) {
        self.changed = true;
        if self.run.as_ref().is_some_and(|r| r.net.status().stopped) {
            n0te_platform::diag::error("friends", "the driver stopped");
            self.close();
            if let Some(i) = self.inner.upgrade() {
                i.friends.set_trouble("stopped");
            }
        }
    }

    /// Test versions put a copy of the profile into the cloud, where a lost device could fetch it.
    /// Out with it, once per vault.
    fn sweep(&mut self) {
        self.sweep = None;
        let (Some(run), Some(inner)) = (self.run.clone(), self.inner.upgrade()) else { return };
        if self.sweeping {
            return;
        }
        let Some(side) = inner.cloud.get().and_then(|c| c.sides().into_iter().find(|s| !lock(&run.notes).swept.contains(s.vault()))) else { return };
        self.sweeping = true;
        let tx = self.tx.clone();
        run.rt.spawn_blocking(move || {
            let how = side.clear();
            if let Err(e) = &how {
                n0te_platform::diag::log("friends", format!("old copy in the cloud: {e}"));
            }
            let _ = tx.send(Cmd::Swept(how.is_ok().then(|| side.vault().to_string())));
        });
    }

    fn swept(&mut self, vault: Option<String>) {
        self.sweeping = false;
        let Some(run) = self.run.clone() else { return };
        match vault {
            Some(v) => {
                run.note(|n| n.swept.insert(v));
                self.sweep();
            }
            None => self.sweep = Some(Instant::now() + Duration::from_secs(30 * 60)),
        }
    }

    // --- the profile ---

    fn create(&mut self, name: &str, colour: u32) -> Result<()> {
        self.open();
        if self.run.is_some() {
            return Ok(());
        }
        let inner = self.inner.upgrade().ok_or_else(|| Error::Net("n0te ist zu".into()))?;
        let part = &inner.friends;
        private_dir(&part.dir)?;
        let now = part.opts.clock.as_ref().map_or_else(now_ms, |c| c());
        let f = Friends::create(&part.person(), name, colour, *inner.ep.id().as_bytes(), &inner.device_name(), now, Box::new(OsRandom)).map_err(plain)?;
        self.start(&inner, f);
        self.changed = true;
        if self.run.is_some() { Ok(()) } else { Err(Error::Invalid(n0te_core::friends::trouble("disk", false).title)) }
    }

    /// The old profile goes aside (it isn't deleted: friends were in it).
    fn put_aside(&mut self) -> Result<Option<PathBuf>> {
        let inner = self.inner.upgrade().ok_or_else(|| Error::Net("n0te ist zu".into()))?;
        let part = &inner.friends;
        let instant = self.run.as_ref().is_some_and(|r| lock(&r.notes).instant);
        self.close();
        part.pause(&inner, |p| (p.all, p.by_hand) = (false, Default::default()));
        if !part.exists() {
            return Ok(None);
        }
        let old = part.dir.with_file_name(format!("friends-old-{}", now_ms() / 1000));
        // (Windows: an app that is reading right now still has a file open.)
        let mut tries = 0;
        while let Err(e) = std::fs::rename(&part.dir, &old) {
            tries += 1;
            if tries > 20 {
                self.open();
                return Err(e.into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        private_dir(&part.dir)?;
        let _ = Notes { instant, ..Notes::default() }.write(&part.dir.join("notes.json"));
        keep_few(&old);
        Ok(Some(old))
    }

    fn put_back(&mut self, old: Option<PathBuf>) {
        if let (Some(old), Some(inner)) = (old, self.inner.upgrade()) {
            let _ = std::fs::remove_dir_all(&inner.friends.dir);
            let _ = std::fs::rename(old, &inner.friends.dir);
            self.open();
        }
    }

    fn give_up(&mut self, take: Option<Node>) -> Result<()> {
        match take {
            Some(e) => {
                if !self.own.contains_key(&e) {
                    return Err(Error::Net("Gerät ist nicht verbunden".into()));
                }
                // The old one stays until the other is here.
                self.take = Some(e);
                self.ask(e);
            }
            None => {
                self.put_aside()?;
                // (What was wrong with the old one is over.)
                if let Some(i) = self.inner.upgrade() {
                    i.friends.set_trouble("");
                }
                self.changed = true;
                // An own device with a profile takes this one on again, if it may.
                let others: Vec<Node> = self.own.iter().filter(|(_, t)| t.is_some()).map(|(e, _)| *e).collect();
                if let Some(e) = others.first() {
                    self.ask(*e);
                }
            }
        }
        Ok(())
    }

    // --- own devices ---

    fn to_own(&self, e: &Node, m: &Ours) {
        if let Some(s) = self.inner.upgrade().and_then(|i| i.friends_session(e)) {
            s.send(ours(m));
        }
    }

    /// What this device says about its profile.
    fn here(&self) -> Option<Ours> {
        let run = self.run.as_ref()?;
        let now = run.now();
        Some(run.read(|f| Ours::Here { person: f.my_card().person, device: f.my_device(), name: f.my_card().name.clone(), weight: weight(f, now), friends: f.friends().len() as u32 }))
    }

    /// To every own device, when it is something new.
    fn say_here(&mut self) {
        let Some(Ours::Here { person, device, name, weight, friends }) = self.here() else { return };
        let new = (person, name.clone(), weight, friends);
        if self.said.as_ref() != Some(&new) {
            self.said = Some(new);
            let h = Ours::Here { person, device, name, weight, friends };
            for e in self.own.keys() {
                self.to_own(e, &h);
            }
        }
    }

    /// Asks an own device to take this one on.
    fn ask(&mut self, from: Node) {
        let Some(inner) = self.inner.upgrade() else { return };
        if self.joining.as_ref().is_some_and(|j| j.from != from) {
            return;
        }
        // Asked again before the answer came (paired anew, another connection): the same question,
        // so that either answer fits.
        let new = self.joining.take().and_then(|j| j.new).unwrap_or_else(|| NewDevice::new(*inner.ep.id().as_bytes(), &inner.device_name(), &mut OsRandom));
        let entry = new.entry(inner.friends.opts.clock.as_ref().map_or_else(now_ms, |c| c()));
        self.joining = Some(Joining { from, new: Some(new), parts: vec![] });
        self.to_own(&from, &Ours::Entry { entry });
    }

    fn from_own(&mut self, from: Node, data: &[u8]) {
        let Ok(m) = proto::decode::<Ours>(data) else { return };
        match m {
            Ours::Here { person, device, name, weight, friends } => {
                self.own.insert(from, Some(Theirs { person, device, name: n0te_friends::clean(&name, 64), weight, friends }));
                self.meet(from);
            }
            Ours::Entry { entry } => self.take_on(from, &entry),
            Ours::Bundle { n, of, bytes } => self.bundle(from, n, of, bytes),
            Ours::No => {
                if self.joining.as_ref().is_some_and(|j| j.from == from) {
                    (self.joining, self.take) = (None, None);
                    n0te_platform::diag::log("friends", "an own device said no");
                    self.changed = true;
                }
            }
            Ours::Parcel(bytes) => {
                if let Some(run) = &self.run {
                    run.net.got(from, bytes);
                }
            }
            Ours::Wanted { person, offer } => {
                if let Some(run) = self.run.clone() {
                    files::wanted(&run, person, offer, false);
                }
            }
        }
    }

    /// An own device told of its profile.
    fn meet(&mut self, from: Node) {
        if let Some(Some(t)) = self.own.get(&from) {
            let (person, device) = (t.person, t.device);
            self.belongs(from, &person, &device);
        }
        let Some(Some(t)) = self.own.get(&from) else { return };
        let Some(run) = self.run.clone() else {
            // Nobody used friends here so far: the same friends as over there. (Broken ones
            // aren't replaced behind the user's back.)
            if self.inner.upgrade().is_some_and(|i| !i.friends.exists()) {
                self.ask(from);
            }
            return;
        };
        if lock(&run.notes).awaited.contains_key(&node(&from)) && run.read(|f| f.my_card().person == t.person) {
            run.note(|n| n.awaited.remove(&node(&from)));
        }
        let now = run.now();
        let (me, known, mine, removed) = run.read(|f| (f.my_card().person, f.my_card().has_endpoint(&from), weight(f, now), f.is_removed()));
        if removed {
            // Only when somebody paired the two again since. Never by itself: this may be the lost
            // one, and an own device that hasn't heard of that yet would let it in anew.
            if self.let_in.contains(&from) {
                self.ask(from);
            }
        } else if t.person == me {
            if known && run.links.set_own(from, true) {
                run.net.met(from);
                files::met_own(&run, &from);
                self.changed = true;
            }
        } else if (mine, std::cmp::Reverse(me)) < (t.weight, std::cmp::Reverse(t.person)) && mine < 2 {
            // Nothing in ours that would be lost.
            self.ask(from);
        }
        self.twins();
    }

    /// The device paired as `from` says which one of the profile it is. Kept if the list says the
    /// same, and the first time only: a lost one can't pass itself off as another one later.
    fn belongs(&mut self, from: Node, person: &PersonId, d: &DeviceId) {
        let Some(run) = self.run.clone() else { return };
        let (right, on) = run.read(|f| {
            let c = f.my_card();
            (c.person == *person && *d != f.my_device() && c.device(d).is_some_and(|x| x.endpoint == from), own_ids(f))
        });
        if !right {
            return;
        }
        let mut n = lock(&run.notes);
        let (id, at) = (d.to_string(), node(&from));
        // (The same one with a new key: it was taken on again.)
        n.through.retain(|x, e| *e != at || on.contains(x));
        if !n.through.contains_key(&id) && !n.through.values().any(|e| *e == at) {
            n.through.insert(id, at);
            self.noted = true;
        }
    }

    /// With whom sync rests: own devices that others took off the profile, until the user says
    /// whether that is right. (The word of one that is lost and still on the list counts too, so
    /// nothing ends by itself.) That counts while the own devices disagree too: a finder who was
    /// quicker than the user must not go on getting notes. A device that is off itself rests
    /// altogether. Only what the user took off here ends at once.
    fn rests(&mut self) {
        let (Some(run), Some(inner)) = (self.run.clone(), self.inner.upgrade()) else { return };
        // (While the user takes one off here: until it is noted who that was.)
        let took = lock(&run.taking);
        let (removed, sure, on, ends) = run.read(|f| {
            let ends: HashSet<String> = f.my_card().devices.iter().map(|d| node(&d.endpoint)).collect();
            (f.is_removed(), f.devices_in_question().is_empty(), own_ids(f), ends)
        });
        // (Who said so, for the question.)
        let off: Vec<String> = lock(&run.notes).off.keys().cloned().collect();
        let by: HashMap<String, String> = run.read(|f| {
            let who = |d: &String| f.removed_by(&d.parse().ok()?).filter(|x| x.id != f.my_device()).map(|x| n0te_friends::clean(&x.name, 64));
            off.iter().filter_map(|d| Some((d.clone(), who(d)?))).collect()
        });
        let paired = inner.device_names();
        let (mut asks, mut over) = (vec![], vec![]);
        {
            let mut n = lock(&run.notes);
            n.off.retain(|d, _| !on.contains(d));
            n.taken.retain(|d| !on.contains(d));
            inner.friends.pause(&inner, |p| {
                p.all = removed;
                if !removed {
                    p.by_hand.clear();
                }
                p.devices.retain(|e, q| !on.contains(&q.id) && !ends.contains(e) && paired.contains_key(e));
                if removed {
                    return;
                }
                for (d, e) in std::mem::take(&mut n.off) {
                    // (An address in the list is only claimed. Whoever is still on it is left alone.)
                    let Some(name) = paired.get(&e).filter(|_| !ends.contains(&e)) else { continue };
                    if !p.devices.contains_key(&e) {
                        let by = by.get(&d).cloned().unwrap_or_default();
                        p.devices.insert(e, PausedDevice { id: d, name: n0te_friends::clean(name, 64), by });
                    }
                }
                for (e, q) in &p.devices {
                    // Only the pairing it is known to have come through ends without a question.
                    if n.taken.contains(&q.id) && n.through.get(&q.id) == Some(e) {
                        over.push((q.id.clone(), e.clone()));
                    } else if !n.asked.contains(&q.id) {
                        asks.push(q.clone());
                    }
                }
                over.iter().for_each(|(_, e)| drop(p.devices.remove(e)));
                n.asked = p.devices.values().map(|q| q.id.clone()).collect();
            });
        }
        drop(took);
        for (d, e) in over {
            inner.forget_device(&e);
            run.note(|n| n.removed.iter_mut().filter(|r| r.id == d).for_each(|r| r.unpaired = true));
            self.changed = true;
        }
        for q in asks {
            n0te_platform::diag::log("friends", "sync rests with a device that was taken off the profile");
            // (While they disagree there is one question for all: `News::DevicesUnclear`.)
            if sure {
                self.emit(News::Paused { name: q.name, by: q.by });
            }
            self.changed = true;
        }
        self.noted = true;
    }

    /// Two profiles with friends in both: the user has to say.
    fn twins(&mut self) {
        let (Some(run), Some(inner)) = (&self.run, self.inner.upgrade()) else { return };
        let now = run.now();
        let (me, mine) = run.read(|f| (f.my_card().person, weight(f, now)));
        let twin = self.own.iter().find_map(|(e, t)| t.as_ref().filter(|t| t.person != me && t.weight == 2 && mine == 2).map(|t| (e, t))).map(|(e, t)| Twin {
            device: node(e),
            device_name: inner.friends_session(e).map(|s| s.name()).unwrap_or_default(),
            name: t.name.clone(),
            friends: t.friends,
        });
        let mut old = lock(&run.twin);
        if *old != twin {
            *old = twin;
            self.changed = true;
        }
    }

    /// An own device wants to be on this profile.
    fn take_on(&mut self, from: Node, entry: &[u8]) {
        let no = |h: &Hub| h.to_own(&from, &Ours::No);
        let Some(run) = self.run.clone() else { return no(self) };
        if lock(&run.notes).gone.contains(&node(&from)) || run.removed.load(Ordering::Relaxed) {
            n0te_platform::diag::log("friends", "a removed device asked to come back");
            return no(self);
        }
        // One that was on the profile already and comes with a new key: started anew, or lost and
        // taken off, which this one may not have heard yet. Whoever holds it can press everything
        // there, so the user says it here, by pairing the two once more. (One that was taken on just
        // now and never showed up with the profile only didn't get its answer.)
        let now = run.now();
        let waits = lock(&run.notes).awaited.get(&node(&from)).is_some_and(|t| now.abs_diff(*t) < n0te_friends::DAY);
        if !waits && run.read(|f| f.my_card().has_endpoint(&from) || f.had_endpoint(&from)) && self.by_hand.get(&from).is_none_or(|t| t.elapsed() > BY_HAND) {
            n0te_platform::diag::log("friends", "a device that was on the profile before has to be paired anew");
            return no(self);
        }
        // (An entry for another device than the one at the other end is refused before it counts.)
        let before = run.read(own_ids);
        let bundle = run.change(|f, now| f.add_device(entry, &from, now));
        let Ok(bundle) = bundle else { return no(self) };
        // The one that is new. (If it was on the list already, only when no other claims the address.)
        let mut there: Vec<String> = run.read(|f| f.my_card().devices.iter().filter(|d| d.endpoint == from).map(|d| d.id.to_string()).collect());
        if there.iter().any(|d| !before.contains(d)) {
            there.retain(|d| !before.contains(d));
        }
        let id = there.pop().filter(|_| there.is_empty());
        run.note(|n| {
            n.awaited.insert(node(&from), now);
            n.through.retain(|_, e| *e != node(&from));
            if let Some(id) = id {
                n.through.insert(id, node(&from));
            }
        });
        let of = bundle.len().div_ceil(PIECE).max(1) as u32;
        if of > PIECES {
            return no(self);
        }
        for (n, b) in bundle.chunks(PIECE).enumerate() {
            self.to_own(&from, &Ours::Bundle { n: n as u32, of, bytes: b.to_vec() });
        }
        n0te_platform::diag::log("friends", format!("an own device was taken on ({} kB)", bundle.len() >> 10));
        self.me_changed();
    }

    fn bundle(&mut self, from: Node, n: u32, of: u32, bytes: Vec<u8>) {
        let Some(j) = self.joining.as_mut().filter(|j| j.from == from) else { return };
        if n == 0 {
            j.parts.clear();
        }
        if of == 0 || of > PIECES || n as usize != j.parts.len() || bytes.len() > PIECE {
            self.joining = None;
            return;
        }
        j.parts.push(bytes);
        if n + 1 < of {
            return;
        }
        let (Some(Joining { new: Some(new), parts, .. }), Some(inner)) = (self.joining.take(), self.inner.upgrade()) else { return };
        // Only with nothing to lose, or because the user said so (friends may have come meanwhile).
        if let Some(run) = &self.run {
            let now = run.now();
            let (mine, removed) = run.read(|f| (weight(f, now), f.is_removed()));
            if mine == 2 && !removed && self.take != Some(from) {
                return;
            }
        }
        self.take = None;
        self.let_in.clear();
        let part = &inner.friends;
        let old = match self.put_aside() {
            Ok(old) => old,
            Err(e) => return n0te_platform::diag::error("friends", format!("put aside: {e}")),
        };
        let _ = private_dir(&part.dir);
        match Friends::join(&part.person(), new, &parts.concat(), Box::new(OsRandom)) {
            Ok(f) => {
                n0te_platform::diag::log("friends", "took on the profile of an own device");
                self.start(&inner, f);
                // Both know now that they belong together.
                self.meet(from);
            }
            Err(e) => {
                n0te_platform::diag::error("friends", format!("join: {e}"));
                self.put_back(old);
            }
        }
        self.changed = true;
    }

    /// Lost or given away: friends are told at once, nothing is sealed to it any more. Whatever it
    /// let in goes with it, nobody is kept because of an address; the user is told whom that hit.
    fn unpaired(&mut self, e: Node) {
        self.own.remove(&e);
        let Some(run) = self.run.clone() else { return };
        run.links.set_own(e, false);
        let at = node(&e);
        let through = lock(&run.notes).through.clone();
        let list = |f: &Friends| f.my_card().devices.iter().filter(|d| d.id != f.my_device()).cloned().collect::<Vec<_>>();
        let before = run.read(list);
        // (Whoever claims its address goes as well.)
        let it: Vec<_> = before.iter().filter(|d| d.endpoint == e || through.get(&d.id.to_string()) == Some(&at)).collect();
        for d in &it {
            if let Err(e) = run.change(|f, now| f.remove_device(&d.id, &[], now)) {
                n0te_platform::diag::error("friends", format!("an unpaired device stays on the profile: {e}"));
            }
        }
        let left = run.read(list);
        let off = |d: &n0te_friends::Device| left.iter().all(|x| x.id != d.id);
        if let Some(first) = it.iter().find(|d| through.contains_key(&d.id.to_string())).or(it.first()).filter(|d| off(d)) {
            let clean = |n: &str| n0te_friends::clean(n, 64);
            let others: Vec<String> = before.iter().filter(|d| d.id != first.id && off(d)).map(|d| clean(&d.name)).collect();
            if !others.is_empty() {
                self.emit(News::WentWith { name: clean(&first.name), others: others.clone() });
            }
            let cloud = self.inner.upgrade().is_some_and(|i| i.cloud_linked());
            // (Is one of the others paired with this device too, sync rests with it: `rests`.)
            run.note(|n| {
                n.tell_removed(Removed { id: first.id.to_string(), name: clean(&first.name), others, unpaired: true, cloud });
            });
            self.changed = true;
        }
        run.note(|n| n.gone.insert(at));
        self.twins();
    }

    /// Something about the own devices changed.
    fn me_changed(&mut self) {
        let Some(run) = self.run.clone() else { return };
        let (devices, gone, here) = run.read(|f| {
            let c = f.my_card();
            (c.devices.iter().map(|d| (d.id.to_string(), node(&d.endpoint))).collect::<Vec<_>>(), c.gone.iter().map(|d| d.to_string()).collect::<HashSet<_>>(), !f.is_removed())
        });
        run.removed.store(!here, Ordering::Relaxed);
        {
            let mut n = lock(&run.notes);
            let was = std::mem::take(&mut n.mine);
            for (d, e) in was.iter().filter(|(d, _)| gone.contains(*d)) {
                let e = n.through.get(d).unwrap_or(e).clone();
                n.off.insert(d.clone(), e);
            }
            n.gone.extend(was.into_iter().filter(|(d, _)| gone.contains(d)).map(|(_, e)| e));
            for (_, e) in &devices {
                n.gone.remove(e);
            }
            n.mine = devices.into_iter().collect();
        }
        self.noted = true;
        self.rests();
        let own: Vec<Node> = self.own.iter().filter(|(_, t)| t.is_some()).map(|(e, _)| *e).collect();
        for e in own {
            self.meet(e);
        }
    }

    // --- connections ---

    /// After every change: who may connect, whom to connect to.
    fn look(&mut self) {
        let Some(run) = self.run.clone() else { return };
        let now = run.now();
        let (on, usable, strangers, shows, targets) = run.read(|f| {
            let mine = f.my_card();
            let on = f.settings().on && !f.is_removed();
            let strangers = f.expects_strangers(now);
            let usable = !f.friends().is_empty() || f.groups().iter().any(|g| !g.out) || !f.pending().is_empty() || strangers;
            let mut t: Vec<Node> = vec![];
            for c in f.friends().iter().filter(|p| !f.is_blocked(p)).filter_map(|p| f.friend(p)) {
                t.extend(c.devices.iter().map(|d| d.endpoint).filter(|e| !mine.has_endpoint(e)));
            }
            t.truncate(LINKS);
            (on, usable, strangers, f.settings().online, t)
        });
        self.listen(on && usable);
        for l in run.links.all() {
            let may = run.read(|f| f.may_connect(&l.id));
            if may && l.stranger.swap(false, Ordering::Relaxed) {
                self.linked(&l);
            } else if !may && !(strangers && on && l.stranger.load(Ordering::Relaxed)) {
                l.conn.close(3u32.into(), b"no");
            }
        }
        let targets: HashSet<Node> = if on { targets.into_iter().collect() } else { HashSet::new() };
        self.dials.retain(|e, d| on && (targets.contains(e) || d.busy || d.wanted));
        for e in targets {
            if run.links.get(&e).is_none() {
                self.dials.entry(e).or_insert(Dial { next: Instant::now(), tries: 0, busy: false, wanted: false, anew: false });
            }
        }
        if std::mem::replace(&mut self.shown, shows) != shows {
            // Switched off: friends stop seeing it when the connection is a new one.
            if shows { self.show(true) } else { run.links.close_all(b"again") }
        }
        self.say_here();
    }

    /// Everybody is tried again soon: another network, or the app is in front again.
    fn sooner(&mut self) {
        self.dials.values_mut().for_each(Dial::anew);
    }

    /// Something waits for devices that aren't connected.
    fn wanted(&mut self) {
        let Some(run) = self.run.clone() else { return };
        let on = run.links.take_wanted();
        let may: Vec<Node> = run.read(|f| on.into_iter().filter(|e| f.may_connect(e) && !f.my_card().has_endpoint(e)).collect());
        for e in may {
            self.want(&run, e);
        }
    }

    fn want(&mut self, run: &Run, e: Node) {
        if run.links.get(&e).is_some() || self.dials.len() >= 4 * LINKS {
            return;
        }
        let d = self.dials.entry(e).or_insert(Dial { next: Instant::now(), tries: 0, busy: false, wanted: false, anew: false });
        if !d.wanted {
            (d.wanted, d.tries) = (true, 0);
            d.next = Instant::now();
        }
    }

    fn talk(&mut self, chat: &ChatId) {
        let Some(run) = self.run.clone() else { return };
        let on: Vec<Node> = run.read(|f| {
            let me = f.my_card().person;
            let people: Vec<PersonId> = match f.groups().into_iter().find(|g| g.chat == *chat) {
                Some(g) => g.members.into_iter().map(|m| m.0).filter(|p| *p != me).collect(),
                None => f.friends().into_iter().filter(|p| f.chat_with(p) == *chat).collect(),
            };
            people.iter().filter(|p| !f.is_blocked(p)).filter_map(|p| f.friend(p)).flat_map(|c| c.devices.iter().map(|d| d.endpoint)).collect()
        });
        for e in on {
            if let Some(d) = self.dials.get_mut(&e) {
                d.wanted = false;
            }
            self.want(&run, e);
        }
    }

    fn dial(&mut self, now: Instant) {
        let (Some(run), Some(inner)) = (self.run.clone(), self.inner.upgrade()) else { return };
        let mut due: Vec<(bool, Instant, Node)> = self.dials.iter().filter(|(_, d)| !d.busy && d.next <= now).map(|(e, d)| (!d.wanted, d.next, *e)).collect();
        due.sort();
        let free = DIALS.saturating_sub(self.dials.values().filter(|d| d.busy).count());
        for (_, _, e) in due.into_iter().take(free) {
            if run.links.get(&e).is_some() {
                self.dials.remove(&e);
                continue;
            }
            let Ok(id) = EndpointId::from_bytes(&e) else {
                self.dials.remove(&e);
                continue;
            };
            let addr = lock(&run.notes).addrs.get(&id.to_string()).cloned().unwrap_or_else(|| EndpointAddr::new(id));
            let d = self.dials.get_mut(&e).expect("listed");
            (d.busy, d.tries) = (true, d.tries.saturating_add(1));
            let (ep, tx) = (inner.ep.clone(), self.tx.clone());
            run.rt.spawn(async move {
                let how = match tokio::time::timeout(Duration::from_secs(25), async { ep.ready().await.connect(addr, ALPN).await }).await {
                    Ok(Ok(c)) => Ok(c),
                    // An older n0te there, or friends are off: it is there but doesn't answer to this.
                    Ok(Err(x)) => Err(format!("{x:?}").to_lowercase().contains("alpn") || format!("{x:#}").contains("application protocol")),
                    Err(_) => Err(false),
                };
                let _ = tx.send(Cmd::Dialled { id: e, how });
            });
        }
    }

    fn dialled(&mut self, id: Node, how: std::result::Result<Connection, bool>) {
        let Some(run) = self.run.clone() else { return };
        if let Some(d) = self.dials.get_mut(&id) {
            if matches!(how, Err(true)) {
                d.tries = d.tries.max(7);
            }
            d.over(how.is_err());
            // What waits lies at a relay by now, or waits for a sign of life.
            d.wanted &= d.tries < 6;
        }
        if let Ok(conn) = how {
            if !self.around.awake || !run.read(|f| f.may_connect(&id)) {
                conn.close(3u32.into(), b"no");
            } else {
                let l = Link::new(conn, true, false);
                if run.links.add(l.clone()) {
                    self.linked(&l);
                }
            }
        }
        self.look();
    }

    fn incoming(&mut self, conn: Connection) {
        let id = *conn.remote_id().as_bytes();
        let no = |conn: Connection| conn.close(3u32.into(), b"no");
        let Some(run) = self.run.clone() else { return no(conn) };
        let now = run.now();
        let (mine, known, strangers) = run.read(|f| (f.my_card().has_endpoint(&id), f.may_connect(&id), f.settings().on && f.expects_strangers(now)));
        if mine || !self.listens || (!self.around.awake && !strangers) {
            no(conn);
        } else if known {
            let l = Link::new(conn, false, false);
            if run.links.add(l.clone()) {
                self.linked(&l);
            }
        } else if strangers && run.links.strangers() < STRANGERS {
            if run.links.add(Link::new(conn, false, true)) {
                run.net.poke();
                let tx = self.tx.clone();
                run.rt.spawn(async move {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    let _ = tx.send(Cmd::Stranger(id));
                });
            }
        } else {
            no(conn);
        }
    }

    /// Connected with somebody known here.
    fn linked(&mut self, l: &Arc<Link>) {
        let (Some(run), Some(inner)) = (self.run.clone(), self.inner.upgrade()) else { return };
        self.dials.remove(&l.id);
        run.net.met(l.id);
        run.links.tell_where(l, inner.ep.addr());
        if let Some(p) = run.person_of(&l.id) {
            self.show_to(&run, &p);
            files::met(&run, &p);
        }
        self.changed = true;
    }

    fn ended(&mut self, id: Node, last: bool, lived: Duration, no: bool) {
        let Some(run) = self.run.clone() else { return };
        if !last {
            return;
        }
        if let Some(p) = run.person_of(&id)
            && run.links_of(&p).is_empty()
            && lock(&run.there).remove(&p).is_some()
        {
            self.seen(&run, &p);
        }
        self.look();
        let short = if lived > STEADY {
            self.short.remove(&id);
            0
        } else {
            let n = self.short.entry(id).or_default();
            *n += 1;
            *n
        };
        if let Some(d) = self.dials.get_mut(&id).filter(|d| !d.busy) {
            // Usually only the network changed over there, or it is the same person again who
            // shows something else. Whoever hangs up at once (blocked, asleep, out of order)
            // isn't asked every few seconds.
            d.tries = if no { 7 } else { d.tries.max(short) };
            d.next = Instant::now() + if no || short > 3 { pause(d.tries, false) } else { Duration::from_secs(3) };
        }
        self.changed = true;
    }

    /// A sign of life they gave themselves (that their device answers, says nothing: they may
    /// not want to show it).
    fn seen(&mut self, run: &Run, p: &PersonId) {
        let now = run.now();
        lock(&run.notes).seen.insert(p.to_string(), now);
        self.noted = true;
    }

    // --- being there ---

    /// Tells everybody connected what is open here (`F1`'s rules say who sees what).
    fn show(&mut self, again: bool) {
        self.again = None;
        let Some(run) = self.run.clone() else { return };
        if self.around.here.is_none() {
            if !again {
                // Gone: seen by the connection being a new one.
                run.links.close_all(b"again");
            }
            return;
        }
        let people: HashSet<PersonId> = run.links.all().iter().filter_map(|l| run.person_of(&l.id)).collect();
        for p in people {
            self.show_to(&run, &p);
        }
    }

    fn show_to(&mut self, run: &Run, p: &PersonId) {
        let Some((open, label)) = self.around.here.clone() else { return };
        lock(&run.friends).signal(p, Signal::Online { open, label });
        run.net.poke();
        self.again.get_or_insert(Instant::now() + AGAIN);
    }

    // --- what the friends tell ---

    fn told(&mut self, e: Told) {
        let Some(run) = self.run.clone() else { return };
        self.changed = true;
        if let Some(mut n) = run.read(|f| api::news(f, &e)) {
            if let News::Message { chat, quiet, .. } = &mut n {
                *quiet |= lock(&run.notes).muted.contains(chat);
                self.emit(News::Chat { chat: chat.clone() });
            }
            self.emit(n);
        }
        match e {
            Told::Friend { person } => {
                self.look();
                let links = run.links_of(&person);
                if links.is_empty() {
                    self.sooner();
                }
                for l in links {
                    self.linked(&l);
                }
            }
            Told::FriendChanged { person } => {
                self.noted |= lock(&run.notes).odd.remove(&person.to_string());
                self.look();
            }
            Told::CardRefused { person } => self.noted |= lock(&run.notes).odd.insert(person.to_string()),
            Told::Newer { person } => self.noted |= lock(&run.notes).newer.insert(person.to_string()),
            Told::TooMuch { .. } => n0te_platform::diag::log("friends", "a friend sends more than anybody writes"),
            Told::Message { chat, person, .. } => {
                self.seen(&run, &person);
                lock(&run.typing).remove(&(chat, person));
                self.alive(&run, &person);
            }
            Told::Group { .. } | Told::GroupLeft { .. } | Told::Invited { .. } | Told::InDoubt { .. } | Told::DoubtsUs { .. } => self.look(),
            Told::Signal { person, signal } => {
                let now = run.now();
                match signal {
                    Signal::Typing { chat, .. } => {
                        lock(&run.typing).insert((chat, person), now);
                    }
                    Signal::Nudge => {}
                    Signal::Online { open, label } => {
                        self.seen(&run, &person);
                        let t = There { open: n0te_friends::clean(&open.unwrap_or_default(), 200), place: n0te_friends::clean(&label.unwrap_or_default(), 100), at: now };
                        lock(&run.there).insert(person, t);
                    }
                }
            }
            Told::FileWanted { person, offer } => files::wanted(&run, person, offer, true),
            Told::FileReady { person, hash, place } => files::ready(&run, &person, &hash, &place),
            Told::Me | Told::RemovedHere | Told::DevicesUnclear => {
                self.me_changed();
                self.look();
            }
            Told::Damaged { file } => n0te_platform::diag::error("friends", format!("damaged: {}", file.split('/').next().unwrap_or(""))),
            // Shown, or the driver's.
            Told::Request { .. } | Told::Words { .. } | Told::ChatChanged { .. } | Told::State { .. } | Told::Lies { .. } | Told::FileTaken { .. } | Told::Study { .. } => {}
        }
    }

    /// Something came from somebody who isn't connected: they are there right now, perhaps.
    fn alive(&mut self, run: &Run, p: &PersonId) {
        if run.links_of(p).is_empty() {
            let on: Vec<Node> = run.read(|f| f.friend(p).map(|c| c.devices.iter().map(|d| d.endpoint).collect()).unwrap_or_default());
            for e in on {
                self.want(run, e);
            }
        }
    }
}

/// This device's clock.
fn now_ms() -> Millis {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as Millis)
}

fn private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Of the profiles put aside only the last three stay.
fn keep_few(newest: &Path) {
    let Some(dir) = newest.parent() else { return };
    let mut old: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("friends-old-"))).collect();
    old.sort();
    for p in old.iter().take(old.len().saturating_sub(3)) {
        let _ = std::fs::remove_dir_all(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_network_counts_for_the_try_that_is_running_too() {
        let soon = |d: &Dial| d.next <= Instant::now() + Duration::from_secs(1);
        let mut d = Dial { next: Instant::now(), tries: 9, busy: true, wanted: false, anew: false };
        d.anew();
        d.over(true);
        assert!(soon(&d) && d.tries == 0 && !d.busy, "once more, at once");
        (d.busy, d.tries) = (true, 1);
        d.over(true);
        assert!(!soon(&d), "then it rests as ever");
        // Not running: simply now. Nothing is left over for later.
        d.anew();
        assert!(soon(&d));
        d.busy = true;
        d.over(true);
        assert!(!soon(&d));
    }

    #[test]
    fn who_is_never_there_is_asked_for_ever_less() {
        let s = |n, w| pause(n, w).as_secs();
        assert!(s(1, true) < 15 && s(1, false) >= 240);
        // (Up to 15 % more or less, by chance.)
        assert!((2..9).all(|n| s(n, false) * 14 >= s(n - 1, false) * 10));
        assert!(s(50, true) > 3000 && s(50, false) > 3000);
    }
}
