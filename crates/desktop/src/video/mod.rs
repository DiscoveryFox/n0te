//! Video notes in n0te Laptop and n0te Tablet (core `video`): one player per window, beside
//! the notebook in a small floating frame (the mini player) or in the video's place on a video
//! page; timestamp chips, stills, "Wichtig" marks, the transcript, chapters, the A–B loop,
//! slides, strokes that remember the video's time, pausing while the pen writes, watching
//! together. The Android app does the same (Video.kt).
//!
//! The player is a web view of its own ([`crate::web::WebView`], off screen like every page):
//! the video's page at the time asked for (its `<video>` steered by core's player script), or
//! n0te's player page for a local file, served from 127.0.0.1 ([`serve`]). What shows is the
//! video's part of the page's pictures, cut out and scaled into the frame.

pub mod serve;
mod view;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use iced::{Point, Rectangle, Subscription, Task, Vector};
use n0te_core::ink::Rect;
use n0te_core::video::captions::{self, Cue};
use n0te_core::video::player::{self, AbLoop, Cmd, Info, PageVideo, PenPause, Sound, State, Watch};
use n0te_core::video::slides::SlideWatch;
use n0te_core::video::{self as v, Chapter, Video, VideoFile};

use crate::app::{App, Message, Screen};
use crate::dialogs::off_thread;
use crate::i18n::{tr, trf};
use crate::web::{Options, WebView};

pub use view::{export_options, holes, layer, page_layers, page_video_meta, page_video_name, pane_item, search_results};

fn vm(m: Msg) -> Message {
    Message::Video(m)
}

/// The panel's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Transcript,
    Chapters,
    Marks,
    Tools,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Open video `video` of the open notebook at `t` (None: where it was last), in its frame
    /// `dock` (sheet, picture) or floating.
    Open { video: String, t: Option<f64>, dock: Option<(String, String)> },
    /// The browser's video into the player (`page`: as a video page too), and what its tab said.
    FromPane { page: bool },
    PaneVideo(Option<State>, String, String, bool),
    /// One of the page's videos picked (None: the small menu closed).
    PickVideo(Option<usize>),
    /// "+ → Video": the dialog (None closes it), what is typed, the format, done.
    Ask(bool),
    AskUrl(String),
    AskFormat(usize),
    AskDone,
    /// "Videodatei einfügen …" (`page`: as a video page), the file picked, stored.
    PickFile(bool),
    Picked(Option<PathBuf>, bool),
    Stored(Result<VideoFile, String>, bool),
    /// The engine changed something (new pictures); a tick.
    Changed,
    Tick,
    Answer(Option<State>),
    Info(Option<Info>),
    Toggle,
    Skip(f64),
    Seek(f64),
    Speed(bool),
    SpeedTo(f64),
    Mute,
    Close,
    /// "Zur Videoseite": the video's page in the browser beside.
    ToPage,
    /// Floating: dragged, let go (snaps to a corner), its size dragged.
    Drag(Vector),
    DragEnd,
    Resize(Vector),
    /// Out of the page's frame (or back into it).
    Undock,
    Panel(Option<Tab>),
    /// ⋯ on the player opened or closed (0.51.1).
    More(bool),
    // the notes
    Chip,
    Still,
    Grabbed(Result<player::Grab, Option<f64>>),
    Poster(Option<player::Grab>),
    Shot(Result<(Vec<u8>, u32, u32), String>, f64),
    Mark,
    MarkNote(String),
    MarkNoteDone,
    MarkEdit(String),
    MarkDelete(String),
    /// A chip, a still, a search hit, a selection: the video at that time.
    Jump(String, f64),
    // the transcript and chapters
    LoadCues,
    Cues(String),
    Fetched(String),
    CueQuery(String),
    CuePick(usize),
    Quote,
    Outline,
    // the tools
    LoopA,
    LoopB,
    LoopClear,
    Replay(bool),
    Slides(bool),
    Thumb(Option<(f64, Vec<u8>)>),
    SlideGrabbed(Result<player::Grab, Option<f64>>, f64),
    SlidesAll,
    SlidesFound(Result<Vec<Slide>, String>),
    StopScan,
    Together(bool),
    GuestsSteer(bool),
    Keep(bool),
    /// The export dialog's "Videos": links, attached, playable.
    Export(ExportVideos),
}

/// "Wichtig" mark being given a note.
#[derive(Debug, Clone)]
pub struct Note {
    pub mark: String,
    pub text: String,
}

/// Collecting slides while the video plays.
pub struct Slides {
    pub watch: SlideWatch,
    /// The group they go into (outline node) once the first came.
    pub group: Option<String>,
    pub count: usize,
    pub asked: Option<Instant>,
}

/// Scanning a whole local file for slides.
pub struct Scan {
    pub progress: Arc<AtomicU32>,
    pub stop: Arc<AtomicBool>,
}

/// The one player of the window.
pub struct Player {
    pub notebook: String,
    pub video: Video,
    /// The page the view shows (web: the video's page at a time; a file: n0te's player page).
    pub page: String,
    pub local: bool,
    pub view: Result<WebView, String>,
    pub state: State,
    /// When `state` came.
    pub heard: Instant,
    /// A question to the page is out (since).
    pub asking: Option<Instant>,
    pub opened: Instant,
    /// Seek there once the video is there; play then.
    pub start_at: Option<f64>,
    pub play_on_ready: bool,
    pub info_asked: bool,
    pub poster_asked: bool,
    pub info: Option<Info>,
    /// In a video page's frame: (sheet, picture).
    pub dock: Option<(String, String)>,
    /// Floating: top left (window px) and width.
    pub pos: Point,
    pub width: f32,
    pub panel: Option<Tab>,
    /// ⋯ on the player is open: speed, important mark, transcript, the page, docking (0.51.1).
    pub more: bool,
    pub ab: AbLoop,
    pub pen: PenPause,
    pub replay: bool,
    pub slides: Option<Slides>,
    pub scan: Option<Scan>,
    pub cues: Option<Vec<Cue>>,
    pub cues_lang: String,
    /// Why there is no transcript (shown in its tab), or "…" while it loads.
    pub cues_note: Option<String>,
    /// Caption files still to try, and since when one is being fetched.
    pub to_fetch: Vec<String>,
    pub fetching: Option<Instant>,
    pub query: String,
    pub picked: BTreeSet<usize>,
    pub note: Option<Note>,
    pub together: bool,
    pub guests_steer: bool,
    /// Following someone (their changes are not sent on).
    pub following: Option<Instant>,
    /// Watching together, this device steers (it acted last): only it tells the others.
    pub leading: bool,
    /// What was last told the others (playing, rate) and when.
    pub told: Option<(bool, f64, Instant)>,
    /// The position kept in the notebook last (when, where).
    pub saved: (Instant, f64),
    /// Sound (0.52.0): a page that muted its video by itself is unmuted; the person's choice stays.
    pub sound: Sound,
}

impl Player {
    /// The video's time now (s): the last answer moved on while it plays.
    pub fn now(&self) -> f64 {
        let s = &self.state;
        if s.playing() { (s.t + self.heard.elapsed().as_secs_f64() * s.rate).min(if s.duration > 0.0 { s.duration } else { v::MAX_TIME }) } else { s.t }
    }

    fn ask(&mut self, cmd: Cmd, then: impl Fn(String) -> Msg + Send + 'static) -> Task<Message> {
        let Ok(view) = &self.view else { return Task::none() };
        let job = view.script_job(player::script(&cmd), Duration::from_secs(6));
        Task::perform(off_thread(job), move |r| vm(then(r.unwrap_or_default())))
    }

    /// Tells the page to do `cmd` (its answer is the new state).
    fn command(&mut self, cmd: Cmd) -> Task<Message> {
        self.asking = Some(Instant::now());
        self.ask(cmd, |s| Msg::Answer(player::parse_state(&s)))
    }

    fn aspect(&self) -> f32 {
        self.state.aspect()
    }
}

/// The video part of the app (`App::video`).
#[derive(Default)]
pub struct Videos {
    pub player: Option<Player>,
    /// The pen's last stroke: notebook, sheet, its box, when.
    pub last_ink: Option<(String, String, Rect, Instant)>,
    /// When the pen went down: the video and its time then (for the stroke written).
    pub ink_at: Option<(String, f64)>,
    /// "+ → Video".
    pub ask: Option<Ask>,
    /// Watching together: messages sent.
    pub seq: u64,
    /// The last message heard from whoever steers (and when, from a guest) and its device.
    pub heard: Option<(Watch, Instant, bool)>,
    pub heard_from: String,
    /// A video page just made for a video not playing yet: its frame (video, sheet, picture).
    pub pending_dock: Option<(String, String, String)>,
    /// The PDF export's "Videos".
    pub export: ExportVideos,
    /// "Video im Mini-Player" / "Video als Seite" on a page with several videos: which one
    /// (0.52.0; a small menu where the browser's menu was).
    pub pick: Option<Pick>,
}

/// The page's videos to pick one from.
#[derive(Debug, Clone)]
pub struct Pick {
    pub at: Rectangle,
    /// As a video page too.
    pub page: bool,
    pub videos: Vec<PageVideo>,
    /// The page's title (for its own videos without a name of their own).
    pub title: String,
}

/// "Videos" in the PDF export: links to the videos (picture + link, the default), their local
/// copies attached, playable in Adobe Acrobat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExportVideos {
    pub links: bool,
    pub attach: bool,
    pub playable: bool,
}

impl Default for ExportVideos {
    fn default() -> Self {
        ExportVideos { links: true, attach: false, playable: false }
    }
}

/// "+ → Video": an address or a file, the page's format.
#[derive(Debug, Clone, Default)]
pub struct Ask {
    pub url: String,
    pub format: usize,
}

/// The floating player's width at first and its limits (px).
pub const WIDTH: f32 = 380.0;
pub const MIN_W: f32 = 260.0;
pub const MAX_W: f32 = 900.0;
/// The controls under the picture (px).
pub const BAR_H: f32 = 64.0;
/// Space from the window's edges (px) and the editor's bar above.
const EDGE: f32 = 16.0;
const TOP: f32 = 64.0;

/// The size of the floating player (with its controls) at `width`.
pub fn float_size(p: &Player) -> (f32, f32) {
    let w = p.width.clamp(MIN_W, MAX_W);
    (w, w / p.aspect() + BAR_H)
}

/// Where the floating player is: kept inside `window`.
pub fn float_rect(p: &Player, window: iced::Size) -> Rectangle {
    let (w, h) = float_size(p);
    let x = p.pos.x.clamp(EDGE, (window.width - w - EDGE).max(EDGE));
    let y = p.pos.y.clamp(TOP, (window.height - h - EDGE).max(TOP));
    Rectangle::new(Point::new(x, y), iced::Size::new(w, h))
}

/// The corner nearest to where it was let go.
fn snap(p: &mut Player, window: iced::Size) {
    let r = float_rect(p, window);
    let right = r.center_x() > window.width / 2.0;
    let bottom = r.center_y() > window.height / 2.0;
    p.pos = Point::new(if right { window.width - r.width - EDGE } else { EDGE }, if bottom { window.height - r.height - EDGE } else { TOP });
}

/// What the app listens to while a player is open: its pictures and a tick (4 a second while
/// playing, else 1).
pub fn subscription(app: &App) -> Subscription<Message> {
    let Some(p) = &app.video.player else { return Subscription::none() };
    let fast = p.state.playing() || p.start_at.is_some() || p.asking.is_some() || p.slides.is_some() || p.fetching.is_some();
    Subscription::batch([crate::web::subscription().map(|_| vm(Msg::Changed)), if fast { Subscription::run(fast_ticks).map(|_| vm(Msg::Tick)) } else { Subscription::run(slow_ticks).map(|_| vm(Msg::Tick)) }])
}

fn fast_ticks() -> iced::futures::channel::mpsc::UnboundedReceiver<()> {
    ticks(Duration::from_millis(250))
}

fn slow_ticks() -> iced::futures::channel::mpsc::UnboundedReceiver<()> {
    ticks(Duration::from_millis(1000))
}

fn ticks(every: Duration) -> iced::futures::channel::mpsc::UnboundedReceiver<()> {
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        while tx.unbounded_send(()).is_ok() {
            std::thread::sleep(every);
        }
    });
    rx
}

// --- helpers on the app --------------------------------------------------------------------------

/// The notebook the videos edited belong to: the player's (in whichever pane shows it), else
/// the active pane's; with its id.
fn notebook(app: &App) -> Option<(String, std::rc::Rc<n0te_core::notebook::Notebook>)> {
    match app.video.player.as_ref().map(|p| p.notebook.clone()) {
        Some(id) => match &app.screen {
            Screen::Notebook(s) => s.panes.iter().find(|o| o.id == id).map(|o| (o.id.clone(), o.nb.clone())),
            Screen::Library => None,
        },
        None => app.pane().map(|o| (o.id.clone(), o.nb.clone())),
    }
}

/// A change to the videos of the player's notebook (else the active pane's; not a page edit),
/// saved.
fn edit_videos<T>(app: &mut App, f: impl FnOnce(&n0te_core::notebook::Notebook) -> n0te_core::Result<T>) -> Option<T> {
    let (id, nb) = notebook(app)?;
    edit_videos_in(app, id, nb, f)
}

/// [`edit_videos`] in notebook `id` (shown in a pane).
fn edit_videos_of<T>(app: &mut App, id: &str, f: impl FnOnce(&n0te_core::notebook::Notebook) -> n0te_core::Result<T>) -> Option<T> {
    let nb = match &app.screen {
        Screen::Notebook(s) => s.panes.iter().find(|o| o.id == id).map(|o| o.nb.clone())?,
        Screen::Library => return None,
    };
    edit_videos_in(app, id.to_string(), nb, f)
}

fn edit_videos_in<T>(app: &mut App, id: String, nb: std::rc::Rc<n0te_core::notebook::Notebook>, f: impl FnOnce(&n0te_core::notebook::Notebook) -> n0te_core::Result<T>) -> Option<T> {
    if app.read_only_nb(&id) {
        app.say(tr("Nur lesen: ändern kann, wer dich eingeladen hat"));
        return None;
    }
    match f(&nb) {
        Ok(t) => {
            if let Err(e) = app.lib.save_notebook(&nb) {
                app.say(trf("Speichern fehlgeschlagen: {}", &[&e]));
            }
            app.changed(&id, Some(&[]));
            Some(t)
        }
        Err(e) => {
            app.say(trf("Nicht geändert: {}", &[&e]));
            None
        }
    }
}

/// Notes go onto the active pane's pages: only when it shows the player's notebook.
fn notes_here(app: &mut App) -> bool {
    let ok = app.video.player.as_ref().is_some_and(|p| app.notebook_id().as_deref() == Some(p.notebook.as_str()));
    if !ok && app.video.player.is_some() {
        app.say(tr("Das Video gehört zu dem Notizbuch daneben: erst dort hineintippen"));
    }
    ok
}

/// The player's video read again from the notebook (after an edit).
fn refresh(app: &mut App) {
    let Some((_, nb)) = notebook(app) else { return };
    if let Some(p) = &mut app.video.player
        && let Some(v) = nb.video(&p.video.id)
    {
        p.video = v;
    }
}

/// The page in view: (sheet id, its size, the part in view (x, y, w, h), board).
pub type InView = (String, f32, f32, (f32, f32, f32, f32), bool);

/// A slide found: its time, JPEG and size.
pub type Slide = (f64, Vec<u8>, u32, u32);

fn page_in_view(app: &App) -> Option<InView> {
    let o = app.pane()?;
    let c = o.camera;
    let page = o.pages.sheet_in_view(&c)?;
    let view = c.view_rect();
    let r = page.rect;
    let part = ((view.x0 - r.x0).max(0.0), (view.y0 - r.y0).max(0.0), (view.x1.min(r.x1) - view.x0.max(r.x0)).max(1.0), (view.y1.min(r.y1) - view.y0.max(r.y0)).max(1.0));
    Some((page.sheet_id.clone(), r.width(), r.height(), part, page.is_board()))
}

/// Where the pen wrote last on the page in view (its box), if a moment ago.
fn last_ink_on(app: &App, sheet: &str) -> Option<Rect> {
    let nb = app.notebook_id()?;
    app.video.last_ink.as_ref().filter(|(n, s, _, at)| *n == nb && s == sheet && at.elapsed() < Duration::from_secs(180)).map(|(_, _, r, _)| *r)
}

/// The placeholder picture of a video without one yet: dark, 16:9, a play sign.
fn placeholder() -> Vec<u8> {
    let (w, h) = (480u32, 270u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            // A triangle in the middle.
            let (cx, cy) = (x as f32 - w as f32 / 2.0 + 18.0, y as f32 - h as f32 / 2.0);
            let tri = (0.0..=48.0).contains(&cx) && cy.abs() <= (48.0 - cx) * 0.6;
            let v = if tri { 235 } else { 32 };
            rgba[i..i + 4].copy_from_slice(&[v, v, if tri { 240 } else { 38 }, 255]);
        }
    }
    crate::web::encode_jpeg(&rgba, w, h, w, 85).unwrap_or_default()
}

// --- opening and closing ---------------------------------------------------------------------------

fn open_view(url: &str, aspect: f32, data: Option<PathBuf>) -> Result<WebView, String> {
    // Web pages at a laptop's width (the video large in it); n0te's player page as the video.
    let (w, h) = if url.starts_with("http://127.0.0.1:") { (960, (960.0 / aspect.clamp(0.3, 4.0)) as u32) } else { (1280, 800) };
    WebView::open(url, &Options { data_dir: data, width: w, height: h, scale: 0.0, private: false, media: true })
}

/// Opens `video` at `t` (None: where it was watched last) — floating, or in frame `dock`.
pub fn open(app: &mut App, video: &str, t: Option<f64>, dock: Option<(String, String)>) -> Task<Message> {
    let Some((nb_id, nb)) = app.pane().map(|o| (o.id.clone(), o.nb.clone())) else { return Task::none() };
    let Some(vid) = nb.video(video) else {
        app.say(tr("Dieses Video gibt es im Notizbuch nicht mehr"));
        return Task::none();
    };
    let at = t.unwrap_or_else(|| vid.resume_at());
    let dock = dock.or_else(|| app.video.pending_dock.take().filter(|(v, _, _)| *v == vid.id).map(|(_, s, f)| (s, f)));
    // The same video: just go there.
    if let Some(p) = &mut app.video.player
        && p.video.id == vid.id
        && p.notebook == nb_id
    {
        if dock.is_some() {
            p.dock = dock;
        }
        p.start_at = None;
        let task = p.command(Cmd::Seek(at));
        let play = p.command(Cmd::Play);
        return Task::batch([task, play]);
    }
    close(app);
    let data = app.persist_settings.then(crate::web::data_dir);
    // A local copy plays here when it is on this device; else the page.
    let file = vid.file.as_ref().and_then(|f| app.lib.blob_path(&f.blob).ok().filter(|p| p.exists()).map(|p| (p, f.name.clone())));
    let (page, local) = match (&file, vid.url.is_empty()) {
        (Some((path, name)), _) => match serve::player_url(path.clone(), name) {
            Some(u) => (u, true),
            None => return say(app, tr("Die Videodatei lässt sich hier nicht abspielen")),
        },
        (None, false) => (v::link_at(&vid.url, at), false),
        (None, true) => return say(app, tr("Die Videodatei ist auf diesem Gerät (noch) nicht da")),
    };
    let view = open_view(&page, 16.0 / 9.0, data);
    let window = app.window;
    let width = WIDTH.min(window.width * 0.4).max(MIN_W);
    let pos = Point::new(window.width - width - EDGE, window.height - width * 9.0 / 16.0 - BAR_H - EDGE);
    let failed = view.as_ref().err().cloned();
    app.video.player = Some(Player {
        notebook: nb_id,
        video: vid,
        page,
        local,
        view,
        state: State::default(),
        heard: Instant::now(),
        asking: None,
        opened: Instant::now(),
        start_at: Some(at),
        play_on_ready: true,
        info_asked: false,
        poster_asked: false,
        info: None,
        dock,
        pos,
        width,
        panel: None,
        more: false,
        ab: AbLoop::default(),
        pen: PenPause::default(),
        replay: false,
        slides: None,
        scan: None,
        cues: None,
        cues_lang: String::new(),
        cues_note: None,
        to_fetch: Vec::new(),
        fetching: None,
        query: String::new(),
        picked: BTreeSet::new(),
        note: None,
        together: false,
        guests_steer: false,
        following: None,
        leading: false,
        told: None,
        saved: (Instant::now(), at),
        sound: Sound::default(),
    });
    if let Some(why) = failed {
        app.say(why);
    }
    Task::none()
}

fn say(app: &mut App, s: &str) -> Task<Message> {
    app.say(s);
    Task::none()
}

/// Closes the player (the position kept in the notebook).
pub fn close(app: &mut App) {
    let Some(p) = app.video.player.take() else { return };
    crate::pages::set_replay(None);
    if let Some(s) = &p.scan {
        s.stop.store(true, Ordering::Relaxed);
    }
    if p.local {
        serve::forget(&p.page);
    }
    let t = p.now();
    if p.state.ok && t > 0.0 {
        let id = p.video.id.clone();
        edit_videos_of(app, &p.notebook, |nb| nb.set_video_position(&id, t));
    }
    if p.together {
        tell(app, &p, false);
    }
}

/// A player of a notebook other than the active pane's closes (something new for the active
/// one comes).
fn other_notebook_closes(app: &mut App) {
    if app.video.player.as_ref().is_some_and(|p| app.notebook_id().as_deref() != Some(p.notebook.as_str())) {
        close(app);
    }
}

/// The open notebook closes (or another opens): its player goes.
pub fn notebook_closed(app: &mut App) {
    if app.video.player.as_ref().is_some_and(|p| app.pane_showing(&p.notebook).is_none()) {
        close(app);
    }
}

// --- the update ------------------------------------------------------------------------------------

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Open { video, t, dock } => open(app, &video, t, dock),
        Msg::Jump(video, t) => {
            if app.video.player.as_ref().is_some_and(|p| p.video.id == video) {
                let p = app.video.player.as_mut().expect("there");
                p.pen.forget();
                return Task::batch([p.command(Cmd::Seek(t)), p.command(Cmd::Play)]);
            }
            open(app, &video, Some(t), None)
        }
        Msg::FromPane { page } => from_pane(app, page),
        Msg::PickVideo(i) => picked_video(app, i),
        Msg::PaneVideo(state, url, title, page) => from_pane_answer(app, state, url, title, page),
        Msg::Ask(on) => {
            app.video.ask = on.then(Ask::default);
            if on {
                app.chrome.menu = None;
                return iced::widget::operation::focus(iced::widget::Id::new("n0te-video-ask"));
            }
            Task::none()
        }
        Msg::AskUrl(u) => {
            if let Some(a) = &mut app.video.ask {
                a.url = u;
            }
            Task::none()
        }
        Msg::AskFormat(i) => {
            if let Some(a) = &mut app.video.ask {
                a.format = i.min(v::PAGE_FORMATS.len() - 1);
            }
            Task::none()
        }
        Msg::AskDone => {
            let Some(a) = app.video.ask.clone() else { return Task::none() };
            let Some(url) = n0te_core::webshare::address(&a.url).filter(|u| n0te_core::webshare::is_web(u) && !n0te_core::browser::is_search_page(u)) else {
                return say(app, tr("Keine Webadresse"));
            };
            app.video.ask = None;
            other_notebook_closes(app);
            let Some(id) = edit_videos(app, |nb| nb.add_video(&url, "", 0.0)) else { return Task::none() };
            let t = v::time_in_url(&url);
            video_page(app, &id, v::PAGE_FORMATS[a.format]);
            open(app, &id, t, None)
        }
        Msg::PickFile(page) => {
            app.chrome.menu = None;
            let format = app.video.ask.as_ref().map(|a| a.format).unwrap_or(0);
            app.video.ask = None;
            let _ = format;
            let exts: &[&str] = &["mp4", "m4v", "webm", "mkv", "mov", "ogv", "m4a", "mp3", "opus", "ogg"];
            Task::perform(off_thread(move || crate::dialogs::pick_files(tr("Videodatei einfügen"), &[(tr("Videos"), exts)], false).into_iter().next()), move |p| vm(Msg::Picked(p, page)))
        }
        Msg::Picked(None, _) => Task::none(),
        Msg::Picked(Some(path), page) => {
            let lib = app.lib.root().to_path_buf();
            app.say(tr("Videodatei wird übernommen …"));
            Task::perform(
                off_thread(move || {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Video".into());
                    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    let lib = n0te_core::store::Library::open(lib).map_err(|e| e.to_string())?;
                    let blob = lib.put_blob_file(&path).map_err(|e| e.to_string())?;
                    Ok(VideoFile { blob, mime: player::mime_of(&name).to_string(), name, bytes })
                }),
                move |r| vm(Msg::Stored(r, page)),
            )
        }
        Msg::Stored(Err(e), _) => say(app, &trf("Videodatei nicht übernommen: {}", &[&e])),
        Msg::Stored(Ok(file), page) => {
            let title = file.name.rsplit_once('.').map_or(file.name.as_str(), |(a, _)| a).to_string();
            other_notebook_closes(app);
            let Some(id) = edit_videos(app, |nb| nb.add_video_file(&file, &title, 0.0)) else { return Task::none() };
            if page {
                video_page(app, &id, v::PAGE_FORMATS[0]);
            }
            open(app, &id, Some(0.0), None)
        }
        Msg::Changed => {
            crate::web::seen();
            Task::none()
        }
        Msg::Tick => tick(app),
        Msg::Answer(s) => answered(app, s),
        Msg::Info(i) => got_info(app, i),
        Msg::Toggle => {
            let Some(p) = &mut app.video.player else { return Task::none() };
            p.pen.forget();
            p.leading = p.together;
            let cmd = if p.state.playing() { Cmd::Pause } else { Cmd::Play };
            p.command(cmd)
        }
        Msg::Skip(dt) => with(app, |p| {
            p.pen.forget();
            p.leading = p.together;
            p.command(Cmd::Skip(dt))
        }),
        Msg::Seek(t) => with(app, |p| {
            p.pen.forget();
            p.leading = p.together;
            p.command(Cmd::Seek(t))
        }),
        Msg::Speed(up) => with(app, |p| {
            p.leading = p.together;
            let r = player::next_speed(p.state.rate, up);
            p.command(Cmd::Rate(r))
        }),
        Msg::SpeedTo(r) => with(app, |p| {
            p.leading = p.together;
            p.command(Cmd::Rate(r))
        }),
        Msg::Mute => with(app, |p| {
            let m = !p.state.muted;
            // The person's choice: n0te doesn't unmute it again.
            p.sound.user(m);
            p.command(Cmd::Mute(m))
        }),
        Msg::Close => {
            close(app);
            Task::none()
        }
        Msg::More(on) => {
            if let Some(p) = &mut app.video.player {
                p.more = on;
            }
            Task::none()
        }
        Msg::ToPage => {
            let Some(p) = &mut app.video.player else { return Task::none() };
            if p.video.url.is_empty() {
                return say(app, tr("Dieses Video ist eine Datei: es hat keine Seite im Netz"));
            }
            let url = v::link_at(&p.video.url, p.now());
            let pause = p.command(Cmd::Pause);
            Task::batch([pause, app.open_web(&url)])
        }
        Msg::Drag(d) => {
            let window = app.window;
            if let Some(p) = &mut app.video.player {
                if p.dock.is_some() {
                    p.dock = None;
                }
                let r = float_rect(p, window);
                p.pos = Point::new(r.x + d.x, r.y + d.y);
            }
            Task::none()
        }
        Msg::DragEnd => {
            let window = app.window;
            if let Some(p) = &mut app.video.player {
                snap(p, window);
            }
            Task::none()
        }
        Msg::Resize(d) => {
            let window = app.window;
            if let Some(p) = &mut app.video.player {
                // Its grip is at the corner away from the window's edge: dragged out, it grows.
                let r = float_rect(p, window);
                let left = r.center_x() > window.width / 2.0;
                let dw = if left { -d.x } else { d.x };
                let nw = (p.width + dw).clamp(MIN_W, MAX_W.min(window.width * 0.7));
                if left {
                    p.pos.x = r.x - (nw - r.width);
                }
                if r.center_y() > window.height / 2.0 {
                    p.pos.y = r.y - (nw - r.width) / p.aspect();
                }
                p.width = nw;
            }
            Task::none()
        }
        Msg::Undock => {
            if let Some(p) = &mut app.video.player {
                p.dock = None;
            }
            Task::none()
        }
        Msg::Panel(tab) => {
            let Some(p) = &mut app.video.player else { return Task::none() };
            p.panel = tab;
            if matches!(tab, Some(Tab::Transcript)) && p.cues.is_none() && p.cues_note.is_none() {
                return update(app, Msg::LoadCues);
            }
            Task::none()
        }
        Msg::Chip => chip(app),
        Msg::Still => with(app, |p| p.ask(Cmd::Grab(1920), |s| Msg::Grabbed(player::parse_grab(&s)))),
        Msg::Grabbed(g) => grabbed(app, g),
        Msg::Poster(g) => poster(app, g),
        Msg::Shot(r, t) => shot(app, r, t),
        Msg::Mark => {
            let Some(p) = &app.video.player else { return Task::none() };
            let (id, t) = (p.video.id.clone(), p.now());
            let Some(mark) = edit_videos(app, |nb| nb.add_video_mark(&id, t, "")) else { return Task::none() };
            refresh(app);
            if let Some(p) = &mut app.video.player {
                p.note = Some(Note { mark, text: String::new() });
                p.panel = Some(Tab::Marks);
            }
            app.say(trf("Wichtig bei {}", &[&v::fmt_time(t)]));
            iced::widget::operation::focus(iced::widget::Id::new("n0te-video-note"))
        }
        Msg::MarkNote(text) => {
            if let Some(n) = app.video.player.as_mut().and_then(|p| p.note.as_mut()) {
                n.text = text.chars().take(v::MAX_NOTE).collect();
            }
            Task::none()
        }
        Msg::MarkNoteDone => {
            let Some(p) = &mut app.video.player else { return Task::none() };
            let Some(n) = p.note.take() else { return Task::none() };
            let id = p.video.id.clone();
            let t = p.video.marks.iter().find(|m| m.id == n.mark).map(|m| m.t);
            if let Some(t) = t {
                edit_videos(app, |nb| nb.set_video_mark(&id, &n.mark, t, &n.text));
                refresh(app);
            }
            Task::none()
        }
        Msg::MarkEdit(mark) => {
            if let Some(p) = &mut app.video.player {
                let text = p.video.marks.iter().find(|m| m.id == mark).map(|m| m.note.clone()).unwrap_or_default();
                p.note = Some(Note { mark, text });
            }
            iced::widget::operation::focus(iced::widget::Id::new("n0te-video-note"))
        }
        Msg::MarkDelete(mark) => {
            let Some(p) = &app.video.player else { return Task::none() };
            let id = p.video.id.clone();
            edit_videos(app, |nb| nb.remove_video_mark(&id, &mark));
            refresh(app);
            Task::none()
        }
        Msg::LoadCues => load_cues(app),
        Msg::Cues(s) => got_cues(app, s),
        Msg::Fetched(s) => fetched(app, s),
        Msg::CueQuery(q) => {
            if let Some(p) = &mut app.video.player {
                p.query = q.chars().take(200).collect();
            }
            Task::none()
        }
        Msg::CuePick(i) => {
            if let Some(p) = &mut app.video.player
                && !p.picked.remove(&i)
            {
                p.picked.insert(i);
            }
            Task::none()
        }
        Msg::Quote => quote(app),
        Msg::Outline => outline(app),
        Msg::LoopA => with(app, |p| {
            let t = p.now();
            p.ab.set_a(t);
            Task::none()
        }),
        Msg::LoopB => with(app, |p| {
            let t = p.now();
            p.ab.set_b(t);
            Task::none()
        }),
        Msg::LoopClear => with(app, |p| {
            p.ab.clear();
            Task::none()
        }),
        Msg::Replay(on) => {
            if let Some(p) = &mut app.video.player {
                p.replay = on;
                crate::pages::set_replay(on.then(|| (p.video.id.clone(), p.now())));
            }
            Task::none()
        }
        Msg::Slides(on) => {
            if let Some(p) = &mut app.video.player {
                p.slides = on.then(|| Slides { watch: SlideWatch::new(), group: None, count: 0, asked: None });
            }
            Task::none()
        }
        Msg::Thumb(t) => thumb(app, t),
        Msg::SlideGrabbed(g, t) => slide_grabbed(app, g, t),
        Msg::SlidesAll => slides_all(app),
        Msg::SlidesFound(r) => slides_found(app, r),
        Msg::StopScan => {
            if let Some(s) = app.video.player.as_ref().and_then(|p| p.scan.as_ref()) {
                s.stop.store(true, Ordering::Relaxed);
            }
            Task::none()
        }
        Msg::Together(on) => {
            let Some(p) = &mut app.video.player else { return Task::none() };
            p.together = on;
            p.leading = on;
            p.told = None;
            let p = app.video.player.take().expect("there");
            tell(app, &p, on);
            app.video.player = Some(p);
            Task::none()
        }
        Msg::GuestsSteer(on) => {
            let Some(p) = &mut app.video.player else { return Task::none() };
            p.guests_steer = on;
            let p = app.video.player.take().expect("there");
            if p.together {
                tell(app, &p, true);
            }
            app.video.player = Some(p);
            Task::none()
        }
        Msg::Export(e) => {
            // Playable needs the file in the PDF.
            app.video.export = ExportVideos { attach: e.attach || e.playable, ..e };
            Task::none()
        }
        Msg::Keep(on) => {
            let Some(p) = &app.video.player else { return Task::none() };
            let id = p.video.id.clone();
            edit_videos(app, |nb| nb.set_video_keep(&id, on));
            refresh(app);
            Task::none()
        }
    }
}

fn with(app: &mut App, f: impl FnOnce(&mut Player) -> Task<Message>) -> Task<Message> {
    match &mut app.video.player {
        Some(p) => f(p),
        None => Task::none(),
    }
}

// --- the page's answers ------------------------------------------------------------------------------

fn tick(app: &mut App) -> Task<Message> {
    notebook_closed(app);
    let back = f64::from(app.settings.video_back);
    let Some(p) = &mut app.video.player else { return Task::none() };
    let mut tasks = Vec::new();
    // The pen let go a moment ago: on, a little back.
    if let Some(back) = p.pen.tick(now_ms(), back) {
        let t = (p.now() - back).max(0.0);
        tasks.push(p.command(Cmd::Seek(t)));
        tasks.push(p.command(Cmd::Play));
    }
    // A question that got no answer is given up.
    if p.asking.is_some_and(|t| t.elapsed() > Duration::from_secs(7)) {
        p.asking = None;
    }
    if p.asking.is_none() {
        p.asking = Some(Instant::now());
        tasks.push(p.ask(Cmd::State, |s| Msg::Answer(player::parse_state(&s))));
    }
    // Slides: a sample about every second.
    if p.state.playing()
        && let Some(sl) = &mut p.slides
        && sl.asked.is_none_or(|t| t.elapsed() >= Duration::from_millis(900))
    {
        sl.asked = Some(Instant::now());
        tasks.push(p.ask(Cmd::Thumb, |s| Msg::Thumb(player::parse_thumb(&s))));
    }
    // The transcript's file being fetched by the page.
    if p.fetching.is_some_and(|t| t.elapsed() > Duration::from_millis(300)) {
        tasks.push(p.ask(Cmd::Fetched, Msg::Fetched));
    }
    Task::batch(tasks)
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

fn answered(app: &mut App, s: Option<State>) -> Task<Message> {
    let Some(p) = &mut app.video.player else { return Task::none() };
    p.asking = None;
    let Some(s) = s else { return Task::none() };
    crate::pages::set_replay(p.replay.then(|| (p.video.id.clone(), s.t)));
    let before = (p.state.playing(), p.state.rate, p.state.t);
    p.state = s;
    p.heard = Instant::now();
    let mut tasks = Vec::new();
    if p.state.ok && p.state.duration > 0.0 && (p.video.duration - p.state.duration).abs() > 1.0 {
        let (id, d) = (p.video.id.clone(), p.state.duration);
        p.video.duration = d;
        edit_videos(app, |nb| nb.set_video_duration(&id, d));
    }
    let Some(p) = &mut app.video.player else { return Task::none() };
    if p.state.ok {
        // There: where it was asked to start, playing.
        if let Some(at) = p.start_at.take() {
            if (p.state.t - at).abs() > 1.5 {
                tasks.push(p.command(Cmd::Seek(at)));
            }
            if p.play_on_ready && !p.state.playing() {
                tasks.push(p.command(Cmd::Play));
            }
            if !p.local {
                tasks.push(p.ask(Cmd::Show, |_| Msg::Changed));
            }
        }
        if !p.info_asked {
            p.info_asked = true;
            tasks.push(p.ask(Cmd::Info, |s| Msg::Info(player::parse_info(&s))));
        }
        // Sound: YouTube plays muted when it starts on its own; n0te turns the sound on (not
        // when the person turned it off).
        if p.sound.check(&p.state, now_ms()) {
            tasks.push(p.command(Cmd::Mute(false)));
        }
        // Its picture once it shows something.
        if !p.poster_asked && p.video.poster.is_empty() && p.state.video_w > 0 && p.state.t > 0.3 {
            p.poster_asked = true;
            tasks.push(p.ask(Cmd::Grab(960), |s| Msg::Poster(player::parse_grab(&s).ok())));
        }
        // The loop.
        if let Some(a) = p.ab.check(p.state.t, p.state.ended) {
            tasks.push(p.command(Cmd::Seek(a)));
            if p.state.ended {
                tasks.push(p.command(Cmd::Play));
            }
        }
    } else if p.opened.elapsed() > Duration::from_secs(3) && p.start_at.is_some() && !p.state.embeds.is_empty() && !p.local {
        // No video in the page itself, but a player of another site in it (Moodle with YouTube):
        // that one.
        let embed = p.state.embeds[0].clone();
        p.page = embed.clone();
        if let Ok(view) = &p.view {
            view.navigate(&embed);
        }
        p.opened = Instant::now();
    }
    // The position kept now and then (and on pause): "Weiter bei" on the other devices.
    let t = p.state.t;
    let paused_now = before.0 && !p.state.playing();
    let keep = p.state.ok && (paused_now || p.saved.0.elapsed() > Duration::from_secs(30)) && (t - p.saved.1).abs() >= 2.0;
    let changed = before.0 != p.state.playing() || (before.1 - p.state.rate).abs() > 0.01 || (p.state.t - before.2 - p.heard.elapsed().as_secs_f64()).abs() > 2.5;
    if keep {
        p.saved = (Instant::now(), t);
        let id = p.video.id.clone();
        edit_videos(app, |nb| nb.set_video_position(&id, t));
    }
    // Watching together: changes go out at once, else every few seconds while it plays.
    if let Some(p) = app.video.player.take() {
        let due = p.together && p.leading && p.following.is_none_or(|f| f.elapsed() > Duration::from_secs(2)) && (changed || p.told.is_none_or(|(_, _, at)| at.elapsed() > Duration::from_secs(5)));
        if due {
            tell(app, &p, true);
        }
        let mut p = p;
        if due {
            p.told = Some((p.state.playing(), p.state.rate, Instant::now()));
        }
        app.video.player = Some(p);
    }
    Task::batch(tasks)
}

fn got_info(app: &mut App, info: Option<Info>) -> Task<Message> {
    let Some(info) = info else { return Task::none() };
    let Some(p) = &mut app.video.player else { return Task::none() };
    let id = p.video.id.clone();
    let (title, dur, chapters) = (info.title.clone(), info.duration, info.chapters.clone());
    let set_title = p.video.title.is_empty() && !title.is_empty();
    let set_chapters = p.video.chapters.is_empty() && !chapters.is_empty();
    p.info = Some(info);
    edit_videos(app, |nb| {
        if set_title {
            nb.set_video_title(&id, &title)?;
        }
        if dur > 0.0 {
            nb.set_video_duration(&id, dur)?;
        }
        if set_chapters {
            nb.set_video_chapters(&id, &chapters)?;
        }
        Ok(())
    });
    refresh(app);
    Task::none()
}

// --- the browser's video, "+ → Video", video pages ------------------------------------------------------

/// "Im Mini-Player" / "Als Video-Seite" in the browser: the video of the page shown there.
fn from_pane(app: &mut App, page: bool) -> Task<Message> {
    let mut at = None;
    if let Screen::Notebook(s) = &mut app.screen
        && let Some(w) = &mut s.web
    {
        at = w.tools.take();
    }
    let Screen::Notebook(s) = &app.screen else { return Task::none() };
    let Some(w) = &s.web else { return Task::none() };
    let Ok(view) = &w.view else { return Task::none() };
    let url = view.url();
    let title = view.title();
    if !n0te_core::webshare::is_web(&url) {
        return say(app, tr("Auf dieser Seite ist kein Video"));
    }
    // 0.52.0: several videos on the page: which one (a small menu where "In die Notizen" was).
    if w.page_videos.len() > 1 {
        let at = at.unwrap_or_else(|| Rectangle::new(Point::new((app.window.width - 60.0).max(0.0), 10.0), iced::Size::new(40.0, 40.0)));
        app.video.pick = Some(Pick { at, page, videos: w.page_videos.clone(), title });
        return Task::none();
    }
    // The tab's own video pauses (the player takes over where it was).
    let job = view.script_job(player::script(&Cmd::Pause), Duration::from_secs(4));
    Task::perform(off_thread(job), move |r| vm(Msg::PaneVideo(r.ok().and_then(|s| player::parse_state(&s)), url.clone(), title.clone(), page)))
}

/// One of the page's videos picked: the browser's videos pause (the player takes over), it goes
/// into the notebook and the player.
fn picked_video(app: &mut App, i: Option<usize>) -> Task<Message> {
    let Some(pick) = app.video.pick.take() else { return Task::none() };
    let Some(v) = i.and_then(|i| pick.videos.get(i)).cloned() else { return Task::none() };
    let mut tasks = Vec::new();
    if let Screen::Notebook(s) = &app.screen
        && let Some(Ok(view)) = s.web.as_ref().map(|w| &w.view)
    {
        let job = view.script_job(PAUSE_ALL.to_string(), Duration::from_secs(4));
        tasks.push(Task::perform(off_thread(job), |_| vm(Msg::Changed)));
    }
    // Its own name; an own video without one: the page's (the player's page tells another's).
    let title = if !v.title.is_empty() { v.title.clone() } else if v.kind == player::PageVideoKind::Own { pick.title.clone() } else { String::new() };
    tasks.push(add_and_open(app, &v.player_url, &title, None, pick.page));
    Task::batch(tasks)
}

/// Pauses every video of the browser's page.
const PAUSE_ALL: &str = "(function(){[].forEach.call(document.querySelectorAll('video'),function(v){try{v.pause();}catch(e){}});return 'ok';})()";

/// What the browser's tab said about its video: into the notebook and the player.
pub fn from_pane_answer(app: &mut App, state: Option<State>, url: String, title: String, page: bool) -> Task<Message> {
    let state = state.filter(|s| s.ok);
    let embeds = state.as_ref().map(|s| s.embeds.clone()).unwrap_or_default();
    let Some(st) = state else {
        // No video of its own: a player of another site in it, or an address that is a video.
        if let Some(e) = embeds.first().cloned().or_else(|| v::youtube_id(&url).map(|_| url.clone())) {
            return add_and_open(app, &e, &title, None, page);
        }
        return say(app, tr("Auf dieser Seite ist kein Video"));
    };
    add_and_open(app, &url, if st.title.is_empty() { &title } else { &st.title }, Some(st.t), page)
}

fn add_and_open(app: &mut App, url: &str, title: &str, t: Option<f64>, page: bool) -> Task<Message> {
    let title = title.trim_end_matches(" - YouTube").to_string();
    other_notebook_closes(app);
    let Some(id) = edit_videos(app, |nb| nb.add_video(url, &title, 0.0)) else { return Task::none() };
    let t = t.or_else(|| v::time_in_url(url));
    if page {
        video_page(app, &id, v::PAGE_FORMATS[0]);
    }
    open(app, &id, t, None)
}

/// A video page for `video` after the page in view: the video on top in format `format` (a web
/// page format id), notes below on the paper of the page in view. Shown, the player in its frame.
pub fn video_page(app: &mut App, video: &str, format: &str) {
    let Some(o) = app.pane() else { return };
    let nb_id = o.id.clone();
    let f = n0te_core::webpage::format(format).or_else(|| n0te_core::webpage::format("a4")).expect("a4");
    let after = o.pages.sheet_in_view(&o.camera).map(|p| p.node.clone());
    let (bg, spacing) = match o.pages.sheet_in_view(&o.camera) {
        Some(p) if !p.is_board() && p.spec.background != n0te_core::notebook::Background::Text && !p.spec.is_web() && p.spec.pdf.is_none() => (p.spec.background, p.spec.spacing),
        _ => (n0te_core::notebook::Background::Lines, 24.0),
    };
    let place = after.map(n0te_core::import::Place::After).unwrap_or(n0te_core::import::Place::End);
    let (parent, index) = n0te_core::import::position(&o.nb.outline(true), &place);
    let spec = n0te_core::notebook::SheetSpec { width: f.width, height: f.height, background: bg, spacing, pdf: None, gaps: Vec::new(), turns: 0, web: None };
    let poster = app.pane().and_then(|o| o.nb.video(video)).map(|v| v.poster).filter(|p| !p.is_empty());
    let blob = match poster {
        Some(b) => b,
        None => match app.lib.put_blob(&placeholder()) {
            Ok(b) => b,
            Err(_) => return,
        },
    };
    let mut made: Option<String> = None;
    app.edit_notebook(|nb| {
        let (_, sheet) = nb.add_sheet(parent.as_deref(), index, &spec)?;
        made = Some(sheet);
        Ok(())
    });
    let Some(sheet) = made else { return };
    let (x, y, w, h) = v::frame_rect(f.width, f.height, 16.0 / 9.0);
    let video = video.to_string();
    let mut frame: Option<String> = None;
    if let Ok(s) = app.lib.load_sheet(&nb_id, &sheet) {
        if let Ok(id) = s.add_video_picture(&blob, x, y, w, h, &video, 0.0, true) {
            frame = Some(id);
        }
        app.store_sheet(&nb_id, &sheet, &s);
    }
    app.changed(&nb_id, Some(std::slice::from_ref(&sheet)));
    let _ = app.handle(Message::Jump(sheet.clone()));
    if let Some(f) = frame {
        app.video.pending_dock = Some((video, sheet, f));
    }
}

// --- notes: chips, stills, marks --------------------------------------------------------------------

/// A timestamp chip at the pen's last spot (or the top left of the page in view).
fn chip(app: &mut App) -> Task<Message> {
    if !notes_here(app) {
        return Task::none();
    }
    let Some(p) = &app.video.player else { return Task::none() };
    let (id, t, link) = (p.video.id.clone(), p.now(), p.video.link_at(p.now()));
    let Some((sheet, pw, ph, view, board)) = page_in_view(app) else { return say(app, tr("Keine Seite für die Zeitmarke")) };
    let last = last_ink_on(app, &sheet).map(|r| (r.x1, (r.y0 + r.y1) / 2.0));
    let chip = v::chip_box(t);
    let (x, y) = if board { last.map_or((view.0 + 20.0, view.1 + 20.0), |(x, y)| (x + 8.0, y - chip.1 / 2.0)) } else { v::chip_spot(last, view, pw, ph, chip) };
    if app.edit_sheet(&sheet, |s| s.add_video_chip(x, y, &id, t, link.as_deref()).map(|_| ())) {
        // The next chip goes after this one.
        if let Some(nb) = app.notebook_id() {
            app.video.last_ink = Some((nb, sheet, Rect { x0: x, y0: y, x1: x + chip.0, y1: y + chip.1 }, Instant::now()));
        }
    }
    Task::none()
}

fn grabbed(app: &mut App, g: Result<player::Grab, Option<f64>>) -> Task<Message> {
    let Some(p) = &mut app.video.player else { return Task::none() };
    match g {
        Ok(g) => {
            put_still(app, &g.jpeg, g.w, g.h, g.t);
            Task::none()
        }
        // Another site's video can't be read: a picture of what shows instead.
        Err(t) => {
            let t = t.unwrap_or_else(|| p.now());
            let Ok(view) = &p.view else { return Task::none() };
            Task::perform(off_thread(view.shot_job()), move |r| vm(Msg::Shot(r, t)))
        }
    }
}

/// The video's picture (its frame when it began playing): kept, and on its video pages.
fn poster(app: &mut App, g: Option<player::Grab>) -> Task<Message> {
    let Some(g) = g else { return Task::none() };
    let Some(p) = &app.video.player else { return Task::none() };
    if !p.video.poster.is_empty() {
        return Task::none();
    }
    let id = p.video.id.clone();
    let Ok(blob) = app.lib.put_blob(&g.jpeg) else { return Task::none() };
    edit_videos(app, |nb| nb.set_video_poster(&id, &blob));
    refresh(app);
    frames_poster(app, &id, &blob);
    Task::none()
}

/// A picture of the view: the video's part of it as the still.
fn shot(app: &mut App, r: Result<(Vec<u8>, u32, u32), String>, t: f64) -> Task<Message> {
    let Ok((rgba, w, h)) = r else { return say(app, tr("Kein Standbild: die Seite antwortet nicht")) };
    let Some(p) = &app.video.player else { return Task::none() };
    let Some([x, y, cw, ch]) = p.state.picture_rect() else { return say(app, tr("Kein Standbild: das Video ist nicht zu sehen")) };
    let k = if p.state.view_w > 0.0 { w as f32 / p.state.view_w } else { 1.0 };
    let frame = crate::web::Frame::new(0, w, h, k, rgba);
    let Some((part, pw, ph)) = frame.crop((x * k) as u32, (y * k) as u32, (cw * k) as u32, (ch * k) as u32) else { return Task::none() };
    let Some(jpeg) = crate::web::encode_jpeg(&part, pw, ph, 1920, 88) else { return Task::none() };
    put_still(app, &jpeg, pw, ph, t);
    Task::none()
}

/// A still (JPEG, `w` × `h` px) of the player's video at `t` onto the page in view.
fn put_still(app: &mut App, jpeg: &[u8], w: u32, h: u32, t: f64) {
    if !notes_here(app) {
        return;
    }
    let Some(p) = &app.video.player else { return };
    let id = p.video.id.clone();
    let Some((sheet, pw, ph, view, _)) = page_in_view(app) else { return };
    let Ok(blob) = app.lib.put_blob(jpeg) else { return };
    let last = last_ink_on(app, &sheet).map(|r| (r.x0, r.y1));
    let (x, y, sw, sh) = v::still_spot(last, view, pw, ph, w as f32 / h.max(1) as f32);
    if app.edit_sheet(&sheet, |s| s.add_video_picture(&blob, x, y, sw, sh, &id, t, false).map(|_| ())) {
        if let Some(nb) = app.notebook_id() {
            app.video.last_ink = Some((nb, sheet, Rect { x0: x, y0: y, x1: x + sw, y1: y + sh }, Instant::now()));
        }
        app.say(trf("Standbild bei {}", &[&v::fmt_time(t)]));
    }
}

/// The video's frames on the open notebook's pages that still show the placeholder get its
/// picture.
fn frames_poster(app: &mut App, video: &str, blob: &str) {
    let Some((nb, _)) = notebook(app) else { return };
    let Screen::Notebook(s) = &app.screen else { return };
    let Some(o) = s.panes.iter().find(|o| o.id == nb) else { return };
    let placeholder = n0te_core::store::blob_id(&placeholder());
    let sheets: Vec<String> = o.pages.pages.iter().map(|p| p.placed.sheet_id.clone()).collect();
    for sheet in sheets {
        let Ok(s) = app.lib.load_sheet(&nb, &sheet) else { continue };
        let frames: Vec<String> = s.video_refs().into_iter().filter(|r| r.video == video && r.kind == v::RefKind::Frame).map(|r| r.id).collect();
        if frames.is_empty() {
            continue;
        }
        let images = s.images();
        let mut changed = false;
        for f in frames {
            if images.iter().any(|i| i.id == f && i.blob == placeholder) && s.set_video_picture(&f, blob).is_ok() {
                changed = true;
            }
        }
        if changed {
            app.store_sheet(&nb, &sheet, &s);
            app.changed(&nb, Some(std::slice::from_ref(&sheet)));
        }
    }
}

// --- the transcript, chapters ---------------------------------------------------------------------------

fn load_cues(app: &mut App) -> Task<Message> {
    let lib = app.lib.clone();
    let Some(p) = &mut app.video.player else { return Task::none() };
    if !p.video.transcript.is_empty()
        && let Ok(b) = lib.blob(&p.video.transcript)
    {
        let (lang, cues) = captions::decode(&String::from_utf8_lossy(&b));
        if !cues.is_empty() {
            p.cues = Some(cues);
            p.cues_lang = lang;
            p.cues_note = None;
            return Task::none();
        }
    }
    if p.local {
        p.cues_note = Some(tr("Diese Videodatei hat kein Transkript").to_string());
        return Task::none();
    }
    p.cues_note = Some("…".into());
    // The page's own text tracks first, then the files it offers.
    p.ask(Cmd::Cues, Msg::Cues)
}

fn got_cues(app: &mut App, s: String) -> Task<Message> {
    let lang = if crate::i18n::lang() == crate::i18n::Lang::En { "en" } else { "de" };
    let Some(p) = &mut app.video.player else { return Task::none() };
    let tracks = player::parse_cues(&s);
    let best = tracks.iter().filter(|(t, c)| !c.is_empty() && t.kind != "chapters" && t.kind != "metadata").max_by_key(|(t, _)| i32::from(t.lang.starts_with(lang)) * 2 + i32::from(t.lang.starts_with("de")));
    let chapters: Option<Vec<Chapter>> = tracks.iter().find(|(t, c)| t.kind == "chapters" && !c.is_empty()).map(|(_, c)| captions::chapters_from_cues(c));
    if let Some((t, cues)) = best {
        let (lang, cues) = (t.lang.clone(), cues.clone());
        return keep_cues(app, lang, cues, chapters);
    }
    // The files the page offers (YouTube's captions in their JSON form).
    let info = p.info.clone().unwrap_or_default();
    let mut tracks = info.tracks.clone();
    let mut list = Vec::new();
    while let Some(i) = player::best_track(&tracks, lang) {
        let t = tracks.remove(i);
        list.push(if t.youtube { player::youtube_caption_url(&t.src) } else { t.src });
    }
    list.extend(info.loaded.iter().map(|u| player::youtube_caption_url(u)));
    p.to_fetch = list;
    if let Some(ch) = chapters
        && p.video.chapters.is_empty()
    {
        let id = p.video.id.clone();
        edit_videos(app, |nb| nb.set_video_chapters(&id, &ch));
        refresh(app);
    }
    next_fetch(app)
}

fn next_fetch(app: &mut App) -> Task<Message> {
    let Some(p) = &mut app.video.player else { return Task::none() };
    if p.to_fetch.is_empty() {
        p.fetching = None;
        p.cues_note = Some(tr("Für dieses Video gibt es kein Transkript").to_string());
        return Task::none();
    }
    let url = p.to_fetch.remove(0);
    p.fetching = Some(Instant::now());
    p.ask(Cmd::Fetch(url), |_| Msg::Changed)
}

fn fetched(app: &mut App, s: String) -> Task<Message> {
    let Some(p) = &mut app.video.player else { return Task::none() };
    match player::parse_fetched(&s) {
        None => {
            // Still running (given up after 20 s).
            if p.fetching.is_some_and(|t| t.elapsed() > Duration::from_secs(20)) {
                return next_fetch(app);
            }
            Task::none()
        }
        Some(Err(())) => next_fetch(app),
        Some(Ok(text)) => {
            let cues = captions::parse_any(&text);
            if cues.is_empty() {
                return next_fetch(app);
            }
            p.fetching = None;
            p.to_fetch.clear();
            keep_cues(app, String::new(), cues, None)
        }
    }
}

/// The transcript into the notebook (a blob) and the panel.
fn keep_cues(app: &mut App, lang: String, cues: Vec<Cue>, chapters: Option<Vec<Chapter>>) -> Task<Message> {
    let blob = app.lib.put_blob(captions::encode(&lang, &cues).as_bytes()).ok();
    let Some(p) = &mut app.video.player else { return Task::none() };
    let id = p.video.id.clone();
    p.cues = Some(cues);
    p.cues_lang = lang.clone();
    p.cues_note = None;
    if let Some(blob) = blob {
        edit_videos(app, |nb| {
            nb.set_video_transcript(&id, &blob, &lang)?;
            if let Some(ch) = &chapters {
                nb.set_video_chapters(&id, ch)?;
            }
            Ok(())
        });
        refresh(app);
    }
    Task::none()
}

/// The cues picked as a quote (a text box: the words, then a chip) on the page in view.
fn quote(app: &mut App) -> Task<Message> {
    if !notes_here(app) {
        return Task::none();
    }
    let Some(p) = &mut app.video.player else { return Task::none() };
    let Some(cues) = &p.cues else { return Task::none() };
    let picked: Vec<usize> = p.picked.iter().copied().collect();
    let Some((t, text)) = captions::quote(cues, &picked) else { return say(app, tr("Erst Zeilen des Transkripts antippen")) };
    p.picked.clear();
    let (id, link) = (p.video.id.clone(), p.video.link_at(t));
    let Some((sheet, pw, ph, view, _)) = page_in_view(app) else { return Task::none() };
    let last = last_ink_on(app, &sheet).map(|r| (r.x0, r.y1));
    let w = (pw * 0.6).clamp(160.0, 420.0);
    let (x, y) = match last {
        Some((x, y)) => (x.clamp(0.0, (pw - w).max(0.0)), (y + 8.0).min(ph - 40.0)),
        None => (view.0 + 24.0, view.1 + 24.0),
    };
    let body = format!("> „{}“", text.replace('\n', " "));
    let lines = (body.chars().count() as f32 * 13.0 * 0.5 / w).ceil().max(1.0);
    let chip_y = y + lines * 13.0 * 1.4 + 10.0;
    let ok = app.edit_sheet(&sheet, |s| {
        s.add_text_box(x, y, w, 13.0, &body)?;
        s.add_video_chip(x, chip_y, &id, t, link.as_deref())?;
        Ok(())
    });
    if ok && let Some(nb) = app.notebook_id() {
        app.video.last_ink = Some((nb, sheet, Rect { x0: x, y0: chip_y, x1: x + 60.0, y1: chip_y + 20.0 }, Instant::now()));
    }
    Task::none()
}

/// "Als Gliederung einfügen": each chapter a heading (a text box marked as heading) with its
/// chip, down the page in view (on new pages after it when it is full).
fn outline(app: &mut App) -> Task<Message> {
    if !notes_here(app) {
        return Task::none();
    }
    let Some(p) = &app.video.player else { return Task::none() };
    let chapters = p.video.chapters.clone();
    if chapters.is_empty() {
        return say(app, tr("Dieses Video hat keine Kapitel"));
    }
    let (id, url) = (p.video.id.clone(), p.video.url.clone());
    let Some((sheet, pw, ph, view, _)) = page_in_view(app) else { return Task::none() };
    let (x, mut y) = (36.0f32.min(pw * 0.08), view.1 + 24.0);
    let line = 30.0;
    let mut put = 0;
    let ok = app.edit_sheet(&sheet, |s| {
        for c in &chapters {
            if y + line > ph - 24.0 {
                break;
            }
            let link = (!url.is_empty()).then(|| v::link_at(&url, c.t));
            let chip = s.add_video_chip(x, y + 2.0, &id, c.t, link.as_deref())?;
            let (cw, _) = v::chip_box(c.t);
            let title = s.add_text_box(x + cw + 8.0, y, (pw - x - cw - 44.0).max(120.0), 14.0, &format!("**{}**", c.title))?;
            s.add_heading(&c.title, &[title, chip])?;
            y += line;
            put += 1;
        }
        Ok(())
    });
    if ok {
        let left = chapters.len() - put;
        app.say(if left == 0 { trf("{} Kapitel eingefügt", &[&put]) } else { trf("{} Kapitel eingefügt · {} passten nicht mehr auf die Seite", &[&put, &left]) });
    }
    Task::none()
}

// --- slides --------------------------------------------------------------------------------------

fn thumb(app: &mut App, t: Option<(f64, Vec<u8>)>) -> Task<Message> {
    let Some(p) = &mut app.video.player else { return Task::none() };
    let Some(sl) = &mut p.slides else { return Task::none() };
    let Some((t, cells)) = t else { return Task::none() };
    let Some(at) = sl.watch.feed(t, cells) else { return Task::none() };
    p.ask(Cmd::Grab(1920), move |s| Msg::SlideGrabbed(player::parse_grab(&s), at))
}

fn slide_grabbed(app: &mut App, g: Result<player::Grab, Option<f64>>, t: f64) -> Task<Message> {
    match g {
        Ok(g) => {
            add_slides(app, vec![(t, g.jpeg, g.w, g.h)]);
            Task::none()
        }
        Err(_) => {
            let Some(p) = &app.video.player else { return Task::none() };
            let Ok(view) = &p.view else { return Task::none() };
            Task::perform(off_thread(view.shot_job()), move |r| vm(Msg::Shot(r, t)))
        }
    }
}

/// Slides (time, JPEG, size) as pages in the video's slide group (made after the page in view
/// the first time), each the picture with its chip.
fn add_slides(app: &mut App, slides: Vec<Slide>) {
    if !notes_here(app) {
        return;
    }
    let Some(p) = &app.video.player else { return };
    let (id, link_base, name) = (p.video.id.clone(), p.video.url.clone(), p.video.name());
    let group = p.slides.as_ref().and_then(|s| s.group.clone());
    let Some(o) = app.pane() else { return };
    let nb_id = o.id.clone();
    let after = o.pages.sheet_in_view(&o.camera).map(|p| p.node.clone());
    let (parent, index) = n0te_core::import::position(&o.nb.outline(true), &after.map(n0te_core::import::Place::After).unwrap_or(n0te_core::import::Place::End));
    let f = n0te_core::webpage::format("tablet").expect("tablet");
    let spec = n0te_core::notebook::SheetSpec { width: f.width, height: f.height, background: n0te_core::notebook::Background::Blank, spacing: 24.0, pdf: None, gaps: Vec::new(), turns: 0, web: None };
    let mut blobs = Vec::new();
    for (t, jpeg, w, h) in &slides {
        if let Ok(b) = app.lib.put_blob(jpeg) {
            blobs.push((*t, b, *w, *h));
        }
    }
    let mut made: Vec<String> = Vec::new();
    let mut group_now = group.clone();
    app.edit_notebook(|nb| {
        let g = match &group_now {
            Some(g) => g.clone(),
            None => {
                let g = nb.add_group(parent.as_deref(), index, &format!("Folien · {name}"))?;
                group_now = Some(g.clone());
                g
            }
        };
        for _ in &blobs {
            let (_, sheet) = nb.add_sheet(Some(&g), usize::MAX, &spec)?;
            made.push(sheet);
        }
        Ok(())
    });
    for ((t, blob, w, h), sheet) in blobs.iter().zip(&made) {
        if let Ok(s) = app.lib.load_sheet(&nb_id, sheet) {
            let aspect = *w as f32 / (*h).max(1) as f32;
            let iw = f.width - 48.0;
            let ih = (iw / aspect).min(f.height - 70.0);
            let iw = ih * aspect;
            let x = (f.width - iw) / 2.0;
            let _ = s.add_video_picture(blob, x, 16.0, iw, ih, &id, *t, false);
            let link = (!link_base.is_empty()).then(|| v::link_at(&link_base, *t));
            let _ = s.add_video_chip(x, 16.0 + ih + 10.0, &id, *t, link.as_deref());
            app.store_sheet(&nb_id, sheet, &s);
        }
    }
    app.changed(&nb_id, Some(&made));
    if let Some(sl) = app.video.player.as_mut().and_then(|p| p.slides.as_mut()) {
        sl.group = group_now;
        sl.count += made.len();
    }
    if !made.is_empty() {
        app.say(if made.len() == 1 { tr("Neue Folie eingefügt").to_string() } else { trf("{} Folien eingefügt", &[&made.len()]) });
    }
}

/// "Alle Folien holen" (a local file): the whole video sampled at once, offline.
fn slides_all(app: &mut App) -> Task<Message> {
    let Some(p) = &mut app.video.player else { return Task::none() };
    if !p.local || p.scan.is_some() {
        return Task::none();
    }
    let Ok(view) = &p.view else { return Task::none() };
    let ask = view.scripter();
    let duration = p.state.duration.max(p.video.duration);
    let back = p.now();
    let progress = Arc::new(AtomicU32::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    p.scan = Some(Scan { progress: progress.clone(), stop: stop.clone() });
    if p.slides.is_none() {
        p.slides = Some(Slides { watch: SlideWatch::new(), group: None, count: 0, asked: None });
    }
    let pause = p.command(Cmd::Pause);
    let job = move || -> Result<Vec<Slide>, String> {
        if duration <= 0.0 {
            return Err(tr("Die Länge des Videos ist nicht bekannt").to_string());
        }
        let mut watch = SlideWatch::new();
        let mut out = Vec::new();
        let step = (duration / 1500.0).max(1.0);
        let mut t = 0.0;
        while t < duration {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            ask(player::script(&Cmd::Seek(t)))?;
            // Until the frame there is drawn (at most a moment).
            let mut cells = None;
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(40));
                if let Some((at, c)) = player::parse_thumb(&ask(player::script(&Cmd::Thumb))?)
                    && (at - t).abs() < 0.6
                {
                    cells = Some(c);
                    break;
                }
            }
            if let Some(c) = cells
                && let Some(at) = watch.feed(t, c)
                && let Ok(g) = player::parse_grab(&ask(player::script(&Cmd::Grab(1920)))?)
            {
                out.push((at, g.jpeg, g.w, g.h));
            }
            progress.store(((t / duration) * 1000.0) as u32, Ordering::Relaxed);
            t += step;
        }
        let _ = ask(player::script(&Cmd::Seek(back)));
        Ok(out)
    };
    Task::batch([pause, Task::perform(off_thread(job), |r| vm(Msg::SlidesFound(r)))])
}

fn slides_found(app: &mut App, r: Result<Vec<Slide>, String>) -> Task<Message> {
    if let Some(p) = &mut app.video.player {
        p.scan = None;
    }
    match r {
        Ok(list) if list.is_empty() => say(app, tr("Keine Folien gefunden")),
        Ok(list) => {
            add_slides(app, list);
            Task::none()
        }
        Err(e) => say(app, &e),
    }
}

// --- search -------------------------------------------------------------------------------------------

/// Where the words of `query` are in the active pane's videos (titles, chapters, marks,
/// transcripts).
pub fn search(app: &App, query: &str) -> Vec<v::VideoHit> {
    let Some(o) = app.pane() else { return Vec::new() };
    let videos = o.nb.videos();
    if videos.is_empty() {
        return Vec::new();
    }
    let lib = app.lib.clone();
    v::search(&videos, query, |vid| {
        if vid.transcript.is_empty() {
            return Vec::new();
        }
        lib.blob(&vid.transcript).ok().map(|b| captions::decode(&String::from_utf8_lossy(&b)).1).unwrap_or_default()
    })
}

// --- the pen, the keyboard ---------------------------------------------------------------------------------

/// The pen touched down at `at` (window px): its stroke will remember the video's time; the
/// video pauses (setting); the floating player moves away from under the pen.
pub fn pen_down(app: &mut App, at: Point) -> Task<Message> {
    let window = app.window;
    let (pause_writing, ink_time) = (app.settings.video_pause_writing, app.settings.video_ink_time);
    let nb = app.notebook_id();
    let Some(p) = &mut app.video.player else {
        app.video.ink_at = None;
        return Task::none();
    };
    app.video.ink_at = (ink_time && nb.as_deref() == Some(p.notebook.as_str()) && p.state.ok && (p.state.playing() || p.state.t > 0.0)).then(|| (p.video.id.clone(), p.now()));
    if p.dock.is_none() {
        let r = float_rect(p, window);
        let near = Rectangle::new(Point::new(r.x - 40.0, r.y - 40.0), iced::Size::new(r.width + 80.0, r.height + 80.0));
        if near.contains(at) {
            // To the other side, up or down.
            let bottom = r.center_y() > window.height / 2.0;
            p.pos.y = if bottom { TOP } else { window.height - r.height - EDGE };
        }
    }
    if pause_writing && p.pen.pen_down(p.state.playing()) {
        return p.command(Cmd::Pause);
    }
    Task::none()
}

pub fn pen_up(app: &mut App) {
    if let Some(p) = &mut app.video.player {
        p.pen.pen_up(now_ms());
    }
}

/// The video time a stroke of notebook `nb` written now remembers: (video, time).
pub fn ink_time(app: &App, nb: &str) -> Option<(String, f64)> {
    let p = app.video.player.as_ref()?;
    (p.notebook == nb).then(|| app.video.ink_at.clone()).flatten()
}

/// A stroke went onto `sheet` of `nb` with box `bounds` (chips and stills go after it).
pub fn inked(app: &mut App, nb: &str, sheet: &str, points: &[n0te_core::ink::InkPoint]) {
    if points.is_empty() {
        return;
    }
    let mut r = Rect { x0: f32::MAX, y0: f32::MAX, x1: f32::MIN, y1: f32::MIN };
    for p in points {
        r.x0 = r.x0.min(p.x);
        r.y0 = r.y0.min(p.y);
        r.x1 = r.x1.max(p.x);
        r.y1 = r.y1.max(p.y);
    }
    app.video.last_ink = Some((nb.to_string(), sheet.to_string(), r, Instant::now()));
}

/// The laptop's keys for the player (Alt with a letter, and the media key): pause, ±5 s, speed,
/// chip, still, Wichtig. None: not one of them (or no player).
pub fn shortcut(app: &mut App, key: &iced::keyboard::Key, m: iced::keyboard::Modifiers) -> Option<Task<Message>> {
    use iced::keyboard::Key;
    use iced::keyboard::key::Named;
    app.video.player.as_ref()?;
    if let Key::Named(Named::MediaPlayPause) = key {
        return Some(update(app, Msg::Toggle));
    }
    // Alt alone (AltGr is Ctrl+Alt on Windows: its letters are typed, never ours).
    if !m.alt() || m.control() || m.logo() {
        return None;
    }
    let Key::Character(c) = key else { return None };
    let msg = match c.to_lowercase().as_str() {
        "k" => Msg::Toggle,
        "j" => Msg::Skip(-player::KEY_SKIP_S),
        "l" => Msg::Skip(player::KEY_SKIP_S),
        "," => Msg::Speed(false),
        "." => Msg::Speed(true),
        "t" => Msg::Chip,
        "s" => Msg::Still,
        "w" => Msg::Mark,
        _ => return None,
    };
    Some(update(app, msg))
}

// --- watching together ----------------------------------------------------------------------------------

/// Tells the notebook's others where the player is (`on` false: no longer together).
fn tell(app: &mut App, p: &Player, on: bool) {
    app.video.seq += 1;
    let w = Watch { notebook: p.notebook.clone(), video: p.video.id.clone(), url: p.video.url.clone(), title: p.video.title.clone(), on, playing: p.state.playing(), t: p.now(), rate: p.state.rate, guests_steer: p.guests_steer, seq: app.video.seq };
    if let Some(s) = &app.sync
        && let Ok(json) = serde_json::to_string(&w)
    {
        s.send(&["watch".to_string(), json]);
    }
}

/// Someone steers a video of a notebook ("Gemeinsam schauen"): follow it when it is the open
/// notebook's (a guest only while the owner lets guests steer).
pub fn heard(app: &mut App, device: String, guest: bool, w: Watch) -> Task<Message> {
    if app.notebook_id().as_deref() != Some(w.notebook.as_str()) {
        return Task::none();
    }
    if guest {
        // Only while whoever leads lets guests steer (the last word heard from a non-guest).
        let allowed = app.video.heard.as_ref().filter(|(_, _, g)| !g).is_some_and(|(h, _, _)| h.guests_steer) || app.video.player.as_ref().is_some_and(|p| p.together && p.guests_steer);
        if !allowed {
            return Task::none();
        }
    }
    if let Some((last, _, _)) = &app.video.heard
        && app.video.heard_from == device
        && last.seq >= w.seq
        && w.seq != 0
    {
        // Late or repeated (from the same device).
        return Task::none();
    }
    app.video.heard = Some((w.clone(), Instant::now(), guest));
    app.video.heard_from = device;
    if !w.on {
        if let Some(p) = &mut app.video.player {
            p.together = false;
        }
        return Task::none();
    }
    let mut tasks = Vec::new();
    if app.video.player.as_ref().is_none_or(|p| p.video.id != w.video) {
        // Not here yet (a guest's notebook knows it by now through sync; else by its page).
        let known = app.pane().is_some_and(|o| o.nb.video(&w.video).is_some());
        if !known {
            return say(app, &trf("„{}“ wird gemeinsam geschaut – das Video ist hier noch nicht da", &[&w.title]));
        }
        tasks.push(open(app, &w.video, Some(w.t), None));
    }
    let Some(p) = &mut app.video.player else { return Task::batch(tasks) };
    p.together = true;
    p.leading = false;
    p.following = Some(Instant::now());
    p.guests_steer = w.guests_steer;
    p.start_at = None;
    let local = p.now();
    if let Some(t) = player::drift_seek(local, w.t, w.playing, w.rate, 0.0) {
        tasks.push(p.command(Cmd::Seek(t)));
    }
    if (p.state.rate - w.rate).abs() > 0.01 {
        tasks.push(p.command(Cmd::Rate(w.rate)));
    }
    if w.playing != p.state.playing() {
        tasks.push(p.command(if w.playing { Cmd::Play } else { Cmd::Pause }));
    }
    Task::batch(tasks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_placeholder_is_a_small_jpeg() {
        let j = placeholder();
        assert!(j.starts_with(&[0xff, 0xd8]) && j.len() < 40_000, "{}", j.len());
    }
}
