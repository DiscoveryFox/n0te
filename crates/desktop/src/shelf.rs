//! Organising the library: a sidebar (the start, all notebooks, the pinned ones, the folder
//! tree, tags), search, order and cards or list above the notebooks, light right-click menus,
//! small dialogs to move, tag, rename and cover notebooks, several notebooks at once
//! ("Auswählen"), and dragging notebooks onto a folder, "Angeheftet" or a tag. Folder, tags and
//! pin live in each notebook's own document ("Uni/WS26": folders nest with "/"), so they sync
//! with it; a folder made here that holds nothing yet is kept in the laptop's settings. The
//! same rules as the tablet's (LibraryOrg.kt).

use std::collections::{BTreeSet, HashMap, HashSet};

use iced::widget::{Space, button, column, container, pin, responsive, row, scrollable, stack, svg, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Point, Task, Theme};

use n0te_core::notebook::{Notebook, folder_path};

use crate::app::{App, Entry, Message};
use crate::library::{self, fit};
use crate::widgets::{self, Drag, pointer};
use crate::i18n::{tr, trc, trcf, trf};
use crate::theme;
use crate::ui::{self, Glyph, Kind};

// --- state -----------------------------------------------------------------------------------

/// What the library shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Pick {
    /// The start: opened last, pinned, the folders, what lies in none.
    #[default]
    Home,
    All,
    Pinned,
    /// A folder ("Uni/WS26"): its notebooks, its subfolders as tiles before them.
    Folder(String),
    Tag(String),
    /// Notebooks others shared with us (joined as a guest): who has them, whether they are
    /// there now, join / open.
    Shared,
    /// Freunde (friends/): the conversations and what belongs to them.
    Friends,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// "Zuletzt geändert": the newest first.
    #[default]
    Recent,
    Name,
}

/// What a menu or an action is about: notebooks (one, or the ones ticked), a folder ("" =
/// the top level: "Alle Notizbücher") or a tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Notebooks(Vec<String>),
    Folder(String),
    Tag(String),
}

/// A menu row (or a button in the bar of "Auswählen").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open,
    /// A notebook's title, a folder's or a tag's name.
    Rename,
    Move,
    Tags,
    /// Pins, or lets go when every one is pinned already.
    Pin,
    Cover,
    /// The first click asks, the second moves to the trash.
    Trash,
    /// A folder inside the target folder ("" = at the top).
    NewFolder,
    /// The folder goes, what was in it moves one level up (the first click asks).
    Dissolve,
    /// A tag off every notebook (the first click asks).
    Remove,
    /// The notebook as a `.n0te` file in the export folder.
    Export,
    /// "Neues Notizbuch hier" (a folder's menu, 0.53.0): the new notebook dialog for that folder.
    NewNotebook,
}

/// An open menu: what it is about and where it was opened (window position): at the pointer
/// (a right click), or `anchored` by its top right corner (⋯ on a card, as on the tablet), or
/// `above` a button of the "Auswählen" bar. 1.0: a smaller menu may be open in its place
/// (`sub`), the tags' field holds `query`.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub target: Target,
    pub at: Point,
    pub anchored: bool,
    pub above: Option<iced::Rectangle>,
    pub sub: Option<Sub>,
    pub query: String,
}

impl Menu {
    fn new(target: Target, at: Point, anchored: bool) -> Self {
        Menu { target, at, anchored, above: None, sub: None, query: String::new() }
    }
}

/// A smaller menu in a notebook menu's place (1.0, no big windows any more): where it goes (a
/// tap moves it at once), its tags (one field to search or make one), its cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    Move,
    Tags,
    Cover,
}

/// What the last move, drop or pin can be taken back to ("Rückgängig" in its toast): each
/// notebook's folder, tags and pin before, and the toast it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct Undo {
    pub said: String,
    pub before: Vec<(String, String, Vec<String>, bool)>,
}

/// What a name typed into the name dialog is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Naming {
    Notebook(String),
    /// A new folder inside this one ("" = at the top).
    NewFolder(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    Name { what: Naming, text: String },
    /// A folder's dialog: its new name typed, a folder inside, dissolve.
    Folder { path: String, text: String },
    /// A tag's dialog: its new name typed (for every notebook), off every notebook.
    Tag { tag: String, text: String },
}

/// Where dragged notebooks can be let go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drop {
    /// Into a folder ("" = top level: "Alle Notizbücher").
    Folder(String),
    /// "Ohne Ordner" (shown while dragging something that lies in a folder): to the top level.
    Top,
    /// "Angeheftet": pinned.
    Pin,
    /// A tag in the sidebar: it is added.
    Tag(String),
    /// "Neuer Ordner" in this folder ("" = at the top): made, and they go in.
    NewFolder(String),
    /// 1.0: a folder's tile in the middle (held over a moment, it opens), and a part of the
    /// way above the folder's heading ("" = "Start": no folder).
    Tile(String),
    Crumb(String),
}

impl Drop {
    /// The folder a drop here puts notebooks into, if it is one.
    pub fn folder(&self) -> Option<&str> {
        match self {
            Drop::Folder(f) | Drop::Tile(f) | Drop::Crumb(f) => Some(f),
            Drop::Top => Some(""),
            _ => None,
        }
    }
}

/// How long a dragged notebook is held over a closed folder or a folder's tile before it opens.
pub const SPRING_MS: u64 = 700;

/// Notebooks being dragged: which, where the pointer is (window), what is under it.
#[derive(Debug, Clone, PartialEq)]
pub struct Dragging {
    pub ids: Vec<String>,
    pub at: Point,
    pub over: Option<Drop>,
}

#[derive(Debug, Default)]
pub struct Shelf {
    pub pick: Pick,
    pub query: String,
    pub sort: Sort,
    /// Folders folded in the sidebar.
    pub folded: HashSet<String>,
    /// Folders that hold no notebook but show: made here (kept in the settings, `made`) or
    /// emptied here (for this session).
    pub empty: BTreeSet<String>,
    /// Folders made with "Neuer Ordner" that hold no notebook yet: kept in the settings.
    pub made: BTreeSet<String>,
    pub menu: Option<Menu>,
    pub dialog: Option<Dialog>,
    /// "Auswählen": the notebooks ticked (Some while that mode is on).
    pub selected: Option<BTreeSet<String>>,
    /// The row clicked once that asks before it acts (trash, dissolve, a tag off everywhere).
    pub asked: Option<(Target, Action)>,
    pub drag: Option<Dragging>,
    /// "Neues Notizbuch": the folder it goes into ("" = none) and a folder being named there.
    pub new_in: String,
    pub new_in_name: Option<String>,
    /// The folder the one being named goes into ("" = the top level): the column asked in.
    pub new_in_at: String,
    /// The search over the folders of "Neues Notizbuch".
    pub new_in_query: String,
    /// "Als Standard für neue Notizbücher merken".
    pub new_default: bool,
    /// 1.0's new notebook (new_notebook.rs): opened (B) or on the desk (A), the desk's tab, the
    /// cover (as stored), "Genau" for the paper and for the format open, pinned at once, its
    /// tags and one being typed, how many squares the page's handle spans while it is held.
    pub new_open: bool,
    pub new_tab: crate::new_notebook::Tab,
    pub new_cover: String,
    pub new_exact: bool,
    pub new_exact_format: bool,
    pub new_pinned: bool,
    pub new_tags: Vec<String>,
    pub new_tag_text: Option<String>,
    pub new_span: Option<u32>,
    /// The pages written on last, with their pictures ("Zuletzt bearbeitet"), and the first
    /// pages of the notebooks whose cover is their first page (by notebook).
    pub pictures: crate::library::Pictures,
    /// The update dialog was answered for this version ("Später").
    pub update_asked: Option<String>,
    /// "Was ist neu": the notes of the update found, in a dialog.
    pub update_notes: bool,
    /// A narrow window: the sidebar (folded away there) is out over the notebooks.
    pub side_open: bool,
    /// A folder just made ("Neuer Ordner"): its path and its name as typed in its heading,
    /// which is a field (while that folder shows) until Enter, "Fertig" or a step elsewhere names
    /// it. Renamed, moved or dissolved some other way meanwhile, it is forgotten.
    pub naming: Option<(String, String)>,
    /// The last move, drop or pin, to take back from its toast.
    pub undo: Option<Undo>,
    /// While dragging: the folder (tile or folded row) held over, since when (it opens after
    /// a moment, [`SPRING_MS`]).
    pub spring: Option<(String, std::time::Instant)>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Pick(Pick),
    /// A folder in the sidebar: open / folded.
    Fold(String),
    Query(String),
    /// Esc in the search field: empty it.
    ClearQuery,
    Sort(Sort),
    /// Notebooks as a list (else cards); kept in the settings.
    ListView(bool),
    /// The menu for a target at a window position (right click): a folder's or a tag's opens
    /// its dialog.
    Menu(Target, Point),
    /// A notebook's menu from ⋯: the point is the menu's top right corner.
    MenuAt(Target, Point),
    CloseMenu,
    Act(Target, Action),
    /// The dialog's text field (a name).
    Text(String),
    /// 1.0: the open menu's smaller menu (None: back to the menu); the "Auswählen" bar's
    /// Verschieben and Tags open theirs above their button.
    Sub(Option<Sub>),
    MenuAbove(Target, Sub, iced::Rectangle),
    /// Notebooks into a folder ("" = none) at once, with "Rückgängig" in the toast; into a new
    /// folder in the one shown (named in its heading).
    MoveTo(Vec<String>, String),
    /// "Neuer Ordner" in "Verschieben": in this folder (None: in the one shown), they go in.
    MoveNew(Vec<String>, Option<String>),
    /// The tags' "Suchen oder neu"; a tag on / off for all of them; Enter: the tag typed (made
    /// when there is none of that name).
    TagQuery(String),
    TagFlip(Vec<String>, String),
    TagEnter(Vec<String>),
    /// A cover (as stored, core `cover`).
    SetCover(Vec<String>, String),
    /// "Rückgängig" in the toast after a move, a drop or a pin.
    Undo,
    /// The dialog's main button (also Enter in its field).
    Confirm,
    CloseDialog,
    /// "Auswählen" on / off; a card ticked or not; every card shown (or none).
    Select(bool),
    Tick(String),
    SelectAll,
    Drag(String, Drag),
    /// A drop target: a dragged notebook came over it / left it.
    Over(Drop, bool),
    /// Held over a closed folder or a tile long enough ([`SPRING_MS`]): it opens.
    Spring(String),
    /// "Neues Notizbuch": a folder for it ("" = none); "Neuer Ordner" inside a folder (open /
    /// closed), its name, made.
    NewIn(String),
    NewInQuery(String),
    NewInAdd(String),
    NewInName(String),
    NewInMake,
    /// "Als Standard für neue Notizbücher merken".
    NewDefault(bool),
    /// 1.0's new notebook: opened or back on the desk, a tab, a cover, a paper at a size,
    /// "Genau" for the paper and for the format, pinned at once, a tag on/off, one typed and
    /// added; on its first page the squares' handle grabbed, the format's corner dragged to a
    /// size, either let go (true: the corner).
    NewOpen(bool),
    NewTab(crate::new_notebook::Tab),
    NewCover(String),
    NewPaperAt(n0te_core::notebook::Background, f32),
    NewExact(bool),
    NewExactFormat(bool),
    NewPin(bool),
    NewTagFlip(String),
    NewTagText(String),
    NewTagAdd,
    NewPageGrab,
    NewCorner(f32, f32),
    NewPageDone(bool),
    /// A page in "Zuletzt bearbeitet": its notebook, opened at it.
    OpenPage(String, String),
    /// The pictures, drawn off the UI thread.
    Pictures(crate::library::Pictures),
    /// The update dialog's "Später" (for this version).
    UpdateLater(String),
    /// "Was ist neu" (the notes of the update found) shown or closed.
    UpdateNotes(bool),
    /// A narrow window: the sidebar out over the notebooks (☰) or away again.
    Side(bool),
    /// The name of the folder just made, typed in its heading; named (Enter, "Fertig"); left
    /// as it was (Esc).
    Naming(String),
    NamingDone,
    NamingCancel,
}

fn sm(m: Msg) -> Message {
    Message::Shelf(m)
}

// --- folders, tags, filters ------------------------------------------------------------------

/// The folder a folder lies in ("" = top level).
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

/// A folder's own name (the last part of its path).
pub fn name(path: &str) -> &str {
    path.rsplit_once('/').map(|(_, n)| n).unwrap_or(path)
}

/// A folder's name as typed: a "/" would nest, so it becomes a space (like on the tablet).
pub fn folder_name(typed: &str) -> String {
    typed.replace('/', " ").trim().to_string()
}

/// A folder `name` inside `parent`, tidied like the core stores it.
pub fn join(parent: &str, name: &str) -> String {
    folder_path(&format!("{parent}/{name}"))
}

/// Whether `folder` is `path` or lies inside it (every folder lies in the top level "").
pub fn within(folder: &str, path: &str) -> bool {
    path.is_empty() || folder == path || folder.strip_prefix(path).is_some_and(|rest| rest.starts_with('/'))
}

/// `folder` after the folder `from` (with everything in it) moved to `to`; None if it isn't in
/// `from`. Renaming moves it next to itself, dissolving moves it to its parent.
pub fn moved(folder: &str, from: &str, to: &str) -> Option<String> {
    if from.is_empty() || !within(folder, from) {
        return None;
    }
    Some(folder_path(&format!("{to}/{}", &folder[from.len()..])))
}

/// A folder in the sidebar's tree: its notebooks are counted with its subfolders'.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRow {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub count: usize,
    pub children: bool,
}

/// The folder tree from the notebooks' folders and the empty ones of this session: every
/// folder with the ones above it, depth first, sorted by name (ignoring case).
pub fn folder_rows<'a>(folders: impl IntoIterator<Item = &'a str>, empty: impl IntoIterator<Item = &'a str>) -> Vec<FolderRow> {
    let mut count: HashMap<String, usize> = HashMap::new();
    let mut add = |f: &str, n: usize| {
        let f = folder_path(f);
        let mut at = 0;
        while !f.is_empty() {
            let end = f[at..].find('/').map(|i| at + i).unwrap_or(f.len());
            *count.entry(f[..end].to_string()).or_default() += n;
            if end == f.len() {
                break;
            }
            at = end + 1;
        }
    };
    for f in folders {
        add(f, 1);
    }
    for f in empty {
        add(f, 0);
    }
    let key = |p: &str| p.split('/').map(|part| (part.to_lowercase(), part.to_string())).collect::<Vec<_>>();
    let mut paths: Vec<(Vec<(String, String)>, String)> = count.keys().map(|p| (key(p), p.clone())).collect();
    paths.sort();
    let mut rows: Vec<FolderRow> =
        paths.into_iter().map(|(_, p)| FolderRow { name: name(&p).to_string(), depth: p.matches('/').count(), count: count[&p], children: false, path: p }).collect();
    for i in 0..rows.len() {
        rows[i].children = rows.get(i + 1).is_some_and(|next| parent(&next.path) == rows[i].path);
    }
    rows
}

/// The rows the sidebar shows: none inside a folded folder.
pub fn visible<'a>(rows: &'a [FolderRow], folded: &HashSet<String>) -> Vec<&'a FolderRow> {
    rows.iter().filter(|r| !folded.iter().any(|f| r.path != *f && within(&r.path, f))).collect()
}

/// Every tag in the library with how many notebooks carry it, sorted by name; tags that differ
/// only in case are one (the first spelling wins).
pub fn all_tags(entries: &[Entry]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for t in entries.iter().flat_map(|e| e.tags.iter()) {
        match out.iter_mut().find(|(o, _)| o.to_lowercase() == t.to_lowercase()) {
            Some((_, n)) => *n += 1,
            None => out.push((t.clone(), 1)),
        }
    }
    out.sort_by(|a, b| (a.0.to_lowercase(), &a.0).cmp(&(b.0.to_lowercase(), &b.0)));
    out
}

pub fn has_tag(e: &Entry, tag: &str) -> bool {
    e.tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase())
}

/// The tag colours (the pen's inks and a few more), the same as on the tablet.
pub const TAG_COLOURS: [u32; 8] = [0x1E5BD8, 0xD71921, 0x138A47, 0xE08A00, 0x7B3FD0, 0x0AA4B8, 0x8C6239, 0xAD1457];

/// A tag's colour: always the same for the same name, ignoring case (the tablet sums the
/// name's UTF-16 units, so does this).
pub fn tag_colour(tag: &str) -> Color {
    let sum = tag.to_lowercase().encode_utf16().fold(0u32, |s, c| s.wrapping_add(c as u32));
    let v = TAG_COLOURS[(sum % TAG_COLOURS.len() as u32) as usize];
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// For the search: lower case, umlauts spelled out ("Übung" finds "uebung" and the other way).
fn plain(s: &str) -> String {
    s.to_lowercase().replace('ä', "ae").replace('ö', "oe").replace('ü', "ue").replace('ß', "ss")
}

/// Whether a notebook matches the search: every word in its title, folder or tags.
pub fn matches(e: &Entry, query: &str) -> bool {
    let q = plain(query.trim());
    let (title, folder) = (plain(&e.title), plain(&e.folder));
    let tags: Vec<String> = e.tags.iter().map(|t| plain(t)).collect();
    q.split(' ').filter(|w| !w.is_empty()).all(|w| title.contains(w) || folder.contains(w) || tags.iter().any(|t| t.contains(w)))
}

/// The notebooks to show, pinned ones first, then by `sort`: what is picked (in a folder only
/// what lies right in it), or, while something is typed into the search, whatever matches in
/// the whole library (like on the tablet).
pub fn shown<'a>(entries: &'a [Entry], pick: &Pick, query: &str, sort: Sort) -> Vec<&'a Entry> {
    let searching = !query.trim().is_empty();
    let mut out: Vec<&Entry> = entries
        .iter()
        .filter(|e| match pick {
            _ if searching => matches(e, query),
            Pick::Home | Pick::All => true,
            Pick::Pinned => e.pinned,
            Pick::Folder(f) => e.folder == *f,
            Pick::Tag(t) => has_tag(e, t),
            // (Shown as a list of their own: `library::shared_list`.)
            Pick::Shared | Pick::Friends => false,
        })
        .collect();
    out.sort_by(|a, b| {
        let by = match sort {
            Sort::Recent => b.modified.cmp(&a.modified),
            Sort::Name => std::cmp::Ordering::Equal,
        };
        b.pinned.cmp(&a.pinned).then(by).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())).then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// The folders right inside `path` ("" = the top level).
pub fn subfolders<'a>(rows: &'a [FolderRow], path: &str) -> Vec<&'a FolderRow> {
    rows.iter().filter(|r| parent(&r.path) == path).collect()
}

impl Shelf {
    /// A new notebook begins: on the desk, at its paper, with the cover kept for new ones.
    pub fn start_new(&mut self, cover: &str) {
        self.new_open = false;
        self.new_tab = crate::new_notebook::Tab::default();
        self.new_cover = cover.to_string();
        self.new_exact = false;
        self.new_exact_format = false;
        self.new_pinned = false;
        self.new_tags.clear();
        self.new_tag_text = None;
        self.new_span = None;
    }

    /// Esc: closes what is open, one thing at a time (true: something was).
    pub fn escape(&mut self) -> bool {
        let closed = self.menu.take().is_some() || self.dialog.take().is_some() || self.drag.take().is_some() || self.selected.take().is_some();
        if closed {
            self.asked = None;
        }
        closed
    }
}

// --- ids (tests find the widgets by them) ----------------------------------------------------

pub fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-library-search")
}

/// The text field of the open dialog.
pub fn field_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-library-field")
}

pub fn card_id(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-card-{id}"))
}

/// A notebook in the start's "Zuletzt geöffnet".
pub fn recent_id(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-recent-{id}"))
}

/// A sidebar row that isn't a folder or tag: "start", "pinned", "top" ("Ohne Ordner" while dragging).
pub fn side_id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-side-{what}"))
}

/// A part of the way at the top of a folder ("" = "Start").
pub fn crumb_id(path: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-crumb-{path}"))
}

/// A notebook's sync mark (on its card or row).
pub fn sync_mark_id(notebook: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("sync-mark-{notebook}"))
}

/// The "+ Ordner" chip beside a folder's heading.
pub fn new_subfolder_id() -> iced::widget::Id {
    iced::widget::Id::new("new-subfolder")
}

/// The "Neuer Ordner" tile on the start.
pub fn new_folder_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-new-folder")
}

/// ⋯ on a notebook's card or row ("recent-<id>": its small card in "Zuletzt geöffnet").
pub fn dots_id(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-dots-{id}"))
}

/// A section of the start ("Zuletzt geöffnet", "Angeheftet", "Ordner", "Ohne Ordner").
pub fn section_id(title: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-section-{title}"))
}

/// A folder's row in the sidebar ("" = "Alle Notizbücher").
pub fn folder_id(path: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-folder-{path}"))
}

pub fn tile_id(path: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-tile-{path}"))
}

pub fn tag_id(tag: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-tag-{}", tag.to_lowercase()))
}

/// A tag's switch in the tags dialog.
pub fn tag_switch_id(tag: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-tag-switch-{}", tag.to_lowercase()))
}

pub fn menu_id(a: Action) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-menu-{a:?}"))
}

/// A folder in the move dialog ("" = top level).
pub fn pick_id(path: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-move-{path}"))
}

// --- views -----------------------------------------------------------------------------------

/// The sidebar's width (Android's 240 dp).
pub const WIDTH: f32 = 240.0;
/// A menu's width (CardMenu).
const MENU_W: f32 = 220.0;
/// A menu row's height: 10 above and below an 18 px line (MenuRow).
const MENU_ROW: f32 = 38.0;

/// A row of the sidebar or the move dialog: rounded, lit when picked, red while a dragged card
/// is over it; a little lighter under the pointer.
fn side_style(on: bool, over: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    target_style(on, false, over)
}

/// A row that takes dragged notebooks: `lit` while something is dragged (every target shows,
/// 1.0), in the accent while it is over it.
fn target_style(on: bool, lit: bool, over: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if over {
            Some(theme::alpha(theme::p().accent, 0.3))
        } else if on {
            Some(theme::p().surface_2)
        } else if hovered {
            Some(theme::alpha(theme::p().text, if theme::p().dark { 0.06 } else { 0.05 }))
        } else {
            None
        };
        let (color, width) = if over { (theme::p().accent, 1.5) } else if lit { (lit_line(), 1.0) } else { (Color::TRANSPARENT, 0.0) };
        button::Style { background: bg.map(Background::Color), text_color: theme::p().text, border: Border { radius: 10.0.into(), color, width }, ..Default::default() }
    }
}

/// The outline every drop target gets while something is dragged.
fn lit_line() -> Color {
    theme::alpha(theme::p().muted, 0.55)
}

/// A small button that only lights up under the pointer (the "+" by "Ordner", a folder's arrow).
fn quiet_style(radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style { background: hovered.then(|| Background::Color(theme::alpha(theme::p().text, 0.08))), border: Border { radius: radius.into(), ..Default::default() }, ..Default::default() }
    }
}

/// How many, in small meta type.
fn count<'a>(n: Option<usize>) -> Element<'a, Message> {
    text(n.map(|n| n.to_string()).unwrap_or_default()).font(theme::meta_font()).size(12).color(theme::p().muted).into()
}

/// A name in the sidebar, in the design's face (as on the tablet), shortened to its room.
fn side_name<'a>(name: &str, on: bool) -> Element<'a, Message> {
    let body = theme::look().fonts.body;
    let line = move |t: String| -> Element<'a, Message> { text(t).font(theme::face(body, on)).size(theme::sized(body, 14.0)).color(theme::p().text).wrapping(text::Wrapping::None).into() };
    container(widgets::shorten(name, "", line)).width(Length::Fill).into()
}

/// A row of the sidebar (SideRow): icon, name, how many.
fn side_row<'a>(g: Glyph, label: &str, n: Option<usize>, on: bool, over: bool, msg: Msg) -> button::Button<'a, Message> {
    let content = row![
        ui::glyph(g, if on { theme::p().text } else { theme::p().muted }, 18.0),
        side_name(label, on),
        count(n),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    button(content).padding([8, 10]).width(Length::Fill).on_press(sm(msg)).style(side_style(on, over))
}

/// The library's sidebar: the start, all notebooks, the pinned ones, the folder tree, the tags.
pub fn sidebar(app: &App) -> Element<'_, Message> {
    let s = &app.shelf;
    let dragging = s.drag.as_ref();
    let lit = dragging.is_some();
    let over = |d: Drop| s.drag.as_ref().is_some_and(|g| g.over.as_ref() == Some(&d));
    let muted = theme::p().muted;
    // While searching the whole library nothing is picked.
    let picked = |p: &Pick| s.query.trim().is_empty() && s.pick == *p;
    let mut list = column![].spacing(1);
    list = list.push(container(side_row(Glyph::Home, tr("Start"), None, picked(&Pick::Home), false, Msg::Pick(Pick::Home))).id(side_id("start")));
    let all = side_row(Glyph::Page, tr("Alle Notizbücher"), Some(app.entries.len()), picked(&Pick::All), over(Drop::Folder(String::new())), Msg::Pick(Pick::All)).style(target_style(picked(&Pick::All), lit, over(Drop::Folder(String::new()))));
    list = list.push(container(drop_target(all, Some(Target::Folder(String::new())), Drop::Folder(String::new()), dragging.is_some())).id(folder_id("")));
    // "Angeheftet" pins what is let go there. While dragging, the rows only shown then go to
    // the sidebar's foot (1.0): the folder list doesn't slip down under the pointer.
    let pinned = app.entries.iter().filter(|e| e.pinned).count();
    if pinned > 0 {
        let b = side_row(Glyph::Pin, tr("Angeheftet"), Some(pinned), picked(&Pick::Pinned), over(Drop::Pin), Msg::Pick(Pick::Pinned)).style(target_style(picked(&Pick::Pinned), lit, over(Drop::Pin)));
        list = list.push(container(drop_target(b, None, Drop::Pin, dragging.is_some())).id(side_id("pinned")));
    }
    // Shared with me: what others shared (joined as a guest), when there is any.
    if !app.shared_with_me.is_empty() {
        let n = app.shared_with_me.iter().filter(|j| !j.revoked).count();
        list = list.push(container(side_row(Glyph::Share, tr("Geteilt mit mir"), Some(n), picked(&Pick::Shared), false, Msg::Pick(Pick::Shared))).id(side_id("shared")));
    }
    // Friends: the one way in, always there (friends/).
    let new = app.friends.unread() as usize;
    if n0te_core::friends::enabled() {
        list = list.push(container(side_row(Glyph::People, &theme::word("friends"), (new > 0).then_some(new), picked(&Pick::Friends), false, Msg::Pick(Pick::Friends))).id(side_id("friends")));
    }
    let mut foot = column![].spacing(1);
    if dragging.is_some() && pinned == 0 {
        let b = side_row(Glyph::Pin, tr("Angeheftet"), Some(0), false, over(Drop::Pin), Msg::Pick(Pick::Pinned)).style(target_style(false, true, over(Drop::Pin)));
        foot = foot.push(container(drop_target(b, None, Drop::Pin, true)).id(side_id("pinned")));
    }
    if dragging.is_some_and(|d| d.ids.iter().any(|id| app.entries.iter().any(|e| e.id == *id && !e.folder.is_empty()))) {
        let b = side_row(Glyph::UpArrow, tr("Ohne Ordner"), None, false, over(Drop::Top), Msg::Pick(Pick::Home)).style(target_style(false, true, over(Drop::Top)));
        foot = foot.push(container(drop_target(b, None, Drop::Top, true)).id(side_id("top")));
    }
    // "+": a folder in the one open, else at the top.
    let inside = match &s.pick {
        Pick::Folder(f) => f.clone(),
        _ => String::new(),
    };
    let plus = button(container(ui::glyph(Glyph::NewFolder, muted, 18.0)).center(30)).padding(0).width(30).height(30).on_press(sm(Msg::Act(Target::Folder(inside), Action::NewFolder))).style(quiet_style(8.0));
    let plus = widgets::tip(container(plus).id(side_new_folder_id()), tr("Neuer Ordner"));
    list = list.push(container(row![container(theme::caption(tr("Ordner"))).width(Length::Fill), plus].align_y(Alignment::Center)).padding(Padding { top: 16.0, right: 0.0, bottom: 2.0, left: 10.0 }));
    let rows = folder_rows(app.entries.iter().map(|e| e.folder.as_str()), s.empty.iter().map(String::as_str));
    if rows.is_empty() {
        list = list.push(container(crate::rows::words(tr("Noch keine. Über + anlegen, dann Notizbücher hineinziehen."), 12.0).color(muted)).padding(Padding { top: 2.0, right: 8.0, bottom: 0.0, left: 10.0 }));
    }
    for r in visible(&rows, &s.folded) {
        let on = picked(&Pick::Folder(r.path.clone()));
        // The arrow folds (a box of its own: a click on it doesn't open the folder).
        let arrow: Element<'_, Message> = if r.children {
            let open = !s.folded.contains(&r.path);
            button(container(if open { icon(CHEV_DOWN, 13.0, muted) } else { ui::glyph(Glyph::Forward, muted, 13.0) }).center(22)).padding(0).width(22).height(22).on_press(sm(Msg::Fold(r.path.clone()))).style(quiet_style(6.0)).into()
        } else {
            Space::new().width(22).height(22).into()
        };
        let content = row![
            arrow,
            ui::glyph(Glyph::Folder, if on { theme::p().text } else { muted }, 18.0),
            Space::new().width(10),
            side_name(&r.name, false),
            count((r.count > 0).then_some(r.count)),
        ]
        .align_y(Alignment::Center);
        let b = button(content)
            .padding(Padding { top: 7.0, bottom: 7.0, left: 4.0 + r.depth as f32 * 14.0, right: 10.0 })
            .width(Length::Fill)
            .on_press(sm(Msg::Pick(Pick::Folder(r.path.clone()))))
            .style(target_style(on, lit, over(Drop::Folder(r.path.clone()))));
        list = list.push(container(drop_target(b, Some(Target::Folder(r.path.clone())), Drop::Folder(r.path.clone()), dragging.is_some())).id(folder_id(&r.path)));
    }
    let tags = all_tags(&app.entries);
    if !tags.is_empty() {
        list = list.push(container(theme::caption("Tags")).padding(Padding { top: 16.0, right: 0.0, bottom: 2.0, left: 10.0 }));
        for (t, n) in tags {
            let on = s.query.trim().is_empty() && matches!(&s.pick, Pick::Tag(p) if p.to_lowercase() == t.to_lowercase());
            let content = row![
                dot(tag_colour(&t), 10.0),
                side_name(&t, false),
                count(Some(n)),
            ]
            .spacing(12)
            .align_y(Alignment::Center);
            let b = button(content).padding(Padding { top: 8.0, bottom: 8.0, left: 14.0, right: 10.0 }).width(Length::Fill).on_press(sm(Msg::Pick(Pick::Tag(t.clone())))).style(target_style(on, lit, over(Drop::Tag(t.clone()))));
            list = list.push(container(drop_target(b, Some(Target::Tag(t.clone())), Drop::Tag(t.clone()), dragging.is_some())).id(tag_id(&t)));
        }
    }
    let list = scrollable(list.padding(Padding { top: 18.0, right: 6.0, bottom: 24.0, left: 14.0 })).style(theme::scroll_dark).height(Length::Fill);
    // Always the same widgets (a drag starting doesn't lose the list's scrolling).
    let pad = if dragging.is_some() { Padding { top: 6.0, right: 6.0, bottom: 14.0, left: 14.0 } } else { Padding::ZERO };
    container(column![list, container(foot).padding(pad)])
        .width(WIDTH)
        .height(Length::Fill)
        .style(theme::chrome)
        .into()
}

/// A sidebar row as a drop target (while something is dragged); a right click opens its menu
/// (a folder's or a tag's dialog, as holding it does on the tablet).
fn drop_target<'a>(b: button::Button<'a, Message>, menu: Option<Target>, drop: Drop, dragging: bool) -> Element<'a, Message> {
    let mut p = pointer(b);
    if let Some(menu) = menu {
        p = p.on_right(move |at| sm(Msg::Menu(menu.clone(), at)));
    }
    p.drop_target(dragging, sm(Msg::Over(drop.clone(), true)), sm(Msg::Over(drop, false))).into()
}

/// Above the notebooks: where the library looks (the way to a folder, its heading, how many),
/// then the search, the order, cards or list and "Auswählen" (Main's head row).
pub fn toolbar(app: &App, count: usize, folders: usize) -> Element<'_, Message> {
    let s = &app.shelf;
    let searching = !s.query.trim().is_empty();
    let tight = app.window.width < TIGHT_LIBRARY;
    let mut left = column![];
    // Where we are: Start › Uni › WS26, the folder shown at its end (1.0). Each part leads
    // there; while a notebook is dragged the parts grow into big targets ("Start": no folder).
    if !searching && let Pick::Folder(f) = &s.pick {
        left = left.push(path_row(app, f));
    }
    let title = if searching {
        tr("Suche").to_string()
    } else {
        match &s.pick {
            Pick::Home => crate::looks::library_title(app.entries.len()),
            Pick::All => tr("Alle Notizbücher").to_string(),
            Pick::Pinned => tr("Angeheftet").to_string(),
            Pick::Folder(f) => name(f).to_string(),
            Pick::Tag(t) => t.clone(),
            Pick::Shared => tr("Geteilt mit mir").to_string(),
            Pick::Friends => theme::word("friends"),
        }
    };
    let mut heading = row![].align_y(Alignment::Center);
    if let (false, Pick::Tag(t)) = (searching, &s.pick) {
        heading = heading.push(container(dot(tag_colour(t), 14.0)).padding(Padding { right: 12.0, ..Padding::ZERO }));
    }
    // A narrow window: the sidebar is folded away, ☰ brings it out.
    if side_folded(app) {
        let menu = button(container(ui::glyph(Glyph::Menu, theme::p().text, 20.0)).center(36)).padding(0).width(36).height(36).on_press(sm(Msg::Side(!s.side_open))).style(quiet_style(10.0));
        heading = heading.push(container(widgets::tip(menu, tr("Ordner und Tags"))).id(side_button_id()).padding(Padding { right: 10.0, ..Padding::ZERO }));
        // (The friends are in there: what is unread shows beside it.)
        if app.friends.unread() > 0 {
            heading = heading.push(container(crate::friends::look::unread(app.friends.unread())).padding(Padding { right: 10.0, ..Padding::ZERO }));
        }
    }
    // A folder right here: a subfolder in a folder, one at the top on the start and in "Alle".
    let into = match (searching, &s.pick) {
        (false, Pick::Folder(f)) => Some(f.clone()),
        (false, Pick::Home | Pick::All) => Some(String::new()),
        _ => None,
    };
    match (searching, &s.pick, &s.naming) {
        // A folder just made: its name to type over (or keep).
        (false, Pick::Folder(f), Some((made, typed))) if f == made => {
            let field = text_input(tr("Name des Ordners"), typed).id(naming_id()).on_input(|t| sm(Msg::Naming(t))).on_submit(sm(Msg::NamingDone)).size(24).padding([4, 10]).width(Length::Fixed(320.0)).style(theme::field);
            heading = heading.push(widgets::on_escape(field, sm(Msg::NamingCancel))).push(Space::new().width(10)).push(ui::small_choice(&theme::word("done"), true).on_press(sm(Msg::NamingDone)));
        }
        _ => {
            // A long name is cut at the end (it squeezed "+ Ordner" into a tall empty pill).
            let room = if into.is_some() { NEW_FOLDER_ROOM } else { 0.0 };
            // (Half a small screen: the heading smaller, "Alle Notizbücher" stays whole.)
            let size = if tight { 20.0 } else { 30.0 };
            let name: Element<'_, Message> = if !searching && s.pick == Pick::Home {
                crate::looks::title(&fit(&title, 60), size)
            } else {
                theme::heading(&fit(&title, 60), size).wrapping(text::Wrapping::None).into()
            };
            let name = container(name).clip(true);
            heading = heading.push(widgets::leave_room_right(name, room));
        }
    }
    if let Some(f) = into.filter(|f| s.naming.as_ref().is_none_or(|(made, _)| made != f)) {
        let label = row![ui::glyph(Glyph::NewFolder, theme::p().text, 16.0), text(theme::cased(tr("Ordner"))).font(theme::label_font()).size(12).wrapping(text::Wrapping::None)].spacing(6).align_y(Alignment::Center);
        let tip = if f.is_empty() { tr("Neuer Ordner") } else { tr("Neuer Unterordner") };
        let add = ui::small_choice_content(label, false).on_press(sm(Msg::Act(Target::Folder(f), Action::NewFolder)));
        heading = heading.push(Space::new().width(14)).push(widgets::tip(container(add).id(new_subfolder_id()), tip));
    }
    left = left.push(heading);
    let mut facts = if count == 1 { trf("{} Notizbuch", &[&count]) } else { trf("{} Notizbücher", &[&count]) };
    if folders > 0 {
        facts += &format!(" · {}", if folders == 1 { trcf("one", "{} Ordner", &[&folders]) } else { trf("{} Ordner", &[&folders]) });
    }
    left = left.push(text(theme::cased(&facts)).font(theme::meta_font()).size(13).color(theme::p().muted));
    // Narrow (an iPad upright): the search and the rest go below the heading.
    let narrow = app.window.width < NARROW_LIBRARY;
    let bar = row![left.width(Length::Fill)].align_y(Alignment::Center);
    let mut controls = row![].align_y(Alignment::Center);
    if !app.entries.is_empty() {
        let list = app.settings.lib_list;
        let view = |g: Glyph, on: bool, id: &'static str| {
            let label = if id == "list" { tr("Als Liste") } else { tr("Als Karten") };
            widgets::tip(container(ui::view_btn(g, on).on_press(sm(Msg::ListView(id == "list")))).id(iced::widget::Id::new(id)), label)
        };
        let picking = s.selected.is_some();
        if !tight {
            controls = controls.push(search_field(&s.query, Length::Fixed(230.0))).push(Space::new().width(10));
        }
        controls = controls
            .push(ui::small_choice(tr("Zuletzt"), s.sort == Sort::Recent).on_press(sm(Msg::Sort(Sort::Recent))))
            .push(Space::new().width(4))
            .push(ui::small_choice("Name", s.sort == Sort::Name).on_press(sm(Msg::Sort(Sort::Name))))
            .push(Space::new().width(8))
            .push(view(Glyph::Grid, !list, "grid"))
            .push(view(Glyph::List, list, "list"))
            .push(Space::new().width(if tight { Length::Fill } else { Length::Fixed(6.0) }))
            .push(ui::btn(&if picking { theme::word("done") } else { theme::word("select") }, Kind::Quiet).on_press(sm(Msg::Select(!picking))));
    }
    // 0.52.0: video downloads still going (or done) after their notebook closed: the ring.
    if let Some(ring) = crate::ytdlp::ring(app) {
        controls = controls.push(Space::new().width(8)).push(ring);
    }
    // (Flowing onto more rows where even that is too narrow.)
    let head: Element<'_, Message> = if tight && !app.entries.is_empty() {
        // The search over the whole width, the rest in one line below it.
        column![bar, search_field(&s.query, Length::Fill), controls].spacing(12).into()
    } else if narrow { column![bar, controls.wrap().vertical_spacing(8)].spacing(12).into() } else { bar.push(controls).into() };
    container(head).padding(Padding { top: 20.0, right: 24.0, bottom: 6.0, left: 32.0 }).width(Length::Fill).into()
}

/// The way to the folder shown: small links, the folder itself at the end; while dragging, big
/// targets (board r4/Ziehen4).
fn path_row<'a>(app: &'a App, folder: &str) -> Element<'a, Message> {
    let s = &app.shelf;
    let parts: Vec<&str> = folder.split('/').collect();
    let mut steps: Vec<(String, String)> = vec![(tr("Start").to_string(), String::new())];
    for (i, part) in parts.iter().enumerate() {
        steps.push((part.to_string(), parts[..=i].join("/")));
    }
    let last = steps.len() - 1;
    let muted = theme::p().muted;
    if s.drag.is_none() {
        let mut way = row![].align_y(Alignment::Center);
        for (i, (label, path)) in steps.into_iter().enumerate() {
            if i > 0 {
                way = way.push(text(" › ").size(12).color(muted));
            }
            let to = if path.is_empty() { Pick::Home } else { Pick::Folder(path.clone()) };
            let part: Element<'a, Message> = if i == last {
                container(text(fit(&label, 28)).size(12).font(theme::SANS_BOLD).color(theme::p().text)).padding(2).into()
            } else {
                button(text(fit(&label, 20)).size(12)).padding(2).on_press(sm(Msg::Pick(to))).style(theme::link).into()
            };
            way = way.push(container(part).id(crumb_id(&path)));
        }
        return way.into();
    }
    let mut way = row![].spacing(8).align_y(Alignment::Center);
    for (i, (label, path)) in steps.into_iter().enumerate() {
        if i > 0 {
            way = way.push(ui::glyph(Glyph::Forward, muted, 13.0));
        }
        let drop = Drop::Crumb(path.clone());
        let over = s.drag.as_ref().is_some_and(|d| d.over.as_ref() == Some(&drop));
        let mut content = row![].spacing(8).align_y(Alignment::Center);
        if path.is_empty() {
            content = content.push(ui::glyph(Glyph::Page, if over { theme::p().text } else { muted }, 16.0));
        }
        content = content.push(text(fit(&label, 20)).size(14).font(if i == last { theme::SANS_BOLD } else { theme::SANS_MEDIUM }).color(theme::p().text).wrapping(text::Wrapping::None));
        let to = if path.is_empty() { Pick::Home } else { Pick::Folder(path.clone()) };
        let here = i == last;
        let b = button(content).padding([10, 16]).on_press(sm(Msg::Pick(to))).style(move |t, st| {
            let mut style = target_style(here, true, over)(t, st);
            style.border.radius = theme::s().button.min(12.0).into();
            style
        });
        way = way.push(container(pointer(b).drop_target(true, sm(Msg::Over(drop.clone(), true)), sm(Msg::Over(drop, false)))).id(crumb_id(&path)));
    }
    container(way).padding(Padding { top: 2.0, bottom: 10.0, ..Padding::ZERO }).into()
}

/// What "+ Ordner" beside the heading needs (with the room before it, generous): a long name
/// leaves it this much.
const NEW_FOLDER_ROOM: f32 = 130.0;

/// Narrower than this (logical px) the library's search and order go below its heading.
pub const NARROW_LIBRARY: f32 = 1100.0;

/// Narrower than this (half a small screen) the search takes a line of its own.
const TIGHT_LIBRARY: f32 = 600.0;

/// Narrower than this (a window snapped to half a 2-in-1's screen, an iPad upright) the sidebar
/// folds away: ☰ brings it out over the notebooks (as on Android, LibraryOrg.NARROW_DP).
pub const NARROW_SIDEBAR: f32 = 840.0;

/// Whether the sidebar is folded away (a narrow window, see [`NARROW_SIDEBAR`]).
pub fn side_folded(app: &App) -> bool {
    app.window.width < NARROW_SIDEBAR && has_side(app)
}

/// Whether there is a sidebar at all: not in an empty library, unless there are friends.
pub fn has_side(app: &App) -> bool {
    !app.entries.is_empty() || app.shelf.pick == Pick::Friends || app.friends.ready()
}

/// The name field of a folder just made (its heading).
pub fn naming_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-folder-naming")
}

/// The sidebar's "+" by "Ordner".
pub fn side_new_folder_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-side-new-folder")
}

/// ☰ in a narrow window.
pub fn side_button_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-library-side")
}

/// The search field (SearchBox): a loupe, what is typed, ✕ to empty it (Esc does too; Ctrl+F
/// gets there).
fn search_field(query: &str, width: Length) -> Element<'_, Message> {
    let input = text_input(&theme::word("search"), query)
        .id(search_id())
        .on_input(|q| sm(Msg::Query(q)))
        .padding(Padding { top: 9.0, bottom: 9.0, left: 37.0, right: 30.0 })
        .size(14)
        .style(theme::field);
    let mut layers = stack![widgets::on_escape(input, sm(Msg::ClearQuery)), container(ui::glyph(Glyph::Search, theme::p().muted, 17.0)).padding(Padding { left: 12.0, ..Padding::ZERO }).center_y(Length::Fill)].width(width);
    if !query.is_empty() {
        let clear = widgets::tip(button(ui::glyph(Glyph::Close, theme::p().muted, 13.0)).padding(4).on_press(sm(Msg::ClearQuery)).style(quiet_style(6.0)), tr("Suche leeren (Esc)"));
        layers = layers.push(container(clear).padding(Padding { right: 8.0, ..Padding::ZERO }).align_right(Length::Fill).center_y(Length::Fill));
    }
    layers.into()
}

/// Picking several notebooks: what to do with all of them (SelectBar, floating at the bottom).
pub fn select_bar(app: &App) -> Option<Element<'_, Message>> {
    let s = &app.shelf;
    let sel = s.selected.as_ref()?;
    let ids: Vec<String> = app.entries.iter().filter(|e| sel.contains(&e.id)).map(|e| e.id.clone()).collect();
    let any = !ids.is_empty();
    let act = |a: Action| any.then(|| sm(Msg::Act(Target::Notebooks(ids.clone()), a)));
    let all_pinned = any && app.entries.iter().filter(|e| sel.contains(&e.id)).all(|e| e.pinned);
    let asked = any && s.asked == Some((Target::Notebooks(ids.clone()), Action::Trash));
    let shown_all = {
        let v = shown(&app.entries, &s.pick, &s.query, s.sort);
        !v.is_empty() && v.iter().all(|e| sel.contains(&e.id))
    };
    let divider = container(container(Space::new()).width(1).height(22).style(theme::hairline)).padding([0, 6]);
    // 1.0: Verschieben and Tags open their small menus above the button (no dialogs any more).
    let above = |g: Glyph, label: String, sub: Sub, key: &'static str| -> Element<'_, Message> {
        if !any {
            return container(ui::bar_btn(g, &label, None)).id(bar_id(key)).into();
        }
        // The bar button's look (BarBtn); the anchor says where it is.
        let look = container(column![ui::glyph(g, theme::p().text, 20.0), crate::rows::words(label, 10.5).color(theme::p().muted).wrapping(text::Wrapping::None)].align_x(Alignment::Center)).padding([2, 8]);
        let target = Target::Notebooks(ids.clone());
        container(widgets::anchored(look, move |r| sm(Msg::MenuAbove(target.clone(), sub, r)))).id(bar_id(key)).into()
    };
    let bar = row![
        container(text(theme::cased(&trf("{} ausgewählt", &[&ids.len()]))).font(theme::meta_font()).size(13).color(theme::p().text)).padding(Padding { right: 8.0, ..Padding::ZERO }),
        above(Glyph::Folder, theme::word("move"), Sub::Move, "move"),
        above(Glyph::Tag, "Tags".into(), Sub::Tags, "tags"),
        ui::bar_btn(Glyph::Pin, &if all_pinned { theme::word("unpin") } else { theme::word("pin") }, act(Action::Pin)),
        ui::bar_btn(Glyph::Trash, &if asked { tr("Wirklich?").to_string() } else { theme::word("delete") }, act(Action::Trash)),
        // The desktop's own: every notebook shown (or none).
        ui::bar_btn(Glyph::Check, if shown_all { tr("Keine") } else { tr("Alle") }, Some(sm(Msg::SelectAll))),
        divider,
        ui::bar_btn(Glyph::Close, &theme::word("done"), Some(sm(Msg::Select(false)))),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    Some(container(bar).padding([8, 14]).style(ui::bar_style(24.0)).into())
}

/// How tall a folder tile and "Neuer Ordner" are (the same: one clean row of them).
pub const FOLDER_TILE_H: f32 = 74.0;

/// A subfolder in the grid (FolderTile): opens on a click, takes dropped cards; a right click
/// opens the folder's dialog. `width`: the grid cell's.
pub fn folder_tile<'a>(app: &'a App, r: &FolderRow, width: f32) -> Element<'a, Message> {
    let over = app.shelf.drag.as_ref().is_some_and(|d| d.over == Some(Drop::Tile(r.path.clone())));
    let lit = app.shelf.drag.is_some();
    let count = if r.count == 1 { trf("{} Notizbuch", &[&r.count]) } else { trf("{} Notizbücher", &[&r.count]) };
    let chars = ((width - 70.0) / 8.0).max(4.0) as usize;
    let content = row![
        ui::glyph(Glyph::Folder, theme::p().text, 26.0),
        column![
            text(fit(&r.name, chars)).font(theme::face(theme::look().fonts.body, true)).size(theme::sized(theme::look().fonts.body, 15.0)).color(theme::p().text).wrapping(text::Wrapping::None),
            text(theme::cased(&count)).font(theme::meta_font()).size(12).color(theme::p().muted).wrapping(text::Wrapping::None),
        ],
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    // While dragging every tile takes it (1.0): outlined, in the accent under the pointer.
    let b = button(container(content).center_y(Length::Fill)).padding([18, 16]).width(width).height(FOLDER_TILE_H).on_press(sm(Msg::Pick(Pick::Folder(r.path.clone())))).style(move |t, st| {
        let mut style = theme::card_ticked(over)(t, st);
        if over {
            style.background = Some(Background::Color(theme::alpha(theme::p().accent, 0.22)));
        } else if lit {
            style.border = Border { color: lit_line(), width: 1.0, ..style.border };
        }
        style
    });
    let tile = drop_target(b, Some(Target::Folder(r.path.clone())), Drop::Tile(r.path.clone()), lit);
    container(crate::looks::frame(crate::looks::Role::Card, &r.path, tile)).id(tile_id(&r.path)).into()
}

/// "Neuer Ordner" on the start, after the folders (NewFolderTile): a click makes it at once,
/// notebooks dropped on it go into the new folder.
pub fn new_folder_tile<'a>(app: &'a App, width: f32, parent: &str) -> Element<'a, Message> {
    let label = if parent.is_empty() { theme::word("new_folder") } else { tr("Neuer Unterordner").to_string() };
    let drop = Drop::NewFolder(parent.to_string());
    let over = app.shelf.drag.as_ref().is_some_and(|d| d.over.as_ref() == Some(&drop));
    let content = row![ui::glyph(Glyph::NewFolder, if over { theme::p().text } else { theme::p().muted }, 22.0), text(label).font(theme::face(theme::look().fonts.body, false)).size(theme::sized(theme::look().fonts.body, 14.0)).color(theme::p().muted)].spacing(12).align_y(Alignment::Center);
    let b = button(container(content).center_y(Length::Fill)).padding([18, 16]).width(width).height(FOLDER_TILE_H).on_press(sm(Msg::Act(Target::Folder(parent.to_string()), Action::NewFolder))).style(move |_, status| {
        let hovered = over || matches!(status, button::Status::Hovered | button::Status::Pressed);
        let border = if over { theme::p().accent } else if app.shelf.drag.is_some() { lit_line() } else { theme::p().border };
        button::Style { background: hovered.then(|| Background::Color(theme::alpha(theme::p().text, 0.05))), border: Border { color: border, width: if over { 1.5 } else { 1.0 }, radius: theme::s().card.min(18.0).into() }, ..Default::default() }
    });
    container(drop_target(b, None, drop, app.shelf.drag.is_some())).id(new_folder_id()).into()
}

/// A section of the start: its caption, how many, a hairline.
pub fn section_head<'a>(key: &str, title: &str, count: Option<usize>) -> Element<'a, Message> {
    let mut r = row![theme::caption(title)].align_y(Alignment::Center);
    if let Some(n) = count {
        r = r.push(Space::new().width(10));
        r = r.push(text(n.to_string()).font(theme::meta_font()).size(12).color(theme::alpha(theme::p().muted, 0.8)));
    }
    r = r.push(Space::new().width(14));
    r = r.push(container(Space::new()).height(1).width(Length::Fill).style(theme::hairline));
    container(r).padding(Padding { top: 12.0, ..Padding::ZERO }).id(section_id(key)).into()
}

/// What a menu row shows as its icon: one of the sidebar's line glyphs.
#[derive(Debug, Clone, Copy)]
enum Icon {
    Svg(&'static [u8]),
}

/// A library menu's card (0.53.0, the small menus' shape) and about how tall it is: a
/// notebook's renaming, pinning, export and deleting as icons, moving, tags and the cover as
/// rows; several notebooks' moving, tags, pinning and deleting; a folder's renaming, a folder
/// inside, dissolving, deleting and a new notebook in it; a tag's renaming and deleting.
fn library_menu<'a>(app: &'a App, m: &'a Menu, max_h: f32) -> (Element<'a, Message>, f32) {
    let target = &m.target;
    if let (Some(sub), Target::Notebooks(ids)) = (m.sub, target) {
        let (items, height) = match sub {
            Sub::Move => move_menu(app, ids),
            Sub::Tags => tags_menu(app, ids, &m.query),
            Sub::Cover => cover_menu(app, ids),
        };
        return (container(small_card(items, max_h)).id(menu_card_id()).into(), (height + 12.0).min(max_h));
    }
    let asked = |a: Action| app.shelf.asked.as_ref().is_some_and(|(t, b)| t == target && *b == a);
    let act = |a: Action| sm(Msg::Act(target.clone(), a));
    let cell = |a: Action, g: Glyph, label: &str, selected: bool, danger: bool| -> Element<'a, Message> { container(ui::icon_cell(g, label, selected, danger, Some(act(a)))).id(menu_id(a)).into() };
    let row = |a: Action, g: Glyph, label: &str| -> Element<'a, Message> { container(ui::item(g, label, None, act(a))).id(menu_id(a)).into() };
    // 1.0: a row that opens a smaller menu in the menu's place ("›").
    let more = |a: Action, g: Glyph, label: &str, note: Option<String>| -> Element<'a, Message> { container(ui::item_more(g, label, note.as_deref(), act(a))).id(menu_id(a)).into() };
    let delete = theme::word("delete");
    let trash = |a: Action| cell(a, Glyph::Trash, if asked(a) { tr("Wirklich löschen?") } else { &delete }, false, true);
    // About how tall: the card's padding, an icon row (two lines under an icon at most), a
    // line, the rows.
    let (icons, rows): (Vec<Element<'a, Message>>, Vec<Element<'a, Message>>) = match target {
        Target::Folder(f) if f.is_empty() => (vec![], vec![row(Action::NewFolder, Glyph::NewFolder, &theme::word("new_folder"))]),
        Target::Folder(_) => (
            vec![
                cell(Action::Rename, Glyph::Pen, &theme::word("rename"), false, false),
                cell(Action::NewFolder, Glyph::NewFolder, &theme::word("new_folder"), false, false),
                cell(Action::Dissolve, Glyph::Folder, if asked(Action::Dissolve) { tr("Wirklich auflösen?") } else { tr("Auflösen") }, false, false),
                trash(Action::Trash),
            ],
            vec![row(Action::NewNotebook, Glyph::Plus, tr("Neues Notizbuch hier"))],
        ),
        Target::Tag(_) => (vec![cell(Action::Rename, Glyph::Pen, &theme::word("rename"), false, false), trash(Action::Remove)], vec![]),
        Target::Notebooks(ids) => {
            let pinned = !ids.is_empty() && ids.iter().all(|id| app.entries.iter().any(|e| e.id == *id && e.pinned));
            let pin = cell(Action::Pin, Glyph::Pin, &if pinned { theme::word("unpin") } else { theme::word("pin") }, pinned, false);
            if ids.len() == 1 {
                (
                    vec![cell(Action::Rename, Glyph::Pen, &theme::word("rename"), false, false), pin, cell(Action::Export, Glyph::Down, tr("Exportieren"), false, false), trash(Action::Trash)],
                    {
                        let e = app.entries.iter().find(|e| e.id == ids[0]);
                        let cover = e.map(|e| cover_name(&e.cover));
                        let tags = e.map(|e| e.tags.len()).filter(|n| *n > 0).map(|n| n.to_string());
                        vec![more(Action::Move, Glyph::Folder, &theme::word("move"), None), more(Action::Tags, Glyph::Tag, "Tags", tags), more(Action::Cover, Glyph::Picture, "Cover", cover)]
                    },
                )
            } else {
                (vec![cell(Action::Move, Glyph::Folder, &theme::word("move"), false, false), cell(Action::Tags, Glyph::Tag, "Tags", false, false), pin, trash(Action::Trash)], vec![])
            }
        }
    };
    let mut height = 12.0 + rows.len() as f32 * 40.0;
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    if !icons.is_empty() {
        items.push(ui::icon_row(icons));
        height += 68.0;
        if !rows.is_empty() {
            items.push(ui::divider());
            height += 13.0;
        }
    }
    items.extend(rows);
    (container(small_card(items, max_h)).id(menu_card_id()).into(), height.min(max_h))
}

/// A small menu's card (ui::compact) that scrolls past `max_h` (55 % of the window, 0.51.1).
fn small_card<'a>(items: Vec<Element<'a, Message>>, max_h: f32) -> Element<'a, Message> {
    let list = scrollable(iced::widget::Column::with_children(items)).height(Length::Shrink).style(theme::scroll_dark);
    container(list).padding([6, 0]).width(ui::COMPACT_W).max_height(max_h).style(ui::menu_style).into()
}

/// How high a library menu may get: 55 % of the window (then it scrolls).
fn menu_max_h(app: &App) -> f32 {
    (app.window.height * 0.55).max(240.0)
}

/// A cover's short name ("Blau", "Streifen · Grün", "Bild"), in the app's language.
pub fn cover_name(stored: &str) -> String {
    let c = n0te_core::cover::parse(stored);
    let colour = n0te_core::cover::colour(c.colour).map(|c| tr(c.name)).unwrap_or("");
    match c.kind {
        n0te_core::cover::Kind::Page => kind_name(c.kind).to_string(),
        n0te_core::cover::Kind::Plain => colour.to_string(),
        k => format!("{} · {colour}", kind_name(k)),
    }
}

/// A cover kind's name ("Punkte" are dots here, not points).
pub fn kind_name(k: n0te_core::cover::Kind) -> &'static str {
    match k {
        n0te_core::cover::Kind::Dots => trc("paper", "Punkte"),
        k => tr(k.name()),
    }
}

/// "Verschieben" (1.0, a smaller menu instead of a dialog): "Ohne Ordner", the folder tree, a new
/// folder. A tap moves them at once (the toast offers "Rückgängig"); ✓ where all of them lie.
fn move_menu<'a>(app: &'a App, ids: &'a [String]) -> (Vec<Element<'a, Message>>, f32) {
    let here: Vec<&Entry> = app.entries.iter().filter(|e| ids.contains(&e.id)).collect();
    let all_in = |path: &str| !here.is_empty() && here.iter().all(|e| e.folder == path);
    let line = |g: Glyph, label: String, path: String, depth: usize| -> Element<'a, Message> {
        let on = all_in(&path);
        let mut r = row![
            Space::new().width(depth as f32 * 16.0),
            ui::glyph(g, if on { theme::p().text } else { theme::alpha(theme::p().text, 0.85) }, 18.0),
            text(fit(&label, 26usize.saturating_sub(depth * 2).max(8))).size(14).font(if on { theme::SANS_MEDIUM } else { theme::SANS }).wrapping(text::Wrapping::None).width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if on {
            r = r.push(ui::glyph(Glyph::Check, theme::p().accent, 16.0));
        }
        let pick = container(button(r).padding([10, 16]).width(Length::Fill).on_press(sm(Msg::MoveTo(ids.to_vec(), path.clone()))).style(ui::item_style(false))).width(Length::Fill).id(pick_id(&path));
        if path.is_empty() {
            return pick.into();
        }
        // A new folder in this one, they go in.
        let new = button(container(ui::glyph(Glyph::NewFolder, theme::p().muted, 17.0)).center(34)).padding(0).width(34).height(34).on_press(sm(Msg::MoveNew(ids.to_vec(), Some(path.clone())))).style(ui::item_style(false));
        row![pick, container(widgets::tip(new, tr("Neuer Unterordner"))).id(move_new_in_id(&path))].padding(Padding { right: 6.0, ..Padding::ZERO }).align_y(Alignment::Center).into()
    };
    let rows = folder_rows(app.entries.iter().map(|e| e.folder.as_str()), app.shelf.empty.iter().map(String::as_str));
    let mut items = vec![ui::back_item(&theme::word("move"), sm(Msg::Sub(None))), line(Glyph::Page, tr("Ohne Ordner").into(), String::new(), 0)];
    for r in &rows {
        items.push(line(Glyph::Folder, r.name.clone(), r.path.clone(), r.depth));
    }
    items.push(ui::divider());
    items.push(container(ui::item(Glyph::NewFolder, &theme::word("new_folder"), None, sm(Msg::MoveNew(ids.to_vec(), None)))).id(move_new_id()).into());
    let height = 52.0 + (rows.len() + 1) as f32 * 40.0 + 13.0 + 40.0;
    (items, height)
}

/// "Tags" (1.0): one field to search or make a tag, the library's tags with ✓ where all of them
/// carry it (a dash: some do); Enter takes the tag typed, made when none has that name.
fn tags_menu<'a>(app: &'a App, ids: &'a [String], query: &'a str) -> (Vec<Element<'a, Message>>, f32) {
    let here: Vec<&Entry> = app.entries.iter().filter(|e| ids.contains(&e.id)).collect();
    let q = plain(query.trim());
    let tags: Vec<String> = all_tags(&app.entries).into_iter().map(|(t, _)| t).filter(|t| q.is_empty() || plain(t).contains(&q)).collect();
    let input = text_input(tr("Suchen oder neu"), query)
        .id(tag_field_id())
        .on_input(|t| sm(Msg::TagQuery(t)))
        .on_submit(sm(Msg::TagEnter(ids.to_vec())))
        .padding(Padding { top: 9.0, bottom: 9.0, left: 36.0, right: 10.0 })
        .size(14)
        .style(theme::field);
    let field = stack![widgets::on_escape(input, sm(Msg::CloseMenu)), container(ui::glyph(Glyph::Tag, theme::p().muted, 16.0)).padding(Padding { left: 12.0, ..Padding::ZERO }).center_y(Length::Fill)];
    let mut items: Vec<Element<'a, Message>> = vec![ui::back_item("Tags", sm(Msg::Sub(None))), container(field).padding([4, 12]).into()];
    let mut height = 52.0 + 50.0;
    for t in tags {
        let all = !here.is_empty() && here.iter().all(|e| has_tag(e, &t));
        let some = here.iter().any(|e| has_tag(e, &t));
        let mut r = row![container(dot(tag_colour(&t), 10.0)).center_x(18), text(fit(&t, 24)).size(14).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(12).align_y(Alignment::Center);
        if all {
            r = r.push(ui::glyph(Glyph::Check, theme::p().accent, 16.0));
        } else if some {
            r = r.push(text("–").size(14).color(theme::p().muted));
        }
        items.push(container(button(r).padding([10, 16]).width(Length::Fill).on_press(sm(Msg::TagFlip(ids.to_vec(), t.clone()))).style(ui::item_style(false))).id(tag_switch_id(&t)).into());
        height += 40.0;
    }
    let typed = query.trim();
    if !typed.is_empty() && !all_tags(&app.entries).iter().any(|(t, _)| t.to_lowercase() == typed.to_lowercase()) {
        items.push(container(ui::item(Glyph::Plus, &trf("„{}“ neu", &[&fit(typed, 20)]), None, sm(Msg::TagEnter(ids.to_vec())))).id(tag_new_id()).into());
        height += 40.0;
    } else if typed.is_empty() && all_tags(&app.entries).is_empty() {
        items.push(ui::note(tr("Noch keine Tags. Einfach einen eintippen.")));
        height += 36.0;
    }
    (items, height)
}

/// "Cover" (1.0): the colours as little books, then the kinds (each with its picture); a tap
/// changes it at once, the menu stays.
fn cover_menu<'a>(app: &'a App, ids: &'a [String]) -> (Vec<Element<'a, Message>>, f32) {
    use n0te_core::cover::{COLOURS, Kind, compose, parse};
    let first = app.entries.iter().find(|e| ids.first() == Some(&e.id));
    let (stored, title, id) = first.map(|e| (e.cover.clone(), e.title.clone(), e.id.clone())).unwrap_or_default();
    let now = parse(&stored);
    let mut swatches = row![].spacing(4).align_y(Alignment::Center);
    for c in COLOURS {
        let on = now.kind != Kind::Page && now.colour == c.id;
        let kind = if now.kind == Kind::Page { Kind::Plain } else { now.kind };
        swatches = swatches.push(container(book_swatch(c.rgb, on, 24.0, 32.0).on_press(sm(Msg::SetCover(ids.to_vec(), compose(kind, c.id))))).id(cover_colour_id(c.id)));
    }
    let mut items: Vec<Element<'a, Message>> = vec![ui::back_item("Cover", sm(Msg::Sub(None))), container(swatches).padding([6, 16]).into(), ui::divider()];
    for k in Kind::ALL {
        let on = now.kind == k;
        let stored_k = compose(k, now.colour);
        let pic = library::cover_art(app, &id, &stored_k, &title, 20.0, 26.0, library::Site::Dialog);
        let mut r = row![pic, text(kind_name(k)).size(14).font(if on { theme::SANS_MEDIUM } else { theme::SANS }).wrapping(text::Wrapping::None).width(Length::Fill)].spacing(12).align_y(Alignment::Center);
        if on {
            r = r.push(ui::glyph(Glyph::Check, theme::p().accent, 16.0));
        }
        items.push(container(button(r).padding([7, 16]).width(Length::Fill).on_press(sm(Msg::SetCover(ids.to_vec(), stored_k.clone()))).style(ui::item_style(false))).id(cover_kind_id(k.id())).into());
    }
    (items, 52.0 + 50.0 + 13.0 + 5.0 * 40.0)
}

/// A cover colour as a little book (the spine darker), framed in the accent when chosen.
pub fn book_swatch<'a>(rgb: u32, on: bool, w: f32, h: f32) -> button::Button<'a, Message> {
    let c = Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    let spine = Color { r: c.r * 0.78, g: c.g * 0.78, b: c.b * 0.78, a: 1.0 };
    let book = row![
        container(Space::new()).width(w * 0.16).height(h).style(move |_| container::Style { background: Some(spine.into()), border: Border { radius: iced::border::Radius { top_left: 3.0, bottom_left: 3.0, ..Default::default() }, ..Default::default() }, ..Default::default() }),
        container(Space::new()).width(w * 0.84).height(h).style(move |_| container::Style {
            background: Some(c.into()),
            // A hairline: a black book on a dark design (a cream one on a light) still shows.
            border: Border { radius: iced::border::Radius { top_right: 6.0, bottom_right: 6.0, ..Default::default() }, color: theme::alpha(theme::p().text, 0.16), width: 1.0 },
            ..Default::default()
        }),
    ];
    button(book).padding(2).style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: None,
            border: Border { color: if on { theme::p().accent } else if hovered { theme::alpha(theme::p().text, 0.3) } else { Color::TRANSPARENT }, width: 2.0, radius: 6.0.into() },
            ..Default::default()
        }
    })
}

/// The tags' "Suchen oder neu".
pub fn tag_field_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-tag-field")
}

/// "„…“ neu" under the tags (a name typed that no tag has).
pub fn tag_new_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-tag-new")
}

/// "Neuer Ordner" in "Verschieben".
pub fn move_new_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-move-new")
}

/// The new folder at a folder's row in "Verschieben".
pub fn move_new_in_id(path: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-move-new-{path}"))
}

/// A colour in "Cover".
pub fn cover_colour_id(colour: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-cover-colour-{colour}"))
}

/// A kind in "Cover".
pub fn cover_kind_id(kind: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-cover-kind-{kind}"))
}

/// The buttons of the "Auswählen" bar that open a menu above them.
pub fn bar_id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-select-{what}"))
}

/// "Rückgängig" in the toast after a move, a drop or a pin.
pub fn undo_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-shelf-undo")
}

/// The library's menu card (tests find where it opened).
pub fn menu_card_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-library-menu")
}

/// A card over an invisible layer that closes it (`close`), `width` wide. At the pointer (a
/// right click): left of it near the right edge, above it near the bottom. Anchored (⋯): `at`
/// is its top right corner, as the tablet opens a card's menu, kept inside the window.
fn floating_card<'a>(at: Point, anchored: bool, above: Option<iced::Rectangle>, width: f32, card: impl Fn() -> (Element<'a, Message>, f32) + 'a, close: Message) -> Element<'a, Message> {
    stack![
        widgets::dismiss(close),
        responsive(move |size| {
            let (sheet, h) = card();
            let (x, y) = if let Some(b) = above {
                // Above its button (the bar floats at the bottom), below it when there's no room.
                let x = (b.center_x() - width / 2.0).min(size.width - width - 8.0).max(4.0);
                (x, if b.y - h - 8.0 >= 4.0 { b.y - h - 8.0 } else { (b.y + b.height + 8.0).min(size.height - h - 8.0).max(4.0) })
            } else if anchored {
                ((at.x - width).min(size.width - width - 8.0).max(4.0), at.y.min(size.height - h - 8.0).max(4.0))
            } else {
                (at.x.min(size.width - width - 8.0).max(4.0), if at.y + h > size.height - 8.0 { (at.y - h).max(4.0) } else { at.y })
            };
            pin(sheet).x(x).y(y).into()
        }),
    ]
    .into()
}

/// A row of a right-click menu: a glyph and a short label, nothing more (danger: in the
/// accent, after a hairline).
pub struct MenuRow {
    pub id: iced::widget::Id,
    pub glyph: &'static [u8],
    pub label: &'static str,
    pub danger: bool,
    pub on: Message,
}

/// A menu's card (CardMenu, light: one short line per action) and how tall it is.
fn menu_card<'a>(rows: Vec<(iced::widget::Id, Icon, &'static str, bool, Message)>) -> (Element<'a, Message>, f32) {
    let mut col = column![];
    let mut height = 12.0;
    for (i, (id, g, label, danger, on)) in rows.into_iter().enumerate() {
        if danger && i > 0 {
            col = col.push(container(container(Space::new()).height(1).width(Length::Fill).style(theme::hairline)).padding([4, 14]));
            height += 9.0;
        }
        let tint = if danger { theme::p().accent } else { theme::alpha(theme::p().text, 0.85) };
        let glyph = match g {
            Icon::Svg(svg) => icon(svg, 18.0, tint),
        };
        let content = row![glyph, text(label).size(14).wrapping(text::Wrapping::None)].spacing(14).align_y(Alignment::Center);
        col = col.push(container(button(content).padding([10, 16]).width(Length::Fill).on_press(on).style(ui::item_style(danger))).id(id));
        height += MENU_ROW;
    }
    (container(col).padding([6, 0]).width(MENU_W).style(theme::panel).into(), height)
}

/// A menu over an invisible layer that closes it (`close`). At the pointer (a right click): left
/// of it near the right edge, above it near the bottom. Anchored (⋯): `at` is its top right
/// corner, as the tablet opens a card's menu, kept inside the window.
fn floating<'a>(at: Point, anchored: bool, rows: impl Fn() -> Vec<(iced::widget::Id, Icon, &'static str, bool, Message)> + 'a, close: Message) -> Element<'a, Message> {
    stack![
        widgets::dismiss(close),
        responsive(move |size| {
            let (sheet, h) = menu_card(rows());
            let (x, y) = if anchored {
                ((at.x - MENU_W).min(size.width - MENU_W - 8.0).max(4.0), at.y.min(size.height - h - 8.0).max(4.0))
            } else {
                (at.x.min(size.width - MENU_W - 8.0).max(4.0), if at.y + h > size.height - 8.0 { (at.y - h).max(4.0) } else { at.y })
            };
            pin(sheet).x(x).y(y).into()
        }),
    ]
    .into()
}

/// A right-click menu at a window position, over an invisible layer that closes it (`close`):
/// left of the pointer near the right edge, above it near the bottom.
pub fn float_menu<'a>(at: Point, rows: impl Fn() -> Vec<MenuRow> + 'a, close: Message) -> Element<'a, Message> {
    floating(at, false, move || rows().into_iter().map(|r| (r.id, Icon::Svg(r.glyph), r.label, r.danger, r.on)).collect(), close)
}

/// A dialog over the dimmed screen, in the middle; a click beside it sends `close`.
pub fn dialog_layer<'a>(panel: Element<'a, Message>, close: Message) -> Element<'a, Message> {
    stack![ui::scrim_layer(close), ui::centered(panel)].into()
}

/// The library over its dialog, its menu and a dragged card: always the same layers, so the
/// cards keep their state (a drag under way) when one of them shows.
pub fn layers<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let s = &app.shelf;
    let dialog: Element<'a, Message> = match s.dialog.as_ref().map(|d| (dialog_view(app, d), sm(Msg::CloseDialog))).or_else(|| library::dialog(app)) {
        Some((panel, close)) => dialog_layer(panel, close),
        None => Space::new().into(),
    };
    let menu: Element<'a, Message> = match &s.menu {
        Some(m) => floating_card(m.at, m.anchored, m.above, ui::COMPACT_W, move || library_menu(app, m, menu_max_h(app)), sm(Msg::CloseMenu)),
        None => Space::new().into(),
    };
    let ghost: Element<'a, Message> = match &s.drag {
        // Followed over the whole window: the drag goes on when the card it began on is gone (a
        // folder opened under it).
        Some(d) => {
            let id = d.ids.first().cloned().unwrap_or_default();
            let end = sm(Msg::Drag(id.clone(), Drag::End));
            stack![lifted(app, d), drop_hint(app, d), widgets::follow(move |p| sm(Msg::Drag(id.clone(), Drag::Move(p))), end)].into()
        }
        None => Space::new().into(),
    };
    stack![base, dialog, menu, ghost].into()
}

/// The size of the cover that follows the pointer while dragging (the card's, lifted).
pub const LIFTED_W: f32 = 96.0;
pub const LIFTED_H: f32 = 123.0;

/// What is dragged, under the pointer (1.0, board r3/Ziehen): its cover lifted off the card with
/// a shadow; several: their covers stacked, how many on a badge.
fn lifted<'a>(app: &'a App, d: &'a Dragging) -> Element<'a, Message> {
    let es: Vec<&Entry> = d.ids.iter().filter_map(|id| app.entries.iter().find(|e| e.id == *id)).collect();
    let Some(top) = es.first() else { return Space::new().into() };
    let radius = library::cover_radius();
    let shadow = iced::Shadow { color: theme::alpha(Color::BLACK, if theme::p().dark { 0.55 } else { 0.28 }), offset: iced::Vector::new(0.0, 10.0), blur_radius: 24.0 };
    let card = |e: &'a Entry| {
        container(library::cover_art(app, &e.id, &e.cover, &e.title, LIFTED_W, LIFTED_H, library::Site::Dialog))
            .style(move |_| container::Style { shadow, border: Border { radius: radius.into(), ..Default::default() }, ..Default::default() })
    };
    // The ones behind peek out to the upper right (paper of their own colour).
    let mut pile = stack![].width(LIFTED_W + 16.0).height(LIFTED_H + 16.0);
    for i in (1..es.len().min(3)).rev() {
        let back = container(Space::new().width(LIFTED_W).height(LIFTED_H)).style(move |_| container::Style {
            background: Some(theme::p().paper.into()),
            border: Border { radius: radius.into(), color: theme::alpha(theme::p().text, 0.18), width: 1.0 },
            shadow,
            ..Default::default()
        });
        pile = pile.push(pin(back).x(i as f32 * 7.0).y(16.0 - i as f32 * 7.0));
    }
    pile = pile.push(pin(card(top)).y(16.0));
    if es.len() > 1 {
        let badge = container(text(es.len().to_string()).size(12).font(theme::SANS_BOLD).color(theme::p().on_accent)).center(24).style(|_| container::Style {
            background: Some(theme::p().accent.into()),
            border: Border { radius: 12.0.into(), ..Default::default() },
            ..Default::default()
        });
        pile = pile.push(pin(badge).x(LIFTED_W - 8.0).y(4.0));
    }
    // Beside the pointer, down to the right: the target under it stays in sight (board r4).
    pin(container(pile).id(lifted_id())).x(d.at.x + 14.0).y(d.at.y - 10.0).into()
}

/// The cover being dragged (tests find it).
pub fn lifted_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-lifted")
}

/// "Loslassen: „Analysis“ kommt in „Übungen“": what letting go there does, at the bottom while
/// the pointer is over a target.
fn drop_hint<'a>(app: &'a App, d: &'a Dragging) -> Element<'a, Message> {
    let Some(words) = d.over.as_ref().map(|o| drop_words(app, &d.ids, o)) else { return Space::new().into() };
    let pill = container(text(words).size(13).font(theme::meta_font()).color(theme::p().text).wrapping(text::Wrapping::None)).padding([10, 18]).style(ui::bar_style(20.0));
    // Above the "Auswählen" bar while that is out (as the toast).
    let lift = if app.shelf.selected.is_some() { 92.0 } else { 22.0 };
    container(container(pill).id(drop_hint_id())).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: lift, ..Padding::ZERO }).into()
}

/// The words of the hint while over `over`.
pub fn drop_words(app: &App, ids: &[String], over: &Drop) -> String {
    let what = about(app, ids);
    let one = ids.len() == 1;
    match over {
        Drop::Pin => if one { trf("Loslassen: {} wird angeheftet", &[&what]) } else { trf("Loslassen: {} werden angeheftet", &[&what]) },
        Drop::Tag(t) => if one { trf("Loslassen: {} bekommt den Tag „{}“", &[&what, t]) } else { trf("Loslassen: {} bekommen den Tag „{}“", &[&what, t]) },
        Drop::NewFolder(_) => if one { trf("Loslassen: {} kommt in einen neuen Ordner", &[&what]) } else { trf("Loslassen: {} kommen in einen neuen Ordner", &[&what]) },
        other => match other.folder().unwrap_or("") {
            "" => if one { trf("Loslassen: {} kommt in keinen Ordner", &[&what]) } else { trf("Loslassen: {} kommen in keinen Ordner", &[&what]) },
            f => if one { trf("Loslassen: {} kommt in „{}“", &[&what, &name(f)]) } else { trf("Loslassen: {} kommen in „{}“", &[&what, &name(f)]) },
        },
    }
}

/// The hint while dragging.
pub fn drop_hint_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-drop-hint")
}

/// The library's own dialog (the rest are the app's, see `library::dialog`).
fn dialog_view<'a>(app: &'a App, d: &'a Dialog) -> Element<'a, Message> {
    match d {
        Dialog::Name { what, text } => name_dialog(app, what, text),
        Dialog::Folder { path, text } => folder_dialog(app, path, text),
        Dialog::Tag { tag, text } => tag_dialog(app, tag, text),
    }
}

/// What a dialog is about: "„Analysis I“", "3 Notizbücher".
fn about(app: &App, ids: &[String]) -> String {
    match ids {
        [one] => app.entries.iter().find(|e| e.id == *one).map(|e| trf("„{}“", &[&fit(&e.title, 40)])).unwrap_or_default(),
        many => trf("{} Notizbücher", &[&many.len()]),
    }
}

/// A small dialog (SmallDialog): its heading, then what it holds, 14 px apart.
pub fn small_dialog<'a>(title: &str, width: f32, body: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut col = column![theme::heading(title, 20.0)].spacing(14);
    for b in body {
        col = col.push(b);
    }
    container(col).padding(24).width(Length::Fixed(width)).style(theme::panel).into()
}

/// A dialog's sheet: heading, what it is about, its body, its buttons.
pub fn frame<'a>(title: &str, sub: String, body: Element<'a, Message>, foot: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    let mut parts = Vec::new();
    if !sub.is_empty() {
        parts.push(text(sub).size(13).color(theme::p().muted).into());
    }
    parts.push(body);
    parts.push(foot);
    small_dialog(title, width, parts)
}

/// Buttons at a dialog's bottom right, 8 px apart.
pub fn buttons<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut r = row![Space::new().width(Length::Fill)].spacing(8).align_y(Alignment::Center);
    for b in items {
        r = r.push(b);
    }
    r.into()
}

fn field<'a>(placeholder: &str, value: &str, on_submit: Msg) -> widgets::OnEscape<'a, Message> {
    widgets::on_escape(ui::field(placeholder, value).id(field_id()).on_input(|t| sm(Msg::Text(t))).on_submit(sm(on_submit)), sm(Msg::CloseDialog))
}

/// "Abbrechen" and the dialog's main button (also Enter in its field).
fn foot<'a>(label: &str, ready: bool) -> Element<'a, Message> {
    buttons(vec![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(sm(Msg::CloseDialog)).into(), ui::btn(label, Kind::Primary).on_press_maybe(ready.then(|| sm(Msg::Confirm))).into()])
}

fn name_dialog<'a>(app: &'a App, what: &'a Naming, value: &'a str) -> Element<'a, Message> {
    match what {
        Naming::Notebook(_) => small_dialog(&theme::word("rename"), 440.0, vec![field(tr("Ohne Titel"), value, Msg::Confirm).into(), foot(tr("Speichern"), !value.trim().is_empty())]),
        Naming::NewFolder(p) => {
            let title = if p.is_empty() { tr("Neuer Ordner").to_string() } else { trf("Neuer Ordner in „{}“", &[&name(p)]) };
            let _ = app;
            small_dialog(
                &title,
                440.0,
                vec![
                    field(tr("z. B. WS26"), value, Msg::Confirm).into(),
                    text(tr("Notizbücher kommen hinein, indem du sie auf den Ordner ziehst oder „Verschieben“ wählst.")).size(12).color(theme::p().muted).into(),
                    foot(tr("Anlegen"), !folder_name(value).is_empty()),
                ],
            )
        }
    }
}

/// Renaming a folder (from its menu): what is in it goes along.
fn folder_dialog<'a>(_app: &'a App, path: &'a str, value: &'a str) -> Element<'a, Message> {
    let typed = folder_name(value);
    let ready = !typed.is_empty() && typed != name(path);
    small_dialog(tr("Ordner umbenennen"), 440.0, vec![field("Name", value, Msg::Confirm).into(), container(foot(&theme::word("rename"), ready)).id(menu_id(Action::Rename)).into()])
}

/// Renaming a tag (from its menu) on every notebook that has it.
fn tag_dialog<'a>(_app: &'a App, tag: &'a str, value: &'a str) -> Element<'a, Message> {
    let ready = !value.trim().is_empty() && value.trim() != tag;
    small_dialog(tr("Tag umbenennen"), 440.0, vec![field("Name", value, Msg::Confirm).into(), container(foot(&theme::word("rename"), ready)).id(menu_id(Action::Rename)).into()])
}

/// A small round mark in a colour (tags).
pub fn dot<'a>(c: Color, size: f32) -> Element<'a, Message> {
    container(Space::new().width(size).height(size))
        .style(move |_| container::Style { background: Some(c.into()), border: iced::Border { radius: (size / 2.0).into(), ..Default::default() }, ..Default::default() })
        .into()
}

pub fn icon<'a>(glyph: &'static [u8], size: f32, color: Color) -> Element<'a, Message> {
    svg(svg::Handle::from_memory(glyph)).width(size).height(size).style(move |_, _| svg::Style { color: Some(color) }).into()
}

// Line glyphs on a 24 × 24 grid, drawn like the tablet's.
macro_rules! glyph {
    ($d:literal) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d=""##,
            $d,
            r##""/></svg>"##
        )
        .as_bytes()
    };
}

pub const GRID: &[u8] = glyph!("M4.5 4.5h6v6h-6ZM13.5 4.5h6v6h-6ZM4.5 13.5h6v6h-6ZM13.5 13.5h6v6h-6Z");
pub const FOLDER: &[u8] = glyph!("M3.5 6.5a1 1 0 0 1 1-1H10l2 2.5h7.5a1 1 0 0 1 1 1v9.5a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1Z");
pub const PIN: &[u8] = glyph!("M9 3.5h6M10 3.5v6l-3.5 4h11L14 9.5v-6M12 13.5V21");
pub const PEN: &[u8] = glyph!("M5 19 6 15 16 5 19 8 9 18 5 19M14 7 17 10");
pub const TRASH: &[u8] = glyph!("M4 7h16M9.5 7V4.5h5V7M6 7l1 12.5h10L18 7M10 11v5M14 11v5");
pub const CHECK: &[u8] = glyph!("M5.5 12.5 10 17 18.5 7.5");
pub const LIST: &[u8] = glyph!("M8.5 6h11M8.5 12h11M8.5 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01");
/// A bookmark ribbon: a marked page.
pub const RIBBON: &[u8] = glyph!("M7 3.5h10v17l-5-4-5 4Z");
pub const PLUS: &[u8] = glyph!("M12 5v14M5 12h14");
/// Folding all groups: up (closed) and down (open).
pub const FOLD_UP: &[u8] = glyph!("M7 14.5l5-5 5 5");
pub const FOLD_DOWN: &[u8] = glyph!("M7 9.5l5 5 5-5");
/// A group (a stack of pages).
pub const GROUP: &[u8] = glyph!("M5 8.5h14v11H5ZM7.5 5.5h9");
/// A folder's arrow in the sidebar when open: the "›" glyph (Glyph::Forward) turned down, as
/// the tablet turns it.
const CHEV_DOWN: &[u8] = glyph!("M19 9l-7 7-7-7");

// --- what the library does -------------------------------------------------------------------

impl App {
    pub(crate) fn on_shelf(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Side(open) => self.shelf.side_open = open,
            Msg::Naming(t) => {
                if let Some((_, typed)) = &mut self.shelf.naming {
                    *typed = t;
                }
            }
            Msg::NamingDone => {
                self.name_made_folder();
            }
            Msg::NamingCancel => self.shelf.naming = None,
            Msg::Pick(p) => {
                self.name_made_folder();
                self.shelf.pick = p;
                self.shelf.query.clear();
                self.shelf.menu = None;
                self.shelf.side_open = false;
            }
            Msg::Fold(path) => {
                if !self.shelf.folded.remove(&path) {
                    self.shelf.folded.insert(path);
                }
            }
            Msg::Query(q) => self.shelf.query = q,
            Msg::ClearQuery => self.shelf.query.clear(),
            Msg::Sort(s) => self.shelf.sort = s,
            Msg::ListView(on) => {
                self.settings.lib_list = on;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            // Not while a card is being dragged.
            Msg::Menu(..) | Msg::MenuAt(..) if self.shelf.drag.is_some() => {}
            Msg::Menu(target, at) => {
                self.shelf.menu = Some(Menu::new(target, at, false));
                self.shelf.asked = None;
            }
            Msg::MenuAt(target, at) => {
                self.shelf.menu = Some(Menu::new(target, at, true));
                self.shelf.asked = None;
            }
            Msg::MenuAbove(target, sub, r) => {
                self.shelf.menu = Some(Menu { above: Some(r), sub: Some(sub), ..Menu::new(target, Point::new(r.x, r.y), false) });
                self.shelf.asked = None;
                if sub == Sub::Tags {
                    return iced::widget::operation::focus(tag_field_id());
                }
            }
            Msg::Sub(sub) => {
                if let Some(m) = &mut self.shelf.menu {
                    m.sub = sub;
                    m.query.clear();
                }
                self.shelf.asked = None;
                if sub == Some(Sub::Tags) {
                    return iced::widget::operation::focus(tag_field_id());
                }
            }
            Msg::MoveTo(ids, to) => {
                self.shelf.menu = None;
                self.move_to(&ids, &to);
                if self.shelf.selected.is_some() {
                    self.shelf.selected = None;
                }
            }
            Msg::MoveNew(ids, parent) => {
                self.shelf.menu = None;
                let parent = match (parent, &self.shelf.pick) {
                    (Some(p), _) => p,
                    (None, Pick::Folder(f)) if self.shelf.query.trim().is_empty() => f.clone(),
                    _ => String::new(),
                };
                return self.make_folder(&parent, &ids);
            }
            Msg::TagQuery(q) => {
                if let Some(m) = &mut self.shelf.menu {
                    m.query = q;
                }
            }
            Msg::TagFlip(ids, tag) => self.flip_tag(&ids, &tag, None),
            Msg::TagEnter(ids) => {
                let typed = self.shelf.menu.as_ref().map(|m| m.query.trim().to_string()).unwrap_or_default();
                if typed.is_empty() {
                    return Task::none();
                }
                // A tag of that name (whatever its case) is switched; else it is made, for all.
                let known = all_tags(&self.entries).into_iter().map(|(t, _)| t).find(|t| t.to_lowercase() == typed.to_lowercase());
                match known {
                    Some(t) => self.flip_tag(&ids, &t, None),
                    None => self.flip_tag(&ids, &typed, Some(true)),
                }
                if let Some(m) = &mut self.shelf.menu {
                    m.query.clear();
                }
            }
            Msg::SetCover(ids, stored) => {
                self.organize(&ids, |nb| nb.set_cover(&stored));
            }
            Msg::Undo => {
                if let Some(u) = self.shelf.undo.take() {
                    let before = self.folders_now();
                    for (id, folder, tags, pinned) in &u.before {
                        self.organize_one(id, |nb| {
                            nb.set_folder(folder)?;
                            nb.set_tags(tags)?;
                            nb.set_pinned(*pinned)
                        });
                    }
                    self.refresh();
                    self.keep_emptied(before);
                    self.keep_made();
                    self.tidy();
                    if self.status.as_ref() == Some(&u.said) {
                        self.status = None;
                    }
                }
            }
            Msg::CloseMenu => {
                self.shelf.menu = None;
                self.shelf.asked = None;
            }
            Msg::Act(target, action) => return self.act(target, action),
            Msg::Text(t) => {
                if let Some(Dialog::Name { text, .. } | Dialog::Folder { text, .. } | Dialog::Tag { text, .. }) = &mut self.shelf.dialog {
                    *text = t;
                }
            }
            Msg::Confirm => return self.confirm(),
            Msg::CloseDialog => self.shelf.dialog = None,
            Msg::Select(on) => {
                self.shelf.selected = on.then(BTreeSet::new);
                self.shelf.asked = None;
                self.shelf.menu = None;
            }
            Msg::Tick(id) => {
                if let Some(sel) = &mut self.shelf.selected
                    && !sel.remove(&id)
                {
                    sel.insert(id);
                }
                self.shelf.asked = None;
            }
            Msg::SelectAll => {
                let ids: Vec<String> = shown(&self.entries, &self.shelf.pick, &self.shelf.query, self.shelf.sort).iter().map(|e| e.id.clone()).collect();
                if let Some(sel) = &mut self.shelf.selected {
                    if !ids.is_empty() && ids.iter().all(|id| sel.contains(id)) {
                        sel.clear();
                    } else {
                        sel.extend(ids);
                    }
                }
                self.shelf.asked = None;
            }
            Msg::Drag(id, d) => match d {
                Drag::Start(at) => {
                    if self.shelf.menu.is_none() && self.shelf.dialog.is_none() {
                        // A ticked card takes the other ticked ones along.
                        let ids = match &self.shelf.selected {
                            Some(sel) if sel.contains(&id) => self.entries.iter().filter(|e| sel.contains(&e.id)).map(|e| e.id.clone()).collect(),
                            _ => vec![id],
                        };
                        self.shelf.drag = Some(Dragging { ids, at, over: None });
                        // The hint takes the toast's place at the bottom (a new thing is done now).
                        self.status = None;
                    }
                }
                Drag::Move(at) => {
                    if let Some(d) = &mut self.shelf.drag {
                        d.at = at;
                    }
                }
                Drag::End => {
                    self.shelf.spring = None;
                    match self.shelf.drag.take() {
                        // On "Neuer Ordner": made, and they go in.
                        Some(Dragging { ids, over: Some(Drop::NewFolder(parent)), .. }) => return self.make_folder(&parent, &ids),
                        Some(Dragging { ids, over: Some(to), .. }) => self.drop_on(&ids, to),
                        _ => {}
                    }
                }
            },
            Msg::Over(drop, on) => {
                if let Some(d) = &mut self.shelf.drag {
                    if on {
                        d.over = Some(drop.clone());
                    } else if d.over.as_ref() == Some(&drop) {
                        d.over = None;
                    }
                }
                // A tile, or a folded folder in the sidebar, opens when held over a moment.
                let spring = match (&drop, on) {
                    (Drop::Tile(f), true) => Some(f.clone()),
                    (Drop::Folder(f), true) if !f.is_empty() && self.shelf.folded.contains(f) => Some(f.clone()),
                    _ => None,
                };
                match spring {
                    Some(f) if self.shelf.drag.is_some() => {
                        self.shelf.spring = Some((f.clone(), std::time::Instant::now()));
                        return Task::perform(crate::search::after(std::time::Duration::from_millis(SPRING_MS)), move |_| sm(Msg::Spring(f.clone())));
                    }
                    _ if !on && drop.folder().is_some_and(|f| self.shelf.spring.as_ref().is_some_and(|(s, _)| s == f)) => self.shelf.spring = None,
                    _ => {}
                }
            }
            Msg::Spring(f) => {
                // Still over it, held long enough: a folded folder unfolds, a tile opens.
                let still = self.shelf.drag.as_ref().is_some_and(|d| matches!(&d.over, Some(Drop::Tile(x) | Drop::Folder(x)) if *x == f));
                if still && self.shelf.spring.as_ref().is_some_and(|(s, at)| *s == f && at.elapsed().as_millis() as u64 + 50 >= SPRING_MS) {
                    self.shelf.spring = None;
                    if self.shelf.folded.remove(&f) {
                        return Task::none();
                    }
                    if let Some(d) = &mut self.shelf.drag {
                        d.over = None;
                    }
                    self.shelf.pick = Pick::Folder(f);
                    self.shelf.query.clear();
                }
            }
            Msg::NewIn(path) => {
                self.shelf.new_in = path;
                self.shelf.new_in_name = None;
                self.shelf.new_in_query.clear();
                return crate::new_notebook::show_last_column();
            }
            Msg::NewInAdd(at) => {
                let open = self.shelf.new_in_name.is_some() && self.shelf.new_in_at == at;
                self.shelf.new_in_at = at;
                self.shelf.new_in_name = if open { None } else { Some(String::new()) };
                if !open {
                    return iced::widget::operation::focus(crate::new_notebook::folder_field_id());
                }
            }
            Msg::NewInName(n) => self.shelf.new_in_name = Some(n),
            Msg::NewInQuery(q) => self.shelf.new_in_query = q,
            Msg::NewInMake => {
                let typed = self.shelf.new_in_name.as_deref().map(folder_name).unwrap_or_default();
                let path = join(&self.shelf.new_in_at, &typed);
                if typed.is_empty() || path.is_empty() {
                    return Task::none();
                }
                if !self.entries.iter().any(|e| e.folder == path) {
                    self.shelf.empty.insert(path.clone());
                    self.shelf.made.insert(path.clone());
                    self.keep_made();
                }
                self.shelf.new_in = path;
                self.shelf.new_in_name = None;
                return crate::new_notebook::show_last_column();
            }
            Msg::NewDefault(on) => self.shelf.new_default = on,
            Msg::NewOpen(on) => {
                self.shelf.new_open = on;
                self.shelf.new_exact_format = false;
                return iced::widget::operation::focus(library::create_id());
            }
            Msg::NewTab(t) => {
                self.shelf.new_tab = t;
                self.shelf.new_exact = false;
            }
            Msg::NewCover(c) => self.shelf.new_cover = c,
            Msg::NewPaperAt(b, spacing) => {
                self.new_paper = b;
                self.new_spacing = spacing;
                self.shelf.new_exact = false;
            }
            Msg::NewExact(on) => self.shelf.new_exact = on,
            Msg::NewExactFormat(on) => {
                self.shelf.new_exact_format = on;
                if !on {
                    self.size_text = None;
                }
            }
            Msg::NewPin(on) => self.shelf.new_pinned = on,
            Msg::NewTagFlip(t) => {
                let had = self.shelf.new_tags.len();
                self.shelf.new_tags.retain(|x| x.to_lowercase() != t.to_lowercase());
                if self.shelf.new_tags.len() == had {
                    self.shelf.new_tags.push(t);
                }
            }
            Msg::NewTagText(t) => self.shelf.new_tag_text = Some(t),
            Msg::NewTagAdd => {
                let t = self.shelf.new_tag_text.take().unwrap_or_default().trim().to_string();
                if !t.is_empty() && !self.shelf.new_tags.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                    // A tag of that name (whatever its case) keeps its spelling.
                    let known = all_tags(&self.entries).into_iter().map(|(x, _)| x).find(|x| x.to_lowercase() == t.to_lowercase());
                    self.shelf.new_tags.push(known.unwrap_or(t));
                }
            }
            Msg::NewPageGrab => self.shelf.new_span = Some(crate::new_notebook::handle_span(self.new_spacing)),
            Msg::NewCorner(w, h) => {
                self.settings.new_w = w;
                self.settings.new_h = h;
                self.size_text = None;
            }
            Msg::NewPageDone(corner) => {
                self.shelf.new_span = None;
                if corner && self.persist_settings {
                    self.settings.save();
                }
            }
            Msg::OpenPage(notebook, sheet) => return Task::done(Message::Open(notebook)).chain(Task::done(Message::Jump(sheet))),
            Msg::Pictures(p) => self.shelf.pictures = p,
            Msg::UpdateLater(v) => {
                self.shelf.update_asked = Some(v);
                self.shelf.update_notes = false;
            }
            Msg::UpdateNotes(on) => self.shelf.update_notes = on,
        }
        Task::none()
    }

    /// A menu row or a button of "Auswählen".
    fn act(&mut self, target: Target, action: Action) -> Task<Message> {
        // Trash (a notebook, a folder), dissolve, a tag off everywhere: the first click asks, the second acts.
        if matches!(action, Action::Trash | Action::Dissolve | Action::Remove) {
            let ask = (target.clone(), action);
            if self.shelf.asked.as_ref() != Some(&ask) {
                self.shelf.asked = Some(ask);
                return Task::none();
            }
        }
        // 1.0: Verschieben, Tags and Cover open their smaller menu in the menu's place (no dialogs).
        if let (Target::Notebooks(ids), Action::Move | Action::Tags | Action::Cover) = (&target, action) {
            if ids.is_empty() {
                return Task::none();
            }
            let sub = match action {
                Action::Move => Sub::Move,
                Action::Tags => Sub::Tags,
                _ => Sub::Cover,
            };
            match &mut self.shelf.menu {
                Some(m) if m.target == target => {
                    m.sub = Some(sub);
                    m.query.clear();
                }
                // Asked for without a menu (a shortcut, a test): one in the upper middle.
                _ => self.shelf.menu = Some(Menu { sub: Some(sub), ..Menu::new(target.clone(), Point::new(self.window.width / 2.0 + ui::COMPACT_W / 2.0, self.window.height * 0.2), true) }),
            }
            self.shelf.asked = None;
            return if sub == Sub::Tags { iced::widget::operation::focus(tag_field_id()) } else { Task::none() };
        }
        self.shelf.menu = None;
        self.shelf.asked = None;
        let entry = |app: &App, id: &str| app.entries.iter().find(|e| e.id == id).cloned();
        match (target, action) {
            (Target::Notebooks(ids), Action::Open) => {
                if let Some(id) = ids.into_iter().next() {
                    return Task::done(Message::Open(id));
                }
            }
            (Target::Notebooks(ids), Action::Rename) => {
                if let Some(e) = ids.first().and_then(|id| entry(self, id)) {
                    self.shelf.dialog = Some(Dialog::Name { what: Naming::Notebook(e.id), text: e.title });
                    return focus_all();
                }
            }
            (Target::Notebooks(ids), Action::Pin) => {
                let pin = !ids.iter().all(|id| entry(self, id).is_some_and(|e| e.pinned));
                self.organize(&ids, |nb| nb.set_pinned(pin));
                self.tidy();
            }
            (Target::Notebooks(ids), Action::Export) => {
                if let Some(id) = ids.into_iter().next() {
                    return Task::done(Message::ExportBundle(id));
                }
            }
            (Target::Notebooks(ids), Action::Trash) if !ids.is_empty() => {
                let before = self.folders_now();
                let what = about(self, &ids);
                let mut gone = 0;
                for id in &ids {
                    match self.lib.trash_notebook(id) {
                        Ok(()) => gone += 1,
                        Err(e) => self.say(trf("Nicht in den Papierkorb gelegt: {}", &[&e])),
                    }
                }
                self.refresh();
                self.keep_emptied(before);
                if let Some(sel) = &mut self.shelf.selected {
                    sel.retain(|id| !ids.contains(id));
                }
                if gone > 0 {
                    self.say(if gone == 1 { trf("{} liegt im Papierkorb", &[&what]) } else { trf("{} liegen im Papierkorb", &[&what]) });
                }
                self.tidy();
            }
            (Target::Folder(f), Action::Rename) if !f.is_empty() => {
                self.shelf.dialog = Some(Dialog::Folder { text: name(&f).to_string(), path: f });
                return focus_all();
            }
            (Target::Folder(f), Action::NewFolder) => return self.make_folder(&f, &[]),
            // Löschen (0.53.0): the folder and the folders in it go, the notebooks in them to the trash.
            (Target::Folder(f), Action::Trash) if !f.is_empty() => {
                let ids: Vec<String> = self.entries.iter().filter(|e| within(&e.folder, &f)).map(|e| e.id.clone()).collect();
                let mut gone = 0;
                for id in &ids {
                    match self.lib.trash_notebook(id) {
                        Ok(()) => gone += 1,
                        Err(e) => self.say(trf("Nicht in den Papierkorb gelegt: {}", &[&e])),
                    }
                }
                self.shelf.empty.retain(|p| !within(p, &f));
                self.shelf.made.retain(|p| !within(p, &f));
                self.keep_made();
                if matches!(&self.shelf.pick, Pick::Folder(p) if within(p, &f)) {
                    self.shelf.pick = if parent(&f).is_empty() { Pick::Home } else { Pick::Folder(parent(&f).to_string()) };
                }
                self.refresh();
                self.tidy();
                self.say(if gone == 0 { trf("Ordner „{}“ gelöscht", &[&name(&f)]) } else { trf("Ordner „{}“ gelöscht · {} im Papierkorb", &[&name(&f), &gone]) });
            }
            (Target::Folder(f), Action::NewNotebook) => {
                let task = self.handle(Message::StartCreate);
                self.shelf.new_in = f;
                return task;
            }
            (Target::Folder(f), Action::Dissolve) if !f.is_empty() => {
                let up = parent(&f).to_string();
                self.move_folder(&f, &up);
                self.say(trf("Ordner „{}“ aufgelöst", &[&name(&f)]));
                self.shelf.dialog = None;
            }
            (Target::Tag(t), Action::Rename) => {
                self.shelf.dialog = Some(Dialog::Tag { text: t.clone(), tag: t });
                return focus_all();
            }
            (Target::Tag(t), Action::Remove) => {
                self.shelf.dialog = None;
                let ids: Vec<String> = self.entries.iter().filter(|e| has_tag(e, &t)).map(|e| e.id.clone()).collect();
                let n = self.organize(&ids, |nb| nb.set_tags(&nb.tags().into_iter().filter(|x| x.to_lowercase() != t.to_lowercase()).collect::<Vec<_>>()));
                self.tidy();
                self.say(if n == 1 { trf("Tag „{}“ von {} Notizbuch entfernt", &[&t, &n]) } else { trf("Tag „{}“ von {} Notizbüchern entfernt", &[&t, &n]) });
            }
            _ => {}
        }
        Task::none()
    }

    /// The dialog's main button (or Enter in its field).
    fn confirm(&mut self) -> Task<Message> {
        match self.shelf.dialog.clone() {
            Some(Dialog::Name { what, text }) => {
                let value = text.trim().to_string();
                match what {
                    Naming::Notebook(id) if !value.is_empty() => {
                        self.organize(&[id], |nb| nb.set_title(&value));
                    }
                    // A new folder opens (empty, the settings keep it).
                    Naming::NewFolder(p) if !folder_name(&value).is_empty() => {
                        let path = join(&p, &folder_name(&value));
                        self.shelf.folded.remove(&p);
                        self.shelf.empty.insert(path.clone());
                        self.shelf.made.insert(path.clone());
                        self.keep_made();
                        self.shelf.pick = Pick::Folder(path);
                        self.shelf.query.clear();
                    }
                    _ => return Task::none(),
                }
                self.shelf.dialog = None;
            }
            // A folder renamed (its dialog): everything inside goes along.
            Some(Dialog::Folder { path, text }) => {
                let typed = folder_name(&text);
                if typed.is_empty() || typed == name(&path) {
                    return Task::none();
                }
                self.shelf.dialog = None;
                self.move_folder(&path, &join(parent(&path), &typed));
            }
            // A tag renamed on every notebook that has it.
            Some(Dialog::Tag { tag: old, text }) => {
                let value = text.trim().to_string();
                if value.is_empty() || value == old {
                    return Task::none();
                }
                self.shelf.dialog = None;
                let ids: Vec<String> = self.entries.iter().filter(|e| has_tag(e, &old)).map(|e| e.id.clone()).collect();
                let to = value.clone();
                self.organize(&ids, |nb| nb.set_tags(&nb.tags().into_iter().map(|x| if x.to_lowercase() == old.to_lowercase() { to.clone() } else { x }).collect::<Vec<_>>()));
                if matches!(&self.shelf.pick, Pick::Tag(p) if p.to_lowercase() == old.to_lowercase()) {
                    self.shelf.pick = Pick::Tag(value);
                }
            }
            None => {}
        }
        Task::none()
    }

    /// A tag on all of `ids` (`on`), or off all of them; None: off when all carry it, else on
    /// for the ones without.
    fn flip_tag(&mut self, ids: &[String], tag: &str, on: Option<bool>) {
        let all = ids.iter().all(|id| self.entries.iter().any(|e| e.id == *id && has_tag(e, tag)));
        let on = on.unwrap_or(!all);
        let change: Vec<String> = ids.iter().filter(|id| self.entries.iter().any(|e| e.id == **id && has_tag(e, tag) != on)).cloned().collect();
        let tag = tag.to_string();
        self.organize(&change, |nb| {
            let mut tags = nb.tags();
            if on {
                if !tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase()) {
                    tags.push(tag.clone());
                }
            } else {
                tags.retain(|t| t.to_lowercase() != tag.to_lowercase());
            }
            nb.set_tags(&tags)
        });
        self.tidy();
    }

    /// Each notebook's folder, tags and pin as they are now (to take a change back).
    fn snapshot(&self, ids: &[String]) -> Vec<(String, String, Vec<String>, bool)> {
        self.entries.iter().filter(|e| ids.contains(&e.id)).map(|e| (e.id.clone(), e.folder.clone(), e.tags.clone(), e.pinned)).collect()
    }

    /// Says what was done, with "Rückgängig" in the toast (back to `before`).
    fn say_undo(&mut self, said: String, before: Vec<(String, String, Vec<String>, bool)>) {
        self.say(said.clone());
        self.shelf.undo = Some(Undo { said, before });
    }

    /// Moves notebooks into a folder ("" = top level). The folders they leave stay in the
    /// sidebar for now, even when nothing is left in them.
    pub(crate) fn move_to(&mut self, ids: &[String], to: &str) {
        let to = folder_path(to);
        let ids: Vec<String> = ids.iter().filter(|id| self.entries.iter().any(|e| e.id == **id && e.folder != to)).cloned().collect();
        if ids.is_empty() {
            return;
        }
        let what = about(self, &ids);
        let undo = self.snapshot(&ids);
        let before = self.folders_now();
        let moved = self.organize(&ids, |nb| nb.set_folder(&to));
        self.keep_emptied(before);
        self.keep_made();
        if moved > 0 {
            let one = moved == 1;
            // "„Analysis“ liegt in WS26" (the board's words), with "Rückgängig".
            let said = match (to.is_empty(), one) {
                (true, true) => trf("{} liegt in keinem Ordner", &[&what]),
                (true, false) => trf("{} liegen in keinem Ordner", &[&what]),
                (false, true) => trf("{} liegt in {}", &[&what, &name(&to)]),
                (false, false) => trf("{} liegen in {}", &[&what, &name(&to)]),
            };
            self.say_undo(said, undo);
        }
    }

    /// Renames or moves a folder with everything in it (dissolving moves it to its parent):
    /// every notebook inside gets the new path, the sidebar's folds, the empty folders and the
    /// folder in view follow.
    pub(crate) fn move_folder(&mut self, from: &str, to: &str) {
        // A folder just made that is renamed, moved or dissolved this way forgets its typed name.
        if self.shelf.naming.as_ref().is_some_and(|(made, _)| within(made, from)) {
            self.shelf.naming = None;
        }
        let changes: Vec<(String, String)> = self.entries.iter().filter_map(|e| moved(&e.folder, from, to).map(|f| (e.id.clone(), f))).collect();
        for (id, f) in &changes {
            self.organize_one(id, |nb| nb.set_folder(f));
        }
        let follow = |f: String| Some(moved(&f, from, to).unwrap_or(f)).filter(|f| !f.is_empty());
        self.shelf.empty = std::mem::take(&mut self.shelf.empty).into_iter().filter_map(follow).collect();
        self.shelf.made = std::mem::take(&mut self.shelf.made).into_iter().filter_map(follow).collect();
        self.shelf.folded = std::mem::take(&mut self.shelf.folded).into_iter().filter_map(follow).collect();
        if let Pick::Folder(f) = &self.shelf.pick
            && let Some(n) = moved(f, from, to)
        {
            self.shelf.pick = if n.is_empty() { Pick::Home } else { Pick::Folder(n) };
        }
        self.refresh();
        self.keep_made();
    }

    /// A new folder in `parent` ("" = at the top) at once: "Neuer Ordner" ("Neuer Ordner 2" when
    /// that is taken), opened, its name in the heading ready to type over — it works without a
    /// keyboard, and the name can wait. `ids`: notebooks dropped on "Neuer Ordner" go in.
    pub(crate) fn make_folder(&mut self, parent: &str, ids: &[String]) -> Task<Message> {
        // The folder made before gets its name first; it may be the parent asked for.
        let parent = match self.name_made_folder() {
            Some((from, to)) => moved(parent, &from, &to).unwrap_or_else(|| parent.to_string()),
            None => parent.to_string(),
        };
        let parent = parent.as_str();
        let existing: Vec<String> = self.entries.iter().map(|e| e.folder.clone()).chain(self.shelf.empty.iter().cloned()).collect();
        let path = n0te_core::notebook::free_folder_path(existing.iter().map(String::as_str), parent, tr("Neuer Ordner"));
        self.shelf.folded.remove(parent);
        self.shelf.menu = None;
        self.shelf.dialog = None;
        self.shelf.asked = None;
        if ids.is_empty() {
            self.shelf.empty.insert(path.clone());
            self.shelf.made.insert(path.clone());
            self.keep_made();
        } else {
            self.move_to(ids, &path);
            if let Some(sel) = &mut self.shelf.selected {
                sel.clear();
            }
        }
        self.shelf.naming = Some((path.clone(), name(&path).to_string()));
        self.shelf.pick = Pick::Folder(path);
        self.shelf.query.clear();
        self.shelf.side_open = false;
        iced::widget::operation::focus(naming_id()).chain(iced::widget::operation::select_all(naming_id()))
    }

    /// The folder just made gets the name typed in its heading (none typed: it keeps its own);
    /// (from, to) if it was renamed.
    fn name_made_folder(&mut self) -> Option<(String, String)> {
        let (f, typed) = self.shelf.naming.take()?;
        let typed = folder_name(&typed);
        let exists = self.shelf.empty.contains(&f) || self.entries.iter().any(|e| within(&e.folder, &f));
        if !exists || typed.is_empty() || typed == name(&f) {
            return None;
        }
        let to = join(parent(&f), &typed);
        self.move_folder(&f, &to);
        Some((f, to))
    }

    /// Dragged notebooks let go on a sidebar row: into a folder (or none), pinned, a tag on.
    fn drop_on(&mut self, ids: &[String], to: Drop) {
        match to {
            Drop::Folder(f) | Drop::Tile(f) | Drop::Crumb(f) => self.move_to(ids, &f),
            Drop::Top => self.move_to(ids, ""),
            Drop::NewFolder(p) => {
                let _ = self.make_folder(&p, ids);
            }
            Drop::Pin => {
                let ids: Vec<String> = ids.iter().filter(|id| self.entries.iter().any(|e| e.id == **id && !e.pinned)).cloned().collect();
                let undo = self.snapshot(&ids);
                let n = self.organize(&ids, |nb| nb.set_pinned(true));
                if n > 0 {
                    let what = about(self, &ids);
                    self.say_undo(trf("{} angeheftet", &[&what]), undo);
                }
            }
            Drop::Tag(t) => {
                let ids: Vec<String> = ids.iter().filter(|id| self.entries.iter().any(|e| e.id == **id && !has_tag(e, &t))).cloned().collect();
                let undo = self.snapshot(&ids);
                let n = self.organize(&ids, |nb| {
                    let mut tags = nb.tags();
                    tags.push(t.clone());
                    nb.set_tags(&tags)
                });
                if n > 0 {
                    let what = about(self, &ids);
                    self.say_undo(trf("{}: Tag „{}“", &[&what, &t]), undo);
                }
            }
        }
        if let Some(sel) = &mut self.shelf.selected {
            sel.clear();
        }
    }

    /// Folders made here that a notebook lies in now need no keeping any more; the rest go
    /// into the settings (only the real app writes them).
    pub(crate) fn keep_made(&mut self) {
        let used: HashSet<&str> = self.entries.iter().map(|e| e.folder.as_str()).collect();
        self.shelf.made.retain(|f| !used.contains(f.as_str()));
        let list: Vec<String> = self.shelf.made.iter().cloned().collect();
        if list != self.settings.lib_folders {
            self.settings.lib_folders = list;
            if self.persist_settings {
                self.settings.save();
            }
        }
    }

    /// Changes notebooks in their own documents and saves them; the list is read again.
    /// Returns how many changed. Organising isn't writing: "Zuletzt geändert" stays as it was.
    pub(crate) fn organize(&mut self, ids: &[String], f: impl Fn(&Notebook) -> n0te_core::Result<()>) -> usize {
        let done = ids.iter().filter(|id| self.organize_one(id, &f)).count();
        self.refresh();
        done
    }

    fn organize_one(&mut self, id: &str, f: impl Fn(&Notebook) -> n0te_core::Result<()>) -> bool {
        let dir = self.lib.root().join("notebooks").join(id);
        let before = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
        let lib = self.lib.clone();
        match lib.load_notebook(id).and_then(|nb| {
            f(&nb)?;
            lib.save_notebook(&nb)
        }) {
            Ok(()) => {
                if let Some(t) = before {
                    let _ = set_dir_modified(&dir, t);
                }
                true
            }
            Err(e) => {
                self.say(trf("Nicht geändert: {}", &[&e]));
                false
            }
        }
    }

    /// The folders notebooks lie in now (before some leave theirs)…
    fn folders_now(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.folder.clone()).filter(|f| !f.is_empty()).collect()
    }

    /// …and the ones of them that went empty stay in the sidebar (for this session).
    fn keep_emptied(&mut self, before: Vec<String>) {
        let now: HashSet<&str> = self.entries.iter().map(|e| e.folder.as_str()).collect();
        for f in before {
            if !now.contains(f.as_str()) {
                self.shelf.empty.insert(f);
            }
        }
    }

    /// A tag nobody carries any more, or "Angeheftet" with nothing pinned: back to all.
    fn tidy(&mut self) {
        let gone = match &self.shelf.pick {
            Pick::Tag(t) => !self.entries.iter().any(|e| has_tag(e, t)),
            Pick::Pinned => !self.entries.iter().any(|e| e.pinned),
            Pick::Shared => self.shared_with_me.is_empty(),
            _ => false,
        };
        if gone {
            self.shelf.pick = Pick::Home;
        }
    }
}

/// Focuses the dialog's field with its text selected (typing replaces it).
fn focus_all() -> Task<Message> {
    iced::widget::operation::focus(field_id()).chain(iced::widget::operation::select_all(field_id()))
}

/// Puts a folder's modification time back to `t` (organising a notebook isn't writing in it).
/// Windows opens a folder only with backup semantics, and setting its time needs the right to
/// write its attributes (a plain read-only open is refused there).
fn set_dir_modified(dir: &std::path::Path, t: std::time::SystemTime) -> std::io::Result<()> {
    #[cfg(windows)]
    let f = {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_WRITE_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS.
        std::fs::OpenOptions::new().access_mode(0x0100).custom_flags(0x0200_0000).open(dir)?
    };
    #[cfg(not(windows))]
    let f = std::fs::File::open(dir)?;
    f.set_modified(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, title: &str, folder: &str, tags: &[&str], pinned: bool, age: u64) -> Entry {
        Entry {
            id: id.into(),
            title: title.into(),
            folder: folder.into(),
            sheets: 1,
            cover: String::new(),
            modified: Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 - age)),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            pinned,
        }
    }

    fn library() -> Vec<Entry> {
        vec![
            entry("a", "Analysis I", "Uni/WS26", &["Mathe", "Prüfung"], false, 50),
            entry("b", "Lineare Algebra", "Uni/WS26", &["mathe"], true, 10),
            entry("c", "Physik", "Uni/SS25/Labor", &[], false, 5),
            entry("d", "Ideen", "", &["Privat"], false, 1),
            entry("e", "Übungsblätter", "Uni", &[], false, 30),
        ]
    }

    #[test]
    fn the_folder_tree_holds_every_folder_with_the_ones_above_depth_first() {
        let lib = library();
        let empty = ["Arbeit".to_string(), "uni/Archiv".to_string()];
        let rows = folder_rows(lib.iter().map(|e| e.folder.as_str()), empty.iter().map(String::as_str));
        let got: Vec<(&str, usize, usize, bool)> = rows.iter().map(|r| (r.path.as_str(), r.depth, r.count, r.children)).collect();
        assert_eq!(
            got,
            vec![
                ("Arbeit", 0, 0, false),
                ("Uni", 0, 4, true),
                ("Uni/SS25", 1, 1, true),
                ("Uni/SS25/Labor", 2, 1, false),
                ("Uni/WS26", 1, 2, false),
                ("uni", 0, 0, true),
                ("uni/Archiv", 1, 0, false),
            ]
        );
        assert_eq!(rows[2].name, "SS25");
        // Folding a folder hides what is inside it, not itself.
        let folded: HashSet<String> = ["Uni".to_string()].into();
        let shown: Vec<&str> = visible(&rows, &folded).iter().map(|r| r.path.as_str()).collect();
        assert_eq!(shown, vec!["Arbeit", "Uni", "uni", "uni/Archiv"]);
        assert_eq!(subfolders(&rows, "Uni").iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), vec!["SS25", "WS26"]);
        // Messy paths are tidied like the core stores them.
        let rows = folder_rows([" Uni / WS26/ "], []);
        assert_eq!(rows.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), vec!["Uni", "Uni/WS26"]);
    }

    #[test]
    fn notebooks_are_shown_by_folder_tag_search_and_pin_pinned_first() {
        let lib = library();
        let ids = |v: Vec<&Entry>| v.iter().map(|e| e.id.as_str()).collect::<Vec<_>>().join("");
        assert_eq!(ids(shown(&lib, &Pick::All, "", Sort::Recent)), "bdcea", "pinned first, then newest");
        assert_eq!(ids(shown(&lib, &Pick::All, "", Sort::Name)), "badce", "pinned first, then by name");
        assert_eq!(ids(shown(&lib, &Pick::Pinned, "", Sort::Recent)), "b");
        assert_eq!(ids(shown(&lib, &Pick::Folder("Uni".into()), "", Sort::Recent)), "e", "only what lies right in it");
        assert_eq!(ids(shown(&lib, &Pick::Folder("Uni/WS26".into()), "", Sort::Name)), "ba");
        assert_eq!(ids(shown(&lib, &Pick::Tag("MATHE".into()), "", Sort::Name)), "ba", "tags ignore case");
        // The search looks at titles, folders and tags, ignoring case and umlauts, every word.
        assert_eq!(ids(shown(&lib, &Pick::All, "labor", Sort::Name)), "c");
        assert_eq!(ids(shown(&lib, &Pick::All, "pruefung", Sort::Name)), "a");
        assert_eq!(ids(shown(&lib, &Pick::All, "uebung", Sort::Name)), "e");
        assert_eq!(ids(shown(&lib, &Pick::All, "ws26 analysis", Sort::Name)), "a");
        // The search looks through the whole library, whatever is picked.
        assert_eq!(ids(shown(&lib, &Pick::Folder("Uni".into()), "physik", Sort::Name)), "c");
        assert_eq!(ids(shown(&lib, &Pick::Tag("Labor".into()), "ideen", Sort::Name)), "d");
        assert_eq!(all_tags(&lib), vec![("Mathe".to_string(), 2), ("Privat".to_string(), 1), ("Prüfung".to_string(), 1)]);
    }

    #[test]
    fn renaming_and_dissolving_move_the_paths_inside_along() {
        // Renamed: the folder and what lies in it.
        assert_eq!(moved("Uni/WS26", "Uni/WS26", "Uni/Winter").as_deref(), Some("Uni/Winter"));
        assert_eq!(moved("Uni/WS26/Analysis", "Uni/WS26", "Uni/Winter").as_deref(), Some("Uni/Winter/Analysis"));
        assert_eq!(moved("Uni/WS26x", "Uni/WS26", "Uni/Winter"), None, "a name that only starts the same isn't inside");
        assert_eq!(moved("Arbeit", "Uni", "Studium"), None);
        // Dissolved: one level up; at the top what was in it goes to the top.
        assert_eq!(moved("Uni/WS26", "Uni/WS26", "Uni").as_deref(), Some("Uni"));
        assert_eq!(moved("Uni/WS26/Analysis", "Uni/WS26", "Uni").as_deref(), Some("Uni/Analysis"));
        assert_eq!(moved("Uni", "Uni", "").as_deref(), Some(""));
        assert_eq!(moved("Uni/SS25", "Uni", "").as_deref(), Some("SS25"));
        assert!(within("Uni/WS26", "Uni") && within("Uni", "Uni") && within("x", "") && !within("Unix", "Uni"));
        assert_eq!((parent("Uni/WS26/A"), name("Uni/WS26/A"), parent("Uni"), name("Uni")), ("Uni/WS26", "A", "", "Uni"));
        assert_eq!(join("", " Uni "), "Uni");
        assert_eq!(join("Uni", "WS26"), "Uni/WS26");
    }

    #[test]
    fn a_tag_keeps_its_colour_whatever_its_case() {
        assert_eq!(tag_colour("Mathe"), tag_colour("mathe"));
        // "a" is 97: 97 mod 8 = 1, the second colour (red); "ab" is 195: 3, orange.
        assert_eq!(tag_colour("a"), Color::from_rgb8(0xD7, 0x19, 0x21));
        assert_eq!(tag_colour("AB"), Color::from_rgb8(0xE0, 0x8A, 0x00));
        // Like the tablet (UTF-16 units): "😀" is two units, 0xD83D + 0xDE00, mod 8 = 5.
        assert_eq!(tag_colour("😀"), Color::from_rgb8(0x0A, 0xA4, 0xB8));
    }
}
