//! How fast a shared browser page's pictures reach a guest through the engines (item 18 of the
//! 2026-12-14 list): an owner pushing pictures the way the apps pace them (`webshare::next_shot`,
//! or 0.48's ten sharp ones a second with `N0TE_WEBSPEED_OLD=1`), a guest on 127.0.0.1 taking
//! them. Pictures are made-up JPEG-sized blobs (the engines never look inside): the time is the
//! pacing's and the engines', not the codec's (tests/webspeed.rs of the desktop crate times
//! that). Timing-based, so it is ignored by default:
//!
//!     nt.sh test --test webspeed -- --ignored --nocapture

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::store::Library;
use n0te_core::webshare::{self, Page, Shot};
use n0te_sync::{Engine, EngineOptions, Event, Role};

fn root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("n0te-sync-webspeed-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(21)))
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

/// Bytes of a picture as the desktop's encoder makes them for a page-like 1280 × 914 picture
/// (sharp) and 960 × 686 (rough), and of the changed part when one glyph was typed (0.49); see
/// the desktop crate's webspeed test.
const SHARP: usize = 150_000;
const ROUGH: usize = 60_000;
const PART: usize = 3_000;

/// A blob of `n` bytes carrying picture number `k`.
fn blob(k: u32, n: usize) -> Vec<u8> {
    let mut v = vec![0x5a; n];
    v[..2].copy_from_slice(&[0xFF, 0xD8]);
    v[2..6].copy_from_slice(&k.to_le_bytes());
    v
}

fn pct(v: &mut [Duration], p: f32) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    v.sort();
    v[((v.len() - 1) as f32 * p).round() as usize].as_secs_f32() * 1000.0
}

#[test]
#[ignore = "timing: run by hand (nt.sh test --test webspeed -- --ignored --nocapture)"]
fn pictures_reach_a_guest_fast() {
    let old = std::env::var_os("N0TE_WEBSPEED_OLD").is_some();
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
    // (scene, a new picture from the page every …, for …)
    for (scene, every) in [("typing", Duration::from_millis(120)), ("scrolling", Duration::from_millis(16))] {
        let secs = 4.0;
        let made: std::sync::Mutex<Vec<Instant>> = std::sync::Mutex::new(Vec::new());
        let stop = std::sync::atomic::AtomicBool::new(false);
        let mut lat: Vec<Duration> = Vec::new();
        let mut shown: Vec<Instant> = Vec::new();
        let mut sent_bytes: Vec<usize> = Vec::new();
        std::thread::scope(|sc| {
            // The owner's app: the page changes every `every`; pictures go at the app's pace.
            let h = sc.spawn(|| {
                let start = Instant::now();
                let (mut next, mut k, mut last_sent, mut rough_last) = (start, 0u32, None::<Instant>, false);
                let mut dirty = false;
                let mut bytes = Vec::new();
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    let now = Instant::now();
                    if now >= next {
                        k += 1;
                        made.lock().unwrap().push(now);
                        dirty = true;
                        next += every;
                    }
                    let since = last_sent.map_or(-1, |t: Instant| now.duration_since(t).as_millis() as i64);
                    let shot = if old { (since < 0 || (dirty && since >= 100) || since >= 2000).then_some(Shot::Sharp) } else { webshare::next_shot(since, dirty, false, rough_last) };
                    if let Some(shot) = shot {
                        // (The sharp second go of a picture made of parts: nothing changed.)
                        if !old && scene == "typing" && last_sent.is_some() && !dirty {
                            rough_last = false;
                            continue;
                        }
                        // Typing (0.49): after the first picture only the changed part goes.
                        let part = !old && scene == "typing" && last_sent.is_some();
                        let n = if part { PART } else if shot == Shot::Sharp { SHARP } else { ROUGH };
                        if part {
                            assert!(owner.web_tiles(&nb, 1280, 914, vec![webshare::Tile { x: 0, y: 0, w: 32, h: 32, jpeg: blob(k, n) }]));
                        } else {
                            assert!(owner.web_frame(&nb, 1280, 914, blob(k, n)));
                        }
                        bytes.push(n);
                        last_sent = Some(now);
                        rough_last = shot == Shot::Rough;
                        dirty = false;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                bytes
            });
            let deadline = Instant::now() + Duration::from_secs_f32(secs);
            let mut last_k = 0;
            while Instant::now() < deadline {
                let Ok(e) = events.recv_timeout(Duration::from_millis(50)) else { continue };
                let jpeg = match e {
                    Event::WebFrame { jpeg, .. } => jpeg,
                    Event::WebTiles { mut tiles, .. } if !tiles.is_empty() => tiles.swap_remove(0).jpeg,
                    _ => continue,
                };
                {
                    let now = Instant::now();
                    let k = u32::from_le_bytes(jpeg[2..6].try_into().unwrap());
                    // The time from the page's change to the guest having a picture of it.
                    if k != last_k
                        && let Some(at) = made.lock().unwrap().get(k as usize - 1).copied()
                    {
                        lat.push(now - at);
                        shown.push(now);
                    }
                    last_k = k;
                }
            }
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            sent_bytes = h.join().unwrap();
        });
        let span = shown.last().zip(shown.first()).map_or(0.0, |(l, f)| l.duration_since(*f).as_secs_f32());
        let fps = if span > 0.0 { (shown.len() as f32 - 1.0) / span } else { 0.0 };
        let kb = sent_bytes.iter().sum::<usize>() as f32 / sent_bytes.len().max(1) as f32 / 1024.0;
        println!(
            "{} {scene:>9}: page changes {:.0}/s, guest gets {fps:.1} new pictures/s; change → guest: median {:.0} ms, p90 {:.0} ms; {kb:.0} KB a picture ({:.0} ms at 50 Mbit/s)",
            if old { "0.48 pace" } else { "new pace " },
            1.0 / every.as_secs_f32(),
            pct(&mut lat, 0.5),
            pct(&mut lat, 0.9),
            kb * 1024.0 * 8.0 / 50e6 * 1000.0,
        );
        assert!(!lat.is_empty(), "{scene}: nothing reached the guest");
        std::thread::sleep(Duration::from_millis(300));
        while events.try_recv().is_ok() {}
    }
}
