//! The engine: one iroh endpoint, a session per connected device or guest, tasks that keep
//! own devices and joined notebooks connected, a flush loop that announces local changes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use bytes::Bytes;
use iroh::endpoint::{Connection, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, SecretKey};
use loro::VersionVector;
use n0te_core::store::Library;
use tokio::sync::{Notify, mpsc};

use crate::proto::{self, ALPN, Auth, CHUNK, DocKey, GuestAct, Invite, Live, LiveBrush, Msg, NbState, PROTO, PairCode, RemoteGuest, Role, SignedInvite, now_secs};
use crate::state::{self, Banned, DeviceRecord, InviteRecord, JoinedRecord, PendingPair, State};
use crate::{Error, Event, Result};

/// Sharing a browser page with guests (engine/web.rs).
mod line;
mod web;
// pkg2 T: the browser's lists between own devices.
mod browser;
// pkg G: own devices working together (their news, shared settings, knocking, renaming …).
mod together;
// pkg F3: friends (a thread and a runtime of their own; see there).
mod friends;
pub use friends::{FriendsOptions, friends_alone};
pub use web::WebShared;

pub struct EngineOptions {
    /// Shown to other devices ("Laptop", "Tablet").
    pub device_name: String,
    /// Tests: localhost only — no relays, no address lookup. Production: n0 relays + lookup.
    pub local_only: bool,
    /// Receives events on an engine thread. Without one, use [`Engine::events`].
    pub listener: Option<Arc<dyn Fn(Event) + Send + Sync>>,
    /// Test hook: as a guest, push edits even with a read-only invite (the owner must refuse).
    #[doc(hidden)]
    pub guest_ignores_role: bool,
    /// Test hook: the cloud's backends (tests use memory; by default the real providers).
    #[doc(hidden)]
    pub cloud_backends: Option<n0te_cloud::manager::Factory>,
    /// Test hook: how long a peer that beats may stay silent before its link counts as stalled
    /// (default [`STALL_AFTER`]; beats go every fifth of it).
    #[doc(hidden)]
    pub stall_after: Option<Duration>,
    /// Test hook: talk like 0.48 (never say which notebooks are open, no beats, no household):
    /// such a guest is in while connected.
    #[doc(hidden)]
    pub like_048: bool,
    /// Test hook: opening connections takes so much longer.
    #[doc(hidden)]
    pub slow_line: Duration,
    /// Test hook: so many tries to open connections fail.
    #[doc(hidden)]
    pub fail_line: u32,
    /// pkg F3: friends (phones and tablets set `asleep`; the rest is for tests).
    pub friends: FriendsOptions,
}

impl EngineOptions {
    pub fn new(device_name: impl Into<String>) -> Self {
        EngineOptions { device_name: device_name.into(), local_only: false, listener: None, guest_ignores_role: false, cloud_backends: None, stall_after: None, like_048: false, slow_line: Duration::ZERO, fail_line: 0, friends: FriendsOptions::default() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub online: bool,
    /// Unix seconds (0 = not yet).
    pub last_seen: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GuestInfo {
    pub invite: String,
    pub notebook: String,
    pub name: String,
    /// The guest's id (its presence and live strokes carry it).
    pub device: String,
    pub role: Role,
    /// None: our guest; Some(id): a guest of that own device (the laptop's guest, seen on the
    /// tablet), let in, removed and summoned through it.
    pub via: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InviteInfo {
    pub id: String,
    pub notebook: String,
    pub title: String,
    pub role: Role,
    pub expires: u64,
    pub created: u64,
    pub revoked: bool,
    pub link: String,
    /// Guests connected with it right now.
    pub online: usize,
    /// New guests wait until the owner lets them in.
    pub approve: bool,
    /// Only one device may come in with it.
    pub single: bool,
    pub pin: Option<String>,
    /// Devices that came in so far.
    pub members: usize,
    /// Devices the owner removed.
    pub banned: Vec<Banned>,
    /// "Für eine Person": the first device and its own paired devices only.
    pub person: bool,
    /// The validity picked last: 0 = never, 1, 7 or 30 days; None: another date
    /// ([`crate::state::validity_days`]).
    pub days: Option<u32>,
}

/// How a new invite lets guests in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InviteOptions {
    /// New guests wait until the owner lets them in ([`Engine::admit`]).
    pub approve: bool,
    /// Only the first device may come in.
    pub single: bool,
    /// New guests have to give it (devices already in don't).
    pub pin: Option<String>,
    /// "Für eine Person": the first device that comes in binds it; then only that device and
    /// its own paired devices may (the same person's laptop and tablet).
    pub person: bool,
}

/// Why a guest was turned away (the app asks for the PIN on these).
pub const PIN_NEEDED: &str = "PIN nötig";
pub const PIN_WRONG: &str = "PIN falsch";
/// Why another person's device was turned away by an invite "für eine Person".
pub const ONE_PERSON: &str = "Diese Einladung gilt nur für eine Person";

#[derive(Debug, Clone, PartialEq)]
pub struct JoinedInfo {
    pub invite: String,
    pub notebook: String,
    pub title: String,
    pub role: Role,
    pub owner: String,
    pub owner_name: String,
    pub online: bool,
    pub revoked: bool,
    /// The owner (or one of its own devices) has the notebook open right now (as it told us;
    /// owners before 0.49 don't tell).
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub node_id: String,
    pub devices: Vec<DeviceInfo>,
    pub guests: Vec<GuestInfo>,
    /// New guests waiting to be let in.
    pub waiting: Vec<GuestInfo>,
    pub joined: Vec<JoinedInfo>,
    /// (notebook, unix seconds of the last change received or sent).
    pub last_sync: Vec<(String, u64)>,
    /// The home relay this device is reachable through (None: only directly / on the LAN).
    pub relay: Option<String>,
    /// Direct addresses (LAN / public) known for this device.
    pub direct_addrs: usize,
}

/// How far a notebook has got to the user's other devices and the cloud
/// ([`Engine::sync_states`]).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct NbSync {
    pub notebook: String,
    /// Own devices that hold exactly what this one holds (as they last told us), by id.
    pub synced: Vec<String>,
    /// Own devices that lack something of it, or have something this one lacks, by name.
    pub behind: Vec<String>,
    /// One of those is connected right now: it is on its way.
    pub syncing: bool,
    /// The cloud: None without cloud sync, Some(true) when it has all of it.
    pub cloud: Option<bool>,
}

impl NbSync {
    /// "synced" (everywhere it goes), "syncing", "behind" (somewhere it hasn't got to yet) or
    /// "none" (no other device and no cloud: nothing to show).
    pub fn verdict(&self) -> &'static str {
        if self.synced.is_empty() && self.behind.is_empty() && self.cloud.is_none() {
            "none"
        } else if self.behind.is_empty() && self.cloud != Some(false) {
            "synced"
        } else if self.syncing {
            "syncing"
        } else {
            "behind"
        }
    }
}

/// Who is on the other end of a session.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// A paired own device: everything syncs both ways.
    Own,
    /// Our guest (we own the notebook).
    Guest { invite: String, notebook: String, role: Role },
    /// The owner of a notebook we joined as a guest.
    Host { invite: String, notebook: String, role: Role },
}

impl Kind {
    fn scope(&self) -> Option<&str> {
        match self {
            Kind::Own => None,
            Kind::Guest { notebook, .. } | Kind::Host { notebook, .. } => Some(notebook),
        }
    }
    fn covers(&self, notebook: &str) -> bool {
        self.scope().is_none_or(|s| s == notebook)
    }
    fn invite(&self) -> Option<&str> {
        match self {
            Kind::Own => None,
            Kind::Guest { invite, .. } | Kind::Host { invite, .. } => Some(invite),
        }
    }
}

/// Where a session sits in [`Inner::sessions`]: the peer, plus the invite for guests and hosts.
/// Two devices share one connection for syncing as own devices, but one per shared notebook
/// (a guest of two notebooks of the same owner: two connections, side by side).
type SessionKey = (EndpointId, Option<String>);

fn own_key(id: EndpointId) -> SessionKey {
    (id, None)
}

struct Session {
    peer: EndpointId,
    /// What the peer calls itself (it may rename itself while connected: [`Live::Names`]).
    name: Mutex<String>,
    kind: Kind,
    conn: Connection,
    tx: mpsc::UnboundedSender<Msg>,
    dialed_by_me: bool,
    /// What the peer has, as far as we know (from its announces and what we sent).
    their: Mutex<HashMap<(String, DocKey), Vec<u8>>>,
    /// What the peer last announced per notebook (only what it said itself: the sync status
    /// must not count what is merely on its way).
    heard: Mutex<HashMap<String, NbState>>,
    blobs_in: Mutex<HashMap<String, Vec<u8>>>,
    /// Big blobs coming in (video files), written to a file as they come ([`STREAM_FROM`]).
    files_in: Mutex<HashMap<String, FileIn>>,
    /// Bytes of blob pieces handed to the writer and not written yet: a big blob is read from
    /// its file only as fast as they go out.
    queued: AtomicU64,
    wanted: Mutex<HashSet<String>>,
    ended: Notify,
    /// A guest of ours: whether it has the notebook open ([`Live::Attend`]).
    attend: Mutex<Attend>,
    /// The notebooks the peer says it has open (own devices, the owner of a joined notebook).
    their_open: Mutex<HashSet<String>>,
    /// When something last came from the peer: a piece of a frame or a datagram.
    last_in: Mutex<Instant>,
    /// The peer beats ([`Live::Beat`]): its silence means a stalled link.
    beats: AtomicBool,
    /// A frame from the peer is being handled (its silence meanwhile is ours).
    busy: AtomicBool,
    /// A summons for this guest waiting until it has the notebook (or has it open): sent right
    /// after the notebook's updates, so it never comes before the page it points at.
    owed_summon: Mutex<Option<OwedSummon>>,
    /// Updates of this peer's that couldn't be stored, in a row (see `Inner::ask_again`).
    unstored: AtomicU32,
    /// The notebooks to ask for again, with what we have of each (not empty: an ask is
    /// waiting to go).
    ask: Mutex<HashMap<String, NbState>>,
}

/// Blobs bigger than this (video files) go piece by piece from and to their files, never whole in
/// memory (older versions send and take them whole; they never ask for video files).
const STREAM_FROM: u64 = 16 << 20;
/// At most this much of a streamed blob waits for the writer.
const STREAM_AHEAD: u64 = 8 << 20;
/// The largest blob taken (a video file of hours).
const STREAM_MAX: u64 = 16 << 30;

/// A big blob coming in: its file in the library's blob folder (until it checks out), its hash
/// so far, how much came. The file goes when this does unless it was taken.
struct FileIn {
    file: std::fs::File,
    hasher: blake3::Hasher,
    len: u64,
    tmp: PathBuf,
}

impl Drop for FileIn {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.tmp);
    }
}

/// A summons kept for a session ([`Session::owed_summon`]).
struct OwedSummon {
    notebook: String,
    sheet: String,
    viewport: [f32; 4],
    until: Instant,
}

/// How long a summons waits for its guest (to get the notebook, to open it).
const SUMMON_WAIT: Duration = Duration::from_secs(30);

/// A summons that came before the page it points at ([`Inner::held`]), handed to the app once
/// the page is here.
struct HeldSummon {
    device: String,
    notebook: String,
    sheet: String,
    viewport: [f32; 4],
    until: Instant,
}

/// How long a summons waits here for its page to arrive.
const HOLD_SUMMON: Duration = Duration::from_secs(60);

/// How long a peer that beats may be silent before its link counts as stalled.
pub const STALL_AFTER: Duration = Duration::from_secs(25);

/// Whether a guest of ours is in the notebook ([`Live::Attend`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attend {
    /// Nothing heard yet: its first message tells (an attendance, or something else).
    Unknown,
    /// An older guest that never says: in while connected (as before 0.49).
    Legacy,
    /// It has the notebook open.
    Open,
    /// Connected (syncing in the background), but it doesn't have the notebook open.
    Closed,
}

impl Attend {
    fn present(self) -> bool {
        matches!(self, Attend::Legacy | Attend::Open)
    }
}

impl Session {
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }
    /// A guest of ours that is in the notebook now (others: false).
    fn present(&self) -> bool {
        matches!(self.kind, Kind::Guest { .. }) && self.attend.lock().expect("attend").present()
    }
    fn heard_now(&self) {
        *self.last_in.lock().expect("last_in") = Instant::now();
    }
    fn id(&self) -> String {
        self.peer.to_string()
    }
    fn name(&self) -> String {
        self.name.lock().expect("name").clone()
    }
    fn key(&self) -> SessionKey {
        (self.peer, self.kind.invite().map(str::to_string))
    }
}

struct Inner {
    root: PathBuf,
    lib: Library,
    ep: Arc<line::Line>,
    key: SecretKey,
    /// This device's name (own devices see it).
    name: Mutex<String>,
    /// The person's name (guests, owners of notebooks we joined, invite links); "": the device's.
    person: Mutex<String>,
    guest_ignores_role: bool,
    /// Whether guests get our presence (where we look, the laser); own devices always do.
    share_view: AtomicBool,
    emit: Box<dyn Fn(Event) + Send + Sync>,
    state: Mutex<State>,
    sessions: Mutex<HashMap<SessionKey, Arc<Session>>>,
    /// Own devices with a running dial loop.
    dialing: Mutex<HashSet<EndpointId>>,
    /// Joined invites with a running host loop (one each: two would take turns forever).
    hosting: Mutex<HashSet<String>>,
    dirty: Mutex<HashSet<String>>,
    dirty_notify: Notify,
    vv_cache: Mutex<HashMap<PathBuf, (SystemTime, u64, Vec<u8>)>>,
    last_sync: Mutex<HashMap<String, u64>>,
    /// Change stamps (see `Library::change_stamp`) last seen per notebook.
    stamps: Mutex<HashMap<String, u64>>,
    closed: AtomicBool,
    shutdown: Notify,
    /// New guests waiting for the owner (invites with approval).
    lobby: Mutex<Vec<Knock>>,
    /// Blobs peers asked for that aren't here yet (a page came before its picture, which is
    /// still on its way from another device): sent to them when it comes.
    owed: Mutex<HashMap<String, Vec<std::sync::Weak<Session>>>>,
    /// Sync and backups through the user's cloud (see n0te-cloud), started with the engine.
    cloud: std::sync::OnceLock<Arc<n0te_cloud::Cloud>>,
    /// Own device id → notebook → fingerprint of the state both held last ([`state_digest`]),
    /// kept in `<root>/sync/synced.json`: the library's sync marks survive restarts.
    synced: Mutex<HashMap<String, HashMap<String, String>>>,
    synced_dirty: AtomicBool,
    /// The guests of our own devices (connected, waiting), as they last told us.
    remote: Mutex<HashMap<EndpointId, (Vec<RemoteGuest>, Vec<RemoteGuest>)>>,
    /// Our laser pointer's look, and what went out last (see [`Engine::send_laser`]).
    laser: Mutex<LaserOut>,
    /// Who leads our guests' views ([`Engine::set_lead`]): notebook → all its guests (None) or
    /// one (Some(id)) → the leader (None: this device; Some: an own device, through us).
    leads: Mutex<HashMap<String, HashMap<Option<String>, Option<EndpointId>>>>,
    /// The last presence (encoded) of this device (None) and of each own device per notebook:
    /// a guest that starts to be led gets the leader's view at once.
    presence: Mutex<HashMap<(Option<EndpointId>, String), Vec<u8>>>,
    /// As a guest: the notebooks whose owner leads our view.
    led: Mutex<HashSet<String>>,
    /// Browser pages shared with guests (engine/web.rs).
    web: Mutex<web::WebState>,
    /// The notebooks this device's apps have open, per app ([`Engine::set_open`]).
    open_by: Mutex<HashMap<String, HashSet<String>>>,
    /// Summons that came before their page ([`HeldSummon`]).
    held: Mutex<Vec<HeldSummon>>,
    /// Woken when the network changed: dial loops waiting to try again try at once.
    kick: Notify,
    /// How long a beating peer may be silent ([`STALL_AFTER`]).
    stall_after: Duration,
    /// Test hook ([`Engine::hold_writes`]): nothing is written to any peer while on.
    hold_writes: AtomicBool,
    /// Guests sent away to come straight back (new rights): their return isn't announced.
    quiet_return: Mutex<HashMap<SessionKey, Instant>>,
    /// Test hook ([`EngineOptions::like_048`]).
    like_048: bool,
    /// Summons for a guest of ours by name whose session isn't up yet (it just came in): handed
    /// to its session when it starts.
    early_summons: Mutex<Vec<(EndpointId, OwedSummon)>>,
    /// The browser's lists as this engine keeps them (pkg2 T, engine/browser.rs; read lazily).
    browser: Mutex<Option<n0te_core::websync::Snapshot>>,
    /// pkg G: own devices working together (engine/together.rs).
    together: Mutex<together::Together>,
    /// pkg F3 (engine/friends.rs). The sync only ever drops notes there.
    friends: friends::Part,
}

/// How long a guest sent away to come back with new rights may take to be back quietly.
const QUIET_RETURN: Duration = Duration::from_secs(20);

/// Our laser pointer's look as set, the look last sent (with its notebook), whether the
/// pointer is down.
#[derive(Default)]
struct LaserOut {
    look: n0te_core::laser::Pointer,
    sent: Option<(String, n0te_core::laser::Pointer)>,
    down: bool,
}

/// Blobs waited for on behalf of peers at most (each a few bytes of bookkeeping).
const MAX_OWED: usize = 4096;
/// The largest picture [`Engine::send_clip`] sends (and takes): a big cut-out at full resolution.
pub const MAX_CLIP: usize = 32 << 20;

/// A guest at the door: let in (true) or turned away (false) through `tx`.
struct Knock {
    invite: String,
    notebook: String,
    name: String,
    device: EndpointId,
    role: Role,
    tx: tokio::sync::oneshot::Sender<bool>,
}

/// The running sync engine. Methods block briefly (they hand work to the engine's runtime).
pub struct Engine {
    rt: Option<tokio::runtime::Runtime>,
    inner: Arc<Inner>,
    events: Mutex<Option<std::sync::mpsc::Receiver<Event>>>,
}

fn empty_vv() -> Vec<u8> {
    VersionVector::new().encode()
}

/// Whether `a` lacks something `b` has (version vectors, Loro encoding).
fn lacks(a: &[u8], b: &[u8]) -> bool {
    if b.is_empty() {
        return false;
    }
    if a.is_empty() {
        return true;
    }
    match (VersionVector::decode(a), VersionVector::decode(b)) {
        (Ok(a), Ok(b)) => !matches!(a.partial_cmp(&b), Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)),
        _ => true,
    }
}

fn merged(a: &[u8], b: &[u8]) -> Vec<u8> {
    match (VersionVector::decode(a), VersionVector::decode(b)) {
        (Ok(mut a), Ok(b)) => {
            a.merge(&b);
            a.encode()
        }
        (Err(_), _) => b.to_vec(),
        (_, Err(_)) => a.to_vec(),
    }
}

/// A version vector as sorted (peer, counter) pairs (its encoding needn't be canonical).
fn vv_pairs(v: &[u8]) -> Vec<(u64, i32)> {
    let mut out: Vec<(u64, i32)> = VersionVector::decode(v).map(|vv| vv.iter().map(|(p, c)| (*p, *c)).filter(|(_, c)| *c > 0).collect()).unwrap_or_default();
    out.sort_unstable();
    out
}

/// A fingerprint of everything a notebook holds here (its documents' versions).
fn state_digest(s: &NbState) -> String {
    let mut h = blake3::Hasher::new();
    h.update(b"index");
    for (p, c) in vv_pairs(&s.index) {
        h.update(&p.to_le_bytes());
        h.update(&c.to_le_bytes());
    }
    let mut sheets: Vec<&(String, Vec<u8>)> = s.sheets.iter().collect();
    sheets.sort_by(|a, b| a.0.cmp(&b.0));
    for (sid, vv) in sheets {
        let pairs = vv_pairs(vv);
        if pairs.is_empty() {
            continue;
        }
        h.update(sid.as_bytes());
        for (p, c) in pairs {
            h.update(&p.to_le_bytes());
            h.update(&c.to_le_bytes());
        }
    }
    h.finalize().to_hex()[..32].to_string()
}

/// Whether two states of a notebook hold the same (neither lacks anything of the other).
fn same_state(a: &NbState, b: &NbState) -> bool {
    if a.index.is_empty() || b.index.is_empty() || lacks(&a.index, &b.index) || lacks(&b.index, &a.index) {
        return false;
    }
    let get = |s: &NbState, sid: &str| s.sheets.iter().find(|(k, _)| k == sid).map(|(_, v)| v.clone()).unwrap_or_default();
    a.sheets.iter().chain(b.sheets.iter()).all(|(sid, _)| {
        let (x, y) = (get(a, sid), get(b, sid));
        !lacks(&x, &y) && !lacks(&y, &x)
    })
}

fn synced_path(root: &Path) -> PathBuf {
    root.join("sync").join("synced.json")
}

fn parse_id(s: &str) -> Result<EndpointId> {
    EndpointId::from_str(s).map_err(|_| Error::Invalid(format!("unbekanntes Gerät {s}")))
}

impl Engine {
    /// Starts the engine for the library at `root` (the notes app's library directory).
    pub fn start(root: impl AsRef<Path>, opts: EngineOptions) -> Result<Engine> {
        let mut steps = Steps::new();
        let root = root.as_ref().to_path_buf();
        let root_for_synced = root.clone();
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().thread_name("n0te-sync").build()?;
        steps.did("runtime");
        let lib = Library::open_as(&root, "sync")?;
        steps.did("library");
        let key = state::load_or_create_key(&root)?;
        let state = State::load(&root)?;
        steps.did("state");
        let person = state.person();
        let ep = Arc::new(line::Line::new(key.public()));
        let (line, line_key) = (ep.clone(), key.clone());
        let (events_tx, events_rx) = std::sync::mpsc::channel();
        let emit: Box<dyn Fn(Event) + Send + Sync> = match opts.listener {
            Some(l) => Box::new(move |e| l(e)),
            None => {
                let tx = Mutex::new(events_tx);
                Box::new(move |e| {
                    let _ = tx.lock().expect("events").send(e);
                })
            }
        };
        let friends = friends::Part::new(&root, opts.friends, opts.local_only);
        let inner = Arc::new(Inner {
            root,
            lib,
            ep,
            key,
            name: Mutex::new(opts.device_name),
            person: Mutex::new(person),
            guest_ignores_role: opts.guest_ignores_role,
            share_view: AtomicBool::new(true),
            emit,
            state: Mutex::new(state),
            sessions: Mutex::new(HashMap::new()),
            dialing: Mutex::new(HashSet::new()),
            hosting: Mutex::new(HashSet::new()),
            dirty: Mutex::new(HashSet::new()),
            dirty_notify: Notify::new(),
            vv_cache: Mutex::new(HashMap::new()),
            last_sync: Mutex::new(HashMap::new()),
            stamps: Mutex::new(HashMap::new()),
            closed: AtomicBool::new(false),
            shutdown: Notify::new(),
            lobby: Mutex::new(Vec::new()),
            owed: Mutex::new(HashMap::new()),
            cloud: std::sync::OnceLock::new(),
            synced: Mutex::new(std::fs::read(synced_path(&root_for_synced)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            synced_dirty: AtomicBool::new(false),
            remote: Mutex::new(HashMap::new()),
            laser: Mutex::new(LaserOut::default()),
            leads: Mutex::new(HashMap::new()),
            presence: Mutex::new(HashMap::new()),
            led: Mutex::new(HashSet::new()),
            web: Mutex::new(web::WebState::default()),
            open_by: Mutex::new(HashMap::new()),
            held: Mutex::new(Vec::new()),
            kick: Notify::new(),
            stall_after: opts.stall_after.unwrap_or(STALL_AFTER),
            hold_writes: AtomicBool::new(false),
            quiet_return: Mutex::new(HashMap::new()),
            like_048: opts.like_048,
            early_summons: Mutex::new(Vec::new()),
            browser: Mutex::new(None),
            together: Mutex::new(together::Together::default()),
            friends,
        });
        steps.did("engine");
        // Changes made before we started count as seen; the first announce covers them.
        for id in inner.lib.notebook_ids().unwrap_or_default() {
            let s = inner.lib.change_stamp(&id);
            inner.stamps.lock().expect("stamps").insert(id, s);
        }
        steps.did("notebooks");
        let weak = Arc::downgrade(&inner);
        let failed = move |e: String| {
            n0te_platform::diag::error("sync", format!("no connections: {e}"));
            if let Some(i) = weak.upgrade() {
                (i.emit)(Event::SyncError { message: format!("Verbindungen gehen gerade nicht: {e}") });
            }
        };
        rt.spawn(line.open(line_key, opts.local_only, opts.slow_line, opts.fail_line, failed));
        rt.spawn(accept_loop(inner.clone()));
        rt.spawn(flush_loop(inner.clone()));
        rt.spawn(watch_loop(inner.clone()));
        // The cloud: its device id is this library's endpoint id (short), its events become the
        // engine's (reloads, announces to directly connected devices, accounts for own devices).
        let weak = Arc::downgrade(&inner);
        let device: String = inner.ep.id().to_string().chars().take(16).collect();
        let on_event: Arc<dyn Fn(n0te_cloud::CloudEvent) + Send + Sync> = Arc::new(move |e| {
            if let Some(i) = weak.upgrade() {
                i.on_cloud(e);
            }
        });
        steps.did("tasks");
        let started = match opts.cloud_backends {
            Some(f) => n0te_cloud::Cloud::start_with(&inner.root, &device, &inner.device_name(), on_event, f),
            None => n0te_cloud::Cloud::start(&inner.root, &device, &inner.device_name(), on_event),
        };
        match started {
            Ok(c) => {
                let _ = inner.cloud.set(c);
            }
            Err(e) => (inner.emit)(Event::SyncError { message: format!("Cloud: {e}") }),
        }
        steps.did("cloud");
        inner.friends.begin(&inner);
        steps.did("friends");
        let devices: Vec<EndpointId> = inner.state.lock().expect("state").devices.iter().filter_map(|d| parse_id(&d.id).ok()).collect();
        for id in devices {
            spawn_dial(&rt, &inner, id, None);
        }
        let joined: Vec<String> = {
            let mut st = inner.state.lock().expect("state");
            // One membership per notebook and owner (0.12.0 could keep two; they blocked each
            // other as duplicate connections): the newest — the last joined — stays.
            let before = st.joined.len();
            let mut seen = HashSet::new();
            let mut keep: Vec<JoinedRecord> = st.joined.drain(..).rev().filter(|j| seen.insert((j.notebook.clone(), j.owner.clone()))).collect();
            keep.reverse();
            st.joined = keep;
            if st.joined.len() != before {
                let _ = st.save_joined();
            }
            st.joined.iter().filter(|j| !j.revoked).map(|j| j.invite.clone()).collect()
        };
        for invite in joined {
            spawn_host(&rt, &inner, invite, None);
        }
        steps.did("devices");
        steps.tell();
        Ok(Engine { rt: Some(rt), inner, events: Mutex::new(Some(events_rx)) })
    }

    fn rt(&self) -> &tokio::runtime::Runtime {
        self.rt.as_ref().expect("running")
    }

    /// Events, when no listener was given (take once).
    pub fn events(&self) -> Option<std::sync::mpsc::Receiver<Event>> {
        self.events.lock().expect("events").take()
    }

    pub fn node_id(&self) -> String {
        self.inner.ep.id().to_string()
    }

    /// This device's current address (endpoint id, relay, direct addresses).
    /// (Right after the start: waits until connections are open.)
    pub fn addr(&self) -> EndpointAddr {
        // (Not `block_on`: also called from inside other runtimes.)
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while !self.inner.ep.is_open() && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.inner.ep.addr()
    }

    /// A one-time code (valid 15 minutes) for pairing another own device.
    pub fn pair_code(&self) -> Result<String> {
        let inner = &self.inner;
        // Wait briefly for a relay so the code works beyond the LAN.
        let ep = inner.ep.clone();
        let _ = self.rt().block_on(async move {
            let _ = tokio::time::timeout(Duration::from_secs(15), ep.ready()).await;
            tokio::time::timeout(Duration::from_secs(4), ep.online()).await
        });
        let mut secret = [0u8; 32];
        rand::Rng::fill(&mut rand::rng(), &mut secret);
        {
            let mut st = inner.state.lock().expect("state");
            st.reload_pending();
            let now = now_secs();
            st.pending.retain(|p| p.expires > now);
            st.pending.push(PendingPair { secret, expires: now + 15 * 60 });
            st.save_pending()?;
        }
        Ok(PairCode { addr: inner.ep.addr(), secret, name: inner.device_name() }.to_text())
    }

    /// Pairs with the device that made `code`; both sides trust each other from now on.
    pub fn accept_pair(&self, code: &str) -> Result<DeviceInfo> {
        let code = PairCode::parse(code)?;
        let inner = self.inner.clone();
        if code.addr.id == inner.ep.id() {
            return Err(Error::Invalid("Das ist der Code dieses Geräts".into()));
        }
        let proof = proto::pair_proof(&code.secret, &code.addr.id, &inner.ep.id());
        let est = self.rt().block_on(connect(&inner, code.addr.clone(), Auth::Pair { proof }))?;
        let device = DeviceRecord { id: code.addr.id.to_string(), name: est.name.clone(), addr: code.addr.clone(), paired: now_secs(), last_seen: now_secs(), person: String::new() };
        let info = inner.add_device(device);
        (inner.emit)(Event::Paired { device: info.clone() });
        spawn_dial(self.rt(), &inner, code.addr.id, Some(est));
        Ok(info)
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        self.inner.device_infos()
    }

    /// Forgets an own device (it can no longer sync with this one).
    pub fn remove_device(&self, id: &str) -> Result<()> {
        parse_id(id)?;
        self.inner.forget_device(id);
        Ok(())
    }

    pub fn status(&self) -> Status {
        let inner = &self.inner;
        let sessions = inner.sessions.lock().expect("sessions");
        // Guests count while they have the notebook open (merely running n0te at home doesn't).
        let guests = sessions
            .values()
            .filter(|s| s.present())
            .filter_map(|s| match &s.kind {
                Kind::Guest { invite, notebook, role } => Some(GuestInfo { invite: invite.clone(), notebook: notebook.clone(), name: s.name(), device: s.id(), role: *role, via: None }),
                _ => None,
            })
            .collect();
        // Joined invites whose owner is connected (and whether it has the notebook open).
        let online_hosts: HashMap<String, bool> = sessions
            .values()
            .filter_map(|s| match &s.kind {
                Kind::Host { invite, notebook, .. } => Some((invite.clone(), s.their_open.lock().expect("open").contains(notebook))),
                _ => None,
            })
            .collect();
        drop(sessions);
        let mut guests: Vec<GuestInfo> = guests;
        let mut waiting: Vec<GuestInfo> = inner
            .lobby
            .lock()
            .expect("lobby")
            .iter()
            .map(|k| GuestInfo { invite: k.invite.clone(), notebook: k.notebook.clone(), name: k.name.clone(), device: k.device.to_string(), role: k.role, via: None })
            .collect();
        // The guests of our own devices (the laptop's, seen on the tablet).
        let remote_info = |g: &RemoteGuest, via: &EndpointId| GuestInfo { invite: g.invite.clone(), notebook: g.notebook.clone(), name: g.name.clone(), device: g.device.clone(), role: if g.write { Role::ReadWrite } else { Role::Read }, via: Some(via.to_string()) };
        for (via, (g, w)) in inner.remote.lock().expect("remote").iter() {
            guests.extend(g.iter().map(|x| remote_info(x, via)));
            waiting.extend(w.iter().map(|x| remote_info(x, via)));
        }
        let st = inner.state.lock().expect("state");
        let mut joined: Vec<JoinedInfo> = st
            .joined
            .iter()
            .map(|j| JoinedInfo {
                invite: j.invite.clone(),
                notebook: j.notebook.clone(),
                title: j.title.clone(),
                role: j.role,
                owner: j.owner.clone(),
                owner_name: j.owner_name.clone(),
                online: online_hosts.contains_key(&j.invite),
                revoked: j.revoked,
                live: online_hosts.get(&j.invite).copied().unwrap_or(false),
            })
            .collect();
        drop(st);
        // Where one can join now first: the owner in it, then reachable, then the rest, taken
        // back ones last (else as joined: a stable sort).
        joined.sort_by_key(|j| if j.revoked { 3 } else if j.live { 0 } else if j.online { 1 } else { 2 });
        let mut last_sync: Vec<(String, u64)> = inner.last_sync.lock().expect("sync").iter().map(|(k, v)| (k.clone(), *v)).collect();
        last_sync.sort();
        let addr = inner.ep.addr();
        let relay = addr.relay_urls().next().map(|u| u.to_string());
        let direct_addrs = addr.ip_addrs().count();
        Status { node_id: inner.ep.id().to_string(), devices: inner.device_infos(), guests, waiting, joined, last_sync, relay, direct_addrs }
    }

    /// Per notebook: which own devices hold exactly what this one holds (as they last told
    /// us), which don't, and whether the cloud has it all. The library shows it as a mark.
    pub fn sync_states(&self) -> Vec<NbSync> {
        let inner = &self.inner;
        let devices: Vec<(String, String)> = inner.state.lock().expect("state").devices.iter().map(|d| (d.id.clone(), d.name.clone())).collect();
        let online: HashSet<String> = inner.sessions.lock().expect("sessions").values().filter(|s| s.kind == Kind::Own).map(|s| s.id()).collect();
        let marks = inner.synced.lock().expect("synced").clone();
        let cloud = inner.cloud.get().cloned();
        let mut out = Vec::new();
        for nb in inner.lib.notebook_ids().unwrap_or_default() {
            if inner.lib.is_trashed(&nb) {
                continue;
            }
            let mine = inner.my_state(&nb);
            if mine.index.is_empty() {
                continue;
            }
            let d = state_digest(&mine);
            let (mut synced, mut behind, mut syncing) = (Vec::new(), Vec::new(), false);
            for (id, name) in &devices {
                if marks.get(id).and_then(|m| m.get(&nb)) == Some(&d) {
                    synced.push(id.clone());
                } else {
                    behind.push(name.clone());
                    syncing |= online.contains(id);
                }
            }
            let cloud = cloud.as_ref().and_then(|c| c.unsynced(&nb)).map(|pending| !pending);
            out.push(NbSync { notebook: nb, synced, behind, syncing, cloud });
        }
        out
    }

    /// Tell the engine a notebook was saved here (it also notices by itself within a second).
    pub fn notify_local_change(&self, notebook: &str) {
        self.inner.mark_dirty(notebook);
    }

    /// Which notebooks app `app` has open now, all of them each time (any name, one per window
    /// or process; an empty list when it closes). A guest is "in" a joined notebook — listed at
    /// the owner, "… ist dazugekommen", summoned — only while one of its apps has it open;
    /// merely running n0te keeps it syncing in the background. The owner's guests hear the same
    /// of the owner (their "Geteilt mit mir" shows it live).
    pub fn set_open(&self, app: &str, notebooks: &[String]) {
        let changed: Vec<String> = {
            let mut by = self.inner.open_by.lock().expect("open");
            let before: HashSet<String> = by.values().flatten().cloned().collect();
            let set: HashSet<String> = notebooks.iter().filter(|n| !n.is_empty()).cloned().collect();
            if set.is_empty() {
                by.remove(app);
            } else {
                by.insert(app.to_string(), set);
            }
            let after: HashSet<String> = by.values().flatten().cloned().collect();
            before.symmetric_difference(&after).cloned().collect()
        };
        for nb in changed {
            self.inner.tell_open(&nb);
        }
    }

    /// The network may have changed (Android tells: iroh can't see it there): paths are looked
    /// for again, and connections waiting to be dialled again are dialled at once.
    pub fn network_change(&self) {
        let ep = self.inner.ep.clone();
        self.rt().spawn(async move { ep.network_change().await });
        self.inner.kick.notify_waiters();
        self.inner.friends.network();
    }

    /// Test hook: nothing is written to any peer while `on` (the connections stay up: a stalled
    /// link as the other side sees it).
    #[doc(hidden)]
    pub fn hold_writes(&self, on: bool) {
        self.inner.hold_writes.store(on, Ordering::SeqCst);
    }

    /// This device's name (own devices see it) and the person's (guests, owners of notebooks we
    /// joined, invite links); None keeps one, an empty person's name means the device's. Takes
    /// effect at once: connected peers are told (older ones see it when they connect again). The
    /// person's name is kept for the next start.
    pub fn set_names(&self, device: Option<&str>, person: Option<&str>) {
        let inner = &self.inner;
        let clean = |s: &str| s.trim().chars().take(64).collect::<String>();
        let mut changed = false;
        if let Some(d) = device.map(clean).filter(|d| !d.is_empty()) {
            changed |= std::mem::replace(&mut *inner.name.lock().expect("name"), d.clone()) != d;
        }
        if let Some(p) = person.map(clean) {
            changed |= std::mem::replace(&mut *inner.person.lock().expect("person"), p.clone()) != p;
            let _ = inner.state.lock().expect("state").save_person(&p);
        }
        if changed {
            inner.tell_names();
        }
    }

    /// (device's name, person's name as set: "" if none).
    pub fn names(&self) -> (String, String) {
        (self.inner.device_name(), self.inner.person.lock().expect("person").clone())
    }

    /// A person's name one of the own devices uses already (to suggest when this one asks).
    pub fn person_hint(&self) -> Option<String> {
        self.inner.state.lock().expect("state").devices.iter().map(|d| d.person.clone()).find(|p| !p.is_empty())
    }

    /// Where this device looks in `notebook` (viewport in page points: x0, y0, x1, y1) and its
    /// laser pointer, to all devices (and guests) with that notebook.
    pub fn send_presence(&self, notebook: &str, sheet: Option<&str>, viewport: [f32; 4], zoom: f32, laser: Option<[f32; 2]>) {
        let live = Live::Presence { notebook: notebook.into(), sheet: sheet.map(Into::into), viewport, zoom, laser };
        let inner = &self.inner;
        inner.presence.lock().expect("presence").insert((None, notebook.to_string()), proto::encode(&live));
        let share = inner.share_view.load(Ordering::Relaxed);
        // Own devices (and, as a guest, the owner) always; our guests when we share our view or
        // lead them, never while an own device leads them (they follow its view then).
        inner.send_live_if(
            notebook,
            |s| match s.kind {
                Kind::Guest { .. } => inner.leader_of(notebook, &s.id()).map_or(share, |l| l.is_none()),
                _ => true,
            },
            live,
        );
    }

    /// Whether our guests see where we look (presence); own devices always do. Turned off,
    /// guests get a last "looking nowhere" (no sheet), so our frame goes from their screen.
    pub fn set_share_view(&self, on: bool) {
        let was = self.inner.share_view.swap(on, Ordering::Relaxed);
        if was && !on {
            let sessions: Vec<Arc<Session>> = self.inner.sessions.lock().expect("sessions").values().cloned().collect();
            for s in sessions {
                // (Guests we lead keep following.)
                if let Kind::Guest { notebook, .. } = &s.kind
                    && self.inner.leader_of(notebook, &s.id()).is_none()
                {
                    s.send(Msg::Live(proto::encode(&Live::Presence { notebook: notebook.clone(), sheet: None, viewport: [0.0; 4], zoom: 1.0, laser: None })));
                }
            }
        }
    }

    /// Changes an invite's rights. Its guests reconnect at once and get the new rights (their
    /// app is told: [`Event::RoleChanged`]).
    pub fn set_role(&self, invite: &str, role: Role) -> Result<()> {
        {
            let mut st = self.inner.state.lock().expect("state");
            let r = st.invites.iter_mut().find(|r| r.id == invite && !r.revoked).ok_or_else(|| Error::Invalid(format!("keine Einladung {invite}")))?;
            if r.role == role {
                return Ok(());
            }
            r.role = role;
            st.save_invites()?;
        }
        let removed: Vec<Arc<Session>> = {
            let mut sessions = self.inner.sessions.lock().expect("sessions");
            let gone: Vec<SessionKey> = sessions.iter().filter(|(_, s)| matches!(&s.kind, Kind::Guest { invite: i, .. } if i == invite)).map(|(k, _)| k.clone()).collect();
            gone.into_iter().filter_map(|k| sessions.remove(&k)).collect()
        };
        for s in removed {
            s.conn.close(4u32.into(), b"role");
            // (Its end won't find it in the map: a shared page's watcher goes now.)
            self.inner.web_session_ended(&s);
            // It comes straight back with the new rights: no "gone" and "here again" for that.
            if s.present() {
                self.inner.quiet_return.lock().expect("quiet").insert(s.key(), Instant::now() + QUIET_RETURN);
            }
            self.inner.guest_gone(&s, true);
        }
        self.inner.relay_guests();
        Ok(())
    }

    /// New samples of a stroke being drawn (packed LE f32 x, y, pressure, t_ms; sheet points).
    #[allow(clippy::too_many_arguments)]
    pub fn send_live_stroke(&self, notebook: &str, sheet: &str, stroke: u64, seq: u32, brush: LiveBrush, samples: &[u8], done: bool) {
        // Split into datagram-sized pieces (16 bytes per sample).
        let per = 60 * 16;
        let chunks: Vec<&[u8]> = if samples.is_empty() { vec![&[][..]] } else { samples.chunks(per).collect() };
        let n = chunks.len();
        for (i, c) in chunks.into_iter().enumerate() {
            let live = Live::Stroke { notebook: notebook.into(), sheet: sheet.into(), stroke, seq: seq.wrapping_mul(1024).wrapping_add(i as u32), brush, samples: c.to_vec(), done: done && i + 1 == n };
            self.inner.send_live(notebook, None, live);
        }
    }

    /// A stroke sent live with [`Engine::send_live_stroke`] won't be kept (it scribbled
    /// something out): the others drop it at once instead of showing it until it times out.
    pub fn send_live_cancel(&self, notebook: &str, sheet: &str, stroke: u64) {
        self.inner.send_live(notebook, None, Live::Cancel { notebook: notebook.into(), sheet: sheet.into(), stroke });
    }

    /// This device's laser pointer on `sheet`: its samples (x, y in sheet points, t in ms)
    /// since the last call, `down` false once the pen lifts. To own devices and guests with the
    /// notebook; the owner passes it on to its guests and own devices (guests point too).
    /// "Gemeinsam schauen" (pkg2 V): tells everyone in `watch.notebook` (own devices, the owner,
    /// guests) where this device's video is; reliable, as a message.
    pub fn send_watch(&self, watch: n0te_core::video::player::Watch) {
        let nb = watch.notebook.clone();
        self.inner.send_message_to(&nb, None, |_| true, Live::Watch { watch: watch.clamped() });
    }

    pub fn send_laser(&self, notebook: &str, sheet: &str, samples: &[[f32; 3]], down: bool) {
        let who = self.inner.ep.id().to_string();
        // Its look first, each time it goes down (someone may have joined since) and when it
        // changed: as a message, so it arrives (older peers ignore it).
        let look = {
            let mut o = self.inner.laser.lock().expect("laser");
            let due = !o.down || o.sent.as_ref().is_none_or(|(nb, l)| nb != notebook || *l != o.look);
            o.down = down;
            let look = o.look;
            due.then(|| {
                o.sent = Some((notebook.to_string(), look));
                look
            })
        };
        if let Some(l) = look {
            let live = Live::LaserLook { notebook: notebook.into(), who: who.clone(), colour: l.wire_colour(), size: l.size, trail: l.trail.code() };
            self.inner.send_message_to(notebook, None, |_| true, live);
        }
        let chunks: Vec<&[[f32; 3]]> = if samples.is_empty() { vec![&[][..]] } else { samples.chunks(60).collect() };
        let n = chunks.len();
        for (i, c) in chunks.into_iter().enumerate() {
            let live = Live::Laser { notebook: notebook.into(), sheet: sheet.into(), who: who.clone(), samples: c.to_vec(), down: down || i + 1 < n, guest: false };
            self.inner.send_live(notebook, None, live);
        }
    }

    /// How this device's laser pointer looks to the others (the person's choice: colour, size,
    /// trail); it goes out with the pointer (see [`Engine::send_laser`]).
    pub fn set_laser_look(&self, look: n0te_core::laser::Pointer) {
        self.inner.laser.lock().expect("laser").look = look;
    }

    /// Erasing as it happens on `sheet`: strokes just hidden by the stroke eraser and / or new
    /// area-eraser dabs (x, y, radius). The stored result follows with the next save.
    pub fn send_live_erase(&self, notebook: &str, sheet: &str, ids: &[String], dabs: &[[f32; 3]]) {
        // Split so each message stays datagram-sized.
        for chunk in ids.chunks(40) {
            self.inner.send_live(notebook, None, Live::Erase { notebook: notebook.into(), sheet: sheet.into(), ids: chunk.to_vec(), dabs: Vec::new() });
        }
        for chunk in dabs.chunks(60) {
            self.inner.send_live(notebook, None, Live::Erase { notebook: notebook.into(), sheet: sheet.into(), ids: Vec::new(), dabs: chunk.to_vec() });
        }
    }

    /// Asks an own device to open a notebook (live session).
    pub fn request_open(&self, device: &str, notebook: &str) -> Result<()> {
        self.own_session(device)?.send(Msg::Open { notebook: notebook.into() });
        Ok(())
    }

    /// Asks an own device to show page `sheet` of `notebook` beside what it shows (a split).
    pub fn request_open_beside(&self, device: &str, notebook: &str, sheet: &str) -> Result<()> {
        self.own_session(device)?.send(Msg::Live(proto::encode(&Live::OpenBeside { notebook: notebook.into(), sheet: sheet.into() })));
        Ok(())
    }

    /// Asks an own device (the laptop) to read handwriting as LaTeX (answer: `Event::LatexResult`).
    pub fn request_latex(&self, device: &str, id: u64, png: &[u8]) -> Result<()> {
        self.own_session(device)?.send(Msg::LatexRequest { id, png: png.to_vec() });
        Ok(())
    }

    /// Answers a LaTeX request.
    pub fn send_latex_result(&self, device: &str, id: u64, latex: &str, engine: &str, error: Option<&str>) -> Result<()> {
        self.own_session(device)?.send(Msg::LatexResult { id, latex: latex.into(), engine: engine.into(), error: error.map(Into::into) });
        Ok(())
    }

    /// Asks an own device for a picture of its n0te screen (arrives as `Event::Screenshot`).
    pub fn request_screenshot(&self, device: &str) -> Result<()> {
        self.own_session(device)?.send(Msg::Shot);
        Ok(())
    }

    /// Puts a picture (PNG) on an own device's clipboard ("Senden" on a selection): it arrives
    /// there as [`Event::Clip`] (n0te-sync puts it on the system clipboard). Pictures over
    /// [`MAX_CLIP`] bytes are refused.
    pub fn send_clip(&self, device: &str, png: &[u8]) -> Result<()> {
        if png.len() > MAX_CLIP {
            return Err(Error::Net("Bild zu groß für die Zwischenablage".into()));
        }
        self.own_session(device)?.send(Msg::Live(proto::encode(&Live::Clip { png: png.to_vec() })));
        Ok(())
    }

    /// Answers a screenshot request (JPEG of this app's screen).
    pub fn send_screenshot(&self, device: &str, image: &[u8]) -> Result<()> {
        self.own_session(device)?.send(Msg::ShotData { image: image.to_vec() });
        Ok(())
    }

    /// Asks an own device to follow (or stop following) this device's view.
    /// Brings guests' views to ours: one guest (`device`) or all guests of `notebook`. Returns
    /// how many were reached. Their app jumps there ([`Event::Summoned`]).
    pub fn summon(&self, notebook: &str, device: Option<&str>, sheet: &str, viewport: [f32; 4]) -> Result<usize> {
        let only = device.map(parse_id).transpose()?;
        let sessions = self.inner.sessions_for(notebook);
        // Everyone in the notebook, or the one asked for: also when it is connected but hasn't
        // opened the notebook yet (it comes as soon as it does).
        let targets: Vec<&Arc<Session>> = sessions
            .iter()
            .filter(|s| match only {
                Some(d) => s.peer == d && matches!(s.kind, Kind::Guest { .. } | Kind::Own),
                None => s.present(),
            })
            .collect();
        // Guests connected to an own device (the laptop), not here: it passes the summons on.
        let own: Vec<&Arc<Session>> = sessions.iter().filter(|s| s.kind == Kind::Own && only.is_none_or(|d| s.peer != d)).collect();
        // A guest of ours that just came in, its session not quite up: it gets it when it is.
        if let Some(d) = only
            && targets.is_empty()
            && own.is_empty()
            && self.inner.state.lock().expect("state").invites.iter().any(|r| r.notebook == notebook && !r.revoked && r.members.contains(&d.to_string()))
        {
            let mut early = self.inner.early_summons.lock().expect("early");
            early.retain(|(p, o)| *p != d && o.until > Instant::now());
            early.push((d, OwedSummon { notebook: notebook.into(), sheet: sheet.into(), viewport, until: Instant::now() + SUMMON_WAIT }));
            return Ok(1);
        }
        if targets.is_empty() && own.is_empty() {
            return Err(Error::Net(if only.is_some() { "Gast ist nicht verbunden".into() } else { "Kein Gast verbunden".into() }));
        }
        for s in &targets {
            self.inner.summon_session(s, notebook, sheet, viewport);
        }
        // On the stream, not as a datagram: a summons lost on the way is one that did nothing.
        let relay = proto::encode(&Live::Summon { notebook: notebook.into(), sheet: sheet.into(), viewport, guest: device.map(str::to_string) });
        for s in &own {
            s.send(Msg::Live(relay.clone()));
        }
        Ok(targets.len() + own.len())
    }

    pub fn set_follow(&self, device: &str, on: bool) -> Result<()> {
        self.own_session(device)?.send(Msg::Follow { on });
        Ok(())
    }

    /// Makes guests follow this device's view (`on`), or lets them go: one guest (`guest`, its
    /// id) or all of `notebook`'s, also those who come later. Their app follows and can't end
    /// it ([`Event::Led`]); our presence reaches them even when we don't share our view. Guests
    /// connected to an own device (the laptop's, seen on the tablet) are led through it, with
    /// this device's view. It lasts while the engine runs (a guest coming back is led again);
    /// turning it off ends only what this device leads (the last to lead wins).
    pub fn set_lead(&self, notebook: &str, guest: Option<&str>, on: bool) -> Result<()> {
        if let Some(g) = guest {
            parse_id(g)?;
        }
        let inner = &self.inner;
        inner.lead(notebook, guest, on, None);
        let relay = proto::encode(&Live::Lead { notebook: notebook.into(), guest: guest.map(str::to_string), on });
        for s in inner.sessions_for(notebook).into_iter().filter(|s| s.kind == Kind::Own) {
            s.send(Msg::Live(relay.clone()));
        }
        Ok(())
    }

    /// What this device leads in `notebook` ([`Engine::set_lead`]): all guests, and the guests
    /// led one by one (ids).
    pub fn leading(&self, notebook: &str) -> (bool, Vec<String>) {
        let leads = self.inner.leads.lock().expect("leads");
        let Some(m) = leads.get(notebook) else { return (false, Vec::new()) };
        let mut one: Vec<String> = m.iter().filter(|(_, l)| l.is_none()).filter_map(|(g, _)| g.clone()).collect();
        one.sort();
        (m.get(&None) == Some(&None), one)
    }

    fn own_session(&self, device: &str) -> Result<Arc<Session>> {
        let id = parse_id(device)?;
        self.inner.sessions.lock().expect("sessions").get(&own_key(id)).filter(|s| s.kind == Kind::Own).cloned().ok_or_else(|| Error::Net("Gerät ist nicht verbunden".into()))
    }

    /// An invite link for one notebook. `expires`: unix seconds, 0 = never.
    pub fn create_invite(&self, notebook: &str, role: Role, expires: u64) -> Result<String> {
        self.create_invite_with(notebook, role, expires, InviteOptions::default())
    }

    /// The same with approval, single use and / or a PIN.
    pub fn create_invite_with(&self, notebook: &str, role: Role, expires: u64, opts: InviteOptions) -> Result<String> {
        let inner = &self.inner;
        if inner.lib.is_trashed(notebook) {
            return Err(Error::Invalid("Notizbuch ist im Papierkorb".into()));
        }
        let title = inner.lib.load_notebook(notebook)?.title();
        let ep = inner.ep.clone();
        let _ = self.rt().block_on(async move {
            let _ = tokio::time::timeout(Duration::from_secs(15), ep.ready()).await;
            tokio::time::timeout(Duration::from_secs(4), ep.online()).await
        });
        let mut idb = [0u8; 12];
        rand::Rng::fill(&mut rand::rng(), &mut idb);
        let id = data_encoding::HEXLOWER.encode(&idb);
        let invite = Invite { v: 1, id: id.clone(), notebook: notebook.into(), title: title.clone(), role, expires, owner: inner.ep.addr(), owner_name: inner.person_name() };
        // The web form: clickable in every chat, opens n0te (docs/j.html on GitHub Pages; the
        // invite stays behind the #). Both forms are read everywhere since 0.40.
        // 1.0: what the join dialog shows before joining (a PIN to ask for) rides along.
        let pin = opts.pin.as_deref().is_some_and(|p| !p.trim().is_empty());
        let more = proto::InviteMore { pin, approve: opts.approve, person: opts.person };
        let link = SignedInvite::sign_with(&invite, &more, &inner.key).to_web_link();
        let mut st = inner.state.lock().expect("state");
        st.invites.push(InviteRecord {
            id,
            notebook: notebook.into(),
            title,
            role,
            expires,
            created: now_secs(),
            revoked: false,
            link: link.clone(),
            approve: opts.approve,
            single: opts.single,
            pin: opts.pin.map(|p| p.trim().to_string()).filter(|p| !p.is_empty()),
            members: Vec::new(),
            banned: Vec::new(),
            person: opts.person,
            household: Vec::new(),
            expiry_set: 0,
        });
        st.save_invites()?;
        Ok(link)
    }

    pub fn list_invites(&self) -> Vec<InviteInfo> {
        let sessions = self.inner.sessions.lock().expect("sessions");
        let online = |id: &str| sessions.values().filter(|s| s.present() && matches!(&s.kind, Kind::Guest { invite, .. } if invite == id)).count();
        self.inner
            .state
            .lock()
            .expect("state")
            .invites
            .iter()
            .map(|r| InviteInfo {
                id: r.id.clone(),
                notebook: r.notebook.clone(),
                title: r.title.clone(),
                role: r.role,
                expires: r.expires,
                created: r.created,
                revoked: r.revoked,
                link: r.link.clone(),
                online: online(&r.id),
                approve: r.approve,
                single: r.single,
                pin: r.pin.clone(),
                members: r.members.len(),
                banned: r.banned.clone(),
                person: r.person,
                days: r.days(),
            })
            .collect()
    }

    /// Lets a waiting guest in (`yes`) or turns it away: ours, or one waiting at an own device
    /// (asked of that device).
    pub fn admit(&self, device: &str, yes: bool) -> Result<()> {
        let id = parse_id(device)?;
        if self.inner.admit_here(id, yes) {
            return Ok(());
        }
        let act = if yes { GuestAct::Admit } else { GuestAct::Deny };
        if self.inner.ask_owner(device, act, true) {
            return Ok(());
        }
        Err(Error::Invalid("niemand wartet mit dieser Id".into()))
    }

    /// Removes one guest device: disconnected, and its invite won't let it back in
    /// ([`Engine::allow_again`] undoes it). The invite stays for everyone else. A guest of an
    /// own device is removed there.
    pub fn remove_guest(&self, device: &str) -> Result<()> {
        let id = parse_id(device)?;
        match self.inner.remove_guest_here(id) {
            Err(Error::Invalid(_)) if self.inner.ask_owner(device, GuestAct::Remove, false) => Ok(()),
            r => r,
        }
    }

    /// A removed device may come in with `invite` again.
    pub fn allow_again(&self, invite: &str, device: &str) -> Result<()> {
        self.edit_invite(invite, |r| r.banned.retain(|b| b.device != device))
    }

    /// Changes until when an invite works (unix seconds, 0 = never) — also for links already
    /// sent: the owner checks, not the date in the link.
    pub fn set_expiry(&self, invite: &str, expires: u64) -> Result<()> {
        self.edit_invite(invite, |r| {
            r.expires = expires;
            r.expiry_set = now_secs();
        })
    }

    /// Approval and single use of an invite (for devices that aren't in yet).
    pub fn set_invite_options(&self, invite: &str, approve: bool, single: bool) -> Result<()> {
        self.edit_invite(invite, |r| {
            r.approve = approve;
            r.single = single;
        })
    }

    /// The PIN new guests have to give (None: no PIN).
    pub fn set_pin(&self, invite: &str, pin: Option<&str>) -> Result<()> {
        let pin = pin.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        self.edit_invite(invite, |r| r.pin = pin.clone())
    }

    /// Changes an invite record; guests connected with it count as in from now on (so new
    /// conditions only ever apply to new devices).
    fn edit_invite(&self, invite: &str, f: impl FnOnce(&mut InviteRecord)) -> Result<()> {
        let here: Vec<String> = self
            .inner
            .sessions
            .lock()
            .expect("sessions")
            .values()
            .filter(|s| matches!(&s.kind, Kind::Guest { invite: i, .. } if i == invite))
            .map(|s| s.id())
            .collect();
        let mut st = self.inner.state.lock().expect("state");
        let r = st.invites.iter_mut().find(|r| r.id == invite).ok_or_else(|| Error::Invalid(format!("keine Einladung {invite}")))?;
        for d in here {
            if !r.members.contains(&d) {
                r.members.push(d);
            }
        }
        f(r);
        st.save_invites()
    }

    /// Revokes an invite: its guests are disconnected and can't come back.
    pub fn revoke(&self, invite: &str) -> Result<()> {
        {
            let mut st = self.inner.state.lock().expect("state");
            let r = st.invites.iter_mut().find(|r| r.id == invite).ok_or_else(|| Error::Invalid(format!("keine Einladung {invite}")))?;
            r.revoked = true;
            st.save_invites()?;
        }
        let removed: Vec<Arc<Session>> = {
            let mut sessions = self.inner.sessions.lock().expect("sessions");
            let gone: Vec<SessionKey> = sessions.iter().filter(|(_, s)| matches!(&s.kind, Kind::Guest { invite: i, .. } if i == invite)).map(|(k, _)| k.clone()).collect();
            gone.into_iter().filter_map(|k| sessions.remove(&k)).collect()
        };
        // Taken out of the map here, so the session's own end won't report it: do it now
        // (outside the lock, listeners may call back in).
        for s in removed {
            s.conn.close(3u32.into(), b"revoked");
            self.inner.web_session_ended(&s);
            self.inner.guest_gone(&s, false);
        }
        // Waiting ones of this invite are turned away; own devices hear who is left.
        let knocking: Vec<EndpointId> = self.inner.lobby.lock().expect("lobby").iter().filter(|k| k.invite == invite).map(|k| k.device).collect();
        for d in knocking {
            self.inner.admit_here(d, false);
        }
        self.inner.relay_guests();
        Ok(())
    }

    /// Joins a notebook as a guest; it syncs into this library from now on. Returns its id.
    pub fn join(&self, link: &str) -> Result<String> {
        self.join_with(link, None)
    }

    /// Joins with the invite's PIN. With approval this waits (up to 3 minutes) until the
    /// owner lets us in ([`Event::JoinWaiting`] meanwhile). Turned away: `Rejected` with the
    /// reason ([`PIN_NEEDED`], [`PIN_WRONG`], …).
    pub fn join_with(&self, link: &str, pin: Option<&str>) -> Result<String> {
        let signed = SignedInvite::parse_link(link)?;
        let invite = signed.verify()?;
        let inner = self.inner.clone();
        if invite.owner.id == inner.ep.id() {
            return Err(Error::Invalid("Das ist eine eigene Einladung".into()));
        }
        // Expiry is the owner's to decide (it can be changed after the link went out).
        let bytes = proto::encode(&signed);
        let auth = match pin.map(str::trim).filter(|p| !p.is_empty()) {
            Some(p) => Auth::GuestPin { invite: bytes, pin: p.to_string() },
            None => Auth::Guest { invite: bytes },
        };
        // One membership per notebook: an older invite to the same notebook (from the same
        // owner) gives way — its connection would block the new one. Back if this join fails.
        let owner_id = invite.owner.id.to_string();
        let older: Vec<JoinedRecord> = {
            let mut st = inner.state.lock().expect("state");
            let (old, keep): (Vec<JoinedRecord>, Vec<JoinedRecord>) = st.joined.drain(..).partition(|j| j.notebook == invite.notebook && j.owner == owner_id && j.invite != invite.id);
            st.joined = keep;
            if !old.is_empty() {
                st.save_joined()?;
            }
            old
        };
        if !older.is_empty() {
            let mut sessions = inner.sessions.lock().expect("sessions");
            let gone: Vec<SessionKey> = sessions.iter().filter(|(_, s)| matches!(&s.kind, Kind::Host { invite: i, .. } if older.iter().any(|o| o.invite == *i))).map(|(k, _)| k.clone()).collect();
            for k in gone {
                if let Some(s) = sessions.remove(&k) {
                    s.conn.close(0u32.into(), b"replaced");
                }
            }
        }
        let est = match self.rt().block_on(connect(&inner, invite.owner.clone(), auth)) {
            Ok(est) => est,
            Err(e) => {
                if !older.is_empty() {
                    let mut st = inner.state.lock().expect("state");
                    st.joined.extend(older.iter().cloned());
                    let _ = st.save_joined();
                    drop(st);
                    for o in older {
                        spawn_host(self.rt(), &inner, o.invite, None);
                    }
                }
                return Err(e);
            }
        };
        {
            let mut st = inner.state.lock().expect("state");
            st.joined.retain(|j| j.invite != invite.id);
            st.joined.push(JoinedRecord {
                link: link.trim().to_string(),
                invite: invite.id.clone(),
                notebook: invite.notebook.clone(),
                title: invite.title.clone(),
                role: invite.role,
                owner: invite.owner.id.to_string(),
                owner_name: if est.name.is_empty() { invite.owner_name.clone() } else { est.name.clone() },
                revoked: false,
            });
            st.save_joined()?;
        }
        spawn_host(self.rt(), &inner, invite.id, Some(est));
        Ok(invite.notebook)
    }

    pub fn joined(&self) -> Vec<JoinedInfo> {
        self.status().joined
    }

    /// Leaves a joined notebook (the local copy stays).
    pub fn leave(&self, invite: &str) -> Result<()> {
        let mut st = self.inner.state.lock().expect("state");
        st.joined.retain(|j| j.invite != invite);
        st.save_joined()?;
        drop(st);
        let mut sessions = self.inner.sessions.lock().expect("sessions");
        let gone: Vec<SessionKey> = sessions.iter().filter(|(_, s)| matches!(&s.kind, Kind::Host { invite: i, .. } if i == invite)).map(|(k, _)| k.clone()).collect();
        for k in gone {
            if let Some(s) = sessions.remove(&k) {
                s.conn.close(0u32.into(), b"left");
            }
        }
        Ok(())
    }

    /// A command for the cloud (see `n0te_cloud::Cloud::command`): `["status"]`,
    /// `["connect", "google"]`, `["backup-now", id]` …; answers JSON.
    pub fn cloud_command(&self, args: &[String]) -> Result<serde_json::Value> {
        let c = self.inner.cloud.get().ok_or_else(|| Error::Invalid("Cloud nicht verfügbar".into()))?;
        c.command(args).map_err(|e| Error::Invalid(e.to_string()))
    }

    /// Android: whether the network is metered (mobile data); the cloud then waits unless the
    /// user allowed it.
    pub fn set_metered(&self, metered: bool) {
        self.inner.friends.metered(metered);
        if let Some(c) = self.inner.cloud.get() {
            c.set_metered(metered);
        }
    }

    /// The checkpoints of a notebook (see [`crate::history`]).
    pub fn history(&self, notebook: &str) -> Vec<crate::history::Checkpoint> {
        crate::history::list(&self.inner.root, notebook)
    }

    /// Restores a checkpoint as a new notebook; returns its id.
    pub fn restore_as_copy(&self, notebook: &str, at: u64) -> Result<String> {
        let id = crate::history::restore_as_copy(&self.inner.lib, notebook, at)?;
        self.inner.mark_dirty(&id);
        Ok(id)
    }

    /// Writes checkpoints of changed notebooks now (the service does this periodically).
    pub fn checkpoint(&self) -> crate::history::Pass {
        crate::history::checkpoint_changed(&self.inner.lib, now_secs())
    }

    /// Stops all sessions and closes the endpoint.
    pub fn shutdown(&mut self) {
        let inner = self.inner.clone();
        if inner.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(c) = inner.cloud.get() {
            c.shutdown();
        }
        inner.shutdown.notify_waiters();
        for s in inner.sessions.lock().expect("sessions").drain().map(|(_, s)| s) {
            s.conn.close(0u32.into(), b"shutdown");
        }
        inner.friends.stop();
        if let Some(rt) = self.rt.take() {
            let ep = inner.ep.clone();
            rt.block_on(async move {
                let _ = tokio::time::timeout(Duration::from_secs(2), ep.close()).await;
            });
            rt.shutdown_timeout(Duration::from_secs(1));
        }
        inner.save_synced();
    }
}

/// How long the parts of [`Engine::start`] took: written down only when it was slow, nobody
/// should have to wait for n0te and ask themselves why.
struct Steps {
    began: std::time::Instant,
    last: std::time::Instant,
    parts: Vec<(&'static str, Duration)>,
}
impl Steps {
    fn new() -> Steps {
        let now = std::time::Instant::now();
        Steps { began: now, last: now, parts: Vec::new() }
    }
    fn did(&mut self, what: &'static str) {
        self.parts.push((what, self.last.elapsed()));
        self.last = std::time::Instant::now();
    }
    fn tell(&self) {
        if self.began.elapsed() < Duration::from_secs(1) {
            return;
        }
        let parts: Vec<String> = self.parts.iter().filter(|p| p.1 > Duration::from_millis(50)).map(|(w, d)| format!("{w} {} ms", d.as_millis())).collect();
        let line = format!("slow start: {} ms ({})", self.began.elapsed().as_millis(), parts.join(", "));
        eprintln!("{line}");
        n0te_platform::diag::error("sync", line);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

async fn bind(key: SecretKey, local_only: bool) -> Result<Endpoint> {
    let b = if local_only {
        Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled).bind_addr("127.0.0.1:0").map_err(|e| Error::Net(e.to_string()))?
    } else {
        Endpoint::builder(presets::N0)
    };
    b.secret_key(key).alpns(vec![ALPN.to_vec()]).bind().await.map_err(|e| Error::Net(e.to_string()))
}

/// A handshaken connection, before its session runs.
struct Established {
    conn: Connection,
    send: SendStream,
    recv: RecvStream,
    name: String,
    role: Option<Role>,
}

/// Dials, says hello, waits for the welcome.
async fn connect(inner: &Arc<Inner>, addr: EndpointAddr, auth: Auth) -> Result<Established> {
    let conn = tokio::time::timeout(Duration::from_secs(20), async { inner.ep.ready().await.connect(addr, ALPN).await })
        .await
        .map_err(|_| Error::Net("Gerät nicht erreichbar".into()))?
        .map_err(|e| Error::Net(e.to_string()))?;
    let (mut send, mut recv) = conn.open_bi().await.map_err(|e| Error::Net(e.to_string()))?;
    // Own devices know us by the device's name, guests and owners by the person's.
    let name = if matches!(auth, Auth::Own | Auth::Pair { .. }) { inner.device_name() } else { inner.person_name() };
    proto::write_msg(&mut send, &Msg::Hello { proto: PROTO, name, addr: inner.ep.addr(), auth }).await?;
    let mut reply = tokio::time::timeout(Duration::from_secs(15), proto::read_msg(&mut recv)).await.map_err(|_| Error::Net("keine Antwort".into()))??;
    if let Msg::Waiting { name } = reply {
        // The owner lets new guests in by hand: wait for it (a few minutes at most).
        (inner.emit)(Event::JoinWaiting { owner: name });
        reply = tokio::time::timeout(Duration::from_secs(180), proto::read_msg(&mut recv))
            .await
            .map_err(|_| Error::Rejected("Der Besitzer hat dich nicht hereingelassen (keine Antwort)".into()))??;
    }
    match reply {
        Msg::Welcome { name, role, .. } => Ok(Established { conn, send, recv, name, role }),
        Msg::Reject { reason } => {
            conn.close(0u32.into(), b"rejected");
            Err(Error::Rejected(reason))
        }
        _ => Err(Error::Protocol("unerwartete Antwort".into())),
    }
}

fn spawn_dial(rt: &tokio::runtime::Runtime, inner: &Arc<Inner>, id: EndpointId, first: Option<Established>) {
    if !inner.dialing.lock().expect("dialing").insert(id) {
        // A loop already runs; still use a fresh pairing connection as a session.
        if let Some(est) = first {
            let inner = inner.clone();
            rt.spawn(async move {
                let _ = run_session(inner, id, Kind::Own, est, true).await;
            });
        }
        return;
    }
    rt.spawn(dial_loop(inner.clone(), id, first));
}

/// A session that lasted this long was a real one: the next redial starts quick again. One
/// that ended sooner (replaced, refused as a duplicate, dropped at once) keeps the wait
/// growing, so two connections can never take turns every second.
const STEADY: Duration = Duration::from_secs(20);
/// Why an own device isn't let in while sync rests with it.
const RESTS: &str = "Abgleich ruht";

/// Keeps an own device connected (redials with backoff while it is paired).
async fn dial_loop(inner: Arc<Inner>, id: EndpointId, mut first: Option<Established>) {
    let mut backoff = Duration::from_secs(1);
    loop {
        if inner.closed.load(Ordering::SeqCst) {
            break;
        }
        let Some(addr) = inner.device_addr(&id) else { break };
        // pkg F3: sync rests with it until the user has answered.
        if inner.friends.is_paused(&id.to_string()) {
            first = None;
            tokio::select! {
                _ = inner.kick.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                _ = inner.shutdown.notified() => break,
            }
            continue;
        }
        let existing = inner.sessions.lock().expect("sessions").get(&own_key(id)).cloned();
        if let Some(s) = existing {
            tokio::select! {
                _ = s.ended.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                _ = inner.shutdown.notified() => break,
            }
            continue;
        }
        let est = match first.take() {
            Some(e) => Ok(e),
            None => connect(&inner, addr, Auth::Own).await,
        };
        match est {
            Ok(est) => {
                let began = std::time::Instant::now();
                let _ = run_session(inner.clone(), id, Kind::Own, est, true).await;
                if began.elapsed() >= STEADY {
                    backoff = Duration::from_secs(1);
                }
            }
            // (It asks its user first: nothing to report here.)
            Err(Error::Rejected(reason)) if reason == RESTS => {}
            Err(Error::Rejected(reason)) => (inner.emit)(Event::SyncError { message: format!("Gerät lehnt ab: {reason}") }),
            Err(_) => {}
        }
        let kicked = tokio::select! {
            _ = tokio::time::sleep(backoff) => false,
            _ = inner.kick.notified() => true,
            _ = inner.shutdown.notified() => break,
        };
        backoff = if kicked { Duration::from_secs(1) } else { (backoff * 2).min(Duration::from_secs(60)) };
    }
    inner.dialing.lock().expect("dialing").remove(&id);
}

/// Starts the loop that keeps joined `invite` connected, unless one runs already (joined
/// again): then a fresh connection (`first`) becomes the session and the loop waits for it.
fn spawn_host(rt: &tokio::runtime::Runtime, inner: &Arc<Inner>, invite: String, first: Option<Established>) {
    if !inner.hosting.lock().expect("hosting").insert(invite.clone()) {
        if let Some(est) = first {
            let inner = inner.clone();
            rt.spawn(async move {
                let record = inner.state.lock().expect("state").joined.iter().find(|j| j.invite == invite && !j.revoked).cloned();
                if let Some(record) = record {
                    host_session(&inner, &record, est).await;
                }
            });
        }
        return;
    }
    let inner2 = inner.clone();
    rt.spawn(async move {
        host_loop(inner2.clone(), invite.clone(), first).await;
        inner2.hosting.lock().expect("hosting").remove(&invite);
    });
}

/// Runs a session with the owner of joined notebook `record` (its rights may have changed).
async fn host_session(inner: &Arc<Inner>, record: &JoinedRecord, est: Established) {
    let owner = est.conn.remote_id();
    let role = est.role.unwrap_or(record.role);
    if role != record.role {
        // The owner changed our rights: remember them and tell the app.
        let mut st = inner.state.lock().expect("state");
        if let Some(j) = st.joined.iter_mut().find(|j| j.invite == record.invite) {
            j.role = role;
        }
        let _ = st.save_joined();
        drop(st);
        (inner.emit)(Event::RoleChanged { notebook: record.notebook.clone(), write: role == Role::ReadWrite });
    }
    let kind = Kind::Host { invite: record.invite.clone(), notebook: record.notebook.clone(), role };
    let _ = run_session(inner.clone(), owner, kind, est, true).await;
}

/// Keeps a joined notebook connected to its owner (one loop per invite, see [`spawn_host`]).
async fn host_loop(inner: Arc<Inner>, invite: String, mut first: Option<Established>) {
    let mut backoff = Duration::from_secs(1);
    loop {
        if inner.closed.load(Ordering::SeqCst) {
            break;
        }
        let record = inner.state.lock().expect("state").joined.iter().find(|j| j.invite == invite && !j.revoked).cloned();
        let Some(record) = record else { break };
        // Connected already (joined again meanwhile): wait for that session to end.
        if first.is_none()
            && let Ok(owner) = parse_id(&record.owner)
        {
            let existing = inner.sessions.lock().expect("sessions").get(&(owner, Some(invite.clone()))).cloned();
            if let Some(s) = existing {
                tokio::select! {
                    _ = s.ended.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                    _ = inner.shutdown.notified() => break,
                }
                continue;
            }
        }
        let est = match first.take() {
            Some(e) => Ok(e),
            None => match SignedInvite::parse_link(&record.link).and_then(|s| s.verify().map(|i| (s, i))) {
                Ok((signed, inv)) => connect(&inner, inv.owner, Auth::Guest { invite: proto::encode(&signed) }).await,
                Err(e) => Err(e),
            },
        };
        match est {
            Ok(est) => {
                let began = std::time::Instant::now();
                host_session(&inner, &record, est).await;
                if began.elapsed() >= STEADY {
                    backoff = Duration::from_secs(1);
                }
            }
            Err(Error::Rejected(reason)) => {
                // Revoked or expired: stop for good.
                let mut st = inner.state.lock().expect("state");
                if let Some(j) = st.joined.iter_mut().find(|j| j.invite == invite) {
                    j.revoked = true;
                }
                let _ = st.save_joined();
                drop(st);
                (inner.emit)(Event::AccessRevoked { notebook: record.notebook.clone() });
                (inner.emit)(Event::SyncError { message: format!("„{}“: {reason}", record.title) });
                break;
            }
            Err(_) => {}
        }
        // A guest waits at most a short while to try again: its view stands still meanwhile.
        let kicked = tokio::select! {
            _ = tokio::time::sleep(backoff) => false,
            _ = inner.kick.notified() => true,
            _ = inner.shutdown.notified() => break,
        };
        backoff = if kicked { Duration::from_secs(1) } else { (backoff * 2).min(Duration::from_secs(20)) };
    }
}

async fn accept_loop(inner: Arc<Inner>) {
    let ep = inner.ep.ready().await;
    while let Some(incoming) = ep.accept().await {
        let inner = inner.clone();
        tokio::spawn(async move {
            let Ok(conn) = incoming.await else { return };
            let _ = accept_one(inner, conn).await;
        });
    }
}

async fn accept_one(inner: Arc<Inner>, conn: Connection) -> Result<()> {
    if conn.alpn() == friends::ALPN {
        inner.friends.incoming(conn);
        return Ok(());
    }
    let (mut send, mut recv) = tokio::time::timeout(Duration::from_secs(15), conn.accept_bi()).await.map_err(|_| Error::Net("kein Stream".into()))?.map_err(|e| Error::Net(e.to_string()))?;
    let hello = tokio::time::timeout(Duration::from_secs(15), proto::read_msg(&mut recv)).await.map_err(|_| Error::Net("kein Hello".into()))??;
    let Msg::Hello { proto: p, name, addr, auth } = hello else { return Err(Error::Protocol("Hello erwartet".into())) };
    let peer = conn.remote_id();
    let reject = |reason: &str| Msg::Reject { reason: reason.to_string() };
    if p != PROTO {
        proto::write_msg(&mut send, &reject("andere n0te-Version")).await?;
        return Ok(());
    }
    let mut needs_ok = false;
    let decision: std::result::Result<Kind, String> = match auth {
        Auth::Own => {
            if inner.friends.is_paused(&peer.to_string()) {
                Err(RESTS.into())
            } else if inner.is_device(&peer) {
                inner.touch_device(&peer, &name, &addr);
                Ok(Kind::Own)
            } else {
                Err("nicht gekoppelt".into())
            }
        }
        Auth::Pair { proof } => {
            let mut st = inner.state.lock().expect("state");
            st.reload_pending();
            let now = now_secs();
            let me = inner.ep.id();
            let hit = st.pending.iter().position(|pp| pp.expires > now && proto::pair_proof(&pp.secret, &me, &peer) == proof);
            match hit {
                Some(i) => {
                    st.pending.remove(i);
                    let _ = st.save_pending();
                    drop(st);
                    let info = inner.add_device(DeviceRecord { id: peer.to_string(), name: name.clone(), addr: addr.clone(), paired: now, last_seen: now, person: String::new() });
                    (inner.emit)(Event::Paired { device: info });
                    Ok(Kind::Own)
                }
                None => Err("Kopplung fehlgeschlagen (Code falsch oder abgelaufen)".into()),
            }
        }
        Auth::Guest { invite } => inner.check_invite(&invite).and_then(|(inv, rec)| inner.gate(&rec, &peer, None).map(|wait| (Kind::Guest { invite: inv.id, notebook: rec.notebook, role: rec.role }, wait))).map(|(k, wait)| {
            needs_ok = wait;
            k
        }),
        Auth::GuestPin { invite, pin } => inner.check_invite(&invite).and_then(|(inv, rec)| inner.gate(&rec, &peer, Some(&pin)).map(|wait| (Kind::Guest { invite: inv.id, notebook: rec.notebook, role: rec.role }, wait))).map(|(k, wait)| {
            needs_ok = wait;
            k
        }),
    };
    // A new guest of an invite with approval: wait at the door until the owner decides.
    let decision = match decision {
        Ok(Kind::Guest { invite, notebook, role }) if needs_ok => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            inner.lobby.lock().expect("lobby").push(Knock { invite: invite.clone(), notebook: notebook.clone(), name: name.clone(), device: peer, role, tx });
            (inner.emit)(Event::GuestWaiting { invite: invite.clone(), notebook: notebook.clone(), name: name.clone(), device: peer.to_string(), on: true });
            inner.relay_guests();
            let _ = proto::write_msg(&mut send, &Msg::Waiting { name: inner.person_name() }).await;
            let answer = tokio::select! {
                a = rx => a.ok(),
                _ = conn.closed() => None,
                _ = tokio::time::sleep(Duration::from_secs(200)) => None,
            };
            inner.lobby.lock().expect("lobby").retain(|k| !(k.device == peer && k.invite == invite));
            (inner.emit)(Event::GuestWaiting { invite: invite.clone(), notebook: notebook.clone(), name: name.clone(), device: peer.to_string(), on: false });
            inner.relay_guests();
            match answer {
                Some(true) => Ok(Kind::Guest { invite, notebook, role }),
                Some(false) => Err("Der Besitzer hat dich nicht hereingelassen".to_string()),
                None => return Ok(()),
            }
        }
        other => other,
    };
    // In: remember the device (it comes back without the checks); single use binds here.
    let decision = match decision {
        Ok(Kind::Guest { invite, notebook, role }) => inner.add_member(&invite, &peer).map(|_| Kind::Guest { invite, notebook, role }),
        other => other,
    };
    let kind = match decision {
        Ok(k) => k,
        Err(reason) => {
            proto::write_msg(&mut send, &reject(&reason)).await?;
            // Let the reject reach the peer before the connection goes.
            tokio::time::sleep(Duration::from_millis(200)).await;
            conn.close(1u32.into(), b"rejected");
            return Ok(());
        }
    };
    let (scope, role) = match &kind {
        Kind::Guest { notebook, role, .. } => (Some(notebook.clone()), Some(*role)),
        _ => (None, None),
    };
    let me = if kind == Kind::Own { inner.device_name() } else { inner.person_name() };
    proto::write_msg(&mut send, &Msg::Welcome { name: me, scope: scope.clone(), role }).await?;
    if kind == Kind::Own {
        // An own device dialing us also gets a dial loop here (to come back after drops).
        inner.ensure_dial_loop(peer);
    }
    let est = Established { conn, send, recv, name, role };
    run_session(inner, peer, kind, est, false).await
}

/// Runs a session until the connection ends.
async fn run_session(inner: Arc<Inner>, peer: EndpointId, kind: Kind, est: Established, dialed_by_me: bool) -> Result<()> {
    let Established { conn, mut send, mut recv, name, .. } = est;
    let (tx, mut rx) = mpsc::unbounded_channel::<Msg>();
    let session = Arc::new(Session {
        peer,
        name: Mutex::new(name),
        kind: kind.clone(),
        conn: conn.clone(),
        tx,
        dialed_by_me,
        their: Mutex::new(HashMap::new()),
        heard: Mutex::new(HashMap::new()),
        blobs_in: Mutex::new(HashMap::new()),
        files_in: Mutex::new(HashMap::new()),
        queued: AtomicU64::new(0),
        wanted: Mutex::new(HashSet::new()),
        ended: Notify::new(),
        attend: Mutex::new(Attend::Unknown),
        their_open: Mutex::new(HashSet::new()),
        last_in: Mutex::new(Instant::now()),
        beats: AtomicBool::new(false),
        busy: AtomicBool::new(false),
        owed_summon: Mutex::new(None),
        unstored: AtomicU32::new(0),
        ask: Mutex::new(HashMap::new()),
    });
    // As a guest: whether we have the notebook open is the very first thing the owner hears
    // (by it, it tells us from a guest before 0.49, which counts as in while connected).
    let first_open = match &kind {
        Kind::Host { notebook, .. } if !inner.like_048 => {
            let open = inner.open_here(notebook);
            session.send(Inner::attend_msg(notebook, open));
            Some((notebook.clone(), open))
        }
        _ => None,
    };
    if !inner.register(&session) {
        if !dialed_by_me {
            // Two that are connected already were paired again: the welcome has to get there, or
            // the other side takes it for a failure. (It hangs up itself then.)
            let _ = tokio::time::timeout(Duration::from_secs(2), conn.closed()).await;
        }
        conn.close(2u32.into(), b"duplicate");
        return Ok(());
    }
    // (Opened or closed meanwhile: it wasn't in the map to be told.)
    if let Some((nb, open)) = first_open
        && inner.open_here(&nb) != open
    {
        session.send(Inner::attend_msg(&nb, !open));
    }
    match &kind {
        Kind::Own => {
            (inner.emit)(Event::DeviceOnline { device: inner.device_info(&peer, true) });
            // The user's cloud accounts, so this device needn't sign in again (if sharing is on).
            if let Some(data) = inner.cloud.get().and_then(|c| c.shareable()) {
                session.send(Msg::Live(proto::encode(&Live::Cloud { data })));
            }
            // Our guests, so it shows them too; and our names (the person's is a suggestion there).
            inner.relay_guests();
            session.send(Msg::Live(proto::encode(&Live::Names { device: inner.device_name(), person: inner.person.lock().expect("person").clone() })));
            // The guests this device leads, so it leads its guests too.
            for (notebook, guest) in inner.my_leads() {
                session.send(Msg::Live(proto::encode(&Live::Lead { notebook, guest, on: true })));
            }
            // The notebooks open here (our guests hear whether the person is in one).
            for nb in inner.open_set() {
                session.send(Inner::attend_msg(&nb, true));
            }
            // The browser's lists (pkg2 T).
            inner.browser_session_started(&session);
            // pkg G: our news, the shared settings, a name given to it while it was off.
            inner.together_session_started(&session);
            inner.friends.own_up(peer);
        }
        Kind::Guest { notebook, .. } => {
            // In the notebook once it says it has it open (an older guest: at its first message;
            // see `Inner::on_msg`). Whether we are in it, for its "Geteilt mit mir".
            if inner.open_mine(notebook) {
                session.send(Inner::attend_msg(notebook, true));
            }
            // Summoned by name before its session was up.
            let early = {
                let mut early = inner.early_summons.lock().expect("early");
                let now = Instant::now();
                early.retain(|(_, o)| o.until > now);
                early.iter().position(|(p, o)| *p == peer && o.notebook == *notebook).map(|i| early.remove(i).1)
            };
            if let Some(o) = early {
                *session.owed_summon.lock().expect("summon") = Some(o);
            }
        }
        Kind::Host { notebook, .. } => {
            (inner.emit)(Event::HostOnline { notebook: notebook.clone(), online: true });
            // Our own devices: an invite "für eine Person" lets them in too.
            if !inner.like_048 {
                session.send(Msg::Live(proto::encode(&Live::Household { devices: inner.device_ids() })));
            }
        }
    }
    // A shared browser page: its announcement, and its pictures on streams of their own.
    inner.web_session_started(&session);
    let frames = tokio::spawn(web::read_frames(inner.clone(), session.clone()));
    // Writer.
    let (w_inner, w_conn, w_session) = (inner.clone(), conn.clone(), session.clone());
    let writer = tokio::spawn(async move {
        while let Some(m) = rx.recv().await {
            while w_inner.hold_writes.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let written = proto::write_msg(&mut send, &m).await;
            if let Msg::BlobChunk { data, .. } = &m {
                w_session.queued.fetch_sub(data.len() as u64, Ordering::Relaxed);
            }
            if written.is_err() {
                // A session that can't send any more only seems alive (the peer would wait for
                // our news forever): both ends start over.
                w_conn.close(7u32.into(), b"write failed");
                break;
            }
        }
    });
    // Datagrams (live).
    let dg_inner = inner.clone();
    let dg_session = session.clone();
    let datagrams = tokio::spawn(async move {
        while let Ok(d) = dg_session.conn.read_datagram().await {
            dg_session.heard_now();
            if let Ok(live) = proto::decode::<Live>(&d) {
                dg_inner.on_live(&dg_session, live);
            }
        }
    });
    // "Still here" every few seconds; a peer that beats and falls silent has a stalled link.
    let beats = tokio::spawn(beat_loop(inner.clone(), session.clone()));
    // Start: tell the peer what we have.
    let notebooks: Vec<String> = match kind.scope() {
        Some(nb) => vec![nb.to_string()],
        None => inner.lib.notebook_ids().unwrap_or_default().into_iter().filter(|id| !inner.lib.is_trashed(id)).collect(),
    };
    for nb in notebooks {
        let state = inner.my_state(&nb);
        session.send(Msg::Announce { state, want_reply: true });
    }
    // Reader.
    loop {
        let msg = tokio::select! {
            m = proto::read_msg_with(&mut recv, || session.heard_now()) => m,
            _ = inner.shutdown.notified() => break,
        };
        let Ok(msg) = msg else { break };
        session.busy.store(true, Ordering::SeqCst);
        inner.on_msg(&session, msg);
        session.busy.store(false, Ordering::SeqCst);
        session.heard_now();
    }
    writer.abort();
    datagrams.abort();
    frames.abort();
    beats.abort();
    conn.close(0u32.into(), b"bye");
    inner.unregister(&session);
    Ok(())
}

/// Beats to the peer of `s` and watches its beats: a peer that beat once and then stays silent
/// (no frame, no piece of one, no datagram) for [`Inner::stall_after`] while we aren't busy with
/// one of its frames has a stalled link. Its connection is closed; the loops dial again and the
/// new session catches up (a guest's view froze before, while its app still worked).
async fn beat_loop(inner: Arc<Inner>, s: Arc<Session>) {
    if inner.like_048 {
        return;
    }
    let every = (inner.stall_after / 5).max(Duration::from_millis(200));
    let beat = proto::encode(&Live::Beat);
    loop {
        tokio::select! {
            _ = tokio::time::sleep(every) => {}
            _ = inner.shutdown.notified() => return,
        }
        s.send(Msg::Live(beat.clone()));
        let silent = s.last_in.lock().expect("last_in").elapsed();
        if s.beats.load(Ordering::SeqCst) && !s.busy.load(Ordering::SeqCst) && silent > inner.stall_after {
            crate::service::log_file(&format!("Verbindung zu {} hängt ({} s still): neu verbinden", s.name(), silent.as_secs()));
            s.conn.close(6u32.into(), b"stalled");
            return;
        }
    }
}

/// Announces notebooks that changed here.
async fn flush_loop(inner: Arc<Inner>) {
    loop {
        tokio::select! {
            _ = inner.dirty_notify.notified() => {}
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            _ = inner.shutdown.notified() => break,
        }
        if inner.closed.load(Ordering::SeqCst) {
            break;
        }
        // Coalesce a burst of changes.
        tokio::time::sleep(Duration::from_millis(60)).await;
        let dirty: Vec<String> = inner.dirty.lock().expect("dirty").drain().collect();
        for nb in dirty {
            inner.announce(&nb);
        }
        inner.save_synced();
    }
}

/// Notices saves by other processes on this device (the notes app) via change stamps.
async fn watch_loop(inner: Arc<Inner>) {
    loop {
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(800)) => {}
            _ = inner.shutdown.notified() => break,
        }
        let ids = inner.lib.notebook_ids().unwrap_or_default();
        let mut changed = Vec::new();
        {
            let mut stamps = inner.stamps.lock().expect("stamps");
            for id in ids {
                let s = inner.lib.change_stamp(&id);
                if stamps.get(&id).copied() != Some(s) {
                    stamps.insert(id.clone(), s);
                    changed.push(id);
                }
            }
        }
        for id in changed {
            inner.mark_dirty(&id);
        }
    }
}

impl Inner {
    /// After an own device told us its state of `nb` (or ours changed): both hold the same →
    /// remembered as synced with it at this state; otherwise not synced with it.
    fn note_sync(&self, s: &Session, nb: &str, mine: &NbState) {
        if s.kind != Kind::Own || mine.index.is_empty() {
            return;
        }
        let Some(theirs) = s.heard.lock().expect("heard").get(nb).cloned() else { return };
        let dev = s.id();
        let mut all = self.synced.lock().expect("synced");
        let changed = if same_state(mine, &theirs) {
            let d = state_digest(mine);
            all.entry(dev).or_default().insert(nb.to_string(), d.clone()) != Some(d)
        } else {
            all.get_mut(&dev).is_some_and(|m| m.remove(nb).is_some())
        };
        if changed {
            self.synced_dirty.store(true, Ordering::SeqCst);
        }
    }

    fn save_synced(&self) {
        if !self.synced_dirty.swap(false, Ordering::SeqCst) {
            return;
        }
        let bytes = serde_json::to_vec(&*self.synced.lock().expect("synced")).unwrap_or_default();
        let path = synced_path(&self.root);
        let _ = std::fs::create_dir_all(path.parent().expect("parent"));
        if n0te_core::store::write_atomic(&path, &bytes).is_err() {
            self.synced_dirty.store(true, Ordering::SeqCst);
        }
    }

    fn mark_dirty(&self, notebook: &str) {
        self.dirty.lock().expect("dirty").insert(notebook.to_string());
        self.dirty_notify.notify_one();
        if let Some(c) = self.cloud.get() {
            c.note_change();
        }
    }

    /// What the cloud reports.
    fn on_cloud(&self, e: n0te_cloud::CloudEvent) {
        match e {
            n0te_cloud::CloudEvent::Changed(list) => {
                for c in list {
                    self.mark_dirty(&c.notebook);
                    (self.emit)(Event::RemoteChanged { notebook: c.notebook, index: c.index, sheets: c.sheets });
                }
            }
            n0te_cloud::CloudEvent::Status => {
                self.friends.cloud();
                (self.emit)(Event::CloudChanged)
            }
            n0te_cloud::CloudEvent::Share(data) => {
                let msg = proto::encode(&Live::Cloud { data });
                for s in self.sessions.lock().expect("sessions").values().filter(|s| s.kind == Kind::Own) {
                    s.send(Msg::Live(msg.clone()));
                }
            }
        }
    }

    fn device_name(&self) -> String {
        self.name.lock().expect("name").clone()
    }

    /// The name guests and owners see: the person's, or the device's if none is set.
    fn person_name(&self) -> String {
        let p = self.person.lock().expect("person").clone();
        if p.is_empty() { self.device_name() } else { p }
    }

    /// Tells every connected peer our names (own devices both, guests and owners the person's).
    fn tell_names(&self) {
        let (device, person) = (self.device_name(), self.person.lock().expect("person").clone());
        let to_own = proto::encode(&Live::Names { device, person });
        let to_others = proto::encode(&Live::Names { device: String::new(), person: self.person_name() });
        for s in self.sessions.lock().expect("sessions").values() {
            s.send(Msg::Live(if s.kind == Kind::Own { to_own.clone() } else { to_others.clone() }));
        }
    }

    /// A peer renamed itself (see [`Live::Names`]).
    fn on_names(&self, s: &Arc<Session>, device: String, person: String) {
        let clean = |x: &str| x.trim().chars().take(64).collect::<String>();
        let (device, person) = (clean(&device), clean(&person));
        let mut changed = false;
        match &s.kind {
            Kind::Own => {
                let id = s.id();
                let mut st = self.state.lock().expect("state");
                // pkg G: a name given here stays until the device carries it.
                let given = !device.is_empty() && !self.rename_done(&id, &device);
                if let Some(d) = st.devices.iter_mut().find(|d| d.id == id) {
                    if !device.is_empty() && !given && d.name != device {
                        d.name = device.clone();
                        changed = true;
                    }
                    if d.person != person {
                        d.person = person;
                        changed = true;
                    }
                    if changed {
                        let _ = st.save_devices();
                    }
                }
                drop(st);
                if !device.is_empty() && !given {
                    *s.name.lock().expect("name") = device;
                }
            }
            Kind::Guest { .. } | Kind::Host { .. } if !person.is_empty() && person != s.name() => {
                *s.name.lock().expect("name") = person.clone();
                changed = true;
                if let Kind::Host { invite, .. } = &s.kind {
                    let mut st = self.state.lock().expect("state");
                    if let Some(j) = st.joined.iter_mut().find(|j| j.invite == *invite) {
                        j.owner_name = person;
                        let _ = st.save_joined();
                    }
                } else {
                    self.relay_guests();
                }
            }
            _ => {}
        }
        if changed {
            (self.emit)(Event::NamesChanged);
        }
    }

    /// Lets a guest waiting here in or turns it away; false if none waits with this id.
    fn admit_here(&self, id: EndpointId, yes: bool) -> bool {
        let knock = {
            let mut lobby = self.lobby.lock().expect("lobby");
            let Some(i) = lobby.iter().position(|k| k.device == id) else { return false };
            lobby.remove(i)
        };
        let _ = knock.tx.send(yes);
        true
    }

    /// Asks the own device whose guest `device` is (connected, or only `waiting`) to act on it.
    /// False if no connected own device has such a guest.
    fn ask_owner(&self, device: &str, act: GuestAct, waiting: bool) -> bool {
        let via = self.remote.lock().expect("remote").iter().find(|(_, (g, w))| w.iter().any(|x| x.device == device) || (!waiting && g.iter().any(|x| x.device == device))).map(|(id, _)| *id);
        let Some(session) = via.and_then(|id| self.sessions.lock().expect("sessions").get(&own_key(id)).cloned()) else { return false };
        session.send(Msg::Live(proto::encode(&Live::GuestAct { device: device.to_string(), act })));
        true
    }

    /// Removes one of our guest devices (see [`Engine::remove_guest`]).
    fn remove_guest_here(&self, id: EndpointId) -> Result<()> {
        let dev = id.to_string();
        let sessions: Vec<Arc<Session>> = {
            let mut map = self.sessions.lock().expect("sessions");
            let keys: Vec<SessionKey> = map.iter().filter(|(k, s)| k.0 == id && matches!(s.kind, Kind::Guest { .. })).map(|(k, _)| k.clone()).collect();
            keys.iter().filter_map(|k| map.remove(k)).collect()
        };
        let waiting = self.lobby.lock().expect("lobby").iter().find(|k| k.device == id).map(|k| (k.invite.clone(), k.name.clone()));
        {
            let mut st = self.state.lock().expect("state");
            let name_of = |inv: &str| sessions.iter().find(|s| matches!(&s.kind, Kind::Guest { invite, .. } if invite == inv)).map(|s| s.name());
            let mut hit = false;
            for r in st.invites.iter_mut() {
                let here = name_of(&r.id).or_else(|| waiting.as_ref().filter(|(i, _)| *i == r.id).map(|(_, n)| n.clone()));
                if here.is_some() || r.members.contains(&dev) {
                    hit = true;
                    r.members.retain(|m| *m != dev);
                    if !r.banned.iter().any(|b| b.device == dev) {
                        r.banned.push(Banned { device: dev.clone(), name: here.unwrap_or_else(|| "Gast".into()) });
                    }
                }
            }
            if !hit {
                return Err(Error::Invalid("kein Gast mit dieser Id".into()));
            }
            st.save_invites()?;
        }
        if waiting.is_some() {
            let _ = self.admit_here(id, false);
        }
        for s in sessions {
            s.conn.close(5u32.into(), b"removed");
            self.web_session_ended(&s);
            self.guest_gone(&s, false);
        }
        self.relay_guests();
        Ok(())
    }

    /// Our guests (in the notebook, and waiting) to our own devices: the tablet sees the laptop's.
    fn relay_guests(&self) {
        let guests: Vec<RemoteGuest> = self
            .sessions
            .lock()
            .expect("sessions")
            .values()
            .filter(|s| s.present())
            .filter_map(|s| match &s.kind {
                Kind::Guest { invite, notebook, role } => Some(RemoteGuest { invite: invite.clone(), notebook: notebook.clone(), name: s.name(), device: s.id(), write: *role == Role::ReadWrite }),
                _ => None,
            })
            .collect();
        let waiting: Vec<RemoteGuest> = self.lobby.lock().expect("lobby").iter().map(|k| RemoteGuest { invite: k.invite.clone(), notebook: k.notebook.clone(), name: k.name.clone(), device: k.device.to_string(), write: k.role == Role::ReadWrite }).collect();
        let msg = proto::encode(&Live::Guests { guests, waiting });
        for s in self.sessions.lock().expect("sessions").values().filter(|s| s.kind == Kind::Own) {
            s.send(Msg::Live(msg.clone()));
        }
    }

    /// An own device's guests changed: kept, and told as guests coming and going. Its first list
    /// (it just connected) only fills the list: those guests were there already.
    fn on_remote_guests(&self, from: EndpointId, guests: Vec<RemoteGuest>, waiting: Vec<RemoteGuest>) {
        let old = self.remote.lock().expect("remote").insert(from, (guests.clone(), waiting.clone()));
        let quiet = old.is_none();
        let (old_g, old_w) = old.unwrap_or_default();
        self.tell_remote_changes(&old_g, &old_w, &guests, &waiting, quiet);
    }

    fn tell_remote_changes(&self, old_g: &[RemoteGuest], old_w: &[RemoteGuest], guests: &[RemoteGuest], waiting: &[RemoteGuest], quiet: bool) {
        let same = |a: &RemoteGuest, b: &RemoteGuest| a.device == b.device && a.invite == b.invite;
        for g in guests.iter().filter(|g| !old_g.iter().any(|o| same(o, g))) {
            (self.emit)(Event::GuestJoined { invite: g.invite.clone(), notebook: g.notebook.clone(), name: g.name.clone(), device: g.device.clone(), quiet });
        }
        for o in old_g.iter().filter(|o| !guests.iter().any(|g| same(o, g))) {
            (self.emit)(Event::GuestLeft { invite: o.invite.clone(), notebook: o.notebook.clone(), device: o.device.clone(), quiet });
        }
        // Still there, but renamed or with other rights: the lists must show it too.
        if guests.iter().any(|g| old_g.iter().any(|o| same(o, g) && o != g)) || waiting.iter().any(|w| old_w.iter().any(|o| same(o, w) && o != w)) {
            (self.emit)(Event::GuestsChanged);
        }
        for w in waiting.iter().filter(|w| !old_w.iter().any(|o| same(o, w))) {
            (self.emit)(Event::GuestWaiting { invite: w.invite.clone(), notebook: w.notebook.clone(), name: w.name.clone(), device: w.device.clone(), on: true });
        }
        for o in old_w.iter().filter(|o| !waiting.iter().any(|w| same(o, w))) {
            (self.emit)(Event::GuestWaiting { invite: o.invite.clone(), notebook: o.notebook.clone(), name: o.name.clone(), device: o.device.clone(), on: false });
        }
    }

    fn sessions_for(&self, notebook: &str) -> Vec<Arc<Session>> {
        self.sessions.lock().expect("sessions").values().filter(|s| s.kind.covers(notebook)).cloned().collect()
    }

    fn may_send(&self, kind: &Kind) -> bool {
        match kind {
            Kind::Own | Kind::Guest { .. } => true,
            Kind::Host { role, .. } => *role == Role::ReadWrite || self.guest_ignores_role,
        }
    }

    fn may_receive(kind: &Kind) -> bool {
        match kind {
            Kind::Own | Kind::Host { .. } => true,
            Kind::Guest { role, .. } => *role == Role::ReadWrite,
        }
    }

    fn register(&self, s: &Arc<Session>) -> bool {
        let replaced = {
            let mut map = self.sessions.lock().expect("sessions");
            // (Under the lock: a pause that comes now finds this session, `pause_changed`.)
            if matches!(s.kind, Kind::Own) && self.friends.is_paused(&s.peer.to_string()) {
                return false;
            }
            if let Some(old) = map.get(&s.key()) {
                // Both dialed at once: keep the connection dialed by the smaller id; a reconnect
                // in the same direction replaces the old one.
                let new_wins = if old.dialed_by_me == s.dialed_by_me { true } else { s.dialed_by_me == (self.ep.id() < s.peer) };
                if !new_wins {
                    return false;
                }
                old.conn.close(2u32.into(), b"replaced");
                // A guest's new connection carries on where the old one was (in the notebook or
                // not): no "gone" and "here again" for a mere reconnect.
                let was = *old.attend.lock().expect("attend");
                if was != Attend::Unknown {
                    *s.attend.lock().expect("attend") = was;
                }
            }
            map.insert(s.key(), s.clone())
        };
        // The old connection watches a shared page no more (the new one asks anew).
        if let Some(old) = replaced {
            self.web_session_dropped(&old);
        }
        true
    }

    fn unregister(&self, s: &Arc<Session>) {
        let removed = {
            let mut map = self.sessions.lock().expect("sessions");
            let key = s.key();
            match map.get(&key) {
                Some(cur) if Arc::ptr_eq(cur, s) => {
                    map.remove(&key);
                    true
                }
                _ => false,
            }
        };
        s.ended.notify_waiters();
        if !removed {
            // Replaced or taken out already: whatever it still watched goes.
            self.web_session_dropped(s);
        }
        if removed {
            self.web_session_ended(s);
            match &s.kind {
                Kind::Own => {
                    // pkg G: what it had, to say what waits for it.
                    self.together_session_ended(s);
                    self.friends.own_down(s.peer);
                    (self.emit)(Event::DeviceOffline { id: s.id() });
                    // Its guests aren't ours to show any more (they didn't leave: quietly).
                    let gone = self.remote.lock().expect("remote").remove(&s.peer);
                    if let Some((g, w)) = gone {
                        self.tell_remote_changes(&g, &w, &[], &[], true);
                    }
                    // The guests it led here are free (it leads them again when it comes back).
                    self.drop_leads_of(s.peer);
                    // Whether the person is in a notebook may have changed with it.
                    let open: Vec<String> = s.their_open.lock().expect("open").drain().collect();
                    for nb in open {
                        self.tell_guests_open(&nb);
                    }
                }
                Kind::Guest { .. } => {
                    self.guest_gone(s, false);
                }
                Kind::Host { notebook, .. } => {
                    (self.emit)(Event::HostOnline { notebook: notebook.clone(), online: false });
                    // Led by the owner: free while it's away (it leads again when it's back).
                    self.on_led(s, notebook.clone(), false);
                }
            }
        }
    }

    // --- who has a notebook open ([`Live::Attend`]) --------------------------------------------

    fn attend_msg(nb: &str, open: bool) -> Msg {
        Msg::Live(proto::encode(&Live::Attend { notebook: nb.to_string(), open }))
    }

    /// The notebooks this device's apps have open.
    fn open_set(&self) -> HashSet<String> {
        self.open_by.lock().expect("open").values().flatten().cloned().collect()
    }

    /// One of this device's apps has `nb` open.
    fn open_here(&self, nb: &str) -> bool {
        self.open_by.lock().expect("open").values().any(|s| s.contains(nb))
    }

    /// This device or one of its own devices has `nb` open (what our guests hear).
    fn open_mine(&self, nb: &str) -> bool {
        self.open_here(nb) || self.sessions.lock().expect("sessions").values().any(|s| s.kind == Kind::Own && s.their_open.lock().expect("open").contains(nb))
    }

    /// Whether `nb` is open here changed: own devices and the owner (we are its guest) hear
    /// whether this device has it open, our guests whether the person has (here or elsewhere).
    fn tell_open(&self, nb: &str) {
        if self.like_048 {
            return;
        }
        let (here, mine) = (self.open_here(nb), self.open_mine(nb));
        for s in self.sessions_for(nb) {
            s.send(Self::attend_msg(nb, if matches!(s.kind, Kind::Guest { .. }) { mine } else { here }));
        }
    }

    /// An own device opened or closed `nb` (or went): our guests in it hear whether the person
    /// still has it open.
    fn tell_guests_open(&self, nb: &str) {
        let mine = self.open_mine(nb);
        for s in self.sessions_for(nb).into_iter().filter(|s| matches!(s.kind, Kind::Guest { .. })) {
            s.send(Self::attend_msg(nb, mine));
        }
    }

    /// A peer says whether it has `nb` open: a guest of ours comes into the notebook or leaves
    /// it; an own device's or the owner's is kept (our guests hear the person's; the app's
    /// "Geteilt mit mir" shows the owner's).
    fn on_attend(&self, s: &Arc<Session>, nb: String, open: bool) {
        if !s.kind.covers(&nb) {
            return;
        }
        if matches!(s.kind, Kind::Guest { .. }) {
            self.set_attend(s, if open { Attend::Open } else { Attend::Closed });
            return;
        }
        let changed = {
            let mut o = s.their_open.lock().expect("open");
            if open { o.insert(nb.clone()) } else { o.remove(&nb) }
        };
        if !changed {
            return;
        }
        match s.kind {
            Kind::Own => self.tell_guests_open(&nb),
            _ => (self.emit)(Event::GuestsChanged),
        }
    }

    /// Guest session `s` is in the notebook from now on, or no longer: announced (unless it is
    /// back after a change of rights), listed on own devices, led and summoned as it comes in.
    fn set_attend(&self, s: &Arc<Session>, new: Attend) {
        let was = std::mem::replace(&mut *s.attend.lock().expect("attend"), new);
        if was.present() == new.present() {
            return;
        }
        let Kind::Guest { invite, notebook, .. } = &s.kind else { return };
        if new.present() {
            let quiet = {
                let mut q = self.quiet_return.lock().expect("quiet");
                let now = Instant::now();
                q.retain(|_, until| *until > now);
                q.remove(&s.key()).is_some()
            };
            (self.emit)(Event::GuestJoined { invite: invite.clone(), notebook: notebook.clone(), name: s.name(), device: s.id(), quiet });
            self.relay_guests();
            // Led (all guests, or it before it went): it follows at once.
            self.tell_lead(s, notebook, None);
            self.pay_summon(s);
        } else {
            (self.emit)(Event::GuestLeft { invite: invite.clone(), notebook: notebook.clone(), device: s.id(), quiet: false });
            self.relay_guests();
        }
    }

    /// Guest session `s` is gone (closed here or by it): if it was in the notebook, it left.
    fn guest_gone(&self, s: &Session, quiet: bool) {
        let was = std::mem::replace(&mut *s.attend.lock().expect("attend"), Attend::Closed);
        if let Kind::Guest { invite, notebook, .. } = &s.kind
            && was.present()
        {
            (self.emit)(Event::GuestLeft { invite: invite.clone(), notebook: notebook.clone(), device: s.id(), quiet });
            self.relay_guests();
        }
    }

    // --- summons ------------------------------------------------------------------------------

    /// Brings `s`'s view to `viewport` on `sheet`: now, or — a guest that hasn't got the notebook
    /// yet (just joined) or hasn't opened it — right after it has (for a while).
    fn summon_session(&self, s: &Session, nb: &str, sheet: &str, viewport: [f32; 4]) {
        *s.owed_summon.lock().expect("summon") = Some(OwedSummon { notebook: nb.to_string(), sheet: sheet.to_string(), viewport, until: Instant::now() + SUMMON_WAIT });
        self.pay_summon(s);
    }

    /// Sends `s` the summons it waits for, if it can come now (see [`Inner::summon_session`]).
    fn pay_summon(&self, s: &Session) {
        let ready = match s.kind {
            Kind::Guest { .. } => {
                let nb = match s.owed_summon.lock().expect("summon").as_ref() {
                    Some(o) => o.notebook.clone(),
                    None => return,
                };
                // Sent after the notebook's updates (one stream, in order): never before its page.
                s.present() && s.their.lock().expect("their").get(&(nb, DocKey::Index)).is_some_and(|v| !v.is_empty())
            }
            _ => true,
        };
        let mut owed = s.owed_summon.lock().expect("summon");
        if owed.as_ref().is_some_and(|o| o.until < Instant::now()) {
            *owed = None;
        }
        if ready && let Some(o) = owed.take() {
            s.send(Msg::Summon { notebook: o.notebook, sheet: o.sheet, viewport: o.viewport });
        }
    }

    /// The owner (or an own device) summons this view: to the app now, or — its page isn't here
    /// yet (just joined, a page just added) — as soon as it is (for a while). The newest per
    /// notebook wins.
    fn summoned(&self, device: String, notebook: String, sheet: String, viewport: [f32; 4]) {
        if self.has_page(&notebook, &sheet) {
            (self.emit)(Event::Summoned { device, notebook, sheet, viewport });
            return;
        }
        let mut held = self.held.lock().expect("held");
        held.retain(|h| h.notebook != notebook);
        held.push(HeldSummon { device, notebook, sheet, viewport, until: Instant::now() + HOLD_SUMMON });
    }

    /// `nb` changed here: a summons held for it goes to the app once its page is here.
    fn release_held(&self, nb: &str) {
        let h = {
            let mut held = self.held.lock().expect("held");
            let now = Instant::now();
            held.retain(|h| h.until > now);
            match held.iter().position(|h| h.notebook == nb) {
                Some(i) => held.remove(i),
                None => return,
            }
        };
        if self.has_page(&h.notebook, &h.sheet) {
            (self.emit)(Event::Summoned { device: h.device, notebook: h.notebook, sheet: h.sheet, viewport: h.viewport });
        } else {
            let mut held = self.held.lock().expect("held");
            if !held.iter().any(|x| x.notebook == h.notebook) {
                held.push(h);
            }
        }
    }

    /// Notebook `nb` is here and has page `sheet` (the app can show it).
    fn has_page(&self, nb: &str, sheet: &str) -> bool {
        self.lib.load_notebook(nb).is_ok_and(|n| n.sheet_specs().contains_key(sheet))
    }

    fn ensure_dial_loop(self: &Arc<Self>, id: EndpointId) {
        if self.dialing.lock().expect("dialing").insert(id) {
            tokio::spawn(dial_loop(self.clone(), id, None));
        }
    }

    // --- devices ---------------------------------------------------------------------------

    fn is_device(&self, id: &EndpointId) -> bool {
        let s = id.to_string();
        self.state.lock().expect("state").devices.iter().any(|d| d.id == s)
    }

    fn device_addr(&self, id: &EndpointId) -> Option<EndpointAddr> {
        let s = id.to_string();
        self.state.lock().expect("state").devices.iter().find(|d| d.id == s).map(|d| d.addr.clone())
    }

    fn touch_device(&self, id: &EndpointId, name: &str, addr: &EndpointAddr) {
        let s = id.to_string();
        let mut st = self.state.lock().expect("state");
        // pkg G: a name given here (the device was off) stays until it takes it on.
        let given = self.name_given(&s);
        if let Some(d) = st.devices.iter_mut().find(|d| d.id == s) {
            d.name = given.unwrap_or_else(|| name.to_string());
            if !addr.is_empty() {
                d.addr = addr.clone();
            }
            d.last_seen = now_secs();
            let _ = st.save_devices();
        }
    }

    fn forget_device(&self, id: &str) {
        let Ok(pid) = parse_id(id) else { return };
        {
            let mut st = self.state.lock().expect("state");
            st.devices.retain(|d| d.id != id);
            if let Err(e) = st.save_devices() {
                n0te_platform::diag::error("sync", format!("devices: {e}"));
            }
        }
        self.together_forget(id);
        self.friends.unpaired(id);
        if self.synced.lock().expect("synced").remove(id).is_some() {
            self.synced_dirty.store(true, Ordering::SeqCst);
        }
        let old = self.sessions.lock().expect("sessions").remove(&own_key(pid));
        if let Some(s) = old {
            s.conn.close(4u32.into(), b"unpaired");
        }
    }

    /// Own devices' names by id.
    fn device_names(&self) -> HashMap<String, String> {
        self.state.lock().expect("state").devices.iter().map(|d| (d.id.clone(), d.name.clone())).collect()
    }

    fn cloud_linked(&self) -> bool {
        self.cloud.get().is_some_and(|c| c.linked())
    }

    /// pkg F3: sync rests with other devices than before. Whoever rests is hung up on, the others
    /// are called soon.
    fn pause_changed(&self, was: impl Fn(&str) -> bool, is: impl Fn(&str) -> bool) {
        let ids: Vec<String> = self.device_names().into_keys().collect();
        for id in ids.iter().filter(|id| is(id)) {
            let Ok(pid) = parse_id(id) else { continue };
            let s = self.sessions.lock().expect("sessions").get(&own_key(pid)).cloned();
            if let Some(s) = s {
                s.conn.close(8u32.into(), b"paused");
                self.unregister(&s);
            }
        }
        if ids.iter().any(|id| was(id) && !is(id)) {
            self.kick.notify_waiters();
        }
    }

    fn add_device(&self, d: DeviceRecord) -> DeviceInfo {
        let mut st = self.state.lock().expect("state");
        st.devices.retain(|x| x.id != d.id);
        let info = DeviceInfo { id: d.id.clone(), name: d.name.clone(), online: false, last_seen: d.last_seen };
        st.devices.push(d);
        let _ = st.save_devices();
        drop(st);
        // Owners of notebooks we joined "für eine Person" let the new device in too.
        let household = proto::encode(&Live::Household { devices: self.device_ids() });
        for s in self.sessions.lock().expect("sessions").values().filter(|s| matches!(s.kind, Kind::Host { .. })) {
            s.send(Msg::Live(household.clone()));
        }
        self.friends.paired(&info.id);
        info
    }

    /// Our own paired devices' ids.
    fn device_ids(&self) -> Vec<String> {
        self.state.lock().expect("state").devices.iter().map(|d| d.id.clone()).collect()
    }

    /// A guest of ours tells its own devices: kept for an invite "für eine Person" it is in
    /// (they may come in with it too; never more than a few).
    fn on_household(&self, s: &Session, devices: Vec<String>) {
        let Kind::Guest { invite, .. } = &s.kind else { return };
        let me = s.id();
        let mut st = self.state.lock().expect("state");
        let Some(r) = st.invites.iter_mut().find(|r| r.id == *invite && r.person && r.members.contains(&me)) else { return };
        let before = r.household.len();
        for d in devices.into_iter().filter(|d| parse_id(d).is_ok() && *d != me) {
            if !r.household.contains(&d) && r.household.len() < 16 {
                r.household.push(d);
            }
        }
        if r.household.len() != before {
            let _ = st.save_invites();
        }
    }

    fn device_info(&self, id: &EndpointId, online: bool) -> DeviceInfo {
        let s = id.to_string();
        let st = self.state.lock().expect("state");
        let d = st.devices.iter().find(|d| d.id == s);
        DeviceInfo { id: s.clone(), name: d.map(|d| d.name.clone()).unwrap_or_default(), online, last_seen: d.map(|d| d.last_seen).unwrap_or(0) }
    }

    fn device_infos(&self) -> Vec<DeviceInfo> {
        let online: HashSet<String> = self.sessions.lock().expect("sessions").values().filter(|s| s.kind == Kind::Own).map(|s| s.id()).collect();
        self.state
            .lock()
            .expect("state")
            .devices
            .iter()
            .map(|d| DeviceInfo { id: d.id.clone(), name: d.name.clone(), online: online.contains(&d.id), last_seen: d.last_seen })
            .collect()
    }

    // --- guests ----------------------------------------------------------------------------

    /// Owner side: is this a valid, unrevoked invite of ours for an existing notebook?
    /// Whether a guest device may come in with this invite: Ok(true) = only after the owner
    /// lets it in. Devices already in skip approval, PIN and single use.
    fn gate(&self, rec: &InviteRecord, peer: &EndpointId, pin: Option<&str>) -> std::result::Result<bool, String> {
        let dev = peer.to_string();
        if rec.banned.iter().any(|b| b.device == dev) {
            return Err("Vom Besitzer entfernt".into());
        }
        if rec.members.contains(&dev) {
            return Ok(false);
        }
        // "Für eine Person": after its first device, only that person's own devices (they skip
        // approval and PIN: the person was let in).
        if rec.person && !rec.members.is_empty() {
            return if rec.household.contains(&dev) { Ok(false) } else { Err(ONE_PERSON.into()) };
        }
        if rec.single && !rec.members.is_empty() {
            return Err("Diese Einladung wurde schon benutzt".into());
        }
        if let Some(want) = &rec.pin {
            match pin.map(str::trim) {
                None | Some("") => return Err(PIN_NEEDED.into()),
                Some(p) if p != want => return Err(PIN_WRONG.into()),
                _ => {}
            }
        }
        Ok(rec.approve)
    }

    /// A guest device is in: remembered for the invite (single use: only if it's the first).
    fn add_member(&self, invite: &str, peer: &EndpointId) -> std::result::Result<(), String> {
        let dev = peer.to_string();
        let mut st = self.state.lock().expect("state");
        let Some(r) = st.invites.iter_mut().find(|r| r.id == invite) else { return Err("Einladung unbekannt".into()) };
        if r.members.contains(&dev) {
            return Ok(());
        }
        if r.person && !r.members.is_empty() && !r.household.contains(&dev) {
            return Err(ONE_PERSON.into());
        }
        if r.single && !r.members.is_empty() {
            return Err("Diese Einladung wurde schon benutzt".into());
        }
        r.members.push(dev);
        let _ = st.save_invites();
        Ok(())
    }

    fn check_invite(&self, bytes: &[u8]) -> std::result::Result<(Invite, InviteRecord), String> {
        let signed: SignedInvite = proto::decode(bytes).map_err(|_| "Einladung unlesbar".to_string())?;
        let inv = signed.verify().map_err(|e| e.to_string())?;
        if inv.owner.id != self.ep.id() {
            return Err("Einladung gehört zu einem anderen Gerät".into());
        }
        let rec = self.state.lock().expect("state").invites.iter().find(|r| r.id == inv.id).cloned().ok_or("Einladung unbekannt")?;
        if rec.revoked {
            return Err("Einladung widerrufen".into());
        }
        if rec.expires != 0 && rec.expires < now_secs() {
            return Err("Einladung abgelaufen".into());
        }
        if rec.notebook != inv.notebook || self.lib.is_trashed(&rec.notebook) || self.lib.load_notebook(&rec.notebook).is_err() {
            return Err("Notizbuch nicht mehr da".into());
        }
        Ok((inv, rec))
    }

    // --- state and updates -----------------------------------------------------------------

    fn cached_vv(&self, path: &Path, load: impl FnOnce() -> Option<Vec<u8>>) -> Vec<u8> {
        let Ok(meta) = std::fs::metadata(path) else { return Vec::new() };
        let key = (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len());
        if let Some((m, l, vv)) = self.vv_cache.lock().expect("vv").get(path)
            && (*m, *l) == key
        {
            return vv.clone();
        }
        let vv = load().unwrap_or_default();
        self.vv_cache.lock().expect("vv").insert(path.to_path_buf(), (key.0, key.1, vv.clone()));
        vv
    }

    fn my_state(&self, nb: &str) -> NbState {
        let dir = self.root.join("notebooks").join(nb);
        let index_path = dir.join("index.loro");
        if self.lib.is_trashed(nb) || !index_path.is_file() {
            return NbState { id: nb.to_string(), index: Vec::new(), sheets: Vec::new() };
        }
        // Versions from the files' metadata: a whole library's worth of documents is announced
        // when a device connects, and loading each one only for its version cost seconds.
        let index = self.cached_vv(&index_path, || self.lib.notebook_version(nb).or_else(|| self.lib.load_notebook(nb).ok().map(|n| n.version())));
        let sheets = self
            .lib
            .sheet_ids_on_disk(nb)
            .unwrap_or_default()
            .into_iter()
            .map(|sid| {
                let p = dir.join("sheets").join(format!("{sid}.loro"));
                let vv = self.cached_vv(&p, || self.lib.sheet_version(nb, &sid).or_else(|| self.lib.load_sheet(nb, &sid).ok().map(|s| s.version())));
                (sid, vv)
            })
            .collect();
        NbState { id: nb.to_string(), index, sheets }
    }

    fn updates(&self, nb: &str, doc: &DocKey, since: &[u8]) -> Option<Vec<u8>> {
        let since = if since.is_empty() { empty_vv() } else { since.to_vec() };
        match doc {
            DocKey::Index => self.lib.load_notebook(nb).ok()?.updates_since(&since).ok(),
            DocKey::Sheet(sid) => self.lib.load_sheet(nb, sid).ok()?.updates_since(&since).ok(),
        }
    }

    /// Sends `s` what it lacks of `mine`, judged by `theirs` (doc → version vector).
    fn send_missing(&self, s: &Session, mine: &NbState, theirs: &HashMap<DocKey, Vec<u8>>) {
        let nb = &mine.id;
        if mine.index.is_empty() {
            return;
        }
        let mut docs = vec![(DocKey::Index, mine.index.clone())];
        docs.extend(mine.sheets.iter().map(|(sid, vv)| (DocKey::Sheet(sid.clone()), vv.clone())));
        for (doc, my_vv) in docs {
            let their_vv = theirs.get(&doc).cloned().unwrap_or_default();
            if !lacks(&their_vv, &my_vv) {
                continue;
            }
            if let Some(data) = self.updates(nb, &doc, &their_vv) {
                s.send(Msg::Updates { notebook: nb.clone(), doc: doc.clone(), data });
                s.their.lock().expect("their").insert((nb.clone(), doc), merged(&their_vv, &my_vv));
            }
        }
        self.last_sync.lock().expect("sync").insert(nb.clone(), now_secs());
    }

    /// Local change: push to everyone with this notebook what they lack, then announce.
    fn announce(&self, nb: &str) {
        let mine = self.my_state(nb);
        for s in self.sessions_for(nb) {
            self.note_sync(&s, nb, &mine);
            if !self.may_send(&s.kind) {
                continue;
            }
            let known: HashMap<DocKey, Vec<u8>> = s.their.lock().expect("their").iter().filter(|((n, _), _)| n == nb).map(|((_, d), v)| (d.clone(), v.clone())).collect();
            if !known.is_empty() {
                self.send_missing(&s, &mine, &known);
            }
            s.send(Msg::Announce { state: mine.clone(), want_reply: true });
            self.pay_summon(&s);
        }
    }

    fn on_msg(&self, s: &Arc<Session>, msg: Msg) {
        // A guest's first message tells its kind: one that says whether it has the notebook open
        // (0.49 on) is in only while it has; one that starts with anything else is older and in
        // while connected, as it always was.
        if matches!(s.kind, Kind::Guest { .. }) && *s.attend.lock().expect("attend") == Attend::Unknown {
            let says = matches!(&msg, Msg::Live(b) if matches!(proto::decode::<Live>(b), Ok(Live::Attend { .. })));
            if !says {
                self.set_attend(s, Attend::Legacy);
            }
        }
        match msg {
            Msg::Announce { state, want_reply } => self.on_announce(s, state, want_reply),
            Msg::Updates { notebook, doc, data } => self.on_updates(s, notebook, doc, data),
            Msg::WantBlob { id } => self.on_want_blob(s, id),
            Msg::BlobChunk { id, offset, total, data } => self.on_chunk(s, id, offset, total, data),
            Msg::NoBlob { id } => {
                s.wanted.lock().expect("wanted").remove(&id);
                self.owed_gone(&id);
            }
            Msg::Open { notebook } if s.kind == Kind::Own => (self.emit)(Event::OpenRequest { device: s.id(), notebook }),
            Msg::Follow { on } if s.kind == Kind::Own => (self.emit)(Event::FollowRequest { device: s.id(), on }),
            // Only the owner (or an own device) may move this view, and only in its notebook.
            Msg::Summon { notebook, sheet, viewport } if (s.kind == Kind::Own || matches!(s.kind, Kind::Host { .. })) && s.kind.covers(&notebook) => {
                self.summoned(s.id(), notebook, sheet, viewport)
            }
            Msg::Shot if s.kind == Kind::Own => (self.emit)(Event::ScreenshotRequest { device: s.id() }),
            Msg::LatexRequest { id, png } if s.kind == Kind::Own => (self.emit)(Event::LatexRequest { device: s.id(), id, png }),
            Msg::LatexResult { id, latex, engine, error } if s.kind == Kind::Own => (self.emit)(Event::LatexResult { device: s.id(), id, latex, engine, error }),
            Msg::ShotData { image } if s.kind == Kind::Own => (self.emit)(Event::Screenshot { device: s.id(), image }),
            Msg::Live(bytes) => {
                if let Ok(live) = proto::decode::<Live>(&bytes) {
                    self.on_live(s, live);
                }
            }
            _ => {}
        }
    }

    fn on_announce(&self, s: &Arc<Session>, state: NbState, want_reply: bool) {
        let nb = state.id.clone();
        if !s.kind.covers(&nb) {
            return;
        }
        if self.lib.is_trashed(&nb) {
            return; // trashed here: never brought back by sync
        }
        let theirs: HashMap<DocKey, Vec<u8>> = std::iter::once((DocKey::Index, state.index.clone())).chain(state.sheets.iter().map(|(k, v)| (DocKey::Sheet(k.clone()), v.clone()))).collect();
        {
            let mut known = s.their.lock().expect("their");
            for (d, v) in &theirs {
                known.insert((nb.clone(), d.clone()), v.clone());
            }
        }
        if s.kind == Kind::Own {
            s.heard.lock().expect("heard").insert(nb.clone(), state.clone());
        }
        let mine = self.my_state(&nb);
        self.note_sync(s, &nb, &mine);
        if self.may_send(&s.kind) {
            self.send_missing(s, &mine, &theirs);
        }
        if want_reply && Self::may_receive(&s.kind) {
            let they_have_more = lacks(&mine.index, &state.index) || state.sheets.iter().any(|(sid, vv)| lacks(mine.sheets.iter().find(|(m, _)| m == sid).map(|(_, v)| v.as_slice()).unwrap_or(&[]), vv));
            if they_have_more {
                s.send(Msg::Announce { state: mine.clone(), want_reply: false });
            }
        }
        if !mine.index.is_empty() {
            self.want_missing_blobs(s, &nb);
        }
        // A summons waiting for this guest to have the notebook: right after its updates.
        self.pay_summon(s);
    }

    fn on_updates(&self, s: &Arc<Session>, nb: String, doc: DocKey, data: Vec<u8>) {
        if !s.kind.covers(&nb) || !Self::may_receive(&s.kind) {
            return; // e.g. a read-only guest: never applied
        }
        if self.lib.is_trashed(&nb) {
            return;
        }
        let changed = match &doc {
            DocKey::Index => self.lib.merge_notebook(&nb, &data),
            DocKey::Sheet(sid) => self.lib.merge_sheet(&nb, sid, &data),
        };
        if matches!(changed, Ok(true)) && s.kind == Kind::Own {
            let mine = self.my_state(&nb);
            self.note_sync(s, &nb, &mine);
        }
        match changed {
            Ok(true) => {
                // Keep our own stamp bookkeeping from re-announcing this as a local change
                // to its sender only; other peers must hear about it (relay).
                self.last_sync.lock().expect("sync").insert(nb.clone(), now_secs());
                let (index, sheets) = match &doc {
                    DocKey::Index => (true, Vec::new()),
                    DocKey::Sheet(sid) => (false, vec![sid.clone()]),
                };
                (self.emit)(Event::RemoteChanged { notebook: nb.clone(), index, sheets });
                self.mark_dirty(&nb);
                // A summons that came before its page: the page may be here now.
                self.release_held(&nb);
                match &doc {
                    DocKey::Index => self.want_missing_blobs(s, &nb),
                    // A sheet that changed may carry new images.
                    DocKey::Sheet(sid) => {
                        if let Ok(sheet) = self.lib.load_sheet(&nb, sid) {
                            self.want_blobs(s, sheet.blobs().into_iter());
                        }
                    }
                }
            }
            Ok(false) => {}
            Err(e) => {
                (self.emit)(Event::SyncError { message: format!("{nb}: {e}") });
                self.ask_again(s, &nb);
                return;
            }
        }
        s.unstored.store(0, Ordering::SeqCst);
    }

    /// What came from `s` for `nb` couldn't be stored (another program holds the file, the drive
    /// is full). The peer takes it as here, so we tell it our state again after a while: it then
    /// sends what is still missing. The wait doubles while storing keeps failing (to a minute).
    fn ask_again(&self, s: &Arc<Session>, nb: &str) {
        // One ask at a time: pages that fail together wait and count together.
        let state = self.my_state(nb);
        {
            let mut ask = s.ask.lock().expect("ask");
            let waiting = !ask.is_empty();
            ask.insert(nb.to_string(), state);
            if waiting {
                return;
            }
        }
        let n = s.unstored.fetch_add(1, Ordering::SeqCst).min(5);
        let s = s.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs((2u64 << n).min(60))) => {
                    for (_, state) in std::mem::take(&mut *s.ask.lock().expect("ask")) {
                        s.send(Msg::Announce { state, want_reply: true });
                    }
                }
                _ = s.ended.notified() => {}
            }
        });
    }

    fn want_missing_blobs(&self, s: &Arc<Session>, nb: &str) {
        let Ok(notebook) = self.lib.load_notebook(nb) else { return };
        let mut ids = notebook.pdf_blobs();
        ids.extend(self.lib.image_blobs(nb));
        // From own devices also the videos' local copies this device's setting syncs ("Videos
        // abgleichen und sichern"); never from or to guests.
        if s.kind == Kind::Own {
            ids.extend(n0te_core::ytdlp::video_files_to_sync(&notebook, n0te_core::ytdlp::read_sync(self.lib.root())));
        }
        self.want_blobs(s, ids.into_iter());
    }

    /// Asks the peer for every blob of `ids` not here yet (PDFs, images).
    fn want_blobs(&self, s: &Arc<Session>, ids: impl Iterator<Item = String>) {
        for id in ids {
            let have = self.lib.blob_path(&id).map(|p| p.exists()).unwrap_or(true);
            if !have && s.wanted.lock().expect("wanted").insert(id.clone()) {
                s.send(Msg::WantBlob { id });
            }
        }
    }

    fn on_want_blob(&self, s: &Arc<Session>, id: String) {
        // Guests only get blobs of their notebook.
        if let Some(nb) = s.kind.scope() {
            let ok = self.lib.load_notebook(nb).map(|n| n.pdf_blobs().contains(&id)).unwrap_or(false) || self.lib.image_blobs(nb).contains(&id);
            if !ok {
                s.send(Msg::NoBlob { id });
                return;
            }
        }
        // A big one (a video file): from its file, piece by piece.
        if let Ok(path) = self.lib.blob_path(&id)
            && let Ok(m) = std::fs::metadata(&path)
            && m.is_file()
            && m.len() > STREAM_FROM
        {
            Self::stream_blob(s.clone(), id, path, m.len());
            return;
        }
        match self.lib.blob(&id) {
            Ok(data) => Self::send_blob(s, &id, &data),
            // Not here yet: the page came before its picture, which is still on its way (the
            // laptop passing the tablet's paste on to a guest). A "don't have it" now would be
            // believed until something else changed; the blob goes to them when it comes.
            Err(_) if self.owe(s, &id) => {}
            Err(_) => s.send(Msg::NoBlob { id }),
        }
    }

    fn send_blob(s: &Session, id: &str, data: &[u8]) {
        let total = data.len() as u64;
        if data.is_empty() {
            s.send(Msg::BlobChunk { id: id.to_string(), offset: 0, total: 0, data: Vec::new() });
            return;
        }
        for (i, c) in data.chunks(CHUNK).enumerate() {
            Self::send_chunk(s, id, (i * CHUNK) as u64, total, c.to_vec());
        }
    }

    fn send_chunk(s: &Session, id: &str, offset: u64, total: u64, data: Vec<u8>) {
        s.queued.fetch_add(data.len() as u64, Ordering::Relaxed);
        s.send(Msg::BlobChunk { id: id.to_string(), offset, total, data });
    }

    /// Sends a big blob from its file on a thread of its own, a piece at a time, as fast as the
    /// connection takes them (at most [`STREAM_AHEAD`] waiting): a video file never sits in
    /// memory whole. The receiver checks it against its id.
    fn stream_blob(s: Arc<Session>, id: String, path: PathBuf, total: u64) {
        std::thread::spawn(move || {
            use std::io::Read;
            let Ok(mut f) = std::fs::File::open(&path) else {
                s.send(Msg::NoBlob { id });
                return;
            };
            let mut offset = 0u64;
            let mut buf = vec![0u8; CHUNK];
            while offset < total {
                while s.queued.load(Ordering::Relaxed) > STREAM_AHEAD {
                    if s.tx.is_closed() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                let want = ((total - offset) as usize).min(CHUNK);
                if f.read_exact(&mut buf[..want]).is_err() || s.tx.is_closed() {
                    return;
                }
                Self::send_chunk(&s, &id, offset, total, buf[..want].to_vec());
                offset += want as u64;
            }
        });
    }

    /// Notes that `s` waits for blob `id` (not here) and asks the other connected devices that
    /// may have it; those not connected now are asked when they come (their announce). False
    /// when too many blobs are waited for already.
    fn owe(&self, s: &Arc<Session>, id: &str) -> bool {
        {
            let mut owed = self.owed.lock().expect("owed");
            owed.retain(|_, w| {
                w.retain(|x| x.strong_count() > 0);
                !w.is_empty()
            });
            if !owed.contains_key(id) && owed.len() >= MAX_OWED {
                return false;
            }
            let w = owed.entry(id.to_string()).or_default();
            if !w.iter().any(|x| std::ptr::eq(x.as_ptr(), Arc::as_ptr(s))) {
                w.push(Arc::downgrade(s));
            }
        }
        let scope = s.kind.scope();
        let others: Vec<Arc<Session>> = self
            .sessions
            .lock()
            .expect("sessions")
            .values()
            .filter(|o| !Arc::ptr_eq(o, s) && Self::may_receive(&o.kind) && scope.is_none_or(|nb| o.kind.covers(nb)))
            .cloned()
            .collect();
        for o in &others {
            self.want_blobs(o, std::iter::once(id.to_string()));
        }
        true
    }

    /// Blob `id` arrived: to everyone who waits for it here.
    fn pay_owed(&self, id: &str, data: &[u8]) {
        let waiting = self.owed.lock().expect("owed").remove(id).unwrap_or_default();
        for s in waiting.iter().filter_map(std::sync::Weak::upgrade) {
            Self::send_blob(&s, id, data);
        }
    }

    /// No device has blob `id` for us (any more): those waiting for it here hear so, and ask
    /// again on the next change as before.
    fn owed_gone(&self, id: &str) {
        let still = self.sessions.lock().expect("sessions").values().any(|o| o.wanted.lock().expect("wanted").contains(id));
        if still {
            return;
        }
        let waiting = self.owed.lock().expect("owed").remove(id).unwrap_or_default();
        for s in waiting.iter().filter_map(std::sync::Weak::upgrade) {
            s.send(Msg::NoBlob { id: id.to_string() });
        }
    }

    fn on_chunk(&self, s: &Arc<Session>, id: String, offset: u64, total: u64, data: Vec<u8>) {
        if !s.wanted.lock().expect("wanted").contains(&id) {
            return;
        }
        if total > STREAM_FROM {
            self.on_file_chunk(s, id, offset, total, &data);
            return;
        }
        let done = {
            let mut map = s.blobs_in.lock().expect("blobs");
            // Grown as chunks come, not reserved from what the peer claims: a `total` of 2 GB
            // would be an allocation the tablet can't make (an abort, not an error).
            let buf = map.entry(id.clone()).or_insert_with(|| Vec::with_capacity((total as usize).min(4 * CHUNK)));
            if offset as usize != buf.len() {
                map.remove(&id);
                s.wanted.lock().expect("wanted").remove(&id);
                drop(map);
                self.owed_gone(&id);
                return;
            }
            buf.extend_from_slice(&data);
            if buf.len() as u64 >= total { map.remove(&id) } else { None }
        };
        if let Some(bytes) = done {
            s.wanted.lock().expect("wanted").remove(&id);
            if n0te_core::store::blob_id(&bytes) == id {
                if self.lib.put_blob(&bytes).is_ok() {
                    self.pay_owed(&id, &bytes);
                    (self.emit)(Event::BlobArrived { id });
                }
            } else {
                (self.emit)(Event::SyncError { message: format!("Datei {id} kam beschädigt an") });
                self.owed_gone(&id);
            }
        }
    }

    /// A piece of a big blob: into its file in the blob folder, hashed as it comes; once whole
    /// and matching its id, it becomes the blob (a rename, no copy).
    fn on_file_chunk(&self, s: &Arc<Session>, id: String, offset: u64, total: u64, data: &[u8]) {
        use std::io::Write;
        let fail = |why: Option<String>| {
            s.files_in.lock().expect("files").remove(&id);
            s.wanted.lock().expect("wanted").remove(&id);
            if let Some(m) = why {
                (self.emit)(Event::SyncError { message: m });
            }
            self.owed_gone(&id);
        };
        if total > STREAM_MAX {
            fail(Some(format!("Datei {id} ist zu groß ({} GB)", total >> 30)));
            return;
        }
        let Ok(target) = self.lib.blob_path(&id) else { return fail(None) };
        let done = {
            let mut map = s.files_in.lock().expect("files");
            if offset == 0 && !map.contains_key(&id) {
                let tmp = target.with_file_name(format!(".in-{id}-{}", n0te_core::ids::new_id(0)));
                if let Some(dir) = tmp.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                match std::fs::File::create(&tmp) {
                    Ok(file) => {
                        map.insert(id.clone(), FileIn { file, hasher: blake3::Hasher::new(), len: 0, tmp });
                    }
                    Err(e) => {
                        drop(map);
                        return fail(Some(format!("Datei {id}: {e}")));
                    }
                }
            }
            let ok = match map.get_mut(&id) {
                Some(f) if f.len == offset => {
                    f.hasher.update(data);
                    f.len += data.len() as u64;
                    f.file.write_all(data).is_ok()
                }
                _ => false,
            };
            if !ok {
                drop(map);
                return fail(None);
            }
            if map.get(&id).is_some_and(|f| f.len >= total) { map.remove(&id) } else { None }
        };
        let Some(f) = done else { return };
        s.wanted.lock().expect("wanted").remove(&id);
        let _ = f.file.sync_all();
        if f.hasher.finalize().to_hex().as_str() != id {
            (self.emit)(Event::SyncError { message: format!("Datei {id} kam beschädigt an") });
            self.owed_gone(&id);
            return;
        }
        if std::fs::rename(&f.tmp, &target).is_ok() {
            // Whoever waits for it here gets it from the file too.
            let waiting = self.owed.lock().expect("owed").remove(&id).unwrap_or_default();
            for w in waiting.iter().filter_map(std::sync::Weak::upgrade) {
                Self::stream_blob(w, id.clone(), target.clone(), total);
            }
            (self.emit)(Event::BlobArrived { id });
        }
    }

    // --- leading guests' views ([`Engine::set_lead`]) -----------------------------------------

    /// Who leads guest `guest` in `nb`: None (nobody), Some(None) this device, Some(Some(id))
    /// an own device. A lead of that guest goes before one of all guests.
    fn leader_of(&self, nb: &str, guest: &str) -> Option<Option<EndpointId>> {
        let leads = self.leads.lock().expect("leads");
        let m = leads.get(nb)?;
        m.get(&Some(guest.to_string())).or_else(|| m.get(&None)).copied()
    }

    /// The leads this device started: (notebook, guest or None for all).
    fn my_leads(&self) -> Vec<(String, Option<String>)> {
        let leads = self.leads.lock().expect("leads");
        leads.iter().flat_map(|(nb, m)| m.iter().filter(|(_, l)| l.is_none()).map(|(g, _)| (nb.clone(), g.clone()))).collect()
    }

    /// Starts or ends a lead (`leader` None: this device; ending only ends that leader's) and
    /// tells the guests connected here whose state changed.
    fn lead(&self, nb: &str, guest: Option<&str>, on: bool, leader: Option<EndpointId>) {
        let guests: Vec<Arc<Session>> = self.sessions_for(nb).into_iter().filter(|s| matches!(s.kind, Kind::Guest { .. })).collect();
        let before: Vec<Option<Option<EndpointId>>> = guests.iter().map(|s| self.leader_of(nb, &s.id())).collect();
        {
            let mut leads = self.leads.lock().expect("leads");
            let m = leads.entry(nb.to_string()).or_default();
            let key = guest.map(str::to_string);
            if on {
                m.insert(key, leader);
            } else if m.get(&key) == Some(&leader) {
                m.remove(&key);
            }
            if m.is_empty() {
                leads.remove(nb);
            }
        }
        for (s, was) in guests.iter().zip(before) {
            self.tell_lead(s, nb, was);
        }
    }

    /// Guest session `s` in `nb`, led by `was` until now: told when it starts or stops being
    /// led; a new leader's view goes to it at once. Let go while we don't share our view, our
    /// frame goes from its screen.
    fn tell_lead(&self, s: &Session, nb: &str, was: Option<Option<EndpointId>>) {
        let now = self.leader_of(nb, &s.id());
        if now.is_some() != was.is_some() {
            s.send(Msg::Live(proto::encode(&Live::Lead { notebook: nb.to_string(), guest: None, on: now.is_some() })));
        }
        match now {
            Some(l) if now != was => {
                if let Some(p) = self.presence.lock().expect("presence").get(&(l, nb.to_string())).cloned() {
                    s.send(Msg::Live(p));
                }
            }
            None if was.is_some() && !self.share_view.load(Ordering::Relaxed) => {
                s.send(Msg::Live(proto::encode(&Live::Presence { notebook: nb.to_string(), sheet: None, viewport: [0.0; 4], zoom: 1.0, laser: None })));
            }
            _ => {}
        }
    }

    /// Own device `peer` went: what it led here ends.
    fn drop_leads_of(&self, peer: EndpointId) {
        let theirs: Vec<(String, Option<String>)> = {
            let leads = self.leads.lock().expect("leads");
            leads.iter().flat_map(|(nb, m)| m.iter().filter(|(_, l)| **l == Some(peer)).map(|(g, _)| (nb.clone(), g.clone()))).collect()
        };
        for (nb, g) in theirs {
            self.lead(&nb, g.as_deref(), false, Some(peer));
        }
        self.presence.lock().expect("presence").retain(|(d, _), _| *d != Some(peer));
    }

    /// An own device's view (`live`, a presence in `nb`): kept, and passed on to the guests it
    /// leads here, as ours (they follow their owner).
    fn pass_presence(&self, peer: EndpointId, nb: &str, live: &Live) {
        let bytes = proto::encode(live);
        self.presence.lock().expect("presence").insert((Some(peer), nb.to_string()), bytes);
        if self.leads.lock().expect("leads").get(nb).is_some_and(|m| m.values().any(|l| *l == Some(peer))) {
            self.send_live_if(nb, |s| matches!(s.kind, Kind::Guest { .. }) && self.leader_of(nb, &s.id()) == Some(Some(peer)), live.clone());
        }
    }

    /// Live to the sessions with `nb` that `to` picks (by the whole session, not only its kind,
    /// unlike [`Inner::send_live_to`]): as a datagram, or as a message when it doesn't fit.
    fn send_live_if(&self, nb: &str, to: impl Fn(&Session) -> bool, live: Live) {
        let bytes = proto::encode(&live);
        for s in self.sessions_for(nb).into_iter().filter(|s| to(s)) {
            let fits = s.conn.max_datagram_size().is_some_and(|m| bytes.len() <= m);
            if !fits || s.conn.send_datagram(Bytes::from(bytes.clone())).is_err() {
                s.send(Msg::Live(bytes.clone()));
            }
        }
    }

    /// As a guest: the owner (`s`) leads our view in `notebook`, or let go.
    fn on_led(&self, s: &Session, notebook: String, on: bool) {
        let changed = {
            let mut led = self.led.lock().expect("led");
            if on { led.insert(notebook.clone()) } else { led.remove(&notebook) }
        };
        if changed {
            (self.emit)(Event::Led { device: s.id(), notebook, on });
        }
    }

    // --- live ------------------------------------------------------------------------------

    fn send_live(&self, nb: &str, except: Option<EndpointId>, live: Live) {
        self.send_live_to(nb, except, |_| true, live);
    }

    /// Live to the sessions with `nb` whose kind `to` accepts (but not `except`): as a datagram,
    /// or as a message when it doesn't fit.
    fn send_live_to(&self, nb: &str, except: Option<EndpointId>, to: impl Fn(&Kind) -> bool, live: Live) {
        let bytes = proto::encode(&live);
        for s in self.sessions_for(nb) {
            if Some(s.peer) == except || !to(&s.kind) {
                continue;
            }
            let fits = s.conn.max_datagram_size().is_some_and(|m| bytes.len() <= m);
            if !fits || s.conn.send_datagram(Bytes::from(bytes.clone())).is_err() {
                s.send(Msg::Live(bytes.clone()));
            }
        }
    }

    /// Live to the sessions with `nb` whose kind `to` accepts (but not `except`), always as a
    /// message on the stream (it must arrive; datagrams may be lost).
    fn send_message_to(&self, nb: &str, except: Option<EndpointId>, to: impl Fn(&Kind) -> bool, live: Live) {
        let bytes = proto::encode(&live);
        for s in self.sessions_for(nb) {
            if Some(s.peer) != except && to(&s.kind) {
                s.send(Msg::Live(bytes.clone()));
            }
        }
    }

    fn on_live(&self, s: &Arc<Session>, live: Live) {
        // A guest's view and live strokes also go to our own devices (the tablet sees the
        // laptop's guests), marked with the guest's id.
        if let Kind::Guest { .. } = &s.kind {
            let nb = match &live {
                Live::Presence { notebook, .. } | Live::Stroke { notebook, .. } | Live::Cancel { notebook, .. } => Some(notebook),
                Live::Erase { notebook, .. } if Self::may_receive(&s.kind) => Some(notebook),
                _ => None,
            };
            if let Some(nb) = nb.filter(|nb| s.kind.covers(nb)).cloned() {
                self.send_live_to(&nb, None, |k| *k == Kind::Own, Live::Relay { guest: s.id(), live: proto::encode(&live) });
            }
        }
        // An own device's view also goes to the guests it leads here.
        if let (Kind::Own, Live::Presence { notebook, .. }) = (&s.kind, &live) {
            self.pass_presence(s.peer, notebook, &live);
        }
        match live {
            Live::Guests { guests, waiting } if s.kind == Kind::Own => self.on_remote_guests(s.peer, guests, waiting),
            Live::Names { device, person } => self.on_names(s, device, person),
            // Only a guest of that device, and only what a guest may send.
            Live::Relay { guest, live } if s.kind == Kind::Own && self.remote.lock().expect("remote").get(&s.peer).is_some_and(|(g, _)| g.iter().any(|x| x.device == guest)) => {
                match proto::decode::<Live>(&live) {
                    Ok(Live::Presence { notebook, sheet, viewport, zoom, laser }) => (self.emit)(Event::Presence { device: guest, notebook, sheet, viewport, zoom, laser }),
                    Ok(Live::Stroke { notebook, sheet, stroke, seq, brush, samples, done }) => (self.emit)(Event::LiveStroke { device: guest, notebook, sheet, stroke, seq, brush, samples, done }),
                    Ok(Live::Cancel { notebook, sheet, stroke }) => (self.emit)(Event::LiveCancel { device: guest, notebook, sheet, stroke }),
                    Ok(Live::Erase { notebook, sheet, ids, dabs }) => (self.emit)(Event::LiveErase { device: guest, notebook, sheet, ids, dabs }),
                    Ok(Live::WebInput { notebook, id, input }) => self.on_relayed_web_input(s, guest, notebook, id, input),
                    Ok(Live::WebMark { notebook, id, mark }) => self.on_relayed_web_mark(s, guest, notebook, id, mark),
                    _ => {}
                }
            }
            // "Show this page beside yours": only from an own device.
            Live::OpenBeside { notebook, sheet } if s.kind == Kind::Own => (self.emit)(Event::OpenBeside { device: s.id(), notebook, sheet }),
            Live::GuestAct { device, act } if s.kind == Kind::Own => {
                if let Ok(id) = parse_id(&device) {
                    match act {
                        GuestAct::Admit => _ = self.admit_here(id, true),
                        GuestAct::Deny => _ = self.admit_here(id, false),
                        GuestAct::Remove => _ = self.remove_guest_here(id),
                    }
                }
            }
            // "Follow me": an own device leads our guests with its view; the owner leads ours (we
            // are its guest). Never from a guest: it can't lead the owner or other guests.
            Live::Lead { notebook, guest, on } if s.kind == Kind::Own => self.lead(&notebook, guest.as_deref(), on, Some(s.peer)),
            Live::Lead { notebook, on, .. } if matches!(s.kind, Kind::Host { .. }) && s.kind.covers(&notebook) => self.on_led(s, notebook, on),
            Live::Presence { notebook, sheet, viewport, zoom, laser } if s.kind.covers(&notebook) => {
                (self.emit)(Event::Presence { device: s.id(), notebook, sheet, viewport, zoom, laser });
            }
            Live::Stroke { notebook, sheet, stroke, seq, brush, samples, done } if s.kind.covers(&notebook) => {
                (self.emit)(Event::LiveStroke { device: s.id(), notebook, sheet, stroke, seq, brush, samples, done });
            }
            Live::Cancel { notebook, sheet, stroke } if s.kind.covers(&notebook) => {
                (self.emit)(Event::LiveCancel { device: s.id(), notebook, sheet, stroke });
            }
            // A picture for the clipboard here, from an own device only.
            Live::Clip { png } if s.kind == Kind::Own && png.len() <= MAX_CLIP => (self.emit)(Event::Clip { device: s.id(), name: s.name(), png }),
            // Erasing changes the notebook: only from those who may write it.
            Live::Erase { notebook, sheet, ids, dabs } if s.kind.covers(&notebook) && Self::may_receive(&s.kind) => {
                (self.emit)(Event::LiveErase { device: s.id(), notebook, sheet, ids, dabs });
            }
            // Pointing changes nothing: everyone in the notebook may, guests too. The owner passes
            // it on: an own device's pointer to its guests, a guest's to its own devices and the
            // other guests (never own to own, so nothing goes round in circles).
            // An own device's summons for its guests: passed on to the guests connected here, as
            // the summons they know (also older ones).
            Live::Cloud { data } if s.kind == Kind::Own => {
                if let Some(c) = self.cloud.get()
                    && let Err(e) = c.receive_share(&s.name(), &data)
                {
                    (self.emit)(Event::SyncError { message: format!("Cloud-Konto von {}: {e}", s.name()) });
                }
            }
            Live::Summon { notebook, sheet, viewport, guest } if s.kind == Kind::Own => {
                let only = guest.as_deref().and_then(|g| parse_id(g).ok());
                for g in self.sessions_for(&notebook) {
                    let to = match only {
                        Some(d) => g.peer == d && matches!(g.kind, Kind::Guest { .. }),
                        None => g.present(),
                    };
                    if to {
                        self.summon_session(&g, &notebook, &sheet, viewport);
                    }
                }
            }
            Live::Laser { notebook, sheet, who, samples, down, guest } if s.kind.covers(&notebook) && samples.len() <= 240 => {
                let guest = guest || matches!(s.kind, Kind::Guest { .. });
                // A guest points only for itself (its look is kept by that name).
                let who = if matches!(s.kind, Kind::Guest { .. }) { s.id() } else { who };
                let on = Live::Laser { notebook: notebook.clone(), sheet: sheet.clone(), who: who.clone(), samples: samples.clone(), down, guest };
                match s.kind {
                    Kind::Own => self.send_live_to(&notebook, Some(s.peer), |k| matches!(k, Kind::Guest { .. }), on),
                    Kind::Guest { .. } => self.send_live_to(&notebook, Some(s.peer), |_| true, on),
                    Kind::Host { .. } => {}
                }
                (self.emit)(Event::Laser { device: s.id(), notebook, sheet, who, samples, down, guest });
            }
            // A pointer's look goes the laser's way, as a message. A guest speaks only for itself.
            Live::LaserLook { notebook, who, colour, size, trail } if s.kind.covers(&notebook) => {
                let who = if matches!(s.kind, Kind::Guest { .. }) { s.id() } else { who };
                let on = Live::LaserLook { notebook: notebook.clone(), who: who.clone(), colour, size, trail };
                match s.kind {
                    Kind::Own => self.send_message_to(&notebook, Some(s.peer), |k| matches!(k, Kind::Guest { .. }), on),
                    Kind::Guest { .. } => self.send_message_to(&notebook, Some(s.peer), |_| true, on),
                    Kind::Host { .. } => {}
                }
                (self.emit)(Event::LaserLook { device: s.id(), notebook, who, colour, size, trail });
            }
            // A shared browser page (engine/web.rs): announced by an own device or the owner (never
            // a guest), watched by guests and own devices, used by guests with write rights.
            Live::WebShare { notebook, id, on, url, title, w, h, by } if s.kind.covers(&notebook) && !matches!(s.kind, Kind::Guest { .. }) => {
                self.on_web_share(s, notebook, id, on, n0te_core::webshare::Page { url, title, w, h }, by)
            }
            Live::WebWatch { notebook, id, on } if s.kind.covers(&notebook) && !matches!(s.kind, Kind::Host { .. }) => self.on_web_watch(s, notebook, id, on),
            Live::WebInput { notebook, id, input } if s.kind.covers(&notebook) => self.on_web_input(s, notebook, id, input),
            Live::Attend { notebook, open } => self.on_attend(s, notebook, open),
            // (Any frame counts as heard; a beat also says the peer beats.)
            Live::Beat => s.beats.store(true, Ordering::SeqCst),
            Live::Household { devices } if matches!(s.kind, Kind::Guest { .. }) => self.on_household(s, devices),
            Live::WebState { notebook, id, typing, field, typist } if s.kind.covers(&notebook) && !matches!(s.kind, Kind::Guest { .. }) => self.on_web_state(s, notebook, id, typing, field, typist),
            Live::WebTake { notebook, id, tiles } if s.kind.covers(&notebook) && matches!(s.kind, Kind::Guest { .. }) => self.on_web_take(s, notebook, id, tiles),
            Live::WebMark { notebook, id, mark } if s.kind.covers(&notebook) => self.on_web_mark(s, notebook, id, mark),
            // The browser's lists, from own devices only (pkg2 T).
            Live::Browser { data } if s.kind == Kind::Own => self.on_browser(s, &data),
            // pkg G: own devices working together, from own devices only.
            live @ (Live::Now { .. } | Live::Settings { .. } | Live::Knock | Live::Rename { .. } | Live::OpenAt { .. } | Live::Copied { .. } | Live::Together { .. }) if s.kind == Kind::Own => self.on_together(s, live),
            // pkg F3: the person's friends, between own devices only.
            Live::Friends { data } if s.kind == Kind::Own => self.on_friends(s, data),
            // pkg2 V: watching a video together goes the laser look's way (guests only with write
            // rights; a few a second at most from anyone).
            Live::Watch { watch } if s.kind.covers(&watch.notebook) && Self::may_receive(&s.kind) && watch_allowed(&s.id()) => {
                let watch = watch.clamped();
                let guest = matches!(s.kind, Kind::Guest { .. });
                let nb = watch.notebook.clone();
                let on = Live::Watch { watch: watch.clone() };
                match s.kind {
                    Kind::Own => self.send_message_to(&nb, Some(s.peer), |k| matches!(k, Kind::Guest { .. }), on),
                    Kind::Guest { .. } => self.send_message_to(&nb, Some(s.peer), |_| true, on),
                    Kind::Host { .. } => {}
                }
                (self.emit)(Event::Watch { device: s.id(), guest, watch });
            }
            _ => {}
        }
    }
}

/// pkg2 V: at most `WATCH_PER_S` "Gemeinsam schauen" messages a second from one session (the
/// rest is dropped).
fn watch_allowed(who: &str) -> bool {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Instant;
    static SEEN: Mutex<Option<HashMap<String, (Instant, u32)>>> = Mutex::new(None);
    let mut g = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    if map.len() > 1024 {
        map.clear();
    }
    let now = Instant::now();
    let e = map.entry(who.to_string()).or_insert((now, 0));
    if now.duration_since(e.0).as_secs_f32() >= 1.0 {
        *e = (now, 0);
    }
    e.1 += 1;
    e.1 <= n0te_core::video::player::WATCH_PER_S
}
