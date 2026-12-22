//! The notebook index: a tree of groups and sheets.
//!
//! - The main column is the ordered children of the root; a **group** is a collapsible node
//!   whose children are more groups or sheets (e.g. "Wöchentliche Aufgaben" > "Week01").
//! - A **sheet** node's own children are its **side sheets**, each marked `left` or `right`
//!   (ordered outward from the main sheet).
//! - Each sheet's content lives in its own document ([`crate::sheet::Sheet`]), loaded lazily.

use loro::{ExportMode, LoroDoc, LoroMap, LoroTree, LoroValue, TreeID, TreeParentId, ValueOrContainer, VersionVector};

use crate::error::{Error, Result};
use crate::ids;

/// What a sheet looks like. `width`/`height` 0 = an infinite board.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetSpec {
    pub width: f32,
    pub height: f32,
    pub background: Background,
    /// Pattern spacing in page units (line distance, grid box size, dot distance).
    pub spacing: f32,
    /// For PDF pages: the blob (BLAKE3 hex) and page index of the background.
    pub pdf: Option<(String, u32)>,
    /// Blank space inserted into a PDF page (sorted): at `.0` page points down the PDF as
    /// printed, `.1` points of empty paper, the rest of the PDF below. `height` includes them.
    pub gaps: Vec<(f32, f32)>,
    /// PDF pages: quarter turns clockwise the PDF is drawn with (0–3, [`Notebook::turn`]);
    /// `width` × `height` are the page as turned. "Down the PDF as printed" for the gaps means
    /// down the turned PDF. Other pages turn their content only (0 here).
    pub turns: u8,
    /// A live web page as a page of the notebook (its address, a web page only: see
    /// [`crate::webpage`]): every device loads it itself at the page's fixed size; its last
    /// picture is the sheet's web snapshot ([`crate::sheet::Sheet::web_snapshot`]). Apps that
    /// predate it show a blank page of its size with that picture on it.
    pub web: Option<String>,
}

/// A stretch of the background and where it lies on the page: from `src` (page points down
/// the background as printed) for `len`, drawn from `dst` down the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub src: f32,
    pub len: f32,
    pub dst: f32,
}

impl SheetSpec {
    pub fn a4(background: Background) -> Self {
        SheetSpec { width: 595.0, height: 842.0, background, spacing: 20.0, pdf: None, gaps: Vec::new(), turns: 0, web: None }
    }
    pub fn board() -> Self {
        SheetSpec { width: 0.0, height: 0.0, background: Background::Dots, spacing: 24.0, pdf: None, gaps: Vec::new(), turns: 0, web: None }
    }
    pub fn is_board(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
    /// A live web page ([`SheetSpec::web`]; never a board).
    pub fn is_web(&self) -> bool {
        self.web.is_some() && !self.is_board()
    }
    /// The background's own height (a PDF page as printed), without the space inserted into it.
    pub fn base_height(&self) -> f32 {
        self.height - self.gaps.iter().map(|g| g.1).sum::<f32>()
    }
    /// How the background lies on the page: one band without gaps, one more per gap (a renderer
    /// draws each band of a `width` × [`SheetSpec::base_height`] background moved down to `dst`).
    pub fn bands(&self) -> Vec<Band> {
        let mut out = Vec::with_capacity(self.gaps.len() + 1);
        let (mut src, mut shift) = (0.0, 0.0);
        for &(at, h) in &self.gaps {
            out.push(Band { src, len: at - src, dst: src + shift });
            shift += h;
            src = at;
        }
        out.push(Band { src, len: self.base_height() - src, dst: src + shift });
        out
    }

    /// Which point of the PDF page (or base page) is at height `y` of this sheet; None in space
    /// inserted into it.
    pub fn base_y(&self, y: f32) -> Option<f32> {
        self.bands().into_iter().find(|b| y >= b.dst && y < b.dst + b.len).map(|b| b.src + y - b.dst)
    }

    /// Where page point (x, y) is on the PDF page as printed (upright, without inserted space:
    /// how a PDF's links and text are placed); None in inserted space.
    pub fn pdf_point(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let y = self.base_y(y)?;
        Some(crate::turn::page_point((4 - self.turns % 4) % 4, self.width, self.base_height(), x, y))
    }

    /// The PDF page's own size as printed (upright, without inserted space): width and height
    /// swap back for odd [`SheetSpec::turns`]. Boxes on the PDF page (its text, what OCR read)
    /// are in these points.
    pub fn pdf_size(&self) -> (f32, f32) {
        let (w, h) = (self.width, self.base_height());
        if self.turns % 2 == 1 { (h, w) } else { (w, h) }
    }

    /// Where a box on the PDF page as printed (upright, without inserted space: its text layer,
    /// what OCR read) lies on this sheet: turned with the page, moved down by the space
    /// inserted above it. The inverse of [`SheetSpec::pdf_point`] for boxes.
    pub fn sheet_rect(&self, r: crate::ink::Rect) -> crate::ink::Rect {
        let (uw, uh) = self.pdf_size();
        let q = self.turns % 4;
        let a = crate::turn::page_point(q, uw, uh, r.x0, r.y0);
        let b = crate::turn::page_point(q, uw, uh, r.x1, r.y1);
        let (x0, y0, x1, y1) = (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
        let shift = self.bands().iter().find(|b| y0 >= b.src && y0 < b.src + b.len).map(|b| b.dst - b.src).unwrap_or(0.0);
        crate::ink::Rect::new(x0, y0 + shift, x1, y1 + shift)
    }

    /// Where height `base` of the PDF page is on this sheet (inserted space pushes it down).
    pub fn sheet_y(&self, base: f32) -> f32 {
        let bands = self.bands();
        let b = bands.iter().find(|b| base < b.src + b.len).or(bands.last()).expect("one band at least");
        b.dst + (base - b.src)
    }
}

/// What lies below a line on a page (its top and bottom; none if nothing does). Also what
/// lies right of a line from top to bottom: then `top` is its left and `bottom` its right edge.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Below {
    pub top: Option<f32>,
    pub bottom: Option<f32>,
}

/// Which way space goes into a page: down (a line across it, what lies below moves) or to the
/// right (a line from top to bottom, what lies right of it moves).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Down,
    Right,
}

/// Space inserted into or taken out of a page sideways: how far what lies right of the line
/// moves, and the page's width after.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpacePlanX {
    pub dx: f32,
    pub width: f32,
}

/// Space inserted into or taken out of a page: how far what lies below the line moves, and
/// the page's height and gaps after.
#[derive(Debug, Clone, PartialEq)]
pub struct SpacePlan {
    pub dy: f32,
    pub height: f32,
    pub gaps: Vec<(f32, f32)>,
}

/// Room kept under the lowest thing on a page that grew to keep it.
const SPACE_MARGIN: f32 = 12.0;

/// The origin of every notebook edit outside [`Notebook::undoable`] (not recorded for undo).
const EDIT_ORIGIN: &str = "edit";
/// The origin of the commits inside [`Notebook::undoable`]: recorded for undo.
const PAGE_ORIGIN: &str = "page";

/// Separates a notebook's tags in its meta.
const TAG_SEP: char = '\u{1f}';

/// A folder path as stored: its parts trimmed, empty ones left out, joined by "/"
/// (" Uni / WS26/ " → "Uni/WS26").
pub fn folder_path(folder: &str) -> String {
    folder.split('/').map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/")
}

/// A new folder in `parent` ("" = at the top) named `base` ("Neuer Ordner"), or "base 2",
/// "base 3", … when that is taken among `existing` (folder paths; their parents count too): its
/// whole path, tidied like [`folder_path`].
pub fn free_folder_path<'a>(existing: impl IntoIterator<Item = &'a str>, parent: &str, base: &str) -> String {
    let mut taken = std::collections::HashSet::new();
    for f in existing {
        let f = folder_path(f);
        for (i, c) in f.char_indices() {
            if c == '/' {
                taken.insert(f[..i].to_string());
            }
        }
        taken.insert(f);
    }
    let parent = folder_path(parent);
    let base = folder_path(&base.replace('/', " "));
    (1..).map(|n| folder_path(&if n == 1 { format!("{parent}/{base}") } else { format!("{parent}/{base} {n}") })).find(|p| !taken.contains(p)).unwrap_or_default()
}

/// Space inserted at `y` (`dy` > 0) or taken out (`dy` < 0) on a page, with `below` what lies
/// under the line. Nothing ever leaves its page: what is pushed past the bottom makes the page
/// longer; a PDF page splits at the line (the PDF below moves down with the ink, so notes stay
/// next to what they belong to) and grows by the space. Taking space out stops before what
/// lies below reaches the line, and on a PDF page it only takes out space inserted before
/// (the printed sheet never shrinks).
pub fn plan_space(spec: &SheetSpec, y: f32, dy: f32, below: Below) -> SpacePlan {
    let mut plan = SpacePlan { dy: 0.0, height: spec.height, gaps: spec.gaps.clone() };
    // A spec as the app hands it in may be anything (`clamp` below panics on a NaN height); a
    // web page keeps its size (nothing moves on it).
    if !dy.is_finite() || dy == 0.0 || !spec.width.is_finite() || !spec.height.is_finite() || !y.is_finite() || spec.is_web() {
        return plan;
    }
    let max = crate::format::MAX_PT;
    if spec.is_board() {
        plan.dy = if dy > 0.0 { dy } else { -(-dy).min(below.top.map_or(0.0, |t| (t - y).max(0.0))) };
        return plan;
    }
    let y = y.clamp(0.0, spec.height);
    // Where `y` is on a PDF page: inside a band (its place in the PDF as printed) or inside a
    // gap. The first band starts at the top, so a gap always lies between two bands.
    enum Place {
        Printed(f32),
        Gap(usize),
    }
    let place = || -> Place {
        let bands = spec.bands();
        for (k, b) in bands.iter().enumerate() {
            if y < b.dst {
                return Place::Gap(k - 1);
            }
            if y < b.dst + b.len || k + 1 == bands.len() {
                return Place::Printed(b.src + (y - b.dst).min(b.len));
            }
        }
        Place::Printed(spec.base_height())
    };
    if dy > 0.0 {
        if spec.pdf.is_some() {
            let d = dy.min(max - spec.height).max(0.0);
            match place() {
                Place::Gap(k) => plan.gaps[k].1 += d,
                Place::Printed(at) => match plan.gaps.iter_mut().find(|g| (g.0 - at).abs() < 0.01) {
                    Some(g) => g.1 += d,
                    None => {
                        plan.gaps.push((at, d));
                        plan.gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
                    }
                },
            }
            plan.dy = d;
            plan.height = spec.height + d;
        } else {
            let mut d = dy;
            match below.bottom {
                Some(bottom) => {
                    d = d.min(max - SPACE_MARGIN - bottom).max(0.0);
                    plan.height = spec.height.max(bottom + d + SPACE_MARGIN).min(max);
                }
                // Nothing below to push: the page itself gets longer by the space (room to go on
                // writing under the last line).
                None => {
                    d = d.min(max - spec.height).max(0.0);
                    plan.height = spec.height + d;
                }
            }
            plan.dy = d;
        }
    } else {
        let mut d = (-dy).min(below.top.map_or(f32::INFINITY, |t| (t - y).max(0.0)));
        if spec.pdf.is_some() {
            let room = match place() {
                Place::Gap(k) => (spec.bands()[k + 1].dst - y).max(0.0),
                Place::Printed(_) => 0.0,
            };
            d = d.min(room);
            if let Place::Gap(k) = place() {
                plan.gaps[k].1 -= d;
                if plan.gaps[k].1 < 0.5 {
                    plan.gaps.remove(k);
                }
            }
            plan.height = spec.height - d;
        } else if below.top.is_none() {
            d = 0.0; // nothing below to pull up
        }
        plan.dy = -d;
    }
    plan
}

/// Space inserted at `x` (`dx` > 0) or taken out (`dx` < 0) sideways, with `right` what lies
/// right of the line (its left and right edge). Like [`plan_space`] downwards: what is pushed
/// past the right edge makes the page wider, with nothing to push the page gets wider by the
/// space, and taking space out stops before what lies right reaches the line. A PDF page keeps
/// its width (nothing moves), and so does a board's infinite paper (there is room anyway).
pub fn plan_space_x(spec: &SheetSpec, x: f32, dx: f32, right: Below) -> SpacePlanX {
    let mut plan = SpacePlanX { dx: 0.0, width: spec.width };
    if !dx.is_finite() || dx == 0.0 || spec.pdf.is_some() || spec.is_web() {
        return plan;
    }
    if spec.is_board() {
        plan.dx = if dx > 0.0 { dx } else { -(-dx).min(right.top.map_or(0.0, |t| (t - x).max(0.0))) };
        return plan;
    }
    let max = crate::format::MAX_PT;
    if dx > 0.0 {
        let mut d = dx;
        match right.bottom {
            Some(edge) => {
                d = d.min(max - SPACE_MARGIN - edge).max(0.0);
                plan.width = spec.width.max(edge + d + SPACE_MARGIN).min(max);
            }
            None => {
                d = d.min(max - spec.width).max(0.0);
                plan.width = spec.width + d;
            }
        }
        plan.dx = d;
    } else {
        // Nothing right of the line: nothing to pull over.
        let d = right.top.map_or(0.0, |t| (-dx).min((t - x).max(0.0)));
        plan.dx = -d;
    }
    plan
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Background {
    Blank,
    Lines,
    Grid,
    Dots,
    Cornell,
    /// A flowing text page: its content is the sheet's Markdown body ([`crate::sheet::Sheet::page_text`]).
    /// Apps that predate it read it as blank paper.
    Text,
}

impl Background {
    pub fn as_str(&self) -> &'static str {
        match self {
            Background::Blank => "blank",
            Background::Lines => "lines",
            Background::Grid => "grid",
            Background::Dots => "dots",
            Background::Cornell => "cornell",
            Background::Text => "text",
        }
    }
    pub fn parse(s: &str) -> Background {
        match s {
            "lines" => Background::Lines,
            "grid" => Background::Grid,
            "dots" => Background::Dots,
            "cornell" => Background::Cornell,
            "text" => Background::Text,
            _ => Background::Blank,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Where side sheets go in an export ([`Notebook::sheet_order_by`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ExportOrder {
    /// Right after their main sheet: its left ones (outermost first), the sheet, its right ones.
    #[default]
    Inline,
    /// All main sheets first, then the side sheets in their main sheets' order.
    SidesAtEnd,
    /// Exactly as the selection lists them, each once (the order dragged by hand in "Seiten
    /// teilen", `page_map`); without a selection as [`ExportOrder::Inline`].
    AsListed,
}

impl Side {
    fn as_str(&self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// A node id as a string ("<peer>@<counter>"), stable across devices.
pub type NodeId = String;

/// One row of the flattened notebook outline (what a page list or table of contents shows).
#[derive(Debug, Clone, PartialEq)]
pub enum OutlineRow {
    Group { node: NodeId, depth: u32, title: String, collapsed: bool, count: u32 },
    Sheet { node: NodeId, depth: u32, sheet_id: String, title: String, spec: SheetSpec, left: Vec<SideSheet>, right: Vec<SideSheet> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SideSheet {
    pub node: NodeId,
    pub sheet_id: String,
    pub spec: SheetSpec,
}

pub struct Notebook {
    doc: LoroDoc,
    tree: LoroTree,
    meta: LoroMap,
    /// The page edits made through [`Notebook::undoable`] (delete, add, move, rename, paper,
    /// size …), for [`Notebook::undo`] / [`Notebook::redo`]. Everything else (title, folder,
    /// tags, folds, marks, the shape space gives a page, versions) is left out of it.
    undo: std::sync::Mutex<loro::UndoManager>,
    /// Set while [`Notebook::undoable`] runs: its commits are recorded.
    recording: std::sync::atomic::AtomicBool,
    /// Set by the undo manager whenever it records a change (see [`Notebook::last_step_recorded`]).
    pushed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Whether the last [`Notebook::undoable`] step changed anything.
    recorded: std::sync::atomic::AtomicBool,
    /// Opened from a library with its own peer id: held until dropped (see `store::PeerLease`).
    pub(crate) lease: Option<crate::store::PeerLease>,
}

const K_KIND: &str = "kind";
const K_TITLE: &str = "title";
const K_SHEET: &str = "sheet";
const K_SIDE: &str = "side";
const K_COLLAPSED: &str = "collapsed";
const K_MARK: &str = "mark";
const K_W: &str = "w";
const K_H: &str = "h";
const K_BG: &str = "bg";
const K_SPACING: &str = "spacing";
const K_PDF: &str = "pdf";
const K_PDF_PAGE: &str = "pdf_page";
const K_GAPS: &str = "gaps";
/// PDF pages turned ([`SheetSpec::turns`]): apps that predate it draw the PDF upright, squeezed
/// into the turned page (the ink, text and pictures on it are where they belong).
const K_TURNS: &str = "turns";
/// A live web page's address ([`SheetSpec::web`]): apps that predate it don't read it.
const K_WEB: &str = "web";

fn gaps_text(gaps: &[(f32, f32)]) -> String {
    gaps.iter().map(|(a, h)| format!("{a}:{h}")).collect::<Vec<_>>().join(";")
}

/// A new page's size and spacing must be numbers (a width or height of 0 or less is a board);
/// a live web page has a size of its own and a web address.
fn check_spec(spec: &SheetSpec) -> Result<()> {
    if !(spec.width.is_finite() && spec.height.is_finite() && spec.spacing.is_finite()) {
        return Err(Error::Invalid(format!("page size {}×{} pt, spacing {}", spec.width, spec.height, spec.spacing)));
    }
    if let Some(url) = &spec.web
        && (spec.is_board() || spec.pdf.is_some() || !crate::webshare::is_web(url))
    {
        return Err(Error::Invalid(format!("a live web page needs a size and a web address, not {url}")));
    }
    Ok(())
}

/// Groups nest at most this deep in the outline (deeper ones are left out): the outline is
/// walked recursively, and a tree from another device may be nested arbitrarily deep.
const MAX_GROUP_DEPTH: u32 = 64;

fn parse_gaps(s: &str) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = s
        .split(';')
        .filter_map(|g| {
            let (a, h) = g.split_once(':')?;
            let (a, h) = (a.parse::<f32>().ok()?, h.parse::<f32>().ok()?);
            (a.is_finite() && h.is_finite() && h > 0.0).then_some((a, h))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

impl Notebook {
    /// A new, empty notebook edited by `peer`.
    pub fn create(peer: u64, title: &str) -> Result<Self> {
        let nb = Self::from_doc(LoroDoc::new(), peer)?;
        nb.meta.insert("title", title)?;
        nb.meta.insert("id", ids::new_id(peer))?;
        nb.meta.insert("format", 1)?;
        nb.commit();
        Ok(nb)
    }

    /// Opens a notebook from a snapshot (and any updates after it).
    pub fn load(peer: u64, snapshot: &[u8]) -> Result<Self> {
        let doc = LoroDoc::new();
        doc.import(snapshot)?;
        Self::from_doc(doc, peer)
    }

    fn from_doc(doc: LoroDoc, peer: u64) -> Result<Self> {
        doc.set_peer_id(peer)?;
        let tree = doc.get_tree("pages");
        tree.enable_fractional_index(0);
        let meta = doc.get_map("meta");
        let mut undo = loro::UndoManager::new(&doc);
        undo.add_exclude_origin_prefix(EDIT_ORIGIN);
        undo.set_max_undo_steps(100);
        let pushed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = pushed.clone();
        undo.set_on_push(Some(Box::new(move |kind, _, _| {
            if matches!(kind, loro::UndoOrRedo::Undo) {
                seen.store(true, std::sync::atomic::Ordering::Release);
            }
            loro::UndoItemMeta::new()
        })));
        let recorded = std::sync::atomic::AtomicBool::new(false);
        Ok(Notebook { doc, tree, meta, undo: std::sync::Mutex::new(undo), recording: std::sync::atomic::AtomicBool::new(false), pushed, recorded, lease: None })
    }

    pub fn id(&self) -> String {
        self.meta_str("id")
    }
    pub fn title(&self) -> String {
        self.meta_str("title")
    }
    pub fn set_title(&self, title: &str) -> Result<()> {
        self.meta.insert("title", title)?;
        self.commit();
        Ok(())
    }

    /// Gives a copy of a notebook its own identity (restoring an old version as a new notebook).
    pub(crate) fn set_id(&self, id: &str) -> Result<()> {
        self.meta.insert("id", id)?;
        self.commit();
        Ok(())
    }

    /// The library folder this notebook is filed under ("" = top level), e.g. "WS26"; folders
    /// nest with "/" ("Uni/WS26/Analysis").
    pub fn folder(&self) -> String {
        self.meta_str("folder")
    }
    pub fn set_folder(&self, folder: &str) -> Result<()> {
        self.meta.insert("folder", folder_path(folder))?;
        self.commit();
        Ok(())
    }

    /// The notebook's tags ("Prüfung", "Mathe"), in the order given.
    pub fn tags(&self) -> Vec<String> {
        self.meta_str("tags").split(TAG_SEP).map(str::to_string).filter(|t| !t.is_empty()).collect()
    }
    /// Sets the tags: trimmed, empty ones and repeats (ignoring case) left out.
    pub fn set_tags(&self, tags: &[String]) -> Result<()> {
        let mut seen = std::collections::HashSet::new();
        let clean: Vec<String> = tags
            .iter()
            .map(|t| t.replace(TAG_SEP, " ").trim().to_string())
            .filter(|t| !t.is_empty() && seen.insert(t.to_lowercase()))
            .collect();
        self.meta.insert("tags", clean.join(&TAG_SEP.to_string()))?;
        self.commit();
        Ok(())
    }

    /// Pinned: shown first in the library.
    pub fn pinned(&self) -> bool {
        matches!(self.meta.get("pinned"), Some(ValueOrContainer::Value(LoroValue::Bool(true))))
    }
    pub fn set_pinned(&self, pinned: bool) -> Result<()> {
        self.meta.insert("pinned", pinned)?;
        self.commit();
        Ok(())
    }

    /// How the library shows the notebook: "" / "page" (first page), or a preset name.
    pub fn cover(&self) -> String {
        self.meta_str("cover")
    }
    pub fn set_cover(&self, cover: &str) -> Result<()> {
        self.meta.insert("cover", cover)?;
        self.commit();
        Ok(())
    }

    /// Every sheet's spec (main and side sheets) by sheet id.
    pub fn sheet_specs(&self) -> std::collections::HashMap<String, SheetSpec> {
        let mut out = std::collections::HashMap::new();
        for row in self.outline(true) {
            if let OutlineRow::Sheet { sheet_id, spec, left, right, .. } = row {
                out.insert(sheet_id, spec);
                for s in left.into_iter().chain(right) {
                    out.insert(s.sheet_id, s.spec);
                }
            }
        }
        out
    }

    /// The blobs the notebook's index refers to: the PDFs its sheets use as backgrounds, and
    /// its videos' pictures and transcripts ([`Notebook::video_blobs`]; never a video's local
    /// copy). What sync, backups and bundles take along besides the pages' pictures.
    pub fn pdf_blobs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for row in self.outline(true) {
            if let OutlineRow::Sheet { spec, left, right, .. } = row {
                out.extend(spec.pdf.map(|p| p.0));
                for s in left.into_iter().chain(right) {
                    out.extend(s.spec.pdf.map(|p| p.0));
                }
            }
        }
        out.extend(self.video_blobs());
        out
    }

    /// Number of sheets (main and side) in the notebook.
    pub fn sheet_count(&self) -> usize {
        self.sheet_order().len()
    }

    /// The index document (videos keep a map of their own in it: [`crate::video`]).
    pub(crate) fn doc(&self) -> &LoroDoc {
        &self.doc
    }

    /// Commits an edit beside the pages (not taken back by the page undo).
    pub(crate) fn commit_edit(&self) {
        self.commit();
    }

    fn meta_str(&self, key: &str) -> String {
        value_str(self.meta.get(key))
    }

    /// Adds a group at `index` under `parent` (None = main column; index past the end appends).
    pub fn add_group(&self, parent: Option<&str>, index: usize, title: &str) -> Result<NodeId> {
        let p = self.parent_for_new(parent)?;
        let id = self.create_at(p, index)?;
        let m = self.tree.get_meta(id)?;
        m.insert(K_KIND, "group")?;
        m.insert(K_TITLE, title)?;
        m.insert(K_COLLAPSED, false)?;
        self.commit();
        Ok(id.to_string())
    }

    /// Adds a main sheet at `index` under `parent` (None = main column, or a group).
    /// Returns (node, sheet id).
    pub fn add_sheet(&self, parent: Option<&str>, index: usize, spec: &SheetSpec) -> Result<(NodeId, String)> {
        check_spec(spec)?;
        let p = self.parent_for_new(parent)?;
        let id = self.create_at(p, index)?;
        let sheet_id = self.fill_sheet(id, spec, None)?;
        self.commit();
        Ok((id.to_string(), sheet_id))
    }

    /// Adds a side sheet to the `side` of main sheet `main`, `index` steps outward (0 = next to it).
    pub fn add_side_sheet(&self, main: &str, side: Side, index: usize, spec: &SheetSpec) -> Result<(NodeId, String)> {
        check_spec(spec)?;
        let main_id = self.node(main)?;
        if self.kind(main_id) != "sheet" || self.side_of(main_id).is_some() {
            return Err(Error::Invalid("side sheets attach to a main sheet".into()));
        }
        // Position among all children so that the same-side order matches `index`.
        let children = self.tree.children(main_id).unwrap_or_default();
        let same: Vec<usize> = children.iter().enumerate().filter(|(_, c)| self.side_of(**c) == Some(side)).map(|(i, _)| i).collect();
        let pos = if index < same.len() { same[index] } else { children.len() };
        let id = self.tree.create_at(TreeParentId::Node(main_id), pos)?;
        let sheet_id = self.fill_sheet(id, spec, Some(side))?;
        self.commit();
        Ok((id.to_string(), sheet_id))
    }

    fn fill_sheet(&self, id: TreeID, spec: &SheetSpec, side: Option<Side>) -> Result<String> {
        let m = self.tree.get_meta(id)?;
        let sheet_id = ids::new_id(self.doc.peer_id());
        m.insert(K_KIND, "sheet")?;
        m.insert(K_SHEET, sheet_id.as_str())?;
        m.insert(K_W, spec.width as f64)?;
        m.insert(K_H, spec.height as f64)?;
        m.insert(K_BG, spec.background.as_str())?;
        m.insert(K_SPACING, spec.spacing as f64)?;
        if let Some((blob, page)) = &spec.pdf {
            m.insert(K_PDF, blob.as_str())?;
            m.insert(K_PDF_PAGE, *page as i64)?;
            if !spec.gaps.is_empty() {
                m.insert(K_GAPS, gaps_text(&spec.gaps))?;
            }
            if spec.turns % 4 != 0 {
                m.insert(K_TURNS, (spec.turns % 4) as i64)?;
            }
        }
        if let Some(url) = &spec.web {
            m.insert(K_WEB, url.trim())?;
        }
        if let Some(s) = side {
            m.insert(K_SIDE, s.as_str())?;
        }
        Ok(sheet_id)
    }

    /// Moves a node (group or main sheet) to `index` under `parent` (None = main column).
    pub fn move_node(&self, node: &str, parent: Option<&str>, index: usize) -> Result<()> {
        let id = self.node(node)?;
        if self.side_of(id).is_some() {
            return Err(Error::Invalid("move side sheets with move_side_sheet".into()));
        }
        let p = self.parent_for_new(parent)?;
        if let TreeParentId::Node(pid) = p
            && (pid == id || self.is_ancestor(id, pid))
        {
            return Err(Error::Invalid("a group cannot move into itself".into()));
        }
        // Moving within the same parent: the index refers to the list without the node.
        self.tree.mov_to(id, p, index.min(self.child_count(p).saturating_sub(self.same_parent(id, p) as usize)))?;
        self.commit();
        Ok(())
    }

    pub fn set_collapsed(&self, group: &str, collapsed: bool) -> Result<()> {
        let id = self.node(group)?;
        if self.kind(id) != "group" {
            return Err(Error::Invalid("only groups collapse".into()));
        }
        self.tree.get_meta(id)?.insert(K_COLLAPSED, collapsed)?;
        self.commit();
        Ok(())
    }

    /// The pages marked to find again (bookmarks), main and side pages, in outline order.
    pub fn marked(&self) -> Vec<NodeId> {
        let mut out = Vec::new();
        for row in self.outline(true) {
            if let OutlineRow::Sheet { node, left, right, .. } = row {
                for n in std::iter::once(node).chain(left.into_iter().map(|s| s.node)).chain(right.into_iter().map(|s| s.node)) {
                    let on = TreeID::try_from(n.as_str()).ok().and_then(|id| self.tree.get_meta(id).ok()).is_some_and(|m| matches!(m.get(K_MARK), Some(ValueOrContainer::Value(LoroValue::Bool(true)))));
                    if on {
                        out.push(n);
                    }
                }
            }
        }
        out
    }

    /// Marks a page to find again (or not).
    pub fn set_marked(&self, node: &str, on: bool) -> Result<()> {
        let id = self.node(node)?;
        if self.kind(id) != "sheet" {
            return Err(Error::Invalid("only pages are marked".into()));
        }
        self.tree.get_meta(id)?.insert(K_MARK, on)?;
        self.commit();
        Ok(())
    }

    pub fn set_title_of(&self, node: &str, title: &str) -> Result<()> {
        let id = self.node(node)?;
        self.tree.get_meta(id)?.insert(K_TITLE, title)?;
        self.commit();
        Ok(())
    }

    /// Changes a sheet's paper (also side sheets). Size and PDF background stay.
    pub fn set_paper(&self, node: &str, background: Background, spacing: f32) -> Result<()> {
        let id = self.node(node)?;
        if self.kind(id) != "sheet" {
            return Err(Error::Invalid("only sheets have paper".into()));
        }
        let m = self.tree.get_meta(id)?;
        m.insert(K_BG, background.as_str())?;
        m.insert(K_SPACING, spacing as f64)?;
        self.commit();
        Ok(())
    }

    /// Changes a sheet's size (turned to landscape, A5, a size of its own). What is on the page
    /// keeps its place (page points from the top-left corner), so turning it back brings
    /// everything back where it was. PDF pages keep the PDF's size and boards stay infinite.
    pub fn set_size(&self, node: &str, width: f32, height: f32) -> Result<()> {
        let id = self.node(node)?;
        if self.kind(id) != "sheet" {
            return Err(Error::Invalid("only sheets have a size".into()));
        }
        let spec = self.spec(id);
        if spec.pdf.is_some() || spec.is_board() {
            return Err(Error::Invalid("PDF pages and boards keep their size".into()));
        }
        let ok = |v: f32| v.is_finite() && (crate::format::MIN_PT..=crate::format::MAX_PT).contains(&v);
        if !ok(width) || !ok(height) {
            return Err(Error::Invalid(format!("page size {width}×{height} pt is out of range")));
        }
        let m = self.tree.get_meta(id)?;
        m.insert(K_W, width as f64)?;
        m.insert(K_H, height as f64)?;
        self.commit();
        Ok(())
    }

    /// A live web page's address changed ("Adresse ändern", [`SheetSpec::web`]): every device
    /// loads the new one. `None` makes it an ordinary page ("Als Bild festhalten": its last
    /// picture stays on it as a picture, see [`crate::sheet::Sheet::freeze_web_snapshot`]).
    /// Only web pages take a new address; nothing but a web address is taken.
    pub fn set_web(&self, node: &str, url: Option<&str>) -> Result<()> {
        let id = self.node(node)?;
        if self.kind(id) != "sheet" || !self.spec(id).is_web() {
            return Err(Error::Invalid("only a web page has an address".into()));
        }
        let m = self.tree.get_meta(id)?;
        match url {
            Some(u) if crate::webshare::is_web(u) => {
                m.insert(K_WEB, u.trim())?;
            }
            Some(u) => return Err(Error::Invalid(format!("not a web address: {u}"))),
            None => {
                m.delete(K_WEB)?;
            }
        }
        self.commit();
        Ok(())
    }

    /// Turns a sheet by `quarters` quarter turns clockwise (−1: one back), as a page of paper
    /// turns: width and height swap for odd turns and a PDF page draws its PDF turned
    /// ([`SheetSpec::turns`]). What is on it turns with it: that is the caller's part, in the
    /// sheet's own document ([`crate::sheet::Sheet::turn_page`] with the size before, which this
    /// returns: the sheet id and the spec before and after). Boards don't turn, nor do PDF pages
    /// with space inserted (their PDF is split across the page).
    pub fn turn(&self, node: &str, quarters: i32) -> Result<(String, SheetSpec, SheetSpec)> {
        let id = self.node(node)?;
        if self.kind(id) != "sheet" {
            return Err(Error::Invalid("only sheets turn".into()));
        }
        let before = self.spec(id);
        if before.is_board() {
            return Err(Error::Invalid("boards don't turn".into()));
        }
        // A text page's body is laid out upright on its page: turned ink and tape would no
        // longer lie on the lines they belong to.
        if before.background == Background::Text {
            return Err(Error::Invalid("text pages don't turn".into()));
        }
        // A web page stays upright at its size (it would only change its format).
        if before.is_web() {
            return Err(Error::Invalid("web pages don't turn".into()));
        }
        if !before.gaps.is_empty() {
            return Err(Error::Invalid("a PDF page with space inserted doesn't turn".into()));
        }
        let q = crate::turn::quarters(quarters);
        let mut after = before.clone();
        if q % 2 == 1 {
            (after.width, after.height) = (before.height, before.width);
        }
        if before.pdf.is_some() {
            after.turns = (before.turns + q) % 4;
        }
        let sheet = self.meta_string(id, K_SHEET);
        if q == 0 {
            return Ok((sheet, before, after));
        }
        let m = self.tree.get_meta(id)?;
        m.insert(K_W, after.width as f64)?;
        m.insert(K_H, after.height as f64)?;
        if before.pdf.is_some() {
            m.insert(K_TURNS, after.turns as i64)?;
        }
        self.commit();
        Ok((sheet, before, after))
    }

    /// Space inserted into or taken out of a sheet (see [`plan_space`]): its new height and,
    /// for a PDF page, where its background splits. Also what undoing that puts back.
    pub fn reshape(&self, node: &str, height: f32, gaps: &[(f32, f32)]) -> Result<()> {
        let id = self.node(node)?;
        if self.kind(id) != "sheet" {
            return Err(Error::Invalid("only sheets have a size".into()));
        }
        let spec = self.spec(id);
        if spec.is_board() {
            return Err(Error::Invalid("boards have no height".into()));
        }
        // A web page keeps the size of its format (space can't go into the web page).
        if spec.is_web() && (height - spec.height).abs() > 0.01 {
            return Err(Error::Invalid("web pages keep their size".into()));
        }
        let ok = height.is_finite() && (crate::format::MIN_PT..=crate::format::MAX_PT).contains(&height);
        let gaps_ok = gaps.iter().all(|g| g.0.is_finite() && g.1.is_finite() && g.1 > 0.0);
        if !ok || !gaps_ok || (spec.pdf.is_none() && !gaps.is_empty()) {
            return Err(Error::Invalid(format!("page height {height} pt or its gaps are out of range")));
        }
        let m = self.tree.get_meta(id)?;
        m.insert(K_H, height as f64)?;
        m.insert(K_GAPS, gaps_text(gaps))?;
        self.commit();
        Ok(())
    }

    /// Moves several nodes (groups or main sheets) to `index` under `parent` (None = main
    /// column), one after the other in the order given (the outline's picked pages, kept in
    /// their order); nodes that can't go there (side sheets, a group into itself) stay. How many
    /// moved.
    pub fn move_nodes(&self, nodes: &[String], parent: Option<&str>, index: usize) -> Result<usize> {
        let p = self.parent_for_new(parent)?;
        let mut at = index.min(self.child_count(p));
        let mut moved = 0;
        for node in nodes {
            // Already under the parent before the place: taking it out moves the place up one.
            let before = self.node(node).ok().and_then(|id| {
                let kids = self.tree.children(p).unwrap_or_default();
                kids.iter().position(|k| *k == id)
            });
            let target = match before {
                Some(i) if i < at => at - 1,
                _ => at,
            };
            if self.move_node(node, parent, target).is_ok() {
                moved += 1;
                at = target + 1;
            }
        }
        Ok(moved)
    }

    /// Deletes a node with everything under it (a sheet takes its side sheets along).
    pub fn delete(&self, node: &str) -> Result<()> {
        let id = self.node(node)?;
        self.tree.delete(id)?;
        self.commit();
        Ok(())
    }

    /// Deletes like [`Notebook::delete`] as one step of [`Notebook::undo`] (a page comes back
    /// with its side sheets and content; the sheets' own documents are untouched).
    pub fn delete_undoable(&self, node: &str) -> Result<()> {
        self.undoable(|nb| nb.delete(node))
    }

    /// Puts pages in the place of sheet `node` (a board turned into pages) and takes it away, in
    /// one step of [`Notebook::undo`] (the board comes back, the pages go):
    /// each entry a main page with its right side pages, in order. Side pages the board had go
    /// to the first new page. The new pages' sheet ids, in the same shape.
    pub fn replace_undoable(&self, node: &str, pages: &[(SheetSpec, Vec<SheetSpec>)]) -> Result<Vec<(String, Vec<String>)>> {
        let id = self.node(node)?;
        if self.kind(id) != "sheet" || pages.is_empty() {
            return Err(Error::Invalid("only a page is replaced, by pages".into()));
        }
        for (main, rights) in pages {
            check_spec(main)?;
            rights.iter().try_for_each(check_spec)?;
        }
        // Main pages go right after the board (a side board: after its main page).
        let at = match (self.side_of(id), self.tree.parent(id)) {
            (Some(_), Some(TreeParentId::Node(main))) => main,
            _ => id,
        };
        let parent = self.tree.parent(at).unwrap_or(TreeParentId::Root);
        let index = self.tree.children(parent).unwrap_or_default().iter().position(|c| *c == at).map_or(self.child_count(parent), |i| i + 1);
        self.undoable(|nb| nb.replace_with(id, parent, index, pages))
    }

    fn replace_with(&self, id: TreeID, parent: TreeParentId, index: usize, pages: &[(SheetSpec, Vec<SheetSpec>)]) -> Result<Vec<(String, Vec<String>)>> {
        let mut out = Vec::with_capacity(pages.len());
        let mut first = None;
        for (k, (main, rights)) in pages.iter().enumerate() {
            let m = self.tree.create_at(parent, index + k)?;
            let sheet = self.fill_sheet(m, main, None)?;
            let mut side = Vec::with_capacity(rights.len());
            for (j, r) in rights.iter().enumerate() {
                let c = self.tree.create_at(TreeParentId::Node(m), j)?;
                side.push(self.fill_sheet(c, r, Some(Side::Right))?);
            }
            first.get_or_insert(m);
            out.push((sheet, side));
        }
        if let (Some(first), None) = (first, self.side_of(id)) {
            for c in self.tree.children(TreeParentId::Node(id)).unwrap_or_default() {
                let n = self.child_count(TreeParentId::Node(first));
                self.tree.mov_to(c, TreeParentId::Node(first), n)?;
            }
        }
        self.tree.delete(id)?;
        self.commit();
        Ok(out)
    }

    /// Takes back the last undoable page edit (kept for older callers: same as
    /// [`Notebook::undo`]); false when there is nothing to undo.
    pub fn undo_delete(&self) -> Result<bool> {
        self.undo()
    }

    /// Runs `f` as ONE step of the page edits' undo: every change it makes (a page deleted with
    /// its side sheets, a page added and named, several pages turned …) comes back with one
    /// [`Notebook::undo`]. Taking it back never takes back what was done outside such a step
    /// (a page renamed by another device, the title, a fold). Nested calls join the outer step.
    pub fn undoable<T, E>(&self, f: impl FnOnce(&Self) -> std::result::Result<T, E>) -> std::result::Result<T, E> {
        use std::sync::atomic::Ordering;
        if self.recording.load(Ordering::Acquire) {
            return f(self);
        }
        // Every edit commits right away, so nothing from before is pending here.
        let mut um = self.undo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Fails only while a group is open, which the guard above rules out.
        let _ = um.group_start();
        self.pushed.store(false, Ordering::Release);
        self.recording.store(true, Ordering::Release);
        let r = f(self);
        self.recording.store(false, Ordering::Release);
        um.group_end();
        self.recorded.store(self.pushed.load(Ordering::Acquire), Ordering::Release);
        r
    }

    /// Whether the last [`Notebook::undoable`] step changed anything: a name confirmed as it
    /// was, the same paper again or a move that moved nothing records no step, so an app's
    /// undo timeline must not get an entry for it (its undo would take back an older edit).
    pub fn last_step_recorded(&self) -> bool {
        self.recorded.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Takes back the last [`Notebook::undoable`] step; false when there is none.
    pub fn undo(&self) -> Result<bool> {
        let mut um = self.undo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let done = um.undo()?;
        self.doc.commit();
        Ok(done)
    }

    /// Does again what [`Notebook::undo`] took back; false when there is nothing.
    pub fn redo(&self) -> Result<bool> {
        let mut um = self.undo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let done = um.redo()?;
        self.doc.commit();
        Ok(done)
    }

    /// Whether [`Notebook::undo`] / [`Notebook::redo`] have something to do.
    pub fn can_undo(&self) -> bool {
        self.undo.lock().unwrap_or_else(std::sync::PoisonError::into_inner).can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.undo.lock().unwrap_or_else(std::sync::PoisonError::into_inner).can_redo()
    }

    /// The flattened outline: groups and main sheets in reading order with their depth;
    /// children of collapsed groups are left out unless `expand_all`.
    pub fn outline(&self, expand_all: bool) -> Vec<OutlineRow> {
        let mut out = Vec::new();
        self.walk(TreeParentId::Root, 0, expand_all, &mut out);
        out
    }

    /// Every sheet id in reading order, side sheets right after their main sheet (left side
    /// first, from the outermost), independent of collapsed groups. This is the PDF export order.
    pub fn sheet_order(&self) -> Vec<String> {
        self.sheet_order_by(ExportOrder::Inline)
    }

    /// Every sheet id in reading order with the side sheets where `order` puts them: right
    /// after their main sheet ([`Notebook::sheet_order`]), or all at the end, in the order of
    /// their main sheets (per main sheet its left ones, outermost first, then its right ones).
    pub fn sheet_order_by(&self, order: ExportOrder) -> Vec<String> {
        let mut out = Vec::new();
        let mut sides = Vec::new();
        for row in self.outline(true) {
            if let OutlineRow::Sheet { sheet_id, left, right, .. } = row {
                let left = left.into_iter().rev().map(|s| s.sheet_id);
                let right = right.into_iter().map(|s| s.sheet_id);
                match order {
                    ExportOrder::Inline | ExportOrder::AsListed => {
                        out.extend(left);
                        out.push(sheet_id);
                        out.extend(right);
                    }
                    ExportOrder::SidesAtEnd => {
                        out.push(sheet_id);
                        sides.extend(left.chain(right));
                    }
                }
            }
        }
        out.extend(sides);
        out
    }

    fn walk(&self, parent: TreeParentId, depth: u32, expand_all: bool, out: &mut Vec<OutlineRow>) {
        for id in self.tree.children(parent).unwrap_or_default() {
            match self.kind(id).as_str() {
                "group" if depth < MAX_GROUP_DEPTH => {
                    let collapsed = self.meta_bool(id, K_COLLAPSED);
                    let count = self.count_sheets(id, depth + 1);
                    out.push(OutlineRow::Group { node: id.to_string(), depth, title: self.meta_string(id, K_TITLE), collapsed, count });
                    if !collapsed || expand_all {
                        self.walk(TreeParentId::Node(id), depth + 1, expand_all, out);
                    }
                }
                "sheet" => {
                    let (mut left, mut right) = (Vec::new(), Vec::new());
                    for c in self.tree.children(TreeParentId::Node(id)).unwrap_or_default() {
                        let s = SideSheet { node: c.to_string(), sheet_id: self.meta_string(c, K_SHEET), spec: self.spec(c) };
                        match self.side_of(c) {
                            Some(Side::Left) => left.push(s),
                            Some(Side::Right) => right.push(s),
                            None => {}
                        }
                    }
                    out.push(OutlineRow::Sheet {
                        node: id.to_string(),
                        depth,
                        sheet_id: self.meta_string(id, K_SHEET),
                        title: self.meta_string(id, K_TITLE),
                        spec: self.spec(id),
                        left,
                        right,
                    });
                }
                _ => {} // half-synced or unknown node: skip
            }
        }
    }

    fn count_sheets(&self, id: TreeID, depth: u32) -> u32 {
        let mut n = 0;
        for c in self.tree.children(TreeParentId::Node(id)).unwrap_or_default() {
            match self.kind(c).as_str() {
                "group" if depth < MAX_GROUP_DEPTH => n += self.count_sheets(c, depth + 1),
                "sheet" => n += 1,
                _ => {}
            }
        }
        n
    }

    fn spec(&self, id: TreeID) -> SheetSpec {
        let pdf = match self.meta_string(id, K_PDF) {
            s if s.is_empty() => None,
            blob => Some((blob, self.meta_f64(id, K_PDF_PAGE) as u32)),
        };
        // Numbers as another device (or an older app) stored them: what isn't one as an f32
        // (NaN, too big) reads as 0, a board, rather than breaking every caller.
        let num = |key: &str| Some(self.meta_f64(id, key) as f32).filter(|v| v.is_finite()).unwrap_or(0.0);
        SheetSpec {
            width: num(K_W),
            height: num(K_H),
            background: Background::parse(&self.meta_string(id, K_BG)),
            spacing: num(K_SPACING),
            turns: if pdf.is_some() { (self.meta_f64(id, K_TURNS) as i64).rem_euclid(4) as u8 } else { 0 },
            pdf,
            gaps: parse_gaps(&self.meta_string(id, K_GAPS)),
            // Only a web address counts (another device's damaged value: an ordinary page).
            web: Some(self.meta_string(id, K_WEB)).filter(|u| crate::webshare::is_web(u)),
        }
    }

    fn kind(&self, id: TreeID) -> String {
        self.meta_string(id, K_KIND)
    }
    fn side_of(&self, id: TreeID) -> Option<Side> {
        match self.meta_string(id, K_SIDE).as_str() {
            "left" => Some(Side::Left),
            "right" => Some(Side::Right),
            _ => None,
        }
    }
    fn meta_string(&self, id: TreeID, key: &str) -> String {
        self.tree.get_meta(id).map(|m| value_str(m.get(key))).unwrap_or_default()
    }
    fn meta_f64(&self, id: TreeID, key: &str) -> f64 {
        match self.tree.get_meta(id).ok().and_then(|m| m.get(key)) {
            Some(ValueOrContainer::Value(LoroValue::Double(v))) => v,
            Some(ValueOrContainer::Value(LoroValue::I64(v))) => v as f64,
            _ => 0.0,
        }
    }
    fn meta_bool(&self, id: TreeID, key: &str) -> bool {
        matches!(self.tree.get_meta(id).ok().and_then(|m| m.get(key)), Some(ValueOrContainer::Value(LoroValue::Bool(true))))
    }

    fn node(&self, s: &str) -> Result<TreeID> {
        let id = TreeID::try_from(s).map_err(|_| Error::NotFound(format!("node {s}")))?;
        if !self.tree.contains(id) || self.tree.is_node_deleted(&id).unwrap_or(true) {
            return Err(Error::NotFound(format!("node {s}")));
        }
        Ok(id)
    }

    fn parent_for_new(&self, parent: Option<&str>) -> Result<TreeParentId> {
        match parent {
            None => Ok(TreeParentId::Root),
            Some(p) => {
                let id = self.node(p)?;
                if self.kind(id) != "group" {
                    return Err(Error::Invalid("sheets and groups go into the main column or a group".into()));
                }
                Ok(TreeParentId::Node(id))
            }
        }
    }

    fn create_at(&self, parent: TreeParentId, index: usize) -> Result<TreeID> {
        let n = self.child_count(parent);
        Ok(self.tree.create_at(parent, index.min(n))?)
    }

    fn child_count(&self, parent: TreeParentId) -> usize {
        self.tree.children_num(parent).unwrap_or(0)
    }

    fn same_parent(&self, id: TreeID, parent: TreeParentId) -> bool {
        self.tree.parent(id) == Some(parent)
    }

    fn is_ancestor(&self, ancestor: TreeID, mut node: TreeID) -> bool {
        while let Some(TreeParentId::Node(p)) = self.tree.parent(node) {
            if p == ancestor {
                return true;
            }
            node = p;
        }
        false
    }

    /// Commits an edit. Edits outside [`Notebook::undoable`] carry [`EDIT_ORIGIN`], which the
    /// undo leaves alone: taking back a page edit never takes back what was done beside it.
    fn commit(&self) {
        let recorded = self.recording.load(std::sync::atomic::Ordering::Acquire);
        self.doc.set_next_commit_origin(if recorded { PAGE_ORIGIN } else { EDIT_ORIGIN });
        self.doc.commit();
    }

    // --- persistence and sync -------------------------------------------------------------

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        Ok(self.doc.export(ExportMode::Snapshot)?)
    }

    /// The version this replica has (send it to a peer; it answers with [`Self::updates_since`]).
    pub fn version(&self) -> Vec<u8> {
        self.doc.oplog_vv().encode()
    }

    /// Everything a peer at `version` is missing.
    pub fn updates_since(&self, version: &[u8]) -> Result<Vec<u8>> {
        let vv = VersionVector::decode(version).map_err(|e| Error::Format(e.to_string()))?;
        Ok(self.doc.export(ExportMode::updates(&vv))?)
    }

    /// Merges updates or a snapshot from another replica.
    pub fn import(&self, bytes: &[u8]) -> Result<()> {
        self.doc.import(bytes)?;
        Ok(())
    }

    /// Whether this copy's history reaches `version` (it can be brought back to it).
    pub fn holds_version(&self, version: &[u8]) -> bool {
        crate::versions::holds(&self.doc, version)
    }

    /// Brings the notebook back to `version` (restoring a backup in place) with new operations,
    /// so every device follows. Returns whether anything changed.
    pub fn revert_to_version(&self, version: &[u8]) -> Result<bool> {
        crate::versions::revert(&self.doc, version, EDIT_ORIGIN)
    }
}

fn value_str(v: Option<ValueOrContainer>) -> String {
    match v {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => s.to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod band_tests {
    use super::*;

    #[test]
    fn heights_map_around_inserted_space() {
        let mut s = SheetSpec::a4(Background::Blank);
        s.gaps = vec![(100.0, 50.0)];
        assert_eq!(s.base_y(80.0), Some(80.0));
        assert_eq!(s.base_y(120.0), None, "in the inserted space");
        assert_eq!(s.base_y(160.0), Some(110.0));
        assert_eq!(s.sheet_y(110.0), 160.0);
        assert_eq!(s.sheet_y(80.0), 80.0);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pages_can_be_marked_to_find_again() {
        let nb = Notebook::create(1, "x").unwrap();
        let (a, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let (b, _) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
        assert!(nb.marked().is_empty());
        nb.set_marked(&b, true).unwrap();
        nb.set_marked(&a, true).unwrap();
        assert_eq!(nb.marked(), vec![a.clone(), b.clone()], "in outline order");
        nb.set_marked(&a, false).unwrap();
        assert_eq!(nb.marked(), vec![b.clone()]);
        let g = nb.add_group(None, 2, "G").unwrap();
        assert!(nb.set_marked(&g, true).is_err(), "groups aren't pages");
    }

    #[test]
    fn notebooks_carry_their_folder_tags_and_pin() {
        let nb = Notebook::create(1, "Analysis").unwrap();
        nb.set_folder(" Uni / WS26/ ").unwrap();
        assert_eq!(nb.folder(), "Uni/WS26");
        assert_eq!(folder_path("/"), "");
        assert!(nb.tags().is_empty() && !nb.pinned());
        nb.set_tags(&["Mathe".into(), " Prüfung ".into(), "mathe".into(), "".into()]).unwrap();
        assert_eq!(nb.tags(), vec!["Mathe", "Prüfung"]);
        nb.set_pinned(true).unwrap();
        // They travel with the notebook (another device loads the same document).
        let copy = Notebook::load(2, &nb.snapshot().unwrap()).unwrap();
        assert_eq!((copy.folder(), copy.tags(), copy.pinned()), ("Uni/WS26".to_string(), vec!["Mathe".to_string(), "Prüfung".to_string()], true));
        nb.set_tags(&[]).unwrap();
        assert!(nb.tags().is_empty());
    }

    use super::*;

    fn titles(nb: &Notebook, all: bool) -> Vec<String> {
        nb.outline(all)
            .into_iter()
            .map(|r| match r {
                OutlineRow::Group { title, depth, collapsed, count, .. } => format!("{}G:{title}{}({count})", "  ".repeat(depth as usize), if collapsed { "+" } else { "" }),
                OutlineRow::Sheet { depth, left, right, .. } => format!("{}S[{}|{}]", "  ".repeat(depth as usize), left.len(), right.len()),
            })
            .collect()
    }

    fn pdf_spec() -> SheetSpec {
        SheetSpec { pdf: Some(("b".repeat(64), 0)), ..SheetSpec::a4(Background::Blank) }
    }

    #[test]
    fn inserted_space_makes_pages_longer_and_splits_pdf_pages() {
        let a4 = SheetSpec::a4(Background::Lines);
        // Room at the bottom: what lies below moves into it, the page keeps its size.
        let p = plan_space(&a4, 400.0, 100.0, Below { top: Some(420.0), bottom: Some(600.0) });
        assert_eq!((p.dy, p.height), (100.0, 842.0));
        // Pushed past the bottom: the page grows just enough (nothing goes to the next page).
        let p = plan_space(&a4, 400.0, 100.0, Below { top: Some(420.0), bottom: Some(800.0) });
        assert_eq!((p.dy, p.height), (100.0, 912.0));
        assert!(p.gaps.is_empty());
        // Taking space out stops where the ink below would reach the line.
        let p = plan_space(&a4, 300.0, -300.0, Below { top: Some(500.0), bottom: Some(600.0) });
        assert_eq!((p.dy, p.height), (-200.0, 842.0));
        assert_eq!(plan_space(&a4, 300.0, -50.0, Below::default()).dy, 0.0, "nothing below: nothing to pull up");
        // Nothing below to push: the page gets longer by the space all the same.
        let p = plan_space(&a4, 800.0, 60.0, Below::default());
        assert_eq!((p.dy, p.height), (60.0, 902.0));
        let max = crate::format::MAX_PT;
        assert_eq!(plan_space(&SheetSpec { height: max - 10.0, ..a4.clone() }, max - 100.0, 60.0, Below::default()).height, max, "not past the largest page");

        // A PDF page splits where the space goes in and grows by it.
        let pdf = pdf_spec();
        let p = plan_space(&pdf, 300.0, 100.0, Below::default());
        assert_eq!((p.dy, p.height, p.gaps.clone()), (100.0, 942.0, vec![(300.0, 100.0)]));
        let one = SheetSpec { height: p.height, gaps: p.gaps, ..pdf.clone() };
        assert_eq!(one.base_height(), 842.0);
        assert_eq!(one.bands(), vec![Band { src: 0.0, len: 300.0, dst: 0.0 }, Band { src: 300.0, len: 542.0, dst: 400.0 }]);
        // More space inside the blank part widens that gap; further down, a new gap where the PDF is.
        let p = plan_space(&one, 350.0, 50.0, Below::default());
        assert_eq!(p.gaps, vec![(300.0, 150.0)]);
        let p = plan_space(&one, 500.0, 40.0, Below::default());
        assert_eq!((p.height, p.gaps), (982.0, vec![(300.0, 100.0), (400.0, 40.0)]));
        // Out again: only the blank space, and not past the ink below it.
        let p = plan_space(&one, 320.0, -200.0, Below { top: Some(460.0), bottom: Some(900.0) });
        assert_eq!((p.dy, p.height, p.gaps), (-80.0, 862.0, vec![(300.0, 20.0)]));
        let p = plan_space(&one, 300.0, -100.0, Below::default());
        assert_eq!((p.dy, p.height, p.gaps.is_empty()), (-100.0, 842.0, true), "all of it: the PDF is whole again");
        assert_eq!(plan_space(&one, 200.0, -50.0, Below::default()).dy, 0.0, "the printed sheet never shrinks");
    }

    #[test]
    fn space_goes_in_sideways_too() {
        let a4 = SheetSpec::a4(Background::Grid);
        // Room at the right: what lies right of the line moves into it, the page keeps its width.
        let p = plan_space_x(&a4, 200.0, 100.0, Below { top: Some(220.0), bottom: Some(400.0) });
        assert_eq!((p.dx, p.width), (100.0, 595.0));
        // Pushed past the right edge: the page gets just wide enough.
        let p = plan_space_x(&a4, 200.0, 100.0, Below { top: Some(220.0), bottom: Some(560.0) });
        assert_eq!((p.dx, p.width), (100.0, 672.0));
        // Nothing to push: wider by the space.
        assert_eq!(plan_space_x(&a4, 500.0, 80.0, Below::default()), SpacePlanX { dx: 80.0, width: 675.0 });
        // Out again: not past what lies right of the line; with nothing there, nothing.
        assert_eq!(plan_space_x(&a4, 200.0, -300.0, Below { top: Some(260.0), bottom: Some(400.0) }).dx, -60.0);
        assert_eq!(plan_space_x(&a4, 200.0, -50.0, Below::default()).dx, 0.0);
        // A PDF page keeps its width.
        assert_eq!(plan_space_x(&pdf_spec(), 200.0, 50.0, Below::default()), SpacePlanX { dx: 0.0, width: 595.0 });
    }

    #[test]
    fn reshape_keeps_height_and_gaps_and_refuses_gaps_on_plain_pages() {
        let nb = Notebook::create(1, "Platz").unwrap();
        let (pdf, _) = nb.add_sheet(None, 0, &pdf_spec()).unwrap();
        let (plain, _) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
        nb.reshape(&pdf, 942.0, &[(300.0, 100.0)]).unwrap();
        nb.reshape(&plain, 900.0, &[]).unwrap();
        assert!(nb.reshape(&plain, 900.0, &[(10.0, 5.0)]).is_err());
        let specs = nb.sheet_specs();
        let s = specs.values().find(|s| s.pdf.is_some()).unwrap();
        assert_eq!((s.height, s.gaps.clone(), s.base_height()), (942.0, vec![(300.0, 100.0)], 842.0));
        assert!(specs.values().any(|s| s.pdf.is_none() && s.height == 900.0));
        let bytes = nb.snapshot().unwrap();
        let again = Notebook::load(2, &bytes).unwrap();
        assert!(again.sheet_specs().values().any(|s| s.gaps == vec![(300.0, 100.0)]));
    }

    #[test]
    fn a_page_turns_to_landscape_or_takes_any_size_but_pdf_pages_and_boards_keep_theirs() {
        let nb = Notebook::create(1, "Formate").unwrap();
        let (s1, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let (side, _) = nb.add_side_sheet(&s1, Side::Right, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        nb.set_size(&s1, 842.0, 595.0).unwrap();
        nb.set_size(&side, 300.0, 400.0).unwrap();
        let specs: Vec<_> = nb.sheet_specs().into_values().map(|s| (s.width, s.height, s.background)).collect();
        assert!(specs.contains(&(842.0, 595.0, Background::Grid)), "paper stays: {specs:?}");
        assert!(specs.contains(&(300.0, 400.0, Background::Blank)));
        assert!(nb.set_size(&s1, 10.0, 595.0).is_err(), "too small");
        assert!(nb.set_size(&s1, f32::NAN, 595.0).is_err());
        let (pdf, _) = nb.add_sheet(None, 1, &SheetSpec { pdf: Some(("b".repeat(64), 0)), ..SheetSpec::a4(Background::Blank) }).unwrap();
        let (board, _) = nb.add_sheet(None, 2, &SheetSpec::board()).unwrap();
        assert!(nb.set_size(&pdf, 842.0, 595.0).is_err());
        assert!(nb.set_size(&board, 842.0, 595.0).is_err());
        let g = nb.add_group(None, 3, "G").unwrap();
        assert!(nb.set_size(&g, 842.0, 595.0).is_err());
        // It syncs like every other change.
        let other = Notebook::load(2, &nb.snapshot().unwrap()).unwrap();
        assert!(other.sheet_specs().values().any(|s| (s.width, s.height) == (842.0, 595.0)));
    }

    #[test]
    fn a_page_turns_by_quarters_pdf_pages_too_but_not_boards_or_split_pdf_pages() {
        let nb = Notebook::create(1, "Drehen").unwrap();
        let (plain, sheet) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Lines)).unwrap();
        let (id, before, after) = nb.turn(&plain, 1).unwrap();
        assert_eq!(id, sheet);
        assert_eq!((before.width, before.height, after.width, after.height, after.turns), (595.0, 842.0, 842.0, 595.0, 0), "plain pages only swap their size");
        assert_eq!(nb.turn(&plain, 2).unwrap().2.width, 842.0, "half a turn keeps the size");
        let (pdf, _) = nb.add_sheet(None, 1, &SheetSpec { pdf: Some(("b".repeat(64), 0)), ..SheetSpec::a4(Background::Blank) }).unwrap();
        let (_, _, a) = nb.turn(&pdf, -1).unwrap();
        assert_eq!((a.width, a.height, a.turns), (842.0, 595.0, 3), "a quarter back is three forward");
        nb.turn(&pdf, 1).unwrap();
        let spec = nb.sheet_specs().into_values().find(|s| s.pdf.is_some()).unwrap();
        assert_eq!((spec.width, spec.turns), (595.0, 0), "upright again");
        nb.turn(&pdf, 1).unwrap();
        // Another device (and a copy loaded again) sees the turned PDF page.
        let other = Notebook::load(2, &nb.snapshot().unwrap()).unwrap();
        assert!(other.sheet_specs().values().any(|s| s.pdf.is_some() && s.turns == 1 && s.width == 842.0));
        let (board, _) = nb.add_sheet(None, 2, &SheetSpec::board()).unwrap();
        assert!(nb.turn(&board, 1).is_err(), "boards don't turn");
        let (text, _) = nb.add_sheet(None, 2, &SheetSpec::a4(Background::Text)).unwrap();
        assert!(nb.turn(&text, 1).is_err(), "text pages don't turn");
        let (split, _) = nb.add_sheet(None, 3, &SheetSpec { pdf: Some(("c".repeat(64), 0)), gaps: vec![(100.0, 50.0)], height: 892.0, ..SheetSpec::a4(Background::Blank) }).unwrap();
        assert!(nb.turn(&split, 1).is_err(), "a PDF page split by space doesn't turn");
        let g = nb.add_group(None, 4, "G").unwrap();
        assert!(nb.turn(&g, 1).is_err());
        // Turned pages undo as one page edit.
        nb.undoable(|n| n.turn(&plain, 1).map(|_| ())).unwrap();
        assert!(nb.undo().unwrap());
        assert!(nb.sheet_specs().values().any(|s| s.pdf.is_none() && !s.is_board() && s.width == 842.0));
    }

    #[test]
    fn picked_pages_move_together_in_their_order() {
        let nb = Notebook::create(1, "Mehrere").unwrap();
        let a4 = SheetSpec::a4(Background::Grid);
        let nodes: Vec<NodeId> = (0..5).map(|i| nb.add_sheet(None, i, &a4).unwrap().0).collect();
        for (i, t) in ["A", "B", "C", "D", "E"].iter().enumerate() {
            nb.set_title_of(&nodes[i], t).unwrap();
        }
        let g = nb.add_group(None, 5, "G").unwrap();
        let names = |nb: &Notebook| nb.outline(true).into_iter().map(|r| match r { OutlineRow::Group { title, .. } | OutlineRow::Sheet { title, .. } => title }).collect::<Vec<_>>();
        // B and D into the group, in their order.
        assert_eq!(nb.move_nodes(&[nodes[1].clone(), nodes[3].clone()], Some(&g), 0).unwrap(), 2);
        assert_eq!(names(&nb), ["A", "C", "E", "G", "B", "D"]);
        // E and A to the start of the main column: E first.
        assert_eq!(nb.move_nodes(&[nodes[4].clone(), nodes[0].clone()], None, 0).unwrap(), 2);
        assert_eq!(names(&nb), ["E", "A", "C", "G", "B", "D"]);
        // A and C to the end (after the group), A first; as one undo step.
        nb.undoable(|n| n.move_nodes(&[nodes[0].clone(), nodes[2].clone()], None, usize::MAX)).unwrap();
        assert_eq!(names(&nb), ["E", "G", "B", "D", "A", "C"]);
        assert!(nb.undo().unwrap());
        assert_eq!(names(&nb), ["E", "A", "C", "G", "B", "D"]);
    }

    #[test]
    fn paper_changes_after_creation_also_on_side_sheets() {
        let nb = Notebook::create(1, "p").unwrap();
        let g = nb.add_group(None, 0, "G").unwrap();
        let (s1, _) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
        let (side, _) = nb.add_side_sheet(&s1, Side::Left, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        nb.set_paper(&s1, Background::Lines, 24.0).unwrap();
        nb.set_paper(&side, Background::Dots, 18.0).unwrap();
        assert!(nb.set_paper(&g, Background::Lines, 20.0).is_err(), "groups have no paper");
        let row = nb.outline(true).into_iter().find_map(|r| match r { OutlineRow::Sheet { spec, left, .. } => Some((spec, left)), _ => None }).unwrap();
        assert_eq!((row.0.background, row.0.spacing, row.0.width), (Background::Lines, 24.0, 595.0));
        assert_eq!((row.1[0].spec.background, row.1[0].spec.spacing), (Background::Dots, 18.0));
    }

    #[test]
    fn groups_sheets_and_side_sheets() {
        let nb = Notebook::create(1, "Mathe WS26").unwrap();
        let (s1, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let weekly = nb.add_group(None, 9, "Wöchentliche Aufgaben").unwrap();
        let w1 = nb.add_group(Some(&weekly), 0, "Week01").unwrap();
        nb.add_sheet(Some(&w1), 0, &SheetSpec::a4(Background::Lines)).unwrap();
        nb.add_sheet(Some(&w1), 1, &SheetSpec::board()).unwrap();
        nb.add_side_sheet(&s1, Side::Right, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        nb.add_side_sheet(&s1, Side::Right, 5, &SheetSpec::a4(Background::Blank)).unwrap();
        nb.add_side_sheet(&s1, Side::Left, 0, &SheetSpec::a4(Background::Dots)).unwrap();
        assert_eq!(titles(&nb, false), vec!["S[1|2]", "G:Wöchentliche Aufgaben(2)", "  G:Week01(2)", "    S[0|0]", "    S[0|0]"]);
        nb.set_collapsed(&w1, true).unwrap();
        assert_eq!(titles(&nb, false), vec!["S[1|2]", "G:Wöchentliche Aufgaben(2)", "  G:Week01+(2)"]);
        assert_eq!(titles(&nb, true).len(), 5);
        assert_eq!(nb.sheet_order().len(), 6);
        // Side sheets at the end: the three main sheets first, in the same order.
        let (inline, at_end) = (nb.sheet_order(), nb.sheet_order_by(ExportOrder::SidesAtEnd));
        assert_eq!(at_end.len(), 6);
        assert_eq!(at_end[..3], [inline[1].clone(), inline[4].clone(), inline[5].clone()]);
        assert_eq!(at_end[3..], [inline[0].clone(), inline[2].clone(), inline[3].clone()]);
        // A side sheet of a side sheet, or a sheet inside a sheet, is refused.
        assert!(nb.add_sheet(Some(&s1), 0, &SheetSpec::board()).is_err());
        assert!(nb.move_node(&weekly, Some(&w1), 0).is_err());
    }

    #[test]
    fn page_edits_undo_and_redo_one_step_at_a_time_and_leave_the_rest_alone() {
        let nb = Notebook::create(1, "x").unwrap();
        let (a, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let (b, _) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Lines)).unwrap();
        let start = titles(&nb, true);
        assert!(!nb.can_undo(), "plain edits are not recorded");
        // Three steps: a page added and named (one step), the paper changed, a page moved.
        let (c, _) = nb.undoable(|nb| { let (c, s) = nb.add_sheet(None, 2, &SheetSpec::a4(Background::Dots))?; nb.set_title_of(&c, "Neu")?; Ok::<_, Error>((c, s)) }).unwrap();
        nb.undoable(|nb| nb.set_paper(&a, Background::Blank, 0.0)).unwrap();
        nb.undoable(|nb| nb.move_node(&b, None, 0)).unwrap();
        let after = titles(&nb, true);
        // Beside them: the title and a fold, which undo leaves alone.
        nb.set_title("Anders").unwrap();
        assert!(nb.undo().unwrap());
        assert_eq!(nb.outline(true).iter().filter_map(|r| if let OutlineRow::Sheet { node, .. } = r { Some(node.clone()) } else { None }).next(), Some(a.clone()), "the move is back");
        assert!(nb.undo().unwrap());
        assert_eq!(nb.sheet_specs().values().filter(|s| s.background == Background::Grid).count(), 1, "the paper is back");
        assert!(nb.undo().unwrap());
        assert_eq!(titles(&nb, true), start, "the added page is gone, name and all");
        assert!(!nb.undo().unwrap());
        assert_eq!(nb.title(), "Anders", "the title stays");
        // Redo brings all three back.
        assert!(nb.redo().unwrap() && nb.redo().unwrap() && nb.redo().unwrap());
        assert_eq!(titles(&nb, true), after);
        let _ = c;
        assert!(!nb.redo().unwrap());
    }

    /// A step that changes nothing (a name confirmed as it was, the same paper again, nothing
    /// moved) is no step: the apps add no entry to their timeline for it.
    #[test]
    fn a_page_edit_that_changes_nothing_is_no_step() {
        let nb = Notebook::create(1, "x").unwrap();
        let (a, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        nb.undoable(|nb| nb.set_title_of(&a, "Eins")).unwrap();
        assert!(nb.last_step_recorded());
        nb.undoable(|nb| nb.set_title_of(&a, "Eins")).unwrap();
        assert!(!nb.last_step_recorded(), "the same name again");
        nb.undoable(|nb| nb.set_paper(&a, Background::Grid, 0.0).map(|_| ())).unwrap();
        let again = nb.last_step_recorded();
        nb.undoable(|nb| nb.move_nodes(&[], None, 0)).unwrap();
        assert!(!nb.last_step_recorded(), "nothing moved");
        // One undo takes back the name (the paper, if it was no change, is no step).
        let steps = 1 + usize::from(again);
        for _ in 0..steps {
            assert!(nb.undo().unwrap());
        }
        assert!(!nb.undo().unwrap(), "no empty steps left over");
    }

    #[test]
    fn undo_of_a_delete_keeps_what_another_device_did_meanwhile() {
        let nb = Notebook::create(1, "x").unwrap();
        let (a, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let (b, sheet_b) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
        let other = Notebook::load(2, &nb.snapshot().unwrap()).unwrap();
        nb.delete_undoable(&b).unwrap();
        // The other device renames page a meanwhile; it arrives here.
        other.set_title_of(&a, "Von drüben").unwrap();
        nb.import(&other.snapshot().unwrap()).unwrap();
        assert!(nb.undo().unwrap());
        assert!(nb.sheet_order().contains(&sheet_b), "the page is back (its node may get a new id)");
        let named = nb.outline(true).into_iter().any(|r| matches!(r, OutlineRow::Sheet { node, title, .. } if node == a && title == "Von drüben"));
        assert!(named, "the rename from the other device stays");
    }

    #[test]
    fn a_deleted_page_comes_back_with_its_side_sheets() {
        let nb = Notebook::create(1, "x").unwrap();
        nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        let (s2, sheet2) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Lines)).unwrap();
        nb.add_sheet(None, 2, &SheetSpec::a4(Background::Dots)).unwrap();
        let (side, _) = nb.add_side_sheet(&s2, Side::Right, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let before = titles(&nb, true);
        // A side sheet alone.
        nb.delete_undoable(&side).unwrap();
        assert_eq!(titles(&nb, true)[1], "S[0|0]");
        assert!(nb.undo_delete().unwrap());
        assert_eq!(titles(&nb, true), before);
        // A page with its side sheet, back in its place, with the same sheet.
        nb.delete_undoable(&s2).unwrap();
        assert_eq!(titles(&nb, true).len(), 2);
        assert!(nb.undo_delete().unwrap());
        assert_eq!(titles(&nb, true), before);
        assert_eq!(nb.sheet_order()[1], sheet2);
        // Only once.
        assert!(!nb.undo_delete().unwrap());
        // It survives a save and reload.
        let again = Notebook::load(1, &nb.snapshot().unwrap()).unwrap();
        assert_eq!(titles(&again, true), before);
    }

    #[test]
    fn concurrent_edits_converge() {
        let a = Notebook::create(1, "x").unwrap();
        let (s, _) = a.add_sheet(None, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let b = Notebook::load(2, &a.snapshot().unwrap()).unwrap();
        // Concurrently: A inserts before, B adds a side sheet and a group after.
        a.add_sheet(None, 0, &SheetSpec::board()).unwrap();
        b.add_side_sheet(&s, Side::Right, 0, &SheetSpec::a4(Background::Lines)).unwrap();
        b.add_group(None, 9, "Notes").unwrap();
        let (va, vb) = (a.version(), b.version());
        a.import(&b.updates_since(&va).unwrap()).unwrap();
        b.import(&a.updates_since(&vb).unwrap()).unwrap();
        assert_eq!(titles(&a, true), titles(&b, true));
        assert_eq!(titles(&a, true), vec!["S[0|0]", "S[0|1]", "G:Notes(0)"]);
    }

    #[test]
    fn moving_into_a_group_and_back() {
        let nb = Notebook::create(1, "x").unwrap();
        let g = nb.add_group(None, 0, "G").unwrap();
        let (s, _) = nb.add_sheet(None, 1, &SheetSpec::board()).unwrap();
        nb.move_node(&s, Some(&g), 0).unwrap();
        assert_eq!(titles(&nb, true), vec!["G:G(1)", "  S[0|0]"]);
        nb.move_node(&s, None, 0).unwrap();
        assert_eq!(titles(&nb, true), vec!["S[0|0]", "G:G(0)"]);
        nb.delete(&g).unwrap();
        assert_eq!(titles(&nb, true), vec!["S[0|0]"]);
    }
    #[test]
    fn web_pages_keep_their_address_and_size_and_older_apps_see_a_page_of_that_size() {
        let nb = Notebook::create(1, "x").unwrap();
        let spec = crate::webpage::new_spec("https://example.org/a", "laptop").unwrap();
        let (node, sheet) = nb.add_sheet(None, 0, &spec).unwrap();
        let (plain, _) = nb.add_sheet(None, 1, &SheetSpec::a4(Background::Grid)).unwrap();
        // Round trip, also on another device.
        let b = Notebook::load(2, &nb.snapshot().unwrap()).unwrap();
        for n in [&nb, &b] {
            let specs = n.sheet_specs();
            assert_eq!(specs[&sheet], spec);
            assert!(specs[&sheet].is_web());
            assert_eq!(specs.values().filter(|s| s.web.is_none()).count(), 1, "the other page is no web page");
        }
        // What an app that predates web pages reads (the keys it knows): a blank page of the
        // format's size (the web page's picture lies on it as a picture, see sheet.rs).
        let id = nb.node(&node).unwrap();
        assert_eq!((nb.meta_f64(id, K_W), nb.meta_f64(id, K_H), nb.meta_string(id, K_BG)), (960.0, 540.0, "blank".to_string()));
        // No web page without a size or a web address.
        assert!(nb.add_sheet(None, 0, &SheetSpec { web: Some("https://x.test".into()), ..SheetSpec::board() }).is_err());
        assert!(nb.add_sheet(None, 0, &SheetSpec { web: Some("file:///etc/passwd".into()), ..SheetSpec::a4(Background::Blank) }).is_err());
        // It doesn't turn and takes no space; a new format is fine.
        assert!(nb.turn(&node, 1).is_err());
        assert!(nb.reshape(&node, 900.0, &[]).is_err());
        assert_eq!(plan_space(&spec, 100.0, 50.0, Below::default()).height, 540.0);
        assert_eq!(plan_space_x(&spec, 100.0, 50.0, Below::default()).width, 960.0);
        nb.set_size(&node, 960.0, 600.0).unwrap();
        // A new address; never anything but a web page; None: an ordinary page.
        nb.set_web(&node, Some("https://example.org/b")).unwrap();
        assert_eq!(nb.sheet_specs()[&sheet].web.as_deref(), Some("https://example.org/b"));
        assert!(nb.set_web(&node, Some("javascript:alert(1)")).is_err());
        assert!(nb.set_web(&plain, Some("https://example.org/")).is_err(), "only web pages");
        nb.set_web(&node, None).unwrap();
        let s = &nb.sheet_specs()[&sheet];
        assert!(s.web.is_none() && !s.is_web());
        assert_eq!((s.width, s.height), (960.0, 600.0));
        // A damaged address from another device: an ordinary page.
        nb.tree.get_meta(id).unwrap().insert(K_WEB, "file:///x").unwrap();
        assert!(nb.sheet_specs()[&sheet].web.is_none());
    }

    #[test]
    fn notebooks_without_web_pages_read_as_before() {
        // A notebook as 0.49 wrote it: no "web" key anywhere.
        let old = Notebook::create(1, "x").unwrap();
        old.add_sheet(None, 0, &SheetSpec::a4(Background::Lines)).unwrap();
        old.add_sheet(None, 1, &SheetSpec::board()).unwrap();
        let nb = Notebook::load(2, &old.snapshot().unwrap()).unwrap();
        assert!(nb.sheet_specs().values().all(|s| s.web.is_none() && !s.is_web()));
    }
}
