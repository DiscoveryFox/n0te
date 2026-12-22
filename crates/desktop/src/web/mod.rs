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

pub mod fromweb;
pub mod block;
pub mod into;
pub mod pane;
// pkg2 T: tabs in groups, private tabs, the overview, Schnellzugriff, sync; downloads, uploads.
pub mod files;
pub mod tabbing;
pub mod reading;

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
    /// "Auf der Seite suchen": the match shown and how many there are (1-based; (0, 0): none),
    /// as the engine last answered (None: no search yet).
    pub find: Option<(u32, u32)>,
    /// A file field of the page asks for a file (pkg2 T): what it accepts (MIME types and
    /// extensions, comma-separated) and whether several; the engine waits for
    /// [`WebView::files`].
    pub file_ask: Option<(String, bool)>,
    // pkg2 K
    /// Requests of this page the blocker blocked (None: the engine can't tell, as WebKit's
    /// content blocker on Linux and the iPad).
    pub blocked: Option<u32>,
    /// Documents the page loaded so far (a reload counts): kept marks come back after each (pkg2 K).
    pub loads: u64,
    /// Loads that finished so far (pkg2 R: the reader view asks the page after each).
    pub finished: u64,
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
    /// n0te's own script in the page (its marks: core `webmark`, numbers only), in a world of its
    /// own where the engine has one (Linux); its answer isn't used.
    Run(String),
    Close,
    // pkg B
    /// The page's zoom (1.0: 100 %).
    Zoom(f32),
    /// "Auf der Seite suchen": `text` anew (0), the next match (1) or the one before (-1); ""
    /// ends the search. The answer comes as [`State::find`].
    Find(String, i32),
    /// Pages dark (those that have a dark look; Windows darkens the others too).
    Dark(bool),
    /// The desktop version of pages (the iPad: Safari on a Mac; the other engines are desktop
    /// browsers already).
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    Desktop(bool),
    // Into the notes (into.rs): n0te's own questions to the page, each answered once.
    /// Runs one of n0te's own scripts (core `webnotes`) in the page: its answer (JSON text).
    Script(String, Answer<String>),
    /// A fresh picture of what shows now: RGBA, width, height (px).
    Shot(Answer<(Vec<u8>, u32, u32)>),
    /// The page's cookies for an address as a `Cookie` header ("": none, or none to be had).
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    Cookies(String, Answer<String>),
    /// pkg2 T: the answer to the page's file field ([`State::file_ask`]): these files, or none.
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    Files(Option<Vec<PathBuf>>),
    // pkg2 R (reading.rs)
    /// n0te's own page from text (the reader page: no scripts, core `reader::page`), its
    /// relative addresses read against `base` (a web page's address).
    Html(String, String),
    /// One of n0te's own scripts that may speak (`speechSynthesis`): run as the person's own
    /// gesture where the engine asks for one (WebView2), else as [`Command::Run`].
    Speak(String),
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
    /// A private tab (pkg2 T): nothing of it is kept once it closes (Linux: WebKit's ephemeral
    /// data; Windows: WebView2's InPrivate; the iPad: a data store that isn't kept).
    pub private: bool,
    /// The video player (0.52.0): its videos may start with sound (Linux: WebKit's autoplay
    /// policy; Windows and the iPad allow it for every page already).
    pub media: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { data_dir: None, width: 800, height: 600, scale: 1.0, private: false, media: false }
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
    /// The zoom set last (%) and the host it was set for (pkg B: each host keeps its own).
    zoom: Mutex<(String, u32)>,
    /// The desktop version was asked for (this tab).
    desktop: AtomicBool,
    /// pkg2 R: the reader view of this tab's page (reading.rs).
    reading: Mutex<reading::Page>,
}

/// A press, a release, a key or text: what makes a page's request the person's own.
fn is_gesture(i: &WebInput) -> bool {
    matches!(i, WebInput::Pointer { phase: Phase::Down | Phase::Up, .. } | WebInput::Key { down: true, .. } | WebInput::Text(_))
}

/// How long after the owner's click or key the page's request still counts as theirs.
pub const GESTURE_WINDOW: Duration = Duration::from_secs(3);

/// At most this many inputs of a page wait for its engine: beyond that the oldest go, so
/// a flood of input can neither freeze the pane nor grow without end.
pub const MAX_BACKLOG: usize = 256;

static BACKLOG_PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// An engine's input backlog was `n` long just now.
#[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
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
        // The blocker's rules are made once a page opens (pkg2 K).
        block::wanted();
        let engine = Arc::from(platform_open(url.trim(), opts, shared.clone())?);
        Ok(WebView {
            shared,
            engine,
            size: Mutex::new((opts.width, opts.height, opts.scale)),
            gestures: Mutex::new((None, None)),
            guest_pressed: AtomicBool::new(false),
            zoom: Mutex::new((String::new(), 100)),
            desktop: AtomicBool::new(false),
            reading: Mutex::new(reading::Page::default()),
        })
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

    /// A mark onto the page (core `webmark`; by `who`: 0 the owner, else a guest's number),
    /// points in page px of the view. Not input: the page's own scripts get nothing of it.
    pub fn mark(&self, who: u32, mark: &n0te_core::webmark::WebMark) {
        let (w, h) = self.size();
        self.engine.send(Command::Run(n0te_core::webmark::script(who, mark, w as f32, h as f32)));
    }

    /// Takes every mark off the page.
    pub fn clear_marks(&self) {
        self.engine.send(Command::Run(n0te_core::webmark::clear_all_script()));
    }

    /// Takes stroke `stroke` of `who` off the page (one given up).
    pub fn drop_mark(&self, who: u32, stroke: u32) {
        self.engine.send(Command::Run(n0te_core::webmark::drop_script(who, stroke)));
    }

    // pkg2 K: marks that snap to text and are kept

    /// Stroke `stroke` of `who` ended (its last piece went in): a marker over text snaps to the
    /// words it crossed (`snap`); with `keep`, the job (for a thread of its own) that brings
    /// back what to remember of it (core `webmark::Kept`). None: nothing to wait for.
    pub fn finish_mark(&self, who: u32, stroke: u32, snap: bool, keep: bool) -> Option<impl FnOnce() -> Option<n0te_core::webmark::Kept> + Send + 'static> {
        use n0te_core::webmark;
        if !snap && !keep {
            return None;
        }
        let js = webmark::finish_script(who, stroke, snap, keep);
        if !keep {
            self.engine.send(Command::Run(js));
            return None;
        }
        let engine = self.engine.clone();
        Some(move || ask_page(&*engine, js).and_then(|a| webmark::Kept::parse(&a)))
    }

    /// The job (for a thread of its own) that puts `kept` back into the page, asking for its
    /// text first when a highlight is among them: how many marks it placed.
    pub fn restore_marks(&self, kept: Vec<n0te_core::webmark::Kept>) -> impl FnOnce() -> usize + Send + 'static {
        use n0te_core::webmark;
        let engine = self.engine.clone();
        move || {
            let text = if webmark::needs_text(&kept) { ask_page(&*engine, webmark::text_script()).and_then(|a| webmark::page_text(&a)) } else { None };
            let items = webmark::placements(&kept, text.as_deref());
            if items.is_empty() {
                return 0;
            }
            ask_page(&*engine, webmark::restore_script(&items)).and_then(|a| n0te_core::webnotes::answered_number(&a)).map_or(0, |n| n.max(0.0) as usize)
        }
    }

    /// Tests: runs n0te's script `js` in the page and waits for its answer.
    #[doc(hidden)]
    pub fn eval(&self, js: &str) -> Option<String> {
        ask_page(&*self.engine, js.to_string())
    }

    /// The pane got the keyboard (true) or lost it.
    pub fn focus(&self, on: bool) {
        self.engine.send(Command::Focus(on));
    }

    /// What the page asked to hand to the system since the last call.
    pub fn take_outside(&self) -> Vec<Outside> {
        std::mem::take(&mut lock(&self.shared).outside)
    }

    /// A file field of the page asked for a file since the last call (pkg2 T): what it accepts,
    /// whether several.
    pub fn take_file_ask(&self) -> Option<(String, bool)> {
        lock(&self.shared).file_ask.take()
    }

    /// The answer to the page's file field: these files (absolute paths), or none.
    pub fn files(&self, paths: Option<Vec<PathBuf>>) {
        self.engine.send(Command::Files(paths));
    }

    /// The web pages a click asked to open in a new window since the last call (for new tabs).
    pub fn take_new_tabs(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.shared).new_tabs)
    }

    // --- pkg B: zoom, find, dark pages, the desktop version ---------------------------------

    /// Shows the page at `zoom` % (for host `host`: the pane sets each host's own once it is
    /// there); the same again does nothing.
    pub fn set_zoom(&self, host: &str, zoom: u32) {
        let mut z = self.zoom.lock().unwrap_or_else(|p| p.into_inner());
        let zoom = zoom.clamp(n0te_core::browser::ZOOMS[0], n0te_core::browser::ZOOMS[n0te_core::browser::ZOOMS.len() - 1]);
        if z.1 != zoom {
            self.engine.send(Command::Zoom(zoom as f32 / 100.0));
        }
        *z = (host.to_string(), zoom);
    }

    /// The zoom (%) and the host it was set for.
    pub fn zoom(&self) -> (String, u32) {
        self.zoom.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// "Auf der Seite suchen": `text` anew (`step` 0), the next match (1), the one before (-1);
    /// "" ends it (the marking goes). The answer: [`State::find`].
    pub fn find(&self, text: &str, step: i32) {
        if text.is_empty() {
            lock(&self.shared).find = None;
        }
        self.engine.send(Command::Find(text.chars().take(200).collect(), step.signum()));
    }

    /// Pages dark (in a dark design, with Einstellungen › Browser › Webseiten dunkel).
    pub fn set_dark(&self, on: bool) {
        self.engine.send(Command::Dark(on));
    }

    /// The desktop version of this page (reloads it when it changes).
    pub fn set_desktop(&self, on: bool) {
        if self.desktop.swap(on, Ordering::Relaxed) != on {
            self.engine.send(Command::Desktop(on));
        }
    }

    pub fn desktop(&self) -> bool {
        self.desktop.load(Ordering::Relaxed)
    }

    // pkg2 V: the video player (video/) asks the page's video.

    /// The job (for a thread of its own) that runs one of n0te's own scripts in the page and
    /// brings its answer (JSON text), or why not (no answer within `timeout`).
    pub fn script_job(&self, js: String, timeout: Duration) -> impl FnOnce() -> Result<String, String> + Send + 'static {
        let engine = self.engine.clone();
        move || {
            let (tx, rx) = std::sync::mpsc::channel();
            engine.send(Command::Script(js, tx));
            rx.recv_timeout(timeout).map_err(|_| crate::i18n::tr("Die Seite antwortet nicht").to_string())?
        }
    }

    /// Something to ask the page with again and again from a thread of its own (a script → its
    /// answer, or why not).
    pub fn scripter(&self) -> impl Fn(String) -> Result<String, String> + Send + 'static {
        let engine = self.engine.clone();
        move |js| {
            let (tx, rx) = std::sync::mpsc::channel();
            engine.send(Command::Script(js, tx));
            rx.recv_timeout(Duration::from_secs(8)).map_err(|_| crate::i18n::tr("Die Seite antwortet nicht").to_string())?
        }
    }

    /// Runs one of n0te's own scripts in the page without waiting for its answer.
    pub fn run(&self, js: String) {
        self.engine.send(Command::Run(js));
    }

    /// The job that takes a fresh picture of what shows (RGBA, width, height).
    pub fn shot_job(&self) -> impl FnOnce() -> Result<(Vec<u8>, u32, u32), String> + Send + 'static {
        let engine = self.engine.clone();
        move || {
            let (tx, rx) = std::sync::mpsc::channel();
            engine.send(Command::Shot(tx));
            rx.recv_timeout(Duration::from_secs(8)).map_err(|_| crate::i18n::tr("Die Seite antwortet nicht").to_string())?
        }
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

// --- pkg B: finding on the page, clearing the data -----------------------------------------------

/// "Auf der Seite suchen" in the page (on Linux in n0te's own world, apart from the page's
/// scripts): `(text, step)` → "n/m". Finds `text` in the page's visible text (any case; at most
/// 1000 matches) and selects match n, scrolled into view: for a new search (`step` 0) the first
/// one at or below the top of the view, else the one after (1) or before (-1) the match selected
/// now. Its script keeps nothing between calls (WebKit's worlds of a name don't last from one
/// call to the next): the match shown is noted on the page's root element (`data-n0te-find`),
/// else the selection says where it is. "" ends it (the selection and the note go).
pub(crate) const FIND_JS: &str = r#"(function(q,step){
var w=window,d=document,sel=w.getSelection(),root=d.documentElement,A='data-n0te-find';
if(!q){if(sel){sel.removeAllRanges();}if(root){root.removeAttribute(A);}return '0/0';}
var r=[],lq=q.toLowerCase();
var tw=d.createTreeWalker(d.body||d.documentElement,NodeFilter.SHOW_TEXT,{acceptNode:function(n){var p=n.parentElement;return !p||/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(p.tagName)?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT;}});
var n;while((n=tw.nextNode())&&r.length<1000){var t=n.data.toLowerCase();if(t.length!==n.data.length){continue;}var at=0,k;
while((k=t.indexOf(lq,at))>=0&&r.length<1000){try{var g=d.createRange();g.setStart(n,k);g.setEnd(n,k+q.length);if(g.getClientRects().length){r.push(g);}}catch(e){}at=k+Math.max(1,lq.length);}}
if(!r.length){if(sel){sel.removeAllRanges();}if(root){root.removeAttribute(A);}return '0/0';}
var cur=-1,j,note=root?root.getAttribute(A):null;
if(step!==0&&note){var bar=note.indexOf('|'),ni=parseInt(note.slice(0,bar),10);if(bar>0&&note.slice(bar+1)===q&&ni>=0&&ni<r.length){cur=ni;}}
if(step!==0&&cur<0&&sel&&sel.rangeCount){var s=sel.getRangeAt(0);for(j=0;j<r.length;j++){try{if(r[j].isPointInRange(s.startContainer,s.startOffset)&&r[j].isPointInRange(s.endContainer,s.endOffset)){cur=j;break;}}catch(e){}}}
var i=0;
if(cur>=0){i=(cur+step+r.length)%r.length;}else{for(j=0;j<r.length;j++){if(r[j].getBoundingClientRect().bottom>=0){i=j;break;}}}
var m=r[i];if(sel){sel.removeAllRanges();sel.addRange(m);}if(root){root.setAttribute(A,i+'|'+q);}
var b=m.getBoundingClientRect();if(b.top<0||b.bottom>w.innerHeight||b.left<0||b.right>w.innerWidth){var e=m.startContainer.parentElement;if(e&&e.scrollIntoView){e.scrollIntoView({block:'center',inline:'nearest'});}}
return (i+1)+'/'+r.length;})"#;

/// The call of [`FIND_JS`] for `text` and `step`.
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "ios")), allow(dead_code))]
pub(crate) fn find_script(text: &str, step: i32) -> String {
    let q = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
    format!("{FIND_JS}({q},{})", step.signum())
}

/// The search's answer ("n/m") as the page's state; a wake for the app.
#[cfg_attr(not(any(target_os = "linux", windows, target_os = "ios")), allow(dead_code))]
pub(crate) fn found(shared: &Shared, answer: &str) {
    let mut parts = answer.trim().trim_matches('"').split('/');
    let (Some(Ok(n)), Some(Ok(m))) = (parts.next().map(str::parse::<u32>), parts.next().map(str::parse::<u32>)) else { return };
    lock(shared).find = Some((n.min(m), m));
    wake();
}

/// "Cookies & Anmeldungen löschen": what pages kept in `dir` (cookies, logins, storage, the
/// cache) goes, through the engine while pages are open, else from the disk. None: nothing is
/// kept anywhere (tests).
pub fn clear_data(dir: Option<PathBuf>) {
    let Some(dir) = dir else { return };
    platform_clear(dir);
}

/// The last private tab closed (pkg2 T): what private tabs kept meanwhile goes (Linux: WebKit's
/// ephemeral data lasts as long as the app; Windows' InPrivate and the iPad's store that isn't
/// kept go with their tabs by themselves).
pub fn forget_private() {
    #[cfg(target_os = "linux")]
    linux::forget_private();
}

#[cfg(target_os = "linux")]
fn platform_clear(dir: PathBuf) {
    linux::clear(dir);
}

#[cfg(windows)]
fn platform_clear(dir: PathBuf) {
    windows::clear(dir);
}

#[cfg(target_os = "ios")]
fn platform_clear(_dir: PathBuf) {
    ios::clear();
}

#[cfg(not(any(target_os = "linux", windows, target_os = "ios")))]
fn platform_clear(dir: PathBuf) {
    let _ = std::fs::remove_dir_all(dir);
}

// --- pkg2 K: the blocker, kept marks -------------------------------------------------------------------

/// One of n0te's own scripts in a page, its answer (None: the page didn't answer in time).
fn ask_page(engine: &dyn Engine, js: String) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    engine.send(Command::Script(js, tx));
    rx.recv_timeout(Duration::from_secs(10)).ok()?.ok()
}

/// Where this device keeps the marks of web pages ("Markierungen merken"; None: nowhere, as
/// in tests that don't set one).
static MARKS_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Marks are written one at a time (the owner's and guests' come from threads).
static MARKS_WRITE: Mutex<()> = Mutex::new(());

/// Sets where marks are kept (the app at its start; tests).
pub fn set_marks_dir(dir: Option<PathBuf>) {
    *MARKS_DIR.lock().unwrap_or_else(|p| p.into_inner()) = dir;
}

/// The marks kept on this device (None: nowhere).
pub fn marks_store() -> Option<n0te_core::webmark::MarkStore> {
    MARKS_DIR.lock().unwrap_or_else(|p| p.into_inner()).clone().map(n0te_core::webmark::MarkStore::new)
}

/// Runs `job` (a finished mark's anchor, [`WebView::finish_mark`]) on a thread of its own and
/// keeps what it brings for page `url` of notebook `nb`.
pub fn keep_mark(job: impl FnOnce() -> Option<n0te_core::webmark::Kept> + Send + 'static, nb: String, url: String) {
    let _ = std::thread::Builder::new().name("n0te-mark".into()).spawn(move || {
        let (Some(kept), Some(store)) = (job(), marks_store()) else { return };
        let _one = MARKS_WRITE.lock().unwrap_or_else(|p| p.into_inner());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let _ = store.add(&nb, &url, kept, now);
    });
}

/// "Markierungen dieser Seite löschen" / "Alle gemerkten Markierungen löschen": what this device
/// keeps of page `url` of notebook `nb` (None: of every page) goes.
pub fn forget_marks(page: Option<(&str, &str)>) {
    let Some(store) = marks_store() else { return };
    let _one = MARKS_WRITE.lock().unwrap_or_else(|p| p.into_inner());
    let _ = match page {
        Some((nb, url)) => store.clear_page(nb, url),
        None => store.clear_all(),
    };
}

/// Puts the marks kept for page `url` of notebook `nb` back into `view` (a moment after it
/// loaded; once more a little later for what wasn't there yet).
pub fn restore_marks(view: &WebView, nb: &str, url: &str) {
    let Some(store) = marks_store() else { return };
    let kept = store.marks(nb, url);
    if kept.is_empty() {
        return;
    }
    let total = kept.len();
    let (first, again) = (view.restore_marks(kept.clone()), view.restore_marks(kept));
    let _ = std::thread::Builder::new().name("n0te-marks".into()).spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        if first() < total {
            std::thread::sleep(Duration::from_millis(2500));
            again();
        }
    });
}

/// The blocker changed ([`block::active`]): every open page applies it again.
fn platform_block() {
    #[cfg(target_os = "linux")]
    linux::block_changed();
    #[cfg(windows)]
    windows::block_changed();
    #[cfg(target_os = "ios")]
    ios::block_changed();
}

/// Whether the engine has the blocker's rules ready (WebKitGTK compiles its content filters
/// aside; elsewhere they are there at once). Tests wait for it.
pub fn block_ready() -> bool {
    #[cfg(target_os = "linux")]
    return linux::block_filters_ready();
    #[cfg(not(target_os = "linux"))]
    true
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
    fn the_search_in_the_page_answers_n_of_m() {
        let shared: Shared = Arc::new(Mutex::new(State::default()));
        found(&shared, "\"2/7\"");
        assert_eq!(lock(&shared).find, Some((2, 7)));
        found(&shared, "0/0");
        assert_eq!(lock(&shared).find, Some((0, 0)));
        found(&shared, "nonsense");
        assert_eq!(lock(&shared).find, Some((0, 0)), "unchanged");
        let js = find_script("a\"b</script>", 5);
        assert!(js.ends_with(r#"("a\"b</script>",1)"#), "{js}");
    }

    #[test]
    fn only_web_addresses_open() {
        let e = WebView::open("file:///etc/passwd", &Options::default()).unwrap_err();
        assert!(e.contains("file:///etc/passwd"), "{e}");
    }
}
