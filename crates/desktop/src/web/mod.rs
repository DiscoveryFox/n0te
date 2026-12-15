//! n0te's browser pane on the desktop (n0te Laptop and n0te Tablet: Linux, Windows, the iPad):
//! a web page beside a notebook as a pane of the split screen, as the Android app's WebPane
//! (a link in a PDF or a note with Einstellungen › Links daneben öffnen). The look is in
//! [`pane`]; this is the page itself, a [`WebView`].
//!
//! Every platform draws the page off screen and hands over pictures of it ([`Frame`]s) that the
//! pane shows as an image; the pane's own mouse, finger, pen and keyboard go in through the same
//! door as a guest's would ([`WebView::input`] with core's [`WebInput`]), so a shared page (sync's
//! web sharing) needs nothing else: frames out, input in. No native window floats over iced
//! (menus and dialogs stay on top of the page).
//!
//! - Linux: the system's WebKitGTK (webkit2gtk-4.1), loaded when the first page opens (no build
//!   dependency; without it the pane says so and offers the browser), in an offscreen GTK window
//!   on a thread of its own ([`linux`]).
//! - Windows: WebView2 (part of Windows 10/11) in a window off screen, pictures and input over
//!   its DevTools protocol (`windows.rs`).
//! - iPad: WKWebView behind the app's view, pictures by snapshots, input emulated with
//!   JavaScript (`ios.rs`: iPadOS has no way to send a web view real touches).
//!
//! Links: web pages (http, https) stay in the pane, mail / phone / maps / store links go to the
//! system, everything else (files, programs) is dropped; no file access, no bridge from the page
//! into n0te (core `webshare`).
//!
//! Sharing the page with guests (sync): the pane's page is `Split::web` (a [`pane::Pane`], its
//! `view`). Its newest picture is [`WebView::frame`] (RGBA plus [`FrameInfo`]; `frame_seq` counts
//! up with every new one, [`Frame::jpeg`] makes a smaller JPEG); the app hears of new pictures
//! as `Message::Web(pane::Msg::Changed)` (from [`subscription`]), the place to send them on. A
//! guest's input goes in with [`WebView::guest_input`] after core's `webshare::for_guest`: it never
//! counts as the owner's gesture, so links and downloads it causes are asked about ([`Outside`]).

pub mod into;
pub mod pane;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "ios")]
mod ios;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::Subscription;
use iced::futures::channel::mpsc;
use iced::widget::image;

pub use n0te_core::webshare::{Button, FrameInfo, Key, Mods, Phase, WebInput};

/// A picture of the page: what it is ([`FrameInfo`]: number, size, px per page px), its pixels
/// (RGBA, `width * height * 4` bytes, rows top to bottom) and the image the pane draws (made
/// once per picture).
#[derive(Clone)]
pub struct Frame {
    pub info: FrameInfo,
    pub rgba: bytes::Bytes,
    pub handle: image::Handle,
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame").field("info", &self.info).finish()
    }
}

impl Frame {
    /// A frame from RGBA pixels (number `seq`, `scale` px per page px).
    pub fn new(seq: u64, width: u32, height: u32, scale: f32, rgba: Vec<u8>) -> Frame {
        let rgba = bytes::Bytes::from(rgba);
        Frame { info: FrameInfo { seq, width, height, scale }, handle: image::Handle::from_rgba(width, height, rgba.clone()), rgba }
    }

    /// Whether every pixel is the same (a page that isn't drawn yet is all white).
    pub fn is_blank(&self) -> bool {
        let px = self.rgba.chunks_exact(4);
        let first = &self.rgba[..4.min(self.rgba.len())];
        px.into_iter().all(|p| p == first)
    }

    /// The pixel at (`x`, `y`) (picture px), RGBA.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.info.width || y >= self.info.height {
            return None;
        }
        let i = ((y * self.info.width + x) * 4) as usize;
        self.rgba.get(i..i + 4).map(|p| [p[0], p[1], p[2], p[3]])
    }

    /// The part `[x, y, w, h]` (picture px) as its own RGBA pixels and size.
    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Option<(Vec<u8>, u32, u32)> {
        let (fw, fh) = (self.info.width, self.info.height);
        let (x, y) = (x.min(fw), y.min(fh));
        let (w, h) = (w.min(fw - x), h.min(fh - y));
        if w == 0 || h == 0 {
            return None;
        }
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in y..y + h {
            let i = ((row * fw + x) * 4) as usize;
            out.extend_from_slice(&self.rgba[i..i + (w * 4) as usize]);
        }
        Some((out, w, h))
    }

    /// The picture as a JPEG at most `max_width` px wide (for sharing it, or a note).
    pub fn jpeg(&self, max_width: u32, quality: u8) -> Option<Vec<u8>> {
        encode_jpeg(&self.rgba, self.info.width, self.info.height, max_width, quality)
    }
}

/// RGBA pixels as a JPEG at most `max_width` px wide.
pub fn encode_jpeg(rgba: &[u8], w: u32, h: u32, max_width: u32, quality: u8) -> Option<Vec<u8>> {
    let img = ::image::RgbaImage::from_raw(w, h, rgba.to_vec())?;
    let mut img = ::image::DynamicImage::ImageRgba8(img);
    if w > max_width && max_width > 0 {
        let nh = ((h as u64 * max_width as u64) / w as u64).max(1) as u32;
        img = img.resize_exact(max_width, nh, ::image::imageops::FilterType::Triangle);
    }
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&rgb).ok()?;
    Some(out)
}

/// The mouse pointer the page asks for where the mouse is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cursor {
    #[default]
    Default,
    /// Over a link.
    Pointer,
    /// Over text that can be typed in.
    Text,
}

/// What a page is and shows, as its engine last said (written on the engine's thread).
#[derive(Debug, Default, Clone)]
pub struct State {
    pub url: String,
    pub title: String,
    /// Loading: 0..1.
    pub progress: f32,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub frame: Option<Frame>,
    pub cursor: Cursor,
    /// The page's focus is somewhere text can be typed (the on-screen keyboard may show).
    pub editable: bool,
    /// Links and downloads the page asks to hand to the system: the pane opens them or asks.
    pub outside: Vec<Outside>,
    /// Web pages a click asked to open in a new window: the pane opens them as tabs.
    pub new_tabs: Vec<String>,
    /// The engine stopped working (why).
    pub failed: Option<String>,
}

pub(crate) type Shared = Arc<Mutex<State>>;

pub(crate) fn lock(s: &Shared) -> std::sync::MutexGuard<'_, State> {
    s.lock().unwrap_or_else(|p| p.into_inner())
}

/// What the app asks of a page's engine.
#[derive(Debug, Clone)]
pub(crate) enum Command {
    Navigate(String),
    Back,
    Forward,
    Reload,
    Stop,
    /// The page's visible area: `w` × `h` page px on a screen with `scale` px per page px.
    #[cfg_attr(not(windows), allow(dead_code))]
    Resize(u32, u32, f32),
    Input(WebInput),
    /// The pane got the keyboard (the page takes the focus, its caret shows) or lost it (the page
    /// keeps its focus: a guest may still type into it).
    Focus(bool),
    Close,
    // Into the notes (into.rs): n0te's own questions to the page, each answered once.
    /// Runs one of n0te's own scripts (core `webnotes`) in the page: its answer (JSON text).
    Script(String, Answer<String>),
    /// A fresh picture of what shows now: RGBA, width, height (px).
    Shot(Answer<(Vec<u8>, u32, u32)>),
    /// The page's cookies for an address as a `Cookie` header ("": none, or none to be had).
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    Cookies(String, Answer<String>),
}

/// Where an engine answers one of n0te's own questions ([`Command::Script`] …).
pub(crate) type Answer<T> = std::sync::mpsc::Sender<Result<T, String>>;

/// A platform's engine for one page: takes commands (from any thread), tells through the
/// [`State`] it was given and [`wake`].
pub(crate) trait Engine: Send + Sync {
    fn send(&self, c: Command);
}

/// How a page opens.
#[derive(Debug, Clone)]
pub struct Options {
    /// Where cookies, logins and the cache stay (None: nothing is kept, as in tests).
    pub data_dir: Option<PathBuf>,
    /// The visible area at first (page px) and px per page px.
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl Default for Options {
    fn default() -> Self {
        Options { data_dir: None, width: 800, height: 600, scale: 1.0 }
    }
}

thread_local! {
    /// Tests: pages opened on this thread fail as on a computer without an engine.
    static MISSING: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Tests: pages opened on this thread fail with `why` (None: they open again), as on a
/// computer without an engine.
#[doc(hidden)]
pub fn pretend_missing(why: Option<&str>) {
    MISSING.with(|m| *m.borrow_mut() = why.map(str::to_string));
}

/// Where the app's web pages keep cookies and their cache (one folder for all of them).
pub fn data_dir() -> PathBuf {
    n0te_platform::paths::cache_dir().join("web")
}

/// A web page off screen: pictures out ([`frame`](Self::frame)), input in
/// ([`input`](Self::input)). Closed when dropped.
pub struct WebView {
    shared: Shared,
    engine: Arc<dyn Engine>,
    /// The size last asked for (so the same size isn't asked again every frame).
    size: Mutex<(u32, u32, f32)>,
    /// When the owner's own and a guest's last press or key came.
    gestures: Mutex<(Option<Instant>, Option<Instant>)>,
    /// The last press on the page was a guest's (its focus is theirs: a field it focused takes
    /// their typing, the owner's on-screen keyboard stays away).
    guest_pressed: AtomicBool,
}

/// A press, a release, a key or text: what makes a page's request the person's own.
fn is_gesture(i: &WebInput) -> bool {
    matches!(i, WebInput::Pointer { phase: Phase::Down | Phase::Up, .. } | WebInput::Key { down: true, .. } | WebInput::Text(_))
}

/// How long after the owner's click or key the page's request still counts as theirs.
pub const GESTURE_WINDOW: Duration = Duration::from_secs(3);

/// At most this many inputs of a page wait for its engine (Linux): beyond that the oldest go, so
/// a flood of input can neither freeze the pane nor grow without end.
pub const MAX_BACKLOG: usize = 256;

static BACKLOG_PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// An engine's input backlog was `n` long just now.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn note_backlog(n: usize) {
    BACKLOG_PEAK.fetch_max(n, Ordering::Relaxed);
}

/// The longest input backlog a page had so far (tests: never above [`MAX_BACKLOG`]).
pub fn backlog_peak() -> usize {
    BACKLOG_PEAK.load(Ordering::Relaxed)
}

/// Something a page asks to hand to the system: a link (mail, phone, maps, store; only after a
/// click in the page, the engine sees to that) or a download (for the browser). It leaves n0te
/// by itself only after the owner's own click or key and never while the page is shared; else
/// the pane asks the owner.
#[derive(Debug, Clone, PartialEq)]
pub struct Outside {
    pub url: String,
    pub download: bool,
    /// A PDF (a link to one, a download of one): the pane asks whether it goes into the notebook.
    pub pdf: bool,
    /// When the engine heard of it.
    pub at: Instant,
}

impl Outside {
    pub fn link(url: String) -> Outside {
        Outside { url, download: false, pdf: false, at: Instant::now() }
    }

    pub fn download(url: String) -> Outside {
        Outside { url, download: true, pdf: false, at: Instant::now() }
    }

    /// A PDF the page leads to (core `webnotes::is_pdf`).
    pub fn pdf(url: String) -> Outside {
        Outside { url, download: true, pdf: true, at: Instant::now() }
    }
}

impl std::fmt::Debug for WebView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebView").field("url", &self.url()).finish()
    }
}

impl WebView {
    /// Opens `url` (a web page, see core `webshare::is_web`); Err says why this computer can't
    /// show web pages here (no engine).
    pub fn open(url: &str, opts: &Options) -> Result<WebView, String> {
        if !n0te_core::webshare::is_web(url) {
            return Err(crate::i18n::trf("Keine Webadresse: {}", &[&url]));
        }
        if let Some(why) = MISSING.with(|m| m.borrow().clone()) {
            return Err(why);
        }
        let shared: Shared = Arc::new(Mutex::new(State { url: url.trim().to_string(), title: url.trim().to_string(), loading: true, ..State::default() }));
        let engine = Arc::from(platform_open(url.trim(), opts, shared.clone())?);
        Ok(WebView { shared, engine, size: Mutex::new((opts.width, opts.height, opts.scale)), gestures: Mutex::new((None, None)), guest_pressed: AtomicBool::new(false) })
    }

    /// Everything the engine said last.
    pub fn state(&self) -> State {
        lock(&self.shared).clone()
    }

    /// The newest picture of the page (cheap: its pixels are shared).
    pub fn frame(&self) -> Option<Frame> {
        lock(&self.shared).frame.clone()
    }

    /// The newest picture's number (0: none yet): a new one came when it changed.
    pub fn frame_seq(&self) -> u64 {
        lock(&self.shared).frame.as_ref().map_or(0, |f| f.info.seq)
    }

    pub fn url(&self) -> String {
        lock(&self.shared).url.clone()
    }

    pub fn title(&self) -> String {
        lock(&self.shared).title.clone()
    }

    /// The owner's own input for the page (the pane's mouse, fingers, pen, keys; page px):
    /// out-of-view positions are clamped. A press or a key here counts as the owner's gesture
    /// ([`WebView::owner_gesture`]).
    pub fn input(&self, i: WebInput) {
        if is_gesture(&i) {
            self.gestures.lock().unwrap_or_else(|p| p.into_inner()).0 = Some(Instant::now());
        }
        if matches!(i, WebInput::Pointer { phase: Phase::Down, .. }) {
            self.guest_pressed.store(false, Ordering::Relaxed);
        }
        self.send_input(i);
    }

    /// A guest's input (a shared page; already checked by core's `webshare::for_guest`): never
    /// the owner's gesture, so nothing it makes the page ask for leaves n0te by itself.
    pub fn guest_input(&self, i: WebInput) {
        if is_gesture(&i) {
            self.gestures.lock().unwrap_or_else(|p| p.into_inner()).1 = Some(Instant::now());
        }
        if matches!(i, WebInput::Pointer { phase: Phase::Down, .. }) {
            self.guest_pressed.store(true, Ordering::Relaxed);
        }
        self.send_input(i);
    }

    /// Whether the page's focus is the owner's: the last press on it was theirs (not a guest's).
    /// Only then a field there brings up the owner's input method and on-screen keyboard.
    pub fn owners_focus(&self) -> bool {
        !self.guest_pressed.load(Ordering::Relaxed)
    }

    fn send_input(&self, i: WebInput) {
        let (w, h, _) = *self.size.lock().unwrap_or_else(|p| p.into_inner());
        self.engine.send(Command::Input(i.clamped(w as f32, h as f32)));
    }

    /// Whether `o` follows the owner's own click or key (within [`GESTURE_WINDOW`] before it, no
    /// guest's press in between): only then it may leave n0te without asking.
    pub fn owner_gesture(&self, o: &Outside) -> bool {
        let (owner, guest) = *self.gestures.lock().unwrap_or_else(|p| p.into_inner());
        owner.is_some_and(|t| o.at >= t && o.at.duration_since(t) <= GESTURE_WINDOW && guest.is_none_or(|g| g < t))
    }

    /// Goes to `url`; false (and nothing happens) when it isn't a web page.
    pub fn navigate(&self, url: &str) -> bool {
        if !n0te_core::webshare::is_web(url) {
            return false;
        }
        {
            let mut s = lock(&self.shared);
            s.url = url.trim().to_string();
            s.loading = true;
        }
        self.engine.send(Command::Navigate(url.trim().to_string()));
        true
    }

    pub fn back(&self) {
        self.engine.send(Command::Back);
    }

    pub fn forward(&self) {
        self.engine.send(Command::Forward);
    }

    pub fn reload(&self) {
        self.engine.send(Command::Reload);
    }

    pub fn stop(&self) {
        self.engine.send(Command::Stop);
    }

    /// The visible area is `w` × `h` page px now (`scale` px per page px); the same size again
    /// does nothing.
    pub fn resize(&self, w: u32, h: u32, scale: f32) {
        let (w, h) = (w.clamp(16, 8192), h.clamp(16, 8192));
        let mut size = self.size.lock().unwrap_or_else(|p| p.into_inner());
        if *size == (w, h, scale) {
            return;
        }
        *size = (w, h, scale);
        self.engine.send(Command::Resize(w, h, scale));
    }

    /// The visible area (page px).
    pub fn size(&self) -> (u32, u32) {
        let s = self.size.lock().unwrap_or_else(|p| p.into_inner());
        (s.0, s.1)
    }

    /// The pane got the keyboard (true) or lost it.
    pub fn focus(&self, on: bool) {
        self.engine.send(Command::Focus(on));
    }

    /// What the page asked to hand to the system since the last call.
    pub fn take_outside(&self) -> Vec<Outside> {
        std::mem::take(&mut lock(&self.shared).outside)
    }

    /// The web pages a click asked to open in a new window since the last call (for new tabs).
    pub fn take_new_tabs(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.shared).new_tabs)
    }

    /// Waits (at most `timeout`) until `done` is true of the state (tests, and nothing else).
    pub fn wait_until(&self, timeout: Duration, done: impl Fn(&State) -> bool) -> bool {
        let end = Instant::now() + timeout;
        loop {
            if done(&lock(&self.shared)) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for WebView {
    fn drop(&mut self) {
        self.engine.send(Command::Close);
    }
}

#[cfg(target_os = "linux")]
fn platform_open(url: &str, opts: &Options, shared: Shared) -> Result<Box<dyn Engine>, String> {
    linux::open(url, opts, shared)
}

#[cfg(windows)]
fn platform_open(url: &str, opts: &Options, shared: Shared) -> Result<Box<dyn Engine>, String> {
    windows::open(url, opts, shared)
}

#[cfg(target_os = "ios")]
fn platform_open(url: &str, opts: &Options, shared: Shared) -> Result<Box<dyn Engine>, String> {
    ios::open(url, opts, shared)
}

#[cfg(not(any(target_os = "linux", windows, target_os = "ios")))]
fn platform_open(_url: &str, _opts: &Options, _shared: Shared) -> Result<Box<dyn Engine>, String> {
    Err(crate::i18n::tr("Auf diesem System kann n0te keine Webseiten zeigen").to_string())
}

// --- telling the app ----------------------------------------------------------------------------

/// A page changed (a new picture, its title, its address …) and the app hasn't looked yet.
static PENDING: AtomicBool = AtomicBool::new(false);
static LISTENERS: Mutex<Vec<mpsc::UnboundedSender<()>>> = Mutex::new(Vec::new());
/// How often engines said something (tests wait for it).
static WAKES: AtomicU64 = AtomicU64::new(0);

/// An engine changed its page's [`State`]: the app looks again (once, however often this is
/// called before it does).
pub(crate) fn wake() {
    WAKES.fetch_add(1, Ordering::Relaxed);
    if PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    LISTENERS.lock().unwrap_or_else(|p| p.into_inner()).retain(|tx| tx.unbounded_send(()).is_ok());
}

/// A click in page `shared` asked for `url` in a new window: a new tab (web pages only, a few
/// at a time at most); the app hears of it.
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "ios")), allow(dead_code))]
pub(crate) fn new_tab(shared: &Shared, url: String) {
    if !n0te_core::webshare::is_web(&url) {
        return;
    }
    let mut s = lock(shared);
    if s.new_tabs.len() < 4 {
        s.new_tabs.push(url);
    }
    drop(s);
    wake();
}

/// The app looks at the pages now: the next change wakes it again.
pub fn seen() {
    PENDING.store(false, Ordering::Release);
}

/// How often engines said something so far.
pub fn wakes() -> u64 {
    WAKES.load(Ordering::Relaxed)
}

/// Fires when a page changed (subscribed while a page is open).
pub fn subscription() -> Subscription<()> {
    Subscription::run(stream)
}

fn stream() -> mpsc::UnboundedReceiver<()> {
    let (tx, rx) = mpsc::unbounded();
    LISTENERS.lock().unwrap_or_else(|p| p.into_inner()).push(tx);
    // Something may have changed before anyone listened.
    seen();
    wake();
    rx
}

/// Base64 (standard alphabet, padding optional) to bytes; None if it isn't base64. (Windows'
/// pictures come as base64 JPEGs.)
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    }
    let bytes: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let body = bytes.strip_suffix(b"==").or_else(|| bytes.strip_suffix(b"=")).unwrap_or(&bytes);
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    for chunk in body.chunks(4) {
        if chunk.len() == 1 {
            return None;
        }
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_comes_back_as_bytes() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("aGVsbG8").unwrap(), b"hello");
        assert_eq!(base64_decode("aGk=").unwrap(), b"hi");
        assert_eq!(base64_decode("").unwrap(), b"");
        assert_eq!(base64_decode("/+8A").unwrap(), [0xff, 0xef, 0x00]);
        assert!(base64_decode("a$b=").is_none());
    }

    #[test]
    fn a_frame_crops_and_knows_when_it_is_blank() {
        let mut px = vec![255u8; 4 * 4 * 4];
        let f = Frame::new(1, 4, 4, 1.0, px.clone());
        assert!(f.is_blank());
        px[(5 * 4)..(5 * 4 + 4)].copy_from_slice(&[1, 2, 3, 255]);
        let f = Frame::new(2, 4, 4, 1.0, px);
        assert!(!f.is_blank());
        assert_eq!(f.pixel(1, 1), Some([1, 2, 3, 255]));
        let (part, w, h) = f.crop(1, 1, 2, 9).unwrap();
        assert_eq!((w, h), (2, 3));
        assert_eq!(&part[..4], &[1, 2, 3, 255]);
        assert!(f.crop(4, 0, 2, 2).is_none());
        assert!(f.jpeg(2, 80).is_some_and(|j| j.starts_with(&[0xff, 0xd8])));
    }

    #[test]
    fn only_web_addresses_open() {
        let e = WebView::open("file:///etc/passwd", &Options::default()).unwrap_err();
        assert!(e.contains("file:///etc/passwd"), "{e}");
    }
}
