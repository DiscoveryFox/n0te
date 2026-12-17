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
/// (a right click), or `anchored` by its top right corner (⋯ on a card, as on the tablet).
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub target: Target,
    pub at: Point,
    pub anchored: bool,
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
    /// "Verschieben nach …": the folder picked ("" = top level), a new folder being named.
    Move { ids: Vec<String>, to: String, new_folder: Option<String> },
    Tags { ids: Vec<String>, new_tag: String },
    Cover { ids: Vec<String> },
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
}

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
    /// The search over the folders of "Neues Notizbuch".
    pub new_in_query: String,
    /// "Als Standard für neue Notizbücher merken".
    pub new_default: bool,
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
    /// The dialog's text field (a name, a new folder, a new tag).
    Text(String),
    /// The move dialog: a folder picked; "Neuer Ordner"; Enter in its name field.
    To(String),
    NewFolder,
    MakeFolder,
    /// The tags dialog: a tag on / off for every notebook; the typed tag added.
    ToggleTag(String),
    AddTag,
    Cover(String),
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
    /// "Neues Notizbuch": a folder for it ("" = none); "Neuer Ordner" there (open / closed),
    /// its name, made.
    NewIn(String),
    NewInQuery(String),
    NewInAdd,
    NewInName(String),
    NewInMake,
    /// "Als Standard für neue Notizbücher merken".
    NewDefault(bool),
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
            Pick::Shared => false,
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

/// The new folder's name field in "Neues Notizbuch".
pub fn new_in_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-new-in")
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
        button::Style { background: bg.map(Background::Color), text_color: theme::p().text, border: Border { radius: 10.0.into(), ..Default::default() }, ..Default::default() }
    }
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

/// A row of the sidebar (SideRow): icon, name, how many.
fn side_row<'a>(g: Glyph, label: &str, n: Option<usize>, on: bool, over: bool, msg: Msg) -> button::Button<'a, Message> {
    let content = row![
        ui::glyph(g, if on { theme::p().text } else { theme::p().muted }, 18.0),
        text(fit(label, 20)).font(if on { theme::SANS_MEDIUM } else { theme::SANS }).size(14).color(theme::p().text).wrapping(text::Wrapping::None).width(Length::Fill),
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
    let over = |d: Drop| s.drag.as_ref().is_some_and(|g| g.over.as_ref() == Some(&d));
    let muted = theme::p().muted;
    // While searching the whole library nothing is picked.
    let picked = |p: &Pick| s.query.trim().is_empty() && s.pick == *p;
    let mut list = column![].spacing(1);
    list = list.push(container(side_row(Glyph::Home, tr("Start"), None, picked(&Pick::Home), false, Msg::Pick(Pick::Home))).id(side_id("start")));
    let all = side_row(Glyph::Page, tr("Alle Notizbücher"), Some(app.entries.len()), picked(&Pick::All), over(Drop::Folder(String::new())), Msg::Pick(Pick::All));
    list = list.push(container(drop_target(all, Some(Target::Folder(String::new())), Drop::Folder(String::new()), dragging.is_some())).id(folder_id("")));
    // While dragging: "Angeheftet" pins what is let go there, "Ohne Ordner" takes it out of its folder.
    let pinned = app.entries.iter().filter(|e| e.pinned).count();
    if pinned > 0 || dragging.is_some() {
        let b = side_row(Glyph::Pin, tr("Angeheftet"), Some(pinned), picked(&Pick::Pinned), over(Drop::Pin), Msg::Pick(Pick::Pinned));
        list = list.push(container(drop_target(b, None, Drop::Pin, dragging.is_some())).id(side_id("pinned")));
    }
    // Shared with me: what others shared (joined as a guest), when there is any.
    if !app.shared_with_me.is_empty() {
        let n = app.shared_with_me.iter().filter(|j| !j.revoked).count();
        list = list.push(container(side_row(Glyph::Share, tr("Geteilt mit mir"), Some(n), picked(&Pick::Shared), false, Msg::Pick(Pick::Shared))).id(side_id("shared")));
    }
    if dragging.is_some_and(|d| d.ids.iter().any(|id| app.entries.iter().any(|e| e.id == *id && !e.folder.is_empty()))) {
        let b = side_row(Glyph::UpArrow, tr("Ohne Ordner"), None, false, over(Drop::Top), Msg::Pick(Pick::Home));
        list = list.push(container(drop_target(b, None, Drop::Top, true)).id(side_id("top")));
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
        list = list.push(container(text(tr("Noch keine. Über + anlegen, dann Notizbücher hineinziehen.")).size(12).color(muted)).padding(Padding { top: 2.0, right: 8.0, bottom: 0.0, left: 10.0 }));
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
            text(fit(&r.name, 18)).size(14).color(theme::p().text).wrapping(text::Wrapping::None).width(Length::Fill),
            count((r.count > 0).then_some(r.count)),
        ]
        .align_y(Alignment::Center);
        let b = button(content)
            .padding(Padding { top: 7.0, bottom: 7.0, left: 4.0 + r.depth as f32 * 14.0, right: 10.0 })
            .width(Length::Fill)
            .on_press(sm(Msg::Pick(Pick::Folder(r.path.clone()))))
            .style(side_style(on, over(Drop::Folder(r.path.clone()))));
        list = list.push(container(drop_target(b, Some(Target::Folder(r.path.clone())), Drop::Folder(r.path.clone()), dragging.is_some())).id(folder_id(&r.path)));
    }
    let tags = all_tags(&app.entries);
    if !tags.is_empty() {
        list = list.push(container(theme::caption("Tags")).padding(Padding { top: 16.0, right: 0.0, bottom: 2.0, left: 10.0 }));
        for (t, n) in tags {
            let on = s.query.trim().is_empty() && matches!(&s.pick, Pick::Tag(p) if p.to_lowercase() == t.to_lowercase());
            let content = row![
                dot(tag_colour(&t), 10.0),
                text(fit(&t, 20)).size(14).color(theme::p().text).wrapping(text::Wrapping::None).width(Length::Fill),
                count(Some(n)),
            ]
            .spacing(12)
            .align_y(Alignment::Center);
            let b = button(content).padding(Padding { top: 8.0, bottom: 8.0, left: 14.0, right: 10.0 }).width(Length::Fill).on_press(sm(Msg::Pick(Pick::Tag(t.clone())))).style(side_style(on, over(Drop::Tag(t.clone()))));
            list = list.push(container(drop_target(b, Some(Target::Tag(t.clone())), Drop::Tag(t.clone()), dragging.is_some())).id(tag_id(&t)));
        }
    }
    container(scrollable(list.padding(Padding { top: 18.0, right: 6.0, bottom: 24.0, left: 14.0 })).style(theme::scroll_dark).height(Length::Fill))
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
    let mut left = column![];
    // Where we are: Start › Uni (each part leads there; the folder itself is the heading).
    if !searching && let Pick::Folder(f) = &s.pick {
        let crumb = |label: String, path: String| {
            let to = if path.is_empty() { Pick::Home } else { Pick::Folder(path.clone()) };
            container(button(text(label).size(12)).padding(2).on_press(sm(Msg::Pick(to))).style(theme::link)).id(crumb_id(&path))
        };
        let mut way = row![crumb(tr("Start").into(), String::new())].align_y(Alignment::Center);
        let parts: Vec<&str> = f.split('/').collect();
        for (i, part) in parts.iter().enumerate().take(parts.len().saturating_sub(1)) {
            way = way.push(text(" › ").size(12).color(theme::p().muted));
            way = way.push(crumb(part.to_string(), parts[..=i].join("/")));
        }
        left = left.push(way);
    }
    let title = if searching {
        tr("Suche").to_string()
    } else {
        match &s.pick {
            Pick::Home => tr("Bibliothek").to_string(),
            Pick::All => tr("Alle Notizbücher").to_string(),
            Pick::Pinned => tr("Angeheftet").to_string(),
            Pick::Folder(f) => name(f).to_string(),
            Pick::Tag(t) => t.clone(),
            Pick::Shared => tr("Geteilt mit mir").to_string(),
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
            heading = heading.push(widgets::on_escape(field, sm(Msg::NamingCancel))).push(Space::new().width(10)).push(ui::small_choice(tr("Fertig"), true).on_press(sm(Msg::NamingDone)));
        }
        _ => {
            // A long name is cut at the end (it squeezed "+ Ordner" into a tall empty pill).
            let room = if into.is_some() { NEW_FOLDER_ROOM } else { 0.0 };
            let name = container(theme::heading(&fit(&title, 60), 30.0).wrapping(text::Wrapping::None)).clip(true);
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
        controls = controls
            .push(search_field(&s.query))
            .push(Space::new().width(10))
            .push(ui::small_choice(tr("Zuletzt"), s.sort == Sort::Recent).on_press(sm(Msg::Sort(Sort::Recent))))
            .push(Space::new().width(4))
            .push(ui::small_choice("Name", s.sort == Sort::Name).on_press(sm(Msg::Sort(Sort::Name))))
            .push(Space::new().width(8))
            .push(view(Glyph::Grid, !list, "grid"))
            .push(view(Glyph::List, list, "list"))
            .push(Space::new().width(6))
            .push(ui::btn(if picking { tr("Fertig") } else { tr("Auswählen") }, Kind::Quiet).on_press(sm(Msg::Select(!picking))));
    }
    // 0.52.0: video downloads still going (or done) after their notebook closed: the ring.
    if let Some(ring) = crate::ytdlp::ring(app) {
        controls = controls.push(Space::new().width(8)).push(ring);
    }
    // (Flowing onto more rows where even that is too narrow.)
    let head: Element<'_, Message> = if narrow { column![bar, controls.wrap().vertical_spacing(8)].spacing(12).into() } else { bar.push(controls).into() };
    container(head).padding(Padding { top: 20.0, right: 24.0, bottom: 6.0, left: 32.0 }).width(Length::Fill).into()
}

/// What "+ Ordner" beside the heading needs (with the room before it, generous): a long name
/// leaves it this much.
const NEW_FOLDER_ROOM: f32 = 130.0;

/// Narrower than this (logical px) the library's search and order go below its heading.
pub const NARROW_LIBRARY: f32 = 1100.0;

/// Narrower than this (a window snapped to half a 2-in-1's screen) the sidebar folds away: ☰
/// brings it out over the notebooks.
pub const NARROW_SIDEBAR: f32 = 760.0;

/// Whether the sidebar is folded away (a narrow window, see [`NARROW_SIDEBAR`]).
pub fn side_folded(app: &App) -> bool {
    app.window.width < NARROW_SIDEBAR && !app.entries.is_empty()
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
fn search_field(query: &str) -> Element<'_, Message> {
    let input = text_input(tr("Suchen"), query)
        .id(search_id())
        .on_input(|q| sm(Msg::Query(q)))
        .padding(Padding { top: 9.0, bottom: 9.0, left: 37.0, right: 30.0 })
        .size(14)
        .style(theme::field);
    let mut layers = stack![widgets::on_escape(input, sm(Msg::ClearQuery)), container(ui::glyph(Glyph::Search, theme::p().muted, 17.0)).padding(Padding { left: 12.0, ..Padding::ZERO }).center_y(Length::Fill)].width(Length::Fixed(230.0));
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
    let bar = row![
        container(text(theme::cased(&trf("{} ausgewählt", &[&ids.len()]))).font(theme::meta_font()).size(13).color(theme::p().text)).padding(Padding { right: 8.0, ..Padding::ZERO }),
        ui::bar_btn(Glyph::Folder, tr("Verschieben"), act(Action::Move)),
        ui::bar_btn(Glyph::Tag, "Tags", act(Action::Tags)),
        ui::bar_btn(Glyph::Pin, if all_pinned { tr("Lösen") } else { tr("Anheften") }, act(Action::Pin)),
        ui::bar_btn(Glyph::Trash, if asked { tr("Wirklich?") } else { tr("Löschen") }, act(Action::Trash)),
        // The desktop's own: every notebook shown (or none).
        ui::bar_btn(Glyph::Check, if shown_all { tr("Keine") } else { tr("Alle") }, Some(sm(Msg::SelectAll))),
        divider,
        ui::bar_btn(Glyph::Close, tr("Fertig"), Some(sm(Msg::Select(false)))),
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
    let over = app.shelf.drag.as_ref().is_some_and(|d| d.over == Some(Drop::Folder(r.path.clone())));
    let count = if r.count == 1 { trf("{} Notizbuch", &[&r.count]) } else { trf("{} Notizbücher", &[&r.count]) };
    let chars = ((width - 70.0) / 8.0).max(4.0) as usize;
    let content = row![
        ui::glyph(Glyph::Folder, theme::p().text, 26.0),
        column![
            text(fit(&r.name, chars)).font(theme::SANS_MEDIUM).size(15).color(theme::p().text).wrapping(text::Wrapping::None),
            text(theme::cased(&count)).font(theme::meta_font()).size(12).color(theme::p().muted).wrapping(text::Wrapping::None),
        ],
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let b = button(container(content).center_y(Length::Fill)).padding([18, 16]).width(width).height(FOLDER_TILE_H).on_press(sm(Msg::Pick(Pick::Folder(r.path.clone())))).style(theme::card_ticked(over));
    container(drop_target(b, Some(Target::Folder(r.path.clone())), Drop::Folder(r.path.clone()), app.shelf.drag.is_some())).id(tile_id(&r.path)).into()
}

/// "Neuer Ordner" on the start, after the folders (NewFolderTile): a click makes it at once,
/// notebooks dropped on it go into the new folder.
pub fn new_folder_tile<'a>(app: &'a App, width: f32, parent: &str) -> Element<'a, Message> {
    let label = if parent.is_empty() { tr("Neuer Ordner") } else { tr("Neuer Unterordner") };
    let drop = Drop::NewFolder(parent.to_string());
    let over = app.shelf.drag.as_ref().is_some_and(|d| d.over.as_ref() == Some(&drop));
    let content = row![ui::glyph(Glyph::NewFolder, if over { theme::p().text } else { theme::p().muted }, 22.0), text(label).size(14).color(theme::p().muted)].spacing(12).align_y(Alignment::Center);
    let b = button(container(content).center_y(Length::Fill)).padding([18, 16]).width(width).height(FOLDER_TILE_H).on_press(sm(Msg::Act(Target::Folder(parent.to_string()), Action::NewFolder))).style(move |_, status| {
        let hovered = over || matches!(status, button::Status::Hovered | button::Status::Pressed);
        let border = if over { theme::p().accent } else { theme::p().border };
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
fn library_menu<'a>(app: &'a App, target: &Target) -> (Element<'a, Message>, f32) {
    let asked = |a: Action| app.shelf.asked.as_ref().is_some_and(|(t, b)| t == target && *b == a);
    let act = |a: Action| sm(Msg::Act(target.clone(), a));
    let cell = |a: Action, g: Glyph, label: &str, selected: bool, danger: bool| -> Element<'a, Message> { container(ui::icon_cell(g, label, selected, danger, Some(act(a)))).id(menu_id(a)).into() };
    let row = |a: Action, g: Glyph, label: &str| -> Element<'a, Message> { container(ui::item(g, label, None, act(a))).id(menu_id(a)).into() };
    let trash = |a: Action| cell(a, Glyph::Trash, if asked(a) { tr("Wirklich löschen?") } else { tr("Löschen") }, false, true);
    // About how tall: the card's padding, an icon row (two lines under an icon at most), a
    // line, the rows.
    let (icons, rows): (Vec<Element<'a, Message>>, Vec<Element<'a, Message>>) = match target {
        Target::Folder(f) if f.is_empty() => (vec![], vec![row(Action::NewFolder, Glyph::NewFolder, tr("Neuer Ordner"))]),
        Target::Folder(_) => (
            vec![
                cell(Action::Rename, Glyph::Pen, tr("Umbenennen"), false, false),
                cell(Action::NewFolder, Glyph::NewFolder, tr("Neuer Ordner"), false, false),
                cell(Action::Dissolve, Glyph::Folder, if asked(Action::Dissolve) { tr("Wirklich auflösen?") } else { tr("Auflösen") }, false, false),
                trash(Action::Trash),
            ],
            vec![row(Action::NewNotebook, Glyph::Plus, tr("Neues Notizbuch hier"))],
        ),
        Target::Tag(_) => (vec![cell(Action::Rename, Glyph::Pen, tr("Umbenennen"), false, false), trash(Action::Remove)], vec![]),
        Target::Notebooks(ids) => {
            let pinned = !ids.is_empty() && ids.iter().all(|id| app.entries.iter().any(|e| e.id == *id && e.pinned));
            let pin = cell(Action::Pin, Glyph::Pin, if pinned { tr("Lösen") } else { tr("Anheften") }, pinned, false);
            if ids.len() == 1 {
                (
                    vec![cell(Action::Rename, Glyph::Pen, tr("Umbenennen"), false, false), pin, cell(Action::Export, Glyph::Down, tr("Exportieren"), false, false), trash(Action::Trash)],
                    vec![row(Action::Move, Glyph::Folder, tr("Verschieben …")), row(Action::Tags, Glyph::Tag, tr("Tags …")), row(Action::Cover, Glyph::Picture, tr("Cover …"))],
                )
            } else {
                (vec![cell(Action::Move, Glyph::Folder, tr("Verschieben"), false, false), cell(Action::Tags, Glyph::Tag, "Tags", false, false), pin, trash(Action::Trash)], vec![])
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
    (container(ui::compact(items)).id(menu_card_id()).into(), height)
}

/// The library's menu card (tests find where it opened).
pub fn menu_card_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-library-menu")
}

/// A card over an invisible layer that closes it (`close`), `width` wide. At the pointer (a
/// right click): left of it near the right edge, above it near the bottom. Anchored (⋯): `at`
/// is its top right corner, as the tablet opens a card's menu, kept inside the window.
fn floating_card<'a>(at: Point, anchored: bool, width: f32, card: impl Fn() -> (Element<'a, Message>, f32) + 'a, close: Message) -> Element<'a, Message> {
    stack![
        widgets::dismiss(close),
        responsive(move |size| {
            let (sheet, h) = card();
            let (x, y) = if anchored {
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
        Some(m) => floating_card(m.at, m.anchored, ui::COMPACT_W, move || library_menu(app, &m.target), sm(Msg::CloseMenu)),
        None => Space::new().into(),
    };
    let ghost: Element<'a, Message> = match &s.drag {
        Some(d) => {
            let label = match d.ids.as_slice() {
                [one] => app.entries.iter().find(|e| e.id == *one).map(|e| fit(&e.title, 26)).unwrap_or_default(),
                many => trf("{} Notizbücher", &[&many.len()]),
            };
            let chip = container(row![ui::glyph(Glyph::Page, theme::p().text, 18.0), text(label).size(14).color(theme::p().text).wrapping(text::Wrapping::None)].spacing(10).align_y(Alignment::Center))
                .padding([10, 14])
                .style(ui::bar_style(14.0));
            pin(chip).x(d.at.x + 14.0).y(d.at.y + 10.0).into()
        }
        None => Space::new().into(),
    };
    stack![base, dialog, menu, ghost].into()
}

/// The library's own dialog (the rest are the app's, see `library::dialog`).
fn dialog_view<'a>(app: &'a App, d: &'a Dialog) -> Element<'a, Message> {
    match d {
        Dialog::Name { what, text } => name_dialog(app, what, text),
        Dialog::Folder { path, text } => folder_dialog(app, path, text),
        Dialog::Tag { tag, text } => tag_dialog(app, tag, text),
        Dialog::Move { ids, to, new_folder } => move_dialog(app, ids, to, new_folder.as_deref()),
        Dialog::Tags { ids, new_tag } => tags_dialog(app, ids, new_tag),
        Dialog::Cover { ids } => cover_dialog(app, ids),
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
        Naming::Notebook(_) => small_dialog(tr("Umbenennen"), 440.0, vec![field(tr("Ohne Titel"), value, Msg::Confirm).into(), foot(tr("Speichern"), !value.trim().is_empty())]),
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
    small_dialog(tr("Ordner umbenennen"), 440.0, vec![field("Name", value, Msg::Confirm).into(), container(foot(tr("Umbenennen"), ready)).id(menu_id(Action::Rename)).into()])
}

/// Renaming a tag (from its menu) on every notebook that has it.
fn tag_dialog<'a>(_app: &'a App, tag: &'a str, value: &'a str) -> Element<'a, Message> {
    let ready = !value.trim().is_empty() && value.trim() != tag;
    small_dialog(tr("Tag umbenennen"), 440.0, vec![field("Name", value, Msg::Confirm).into(), container(foot(tr("Umbenennen"), ready)).id(menu_id(Action::Rename)).into()])
}

/// Where notebooks go: a folder from the tree (or none), or a new one made right here.
fn move_dialog<'a>(app: &'a App, ids: &'a [String], to: &'a str, new_folder: Option<&'a str>) -> Element<'a, Message> {
    let rows = folder_rows(app.entries.iter().map(|e| e.folder.as_str()), app.shelf.empty.iter().map(String::as_str));
    let pick_row = |g: Glyph, label: String, path: String, depth: usize| {
        let on = path == to;
        let mut content = row![
            ui::glyph(g, if on { theme::p().text } else { theme::p().muted }, 18.0),
            text(fit(&label, 34)).font(if on { theme::SANS_MEDIUM } else { theme::SANS }).size(14).color(theme::p().text).wrapping(text::Wrapping::None).width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if on {
            content = content.push(ui::glyph(Glyph::Check, theme::p().accent, 16.0));
        }
        container(button(content).padding(Padding { top: 9.0, bottom: 9.0, left: 10.0 + depth as f32 * 16.0, right: 10.0 }).width(Length::Fill).on_press(sm(Msg::To(path.clone()))).style(side_style(on, false))).id(pick_id(&path))
    };
    let mut list = column![pick_row(Glyph::Page, tr("Ohne Ordner").into(), String::new(), 0)];
    for r in &rows {
        list = list.push(pick_row(Glyph::Folder, r.name.clone(), r.path.clone(), r.depth + 1));
    }
    let list = container(scrollable(list).style(theme::scroll_dark)).max_height(340.0);
    let typed = new_folder.unwrap_or("");
    let ready = !folder_path(typed).is_empty();
    let hint = if to.is_empty() { tr("Neuer Ordner").to_string() } else { trf("Neuer Ordner in „{}“", &[&name(to)]) };
    let new = row![container(field(&hint, typed, Msg::MakeFolder)).width(Length::Fill), ui::btn(tr("Anlegen"), Kind::Secondary).on_press_maybe(ready.then(|| sm(Msg::MakeFolder)))].spacing(8).align_y(Alignment::Center);
    let title = match ids {
        [one] => app.entries.iter().find(|e| e.id == *one).map(|e| trf("„{}“ verschieben", &[&fit(&e.title, 28)])).unwrap_or_default(),
        many => trf("{} Notizbücher verschieben", &[&many.len()]),
    };
    let go = buttons(vec![ui::btn(tr("Abbrechen"), Kind::Quiet).on_press(sm(Msg::CloseDialog)).into(), ui::btn(tr("Hierher"), Kind::Primary).on_press(sm(Msg::Confirm)).into()]);
    small_dialog(&title, 460.0, vec![list.into(), new.into(), go])
}

/// Tags for notebooks: the library's tags to switch on and off (for all of them), a new one to
/// add.
fn tags_dialog<'a>(app: &'a App, ids: &'a [String], new_tag: &'a str) -> Element<'a, Message> {
    let targets: Vec<&Entry> = app.entries.iter().filter(|e| ids.contains(&e.id)).collect();
    let mut chips = Vec::new();
    for (t, _) in all_tags(&app.entries) {
        let on = !targets.is_empty() && targets.iter().all(|e| has_tag(e, &t));
        let colour = tag_colour(&t);
        let mut content = row![dot(colour, 9.0), text(t.clone()).size(13).color(theme::p().text)].spacing(8).align_y(Alignment::Center);
        if on {
            content = content.push(text("✓").size(12).color(theme::p().text));
        }
        let chip = button(content).padding([7, 12]).on_press(sm(Msg::ToggleTag(t.clone()))).style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if on { Some(theme::p().surface_2) } else if hovered { Some(theme::alpha(theme::p().text, 0.06)) } else { None };
            button::Style { background: bg.map(Background::Color), text_color: theme::p().text, border: Border { color: if on { colour } else { theme::p().border }, width: 1.0, radius: 16.0.into() }, ..Default::default() }
        });
        chips.push(container(chip).id(tag_switch_id(&t)).into());
    }
    let mut body: Vec<Element<'a, Message>> = Vec::new();
    if chips.is_empty() {
        body.push(text(tr("Noch keine Tags. Einfach unten einen eintippen.")).size(13).color(theme::p().muted).into());
    } else {
        body.push(container(scrollable(iced::widget::Row::with_children(chips).spacing(8).wrap().vertical_spacing(8)).style(theme::scroll_dark)).max_height(300.0).into());
    }
    let ready = !new_tag.trim().is_empty();
    body.push(row![container(field(tr("Neuer Tag, z. B. Prüfung"), new_tag, Msg::AddTag)).width(Length::Fill), ui::btn(tr("Dazu"), Kind::Secondary).on_press_maybe(ready.then(|| sm(Msg::AddTag)))].spacing(8).align_y(Alignment::Center).into());
    body.push(buttons(vec![ui::btn(tr("Fertig"), Kind::Primary).on_press(sm(Msg::Confirm)).into()]));
    let title = match ids {
        [one] => app.entries.iter().find(|e| e.id == *one).map(|e| trf("Tags für „{}“", &[&fit(&e.title, 28)])).unwrap_or_default(),
        many => trf("Tags für {} Notizbücher", &[&many.len()]),
    };
    small_dialog(&title, 480.0, body)
}

/// The covers to choose from (the tablet's, in its order).
pub fn covers() -> [(&'static str, &'static str); 10] {
    [("page", tr("Erste Seite")), ("initial", tr("Initiale")), ("dots", trc("paper", "Punkte")), ("stripes", tr("Streifen")), ("black", tr("Schwarz")), ("red", tr("Rot")), ("blue", tr("Blau")), ("green", tr("Grün")), ("orange", tr("Orange")), ("purple", tr("Lila"))]
}

/// The covers as pictures to pick (CoverDialog): a click takes one.
fn cover_dialog<'a>(app: &'a App, ids: &'a [String]) -> Element<'a, Message> {
    let first = app.entries.iter().find(|e| ids.first() == Some(&e.id));
    let current = first.map(|e| if e.cover.is_empty() { "page" } else { e.cover.as_str() }).unwrap_or("page");
    let (title, id) = first.map(|e| (e.title.clone(), e.id.clone())).unwrap_or_default();
    let mut tiles = Vec::new();
    for (kind, label) in covers() {
        let on = current == kind;
        let picture = library::cover_art(app, &id, kind, &title, 64.0, 82.0, library::Site::Dialog);
        let framed = container(picture).padding(0).style(move |_| container::Style {
            border: Border { color: if on { theme::p().accent } else { Color::TRANSPARENT }, width: 2.0, radius: library::cover_radius().into() },
            ..Default::default()
        });
        let content = column![framed, text(label).size(11).color(if on { theme::p().text } else { theme::p().muted })].spacing(3).align_x(Alignment::Center);
        tiles.push(button(content).padding(2).on_press(sm(Msg::Cover(kind.to_string()))).style(quiet_style(10.0)).into());
    }
    small_dialog("Cover", 480.0, vec![iced::widget::Row::with_children(tiles).spacing(8).wrap().vertical_spacing(8).into()])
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
                self.shelf.menu = Some(Menu { target, at, anchored: false });
                self.shelf.asked = None;
            }
            Msg::MenuAt(target, at) => {
                self.shelf.menu = Some(Menu { target, at, anchored: true });
                self.shelf.asked = None;
            }
            Msg::CloseMenu => {
                self.shelf.menu = None;
                self.shelf.asked = None;
            }
            Msg::Act(target, action) => return self.act(target, action),
            Msg::Text(t) => match &mut self.shelf.dialog {
                Some(Dialog::Name { text, .. } | Dialog::Folder { text, .. } | Dialog::Tag { text, .. }) => *text = t,
                Some(Dialog::Move { new_folder, .. }) => *new_folder = Some(t),
                Some(Dialog::Tags { new_tag, .. }) => *new_tag = t,
                _ => {}
            },
            Msg::To(path) => {
                if let Some(Dialog::Move { to, .. }) = &mut self.shelf.dialog {
                    *to = path;
                }
            }
            Msg::NewFolder => {
                if let Some(Dialog::Move { new_folder, .. }) = &mut self.shelf.dialog {
                    *new_folder = Some(String::new());
                    return iced::widget::operation::focus(field_id());
                }
            }
            Msg::MakeFolder => {
                if let Some(Dialog::Move { to, new_folder, .. }) = &mut self.shelf.dialog
                    && let Some(n) = new_folder.as_deref()
                {
                    let path = join(to, &folder_name(n));
                    if path.is_empty() || path == *to {
                        return Task::none();
                    }
                    self.shelf.folded.remove(to.as_str());
                    self.shelf.empty.insert(path.clone());
                    self.shelf.made.insert(path.clone());
                    *to = path;
                    *new_folder = None;
                    self.keep_made();
                }
            }
            Msg::ToggleTag(tag) => {
                let Some(Dialog::Tags { ids, .. }) = &self.shelf.dialog else { return Task::none() };
                let ids = ids.clone();
                let all = ids.iter().all(|id| self.entries.iter().any(|e| e.id == *id && has_tag(e, &tag)));
                self.organize(&ids, |nb| {
                    let mut tags = nb.tags();
                    if all {
                        tags.retain(|t| t.to_lowercase() != tag.to_lowercase());
                    } else {
                        tags.push(tag.clone());
                    }
                    nb.set_tags(&tags)
                });
                self.tidy();
            }
            Msg::AddTag => self.add_tag(),
            Msg::Cover(kind) => {
                if let Some(Dialog::Cover { ids }) = self.shelf.dialog.take() {
                    self.organize(&ids, |nb| nb.set_cover(&kind));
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
                    }
                }
                Drag::Move(at) => {
                    if let Some(d) = &mut self.shelf.drag {
                        d.at = at;
                    }
                }
                Drag::End => match self.shelf.drag.take() {
                    // On "Neuer Ordner": made, and they go in.
                    Some(Dragging { ids, over: Some(Drop::NewFolder(parent)), .. }) => return self.make_folder(&parent, &ids),
                    Some(Dragging { ids, over: Some(to), .. }) => self.drop_on(&ids, to),
                    _ => {}
                },
            },
            Msg::Over(drop, on) => {
                if let Some(d) = &mut self.shelf.drag {
                    if on {
                        d.over = Some(drop);
                    } else if d.over.as_ref() == Some(&drop) {
                        d.over = None;
                    }
                }
            }
            Msg::NewIn(path) => {
                self.shelf.new_in = path;
                self.shelf.new_in_name = None;
                self.shelf.new_in_query.clear();
            }
            Msg::NewInAdd => {
                self.shelf.new_in_name = if self.shelf.new_in_name.is_some() { None } else { Some(String::new()) };
                if self.shelf.new_in_name.is_some() {
                    return iced::widget::operation::focus(new_in_id());
                }
            }
            Msg::NewInName(n) => self.shelf.new_in_name = Some(n),
            Msg::NewInQuery(q) => self.shelf.new_in_query = q,
            Msg::NewInMake => {
                let typed = self.shelf.new_in_name.as_deref().map(folder_name).unwrap_or_default();
                let path = join(&self.shelf.new_in, &typed);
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
            }
            Msg::NewDefault(on) => self.shelf.new_default = on,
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
            (Target::Notebooks(ids), Action::Move) if !ids.is_empty() => {
                // Where they are: the folder open, else the one they share.
                let to = match &self.shelf.pick {
                    Pick::Folder(f) => f.clone(),
                    _ => {
                        let folders: HashSet<String> = ids.iter().filter_map(|id| entry(self, id)).map(|e| e.folder).collect();
                        if folders.len() == 1 { folders.into_iter().next().unwrap_or_default() } else { String::new() }
                    }
                };
                self.shelf.dialog = Some(Dialog::Move { ids, to, new_folder: None });
            }
            (Target::Notebooks(ids), Action::Tags) if !ids.is_empty() => {
                self.shelf.dialog = Some(Dialog::Tags { ids, new_tag: String::new() });
                return iced::widget::operation::focus(field_id());
            }
            (Target::Notebooks(ids), Action::Pin) => {
                let pin = !ids.iter().all(|id| entry(self, id).is_some_and(|e| e.pinned));
                self.organize(&ids, |nb| nb.set_pinned(pin));
                self.tidy();
            }
            (Target::Notebooks(ids), Action::Cover) if !ids.is_empty() => self.shelf.dialog = Some(Dialog::Cover { ids }),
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
            Some(Dialog::Move { ids, to, new_folder }) => {
                // A name typed but not taken yet still counts.
                let to = match new_folder.as_deref().map(|n| join(&to, &folder_name(n))) {
                    Some(made) if !made.is_empty() && made != to => made,
                    _ => to,
                };
                self.shelf.dialog = None;
                self.move_to(&ids, &to);
                if self.shelf.selected.is_some() {
                    self.shelf.selected = None;
                }
            }
            Some(Dialog::Tags { .. }) => {
                self.add_tag();
                self.shelf.dialog = None;
            }
            Some(Dialog::Cover { .. }) | None => self.shelf.dialog = None,
        }
        Task::none()
    }

    /// The tag typed in the tags dialog, for every notebook in it.
    fn add_tag(&mut self) {
        let Some(Dialog::Tags { ids, new_tag }) = &mut self.shelf.dialog else { return };
        let tag = std::mem::take(new_tag).trim().to_string();
        if tag.is_empty() {
            return;
        }
        let ids = ids.clone();
        self.organize(&ids, |nb| {
            let mut tags = nb.tags();
            tags.push(tag.clone());
            nb.set_tags(&tags)
        });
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
        let before = self.folders_now();
        let moved = self.organize(&ids, |nb| nb.set_folder(&to));
        self.keep_emptied(before);
        self.keep_made();
        if moved > 0 {
            let one = moved == 1;
            self.say(match (to.is_empty(), one) {
                (true, true) => trf("{} liegt jetzt ganz oben", &[&what]),
                (true, false) => trf("{} liegen jetzt ganz oben", &[&what]),
                (false, true) => trf("{} liegt jetzt in {}", &[&what, &to]),
                (false, false) => trf("{} liegen jetzt in {}", &[&what, &to]),
            });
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
            Drop::Folder(f) => self.move_to(ids, &f),
            Drop::Top => self.move_to(ids, ""),
            Drop::NewFolder(p) => {
                let _ = self.make_folder(&p, ids);
            }
            Drop::Pin => {
                let ids: Vec<String> = ids.iter().filter(|id| self.entries.iter().any(|e| e.id == **id && !e.pinned)).cloned().collect();
                let n = self.organize(&ids, |nb| nb.set_pinned(true));
                if n > 0 {
                    let what = about(self, &ids);
                    self.say(trf("{} angeheftet", &[&what]));
                }
            }
            Drop::Tag(t) => {
                let ids: Vec<String> = ids.iter().filter(|id| self.entries.iter().any(|e| e.id == **id && !has_tag(e, &t))).cloned().collect();
                let n = self.organize(&ids, |nb| {
                    let mut tags = nb.tags();
                    tags.push(t.clone());
                    nb.set_tags(&tags)
                });
                if n > 0 {
                    let what = about(self, &ids);
                    self.say(trf("{}: Tag „{}“", &[&what, &t]));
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
