//! How fast a shared browser page reaches a guest (item 18 of the 2026-12-14 list): the owner's
//! side as the desktop app runs it (the pane's pictures, `shared_page::Sharer`), real sync engines
//! on 127.0.0.1, the guest's side decoding what comes as the desktop app does. Two scenes: typing
//! (a few glyphs change a picture) and scrolling (everything changes). It prints how many
//! pictures a second the guest shows, how long a change takes to show there, and how many bytes
//! a picture is (what a Wi-Fi has to carry). Timing-based, so it is ignored by default:
//!
//!     nt.sh test --test webspeed -- --ignored --nocapture

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_core::webshare::{Page, WebInput};
use n0te_desktop::shared_page::{self, SharedPane, Sharer};
use n0te_sync::{Engine, EngineOptions, Event, Role};

fn root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("n0te-webspeed-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
}

fn engine(root: &Path, name: &str) -> Engine {
    let mut o = EngineOptions::new(name);
    o.local_only = true;
    Engine::start(root, o).expect("engine")
}

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("timed out waiting for: {what}");
}

/// The picture the owner's pane has (px), as on a 175 % screen: 800 × 571 page px.
const W: u32 = 1400;
const H: u32 = 1000;
const SCALE: f32 = 1.75;

/// A page-like picture: white, lines of dark "glyphs", a coloured block; the picture's number
/// in twelve squares at the top left (black = 1), readable after JPEG and scaling.
struct Scene {
    /// The tall page scrolled through (scrolling) or the page typed into (typing).
    page: Vec<u8>,
    page_h: u32,
    caret: u32,
}

fn rnd(seed: &mut u64) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 32) as u32
}

fn fill(buf: &mut [u8], w: u32, x: u32, y: u32, rw: u32, rh: u32, c: [u8; 4]) {
    let h = buf.len() as u32 / 4 / w;
    for yy in y..(y + rh).min(h) {
        for xx in x..(x + rw).min(w) {
            let i = ((yy * w + xx) * 4) as usize;
            buf[i..i + 4].copy_from_slice(&c);
        }
    }
}

impl Scene {
    fn new(page_h: u32, text_lines: u32) -> Scene {
        let mut page = vec![255u8; (W * page_h * 4) as usize];
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for line in 0..text_lines {
            let y = 60 + line * 30;
            if y + 20 > page_h {
                break;
            }
            let mut x = 40;
            while x < W - 60 {
                let gw = 6 + rnd(&mut seed) % 6;
                if rnd(&mut seed).is_multiple_of(7) {
                    x += 10;
                    continue;
                }
                fill(&mut page, W, x, y, gw, 16, [30, 30, 40, 255]);
                x += gw + 3;
            }
            if line % 9 == 4 {
                fill(&mut page, W, 900, y, 360, 200, [60, 120, 200, 255]);
            }
        }
        Scene { page, page_h, caret: 0 }
    }

    /// The picture scrolled down by `off` px.
    fn scrolled(&self, off: u32) -> Vec<u8> {
        let off = off % (self.page_h - H);
        let start = (off * W * 4) as usize;
        self.page[start..start + (W * H * 4) as usize].to_vec()
    }

    /// One more glyph typed at the caret (a line of its own at the bottom).
    fn typed(&mut self) -> Vec<u8> {
        let (x, y) = (40 + (self.caret % 120) * 10, 900 + (self.caret / 120 % 3) * 30);
        fill(&mut self.page, W, x, y, 8, 16, [20, 20, 20, 255]);
        self.caret += 1;
        self.page[..(W * H * 4) as usize].to_vec()
    }
}

fn stamp(buf: &mut [u8], n: u32) {
    for i in 0..12 {
        let on = n >> i & 1 == 1;
        fill(buf, W, 20 + i * 28, 8, 24, 24, if on { [0, 0, 0, 255] } else { [255, 255, 255, 255] });
    }
}

/// The number stamped into a picture of `w` px wide (scaled from [`W`]).
fn read_stamp(rgba: &[u8], w: u32) -> u32 {
    let k = w as f32 / W as f32;
    let mut n = 0;
    for i in 0..12 {
        let (x, y) = (((20 + i * 28 + 12) as f32 * k) as u32, ((8 + 12) as f32 * k) as u32);
        let j = ((y * w + x) * 4) as usize;
        if rgba[j] < 128 {
            n |= 1 << i;
        }
    }
    n
}

/// The owner's pane as sharing sees it: the newest picture and its number.
struct Pane {
    frame: Arc<Mutex<(u32, bytes::Bytes)>>,
    seen: u32,
}

impl SharedPane for Pane {
    fn url(&self) -> String {
        "https://example.org/speed".into()
    }
    fn title(&self) -> String {
        "Speed".into()
    }
    fn page_size(&self) -> (u32, u32) {
        ((W as f32 / SCALE) as u32, (H as f32 / SCALE) as u32)
    }
    fn take_frame(&mut self) -> Option<(bytes::Bytes, u32, u32)> {
        let f = self.frame.lock().unwrap();
        if f.0 == self.seen {
            return None;
        }
        self.seen = f.0;
        Some((f.1.clone(), W, H))
    }
    fn input(&mut self, _input: WebInput) {}
}

#[derive(Default)]
struct Stats {
    produced: u32,
    shown: Vec<(Instant, u32, Duration)>,
    bytes: Vec<usize>,
    decode: Vec<Duration>,
    encode: Vec<Duration>,
}

fn pct(v: &mut [Duration], p: f32) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    v.sort();
    v[((v.len() - 1) as f32 * p).round() as usize].as_secs_f32() * 1000.0
}

/// Runs one scene for `secs`: the pane gets a new picture every `every` (as a page's engine
/// gives them), the app hands it to sharing as it does on each new picture and on its tick.
fn run(owner: &Engine, nb: &str, guest_events: &std::sync::mpsc::Receiver<Event>, scene: &str, every: Duration, secs: f32) -> Stats {
    let stats = Mutex::new(Stats::default());
    let made: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
    let stop = AtomicBool::new(false);
    let (tx, cmds) = std::sync::mpsc::channel::<Vec<String>>();
    std::thread::scope(|sc| {
        // The owner's app: new pictures from the page, sharing them.
        sc.spawn(|| {
            let tx = tx;
            let mut page = if scene == "typing" { Scene::new(H, 26) } else { Scene::new(H * 6, 200) };
            let frame = Arc::new(Mutex::new((0u32, bytes::Bytes::new())));
            let mut pane = Pane { frame: frame.clone(), seen: 0 };
            let tx = Mutex::new(tx);
            let mut sharer = Sharer::new(nb, Arc::new(move |c| {
                let _ = tx.lock().unwrap().send(c);
            }));
            let start = Instant::now();
            let (mut next, mut last_tick, mut n) = (start, start, 0u32);
            while !stop.load(Ordering::Relaxed) {
                let now = Instant::now();
                if now >= next {
                    n += 1;
                    let mut px = if scene == "typing" { page.typed() } else { page.scrolled(n * 12) };
                    stamp(&mut px, n % 4096);
                    made.lock().unwrap().push(Instant::now());
                    *frame.lock().unwrap() = (n, bytes::Bytes::from(px));
                    stats.lock().unwrap().produced += 1;
                    next += every;
                    // A new picture: the app looks (Message::Web(Changed) → tick).
                    let t0 = Instant::now();
                    sharer.tick(&mut pane, Instant::now());
                    let took = t0.elapsed();
                    if took > Duration::from_millis(2) {
                        stats.lock().unwrap().encode.push(took);
                    }
                } else if now.duration_since(last_tick) >= Duration::from_millis(100) {
                    // The 100 ms tick while shared.
                    last_tick = now;
                    sharer.tick(&mut pane, Instant::now());
                } else {
                    std::thread::sleep(Duration::from_micros(500));
                }
            }
        });
        // The service: the app's commands to the engine.
        let (stop, stats) = (&stop, &stats);
        sc.spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok(c) = cmds.recv_timeout(Duration::from_millis(50)) else { continue };
                apply(owner, nb, &c, stats);
            }
        });
        // The guest's app: pictures painted as they come (whole ones, changed parts on them).
        let deadline = Instant::now() + Duration::from_secs_f32(secs);
        let mut canvas: Option<shared_page::Canvas> = None;
        while Instant::now() < deadline {
            let Ok(e) = guest_events.recv_timeout(Duration::from_millis(50)) else { continue };
            let pic = match e {
                Event::WebFrame { seq, jpeg, .. } => shared_page::Pic::Whole(seq, jpeg),
                Event::WebTiles { seq, base, w, h, tiles, .. } => shared_page::Pic::Parts { seq, base, w, h, tiles },
                _ => continue,
            };
            {
                let t0 = Instant::now();
                canvas = shared_page::paint(canvas.take(), vec![pic]);
                let Some(c) = &canvas else { continue };
                let n = read_stamp(&c.rgba, c.w);
                let now = Instant::now();
                let at = made.lock().unwrap().get((n as usize).wrapping_sub(1)).copied();
                let mut s = stats.lock().unwrap();
                s.decode.push(now - t0);
                if let Some(at) = at {
                    s.shown.push((now, n, now - at));
                }
            }
        }
        stop.store(true, Ordering::Relaxed);
    });
    stats.into_inner().unwrap()
}

fn apply(owner: &Engine, nb: &str, c: &[String], stats: &Mutex<Stats>) {
    match c.first().map(String::as_str) {
        Some("web-share") if c.get(2).is_some_and(|v| v == "on") => {
            let n = |i: usize| c.get(i).and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
            owner.web_share(nb, Some(Page { url: c[3].clone(), title: c[4].clone(), w: n(5), h: n(6) }));
        }
        Some("web-frame") => {
            let jpeg = n0te_core::webshare::unbase64(&c[4]).unwrap();
            stats.lock().unwrap().bytes.push(jpeg.len());
            owner.web_frame(nb, c[2].parse().unwrap(), c[3].parse().unwrap(), jpeg);
        }
        Some("web-tiles") => {
            let parts: Vec<(u32, u32, u32, u32, String)> = serde_json::from_str(&c[4]).unwrap();
            let tiles: Vec<n0te_core::webshare::Tile> = parts.into_iter().map(|(x, y, w, h, b)| n0te_core::webshare::Tile { x, y, w, h, jpeg: n0te_core::webshare::unbase64(&b).unwrap() }).collect();
            stats.lock().unwrap().bytes.push(tiles.iter().map(|t| t.jpeg.len()).sum());
            owner.web_tiles(nb, c[2].parse().unwrap(), c[3].parse().unwrap(), tiles);
        }
        _ => {}
    }
}

fn report(scene: &str, mut s: Stats, secs: f32) {
    // The first second warms up (the first picture, the connection's window).
    let start = s.shown.first().map(|x| x.0);
    let shown: Vec<(Instant, u32, Duration)> = s.shown.iter().copied().filter(|x| start.is_some_and(|t| x.0.duration_since(t) >= Duration::from_millis(500))).collect();
    let span = shown.last().zip(shown.first()).map_or(0.0, |(l, f)| l.0.duration_since(f.0).as_secs_f32());
    let fps = if span > 0.0 { (shown.len() as f32 - 1.0) / span } else { 0.0 };
    let mut lat: Vec<Duration> = shown.iter().map(|x| x.2).collect();
    let bytes = s.bytes.iter().sum::<usize>() as f32 / s.bytes.len().max(1) as f32;
    println!(
        "{scene:>9}: produced {:.0}/s, guest shows {fps:.1}/s; change → guest: median {:.0} ms, p90 {:.0} ms, max {:.0} ms; {:.0} KB a picture ({:.1} ms at 50 Mbit/s); owner's UI thread busy > 2 ms: median {:.1} ms ({} times), guest decode median {:.1} ms",
        s.produced as f32 / secs,
        pct(&mut lat, 0.5),
        pct(&mut lat, 0.9),
        pct(&mut lat, 1.0),
        bytes / 1024.0,
        bytes * 8.0 / 50e6 * 1000.0,
        pct(&mut s.encode, 0.5),
        s.encode.len(),
        pct(&mut s.decode, 0.5),
    );
    assert!(!shown.is_empty(), "{scene}: no picture reached the guest");
}

#[test]
#[ignore = "timing: run by hand (nt.sh test --test webspeed -- --ignored --nocapture)"]
fn a_shared_page_reaches_the_guest_fast() {
    let (ro, rg) = (root("o"), root("g"));
    let owner = engine(&ro, "Laptop");
    let lib = Library::open(&ro).unwrap();
    let book = lib.create_notebook("Speed").unwrap();
    book.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    lib.save_notebook(&book).unwrap();
    let nb = book.id();
    let guest = engine(&rg, "Mia");
    let events = guest.events().unwrap();
    guest.join(&owner.create_invite(&nb, Role::ReadWrite, 0).unwrap()).unwrap();
    wait("the guest is in", || owner.status().guests.len() == 1);
    owner.web_share(&nb, Some(Page { url: "https://example.org/speed".into(), title: "Speed".into(), w: 800, h: 571 }));
    wait("the guest hears of the page", || guest.web_shared(&nb).is_some());
    guest.web_watch(&nb, true);
    let secs = 4.0;
    // The encoder's own time for one picture of the scene, sharp and rough (this build's).
    let mut page = Scene::new(H, 26);
    let px = page.typed();
    for shot in [n0te_core::webshare::Shot::Sharp, n0te_core::webshare::Shot::Rough] {
        let mut t: Vec<Duration> = (0..3).map(|_| { let t0 = Instant::now(); let _ = shared_page::encode_shot(&px, W, H, shot); t0.elapsed() }).collect();
        let (jpeg, w, h) = shared_page::encode_shot(&px, W, H, shot).unwrap();
        let mut d: Vec<Duration> = (0..3).map(|_| { let t0 = Instant::now(); let _ = shared_page::decode_frame(&jpeg); t0.elapsed() }).collect();
        println!("{shot:?}: {w} × {h}, {} KB; encode {:.0} ms, decode {:.0} ms ({} build)", jpeg.len() / 1024, pct(&mut t, 0.5), pct(&mut d, 0.5), if cfg!(debug_assertions) { "unoptimised dev" } else { "optimised" });
    }
    for (scene, every) in [("typing", Duration::from_millis(33)), ("scrolling", Duration::from_millis(16))] {
        let s = run(&owner, &nb, &events, scene, every, secs);
        report(scene, s, secs);
        std::thread::sleep(Duration::from_millis(300));
        while events.try_recv().is_ok() {}
    }
}
