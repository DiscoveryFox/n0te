//! "Video herunterladen" (both programs, as the Android app; core `ytdlp`): from the web pane's
//! ⋮, a video page (or any address yt-dlp knows) is downloaded for offline use.
//!
//! - Once per device a neutral notice: only what one may keep ([`ytdlp::NOTICE`]).
//! - The tools come on request, straight from GitHub (yt-dlp, QuickJS-ng, FFmpeg when the system
//!   has none: about 45–115 MB), checked (tools.rs); yt-dlp is looked at weekly and after a
//!   failure that asks for a newer one (then the failed step is tried once more).
//! - The dialog: "Video wird gesucht …" (yt-dlp asks the site: YouTube up to a minute with
//!   QuickJS), then the qualities with their sizes (360p, 720p, 1080p, Beste, Nur Ton; the
//!   settings' quality chosen), subtitles and chapters said, "Herunterladen".
//! - The download runs in the background (the dialog closes; the notebook stays usable): a
//!   small card at the bottom right per download — how far, how fast, how long still, ✕ —
//!   then "Fertig" with "Im Ordner zeigen". The file waits in `…/videos/incoming/<job>` with
//!   `n0te-video.json` (what package V's videos take later).
//! - Einstellungen › Browser: the tools (versions, space, Aktualisieren, Entfernen), the
//!   quality the dialog starts with, "Videos abgleichen und sichern" (Alle | Keine | Nur
//!   ausgewählte; core `VideoSync`).
//! - The iPad can't (Apple doesn't let apps run such programs): the item is there, disabled,
//!   "Auf dem iPad nicht möglich — Videos kommen über den Abgleich".

pub mod job;
pub mod tools;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use iced::widget::{Space, button, column, container, opaque, progress_bar, row, scrollable, stack, text};
use iced::{Alignment, Element, Length, Padding, Task};
use n0te_core::ytdlp::{self, Choice, Info, Merge, Phase, Quality, VideoSync};

use crate::app::{App, Message};
use crate::i18n::{tr, trf};
use crate::theme;
use crate::ui::{self, Glyph, Kind};

/// What the app keeps for this (`App::videodl`).
#[derive(Default)]
pub struct State {
    pub dialog: Option<Dialog>,
    /// Downloads running or done (the cards at the bottom right).
    pub jobs: Vec<Job>,
    /// The tools being downloaded: what, how far, its stop.
    pub tools: Option<Busy>,
    /// What tools are there (looked at when the dialog or the settings open).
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

pub struct Dialog {
    pub url: String,
    pub title: String,
    pub step: Step,
    /// yt-dlp was updated after a failure already (only once).
    retried: bool,
    /// Started from a video's panel: the notebook and video the file goes to when done.
    pub target: Option<(String, String)>,
}

pub enum Step {
    /// The notice before the first download.
    Notice,
    /// The tools are missing: what they are, "Laden".
    Tools,
    /// yt-dlp asks the site (or is updated first).
    Asking { stop: Arc<AtomicBool>, since: Instant, updating: bool },
    Choose(Box<Ready>),
    Failed(String),
}

/// The video found: what can be chosen.
pub struct Ready {
    pub info: Arc<Info>,
    pub dir: PathBuf,
    pub choices: Vec<Choice>,
    pub picked: usize,
    pub subs: Vec<String>,
    pub merge: Merge,
}

/// A download (its card).
pub struct Job {
    pub id: u64,
    pub title: String,
    pub fraction: f32,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub joining: bool,
    pub stop: Arc<AtomicBool>,
    pub result: Option<Result<job::Finished, String>>,
    /// Where the file goes by itself when done (a video's panel started it).
    pub target: Option<(String, String)>,
    /// Being put into a notebook; put there: (notebook, video).
    pub attaching: bool,
    pub attached: Option<(String, String)>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// "Video herunterladen" for the page `url` titled `title`.
    Open(String, String),
    /// The same from a video's panel: the file goes to video `.3` of notebook `.2` when done.
    OpenFor(String, String, String, String),
    Close,
    /// The notice read.
    Understood,
    /// Download the missing tools; how far; done; stop.
    LoadTools,
    ToolsProgress(String, u64, u64),
    ToolsDone(Result<(), String>),
    StopTools,
    /// yt-dlp answered about the address (the job's folder; the video, or why not and whether
    /// a newer yt-dlp may help).
    Asked(PathBuf, Result<Arc<Info>, (String, bool)>),
    Pick(usize),
    /// "Herunterladen".
    Start,
    /// A download's progress: how far, bytes/s, seconds still, joining picture and sound.
    Progress(u64, f32, Option<f64>, Option<u64>, bool),
    Finished(u64, Result<Box<job::Finished>, (String, bool)>),
    /// ✕ on a running download; a finished card closed; "Im Ordner zeigen".
    Stop(u64),
    Dismiss(u64),
    Show(u64),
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

/// The tools download in the background (one at a time); `then` after it.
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

/// yt-dlp asks about the dialog's address (after updating itself when `update`).
fn start_asking(app: &mut App, update: bool) -> Task<Message> {
    let Some(d) = app.videodl.dialog.as_mut() else { return Task::none() };
    let Some(run) = run_now() else {
        d.step = Step::Tools;
        return Task::none();
    };
    let stop = Arc::new(AtomicBool::new(false));
    d.step = Step::Asking { stop: stop.clone(), since: Instant::now(), updating: update };
    let url = d.url.clone();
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
            let r = job::ask(&run, &url, &dir, &stop).map(Arc::new).map_err(|f| (if f == job::Fail::Stopped { String::new() } else { fail_text(&f) }, retry_worthy(&f)));
            (dir, r)
        }),
        |(dir, r)| vm(Msg::Asked(dir, r)),
    )
}

/// Throws a job's folder away (a stopped or failed one).
fn forget(dir: &std::path::Path) {
    if dir.starts_with(job::incoming()) && dir != job::incoming() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// The next step after the notice: the tools, else asking.
fn after_notice(app: &mut App) -> Task<Message> {
    app.videodl.status = tools::status();
    if app.videodl.status.ready() || std::env::var_os("N0TE_YTDLP").is_some() {
        // Weekly: a newer yt-dlp first (a quick look when there is none; never replaced while
        // it runs: Windows can't).
        let due = ytdlp::update_due(app.videodl.status.checked, now_ms()) && auto_updates(app) && app.videodl.tools.is_none();
        start_asking(app, due)
    } else {
        if let Some(d) = app.videodl.dialog.as_mut() {
            d.step = Step::Tools;
        }
        Task::none()
    }
}

/// Einstellungen › Browser and the dialog's messages.
pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::OpenFor(url, title, notebook, video) => {
            let t = update(app, Msg::Open(url, title));
            if let Some(d) = app.videodl.dialog.as_mut() {
                d.target = Some((notebook, video));
            }
            return t;
        }
        Msg::Open(url, title) => {
            if !State::possible() {
                app.say(tr("Auf dem iPad nicht möglich — Videos kommen über den Abgleich"));
                return Task::none();
            }
            if !ytdlp::url_ok(&url) {
                app.say(tr("Nur Webseiten (http, https)"));
                return Task::none();
            }
            // The ⋮ it came from closes.
            if let crate::app::Screen::Notebook(s) = &mut app.screen
                && let Some(p) = s.web.as_mut()
            {
                p.more = None;
            }
            app.videodl.dialog = Some(Dialog { url, title, step: Step::Notice, retried: false, target: None });
            if app.settings.video_notice {
                return after_notice(app);
            }
        }
        Msg::Close => {
            if let Some(d) = app.videodl.dialog.take() {
                match d.step {
                    Step::Asking { stop, .. } => stop.store(true, Ordering::Relaxed),
                    Step::Choose(r) => forget(&r.dir),
                    _ => {}
                }
            }
        }
        Msg::Understood => {
            app.settings.video_notice = true;
            app.settings.save();
            return after_notice(app);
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
            match r {
                Ok(()) => {
                    if app.videodl.dialog.as_ref().is_some_and(|d| matches!(d.step, Step::Tools)) {
                        return start_asking(app, false);
                    }
                    app.say(tr("Werkzeuge geladen"));
                }
                Err(e) if e == tools::STOPPED => {}
                Err(e) => match app.videodl.dialog.as_mut() {
                    Some(d) => d.step = Step::Failed(trf("Laden fehlgeschlagen: {}", &[&e])),
                    None => app.say(trf("Laden fehlgeschlagen: {}", &[&e])),
                },
            }
        }
        Msg::Asked(dir, r) => {
            let auto = auto_updates(app);
            let Some(d) = app.videodl.dialog.as_mut() else {
                forget(&dir);
                return Task::none();
            };
            match r {
                Ok(info) => {
                    let merge = run_now().map_or(Merge::None, |r| r.merge);
                    let choices = ytdlp::choices(&info, merge);
                    if choices.is_empty() {
                        forget(&dir);
                        d.step = Step::Failed(tr("Kein passendes Format gefunden").into());
                    } else {
                        let picked = ytdlp::preferred(&choices, app.settings.video_quality).unwrap_or(0);
                        let lang = if crate::i18n::lang() == crate::i18n::Lang::En { "en" } else { "de" };
                        let subs = ytdlp::sub_langs(&info, lang);
                        d.step = Step::Choose(Box::new(Ready { info, dir, choices, picked, subs, merge }));
                    }
                }
                Err((e, update)) => {
                    forget(&dir);
                    if e.is_empty() {
                        app.videodl.dialog = None;
                    } else if update && !d.retried && auto {
                        d.retried = true;
                        return start_asking(app, true);
                    } else {
                        d.step = Step::Failed(e);
                    }
                }
            }
        }
        Msg::Pick(i) => {
            if let Some(Step::Choose(r)) = app.videodl.dialog.as_mut().map(|d| &mut d.step)
                && i < r.choices.len()
            {
                r.picked = i;
            }
        }
        Msg::Start => {
            let Some(Dialog { url, title, step, retried, target }) = app.videodl.dialog.take() else { return Task::none() };
            let r = match step {
                Step::Choose(r) => r,
                step => {
                    app.videodl.dialog = Some(Dialog { url, title, step, retried, target });
                    return Task::none();
                }
            };
            let Some(mut run) = run_now() else { return Task::none() };
            run.merge = r.merge;
            let choice = r.choices[r.picked.min(r.choices.len() - 1)].clone();
            app.videodl.next += 1;
            let id = app.videodl.next;
            let stop = Arc::new(AtomicBool::new(false));
            app.videodl.jobs.push(Job { id, title: r.info.title.clone(), fraction: 0.0, speed: None, eta: None, joining: false, stop: stop.clone(), result: None, target, attaching: false, attached: None });
            // Also in the browser's ⋮ › Downloads while it runs (its ✕ stops it too).
            let (got, total) = (Arc::new(std::sync::atomic::AtomicU64::new(0)), Arc::new(std::sync::atomic::AtomicU64::new(choice.size.unwrap_or(0))));
            app.browse.files.running.push(crate::web::files::Running { id: u64::MAX - id, name: r.info.title.clone(), url: url.clone(), got: got.clone(), total: total.clone(), stop: stop.clone() });
            let (tx, rx) = iced::futures::channel::mpsc::unbounded();
            std::thread::spawn(move || {
                let mut progress = |t: &ytdlp::Tracker| {
                    got.store(t.done(), Ordering::Relaxed);
                    total.store(t.total(), Ordering::Relaxed);
                    let _ = tx.unbounded_send(vm(Msg::Progress(id, t.fraction(), t.speed, t.eta, t.phase == Phase::Joining)));
                };
                let res = job::download(&run, &url, &r.dir, &r.info, &choice, &r.subs, &mut progress, &stop);
                if res.is_err() {
                    forget(&r.dir);
                }
                let _ = tx.unbounded_send(vm(Msg::Finished(id, res.map(Box::new).map_err(|f| (if f == job::Fail::Stopped { String::new() } else { fail_text(&f) }, retry_worthy(&f))))));
            });
            return Task::run(rx, |m| m);
        }
        Msg::Progress(id, fraction, speed, eta, joining) => {
            if let Some(j) = app.videodl.jobs.iter_mut().find(|j| j.id == id) {
                (j.fraction, j.speed, j.eta, j.joining) = (fraction, speed, eta, joining);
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
                    Err((e, _)) if e.is_empty() => {
                        app.videodl.jobs.remove(i);
                    }
                    Err((e, worth)) => {
                        update = worth;
                        app.videodl.jobs[i].result = Some(Err(e));
                    }
                    Ok(f) => {
                        app.say(trf("Video geladen: {}", &[&crate::library::fit(&f.meta.title, 50)]));
                        app.videodl.jobs[i].fraction = 1.0;
                        app.videodl.jobs[i].result = Some(Ok(*f));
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
            if let Some(j) = app.videodl.jobs.iter().find(|j| j.id == id) {
                j.stop.store(true, Ordering::Relaxed);
            }
        }
        Msg::Dismiss(id) => app.videodl.jobs.retain(|j| j.id != id || j.result.is_none()),
        Msg::Show(id) => {
            if let Some(Some(Ok(f))) = app.videodl.jobs.iter().find(|j| j.id == id).map(|j| &j.result)
                && !app.offline
            {
                let _ = n0te_platform::open_path(&f.dir);
            }
        }
        Msg::Attach(id) => return start_attach(app, id),
        Msg::Stored(id, nb, r) => return stored(app, id, nb, r),
        Msg::AsPage(id) => {
            if let Some((_, video)) = app.videodl.jobs.iter().find(|j| j.id == id).and_then(|j| j.attached.clone()) {
                crate::video::video_page(app, &video, "a4");
                return app.update(Message::Video(crate::video::Msg::Open { video, t: None, dock: None }));
            }
        }
        Msg::InPlayer(id) => {
            if let Some((_, video)) = app.videodl.jobs.iter().find(|j| j.id == id).and_then(|j| j.attached.clone()) {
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

// --- how it looks -------------------------------------------------------------------------------

fn id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-video-{what}"))
}

/// Over everything: the dialog (with its scrim) and the downloads' cards.
pub fn layer(app: &App) -> Option<Element<'_, Message>> {
    let cards = cards(app);
    let dialog = app.videodl.dialog.as_ref().map(|d| -> Element<'_, Message> { stack![ui::scrim_layer(vm(Msg::Close)), ui::centered(dialog(app, d))].into() });
    match (cards, dialog) {
        (None, None) => None,
        (Some(c), None) => Some(c),
        (None, Some(d)) => Some(d),
        (Some(c), Some(d)) => Some(stack![c, d].into()),
    }
}

fn muted<'a>(s: impl Into<String>) -> Element<'a, Message> {
    text(s.into()).size(13).color(theme::p().muted).into()
}

fn bar<'a>(fraction: f32) -> Element<'a, Message> {
    progress_bar(0.0..=1.0, fraction).girth(6).style(|_| iced::widget::progress_bar::Style { background: ui::tonal().into(), bar: theme::p().accent.into(), border: iced::Border { radius: 3.0.into(), ..Default::default() } }).into()
}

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

fn dialog<'a>(app: &'a App, d: &'a Dialog) -> Element<'a, Message> {
    let head = row![theme::heading(tr("Video herunterladen"), 22.0), Space::new().width(Length::Fill), container(ui::btn(tr("Schließen"), Kind::Quiet).on_press(vm(Msg::Close))).id(id("close"))].align_y(Alignment::Center);
    let page: String = d.title.chars().take(70).collect();
    let page = text(format!("{} · {}", page, n0te_core::webshare::shown(&d.url))).size(13).color(theme::p().muted).wrapping(text::Wrapping::None);
    let foot = |left: Element<'a, Message>, right: Element<'a, Message>| -> Element<'a, Message> { row![left, Space::new().width(Length::Fill), right].align_y(Alignment::Center).into() };
    let cancel = || -> Element<'a, Message> { ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(vm(Msg::Close)).into() };
    let body: Element<'a, Message> = match &d.step {
        Step::Notice => column![
            text(tr(ytdlp::NOTICE)).size(15).line_height(text::LineHeight::Relative(1.4)).color(theme::p().text),
            foot(cancel(), container(ui::btn(tr("Verstanden"), Kind::Primary).on_press(vm(Msg::Understood))).id(id("understood")).into()),
        ]
        .spacing(16)
        .into(),
        Step::Tools => {
            let st = &app.videodl.status;
            let mut col = column![
                text(tr("Zum Herunterladen braucht n0te drei freie Programme: yt-dlp, QuickJS-ng (für YouTube) und FFmpeg (fügt Bild und Ton zusammen).")).size(15).line_height(text::LineHeight::Relative(1.4)).color(theme::p().text),
                muted(trf("Einmalig etwa {}, direkt von GitHub (nicht von n0te), geprüft. Sie bleiben getrennt von n0te und lassen sich in den Einstellungen entfernen.", &[&ytdlp::size_text(tools::first_size(st))])),
            ]
            .spacing(10);
            col = col.push(match &app.videodl.tools {
                Some(b) => busy_line(b),
                None => foot(cancel(), container(ui::btn(tr("Laden"), Kind::Primary).on_press(vm(Msg::LoadTools))).id(id("load-tools")).into()),
            });
            col.into()
        }
        Step::Asking { since, updating, .. } => {
            let line = match (*updating, d.retried) {
                (true, true) => tr("yt-dlp wird aktualisiert, dann wird es noch einmal versucht …"),
                (true, false) => tr("yt-dlp wird auf eine neue Version geprüft …"),
                _ => tr("Video wird gesucht …"),
            };
            let mut col = column![text(line).size(15).color(theme::p().text), bar((since.elapsed().as_secs_f32() / 30.0).clamp(0.03, 0.9))].spacing(10);
            if since.elapsed().as_secs() >= 8 {
                col = col.push(muted(tr("YouTube braucht etwas länger (bis zu einer Minute).")));
            }
            col.push(foot(cancel(), Space::new().into())).into()
        }
        Step::Choose(r) => {
            let info = &r.info;
            let mut meta: Vec<String> = Vec::new();
            if !info.uploader.is_empty() {
                meta.push(info.uploader.clone());
            }
            if let Some(s) = info.duration {
                meta.push(clock(s));
            }
            let mut list = column![].spacing(4);
            for (i, c) in r.choices.iter().enumerate() {
                let label = match (c.quality, c.height) {
                    (Quality::Audio, _) => tr("Nur Ton").to_string(),
                    (Quality::Best, Some(h)) => trf("Beste ({}p)", &[&h]),
                    (Quality::Best, None) => tr("Beste").to_string(),
                    _ => c.label(),
                };
                let size = c.size.map(ytdlp::size_text).unwrap_or_else(|| tr("Größe unbekannt").to_string());
                let note = if c.everywhere || c.quality == Quality::Audio { String::new() } else { tr("nicht auf jedem Gerät abspielbar").to_string() };
                let on = i == r.picked;
                let dot = container(container(Space::new().width(10).height(10)).style(move |_| container::Style { background: on.then(|| theme::p().accent.into()), border: iced::Border { radius: 5.0.into(), ..Default::default() }, ..Default::default() }))
                    .padding(3)
                    .style(|_| container::Style { border: iced::Border { radius: 8.0.into(), width: 1.5, color: theme::p().muted }, ..Default::default() });
                let words = column![text(label).size(15).color(theme::p().text), text(note).size(12).color(theme::p().muted)].spacing(1).width(Length::Fill);
                let line = row![dot, words, text(size).size(14).font(theme::meta_font()).color(theme::p().muted)].spacing(12).align_y(Alignment::Center);
                list = list.push(container(button(line).padding([8, 12]).width(Length::Fill).on_press(vm(Msg::Pick(i))).style(ui::item_style(false))).id(id(&format!("choice-{}", c.quality.key()))));
            }
            let mut extra: Vec<String> = Vec::new();
            if !r.subs.is_empty() {
                extra.push(trf("Untertitel: {}", &[&r.subs.join(", ")]));
            }
            if !info.chapters.is_empty() {
                extra.push(trf("{} Kapitel", &[&info.chapters.len()]));
            }
            if r.merge == Merge::None {
                extra.push(tr("Ohne FFmpeg nur Formate mit Bild und Ton in einer Datei").into());
            }
            column![
                text(info.title.clone()).size(17).color(theme::p().text),
                muted(meta.join(" · ")),
                list,
                muted(extra.join(" · ")),
                foot(cancel(), container(ui::btn(tr("Herunterladen"), Kind::Primary).on_press(vm(Msg::Start))).id(id("start")).into()),
            ]
            .spacing(10)
            .into()
        }
        Step::Failed(e) => column![text(e.clone()).size(15).color(theme::p().text), foot(Space::new().into(), ui::btn(tr("Schließen"), Kind::Secondary).on_press(vm(Msg::Close)).into())].spacing(16).into(),
    };
    ui::dialog(540.0, column![head, page, body].spacing(14))
}

/// The downloads' cards at the bottom right.
fn cards(app: &App) -> Option<Element<'_, Message>> {
    if app.videodl.jobs.is_empty() {
        return None;
    }
    let mut col = column![].spacing(8);
    for j in &app.videodl.jobs {
        let close = |m: Msg, what: String| container(button(container(ui::glyph(Glyph::Close, theme::p().muted, 14.0)).center(28)).padding(0).width(28).height(28).on_press(vm(m)).style(ui::item_style(false))).id(id(&what));
        let title = text(crate::library::fit(&j.title, 42)).size(14).color(theme::p().text).width(Length::Fill).wrapping(text::Wrapping::None);
        let card: Element<'_, Message> = match &j.result {
            None => {
                let mut line = if j.joining { tr("Bild und Ton werden zusammengefügt …").to_string() } else { format!("{} %", (j.fraction * 100.0).floor() as u32) };
                if !j.joining {
                    if let Some(s) = j.speed.filter(|s| *s > 0.0) {
                        line.push_str(&format!(" · {}", speed_text(s)));
                    }
                    if let Some(e) = j.eta {
                        line.push_str(&format!(" · {}", trf("noch {}", &[&clock(e as f64)])));
                    }
                }
                column![row![ui::glyph(Glyph::Down, theme::p().text, 16.0), title, close(Msg::Stop(j.id), format!("stop-{}", j.id))].spacing(8).align_y(Alignment::Center), bar(j.fraction), muted(line)].spacing(6).into()
            }
            Some(Ok(f)) => {
                let small = |label: &str, m: Msg, what: String, kind: Kind| -> Element<'_, Message> { container(ui::btn(label, kind).padding([4, 8]).on_press(vm(m))).id(id(&what)).into() };
                // Done: into the notebook in view; once there, as a video page or in the player.
                let actions: Element<'_, Message> = if j.attached.is_some() {
                    row![muted(tr("Im Notizbuch")), Space::new().width(Length::Fill), small(tr("Als Video-Seite"), Msg::AsPage(j.id), format!("page-{}", j.id), Kind::Quiet), small(tr("Im Mini-Player"), Msg::InPlayer(j.id), format!("player-{}", j.id), Kind::Secondary)].spacing(4).align_y(Alignment::Center).into()
                } else if j.attaching {
                    muted(tr("Kommt ins Notizbuch …"))
                } else {
                    let mut r = row![Space::new().width(Length::Fill), small(tr("Im Ordner zeigen"), Msg::Show(j.id), format!("show-{}", j.id), Kind::Quiet)].spacing(4).align_y(Alignment::Center);
                    if attach_target(app, j).is_some() {
                        r = r.push(small(tr("In dieses Notizbuch"), Msg::Attach(j.id), format!("attach-{}", j.id), Kind::Secondary));
                    }
                    column![muted(trf("Fertig · {}", &[&ytdlp::size_text(f.meta.bytes)])), r].spacing(2).into()
                };
                column![row![ui::glyph(Glyph::Check, theme::p().accent, 16.0), title, close(Msg::Dismiss(j.id), format!("dismiss-{}", j.id))].spacing(8).align_y(Alignment::Center), actions].spacing(4).into()
            }
            Some(Err(e)) => column![row![ui::glyph(Glyph::Close, theme::p().muted, 16.0), title, close(Msg::Dismiss(j.id), format!("dismiss-{}", j.id))].spacing(8).align_y(Alignment::Center), muted(e.clone())].spacing(4).into(),
        };
        col = col.push(container(card).padding(Padding { top: 10.0, right: 8.0, bottom: 12.0, left: 14.0 }).width(360).style(theme::panel));
    }
    Some(container(opaque(scrollable(col).height(Length::Shrink))).width(Length::Fill).height(Length::Fill).align_right(Length::Fill).align_bottom(Length::Fill).padding(Padding { top: 80.0, right: 16.0, bottom: 84.0, left: 16.0 }).into())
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

/// "Video herunterladen" in the web pane's ⋮ (disabled on the iPad, saying why).
pub fn more_item<'a>(url: String, title: String) -> Element<'a, Message> {
    let possible = State::possible() && ytdlp::url_ok(&url);
    let mut words = column![text(tr("Video herunterladen")).size(15).color(if possible { theme::p().text } else { theme::p().muted })].spacing(2);
    if !State::possible() {
        words = words.push(text(tr("Auf dem iPad nicht möglich — Videos kommen über den Abgleich")).size(12).color(theme::p().muted));
    }
    let line = row![ui::glyph(Glyph::Down, if possible { theme::p().text } else { theme::p().muted }, 20.0), words].spacing(14).align_y(Alignment::Center);
    let b = button(line).padding([10, 16]).width(Length::Fill).style(ui::item_style(false));
    let b = if possible { b.on_press(vm(Msg::Open(url, title))) } else { b };
    container(b).id(crate::web::pane::id("more-video")).into()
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
