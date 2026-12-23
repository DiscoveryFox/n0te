//! The page canvas: a notebook laid out exactly like on the tablet ([`n0te_core::layout`]):
//! one column of pages with group titles between them, side pages left and right, boards as
//! landscape frames. Pan with the wheel / trackpad / left or middle drag, zoom with
//! ctrl+wheel around the cursor; a click on a group title folds or unfolds it.
//!
//! Drawing: each page's paper is one quad; its pattern goes into `canvas::Cache` tiles of
//! [`TILE_PX`] pixels at a power-of-two level of detail, built for the part in view only (a
//! huge page at a high zoom never builds a huge picture). Its strokes are sorted into square
//! cells ([`CELL`]), each cell one triangle mesh in page units (`ink::outline_mesh`, no
//! tessellation) drawn under a GPU transformation: only cells in view are drawn (the GPU uploads
//! a cached mesh again whenever the view moves, so what is out of view costs nothing), and after
//! an edit only the cells whose strokes changed are built again. Zoomed out, the meshes keep
//! fewer samples (never more than half a pixel off). Coordinate systems are ink too (their look
//! from the core, [`crate::plots`]): one more mesh per page under the strokes, rebuilt only when
//! a plot changes. A sheet's strokes are read from disk the first time it becomes visible;
//! caches of pages not drawn for a while are dropped (LRU).
//!
//! Every view of the same pages (the page view, the writing magnifier, the outline's small
//! pictures) has GPU caches of its own ([`Slot`]): a cache drawn twice in one frame would show
//! only where it was drawn last.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use iced::advanced::graphics::color;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::graphics::mesh::{self, Indexed, Mesh, Renderer as _, SolidVertex2D};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{self, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse};
use iced::keyboard;
use iced::widget::canvas::{self, Path, Stroke as LineStroke};
use iced::{Color, Element, Event, Length, Point, Rectangle, Size, Theme, Transformation, Vector};

use n0te_core::ink::{self, KIND_PENCIL, Rect};
use n0te_core::layout::{self as nl, Header, Placed};
use n0te_core::notebook::{Background, SheetSpec};
use n0te_core::plot::Plot;
use n0te_core::sheet::{Stroke, TextBox};

use crate::pdf::{self, Pdf};
use crate::i18n::tr;
use crate::theme;

/// How far around a group title (screen pixels) a click, tap or pen still folds the group.
const HEADER_REACH: f32 = 22.0;

pub const MIN_ZOOM: f32 = 0.08;
pub const MAX_ZOOM: f32 = 8.0;
/// Keep at most this many page caches alive (LRU by last frame drawn).
pub const MAX_CACHED: usize = 24;
/// Pencil passes (outer band, middle band, core) at the tablet's default softness.
pub const PENCIL_ALPHA: [f32; 3] = [0.84, 0.14, 0.24];
/// Strokes go into square cells this big (page points) by the middle of their box; a cell is
/// one mesh (an A4 page has four).
pub const CELL: f32 = 512.0;
/// A background tile is this many pixels of its level of detail on a side.
pub const TILE_PX: f32 = 1024.0;
/// Background tiles kept per page (the least recently drawn go first).
const MAX_TILES: usize = 64;

/// Which view draws (each has GPU caches of its own, see the module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Slot {
    #[default]
    Main,
    /// The writing magnifier's strip (n0te Tablet).
    Loupe,
    /// The outline's small pictures.
    Thumb,
    /// The part of a page moved by space going in, in the page view and in the magnifier.
    MainMoved,
    LoupeMoved,
}

impl Slot {
    /// The caches for a second, moved picture of the same page in this view.
    pub fn moved(self) -> Slot {
        match self {
            Slot::Main | Slot::MainMoved => Slot::MainMoved,
            Slot::Loupe | Slot::LoupeMoved => Slot::LoupeMoved,
            Slot::Thumb => Slot::Thumb,
        }
    }
}

/// What a sheet holds.
#[derive(Default)]
pub struct SheetContent {
    pub strokes: Vec<Rc<Stroke>>,
    /// Where the sheet's history stood when this was read: read again after an edit, only
    /// what changed since is decoded ([`SheetContent::read`]).
    pub version: Option<n0te_core::sheet::VersionMark>,
    pub texts: Vec<TextBox>,
    /// A text page's Markdown body.
    pub body: String,
    /// Images with their file (a blob path; drawn once the file is there).
    pub images: Vec<(n0te_core::sheet::ImageObj, std::path::PathBuf)>,
    /// Coordinate systems (drawn as ink under the strokes).
    pub plots: Vec<Plot>,
    /// A live web page's last picture with its file (webpages.rs: shown while the page doesn't
    /// run here).
    pub web: Option<(n0te_core::sheet::ImageObj, std::path::PathBuf)>,
    /// pkg2 Q: link cards (with their picture's file) and the things with a source line.
    pub cards: Vec<(n0te_core::sheet::Card, Option<std::path::PathBuf>)>,
    pub sources: Vec<n0te_core::sheet::SourceLine>,
    // pkg2 V
    /// Chips, stills and videos on the page (video/).
    pub videos: Vec<n0te_core::video::VideoRef>,
    /// The video time of its strokes ("Mit Video abspielen").
    pub times: Rc<HashMap<String, (String, f64)>>,
}

/// A sheet's link cards with their pictures' files, and its source lines (pkg2 Q).
#[allow(clippy::type_complexity)]
fn from_web(sheet: &n0te_core::sheet::Sheet, image: &impl Fn(&n0te_core::sheet::ImageObj) -> Option<std::path::PathBuf>) -> (Vec<(n0te_core::sheet::Card, Option<std::path::PathBuf>)>, Vec<n0te_core::sheet::SourceLine>) {
    let cards = sheet
        .cards()
        .into_iter()
        .map(|c| {
            let file = if c.info.has_picture() { image(&n0te_core::sheet::ImageObj { id: c.id.clone(), blob: c.info.blob.clone(), x: 0.0, y: 0.0, w: 1.0, h: 1.0, angle: 0.0 }) } else { None };
            (c, file)
        })
        .collect();
    (cards, sheet.source_lines())
}

impl SheetContent {
    /// What `sheet` holds. With `old` (the same sheet read before), only what changed since is
    /// read: a page with a million samples gets one more stroke in a moment. `image`: an
    /// image's file.
    pub fn read(sheet: &n0te_core::sheet::Sheet, old: Option<&SheetContent>, image: impl Fn(&n0te_core::sheet::ImageObj) -> Option<std::path::PathBuf>) -> SheetContent {
        let version = Some(sheet.version_mark());
        if let Some(old) = old
            && let Some(v) = &old.version
            && let Some(ch) = sheet.changes_since(v)
        {
            let mut out: HashSet<&str> = ch.gone.iter().map(String::as_str).collect();
            // A picture, text box or graph deleted is only named as gone (a deletion doesn't say
            // what it took): read them again then too, else a deleted picture stayed on the screen.
            let other = ch.other || old.images.iter().chain(old.web.iter()).map(|(i, _)| &i.id).chain(old.texts.iter().map(|t| &t.id)).chain(old.plots.iter().map(|p| &p.id)).any(|id| out.contains(id.as_str()));
            out.extend(ch.strokes.iter().map(|s| s.id.as_str()));
            let mut strokes: Vec<Rc<Stroke>> = old.strokes.iter().filter(|s| !out.contains(s.id.as_str())).cloned().collect();
            strokes.extend(ch.strokes.into_iter().map(Rc::new));
            let (texts, body, images, plots, web) = if other {
                (sheet.text_boxes(), sheet.page_text(), sheet.images().into_iter().filter_map(|i| image(&i).map(|p| (i, p))).collect(), sheet.plots(), sheet.web_snapshot().and_then(|i| image(&i).map(|p| (i, p))))
            } else {
                (old.texts.clone(), old.body.clone(), old.images.clone(), old.plots.clone(), old.web.clone())
            };
            let (cards, sources) = if other { from_web(sheet, &image) } else { (old.cards.clone(), old.sources.clone()) };
            // pkg2 V (the stroke times change beside the strokes: "other").
            let (videos, times) = if other { (sheet.video_refs(), Rc::new(sheet.stroke_times())) } else { (old.videos.clone(), old.times.clone()) };
            return SheetContent { strokes, version, texts, body, images, plots, web, cards, sources, videos, times };
        }
        Fetched::read(sheet, image).into_content()
    }
}

/// What a sheet holds, read on another thread ([`Pages::set_fetch`]): a [`SheetContent`] once
/// it is on the UI thread.
pub struct Fetched {
    strokes: Vec<Stroke>,
    version: Option<n0te_core::sheet::VersionMark>,
    texts: Vec<TextBox>,
    body: String,
    images: Vec<(n0te_core::sheet::ImageObj, std::path::PathBuf)>,
    plots: Vec<Plot>,
    web: Option<(n0te_core::sheet::ImageObj, std::path::PathBuf)>,
    cards: Vec<(n0te_core::sheet::Card, Option<std::path::PathBuf>)>,
    sources: Vec<n0te_core::sheet::SourceLine>,
    videos: Vec<n0te_core::video::VideoRef>,
    times: HashMap<String, (String, f64)>,
}

impl Fetched {
    /// All that `sheet` holds (`image`: an image's file).
    pub fn read(sheet: &n0te_core::sheet::Sheet, image: impl Fn(&n0te_core::sheet::ImageObj) -> Option<std::path::PathBuf>) -> Fetched {
        let (cards, sources) = from_web(sheet, &image);
        Fetched {
            cards,
            sources,
            strokes: sheet.strokes(),
            version: Some(sheet.version_mark()),
            texts: sheet.text_boxes(),
            body: sheet.page_text(),
            images: sheet.images().into_iter().filter_map(|i| image(&i).map(|p| (i, p))).collect(),
            plots: sheet.plots(),
            web: sheet.web_snapshot().and_then(|i| image(&i).map(|p| (i, p))),
            videos: sheet.video_refs(),
            times: sheet.stroke_times(),
        }
    }

    fn into_content(self) -> SheetContent {
        SheetContent { strokes: self.strokes.into_iter().map(Rc::new).collect(), version: self.version, texts: self.texts, body: self.body, images: self.images, plots: self.plots, web: self.web, cards: self.cards, sources: self.sources, videos: self.videos, times: Rc::new(self.times) }
    }
}

/// Reads a sheet on another thread (None: not there); see [`Pages::set_fetch`].
pub type Fetch = Arc<dyn Fn(&str) -> Option<Fetched> + Send + Sync>;

/// A thread of its own doing jobs, the latest asked first (older ones wait; past `cap` waiting,
/// the oldest are dropped and handed back by [`Worker::ask`]).
struct Worker<J: Send + 'static, R: Send + 'static> {
    queue: Arc<(std::sync::Mutex<WorkQueue<J>>, std::sync::Condvar)>,
    done: std::sync::mpsc::Receiver<R>,
    cap: usize,
}

struct WorkQueue<J> {
    jobs: Vec<J>,
    /// Its owner went away: the thread ends.
    closed: bool,
}

impl<J: Send + 'static, R: Send + 'static> Worker<J, R> {
    fn new(name: &str, cap: usize, work: impl Fn(J) -> R + Send + 'static) -> Option<Self> {
        let queue = Arc::new((std::sync::Mutex::new(WorkQueue { jobs: Vec::new(), closed: false }), std::sync::Condvar::new()));
        let (tx, done) = std::sync::mpsc::channel();
        let q = queue.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                loop {
                    let job = {
                        let (lock, cv) = &*q;
                        let Ok(mut g) = lock.lock() else { return };
                        loop {
                            if g.closed {
                                return;
                            }
                            if let Some(j) = g.jobs.pop() {
                                break j;
                            }
                            let Ok(next) = cv.wait(g) else { return };
                            g = next;
                        }
                    };
                    if tx.send(work(job)).is_err() {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Worker { queue, done, cap })
    }

    /// Queues `job`; returns the job dropped to make room, if any.
    fn ask(&self, job: J) -> Option<J> {
        let (lock, cv) = &*self.queue;
        let Ok(mut g) = lock.lock() else { return None };
        let dropped = (g.jobs.len() >= self.cap).then(|| g.jobs.remove(0));
        g.jobs.push(job);
        cv.notify_one();
        dropped
    }

    /// A result that is ready; Err(true) once the thread has ended (nothing more comes).
    fn result(&self) -> Result<R, bool> {
        match self.done.try_recv() {
            Ok(r) => Ok(r),
            Err(std::sync::mpsc::TryRecvError::Empty) => Err(false),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err(true),
        }
    }
}

impl<J: Send + 'static, R: Send + 'static> Drop for Worker<J, R> {
    fn drop(&mut self) {
        let (lock, cv) = &*self.queue;
        if let Ok(mut g) = lock.lock() {
            g.closed = true;
        }
        cv.notify_all();
    }
}

/// Pages read ahead on a thread of their own, so a page scrolled to (or shown as a picture in
/// the outline) is mostly there already instead of being read while a frame waits.
struct Fetcher {
    worker: Worker<String, (String, Option<Fetched>)>,
    /// Asked and not back yet: the page's generation when asked.
    asked: RefCell<HashMap<String, u64>>,
}

/// At most this many sheets wait to be read ahead (the oldest asks go first when more come).
const FETCH_QUEUE: usize = 24;

impl Fetcher {
    fn new(fetch: Fetch) -> Option<Fetcher> {
        let worker = Worker::new("n0te-pages", FETCH_QUEUE, move |sheet: String| {
            let got = fetch(&sheet);
            (sheet, got)
        })?;
        Some(Fetcher { worker, asked: RefCell::new(HashMap::new()) })
    }

    fn ask(&self, sheet: &str, generation: u64) {
        if self.asked.borrow().contains_key(sheet) {
            return;
        }
        if let Some(gone) = self.worker.ask(sheet.to_string()) {
            self.asked.borrow_mut().remove(&gone);
        }
        self.asked.borrow_mut().insert(sheet.to_string(), generation);
    }
}

/// A page picture to draw on the painter's thread: the ink (already thinned to the picture's
/// size) and what it is for.
struct PaintJob {
    sheet: String,
    generation: u64,
    px: (u32, u32),
    area: (f32, f32),
    ink: Vec<(Vec<ink::InkPoint>, ink::Brush)>,
}

/// A drawn picture: (sheet, generation, pixels, picture).
type Painted = (String, u64, (u32, u32), Option<iced::advanced::image::Handle>);

/// Page pictures drawn on a thread of their own (a big one takes longer than a frame).
struct Painter {
    worker: Worker<PaintJob, Painted>,
    /// Asked and not back yet: (sheet, pixels, generation).
    asked: RefCell<HashSet<(String, (u32, u32), u64)>>,
}

/// At most this many pictures wait to be drawn.
const PAINT_QUEUE: usize = 48;

impl Painter {
    fn new() -> Option<Painter> {
        let worker = Worker::new("n0te-pictures", PAINT_QUEUE, |j: PaintJob| {
            let handle = crate::inkpic::ink_picture(j.ink.iter().map(|(p, b)| (p.as_slice(), b)), j.area.0, j.area.1, j.px.0, j.px.1);
            (j.sheet, j.generation, j.px, handle)
        })?;
        Some(Painter { worker, asked: RefCell::new(HashSet::new()) })
    }
}

/// Reads a sheet's content: from the sheet given (open here already) or else from the library;
/// strokes unchanged since the content given are taken from there ([`SheetContent::read`]).
pub type Loader = Box<dyn Fn(&str, Option<&n0te_core::sheet::Sheet>, Option<&SheetContent>) -> SheetContent>;

thread_local! {
    /// Image handles per file (iced decodes and caches by handle).
    static IMAGES: RefCell<HashMap<std::path::PathBuf, iced::advanced::image::Handle>> = RefCell::new(HashMap::new());
    /// pkg2 V: "Mit Video abspielen": the video and its time now (strokes written later wait).
    static REPLAY: RefCell<Option<(String, f64)>> = const { RefCell::new(None) };
}

/// What the cells were sorted for: the content's generation, the erasing on the page, how many
/// strokes "Mit Video abspielen" leaves out.
type CellSig = (u64, Option<(usize, usize, usize)>, usize);

/// pkg2 V: strokes written after video `video`'s time `t` are left out of the pages (None: all
/// show). Set by the player while "Mit Video abspielen" is on.
pub fn set_replay(at: Option<(String, f64)>) {
    REPLAY.with(|r| *r.borrow_mut() = at);
}

/// The strokes of `content` the replay leaves out now.
fn replay_hidden(content: &SheetContent) -> std::collections::HashSet<&str> {
    REPLAY.with(|r| match &*r.borrow() {
        Some((video, t)) if !content.times.is_empty() => content.times.iter().filter(|(_, (v, st))| v == video && st > t).map(|(id, _)| id.as_str()).collect(),
        _ => std::collections::HashSet::new(),
    })
}

/// The image of the file at `path` (read once; None while the file isn't there).
fn image_handle(path: &std::path::Path) -> Option<iced::advanced::image::Handle> {
    IMAGES.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(h) = m.get(path) {
            return Some(h.clone());
        }
        let h = iced::advanced::image::Handle::from_bytes(std::fs::read(path).ok()?);
        m.insert(path.to_path_buf(), h.clone());
        Some(h)
    })
}

/// What stands where a picture will be (not read yet, or its file hasn't come from the other
/// device): a quiet tint, which every renderer has at once. (Not one pixel stretched: the
/// software renderer puts a picture where its own whole pixels lie, up to one of them off.)
fn waiting_picture() -> iced::advanced::image::Handle {
    const SIDE: u32 = 128;
    thread_local!(static ONE: iced::advanced::image::Handle = {
        let c = theme::alpha(theme::PAPER_MUTED, 0.16).into_rgba8();
        iced::advanced::image::Handle::from_rgba(SIDE, SIDE, c.repeat((SIDE * SIDE) as usize))
    });
    ONE.with(Clone::clone)
}

/// A background tile: (view, level of detail, column, row, the paper's extent it was cut to).
type TileKey = (Slot, u32, i32, i32, u64);

/// A page's small picture (see [`Page::picture`]).
struct Pic {
    /// Its size in pixels.
    px: (u32, u32),
    /// The page's content it shows ([`Page::generation`]).
    generation: u64,
    /// None: nothing to draw.
    handle: Option<iced::advanced::image::Handle>,
}

/// One cell of a page's ink: which strokes, their box, and its meshes as built so far.
struct Chunk {
    /// Of its strokes as drawn (ids, boxes, brushes, ends; erased or cut ones counted).
    fp: u64,
    /// Around its strokes (page-local).
    bounds: Rect,
    /// Indices into the content's strokes.
    strokes: Vec<usize>,
    /// The strokes its `meshes` show (the content's own; any others of `strokes` are `tail`).
    members: Vec<Rc<Stroke>>,
    /// Its meshes were built while someone erased (strokes hidden or cut).
    erased: bool,
    /// (view, sample step, clip, mesh).
    meshes: Vec<(Slot, u8, Rectangle, mesh::Cache)>,
    /// Strokes added since its meshes were built (indices into the content's strokes): drawn
    /// over them from meshes of their own, so a stroke just written costs only its own mesh
    /// instead of its whole cell's again (a dense cell took longer than a frame).
    tail: Vec<usize>,
    /// The tail's meshes, like `meshes`.
    tail_meshes: Vec<(Slot, u8, Rectangle, mesh::Cache)>,
    /// The software renderer (no meshes): all its strokes as filled paths, with what they were
    /// built from (how many strokes, the erasing on them).
    soft: Option<((usize, u64), canvas::Cache)>,
    last_frame: u64,
}

/// At most this many strokes go into a cell's tail; more, and the cell is built anew.
const TAIL_MAX: usize = 64;

impl Chunk {
    fn new(fp: u64, bounds: Rect, strokes: Vec<usize>) -> Chunk {
        Chunk { fp, bounds, strokes, members: Vec::new(), erased: false, meshes: Vec::new(), tail: Vec::new(), tail_meshes: Vec::new(), soft: None, last_frame: 0 }
    }

    /// Builds its mesh for `slot` at sample step `level` (the one it had for `slot` goes). With
    /// a tail, the tail is taken in: every mesh is built anew, of all its strokes.
    fn build(&mut self, strokes: &[Rc<Stroke>], erasing: Option<&Erasing>, slot: Slot, level: u8, clip: Rectangle) -> mesh::Cache {
        if !self.tail.is_empty() {
            self.tail.clear();
            self.tail_meshes.clear();
            self.meshes.clear();
        }
        let cache = mesh::Cache::new(Arc::from(chunk_meshes(strokes, &self.strokes, erasing, level as usize, clip)));
        uploaded(&cache);
        self.members = self.strokes.iter().map(|&i| strokes[i].clone()).collect();
        self.erased = erasing.is_some();
        self.meshes.retain(|m| m.0 != slot);
        self.meshes.push((slot, level, clip, cache.clone()));
        cache
    }

    /// Builds the tail's mesh for `slot` at `level`, like [`Chunk::build`].
    fn build_tail(&mut self, strokes: &[Rc<Stroke>], slot: Slot, level: u8, clip: Rectangle) -> mesh::Cache {
        let cache = mesh::Cache::new(Arc::from(chunk_meshes(strokes, &self.tail, None, level as usize, clip)));
        uploaded(&cache);
        self.tail_meshes.retain(|m| m.0 != slot);
        self.tail_meshes.push((slot, level, clip, cache.clone()));
        cache
    }

    /// The cell as it is after its strokes changed to `strokes` (fingerprint `fp`): when the only
    /// change is strokes added (few, nobody erasing), its meshes stay and the new strokes become
    /// its tail; else nothing built is kept.
    fn grown(self, fp: u64, bounds: Rect, strokes: Vec<usize>, content: &[Rc<Stroke>], erasing: bool) -> Chunk {
        if erasing || self.erased || self.meshes.is_empty() || strokes.len() <= self.members.len() || strokes.len() - self.members.len() > TAIL_MAX {
            return Chunk::new(fp, bounds, strokes);
        }
        let had: HashSet<*const Stroke> = self.members.iter().map(Rc::as_ptr).collect();
        let tail: Vec<usize> = strokes.iter().copied().filter(|&i| !had.contains(&Rc::as_ptr(&content[i]))).collect();
        if strokes.len() - tail.len() != self.members.len() {
            // Some of what its meshes show changed or went.
            return Chunk::new(fp, bounds, strokes);
        }
        Chunk { fp, bounds, strokes, tail, tail_meshes: Vec::new(), soft: None, ..self }
    }
}

/// What a cell's meshes are clipped to: the page, or (a board on its own) the cell's ink.
fn chunk_clip(page: Option<Rectangle>, chunk: &Chunk) -> Rectangle {
    page.unwrap_or_else(|| {
        let b = chunk.bounds.inflate(4.0);
        Rectangle::new(Point::new(b.x0, b.y0), Size::new(b.width(), b.height()))
    })
}

/// A page's ink sorted into cells.
#[derive(Default)]
struct Cells {
    /// What they were sorted from: the content's generation and how far an erasing on it got.
    sig: Option<CellSig>,
    map: HashMap<(i32, i32), Chunk>,
}

static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_generation() -> u64 {
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub struct Page {
    pub placed: Placed,
    content: RefCell<Option<Rc<SheetContent>>>,
    /// Changes whenever the content is dropped or replaced (the cells sort it again).
    generation: Cell<u64>,
    /// Pattern tiles with the frame they were last drawn in.
    tiles: RefCell<HashMap<TileKey, (canvas::Cache, u64)>>,
    /// Dotted paper's tiles as meshes (GPU renderer), likewise.
    dot_tiles: RefCell<HashMap<TileKey, (Option<mesh::Cache>, u64)>>,
    cells: RefCell<Cells>,
    /// Per view: the plots the mesh shows, and the mesh: kept while the sheet's plots stay the
    /// same (a reload for a new stroke doesn't rebuild it).
    plots: RefCell<Vec<(Slot, Vec<Plot>, Option<mesh::Cache>)>>,
    /// The coarse ink mesh of the page's small picture (outline): built when first shown,
    /// dropped whenever the sheet changes (with its content).
    pics: RefCell<Vec<Pic>>,
    last_frame: Cell<u64>,
    /// Shared with the pages: which are read in the background even while they show.
    gate: Option<Rc<Gate>>,
    /// Whether the gate found this one big (asked once).
    big: Cell<Option<bool>>,
}

/// Which pages are read on the reader's thread even while they show: big ones (reading one at
/// once held up a frame for a good part of a second). Until it is there such a page is paper.
struct Gate {
    big: Box<dyn Fn(&str) -> bool>,
    /// Big pages needed and not read yet (the pages ask the reader for them).
    wanted: RefCell<HashSet<String>>,
}

impl Page {
    fn new(placed: Placed) -> Self {
        Page {
            placed,
            gate: None,
            big: Cell::new(None),
            content: RefCell::new(None),
            generation: Cell::new(next_generation()),
            tiles: RefCell::new(HashMap::new()),
            dot_tiles: RefCell::new(HashMap::new()),
            cells: RefCell::new(Cells::default()),
            plots: RefCell::new(Vec::new()),
            pics: RefCell::new(Vec::new()),
            last_frame: Cell::new(0),
        }
    }

    /// The picture `px` pixels big to show: the page's as it is now, else the last one made of
    /// it (that size, else any; while a new one is drawn), else none.
    fn picture_shown(&self, px: (u32, u32)) -> Option<iced::advanced::image::Handle> {
        let generation = self.generation.get();
        let pics = self.pics.borrow();
        pics.iter().find(|p| p.px == px && p.generation == generation).or_else(|| pics.iter().rev().find(|p| p.px == px)).or(pics.last()).and_then(|p| p.handle.clone())
    }

    /// Keeps a picture drawn of the page as it was at `generation` (unless it changed since).
    fn store_picture(&self, px: (u32, u32), generation: u64, handle: Option<iced::advanced::image::Handle>) {
        if generation != self.generation.get() {
            return;
        }
        let mut pics = self.pics.borrow_mut();
        // One picture per size (the outline's rows, its pictures, the split's strip).
        pics.retain(|p| p.px != px);
        if pics.len() >= 3 {
            pics.remove(0);
        }
        pics.push(Pic { px, generation, handle });
    }

    /// Coordinate systems and ink of the page (read now if need be) for a picture where `tol`
    /// page points are as good as nothing: copies, thinned to that.
    fn picture_ink(&self, load: &Loader, tol: f32) -> Vec<(Vec<ink::InkPoint>, ink::Brush)> {
        let content = self.content(load);
        let mut buf = Vec::new();
        let plots = content.plots.iter().flat_map(n0te_core::plot::render_turned);
        let mut out: Vec<(Vec<ink::InkPoint>, ink::Brush)> = plots.map(|(b, p)| (decimate(&p, tol, &mut buf).to_vec(), b)).collect();
        out.extend(content.strokes.iter().map(|s| (decimate(&s.points, tol, &mut buf).to_vec(), s.brush)));
        out
    }

    /// Whether the picture `px` pixels big still has to be made (or made again).
    fn picture_pending(&self, px: (u32, u32)) -> bool {
        let generation = self.generation.get();
        !self.pics.borrow().iter().any(|p| p.px == px && p.generation == generation)
    }

    pub fn rect(&self) -> Rect {
        self.placed.rect
    }

    fn size(&self) -> (f32, f32) {
        (self.placed.rect.width(), self.placed.rect.height())
    }

    fn is_cached(&self) -> bool {
        !self.tiles.borrow().is_empty() || !self.dot_tiles.borrow().is_empty() || self.cells.borrow().map.values().any(|c| !c.meshes.is_empty())
    }

    fn evict(&self) {
        self.tiles.borrow_mut().clear();
        self.dot_tiles.borrow_mut().clear();
        for c in self.cells.borrow_mut().map.values_mut() {
            c.meshes.clear();
            c.tail_meshes.clear();
            c.soft = None;
        }
        self.plots.borrow_mut().clear();
    }

    fn content(&self, load: &Loader) -> Rc<SheetContent> {
        if let Some(c) = self.content.borrow().as_ref() {
            return c.clone();
        }
        if self.waits() {
            // Read on the reader's thread: nothing (paper) until it is there.
            if let Some(g) = &self.gate {
                g.wanted.borrow_mut().insert(self.placed.sheet_id.clone());
            }
            return Rc::new(SheetContent::default());
        }
        let c = Rc::new(load(&self.placed.sheet_id, None, None));
        *self.content.borrow_mut() = Some(c.clone());
        c
    }

    /// Whether this page, not read yet, is read in the background rather than at once (big).
    fn waits(&self) -> bool {
        let Some(g) = &self.gate else { return false };
        if self.content.borrow().is_some() {
            return false;
        }
        match self.big.get() {
            Some(b) => b,
            None => {
                let b = (g.big)(&self.placed.sheet_id);
                self.big.set(Some(b));
                b
            }
        }
    }

    /// Drops the content (read again when next needed).
    fn forget(&self) {
        *self.content.borrow_mut() = None;
        // The pictures stay until new ones are made (no blinking while a page is written on).
        self.generation.set(next_generation());
    }

    /// The paper's pattern over the part `view` (page-local) of a page `extent` big (None: a
    /// board shown on its own, paper everywhere), drawn at `at` (the page's top-left on screen):
    /// the tiles in view at the zoom's level of detail, each built once.
    #[allow(clippy::too_many_arguments)]
    fn draw_pattern(&self, r: &mut iced::Renderer, at: Point, cam: &Camera, slot: Slot, view: Rect, extent: Option<(f32, f32)>, frame_no: u64) {
        let spec = &self.placed.spec;
        let board = self.placed.is_board();
        let bg = if board { Background::Dots } else { spec.background };
        if !board && (spec.pdf.is_some() || matches!(bg, Background::Blank | Background::Text)) {
            return;
        }
        let step = if board && spec.spacing < 4.0 { 24.0 } else { spec.spacing.max(4.0) };
        let lod = lod_for(cam.zoom);
        let span = TILE_PX / lod;
        let ext_key = extent.map_or(0, |(w, h)| (w.to_bits() as u64) << 32 | h.to_bits() as u64);
        // Dots on the GPU: small octagons built straight into a mesh. As circles through the
        // canvas' tessellator a tile of them took a tenth of a second and more, each time a
        // dotted page showed at a new zoom.
        if bg == Background::Dots && matches!(r, iced::Renderer::Primary(_)) {
            let mut tiles = self.dot_tiles.borrow_mut();
            for (ix, iy) in tiles_in(view, extent, span) {
                let key = (slot, lod.to_bits(), ix, iy, ext_key);
                let tile = tile_rect(ix, iy, span, extent);
                let entry = tiles.entry(key).or_insert_with(|| (dots_mesh(extent, tile, step, lod).map(|m| mesh::Cache::new(Arc::from(vec![m]))), frame_no));
                entry.1 = frame_no;
                let Some(cache) = entry.0.clone() else { continue };
                let pos = Point::new(at.x + tile.x0 * cam.zoom, at.y + tile.y0 * cam.zoom);
                r.with_translation(Vector::new(pos.x, pos.y), |r| {
                    r.with_transformation(Transformation::scale(cam.zoom), |r| r.draw_mesh_cache(cache));
                });
            }
            if tiles.len() > MAX_TILES {
                let mut ages: Vec<(u64, TileKey)> = tiles.iter().map(|(k, v)| (v.1, *k)).collect();
                ages.sort_by_key(|a| a.0);
                for (_, k) in ages.into_iter().take(tiles.len() - MAX_TILES) {
                    tiles.remove(&k);
                }
            }
            return;
        }
        let mut tiles = self.tiles.borrow_mut();
        for (ix, iy) in tiles_in(view, extent, span) {
            let key = (slot, lod.to_bits(), ix, iy, ext_key);
            let tile = tile_rect(ix, iy, span, extent);
            let entry = tiles.entry(key).or_insert_with(|| (canvas::Cache::new(), frame_no));
            entry.1 = frame_no;
            let geometry = entry.0.draw(r, Size::new(tile.width() * lod, tile.height() * lod), |frame| {
                frame.scale(lod);
                frame.translate(Vector::new(-tile.x0, -tile.y0));
                draw_pattern(frame, bg, extent, tile, step, lod);
            });
            let pos = Point::new(at.x + tile.x0 * cam.zoom, at.y + tile.y0 * cam.zoom);
            r.with_translation(Vector::new(pos.x, pos.y), |r| {
                r.with_transformation(Transformation::scale(cam.zoom / lod), |r| r.draw_geometry(geometry));
            });
        }
        if tiles.len() > MAX_TILES {
            let mut ages: Vec<(u64, TileKey)> = tiles.iter().map(|(k, v)| (v.1, *k)).collect();
            ages.sort_by_key(|a| a.0);
            for (_, k) in ages.into_iter().take(tiles.len() - MAX_TILES) {
                tiles.remove(&k);
            }
        }
    }

    /// Sorts the strokes into cells (again, once they or the erasing on them changed); a cell
    /// whose strokes look the same keeps its meshes.
    fn sort_cells(&self, content: &SheetContent, erasing: Option<&Erasing>) {
        // pkg2 V: "Mit Video abspielen" leaves out what was written after the video's time.
        let later = replay_hidden(content);
        let sig = (self.generation.get(), erasing.map(|e| (e.hidden.len(), e.cut.len(), e.dabs.len())), later.len());
        let mut cells = self.cells.borrow_mut();
        if cells.sig == Some(sig) {
            return;
        }
        cells.sig = Some(sig);
        let mut fresh: HashMap<(i32, i32), (Vec<usize>, std::collections::hash_map::DefaultHasher, Rect)> = HashMap::new();
        for (i, s) in content.strokes.iter().enumerate() {
            if later.contains(s.id.as_str()) {
                continue;
            }
            let cut = match erasing {
                Some(e) if e.hidden.contains(&s.id) => continue,
                Some(e) if e.cut.contains(&s.id) => Some(e.dabs.iter().filter(|d| touches(&s.bounds, &[d.0, d.1, d.2], s.brush.width)).count()),
                _ => None,
            };
            let e = fresh.entry(cell_of(&s.bounds)).or_insert_with(|| (Vec::new(), Default::default(), Rect::EMPTY));
            e.0.push(i);
            stroke_fp(s, cut, &mut e.1);
            e.2 = e.2.union(&s.bounds);
        }
        let old = std::mem::take(&mut cells.map);
        let mut old = old;
        for (cell, (strokes, h, bounds)) in fresh {
            use std::hash::Hasher;
            let fp = h.finish();
            let chunk = match old.remove(&cell) {
                Some(c) if c.fp == fp => Chunk { strokes, bounds, ..c },
                Some(c) => c.grown(fp, bounds, strokes, &content.strokes, erasing.is_some()),
                None => Chunk::new(fp, bounds, strokes),
            };
            cells.map.insert(cell, chunk);
        }
    }

    /// Builds the meshes of the cells in `view` (page-local) that the zoom's level lacks, until
    /// `deadline`; whether all are there (the page view does this before it draws a frame, so a
    /// zoom past a level builds a little per frame and draws the cells it hasn't got to yet as
    /// they were).
    #[allow(clippy::too_many_arguments)]
    fn prepare_ink(&self, cam: &Camera, slot: Slot, view: Rect, load: &Loader, erasing: Option<&Erasing>, clip: Option<Rectangle>, deadline: std::time::Instant) -> bool {
        let content = self.content(load);
        self.sort_cells(&content, erasing);
        let level = mesh_step(cam.zoom) as u8;
        let mut cells = self.cells.borrow_mut();
        for chunk in cells.map.values_mut().filter(|c| c.bounds.intersects(&view)) {
            let clip = chunk_clip(clip, chunk);
            if chunk.meshes.iter().any(|m| m.0 == slot && m.1 == level && m.2 == clip) {
                if !chunk.tail.is_empty() && !chunk.tail_meshes.iter().any(|m| m.0 == slot && m.1 == level && m.2 == clip) {
                    chunk.build_tail(&content.strokes, slot, level, clip);
                }
                continue;
            }
            if std::time::Instant::now() >= deadline || !upload_room() {
                return false;
            }
            chunk.build(&content.strokes, erasing, slot, level, clip);
        }
        true
    }

    /// Draws the ink in `view` (page-local) at `at`: the cells in view, each mesh built when
    /// first needed (one at another level stands in while [`Page::prepare_ink`] gets to it).
    /// `clip`: the page (None: a board on its own, unclipped). Past `deadline` or the frame's
    /// [`UPLOAD_BUDGET`] a cell without any mesh is left out (the view's next frames build it: a
    /// huge page shown at once comes in over a few frames instead of holding up one for longer
    /// than a third of a second).
    #[allow(clippy::too_many_arguments)]
    fn draw_ink(&self, r: &mut iced::Renderer, at: Point, cam: &Camera, slot: Slot, view: Rect, load: &Loader, erasing: Option<&Erasing>, clip: Option<Rectangle>, frame_no: u64, deadline: std::time::Instant) {
        let content = self.content(load);
        self.sort_cells(&content, erasing);
        let level = mesh_step(cam.zoom) as u8;
        let mut cells = self.cells.borrow_mut();
        let mut seen: Vec<(&(i32, i32), &mut Chunk)> = cells.map.iter_mut().filter(|(_, c)| c.bounds.intersects(&view)).collect();
        seen.sort_by_key(|(k, _)| **k);
        // The software renderer draws no meshes: filled paths there (it is the fallback where
        // there is no usable GPU; without this the ink did not show at all).
        let soft = matches!(r, iced::Renderer::Secondary(_));
        for (_, chunk) in seen {
            chunk.last_frame = frame_no;
            let clip = chunk_clip(clip, chunk);
            if soft {
                let key = (chunk.strokes.len(), erasing.map_or(0, |e| 1 + ((e.hidden.len() as u64) << 40 | (e.cut.len() as u64) << 20 | e.dabs.len() as u64)));
                if chunk.soft.as_ref().is_none_or(|(k, _)| *k != key) {
                    chunk.soft = Some((key, canvas::Cache::new()));
                }
                let Some((_, cache)) = &chunk.soft else { continue };
                let which = chunk.strokes.clone();
                let geometry = cache.draw(r, clip.size(), |frame| {
                    frame.translate(Vector::new(-clip.x, -clip.y));
                    let (whole, runs) = drawn_strokes(&content.strokes, &which, erasing);
                    fill_ink(frame, whole.iter().map(|s| (s.points.as_slice(), &s.brush)).chain(runs.iter().map(|(p, b)| (p.as_slice(), b))));
                });
                r.with_translation(Vector::new(at.x + clip.x * cam.zoom, at.y + clip.y * cam.zoom), |r| {
                    r.with_transformation(Transformation::scale(cam.zoom), |r| r.draw_geometry(geometry));
                });
                continue;
            }
            let cache = match chunk.meshes.iter().find(|m| m.0 == slot && m.2 == clip) {
                Some(m) => m.3.clone(),
                None if std::time::Instant::now() < deadline && upload_room() => chunk.build(&content.strokes, erasing, slot, level, clip),
                None => continue,
            };
            // Strokes added since: over it, from their own mesh.
            let tail = (!chunk.tail.is_empty()).then(|| match chunk.tail_meshes.iter().find(|m| m.0 == slot && m.2 == clip) {
                Some(m) => m.3.clone(),
                None => chunk.build_tail(&content.strokes, slot, level, clip),
            });
            r.with_translation(Vector::new(at.x, at.y), |r| {
                r.with_transformation(Transformation::scale(cam.zoom), |r| {
                    r.draw_mesh_cache(cache);
                    if let Some(tail) = tail {
                        r.draw_mesh_cache(tail);
                    }
                });
            });
        }
    }

    /// The page's coordinate systems as one mesh in page units (None: it has none), built when
    /// they change.
    fn plot_mesh(&self, load: &Loader, slot: Slot) -> Option<mesh::Cache> {
        let content = self.content(load);
        let mut all = self.plots.borrow_mut();
        if let Some((_, plots, cache)) = all.iter().find(|p| p.0 == slot)
            && *plots == content.plots
        {
            return cache.clone();
        }
        let (w, h) = self.size();
        let cache = crate::plots::meshes(&content.plots, Rectangle::new(Point::ORIGIN, Size::new(w, h))).map(|m| mesh::Cache::new(Arc::from(m)));
        all.retain(|p| p.0 != slot);
        all.push((slot, content.plots.clone(), cache.clone()));
        cache
    }

    /// The topmost plot at a sheet point (a few points around its box count).
    fn plot_at(&self, load: &Loader, x: f32, y: f32) -> Option<String> {
        self.content(load).plots.iter().rev().find(|p| p.turned().contains(x, y, 4.0)).map(|p| p.id.clone())
    }
}

/// One stretch of a PDF page's background to draw (a band of [`SheetSpec::bands`]): the tiles of
/// the PDF page at its own size, `width` × [`SheetSpec::base_height`], drawn `shift` points
/// further down the page and clipped to `dst`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfPart {
    /// The whole stretch, in points on the PDF page (requested at thumbnail scale).
    pub src: Rect,
    /// Its part in view, in points on the PDF page (requested sharp); `None` if out of view.
    pub visible: Option<Rect>,
    /// Where it lies on the page (page points).
    pub dst: Rect,
    /// Page y minus PDF y.
    pub shift: f32,
}

/// The stretches of a PDF page's background to draw while `visible` (page points) is in view:
/// a page without gaps is one stretch, the whole page, as always; a page with space inserted
/// one per band that lies in view.
pub fn pdf_parts(spec: &SheetSpec, visible: Rect) -> Vec<PdfPart> {
    let w = spec.width;
    if spec.gaps.is_empty() {
        let whole = Rect::new(0.0, 0.0, w, spec.height);
        return vec![PdfPart { src: whole, visible: (!visible.is_empty()).then_some(visible), dst: whole, shift: 0.0 }];
    }
    spec.bands()
        .into_iter()
        .filter(|b| b.len > 0.0)
        .filter_map(|b| {
            let dst = Rect { x0: 0.0, y0: b.dst, x1: w, y1: b.dst + b.len };
            let seen = Rect { x0: visible.x0.max(0.0), y0: visible.y0.max(dst.y0), x1: visible.x1.min(w), y1: visible.y1.min(dst.y1) };
            if visible.is_empty() || seen.x0 >= seen.x1 || seen.y0 >= seen.y1 {
                return None;
            }
            let shift = b.dst - b.src;
            let src = Rect { x0: 0.0, y0: b.src, x1: w, y1: b.src + b.len };
            Some(PdfPart { src, visible: Some(Rect { y0: seen.y0 - shift, y1: seen.y1 - shift, ..seen }), dst, shift })
        })
        .collect()
}

/// Whether `strokes` holds the finished live stroke `l` (same colour, about the same place and
/// size; a recognised shape keeps its extent, so it matches too).
pub fn stored_has<'a>(strokes: impl IntoIterator<Item = &'a Stroke>, l: &LiveInk) -> bool {
    let Some(first) = l.points.first() else { return true };
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for q in &l.points {
        x0 = x0.min(q.x);
        y0 = y0.min(q.y);
        x1 = x1.max(q.x);
        y1 = y1.max(q.y);
    }
    let tol = 2.0 + l.brush.width * 2.0 + 0.2 * (x1 - x0).max(y1 - y0);
    strokes.into_iter().any(|s| {
        let b = s.bounds;
        s.brush.color == l.brush.color && (b.x0 - x0).abs() <= tol && (b.y0 - y0).abs() <= tol && (b.x1 - x1).abs() <= tol && (b.y1 - y1).abs() <= tol
    })
}

/// What someone erasing elsewhere has done to a sheet so far (until the stored result is in).
#[derive(Debug)]
pub struct Erasing {
    /// Whole strokes hidden by the stroke eraser.
    pub hidden: HashSet<String>,
    /// Strokes under the area eraser (cut by `dabs`).
    pub cut: HashSet<String>,
    pub dabs: Vec<(f32, f32, f32)>,
    pub at: std::time::Instant,
}

impl Default for Erasing {
    fn default() -> Self {
        Erasing { hidden: HashSet::new(), cut: HashSet::new(), dabs: Vec::new(), at: std::time::Instant::now() }
    }
}

impl Erasing {
    /// The strokes as they look with the erasing applied.
    pub fn apply(&self, strokes: &[Stroke]) -> Vec<Stroke> {
        let mut out = Vec::with_capacity(strokes.len());
        for s in strokes {
            if self.hidden.contains(&s.id) {
                continue;
            }
            if self.cut.contains(&s.id)
                && let Some(runs) = n0te_core::sheet::cut_stroke(&s.points, s.brush.width, &self.dabs)
            {
                for (i, run) in runs.into_iter().enumerate() {
                    out.push(Stroke { id: format!("{}#{i}", s.id), brush: s.brush, bounds: n0te_core::sheet::bounds_of(&run, s.brush.width), points: run });
                }
                continue;
            }
            out.push(s.clone());
        }
        out
    }

    /// The stored sheet has none of the strokes this hid or cut any more: it's done.
    fn settled(&self, strokes: &[Rc<Stroke>]) -> bool {
        !strokes.iter().any(|s| self.hidden.contains(&s.id) || self.cut.contains(&s.id))
    }
}

/// Whether an eraser dab (x, y, r) can reach into a stroke's bounds.
fn touches(b: &Rect, d: &[f32; 3], width: f32) -> bool {
    let m = d[2] + width;
    d[0] >= b.x0 - m && d[0] <= b.x1 + m && d[1] >= b.y0 - m && d[1] <= b.y1 + m
}

/// Every how many samples the ink meshes keep at a zoom (zoomed out, full resolution only
/// costs); also the level a cell's mesh is built for.
pub fn mesh_step(zoom: f32) -> usize {
    match zoom {
        z if z >= 0.6 => 1,
        z if z >= 0.3 => 2,
        _ => 4,
    }
}

/// Every `step`-th sample (and the last); all of them for `step` 1.
fn thin<'a>(points: &'a [ink::InkPoint], step: usize, buf: &'a mut Vec<ink::InkPoint>) -> &'a [ink::InkPoint] {
    if step > 1 && points.len() > 2 * step {
        buf.clear();
        buf.extend(points.iter().step_by(step).copied());
        if (points.len() - 1) % step != 0 {
            buf.push(*points.last().expect("non-empty"));
        }
        buf
    } else {
        points
    }
}

/// The samples at least `tol` apart (the first and the last always stay); all of them for
/// `tol` 0.
pub fn decimate<'a>(points: &'a [ink::InkPoint], tol: f32, buf: &'a mut Vec<ink::InkPoint>) -> &'a [ink::InkPoint] {
    if tol <= 0.0 || points.len() <= 2 {
        return points;
    }
    buf.clear();
    let mut last = points[0];
    buf.push(last);
    for p in &points[1..points.len() - 1] {
        if (p.x - last.x).hypot(p.y - last.y) >= tol {
            buf.push(*p);
            last = *p;
        }
    }
    buf.push(points[points.len() - 1]);
    buf
}

/// The cell a stroke goes into: where the middle of its box lies.
pub fn cell_of(b: &Rect) -> (i32, i32) {
    (((b.x0 + b.x1) * 0.5 / CELL).floor() as i32, ((b.y0 + b.y1) * 0.5 / CELL).floor() as i32)
}

/// Adds what a stroke looks like to a cell's fingerprint (`cut`: how many eraser dabs cut it).
fn stroke_fp(s: &Stroke, cut: Option<usize>, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    s.id.hash(h);
    s.points.len().hash(h);
    for v in [s.brush.width, s.brush.thinning, s.bounds.x0, s.bounds.y0, s.bounds.x1, s.bounds.y1] {
        v.to_bits().hash(h);
    }
    (s.brush.color, s.brush.kind, cut).hash(h);
    for p in [s.points.first(), s.points.last()].into_iter().flatten() {
        (p.x.to_bits(), p.y.to_bits(), p.pressure.to_bits()).hash(h);
    }
}

/// The meshes of the strokes `which` (indices into `strokes`), with what an erasing hides or
/// cuts left out.
fn chunk_meshes(strokes: &[Rc<Stroke>], which: &[usize], erasing: Option<&Erasing>, step: usize, clip: Rectangle) -> Vec<Mesh> {
    let (whole, runs) = drawn_strokes(strokes, which, erasing);
    ink_meshes_of(whole.iter().map(|s| (s.points.as_slice(), &s.brush)).chain(runs.iter().map(|(p, b)| (p.as_slice(), b))), step, clip)
}

/// The strokes `which` (indices into `strokes`) as they show: whole ones, and the pieces left
/// of those an erasing cuts (the ones it hides left out).
fn drawn_strokes<'a>(strokes: &'a [Rc<Stroke>], which: &[usize], erasing: Option<&Erasing>) -> (Vec<&'a Stroke>, Vec<(Vec<ink::InkPoint>, ink::Brush)>) {
    let mut runs: Vec<(Vec<ink::InkPoint>, ink::Brush)> = Vec::new();
    let mut whole: Vec<&Stroke> = Vec::with_capacity(which.len());
    for &i in which {
        let s = &*strokes[i];
        match erasing {
            Some(e) if e.hidden.contains(&s.id) => {}
            Some(e) if e.cut.contains(&s.id) => match n0te_core::sheet::cut_stroke(&s.points, s.brush.width, &e.dabs) {
                Some(cut) => runs.extend(cut.into_iter().map(|r| (r, s.brush))),
                None => whole.push(s),
            },
            _ => whole.push(s),
        }
    }
    (whole, runs)
}

/// Ink as filled outlines into a canvas frame (page units): for the software renderer, which
/// draws no meshes. Pencils are three translucent bands, like their meshes.
fn fill_ink<'a>(frame: &mut canvas::Frame, strokes: impl IntoIterator<Item = (&'a [ink::InkPoint], &'a ink::Brush)>) {
    let fill = |frame: &mut canvas::Frame, poly: &[f32], c: Color| {
        if poly.len() < 6 {
            return;
        }
        let path = Path::new(|b| {
            b.move_to(Point::new(poly[0], poly[1]));
            for p in poly[2..].chunks_exact(2) {
                b.line_to(Point::new(p[0], p[1]));
            }
            b.close();
        });
        frame.fill(&path, c);
    };
    for (points, brush) in strokes {
        let base = argb(brush.color);
        if brush.kind == KIND_PENCIL {
            fill(frame, &ink::outline(points, brush), Color { a: base.a * PENCIL_ALPHA[0], ..base });
            for (i, b) in ink::pencil_layer_brushes(brush).iter().enumerate() {
                fill(frame, &ink::outline(points, b), Color { a: base.a * PENCIL_ALPHA[i + 1], ..base });
            }
        } else {
            fill(frame, &ink::outline(points, brush), base);
        }
    }
}

/// The background tiles (column, row) `span` page points big that `view` (page-local) touches
/// on paper `extent` big (None: endless, a board on its own).
pub fn tiles_in(view: Rect, extent: Option<(f32, f32)>, span: f32) -> Vec<(i32, i32)> {
    let (mut v, mut out) = (view, Vec::new());
    if let Some((w, h)) = extent {
        v = Rect { x0: v.x0.max(0.0), y0: v.y0.max(0.0), x1: v.x1.min(w), y1: v.y1.min(h) };
    }
    if !(v.x0 < v.x1 && v.y0 < v.y1) || span <= 0.0 {
        return out;
    }
    let (c0, c1) = ((v.x0 / span).floor() as i32, ((v.x1 / span).ceil() as i32 - 1).max((v.x0 / span).floor() as i32));
    let (r0, r1) = ((v.y0 / span).floor() as i32, ((v.y1 / span).ceil() as i32 - 1).max((v.y0 / span).floor() as i32));
    // Far too many (a broken camera): draw none rather than hang.
    if (c1 - c0 + 1) as i64 * (r1 - r0 + 1) as i64 > 4096 {
        return out;
    }
    for r in r0..=r1 {
        for c in c0..=c1 {
            out.push((c, r));
        }
    }
    out
}

/// A tile's rectangle (page-local), cut to the paper's extent.
pub fn tile_rect(ix: i32, iy: i32, span: f32, extent: Option<(f32, f32)>) -> Rect {
    let r = Rect { x0: ix as f32 * span, y0: iy as f32 * span, x1: (ix + 1) as f32 * span, y1: (iy + 1) as f32 * span };
    match extent {
        Some((w, h)) => Rect { x1: r.x1.min(w), y1: r.y1.min(h), ..r },
        None => r,
    }
}

/// All strokes of a page as solid meshes (page units, colour per vertex). Pencils are three
/// translucent bands like on the tablet (without the grain). `step`: every how many samples.
pub fn ink_meshes(strokes: &[Stroke], step: usize, clip: Rectangle) -> Vec<Mesh> {
    ink_meshes_of(strokes.iter().map(|s| (s.points.as_slice(), &s.brush)), step, clip)
}

/// Like [`ink_meshes`], for any ink: (points, brush) per stroke.
pub fn ink_meshes_of<'a>(strokes: impl IntoIterator<Item = (&'a [ink::InkPoint], &'a ink::Brush)>, step: usize, clip: Rectangle) -> Vec<Mesh> {
    let mut buf = Vec::new();
    let mut out = MeshBuilder::default();
    for (points, brush) in strokes {
        out.push(thin(points, step, &mut buf), brush);
    }
    out.finish(clip)
}

/// Like [`ink_meshes_of`], keeping samples at least `tol` page points apart ([`decimate`]).
pub fn ink_meshes_tol<'a>(strokes: impl IntoIterator<Item = (&'a [ink::InkPoint], &'a ink::Brush)>, tol: f32, clip: Rectangle) -> Vec<Mesh> {
    let mut buf = Vec::new();
    let mut out = MeshBuilder::default();
    for (points, brush) in strokes {
        out.push(decimate(points, tol, &mut buf), brush);
    }
    out.finish(clip)
}

/// Strokes going into one solid mesh (page units, colour per vertex).
#[derive(Default)]
struct MeshBuilder {
    xy: Vec<f32>,
    indices: Vec<u32>,
    vertices: Vec<SolidVertex2D>,
}

impl MeshBuilder {
    fn band(&mut self, points: &[ink::InkPoint], brush: &ink::Brush, color: Color) {
        let start = self.xy.len();
        ink::outline_mesh(points, brush, &mut self.xy, &mut self.indices);
        let packed = color::pack(color);
        self.vertices.extend(self.xy[start..].chunks_exact(2).map(|v| SolidVertex2D { position: [v[0], v[1]], color: packed }));
    }

    /// A highlighter stroke as one flat area: its outline filled with the non-zero rule, so
    /// where the stroke crosses itself (or bends) it is no darker; only another stroke on top
    /// darkens it (as on the tablet, which fills the outline path).
    fn flat(&mut self, points: &[ink::InkPoint], brush: &ink::Brush, color: Color) {
        use lyon_tessellation::geometry_builder::{BuffersBuilder, VertexBuffers};
        use lyon_tessellation::math::point;
        use lyon_tessellation::path::Path as LyonPath;
        use lyon_tessellation::{FillOptions, FillTessellator, FillVertex};
        let poly = ink::outline(points, brush);
        if poly.len() < 6 {
            return;
        }
        let mut b = LyonPath::builder();
        b.begin(point(poly[0], poly[1]));
        for p in poly[2..].chunks_exact(2) {
            b.line_to(point(p[0], p[1]));
        }
        b.end(true);
        let path = b.build();
        let mut out: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
        let ok = FillTessellator::new()
            .tessellate_path(&path, &FillOptions::non_zero().with_tolerance(0.05), &mut BuffersBuilder::new(&mut out, |v: FillVertex| v.position().to_array()))
            .is_ok();
        if !ok || out.indices.is_empty() {
            // Can't be flattened (degenerate outline): the strip, as before.
            self.band(points, brush, color);
            return;
        }
        let base = (self.xy.len() / 2) as u32;
        let packed = color::pack(color);
        for v in &out.vertices {
            self.xy.extend_from_slice(v);
            self.vertices.push(SolidVertex2D { position: *v, color: packed });
        }
        self.indices.extend(out.indices.iter().map(|i| base + i));
    }

    /// A stroke (pencils are three translucent bands like on the tablet, without the grain).
    fn push(&mut self, points: &[ink::InkPoint], brush: &ink::Brush) {
        let base = argb(brush.color);
        // A highlighter, and a filled area (one smooth path, its edge anti-aliased like the
        // tablet's, no rows): flat. A hatched fill is its bars.
        if brush.base_kind() == ink::KIND_MARKER || (brush.base_kind() == ink::KIND_FILL && brush.dash() == ink::DASH_SOLID) {
            self.flat(points, brush, base);
            return;
        }
        if brush.kind == KIND_PENCIL {
            self.band(points, brush, Color { a: base.a * PENCIL_ALPHA[0], ..base });
            for (i, b) in ink::pencil_layer_brushes(brush).iter().enumerate() {
                self.band(points, b, Color { a: base.a * PENCIL_ALPHA[i + 1], ..base });
            }
        } else {
            self.band(points, brush, base);
        }
    }

    fn finish(self, clip: Rectangle) -> Vec<Mesh> {
        if self.vertices.is_empty() {
            return Vec::new();
        }
        vec![Mesh::Solid { buffers: Indexed { vertices: self.vertices, indices: self.indices }, transformation: Transformation::IDENTITY, clip_bounds: clip }]
    }
}

/// The multiples of `step` from `first` (a multiple) on that lie within `lo..=hi` and at most
/// `last` (lines of a ruling inside a tile).
fn ticks(step: f32, first: f32, last: f32, lo: f32, hi: f32) -> impl Iterator<Item = f32> {
    let k0 = ((lo.max(first)) / step).ceil() as i64;
    let k1 = ((hi.min(last)) / step).floor() as i64;
    (k0..=k1).map(move |k| k as f32 * step)
}

/// A paper ruling in page units (the same spacing and margins as the tablet), the part of it
/// in `tile` (page-local) on paper `extent` big (None: endless dots, a board on its own).
fn draw_pattern(frame: &mut canvas::Frame, bg: Background, extent: Option<(f32, f32)>, tile: Rect, step: f32, lod: f32) {
    let (w, h) = extent.unwrap_or((f32::INFINITY, f32::INFINITY));
    let lw = (1.0 / lod).max(0.5);
    let line = LineStroke::default().with_color(theme::PATTERN).with_width(lw);
    // Lines across the tile (the frame cuts them at its edge): from one side to the other.
    let (x0, x1) = (tile.x0.max(0.0), tile.x1.min(w));
    let (y0, y1) = (tile.y0.max(0.0), tile.y1.min(h));
    let hline = |frame: &mut canvas::Frame, y: f32, s: &LineStroke| frame.stroke(&Path::line(Point::new(x0, y), Point::new(x1, y)), s.clone());
    match bg {
        Background::Blank | Background::Text => {}
        Background::Lines => {
            for y in ticks(step, step * 2.0, h, tile.y0 - lw, tile.y1 + lw) {
                hline(frame, y, &line);
            }
        }
        Background::Cornell => {
            let mut y = 90.0;
            while y < h - 150.0 {
                if y >= tile.y0 - lw && y <= tile.y1 + lw {
                    hline(frame, y, &line);
                }
                y += step;
            }
            let mw = (1.5 / lod).max(0.75);
            let margin = LineStroke::default().with_color(theme::alpha(theme::p().accent, 0.4)).with_width(mw);
            let (top, bottom) = (70.0f32.max(y0 - mw), (h - 150.0).min(y1 + mw));
            if 150.0 >= tile.x0 - mw && 150.0 <= tile.x1 + mw && top < bottom {
                frame.stroke(&Path::line(Point::new(150.0, top), Point::new(150.0, bottom)), margin.clone());
            }
            for y in [h - 150.0, 70.0] {
                if y >= tile.y0 - mw && y <= tile.y1 + mw {
                    hline(frame, y, &margin);
                }
            }
        }
        Background::Grid => {
            for x in ticks(step, step, w, tile.x0 - lw, tile.x1 + lw) {
                frame.stroke(&Path::line(Point::new(x, y0), Point::new(x, y1)), line.clone());
            }
            for y in ticks(step, step, h, tile.y0 - lw, tile.y1 + lw) {
                hline(frame, y, &line);
            }
        }
        Background::Dots => {
            // Zoomed out: every 2nd/4th dot, like the tablet (a board on its own, endless: at
            // least 16 px apart, as there).
            let mut s = step;
            let apart = if extent.is_some() { 8.0 } else { 16.0 };
            while s * lod < apart {
                s *= 2.0;
            }
            let r = (1.3 / lod).max(0.6);
            let (first, last) = if extent.is_some() { (0.0, (w, h)) } else { (f32::NEG_INFINITY, (w, h)) };
            let dots = Path::new(|b| {
                for y in ticks(s, first, last.1, tile.y0 - r, tile.y1 + r) {
                    for x in ticks(s, first, last.0, tile.x0 - r, tile.x1 + r) {
                        b.circle(Point::new(x, y), r);
                    }
                }
            });
            frame.fill(&dots, theme::PATTERN_DOT);
        }
    }
}

/// The dots of dotted paper in `tile` (page-local; see [`draw_pattern`]) as one mesh of small
/// octagons, in page units from the tile's corner. None: no dot there.
fn dots_mesh(extent: Option<(f32, f32)>, tile: Rect, step: f32, lod: f32) -> Option<Mesh> {
    let (w, h) = extent.unwrap_or((f32::INFINITY, f32::INFINITY));
    // The same dots as the canvas draws them (zoomed out every 2nd/4th, …).
    let mut s = step;
    let apart = if extent.is_some() { 8.0 } else { 16.0 };
    while s * lod < apart {
        s *= 2.0;
    }
    let rad = (1.3 / lod).max(0.6);
    let first = if extent.is_some() { 0.0 } else { f32::NEG_INFINITY };
    let packed = color::pack(theme::PATTERN_DOT);
    let corners: [(f32, f32); 8] = std::array::from_fn(|k| {
        let a = (k as f32 + 0.5) * std::f32::consts::FRAC_PI_4;
        (a.cos() * rad, a.sin() * rad)
    });
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for y in ticks(s, first, h, tile.y0 - rad, tile.y1 + rad) {
        for x in ticks(s, first, w, tile.x0 - rad, tile.x1 + rad) {
            let base = vertices.len() as u32;
            let (cx, cy) = (x - tile.x0, y - tile.y0);
            vertices.extend(corners.iter().map(|(dx, dy)| SolidVertex2D { position: [cx + dx, cy + dy], color: packed }));
            for k in 1..7 {
                indices.extend_from_slice(&[base, base + k, base + k + 1]);
            }
        }
    }
    if vertices.is_empty() {
        return None;
    }
    Some(Mesh::Solid { buffers: Indexed { vertices, indices }, transformation: Transformation::IDENTITY, clip_bounds: Rectangle::new(Point::ORIGIN, Size::new(tile.width(), tile.height())) })
}

pub fn argb(c: u32) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, ((c >> 24) as f32) / 255.0)
}

/// Another device's view on this notebook: the part of a sheet it shows, its laser pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteMark {
    pub sheet_id: String,
    /// Sheet points.
    pub rect: Rect,
    pub laser: Option<(f32, f32)>,
    pub name: String,
    /// The laser point's colour (0xAARRGGBB): its device's look, else red.
    pub laser_colour: u32,
}

/// Where a clicked link in a PDF page goes.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkHit {
    /// A page of the same PDF in this notebook (its sheet).
    Sheet { sheet_id: String },
    /// A web address.
    Uri(String),
}

/// Another device's (or a guest's) laser pointer, played back smoothly (core `laser`).
pub struct LaserMark {
    pub sheet_id: String,
    /// Its colour and trail at its size: the look it sent, else red (a guest's colour) and this
    /// app's trail.
    pub colour: u32,
    pub style: n0te_core::laser::Style,
    pub guest: bool,
    pub replay: n0te_core::laser::Replay,
}

impl LaserMark {
    /// `who`'s pointer (as a guest or not) with its `look`.
    pub fn new(sheet_id: &str, who: &str, guest: bool, look: &n0te_core::laser::Pointer) -> LaserMark {
        let mut m = LaserMark { sheet_id: sheet_id.to_string(), colour: 0, style: n0te_core::laser::Style::SHORT, guest, replay: Default::default() };
        m.set_look(who, look);
        m
    }

    /// Its look came (or changed).
    pub fn set_look(&mut self, who: &str, look: &n0te_core::laser::Pointer) {
        self.colour = look.shown_colour(who, self.guest);
        self.style = look.style();
        self.replay.stays(look.trail.stays());
    }
}

/// This app's own laser pointer: the mouse while L is held (n0te Laptop), the laser tool
/// (n0te Tablet). Drawn like everyone's; its samples go out in bursts (see `App::send_lasers`).
#[derive(Debug, Default)]
pub struct OwnLaser {
    /// The mouse points now (L held).
    pub mouse: bool,
    pub sheet_id: Option<String>,
    /// Samples (sheet points, t on [`laser_now`]) for the look.
    pub samples: Vec<(f32, f32, f32)>,
    pub lifted: Option<f32>,
    /// Samples not sent yet; the lift not sent yet; when the last burst went.
    pub out: Vec<[f32; 3]>,
    pub lift_out: bool,
    pub sent_at: f32,
    /// How it looks (the settings' laser look).
    pub look: n0te_core::laser::Pointer,
    /// Earlier strokes that stay (a trail that [stays](n0te_core::laser::Trail::stays)), on
    /// the sheet they were drawn on; and how many times the others are still to be told that
    /// they were let go.
    pub marks: n0te_core::laser::Marks,
    pub marks_sheet: Option<String>,
    pub release_out: u8,
}

impl OwnLaser {
    /// The pointer at (x, y) of `sheet` (sheet points): a new trail after a lift (the one
    /// before stays when the trail does, on the same sheet).
    pub fn point(&mut self, sheet: &str, x: f32, y: f32, now: f32) {
        if self.lifted.is_some() || self.sheet_id.as_deref() != Some(sheet) {
            let done = std::mem::take(&mut self.samples);
            if self.look.trail.stays() && self.lifted.is_some() {
                if self.marks_sheet.as_deref() != self.sheet_id.as_deref() {
                    self.marks.release(now);
                }
                self.marks.keep(done);
                self.marks_sheet = self.sheet_id.clone();
            }
            if self.marks_sheet.as_deref() != Some(sheet) {
                self.marks.release(now);
            }
            self.lifted = None;
            self.sheet_id = Some(sheet.to_string());
        }
        self.samples.push((x, y, now));
        self.out.push([x, y, now]);
        if self.samples.len() > 4000 {
            self.samples.drain(..1000);
        }
    }

    pub fn lift(&mut self, now: f32) {
        if self.sheet_id.is_some() && self.lifted.is_none() {
            self.lifted = Some(now);
            self.lift_out = true;
        }
    }

    /// Something to draw or send.
    pub fn busy(&self, now: f32) -> bool {
        let fading = self.marks.strokes.iter().any(|s| s.1.is_some());
        let stays = self.look.trail.stays() && self.lifted.is_some();
        self.mouse || self.lift_out || self.release_out > 0 || fading || !self.out.is_empty() || (self.sheet_id.is_some() && !stays && self.lifted.is_none_or(|t| now - t < self.look.style().fade_ms))
    }

    /// Lets go of the strokes that stay (the pen left, a key, the laser button): they fade, here
    /// and at the others. Whether there were any.
    pub fn release(&mut self, now: f32) -> bool {
        if self.look.trail.stays() && self.lifted.is_some() && !self.samples.is_empty() {
            let done = std::mem::take(&mut self.samples);
            if self.marks_sheet.as_deref() != self.sheet_id.as_deref() {
                self.marks.release(now);
            }
            self.marks.keep(done);
            self.marks_sheet = self.sheet_id.clone();
        }
        let any = self.marks.held() > 0;
        if any {
            self.marks.release(now);
            self.release_out = 3;
        }
        any
    }

    /// What to draw at `now` on which sheet: the strokes that stay (or fade), then the current one.
    pub fn looks(&mut self, now: f32) -> Vec<(String, n0te_core::laser::Look)> {
        let style = self.look.style();
        let mut out: Vec<(String, n0te_core::laser::Look)> = match &self.marks_sheet {
            Some(sheet) => self.marks.looks(now, style).into_iter().map(|l| (sheet.clone(), l)).collect(),
            None => Vec::new(),
        };
        if let Some(sheet) = &self.sheet_id {
            let current = if self.look.trail.stays() && self.lifted.is_some() {
                let mut l = n0te_core::laser::ribbon(&self.samples, now, None, n0te_core::laser::Style { trail_ms: f32::INFINITY, ..style });
                l.dot = None;
                l
            } else {
                n0te_core::laser::ribbon(&self.samples, now, self.lifted, style)
            };
            out.push((sheet.clone(), current));
        }
        out
    }
}

/// Milliseconds on this app's laser clock.
pub fn laser_now() -> f32 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f32() * 1000.0
}

/// One pointer's look as a mesh in its sheet's points (draw scaled by `zoom`, which makes the
/// trail's screen-pixel widths right): the glow, the trail, the dot.
fn laser_mesh(look: &n0te_core::laser::Look, colour: u32, dot: f32, zoom: f32) -> Option<Mesh> {
    let base = argb(colour);
    let mut vertices: Vec<SolidVertex2D> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let quad = |q: &[f32; 9], k: f32, vertices: &mut Vec<SolidVertex2D>, indices: &mut Vec<u32>| {
        let c = color::pack(Color { a: base.a * q[8] * k, ..base });
        let n = vertices.len() as u32;
        for i in 0..4 {
            vertices.push(SolidVertex2D { position: [q[2 * i], q[2 * i + 1]], color: c });
        }
        indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
    };
    for q in look.quads(zoom, 3.0) {
        quad(&q, 0.22, &mut vertices, &mut indices);
    }
    for q in look.quads(zoom, 1.0) {
        quad(&q, 1.0, &mut vertices, &mut indices);
    }
    if let Some((x, y, a)) = look.dot {
        let r = dot / zoom.max(1e-3);
        let mut disc = |radius: f32, c: Color| {
            let n = vertices.len() as u32;
            let packed = color::pack(c);
            vertices.push(SolidVertex2D { position: [x, y], color: packed });
            for k in 0..=20 {
                let t = k as f32 / 20.0 * std::f32::consts::TAU;
                vertices.push(SolidVertex2D { position: [x + radius * t.cos(), y + radius * t.sin()], color: packed });
            }
            for k in 0..20 {
                indices.extend([n, n + 1 + k, n + 2 + k]);
            }
        };
        disc(r * 3.0, Color { a: base.a * 0.16 * a, ..base });
        disc(r * 1.8, Color { a: base.a * 0.32 * a, ..base });
        disc(r, Color { a: base.a * a, ..base });
        disc(r * 0.4, Color { a: 0.9 * a, ..Color::WHITE });
    }
    if vertices.is_empty() {
        return None;
    }
    let clip = Rectangle::new(Point::new(-1e6, -1e6), Size::new(2e6, 2e6));
    Some(Mesh::Solid { buffers: Indexed { vertices, indices }, transformation: Transformation::IDENTITY, clip_bounds: clip })
}

/// A spot that was jumped to (a search hit, a heading): it lights up in the accent and fades.
#[derive(Debug, Clone, PartialEq)]
pub struct Flash {
    pub sheet_id: String,
    /// Sheet points.
    pub rect: Rect,
    pub at: std::time::Instant,
}

impl Flash {
    /// 1 when it starts, fading to 0 over [`crate::search::FLASH`] (eased: it holds a moment).
    pub fn strength(&self) -> f32 {
        let t = (self.at.elapsed().as_secs_f32() / crate::search::FLASH.as_secs_f32()).clamp(0.0, 1.0);
        1.0 - t * t
    }
    pub fn done(&self) -> bool {
        self.at.elapsed() >= crate::search::FLASH
    }
}

/// A stroke another device is drawing right now (shown until the stored stroke arrives).
#[derive(Default)]
pub struct LiveInk {
    pub sheet_id: String,
    pub brush: ink::Brush,
    pub points: Vec<ink::InkPoint>,
    pub done: Option<std::time::Instant>,
    /// Its mesh per view, with what it was built from (built again only when the points change).
    pub mesh: RefCell<Vec<(Slot, (usize, [u32; 6]), mesh::Cache)>>,
}

impl LiveInk {
    /// The stroke as a mesh in page units (None: nothing to draw yet).
    fn mesh(&self, slot: Slot, clip: Rectangle) -> Option<mesh::Cache> {
        let (first, last) = (self.points.first()?, self.points.last()?);
        let key = (self.points.len(), [first.x.to_bits(), first.y.to_bits(), last.x.to_bits(), last.y.to_bits(), last.pressure.to_bits(), self.brush.width.to_bits()]);
        let mut all = self.mesh.borrow_mut();
        if let Some((_, _, cache)) = all.iter().find(|m| m.0 == slot && m.1 == key) {
            return Some(cache.clone());
        }
        let meshes = ink_meshes_tol([(self.points.as_slice(), &self.brush)], 0.0, clip);
        if meshes.is_empty() {
            all.retain(|m| m.0 != slot);
            return None;
        }
        // The same cache updated (a new one each sample meant new GPU buffers each frame).
        if let Some(m) = all.iter_mut().find(|m| m.0 == slot) {
            m.1 = key;
            m.2.update(Arc::from(meshes));
            return Some(m.2.clone());
        }
        let cache = mesh::Cache::new(Arc::from(meshes));
        all.push((slot, key, cache.clone()));
        Some(cache)
    }
}

/// A page as the view draws it: where its top-left corner is (page points), its paper's
/// extent (None: endless), its look if not its own (space going into a PDF page), and the parts
/// of its content (page-local clip, how far the content in it moves).
struct Shown<'a> {
    page: &'a Page,
    origin: Point,
    extent: Option<(f32, f32)>,
    spec: Option<SheetSpec>,
    parts: Vec<(Option<Rect>, (f32, f32))>,
}

/// The little map of a board on its own (top right): everything drawn on it, and where the view
/// is (as on the tablet).
fn draw_minimap(r: &mut iced::Renderer, bounds: Rectangle, page: &Page, load: &Loader, view: &Rect) {
    let content = page.content(load);
    let o = page.rect();
    let ink = content.strokes.iter().fold(Rect::EMPTY, |a, s| a.union(&s.bounds));
    let ink = if ink.is_empty() { ink } else { Rect::new(ink.x0 + o.x0, ink.y0 + o.y0, ink.x1 + o.x0, ink.y1 + o.y0) };
    let all = if ink.is_empty() { *view } else { view.union(&ink) };
    let (mw, mh) = (200.0, 140.0);
    let k = (mw / all.width().max(1.0)).min(mh / all.height().max(1.0));
    let (ox, oy) = (bounds.x + bounds.width - mw - 16.0, bounds.y + 16.0);
    let mx = |x: f32| ox + (x - all.x0) * k + (mw - all.width() * k) / 2.0;
    let my = |y: f32| oy + (y - all.y0) * k + (mh - all.height() * k) / 2.0;
    r.fill_quad(
        renderer::Quad { bounds: Rectangle::new(Point::new(ox - 8.0, oy - 8.0), Size::new(mw + 16.0, mh + 16.0)), border: iced::Border { radius: 14.0.into(), ..Default::default() }, ..Default::default() },
        Color::from_rgba8(0x1A, 0x1A, 0x1A, 0.9),
    );
    for s in content.strokes.iter() {
        let b = &s.bounds;
        let (x0, y0) = (mx(b.x0 + o.x0), my(b.y0 + o.y0));
        let (x1, y1) = (mx(b.x1 + o.x0).max(x0 + 1.5), my(b.y1 + o.y0).max(y0 + 1.5));
        r.fill_quad(renderer::Quad { bounds: Rectangle::new(Point::new(x0, y0), Size::new(x1 - x0, y1 - y0)), ..Default::default() }, Color::from_rgb8(0xE8, 0xE8, 0xE8));
    }
    let (x0, y0, x1, y1) = (mx(view.x0), my(view.y0), mx(view.x1), my(view.y1));
    r.fill_quad(
        renderer::Quad { bounds: Rectangle::new(Point::new(x0, y0), Size::new(x1 - x0, y1 - y0)), border: iced::Border { color: theme::p().accent, width: 2.0, radius: 0.0.into() }, ..Default::default() },
        Color::TRANSPARENT,
    );
}

/// A board open on its own: which, and the camera of the pages to go back to.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardMode {
    pub sheet_id: String,
    pub back: Camera,
}

/// Space going into (or out of) a page while the pen drags: what lies past the line at `at`
/// moves by `d`, the page takes `size` (a PDF page `gaps`). `axis` None: which way isn't clear
/// yet (the page shows as it is).
#[derive(Debug, Clone, PartialEq)]
pub struct SpacePreview {
    pub sheet_id: String,
    /// Where the pen went down (sheet points).
    pub at: (f32, f32),
    pub axis: Option<n0te_core::notebook::Axis>,
    pub d: f32,
    pub size: (f32, f32),
    pub gaps: Vec<(f32, f32)>,
}

impl SpacePreview {
    /// How far page `o` moves while space goes into page `p` (pages further down move with its
    /// bottom; the pages of its row with its sides).
    pub fn shift_of(&self, p: &Placed, o: &Placed) -> (f32, f32) {
        use n0te_core::notebook::Axis;
        match self.axis {
            Some(Axis::Down) if o.rect.y0 >= p.rect.y1 - 0.5 => (0.0, self.size.1 - p.rect.height()),
            Some(Axis::Right) if o.main_node == p.main_node && o.sheet_id != p.sheet_id => {
                let widen = self.size.0 - p.rect.width();
                let dx = match p.side {
                    0 if o.side < 0 => -widen / 2.0,
                    0 => widen / 2.0,
                    s if s < 0 && o.side < s => -widen,
                    s if s > 0 && o.side > s => widen,
                    _ => 0.0,
                };
                (dx, 0.0)
            }
            _ => (0.0, 0.0),
        }
    }

    /// Where page `p`'s left edge goes while it widens (the layout keeps a main page in the
    /// middle, a left side page against it, a right one where it starts).
    pub fn own_shift(&self, p: &Placed) -> f32 {
        if self.axis != Some(n0te_core::notebook::Axis::Right) {
            return 0.0;
        }
        let widen = self.size.0 - p.rect.width();
        match p.side {
            0 => -widen / 2.0,
            s if s < 0 => -widen,
            _ => 0.0,
        }
    }
}

/// How long a finished stroke from elsewhere shows when its stored stroke doesn't come: a safety
/// net only — a scribble scribbled away is cancelled at once (`live_cancel`), a stored stroke
/// replaces it (`stored_has`). At 3 s, writing stored late (a guest connected through the
/// laptop, a slow link) showed only its last few letters while the tablet wrote.
pub const LIVE_DONE_SECS: f32 = 60.0;

/// The laid-out notebook.
pub struct Pages {
    /// Other devices' views (live session).
    pub remote: RefCell<Vec<RemoteMark>>,
    /// Strokes being drawn on other devices, by (device, stroke).
    pub live: RefCell<HashMap<(String, u64), LiveInk>>,
    /// Someone erasing right now, per sheet (shown before the stored result arrives).
    pub erasing: RefCell<HashMap<String, Erasing>>,
    /// Draw other devices' views as frames (the laser point shows either way).
    pub show_remote_frame: Cell<bool>,
    /// Other devices' and guests' laser pointers, by who points.
    pub lasers: RefCell<HashMap<String, LaserMark>>,
    /// This app's own pointer.
    pub own_laser: RefCell<OwnLaser>,
    /// Strokes from elsewhere that were dropped (scribbled away), so a late piece of one doesn't
    /// bring it back (live messages may arrive out of order).
    cancelled: RefCell<HashMap<(String, u64), std::time::Instant>>,
    /// The links of PDF pages (by blob and page), read once each.
    links: RefCell<HashMap<(String, u32), std::rc::Rc<Vec<n0te_pdf::PdfLink>>>>,
    /// The spot just jumped to, lighting up.
    pub flash: Option<Flash>,
    /// A board open on its own (n0te Tablet): endless paper, nothing else shown. Also a web
    /// page full screen (webpages.rs): the page filling the view.
    pub board: Option<BoardMode>,
    /// The live web pages running here (webpages.rs).
    pub webs: crate::webpages::Webs,
    /// Space going into a page while the pen drags (n0te Tablet): how the pages look meanwhile.
    pub space: RefCell<Option<SpacePreview>>,
    pub pages: Vec<Page>,
    pub headers: Vec<Header>,
    pub bounds: Rect,
    pub total_pages: u32,
    load: Loader,
    /// PDF backgrounds (None when pdfium is missing: PDF pages stay white).
    pdf: Option<Arc<Pdf>>,
    /// Reads pages ahead on another thread (the app's; tests without one read as pages show).
    fetcher: Option<Fetcher>,
    /// Which pages are read on that thread even while they show (see [`Gate`]).
    gate: Option<Rc<Gate>>,
    /// Draws page pictures on another thread (started when the first is needed; None inside
    /// once it could not start or has ended: pictures are then drawn here, as frames allow).
    painter: RefCell<Option<Option<Painter>>>,
    frame: Cell<u64>,
    /// Unique per opened notebook, so the view never carries a camera over to another one.
    id: u64,
    /// The page last shown by [`Pages::camera_for`] (its number) and the view it was shown in:
    /// as long as the view stays so, that page is the current one (zoomed far out, the outline
    /// marked the page in the middle of the view, not the one just jumped to).
    pin: Cell<Option<(u32, [f32; 5])>>,
    /// What the outline takes of the view at the left (px) while a side panel stands at the right:
    /// pages are then shown in the middle of the free part (editor.rs `make_room`). 0: they lie
    /// in the middle of the view, the outline floats over them.
    pub left: Cell<f32>,
}

/// What of a camera a pinned page holds for ([`Pages::current_number`]).
fn pin_of(c: &Camera) -> [f32; 5] {
    [c.x, c.y, c.zoom, c.viewport.width, c.viewport.height]
}

static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Pages {
    pub fn new(layout: nl::Layout, load: Loader, pdf: Option<Arc<Pdf>>) -> Self {
        Pages {
            remote: RefCell::new(Vec::new()),
            live: RefCell::new(HashMap::new()),
            erasing: RefCell::new(HashMap::new()),
            show_remote_frame: Cell::new(true),
            lasers: RefCell::new(HashMap::new()),
            own_laser: RefCell::new(OwnLaser::default()),
            links: RefCell::new(HashMap::new()),
            cancelled: RefCell::new(HashMap::new()),
            flash: None,
            board: None,
            webs: Default::default(),
            space: RefCell::new(None),
            pages: layout.sheets.into_iter().map(Page::new).collect(),
            headers: layout.headers,
            bounds: layout.bounds,
            total_pages: layout.total_pages,
            load,
            pdf,
            fetcher: None,
            gate: None,
            painter: RefCell::new(None),
            frame: Cell::new(0),
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            pin: Cell::new(None),
            left: Cell::new(0.0),
        }
    }

    /// Pages are read ahead with `fetch` on a thread of their own: those just out of view, and
    /// those the outline shows as pictures. A page needed before it arrived is still read at
    /// once, as without.
    pub fn set_fetch(&mut self, fetch: Fetch) {
        self.fetcher = Fetcher::new(fetch);
    }

    /// Pages `big` says yes to are read on the reader's thread (see [`Pages::set_fetch`]) even
    /// while they show: paper until they are there, instead of a frame held up while one is read.
    pub fn set_big(&mut self, big: impl Fn(&str) -> bool + 'static) {
        if self.fetcher.is_none() {
            return;
        }
        let gate = Rc::new(Gate { big: Box::new(big), wanted: RefCell::new(HashSet::new()) });
        for p in &mut self.pages {
            p.gate = Some(gate.clone());
        }
        self.gate = Some(gate);
    }

    /// Takes in the pages read ahead that have arrived (each still unread here, and unchanged
    /// since it was asked for).
    fn absorb(&self) {
        if let Some(f) = &self.fetcher {
            while let Ok((sheet, got)) = f.worker.result() {
                let asked = f.asked.borrow_mut().remove(&sheet);
                let Some(page) = self.pages.iter().find(|p| p.placed.sheet_id == sheet) else { continue };
                if asked == Some(page.generation.get()) && page.content.borrow().is_none() {
                    // Not readable: empty, as reading it here would have given (else it would be
                    // asked for again and again).
                    *page.content.borrow_mut() = Some(Rc::new(got.map(Fetched::into_content).unwrap_or_default()));
                    // What was drawn of it meanwhile (nothing) goes.
                    page.generation.set(next_generation());
                }
            }
        }
        // Pictures drawn meanwhile (a page that changed since gets a new one).
        let mut painter = self.painter.borrow_mut();
        if let Some(Some(p)) = painter.as_ref() {
            loop {
                match p.worker.result() {
                    Ok((sheet, generation, px, handle)) => {
                        p.asked.borrow_mut().remove(&(sheet.clone(), px, generation));
                        if let Some(page) = self.pages.iter().find(|q| q.placed.sheet_id == sheet) {
                            page.store_picture(px, generation, handle);
                        }
                    }
                    Err(false) => break,
                    Err(true) => {
                        *painter = Some(None);
                        break;
                    }
                }
            }
        }
    }

    /// Page `page`'s picture of its top `area` (page points) `px` pixels big (see
    /// [`crate::inkpic`]): asked for when it lacks one of the page as it is now (`unread`: not
    /// before the page has been read), drawn on the painter's thread; meanwhile the last one.
    fn picture(&self, page: &Page, area: (f32, f32), px: (u32, u32), unread: bool) -> Option<iced::advanced::image::Handle> {
        if !unread && page.picture_pending(px) {
            let generation = page.generation.get();
            let tol = 0.5 * area.0 / px.0.max(1) as f32;
            let mut painter = self.painter.borrow_mut();
            match painter.get_or_insert_with(Painter::new) {
                Some(p) => {
                    let key = (page.placed.sheet_id.clone(), px, generation);
                    if !p.asked.borrow().contains(&key) {
                        let job = PaintJob { sheet: key.0.clone(), generation, px, area, ink: page.picture_ink(&self.load, tol) };
                        if let Some(gone) = p.worker.ask(job) {
                            p.asked.borrow_mut().remove(&(gone.sheet, gone.px, gone.generation));
                        }
                        p.asked.borrow_mut().insert(key);
                    }
                }
                // No painter thread: drawn here while the frame has time.
                None if crate::inkpic::time_left() => {
                    let ink = page.picture_ink(&self.load, tol);
                    page.store_picture(px, generation, crate::inkpic::ink_picture(ink.iter().map(|(p, b)| (p.as_slice(), b)), area.0, area.1, px.0, px.1));
                }
                None => {}
            }
        }
        page.picture_shown(px)
    }

    /// Whether page pictures are still being drawn or pages read for them (headless pictures
    /// wait for this; the window just draws again when they come).
    pub fn pictures_busy(&self) -> bool {
        self.fetcher.as_ref().is_some_and(|f| !f.asked.borrow().is_empty()) || self.painter.borrow().as_ref().and_then(Option::as_ref).is_some_and(|p| !p.asked.borrow().is_empty())
    }

    /// Whether page `page` is read ahead rather than at once (there is a reader, it is unread
    /// here): it is asked for, and None is returned meanwhile.
    fn fetch_later(&self, page: &Page) -> bool {
        let Some(f) = &self.fetcher else { return false };
        if page.content.borrow().is_some() {
            return false;
        }
        f.ask(&page.placed.sheet_id, page.generation.get());
        true
    }

    /// Asks for the pages around `view` (a screen above and below, not yet read) to be read ahead.
    fn read_ahead(&self, view: &Rect) {
        let Some(f) = &self.fetcher else { return };
        let (w, h) = (view.width(), view.height());
        let near = Rect { x0: view.x0 - w * 0.5, y0: view.y0 - h, x1: view.x1 + w * 0.5, y1: view.y1 + h };
        let around: Vec<&Page> = self.pages.iter().filter(|p| p.content.borrow().is_none() && p.rect().intersects(&near) && !p.rect().intersects(view)).collect();
        // Zoomed far out over many pages: those come as they show.
        if around.len() > 8 {
            return;
        }
        for p in around {
            f.ask(&p.placed.sheet_id, p.generation.get());
        }
    }

    /// Reads a sheet again (it changed on disk or was edited): its meshes follow for the cells
    /// that changed.
    pub fn reload_sheet(&self, sheet_id: &str) {
        self.reload(sheet_id, None);
    }

    /// Like [`Pages::reload_sheet`], from the sheet as it is open here (just stored): nothing is
    /// read from disk.
    pub fn reload_sheet_from(&self, sheet_id: &str, sheet: &n0te_core::sheet::Sheet) {
        self.reload(sheet_id, Some(sheet));
    }

    fn reload(&self, sheet_id: &str, open: Option<&n0te_core::sheet::Sheet>) {
        let Some(p) = self.pages.iter().find(|p| p.placed.sheet_id == sheet_id) else {
            self.live.borrow_mut().retain(|_, l| !(l.sheet_id == sheet_id && l.done.is_some()));
            return;
        };
        // A big page not read yet: nothing to bring up to date (it is read when it shows; one
        // already asked for is asked for again, as it was).
        if open.is_none() && p.content.borrow().is_none() && p.big.get() == Some(true) {
            p.forget();
            return;
        }
        let old = p.content.borrow().clone();
        let content = Rc::new((self.load)(sheet_id, open, old.as_deref()));
        // Read again but the same (a save that merged nothing): everything stays as it is.
        if let Some(old) = &old
            && old.version.is_some()
            && old.version == content.version
        {
            return;
        }
        p.forget();
        *p.content.borrow_mut() = Some(content.clone());
        // A finished live stroke goes only once the sheet holds it: the save that triggered this
        // reload may predate it (drawn just after), and dropping it then made it blink.
        // Live erasing likewise: until none of the strokes it hid or cut are stored any more.
        {
            let mut erasing = self.erasing.borrow_mut();
            if erasing.get(sheet_id).is_some_and(|e| e.settled(&content.strokes)) {
                erasing.remove(sheet_id);
            }
        }
        self.live.borrow_mut().retain(|_, l| !(l.sheet_id == sheet_id && l.done.is_some() && stored_has(content.strokes.iter().map(|s| &**s), l)));
    }

    /// Another device erasing on `sheet_id`: strokes it hid and area-eraser dabs (x, y, r).
    pub fn live_erase(&self, sheet_id: &str, ids: &[String], dabs: &[[f32; 3]]) {
        let Some(page) = self.pages.iter().find(|p| p.placed.sheet_id == sheet_id) else { return };
        let content = page.content(&self.load);
        let mut all = self.erasing.borrow_mut();
        all.retain(|_, e| e.at.elapsed().as_secs() < 15);
        let e = all.entry(sheet_id.to_string()).or_default();
        e.at = std::time::Instant::now();
        e.hidden.extend(ids.iter().cloned());
        for d in dabs {
            // Only strokes there now get cut; one drawn here afterwards stays whole.
            for s in content.strokes.iter().filter(|s| touches(&s.bounds, d, s.brush.width)) {
                e.cut.insert(s.id.clone());
            }
            e.dabs.push((d[0], d[1], d[2]));
        }
    }

    /// New samples (packed LE f32 x, y, pressure, t) of a stroke another device is drawing.
    /// A stroke from elsewhere won't be kept (it scribbled something out): it goes now, and
    /// pieces of it that arrive late are ignored.
    pub fn live_cancel(&self, device: &str, stroke: u64) {
        self.live.borrow_mut().remove(&(device.to_string(), stroke));
        let mut c = self.cancelled.borrow_mut();
        c.retain(|_, t| t.elapsed().as_secs() < 10);
        c.insert((device.to_string(), stroke), std::time::Instant::now());
    }

    pub fn live_samples(&self, device: &str, stroke: u64, sheet_id: &str, brush: (f32, f32, u32, u8), samples: &[u8], done: bool) {
        if self.cancelled.borrow().contains_key(&(device.to_string(), stroke)) {
            return;
        }
        let mut live = self.live.borrow_mut();
        let l = live.entry((device.to_string(), stroke)).or_insert_with(|| LiveInk {
            sheet_id: sheet_id.to_string(),
            brush: ink::Brush { width: brush.0, thinning: brush.1, color: brush.2, kind: brush.3 },
            points: Vec::new(),
            done: None,
            mesh: Default::default(),
        });
        for c in samples.chunks_exact(16) {
            let f = |i: usize| f32::from_le_bytes(c[i..i + 4].try_into().expect("4 bytes"));
            l.points.push(ink::InkPoint { x: f(0), y: f(4), pressure: f(8), t_ms: f(12).max(0.0) as u32 });
        }
        if done {
            l.done = Some(std::time::Instant::now());
        }
        // Done strokes whose stored version never came: drop after a while.
        live.retain(|_, l| l.done.is_none_or(|t| t.elapsed().as_secs_f32() < LIVE_DONE_SECS));
    }

    /// pkg2 V: the chips, stills and videos on the pages in view: (sheet id, the sheet's rect,
    /// what it is, its box on the page).
    pub fn visible_videos(&self, cam: &Camera) -> Vec<(String, Rect, n0te_core::video::VideoRef, Rect)> {
        let view = cam.view_rect();
        let mut out = Vec::new();
        for p in self.pages.iter().filter(|p| self.board.as_ref().map_or(p.rect().intersects(&view), |b| b.sheet_id == p.placed.sheet_id)) {
            let c = p.content(&self.load);
            for r in &c.videos {
                if let Some(b) = video_box(&c, r) {
                    out.push((p.placed.sheet_id.clone(), p.placed.rect, r.clone(), b));
                }
            }
        }
        out
    }

    /// pkg2 V: where page object `id` (a video's frame) of `sheet` is: the sheet's rect and its
    /// box on the page.
    pub fn video_object(&self, sheet: &str, id: &str) -> Option<(Rect, Rect)> {
        let p = self.pages.iter().find(|p| p.placed.sheet_id == sheet)?;
        let c = p.content(&self.load);
        let r = c.videos.iter().find(|r| r.id == id)?;
        Some((p.placed.rect, video_box(&c, r)?))
    }

    /// pkg2 V: whether text box `id` on `sheet` is a timestamp chip (drawn as one by video/).
    pub fn is_chip(&self, sheet: &str, id: &str) -> bool {
        self.pages.iter().find(|p| p.placed.sheet_id == sheet).is_some_and(|p| p.content(&self.load).videos.iter().any(|r| r.id == id && r.kind == n0te_core::video::RefKind::Chip))
    }

    /// Text boxes on the pages in view: (sheet id, the sheet's rect, box).
    pub fn visible_texts(&self, cam: &Camera) -> Vec<(String, Rect, TextBox)> {
        let view = cam.view_rect();
        let mut out = Vec::new();
        for p in self.pages.iter().filter(|p| self.board.as_ref().map_or(p.rect().intersects(&view), |b| b.sheet_id == p.placed.sheet_id)) {
            let c = p.content(&self.load);
            if p.placed.spec.background == Background::Text {
                // The text page's body, inside the page margins (an empty page shows a hint).
                let text = if c.body.trim().is_empty() { tr("*Leere Textseite — anklicken zum Schreiben*").to_string() } else { c.body.clone() };
                let w = (p.placed.rect.width() - 112.0).max(100.0);
                out.push((p.placed.sheet_id.clone(), p.placed.rect, TextBox { id: n0te_core::sheet::BODY_ID.into(), x: 56.0, y: 64.0, w, size: 12.0, text, angle: 0.0 }));
            }
            for t in &c.texts {
                out.push((p.placed.sheet_id.clone(), p.placed.rect, t.clone()));
            }
        }
        out
    }

    /// pkg2 Q: on the pages in view, the link cards and the things with a source line: per page
    /// (sheet id, the sheet's rect) its cards (with their picture's file) and its source lines
    /// with the thing's box as it lies (pictures; text boxes: None, the line goes in their box).
    #[allow(clippy::type_complexity)]
    pub fn visible_from_web(&self, cam: &Camera) -> Vec<(String, Rect, Vec<(n0te_core::sheet::Card, Option<std::path::PathBuf>)>, Vec<(n0te_core::sheet::SourceLine, Option<Rect>)>)> {
        let view = cam.view_rect();
        let mut out = Vec::new();
        for p in self.pages.iter().filter(|p| self.board.as_ref().map_or(p.rect().intersects(&view), |b| b.sheet_id == p.placed.sheet_id)) {
            let c = p.content(&self.load);
            if c.cards.is_empty() && c.sources.is_empty() {
                continue;
            }
            let lines = c.sources.iter().map(|l| (l.clone(), if l.image { c.images.iter().find(|(i, _)| i.id == l.id).map(|(i, _)| i.turned().bounds()) } else { None })).collect();
            out.push((p.placed.sheet_id.clone(), p.placed.rect, c.cards.clone(), lines));
        }
        out
    }

    /// The sheet under a page point (a board open on its own: it, everywhere).
    /// The link of a PDF page at (x, y) (page coordinates), if any: to a page of the same PDF
    /// in this notebook, or a web address.
    pub fn link_at(&self, x: f32, y: f32) -> Option<LinkHit> {
        let page = self.page_at(x, y)?;
        let (blob, n) = page.placed.spec.pdf.clone()?;
        let pdf = self.pdf.as_ref()?;
        // On the PDF page as printed (a turned page turned back).
        let (lx, ly) = page.placed.spec.pdf_point(x - page.placed.rect.x0, y - page.placed.rect.y0)?;
        let key = (blob.clone(), n);
        let cached = self.links.borrow().get(&key).cloned();
        let links = cached.unwrap_or_else(|| {
            let l = std::rc::Rc::new(pdf.links(&blob, n));
            self.links.borrow_mut().insert(key, l.clone());
            l
        });
        let hit = links.iter().find(|l| l.rect.contains(lx, ly))?;
        match &hit.target {
            n0te_pdf::LinkTarget::Uri(u) => Some(LinkHit::Uri(u.clone())),
            n0te_pdf::LinkTarget::Page(q) => self.pages.iter().find(|p| p.placed.spec.pdf.as_ref().is_some_and(|(b, i)| *b == blob && i == q)).map(|p| LinkHit::Sheet { sheet_id: p.placed.sheet_id.clone() }),
        }
    }

    pub fn sheet_at(&self, x: f32, y: f32) -> Option<&Placed> {
        self.page_at(x, y).map(|p| &p.placed)
    }

    fn page_at(&self, x: f32, y: f32) -> Option<&Page> {
        match &self.board {
            Some(b) => self.pages.iter().find(|p| p.placed.sheet_id == b.sheet_id),
            None => self.pages.iter().find(|p| p.rect().contains(x, y)),
        }
    }

    /// The board open on its own.
    pub fn board_page(&self) -> Option<&Page> {
        let b = self.board.as_ref()?;
        self.pages.iter().find(|p| p.placed.sheet_id == b.sheet_id)
    }

    /// Opens board `sheet_id` on its own, the view fitting its frame and everything drawn
    /// around it (`cam`: the pages' camera, kept to go back to). The new camera.
    pub fn enter_board(&mut self, sheet_id: &str, cam: Camera) -> Option<Camera> {
        let page = self.pages.iter().find(|p| p.placed.sheet_id == sheet_id && (p.placed.is_board() || p.placed.spec.is_web()))?;
        let r = page.rect();
        // A web page full screen: the page fills the view (room above it for its bar).
        if page.placed.spec.is_web() {
            const TOP: f32 = 48.0;
            let zoom = ((cam.viewport.width - 16.0) / r.width().max(1.0)).min((cam.viewport.height - TOP - 8.0) / r.height().max(1.0)).clamp(MIN_ZOOM, MAX_ZOOM);
            self.board = Some(BoardMode { sheet_id: sheet_id.to_string(), back: cam });
            let x = r.x0 + r.width() / 2.0 - cam.viewport.width / zoom / 2.0;
            let y = r.y0 - (TOP + ((cam.viewport.height - TOP - 8.0) - r.height() * zoom).max(0.0) / 2.0) / zoom;
            return Some(Camera { x, y, zoom, ..cam });
        }
        let mut fit = r;
        for s in &page.content(&self.load).strokes {
            fit = fit.union(&Rect::new(s.bounds.x0 + r.x0, s.bounds.y0 + r.y0, s.bounds.x1 + r.x0, s.bounds.y1 + r.y0));
        }
        let zoom = ((cam.viewport.width / fit.width().max(1.0)).min(cam.viewport.height / fit.height().max(1.0)) * 0.9).clamp(MIN_ZOOM, MAX_ZOOM);
        let (cx, cy) = ((fit.x0 + fit.x1) / 2.0, (fit.y0 + fit.y1) / 2.0);
        self.board = Some(BoardMode { sheet_id: sheet_id.to_string(), back: cam });
        Some(Camera { x: cx - cam.viewport.width / zoom / 2.0, y: cy - cam.viewport.height / zoom / 2.0, zoom, ..cam })
    }

    /// Back from a board to the pages: the camera they had (in the view's size now).
    pub fn exit_board(&mut self, now: Camera) -> Option<Camera> {
        let b = self.board.take()?;
        Some(self.clamp(Camera { viewport: now.viewport, origin: now.origin, ..b.back }))
    }

    /// A text page's first line (its name in the outline when it has none): Markdown marks
    /// left out, at most 60 characters.
    pub fn first_line(&self, sheet_id: &str) -> Option<String> {
        let page = self.pages.iter().find(|p| p.placed.sheet_id == sheet_id && p.placed.spec.background == Background::Text)?;
        first_line(&page.content(&self.load).body)
    }

    /// The coordinate system under a page point: (sheet id, plot id).
    pub fn plot_at(&self, x: f32, y: f32) -> Option<(String, String)> {
        let page = self.page_at(x, y)?;
        let r = page.rect();
        page.plot_at(&self.load, x - r.x0, y - r.y0).map(|id| (page.placed.sheet_id.clone(), id))
    }

    /// The text box at page point (x, y): (sheet id, box id). A box is as tall as its lines.
    pub fn text_at(&self, x: f32, y: f32) -> Option<(String, String)> {
        let page = self.page_at(x, y)?;
        let r = page.rect();
        let (lx, ly) = (x - r.x0, y - r.y0);
        let content = page.content(&self.load);
        content
            .texts
            .iter()
            .rev()
            .find(|t| {
                let lines = t.text.lines().count().max(1) as f32;
                t.turned(lines * t.size * 1.5).contains(lx, ly, 4.0)
            })
            .map(|t| (page.placed.sheet_id.clone(), t.id.clone()))
    }

    /// A sheet's coordinate systems as drawn (read from the library if not shown yet).
    pub fn plots_of(&self, sheet_id: &str) -> Vec<Plot> {
        self.pages.iter().find(|p| p.placed.sheet_id == sheet_id).map(|p| p.content(&self.load).plots.clone()).unwrap_or_default()
    }

    /// Draws a PDF page's background: the thumbnail, sharp tiles of the visible part on top.
    /// Space inserted into the page splits it ([`pdf_parts`]): each stretch of the PDF (at its own
    /// size, never stretched) is drawn moved down to its place, in a layer of its own clipped to
    /// that place (the software renderer clips images only to their layer), so whatever goes on
    /// the page over the PDF must be drawn in a later layer.
    fn draw_pdf(&self, r: &mut iced::Renderer, page: &Page, at: Point, cam: &Camera, view: &Rect, clip: Rectangle) {
        self.draw_pdf_as(r, page, &page.placed.spec, at, cam, view, clip);
    }

    /// Like [`Pages::draw_pdf`], as if the page were `spec` (space going in: other gaps).
    #[allow(clippy::too_many_arguments)]
    fn draw_pdf_as(&self, r: &mut iced::Renderer, page: &Page, spec: &SheetSpec, at: Point, cam: &Camera, view: &Rect, clip: Rectangle) {
        use iced::advanced::image::{FilterMethod, Image, Renderer as _};
        let (Some(pdf), Some((blob, index))) = (&self.pdf, &spec.pdf) else { return };
        let rect = Rect::new(page.rect().x0, page.rect().y0, page.rect().x0 + spec.width, page.rect().y0 + spec.height);
        let size = n0te_pdf::PageSize { width: spec.width, height: spec.base_height() };
        let visible = Rect::new(view.x0.max(rect.x0) - rect.x0, view.y0.max(rect.y0) - rect.y0, view.x1.min(rect.x1) - rect.x0, view.y1.min(rect.y1) - rect.y0);
        let b = pdf::bucket(cam.zoom);
        for part in pdf_parts(spec, visible) {
            // A page without gaps draws exactly as it always did; a split one keeps each stretch
            // inside its place on the page (the blank space between stays paper).
            let place = Rectangle::new(Point::new(at.x + part.dst.x0 * cam.zoom, at.y + part.dst.y0 * cam.zoom), Size::new(part.dst.width() * cam.zoom, part.dst.height() * cam.zoom));
            let Some(clip) = (if spec.gaps.is_empty() { Some(clip) } else { place.intersection(&clip) }) else { continue };
            let mut levels = vec![pdf.tiles_for(blob, *index, spec.turns, size, pdf::THUMB, part.src, n0te_pdf::worker::priority::BACKGROUND)];
            if b > pdf::THUMB
                && let Some(seen) = part.visible
            {
                levels.push(pdf.tiles_for(blob, *index, spec.turns, size, b, seen, n0te_pdf::worker::priority::VISIBLE));
            }
            let draw = |r: &mut iced::Renderer| {
                for tiles in levels {
                    for (t, img) in tiles {
                        if let Some(h) = img {
                            let bounds = Rectangle::new(Point::new(at.x + t.x0 * cam.zoom, at.y + (t.y0 + part.shift) * cam.zoom), Size::new(t.width() * cam.zoom, t.height() * cam.zoom));
                            r.draw_image(Image::new(h).filter_method(FilterMethod::Linear), bounds, clip);
                        }
                    }
                }
            };
            if spec.gaps.is_empty() {
                draw(r);
            } else {
                r.with_layer(clip, draw);
            }
        }
    }

    /// Draws a page's images (over the paper and PDF, under the ink). Decoded once per file.
    fn draw_images(&self, r: &mut iced::Renderer, page: &Page, at: Point, cam: &Camera, clip: Rectangle) {
        use iced::advanced::image::{FilterMethod, Image, Renderer as _};
        let content = page.content(&self.load);
        // A live web page: its newest picture over the whole page while it runs here, else the
        // last one kept (webpages.rs); under everything else on it.
        if page.placed.spec.is_web() {
            let whole = Rectangle::new(at, Size::new(page.placed.rect.width() * cam.zoom, page.placed.rect.height() * cam.zoom));
            if let Some(f) = self.webs.frame(&page.placed.sheet_id) {
                r.draw_image(Image::new(f.handle.clone()).filter_method(FilterMethod::Linear), whole, clip);
            } else if let Some((_, path)) = &content.web
                && let Some(handle) = image_handle(path)
            {
                r.draw_image(Image::new(handle).filter_method(FilterMethod::Linear), whole, clip);
            }
        }
        for (img, path) in &content.images {
            let bounds = Rectangle::new(Point::new(at.x + img.x * cam.zoom, at.y + img.y * cam.zoom), Size::new(img.w * cam.zoom, img.h * cam.zoom));
            // From the bytes: blobs have no file extension, which the decoder would go by (a file
            // not there yet is looked for again next time; one read is never looked at again).
            let Some(handle) = IMAGES.with(|m| {
                let mut m = m.borrow_mut();
                if let Some(h) = m.get(path) {
                    return Some(h.clone());
                }
                let h = iced::advanced::image::Handle::from_bytes(std::fs::read(path).ok()?);
                m.insert(path.clone(), h.clone());
                Some(h)
            }) else {
                r.draw_image(Image::new(waiting_picture()).rotation(iced::Radians(img.angle)), bounds, clip);
                continue;
            };
            // The GPU renderer reads a picture beside the frames, and again each time it was out of
            // sight for a frame (deleted and brought back, scrolled away): its place shows meanwhile.
            if r.measure_image(&handle).is_none() {
                r.draw_image(Image::new(waiting_picture()).rotation(iced::Radians(img.angle)), bounds, clip);
                continue;
            }
            r.draw_image(Image::new(handle).filter_method(FilterMethod::Linear).rotation(iced::Radians(img.angle)), bounds, clip);
        }
    }

    /// Whether web page `sheet` has a picture kept (another device's counts).
    pub fn has_web_snapshot(&self, sheet: &str) -> bool {
        self.pages.iter().find(|p| p.placed.sheet_id == sheet).is_some_and(|p| p.content(&self.load).web.is_some())
    }

    /// A new layout (fold, unfold): pages that only moved keep their strokes and caches.
    pub fn relayout(&mut self, layout: nl::Layout) {
        let mut old: HashMap<String, Page> = self.pages.drain(..).map(|p| (p.placed.sheet_id.clone(), p)).collect();
        self.pages = layout
            .sheets
            .into_iter()
            .map(|placed| match old.remove(&placed.sheet_id) {
                Some(p) if p.placed.spec == placed.spec => Page { placed, ..p },
                _ => Page { gate: self.gate.clone(), ..Page::new(placed) },
            })
            .collect();
        self.headers = layout.headers;
        self.bounds = layout.bounds;
        self.total_pages = layout.total_pages;
        if self.board.as_ref().is_some_and(|b| !self.pages.iter().any(|p| p.placed.sheet_id == b.sheet_id)) {
            self.board = None;
        }
    }

    pub fn page_of_sheet(&self, sheet_id: &str) -> Option<usize> {
        self.pages.iter().position(|p| p.placed.sheet_id == sheet_id)
    }

    /// Main pages in order (indices into `pages`).
    pub fn mains(&self) -> Vec<usize> {
        (0..self.pages.len()).filter(|&i| self.pages[i].placed.side == 0).collect()
    }

    /// The current main page (its number; a board open on its own: its): the page just shown by
    /// [`Pages::camera_for`] while the view stays there, else the core's rule
    /// ([`nl::current_page`]): zoomed in the page in view, zoomed far out the one at the top.
    pub fn current_number(&self, camera: &Camera) -> u32 {
        if let Some(p) = self.board_page() {
            return p.placed.number;
        }
        if let Some((n, at)) = self.pin.get()
            && at == pin_of(camera)
            && self.index_of_number(n).is_some()
        {
            return n;
        }
        let mains: Vec<&Placed> = self.pages.iter().map(|p| &p.placed).filter(|p| p.side == 0).collect();
        let rows: Vec<(f32, f32)> = mains.iter().map(|p| (p.rect.y0, p.rect.y1)).collect();
        let top = camera.y;
        let bottom = camera.y + camera.viewport.height / camera.zoom.max(1e-3);
        nl::current_page(&rows, top, bottom).map_or(0, |i| mains[i].number)
    }

    /// The sheet in focus (Android's focusedSheet): a board open on its own, else the sheet of
    /// the current row (the main page or one of its side sheets) whose centre is nearest the
    /// middle of the view.
    pub fn sheet_in_view(&self, camera: &Camera) -> Option<&Placed> {
        if let Some(p) = self.board_page() {
            return Some(&p.placed);
        }
        let main = &self.pages[self.index_of_number(self.current_number(camera))?].placed;
        let cx = camera.x + camera.viewport.width / camera.zoom / 2.0;
        self.pages.iter().map(|p| &p.placed).filter(|p| p.main_node == main.node).min_by(|a, b| ((a.rect.x0 + a.rect.x1) / 2.0 - cx).abs().total_cmp(&((b.rect.x0 + b.rect.x1) / 2.0 - cx).abs()))
    }

    /// Index of the main page with `number` that is visible in the layout (folded ones aren't).
    pub fn index_of_number(&self, number: u32) -> Option<usize> {
        self.pages.iter().position(|p| p.placed.side == 0 && p.placed.number == number)
    }

    /// Camera that shows page `index` at the top, centred horizontally on it. While the view
    /// stays there, that page is the current one (see [`Pages::current_number`]).
    pub fn camera_for(&self, index: usize, camera: &Camera) -> Camera {
        let p = &self.pages[index].placed;
        let r = p.rect;
        let c = self.clamp(Camera { x: r.x0 + r.width() / 2.0 - self.middle(camera) / camera.zoom, y: r.y0 - 28.0 / camera.zoom, ..*camera });
        let main = if p.side == 0 { Some(p.number) } else { self.pages.iter().find(|m| m.placed.side == 0 && m.placed.node == p.main_node).map(|m| m.placed.number) };
        self.pin.set(main.map(|n| (n, pin_of(&c))));
        c
    }

    /// The middle of the part of the view pages are shown in (px from its left; see `left`).
    pub fn middle(&self, c: &Camera) -> f32 {
        (self.left.get() + c.viewport.width) / 2.0
    }

    /// The camera with the page in view in the middle of the free part (see `left`), smaller if
    /// it fitted the view but not that part. Zoomed in further than the view, it stays.
    pub fn roomy(&self, c: Camera) -> Camera {
        let free = c.viewport.width - self.left.get();
        let column = self.column_at(&c);
        if self.board.is_some() || self.pages.is_empty() || free <= 0.0 || column * c.zoom > c.viewport.width * 1.02 {
            return c;
        }
        let (cx, cy) = (c.x + self.middle(&c) / c.zoom, c.y + c.viewport.height / c.zoom / 2.0);
        // (The page under the middle of either; a page beside it or a gap: the nearest main page.)
        let near = |p: &&Placed| (p.rect.y0 - cy).max(cy - p.rect.y1).max(0.0);
        let Some(page) = self.sheet_at(c.x + c.viewport.width / c.zoom / 2.0, cy).or_else(|| self.sheet_at(cx, cy)).or_else(|| self.pages.iter().map(|p| &p.placed).filter(|p| p.side == 0).min_by(|a, b| near(a).total_cmp(&near(b)))) else { return c };
        let anchor = 80.0f32.min(c.viewport.height / 2.0);
        let ty = c.y + anchor / c.zoom;
        let zoom = c.zoom.min(free / (page.rect.width() + 2.0 * COLUMN_MARGIN)).clamp(MIN_ZOOM, MAX_ZOOM);
        self.clamp(Camera { x: (page.rect.x0 + page.rect.x1) / 2.0 - self.middle(&c) / zoom, y: ty - anchor / zoom, zoom, ..c })
    }

    /// The first page filling ~80 % of the width (at most 100 %).
    pub fn initial_camera(&self, viewport: Size) -> Camera {
        let w = self.pages.first().map(|p| p.placed.rect.width()).unwrap_or(nl::A4_W);
        let zoom = (viewport.width * 0.8 / w).clamp(0.25, 1.0);
        let cam = Camera { x: 0.0, y: 0.0, zoom, viewport, origin: Point::ORIGIN };
        if self.pages.is_empty() { cam } else { self.camera_for(0, &cam) }
    }

    /// The page in the middle of the view, as wide as it is with a margin either side (pt):
    /// what "fits the width" means when the view changes size.
    pub fn column_at(&self, c: &Camera) -> f32 {
        let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
        let w = self.sheet_at(cx, cy).or_else(|| self.pages.first().map(|p| &p.placed)).map(|p| p.rect.width()).unwrap_or(nl::A4_W);
        w + 2.0 * COLUMN_MARGIN
    }

    /// Keeps the content reachable: at most half a viewport of empty space around it.
    pub fn clamp(&self, mut c: Camera) -> Camera {
        c.zoom = c.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        // A board on its own is endless.
        if self.bounds.is_empty() || c.viewport.width <= 0.0 || self.board.is_some() {
            return c;
        }
        let (vw, vh) = (c.viewport.width / c.zoom, c.viewport.height / c.zoom);
        let b = &self.bounds;
        let (minx, maxx) = (b.x0 - vw * 0.5, b.x1 - vw * 0.5);
        let (miny, maxy) = (b.y0 - vh * 0.5, b.y1 - vh * 0.5);
        c.x = c.x.clamp(minx.min(maxx), maxx.max(minx));
        c.y = c.y.clamp(miny.min(maxy), maxy.max(miny));
        c
    }

    /// The node of the group title at page point `p`.
    /// The group whose title is at page point `p` (`zoom`: screen pixels per page point).
    pub fn header_node_at(&self, p: Point, zoom: f32) -> Option<String> {
        self.header_at(p, zoom).map(|h| h.node.clone())
    }

    /// The group title at page point `p`: its whole row across the page column, and where no
    /// page is, a fingertip's reach around it (a title is small when zoomed out; a pen or a
    /// finger missing it by a little shouldn't write on the gap or do nothing).
    fn header_at(&self, p: Point, zoom: f32) -> Option<&Header> {
        if self.board.is_some() {
            return None;
        }
        if let Some(h) = self.headers.iter().find(|h| h.rect.contains(p.x, p.y)) {
            return Some(h);
        }
        if self.sheet_at(p.x, p.y).is_some() {
            return None;
        }
        // HEADER_REACH screen pixels around the title, at least the title row's own height.
        let reach = HEADER_REACH / zoom.max(0.05);
        let right = self.pages.iter().filter(|q| q.placed.side == 0).map(|q| q.placed.rect.x1).fold(f32::NEG_INFINITY, f32::max);
        self.headers
            .iter()
            .filter(|h| p.x >= h.rect.x0 - reach && p.x <= right.max(h.rect.x1) + reach && p.y >= h.rect.y0 - reach && p.y <= h.rect.y1 + reach)
            .min_by(|a, b| (p.y - (a.rect.y0 + a.rect.y1) / 2.0).abs().total_cmp(&(p.y - (b.rect.y0 + b.rect.y1) / 2.0).abs()))
    }

    /// The pages to draw for `view`, each where and as it shows: a board on its own; while space
    /// goes into a page, it longer (wider) with its content past the line moved, the pages
    /// further down (beside it) moved along.
    fn shown(&self, view: &Rect) -> Vec<Shown<'_>> {
        if let Some(p) = self.board_page() {
            // (A web page full screen is a page of its size; a board endless.)
            let extent = (!p.placed.is_board()).then(|| p.size());
            return vec![Shown { page: p, origin: Point::new(p.rect().x0, p.rect().y0), extent, spec: None, parts: vec![(None, (0.0, 0.0))] }];
        }
        let space = self.space.borrow();
        let target = space.as_ref().and_then(|sp| self.pages.iter().find(|p| p.placed.sheet_id == sp.sheet_id).map(|p| (sp, p)));
        let mut out = Vec::new();
        for page in &self.pages {
            let r = page.rect();
            let plain = Shown { page, origin: Point::new(r.x0, r.y0), extent: Some(page.size()), spec: None, parts: vec![(None, (0.0, 0.0))] };
            let sh = match target {
                Some((sp, t)) if t.placed.sheet_id == page.placed.sheet_id && sp.axis.is_some() => {
                    use n0te_core::notebook::Axis;
                    let (w, h) = sp.size;
                    let spec = SheetSpec { width: w, height: h, gaps: sp.gaps.clone(), ..page.placed.spec.clone() };
                    let parts = match sp.axis {
                        Some(Axis::Down) => vec![(Some(Rect::new(0.0, 0.0, w, sp.at.1)), (0.0, 0.0)), (Some(Rect::new(0.0, sp.at.1 + sp.d.max(0.0), w, h)), (0.0, sp.d))],
                        _ => vec![(Some(Rect::new(0.0, 0.0, sp.at.0, h)), (0.0, 0.0)), (Some(Rect::new(sp.at.0 + sp.d.max(0.0), 0.0, w, h)), (sp.d, 0.0))],
                    };
                    Shown { origin: Point::new(r.x0 + sp.own_shift(&page.placed), r.y0), extent: Some((w, h)), spec: Some(spec), parts, ..plain }
                }
                Some((sp, t)) => {
                    let (dx, dy) = sp.shift_of(&t.placed, &page.placed);
                    Shown { origin: Point::new(r.x0 + dx, r.y0 + dy), ..plain }
                }
                None => plain,
            };
            let (w, h) = sh.extent.unwrap_or((0.0, 0.0));
            if Rect::new(sh.origin.x, sh.origin.y, sh.origin.x + w, sh.origin.y + h).intersects(view) {
                out.push(sh);
            }
        }
        out
    }

    /// While space goes into a page: below which y (page points) the group titles move, and how
    /// far.
    fn header_shift(&self) -> Option<(f32, f32)> {
        let space = self.space.borrow();
        let sp = space.as_ref().filter(|sp| sp.axis == Some(n0te_core::notebook::Axis::Down))?;
        let p = self.pages.iter().find(|p| p.placed.sheet_id == sp.sheet_id)?;
        Some((p.rect().y1 - 0.5, sp.size.1 - p.rect().height()))
    }

    /// Before a frame of `cam` (view `slot`): builds what the pages in view lack at its zoom,
    /// for at most `budget`; whether everything is there (else the view asks for another frame).
    pub fn prepare(&self, cam: &Camera, slot: Slot, budget: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + budget;
        let view = cam.view_rect();
        self.absorb();
        self.ask_wanted();
        if self.board_page().is_none() {
            self.read_ahead(&view);
        }
        let erasing = self.erasing.borrow();
        if self.space.borrow().is_some() {
            return true;
        }
        let board = self.board_page();
        let shown: Vec<&Page> = match board {
            Some(b) => vec![b],
            None => self.pages.iter().filter(|p| p.rect().intersects(&view)).collect(),
        };
        for page in shown {
            let r = page.rect();
            let local = Rect { x0: view.x0 - r.x0, y0: view.y0 - r.y0, x1: view.x1 - r.x0, y1: view.y1 - r.y0 };
            let clip = board.is_none().then(|| Rectangle::new(Point::ORIGIN, Size::new(r.width(), r.height())));
            if !page.prepare_ink(cam, slot, local, &self.load, erasing.get(&page.placed.sheet_id), clip, deadline) {
                self.ask_wanted();
                return false;
            }
        }
        self.ask_wanted();
        // A big page in view still being read: frames on until it is there.
        let waiting = self.gate.is_some() && self.pages.iter().any(|p| (board.is_some_and(|b| std::ptr::eq(b, p)) || (board.is_none() && p.rect().intersects(&view))) && p.big.get() == Some(true) && p.content.borrow().is_none());
        !waiting
    }

    /// Asks the reader for the big pages needed since (see [`Gate`]).
    fn ask_wanted(&self) {
        if let (Some(g), Some(f)) = (&self.gate, &self.fetcher) {
            for sheet in g.wanted.borrow_mut().drain() {
                if let Some(p) = self.pages.iter().find(|p| p.placed.sheet_id == sheet) {
                    f.ask(&sheet, p.generation.get());
                }
            }
        }
    }

    fn evict_stale(&self) {
        let mut cached: Vec<&Page> = self.pages.iter().filter(|p| p.is_cached()).collect();
        if cached.len() <= MAX_CACHED {
            return;
        }
        cached.sort_by_key(|p| p.last_frame.get());
        let now = self.frame.get();
        let n = cached.len() - MAX_CACHED;
        for p in cached.into_iter().take(n) {
            if p.last_frame.get() + 2 < now {
                p.evict();
            }
        }
    }
}

/// Room either side of a page that counts as fitting the width (pt).
const COLUMN_MARGIN: f32 = 24.0;

/// The camera after its view changed size (the window, the outline or the split's panes): the
/// page stays as big as it was, with more or less room around it, and a page that fitted the
/// width still fits (narrower, it shrinks to the width). What was in the middle stays in the
/// middle, what was near the top stays near the top. `column`: see [`Pages::column_at`].
pub fn resized(c: Camera, viewport: Size, column: f32) -> Camera {
    if c.viewport.width <= 0.0 || c.viewport.height <= 0.0 {
        return Camera { viewport, ..c };
    }
    let anchor = 80.0f32.min(c.viewport.height / 2.0);
    let (mx, ty) = (c.x + c.viewport.width / 2.0 / c.zoom, c.y + anchor / c.zoom);
    let fitted = column * c.zoom <= c.viewport.width * 1.02;
    let zoom = if fitted { c.zoom.min(viewport.width / column) } else { c.zoom }.clamp(MIN_ZOOM, MAX_ZOOM);
    Camera { x: mx - viewport.width / 2.0 / zoom, y: ty - anchor / zoom, zoom, viewport, ..c }
}

/// Level of detail for a zoom: the next power of two at or above it.
pub fn lod_for(zoom: f32) -> f32 {
    2f32.powf(zoom.max(1e-3).log2().ceil()).clamp(0.125, 8.0)
}

/// What part of notebook space the view shows: (`x`, `y`) at the viewport's top-left; one
/// page unit is `zoom` logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
    pub viewport: Size,
    /// Where the view sits in the window (touchpad gestures come in window coordinates).
    pub origin: Point,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { x: 0.0, y: 0.0, zoom: 1.0, viewport: Size::ZERO, origin: Point::ORIGIN }
    }
}

impl Camera {
    pub fn view_rect(&self) -> Rect {
        Rect::new(self.x, self.y, self.x + self.viewport.width / self.zoom, self.y + self.viewport.height / self.zoom)
    }
    pub fn to_screen(&self, bounds: Rectangle, x: f32, y: f32) -> Point {
        Point::new(bounds.x + (x - self.x) * self.zoom, bounds.y + (y - self.y) * self.zoom)
    }
    pub fn to_page(&self, bounds: Rectangle, p: Point) -> Point {
        Point::new(self.x + (p.x - bounds.x) / self.zoom, self.y + (p.y - bounds.y) / self.zoom)
    }
}

/// The motion of a drag that moves the view (a finger, the mouse), for the glide after it: the
/// camera's last moments, in screen pixels. At the lift the speed over the last [`FLICK_SPAN`]
/// is where the pages glide on (Android's fling): none when the drag rested before the lift,
/// was slow, or zoomed just then.
#[derive(Debug, Default, Clone)]
pub struct Flick {
    /// (when, camera position × zoom, zoom), oldest first, at most [`FLICK_KEEP`] old.
    samples: Vec<(std::time::Instant, Point, f32)>,
}

/// How far back the speed at the lift looks.
pub const FLICK_SPAN: std::time::Duration = std::time::Duration::from_millis(80);
/// Samples are kept this long: on a slow machine (or a busy one) moves may come further apart
/// than [`FLICK_SPAN`], and the one before the last still gives the speed.
const FLICK_KEEP: std::time::Duration = std::time::Duration::from_millis(400);
/// A drag resting this long before the lift doesn't glide.
const FLICK_REST: std::time::Duration = std::time::Duration::from_millis(70);
/// Slower than this (px/s) it doesn't glide; faster, it glides at most this fast.
const FLICK_MIN: f32 = 250.0;
const FLICK_MAX: f32 = 8000.0;

impl Flick {
    /// A drag starts with the view at `cam`.
    pub fn start(&mut self, at: std::time::Instant, cam: Camera) {
        self.samples.clear();
        self.push(at, cam);
    }

    /// The drag moved the view to `cam`.
    pub fn push(&mut self, at: std::time::Instant, cam: Camera) {
        self.samples.retain(|s| at.saturating_duration_since(s.0) <= FLICK_KEEP);
        self.samples.push((at, Point::new(cam.x * cam.zoom, cam.y * cam.zoom), cam.zoom));
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// The drag ends at `now`: the glide's velocity (screen px/s, the way the view moves:
    /// positive is right / down), if it glides.
    pub fn release(&mut self, now: std::time::Instant) -> Option<(f32, f32)> {
        let samples = std::mem::take(&mut self.samples);
        let &(t1, p1, z1) = samples.last()?;
        if now.saturating_duration_since(t1) > FLICK_REST {
            return None;
        }
        // The oldest sample of the last moments; just the last one there (moves came slowly):
        // the one before it.
        let first = samples.iter().position(|s| t1.saturating_duration_since(s.0) <= FLICK_SPAN)?;
        let first = if first + 1 == samples.len() { first.checked_sub(1)? } else { first };
        let (t0, p0, z0) = samples[first];
        let dt = t1.saturating_duration_since(t0).as_secs_f32();
        if dt < 0.002 || (z1 - z0).abs() > 1e-4 * z1.max(1e-3) {
            return None;
        }
        let (vx, vy) = ((p1.x - p0.x) / dt, (p1.y - p0.y) / dt);
        let speed = vx.hypot(vy);
        if speed < FLICK_MIN {
            return None;
        }
        let k = (FLICK_MAX / speed).min(1.0);
        Some((vx * k, vy * k))
    }
}

/// The page view widget.
pub struct PageView<'a, Message> {
    pages: &'a Pages,
    camera: Camera,
    on_camera: Box<dyn Fn(Camera) -> Message + 'a>,
    on_fold: Box<dyn Fn(String) -> Message + 'a>,
    on_double: Option<Box<dyn Fn(String, f32, f32) -> Message + 'a>>,
    on_plot: Option<Box<dyn Fn(String, String) -> Message + 'a>>,
    on_link: Option<Box<dyn Fn(LinkHit) -> Message + 'a>>,
    /// n0te Tablet: the mouse draws like a pen (these events), fingers pan and zoom.
    on_pen: Option<Box<dyn Fn(crate::tablet::pen::PenEvent) -> Message + 'a>>,
    /// n0te Tablet: one finger writes too (two still pan and zoom).
    finger_draws: bool,
    /// Which view this is (its own GPU caches).
    slot: Slot,
    /// The writing magnifier's strip: its camera is the app's, as given (no size to report,
    /// nothing kept within bounds), and only the page shows.
    fixed: bool,
    /// n0te Tablet: the ruler lying in this view; fingers on it move and turn it.
    ruler: Option<crate::tablet::tools::Ruler>,
    on_ruler: Option<Box<dyn Fn(crate::tablet::tools::Ruler) -> Message + 'a>>,
    /// A finger tapped the instrument without moving it (where, window px): its angle field.
    on_ruler_tap: Option<Box<dyn Fn(Point) -> Message + 'a>>,
    /// n0te Tablet: window points where a finger acts like the pen (the "+").
    spots: Vec<Point>,
    /// The zoom stays: the wheel with Ctrl and two fingers only move the pages.
    zoom_lock: bool,
    /// A drag that moved the view ended in motion: the velocity to glide on with (px/s).
    on_fling: Option<Box<dyn Fn(f32, f32) -> Message + 'a>>,
}

pub fn page_view<'a, Message>(pages: &'a Pages, camera: Camera, on_camera: impl Fn(Camera) -> Message + 'a, on_fold: impl Fn(String) -> Message + 'a) -> PageView<'a, Message> {
    PageView { pages, camera, on_camera: Box::new(on_camera), on_fold: Box::new(on_fold), on_double: None, on_plot: None, on_link: None, on_pen: None, finger_draws: false, slot: Slot::Main, fixed: false, ruler: None, on_ruler: None, on_ruler_tap: None, spots: Vec::new(), zoom_lock: false, on_fling: None }
}

impl<'a, Message> PageView<'a, Message> {
    /// A double click on a page: (sheet id, x, y in the sheet's points) — a new text box there.
    pub fn on_double_click(mut self, f: impl Fn(String, f32, f32) -> Message + 'a) -> Self {
        self.on_double = Some(Box::new(f));
        self
    }

    /// n0te Tablet: a left drag writes (sent as pen events in window coordinates, pressure
    /// 0.5) instead of panning; the middle button and the wheel still move the view; one finger
    /// pans and two pinch (both ignored while a pen is near the screen: a resting palm).
    pub fn on_pen(mut self, f: impl Fn(crate::tablet::pen::PenEvent) -> Message + 'a) -> Self {
        self.on_pen = Some(Box::new(f));
        self
    }

    /// n0te Tablet: one finger writes like the pen.
    pub fn finger_draws(mut self, on: bool) -> Self {
        self.finger_draws = on;
        self
    }

    /// The zoom locked (the zoom chip): the wheel with Ctrl and two fingers only move the pages.
    pub fn zoom_lock(mut self, on: bool) -> Self {
        self.zoom_lock = on;
        self
    }

    /// A finger or mouse drag that moved the view ends in motion: (vx, vy) px/s, the way the
    /// view moves, for the pages to glide on.
    pub fn on_fling(mut self, f: impl Fn(f32, f32) -> Message + 'a) -> Self {
        self.on_fling = Some(Box::new(f));
        self
    }

    /// Which view this is: every view of the same pages needs GPU caches of its own.
    pub fn slot(mut self, slot: Slot) -> Self {
        self.slot = slot;
        self
    }

    /// The writing magnifier's strip: the camera is used as given (its viewport is the strip),
    /// nothing but the page shows.
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }

    /// n0te Tablet: window points where a finger acts like the pen (the "+" beside the current
    /// row: a tap or a drag adds a page, as with the pen).
    pub fn pen_spots(mut self, spots: Vec<Point>) -> Self {
        self.spots = spots;
        self
    }

    /// n0te Tablet: the ruler in this view; one finger on it moves it, a second turns it
    /// (snapping to 45°), reported as they move.
    pub fn ruler(mut self, ruler: Option<crate::tablet::tools::Ruler>, on_ruler: impl Fn(crate::tablet::tools::Ruler) -> Message + 'a) -> Self {
        self.ruler = ruler;
        self.on_ruler = Some(Box::new(on_ruler));
        self
    }

    /// n0te Tablet: a finger tapping the instrument without moving it (where, window px).
    pub fn on_ruler_tap(mut self, f: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_ruler_tap = Some(Box::new(f));
        self
    }

    /// A click on a coordinate system: (sheet id, plot id) — its editor opens.
    pub fn on_plot_click(mut self, f: impl Fn(String, String) -> Message + 'a) -> Self {
        self.on_plot = Some(Box::new(f));
        self
    }

    /// A click on a link in a PDF page.
    pub fn on_link_click(mut self, f: impl Fn(LinkHit) -> Message + 'a) -> Self {
        self.on_link = Some(Box::new(f));
        self
    }
}

#[derive(Default)]
struct State {
    /// Where a left/middle drag started (screen) and whether it moved (else it's a click).
    drag: Option<(Point, Point, bool)>,
    /// The last click (time, page point), for double clicks.
    last_click: Option<(std::time::Instant, Point)>,
    modifiers: keyboard::Modifiers,
    /// (notebook, camera the app gave us, camera we published from it): iced delivers a batch
    /// of events before the app applies the camera, so each event builds on what we already
    /// published — for the same notebook only.
    pending: Option<(u64, Camera, Camera)>,
    /// n0te Tablet: the mouse is writing (left button held), since this instant.
    mouse_pen: Option<std::time::Instant>,
    /// Fingers on the view (id → position), for panning and pinching.
    fingers: Vec<(u64, Point)>,
    /// A single finger down that hasn't moved yet (id, where, when): lifted soon, it's a tap
    /// (n0te Tablet follows a link with it, as the tablet does where fingers don't write).
    tap: Option<(u64, Point, std::time::Instant)>,
    /// Finger writing: the finger that writes and since when.
    finger_pen: Option<(u64, std::time::Instant)>,
    /// Fingers moving the ruler: the first (id, position), a second that turns it, the ruler
    /// as moved so far, its angle unsnapped and the line between the fingers' angle.
    ruler_drag: Option<RulerDrag>,
    /// A board on its own: its little map shows until then (after the view moved).
    mini_until: Option<std::time::Instant>,
    /// The motion of the drag moving the view (finger or mouse), for the glide after it.
    flick: Flick,
    /// A mouse button held since it went down on a live web page (its sheet id).
    web_press: Option<(String, crate::web::Button)>,
    /// One finger on a live web page: (finger, sheet id, where it went down, where it was
    /// last, whether it scrolls).
    web_finger: Option<(u64, String, Point, Point, bool)>,
}

#[derive(Debug, Clone, Copy)]
struct RulerDrag {
    a: (u64, Point),
    b: Option<(u64, Point)>,
    ruler: crate::tablet::tools::Ruler,
    raw: f32,
    line: f32,
    /// Two fingers: how far apart they came down and the size then (a pinch resizes).
    pinch: (f32, f32),
    /// One finger on the grip: the instrument as it was and where the finger went down (page).
    grip: Option<(crate::tablet::tools::Ruler, Point)>,
    /// One finger, off the grip, that hasn't moved yet: where and when it came down (lifted soon,
    /// it is a tap: the angle field).
    tap: Option<(Point, std::time::Instant)>,
}

/// What a touch did to the instrument (see [`ruler_touch`]).
#[derive(Debug, Clone, Copy)]
enum RulerOut {
    /// Its touch, nothing to report.
    Held,
    Moved(crate::tablet::tools::Ruler),
    /// A finger tapped it without moving (window px).
    Tapped(Point),
}

/// How long and how far (px) a touch on the instrument may last and move to be a tap.
const RULER_TAP: (std::time::Duration, f32) = (std::time::Duration::from_millis(400), 10.0);

fn mouse_sample(p: Point, since: std::time::Instant) -> crate::tablet::pen::Sample {
    crate::tablet::pen::Sample { x: p.x, y: p.y, pressure: 0.5, tilt: (0.0, 0.0), t_ms: since.elapsed().as_millis() as u32 }
}

/// How long the page view builds meshes before a frame at most (the rest in the next ones).
const PREPARE_BUDGET: std::time::Duration = std::time::Duration::from_millis(4);

/// How long a frame may spend building ink meshes while it draws (after [`PREPARE_BUDGET`]
/// before it); what is left comes in the next frames. Every ordinary page fits many times over.
const INK_DRAW_BUDGET: std::time::Duration = std::time::Duration::from_millis(2);

/// How much new ink a frame may hand the graphics chip: indices, plus [`UPLOAD_PER_MESH`] for
/// every mesh (each is new GPU buffers). A frame bringing hundreds at once (all of a big board
/// coming into view) spent 15–25 ms just submitting them on a slow chip; past this, the cells
/// come in the next frames, as past the time budgets. An ordinary page is a fraction of it.
const UPLOAD_BUDGET: usize = 250_000;
const UPLOAD_PER_MESH: usize = 2_000;

thread_local! {
    /// The redraw request of the frame being made and what is left of its [`UPLOAD_BUDGET`].
    static UPLOAD: Cell<(Option<std::time::Instant>, usize)> = const { Cell::new((None, UPLOAD_BUDGET)) };
}

/// A frame begins (its redraw request, `at`): a whole upload budget for it.
fn upload_frame(at: std::time::Instant) {
    UPLOAD.with(|u| {
        if u.get().0 != Some(at) {
            u.set((Some(at), UPLOAD_BUDGET));
        }
    });
}

/// Whether this frame may still build an ink mesh. Before any frame said it began (meshes built
/// without a redraw event), always.
fn upload_room() -> bool {
    UPLOAD.with(|u| matches!(u.get(), (None, _)) || u.get().1 > 0)
}

/// `cache` was built for this frame: off its budget.
fn uploaded(cache: &mesh::Cache) {
    let n = cache.batch().iter().map(|m| m.indices().len()).sum::<usize>() + UPLOAD_PER_MESH;
    UPLOAD.with(|u| {
        let (frame, left) = u.get();
        u.set((frame, left.saturating_sub(n)));
    });
}

/// Pixels per wheel "line".
const LINE_PX: f32 = 48.0;

impl<Message> PageView<'_, Message> {
    /// The view moved: on a board on its own its little map shows for a moment.
    /// Fingers on the view that don't write: one pans, two pan and zoom (unless the zoom is
    /// locked); a quick tap follows a link; lifted in motion, the pages glide on.
    fn touch_pan(&self, state: &mut State, t: iced::touch::Event, cam: Camera, bounds: Rectangle, shell: &mut Shell<'_, Message>) {
        use iced::touch;
        let before: Vec<Point> = state.fingers.iter().map(|f| f.1).collect();
        match t {
            touch::Event::FingerPressed { id, position } => {
                if bounds.contains(position) && state.fingers.len() < 2 {
                    state.tap = state.fingers.is_empty().then(|| (id.0, position, std::time::Instant::now()));
                    if state.fingers.is_empty() {
                        state.flick.start(std::time::Instant::now(), cam);
                    }
                    state.fingers.push((id.0, position));
                    shell.capture_event();
                }
                return;
            }
            touch::Event::FingerMoved { id, position } => {
                let Some(f) = state.fingers.iter_mut().find(|f| f.0 == id.0) else { return };
                f.1 = position;
                if state.tap.is_some_and(|(t, p, _)| t == id.0 && p.distance(position) > 8.0) {
                    state.tap = None;
                }
            }
            touch::Event::FingerLifted { id, position } => {
                state.fingers.retain(|f| f.0 != id.0);
                // The last finger lifted in motion: the pages glide on.
                if state.fingers.is_empty()
                    && let Some((vx, vy)) = state.flick.release(std::time::Instant::now())
                    && let Some(f) = &self.on_fling
                {
                    shell.publish(f(vx, vy));
                }
                // A tap on a link follows it (also where the mouse is the pen).
                if let Some((t, start, at)) = state.tap.take()
                    && t == id.0
                    && at.elapsed().as_millis() < 450
                    && start.distance(position) <= 8.0
                    && let Some(m) = self.on_link.as_ref().and_then(|f| {
                        let p = cam.to_page(bounds, position);
                        self.pages.link_at(p.x, p.y).map(f)
                    })
                {
                    shell.publish(m);
                    shell.capture_event();
                }
                return;
            }
            touch::Event::FingerLost { id, .. } => {
                state.fingers.retain(|f| f.0 != id.0);
                state.tap = None;
                state.flick.clear();
                return;
            }
        }
        let after: Vec<Point> = state.fingers.iter().map(|f| f.1).collect();
        let next = match (before.as_slice(), after.as_slice()) {
            ([a], [b]) => Some(Camera { x: cam.x - (b.x - a.x) / cam.zoom, y: cam.y - (b.y - a.y) / cam.zoom, ..cam }),
            ([a0, a1], [b0, b1]) => {
                let (ca, cb) = (Point::new((a0.x + a1.x) / 2.0, (a0.y + a1.y) / 2.0), Point::new((b0.x + b1.x) / 2.0, (b0.y + b1.y) / 2.0));
                let (da, db) = (a0.distance(*a1).max(1.0), b0.distance(*b1).max(1.0));
                let zoom = if self.zoom_lock { cam.zoom } else { (cam.zoom * db / da).clamp(MIN_ZOOM, MAX_ZOOM) };
                // The page point under the old centre stays under the new one.
                let anchor = cam.to_page(bounds, ca);
                Some(Camera { x: anchor.x - (cb.x - bounds.x) / zoom, y: anchor.y - (cb.y - bounds.y) / zoom, zoom, ..cam })
            }
            _ => None,
        };
        if let Some(c) = next {
            let c = self.pages.clamp(c);
            if c != cam {
                state.pending = Some((self.pages.id, self.camera, c));
                state.flick.push(std::time::Instant::now(), c);
                shell.publish((self.on_camera)(c));
                self.moved(state, shell);
            }
            shell.capture_event();
        }
    }

    /// The live web page at window point `p` and where on it (CSS px of the page).
    fn web_at(&self, p: Point, cam: &Camera, bounds: Rectangle) -> Option<(String, (f32, f32))> {
        if !bounds.contains(p) {
            return None;
        }
        let at = cam.to_page(bounds, p);
        let page = self.pages.pages.iter().map(|p| &p.placed).find(|q| q.spec.is_web() && q.rect.contains(at.x, at.y) && self.pages.board.as_ref().is_none_or(|b| b.sheet_id == q.sheet_id))?;
        if !self.pages.webs.is_live(&page.sheet_id) {
            return None;
        }
        Some((page.sheet_id.clone(), self.web_point(page, at)))
    }

    /// Page point `at` on web page `page` in its CSS px (clamped to it).
    fn web_point(&self, page: &n0te_core::layout::Placed, at: Point) -> (f32, f32) {
        n0te_core::webpage::to_css(page.rect.width(), page.rect.height(), at.x - page.rect.x0, at.y - page.rect.y0)
    }

    /// Window point `p` on web page `sheet` (CSS px, clamped to the page: a drag that leaves it).
    fn web_point_of(&self, sheet: &str, p: Point, cam: &Camera, bounds: Rectangle) -> Option<(f32, f32)> {
        let page = self.pages.pages.iter().map(|p| &p.placed).find(|q| q.sheet_id == sheet)?;
        Some(self.web_point(page, cam.to_page(bounds, p)))
    }

    /// Mouse, fingers and keys for the live web pages (webpages.rs): a press on one goes into it
    /// (it takes the keyboard), the wheel scrolls it (with Ctrl/⌘ the notebook zooms), one finger
    /// taps (a click) or scrolls; a second finger hands over to the notebook (pan, zoom). True:
    /// the event was the page's.
    #[allow(clippy::too_many_arguments)]
    fn web_event(&self, state: &mut State, event: &Event, cursor: mouse::Cursor, cam: Camera, bounds: Rectangle, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>) -> bool {
        use crate::web::{Button, Mods, Phase, WebInput};
        let webs = &self.pages.webs;
        if webs.running() == 0 {
            state.web_press = None;
            state.web_finger = None;
            return false;
        }
        let cam = &cam;
        // A field of a web page has the keyboard: the input method (and the on-screen keyboard)
        // may come.
        if webs.typing() {
            shell.request_input_method::<&str>(&iced::advanced::InputMethod::Enabled { cursor: Rectangle::new(Point::new(bounds.x + 20.0, bounds.y + 20.0), Size::new(1.0, 20.0)), purpose: iced::advanced::input_method::Purpose::Normal, preedit: None });
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(b @ (mouse::Button::Left | mouse::Button::Right))) => {
                // (Writing with the mouse already, n0te Tablet: it writes on.)
                if state.mouse_pen.is_some() || state.drag.is_some() {
                    return false;
                }
                let Some(pos) = cursor.position() else { return false };
                let Some((sheet, (x, y))) = self.web_at(pos, cam, bounds) else {
                    if cursor.is_over(bounds) {
                        webs.set_focus(None);
                    }
                    return false;
                };
                let button = if *b == mouse::Button::Left { Button::Left } else { Button::Right };
                webs.set_focus(Some(&sheet));
                webs.input(&sheet, WebInput::Pointer { phase: Phase::Down, x, y, button, mods: crate::web::pane::mods(state.modifiers) });
                state.web_press = Some((sheet, button));
                shell.capture_event();
                true
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left | mouse::Button::Right)) => {
                let Some((sheet, button)) = state.web_press.take() else { return false };
                let pos = cursor.position().unwrap_or(Point::ORIGIN);
                if let Some((x, y)) = self.web_point_of(&sheet, pos, cam, bounds) {
                    webs.input(&sheet, WebInput::Pointer { phase: Phase::Up, x, y, button, mods: crate::web::pane::mods(state.modifiers) });
                }
                shell.capture_event();
                true
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((sheet, button)) = &state.web_press {
                    if let Some((x, y)) = self.web_point_of(sheet, *position, cam, bounds) {
                        webs.input(sheet, WebInput::Pointer { phase: Phase::Move, x, y, button: *button, mods: Mods::NONE });
                    }
                    shell.capture_event();
                    return true;
                }
                // Hovering: links light up (the notebook still sees the pointer).
                if state.mouse_pen.is_none()
                    && state.drag.is_none()
                    && let Some((sheet, (x, y))) = self.web_at(*position, cam, bounds)
                {
                    webs.input(&sheet, WebInput::Pointer { phase: Phase::Move, x, y, button: Button::None, mods: Mods::NONE });
                }
                false
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if state.modifiers.command() {
                    return false;
                }
                let Some(pos) = cursor.position() else { return false };
                let Some((sheet, (x, y))) = self.web_at(pos, cam, bounds) else { return false };
                let (dx, dy) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (-x * 40.0, -y * 40.0),
                    mouse::ScrollDelta::Pixels { x, y } => (-x, -y),
                };
                let (dx, dy) = if state.modifiers.shift() && dx == 0.0 { (dy, 0.0) } else { (dx, dy) };
                webs.input(&sheet, WebInput::Wheel { x, y, dx, dy, mods: Mods::NONE });
                shell.capture_event();
                true
            }
            Event::Touch(t) => {
                use iced::touch;
                // A palm resting while the pen writes: nothing for the page either.
                if crate::mode() == crate::Mode::Tablet && crate::tablet::pen::in_range() {
                    state.web_finger = None;
                    return false;
                }
                match *t {
                    touch::Event::FingerPressed { id, position } => {
                        if let Some((first, _, _, last, _)) = state.web_finger.take() {
                            // A second finger: the two move and zoom the notebook (the first
                            // goes to them where it is now).
                            if state.fingers.is_empty() {
                                state.fingers.push((first, last));
                            }
                            let _ = id;
                            return false;
                        }
                        if !state.fingers.is_empty() || state.finger_pen.is_some() || state.ruler_drag.is_some() {
                            return false;
                        }
                        let Some((sheet, _)) = self.web_at(position, cam, bounds) else {
                            // A finger elsewhere on the notebook: the keyboard is its again.
                            if bounds.contains(position) {
                                webs.set_focus(None);
                            }
                            return false;
                        };
                        webs.set_focus(Some(&sheet));
                        state.web_finger = Some((id.0, sheet, position, position, false));
                        shell.capture_event();
                        true
                    }
                    touch::Event::FingerMoved { id, position } => {
                        let Some((f, sheet, start, last, moving)) = state.web_finger.as_mut() else { return false };
                        if *f != id.0 {
                            return false;
                        }
                        if !*moving && start.distance(position) > 8.0 {
                            *moving = true;
                        }
                        if *moving {
                            let k = cam.zoom.max(1e-3);
                            let css = webs.css(sheet).unwrap_or((1280, 800));
                            let page_w = self.pages.pages.iter().find(|p| p.placed.sheet_id == *sheet).map_or(1.0, |p| p.placed.rect.width().max(1.0));
                            // Window px → CSS px of the page.
                            let s = css.0 as f32 / page_w / k;
                            if let Some((x, y)) = self.web_point_of(sheet, position, cam, bounds) {
                                webs.input(sheet, WebInput::Wheel { x, y, dx: (last.x - position.x) * s, dy: (last.y - position.y) * s, mods: Mods::NONE });
                            }
                            *last = position;
                        }
                        shell.capture_event();
                        true
                    }
                    touch::Event::FingerLifted { id, .. } => {
                        let Some((f, sheet, start, _, moving)) = state.web_finger.clone() else { return false };
                        if f != id.0 {
                            return false;
                        }
                        state.web_finger = None;
                        if !moving && let Some((x, y)) = self.web_point_of(&sheet, start, cam, bounds) {
                            webs.input(&sheet, WebInput::Pointer { phase: Phase::Down, x, y, button: Button::Left, mods: Mods::NONE });
                            webs.input(&sheet, WebInput::Pointer { phase: Phase::Up, x, y, button: Button::Left, mods: Mods::NONE });
                        }
                        shell.capture_event();
                        true
                    }
                    touch::Event::FingerLost { id, .. } => {
                        if state.web_finger.as_ref().is_some_and(|f| f.0 == id.0) {
                            state.web_finger = None;
                            return true;
                        }
                        false
                    }
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, text, .. }) => {
                let Some(sheet) = webs.focus().filter(|s| webs.is_live(s)) else { return false };
                let m = crate::web::pane::mods(*modifiers);
                state.modifiers = *modifiers;
                // Paste: the system's clipboard as typed text (the engine can't reach it).
                if (m.ctrl || m.meta) && !m.alt && matches!(key.as_ref(), keyboard::Key::Character("v")) {
                    if let Some(t) = clipboard.read(iced::advanced::clipboard::Kind::Standard).filter(|t| !t.is_empty()) {
                        webs.input(&sheet, WebInput::Text(t));
                    }
                    shell.capture_event();
                    return true;
                }
                if let Some(k) = crate::web::pane::key_of(key, *modifiers) {
                    webs.input(&sheet, WebInput::Key { key: k, down: true, mods: m });
                } else if let Some(t) = text.as_ref().filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                    webs.input(&sheet, WebInput::Text(t.to_string()));
                } else {
                    return false;
                }
                shell.capture_event();
                true
            }
            Event::Keyboard(keyboard::Event::KeyReleased { key, modifiers, .. }) => {
                let Some(sheet) = webs.focus().filter(|s| webs.is_live(s)) else { return false };
                let Some(k) = crate::web::pane::key_of(key, *modifiers) else { return false };
                webs.input(&sheet, WebInput::Key { key: k, down: false, mods: crate::web::pane::mods(*modifiers) });
                shell.capture_event();
                true
            }
            Event::InputMethod(iced::advanced::input_method::Event::Commit(t)) if !t.is_empty() => {
                let Some(sheet) = webs.focus().filter(|s| webs.is_live(s)) else { return false };
                webs.input(&sheet, WebInput::Text(t.clone()));
                shell.capture_event();
                true
            }
            _ => false,
        }
    }

    fn moved(&self, state: &mut State, shell: &mut Shell<'_, Message>) {
        if self.pages.board_page().is_some_and(|p| p.placed.is_board()) && !self.fixed {
            let until = std::time::Instant::now() + std::time::Duration::from_millis(900);
            state.mini_until = Some(until);
            shell.request_redraw_at(until + std::time::Duration::from_millis(20));
        }
    }
}

/// A touch while the ruler lies in the view: moves and turns it (`drag`: the fingers on it so
/// far; `first`: no other finger is down). None: not the ruler's; else what it did.
fn ruler_touch(drag: &mut Option<RulerDrag>, ruler: crate::tablet::tools::Ruler, t: iced::touch::Event, cam: &Camera, bounds: Rectangle, first: bool) -> Option<RulerOut> {
    use iced::touch::Event as T;
    let angle = |a: Point, b: Point| (b.y - a.y).atan2(b.x - a.x);
    match (t, drag.as_mut()) {
        (T::FingerPressed { id, position }, None) => {
            let at = cam.to_page(bounds, position);
            let (gx, gy) = ruler.page(ruler.grip().0, ruler.grip().1);
            let on_grip = (gx - at.x).hypot(gy - at.y) * cam.zoom <= crate::tablet::tools::GRIP_HIT_PX;
            if !first || !bounds.contains(position) || !(ruler.contains(at.x, at.y) || on_grip) {
                return None;
            }
            let tap = (!on_grip).then(|| (position, std::time::Instant::now()));
            *drag = Some(RulerDrag { a: (id.0, position), b: None, ruler, raw: ruler.angle, line: 0.0, pinch: (1.0, ruler.size()), grip: on_grip.then_some((ruler, at)), tap });
            Some(RulerOut::Held)
        }
        (T::FingerPressed { id, position }, Some(d)) if d.b.is_none() => {
            d.b = Some((id.0, position));
            d.line = angle(d.a.1, position);
            d.pinch = (d.a.1.distance(position).max(1.0), d.ruler.size());
            d.grip = None;
            d.tap = None;
            Some(RulerOut::Held)
        }
        (T::FingerPressed { .. }, Some(_)) => Some(RulerOut::Held),
        (T::FingerMoved { id, position }, Some(d)) if d.a.0 == id.0 || d.b.is_some_and(|b| b.0 == id.0) => {
            let (a0, b0) = (d.a.1, d.b.map(|b| b.1));
            if d.tap.is_some_and(|(at, _)| at.distance(position) > RULER_TAP.1) {
                d.tap = None;
            }
            if d.a.0 == id.0 {
                d.a.1 = position;
            } else if let Some(b) = &mut d.b {
                b.1 = position;
            }
            match (b0, d.b) {
                (Some(b0), Some((_, b1))) => {
                    let (m0, m1) = (Point::new((a0.x + b0.x) / 2.0, (a0.y + b0.y) / 2.0), Point::new((d.a.1.x + b1.x) / 2.0, (d.a.1.y + b1.y) / 2.0));
                    let line = angle(d.a.1, b1);
                    let mut turn = line - d.line;
                    if turn > std::f32::consts::PI {
                        turn -= std::f32::consts::TAU;
                    } else if turn < -std::f32::consts::PI {
                        turn += std::f32::consts::TAU;
                    }
                    d.raw += turn;
                    d.line = line;
                    let moved = crate::tablet::tools::Ruler { cx: d.ruler.cx + (m1.x - m0.x) / cam.zoom, cy: d.ruler.cy + (m1.y - m0.y) / cam.zoom, ..d.ruler };
                    // Pinched apart or together: larger or smaller about the fingers' middle.
                    let size = crate::tablet::tools::pinched(d.pinch.1, d.a.1.distance(b1) / d.pinch.0);
                    let mid = cam.to_page(bounds, m1);
                    d.ruler = moved.turned_to(d.raw).scaled_about(size, mid.x, mid.y);
                }
                _ if d.grip.is_some() => {
                    // On the grip: larger or smaller as the finger goes out or in.
                    if let Some((r0, from)) = d.grip {
                        let to = cam.to_page(bounds, d.a.1);
                        d.ruler = r0.grip_dragged((from.x, from.y), (to.x, to.y));
                    }
                }
                _ => d.ruler = crate::tablet::tools::Ruler { cx: d.ruler.cx + (d.a.1.x - a0.x) / cam.zoom, cy: d.ruler.cy + (d.a.1.y - a0.y) / cam.zoom, ..d.ruler },
            }
            Some(RulerOut::Moved(d.ruler))
        }
        (T::FingerLifted { id, .. } | T::FingerLost { id, .. }, Some(d)) if d.a.0 == id.0 || d.b.is_some_and(|b| b.0 == id.0) => {
            let tapped = matches!(t, T::FingerLifted { .. }) && d.b.is_none() && d.tap.is_some_and(|(_, since)| since.elapsed() < RULER_TAP.0);
            let at = d.a.1;
            match d.b {
                Some(b) if d.a.0 == id.0 => {
                    d.a = b;
                    d.b = None;
                }
                Some(_) => d.b = None,
                None => *drag = None,
            }
            Some(if tapped { RulerOut::Tapped(at) } else { RulerOut::Held })
        }
        (_, Some(_)) => Some(RulerOut::Held),
        _ => None,
    }
}

impl<'a, Message> Widget<Message, Theme, iced::Renderer> for PageView<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut widget::Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        // No room (a pane being closed): nothing to report, the camera stays for later.
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return;
        }
        // A frame is coming: build a little of what the zoom lacks (cells past a level stand in
        // as they were), another frame for the rest.
        if let Event::Window(iced::window::Event::RedrawRequested(at)) = event {
            upload_frame(*at);
            if self.camera.viewport.width > 0.0 && !self.pages.prepare(&self.camera, self.slot, PREPARE_BUDGET) {
                shell.request_redraw();
            }
        }
        let cam = match state.pending {
            Some((id, seen, published)) if id == self.pages.id && seen == self.camera => published,
            _ => self.camera,
        };
        // The magnifier's strip: its camera as given, in the strip.
        let cam = if self.fixed { Camera { viewport: bounds.size(), origin: bounds.position(), ..cam } } else { cam };
        // Tell the app our size and place (first frame, resizes, sidebar); it owns the camera.
        if cam.viewport != bounds.size() || cam.origin != bounds.position() {
            let next = if cam.viewport.width <= 0.0 { self.pages.initial_camera(bounds.size()) } else { self.pages.clamp(resized(cam, bounds.size(), self.pages.column_at(&cam))) };
            let next = Camera { origin: bounds.position(), ..next };
            state.pending = Some((self.pages.id, self.camera, next));
            shell.publish((self.on_camera)(next));
            return;
        }
        // Live web pages: the mouse and one finger use them (the pen writes).
        if !self.fixed && self.web_event(state, event, cursor, cam, bounds, _clipboard, shell) {
            return;
        }
        if let Some(on_pen) = &self.on_pen {
            use crate::tablet::pen::{PenEvent, Phase};
            let ev = |phase, p: Point, since| PenEvent { phase, samples: vec![mouse_sample(p, since)], eraser: false, barrel: false, button2: false, real: false };
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                    if let Some(p) = cursor.position_over(bounds) {
                        let now = std::time::Instant::now();
                        state.mouse_pen = Some(now);
                        shell.publish(on_pen(ev(Phase::Down, p, now)));
                        shell.capture_event();
                    }
                    return;
                }
                Event::Mouse(mouse::Event::CursorMoved { position }) if state.mouse_pen.is_some() => {
                    shell.publish(on_pen(ev(Phase::Move, *position, state.mouse_pen.expect("mouse pen"))));
                    shell.capture_event();
                    return;
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    if let Some(since) = state.mouse_pen.take() {
                        let p = cursor.position().unwrap_or(Point::ORIGIN);
                        shell.publish(on_pen(ev(Phase::Up, p, since)));
                        shell.capture_event();
                    }
                    return;
                }
                Event::Touch(t) => {
                    use iced::touch;
                    // A palm resting while the pen writes: ignore it.
                    if crate::tablet::pen::in_range() {
                        state.fingers.clear();
                        state.ruler_drag = None;
                        return;
                    }
                    // Fingers on the ruler move it (one) and turn it (two), as on the tablet.
                    if let (Some(ruler), Some(on_ruler)) = (self.ruler, &self.on_ruler)
                        && let Some(out) = ruler_touch(&mut state.ruler_drag, ruler, *t, &cam, bounds, state.fingers.is_empty() && state.finger_pen.is_none())
                    {
                        match out {
                            RulerOut::Moved(r) => shell.publish(on_ruler(r)),
                            RulerOut::Tapped(at) => {
                                if let Some(f) = &self.on_ruler_tap {
                                    shell.publish(f(at));
                                }
                            }
                            RulerOut::Held => {}
                        }
                        shell.capture_event();
                        return;
                    }
                    // Finger writing: one finger writes; a second one turns it into pan / zoom.
                    // A finger on a spot that acts like the pen (a "+"), or writing with a finger.
                    let spot = matches!(*t, touch::Event::FingerPressed { position, .. } if self.spots.iter().any(|s| s.distance(position) < crate::tablet::tools::HANDLE_HIT));
                    if self.finger_draws || spot || state.finger_pen.is_some() {
                        let fe = |phase, p: Point, since| PenEvent { phase, samples: vec![mouse_sample(p, since)], eraser: false, barrel: false, button2: false, real: false };
                        match *t {
                            touch::Event::FingerPressed { id, position } if state.fingers.is_empty() && state.finger_pen.is_none() && bounds.contains(position) => {
                                let now = std::time::Instant::now();
                                state.finger_pen = Some((id.0, now));
                                state.fingers.push((id.0, position));
                                shell.publish(on_pen(fe(Phase::Down, position, now)));
                                shell.capture_event();
                                return;
                            }
                            touch::Event::FingerPressed { .. } if state.finger_pen.is_some() => {
                                // A second finger: what the first wrote goes, the two pan / zoom.
                                shell.publish(on_pen(PenEvent { phase: Phase::Cancel, samples: Vec::new(), eraser: false, barrel: false, button2: false, real: false }));
                                state.finger_pen = None;
                            }
                            touch::Event::FingerMoved { id, position } if state.finger_pen.is_some_and(|f| f.0 == id.0) => {
                                let since = state.finger_pen.expect("finger").1;
                                if let Some(f) = state.fingers.iter_mut().find(|f| f.0 == id.0) {
                                    f.1 = position;
                                }
                                shell.publish(on_pen(fe(Phase::Move, position, since)));
                                shell.capture_event();
                                return;
                            }
                            touch::Event::FingerLifted { id, position } | touch::Event::FingerLost { id, position } if state.finger_pen.is_some_and(|f| f.0 == id.0) => {
                                let since = state.finger_pen.take().expect("finger").1;
                                state.fingers.retain(|f| f.0 != id.0);
                                shell.publish(on_pen(fe(Phase::Up, position, since)));
                                shell.capture_event();
                                return;
                            }
                            _ => {}
                        }
                    }
                    self.touch_pan(state, *t, cam, bounds, shell);
                    return;
                }
                _ => {}
            }
        }
        // n0te Laptop on a touch screen: one finger pans, two pan and zoom (a tap follows a link).
        if let Event::Touch(t) = event {
            self.touch_pan(state, *t, cam, bounds, shell);
            return;
        }
        let mut fold = None;
        let next = match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.modifiers = *m;
                None
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => cursor.position_in(bounds).map(|pos| {
                let (dx, dy) = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => (x * LINE_PX, y * LINE_PX),
                    mouse::ScrollDelta::Pixels { x, y } => (x, y),
                };
                if state.modifiers.command() && !self.zoom_lock {
                    let factor = match *delta {
                        mouse::ScrollDelta::Lines { y, .. } => 1.15f32.powf(y),
                        mouse::ScrollDelta::Pixels { y, .. } => (y * 0.004).exp(),
                    };
                    let zoom = (cam.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
                    let anchor = Point::new(cam.x + pos.x / cam.zoom, cam.y + pos.y / cam.zoom);
                    Camera { x: anchor.x - pos.x / zoom, y: anchor.y - pos.y / zoom, zoom, ..cam }
                } else {
                    let (dx, dy) = if state.modifiers.shift() && dx == 0.0 { (dy, 0.0) } else { (dx, dy) };
                    Camera { x: cam.x - dx / cam.zoom, y: cam.y - dy / cam.zoom, ..cam }
                }
            }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left | mouse::Button::Middle)) => {
                if let Some(p) = cursor.position_over(bounds) {
                    state.drag = Some((p, p, false));
                    state.flick.start(std::time::Instant::now(), cam);
                    shell.capture_event();
                }
                None
            }
            // L held (n0te Laptop): the mouse is a laser pointer, on the page it started on.
            Event::Mouse(mouse::Event::CursorMoved { position }) if self.pages.own_laser.borrow().mouse && bounds.contains(*position) => {
                let at = cam.to_page(bounds, *position);
                let mut own = self.pages.own_laser.borrow_mut();
                let page = own.sheet_id.clone().filter(|_| own.lifted.is_none()).and_then(|id| self.pages.pages.iter().find(|p| p.placed.sheet_id == id).map(|p| p.placed.clone())).or_else(|| self.pages.sheet_at(at.x, at.y).cloned());
                if let Some(p) = page {
                    own.point(&p.sheet_id, at.x - p.rect.x0, at.y - p.rect.y0, laser_now());
                }
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => match state.drag {
                Some((start, last, moved)) => {
                    let moved = moved || position.distance(start) > 4.0;
                    state.drag = Some((start, *position, moved));
                    let d = *position - last;
                    moved.then(|| Camera { x: cam.x - d.x / cam.zoom, y: cam.y - d.y / cam.zoom, ..cam })
                }
                None => None,
            },
            Event::Mouse(mouse::Event::ButtonReleased(button @ (mouse::Button::Left | mouse::Button::Middle))) => {
                let drag = state.drag.take();
                // A drag let go in motion: the pages glide on.
                if let Some((_, _, true)) = drag
                    && let Some((vx, vy)) = state.flick.release(std::time::Instant::now())
                    && let Some(f) = &self.on_fling
                {
                    shell.publish(f(vx, vy));
                }
                if let Some((start, _, false)) = drag {
                    let at = cam.to_page(bounds, start);
                    let double = state.last_click.is_some_and(|(t, p)| t.elapsed().as_millis() < 400 && p.distance(at) * cam.zoom < 8.0);
                    state.last_click = if double { None } else { Some((std::time::Instant::now(), at)) };
                    let plot = if *button == mouse::Button::Left && self.on_plot.is_some() { self.pages.plot_at(at.x, at.y) } else { None };
                    let link = if *button == mouse::Button::Left && plot.is_none() { self.on_link.as_ref().and_then(|f| self.pages.link_at(at.x, at.y).map(f)) } else { None };
                    if let Some(m) = link {
                        state.last_click = None;
                        shell.publish(m);
                        shell.capture_event();
                    } else if let Some(h) = self.pages.header_at(at, cam.zoom) {
                        // A click on a group title folds/unfolds the group.
                        fold = Some(h.node.clone());
                    } else if let (Some(f), Some((sheet, id))) = (&self.on_plot, plot) {
                        // A click on a coordinate system edits it (a second one makes no text box).
                        state.last_click = None;
                        shell.publish(f(sheet, id));
                        shell.capture_event();
                    } else if double
                        && let (Some(f), Some(p)) = (&self.on_double, self.pages.sheet_at(at.x, at.y))
                        && !p.is_board()
                    {
                        shell.publish(f(p.sheet_id.clone(), at.x - p.rect.x0, at.y - p.rect.y0));
                    }
                }
                None
            }
            _ => None,
        };
        if let Some(node) = fold {
            shell.publish((self.on_fold)(node));
            shell.capture_event();
        }
        if let Some(c) = next {
            let c = self.pages.clamp(c);
            if c != cam {
                state.pending = Some((self.pages.id, self.camera, c));
                if state.drag.is_some() {
                    state.flick.push(std::time::Instant::now(), c);
                }
                shell.publish((self.on_camera)(c));
                self.moved(state, shell);
            }
            shell.capture_event();
        }
    }

    fn mouse_interaction(&self, tree: &widget::Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &iced::Renderer) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        match (state.drag, cursor.position_over(bounds)) {
            (Some((_, _, true)), _) => mouse::Interaction::Grabbing,
            (_, Some(p)) if self.pages.header_at(self.camera.to_page(bounds, p), self.camera.zoom).is_some() => mouse::Interaction::Pointer,
            (_, Some(p)) if self.on_plot.is_some() && {
                let at = self.camera.to_page(bounds, p);
                self.pages.plot_at(at.x, at.y).is_some()
            } =>
            {
                mouse::Interaction::Pointer
            }
            (_, Some(p)) if self.on_link.is_some() && {
                let at = self.camera.to_page(bounds, p);
                self.pages.link_at(at.x, at.y).is_some()
            } =>
            {
                mouse::Interaction::Pointer
            }
            (_, Some(_)) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let pages = self.pages;
        let cam = self.camera;
        let frame_no = pages.frame.get() + 1;
        pages.frame.set(frame_no);
        // The desk is the chrome tone, as on the tablet (the bars float on it in the surface
        // tone); light designs give each page a hairline, so white paper never melts into it (no
        // shadow: the software renderer draws shadows past the view's clip).
        renderer.fill_quad(renderer::Quad { bounds, ..Default::default() }, theme::p().chrome);
        if cam.viewport.width <= 0.0 {
            return;
        }
        let view = cam.view_rect();
        let label = |r: &mut iced::Renderer, content: String, at: Point, width: f32, color: Color, size: f32, font: iced::Font, align: text::Alignment| {
            r.fill_text(
                text::Text {
                    content,
                    bounds: Size::new(width, size * 1.6),
                    size: size.into(),
                    line_height: text::LineHeight::default(),
                    font,
                    align_x: align,
                    align_y: iced::alignment::Vertical::Top,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                },
                at,
                color,
                bounds,
            );
        };
        let slot = self.slot;
        let shown = pages.shown(&view);
        let visible: Vec<&Page> = shown.iter().map(|s| s.page).collect();
        let board = pages.board.is_some();
        // A board on its own: paper everywhere (a web page full screen: the desk around it).
        if board && pages.board_page().is_some_and(|p| p.placed.is_board()) {
            renderer.fill_quad(renderer::Quad { bounds, ..Default::default() }, theme::p().paper);
        }
        // The screen rectangle of a part (page-local `clip`) of a page drawn at `at`.
        let part_rect = |at: Point, clip: &Rect| Rectangle::new(Point::new(at.x + clip.x0 * cam.zoom, at.y + clip.y0 * cam.zoom), Size::new(clip.width() * cam.zoom, clip.height() * cam.zoom));
        // The part of the view on a page drawn at `origin` (page points), in its own points.
        let local = |origin: Point, shift: (f32, f32)| Rect { x0: view.x0 - origin.x - shift.0, y0: view.y0 - origin.y - shift.1, x1: view.x1 - origin.x - shift.0, y1: view.y1 - origin.y - shift.1 };
        // Draws `f` for each part of a page (clipped to it, its content moved), with where the
        // content's top-left lands and the part of the view on it.
        // (The moved part draws through caches of its own: one mesh drawn twice in a frame would
        // land where it was drawn last.)
        let parts = |r: &mut iced::Renderer, sh: &Shown, f: &mut dyn FnMut(&mut iced::Renderer, Point, Rect, Slot)| {
            let at = cam.to_screen(bounds, sh.origin.x, sh.origin.y);
            for (i, (clip, shift)) in sh.parts.iter().enumerate() {
                let slot = if i == 0 { slot } else { slot.moved() };
                let content = Point::new(at.x + shift.0 * cam.zoom, at.y + shift.1 * cam.zoom);
                let seen = local(sh.origin, *shift);
                match clip {
                    None => f(r, content, seen, slot),
                    Some(c) => {
                        let Some(area) = part_rect(at, c).intersection(&bounds) else { continue };
                        let seen = Rect { x0: seen.x0.max(c.x0 - shift.0), y0: seen.y0.max(c.y0 - shift.1), x1: seen.x1.min(c.x1 - shift.0), y1: seen.y1.min(c.y1 - shift.1) };
                        r.with_layer(area, |r| f(r, content, seen, slot));
                    }
                }
            }
        };
        // A page's ruling goes with its ink when nothing lies between them (no pictures, shown
        // whole): the paper's layer then has no meshes, and the GPU is spared the pass of the
        // triangles' antialiasing that each layer with meshes costs over the whole view.
        let ruling_with_ink = |sh: &Shown| sh.parts.len() == 1 && sh.parts[0].0.is_none() && sh.page.content(&pages.load).images.is_empty();
        // Three layers: paper (+ PDF images), then ink, then labels — within one layer iced
        // draws images after meshes, which would put the PDF over the ink.
        renderer.with_layer(bounds, |r| {
            for sh in &shown {
                let page = sh.page;
                page.last_frame.set(frame_no);
                let at = cam.to_screen(bounds, sh.origin.x, sh.origin.y);
                if let Some((w, h)) = sh.extent {
                    r.fill_quad(renderer::Quad { bounds: Rectangle::new(at, Size::new(w * cam.zoom, h * cam.zoom)), ..Default::default() }, theme::p().paper);
                }
                if !ruling_with_ink(sh) {
                    page.draw_pattern(r, at, &cam, slot, local(sh.origin, (0.0, 0.0)), sh.extent, frame_no);
                }
                let spec = sh.spec.as_ref().unwrap_or(&page.placed.spec);
                // The view as if the page were where it belongs (it may be shown moved).
                let (ox, oy) = (sh.origin.x - page.rect().x0, sh.origin.y - page.rect().y0);
                pages.draw_pdf_as(r, page, spec, at, &cam, &Rect { x0: view.x0 - ox, y0: view.y0 - oy, x1: view.x1 - ox, y1: view.y1 - oy }, bounds);
                if spec.gaps.is_empty() && sh.parts.len() == 1 && sh.parts[0].0.is_none() {
                    pages.draw_images(r, page, at, &cam, bounds);
                } else {
                    // Over the layers of a split PDF page's stretches.
                    r.with_layer(bounds, |r| parts(r, sh, &mut |r, at, _, _| pages.draw_images(r, page, at, &cam, bounds)));
                }
            }
        });
        renderer.with_layer(bounds, |r| {
            // Rulings that go with the ink (see above), under it.
            for sh in shown.iter().filter(|sh| ruling_with_ink(sh)) {
                let at = cam.to_screen(bounds, sh.origin.x, sh.origin.y);
                sh.page.draw_pattern(r, at, &cam, slot, local(sh.origin, (0.0, 0.0)), sh.extent, frame_no);
            }
            // Coordinate systems: ink under everything written (over the paper, PDF and images:
            // in the layer before, images go over meshes).
            for sh in &shown {
                if sh.page.plot_mesh(&pages.load, slot).is_none() {
                    continue;
                }
                parts(r, sh, &mut |r, at, _, slot| {
                    if matches!(r, iced::Renderer::Secondary(_)) {
                        // The software renderer: the coordinate systems drawn as ink.
                        let content = sh.page.content(&pages.load);
                        let ink: Vec<(ink::Brush, Vec<ink::InkPoint>)> = content.plots.iter().flat_map(n0te_core::plot::render_turned).collect();
                        let rect = sh.page.rect();
                        let mut frame = canvas::Frame::new(r, Size::new(rect.width(), rect.height()));
                        fill_ink(&mut frame, ink.iter().map(|(b, p)| (p.as_slice(), b)));
                        let geometry = frame.into_geometry();
                        r.with_translation(Vector::new(at.x, at.y), |r| {
                            r.with_transformation(Transformation::scale(cam.zoom), |r| r.draw_geometry(geometry));
                        });
                        return;
                    }
                    let Some(plots) = sh.page.plot_mesh(&pages.load, slot) else { return };
                    r.with_translation(Vector::new(at.x, at.y), |r| {
                        r.with_transformation(Transformation::scale(cam.zoom), |r| r.draw_mesh_cache(plots));
                    });
                });
            }
            for l in pages.live.borrow().values() {
                let Some(sh) = shown.iter().find(|s| s.page.placed.sheet_id == l.sheet_id) else { continue };
                let rect = sh.page.rect();
                let clip = if board { Rectangle::new(Point::new(-1e6, -1e6), Size::new(2e6, 2e6)) } else { Rectangle::new(Point::ORIGIN, Size::new(rect.width(), rect.height())) };
                if matches!(r, iced::Renderer::Secondary(_)) {
                    // The software renderer: the stroke being drawn as a filled outline.
                    let at = cam.to_screen(bounds, sh.origin.x, sh.origin.y);
                    let mut frame = canvas::Frame::new(r, clip.size());
                    frame.translate(Vector::new(-clip.x, -clip.y));
                    fill_ink(&mut frame, [(l.points.as_slice(), &l.brush)]);
                    let geometry = frame.into_geometry();
                    r.with_translation(Vector::new(at.x + clip.x * cam.zoom, at.y + clip.y * cam.zoom), |r| {
                        r.with_transformation(Transformation::scale(cam.zoom), |r| r.draw_geometry(geometry));
                    });
                    continue;
                }
                let Some(cache) = l.mesh(slot, clip) else { continue };
                let at = cam.to_screen(bounds, sh.origin.x, sh.origin.y);
                r.with_translation(Vector::new(at.x, at.y), |r| {
                    r.with_transformation(Transformation::scale(cam.zoom), |r| r.draw_mesh_cache(cache));
                });
            }
            // Laser pointers: everyone's, then this app's own on top.
            let now = laser_now();
            let mut own = pages.own_laser.borrow_mut();
            let (own_colour, own_dot) = (own.look.colour, own.look.style().dot);
            let own_looks: Vec<(String, u32, f32, n0te_core::laser::Look)> = own.looks(now).into_iter().map(|(s, l)| (s, own_colour, own_dot, l)).collect();
            drop(own);
            // Each pointer's strokes that stay (trails that stay) and its current one.
            let looks: Vec<(String, u32, f32, n0te_core::laser::Look)> =
                pages.lasers.borrow_mut().values_mut().flat_map(|m| m.replay.looks(now, m.style).0.into_iter().map(|l| (m.sheet_id.clone(), m.colour, m.style.dot, l)).collect::<Vec<_>>()).chain(own_looks).collect();
            for (sheet, colour, dot, look) in looks {
                let Some(sh) = shown.iter().find(|s| s.page.placed.sheet_id == sheet) else { continue };
                let Some(mesh) = laser_mesh(&look, colour, dot, cam.zoom) else { continue };
                let at = cam.to_screen(bounds, sh.origin.x, sh.origin.y);
                r.with_translation(Vector::new(at.x, at.y), |r| {
                    r.with_transformation(Transformation::scale(cam.zoom), |r| r.draw_mesh(mesh));
                });
            }
            let erasing = pages.erasing.borrow();
            let deadline = std::time::Instant::now() + INK_DRAW_BUDGET;
            for sh in &shown {
                let page = sh.page;
                let rect = page.rect();
                let clip = (!board).then(|| Rectangle::new(Point::ORIGIN, Size::new(rect.width(), rect.height())));
                parts(r, sh, &mut |r, at, seen, slot| page.draw_ink(r, at, &cam, slot, seen, &pages.load, erasing.get(&page.placed.sheet_id), clip, frame_no, deadline));
            }
        });
        // The magnifier shows a part of one page: no numbers, titles or marks.
        if self.fixed {
            pages.evict_stale();
            return;
        }
        if board {
            // Where the view is on the board, for a moment after it moved.
            let state = _tree.state.downcast_ref::<State>();
            if state.mini_until.is_some_and(|t| std::time::Instant::now() < t)
                && let Some(page) = pages.board_page()
            {
                renderer.with_layer(bounds, |r| draw_minimap(r, bounds, page, &pages.load, &view));
            }
            pages.evict_stale();
            return;
        }
        renderer.with_layer(bounds, |r| {
            for sh in &shown {
                let page = sh.page;
                let rect = page.rect();
                let at = cam.to_screen(bounds, sh.origin.x, sh.origin.y);
                // Number left of main pages, "3 L1" above side pages, BOARD over boards (small
                // and muted, as on the tablet).
                if cam.zoom >= 0.18 {
                    let p = &page.placed;
                    let color = theme::p().muted;
                    if p.side == 0 {
                        // Not when it would stick out of a narrow view (a pane of the split):
                        // the software renderer doesn't clip text to the view.
                        let x = at.x - 6.0 * cam.zoom.min(1.5) - 40.0;
                        if x >= bounds.x {
                            label(r, p.label(), Point::new(x, at.y + 1.0), 40.0, color, (10.0 * cam.zoom).clamp(9.0, 14.0), theme::MONO, text::Alignment::Right);
                        }
                    } else {
                        let w = rect.width() * cam.zoom;
                        label(r, p.label(), Point::new(at.x, at.y - 18.0), w, color, 11.0, theme::MONO, if p.side < 0 { text::Alignment::Left } else { text::Alignment::Right });
                    }
                    if p.is_board() {
                        label(r, "BOARD".into(), Point::new(at.x, at.y - 18.0), rect.width() * cam.zoom, theme::p().muted, 11.0, theme::MONO, text::Alignment::Right);
                    }
                }
            }
            // Group titles: fold mark, title, page count, a hairline (further down while space
            // goes into a page above).
            let header_shift = pages.header_shift();
            for h in pages.headers.iter().filter(|h| h.rect.intersects(&view)) {
                let dy = header_shift.filter(|(below, _)| h.rect.y0 >= *below).map_or(0.0, |(_, d)| d);
                let at = cam.to_screen(bounds, h.rect.x0, h.rect.y0 + dy);
                let hh = h.rect.height() * cam.zoom;
                let w = h.rect.width() * cam.zoom;
                let size = (15.0 * cam.zoom).clamp(9.0, 22.0);
                let y = at.y + (hh - size * 1.3) / 2.0;
                label(r, if h.collapsed { "▸".into() } else { "▾".into() }, Point::new(at.x, y), 20.0, theme::p().accent, size, theme::SANS_BOLD, text::Alignment::Left);
                let title = if h.title.trim().is_empty() { tr("Gruppe").to_string() } else { h.title.clone() };
                label(r, format!("{title}   {}", h.count), Point::new(at.x + size * 1.4, y), w - size * 1.4, theme::p().text, size, theme::SANS_BOLD, text::Alignment::Left);
                r.fill_quad(renderer::Quad { bounds: Rectangle::new(Point::new(at.x, at.y + hh - 1.0), Size::new(w, 1.0)), ..Default::default() }, theme::p().border);
            }
            // Other devices: their view as a frame, their laser pointer as a red dot.
            for m in pages.remote.borrow().iter() {
                let Some(page) = pages.pages.iter().find(|p| p.placed.sheet_id == m.sheet_id) else { continue };
                let o = page.rect();
                let a = cam.to_screen(bounds, o.x0 + m.rect.x0, o.y0 + m.rect.y0);
                let b = cam.to_screen(bounds, o.x0 + m.rect.x1, o.y0 + m.rect.y1);
                let frame = Rectangle::new(a, Size::new((b.x - a.x).max(4.0), (b.y - a.y).max(4.0)));
                if pages.show_remote_frame.get() {
                    r.fill_quad(
                        renderer::Quad { bounds: frame, border: iced::Border { color: theme::alpha(theme::p().accent, 0.8), width: 2.0, radius: 4.0.into() }, ..Default::default() },
                        Color::TRANSPARENT,
                    );
                    label(r, m.name.to_uppercase(), Point::new(frame.x + 4.0, frame.y + 4.0), 200.0, theme::p().accent, 10.0, theme::MONO_BOLD, text::Alignment::Left);
                }
                if let Some((x, y)) = m.laser {
                    let c = cam.to_screen(bounds, o.x0 + x, o.y0 + y);
                    r.fill_quad(
                        renderer::Quad { bounds: Rectangle::new(Point::new(c.x - 7.0, c.y - 7.0), Size::new(14.0, 14.0)), border: iced::Border { radius: 7.0.into(), ..Default::default() }, ..Default::default() },
                        Color { a: 0.9, ..argb(m.laser_colour) },
                    );
                }
            }
            // The spot just jumped to: an accent box around it that fades.
            if let Some(f) = pages.flash.as_ref().filter(|f| !f.done())
                && let Some(page) = visible.iter().find(|p| p.placed.sheet_id == f.sheet_id)
            {
                let o = page.rect();
                let pad = (4.0 * cam.zoom).max(3.0);
                let a = cam.to_screen(bounds, o.x0 + f.rect.x0, o.y0 + f.rect.y0);
                let b = cam.to_screen(bounds, o.x0 + f.rect.x1, o.y0 + f.rect.y1);
                let spot = Rectangle::new(Point::new(a.x - pad, a.y - pad), Size::new((b.x - a.x).max(2.0) + 2.0 * pad, (b.y - a.y).max(2.0) + 2.0 * pad));
                let k = f.strength();
                r.fill_quad(
                    renderer::Quad { bounds: spot, border: iced::Border { color: theme::alpha(theme::p().accent, 0.9 * k), width: 2.0, radius: 4.0.into() }, ..Default::default() },
                    theme::alpha(theme::p().accent, 0.22 * k),
                );
            }
        });
        pages.evict_stale();
    }
}

impl<'a, Message: 'a> From<PageView<'a, Message>> for Element<'a, Message> {
    fn from(v: PageView<'a, Message>) -> Self {
        Element::new(v)
    }
}

fn at_of(b: Rectangle) -> Point {
    Point::new(b.x, b.y)
}

/// A text's first line with something in it, Markdown marks ("# ", "- ", "> ") left out, at
/// most 60 characters.
pub fn first_line(body: &str) -> Option<String> {
    body.lines().map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', ' ']).trim()).find(|l| !l.is_empty()).map(|l| l.chars().take(60).collect())
}

/// A page as a small picture (the outline): paper, PDF, pictures, coordinate systems and ink,
/// drawn from the same page data as the canvas (its ink as a coarse mesh of its own, built
/// once and again only after the sheet changed). Nothing is read or built while it is out of
/// view. A board is a dotted frame.
pub struct Thumb<'a> {
    pages: &'a Pages,
    index: usize,
    width: f32,
    current: bool,
}

/// Page `index` of the layout `width` wide (as tall as its shape says); `current`: outlined in
/// the accent.
pub fn thumb(pages: &Pages, index: usize, width: f32, current: bool) -> Thumb<'_> {
    Thumb { pages, index, width, current }
}

impl Thumb<'_> {
    fn height(&self) -> f32 {
        thumb_height(self.pages, self.index, self.width)
    }
}

/// How tall the small picture of page `index` is at `width` (its shape; boards 4:3).
pub fn thumb_height(pages: &Pages, index: usize, width: f32) -> f32 {
    let r = pages.pages[index].rect();
    let aspect = if pages.pages[index].placed.is_board() { 0.75 } else { (r.height() / r.width().max(1.0)).clamp(0.3, 1.8) };
    (width * aspect).round()
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Thumb<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width), Length::Fixed(self.height()))
    }
    fn layout(&mut self, _tree: &mut widget::Tree, _renderer: &iced::Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.width, self.height()))
    }
    fn update(&mut self, _tree: &mut widget::Tree, event: &Event, layout: Layout<'_>, _cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        // As a frame begins: its time for pictures starts, and a picture in view still to be
        // made asks for the next frame (it is made while drawing, as time allows).
        if let Event::Window(iced::window::Event::RedrawRequested(at)) = event {
            crate::inkpic::frame_begins(*at);
            self.pages.absorb();
            let b = layout.bounds();
            let page = &self.pages.pages[self.index];
            if b.intersects(viewport) && !page.placed.is_board() && page.picture_pending(self.picture_px(b)) {
                shell.request_redraw();
            }
        }
    }
    fn draw(&self, _tree: &widget::Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        use iced::advanced::image::{FilterMethod, Image, Renderer as _};
        let b = layout.bounds();
        let Some(clip) = b.intersection(viewport) else { return };
        let pages = self.pages;
        let page = &pages.pages[self.index];
        let rect = page.rect();
        let board = page.placed.is_board();
        let zoom = b.width / rect.width().max(1.0);
        let cam = Camera { x: rect.x0, y: rect.y0, zoom, viewport: b.size(), origin: at_of(b) };
        let at = at_of(b);
        // One layer of quads and images (no triangles: those cost a pass of their own each): the
        // paper, a PDF page and pictures on it, then coordinate systems and ink as one picture.
        renderer.with_layer(clip, |r| {
            r.fill_quad(renderer::Quad { bounds: b, ..Default::default() }, if board { theme::p().surface_2 } else { theme::p().paper });
            if board {
                let dots = 5.0;
                let mut y = b.y + dots;
                while y < b.y + b.height {
                    let mut x = b.x + dots;
                    while x < b.x + b.width {
                        r.fill_quad(renderer::Quad { bounds: Rectangle::new(Point::new(x, y), Size::new(1.0, 1.0)), ..Default::default() }, theme::p().muted);
                        x += dots * 2.0;
                    }
                    y += dots * 2.0;
                }
            } else {
                // A page not read yet comes from the reader's thread (its pictures with it):
                // reading it here would hold up the frame.
                let unread = pages.fetch_later(page);
                pages.draw_pdf(r, page, at, &cam, &rect, clip);
                if !unread {
                    pages.draw_images(r, page, at, &cam, clip);
                }
                if let Some(pic) = pages.picture(page, (rect.width(), b.height / zoom.max(1e-6)), self.picture_px(b), unread) {
                    r.draw_image(Image::new(pic).filter_method(FilterMethod::Linear), b, clip);
                }
            }
        });
        renderer.with_layer(clip, |r| {
            let (line, width) = if self.current { (theme::p().accent, 2.0) } else { (theme::p().border, 1.0) };
            r.fill_quad(renderer::Quad { bounds: b, border: iced::Border { color: line, width, radius: 2.0.into() }, ..Default::default() }, Color::TRANSPARENT);
        });
    }
}

impl Thumb<'_> {
    /// The picture's size in pixels for bounds `b` (see [`crate::inkpic::DENSITY`]).
    fn picture_px(&self, b: Rectangle) -> (u32, u32) {
        ((b.width * crate::inkpic::DENSITY).round().max(1.0) as u32, (b.height * crate::inkpic::DENSITY).round().max(1.0) as u32)
    }
}

impl<'a, Message: 'a> From<Thumb<'a>> for Element<'a, Message> {
    fn from(t: Thumb<'a>) -> Self {
        Element::new(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flick_glides_with_the_speed_of_its_last_moments() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let cam = |x: f32, y: f32, zoom: f32| Camera { x, y, zoom, ..Camera::default() };
        // 10 page points every 10 ms at zoom 2: 2000 screen px/s to the right.
        let mut f = Flick::default();
        f.start(ms(0), cam(0.0, 0.0, 2.0));
        for i in 1..=6 {
            f.push(ms(i * 10), cam(i as f32 * 10.0, 0.0, 2.0));
        }
        let (vx, vy) = f.release(ms(65)).expect("glides");
        assert!((vx - 2000.0).abs() < 1.0 && vy.abs() < 0.01, "({vx}, {vy})");
        assert!(f.release(ms(66)).is_none(), "once");
        // Rested before the lift, slow, or zooming: no glide.
        f.start(ms(0), cam(0.0, 0.0, 1.0));
        f.push(ms(10), cam(0.0, 50.0, 1.0));
        assert!(f.release(ms(200)).is_none(), "rested");
        f.start(ms(0), cam(0.0, 0.0, 1.0));
        f.push(ms(40), cam(0.0, 4.0, 1.0));
        assert!(f.release(ms(45)).is_none(), "slow (100 px/s)");
        f.start(ms(0), cam(0.0, 0.0, 1.0));
        f.push(ms(10), cam(20.0, 0.0, 1.2));
        assert!(f.release(ms(15)).is_none(), "zoomed");
        // Only the last moments count: a slow start, a fast end; capped.
        f.start(ms(0), cam(0.0, 0.0, 1.0));
        f.push(ms(200), cam(0.0, 1.0, 1.0));
        f.push(ms(210), cam(0.0, 201.0, 1.0));
        let (_, vy) = f.release(ms(212)).expect("glides");
        assert_eq!(vy, 8000.0, "capped");
        // Moves coming slowly (a busy machine: 150 ms apart): the last two give the speed.
        f.start(ms(0), cam(0.0, 0.0, 1.0));
        f.push(ms(150), cam(0.0, 150.0, 1.0));
        f.push(ms(300), cam(0.0, 450.0, 1.0));
        let (_, vy) = f.release(ms(305)).expect("glides");
        assert!((vy - 2000.0).abs() < 1.0, "{vy}");
    }

    /// The area the triangles of the first mesh cover, counted once per triangle (overlaps twice).
    fn painted_area(meshes: &[Mesh]) -> f32 {
        let Some(Mesh::Solid { buffers, .. }) = meshes.first() else { return 0.0 };
        buffers
            .indices
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| buffers.vertices[i as usize].position);
                ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
            })
            .sum()
    }

    #[test]
    fn a_highlighter_stroke_is_no_darker_where_it_crosses_itself() {
        // Right along a line and back over it: the same strip twice.
        let back_and_forth: Vec<ink::InkPoint> = (0..=40).chain((0..40).rev()).enumerate().map(|(k, i)| ink::InkPoint { x: 100.0 + i as f32 * 5.0, y: 100.0, pressure: 0.5, t_ms: k as u32 * 8 }).collect();
        let marker = ink::Brush { width: 12.0, thinning: 0.0, color: 0x66FF_EB3B, kind: ink::KIND_MARKER };
        let flat = painted_area(&ink_meshes_of([(back_and_forth.as_slice(), &marker)], 1, Rectangle::with_size(Size::INFINITE)));
        let strip = painted_area(&ink_meshes_of([(back_and_forth.as_slice(), &ink::Brush { kind: ink::KIND_PEN, ..marker })], 1, Rectangle::with_size(Size::INFINITE)));
        // 200 pt long, 12 wide, round ends: about 2500 pt² once.
        assert!((2300.0..2800.0).contains(&flat), "flat {flat}");
        assert!(strip > flat * 1.7, "the strip paints it twice: {strip} vs {flat}");
        // Two strokes over each other still darken (two meshes' worth of triangles).
        let line: Vec<ink::InkPoint> = (0..=40).map(|i| ink::InkPoint { x: 100.0 + i as f32 * 5.0, y: 100.0, pressure: 0.5, t_ms: i * 8 }).collect();
        let two = painted_area(&ink_meshes_of([(line.as_slice(), &marker), (line.as_slice(), &marker)], 1, Rectangle::with_size(Size::INFINITE)));
        assert!(two > flat * 1.7, "{two}");
    }

    #[test]
    fn a_group_title_folds_also_when_missed_by_a_little() {
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect { x0, y0, x1, y1 };
        let placed = |id: &str, y0: f32| Placed { sheet_id: id.into(), node: id.into(), main_node: id.into(), spec: SheetSpec::a4(Background::Blank), rect: r(0.0, y0, 595.0, y0 + 842.0), side: 0, number: 1 };
        let header = Header { node: "g".into(), title: "Kapitel".into(), depth: 0, collapsed: false, count: 1, rect: r(0.0, 900.0, 297.5, 934.0) };
        let layout = nl::Layout { sheets: vec![placed("a", 0.0), placed("b", 944.0)], headers: vec![header], ..Default::default() };
        let pages = Pages::new(layout, Box::new(|_, _, _| SheetContent::default()), None);
        let at = |x: f32, y: f32| pages.header_node_at(Point::new(x, y), 0.5);
        assert_eq!(at(100.0, 910.0).as_deref(), Some("g"), "on the title");
        assert_eq!(at(500.0, 910.0).as_deref(), Some("g"), "the row's right half");
        assert_eq!(at(100.0, 860.0).as_deref(), Some("g"), "just above it, in the gap");
        assert_eq!(at(-20.0, 920.0).as_deref(), Some("g"), "just left of it");
        assert_eq!(at(100.0, 800.0), None, "on the page above: that writes");
        assert_eq!(at(100.0, 960.0), None, "on the page below");
    }

    #[test]
    fn live_stroke_stays_until_the_sheet_holds_it() {
        let brush = ink::Brush { width: 1.0, thinning: 0.6, color: 0xFF11_1111, kind: 0 };
        let pts = |x: f32| (0..20).map(|i| ink::InkPoint { x: x + i as f32 * 3.0, y: 100.0 + (i % 3) as f32, pressure: 0.5, t_ms: i * 8 }).collect::<Vec<_>>();
        let live = LiveInk { sheet_id: "s".into(), brush, points: pts(50.0), done: Some(std::time::Instant::now()), ..Default::default() };
        let stored = |x: f32, color: u32| Stroke { id: "a".into(), brush: ink::Brush { color, ..brush }, bounds: Rect::new(x - 0.6, 99.4, x + 57.6, 102.6), points: pts(x) };
        // The earlier save had only another stroke: keep the live one.
        assert!(!stored_has(&[stored(300.0, brush.color)], &live));
        // Same place, other colour: not it.
        assert!(!stored_has(&[stored(50.0, 0xFFD7_1921)], &live));
        // The save with it: drop the live copy.
        assert!(stored_has(&[stored(300.0, brush.color), stored(50.0, brush.color)], &live));
    }

    #[test]
    fn pdf_pages_split_where_space_was_inserted() {
        let pdf = SheetSpec { pdf: Some(("b".repeat(64), 0)), ..SheetSpec::a4(Background::Blank) };
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect { x0, y0, x1, y1 };
        // Without gaps: the whole page, as always (the visible part as it is).
        let view = r(100.0, 200.0, 595.0, 500.0);
        assert_eq!(pdf_parts(&pdf, view), vec![PdfPart { src: r(0.0, 0.0, 595.0, 842.0), visible: Some(view), dst: r(0.0, 0.0, 595.0, 842.0), shift: 0.0 }]);

        // 100 pt inserted at 300: the PDF above stays, the rest goes 100 pt down.
        let split = SheetSpec { height: 942.0, gaps: vec![(300.0, 100.0)], ..pdf.clone() };
        let all = pdf_parts(&split, r(0.0, 0.0, 595.0, 942.0));
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].src, all[0].dst, all[0].shift), (r(0.0, 0.0, 595.0, 300.0), r(0.0, 0.0, 595.0, 300.0), 0.0));
        assert_eq!((all[1].src, all[1].dst, all[1].shift), (r(0.0, 300.0, 595.0, 842.0), r(0.0, 400.0, 595.0, 942.0), 100.0));
        // Sharp tiles only for what is in view, in PDF points: the view 350..600 shows the blank
        // space and the PDF from 300 (page 400) to 500 (page 600).
        let part = pdf_parts(&split, r(0.0, 350.0, 595.0, 600.0));
        assert_eq!(part.len(), 1, "the band above is out of view: {part:?}");
        assert_eq!((part[0].visible, part[0].shift), (Some(r(0.0, 300.0, 595.0, 500.0)), 100.0));
        assert!(pdf_parts(&split, r(0.0, 320.0, 595.0, 380.0)).is_empty(), "only blank space in view");
        let top = pdf_parts(&split, r(50.0, 100.0, 200.0, 350.0));
        assert_eq!((top.len(), top[0].visible), (1, Some(r(50.0, 100.0, 200.0, 300.0))));

        // Space at the very top: the whole PDF moves down, nothing is drawn above it.
        let at_top = SheetSpec { height: 892.0, gaps: vec![(0.0, 50.0)], ..pdf.clone() };
        let p = pdf_parts(&at_top, r(0.0, 0.0, 595.0, 892.0));
        assert_eq!((p.len(), p[0].src, p[0].dst), (1, r(0.0, 0.0, 595.0, 842.0), r(0.0, 50.0, 595.0, 892.0)));
    }

    #[test]
    fn a_resized_view_keeps_the_page_size_and_a_fitting_page_fits() {
        let cam = Camera { x: -100.0, y: 300.0, zoom: 1.0, viewport: Size::new(800.0, 600.0), origin: Point::ORIGIN };
        // Wider: the page stays as big, the middle stays in the middle, the top at the top.
        let wide = resized(cam, Size::new(1200.0, 600.0), 643.0);
        assert_eq!((wide.zoom, wide.x + 600.0, wide.y), (1.0, cam.x + 400.0, 300.0));
        // Narrower than the page that fitted: it shrinks to the width, still centred.
        let narrow = resized(cam, Size::new(400.0, 600.0), 643.0);
        assert!((narrow.zoom - 400.0 / 643.0).abs() < 1e-5);
        assert!((narrow.x + 200.0 / narrow.zoom - (cam.x + 400.0)).abs() < 1e-3);
        assert!((narrow.y + 80.0 / narrow.zoom - (cam.y + 80.0)).abs() < 1e-3, "near the top stays near the top");
        // Zoomed in past the width: the page keeps its size when the view gets narrower.
        let close = Camera { zoom: 2.0, ..cam };
        assert_eq!(resized(close, Size::new(400.0, 600.0), 643.0).zoom, 2.0);
        // Taller or shorter only: nothing moves.
        let short = resized(cam, Size::new(800.0, 500.0), 643.0);
        assert_eq!((short.x, short.y, short.zoom), (cam.x, cam.y, cam.zoom));
    }

    #[test]
    fn lod_is_next_power_of_two() {
        assert_eq!(lod_for(1.0), 1.0);
        assert_eq!(lod_for(1.01), 2.0);
        assert_eq!(lod_for(0.5), 0.5);
        assert_eq!(lod_for(100.0), 8.0);
    }

    #[test]
    fn argb_unpacks() {
        let c = argb(0xFFD71921);
        assert!((c.r - 215.0 / 255.0).abs() < 1e-6 && (c.a - 1.0).abs() < 1e-6);
    }

    #[test]
    fn only_the_tiles_in_view_are_drawn() {
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect { x0, y0, x1, y1 };
        // A 2 m page at 400 % (level 4: tiles of 256 pt): a view of 350 × 225 pt touches a few
        // tiles, never the hundreds the page has.
        let big = Some((5669.0, 5669.0));
        assert_eq!(tiles_in(r(1000.0, 2000.0, 1350.0, 2225.0), big, 256.0), vec![(3, 7), (4, 7), (5, 7), (3, 8), (4, 8), (5, 8)]);
        assert_eq!(tiles_in(r(0.0, 0.0, 200.0, 200.0), big, 256.0), vec![(0, 0)]);
        // Exactly on an edge: the tile beyond it isn't touched.
        assert_eq!(tiles_in(r(0.0, 0.0, 256.0, 256.0), big, 256.0), vec![(0, 0)]);
        // The view off the page or around it: only the page's tiles.
        assert!(tiles_in(r(-500.0, -500.0, -10.0, -10.0), big, 256.0).is_empty());
        assert_eq!(tiles_in(r(-500.0, -500.0, 10.0, 10.0), Some((595.0, 842.0)), 1024.0), vec![(0, 0)]);
        // A board on its own: endless, tiles left of and above its corner too.
        assert_eq!(tiles_in(r(-10.0, -10.0, 10.0, 10.0), None, 512.0), vec![(-1, -1), (0, -1), (-1, 0), (0, 0)]);
        // The last tile ends with the paper.
        assert_eq!(tile_rect(22, 22, 256.0, big), r(5632.0, 5632.0, 5669.0, 5669.0));
        assert_eq!(tile_rect(-1, 0, 512.0, None), r(-512.0, 0.0, 0.0, 512.0));
        // A broken camera (far too many tiles) draws none rather than hang.
        assert!(tiles_in(r(0.0, 0.0, 1e7, 1e7), None, 1.0).is_empty());
    }

    #[test]
    fn a_tiles_ruling_is_the_pages_ruling_there() {
        // Lines from the second step on, inside the tile (and its line width), up to the page end.
        let at: Vec<f32> = ticks(20.0, 40.0, 842.0, 95.0, 205.0).collect();
        assert_eq!(at, vec![100.0, 120.0, 140.0, 160.0, 180.0, 200.0]);
        assert_eq!(ticks(20.0, 40.0, 842.0, -5.0, 45.0).collect::<Vec<_>>(), vec![40.0]);
        assert_eq!(ticks(20.0, 20.0, 842.0, 830.0, 900.0).collect::<Vec<_>>(), vec![840.0]);
        // Endless dots: negative positions too.
        assert_eq!(ticks(24.0, f32::NEG_INFINITY, f32::INFINITY, -50.0, 0.0).collect::<Vec<_>>(), vec![-48.0, -24.0, 0.0]);
    }

    #[test]
    fn strokes_go_into_cells_by_their_middle() {
        assert_eq!(cell_of(&Rect::new(10.0, 10.0, 100.0, 40.0)), (0, 0));
        assert_eq!(cell_of(&Rect::new(500.0, 10.0, 600.0, 40.0)), (1, 0), "middle at 550");
        assert_eq!(cell_of(&Rect::new(-30.0, -30.0, -10.0, -10.0)), (-1, -1));
        // Thinning keeps the ends and drops samples closer than the tolerance.
        let pts: Vec<ink::InkPoint> = (0..11).map(|i| ink::InkPoint { x: i as f32 * 0.3, y: 0.0, pressure: 0.5, t_ms: i }).collect();
        let mut buf = Vec::new();
        let d = decimate(&pts, 1.0, &mut buf);
        assert_eq!((d[0].x, d[d.len() - 1].x), (0.0, 3.0));
        assert!(d.windows(2).take(d.len() - 2).all(|w| w[1].x - w[0].x >= 1.0 - 1e-5));
        assert_eq!(decimate(&pts, 0.0, &mut buf).len(), 11);
    }

    #[test]
    fn a_page_reads_just_what_changed_and_rebuilds_just_those_cells() {
        let sheet = n0te_core::sheet::Sheet::create(7).unwrap();
        let brush = ink::Brush::default();
        let word = |x: f32, y: f32| (0..20).map(|i| ink::InkPoint { x: x + i as f32, y: y + (i % 3) as f32, pressure: 0.5, t_ms: i }).collect::<Vec<_>>();
        let far = sheet.add_stroke(brush, &word(1500.0, 1500.0)).unwrap();
        sheet.add_stroke(brush, &word(100.0, 100.0)).unwrap();
        let none = |_: &n0te_core::sheet::ImageObj| None;
        let first = SheetContent::read(&sheet, None, none);
        assert_eq!(first.strokes.len(), 2);
        let near = sheet.add_stroke(brush, &word(140.0, 100.0)).unwrap();
        let second = SheetContent::read(&sheet, Some(&first), none);
        assert_eq!(second.strokes.len(), 3);
        // The far stroke wasn't decoded again: the same one.
        let same = |c: &SheetContent| c.strokes.iter().find(|s| s.id == far).cloned().unwrap();
        assert!(Rc::ptr_eq(&same(&first), &same(&second)));
        assert!(second.strokes.iter().any(|s| s.id == near));

        // Cells: only the near cell's mesh is built again.
        let page = Page::new(Placed { sheet_id: "s".into(), node: "n".into(), main_node: "n".into(), spec: SheetSpec { width: 2000.0, height: 2000.0, ..SheetSpec::a4(Background::Blank) }, rect: Rect::new(0.0, 0.0, 2000.0, 2000.0), side: 0, number: 1 });
        let loads = Rc::new(Cell::new(0));
        let (c1, c2) = (Rc::new(first), Rc::new(second));
        let count = loads.clone();
        let load: Loader = Box::new(move |_, _, _| {
            count.set(count.get() + 1);
            SheetContent { strokes: Vec::new(), ..Default::default() }
        });
        *page.content.borrow_mut() = Some(c1.clone());
        let cam = Camera { x: 0.0, y: 0.0, zoom: 1.0, viewport: Size::new(2000.0, 2000.0), origin: Point::ORIGIN };
        let view = Rect::new(0.0, 0.0, 2000.0, 2000.0);
        let clip = Some(Rectangle::new(Point::ORIGIN, Size::new(2000.0, 2000.0)));
        assert!(page.prepare_ink(&cam, Slot::Main, view, &load, None, clip, std::time::Instant::now() + std::time::Duration::from_secs(5)));
        let mesh_of = |cell: (i32, i32)| page.cells.borrow().map[&cell].meshes[0].3.clone();
        let (near0, far0) = (mesh_of((0, 0)), mesh_of((2, 2)));
        *page.content.borrow_mut() = Some(c2);
        page.generation.set(next_generation());
        assert!(page.prepare_ink(&cam, Slot::Main, view, &load, None, clip, std::time::Instant::now() + std::time::Duration::from_secs(5)));
        // The cell with the new stroke keeps its mesh; the new stroke gets one of its own.
        assert_eq!(mesh_of((0, 0)).id(), near0.id(), "the cell with the new stroke keeps its mesh");
        {
            let cells = page.cells.borrow();
            let c = &cells.map[&(0, 0)];
            assert_eq!(c.tail.len(), 1, "the new stroke is its tail");
            assert_eq!(c2_id(&page, c.tail[0]), near);
            assert_eq!(c.tail_meshes.len(), 1, "with a mesh of its own");
        }
        assert_eq!(mesh_of((2, 2)).id(), far0.id(), "the other keeps its mesh");
        assert_eq!(loads.get(), 0, "nothing read from disk");
        // A zoom past the cell's level builds it anew, the tail taken in.
        let far_cam = Camera { zoom: 0.2, ..cam };
        assert!(page.prepare_ink(&far_cam, Slot::Main, view, &load, None, clip, std::time::Instant::now() + std::time::Duration::from_secs(5)));
        {
            let cells = page.cells.borrow();
            let c = &cells.map[&(0, 0)];
            assert!(c.tail.is_empty() && c.tail_meshes.is_empty(), "the tail went into the cell");
            assert_eq!(c.members.len(), 2, "whose mesh now shows both strokes");
        }
        // Out of view: not built at all; a deadline gone: nothing built, not complete.
        let page2 = Page::new(page.placed.clone());
        *page2.content.borrow_mut() = Some(c1);
        assert!(page2.prepare_ink(&cam, Slot::Main, Rect::new(0.0, 0.0, 600.0, 600.0), &load, None, clip, std::time::Instant::now() + std::time::Duration::from_secs(5)));
        assert!(page2.cells.borrow().map[&(2, 2)].meshes.is_empty());
        assert!(!page2.prepare_ink(&cam, Slot::Main, view, &load, None, clip, std::time::Instant::now()));
    }

    /// The id of the content's stroke `i` on `page`.
    fn c2_id(page: &Page, i: usize) -> String {
        page.content.borrow().as_ref().expect("content").strokes[i].id.clone()
    }

    #[test]
    fn a_changed_or_erased_stroke_builds_its_cell_anew() {
        let brush = ink::Brush::default();
        let stroke = |id: &str, x: f32| Rc::new(Stroke { id: id.into(), brush, bounds: Rect::new(x, 100.0, x + 20.0, 103.0), points: (0..20).map(|i| ink::InkPoint { x: x + i as f32, y: 100.0 + (i % 3) as f32, pressure: 0.5, t_ms: i }).collect() });
        let page = Page::new(Placed { sheet_id: "s".into(), node: "n".into(), main_node: "n".into(), spec: SheetSpec::a4(Background::Blank), rect: Rect::new(0.0, 0.0, 595.0, 842.0), side: 0, number: 1 });
        let load: Loader = Box::new(|_, _, _| SheetContent::default());
        let cam = Camera { x: 0.0, y: 0.0, zoom: 1.0, viewport: Size::new(595.0, 842.0), origin: Point::ORIGIN };
        let view = Rect::new(0.0, 0.0, 595.0, 842.0);
        let clip = Some(Rectangle::new(Point::ORIGIN, Size::new(595.0, 842.0)));
        let later = || std::time::Instant::now() + std::time::Duration::from_secs(5);
        let (a, b) = (stroke("a", 100.0), stroke("b", 140.0));
        let show = |strokes: Vec<Rc<Stroke>>, erasing: Option<&Erasing>| {
            *page.content.borrow_mut() = Some(Rc::new(SheetContent { strokes, ..Default::default() }));
            page.generation.set(next_generation());
            assert!(page.prepare_ink(&cam, Slot::Main, view, &load, erasing, clip, later()));
            let cells = page.cells.borrow();
            let c = &cells.map[&(0, 0)];
            (c.meshes[0].3.id(), c.tail.len())
        };
        let (m0, _) = show(vec![a.clone(), b.clone()], None);
        // b changed (a new version of it, as after a move): the cell is built again.
        let b2 = Rc::new(Stroke { bounds: Rect::new(150.0, 100.0, 170.0, 103.0), ..(*b).clone() });
        let (m1, tail) = show(vec![a.clone(), b2.clone()], None);
        assert_ne!(m1, m0, "a changed stroke builds the cell again");
        assert_eq!(tail, 0);
        // A stroke gone: built again too.
        let (m2, tail) = show(vec![a.clone()], None);
        assert_ne!(m2, m1, "a stroke gone builds the cell again");
        assert_eq!(tail, 0);
        // Someone erasing: no tail either.
        let erasing = Erasing { hidden: std::iter::once("a".to_string()).collect(), ..Default::default() };
        let (_, tail) = show(vec![a.clone(), b.clone()], Some(&erasing));
        assert_eq!(tail, 0, "while erasing, cells are built whole");
    }

    #[test]
    fn pencil_strokes_become_three_bands() {
        let pts: Vec<ink::InkPoint> = (0..10).map(|i| ink::InkPoint { x: i as f32 * 3.0, y: 5.0, pressure: 0.5, t_ms: i * 8 }).collect();
        let pen = Stroke { id: "a".into(), brush: ink::Brush::default(), bounds: Rect::EMPTY, points: pts.clone() };
        let pencil = Stroke { brush: ink::Brush { kind: KIND_PENCIL, ..ink::Brush::default() }, ..pen.clone() };
        let clip = Rectangle::new(Point::ORIGIN, Size::new(100.0, 100.0));
        let count = |m: &[Mesh]| match &m[0] { Mesh::Solid { buffers, .. } => buffers.vertices.len(), _ => 0 };
        let one = count(&ink_meshes(&[pen], 1, clip));
        let three = count(&ink_meshes(&[pencil], 1, clip));
        assert!(three > one * 2, "pencil: outline + middle band + core");
    }

    #[test]
    fn a_frame_hands_the_gpu_only_so_much_new_ink() {
        let mesh = |indices: usize| {
            let m = Mesh::Solid { buffers: Indexed { vertices: Vec::new(), indices: vec![0; indices] }, transformation: Transformation::IDENTITY, clip_bounds: Rectangle::new(Point::ORIGIN, Size::new(1.0, 1.0)) };
            mesh::Cache::new(Arc::from(vec![m]))
        };
        // Built without a frame (no redraw event): never held back.
        UPLOAD.with(|u| u.set((None, 0)));
        assert!(upload_room());
        let t = std::time::Instant::now();
        upload_frame(t);
        assert!(upload_room());
        uploaded(&mesh(UPLOAD_BUDGET / 2));
        assert!(upload_room(), "half of it is left");
        uploaded(&mesh(UPLOAD_BUDGET / 2));
        assert!(!upload_room(), "spent, with what every mesh costs on top");
        upload_frame(t);
        assert!(!upload_room(), "the same frame again gets nothing new");
        upload_frame(t + std::time::Duration::from_millis(16));
        assert!(upload_room(), "the next frame has a whole budget");
    }
}

/// pkg2 V: a video object's box on its page (a chip's from its text box, a still's or frame's
/// from its picture).
fn video_box(c: &SheetContent, r: &n0te_core::video::VideoRef) -> Option<Rect> {
    match r.kind {
        n0te_core::video::RefKind::Chip => c.texts.iter().find(|t| t.id == r.id).map(|t| {
            let (w, h) = n0te_core::video::chip_box(r.t);
            let k = t.size / n0te_core::video::CHIP_SIZE;
            Rect { x0: t.x, y0: t.y, x1: t.x + w * k, y1: t.y + h * k }
        }),
        _ => c.images.iter().find(|(i, _)| i.id == r.id).map(|(i, _)| Rect { x0: i.x, y0: i.y, x1: i.x + i.w, y1: i.y + i.h }),
    }
}
