//! n0te sync engine: keeps notebooks the same on all of a person's devices and shares single
//! notebooks with guests — peer to peer over [iroh] (QUIC with hole punching, LAN direct,
//! encrypted relays as fallback; no server of our own).
//!
//! - **Own devices** are paired once with a pair code ([`Engine::pair_code`] /
//!   [`Engine::accept_pair`]) and then trust each other fully: every notebook syncs, both
//!   ways, as soon as they can reach each other ([`proto`] describes the protocol).
//! - **Guests** get a signed invite link for one notebook, read-only or read-write
//!   ([`Engine::create_invite`], [`Engine::join`], [`Engine::revoke`]).
//! - **Live**: presence (viewport, laser pointer), strokes while they are drawn, "open this
//!   notebook" and "follow me" requests ([`Engine::send_presence`] …), delivered as [`Event`]s.
//! - **History**: checkpoints of changed notebooks with thinning and restore-as-copy
//!   ([`history`]).
//!
//! The engine works on the same library directory as the notes app. Every write merges
//! with what is on disk under a lock ([`n0te_core::store::Library::save_notebook`]), and the
//! engine uses its own Loro peer id (`device.sync`), so the app and the engine can write at
//! the same time. The engine itself never edits documents — it only merges — except when
//! restoring a checkpoint as a new notebook.
//!
//! [iroh]: https://www.iroh.computer

pub mod history;
pub mod proto;
pub mod service;

/// Handwriting → LaTeX for the tablet with n0bridge's recognizers (Linux tools).
#[cfg(not(any(windows, target_os = "ios")))]
mod recognize;
/// No recognizer on Windows and iOS (both are n0bridge's, which is Linux only).
#[cfg(any(windows, target_os = "ios"))]
mod recognize {
    pub fn recognize(_png: &[u8]) -> Result<(String, String), String> {
        Err("Handschrift → LaTeX gibt es hier nicht (nur mit n0bridge unter Linux)".into())
    }
}

mod engine;
mod state;

pub use engine::{DeviceInfo, Engine, EngineOptions, FriendsOptions, GuestInfo, InviteInfo, InviteOptions, JoinedInfo, MAX_CLIP, NbSync, Status, WebShared, friends_alone};
pub use state::Banned;
/// At the app's start, before anything opens the library: a device's state fetched from the cloud
/// takes its place.
pub use n0te_cloud::repo::whole::put_in_place;

/// Android: lets iroh read the active network's DNS servers over JNI. Without it iroh falls
/// back to public nameservers, which restricted networks (libraries, eduroam) often block, so
/// the relays could not be found and only the LAN would work.
///
/// # Safety
/// `java_vm` must be the process's `JavaVM*`, `context` a JNI global reference to the
/// application context; both stay valid until the process exits. Call at most once.
#[cfg(target_os = "android")]
pub unsafe fn install_android_context(java_vm: *mut std::ffi::c_void, context: *mut std::ffi::c_void) {
    unsafe { iroh::dns::install_android_jni_context(java_vm, context) }
}
pub use proto::{LiveBrush, Role};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Core(#[from] n0te_core::error::Error),
    #[error("Netzwerk: {0}")]
    Net(String),
    #[error("Protokollfehler: {0}")]
    Protocol(String),
    #[error("{0}")]
    Invalid(String),
    #[error("abgelehnt: {0}")]
    Rejected(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// What happened (delivered to the listener / the events channel, on an engine thread).
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Another device changed a notebook here (reload `sheets`, and the outline if `index`).
    RemoteChanged { notebook: String, index: bool, sheets: Vec<String> },
    /// A blob (PDF) arrived.
    BlobArrived { id: String },
    DeviceOnline { device: DeviceInfo },
    DeviceOffline { id: String },
    /// A new own device was paired (on both sides).
    Paired { device: DeviceInfo },
    Presence { device: String, notebook: String, sheet: Option<String>, viewport: [f32; 4], zoom: f32, laser: Option<[f32; 2]> },
    LiveStroke { device: String, notebook: String, sheet: String, stroke: u64, seq: u32, brush: LiveBrush, samples: Vec<u8>, done: bool },
    /// An own device wants handwriting (PNG) as LaTeX (answer with `send_latex_result`).
    LatexRequest { device: String, id: u64, png: Vec<u8> },
    /// The LaTeX for an earlier `request_latex` (or the error).
    LatexResult { device: String, id: u64, latex: String, engine: String, error: Option<String> },
    /// An own device asks for a picture of this app's screen (answer with `send_screenshot`).
    ScreenshotRequest { device: String },
    /// The picture another device sent (JPEG).
    Screenshot { device: String, image: Vec<u8> },
    /// An own device sent a picture (PNG) for this device's clipboard ([`Engine::send_clip`]).
    Clip { device: String, name: String, png: Vec<u8> },
    /// Another device is erasing: strokes it hid, area-eraser dabs (x, y, radius).
    LiveErase { device: String, notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<[f32; 3]> },
    /// A laser pointer moving (x, y, t ms samples since the last one; `down` false when it
    /// lifts). `device` sent it here, `who` points (an own device, the owner or a guest, passed
    /// on by the owner), `guest` whether it points as a guest.
    Laser { device: String, notebook: String, sheet: String, who: String, samples: Vec<[f32; 3]>, down: bool, guest: bool },
    /// How `who`'s laser pointer looks (sent when it goes down): colour (0xAARRGGBB, 0:
    /// automatic), size (times the standard), trail (core `laser::Trail::code`). As it came:
    /// make it safe with `n0te_core::laser::Pointer::from_wire`.
    LaserLook { device: String, notebook: String, who: String, colour: u32, size: f32, trail: u8 },
    /// A stroke `device` sent live won't be kept (it scribbled something out): drop it.
    LiveCancel { device: String, notebook: String, sheet: String, stroke: u64 },
    /// An own device asks to open a notebook (live session button).
    OpenRequest { device: String, notebook: String },
    /// An own device asks to show page `sheet` of `notebook` beside what is open (a split).
    OpenBeside { device: String, notebook: String, sheet: String },
    /// An own device asks this one to follow (or stop following) its view.
    FollowRequest { device: String, on: bool },
    /// Owner side: a guest came into the notebook (opened it) / left it (closed it, or went).
    /// `device`: the guest's id (its presence and live strokes carry it). `quiet`: nothing to
    /// announce (an own device's guests as it connects or goes, a guest back after a change of
    /// rights): only the lists change.
    GuestJoined { invite: String, notebook: String, name: String, device: String, quiet: bool },
    GuestLeft { invite: String, notebook: String, device: String, quiet: bool },
    /// Who is in our notebooks, or what we know of joined ones (the owner has it open), changed
    /// otherwise (a name, a right): ask for the guests and joined notebooks again.
    GuestsChanged,
    /// Guest side: the owner changed our rights (read ↔ read-write).
    RoleChanged { notebook: String, write: bool },
    /// Guest side: the owner revoked (or let expire) our invite.
    AccessRevoked { notebook: String },
    /// Guest side: the connection to the owner of a joined notebook came up / went down.
    HostOnline { notebook: String, online: bool },
    /// Owner side: a new guest waits to be let in (`on`), or no longer waits (let in,
    /// turned away or gone). Answer with `Engine::admit`.
    GuestWaiting { invite: String, notebook: String, name: String, device: String, on: bool },
    /// Guest side, while joining: the owner has to let us in first.
    JoinWaiting { owner: String },
    /// The owner (or an own device) brings this view to `viewport` on `sheet` (sheet points).
    Summoned { device: String, notebook: String, sheet: String, viewport: [f32; 4] },
    /// Guest side: the owner leads our view in `notebook` (`on`): follow `device`'s presence,
    /// and moving by hand doesn't end it; or it let go (also when the connection went).
    Led { device: String, notebook: String, on: bool },
    SyncError { message: String },
    /// The cloud's state changed (accounts, a backup done, a sign-in finished): ask for it again
    /// with `Engine::cloud_command(["status"])`.
    CloudChanged,
    /// An own device, a guest or the owner of a joined notebook renamed itself: ask for the
    /// devices and guests again.
    NamesChanged,
    /// A browser page shared in `notebook` (by the owner; `device` brought the news), its
    /// address or title changed, or it is no longer shared (`on` false; also when the owner's
    /// connection went). `id` names the share, `w` × `h` the page in page px (input goes in
    /// those), `by` the person sharing. Guests show it ([`Engine::web_watch`] for its pictures).
    WebShare { device: String, notebook: String, id: u64, on: bool, url: String, title: String, w: u32, h: u32, by: String },
    /// A picture (JPEG, `w` × `h` px) of the page shared in `notebook`, while this app watches it.
    WebFrame { notebook: String, id: u64, seq: u32, w: u32, h: u32, jpeg: Vec<u8> },
    /// A guest's input for the page this device shares in `notebook` (checked: a guest with write
    /// rights, this share; made safe for the page's size): put it into the page.
    WebInput { notebook: String, guest: String, input: n0te_core::webshare::WebInput },
    /// The state of the page shared in `notebook` (as a guest: the owner's, see
    /// [`proto::Live::WebState`]): guests may type, whose tap focused a field (a device id), who
    /// typed a moment ago (a name).
    WebState { notebook: String, id: u64, typing: bool, field: String, typist: String },
    /// The changed parts of the next picture of the page shared in `notebook` (while this app
    /// watches it): picture `seq` is picture `base` (`w` × `h` px) with `tiles` painted over it.
    WebTiles { notebook: String, id: u64, seq: u32, base: u32, w: u32, h: u32, tiles: Vec<n0te_core::webshare::Tile> },
    /// The page this device shares in `notebook`: whole pictures only (`on`: someone watching
    /// takes no changed parts, an older guest or an own device passing them on), or changed
    /// parts are fine again.
    WebWhole { notebook: String, on: bool },
    /// A guest's mark for the page this device shares in `notebook` (checked: a guest with write
    /// rights, this share, within its allowance; made safe for the page's size): put it into the
    /// page (`n0te_core::webmark::script`, the guest's own number as `who`).
    WebMark { notebook: String, guest: String, mark: n0te_core::webmark::WebMark },
    /// The browser's lists changed through an own device (pkg2 T): `data` is everything this
    /// engine keeps now (core `websync::Snapshot` JSON); the app merges it into its own lists.
    Browser { data: Vec<u8> },
    // pkg2 V
    /// "Gemeinsam schauen": `device` (a guest when `guest`) steers a video of the notebook
    /// (already made safe: `Watch::clamped`).
    Watch { device: String, guest: bool, watch: n0te_core::video::player::Watch },
    // pkg G: own devices working together.
    /// An own device told what it is doing (core `together::Now` JSON): where it is, its battery.
    Now { device: String, data: Vec<u8> },
    /// The shared settings changed through an own device: hand over the app's own again
    /// ([`Engine::settings_put`]) and apply what comes back.
    Settings,
    /// An own device knocks ("Anklopfen"): show a short notice.
    Knock { device: String, name: String },
    /// Own device `by` gave this device the name `name`: keep it (the engine uses it already).
    Renamed { device: String, by: String, name: String },
    /// An own device asks to open `notebook` at page `sheet` showing `viewport` (sheet points;
    /// all 0: wherever it opens) at `zoom` ("Dort öffnen", "Weitermachen").
    OpenAt { device: String, notebook: String, sheet: String, viewport: [f32; 4], zoom: f32 },
    /// Something copied on an own device: for the clipboard (where "Kopiertes auf allen Geräten
    /// einfügen" is on) and n0te's own paste.
    Copied { device: String, name: String, copied: n0te_core::together::Copied },
    /// An own device works together with this one in `notebook` (`on`) or no more: `mode`
    /// [`proto::MUTUAL`], [`proto::BE_MY_PEN`] (this one becomes its writing surface) or
    /// [`proto::I_AM_YOUR_PEN`] (it is this one's writing surface).
    Together { device: String, notebook: String, mode: u8, on: bool },
    // pkg F3
    /// Something about friends (core `friends::News`).
    Friends { news: n0te_core::friends::News },
}
