//! The n0te-sync service: the engine, its checkpoints and the local endpoint the apps and the
//! CLI talk to (JSON lines; see `n0te_platform::ipc`). The `n0te-sync` program runs it (Linux:
//! systemd's user unit; Windows: started by the apps); the iPad app runs it on a thread of its
//! own ([`run_in_app`]), as no other process may run there.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use n0te_platform::ipc::{Endpoint, Listener, Stream};
use n0te_platform::paths;
use crate::history::local_time;
use crate::recognize;
use crate::{Engine, EngineOptions, Event, LiveBrush, Role};

/// The running engine (for answers sent from event handlers).
static ENGINE: std::sync::OnceLock<Arc<Engine>> = std::sync::OnceLock::new();
/// Open GUI sessions: every engine event goes to each as a JSON line.
static SUBS: std::sync::OnceLock<std::sync::Mutex<Vec<mpsc::Sender<String>>>> = std::sync::OnceLock::new();

fn broadcast(line: String) {
    if let Some(subs) = SUBS.get()
        && let Ok(mut v) = subs.lock()
    {
        v.retain(|tx| tx.send(line.clone()).is_ok());
    }
}

/// An engine event as a JSON line for GUI sessions (None: not of interest to apps).
fn event_json(e: &Event) -> Option<String> {
    use serde_json::json;
    let v = match e {
        Event::RemoteChanged { notebook, index, sheets } => json!({ "t": "changed", "notebook": notebook, "index": index, "sheets": sheets }),
        Event::DeviceOnline { device } => json!({ "t": "online", "id": device.id, "name": device.name }),
        Event::DeviceOffline { id } => json!({ "t": "offline", "id": id }),
        Event::Paired { device } => json!({ "t": "paired", "id": device.id, "name": device.name }),
        Event::Presence { device, notebook, sheet, viewport, zoom, laser } => json!({ "t": "presence", "device": device, "notebook": notebook, "sheet": sheet, "viewport": viewport, "zoom": zoom, "laser": laser }),
        Event::LiveStroke { device, notebook, sheet, stroke, seq, brush, samples, done } => json!({
            "t": "live", "device": device, "notebook": notebook, "sheet": sheet, "stroke": stroke, "seq": seq,
            "brush": { "width": brush.width, "thinning": brush.thinning, "color": brush.color, "kind": brush.kind }, "samples": samples, "done": done
        }),
        Event::Screenshot { device, image } => json!({ "t": "screenshot", "device": device, "bytes": image.len(), "path": shot_path(device) }),
        // Sent from the event callback once the picture is on the clipboard (with "ok").
        Event::Clip { .. } => return None,
        // The laptop has no screen to send (the app is the GUI, not this service).
        Event::ScreenshotRequest { device } => json!({ "t": "shot_request", "device": device }),
        Event::LatexRequest { device, id, png } => json!({ "t": "latex_request", "device": device, "id": id, "bytes": png.len() }),
        Event::LatexResult { device, id, latex, engine, error } => json!({ "t": "latex_result", "device": device, "id": id, "latex": latex, "engine": engine, "error": error }),
        Event::LiveErase { device, notebook, sheet, ids, dabs } => json!({ "t": "erase", "device": device, "notebook": notebook, "sheet": sheet, "ids": ids, "dabs": dabs }),
        Event::LiveCancel { device, notebook, sheet, stroke } => json!({ "t": "cancel", "device": device, "notebook": notebook, "sheet": sheet, "stroke": stroke }),
        Event::Laser { device, notebook, sheet, who, samples, down, guest } => json!({ "t": "laser", "device": device, "notebook": notebook, "sheet": sheet, "who": who, "samples": samples, "down": down, "guest": guest }),
        Event::LaserLook { device, notebook, who, colour, size, trail } => json!({ "t": "laser_look", "device": device, "notebook": notebook, "who": who, "colour": colour, "size": size, "trail": trail }),
        Event::OpenRequest { device, notebook } => json!({ "t": "open", "device": device, "notebook": notebook }),
        Event::OpenBeside { device, notebook, sheet } => json!({ "t": "open_beside", "device": device, "notebook": notebook, "sheet": sheet }),
        Event::FollowRequest { device, on } => json!({ "t": "follow", "device": device, "on": on }),
        Event::GuestJoined { invite, notebook, name, device, quiet } => json!({ "t": "guest", "invite": invite, "notebook": notebook, "name": name, "device": device, "on": true, "quiet": quiet }),
        Event::GuestLeft { invite, notebook, device, quiet } => json!({ "t": "guest", "invite": invite, "notebook": notebook, "device": device, "on": false, "quiet": quiet }),
        Event::GuestsChanged => json!({ "t": "guests" }),
        Event::RoleChanged { notebook, write } => json!({ "t": "role", "notebook": notebook, "write": write }),
        Event::AccessRevoked { notebook } => json!({ "t": "revoked", "notebook": notebook }),
        Event::HostOnline { notebook, online } => json!({ "t": "host", "notebook": notebook, "on": online }),
        Event::GuestWaiting { invite, notebook, name, device, on } => json!({ "t": "waiting", "invite": invite, "notebook": notebook, "name": name, "device": device, "on": on }),
        Event::JoinWaiting { owner } => json!({ "t": "join_waiting", "owner": owner }),
        Event::Summoned { device, notebook, sheet, viewport } => json!({ "t": "summoned", "device": device, "notebook": notebook, "sheet": sheet, "viewport": viewport }),
        Event::Led { device, notebook, on } => json!({ "t": "lead", "device": device, "notebook": notebook, "on": on }),
        Event::SyncError { message } => json!({ "t": "error", "message": message }),
        Event::CloudChanged => json!({ "t": "cloud" }),
        Event::NamesChanged => json!({ "t": "names" }),
        // A picture (or PDF) that came after its page: n0te Laptop draws it now.
        Event::BlobArrived { id } => json!({ "t": "blob", "id": id }),
        // A shared browser page: its announcement, its pictures (JPEG as base64) while the app
        // watches, a guest's input for this device's page.
        Event::WebShare { device, notebook, id, on, url, title, w, h, by } => json!({ "t": "web_share", "device": device, "notebook": notebook, "id": id, "on": on, "url": url, "title": title, "w": w, "h": h, "by": by }),
        Event::WebFrame { notebook, id, seq, w, h, jpeg } => json!({ "t": "web_frame", "notebook": notebook, "id": id, "seq": seq, "w": w, "h": h, "jpeg": n0te_core::webshare::base64(jpeg) }),
        Event::WebInput { notebook, guest, input } => json!({ "t": "web_input", "notebook": notebook, "guest": guest, "input": input }),
        Event::WebState { notebook, id, typing, field, typist } => json!({ "t": "web_state", "notebook": notebook, "id": id, "typing": typing, "field": field, "typist": typist }),
        Event::WebTiles { notebook, id, seq, base, w, h, tiles } => json!({ "t": "web_tiles", "notebook": notebook, "id": id, "seq": seq, "base": base, "w": w, "h": h, "tiles": tiles.iter().map(|t| json!([t.x, t.y, t.w, t.h, n0te_core::webshare::base64(&t.jpeg)])).collect::<Vec<_>>() }),
        Event::WebWhole { notebook, on } => json!({ "t": "web_whole", "notebook": notebook, "on": on }),
        Event::WebMark { notebook, guest, mark } => json!({ "t": "web_mark", "notebook": notebook, "guest": guest, "mark": mark }),
        // The browser's lists changed through an own device (pkg2 T): the app merges them in.
        Event::Browser { data } => json!({ "t": "browser", "data": String::from_utf8_lossy(data) }),
        // pkg2 V: someone steers a video of the notebook ("Gemeinsam schauen").
        Event::Watch { device, guest, watch } => json!({ "t": "watch", "device": device, "guest": guest, "watch": watch }),
        // pkg G: own devices working together.
        Event::Now { device, data } => json!({ "t": "now", "device": device, "now": serde_json::from_slice::<serde_json::Value>(data).unwrap_or_default() }),
        Event::Settings => json!({ "t": "settings" }),
        Event::Knock { device, name } => json!({ "t": "knock", "device": device, "name": name }),
        Event::Renamed { device, by, name } => json!({ "t": "renamed", "device": device, "by": by, "name": name }),
        Event::OpenAt { device, notebook, sheet, viewport, zoom } => json!({ "t": "open_at", "device": device, "notebook": notebook, "sheet": sheet, "viewport": viewport, "zoom": zoom }),
        Event::Friends { news } => json!({ "t": "friends", "news": news }),
        // Sent from the event callback once it is on the clipboard (with "clip").
        Event::Copied { .. } => return None,
        Event::Together { device, notebook, mode, on } => json!({ "t": "together", "device": device, "notebook": notebook, "mode": mode, "on": on }),
    };
    Some(v.to_string())
}

/// pkg G: something copied on an own device, for the windows (core `together::Copied::wire`),
/// `clip` whether it went onto the system clipboard.
fn copied_json(device: &str, name: &str, c: &n0te_core::together::Copied, clip: bool) -> serde_json::Value {
    let mut v = c.wire();
    v["t"] = "copied".into();
    v["device"] = device.into();
    v["name"] = name.into();
    v["clip"] = clip.into();
    v
}

/// Where a device's screenshot lands (the service's scratch folder, next to the socket).
fn shot_path(device: &str) -> PathBuf {
    let short: String = device.chars().take(10).collect();
    paths::runtime_dir().join(format!("n0te-shot-{short}.jpg"))
}

/// Writes a file only this user can read.
fn write_private(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    o.mode(0o600);
    o.open(&tmp)?.write_all(data)?;
    std::fs::rename(tmp, path)
}

/// This device's name on the user's other devices: the one given in SETTINGS ("Name dieses
/// Geräts", [`name_file`]), else the app's default ([`NAME`], `$N0TE_DEVICE_NAME`, "Laptop").
fn device_name() -> String {
    saved_name().unwrap_or_else(default_name)
}

fn default_name() -> String {
    if let Some(n) = NAME.get() {
        return n.clone();
    }
    std::env::var("N0TE_DEVICE_NAME").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Laptop".to_string())
}

/// Where a name the user gave this device is kept (beside the library's device key).
fn name_file() -> PathBuf {
    paths::library_root().join("device-name.txt")
}

fn saved_name() -> Option<String> {
    std::fs::read_to_string(name_file()).ok().map(|s| clean_name(&s)).filter(|s| !s.is_empty())
}

/// A device name as it is kept and sent: one line, no control characters, at most 64 characters.
fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(64).collect()
}

pub type Res<T> = std::result::Result<T, String>;

/// The device name the service announces when the app that runs it says so (the iPad app:
/// "iPad"); else `$N0TE_DEVICE_NAME`, else "Laptop".
static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Runs the service inside an app (iOS, where no other process may run): the engine, its
/// checkpoints and its endpoint, until the process ends. Call it on a thread of its own; it
/// returns at once with an error when a service already runs for this library.
pub fn run_in_app(device_name: &str) -> Res<()> {
    let _ = NAME.set(device_name.to_string());
    service()
}

/// The app the service runs in is in front, or not (iOS): behind, friends' connections are closed,
/// iOS stops them within seconds anyway. Never waits.
pub fn friends_awake(on: bool) {
    if let Some(e) = ENGINE.get() {
        e.friends_awake(on);
    }
}

pub(crate) fn log(msg: &str) {
    eprintln!("{msg}");
    log_file(msg);
}

/// Windows and iOS: the service has no console, so it also keeps a log file.
pub fn log_file(msg: &str) {
    #[cfg(any(windows, target_os = "ios"))]
    if let Some(f) = LOG_FILE.get()
        && let Ok(mut f) = f.lock()
    {
        let _ = writeln!(f, "{msg}");
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    let _ = msg;
}

/// The service's log on Windows and iOS: `n0te-sync.log` in its scratch folder, new at every
/// start.
#[cfg(any(windows, target_os = "ios"))]
static LOG_FILE: std::sync::OnceLock<std::sync::Mutex<std::fs::File>> = std::sync::OnceLock::new();

/// `autostart on|off|status`: the service at login. Windows: a value `n0te-sync` under
/// HKCU\Software\Microsoft\Windows\CurrentVersion\Run (`"…\n0te-sync.exe" run`).
pub fn autostart(what: Option<&str>) -> Res<i32> {
    #[cfg(windows)]
    {
        use n0te_platform::autostart;
        const NAME: &str = "n0te-sync";
        match what {
            Some("on") => {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let mut line = std::ffi::OsString::from("\"");
                line.push(exe.as_os_str());
                line.push("\" run");
                autostart::enable(NAME, &line).map_err(|e| e.to_string())?;
                println!("Startet bei der Anmeldung: {}", line.to_string_lossy());
            }
            Some("off") => {
                autostart::disable(NAME).map_err(|e| e.to_string())?;
                println!("Startet nicht mehr bei der Anmeldung.");
            }
            None | Some("status") => match autostart::get(NAME).map_err(|e| e.to_string())? {
                Some(line) => println!("an: {}", line.to_string_lossy()),
                None => println!("aus"),
            },
            Some(other) => return Err(format!("autostart on|off|status, nicht {other}")),
        }
        Ok(0)
    }
    #[cfg(not(windows))]
    {
        let _ = what;
        println!("Den Dienst startet hier systemd: systemctl --user enable --now n0te-sync");
        Ok(0)
    }
}

fn describe(e: &Event) -> Option<String> {
    Some(match e {
        Event::RemoteChanged { notebook, index, sheets } => format!("geändert: {notebook}{}{}", if *index { " (Gliederung)" } else { "" }, if sheets.is_empty() { String::new() } else { format!(" {} Seite(n)", sheets.len()) }),
        Event::BlobArrived { id } => format!("Datei angekommen: {}", &id[..12.min(id.len())]),
        Event::DeviceOnline { device } => format!("verbunden: {} ({})", device.name, short(&device.id)),
        Event::DeviceOffline { id } => format!("getrennt: {}", short(id)),
        Event::Paired { device } => format!("gekoppelt: {} ({})", device.name, short(&device.id)),
        Event::GuestJoined { notebook, name, .. } => format!("Gast im Notizbuch: {name} → {notebook}"),
        Event::GuestLeft { notebook, .. } => format!("Gast nicht mehr im Notizbuch: {notebook}"),
        Event::RoleChanged { notebook, write } => format!("Rechte geändert: {notebook} → {}", if *write { "lesen & schreiben" } else { "nur lesen" }),
        Event::GuestWaiting { name, notebook, device, on: true, .. } => format!("{name} wartet auf Einlass in {notebook} (n0te-sync admit {device})"),
        Event::GuestWaiting { name, on: false, .. } => format!("{name} wartet nicht mehr"),
        Event::JoinWaiting { owner } => format!("Warte, bis {owner} dich hereinlässt …"),
        Event::Summoned { notebook, .. } => format!("Zum Besitzer geholt: {notebook}"),
        Event::Led { notebook, on, .. } => format!("{}: {notebook}", if *on { "Der Besitzer führt" } else { "Der Besitzer führt nicht mehr" }),
        Event::AccessRevoked { notebook } => format!("Zugriff widerrufen: {notebook}"),
        Event::HostOnline { notebook, online } => format!("Besitzer {}: {notebook}", if *online { "verbunden" } else { "getrennt" }),
        Event::SyncError { message } => format!("Fehler: {message}"),
        Event::CloudChanged => return None,
        Event::OpenRequest { notebook, .. } => format!("Öffnen angefragt: {notebook}"),
        Event::OpenBeside { notebook, sheet, .. } => format!("Daneben öffnen angefragt: {notebook} / {sheet}"),
        _ => return None,
    })
}

/// The cloud status for a shared record: no e-mail addresses or folder paths.
fn redact(json: &str) -> String {
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(json) else { return String::new() };
    if let Some(list) = v["accounts"].as_array_mut() {
        for a in list {
            for k in ["label", "path"] {
                if let Some(s) = a[k].as_str() {
                    a[k] = serde_json::json!(n0te_cloud::oauth::mask_email(s));
                }
            }
        }
    }
    v.to_string()
}

fn short(id: &str) -> &str {
    &id[..10.min(id.len())]
}

/// The service: engine + checkpoints + command socket.
pub fn service() -> Res<()> {
    // The iPad runs the service inside the app: the record keeps the app's name there.
    #[cfg(not(target_os = "ios"))]
    n0te_platform::diag::init(None, "sync");
    let root = paths::library_root();
    std::fs::create_dir_all(root.join("sync")).map_err(|e| e.to_string())?;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(root.join("sync").join("service.lock")).map_err(|e| e.to_string())?;
    if lock.try_lock().is_err() {
        return Err("läuft schon".into());
    }
    #[cfg(any(windows, target_os = "ios"))]
    {
        let dir = paths::runtime_dir();
        if std::fs::create_dir_all(&dir).is_ok()
            && let Ok(f) = std::fs::File::create(dir.join("n0te-sync.log"))
        {
            let _ = LOG_FILE.set(std::sync::Mutex::new(f));
        }
    }
    let mut opts = EngineOptions::new(device_name());
    // Tests: no relays, no address lookup.
    opts.local_only = std::env::var_os("N0TE_SYNC_LOCAL_ONLY").is_some();
    let _ = SUBS.set(std::sync::Mutex::new(Vec::new()));
    opts.listener = Some(Arc::new(|e: Event| {
        if let Event::LatexRequest { device, id, png } = &e {
            // Handwriting from the tablet: read it here, answer when done.
            let (device, id, png) = (device.clone(), *id, png.clone());
            std::thread::spawn(move || {
                let r = recognize::recognize(&png);
                for _ in 0..50 {
                    if let Some(engine) = ENGINE.get() {
                        let _ = match &r {
                            Ok((latex, eng)) => engine.send_latex_result(&device, id, latex, eng, None),
                            Err(err) => engine.send_latex_result(&device, id, "", "", Some(err)),
                        };
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
        }
        if let Event::Clip { device, name, png } = &e {
            // A picture sent from an own device: onto this computer's clipboard (also while the
            // n0te window isn't open); the windows hear whether it worked.
            let ok = n0te_platform::clipboard::put_png(png);
            log(&if ok { format!("Bild von {name} in der Zwischenablage") } else { format!("Bild von {name}: Zwischenablage ging nicht") });
            broadcast(serde_json::json!({ "t": "clip", "device": device, "name": name, "ok": ok }).to_string());
        }
        // pkg G: something copied on an own device: onto this computer's clipboard when
        // "Kopiertes auf allen Geräten einfügen" is on (a thread of its own: the tools take a
        // moment), then to the windows (n0te's own paste takes the ink).
        if let Event::Copied { device, name, copied } = &e {
            let (device, name, copied) = (device.clone(), name.clone(), copied.clone());
            std::thread::spawn(move || {
                let everywhere = ENGINE.get().is_none_or(|e| e.clip_everywhere());
                let ok = everywhere && n0te_platform::clipboard::put(&copied.png, &copied.text);
                if everywhere {
                    log(&if ok { format!("Kopiertes von {name} in der Zwischenablage") } else { format!("Kopiertes von {name}: Zwischenablage ging nicht") });
                }
                broadcast(copied_json(&device, &name, &copied, ok).to_string());
            });
        }
        // pkg G: another own device renamed this one: kept for the next start.
        if let Event::Renamed { name, by, .. } = &e {
            let name = clean_name(name);
            if !name.is_empty() && write_private(&name_file(), name.as_bytes()).is_ok() {
                log(&format!("{by} hat dieses Gerät umbenannt: {name}"));
            }
        }
        if let Event::Screenshot { device, image } = &e {
            // For `n0te-sync screenshot`: next to the socket, only for this user.
            let _ = write_private(&shot_path(device), image);
        }
        if let Some(s) = describe(&e) {
            log(&s);
        }
        if let Some(line) = event_json(&e) {
            broadcast(line);
        }
    }));
    let engine = Arc::new(Engine::start(&root, opts).map_err(|e| e.to_string())?);
    let _ = ENGINE.set(engine.clone());
    log(&format!("n0te-sync {} · Bibliothek {} · Gerät {}", env!("CARGO_PKG_VERSION"), root.display(), engine.node_id()));

    // Checkpoints: now and every 5 minutes.
    let hist = engine.clone();
    std::thread::spawn(move || loop {
        let pass = hist.checkpoint();
        for (nb, _) in &pass.written {
            log(&format!("Stand gesichert: {nb}"));
        }
        for (nb, err) in &pass.failed {
            log(&format!("Sicherung fehlgeschlagen ({nb}): {err}"));
        }
        std::thread::sleep(Duration::from_secs(300));
    });

    let endpoint = Endpoint::service();
    let listener = Listener::bind(&endpoint).map_err(|e| format!("{endpoint}: {e}"))?;
    for conn in listener.incoming().flatten() {
        let engine = engine.clone();
        std::thread::spawn(move || {
            let _ = serve(&engine, conn);
        });
    }
    drop(lock);
    Ok(())
}

fn serve(engine: &Engine, conn: Stream) -> std::io::Result<()> {
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let args: Vec<String> = serde_json::from_str(&line).unwrap_or_default();
    if args.first().map(String::as_str) == Some("session") {
        return session(engine, conn, reader);
    }
    let reply = match dispatch(engine, &args) {
        Ok(out) => serde_json::json!({ "ok": true, "out": out }),
        Err(e) => serde_json::json!({ "ok": false, "out": e }),
    };
    let mut w = conn;
    writeln!(w, "{reply}")
}

/// How often a GUI session hears from the service when nothing happens (`{"t":"beat"}`): an app
/// that hears nothing for much longer connects again.
pub const SESSION_BEAT: Duration = Duration::from_secs(5);

/// A GUI session: the app sends live commands (one JSON array per line, no replies) and gets
/// every engine event as a JSON line, until either side closes. `["open", nb…]` says which
/// notebooks this app has open (all of them each time; forgotten when the session ends).
fn session(engine: &Engine, conn: Stream, reader: BufReader<Stream>) -> std::io::Result<()> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let app = format!("app-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(subs) = SUBS.get() {
        subs.lock().expect("subs").push(tx.clone());
    }
    // A hello with this device's id, so the app can tell its own echo apart.
    // ("beats": this service beats and takes `open-notebooks`, from 0.49 on.)
    let _ = tx.send(serde_json::json!({ "t": "hello", "node": engine.node_id(), "beats": true }).to_string());
    let mut w = conn.try_clone()?;
    let writer = std::thread::spawn(move || {
        let beat = serde_json::json!({ "t": "beat" }).to_string();
        loop {
            let line = match rx.recv_timeout(SESSION_BEAT) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => beat.clone(),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            if writeln!(w, "{line}").is_err() {
                break;
            }
        }
    });
    for line in reader.lines() {
        let Ok(line) = line else { break };
        let args: Vec<String> = serde_json::from_str(&line).unwrap_or_default();
        if args.first().map(String::as_str) == Some("open-notebooks") {
            engine.set_open(&app, &args[1..]);
            continue;
        }
        if let Err(err) = dispatch(engine, &args) {
            let _ = tx.send(serde_json::json!({ "t": "error", "message": err }).to_string());
        }
    }
    engine.set_open(&app, &[]);
    drop(tx);
    let _ = conn.shutdown();
    let _ = writer.join();
    Ok(())
}

/// A CLI command: through the service if it runs, else with a short-lived engine.
pub fn client(args: &[String]) -> Res<i32> {
    if let Ok(mut s) = Stream::connect(&Endpoint::service()) {
        writeln!(s, "{}", serde_json::to_string(args).expect("json")).map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&line).map_err(|_| "keine Antwort vom Dienst".to_string())?;
        let out = v["out"].as_str().unwrap_or_default();
        return if v["ok"].as_bool() == Some(true) {
            println!("{out}");
            Ok(0)
        } else {
            Err(out.to_string())
        };
    }
    let (tx, rx) = mpsc::channel::<Event>();
    let mut opts = EngineOptions::new(device_name());
    // Tests: no relays, no address lookup.
    opts.local_only = std::env::var_os("N0TE_SYNC_LOCAL_ONLY").is_some();
    let tx = std::sync::Mutex::new(tx);
    opts.listener = Some(Arc::new(move |e| {
        let _ = tx.lock().expect("tx").send(e);
    }));
    let engine = Engine::start(paths::library_root(), opts).map_err(|e| e.to_string())?;
    let out = dispatch(&engine, args)?;
    println!("{out}");
    match args[0].as_str() {
        // Without the service: stay up until the other side paired, then sync a moment.
        "pair-code" => {
            eprintln!("(Dienst läuft nicht: warte bis zu 10 Minuten auf das andere Gerät …)");
            let deadline = Instant::now() + Duration::from_secs(600);
            while let Some(left) = deadline.checked_duration_since(Instant::now()) {
                if let Ok(e) = rx.recv_timeout(left)
                    && let Event::Paired { device } = &e
                {
                    eprintln!("gekoppelt: {}", device.name);
                    settle(&rx, Duration::from_secs(20));
                    break;
                }
            }
        }
        "accept" | "join" => settle(&rx, Duration::from_secs(30)),
        _ => {}
    }
    Ok(0)
}

/// Lets the first sync run: until nothing changed for 3 s (at most `max`).
fn settle(rx: &mpsc::Receiver<Event>, max: Duration) {
    let deadline = Instant::now() + max;
    let mut quiet_since = Instant::now();
    while Instant::now() < deadline && quiet_since.elapsed() < Duration::from_secs(3) {
        if let Ok(e) = rx.recv_timeout(Duration::from_millis(250)) {
            if let Some(s) = describe(&e) {
                eprintln!("{s}");
            }
            quiet_since = Instant::now();
        }
    }
}

fn dispatch(engine: &Engine, args: &[String]) -> Res<String> {
    let arg = |i: usize, what: &str| args.get(i).cloned().ok_or_else(|| format!("fehlt: {what}"));
    let e = |r: crate::Error| r.to_string();
    Ok(match args.first().map(String::as_str).unwrap_or("status") {
        "pair-code" => engine.pair_code().map_err(e)?,
        "accept" => {
            let d = engine.accept_pair(&arg(1, "Code")?).map_err(e)?;
            format!("Gekoppelt mit {} ({})", d.name, short(&d.id))
        }
        "devices" => {
            let list = engine.devices();
            if list.is_empty() {
                "Keine gekoppelten Geräte. `n0te-sync pair-code` erzeugt einen Code.".into()
            } else {
                list.iter().map(|d| format!("{} {:<14} {}  {}", if d.online { "●" } else { "○" }, d.name, d.id, if d.last_seen > 0 { format!("zuletzt {}", local_time(d.last_seen)) } else { String::new() })).collect::<Vec<_>>().join("\n")
            }
        }
        "status" => {
            let s = engine.status();
            let mut out = vec![format!("Gerät {}", s.node_id)];
            out.push(match &s.relay {
                Some(r) => format!("  Netz: Relay {r} · {} direkte Adressen", s.direct_addrs),
                None => format!("  Netz: kein Relay (nur direkt/LAN) · {} direkte Adressen", s.direct_addrs),
            });
            out.extend(s.devices.iter().map(|d| format!("  {} {} ({})", if d.online { "●" } else { "○" }, d.name, short(&d.id))));
            out.extend(s.guests.iter().map(|g| format!("  Gast {} → {}", g.name, g.notebook)));
            out.extend(s.joined.iter().map(|j| format!("  beigetreten: {} von {}{}", j.title, j.owner_name, if j.revoked { " (widerrufen)" } else if j.online { " ●" } else { "" })));
            out.extend(s.last_sync.iter().map(|(nb, t)| format!("  {nb}: zuletzt {}", local_time(*t))));
            out.join("\n")
        }
        "invite" => {
            let nb = arg(1, "Notizbuch-ID")?;
            let rw = args.iter().any(|a| a == "--rw");
            let days = args.iter().position(|a| a == "--days").and_then(|i| args.get(i + 1)).and_then(|d| d.parse::<u64>().ok());
            let expires = days.map(|d| crate::proto::now_secs() + d * 86_400).unwrap_or(0);
            let opts = crate::InviteOptions {
                approve: args.iter().any(|a| a == "--approve"),
                single: args.iter().any(|a| a == "--single"),
                pin: args.iter().position(|a| a == "--pin").and_then(|i| args.get(i + 1)).cloned(),
                person: args.iter().any(|a| a == "--person"),
            };
            engine.create_invite_with(&nb, if rw { Role::ReadWrite } else { Role::Read }, expires, opts).map_err(e)?
        }
        "invites" => engine
            .list_invites()
            .iter()
            .map(|i| format!("{}  {:<20} {:?}{}{}{}{}{}  {} verbunden", i.id, i.title, i.role, if i.revoked { " widerrufen" } else { "" }, if i.expires > 0 { format!(" bis {}", local_time(i.expires)) } else { String::new() }, if i.approve { " · bestätigen" } else { "" }, if i.single { " · ein Gerät" } else if i.person { " · eine Person" } else { "" }, if i.pin.is_some() { " · PIN" } else { "" }, i.online))
            .collect::<Vec<_>>()
            .join("\n"),
        "revoke" => {
            engine.revoke(&arg(1, "Einladungs-ID")?).map_err(e)?;
            "Widerrufen.".into()
        }
        // set-role <invite> read|write
        "set-role" => {
            let id = arg(1, "Einladungs-ID")?;
            let write = matches!(arg(2, "read|write")?.as_str(), "write" | "rw");
            engine.set_role(&id, if write { Role::ReadWrite } else { Role::Read }).map_err(e)?;
            if write { "Gäste dürfen jetzt schreiben.".into() } else { "Gäste dürfen jetzt nur lesen.".into() }
        }
        // set-name <name>: the person's name for guests, owners and invite links (applies at
        // once, kept for the next start); empty: the device's name again
        "set-name" => {
            engine.set_names(None, Some(&args[1..].join(" ")));
            "OK".into()
        }
        // set-device-name <name>: what this device is called on the user's other devices
        // (applies at once, kept for the next start); empty: the default again ("Laptop")
        "set-device-name" => {
            let name = clean_name(&args[1..].join(" "));
            if name.is_empty() {
                match std::fs::remove_file(name_file()) {
                    Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.to_string()),
                    _ => {}
                }
            } else {
                write_private(&name_file(), name.as_bytes()).map_err(|err| err.to_string())?;
            }
            engine.set_names(Some(&device_name()), None);
            "OK".into()
        }
        // name-json: the names, and a person's name a paired device has (a suggestion)
        "name-json" => {
            let (device, person) = engine.names();
            serde_json::json!({ "device": device, "person": person, "hint": engine.person_hint() }).to_string()
        }
        // share-view on|off: whether guests see where this laptop looks
        "share-view" => {
            engine.set_share_view(arg(1, "on|off")? != "off");
            "OK".into()
        }
        // Per notebook how far it got to the other devices and the cloud (the library's mark).
        "sync-json" => serde_json::to_string(&engine.sync_states().iter().map(|s| serde_json::json!({ "notebook": s.notebook, "verdict": s.verdict(), "synced": s.synced, "behind": s.behind, "syncing": s.syncing, "cloud": s.cloud })).collect::<Vec<_>>()).unwrap_or_default(),
        "guests-json" => serde_json::to_string(&engine.status().guests.iter().map(|g| serde_json::json!({ "invite": g.invite, "notebook": g.notebook, "name": g.name, "device": g.device, "write": g.role == Role::ReadWrite, "via": g.via })).collect::<Vec<_>>()).unwrap_or_default(),
        "set-expiry" => {
            let id = arg(1, "Einladungs-ID")?;
            let days: u64 = arg(2, "Tage (0 = ohne Ablauf)")?.parse().map_err(|_| "Tage als Zahl".to_string())?;
            engine.set_expiry(&id, if days == 0 { 0 } else { crate::proto::now_secs() + days * 86_400 }).map_err(e)?;
            if days == 0 { "Ohne Ablauf.".into() } else { format!("Gilt noch {days} Tag(e).") }
        }
        "set-options" => {
            let id = arg(1, "Einladungs-ID")?;
            let (approve, single) = (args.iter().any(|a| a == "--approve"), args.iter().any(|a| a == "--single"));
            engine.set_invite_options(&id, approve, single).map_err(e)?;
            format!("Bestätigen: {} · nur ein Gerät: {}", if approve { "an" } else { "aus" }, if single { "an" } else { "aus" })
        }
        "set-pin" => {
            let id = arg(1, "Einladungs-ID")?;
            let pin = arg(2, "PIN oder off")?;
            engine.set_pin(&id, if pin == "off" { None } else { Some(pin.as_str()) }).map_err(e)?;
            if pin == "off" { "Ohne PIN.".into() } else { format!("PIN: {pin}") }
        }
        "admit" | "deny" => {
            engine.admit(&arg(1, "Geräte-ID")?, args[0] == "admit").map_err(e)?;
            if args[0] == "admit" { "Hereingelassen.".into() } else { "Abgewiesen.".into() }
        }
        "remove-guest" => {
            engine.remove_guest(&arg(1, "Geräte-ID")?).map_err(e)?;
            "Entfernt: das Gerät kommt mit dieser Einladung nicht mehr herein.".into()
        }
        "allow-again" => {
            engine.allow_again(&arg(1, "Einladungs-ID")?, &arg(2, "Geräte-ID")?).map_err(e)?;
            "Darf wieder herein.".into()
        }
        // summon <notebook> <sheet> x0 y0 x1 y1 [device]: guests' views to this one
        "summon" => {
            let f = |i: usize| args.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            let n = engine.summon(&arg(1, "Notizbuch")?, args.get(7).map(String::as_str), &arg(2, "Seite")?, [f(3), f(4), f(5), f(6)]).map_err(e)?;
            if n == 1 { "Gast geholt.".into() } else { format!("{n} Gäste geholt.") }
        }
        // lead <notebook> on|off [device]: guests (all, or one) follow this device's view and
        // can't stop it; off lets them go
        "lead" => {
            let on = arg(2, "on|off")? != "off";
            engine.set_lead(&arg(1, "Notizbuch")?, args.get(3).map(String::as_str), on).map_err(e)?;
            if on { "Gäste folgen dir.".into() } else { "Gäste folgen dir nicht mehr.".into() }
        }
        // leads-json <notebook>: whom this device leads there (all, guests one by one)
        "leads-json" => {
            let (all, guests) = engine.leading(&arg(1, "Notizbuch")?);
            serde_json::json!({ "all": all, "guests": guests }).to_string()
        }
        "waiting-json" => serde_json::to_string(&engine.status().waiting.iter().map(|g| serde_json::json!({ "invite": g.invite, "notebook": g.notebook, "name": g.name, "device": g.device, "write": g.role == Role::ReadWrite })).collect::<Vec<_>>()).unwrap_or_default(),
        // invite-info-json <link>: what a link says before joining (1.0's join dialog)
        "invite-info-json" => {
            let f = crate::proto::invite_facts(&args[1..].join(" ")).map_err(e)?;
            serde_json::json!({ "title": f.title, "owner": f.owner_name, "write": f.write, "expires": f.expires, "pin": f.pin, "approve": f.approve, "person": f.person }).to_string()
        }
        "join" => {
            let pin = args.iter().position(|a| a == "--pin").and_then(|i| args.get(i + 1)).cloned();
            let nb = engine.join_with(&arg(1, "Link")?, pin.as_deref()).map_err(e)?;
            format!("Beigetreten: {nb}")
        }
        "leave" => {
            engine.leave(&arg(1, "Einladungs-ID")?).map_err(e)?;
            "Verlassen (die Kopie hier bleibt).".into()
        }
        "remove-device" => {
            engine.remove_device(&arg(1, "Geräte-ID")?).map_err(e)?;
            "Entkoppelt.".into()
        }
        "history" => {
            let list = engine.history(&arg(1, "Notizbuch-ID")?);
            if list.is_empty() {
                "Noch keine Stände.".into()
            } else {
                list.iter().map(|c| format!("{}  {}  {} KB", c.at, local_time(c.at), c.size / 1024)).collect::<Vec<_>>().join("\n")
            }
        }
        "restore" => {
            let at: u64 = arg(2, "Zeitpunkt")?.parse().map_err(|_| "Zeitpunkt: Unix-Sekunden aus `history`".to_string())?;
            let id = engine.restore_as_copy(&arg(1, "Notizbuch-ID")?, at).map_err(e)?;
            format!("Wiederhergestellt als neues Notizbuch {id}")
        }
        "checkpoint" => {
            let p = engine.checkpoint();
            format!("{} gesichert, {} fehlgeschlagen, {} alte entfernt", p.written.len(), p.failed.len(), p.removed)
        }
        // The cloud (JSON in and out; see n0te_cloud::Cloud::command): `cloud status`,
        // `cloud connect google`, `cloud backup-now google-1` …
        "friends" => serde_json::to_string(&engine.friends_command(&args[1..]).map_err(e)?).unwrap_or_default(),
        "cloud" => serde_json::to_string(&engine.cloud_command(&args[1..]).map_err(e)?).unwrap_or_default(),
        // Test mode: on/off for every process of n0te here, or the record as a zip (JSON).
        "diag" => match args.get(1).map(String::as_str).unwrap_or("status") {
            // on [minutes]: with a time limit (the apps write the switch themselves; this keeps it).
            "on" | "off" => {
                match args.get(2).and_then(|m| m.parse::<u64>().ok()) {
                    Some(m) if args[1] == "on" => n0te_platform::diag::set_enabled_for(true, m),
                    _ => n0te_platform::diag::set_enabled(args[1] == "on"),
                }
                .map_err(|e| e.to_string())?;
                serde_json::json!({ "on": n0te_platform::diag::enabled() }).to_string()
            }
            "export" => {
                let dir = args.get(2).map(std::path::PathBuf::from).or_else(paths::downloads).unwrap_or_else(|| paths::cache_dir());
                let status = engine.cloud_command(&["status".to_string()]).map(|v| v.to_string()).unwrap_or_default();
                let extra = vec![("sync-status.txt".to_string(), dispatch(engine, &["status".into()]).unwrap_or_default().into_bytes()), ("cloud-status.json".to_string(), redact(&status).into_bytes())];
                let path = n0te_platform::diag::export(&dir, &extra).map_err(|e| e.to_string())?;
                serde_json::json!({ "path": path }).to_string()
            }
            _ => {
                let (events, frames, bytes) = n0te_platform::diag::summary();
                serde_json::json!({ "on": n0te_platform::diag::enabled(), "events": events, "frames": frames, "bytes": bytes, "dir": n0te_platform::diag::dir() }).to_string()
            }
        },
        // For apps (JSON).
        "devices-json" => serde_json::to_string(&engine.devices().iter().map(|d| serde_json::json!({ "id": d.id, "name": d.name, "online": d.online, "last_seen": d.last_seen })).collect::<Vec<_>>()).unwrap_or_default(),
        "invites-json" => serde_json::to_string(
            &engine
                .list_invites()
                .iter()
                .map(|i| {
                    serde_json::json!({
                        "id": i.id, "notebook": i.notebook, "title": i.title, "rw": i.role == Role::ReadWrite, "revoked": i.revoked,
                        "expires": i.expires, "days": i.days, "online": i.online, "link": i.link, "approve": i.approve, "single": i.single, "pin": i.pin, "person": i.person,
                        "members": i.members, "banned": i.banned.iter().map(|b| serde_json::json!({ "device": b.device, "name": b.name })).collect::<Vec<_>>()
                    })
                })
                .collect::<Vec<_>>(),
        )
        .unwrap_or_default(),
        "joined-json" => serde_json::to_string(&engine.joined().iter().map(|j| serde_json::json!({ "invite": j.invite, "notebook": j.notebook, "title": j.title, "owner": j.owner_name, "owner_id": j.owner, "owner_name": j.owner_name, "write": j.role == Role::ReadWrite, "online": j.online, "revoked": j.revoked, "live": j.live })).collect::<Vec<_>>()).unwrap_or_default(),
        "node" => engine.node_id(),
        // browser-put <json>: the app's browser lists (core websync); answers everything kept (pkg2 T).
        "browser-put" => String::from_utf8(engine.browser_put(arg(1, "Listen")?.as_bytes()).map_err(e)?).unwrap_or_default(),
        "browser-get" => String::from_utf8(engine.browser_get()).unwrap_or_default(),
        // Live (sessions): presence, stroke samples, open / follow requests.
        "presence" => {
            let f = |i: usize| args.get(i).and_then(|v| v.parse::<f32>().ok());
            let sheet = args.get(2).filter(|s| !s.is_empty()).map(String::as_str);
            let viewport = [f(3).unwrap_or(0.0), f(4).unwrap_or(0.0), f(5).unwrap_or(0.0), f(6).unwrap_or(0.0)];
            let laser = match (f(8), f(9)) {
                (Some(x), Some(y)) => Some([x, y]),
                _ => None,
            };
            engine.send_presence(&arg(1, "Notizbuch")?, sheet, viewport, f(7).unwrap_or(1.0), laser);
            String::new()
        }
        "live" => {
            let num = |i: usize| args.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let brush = LiveBrush { width: num(5) as f32, thinning: num(6) as f32, color: num(7) as u32, kind: num(8) as u8 };
            let samples: Vec<u8> = args.get(9).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
            engine.send_live_stroke(&arg(1, "Notizbuch")?, &arg(2, "Blatt")?, num(3) as u64, num(4) as u32, brush, &samples, args.get(10).is_some_and(|d| d == "1"));
            String::new()
        }
        // latex <png>: handwriting to LaTeX with the recognizers the tablet uses (for tests).
        "latex" => {
            let png = std::fs::read(arg(1, "PNG")?).map_err(|e| e.to_string())?;
            let (latex, engine) = recognize::recognize(&png)?;
            format!("{latex}\n({engine})")
        }
        // clip <device> <png>: the picture onto that own device's clipboard ("Senden")
        "clip" => {
            let png = std::fs::read(arg(2, "PNG")?).map_err(|e| e.to_string())?;
            engine.send_clip(&arg(1, "Gerät")?, &png).map_err(e)?;
            "Gesendet.".into()
        }
        // screenshot <device>: a picture of n0te on that own device (path printed when it's in).
        "screenshot" => {
            let dev = arg(1, "Gerät")?;
            let path = shot_path(&dev);
            let before = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            engine.request_screenshot(&dev).map_err(e)?;
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                let now = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                if now.is_some() && now != before {
                    break path.display().to_string();
                }
                if Instant::now() > deadline {
                    return Err("kein Bild bekommen (ist n0te dort offen?)".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // cancel <notebook> <sheet> <stroke>: a stroke sent live won't be kept
        "cancel" => {
            engine.send_live_cancel(&arg(1, "Notizbuch")?, &arg(2, "Blatt")?, args.get(3).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0));
            String::new()
        }
        // laser <notebook> <sheet> <samples json array of [x, y, t_ms]> <down 1/0> [<colour> <size> <trail>]
        // (the look: 0xAARRGGBB as a number, times the standard size, "dot"/"short"/"long"/"keep")
        "laser" => {
            if let (Some(c), Some(s), Some(t)) = (args.get(5).and_then(|v| v.parse::<u32>().ok()), args.get(6).and_then(|v| v.parse::<f32>().ok()), args.get(7)) {
                engine.set_laser_look(n0te_core::laser::Pointer::new(c, s, n0te_core::laser::Trail::named(t)));
            }
            let samples: Vec<[f32; 3]> = args.get(3).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
            engine.send_laser(&arg(1, "Notizbuch")?, &arg(2, "Blatt")?, &samples, args.get(4).is_some_and(|d| d == "1"));
            String::new()
        }
        // erase <notebook> <sheet> <ids json array> <dabs json array of [x, y, r]>
        "erase" => {
            let ids: Vec<String> = args.get(3).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
            let dabs: Vec<[f32; 3]> = args.get(4).and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
            engine.send_live_erase(&arg(1, "Notizbuch")?, &arg(2, "Blatt")?, &ids, &dabs);
            String::new()
        }
        "open" => {
            engine.request_open(&arg(1, "Gerät")?, &arg(2, "Notizbuch")?).map_err(e)?;
            String::new()
        }
        // open-beside <device> <notebook> <sheet>: that page beside what the device shows.
        "open-beside" => {
            engine.request_open_beside(&arg(1, "Gerät")?, &arg(2, "Notizbuch")?, &arg(3, "Blatt")?).map_err(e)?;
            String::new()
        }
        "follow" => {
            engine.set_follow(&arg(1, "Gerät")?, args.get(2).is_some_and(|v| v == "1")).map_err(e)?;
            String::new()
        }
        // A browser page shared with the notebook's guests (see n0te_core::webshare):
        // web-share <notebook> on <url> <title> <w> <h> | web-share <notebook> off
        "web-share" => {
            let nb = arg(1, "Notizbuch")?;
            let page = (arg(2, "on|off")? == "on").then(|| {
                let n = |i: usize| args.get(i).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
                n0te_core::webshare::Page { url: args.get(3).cloned().unwrap_or_default(), title: args.get(4).cloned().unwrap_or_default(), w: n(5), h: n(6) }
            });
            engine.web_share(&nb, page);
            String::new()
        }
        // web-frame <notebook> <w> <h> <JPEG as base64>: a picture of the shared page
        "web-frame" => {
            let n = |i: usize| args.get(i).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            let jpeg = n0te_core::webshare::unbase64(&arg(4, "Bild")?).ok_or("Bild ist kein Base64")?;
            engine.web_frame(&arg(1, "Notizbuch")?, n(2), n(3), jpeg);
            String::new()
        }
        // web-state <notebook> <typing 1|0> <field: a guest's device id or ""> <typist: a name or "">:
        // the shared page's state for its viewers
        "web-state" => {
            let s = |i: usize| args.get(i).cloned().unwrap_or_default();
            engine.web_state(&arg(1, "Notizbuch")?, s(2) == "1", &s(3), &s(4));
            String::new()
        }
        // web-tiles <notebook> <w> <h> <json [[x, y, w, h, "JPEG as base64"], …]>: only the changed
        // parts of the next picture ("0": refused, send it whole)
        "web-tiles" => {
            let n = |i: usize| args.get(i).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            let parts: Vec<(u32, u32, u32, u32, String)> = serde_json::from_str(&arg(4, "Teile")?).map_err(|err| format!("Teile: {err}"))?;
            let tiles = parts.into_iter().map(|(x, y, w, h, b)| n0te_core::webshare::unbase64(&b).map(|jpeg| n0te_core::webshare::Tile { x, y, w, h, jpeg })).collect::<Option<Vec<_>>>().ok_or("Teil ist kein Base64")?;
            if engine.web_tiles(&arg(1, "Notizbuch")?, n(2), n(3), tiles) { "1".into() } else { "0".into() }
        }
        // web-watch <notebook> 1|0: this app shows the page shared there (its pictures come then)
        "web-watch" => {
            engine.web_watch(&arg(1, "Notizbuch")?, args.get(2).is_some_and(|v| v == "1"));
            String::new()
        }
        // web-input <notebook> <json WebInput>: as a guest with write rights, into the owner's page
        // ("0" when it couldn't go: no error, a gesture would report one per move)
        "web-input" => {
            let input: n0te_core::webshare::WebInput = serde_json::from_str(&arg(2, "Eingabe")?).map_err(|err| format!("Eingabe: {err}"))?;
            if engine.web_input(&arg(1, "Notizbuch")?, input) { "1".into() } else { "0".into() }
        }
        // web-mark <notebook> <json WebMark>: as a guest with write rights, a mark on the owner's
        // page ("0" when it couldn't go, as web-input)
        "web-mark" => {
            let mark: n0te_core::webmark::WebMark = serde_json::from_str(&arg(2, "Markierung")?).map_err(|err| format!("Markierung: {err}"))?;
            if engine.web_mark(&arg(1, "Notizbuch")?, mark) { "1".into() } else { "0".into() }
        }
        // pkg2 V: watch <json Watch>: "Gemeinsam schauen", where this device's video is
        "watch" => {
            let watch: n0te_core::video::player::Watch = serde_json::from_str(&arg(1, "Video")?).map_err(|err| format!("Video: {err}"))?;
            engine.send_watch(watch);
            String::new()
        }
        // web-json <notebook>: what is shared there, as known here (null: nothing)
        "web-json" => match engine.web_shared(&arg(1, "Notizbuch")?) {
            Some(w) => serde_json::json!({ "id": w.id, "url": w.page.url, "title": w.page.title, "w": w.page.w, "h": w.page.h, "by": w.by, "mine": w.mine, "watchers": w.watchers, "frames_sent": w.frames_sent }).to_string(),
            None => "null".into(),
        },
        // pkg G: own devices working together.
        // now <json>: what this device is doing (core together::Now)
        "now" => {
            engine.set_now(arg(1, "Stand")?.as_bytes()).map_err(e)?;
            String::new()
        }
        // nows-json: the other devices' last news, by device id
        "nows-json" => {
            let m: serde_json::Map<String, serde_json::Value> = engine.nows().into_iter().map(|(id, n)| (id, serde_json::from_slice(&n).unwrap_or_default())).collect();
            serde_json::Value::Object(m).to_string()
        }
        // pending-json: per own device how many changed pages it hasn't got yet
        "pending-json" => serde_json::Value::Object(engine.waiting().into_iter().map(|(id, n)| (id, serde_json::json!(n))).collect()).to_string(),
        // settings-put <app> <json Mine> → json Apply
        "settings-put" => String::from_utf8(engine.settings_put(&arg(1, "App")?, arg(2, "Einstellungen")?.as_bytes()).map_err(e)?).unwrap_or_default(),
        "settings-json" => String::from_utf8(engine.settings_state()).unwrap_or_default(),
        // settings-topic <app> <topic> 1|0: the same everywhere or each device's own
        "settings-topic" => String::from_utf8(engine.settings_topic(&arg(1, "App")?, &arg(2, "Thema")?, arg(3, "1|0")? == "1").map_err(e)?).unwrap_or_default(),
        // settings-key <app> <key> 1|0: "Gilt für" all devices or this one
        "settings-key" => String::from_utf8(engine.settings_key(&arg(1, "App")?, &arg(2, "Einstellung")?, arg(3, "1|0")? == "1")).unwrap_or_default(),
        // settings-switch <key> 1|0: "Zusammenarbeit"
        "settings-switch" => String::from_utf8(engine.settings_switch(&arg(1, "Schalter")?, arg(2, "1|0")? == "1")).unwrap_or_default(),
        "knock" => {
            engine.knock(&arg(1, "Gerät")?).map_err(e)?;
            "Angeklopft.".into()
        }
        // rename-device <device> <name …>
        "rename-device" => {
            engine.rename_device(&arg(1, "Gerät")?, &args[2..].join(" ")).map_err(e)?;
            "Umbenannt.".into()
        }
        // open-at <device> <notebook> <sheet> x0 y0 x1 y1 zoom
        "open-at" => {
            let f = |i: usize| args.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            engine.open_at(&arg(1, "Gerät")?, &arg(2, "Notizbuch")?, &args.get(3).cloned().unwrap_or_default(), [f(4), f(5), f(6), f(7)], f(8)).map_err(e)?;
            String::new()
        }
        // copied <json {png, text, ink, w, h}>: to every own device (their clipboards, n0te's paste)
        "copied" => {
            let v: serde_json::Value = serde_json::from_str(&arg(1, "Kopiertes")?).map_err(|err| format!("Kopiertes: {err}"))?;
            let c = n0te_core::together::Copied::from_wire(&v).ok_or("Kopiertes unlesbar")?;
            engine.send_copied(&c).map_err(e)?.to_string()
        }
        // together <device> <notebook> <mode 0|1|2> 1|0
        "together" => {
            let mode = arg(3, "Art")?.parse::<u8>().map_err(|_| "Art: 0, 1 oder 2".to_string())?;
            engine.set_together(&arg(1, "Gerät")?, &arg(2, "Notizbuch")?, mode, arg(4, "1|0")? == "1").map_err(e)?;
            String::new()
        }
        other => return Err(format!("unbekannter Befehl {other} (n0te-sync help)")),
    })
}
