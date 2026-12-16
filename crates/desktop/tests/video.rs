//! Video notes (video/): a page with a small `<video>` and a caption track from a server on
//! 127.0.0.1 (never the internet), steered by core's player script in the platform's engine,
//! and in the app: a video page, the mini player, chips, the transcript. Playing itself needs
//! the engine to have a VP8 decoder (GStreamer's on Linux): where it has none, the parts that
//! play are left out and said so.

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use harness::Harness;
use iced::Size;
use n0te_core::store::Library;
use n0te_core::video::player::{self, Cmd};
use n0te_core::video::{self as v, RefKind};
use n0te_desktop::app::{Message, Screen};
use n0te_desktop::web::{Options, WebView};
use n0te_desktop::{App, demo};

/// A tiny test video (4 s, 160 × 90, VP8, the encoder's test pattern: no one's work).
const TINY: &[u8] = include_bytes!("video/tiny.webm");

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Video</title>
<style>body{margin:0;background:#eee}video{position:absolute;left:40px;top:60px;width:320px;height:180px;background:#000}</style></head>
<body><p>Vorlesung</p><video src="/tiny.webm" muted playsinline preload="auto"><track kind="subtitles" srclang="de" label="Deutsch" src="/subs.vtt"></video></body></html>"#;

const SUBS: &str = "WEBVTT\n\n00:00:00.500 --> 00:00:02.000\nDie Ableitung\n\n00:00:02.000 --> 00:00:03.500\nvon x hoch zwei\n";

fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let range = req.lines().find_map(|l| l.strip_prefix("Range: ").or_else(|| l.strip_prefix("range: "))).map(str::to_string);
                let (kind, body): (&str, Vec<u8>) = match path.as_str() {
                    "/" => ("text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
                    "/subs.vtt" => ("text/vtt", SUBS.as_bytes().to_vec()),
                    "/tiny.webm" => ("video/webm", TINY.to_vec()),
                    _ => ("text/plain", b"?".to_vec()),
                };
                match player::byte_range(range.as_deref(), body.len() as u64) {
                    Ok(Some((a, b))) => {
                        let part = &body[a as usize..=b as usize];
                        let _ = write!(s, "HTTP/1.1 206 Partial Content\r\nContent-Type: {kind}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {a}-{b}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len(), part.len());
                        let _ = s.write_all(part);
                    }
                    _ => {
                        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                        let _ = s.write_all(&body);
                    }
                }
            });
        }
    });
    format!("http://{addr}/")
}

static ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn engine_here() -> Option<std::sync::MutexGuard<'static, ()>> {
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        eprintln!("no display: the web engine isn't tried");
        return None;
    }
    Some(ENGINE.lock().unwrap_or_else(|p| p.into_inner()))
}

const WAIT: Duration = Duration::from_secs(20);

/// Asks again and again until `ok` says yes (at most [`WAIT`]).
fn until<T>(mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + WAIT;
    loop {
        if let Some(t) = f() {
            return Some(t);
        }
        if Instant::now() > end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Whether the engine here decodes the test video.
fn plays(ask: &impl Fn(String) -> Result<String, String>) -> bool {
    let a = ask("document.createElement('video').canPlayType('video/webm; codecs=\"vp8\"')".into()).unwrap_or_default();
    let yes = a.contains("probably") || a.contains("maybe");
    if !yes {
        eprintln!("this engine has no VP8 decoder: playing isn't tried");
    }
    yes
}

#[test]
fn the_players_script_finds_steers_and_reads_a_pages_video() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let view = WebView::open(&url, &Options { data_dir: None, width: 640, height: 480, scale: 1.0, private: false }).expect("the engine opens a page");
    assert!(view.wait_until(WAIT, |s| s.title == "Video" && !s.loading), "the page loads");
    let ask = view.scripter();
    let st = until(|| player::parse_state(&ask(player::script(&Cmd::State)).ok()?).filter(|s| s.ok)).expect("the video is found");
    assert_eq!(st.count, 1);
    assert!((st.rect[2] - 320.0).abs() < 1.0 && (st.rect[3] - 180.0).abs() < 1.0, "{:?}", st.rect);
    assert!(st.url.starts_with(&url));
    // What the page says about it: the caption track (an address of the page's own site).
    let info = player::parse_info(&ask(player::script(&Cmd::Info)).unwrap()).expect("info");
    assert_eq!(info.tracks.len(), 1, "{info:?}");
    assert_eq!((info.tracks[0].lang.as_str(), info.tracks[0].kind.as_str()), ("de", "subtitles"));
    assert!(info.tracks[0].src.ends_with("/subs.vtt"));
    // The page fetches it for us (with its own sign-in where it has one); read with core's parser.
    ask(player::script(&Cmd::Fetch(info.tracks[0].src.clone()))).unwrap();
    let text = until(|| match player::parse_fetched(&ask(player::script(&Cmd::Fetched)).ok()?) {
        Some(Ok(t)) => Some(t),
        _ => None,
    })
    .expect("the caption file comes");
    let cues = v::captions::parse_any(&text);
    assert_eq!(cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), vec!["Die Ableitung", "von x hoch zwei"]);
    if !plays(&ask) {
        return;
    }
    // It plays, seeks and gives its frame (same site: read whole).
    let ready = until(|| player::parse_state(&ask(player::script(&Cmd::State)).ok()?).filter(|s| s.video_w > 0)).expect("the video loads");
    assert_eq!((ready.video_w, ready.video_h), (160, 90));
    ask(player::script(&Cmd::Seek(2.5))).unwrap();
    until(|| player::parse_state(&ask(player::script(&Cmd::State)).ok()?).filter(|s| (s.t - 2.5).abs() < 0.2)).expect("it seeks");
    let grab = until(|| player::parse_grab(&ask(player::script(&Cmd::Grab(0))).ok()?).ok()).expect("a frame");
    assert_eq!((grab.w, grab.h), (160, 90));
    assert!(grab.jpeg.starts_with(&[0xff, 0xd8]));
    assert!(player::parse_thumb(&ask(player::script(&Cmd::Thumb)).unwrap()).is_some(), "slides can be sampled");
    ask(player::script(&Cmd::Rate(1.5))).unwrap();
    ask(player::script(&Cmd::Play)).unwrap();
    let st = until(|| player::parse_state(&ask(player::script(&Cmd::State)).ok()?).filter(|s| s.playing())).expect("it plays");
    assert_eq!(st.rate, 1.5);
}

/// The demo notebook open in a 1600 × 900 window.
fn notebook(tag: &str) -> Harness {
    let root = std::env::temp_dir().join(format!("n0te-video-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let id = demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", Size::new(1600.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::Open(id));
    h.events(&[]);
    h.events(&[]);
    h
}

fn vmsg(m: n0te_desktop::video::Msg) -> Message {
    Message::Video(m)
}

#[test]
fn a_video_page_plays_in_its_frame_and_takes_chips_and_quotes() {
    let Some(_engine) = engine_here() else { return };
    let url = serve();
    let mut h = notebook("page");
    let pages_before = match &h.app.screen {
        Screen::Notebook(s) => s.nb.sheet_count(),
        Screen::Library => panic!(),
    };
    // "+ → Video" with the page's address: a video page, the player docked in its frame.
    h.message(vmsg(n0te_desktop::video::Msg::Ask(true)));
    h.message(vmsg(n0te_desktop::video::Msg::AskUrl(url.clone())));
    h.message(vmsg(n0te_desktop::video::Msg::AskDone));
    h.events(&[]);
    let (nb, video) = match &h.app.screen {
        Screen::Notebook(s) => (s.nb.clone(), s.nb.videos()),
        Screen::Library => panic!(),
    };
    assert_eq!(nb.sheet_count(), pages_before + 1, "a video page");
    assert_eq!(video.len(), 1);
    assert_eq!(video[0].url, v::canonical(&url));
    let pl = h.app.video.player.as_ref().expect("the player");
    let (sheet, frame) = pl.dock.clone().expect("docked in the page's frame");
    let lib = Library::open(h.app.lib.root()).unwrap();
    let s = lib.load_sheet(&nb.id(), &sheet).unwrap();
    assert_eq!(s.video_refs().iter().map(|r| (r.id.clone(), r.kind)).collect::<Vec<_>>(), vec![(frame, RefKind::Frame)]);
    // The player finds the video (its page's state comes with the ticks).
    let found = until(|| {
        h.message(vmsg(n0te_desktop::video::Msg::Tick));
        h.app.video.player.as_ref().filter(|p| p.state.ok).map(|_| ())
    });
    assert!(found.is_some(), "the player's page has its video");
    // Drawn (docked or floating), with its chips: no panic, the controls there.
    h.events(&[]);
    h.frame();
    // A chip at the time now, on the page in view (the video page).
    h.message(vmsg(n0te_desktop::video::Msg::Chip));
    let s = lib.load_sheet(&nb.id(), &sheet).unwrap();
    let chips: Vec<_> = s.video_refs().into_iter().filter(|r| r.kind == RefKind::Chip).collect();
    assert_eq!(chips.len(), 1, "a chip");
    assert_eq!(chips[0].video, video[0].id);
    let tb = s.text_box(&chips[0].id).unwrap();
    assert!(tb.text.starts_with("[▶ 0:0") && tb.text.contains(&url[..url.len() - 1]), "{}", tb.text);
    h.events(&[]);
    h.frame();
    // The transcript from the page's track, kept in the notebook; a line as a quote.
    h.message(vmsg(n0te_desktop::video::Msg::Panel(Some(n0te_desktop::video::Tab::Transcript))));
    let cues = until(|| {
        h.message(vmsg(n0te_desktop::video::Msg::Tick));
        h.app.video.player.as_ref().and_then(|p| p.cues.clone())
    })
    .expect("the transcript comes");
    assert_eq!(cues.len(), 2);
    let kept = match &h.app.screen {
        Screen::Notebook(s) => s.nb.videos()[0].transcript.clone(),
        Screen::Library => panic!(),
    };
    assert!(!kept.is_empty(), "kept for the other devices and the search");
    h.events(&[]);
    h.frame();
    h.message(vmsg(n0te_desktop::video::Msg::CuePick(1)));
    h.message(vmsg(n0te_desktop::video::Msg::Quote));
    let s = lib.load_sheet(&nb.id(), &sheet).unwrap();
    assert!(s.text_boxes().iter().any(|t| t.text == "> „von x hoch zwei“"));
    assert_eq!(s.video_refs().iter().filter(|r| r.kind == RefKind::Chip).count(), 2, "the quote's chip");
    // The search finds what was said.
    let hits = n0te_desktop::video::search(&h.app, "hoch zwei");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].kind, v::HitKind::Transcript);
    // A mark, closing keeps where it was.
    h.message(vmsg(n0te_desktop::video::Msg::Mark));
    h.message(vmsg(n0te_desktop::video::Msg::MarkNote("Prüfung".into())));
    h.message(vmsg(n0te_desktop::video::Msg::MarkNoteDone));
    h.message(vmsg(n0te_desktop::video::Msg::Close));
    assert!(h.app.video.player.is_none());
    let v = match &h.app.screen {
        Screen::Notebook(s) => s.nb.videos()[0].clone(),
        Screen::Library => panic!(),
    };
    assert_eq!(v.marks.len(), 1);
    assert_eq!(v.marks[0].note, "Prüfung");
    h.events(&[]);
    h.frame();
}
