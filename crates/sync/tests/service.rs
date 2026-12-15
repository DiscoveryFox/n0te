//! The service binary end to end: a GUI session on its unix socket gets engine events as JSON
//! lines and sends live commands; one-shot JSON queries work. (Unix: the socket sits in the
//! test's own `$XDG_RUNTIME_DIR`. The Windows pipe is covered by n0te-platform's ipc tests.)
#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use n0te_sync::{Engine, EngineOptions, Event};
use serde_json::Value;

fn root(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("n0te-svc-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(23)));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn request(sock: &Path, args: &[&str]) -> Value {
    let mut s = UnixStream::connect(sock).unwrap();
    writeln!(s, "{}", serde_json::to_string(args).unwrap()).unwrap();
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

fn recv_until<T>(rx: &mpsc::Receiver<T>, what: &str, mut f: impl FnMut(&T) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(25);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        if let Ok(v) = rx.recv_timeout(left)
            && f(&v)
        {
            return;
        }
    }
    panic!("timed out waiting for {what}");
}

struct Kill(std::process::Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

#[test]
fn gui_session_gets_events_and_sends_live_commands() {
    let (rt, laptop, tablet_root) = (root("rt"), root("laptop"), root("tablet"));
    let _svc = Kill(
        Command::new(env!("CARGO_BIN_EXE_n0te-sync"))
            .env("N0TE_LIBRARY", &laptop)
            .env("XDG_RUNTIME_DIR", &rt)
            .env("N0TE_SYNC_LOCAL_ONLY", "1")
            .env("N0TE_DEVICE_NAME", "Laptop")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("service binary"),
    );
    let sock = rt.join("n0te-sync.sock");
    let t0 = Instant::now();
    while !sock.exists() || UnixStream::connect(&sock).is_err() {
        assert!(t0.elapsed() < Duration::from_secs(20), "service socket");
        std::thread::sleep(Duration::from_millis(50));
    }

    // A GUI session: lines in a channel.
    let mut session = UnixStream::connect(&sock).unwrap();
    writeln!(session, "[\"session\"]").unwrap();
    let (tx, lines) = mpsc::channel::<Value>();
    let read = session.try_clone().unwrap();
    std::thread::spawn(move || {
        for l in BufReader::new(read).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&l) {
                let _ = tx.send(v);
            }
        }
    });
    // (A 0.49 service says it beats and takes `open-notebooks`.)
    recv_until(&lines, "hello", |v| v["t"] == "hello" && v["beats"] == true);

    // Pair a "tablet" engine with a code fetched over the socket.
    let code = request(&sock, &["pair-code"])["out"].as_str().unwrap().to_string();
    let (etx, tablet_events) = mpsc::channel::<Event>();
    let etx = Mutex::new(etx);
    let mut o = EngineOptions::new("Tablet");
    o.local_only = true;
    o.listener = Some(Arc::new(move |e| {
        let _ = etx.lock().unwrap().send(e);
    }));
    let tablet = Engine::start(&tablet_root, o).unwrap();
    tablet.accept_pair(&code).expect("pairing");
    recv_until(&lines, "paired/online", |v| v["t"] == "paired" || v["t"] == "online");
    let devices = request(&sock, &["devices-json"]);
    let list: Value = serde_json::from_str(devices["out"].as_str().unwrap()).unwrap();
    assert_eq!(list[0]["name"], "Tablet");

    // Tablet → GUI: presence arrives as a JSON line.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut got = false;
    while !got && Instant::now() < deadline {
        tablet.send_presence("nb1", Some("s1"), [1.0, 2.0, 300.0, 400.0], 1.5, Some([5.0, 6.0]));
        got = matches!(lines.recv_timeout(Duration::from_millis(300)), Ok(v) if v["t"] == "presence" && v["notebook"] == "nb1" && v["laser"][0] == 5.0);
    }
    assert!(got, "presence reached the GUI session");

    // GUI → tablet: an open request through the session.
    let tablet_id = tablet.node_id();
    writeln!(session, "{}", serde_json::to_string(&["open", tablet_id.as_str(), "nb1"]).unwrap()).unwrap();
    recv_until(&tablet_events, "open request", |e| matches!(e, Event::OpenRequest { notebook, .. } if notebook == "nb1"));

    // The laser with its look (colour, size, trail) through the session: the tablet is told.
    let green = n0te_core::laser::COLOURS[1];
    writeln!(session, "{}", serde_json::to_string(&["laser", "nb1", "s1", "[[1,2,3]]", "1", &green.to_string(), "1.6", "long"]).unwrap()).unwrap();
    recv_until(&tablet_events, "the laptop's laser look", |e| matches!(e, Event::LaserLook { colour, size, trail: 2, .. } if *colour == green && *size == 1.6));
    // And the tablet's look reaches the GUI as a JSON line.
    tablet.set_laser_look(n0te_core::laser::Pointer::new(green, 0.7, n0te_core::laser::Trail::Dot));
    tablet.send_laser("nb1", "s1", &[[1.0, 2.0, 3.0]], false);
    recv_until(&lines, "the tablet's laser look", |v| v["t"] == "laser_look" && v["who"] == tablet_id.as_str() && v["colour"] == green && v["trail"] == 0);
    // "Alle folgen mir" and one guest, as the apps ask for it and read it back.
    let leads = |nb: &str| -> Value { serde_json::from_str(request(&sock, &["leads-json", nb])["out"].as_str().unwrap()).unwrap() };
    assert_eq!(leads("nb1"), serde_json::json!({ "all": false, "guests": [] }));
    assert_eq!(request(&sock, &["lead", "nb1", "on"])["ok"], true);
    assert_eq!(request(&sock, &["lead", "nb1", "on", tablet_id.as_str()])["ok"], true);
    assert_eq!(leads("nb1"), serde_json::json!({ "all": true, "guests": [tablet_id] }));
    assert_eq!(request(&sock, &["lead", "nb1", "off"])["ok"], true);
    assert_eq!(request(&sock, &["lead", "nb1", "on", "kein-gerät"])["ok"], false);
    assert_eq!(leads("nb1")["all"], false);

    // A web page shared through the session: announced (to the tablet too), its pictures as
    // base64 reach a device that watches it; the tablet's page comes to the GUI as JSON lines.
    writeln!(session, "{}", serde_json::to_string(&["web-share", "nb1", "on", "https://example.org/", "Beispiel", "800", "600"]).unwrap()).unwrap();
    recv_until(&tablet_events, "the laptop's shared page", |e| matches!(e, Event::WebShare { on: true, url, w: 800, h: 600, .. } if url == "https://example.org/"));
    tablet.web_watch("nb1", true);
    let jpeg = vec![0xFF, 0xD8, 1, 2, 3, 0xFF, 0xD9];
    writeln!(session, "{}", serde_json::to_string(&["web-frame", "nb1", "2", "1", &n0te_core::webshare::base64(&jpeg)]).unwrap()).unwrap();
    recv_until(&tablet_events, "the laptop's picture", |e| matches!(e, Event::WebFrame { jpeg: j, w: 2, h: 1, .. } if *j == jpeg));
    let shared: Value = serde_json::from_str(request(&sock, &["web-json", "nb1"])["out"].as_str().unwrap()).unwrap();
    assert_eq!((shared["mine"].as_bool(), shared["watchers"].as_u64(), shared["title"].as_str()), (Some(true), Some(1), Some("Beispiel")));
    writeln!(session, "[\"web-share\",\"nb1\",\"off\"]").unwrap();
    recv_until(&tablet_events, "the laptop's page no longer shared", |e| matches!(e, Event::WebShare { on: false, .. }));
    tablet.web_share("nb2", Some(n0te_core::webshare::Page { url: "https://example.com/t".into(), title: "T".into(), w: 400, h: 300 }));
    recv_until(&lines, "the tablet's page as a JSON line", |v| v["t"] == "web_share" && v["notebook"] == "nb2" && v["on"] == true && v["w"] == 400);
    writeln!(session, "[\"web-watch\",\"nb2\",\"1\"]").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(tablet.web_frame("nb2", 1, 1, jpeg.clone()));
    recv_until(&lines, "the tablet's picture as base64", |v| v["t"] == "web_frame" && v["notebook"] == "nb2" && v["jpeg"].as_str().and_then(n0te_core::webshare::unbase64).is_some_and(|j| j == jpeg));

    // The notebooks open in this app: taken (no error), and the session beats while quiet.
    writeln!(session, "[\"open-notebooks\",\"nb1\",\"nb2\"]").unwrap();
    let mut errors = Vec::new();
    recv_until(&lines, "a beat", |v| {
        if v["t"] == "error" {
            errors.push(v.to_string());
        }
        v["t"] == "beat"
    });
    assert!(errors.is_empty(), "{errors:?}");
}

/// The service on `laptop` with its socket in `rt` (waits until it answers).
fn start_service(laptop: &Path, rt: &Path) -> (Kill, PathBuf) {
    let svc = Kill(
        Command::new(env!("CARGO_BIN_EXE_n0te-sync"))
            .env("N0TE_LIBRARY", laptop)
            .env("XDG_RUNTIME_DIR", rt)
            .env("N0TE_SYNC_LOCAL_ONLY", "1")
            .env("N0TE_DEVICE_NAME", "Laptop")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("service binary"),
    );
    let sock = rt.join("n0te-sync.sock");
    let t0 = Instant::now();
    while !sock.exists() || UnixStream::connect(&sock).is_err() {
        assert!(t0.elapsed() < Duration::from_secs(20), "service socket");
        std::thread::sleep(Duration::from_millis(50));
    }
    (svc, sock)
}

#[test]
fn the_laptop_can_be_renamed_and_its_devices_see_it() {
    let (rt, laptop, tablet_root) = (root("rt-name"), root("laptop-name"), root("tablet-name"));
    let device = |sock: &Path| -> String {
        let v: Value = serde_json::from_str(request(sock, &["name-json"])["out"].as_str().unwrap()).unwrap();
        v["device"].as_str().unwrap().to_string()
    };
    let (svc, sock) = start_service(&laptop, &rt);
    assert_eq!(device(&sock), "Laptop", "the default name");

    // A paired tablet.
    let code = request(&sock, &["pair-code"])["out"].as_str().unwrap().to_string();
    let mut o = EngineOptions::new("Tablet");
    o.local_only = true;
    let tablet = Engine::start(&tablet_root, o).unwrap();
    let laptop_dev = tablet.accept_pair(&code).expect("pairing");
    assert_eq!(laptop_dev.name, "Laptop");

    // Renamed: at once, and the tablet (connected) is told.
    assert_eq!(request(&sock, &["set-device-name", "  Flinns\tThinkPad  "])["ok"], true);
    assert_eq!(device(&sock), "FlinnsThinkPad", "one line, trimmed");
    assert_eq!(request(&sock, &["set-device-name", "Mein", "ThinkPad"])["ok"], true);
    assert_eq!(device(&sock), "Mein ThinkPad");
    let t0 = Instant::now();
    while !tablet.devices().iter().any(|d| d.name == "Mein ThinkPad") {
        assert!(t0.elapsed() < Duration::from_secs(20), "the tablet learns the new name: {:?}", tablet.devices());
        std::thread::sleep(Duration::from_millis(100));
    }

    // Kept for the next start (over $N0TE_DEVICE_NAME).
    drop(svc);
    std::thread::sleep(Duration::from_millis(200));
    let (_svc, sock) = start_service(&laptop, &rt);
    assert_eq!(device(&sock), "Mein ThinkPad");
    // Empty: the default again.
    assert_eq!(request(&sock, &["set-device-name", ""])["ok"], true);
    assert_eq!(device(&sock), "Laptop");
    assert!(!laptop.join("device-name.txt").exists());
}
