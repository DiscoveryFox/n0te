//! Sync for the Android app: [`SyncEngine`] wraps `n0te_sync::Engine` (pairing, own-device
//! sync, guests, live presence/strokes, history) and reports to a [`SyncListener`].
//! Open notebooks and sheets pick up remote changes with `refresh()`.

use std::sync::{Arc, Mutex};

use n0te_sync::{Engine, EngineOptions, Event, LiveBrush, Role};

use crate::{FfiBrush, N0teError, NoteLibrary, NotebookHandle, R, SheetHandle, lock};

impl From<n0te_sync::Error> for N0teError {
    fn from(e: n0te_sync::Error) -> Self {
        N0teError::Failed { msg: e.to_string() }
    }
}

/// At the app's start, before the library or anything else opens a file in `root`: the state of a
/// device fetched from the cloud (its key, pairings, friends, trash …) takes its place. False:
/// there was none.
#[uniffi::export]
pub fn device_in_place(root: String) -> R<bool> {
    n0te_sync::put_in_place(std::path::Path::new(&root)).map_err(|e| N0teError::Failed { msg: e.to_string() })
}

/// Receives sync events, on a sync thread (post to the UI thread yourself).
#[uniffi::export(foreign)]
pub trait SyncListener: Send + Sync {
    fn on_event(&self, event: FfiSyncEvent);
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiDevice {
    pub id: String,
    pub name: String,
    pub online: bool,
    /// Unix seconds (0 = not yet).
    pub last_seen: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRole {
    Read,
    ReadWrite,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum FfiSyncEvent {
    /// Another device changed a notebook here: refresh `sheets` (and the outline if `index`).
    RemoteChanged { notebook: String, index: bool, sheets: Vec<String> },
    BlobArrived { id: String },
    DeviceOnline { device: FfiDevice },
    DeviceOffline { id: String },
    Paired { device: FfiDevice },
    /// Viewport x0, y0, x1, y1 in page points; laser point if shown.
    Presence { device: String, notebook: String, sheet: Option<String>, viewport: Vec<f32>, zoom: f32, laser: Option<Vec<f32>> },
    /// Samples (packed LE f32 x, y, pressure, t_ms) of a stroke being drawn elsewhere.
    LiveStroke { device: String, notebook: String, sheet: String, stroke: u64, seq: u32, brush: FfiBrush, samples: Vec<u8>, done: bool },
    /// (Laptop side; the tablet ignores it.)
    LatexRequest { device: String, id: u64 },
    /// The LaTeX for an earlier `request_latex`, which engine read it, or the error.
    LatexResult { device: String, id: u64, latex: String, engine: String, error: Option<String> },
    /// An own device asks for a picture of this app's screen: answer with `send_screenshot`.
    ScreenshotRequest { device: String },
    /// A picture another device sent (JPEG).
    Screenshot { device: String, image: Vec<u8> },
    /// An own device sent a picture (PNG) for the clipboard here ("Senden").
    Clip { device: String, name: String, png: Vec<u8> },
    /// Another device is erasing: strokes it hid, area-eraser dabs as x, y, r triples.
    LiveErase { device: String, notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<f32> },
    /// A laser pointer moving: samples as x, y, t (ms) triples since the last one, `down` false
    /// when it lifts. `who` points (an own device, the owner or a guest), `guest` as a guest.
    Laser { device: String, notebook: String, sheet: String, who: String, samples: Vec<f32>, down: bool, guest: bool },
    /// How `who`'s laser pointer looks: `colour` 0xAARRGGBB (0: automatic, see
    /// `laser_shown_colour`), `size` times the standard, `trail` "dot", "short", "long", "keep".
    LaserLook { device: String, notebook: String, who: String, colour: u32, size: f32, trail: String },
    /// A stroke another device sent live won't be kept (it scribbled something out): drop it.
    LiveCancel { device: String, notebook: String, sheet: String, stroke: u64 },
    OpenRequest { device: String, notebook: String },
    /// An own device asks to show page `sheet` of `notebook` beside what is open (a split).
    OpenBeside { device: String, notebook: String, sheet: String },
    FollowRequest { device: String, on: bool },
    /// Owner side: a guest came into the notebook (opened it) / left it. `quiet`: nothing to
    /// announce (only the lists change: an own device's guests as it connects or goes …).
    GuestJoined { invite: String, notebook: String, name: String, device: String, quiet: bool },
    GuestLeft { invite: String, notebook: String, device: String, quiet: bool },
    /// Who is in our notebooks or what we know of joined ones changed otherwise: ask again.
    GuestsChanged,
    RoleChanged { notebook: String, write: bool },
    AccessRevoked { notebook: String },
    /// Guest side: the connection to the owner of a joined notebook came up / went down.
    HostOnline { notebook: String, online: bool },
    SyncError { message: String },
    /// Owner side: a new guest waits to be let in (`on`), or doesn't any more.
    GuestWaiting { invite: String, notebook: String, name: String, device: String, on: bool },
    /// Guest side, while joining: the owner lets us in by hand.
    JoinWaiting { owner: String },
    /// The owner brings this view to `viewport` (sheet points) on `sheet`.
    Summoned { device: String, notebook: String, sheet: String, viewport: Vec<f32> },
    /// Guest side: the owner leads this view (`on`): follow `device`, the hand can't end it;
    /// or it let go.
    Led { device: String, notebook: String, on: bool },
    /// The cloud's state changed: ask `cloud_command(["status"])` again.
    CloudChanged,
    /// Someone renamed itself (an own device, a guest, an owner): ask for devices and guests again.
    NamesChanged,
    /// A browser page shared in `notebook` (as a guest: by the owner), changed or off (`on`
    /// false). `id` names the share, `w` × `h` the page in page px (input goes in those).
    WebShare { device: String, notebook: String, id: u64, on: bool, url: String, title: String, w: u32, h: u32, by: String },
    /// A picture (JPEG, `w` × `h` px) of the shared page, while `web_watch` is on.
    WebFrame { notebook: String, id: u64, seq: u32, w: u32, h: u32, jpeg: Vec<u8> },
    /// A guest's input for the page this tablet shares (checked and made safe by the engine).
    WebInput { notebook: String, guest: String, input: crate::webshare::FfiWebInput },
    /// The shared page's state (as a guest: the owner's): guests may type, whose tap focused a
    /// field (a device id: this tablet's own keyboard comes up when it is ours), who typed a
    /// moment ago (a name).
    WebState { notebook: String, id: u64, typing: bool, field: String, typist: String },
    /// The changed parts of the next picture of the shared page (while `web_watch` is on):
    /// picture `seq` is picture `base` (`w` × `h` px) with `tiles` painted over it.
    WebTiles { notebook: String, id: u64, seq: u32, base: u32, w: u32, h: u32, tiles: Vec<crate::webshare::FfiWebTile> },
    /// The page this tablet shares: someone watching takes whole pictures only (`on`), or not.
    WebWhole { notebook: String, on: bool },
    /// A guest's mark for the page this tablet shares (checked and made safe by the engine): into
    /// the page (`web_mark_script` with the guest's own number).
    WebMark { notebook: String, guest: String, mark: crate::webmark::FfiWebMark },
    /// The browser's lists changed through an own device (pkg2 T): everything the engine keeps
    /// now (core `websync::Snapshot` JSON); the app merges it into its own (`browser_take`).
    Browser { data: String },
    // pkg2 V
    /// "Gemeinsam schauen": `device` (a guest when `guest`) steers a video of the notebook.
    Watch { device: String, guest: bool, watch: FfiWatch },
    // pkg G: own devices working together.
    /// An own device told what it is doing (core `together::Now` JSON): where it is, its battery.
    Now { device: String, data: String },
    /// The shared settings changed through an own device: hand over this app's again
    /// (`settings_put`) and apply what comes back.
    Settings,
    /// An own device knocks ("Anklopfen"): show a short notice.
    Knock { device: String, name: String },
    /// Own device `by` gave this tablet the name `name`: keep it (the engine uses it already).
    Renamed { device: String, by: String, name: String },
    /// An own device asks to open `notebook` at page `sheet` showing `viewport` (x0, y0, x1, y1
    /// in sheet points; all 0: wherever it opens) at `zoom`.
    OpenAt { device: String, notebook: String, sheet: String, viewport: Vec<f32>, zoom: f32 },
    /// Something copied on an own device: a picture (PNG, may be empty), text (may be empty), the
    /// ink for n0te's paste (points from the box's top left), the box `w` × `h` in points.
    Copied { device: String, name: String, png: Vec<u8>, text: String, ink: Vec<crate::FfiStrokeData>, w: f32, h: f32 },
    /// An own device works together with this one in `notebook` (`on`) or no more: `mode` 0
    /// following each other, 1 this tablet becomes its writing surface, 2 it is this one's.
    Together { device: String, notebook: String, mode: u8, on: bool },
    // pkg F3
    /// Something about friends.
    Friends { news: crate::friends::FriendsNews },
}

/// Whom this device leads in a notebook ([`SyncEngine::set_lead`]).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiLeading {
    /// All guests, also those who come later.
    pub all: bool,
    /// Guests led one by one (ids).
    pub guests: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiGuest {
    pub invite: String,
    pub notebook: String,
    pub name: String,
    /// Its id (presence and live strokes carry it).
    pub device: String,
    pub write: bool,
    /// "" for our guest; else the own device it is the guest of (the laptop's guest, seen
    /// here): let in, removed and summoned through it.
    pub via: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiInvite {
    pub id: String,
    pub notebook: String,
    pub title: String,
    pub role: FfiRole,
    pub expires: u64,
    pub created: u64,
    pub revoked: bool,
    pub link: String,
    pub online: u32,
    /// New guests wait until the owner lets them in.
    pub approve: bool,
    /// Only one device may come in.
    pub single: bool,
    pub pin: Option<String>,
    /// Devices that came in so far.
    pub members: u32,
    /// Devices the owner removed (can be let back).
    pub banned: Vec<FfiBanned>,
    /// "Für eine Person": the first device and that person's own devices only.
    pub person: bool,
    /// The validity picked last (0.53): 0 = never, 1, 7 or 30 days; None: another date.
    pub days: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBanned {
    pub device: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiJoined {
    pub invite: String,
    pub notebook: String,
    pub title: String,
    pub role: FfiRole,
    pub owner: String,
    pub owner_name: String,
    pub online: bool,
    pub revoked: bool,
    /// The owner (or one of its own devices) has it open right now.
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiLastSync {
    pub notebook: String,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSyncStatus {
    pub node_id: String,
    pub devices: Vec<FfiDevice>,
    pub guests: Vec<FfiGuest>,
    /// New guests waiting to be let in.
    pub waiting: Vec<FfiGuest>,
    pub joined: Vec<FfiJoined>,
    pub last_sync: Vec<FfiLastSync>,
    /// Home relay URL (None: reachable only directly / on the LAN).
    pub relay: Option<String>,
    pub direct_addrs: u32,
    /// Android: iroh reads the system's DNS servers (false: public fallback servers).
    pub system_dns: bool,
}

/// How far a notebook got to the other own devices and the cloud (the library's mark).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiNbSync {
    pub notebook: String,
    /// "synced", "syncing", "behind" or "none" (no other device, no cloud).
    pub verdict: String,
    /// Own devices that lack something of it (or have something this one lacks), by name.
    pub behind: Vec<String>,
    /// None without cloud sync; Some(true) when the cloud has all of it.
    pub cloud: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiCheckpoint {
    /// Unix seconds (pass to `restore_as_copy`).
    pub at: u64,
    pub size: u64,
    /// "YYYY-MM-DD HH:MM", local time.
    pub label: String,
}

fn device(d: n0te_sync::DeviceInfo) -> FfiDevice {
    FfiDevice { id: d.id, name: d.name, online: d.online, last_seen: d.last_seen }
}

fn guest(g: n0te_sync::GuestInfo) -> FfiGuest {
    FfiGuest { invite: g.invite, notebook: g.notebook, name: g.name, device: g.device, write: g.role == Role::ReadWrite, via: g.via.unwrap_or_default() }
}

fn role(r: Role) -> FfiRole {
    match r {
        Role::Read => FfiRole::Read,
        Role::ReadWrite => FfiRole::ReadWrite,
    }
}

fn event(e: Event) -> FfiSyncEvent {
    match e {
        Event::RemoteChanged { notebook, index, sheets } => FfiSyncEvent::RemoteChanged { notebook, index, sheets },
        Event::BlobArrived { id } => FfiSyncEvent::BlobArrived { id },
        Event::DeviceOnline { device: d } => FfiSyncEvent::DeviceOnline { device: device(d) },
        Event::DeviceOffline { id } => FfiSyncEvent::DeviceOffline { id },
        Event::Paired { device: d } => FfiSyncEvent::Paired { device: device(d) },
        Event::Presence { device, notebook, sheet, viewport, zoom, laser } => FfiSyncEvent::Presence { device, notebook, sheet, viewport: viewport.to_vec(), zoom, laser: laser.map(|l| l.to_vec()) },
        Event::ScreenshotRequest { device } => FfiSyncEvent::ScreenshotRequest { device },
        Event::LatexRequest { device, id, .. } => FfiSyncEvent::LatexRequest { device, id },
        Event::LatexResult { device, id, latex, engine, error } => FfiSyncEvent::LatexResult { device, id, latex, engine, error },
        Event::Screenshot { device, image } => FfiSyncEvent::Screenshot { device, image },
        Event::Clip { device, name, png } => FfiSyncEvent::Clip { device, name, png },
        Event::LiveErase { device, notebook, sheet, ids, dabs } => FfiSyncEvent::LiveErase { device, notebook, sheet, ids, dabs: dabs.iter().flatten().copied().collect() },
        Event::LiveCancel { device, notebook, sheet, stroke } => FfiSyncEvent::LiveCancel { device, notebook, sheet, stroke },
        Event::Laser { device, notebook, sheet, who, samples, down, guest } => FfiSyncEvent::Laser { device, notebook, sheet, who, samples: samples.iter().flatten().copied().collect(), down, guest },
        Event::LaserLook { device, notebook, who, colour, size, trail } => {
            let l = n0te_core::laser::Pointer::from_wire(colour, size, trail);
            FfiSyncEvent::LaserLook { device, notebook, who, colour: l.colour, size: l.size, trail: l.trail.name().into() }
        }
        Event::LiveStroke { device, notebook, sheet, stroke, seq, brush, samples, done } => FfiSyncEvent::LiveStroke {
            device,
            notebook,
            sheet,
            stroke,
            seq,
            brush: FfiBrush { width: brush.width, thinning: brush.thinning, color: brush.color, kind: brush.kind },
            samples,
            done,
        },
        Event::OpenRequest { device, notebook } => FfiSyncEvent::OpenRequest { device, notebook },
        Event::OpenBeside { device, notebook, sheet } => FfiSyncEvent::OpenBeside { device, notebook, sheet },
        Event::FollowRequest { device, on } => FfiSyncEvent::FollowRequest { device, on },
        Event::GuestJoined { invite, notebook, name, device, quiet } => FfiSyncEvent::GuestJoined { invite, notebook, name, device, quiet },
        Event::GuestLeft { invite, notebook, device, quiet } => FfiSyncEvent::GuestLeft { invite, notebook, device, quiet },
        Event::GuestsChanged => FfiSyncEvent::GuestsChanged,
        Event::RoleChanged { notebook, write } => FfiSyncEvent::RoleChanged { notebook, write },
        Event::AccessRevoked { notebook } => FfiSyncEvent::AccessRevoked { notebook },
        Event::HostOnline { notebook, online } => FfiSyncEvent::HostOnline { notebook, online },
        Event::SyncError { message } => FfiSyncEvent::SyncError { message },
        Event::GuestWaiting { invite, notebook, name, device, on } => FfiSyncEvent::GuestWaiting { invite, notebook, name, device, on },
        Event::JoinWaiting { owner } => FfiSyncEvent::JoinWaiting { owner },
        Event::Summoned { device, notebook, sheet, viewport } => FfiSyncEvent::Summoned { device, notebook, sheet, viewport: viewport.to_vec() },
        Event::Led { device, notebook, on } => FfiSyncEvent::Led { device, notebook, on },
        Event::CloudChanged => FfiSyncEvent::CloudChanged,
        Event::NamesChanged => FfiSyncEvent::NamesChanged,
        Event::WebShare { device, notebook, id, on, url, title, w, h, by } => FfiSyncEvent::WebShare { device, notebook, id, on, url, title, w, h, by },
        Event::WebFrame { notebook, id, seq, w, h, jpeg } => FfiSyncEvent::WebFrame { notebook, id, seq, w, h, jpeg },
        Event::WebInput { notebook, guest, input } => FfiSyncEvent::WebInput { notebook, guest, input: crate::webshare::from_core(input) },
        Event::WebState { notebook, id, typing, field, typist } => FfiSyncEvent::WebState { notebook, id, typing, field, typist },
        Event::WebTiles { notebook, id, seq, base, w, h, tiles } => FfiSyncEvent::WebTiles { notebook, id, seq, base, w, h, tiles: tiles.into_iter().map(|t| crate::webshare::FfiWebTile { x: t.x, y: t.y, w: t.w, h: t.h, jpeg: t.jpeg }).collect() },
        Event::WebWhole { notebook, on } => FfiSyncEvent::WebWhole { notebook, on },
        Event::WebMark { notebook, guest, mark } => FfiSyncEvent::WebMark { notebook, guest, mark: crate::webmark::from_core(mark) },
        Event::Browser { data } => FfiSyncEvent::Browser { data: String::from_utf8_lossy(&data).into_owned() },
        Event::Watch { device, guest, watch } => FfiSyncEvent::Watch { device, guest, watch: watch.into() },
        Event::Now { device, data } => FfiSyncEvent::Now { device, data: String::from_utf8_lossy(&data).into_owned() },
        Event::Settings => FfiSyncEvent::Settings,
        Event::Knock { device, name } => FfiSyncEvent::Knock { device, name },
        Event::Renamed { device, by, name } => FfiSyncEvent::Renamed { device, by, name },
        Event::OpenAt { device, notebook, sheet, viewport, zoom } => FfiSyncEvent::OpenAt { device, notebook, sheet, viewport: viewport.to_vec(), zoom },
        Event::Copied { device, name, copied } => FfiSyncEvent::Copied {
            device,
            name,
            png: copied.png,
            text: copied.text,
            ink: copied.ink.into_iter().map(|s| crate::FfiStrokeData { brush: FfiBrush { width: s.width, thinning: s.thinning, color: s.color, kind: s.kind }, samples: s.samples }).collect(),
            w: copied.w,
            h: copied.h,
        },
        Event::Together { device, notebook, mode, on } => FfiSyncEvent::Together { device, notebook, mode, on },
        Event::Friends { news } => FfiSyncEvent::Friends { news },
    }
}

/// The sync engine for one library (start once per app process).
#[derive(uniffi::Object)]
pub struct SyncEngine {
    /// (An `Arc`: calls about friends go on beside the others, see [`SyncEngine::apart`].)
    engine: Mutex<Option<Arc<Engine>>>,
}

impl SyncEngine {
    fn with<T>(&self, f: impl FnOnce(&Engine) -> R<T>) -> R<T> {
        match lock(&self.engine).as_ref() {
            Some(e) => f(e),
            None => Err(N0teError::Failed { msg: "Sync ist beendet".into() }),
        }
    }
    /// The engine without holding the lock: for what may take long and must not keep the other
    /// calls waiting (friends).
    pub(crate) fn apart(&self) -> R<Arc<Engine>> {
        lock(&self.engine).clone().ok_or_else(|| N0teError::Failed { msg: "Sync ist beendet".into() })
    }
}

#[uniffi::export]
impl SyncEngine {
    /// Starts syncing the library at `library_root` (the same directory as `NoteLibrary`).
    #[uniffi::constructor]
    pub fn start(library_root: String, device_name: String, listener: Arc<dyn SyncListener>) -> R<Arc<Self>> {
        let mut opts = EngineOptions::new(device_name);
        opts.listener = Some(Arc::new(move |e| listener.on_event(event(e))));
        // pkg F3: friends do nothing by themselves until the app says it is in front.
        opts.friends.asleep = true;
        Ok(Arc::new(SyncEngine { engine: Mutex::new(Some(Arc::new(Engine::start(library_root, opts)?))) }))
    }

    pub fn node_id(&self) -> R<String> {
        self.with(|e| Ok(e.node_id()))
    }

    // --- pkg G: own devices working together ---------------------------------------------------

    /// What this tablet is doing now (core `together::Now` JSON), to the own devices.
    pub fn set_now(&self, json: String) -> R<()> {
        self.with(|e| Ok(e.set_now(json.as_bytes())?))
    }
    /// The other own devices' last news (also of those that are off).
    pub fn nows(&self) -> R<Vec<crate::together::FfiNow>> {
        self.with(|e| Ok(e.nows().into_iter().map(|(device, data)| crate::together::FfiNow { device, data: String::from_utf8_lossy(&data).into_owned() }).collect()))
    }
    /// Per own device: how many changed pages it hasn't got yet.
    pub fn waiting(&self) -> R<Vec<crate::together::FfiWaiting>> {
        self.with(|e| Ok(e.waiting().into_iter().map(|(device, count)| crate::together::FfiWaiting { device, count }).collect()))
    }
    /// This app's settings (core `together::Mine` JSON) → what to apply (core `together::Apply` JSON).
    pub fn settings_put(&self, json: String) -> R<String> {
        self.with(|e| Ok(String::from_utf8_lossy(&e.settings_put("android", json.as_bytes())?).into_owned()))
    }
    /// What is the same everywhere now (core `together::Apply` JSON without values).
    pub fn settings_state(&self) -> R<String> {
        self.with(|e| Ok(String::from_utf8_lossy(&e.settings_state()).into_owned()))
    }
    /// "Überall gleich" / "Je Gerät" for a topic ("design", "bars", "pen", "pages", "browser").
    pub fn settings_topic(&self, topic: String, same: bool) -> R<String> {
        self.with(|e| Ok(String::from_utf8_lossy(&e.settings_topic("android", &topic, same)?).into_owned()))
    }
    /// "Gilt für" of one setting: all devices (`all`) or this tablet's own.
    pub fn settings_key(&self, key: String, all: bool) -> R<String> {
        self.with(|e| Ok(String::from_utf8_lossy(&e.settings_key("android", &key, all)).into_owned()))
    }
    /// A switch of "Zusammenarbeit" ("continue_offer", "clip_everywhere").
    pub fn settings_switch(&self, key: String, on: bool) -> R<String> {
        self.with(|e| Ok(String::from_utf8_lossy(&e.settings_switch(&key, on)).into_owned()))
    }
    /// "Anklopfen" at own device `device`.
    pub fn knock(&self, device: String) -> R<()> {
        self.with(|e| Ok(e.knock(&device)?))
    }
    /// Gives own device `device` a new name (there too, now or when it connects).
    pub fn rename_device(&self, device: String, name: String) -> R<()> {
        self.with(|e| Ok(e.rename_device(&device, &name)?))
    }
    /// "Dort öffnen": `device` opens `notebook` at `sheet` showing `viewport` (sheet points).
    pub fn open_at(&self, device: String, notebook: String, sheet: String, viewport: Vec<f32>, zoom: f32) -> R<()> {
        let v = [0, 1, 2, 3].map(|i| viewport.get(i).copied().unwrap_or(0.0));
        self.with(|e| Ok(e.open_at(&device, &notebook, &sheet, v, zoom)?))
    }
    /// Something copied here, to every own device connected; how many got it.
    pub fn send_copied(&self, png: Vec<u8>, text: String, ink: Vec<crate::FfiStrokeData>, w: f32, h: f32) -> R<u32> {
        let ink = ink.into_iter().map(|s| n0te_core::together::ClipStroke { width: s.brush.width, thinning: s.brush.thinning, color: s.brush.color, kind: s.brush.kind, samples: s.samples }).collect();
        let c = n0te_core::together::Copied { png, text, ink, w, h };
        self.with(|e| Ok(e.send_copied(&c)? as u32))
    }
    /// Two views of `notebook` working together with `device` (`on`) or no more (`mode` 0, 1, 2).
    pub fn set_together(&self, device: String, notebook: String, mode: u8, on: bool) -> R<()> {
        self.with(|e| Ok(e.set_together(&device, &notebook, mode, on)?))
    }
    /// One-time code (15 min) for pairing another own device.
    pub fn pair_code(&self) -> R<String> {
        self.with(|e| Ok(e.pair_code()?))
    }
    /// Pairs with the device that made `code` (e.g. pasted from the laptop).
    pub fn accept_pair(&self, code: String) -> R<FfiDevice> {
        self.with(|e| Ok(device(e.accept_pair(&code)?)))
    }
    pub fn devices(&self) -> R<Vec<FfiDevice>> {
        self.with(|e| Ok(e.devices().into_iter().map(device).collect()))
    }
    pub fn remove_device(&self, id: String) -> R<()> {
        self.with(|e| Ok(e.remove_device(&id)?))
    }
    pub fn status(&self) -> R<FfiSyncStatus> {
        self.with(|e| {
            let s = e.status();
            Ok(FfiSyncStatus {
                node_id: s.node_id,
                devices: s.devices.into_iter().map(device).collect(),
                guests: s.guests.into_iter().map(guest).collect(),
                waiting: s.waiting.into_iter().map(guest).collect(),
                joined: s.joined.into_iter().map(joined).collect(),
                last_sync: s.last_sync.into_iter().map(|(notebook, at)| FfiLastSync { notebook, at }).collect(),
                relay: s.relay,
                direct_addrs: s.direct_addrs as u32,
                system_dns: crate::android::context_installed(),
            })
        })
    }
    /// Per notebook: synced with every own device (and the cloud), on its way, or not yet.
    pub fn sync_states(&self) -> R<Vec<FfiNbSync>> {
        self.with(|e| Ok(e.sync_states().into_iter().map(|s| FfiNbSync { verdict: s.verdict().to_string(), notebook: s.notebook, behind: s.behind, cloud: s.cloud }).collect()))
    }
    /// A command for the cloud (Google Drive, OneDrive, folders): `["status"]`,
    /// `["connect", "google"]`, `["backup-now", "google-1"]` … Answers JSON (see
    /// `n0te_cloud::Cloud::command`); errors are thrown with their message.
    pub fn cloud_command(&self, args: Vec<String>) -> R<String> {
        self.with(|e| Ok(e.cloud_command(&args)?.to_string()))
    }
    /// Whether the network is metered (mobile data): the cloud waits then if the user said so.
    pub fn set_metered(&self, metered: bool) -> R<()> {
        self.with(|e| {
            e.set_metered(metered);
            Ok(())
        })
    }
    /// The notebooks this app has open now (all of them each time; empty: none). As a guest it
    /// is "in" a joined notebook only while it has it open; merely running syncs in the background.
    pub fn set_open(&self, notebooks: Vec<String>) -> R<()> {
        self.with(|e| {
            e.set_open("app", &notebooks);
            Ok(())
        })
    }
    /// The network changed (Android's ConnectivityManager knows, iroh can't see it there):
    /// connections look for their paths again and redial at once.
    pub fn network_change(&self) -> R<()> {
        self.with(|e| {
            e.network_change();
            Ok(())
        })
    }
    /// Call after saving a notebook (the engine also notices within a second).
    pub fn notify_local_change(&self, notebook: String) -> R<()> {
        self.with(|e| {
            e.notify_local_change(&notebook);
            Ok(())
        })
    }
    /// Where this device looks (viewport x0, y0, x1, y1 in page points) and its laser point.
    pub fn send_presence(&self, notebook: String, sheet: Option<String>, viewport: Vec<f32>, zoom: f32, laser: Option<Vec<f32>>) -> R<()> {
        self.with(|e| {
            let v = [0, 1, 2, 3].map(|i| viewport.get(i).copied().unwrap_or(0.0));
            let l = laser.filter(|l| l.len() >= 2).map(|l| [l[0], l[1]]);
            e.send_presence(&notebook, sheet.as_deref(), v, zoom, l);
            Ok(())
        })
    }
    /// Handwriting (PNG) to LaTeX, read on the laptop: the answer arrives as `LatexResult`.
    pub fn request_latex(&self, device: String, id: u64, png: Vec<u8>) -> R<()> {
        self.with(|e| Ok(e.request_latex(&device, id, &png)?))
    }
    /// Puts a picture (PNG) on an own device's clipboard ("Senden" on a selection).
    pub fn send_clip(&self, device: String, png: Vec<u8>) -> R<()> {
        self.with(|e| Ok(e.send_clip(&device, &png)?))
    }
    /// Answers a screenshot request from an own device (JPEG of this app's screen).
    pub fn send_screenshot(&self, device: String, image: Vec<u8>) -> R<()> {
        self.with(|e| Ok(e.send_screenshot(&device, &image)?))
    }
    /// Erasing as it happens: strokes just hidden (stroke eraser) and new area-eraser dabs as
    /// x, y, r triples (sheet points). The stored result follows with the next save.
    pub fn send_live_erase(&self, notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<f32>) -> R<()> {
        self.with(|e| {
            let d: Vec<[f32; 3]> = dabs.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            e.send_live_erase(&notebook, &sheet, &ids, &d);
            Ok(())
        })
    }
    /// A stroke sent live won't be kept (it scribbled something out): the others drop it.
    pub fn send_live_cancel(&self, notebook: String, sheet: String, stroke: u64) -> R<()> {
        self.with(|e| {
            e.send_live_cancel(&notebook, &sheet, stroke);
            Ok(())
        })
    }
    /// The laser pointer on `sheet`: samples as x, y, t (ms) triples since the last call (sheet
    /// points), `down` false once the pen lifts. Guests see it too.
    pub fn send_laser(&self, notebook: String, sheet: String, samples: Vec<f32>, down: bool) -> R<()> {
        self.with(|e| {
            let s: Vec<[f32; 3]> = samples.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            e.send_laser(&notebook, &sheet, &s, down);
            Ok(())
        })
    }
    /// How this device's laser pointer looks to the others: colour (0xAARRGGBB), size (times the
    /// standard), trail ("dot", "short", "long", "keep"). It goes out with the pointer.
    pub fn set_laser_look(&self, colour: u32, size: f32, trail: String) -> R<()> {
        self.with(|e| {
            e.set_laser_look(n0te_core::laser::Pointer::new(colour, size, n0te_core::laser::Trail::named(&trail)));
            Ok(())
        })
    }
    /// New samples of the stroke being drawn (packed LE f32 x, y, pressure, t_ms).
    pub fn send_live_stroke(&self, notebook: String, sheet: String, stroke: u64, seq: u32, brush: FfiBrush, samples: Vec<u8>, done: bool) -> R<()> {
        self.with(|e| {
            e.send_live_stroke(&notebook, &sheet, stroke, seq, LiveBrush { width: brush.width, thinning: brush.thinning, color: brush.color, kind: brush.kind }, &samples, done);
            Ok(())
        })
    }
    /// Shares this tablet's web page in `notebook` with the notebook's guests (`on`; again when
    /// its address, title or size changes) or stops. `w` × `h`: the page view in px.
    pub fn web_share(&self, notebook: String, on: bool, url: String, title: String, w: u32, h: u32) -> R<()> {
        self.with(|e| {
            e.web_share(&notebook, on.then_some(n0te_core::webshare::Page { url, title, w, h }));
            Ok(())
        })
    }
    /// A picture of the shared page (JPEG, `w` × `h` px) for whoever watches; false: dropped.
    pub fn web_frame(&self, notebook: String, w: u32, h: u32, jpeg: Vec<u8>) -> R<bool> {
        self.with(|e| Ok(e.web_frame(&notebook, w, h, jpeg)))
    }
    /// The state of the page this tablet shares in `notebook`, for its viewers: guests may type,
    /// whose tap focused a field (a guest's device id, or ""), who typed a moment ago (a name, or "").
    pub fn web_state(&self, notebook: String, typing: bool, field: String, typist: String) -> R<()> {
        self.with(|e| {
            e.web_state(&notebook, typing, &field, &typist);
            Ok(())
        })
    }
    /// The app's browser lists (core `websync::Snapshot` JSON with its switches): kept by the
    /// engine and sent to own devices (never guests); returns everything kept now (pkg2 T).
    pub fn browser_put(&self, json: String) -> R<String> {
        self.with(|e| Ok(String::from_utf8_lossy(&e.browser_put(json.as_bytes())?).into_owned()))
    }
    /// As a guest: this app shows the page shared in `notebook` (its pictures come), or not.
    pub fn web_watch(&self, notebook: String, on: bool) -> R<()> {
        self.with(|e| {
            e.web_watch(&notebook, on);
            Ok(())
        })
    }
    /// As a guest with write rights: input into the owner's page; false when it can't go.
    pub fn web_input(&self, notebook: String, input: crate::webshare::FfiWebInput) -> R<bool> {
        self.with(|e| Ok(crate::webshare::to_core(input).is_some_and(|i| e.web_input(&notebook, i))))
    }
    /// "Gemeinsam schauen" (pkg2 V): where this device's video is, for everyone in its notebook.
    pub fn send_watch(&self, watch: FfiWatch) -> R<()> {
        self.with(|e| {
            e.send_watch(watch.into());
            Ok(())
        })
    }
    /// As a guest with write rights: a mark on the owner's page; false when it can't go.
    pub fn web_mark(&self, notebook: String, mark: crate::webmark::FfiWebMark) -> R<bool> {
        self.with(|e| Ok(crate::webmark::to_core(mark).is_some_and(|m| e.web_mark(&notebook, m))))
    }
    pub fn request_open(&self, device: String, notebook: String) -> R<()> {
        self.with(|e| Ok(e.request_open(&device, &notebook)?))
    }
    /// Asks an own device to show page `sheet` of `notebook` beside what it shows.
    pub fn request_open_beside(&self, device: String, notebook: String, sheet: String) -> R<()> {
        self.with(|e| Ok(e.request_open_beside(&device, &notebook, &sheet)?))
    }
    pub fn set_follow(&self, device: String, on: bool) -> R<()> {
        self.with(|e| Ok(e.set_follow(&device, on)?))
    }
    /// Guest link for one notebook. `expires`: unix seconds, 0 = never.
    pub fn create_invite(&self, notebook: String, role: FfiRole, expires: u64) -> R<String> {
        self.with(|e| Ok(e.create_invite(&notebook, if role == FfiRole::ReadWrite { Role::ReadWrite } else { Role::Read }, expires)?))
    }
    /// An invite with approval, single use and / or a PIN; `person`: "für eine Person" (the
    /// first device and that person's own devices only) instead of "für alle mit Link".
    #[allow(clippy::too_many_arguments)]
    pub fn create_invite_with(&self, notebook: String, role: FfiRole, expires: u64, approve: bool, single: bool, pin: Option<String>, person: bool) -> R<String> {
        self.with(|e| Ok(e.create_invite_with(&notebook, if role == FfiRole::ReadWrite { Role::ReadWrite } else { Role::Read }, expires, n0te_sync::InviteOptions { approve, single, pin, person })?))
    }
    /// Brings one guest's (`device`) or all guests' views to ours; how many were reached.
    pub fn summon(&self, notebook: String, device: Option<String>, sheet: String, viewport: Vec<f32>) -> R<u32> {
        let v = |i: usize| viewport.get(i).copied().unwrap_or(0.0);
        self.with(|e| Ok(e.summon(&notebook, device.as_deref(), &sheet, [v(0), v(1), v(2), v(3)])? as u32))
    }
    /// Guests follow this view and can't stop it (`on`), or are let go: one (`guest`) or all
    /// of `notebook`'s, also later ones; the laptop's guests through the laptop.
    pub fn set_lead(&self, notebook: String, guest: Option<String>, on: bool) -> R<()> {
        self.with(|e| Ok(e.set_lead(&notebook, guest.as_deref(), on)?))
    }
    /// Whom this device leads in `notebook`.
    pub fn leading(&self, notebook: String) -> FfiLeading {
        self.with(|e| {
            let (all, guests) = e.leading(&notebook);
            Ok(FfiLeading { all, guests })
        })
        .unwrap_or(FfiLeading { all: false, guests: Vec::new() })
    }
    /// Lets a waiting guest in (`yes`) or turns it away.
    pub fn admit(&self, device: String, yes: bool) -> R<()> {
        self.with(|e| Ok(e.admit(&device, yes)?))
    }
    /// Removes one guest device (its invite won't let it back in; the others stay).
    pub fn remove_guest(&self, device: String) -> R<()> {
        self.with(|e| Ok(e.remove_guest(&device)?))
    }
    pub fn allow_again(&self, invite: String, device: String) -> R<()> {
        self.with(|e| Ok(e.allow_again(&invite, &device)?))
    }
    /// Until when an invite works (unix seconds, 0 = never), also for links already sent.
    pub fn set_expiry(&self, invite: String, expires: u64) -> R<()> {
        self.with(|e| Ok(e.set_expiry(&invite, expires)?))
    }
    pub fn set_invite_options(&self, invite: String, approve: bool, single: bool) -> R<()> {
        self.with(|e| Ok(e.set_invite_options(&invite, approve, single)?))
    }
    pub fn set_pin(&self, invite: String, pin: Option<String>) -> R<()> {
        self.with(|e| Ok(e.set_pin(&invite, pin.as_deref())?))
    }
    pub fn list_invites(&self) -> R<Vec<FfiInvite>> {
        self.with(|e| {
            Ok(e.list_invites()
                .into_iter()
                .map(|i| FfiInvite {
                    id: i.id,
                    notebook: i.notebook,
                    title: i.title,
                    role: role(i.role),
                    expires: i.expires,
                    created: i.created,
                    revoked: i.revoked,
                    link: i.link,
                    online: i.online as u32,
                    approve: i.approve,
                    single: i.single,
                    pin: i.pin,
                    members: i.members as u32,
                    banned: i.banned.into_iter().map(|b| FfiBanned { device: b.device, name: b.name }).collect(),
                    person: i.person,
                    days: i.days,
                })
                .collect())
        })
    }
    pub fn revoke(&self, invite: String) -> R<()> {
        self.with(|e| Ok(e.revoke(&invite)?))
    }
    /// Changes an invite's rights; its guests reconnect with them at once.
    pub fn set_role(&self, invite: String, role: FfiRole) -> R<()> {
        self.with(|e| Ok(e.set_role(&invite, if role == FfiRole::ReadWrite { Role::ReadWrite } else { Role::Read })?))
    }
    /// This tablet's name (own devices see it) and the person's (guests, owners, invite links):
    /// at once, connected peers are told. An empty person's name means the device's.
    pub fn set_names(&self, device: String, person: String) -> R<()> {
        self.with(|e| {
            e.set_names(Some(&device), Some(&person));
            Ok(())
        })
    }
    /// A person's name a paired device uses already ("" if none): suggested when asking.
    pub fn person_hint(&self) -> String {
        self.with(|e| Ok(e.person_hint().unwrap_or_default())).unwrap_or_default()
    }
    /// Whether our guests see where we look.
    pub fn set_share_view(&self, on: bool) -> R<()> {
        self.with(|e| {
            e.set_share_view(on);
            Ok(())
        })
    }
    /// Joins a notebook from an invite link; returns its id.
    pub fn join(&self, link: String) -> R<String> {
        self.with(|e| Ok(e.join(&link)?))
    }
    /// Joins with the invite's PIN; with approval it waits until the owner lets us in.
    pub fn join_with(&self, link: String, pin: Option<String>) -> R<String> {
        self.with(|e| Ok(e.join_with(&link, pin.as_deref())?))
    }
    pub fn joined(&self) -> R<Vec<FfiJoined>> {
        self.with(|e| Ok(e.joined().into_iter().map(joined).collect()))
    }
    pub fn leave(&self, invite: String) -> R<()> {
        self.with(|e| Ok(e.leave(&invite)?))
    }
    pub fn history(&self, notebook: String) -> R<Vec<FfiCheckpoint>> {
        self.with(|e| Ok(e.history(&notebook).into_iter().map(|c| FfiCheckpoint { at: c.at, size: c.size, label: n0te_sync::history::local_time(c.at) }).collect()))
    }
    /// Restores a checkpoint as a new notebook; returns its id.
    pub fn restore_as_copy(&self, notebook: String, at: u64) -> R<String> {
        self.with(|e| Ok(e.restore_as_copy(&notebook, at)?))
    }
    /// Stops syncing (the object is unusable afterwards).
    pub fn shutdown(&self) {
        // Taken out first: shutting down takes up to a few seconds, and the other calls (from
        // the UI thread) shouldn't wait for it on the lock; they get "Sync ist beendet" at once.
        let engine = lock(&self.engine).take();
        // (A call about friends that is still running ends it when it is done.)
        if let Some(mut e) = engine.and_then(Arc::into_inner) {
            e.shutdown();
        }
    }
}

fn joined(j: n0te_sync::JoinedInfo) -> FfiJoined {
    FfiJoined { invite: j.invite, notebook: j.notebook, title: j.title, role: role(j.role), owner: j.owner, owner_name: j.owner_name, online: j.online, revoked: j.revoked, live: j.live }
}

#[uniffi::export]
impl NotebookHandle {
    /// Merges what other processes / the sync engine saved into this open notebook. Returns
    /// whether anything changed (then re-read the outline).
    pub fn refresh(&self) -> R<bool> {
        Ok(self.lib.inner.refresh_notebook(&lock(&self.nb))?)
    }
}

#[uniffi::export]
impl SheetHandle {
    /// Merges the sheet's file (e.g. strokes from another device) into this open sheet.
    /// Returns whether anything changed (then reload its strokes).
    pub fn refresh(&self) -> R<bool> {
        let id = self.notebook.id();
        Ok(self.notebook.lib.inner.refresh_sheet(&id, &self.sheet_id, &lock(&self.sheet))?)
    }
}

#[uniffi::export]
impl NoteLibrary {
    /// Changes whenever a notebook is saved or merged by anyone on this device (poll it).
    pub fn change_stamp(&self, notebook: String) -> u64 {
        self.inner.change_stamp(&notebook)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FfiBackground, FfiSheetSpec};
    use std::time::{Duration, Instant};

    struct Collect(Mutex<Vec<FfiSyncEvent>>);
    impl SyncListener for Collect {
        fn on_event(&self, event: FfiSyncEvent) {
            lock(&self.0).push(event);
        }
    }

    fn local(root: &str, name: &str, l: Arc<Collect>) -> Arc<SyncEngine> {
        let mut o = EngineOptions::new(name);
        o.local_only = true;
        o.listener = Some(Arc::new(move |e| l.on_event(event(e))));
        Arc::new(SyncEngine { engine: Mutex::new(Some(Arc::new(Engine::start(root, o).unwrap()))) })
    }

    fn wait(what: &str, mut f: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if f() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("timed out: {what}");
    }

    #[test]
    fn pair_sync_and_refresh_through_the_ffi() {
        let tag = n0te_core::ids::new_id(31);
        let ra = std::env::temp_dir().join(format!("n0te-ffi-sync-a-{tag}")).to_string_lossy().into_owned();
        let rb = std::env::temp_dir().join(format!("n0te-ffi-sync-b-{tag}")).to_string_lossy().into_owned();
        let (la, lb) = (Arc::new(Collect(Mutex::new(Vec::new()))), Arc::new(Collect(Mutex::new(Vec::new()))));
        let laptop = local(&ra, "Laptop", la.clone());
        let tablet = local(&rb, "Tablet", lb.clone());
        let dev = tablet.accept_pair(laptop.pair_code().unwrap()).unwrap();
        assert_eq!(dev.name, "Laptop");
        wait("paired event on the laptop", || lock(&la.0).iter().any(|e| matches!(e, FfiSyncEvent::Paired { .. })));

        // The laptop app draws; the tablet's open sheet refreshes into the stroke.
        let lib_a = NoteLibrary::open(ra.clone()).unwrap();
        let nb = lib_a.clone().create_notebook("Mathe".into()).unwrap();
        let ids = nb.add_sheet(None, 0, FfiSheetSpec { width: 595.0, height: 842.0, background: FfiBackground::Grid, spacing: 17.0, pdf_blob: None, pdf_page: 0, gaps: vec![], turns: 0, web_url: None }).unwrap();
        nb.save().unwrap();
        let id = nb.id();
        laptop.notify_local_change(id.clone()).unwrap();
        let lib_b = NoteLibrary::open(rb.clone()).unwrap();
        wait("notebook on the tablet", || lib_b.clone().load_notebook(id.clone()).is_ok());
        let tnb = lib_b.clone().load_notebook(id.clone()).unwrap();
        let tsheet = tnb.clone().open_sheet(ids[1].clone()).unwrap();
        assert!(tsheet.all_strokes().is_empty());
        let sheet = nb.clone().open_sheet(ids[1].clone()).unwrap();
        let samples = crate::pack(&[10.0, 10.0, 0.5, 0.0, 30.0, 12.0, 0.5, 8.0]);
        sheet.add_stroke(FfiBrush { width: 2.0, thinning: 0.5, color: 0xFF111111, kind: 0 }, samples).unwrap();
        sheet.save().unwrap();
        wait("remote change event", || lock(&lb.0).iter().any(|e| matches!(e, FfiSyncEvent::RemoteChanged { sheets, .. } if sheets.contains(&ids[1]))));
        assert!(tsheet.refresh().unwrap());
        assert_eq!(tsheet.all_strokes().len(), 1);
        assert!(lib_b.change_stamp(id.clone()) > 0);
        assert_eq!(laptop.status().unwrap().devices.len(), 1);
        laptop.shutdown();
        assert!(laptop.status().is_err());
    }
}

// pkg2 V
/// "Gemeinsam schauen": where a video of a notebook is (core `video::player::Watch`).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiWatch {
    pub notebook: String,
    pub video: String,
    pub url: String,
    pub title: String,
    pub on: bool,
    pub playing: bool,
    pub t: f64,
    pub rate: f64,
    pub guests_steer: bool,
    pub seq: u64,
}

impl From<n0te_core::video::player::Watch> for FfiWatch {
    fn from(w: n0te_core::video::player::Watch) -> Self {
        FfiWatch { notebook: w.notebook, video: w.video, url: w.url, title: w.title, on: w.on, playing: w.playing, t: w.t, rate: w.rate, guests_steer: w.guests_steer, seq: w.seq }
    }
}

impl From<FfiWatch> for n0te_core::video::player::Watch {
    fn from(w: FfiWatch) -> Self {
        n0te_core::video::player::Watch { notebook: w.notebook, video: w.video, url: w.url, title: w.title, on: w.on, playing: w.playing, t: w.t, rate: w.rate, guests_steer: w.guests_steer, seq: w.seq }
    }
}
