//! The connection to the n0te-sync service (`$XDG_RUNTIME_DIR/n0te-sync.sock`; Windows: the
//! user's named pipe, see `n0te_platform::ipc`): a long-lived "session" for live events
//! (other devices' changes, presence, live strokes, open/follow requests) and live commands,
//! plus one-shot requests (devices, pairing, invites). Linux: systemd's user unit runs the
//! service; Windows: the apps start it themselves when it isn't running; the iPad app runs it
//! on a thread of its own from the start (no other process may run there; the connection then
//! stays inside the app, see `n0te_platform::ipc`).

use std::io::{BufRead, BufReader, Write};
use std::sync::{Mutex, OnceLock};

use iced::Subscription;
use iced::futures::StreamExt;
use iced::futures::channel::mpsc;
use iced::futures::stream::{self, BoxStream};
use n0te_platform::ipc::{Endpoint, Stream};
use serde_json::Value;

use crate::i18n::{tr, trf};

/// A connection to the service (fails at once when it isn't running).
fn connect() -> std::io::Result<Stream> {
    #[cfg(test)]
    crate::settings::keep_apart();
    Stream::connect(&Endpoint::service())
}

/// What to tell people when the sync service isn't running.
pub fn service_hint() -> &'static str {
    if cfg!(target_os = "ios") {
        tr("Der Sync-Dienst startet gerade …")
    } else if cfg!(windows) {
        tr("Der Sync-Dienst läuft nicht. n0te startet ihn gleich selbst (n0te-sync.exe im Programmordner).")
    } else {
        tr("Der Sync-Dienst läuft nicht. Starten: systemctl --user enable --now n0te-sync")
    }
}

/// Windows: starts the sync service (`n0te-sync.exe run` next to this program, windowless and
/// detached), at most every 30 s; the next [`Session::connect`] finds it. A second one started
/// meanwhile by the other app just ends (one service per library). iPad: the service as a
/// thread of the app, once (the app calls this at start). Elsewhere nothing: systemd runs it.
pub fn start_service() {
    #[cfg(target_os = "ios")]
    {
        static STARTED: std::sync::Once = std::sync::Once::new();
        STARTED.call_once(|| {
            let name = crate::ios::device_name();
            let _ = std::thread::Builder::new().name("n0te-sync".into()).spawn(move || {
                if let Err(e) = n0te_sync::service::run_in_app(&name) {
                    eprintln!("n0te-sync: {e}");
                }
            });
        });
    }
    #[cfg(windows)]
    {
        use std::time::{Duration, Instant};
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        let Ok(mut last) = LAST.lock() else { return };
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
            return;
        }
        *last = Some(Instant::now());
        let Some(exe) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("n0te-sync.exe"))) else { return };
        if exe.is_file() {
            let _ = n0te_platform::spawn_detached(&exe, &["run"]);
        }
    }
}

/// What the service reports.
#[derive(Debug, Clone, PartialEq)]
pub enum LiveEvent {
    /// Connected. `beats`: a 0.49 service (it beats, it takes `open-notebooks`).
    Hello { node: String, beats: bool },
    Changed { notebook: String, index: bool, sheets: Vec<String> },
    Online { id: String, name: String },
    Offline { id: String },
    Paired { id: String, name: String },
    /// `viewport` and `laser` are in the coordinates of `sheet` (sheet points).
    Presence { device: String, notebook: String, sheet: Option<String>, viewport: [f32; 4], zoom: f32, laser: Option<[f32; 2]> },
    Stroke { device: String, notebook: String, sheet: String, stroke: u64, brush: (f32, f32, u32, u8), samples: Vec<u8>, done: bool },
    /// Someone erasing: strokes hidden, area-eraser dabs (x, y, r), in `sheet` points.
    Erase { notebook: String, sheet: String, ids: Vec<String>, dabs: Vec<[f32; 3]> },
    /// A laser pointer: samples (x, y in `sheet` points, t ms on its clock) since the last one;
    /// `who` points (an own device, the owner or a guest), `guest` as a guest.
    Laser { notebook: String, sheet: String, who: String, samples: Vec<[f32; 3]>, down: bool, guest: bool },
    /// How `who`'s laser pointer looks (made safe).
    LaserLook { who: String, look: n0te_core::laser::Pointer },
    /// A stroke `device` sent live won't be kept (it scribbled something out).
    Cancel { device: String, notebook: String, stroke: u64 },
    Open { device: String, notebook: String },
    /// An own device asks to show page `sheet` of `notebook` beside what is open (a split).
    OpenBeside { device: String, notebook: String, sheet: String },
    Follow { device: String, on: bool },
    /// A guest came into one of our notebooks (opened it) or left it; `quiet`: nothing to say
    /// (an own device's guests as it connects or goes), only the lists change.
    Guest { name: String, notebook: String, device: String, on: bool, quiet: bool },
    /// Who is in our notebooks, or what we know of joined ones, changed otherwise: ask again.
    Guests,
    /// The service is still there (every few seconds when nothing else comes).
    Beat,
    /// As a guest: the owner changed our rights.
    Role { notebook: String, write: bool },
    /// Owner: a new guest waits to be let in (`on`), or no longer.
    Waiting { name: String, notebook: String, device: String, on: bool },
    /// Joining: the owner lets us in by hand.
    JoinWaiting { owner: String },
    /// As a guest: the owner brings this view to `viewport` on `sheet` (sheet points).
    Summoned { device: String, notebook: String, sheet: String, viewport: [f32; 4] },
    /// As a guest: the owner (`device`) leads this view in `notebook` (`on`), or let go.
    Lead { device: String, notebook: String, on: bool },
    Revoked { notebook: String },
    /// A picture from an own device went onto this computer's clipboard ("Senden" there).
    Clip { name: String, ok: bool },
    /// A picture or PDF arrived after the page that shows it.
    Blob { id: String },
    /// As a guest: the connection to the notebook's owner came up / went down.
    Host { notebook: String, on: bool },
    Error { message: String },
    /// pkg F3: something of friends.
    Friends(n0te_core::friends::News),
    /// The cloud's state changed (accounts, a backup, a sign-in): ask again.
    Cloud,
    Disconnected,
    /// A browser page shared in `notebook` (as a guest: the owner's), changed, or off.
    WebShare { device: String, notebook: String, id: u64, on: bool, url: String, title: String, w: u32, h: u32, by: String },
    /// A picture (JPEG) of the shared page, while this app watches it.
    WebFrame { notebook: String, id: u64, seq: u32, w: u32, h: u32, jpeg: Vec<u8> },
    /// A guest's input for this app's shared page (checked by the sync engine).
    WebInput { notebook: String, guest: String, input: n0te_core::webshare::WebInput },
    /// The shared page's state (as a guest: the owner's): guests may type, whose tap focused a
    /// field (a device id), who typed a moment ago (a name).
    WebState { notebook: String, id: u64, typing: bool, field: String, typist: String },
    /// Only the changed parts of the shared page's next picture: picture `seq` is picture `base`
    /// (`w` × `h` px) with `tiles` painted over it.
    WebTiles { notebook: String, id: u64, seq: u32, base: u32, w: u32, h: u32, tiles: Vec<n0te_core::webshare::Tile> },
    /// The page this app shares: someone watching takes whole pictures only (`on`), or not.
    WebWhole { notebook: String, on: bool },
    /// A guest's mark for the page this app shares in `notebook` (checked by the service: a
    /// guest with write rights, this share): into the page.
    WebMark { notebook: String, guest: String, mark: n0te_core::webmark::WebMark },
    /// The browser's lists changed through an own device (pkg2 T): all n0te-sync keeps now
    /// (core `websync::Snapshot` JSON), to merge into the settings.
    Browser { data: String },
    // pkg2 V
    /// "Gemeinsam schauen": `device` (a guest when `guest`) steers a video of the notebook.
    Watch { device: String, guest: bool, watch: n0te_core::video::player::Watch },
    // pkg G: own devices working together (together.rs).
    /// An own device's news: where it is, its battery.
    Now { device: String, now: n0te_core::together::Now },
    /// The shared settings changed through an own device: hand ours over again.
    Settings,
    /// An own device knocks.
    Knock { device: String, name: String },
    /// Own device `by` gave this device the name `name` (n0te-sync keeps it).
    Renamed { device: String, by: String, name: String },
    /// An own device opens `notebook` here at `sheet` showing `viewport` (sheet points).
    OpenAt { device: String, notebook: String, sheet: String, viewport: [f32; 4], zoom: f32 },
    /// Something copied on an own device (`clip`: n0te-sync put it on the system clipboard).
    Copied { name: String, copied: n0te_core::together::Copied, clip: bool },
    /// Two views of `notebook` together with own device `device` (sync proto MUTUAL,
    /// BE_MY_PEN, I_AM_YOUR_PEN), or no more.
    Together { device: String, notebook: String, mode: u8, on: bool },
}

fn parse(line: &str) -> Option<LiveEvent> {
    let v: Value = serde_json::from_str(line).ok()?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let f4 = |k: &str| -> Option<[f32; 4]> {
        let a = v[k].as_array()?;
        Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32, a.get(3)?.as_f64()? as f32])
    };
    Some(match v["t"].as_str()? {
        "hello" => LiveEvent::Hello { node: s("node"), beats: v["beats"].as_bool().unwrap_or(false) },
        "changed" => LiveEvent::Changed {
            notebook: s("notebook"),
            index: v["index"].as_bool().unwrap_or(true),
            sheets: v["sheets"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
        },
        "online" => LiveEvent::Online { id: s("id"), name: s("name") },
        "offline" => LiveEvent::Offline { id: s("id") },
        "paired" => LiveEvent::Paired { id: s("id"), name: s("name") },
        "presence" => LiveEvent::Presence {
            device: s("device"),
            notebook: s("notebook"),
            sheet: v["sheet"].as_str().map(String::from),
            viewport: f4("viewport").unwrap_or_default(),
            zoom: v["zoom"].as_f64().unwrap_or(1.0) as f32,
            laser: v["laser"].as_array().and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])),
        },
        "erase" => LiveEvent::Erase {
            notebook: s("notebook"),
            sheet: s("sheet"),
            ids: v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
            dabs: v["dabs"]
                .as_array()
                .map(|a| a.iter().filter_map(|d| { let d = d.as_array()?; Some([d.first()?.as_f64()? as f32, d.get(1)?.as_f64()? as f32, d.get(2)?.as_f64()? as f32]) }).collect())
                .unwrap_or_default(),
        },
        "live" => LiveEvent::Stroke {
            device: s("device"),
            notebook: s("notebook"),
            sheet: s("sheet"),
            stroke: v["stroke"].as_u64().unwrap_or(0),
            brush: (
                v["brush"]["width"].as_f64().unwrap_or(2.0) as f32,
                v["brush"]["thinning"].as_f64().unwrap_or(0.5) as f32,
                v["brush"]["color"].as_u64().unwrap_or(0xFF111111) as u32,
                v["brush"]["kind"].as_u64().unwrap_or(0) as u8,
            ),
            samples: v["samples"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|b| b as u8)).collect()).unwrap_or_default(),
            done: v["done"].as_bool().unwrap_or(false),
        },
        "cancel" => LiveEvent::Cancel { device: s("device"), notebook: s("notebook"), stroke: v["stroke"].as_u64().unwrap_or(0) },
        "laser" => LiveEvent::Laser {
            notebook: s("notebook"),
            sheet: s("sheet"),
            who: s("who"),
            samples: v["samples"]
                .as_array()
                .map(|a| a.iter().filter_map(|t| t.as_array().and_then(|t| Some([t.first()?.as_f64()? as f32, t.get(1)?.as_f64()? as f32, t.get(2)?.as_f64()? as f32]))).collect())
                .unwrap_or_default(),
            down: v["down"].as_bool().unwrap_or(false),
            guest: v["guest"].as_bool().unwrap_or(false),
        },
        "laser_look" => LiveEvent::LaserLook {
            who: s("who"),
            look: n0te_core::laser::Pointer::from_wire(v["colour"].as_u64().unwrap_or(0) as u32, v["size"].as_f64().unwrap_or(1.0) as f32, v["trail"].as_u64().map_or(1, |t| t.min(255) as u8)),
        },
        "open" => LiveEvent::Open { device: s("device"), notebook: s("notebook") },
        "open_beside" => LiveEvent::OpenBeside { device: s("device"), notebook: s("notebook"), sheet: s("sheet") },
        "follow" => LiveEvent::Follow { device: s("device"), on: v["on"].as_bool().unwrap_or(false) },
        "guest" => LiveEvent::Guest { name: s("name"), notebook: s("notebook"), device: s("device"), on: v["on"].as_bool().unwrap_or(false), quiet: v["quiet"].as_bool().unwrap_or(false) },
        "guests" => LiveEvent::Guests,
        "beat" => LiveEvent::Beat,
        "role" => LiveEvent::Role { notebook: s("notebook"), write: v["write"].as_bool().unwrap_or(false) },
        "waiting" => LiveEvent::Waiting { name: s("name"), notebook: s("notebook"), device: s("device"), on: v["on"].as_bool().unwrap_or(false) },
        "join_waiting" => LiveEvent::JoinWaiting { owner: s("owner") },
        "summoned" => LiveEvent::Summoned { device: s("device"), notebook: s("notebook"), sheet: s("sheet"), viewport: f4("viewport").unwrap_or_default() },
        "lead" => LiveEvent::Lead { device: s("device"), notebook: s("notebook"), on: v["on"].as_bool().unwrap_or(false) },
        "revoked" => LiveEvent::Revoked { notebook: s("notebook") },
        "clip" => LiveEvent::Clip { name: s("name"), ok: v["ok"].as_bool().unwrap_or(false) },
        "blob" => LiveEvent::Blob { id: s("id") },
        "host" => LiveEvent::Host { notebook: s("notebook"), on: v["on"].as_bool().unwrap_or(false) },
        "error" => LiveEvent::Error { message: s("message") },
        "cloud" => LiveEvent::Cloud,
        "friends" => LiveEvent::Friends(serde_json::from_value(v["news"].clone()).ok()?),
        "web_share" => LiveEvent::WebShare {
            device: s("device"),
            notebook: s("notebook"),
            id: v["id"].as_u64()?,
            on: v["on"].as_bool().unwrap_or(false),
            url: s("url"),
            title: s("title"),
            w: v["w"].as_u64().unwrap_or(1).min(16384) as u32,
            h: v["h"].as_u64().unwrap_or(1).min(16384) as u32,
            by: s("by"),
        },
        "web_frame" => LiveEvent::WebFrame {
            notebook: s("notebook"),
            id: v["id"].as_u64()?,
            seq: v["seq"].as_u64().unwrap_or(0) as u32,
            w: v["w"].as_u64().unwrap_or(0) as u32,
            h: v["h"].as_u64().unwrap_or(0) as u32,
            jpeg: n0te_core::webshare::unbase64(v["jpeg"].as_str()?)?,
        },
        "web_input" => LiveEvent::WebInput { notebook: s("notebook"), guest: s("guest"), input: serde_json::from_value(v["input"].clone()).ok()? },
        "web_tiles" => LiveEvent::WebTiles {
            notebook: s("notebook"),
            id: v["id"].as_u64()?,
            seq: v["seq"].as_u64().unwrap_or(0) as u32,
            base: v["base"].as_u64().unwrap_or(0) as u32,
            w: v["w"].as_u64().unwrap_or(0) as u32,
            h: v["h"].as_u64().unwrap_or(0) as u32,
            tiles: v["tiles"]
                .as_array()?
                .iter()
                .map(|t| {
                    let n = |i: usize| t.get(i).and_then(Value::as_u64).map(|n| n.min(u32::MAX as u64) as u32);
                    Some(n0te_core::webshare::Tile { x: n(0)?, y: n(1)?, w: n(2)?, h: n(3)?, jpeg: n0te_core::webshare::unbase64(t.get(4)?.as_str()?)? })
                })
                .collect::<Option<Vec<_>>>()?,
        },
        "web_whole" => LiveEvent::WebWhole { notebook: s("notebook"), on: v["on"].as_bool().unwrap_or(false) },
        "browser" => LiveEvent::Browser { data: s("data") },
        "web_mark" => LiveEvent::WebMark { notebook: s("notebook"), guest: s("guest"), mark: serde_json::from_value(v["mark"].clone()).ok()? },
        "watch" => LiveEvent::Watch { device: s("device"), guest: v["guest"].as_bool().unwrap_or(true), watch: serde_json::from_value::<n0te_core::video::player::Watch>(v["watch"].clone()).ok()?.clamped() },
        "now" => LiveEvent::Now { device: s("device"), now: n0te_core::together::Now::parse(v["now"].to_string().as_bytes())? },
        "settings" => LiveEvent::Settings,
        "knock" => LiveEvent::Knock { device: s("device"), name: s("name") },
        "renamed" => LiveEvent::Renamed { device: s("device"), by: s("by"), name: s("name") },
        "open_at" => LiveEvent::OpenAt { device: s("device"), notebook: s("notebook"), sheet: s("sheet"), viewport: f4("viewport").unwrap_or_default(), zoom: v["zoom"].as_f64().unwrap_or(0.0) as f32 },
        "copied" => LiveEvent::Copied { name: s("name"), copied: n0te_core::together::Copied::from_wire(&v)?, clip: v["clip"].as_bool().unwrap_or(false) },
        "together" => LiveEvent::Together { device: s("device"), notebook: s("notebook"), mode: v["mode"].as_u64().unwrap_or(0).min(255) as u8, on: v["on"].as_bool().unwrap_or(false) },
        "web_state" => LiveEvent::WebState { notebook: s("notebook"), id: v["id"].as_u64()?, typing: v["typing"].as_bool().unwrap_or(true), field: s("field"), typist: s("typist") },
        _ => return None,
    })
}

/// Events from every session go through one channel the subscription reads.
fn channel() -> &'static (mpsc::UnboundedSender<LiveEvent>, Mutex<Option<mpsc::UnboundedReceiver<LiveEvent>>>) {
    static C: OnceLock<(mpsc::UnboundedSender<LiveEvent>, Mutex<Option<mpsc::UnboundedReceiver<LiveEvent>>>)> = OnceLock::new();
    C.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded();
        (tx, Mutex::new(Some(rx)))
    })
}

fn events_stream() -> BoxStream<'static, LiveEvent> {
    match channel().1.lock().ok().and_then(|mut r| r.take()) {
        Some(rx) => rx.boxed(),
        None => stream::pending().boxed(),
    }
}

pub fn subscription() -> Subscription<LiveEvent> {
    Subscription::run(events_stream)
}

/// An open session with the service.
pub struct Session {
    out: Mutex<Stream>,
}

/// An app that hears nothing from its session for this long (the service beats every 5 s)
/// takes it for dead and connects again: a hung session froze the view without a word.
pub const SESSION_SILENT: std::time::Duration = std::time::Duration::from_secs(20);

impl Drop for Session {
    /// Shut both ways: the reader thread ends too (it says `Disconnected`).
    fn drop(&mut self) {
        if let Ok(s) = self.out.lock() {
            let _ = s.shutdown();
        }
    }
}

impl Session {
    /// Connects (None when the service isn't running; on Windows it gets started then).
    pub fn connect() -> Option<Session> {
        let Ok(mut s) = connect() else {
            start_service();
            return None;
        };
        writeln!(s, "[\"session\"]").ok()?;
        let read = s.try_clone().ok()?;
        let tx = channel().0.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(read).lines() {
                let Ok(line) = line else { break };
                if let Some(e) = parse(&line) {
                    let _ = tx.unbounded_send(e);
                }
            }
            let _ = tx.unbounded_send(LiveEvent::Disconnected);
        });
        Some(Session { out: Mutex::new(s) })
    }

    /// A live command (presence, live, open, follow); false if the connection broke.
    pub fn send(&self, args: &[String]) -> bool {
        let line = serde_json::to_string(args).unwrap_or_default();
        self.out.lock().map(|mut s| writeln!(s, "{line}").is_ok()).unwrap_or(false)
    }
}

/// A one-shot command to the service; its text output or the error.
/// The person's name for guests, owners and invite links (the service applies it at once and
/// keeps it).
pub fn set_name(name: &str) -> Result<(), String> {
    request(&["set-name", name]).map(|_| ())
}

/// This device's name on the user's other devices (the service applies it at once and keeps it;
/// empty: the default again).
pub fn set_device_name(name: &str) -> Result<(), String> {
    request(&["set-device-name", name]).map(|_| ())
}

/// The service's names: (device, person as set, a person's name a paired device uses).
pub fn names() -> Option<(String, String, Option<String>)> {
    let v: Value = serde_json::from_str(&request(&["name-json"]).ok()?).ok()?;
    Some((v["device"].as_str()?.to_string(), v["person"].as_str().unwrap_or_default().to_string(), v["hint"].as_str().filter(|h| !h.is_empty()).map(str::to_string)))
}

pub fn request(args: &[&str]) -> Result<String, String> {
    request_within(args, limit_for(args.first().copied().unwrap_or_default()))
}

/// How long a request may take. Most are answered in milliseconds and many run on the UI
/// thread (the 10 s device poll among them), so a service that hangs must not freeze the
/// window; the ones that wait for another device or copy a notebook get longer (they run in
/// the background).
pub fn limit_for(command: &str) -> std::time::Duration {
    std::time::Duration::from_secs(match command {
        "accept" | "join" | "restore" => 120,
        "cloud" => 60,
        "history" => 20,
        _ => 3,
    })
}

/// After a quick request timed out, the next quick ones fail at once for a while instead of
/// each waiting out its limit again.
static STALLED_UNTIL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
const STALL_PAUSE: std::time::Duration = std::time::Duration::from_secs(30);

/// [`request`] with its own limit: the exchange runs on a helper thread; when it takes longer,
/// the connection is shut (which ends the helper's read) and the request fails.
pub fn request_within(args: &[&str], limit: std::time::Duration) -> Result<String, String> {
    let quick = limit <= std::time::Duration::from_secs(5);
    let stalled = || STALLED_UNTIL.lock().unwrap_or_else(|e| e.into_inner());
    if quick && stalled().is_some_and(|t| std::time::Instant::now() < t) {
        return Err(tr("Der Sync-Dienst antwortet nicht").to_string());
    }
    let s = connect().map_err(|_| tr("Sync-Dienst läuft nicht").to_string())?;
    let closer = s.try_clone().ok();
    let line = serde_json::to_string(args).unwrap_or_default();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut s = s;
        let r = (|| {
            writeln!(s, "{line}")?;
            let mut out = String::new();
            BufReader::new(s).read_line(&mut out)?;
            Ok::<_, std::io::Error>(out)
        })();
        let _ = tx.send(r);
    });
    let line = match rx.recv_timeout(limit) {
        Ok(r) => r.map_err(|e| e.to_string())?,
        Err(_) => {
            if let Some(c) = closer {
                let _ = c.shutdown();
            }
            if quick {
                *stalled() = Some(std::time::Instant::now() + STALL_PAUSE);
            }
            return Err(tr("Der Sync-Dienst antwortet nicht").to_string());
        }
    };
    *stalled() = None;
    let v: Value = serde_json::from_str(&line).map_err(|_| tr("keine Antwort vom Sync-Dienst").to_string())?;
    let out = v["out"].as_str().unwrap_or_default().to_string();
    if v["ok"].as_bool() == Some(true) { Ok(out) } else { Err(out) }
}

/// A paired device.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub online: bool,
}

/// None: the service didn't say (what was known stays; nothing claims "none paired").
pub fn devices() -> Option<Vec<Device>> {
    let out = request(&["devices-json"]).ok()?;
    let v: Value = serde_json::from_str(&out).ok()?;
    v.as_array()
        .map(|a| a.iter().map(|d| Device { id: d["id"].as_str().unwrap_or_default().into(), name: d["name"].as_str().unwrap_or_default().into(), online: d["online"].as_bool().unwrap_or(false) }).collect())
}

/// An invite to a notebook.
#[derive(Debug, Clone, PartialEq)]
pub struct Invite {
    pub id: String,
    pub notebook: String,
    pub rw: bool,
    pub revoked: bool,
    pub online: u64,
    pub link: String,
    pub expires: u64,
    /// New guests wait until the owner lets them in.
    pub approve: bool,
    /// Only one device may come in.
    pub single: bool,
    pub pin: Option<String>,
    /// Devices that came in so far.
    pub members: u64,
    /// Removed devices: (device, name).
    pub banned: Vec<(String, String)>,
    /// "Für eine Person": the first device and that person's own devices only.
    pub person: bool,
    /// The validity picked last: 0 = never, 1, 7 or 30 days; None: another date (or an older
    /// n0te-sync that doesn't say).
    pub days: Option<u32>,
}

pub fn invites() -> Vec<Invite> {
    let Ok(out) = request(&["invites-json"]) else { return Vec::new() };
    let v: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|i| Invite {
                    id: i["id"].as_str().unwrap_or_default().into(),
                    notebook: i["notebook"].as_str().unwrap_or_default().into(),
                    rw: i["rw"].as_bool().unwrap_or(false),
                    revoked: i["revoked"].as_bool().unwrap_or(false),
                    online: i["online"].as_u64().unwrap_or(0),
                    link: i["link"].as_str().unwrap_or_default().into(),
                    expires: i["expires"].as_u64().unwrap_or(0),
                    approve: i["approve"].as_bool().unwrap_or(false),
                    single: i["single"].as_bool().unwrap_or(false),
                    pin: i["pin"].as_str().map(Into::into),
                    members: i["members"].as_u64().unwrap_or(0),
                    banned: i["banned"]
                        .as_array()
                        .map(|b| b.iter().map(|x| (x["device"].as_str().unwrap_or_default().to_string(), x["name"].as_str().unwrap_or_default().to_string())).collect())
                        .unwrap_or_default(),
                    person: i["person"].as_bool().unwrap_or(false),
                    days: i["days"].as_u64().map(|d| d as u32),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A guest connected to one of our notebooks.
#[derive(Debug, Clone)]
pub struct Guest {
    pub invite: String,
    pub notebook: String,
    pub name: String,
    pub device: String,
    pub write: bool,
}

pub fn guests() -> Vec<Guest> {
    guest_list("guests-json")
}

/// Whom this device leads in `notebook` (they follow its view): all guests, and guests one by
/// one (ids). None without the service.
pub fn leading(notebook: &str) -> Option<(bool, Vec<String>)> {
    parse_leading(&request(&["leads-json", notebook]).ok()?)
}

fn parse_leading(json: &str) -> Option<(bool, Vec<String>)> {
    let v: Value = serde_json::from_str(json).ok()?;
    Some((v["all"].as_bool()?, v["guests"].as_array()?.iter().filter_map(|g| g.as_str().map(str::to_string)).collect()))
}

/// New guests waiting to be let in (invites with approval).
pub fn waiting() -> Vec<Guest> {
    guest_list("waiting-json")
}

fn guest_list(cmd: &str) -> Vec<Guest> {
    let Ok(out) = request(&[cmd]) else { return Vec::new() };
    let v: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|g| Guest {
                    invite: g["invite"].as_str().unwrap_or_default().into(),
                    notebook: g["notebook"].as_str().unwrap_or_default().into(),
                    name: g["name"].as_str().unwrap_or_default().into(),
                    device: g["device"].as_str().unwrap_or_default().into(),
                    write: g["write"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// How far a notebook got to the other own devices and the cloud (the library's mark).
#[derive(Debug, Clone, PartialEq)]
pub struct SyncMark {
    /// "synced", "syncing", "behind" or "none".
    pub verdict: String,
    /// Own devices that lack something of it (or have something this one lacks), by name.
    pub behind: Vec<String>,
    /// None without cloud sync; Some(true) when the cloud has all of it.
    pub cloud: Option<bool>,
}

impl SyncMark {
    /// What the mark means, in a line (its tooltip).
    pub fn line(&self) -> String {
        let mut names: Vec<&str> = Vec::new();
        for n in &self.behind {
            if !names.contains(&n.as_str()) {
                names.push(n);
            }
        }
        match self.verdict.as_str() {
            "synced" if self.cloud == Some(true) => tr("Auf allen Geräten und in der Cloud").to_string(),
            "synced" => tr("Auf allen Geräten").to_string(),
            "syncing" => trf("Wird übertragen: {}", &[&names.join(", ")]),
            "behind" if names.is_empty() && self.cloud == Some(false) => tr("Cloud: noch nicht hochgeladen").to_string(),
            "behind" => trf("Noch nicht auf: {}", &[&names.join(", ")]),
            _ => String::new(),
        }
    }
}

/// Per notebook: how far it got (empty without the sync service).
pub fn sync_marks() -> std::collections::HashMap<String, SyncMark> {
    let Ok(out) = request(&["sync-json"]) else { return Default::default() };
    parse_marks(&out)
}

fn parse_marks(json: &str) -> std::collections::HashMap<String, SyncMark> {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|m| {
                    let mark = SyncMark {
                        verdict: m["verdict"].as_str().unwrap_or("none").into(),
                        behind: m["behind"].as_array().map(|b| b.iter().filter_map(|n| n.as_str().map(str::to_string)).collect()).unwrap_or_default(),
                        cloud: m["cloud"].as_bool(),
                    };
                    (m["notebook"].as_str().unwrap_or_default().to_string(), mark)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A notebook we joined as a guest.
#[derive(Debug, Clone)]
pub struct Joined {
    pub notebook: String,
    pub owner: String,
    pub owner_name: String,
    pub write: bool,
    pub online: bool,
}

/// A notebook shared with us, as the library's "Geteilt mit mir" shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SharedNb {
    pub notebook: String,
    pub owner: String,
    pub owner_name: String,
    pub write: bool,
    /// The owner is connected (it can be joined now).
    pub online: bool,
    /// The invite, the notebook's title as invited.
    pub invite: String,
    pub title: String,
    /// The owner took it back (or it expired): the copy here stays, nothing new comes.
    pub revoked: bool,
    /// The owner (or one of its devices) has it open right now.
    pub live: bool,
}

impl SharedNb {
    pub fn joined(&self) -> Joined {
        Joined { notebook: self.notebook.clone(), owner: self.owner.clone(), owner_name: self.owner_name.clone(), write: self.write, online: self.online }
    }
}

/// The notebooks we joined that still count (not revoked).
pub fn joined() -> Vec<Joined> {
    joined_all().iter().filter(|j| !j.revoked).map(SharedNb::joined).collect()
}

/// Every notebook we joined, also revoked ones ("Geteilt mit mir").
pub fn joined_all() -> Vec<SharedNb> {
    let Ok(out) = request(&["joined-json"]) else { return Vec::new() };
    parse_joined(&out)
}

fn parse_joined(json: &str) -> Vec<SharedNb> {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|j| SharedNb {
                    notebook: j["notebook"].as_str().unwrap_or_default().into(),
                    owner: j["owner_id"].as_str().unwrap_or_default().into(),
                    owner_name: j["owner_name"].as_str().unwrap_or_default().into(),
                    write: j["write"].as_bool().unwrap_or(false),
                    online: j["online"].as_bool().unwrap_or(false),
                    invite: j["invite"].as_str().unwrap_or_default().into(),
                    title: j["title"].as_str().unwrap_or_default().into(),
                    revoked: j["revoked"].as_bool().unwrap_or(false),
                    live: j["live"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_service_events() {
        assert_eq!(parse(r#"{"t":"changed","notebook":"n1","index":false,"sheets":["s1","s2"]}"#), Some(LiveEvent::Changed { notebook: "n1".into(), index: false, sheets: vec!["s1".into(), "s2".into()] }));
        let p = parse(r#"{"t":"presence","device":"d","notebook":"n","sheet":"s","viewport":[1,2,3,4],"zoom":1.5,"laser":[10,20]}"#).unwrap();
        assert_eq!(p, LiveEvent::Presence { device: "d".into(), notebook: "n".into(), sheet: Some("s".into()), viewport: [1.0, 2.0, 3.0, 4.0], zoom: 1.5, laser: Some([10.0, 20.0]) });
        let s = parse(r#"{"t":"live","device":"d","notebook":"n","sheet":"s","stroke":7,"seq":0,"brush":{"width":2,"thinning":0.5,"color":4278190080,"kind":1},"samples":[0,0,128,63],"done":true}"#).unwrap();
        assert!(matches!(s, LiveEvent::Stroke { stroke: 7, brush: (2.0, 0.5, 0xFF000000, 1), done: true, .. }));
        assert_eq!(parse(r#"{"t":"blob","id":"b1"}"#), Some(LiveEvent::Blob { id: "b1".into() }));
        assert_eq!(parse(r#"{"t":"open_beside","device":"tab","notebook":"n","sheet":"s"}"#), Some(LiveEvent::OpenBeside { device: "tab".into(), notebook: "n".into(), sheet: "s".into() }));
        assert_eq!(parse(r#"{"t":"something new"}"#), None);
        // A laser's look: green, large, long trail; nonsense made safe.
        let l = parse(r#"{"t":"laser_look","device":"d","notebook":"n","who":"tab","colour":4281389400,"size":1.6,"trail":2}"#).unwrap();
        assert_eq!(l, LiveEvent::LaserLook { who: "tab".into(), look: n0te_core::laser::Pointer::new(0xFF30D158, 1.6, n0te_core::laser::Trail::Long) });
        let bad = parse(r#"{"t":"laser_look","who":"x","size":1e9,"trail":77}"#).unwrap();
        assert_eq!(bad, LiveEvent::LaserLook { who: "x".into(), look: n0te_core::laser::Pointer::new(0, 4.0, n0te_core::laser::Trail::Short) });
        assert_eq!(parse(r#"{"t":"lead","device":"o","notebook":"n","on":true}"#), Some(LiveEvent::Lead { device: "o".into(), notebook: "n".into(), on: true }));
        assert_eq!(parse_leading(r#"{"all":true,"guests":["a","b"]}"#), Some((true, vec!["a".to_string(), "b".to_string()])));
        assert_eq!(parse_leading("not json"), None);
        // A shared web page: its announcement, a picture (base64), a guest's input.
        let s = parse(r#"{"t":"web_share","device":"d","notebook":"n","id":7,"on":true,"url":"https://x.org/","title":"X","w":800,"h":600,"by":"Alex"}"#).unwrap();
        assert_eq!(s, LiveEvent::WebShare { device: "d".into(), notebook: "n".into(), id: 7, on: true, url: "https://x.org/".into(), title: "X".into(), w: 800, h: 600, by: "Alex".into() });
        let f = parse(r#"{"t":"web_frame","notebook":"n","id":7,"seq":2,"w":640,"h":480,"jpeg":"/9j/2Q=="}"#).unwrap();
        assert_eq!(f, LiveEvent::WebFrame { notebook: "n".into(), id: 7, seq: 2, w: 640, h: 480, jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9] });
        assert_eq!(parse(r#"{"t":"web_frame","notebook":"n","id":7,"jpeg":"not base64!"}"#), None);
        let t = parse(r#"{"t":"web_tiles","notebook":"n","id":7,"seq":3,"base":2,"w":64,"h":48,"tiles":[[0,0,32,32,"/9j/2Q=="]]}"#).unwrap();
        assert!(matches!(&t, LiveEvent::WebTiles { seq: 3, base: 2, tiles, .. } if tiles.len() == 1 && tiles[0].w == 32 && tiles[0].jpeg == [0xFF, 0xD8, 0xFF, 0xD9]), "{t:?}");
        assert_eq!(parse(r#"{"t":"web_whole","notebook":"n","on":true}"#), Some(LiveEvent::WebWhole { notebook: "n".into(), on: true }));
        let st = parse(r#"{"t":"web_state","notebook":"n","id":7,"typing":false,"field":"g","typist":"Mia"}"#).unwrap();
        assert_eq!(st, LiveEvent::WebState { notebook: "n".into(), id: 7, typing: false, field: "g".into(), typist: "Mia".into() });
        let i = parse(r#"{"t":"web_input","notebook":"n","guest":"g","input":{"Text":"hallo"}}"#).unwrap();
        assert_eq!(i, LiveEvent::WebInput { notebook: "n".into(), guest: "g".into(), input: n0te_core::webshare::WebInput::Text("hallo".into()) });
        let m = parse(r#"{"t":"web_mark","notebook":"n","guest":"g","mark":{"Draw":{"stroke":2,"kind":"Laser","colour":4294967295,"points":[[1.0,2.5]],"done":true}}}"#).unwrap();
        assert_eq!(m, LiveEvent::WebMark { notebook: "n".into(), guest: "g".into(), mark: n0te_core::webmark::WebMark::Draw { stroke: 2, kind: n0te_core::webmark::MarkKind::Laser, colour: u32::MAX, points: vec![[1.0, 2.5]], done: true } });
        assert_eq!(parse(r#"{"t":"web_mark","notebook":"n","guest":"g","mark":"Clear"}"#), Some(LiveEvent::WebMark { notebook: "n".into(), guest: "g".into(), mark: n0te_core::webmark::WebMark::Clear }));
        assert_eq!(parse(r#"{"t":"web_mark","notebook":"n","guest":"g","mark":{"Spray":1}}"#), None);
        // pkg2 V: watching together, made safe on the way in.
        let w = parse(r#"{"t":"watch","device":"d","guest":false,"watch":{"notebook":"n","video":"v","url":"javascript:x","title":"T","on":true,"playing":true,"t":12.5,"rate":9,"guests_steer":false,"seq":3}}"#).unwrap();
        let LiveEvent::Watch { device, guest, watch } = w else { panic!("{w:?}") };
        assert_eq!((device.as_str(), guest, watch.url.as_str(), watch.rate, watch.t), ("d", false, "", 4.0, 12.5));
        assert_eq!(parse(r#"{"t":"watch","device":"d","watch":{"notebook":1}}"#), None);
        // A picture from the tablet on the clipboard here (or not).
        assert_eq!(parse(r#"{"t":"clip","device":"d","name":"Tablet","ok":true}"#), Some(LiveEvent::Clip { name: "Tablet".into(), ok: true }));
        assert_eq!(parse(r#"{"t":"clip","name":"Tablet"}"#), Some(LiveEvent::Clip { name: "Tablet".into(), ok: false }));
        // Guests coming and going (quietly or not), the lists changed, the service's beat.
        assert_eq!(
            parse(r#"{"t":"guest","invite":"i","notebook":"n","name":"Mia","device":"d","on":true,"quiet":true}"#),
            Some(LiveEvent::Guest { name: "Mia".into(), notebook: "n".into(), device: "d".into(), on: true, quiet: true })
        );
        // From a 0.48 service (no "quiet"): said.
        assert!(matches!(parse(r#"{"t":"guest","notebook":"n","device":"d","on":false}"#), Some(LiveEvent::Guest { on: false, quiet: false, .. })));
        assert_eq!(parse(r#"{"t":"guests"}"#), Some(LiveEvent::Guests));
        assert_eq!(parse(r#"{"t":"beat"}"#), Some(LiveEvent::Beat));
        assert_eq!(parse(r#"{"t":"hello","node":"n","beats":true}"#), Some(LiveEvent::Hello { node: "n".into(), beats: true }));
        assert_eq!(parse(r#"{"t":"hello","node":"n"}"#), Some(LiveEvent::Hello { node: "n".into(), beats: false }), "a 0.48 service");
    }

    #[test]
    fn joined_notebooks_read_with_their_state_also_revoked_ones() {
        let all = parse_joined(
            r#"[{"invite":"i1","notebook":"n1","title":"Mathe","owner":"Alex","owner_id":"o","owner_name":"Alex","write":true,"online":true,"revoked":false,"live":true},
                {"invite":"i2","notebook":"n2","title":"Alt","owner_name":"Bea","owner_id":"p","write":false,"online":false,"revoked":true}]"#,
        );
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].title.as_str(), all[0].live, all[0].write, all[0].revoked), ("Mathe", true, true, false));
        // A 0.48 service says nothing of "live".
        assert_eq!((all[1].invite.as_str(), all[1].live, all[1].revoked), ("i2", false, true));
        assert!(parse_joined("nonsense").is_empty());
    }

    #[test]
    fn sync_marks_read_and_say_where_a_notebook_is_missing() {
        let m = parse_marks(r#"[{"notebook":"a","verdict":"behind","synced":[],"behind":["Tablet","Tablet","Windows"],"syncing":false,"cloud":null},{"notebook":"b","verdict":"synced","behind":[],"cloud":true},{"notebook":"c","verdict":"behind","behind":[],"cloud":false}]"#);
        assert_eq!(m["a"].line(), "Noch nicht auf: Tablet, Windows");
        assert_eq!(m["b"].line(), "Auf allen Geräten und in der Cloud");
        assert_eq!(m["c"].line(), "Cloud: noch nicht hochgeladen");
        assert!(parse_marks("not json").is_empty());
    }
}
