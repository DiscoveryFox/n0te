//! "Video herunterladen" (both programs, as the Android app; core `ytdlp`): from the web pane's
//! ⋮ (or a video's panel), a video page (or any address yt-dlp knows) is downloaded for offline
//! use — since 0.52.0 entirely in the background.
//!
//! - A small menu at the button, at once (no waiting): the page's videos to tick when it has
//!   several, the quality (the settings' one chosen), "Laden". Once per device a neutral notice
//!   first: only what one may keep ([`ytdlp::NOTICE`]).
//! - Then each video is a download of its own, in the background: the tools when they are
//!   missing (yt-dlp, QuickJS-ng, FFmpeg when the system has none: about 45–115 MB, straight
//!   from GitHub, checked: tools.rs), yt-dlp asking the site (YouTube up to a minute with
//!   QuickJS; once more after updating yt-dlp when it says a newer one may help), the file,
//!   picture and sound joined. An address with several videos (a playlist, a page with many)
//!   waits for the person to tick which.
//! - Where they are: a ring around a download arrow in the browser's bar (or the notebook's
//!   when no web page shows) fills as they go; a click lists them — how far, ✕, then "Fertig"
//!   with "In dieses Notizbuch", or why not with "Nochmal". The system's notifications say the
//!   same (notify.rs). The file waits in `…/videos/incoming/<job>` with `n0te-video.json`.
//! - Einstellungen › Browser: the tools (versions, space, Aktualisieren, Entfernen), the
//!   quality the menu starts with, "Videos abgleichen und sichern" (Alle | Keine | Nur
//!   ausgewählte; core `VideoSync`).
//! - The iPad can't (Apple doesn't let apps run such programs): "Auf dem iPad nicht möglich —
//!   Videos kommen über den Abgleich".

pub mod job;
pub mod tools;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use iced::widget::{Space, button, canvas, column, container, opaque, progress_bar, row, stack, text};
use iced::{Alignment, Element, Length, Padding, Point, Rectangle, Size, Task};
use n0te_core::video::player::PageVideo;
use n0te_core::ytdlp::{self, Info, Phase as Track, Quality, VideoSync};

use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::theme;
use crate::ui::{self, Glyph, Kind};

/// What the app keeps for this (`App::videodl`).
#[derive(Default)]
pub struct State {
    /// The small "Video herunterladen" menu at its button (0.52.0: instead of a dialog).
    pub start: Option<Start>,
    /// Downloads: waiting for the tools, asking, several to pick from, loading, done, failed.
    pub jobs: Vec<Job>,
    /// The downloads' list is open (below the ring at this place).
    pub list: Option<Rectangle>,
    /// A download ended (or waits for a pick) since the list was looked at: a dot on the ring.
    pub unseen: bool,
    /// The tools being downloaded: what, how far, its stop.
    pub tools: Option<Busy>,
    /// What tools are there.
    pub status: tools::Status,
    /// This device's "Videos abgleichen und sichern" (the library's file).
    pub policy: VideoSync,
    next: u64,
}

pub struct Busy {
    pub what: String,
    pub done: u64,
    pub all: u64,
    pub stop: Arc<AtomicBool>,
}

/// The small menu "Video herunterladen" (at its button).
#[derive(Debug, Clone)]
pub struct Start {
    pub at: Rectangle,
    /// The page (or the video's address) and its title.
    pub url: String,
    pub title: String,
    /// The page's videos (with several, the ticked ones are downloaded).
    pub videos: Vec<PageVideo>,
    pub picked: Vec<bool>,
    pub quality: Quality,
    /// From a video's panel: the notebook and video the file goes to when done.
    pub target: Option<(String, String)>,
}

impl Start {
    /// What "Laden" downloads: (address, title) of each ticked video — with one or none, that
    /// one (or the page).
    pub fn chosen(&self) -> Vec<(String, String)> {
        if self.videos.len() <= 1 {
            let v = self.videos.first();
            let url = v.map(|v| v.download_url.clone()).filter(|u| ytdlp::url_ok(u)).unwrap_or_else(|| self.url.clone());
            let title = v.map(|v| v.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| self.title.clone());
            return vec![(url, title)];
        }
        let mut out: Vec<(String, String)> = Vec::new();
        for (i, v) in self.videos.iter().enumerate() {
            if !self.picked.get(i).copied().unwrap_or(false) || !ytdlp::url_ok(&v.download_url) || out.iter().any(|(u, _)| *u == v.download_url) {
                continue;
            }
            let title = if v.title.is_empty() { format!("{} · {}", self.title, crate::video::page_video_name(v, i)) } else { v.title.clone() };
            out.push((v.download_url.clone(), title));
        }
        out
    }
}

/// Where a download is (its result aside).
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// Waiting for the tools (they download for it).
    Tools,
    /// yt-dlp asks the site (`updating`: a newer yt-dlp first).
    Asking { updating: bool },
    /// The address has several videos: which ones (ticked).
    Several { entries: Vec<ytdlp::Entry>, picked: Vec<bool> },
    /// The file comes.
    Loading,
    /// Picture and sound are joined.
    Joining,
}

/// A download.
pub struct Job {
    pub id: u64,
    pub title: String,
    /// What yt-dlp is given, and the quality wanted.
    pub url: String,
    pub quality: Quality,
    pub phase: Phase,
    pub fraction: f32,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub stop: Arc<AtomicBool>,
    pub result: Option<Result<job::Finished, String>>,
    /// Where the file goes by itself when done (a video's panel started it).
    pub target: Option<(String, String)>,
    /// Being put into a notebook; put there: (notebook, video).
    pub attaching: bool,
    pub attached: Option<(String, String)>,
    /// yt-dlp was updated after a failure already (only once).
    retried: bool,
    /// What the system's notification said last (its kind) and when.
    told: Option<(Instant, u8)>,
}

impl Job {
    /// Still under way (not done, not failed, not waiting for a pick).
    pub fn running(&self) -> bool {
        self.result.is_none() && !matches!(self.phase, Phase::Several { .. })
    }

    /// Its kind for the notification (a new kind is said at once).
    fn kind(&self) -> u8 {
        match (&self.result, &self.phase) {
            (Some(Ok(_)), _) => 5,
            (Some(Err(_)), _) => 6,
            (None, Phase::Tools) => 0,
            (None, Phase::Asking { .. }) => 1,
            (None, Phase::Several { .. }) => 2,
            (None, Phase::Loading) => 3,
            (None, Phase::Joining) => 4,
        }
    }

    /// The line under its title: what it is doing (`tools`: the tools' download, if any).
    pub fn line(&self, tools: Option<&Busy>) -> String {
        match (&self.result, &self.phase) {
            (Some(Ok(f)), _) => trf("Fertig · {}", &[&ytdlp::size_text(f.meta.bytes)]),
            (Some(Err(e)), _) => e.clone(),
            (None, Phase::Tools) => match tools {
                Some(b) if b.all > 0 => trf("{} wird geladen … {} %", &[&b.what, &(b.done.saturating_mul(100) / b.all)]),
                Some(b) => trf("{} wird geladen …", &[&b.what]),
                None => tr("Werkzeuge werden geladen …").to_string(),
            },
            (None, Phase::Asking { updating: true }) => tr("yt-dlp wird aktualisiert …").to_string(),
            (None, Phase::Asking { updating: false }) => tr("Video wird gesucht …").to_string(),
            (None, Phase::Several { entries, .. }) => trf("{} Videos gefunden", &[&entries.len()]),
            (None, Phase::Joining) => tr("Bild und Ton werden zusammengefügt …").to_string(),
            (None, Phase::Loading) => {
                let mut line = format!("{} %", (self.fraction * 100.0).floor() as u32);
                if let Some(s) = self.speed.filter(|s| *s > 0.0) {
                    line.push_str(&format!(" · {}", speed_text(s)));
                }
                if let Some(e) = self.eta {
                    line.push_str(&format!(" · {}", trf("noch {}", &[&clock(e as f64)])));
                }
                line
            }
        }
    }
}

/// The system's notification for `j` (notify.rs).
pub fn note_of(j: &Job) -> crate::notify::Note {
    let title = crate::library::fit(&j.title, 80);
    let (summary, body, progress, last) = match (&j.result, &j.phase) {
        (Some(Ok(f)), _) => (tr("Video geladen").to_string(), format!("{title} · {}", ytdlp::size_text(f.meta.bytes)), None, true),
        (Some(Err(e)), _) => (tr("Video nicht geladen").to_string(), format!("{title}: {e}"), None, true),
        (None, Phase::Several { entries, .. }) => (tr("Mehrere Videos gefunden").to_string(), trf("{}: {} Videos — in n0te auswählen", &[&title, &entries.len()]), None, true),
        (None, Phase::Loading) => (trf("Video wird geladen · {} %", &[&((j.fraction * 100.0).floor() as u32)]), title, Some((j.fraction * 100.0).floor().clamp(0.0, 100.0) as u8), false),
        (None, _) => (j.line(None), title, Some(0), false),
    };
    crate::notify::Note { key: j.id, summary, body, progress, last }
}

/// The ring's fill: the running downloads' share done (None: none runs).
pub fn ring_fraction(st: &State) -> Option<f32> {
    let running: Vec<&Job> = st.jobs.iter().filter(|j| j.running()).collect();
    if running.is_empty() {
        return None;
    }
    let sum: f32 = running.iter().map(|j| if matches!(j.phase, Phase::Loading | Phase::Joining) { j.fraction.clamp(0.0, 1.0) } else { 0.0 }).sum();
    Some(sum / running.len() as f32)
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// "Video herunterladen" for the page `url` titled `title` (from the browser: its videos).
    Open(String, String),
    /// The same from a video's panel (its button's place): the file goes to video `.3` of
    /// notebook `.2` when done.
    OpenFor(String, String, String, String, Rectangle),
    /// The small menu closed.
    Close,
    /// The notice read.
    Understood,
    /// A video of the page ticked or not; the quality; "Laden".
    PickVideo(usize),
    PickQuality(Quality),
    Start,
    /// Download the missing tools; how far; done; stop.
    LoadTools,
    ToolsProgress(String, u64, u64),
    ToolsDone(Result<(), String>),
    StopTools,
    /// yt-dlp answered about download `.0`'s address (the job's folder; a video or several, or
    /// why not and whether a newer yt-dlp may help).
    Asked(u64, PathBuf, Result<job::Asked, (String, bool)>),
    /// A download's progress: how far, bytes/s, seconds still, joining picture and sound.
    Progress(u64, f32, Option<f64>, Option<u64>, bool),
    Finished(u64, Result<Box<job::Finished>, (String, bool)>),
    /// ✕ on a running download; a finished one closed; "Im Ordner zeigen"; "Nochmal".
    Stop(u64),
    Dismiss(u64),
    Show(u64),
    Again(u64),
    /// Several videos at an address: one ticked or not; "Laden".
    PickEntry(u64, usize),
    LoadEntries(u64),
    /// The downloads' list at the ring (None closes it); a press on the ring (nothing yet).
    List(Option<Rectangle>),
    Pressed,
    /// "In dieses Notizbuch" (the notebook in view, or the job's own target): the file stored in
    /// the library (off the UI thread), then attached to the video of its page.
    Attach(u64),
    Stored(u64, Option<String>, Result<Box<ytdlp::Prepared>, String>),
    /// The attached video "Als Video-Seite" or "Im Mini-Player".
    AsPage(u64),
    InPlayer(u64),
    // Einstellungen › Browser
    UpdateTools,
    /// yt-dlp looked at (its version now, or why not); quietly (not asked for: only errors that
    /// matter are said).
    Updated(Result<String, String>, bool),
    RemoveTools,
    Quality(Quality),
    Sync(VideoSync),
}

fn vm(m: Msg) -> Message {
    Message::VideoDl(m)
}

/// Today as "YYYY-MM-DD" (the date of an FFmpeg build).
pub fn today() -> String {
    n0te_platform::local_time(now_ms() / 1000).chars().take(10).collect()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Why it failed, for people.
fn fail_text(f: &job::Fail) -> String {
    use n0te_core::ytdlp::Problem;
    match f {
        job::Fail::Stopped => tr("Abgebrochen").into(),
        job::Fail::Tool { message, .. } => trf("yt-dlp: {}", &[message]),
        job::Fail::Problem(p) => match p {
            Problem::Playlist => tr("Das ist eine Playlist oder ein Kanal: öffne ein einzelnes Video").into(),
            Problem::Live => tr("Live-Videos lassen sich erst nach dem Ende herunterladen").into(),
            Problem::Protected => tr("Dieses Video ist kopiergeschützt (DRM)").into(),
            Problem::NotWeb => tr("Nur Webseiten (http, https)").into(),
            Problem::NoFormat => tr("Kein passendes Format gefunden").into(),
            Problem::Unreadable | Problem::TooBig => tr("Die Antwort von yt-dlp war nicht lesbar").into(),
        },
        job::Fail::Bad(b) => match b {
            ytdlp::Bad::Missing => tr("Keine Videodatei angekommen").into(),
            ytdlp::Bad::NotMedia => tr("Die Datei ist kein Video").into(),
            ytdlp::Bad::TooShort(e, m) => trf("Das Video ist unvollständig ({} von {})", &[&clock(*m), &clock(*e)]),
        },
        job::Fail::Io(e) => e.clone(),
    }
}

/// Seconds as "1:02:03" / "12:34".
pub fn clock(s: f64) -> String {
    let s = s.max(0.0).round() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Bytes per second as "2,1 MB/s".
fn speed_text(b: f64) -> String {
    format!("{}/s", ytdlp::size_text(b as u64))
}

/// Whether yt-dlp may update itself without being asked (never in tests: no service, or another
/// yt-dlp named by `N0TE_YTDLP`).
fn auto_updates(app: &App) -> bool {
    !app.offline && std::env::var_os("N0TE_YTDLP").is_none()
}

fn retry_worthy(f: &job::Fail) -> bool {
    matches!(f, job::Fail::Tool { update: true, .. })
}

fn run_now() -> Option<job::Run> {
    tools::programs().map(|(ytdlp, programs, merge)| job::Run { ytdlp, programs, merge })
}

impl State {
    /// What is there now: the tools, this device's choice for syncing videos.
    pub fn load(library: &std::path::Path) -> State {
        State { status: tools::status(), policy: ytdlp::read_sync(library), ..State::default() }
    }

    /// Downloads work here (not on the iPad).
    pub fn possible() -> bool {
        tools::supported()
    }
}

/// The tools download in the background (one at a time).
fn start_tools(app: &mut App, only_ytdlp: bool, quiet: bool) -> Task<Message> {
    if app.videodl.tools.is_some() {
        return Task::none();
    }
    let stop = Arc::new(AtomicBool::new(false));
    app.videodl.tools = Some(Busy { what: "yt-dlp".into(), done: 0, all: 0, stop: stop.clone() });
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        let last = std::cell::Cell::new((String::new(), 0u64));
        let progress = |what: &str, done: u64, all: u64| {
            // About every percent (or MB), not for every chunk.
            let step = (all / 100).max(1 << 20);
            let (w, d) = last.take();
            if w != what || done / step != d / step {
                let _ = tx.unbounded_send(vm(Msg::ToolsProgress(what.to_string(), done, all)));
                last.set((what.to_string(), done));
            } else {
                last.set((w, d));
            }
        };
        let dir = tools::dir();
        let src = tools::Source::default();
        let r = if only_ytdlp { tools::install_ytdlp(&dir, &src, now_ms(), &progress, &stop).map(Some) } else { tools::install_all(&dir, &src, now_ms(), &progress, &stop).map(|_| None) };
        let _ = tx.unbounded_send(if only_ytdlp { vm(Msg::Updated(r.map(|v| v.unwrap_or_default()), quiet)) } else { vm(Msg::ToolsDone(r.map(|_| ()))) });
    });
    Task::run(rx, |m| m)
}

/// Throws a job's folder away (a stopped or failed one).
fn forget(dir: &std::path::Path) {
    if dir.starts_with(job::incoming()) && dir != job::incoming() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

fn find(app: &mut App, id: u64) -> Option<&mut Job> {
    app.videodl.jobs.iter_mut().find(|j| j.id == id)
}

/// The system's notification of download `id`: at once when it changed kind, else at most every
/// two seconds.
fn tell(app: &mut App, id: u64) {
    let Some(j) = find(app, id) else { return };
    let kind = j.kind();
    if j.told.is_some_and(|(at, k)| k == kind && at.elapsed() < Duration::from_secs(2)) {
        return;
    }
    j.told = Some((Instant::now(), kind));
    crate::notify::show(note_of(j));
}

/// Download `id` takes another turn: it ends here (stopped), its notification goes.
fn drop_job(app: &mut App, id: u64) {
    app.videodl.jobs.retain(|j| j.id != id);
    app.browse.files.running.retain(|x| x.id != u64::MAX - id);
    crate::notify::close(id);
    if app.videodl.jobs.is_empty() {
        app.videodl.list = None;
    }
}

fn fail(app: &mut App, id: u64, why: String) {
    if let Some(j) = find(app, id) {
        j.result = Some(Err(why));
    }
    app.videodl.unseen = true;
    tell(app, id);
}

/// Where the menu opens when no button says (a video's panel without its place): top right.
fn corner(app: &App) -> Rectangle {
    Rectangle::new(Point::new((app.window.width - 60.0).max(0.0), 10.0), Size::new(40.0, 40.0))
}

/// The small menu for `url`, at `at`, with the page's `videos`.
fn open_menu(app: &mut App, url: String, title: String, videos: Vec<PageVideo>, at: Option<Rectangle>, target: Option<(String, String)>) {
    let at = at.unwrap_or_else(|| corner(app));
    // Several: the one playing ticked, else the first.
    let playing = videos.iter().position(|v| v.playing).unwrap_or(0);
    let picked = (0..videos.len()).map(|i| i == playing).collect();
    app.videodl.list = None;
    app.videodl.start = Some(Start { at, url, title, videos, picked, quality: app.settings.video_quality, target });
}

/// A new download of `url` (not started yet).
fn add_job(app: &mut App, url: String, title: String, quality: Quality, target: Option<(String, String)>) -> u64 {
    app.videodl.next += 1;
    let id = app.videodl.next;
    app.videodl.jobs.push(Job { id, title, url, quality, phase: Phase::Asking { updating: false }, fraction: 0.0, speed: None, eta: None, stop: Arc::new(AtomicBool::new(false)), result: None, target, attaching: false, attached: None, retried: false, told: None });
    id
}

/// Download `id`'s next step from the start: the tools when they are missing, else asking.
fn go(app: &mut App, id: u64) -> Task<Message> {
    let fake = std::env::var_os("N0TE_YTDLP").is_some();
    if !app.videodl.status.ready() {
        app.videodl.status = tools::status();
    }
    if !(app.videodl.status.ready() || fake) {
        if let Some(j) = find(app, id) {
            j.phase = Phase::Tools;
        }
        tell(app, id);
        return start_tools(app, false, true);
    }
    // Weekly: a newer yt-dlp first (one download looks; never replaced while it runs: Windows
    // can't).
    let due = !fake && ytdlp::update_due(app.videodl.status.checked, now_ms()) && auto_updates(app) && app.videodl.tools.is_none();
    if due {
        app.videodl.status.checked = now_ms();
    }
    ask(app, id, due)
}

/// yt-dlp asks about download `id`'s address (after updating itself when `update`).
fn ask(app: &mut App, id: u64, update: bool) -> Task<Message> {
    let Some(run) = run_now() else {
        fail(app, id, tr("yt-dlp fehlt").into());
        return Task::none();
    };
    let Some(j) = find(app, id) else { return Task::none() };
    j.phase = Phase::Asking { updating: update };
    let (url, stop) = (j.url.clone(), j.stop.clone());
    tell(app, id);
    Task::perform(
        crate::dialogs::off_thread(move || {
            if update {
                let never = AtomicBool::new(false);
                let _ = tools::install_ytdlp(&tools::dir(), &tools::Source::default(), now_ms(), &|_, _, _| {}, &never);
            }
            let dir = match job::new_dir() {
                Ok(d) => d,
                Err(e) => return (PathBuf::new(), Err((e, false))),
            };
            let r = job::ask_any(&run, &url, &dir, &stop).map_err(|f| (if f == job::Fail::Stopped { String::new() } else { fail_text(&f) }, retry_worthy(&f)));
            (dir, r)
        }),
        move |(dir, r)| vm(Msg::Asked(id, dir, r)),
    )
}

/// The video found: the format of the quality wanted, downloaded on a thread of its own.
fn load(app: &mut App, id: u64, dir: PathBuf, info: Info) -> Task<Message> {
    let Some(run) = run_now() else {
        forget(&dir);
        fail(app, id, tr("yt-dlp fehlt").into());
        return Task::none();
    };
    let choices = ytdlp::choices(&info, run.merge);
    let Some(j) = find(app, id) else {
        forget(&dir);
        return Task::none();
    };
    let Some(choice) = ytdlp::preferred(&choices, j.quality).and_then(|i| choices.get(i)).or(choices.first()).cloned() else {
        forget(&dir);
        fail(app, id, tr("Kein passendes Format gefunden").into());
        return Task::none();
    };
    let lang = if crate::i18n::lang() == crate::i18n::Lang::En { "en" } else { "de" };
    let subs = ytdlp::sub_langs(&info, lang);
    if !info.title.is_empty() {
        j.title = info.title.clone();
    }
    j.phase = Phase::Loading;
    j.fraction = 0.0;
    let (url, stop, title) = (j.url.clone(), j.stop.clone(), j.title.clone());
    tell(app, id);
    // Also in the browser's ⋮ › Downloads while it runs (its ✕ stops it too).
    let (got, total) = (Arc::new(std::sync::atomic::AtomicU64::new(0)), Arc::new(std::sync::atomic::AtomicU64::new(choice.size.unwrap_or(0))));
    app.browse.files.running.push(crate::web::files::Running { id: u64::MAX - id, name: title, url: url.clone(), got: got.clone(), total: total.clone(), stop: stop.clone() });
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        let mut progress = |t: &ytdlp::Tracker| {
            got.store(t.done(), Ordering::Relaxed);
            total.store(t.total(), Ordering::Relaxed);
            let _ = tx.unbounded_send(vm(Msg::Progress(id, t.fraction(), t.speed, t.eta, t.phase == Track::Joining)));
        };
        let res = job::download(&run, &url, &dir, &info, &choice, &subs, &mut progress, &stop);
        if res.is_err() {
            forget(&dir);
        }
        let _ = tx.unbounded_send(vm(Msg::Finished(id, res.map(Box::new).map_err(|f| (if f == job::Fail::Stopped { String::new() } else { fail_text(&f) }, retry_worthy(&f))))));
    });
    Task::run(rx, |m| m)
}

/// Einstellungen › Browser, the small menu and the downloads' messages.
pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Open(url, title) => {
            if !State::possible() {
                app.say(tr("Auf dem iPad nicht möglich — Videos kommen über den Abgleich"));
                return Task::none();
            }
            // From the browser: its ⋮ (or the camera's menu) closes; the menu opens where it
            // was, with the page's videos.
            let (mut at, mut videos) = (None, Vec::new());
            if let Screen::Notebook(s) = &mut app.screen
                && let Some(p) = s.web.as_mut()
            {
                at = p.more.take().or(p.tools.take());
                p.more_page = false;
                videos = p.page_videos.clone();
            }
            if !ytdlp::url_ok(&url) && videos.iter().all(|v| !ytdlp::url_ok(&v.download_url)) {
                app.say(tr("Nur Webseiten (http, https)"));
                return Task::none();
            }
            open_menu(app, url, title, videos, at, None);
        }
        Msg::OpenFor(url, title, notebook, video, at) => {
            if !State::possible() {
                app.say(tr("Auf dem iPad nicht möglich — Videos kommen über den Abgleich"));
                return Task::none();
            }
            if !ytdlp::url_ok(&url) {
                app.say(tr("Nur Webseiten (http, https)"));
                return Task::none();
            }
            open_menu(app, url, title, Vec::new(), Some(at), Some((notebook, video)));
        }
        Msg::Close => app.videodl.start = None,
        Msg::Understood => {
            app.settings.video_notice = true;
            app.settings.save();
        }
        Msg::PickVideo(i) => {
            if let Some(p) = app.videodl.start.as_mut().and_then(|s| s.picked.get_mut(i)) {
                *p = !*p;
            }
        }
        Msg::PickQuality(q) => {
            if let Some(s) = app.videodl.start.as_mut() {
                s.quality = q;
            }
        }
        Msg::Start => {
            if !app.settings.video_notice {
                return Task::none();
            }
            let Some(s) = app.videodl.start.take() else { return Task::none() };
            let chosen = s.chosen();
            if chosen.is_empty() {
                app.videodl.start = Some(s);
                return Task::none();
            }
            let mut tasks = Vec::new();
            for (url, title) in chosen {
                let id = add_job(app, url, title, s.quality, s.target.clone());
                tasks.push(go(app, id));
            }
            return Task::batch(tasks);
        }
        Msg::LoadTools => return start_tools(app, false, false),
        Msg::ToolsProgress(what, done, all) => {
            if let Some(b) = app.videodl.tools.as_mut() {
                (b.what, b.done, b.all) = (what, done, all);
            }
        }
        Msg::StopTools => {
            if let Some(b) = &app.videodl.tools {
                b.stop.store(true, Ordering::Relaxed);
            }
        }
        Msg::ToolsDone(r) => {
            app.videodl.tools = None;
            app.videodl.status = tools::status();
            let waiting: Vec<u64> = app.videodl.jobs.iter().filter(|j| j.result.is_none() && j.phase == Phase::Tools).map(|j| j.id).collect();
            match r {
                Ok(()) if waiting.is_empty() => app.say(tr("Werkzeuge geladen")),
                Ok(()) => return Task::batch(waiting.into_iter().map(|id| go(app, id)).collect::<Vec<_>>()),
                Err(e) if e == tools::STOPPED => {
                    for id in waiting {
                        fail(app, id, tr("Abgebrochen").into());
                    }
                }
                Err(e) => {
                    let why = trf("Laden fehlgeschlagen: {}", &[&e]);
                    if waiting.is_empty() {
                        app.say(why.clone());
                    }
                    for id in waiting {
                        fail(app, id, why.clone());
                    }
                }
            }
        }
        Msg::Asked(id, dir, r) => {
            let auto = auto_updates(app);
            let Some(j) = find(app, id) else {
                forget(&dir);
                return Task::none();
            };
            match r {
                Ok(job::Asked::Video(info)) => return load(app, id, dir, *info),
                Ok(job::Asked::Several(entries)) => {
                    forget(&dir);
                    if entries.len() == 1 {
                        // Only one after all: that one.
                        j.url = entries[0].url.clone();
                        if !entries[0].title.is_empty() {
                            j.title = entries[0].title.clone();
                        }
                        return ask(app, id, false);
                    }
                    let picked = (0..entries.len()).map(|i| i == 0).collect();
                    j.phase = Phase::Several { entries, picked };
                    app.videodl.unseen = true;
                    tell(app, id);
                }
                Err((e, update)) => {
                    forget(&dir);
                    if e.is_empty() {
                        drop_job(app, id);
                    } else if update && !j.retried && auto {
                        j.retried = true;
                        return ask(app, id, true);
                    } else {
                        fail(app, id, e);
                    }
                }
            }
        }
        Msg::Progress(id, fraction, speed, eta, joining) => {
            if let Some(j) = find(app, id)
                && j.result.is_none()
            {
                (j.fraction, j.speed, j.eta) = (fraction, speed, eta);
                j.phase = if joining { Phase::Joining } else { Phase::Loading };
                tell(app, id);
            }
        }
        Msg::Finished(id, r) => {
            app.browse.files.running.retain(|x| x.id != u64::MAX - id);
            if let Ok(f) = &r {
                // Into ⋮ › Downloads' list (open, show in the folder).
                n0te_core::webfiles::downloaded(&mut app.settings.web_downloads, n0te_core::webfiles::Download { name: f.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), path: f.file.to_string_lossy().into_owned(), url: f.meta.url.clone(), bytes: f.meta.bytes, at: f.meta.at });
                app.settings.save();
            }
            let mut update = false;
            if let Some(i) = app.videodl.jobs.iter().position(|j| j.id == id) {
                match r {
                    Err((e, _)) if e.is_empty() => drop_job(app, id),
                    Err((e, worth)) => {
                        update = worth;
                        fail(app, id, e);
                    }
                    Ok(f) => {
                        app.say(trf("Video geladen: {}", &[&crate::library::fit(&f.meta.title, 50)]));
                        app.videodl.jobs[i].fraction = 1.0;
                        app.videodl.jobs[i].result = Some(Ok(*f));
                        app.videodl.unseen = true;
                        tell(app, id);
                        // From a video's panel: into that video by itself.
                        if app.videodl.jobs[i].target.is_some() {
                            return start_attach(app, id);
                        }
                    }
                }
            }
            // A site changed: a newer yt-dlp for the next try.
            if update && auto_updates(app) {
                return start_tools(app, true, true);
            }
        }
        Msg::Stop(id) => {
            let Some(j) = find(app, id) else { return Task::none() };
            j.stop.store(true, Ordering::Relaxed);
            // Nothing runs for it yet (waiting for the tools) or any more: gone at once.
            if matches!(j.phase, Phase::Tools | Phase::Several { .. }) || j.result.is_some() {
                drop_job(app, id);
            }
        }
        Msg::Dismiss(id) => {
            if app.videodl.jobs.iter().any(|j| j.id == id && !j.running()) {
                drop_job(app, id);
            }
        }
        Msg::Show(id) => {
            if let Some(Some(Ok(f))) = app.videodl.jobs.iter().find(|j| j.id == id).map(|j| &j.result)
                && !app.offline
            {
                let _ = n0te_platform::open_path(&f.dir);
            }
        }
        Msg::Again(id) => {
            let Some(j) = find(app, id) else { return Task::none() };
            if !matches!(j.result, Some(Err(_))) {
                return Task::none();
            }
            (j.result, j.retried, j.fraction, j.speed, j.eta, j.told) = (None, false, 0.0, None, None, None);
            j.stop = Arc::new(AtomicBool::new(false));
            return go(app, id);
        }
        Msg::PickEntry(id, i) => {
            if let Some(Phase::Several { picked, .. }) = find(app, id).map(|j| &mut j.phase)
                && let Some(p) = picked.get_mut(i)
            {
                *p = !*p;
            }
        }
        Msg::LoadEntries(id) => {
            let Some(j) = app.videodl.jobs.iter().find(|j| j.id == id) else { return Task::none() };
            let Phase::Several { entries, picked } = &j.phase else { return Task::none() };
            let (quality, base) = (j.quality, j.title.clone());
            let chosen: Vec<(String, String)> = entries.iter().zip(picked).enumerate().filter(|(_, (_, on))| **on).map(|(k, (e, _))| (e.url.clone(), if e.title.is_empty() { format!("{base} · {}", trf("Video {}", &[&(k + 1)])) } else { e.title.clone() })).collect();
            if chosen.is_empty() {
                return Task::none();
            }
            drop_job(app, id);
            let mut tasks = Vec::new();
            for (url, title) in chosen {
                let id = add_job(app, url, title, quality, None);
                tasks.push(go(app, id));
            }
            return Task::batch(tasks);
        }
        Msg::List(at) => {
            app.videodl.list = at.filter(|_| !app.videodl.jobs.is_empty());
            if app.videodl.list.is_some() {
                app.videodl.unseen = false;
            }
        }
        Msg::Pressed => {}
        Msg::Attach(id) => return start_attach(app, id),
        Msg::Stored(id, nb, r) => return stored(app, id, nb, r),
        Msg::AsPage(id) => {
            if let Some((_, video)) = app.videodl.jobs.iter().find(|j| j.id == id).and_then(|j| j.attached.clone()) {
                app.videodl.list = None;
                crate::video::video_page(app, &video, "a4");
                return app.update(Message::Video(crate::video::Msg::Open { video, t: None, dock: None }));
            }
        }
        Msg::InPlayer(id) => {
            if let Some((_, video)) = app.videodl.jobs.iter().find(|j| j.id == id).and_then(|j| j.attached.clone()) {
                app.videodl.list = None;
                return app.update(Message::Video(crate::video::Msg::Open { video, t: None, dock: None }));
            }
        }
        Msg::UpdateTools => {
            app.videodl.status = tools::status();
            // Everything there: only yt-dlp can be newer (QuickJS is pinned); else what's missing.
            let ready = app.videodl.status.ready();
            return start_tools(app, ready, false);
        }
        Msg::Updated(r, quiet) => {
            app.videodl.tools = None;
            app.videodl.status = tools::status();
            match r {
                Ok(v) if !quiet => app.say(trf("yt-dlp ist aktuell ({})", &[&v])),
                Err(e) if e != tools::STOPPED && !quiet => app.say(trf("Aktualisieren fehlgeschlagen: {}", &[&e])),
                _ => {}
            }
            // Downloads that waited for the tools meanwhile: on (or the missing ones now).
            let waiting: Vec<u64> = app.videodl.jobs.iter().filter(|j| j.result.is_none() && j.phase == Phase::Tools).map(|j| j.id).collect();
            return Task::batch(waiting.into_iter().map(|id| go(app, id)).collect::<Vec<_>>());
        }
        Msg::RemoveTools => {
            if app.videodl.tools.is_none() {
                match tools::remove() {
                    Ok(()) => app.say(tr("Werkzeuge entfernt")),
                    Err(e) => app.say(trf("Entfernen fehlgeschlagen: {}", &[&e])),
                }
                app.videodl.status = tools::status();
            }
        }
        Msg::Quality(q) => {
            app.settings.video_quality = q;
            app.settings.save();
        }
        Msg::Sync(p) => {
            match ytdlp::write_sync(app.lib.root(), p) {
                Ok(()) => app.videodl.policy = p,
                Err(e) => app.say(trf("Nicht gespeichert: {}", &[&e])),
            }
        }
    }
    Task::none()
}

// --- how it looks -------------------------------------------------------------------------------

fn id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-video-{what}"))
}

/// Over everything: the small menu "Video herunterladen", or the downloads' list at the ring.
pub fn layer(app: &App) -> Option<Element<'_, Message>> {
    if let Some(s) = &app.videodl.start {
        return Some(stack![crate::widgets::dismiss(vm(Msg::Close)), crate::widgets::popup(s.at, opaque(start_menu(app, s)))].into());
    }
    let at = app.videodl.list.filter(|_| !app.videodl.jobs.is_empty())?;
    Some(stack![crate::widgets::dismiss(vm(Msg::List(None))), crate::widgets::popup(at, opaque(list_menu(app)))].into())
}

fn muted<'a>(s: impl Into<String>) -> Element<'a, Message> {
    text(s.into()).size(13).color(theme::p().muted).into()
}

fn bar<'a>(fraction: f32) -> Element<'a, Message> {
    progress_bar(0.0..=1.0, fraction).girth(4).style(|_| iced::widget::progress_bar::Style { background: ui::tonal().into(), bar: theme::p().accent.into(), border: iced::Border { radius: 2.0.into(), ..Default::default() } }).into()
}

/// A tick box: filled in the accent with ✓ when on.
fn tick<'a>(on: bool) -> Element<'a, Message> {
    let inner: Element<'a, Message> = if on { ui::glyph(Glyph::Check, theme::p().on_accent, 13.0) } else { Space::new().into() };
    container(inner)
        .center(18)
        .style(move |_| container::Style {
            background: on.then(|| theme::p().accent.into()),
            border: iced::Border { radius: 5.0.into(), width: if on { 0.0 } else { 1.5 }, color: theme::p().muted },
            ..Default::default()
        })
        .into()
}

/// A row to tick: the box, a name, a line under it.
fn tick_row<'a>(on: bool, name: String, meta: String, m: Msg, what: String) -> Element<'a, Message> {
    let words = column![text(crate::library::fit(&name, 32)).size(13).wrapping(text::Wrapping::None), text(meta).size(11).color(theme::p().muted).wrapping(text::Wrapping::None)].spacing(1).width(Length::Fill);
    let r = row![tick(on), words].spacing(12).align_y(Alignment::Center);
    container(button(r).padding([6, 16]).width(Length::Fill).on_press(vm(m)).style(ui::item_style(false))).id(id(&what)).into()
}

/// The menu's title line.
fn head<'a>(title: &str) -> Element<'a, Message> {
    container(text(title.to_string()).size(14).font(theme::SANS_MEDIUM)).padding(Padding { top: 6.0, right: 16.0, bottom: 2.0, left: 16.0 }).into()
}

/// A primary button at the menu's right end.
fn foot<'a>(label: String, m: Option<Msg>, what: &str) -> Element<'a, Message> {
    container(row![Space::new().width(Length::Fill), container(ui::btn(&label, Kind::Primary).on_press_maybe(m.map(vm))).id(id(what))]).padding(Padding { top: 8.0, right: 12.0, bottom: 4.0, left: 16.0 }).into()
}

/// "Video herunterladen" (0.52.0): a small menu at its button — the notice once, the page's
/// videos to tick when it has several, the quality, "Laden".
fn start_menu<'a>(app: &'a App, s: &'a Start) -> Element<'a, Message> {
    let mut items: Vec<Element<'a, Message>> = vec![head(tr("Video herunterladen"))];
    if !app.settings.video_notice {
        items.push(container(text(tr(ytdlp::NOTICE)).size(12).line_height(text::LineHeight::Relative(1.35)).color(theme::p().text)).padding([4, 16]).into());
        items.push(foot(tr("Verstanden").into(), Some(Msg::Understood), "understood"));
        return crate::web::pane::compact(items);
    }
    if s.videos.len() > 1 {
        items.push(ui::section(&trf("{} Videos auf der Seite", &[&s.videos.len()])));
        for (i, v) in s.videos.iter().enumerate() {
            items.push(tick_row(s.picked.get(i).copied().unwrap_or(false), crate::video::page_video_name(v, i), crate::video::page_video_meta(v), Msg::PickVideo(i), format!("pick-{i}")));
        }
    } else {
        let name = s.videos.first().map(|v| v.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| s.title.clone());
        items.push(container(text(crate::library::fit(&name, 40)).size(12).color(theme::p().muted).wrapping(text::Wrapping::None)).padding([0, 16]).into());
    }
    items.push(ui::section(tr("Qualität")));
    let chips: Vec<Element<'a, Message>> = Quality::ALL.iter().map(|q| container(ui::small_choice(tr(q.label()), s.quality == *q).on_press(vm(Msg::PickQuality(*q)))).id(id(&format!("quality-{}", q.key()))).into()).collect();
    items.push(container(iced::widget::Row::with_children(chips).spacing(4).wrap()).padding([2, 16]).into());
    let n = s.chosen().len();
    let label = if s.videos.len() > 1 { trf("Laden ({})", &[&n]) } else { tr("Laden").to_string() };
    items.push(foot(label, (n > 0).then_some(Msg::Start), "start"));
    crate::web::pane::compact(items)
}

/// One download in the list: its title and ✕, how far (or what it does), then what can be done.
fn job_view<'a>(app: &'a App, j: &'a Job) -> Element<'a, Message> {
    let (g, tint) = match (&j.result, &j.phase) {
        (Some(Ok(_)), _) => (Glyph::Check, theme::p().accent),
        (Some(Err(_)), _) => (Glyph::Close, theme::p().muted),
        (None, Phase::Several { .. }) => (Glyph::List, theme::p().text),
        _ => (Glyph::Down, theme::p().text),
    };
    let (close_msg, what) = if j.running() { (Msg::Stop(j.id), format!("stop-{}", j.id)) } else { (Msg::Dismiss(j.id), format!("dismiss-{}", j.id)) };
    let close = container(button(container(ui::glyph(Glyph::Close, theme::p().muted, 13.0)).center(26)).padding(0).width(26).height(26).on_press(vm(close_msg)).style(ui::item_style(false))).id(id(&what));
    let title = text(crate::library::fit(&j.title, 34)).size(13).color(theme::p().text).width(Length::Fill).wrapping(text::Wrapping::None);
    let mut col = column![row![ui::glyph(g, tint, 15.0), title, close].spacing(8).align_y(Alignment::Center)].spacing(4);
    match (&j.result, &j.phase) {
        (None, Phase::Loading) => col = col.push(bar(j.fraction)),
        (None, Phase::Joining) => col = col.push(bar(1.0)),
        (None, Phase::Tools) => {
            if let Some(b) = app.videodl.tools.as_ref().filter(|b| b.all > 0) {
                col = col.push(bar(b.done as f32 / b.all as f32));
            }
        }
        _ => {}
    }
    col = col.push(text(j.line(app.videodl.tools.as_ref())).size(12).color(theme::p().muted));
    let small = |label: &str, m: Msg, what: String, kind: Kind| -> Element<'a, Message> { container(ui::btn(label, kind).padding([4, 8]).on_press(vm(m))).id(id(&what)).into() };
    let actions: Option<Element<'a, Message>> = match (&j.result, &j.phase) {
        // Done: into the notebook in view; once there, as a video page or in the player.
        (Some(Ok(_)), _) if j.attached.is_some() => Some(row![small(tr("Als Video-Seite"), Msg::AsPage(j.id), format!("page-{}", j.id), Kind::Quiet), small(tr("Im Mini-Player"), Msg::InPlayer(j.id), format!("player-{}", j.id), Kind::Secondary)].spacing(4).wrap().into()),
        (Some(Ok(_)), _) if j.attaching => Some(muted(tr("Kommt ins Notizbuch …"))),
        (Some(Ok(_)), _) => {
            let mut r = row![small(tr("Im Ordner zeigen"), Msg::Show(j.id), format!("show-{}", j.id), Kind::Quiet)].spacing(4);
            if attach_target(app, j).is_some() {
                r = r.push(small(tr("In dieses Notizbuch"), Msg::Attach(j.id), format!("attach-{}", j.id), Kind::Secondary));
            }
            Some(r.wrap().into())
        }
        (Some(Err(_)), _) => Some(small(tr("Nochmal"), Msg::Again(j.id), format!("again-{}", j.id), Kind::Secondary)),
        (None, Phase::Several { entries, picked }) => {
            let mut c = column![].spacing(0);
            for (k, e) in entries.iter().enumerate() {
                let name = if e.title.is_empty() { trf("Video {}", &[&(k + 1)]) } else { e.title.clone() };
                let meta = e.duration.map(clock).unwrap_or_default();
                c = c.push(tick_row(picked.get(k).copied().unwrap_or(false), name, meta, Msg::PickEntry(j.id, k), format!("entry-{}-{k}", j.id)));
            }
            let n = picked.iter().filter(|p| **p).count();
            Some(column![container(iced::widget::scrollable(c).height(Length::Shrink)).max_height(240), foot(trf("Laden ({})", &[&n]), (n > 0).then_some(Msg::LoadEntries(j.id)), &format!("entries-{}", j.id))].into())
        }
        _ => None,
    };
    if let Some(a) = actions {
        col = col.push(a);
    }
    // (Several: the tick rows reach the menu's edges like its other rows.)
    let pad = if matches!(j.phase, Phase::Several { .. }) && j.result.is_none() { Padding { top: 6.0, right: 8.0, bottom: 6.0, left: 16.0 } } else { Padding { top: 6.0, right: 8.0, bottom: 8.0, left: 16.0 } };
    container(col).padding(pad).width(Length::Fill).into()
}

/// The downloads' list (at the ring): newest first.
fn list_menu(app: &App) -> Element<'_, Message> {
    let mut items: Vec<Element<'_, Message>> = vec![head(tr("Downloads"))];
    for (k, j) in app.videodl.jobs.iter().rev().enumerate() {
        if k > 0 {
            items.push(ui::divider());
        }
        items.push(job_view(app, j));
    }
    crate::web::pane::compact(items)
}

/// The ring: an arrow down, a circle that fills as the downloads go, a dot when one ended
/// unseen (or waits for a pick).
struct Ring {
    fraction: Option<f32>,
    dot: bool,
}

impl<M> canvas::Program<M> for Ring {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        use canvas::{Frame, Path, Stroke, path::Arc};
        use std::f32::consts::{FRAC_PI_2, TAU};
        let mut frame = Frame::new(renderer, bounds.size());
        let c = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let r = bounds.width.min(bounds.height) / 2.0 - 5.0;
        let text_c = theme::p().text;
        frame.stroke(&Path::circle(c, r), Stroke::default().with_color(theme::alpha(text_c, 0.18)).with_width(2.5));
        if let Some(f) = self.fraction {
            // At least a sliver: something runs.
            let f = f.clamp(0.04, 1.0);
            let arc = Path::new(|b| b.arc(Arc { center: c, radius: r, start_angle: iced::Radians(-FRAC_PI_2), end_angle: iced::Radians(-FRAC_PI_2 + TAU * f) }));
            frame.stroke(&arc, Stroke::default().with_color(theme::p().accent).with_width(2.5).with_line_cap(canvas::LineCap::Round));
        }
        let a = r * 0.45;
        let arrow = Path::new(|b| {
            b.move_to(Point::new(c.x, c.y - a));
            b.line_to(Point::new(c.x, c.y + a));
            b.move_to(Point::new(c.x - a * 0.7, c.y + a * 0.3));
            b.line_to(Point::new(c.x, c.y + a));
            b.line_to(Point::new(c.x + a * 0.7, c.y + a * 0.3));
        });
        frame.stroke(&arrow, Stroke::default().with_color(text_c).with_width(1.8).with_line_cap(canvas::LineCap::Round).with_line_join(canvas::LineJoin::Round));
        if self.dot {
            frame.fill(&Path::circle(Point::new(bounds.width - 7.0, 7.0), 4.0), theme::p().accent);
        }
        vec![frame.into_geometry()]
    }
}

/// The downloads' ring in a bar (the browser's, or the notebook's when no web page shows):
/// while there are any. A click lists them.
pub fn ring(app: &App) -> Option<Element<'_, Message>> {
    if app.videodl.jobs.is_empty() {
        return None;
    }
    let st = &app.videodl;
    let open = st.list.is_some();
    let drawn = canvas(Ring { fraction: ring_fraction(st), dot: st.unseen }).width(38).height(38);
    let b = button(drawn).padding(0).width(38).height(38).on_press(vm(Msg::Pressed)).style(move |t, status| {
        let mut s = ui::item_style(false)(t, status);
        s.border.radius = 19.0.into();
        if open {
            s.background = Some(theme::alpha(theme::p().text, 0.14).into());
        }
        s
    });
    let running = st.jobs.iter().filter(|j| j.running()).count();
    let label = if running > 0 { tr("Downloads laufen") } else { tr("Downloads") };
    Some(crate::widgets::tip(container(crate::widgets::anchored(b, |r| vm(Msg::List(Some(r))))).id(id("ring")), label))
}

/// The notebook a finished download goes to: the job's target if it is open, else the one in
/// view; None when there is none (the library) or it may not be changed here.
fn attach_target(app: &App, j: &Job) -> Option<String> {
    let open = |nb: &str| matches!(&app.screen, crate::app::Screen::Notebook(s) if s.panes.iter().any(|o| o.id == nb));
    let nb = match &j.target {
        Some((nb, _)) if open(nb) => nb.clone(),
        _ => app.pane()?.id.clone(),
    };
    (!app.read_only_nb(&nb)).then_some(nb)
}

/// "In dieses Notizbuch": the file streamed into the library on a thread (a video can be big),
/// then [`stored`].
fn start_attach(app: &mut App, id: u64) -> Task<Message> {
    let Some(j) = app.videodl.jobs.iter().find(|j| j.id == id) else { return Task::none() };
    let Some(Ok(f)) = &j.result else { return Task::none() };
    if j.attaching || j.attached.is_some() {
        return Task::none();
    }
    let Some(nb) = attach_target(app, j) else {
        app.say(tr("Öffne zuerst das Notizbuch, in das das Video soll"));
        return Task::none();
    };
    let (root, dir, meta) = (app.lib.root().to_path_buf(), f.dir.clone(), f.meta.clone());
    let lang = if crate::i18n::lang() == crate::i18n::Lang::En { "en" } else { "de" };
    if let Some(j) = app.videodl.jobs.iter_mut().find(|j| j.id == id) {
        j.attaching = true;
    }
    Task::perform(
        crate::dialogs::off_thread(move || -> Result<Box<ytdlp::Prepared>, String> {
            let lib = n0te_core::store::Library::open(root).map_err(|e| e.to_string())?;
            ytdlp::prepare(&lib, &dir, &meta, lang).map(Box::new).map_err(|e| e.to_string())
        }),
        move |r| vm(Msg::Stored(id, Some(nb), r)),
    )
}

/// The file is in the library: the video of its page in notebook `nb` gets it (with chapters,
/// transcript, length where it has none), saved. The download's folder goes (the library has
/// the file now).
fn stored(app: &mut App, id: u64, nb: Option<String>, r: Result<Box<ytdlp::Prepared>, String>) -> Task<Message> {
    let Some(i) = app.videodl.jobs.iter().position(|j| j.id == id) else { return Task::none() };
    app.videodl.jobs[i].attaching = false;
    let p = match r {
        Ok(p) => p,
        Err(e) => {
            app.say(trf("Nicht ins Notizbuch: {}", &[&e]));
            return Task::none();
        }
    };
    let Some(Ok(f)) = &app.videodl.jobs[i].result else { return Task::none() };
    let (meta, dir) = (f.meta.clone(), f.dir.clone());
    let Some(nb_id) = nb else { return Task::none() };
    let notebook = match &app.screen {
        crate::app::Screen::Notebook(s) => s.panes.iter().find(|o| o.id == nb_id).map(|o| o.nb.clone()),
        crate::app::Screen::Library => None,
    };
    let Some(notebook) = notebook else {
        app.say(tr("Öffne zuerst das Notizbuch, in das das Video soll"));
        return Task::none();
    };
    match ytdlp::attach(&notebook, &meta, &p) {
        Ok(video) => {
            if let Err(e) = app.lib.save_notebook(&notebook) {
                app.say(trf("Speichern fehlgeschlagen: {}", &[&e]));
                return Task::none();
            }
            app.changed(&nb_id, Some(&[]));
            // The notebook has the file now: the download's folder (and its line in ⋮ ›
            // Downloads) go.
            if let Some(Ok(f)) = &app.videodl.jobs[i].result {
                let path = f.file.to_string_lossy().into_owned();
                app.settings.web_downloads.retain(|d| d.path != path);
                app.settings.save();
            }
            forget(&dir);
            app.videodl.jobs[i].attached = Some((nb_id, video.clone()));
            app.say(tr("Das Video ist jetzt offline im Notizbuch"));
            // The player showing that video (its panel started the download): now from the file.
            if app.video.player.as_ref().is_some_and(|p| p.video.id == video) {
                return app.update(Message::Video(crate::video::Msg::Open { video, t: None, dock: None }));
            }
        }
        Err(e) => app.say(trf("Nicht ins Notizbuch: {}", &[&e])),
    }
    Task::none()
}

// --- Einstellungen › Browser ---------------------------------------------------------------------

fn tools_lines(st: &tools::Status) -> String {
    let ffmpeg = match &st.ffmpeg {
        tools::Ffmpeg::Missing => tr("nicht geladen").to_string(),
        tools::Ffmpeg::System(_) => tr("vom System").to_string(),
        tools::Ffmpeg::Own(v) => v.clone(),
    };
    let js = if st.system_js { tr(" · Deno/Node.js gefunden (schneller)") } else { "" };
    format!("yt-dlp {} · QuickJS-ng {} · FFmpeg {ffmpeg}{js}", st.ytdlp.as_deref().unwrap_or(tr("nicht geladen")), st.qjs.as_deref().unwrap_or(tr("nicht geladen")))
}

fn busy_line<'a>(b: &Busy) -> Element<'a, Message> {
    let pct = b.done.saturating_mul(100).checked_div(b.all).unwrap_or(0) as u32;
    let line = if b.all > 0 { trf("{} wird geladen … {} %", &[&b.what, &pct]) } else { trf("{} wird geladen …", &[&b.what]) };
    column![
        row![text(line).size(13).color(theme::p().text).width(Length::Fill), container(ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(vm(Msg::StopTools))).id(id("tools-stop"))].align_y(Alignment::Center),
        bar(if b.all > 0 { b.done as f32 / b.all as f32 } else { 0.0 })
    ]
    .spacing(6)
    .into()
}

/// The tools' lines and buttons for the settings.
pub fn tools_view(app: &App) -> Element<'_, Message> {
    if !State::possible() {
        return container(muted(tr("Auf dem iPad nicht möglich — Videos kommen über den Abgleich"))).padding([8, 16]).into();
    }
    let st = &app.videodl.status;
    let mut col = column![text(tools_lines(st)).size(13).color(theme::p().text)].spacing(8);
    let mut info: Vec<String> = Vec::new();
    if st.bytes > 0 {
        info.push(trf("Belegt {}", &[&ytdlp::size_text(st.bytes)]));
    }
    if st.checked > 0 {
        info.push(trf("Zuletzt geprüft {}", &[&n0te_platform::local_time(st.checked / 1000).chars().take(10).collect::<String>()]));
    }
    info.push(tr("yt-dlp wird wöchentlich geprüft und wenn eine Seite sich geändert hat").into());
    col = col.push(muted(info.join(" · ")));
    col = col.push(match &app.videodl.tools {
        Some(b) => busy_line(b),
        None => {
            let main = if st.ready() { ui::btn(tr("Aktualisieren"), Kind::Secondary).on_press(vm(Msg::UpdateTools)) } else { ui::btn(tr("Laden"), Kind::Secondary).on_press(vm(Msg::LoadTools)) };
            let mut r = row![container(main).id(id(if st.ready() { "update" } else { "load" }))].spacing(8);
            if st.bytes > 0 {
                r = r.push(container(ui::btn(tr("Entfernen"), Kind::Quiet).on_press(vm(Msg::RemoveTools))).id(id("remove")));
            }
            r.into()
        }
    });
    container(col).padding([8, 16]).into()
}

/// "Video herunterladen" in the web pane's ⋮ (only with a video on the page; never on the iPad:
/// ⋮ asks State::possible first). It opens the small menu where ⋮ was.
pub fn more_item<'a>(url: String, title: String) -> Element<'a, Message> {
    container(ui::item(Glyph::Down, tr("Video herunterladen"), None, vm(Msg::Open(url, title)))).id(crate::web::pane::id("more-video")).into()
}

/// Einstellungen › Browser's cards for videos: the tools, the quality the dialog starts with,
/// "Videos abgleichen und sichern".
pub fn settings_cards(app: &App) -> Vec<Element<'_, Message>> {
    use crate::settings_ui::{card, choices};
    let quality = choices(Quality::ALL.iter().map(|q| (tr(q.label()), app.settings.video_quality == *q, vm(Msg::Quality(*q)))).collect());
    let p = app.videodl.policy;
    let sync_note = match p {
        VideoSync::All => tr("Jede heruntergeladene oder eingefügte Videodatei geht zu deinen Geräten und in die Cloud"),
        VideoSync::None => tr("Videodateien bleiben auf dem Gerät, auf dem sie sind"),
        VideoSync::Selected => tr("Nur Videos, bei denen „Videodatei abgleichen und sichern“ an ist (Video › Werkzeuge)"),
    };
    let sync_note = format!("{sync_note}. {}", trf("In die Cloud höchstens {} pro Videodatei (größere nur direkt zu deinen Geräten)", &[&ytdlp::size_text(ytdlp::CLOUD_VIDEO_MAX)]));
    let sync = column![choices(VideoSync::ALL.iter().map(|v| (tr(v.label()), p == *v, vm(Msg::Sync(*v)))).collect()), container(muted(sync_note)).padding([0, 16])].spacing(2);
    let mut out = vec![card(tr("Videos herunterladen"), Some(tr("„Video herunterladen“ im ⋮ des Browsers: Videos offline, für Notizen zum Video. Die Programme dazu kommen direkt von ihren Machern auf GitHub, nicht von n0te.")), tools_view(app))];
    if State::possible() {
        out.push(card(tr("Qualität beim Herunterladen"), Some(tr("Womit „Video herunterladen“ beginnt")), quality));
    }
    out.push(card(tr("Videos abgleichen und sichern"), Some(tr("Welche Videodateien zu deinen anderen Geräten und in die Cloud gehen (Notizen und Adressen gleichen sich immer ab; Gäste bekommen nie Videodateien)")), sync));
    out
}
