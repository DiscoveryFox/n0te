//! The application: the library (notebooks by folder, import of `.n0te` bundles) and an open
//! notebook (outline sidebar, page canvas, top and status bar).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use iced::keyboard::{self, Key, key::Named};
use iced::widget::{Space, button, column, container, mouse_area, pin, row, scrollable, stack, text, text_editor};
use iced::{Alignment, Element, Length, Padding, Point, Subscription, Task, Theme};

use n0te_core::format;
use n0te_core::layout as nl;
use n0te_core::notebook::{Background, Notebook, OutlineRow, SheetSpec};
use n0te_core::sheet::{Heading, Sheet};
use n0te_core::store::Library;

use crate::gestures::Gesture;
use crate::pages::{self, Camera, Pages, SheetContent};
use crate::pdf::{self, Pdf};
use crate::live::{self, LiveEvent};
use crate::palette::{self, Command};
use crate::search::{self, Search};
use crate::settings::Settings;
use crate::split::{self, PaneKey, Split};
use crate::i18n::{tr, trf};
use crate::{library, sidebar, theme};

/// A notebook in the library list.
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub folder: String,
    pub sheets: usize,
    pub cover: String,
    /// When the notebook last changed on disk.
    pub modified: Option<std::time::SystemTime>,
    pub tags: Vec<String>,
    /// Shown first in the library.
    pub pinned: bool,
}

/// A `.n0te` file waiting in Downloads (sent from the tablet through n0bridge).
#[derive(Debug, Clone)]
pub struct Bundle {
    pub path: PathBuf,
    pub modified: SystemTime,
}

/// A sheet whose file is bigger is read in the background even when it shows (see
/// [`crate::pages::Pages::set_big`]); smaller ones read in a few milliseconds.
const BIG_SHEET_BYTES: u64 = 512 * 1024;

/// The sync service's answers of the background poll ([`Message::Polled`]).
#[derive(Debug, Clone)]
pub struct Polled {
    /// None: the service didn't say.
    pub devices: Option<Vec<live::Device>>,
    pub guests: Vec<live::Guest>,
    /// Every notebook joined, also revoked ones ([`App::shared_with_me`]).
    pub joined: Vec<live::SharedNb>,
    pub waiting: Vec<live::Guest>,
    /// [`App::guests_gen`] when the poll started: older than a fresh look since, it is dropped.
    pub generation: u64,
    /// Per notebook how far it got to the other devices (asked only while the library shows).
    pub marks: Option<HashMap<String, live::SyncMark>>,
    /// Whom this device leads in the notebooks on screen ([`App::leading`]).
    pub leading: HashMap<String, (bool, Vec<String>)>,
}

/// Whom this device leads in each of `notebooks` that has guests (asks the service).
fn leading_in(notebooks: &[String], guests: &[live::Guest]) -> HashMap<String, (bool, Vec<String>)> {
    notebooks.iter().filter(|nb| guests.iter().any(|g| &g.notebook == *nb)).filter_map(|nb| Some((nb.clone(), live::leading(nb)?))).collect()
}

#[derive(Debug, Clone)]
pub enum Message {
    Open(String),
    Back,
    Refresh,
    Camera(Camera),
    Fold(String),
    Jump(String),
    Zoom(f32),
    ToggleSidebar,
    Key(keyboard::Event),
    ShowImports(bool),
    Import(PathBuf),
    SendToTablet,
    Sent(Result<String, String>),
    StartCreate,
    NewPaper(Background),
    NewSpacing(f32),
    /// Page size (pt) for the notebook being created (also remembered for the next).
    NewSize(f32, f32),
    NewTitle(String),
    Create,
    CancelCreate,
    DismissStatus,
    /// A PDF tile arrived (redraw).
    TileReady,
    /// n0te Tablet: a page kept open was stored (in the background).
    Saved(crate::saver::Saved),
    /// A LaTeX formula finished rendering (redraw).
    FormulaReady,
    /// Show the other device's view as a red frame.
    RemoteFrame(bool),
    /// The laser pointer's look (laser_ui.rs).
    Laser(crate::laser_ui::Msg),
    /// 1.0 (pkg M): the guests and invite menus, the join dialog (guests.rs).
    Guests(crate::guests::Msg),
    /// 1.0 (pkg M): the hold menu and its settings (hold.rs).
    Hold(crate::hold::Msg),
    /// The web page beside the notebook (web/pane.rs).
    Web(crate::web::pane::Msg),
    /// Live web pages as pages of the notebook (webpages.rs).
    WebPage(crate::webpages::Msg),
    /// A page the owner shares, beside the notebook (shared_page.rs).
    Shared(crate::shared_page::Msg),
    FileDropped(PathBuf),
    /// The iPad: a link or file opened with n0te, the pencil's double tap, the keyboard.
    Ios(crate::ios::Event),
    /// The iPad: pick PDFs / notebooks in Files.
    PickFiles,
    /// A step of the scripted tour (`N0TE_TOUR=1`, see tour.rs).
    Tour(usize),
    /// The window opened or changed size.
    WindowSize(iced::Size),
    ShowPdfImport(bool),
    ImportPdf(PathBuf),
    /// "PDF einfügen": where the pages go, a file picked, the PDFs' pictures (pdf_pick.rs).
    PdfPick(crate::pdf_pick::Msg),
    /// "Auf … daneben öffnen": an own device (its id) shows this page (sheet) beside its notebook.
    OpenBesideOn(String, String),
    /// "Wohin?": the dialog for PDFs (and notebooks) that came in (importer.rs).
    Incoming(crate::importer::Msg),
    /// "In Seiten umwandeln …": a board becomes pages (board_pages.rs).
    BoardPages(crate::board_pages::Msg),
    /// Slide mode of the active pane (slides.rs).
    Slides(crate::slides::Msg),
    /// The library's search in the content (libsearch.rs).
    LibSearch(crate::libsearch::Msg),
    /// What the background reader read on pages of the notebooks on screen (indexer.rs).
    IndexRead(Vec<crate::indexer::Read>),
    ShowExport(bool),
    ExportMode(ExportWhat),
    /// 1.0: "Seiten teilen" as a map (share_map.rs).
    ShareMap(crate::share_map::Msg),
    /// PDF export: side pages at the end (else right after their page); remembered.
    ExportSidesAtEnd(bool),
    Export(ExportWhat),
    /// The PDF export (written in the background) is done: where and how many pages, or why not.
    Exported(Result<(PathBuf, usize), String>),
    /// A notebook as a `.n0te` file (n0te's own: everything in it, to import elsewhere) into
    /// the export folder; then where it went.
    ExportBundle(String),
    ExportedBundle(Result<PathBuf, String>),
    OpenPath(PathBuf),
    /// Text boxes: new at (sheet, x, y), edit (sheet, box), typing, move/resize drags, size,
    /// delete, done; a click on the canvas ends editing; the tick saves after a pause.
    NewText(String, f32, f32),
    EditText(String, String),
    EditAction(text_editor::Action),
    /// Text pages: open (sheet, docked as the notes column), close, block editor messages,
    /// a new text page after the current one, the notes column on/off.
    OpenTextPage(String, bool),
    CloseTextPage,
    Blocks(crate::blocks::Msg),
    NewTextPage,
    ToggleNotes,
    /// Sync service events; live session (M4); pairing; sharing with guests.
    Live(LiveEvent),
    StartLive,
    /// pkg G: own devices working together (together.rs).
    Together(crate::together::Msg),
    /// pkg F2: friends (friends/).
    Friends(crate::friends::Msg),
    StopLive,
    FollowThem(bool),
    TheyFollow(bool),
    PairStart,
    /// The pair code typed or pasted (from another device's "koppeln"), and using it.
    PairEnter(String),
    PairAccept,
    /// The service's answer to a pair code (it pairs over the network: off the UI thread).
    PairAccepted(Result<String, String>),
    /// "Mit der Kamera scannen" (pair code or invite): the camera panel.
    Scan(crate::webcam::Msg),
    PairToTablet,
    PairSent(Result<String, String>),
    ShowShare(bool),
    /// An invite's rights: read (false) or read-write (true).
    SetRole(String, bool),
    GuestFrames(bool),
    ShareView(bool),
    /// Bring one guest (or all: None) to where this laptop looks.
    Summon(Option<String>),
    /// Look where a device looks (last view it showed).
    JumpTo(String),
    /// As a guest: follow the owner's view on / off (off also stops following a guest).
    FollowHost(bool),
    /// Owner: follow a guest's view (its device id) on / off.
    FollowGuest(String, bool),
    /// Owner: one guest (or all, also later ones: None) follows this view and can't stop it, or
    /// is let go.
    Lead(Option<String>, bool),
    /// Open / close an invite's settings in the share panel.
    ToggleInvite(String),
    /// Waiting guest: let in (true) or turn away.
    Admit(String, bool),
    /// First click asks, the second removes the guest device.
    RemoveGuest(String),
    AllowAgain(String, String),
    /// Invite valid for N more days (0 = no expiry).
    SetExpiry(String, u64),
    /// Approval, single use.
    SetInviteOptions(String, bool, bool),
    /// PIN on (a new random one) / off.
    SetPin(String, bool),
    JoinPin(String),
    /// The service answered a join (link, its output or why not).
    Joined(String, Result<String, String>),
    /// After joining: the notebook arrived (or not, after the wait).
    JoinReady(String, bool),
    /// Version history of the open notebook: (unix time, label) per checkpoint.
    ShowHistory(bool),
    /// pkg2 Q: the notebook's "Quellen" (where things from the web came from).
    Quellen(crate::web::fromweb::Quellen),
    Restore(u64),
    Invite(bool, u64),
    /// The next invite: for one person (true) or for everyone with the link.
    InvitePerson(bool),
    /// "Geteilt mit mir": a taken back notebook out of the list (the copy here stays).
    LeaveShared(String),
    Revoke(String),
    CopyText(String),
    StartJoin,
    CancelJoin,
    JoinLink(String),
    Join,
    /// Command palette, help, settings.
    OpenPalette,
    /// A click beside the palette.
    ClosePalette,
    PaletteQuery(String),
    PaletteMove(i32),
    PaletteRun(Option<usize>),
    ShowHelp(bool),
    ShowSettings(bool),
    /// The person's name (me.rs).
    Me(crate::me::Msg),
    /// The settings screen: its sections, the AI dialog, paper for new notebooks (settings_ui.rs).
    SettingsUi(crate::settings_ui::Msg),
    /// "Leiste anpassen" (bar_editor.rs).
    Bar(crate::bar_editor::Msg),
    /// The bar's buttons, timer and gestures (bar.rs).
    BarUse(crate::bar::Msg),
    /// SETTINGS › Cloud & Backup and the test mode.
    Cloud(crate::cloud_ui::Msg),
    /// Test mode: time for a picture of the window.
    DiagTick,
    /// Test mode: the picture.
    DiagShot(iced::window::Screenshot),
    SetTheme(&'static str),
    /// Designs: copy the AI instructions, read the clipboard, a design's text was read (from
    /// the clipboard or a dropped file), save the read one (and switch to it), drop it, copy an
    /// imported design out, delete one (ask first), decorations on/off and moving or still.
    DesignPrompt,
    /// 1.0 (pkg W): the Werkstatt, and "which design shows" asked again.
    Workshop(crate::workshop::Msg),
    DesignPick,
    /// A folder's own design ("" = as everywhere).
    FolderDesign(String, String),
    /// The own picture behind the design in use: chosen, put away.
    BackdropPick,
    BackdropPicked(Vec<PathBuf>),
    BackdropRemove,
    DesignPaste,
    DesignText(Option<String>),
    DesignSave(bool),
    DesignDiscard,
    DesignCopy(String),
    /// A design's file handed out: saved to the export folder ("Öffnen" shows it; the iPad's
    /// share sheet).
    DesignShare(String),
    DesignDelete(Option<String>),
    DesignDeleteConfirmed(String),
    DecorShow(bool),
    DecorMotion(bool),
    /// The last crash's report: copy it, report it on GitHub, or put it away.
    CrashCopy,
    CrashReport,
    CrashDismiss,
    SetRowGap(f32),
    FormulaCenter(bool),
    PdfChapters(bool),
    /// An invite link a second start handed over: the join dialog, the window to the front.
    HandedOver(String),
    /// Links in PDFs open beside (the split's other pane) or here.
    LinksBeside(bool),
    /// "Mehr als zwei Bereiche" in the split (split.rs).
    ManyPanes(bool),
    /// A link in a PDF page was clicked.
    OpenLink(crate::pages::LinkHit),
    /// Back to where the view was before following a link (Alt+←).
    LinkBack,
    SetSideGap(f32),
    MoveText(iced::Vector),
    ResizeText(iced::Vector),
    PlaceText,
    TextSize(f32),
    DeleteText,
    DoneText,
    Tick,
    /// While text boxes wait for the zoom to rest (see [`Open::zoomed_at`]).
    TextSettle,
    /// The page panel (paper and format of the page in view): open/close, paper, size, both for
    /// every page; turn the page in view (portrait ↔ landscape).
    ShowPage(bool),
    PagePaper(Background),
    PageSize(f32, f32),
    PageToAll,
    /// Pages turned by quarter turns with what is on them (empty: the page in view), −1 back.
    TurnPages(Vec<String>, i32),
    RotatePage,
    /// The warning before content would be cut off: change anyway (true) or leave it.
    ConfirmSize(bool),
    /// A size of its own, typed in mm: the fields open/closed, width, height.
    CustomSize(bool),
    SizeWidth(String),
    SizeHeight(String),
    /// Touchpad gestures (Wayland): the window to listen on, its display, a gesture, the frame
    /// clock (while the page glides or a found spot fades), gliding on/off.
    WindowOpened(iced::window::Id),
    /// The window's close button (or Windows asking the app to end, e.g. the updater): what is
    /// typed and not stored yet goes to disk first, then the app ends.
    CloseRequested(iced::window::Id),
    /// n0te Tablet: a pen event (window coordinates), a tool bar action, the pen backend started.
    Pen(crate::tablet::pen::PenEvent),
    Tablet(crate::tablet::Msg),
    /// The formula reader (download, reading handwriting into LaTeX).
    Formula(crate::formula_ui::Msg),
    /// The editor's bar, chips, menus and dialogs (editor.rs).
    Chrome(crate::editor::Msg),
    PenAttached(bool),
    /// The part of the one-second tick both programs share.
    TickRest,
    /// What the sync service said when asked in the background (every 10 s): devices, and with
    /// a connection guests, notebooks joined, guests waiting.
    Polled(Box<Polled>),
    /// Updates: look now, what a look found, install the ready one and start again.
    CheckUpdate,
    UpdateStatus(crate::updater::Status),
    UpdateNow,
    AutoUpdate(bool),
    WaylandDisplay(Option<usize>),
    Gesture(Gesture),
    Glide(Instant),
    /// A finger or mouse drag let go in motion in a pane: the pages glide on (px/s, the way
    /// the view moves).
    Fling(f32, f32),
    Momentum(bool),
    /// "auto", "de" or "en".
    Language(String),
    /// Search in the outline's field: typed; the pause after a key is over (the key's number);
    /// the results (search number, query, pages; None: a newer search took over); Enter (show
    /// the first hit); empty the field; Ctrl+F.
    SearchQuery(String),
    SearchDue(u64),
    Found(u64, String, Option<Vec<search::PageHits>>),
    SearchSubmit,
    SearchClear,
    FocusSearch,
    /// Show a spot of a sheet (sheet points) and light it up: a search hit, a heading.
    Reveal(String, [f32; 4]),
    /// Headings read in the background: the notebook, each sheet's headings.
    Headings(String, Vec<(String, Vec<Heading>)>),
    /// Coordinate systems: a click on one (sheet, plot) opens its dialog; a new one on the page
    /// in view; the dialog's fields and buttons.
    EditPlot(String, String),
    InsertPlot,
    Plot(crate::plots::Msg),
    /// The library's sidebar, search, menus, dialogs, selection and drag and drop.
    Shelf(crate::shelf::Msg),
    /// The outline: list or pictures, marked pages, the page menu, new pages and groups.
    Outline(sidebar::Msg),
    /// Two notebooks side by side: a message for one pane (from its view, or from a task it
    /// started); a press or a scroll in a pane makes it the active one; the split's controls.
    Pane(PaneKey, Box<Message>),
    Activate(PaneKey),
    Split(split::Msg),
    /// The touch keyboard: a press on the window by a finger or the pen (true) or the mouse; a
    /// lift, Enter, Escape or Tab (after a short pause a look whether a text field has the
    /// focus); that look; what it found (see [`crate::tablet::keyboard`]).
    Pressed(bool),
    Lifted(bool),
    FocusLook,
    FieldFocused(bool),
    /// Pictures onto pages: the dialog, files, the clipboard (images.rs).
    Picture(crate::images::Msg),
    /// pkg2 D: "Video herunterladen", its tools and settings (ytdlp/).
    VideoDl(crate::ytdlp::Msg),
    // pkg2 V
    /// Video notes: the player, chips, stills, the panel (video/).
    Video(crate::video::Msg),
}

/// The text box being edited: its sheet stays open while typing. Only in the active pane (the
/// keyboard goes with it).
pub struct Editing {
    pub pane: PaneKey,
    pub notebook: String,
    pub sheet_id: String,
    pub box_id: String,
    pub sheet: Sheet,
    pub content: text_editor::Content,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub dirty: bool,
    pub last_change: Instant,
}

/// A live session with another own device.
#[derive(Debug, Clone)]
pub struct LiveSession {
    pub device: String,
    pub name: String,
    /// This view follows the other device's view.
    pub follow_them: bool,
    /// The other device follows this view.
    pub they_follow: bool,
}

/// A text page being edited (full page, or docked next to the slide as notes).
pub struct TextPage {
    pub sheet_id: String,
    /// The main page the notes belong to (docked only).
    pub main_node: Option<String>,
    pub sheet: Sheet,
    pub doc: crate::blocks::Doc,
    pub docked: bool,
    pub saved: String,
    pub dirty: bool,
    pub last_change: Instant,
}

pub fn editor_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-text-box")
}

/// A page size change held back because content would stick out: the sheets (nodes), the new
/// size, what sticks out ("3 Striche und 1 Bild", how many objects, on how many pages), and the
/// line to show once it's done.
#[derive(Debug, Clone, PartialEq)]
pub struct SizeWarning {
    pub nodes: Vec<String>,
    pub w: f32,
    pub h: f32,
    pub what: String,
    pub count: usize,
    pub pages: usize,
    pub done: Option<String>,
}

/// What to export as PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportWhat {
    All,
    Current,
    Picked,
}

/// A notebook on screen: alone, or one of two side by side (a pane, see [`split`]). Two panes
/// showing the same notebook share its document (`nb`): an edit in one shows in the other at
/// once, and the notebook's undo is one. The view of it is the pane's own.
pub struct Open {
    /// Names this pane while it is open.
    pub key: PaneKey,
    pub id: String,
    pub nb: Rc<Notebook>,
    pub rows: Vec<OutlineRow>,
    /// The pages marked to find again (main and side pages, outline order).
    pub marked: Vec<String>,
    pub pages: Pages,
    pub camera: Camera,
    /// The outline column shows.
    pub sidebar: bool,
    /// The outline's search field and what it found in this notebook.
    pub search: Search,
    /// The outline's own state: only the marked pages, its page menu, renaming.
    pub outline: sidebar::Outline,
    /// The text page being edited here (full page, or docked as the notes column).
    pub text_page: Option<TextPage>,
    /// A page to show once the view knows its size (opened beside at a page).
    pub start: Option<String>,
    /// Slide mode in this pane (slides.rs).
    pub slides: Option<crate::slides::Slides>,
    /// When its zoom last changed: while zooming, the text boxes take sizes of a few steps only
    /// (see [`text_zoom`]), laid out exactly once the zoom has rested for [`TEXT_SETTLE`].
    pub zoomed_at: Option<Instant>,
    /// The zoom stays as it is (the zoom chip): the wheel with Ctrl and two fingers only move
    /// the pages. Each pane its own, like the tablet's.
    pub zoom_lock: bool,
    /// Folded away by a side panel there was no room beside (editor.rs `make_room`): it comes
    /// back with the room.
    pub folded: bool,
    /// The zoom before a side panel made the page smaller, and the one it made: as it was again
    /// when the panel goes, unless someone zoomed meanwhile.
    pub squeezed: Option<(f32, f32)>,
}

/// How long the zoom rests before the text boxes are laid out at its exact size again.
const TEXT_SETTLE: std::time::Duration = std::time::Duration::from_millis(160);

/// The zoom text boxes are drawn at while zooming: `zoom` to the nearest of 16 steps per
/// doubling (at most 2.2 % off). Every new size shapes and rasterises all their text anew: a
/// page of typed notes took a whole frame for each step of a zoom on a slow machine; this way
/// most steps keep the sizes the last one had.
pub fn text_zoom(zoom: f32) -> f32 {
    if zoom <= 0.0 {
        return zoom;
    }
    2f32.powf((zoom.log2() * 16.0).round() / 16.0)
}

pub enum Screen {
    Library,
    Notebook(Box<Split>),
}

/// Headings to read (again) in one notebook: every sheet's, these sheets', and the ones not
/// read yet.
#[derive(Debug, Default)]
struct Due {
    all: bool,
    sheets: HashSet<String>,
    check: bool,
}

impl Due {
    fn is_empty(&self) -> bool {
        !self.all && !self.check && self.sheets.is_empty()
    }
}

pub struct App {
    pub lib: Rc<Library>,
    pub root: PathBuf,
    /// PDF rendering (None if pdfium is missing).
    pub pdf: Option<Arc<Pdf>>,
    pub show_pdf_import: bool,
    pub pdfs: Vec<(PathBuf, SystemTime)>,
    /// "PDF einfügen": where the pages go, the PDFs' first pages (pdf_pick.rs).
    pub pdf_pick: crate::pdf_pick::State,
    /// "Wohin?": files that came in, asking where they go (importer.rs).
    pub incoming: Option<crate::importer::Incoming>,
    /// "In Seiten umwandeln …" open for a board (board_pages.rs).
    pub board_pages: Option<crate::board_pages::Dialog>,
    /// Live web pages: their dialog and bar menu (webpages.rs).
    pub webpages: crate::webpages::Ui,
    /// The library's search in the content (libsearch.rs).
    pub lib_search: crate::libsearch::State,
    /// Reads every page of the notebooks on screen for the search (indexer.rs).
    pub indexer: crate::indexer::Indexer,
    /// Export panel open, with the main sheets picked for "Auswahl".
    pub export: Option<HashSet<String>>,
    /// The scope chosen in the export dialog.
    pub export_mode: ExportWhat,
    /// 1.0: "Seiten teilen" as a map, open (share_map.rs).
    pub share_map: Option<Box<crate::share_map::Picker>>,
    pub last_export: Option<PathBuf>,
    /// A PDF export is being written (in the background).
    pub exporting: bool,
    /// Where exported PDFs go (~/Downloads).
    pub export_dir: PathBuf,
    pub editing: Option<Editing>,
    pub settings: Settings,
    /// Only the real app writes the settings file (tests don't touch ~/.config).
    pub persist_settings: bool,
    /// Where the browser from "+" and a new tab start (core `webshare::START`; tests: a page of
    /// their own, never the internet).
    pub web_start: String,
    /// Command palette: query and selected row.
    pub palette: Option<(String, usize)>,
    pub show_help: bool,
    pub show_settings: bool,
    /// The settings screen's open section and dialog (settings_ui.rs).
    pub settings_page: crate::settings_ui::Page,
    /// "Leiste anpassen" over the notebook, an item being dragged in it (bar_editor.rs).
    pub bar_edit: crate::bar_editor::State,
    /// The bar in use: its timer, a folded or yielding bar, an open Fach (bar.rs).
    pub bar: crate::bar::State,
    /// A design file read for import, waiting for "apply" / "save" (or its errors).
    pub design_read: Option<DesignRead>,
    /// An imported design about to be deleted (asks first).
    pub design_deleting: Option<String>,
    /// Where imported designs are stored (the config folder; a temporary one in tests).
    pub designs_dir: PathBuf,
    /// The Werkstatt while it is open (workshop.rs).
    pub workshop: Option<crate::workshop::State>,
    /// What the shown design was last decided from (looks::follow).
    pub design_key: String,
    /// The report of a crash since the last start (crash.rs), until it is copied or put away.
    pub crash: Option<String>,
    /// The sync service connection (None: not running).
    pub sync: Option<Arc<live::Session>>,
    /// SETTINGS › Cloud & Backup (and the test mode's state).
    pub cloud: crate::cloud_ui::State,
    /// The person's name and its question (me.rs).
    pub me: crate::me::State,
    /// The window, for test mode's pictures.
    pub diag_window: Option<iced::window::Id>,
    pub devices: Vec<live::Device>,
    /// The service has told the paired devices (before that nothing says "none paired").
    pub devices_known: bool,
    devices_at: Option<Instant>,
    /// Per notebook how far it got to the other devices and the cloud (the library's marks).
    pub sync_marks: HashMap<String, live::SyncMark>,
    pub live_session: Option<LiveSession>,
    /// pkg G: own devices working together (together.rs).
    pub together: crate::together::Together,
    /// pkg F2: friends (friends/).
    pub friends: crate::friends::Friends,
    /// Where the view was before following links in PDFs (Alt+← goes back), newest last.
    pub link_back: Vec<(PaneKey, Camera)>,
    /// Guests in our notebooks right now, and notebooks we joined as a guest.
    pub guests: Vec<live::Guest>,
    pub joined: Vec<live::Joined>,
    /// New guests waiting to be let in (our invites with approval).
    pub waiting: Vec<live::Guest>,
    /// The guest whose "Entfernen" was clicked once (second click removes).
    pub removing: Option<String>,
    /// Joining an invite with a PIN: what's typed so far (Some: the field shows).
    pub join_pin: Option<String>,
    /// Following another device's view (its id): as a guest the owner's, as owner a guest's.
    pub follow_host: Option<String>,
    /// Owner: whom this device leads per notebook (all guests, guests one by one).
    pub leading: HashMap<String, (bool, Vec<String>)>,
    /// As a guest: notebooks whose owner leads this view (→ its device id). Moving by hand
    /// doesn't end it: the view goes back.
    pub led: HashMap<String, String>,
    /// Led and moved by hand: when (it goes back on lifting, or after a moment).
    led_moved: Option<Instant>,
    /// Summoned into a notebook that wasn't open: it was opened; this is where to go (notebook,
    /// sheet, view, who) once its view knows its size.
    pub pending_summon: Option<(String, String, [f32; 4], String)>,
    /// Since when [`App::pending_summon`] waits (it is tried each second for a while).
    pending_summon_at: Option<Instant>,
    /// Every notebook joined as a guest, also revoked ones (the library's "Geteilt mit mir").
    pub shared_with_me: Vec<live::SharedNb>,
    /// Counts up with every fresh look at the guests: a poll started before can't put an older
    /// list back (a guest then showed only 10 s later, or vanished again).
    guests_gen: u64,
    /// The notebooks on screen as last told to the sync service (None: tell again). As a guest,
    /// having a joined notebook open is being "in" it.
    open_told: Option<Vec<String>>,
    /// When the sync session last said anything, and whether it beats (0.49 services do).
    live_at: Instant,
    live_beats: bool,
    /// Joined notebooks on screen whose owner went: "wieder verbunden" (and a fresh read) when
    /// it is back.
    pub host_lost: std::collections::HashSet<String>,
    /// Joined but not here yet: opened once it arrives.
    pub join_open: Option<String>,
    /// Joining: what happens meanwhile ("Verbinde …", "Warte, bis … dich hereinlässt"), shown in
    /// the library until it is done (a toast was gone long before the owner decided).
    pub join_busy: Option<String>,
    /// The next invite is for one person (else for everyone with the link).
    pub invite_person: bool,
    /// Following another view: the pane, where it goes, the last frame (it eases there).
    pub follow_anim: Option<(PaneKey, Camera, Instant)>,
    /// Last view each device showed: (sheet, viewport in sheet points) — jump there.
    pub last_views: std::collections::HashMap<String, (String, [f32; 4])>,
    /// How others' laser pointers look, by who points (as they told us).
    pub laser_looks: HashMap<String, n0te_core::laser::Pointer>,
    /// Pages owners share with this guest: heard of, the one shown beside (shared_page.rs).
    pub shared: crate::shared_page::State,
    /// The invite whose settings are open in the share panel.
    pub invite_open: Option<String>,
    /// When where this laptop looks was last sent, per notebook.
    presence_at: HashMap<String, Instant>,
    pub pair_code: Option<String>,
    /// A pair code from another device, being typed / pasted.
    pub pair_enter: String,
    /// Share panel open, with the invites of the open notebook.
    pub share: Option<Vec<live::Invite>>,
    /// The newest invite link as a QR code (the view borrows it).
    pub share_qr: Option<iced::widget::qr_code::Data>,
    /// The pairing code as a QR code (the tablet scans it; no n0bridge needed).
    pub pair_qr: Option<iced::widget::qr_code::Data>,
    pub joining: Option<String>,
    /// The camera panel scanning a pair code or invite (its camera runs while it is open).
    pub scan: Option<crate::webcam::Scanner>,
    /// History panel open: checkpoints (unix time, "date  size").
    pub history: Option<Vec<(u64, String)>>,
    /// pkg2 Q: the "Quellen" dialog, with the notebook's sources.
    pub quellen: Option<Vec<n0te_core::websource::Cited>>,
    /// Change stamps of the notebooks on screen (saves by other processes on this machine).
    stamps: HashMap<String, u64>,
    /// Without a service connection (tests): don't try to connect.
    pub offline: bool,
    pub entries: Vec<Entry>,
    /// The window's size (logical px), as last reported: narrow windows (an iPad upright) lay
    /// some bars out in two rows.
    pub window: iced::Size,
    /// What the edges of the window take away elsewhere than on the iPad (none; the tests' keyboard).
    pub edges: Padding,
    /// What the library list read of each notebook, with the notebook's change stamp and the
    /// time of its folder then: read again only once one of them changed (a sync change on the
    /// library screen read every notebook of the library again).
    entry_cache: HashMap<String, (u64, Option<SystemTime>, Entry)>,
    pub bundles: Vec<Bundle>,
    pub screen: Screen,
    pub status: Option<String>,
    /// The formula reader: its download, a reading and its result.
    pub formula: crate::formula_ui::State,
    /// When [`App::status`] was said: it goes by itself after [`flash_ms`].
    pub status_at: Option<std::time::Instant>,
    /// The keyboard's modifiers now (Strg/Shift + click picks pages in the outline).
    pub mods: keyboard::Modifiers,
    pub creating: Option<String>,
    /// Paper and spacing (pt) of the notebook being created; its size is in the settings.
    pub new_paper: Background,
    pub new_spacing: f32,
    /// Page panel open.
    pub page_panel: bool,
    /// A size of its own being typed (mm): Some while those fields are open.
    pub size_text: Option<(String, String)>,
    /// Touchpad: a pinch under way (its pane, the zoom at its start, the fingers' centre in the
    /// view), and the page gliding after a swipe (its pane, velocity px/s, last frame).
    pub pinch: Option<(PaneKey, f32, Point)>,
    /// A size change that would cut content off, waiting for "Trotzdem ändern".
    pub size_warning: Option<SizeWarning>,
    pub glide: Option<(PaneKey, f32, f32, Instant)>,
    pub show_imports: bool,
    /// The outline shows in a notebook opened from the library (the last choice).
    pub sidebar: bool,
    /// The headings of the notebooks on screen, by sheet id (top to bottom), read in the
    /// background.
    pub headings: HashMap<String, Vec<Heading>>,
    /// Headings to read (again), per notebook; one read at a time.
    headings_due: HashMap<String, Due>,
    headings_reading: bool,
    /// The "Koordinatensystem" panel, open for one plot, and the pane it belongs to.
    pub plot_edit: Option<crate::plots::Editor>,
    pub plot_pane: PaneKey,
    /// How the library is organised and looked at (folder, search, menu, dialog, selection).
    pub shelf: crate::shelf::Shelf,
    /// The notebook whose last deleted page or group "Rückgängig" brings back.
    pub undo_delete: Option<String>,
    /// The last pane key handed out.
    last_key: PaneKey,
    /// n0te Tablet: tools, the stroke being written, selection, undo (unused in n0te Laptop).
    pub tablet: crate::tablet::Tablet,
    /// The editor's bar, chips and menus (the menu open, the zoom lock, …).
    pub chrome: crate::editor::Chrome,
    /// 1.0 (pkg M): the guests and invite menus' state, the join dialog's link facts.
    pub guest_ui: crate::guests::State,
    /// 1.0 (pkg M): the hold menu's state (its ring, "Mehr", the settings' tiles open).
    pub hold: crate::hold::State,
    /// Updates (Windows): what the last look found, and when it ran.
    pub update: crate::updater::Status,
    update_at: Option<Instant>,
    /// When the app started (the first update look waits a little).
    started: Instant,
    /// The touch keyboard (Windows): a touch, a focused field, asked to show.
    pub kb: crate::tablet::keyboard::State,
    /// When a finger or the pen last pressed (a click the system makes of it isn't the mouse).
    touched_at: Option<Instant>,
    /// "Bild einfügen" and where pictures go (images.rs).
    pub picture: crate::images::State,
    /// pkg2 T: tabs closed lately, the browser's lists to n0te-sync, downloads (web/tabbing.rs).
    pub browse: crate::web::tabbing::Browse,
    /// pkg2 D: video downloads (ytdlp/).
    pub videodl: crate::ytdlp::State,
    // pkg2 V
    /// Video notes: the player and what goes with it (video/).
    pub video: crate::video::Videos,
}

/// The library folder, the one the sync service uses: `$N0TE_LIBRARY`, else
/// `$XDG_DATA_HOME/n0te` (~/.local/share/n0te); Windows `%APPDATA%\n0te`.
pub fn default_root() -> PathBuf {
    n0te_platform::paths::library_root()
}

/// Where n0bridge drops received files, and Downloads itself.
fn bundle_dirs() -> Vec<PathBuf> {
    let downloads = n0te_platform::paths::downloads().unwrap_or_else(|| PathBuf::from("Downloads"));
    vec![downloads.join("n0bridge"), downloads]
}

pub fn find_bundles(dirs: &[PathBuf]) -> Vec<Bundle> {
    let mut out: Vec<Bundle> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "n0te"))
        .filter_map(|e| Some(Bundle { modified: e.metadata().ok()?.modified().ok()?, path: e.path() }))
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out.truncate(30);
    out
}

impl App {
    /// The app with default settings (tests); the real app loads them ([`App::boot_with`]).
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self::with_settings(root, Settings::default())
    }

    pub fn with_settings(root: impl AsRef<Path>, settings: Settings) -> Self {
        theme::set_theme(&settings.theme);
        // 1.0 (pkg E): "Lesbarkeit zuerst", "Vorabversionen anbieten".
        theme::set_plain(settings.plain_first);
        crate::looks::set_sounds(settings.sounds_on);
        crate::updater::set_prerelease(settings.update_pre);
        crate::settings::FORMULA_CENTER.store(settings.formula_center, std::sync::atomic::Ordering::Relaxed);
        crate::settings::WEB_SOURCES.store(settings.web_sources, std::sync::atomic::Ordering::Relaxed);
        crate::latex::use_installed_tex(settings.formula_tex);
        let root = root.as_ref().to_path_buf();
        let lib = Rc::new(Library::open_as(&root, crate::library_role()).expect("library folder"));
        let pdf = match Pdf::start(&root) {
            Ok(p) => Some(p),
            Err(e) => {
                eprintln!("n0te: no PDF rendering: {e}");
                None
            }
        };
        let mut app = App {
            lib,
            root,
            pdf,
            show_pdf_import: false,
            pdfs: Vec::new(),
            pdf_pick: Default::default(),
            incoming: None,
            board_pages: None,
            webpages: Default::default(),
            lib_search: Default::default(),
            indexer: Default::default(),
            export: None,
            export_mode: ExportWhat::All,
            share_map: None,
            last_export: None,
            exporting: false,
            export_dir: downloads(),
            editing: None,
            settings,
            persist_settings: false,
            web_start: n0te_core::webshare::START.to_string(),
            palette: None,
            show_help: false,
            show_settings: false,
            settings_page: Default::default(),
            bar_edit: Default::default(),
            bar: Default::default(),
            design_read: None,
            design_deleting: None,
            workshop: None,
            design_key: String::new(),
            designs_dir: std::env::temp_dir().join(format!("n0te-designs-{}", std::process::id())),
            crash: None,
            sync: None,
            cloud: Default::default(),
            me: Default::default(),
            diag_window: None,
            devices: Vec::new(),
            devices_known: false,
            devices_at: None,
            sync_marks: HashMap::new(),
            live_session: None,
            together: Default::default(),
            friends: Default::default(),
            link_back: Vec::new(),
            guests: Vec::new(),
            joined: Vec::new(),
            waiting: Vec::new(),
            removing: None,
            join_pin: None,
            follow_host: None,
            leading: HashMap::new(),
            led: HashMap::new(),
            led_moved: None,
            pending_summon: None,
            pending_summon_at: None,
            shared_with_me: Vec::new(),
            guests_gen: 0,
            open_told: None,
            live_at: Instant::now(),
            live_beats: false,
            host_lost: Default::default(),
            join_open: None,
            join_busy: None,
            invite_person: false,
            follow_anim: None,
            last_views: std::collections::HashMap::new(),
            laser_looks: HashMap::new(),
            shared: Default::default(),
            invite_open: None,
            presence_at: HashMap::new(),
            pair_code: None,
            pair_enter: String::new(),
            share: None,
            share_qr: None,
            pair_qr: None,
            joining: None,
            scan: None,
            history: None,
            quellen: None,
            stamps: HashMap::new(),
            offline: true,
            entries: Vec::new(),
            window: iced::Size::new(1440.0, 900.0),
            edges: Padding::ZERO,
            entry_cache: HashMap::new(),
            bundles: Vec::new(),
            screen: Screen::Library,
            status: None,
            status_at: None,
            formula: Default::default(),
            mods: keyboard::Modifiers::default(),
            creating: None,
            new_paper: Background::Grid,
            new_spacing: 17.0,
            page_panel: false,
            size_text: None,
            pinch: None,
            glide: None,
            size_warning: None,
            show_imports: false,
            sidebar: true,
            headings: HashMap::new(),
            headings_due: HashMap::new(),
            headings_reading: false,
            plot_edit: None,
            plot_pane: 0,
            shelf: crate::shelf::Shelf::default(),
            undo_delete: None,
            last_key: 0,
            tablet: Default::default(),
            chrome: Default::default(),
            guest_ui: Default::default(),
            hold: Default::default(),
            update: crate::updater::Status::Idle,
            update_at: None,
            started: Instant::now(),
            kb: Default::default(),
            touched_at: None,
            picture: Default::default(),
            browse: Default::default(),
            videodl: Default::default(),
            video: Default::default(),
        };
        // pkg2 D: the video tools there, this device's choice for syncing videos.
        app.videodl = crate::ytdlp::State::load(&app.root);
        // Folders made here that are still empty (the settings keep them).
        app.shelf.made = app.settings.lib_folders.iter().cloned().collect();
        app.shelf.empty = app.shelf.made.clone();
        // The paper new notebooks start with (settings › Papier).
        app.new_paper = app.settings.paper;
        app.new_spacing = app.settings.spacing_for(app.settings.paper);
        app.refresh();
        app
    }

    /// Starts the app; `import` = a `.n0te` file given on the command line (opened after import).
    pub fn boot_with(root: PathBuf, import: Option<PathBuf>) -> (Self, Task<Message>) {
        // Imported designs first: the saved design may be one of them.
        theme::load_imported(&theme::designs_dir());
        let mut app = Self::with_settings(root, Settings::load());
        app.designs_dir = theme::designs_dir();
        app.crash = crate::crash::unseen(&crate::crash::dir()).map(|(_, text)| text);
        crate::i18n::set_from(&app.settings.language);
        app.persist_settings = true;
        app.offline = false;
        // The browser's blocker knows its switches (its rules are made when a page opens).
        app.web_block_sync();
        // Marks of web pages are kept here ("Markierungen merken").
        crate::web::set_marks_dir(Some(n0te_platform::paths::config_dir().join("webmarks")));
        if crate::mode() == crate::Mode::Tablet {
            app.tablet = crate::tablet::Tablet::load();
        }
        app.connect_sync();
        let task = import.map(|p| Task::done(Message::Import(p))).unwrap_or_else(Task::none);
        // Started from an invite link: the join dialog opens with it.
        let task = match crate::start_link() {
            Some(link) if crate::friends::code_in(link).is_some() => Task::batch([task, Task::done(Message::HandedOver(link.to_string()))]),
            Some(link) => Task::batch([task, Task::done(Message::JoinLink(link.to_string()))]),
            None => task,
        };
        // Touchpad gestures listen on the main window's Wayland display (its "opened" event
        // comes before subscriptions run).
        let gestures = iced::window::latest().and_then(|id| iced::window::run(id, crate::gestures::wayland_display)).map(Message::WaylandDisplay);
        // n0te Tablet reads the pen from the window itself (Windows).
        let pen = if crate::mode() == crate::Mode::Tablet { iced::window::latest().and_then(|id| iced::window::run(id, crate::tablet::pen::attach)).map(Message::PenAttached) } else { Task::none() };
        // The library's pictures (pages written on last, first pages as covers), drawn aside.
        let pictures = library::load_pictures(&app);
        let me = crate::me::start(&mut app);
        (app, Task::batch([task, gestures, pen, pictures, me]))
    }

    pub fn theme(&self) -> Theme {
        theme::theme()
    }

    pub fn title(&self) -> String {
        match &self.screen {
            Screen::Library => crate::app_name().into(),
            Screen::Notebook(o) => format!("{} — {}", crate::app_name(), o.nb.title()),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            keyboard::listen().map(Message::Key),
            Pdf::subscription().map(|_| Message::TileReady),
            if crate::mode() == crate::Mode::Tablet { crate::saver::subscription().map(Message::Saved) } else { Subscription::none() },
            crate::latex::subscription().map(|_| Message::FormulaReady),
            Subscription::run(ticks).map(|_| Message::Tick),
            // Text boxes after a zoom: laid out exactly once it rests.
            if matches!(&self.screen, Screen::Notebook(s) if s.panes.iter().any(|o| o.zoomed_at.is_some())) { Subscription::run(settle_ticks).map(|_| Message::TextSettle) } else { Subscription::none() },
            if crate::bar::waits(self) { Subscription::run(settle_ticks).map(|_| Message::BarUse(crate::bar::Msg::Tick)) } else { Subscription::none() },
            live::subscription().map(Message::Live),
            // A web page beside: its new pictures, title, address (web/).
            crate::web::pane::subscription(self),
            // Web pages in the notebook: theirs, and a tick (webpages.rs).
            crate::webpages::subscription(self),
            // pkg2 V: the video player's pictures and ticks.
            crate::video::subscription(self),
            // Test mode: a picture of the window every second (kept only when it changed).
            if n0te_platform::diag::enabled() { Subscription::run(crate::cloud_ui::diag_ticks).map(|_| Message::DiagTick) } else { Subscription::none() },
            crate::handover::subscription().map(Message::HandedOver),
            crate::ios::subscription().map(Message::Ios),
            crate::tour::subscription().map(Message::Tour),
            crate::webcam::subscription(self.scan.as_ref()).map(Message::Scan),
            iced::event::listen_with(|e, _, _| match e {
                iced::Event::Window(iced::window::Event::FileDropped(p)) => Some(Message::FileDropped(p)),
                // pkg G: sitting down here (Weitermachen).
                iced::Event::Window(iced::window::Event::Unfocused) => Some(Message::Friends(crate::friends::Msg::Away)),
                iced::Event::Window(iced::window::Event::Focused) => Some(Message::Together(crate::together::Msg::Front)),
                iced::Event::Window(iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. }) => Some(Message::WindowSize(size)),
                // A click (or a finger) catches a gliding page; after a finger or the pen the
                // touch keyboard follows the focus.
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => Some(Message::Pressed(false)),
                iced::Event::Touch(iced::touch::Event::FingerPressed { .. }) => Some(Message::Pressed(true)),
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) => Some(Message::Lifted(false)),
                iced::Event::Touch(iced::touch::Event::FingerLifted { .. }) => Some(Message::Lifted(true)),
                // Enter, Escape or Tab (on the touch keyboard too) may close or leave the field.
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Enter | Named::Escape | Named::Tab), .. }) => Some(Message::Lifted(false)),
                _ => None,
            }),
            iced::window::open_events().map(Message::WindowOpened),
            iced::window::close_requests().map(Message::CloseRequested),
            crate::gestures::subscription().map(Message::Gesture),
            if crate::mode() == crate::Mode::Tablet { crate::tablet::pen::subscription().map(Message::Pen) } else { Subscription::none() },
            // n0te Tablet: frames while a stroke is drawn (shapes snap when the pen rests).
            // (A tick only when one of them is due: frames every vsync redrew the window all the
            // while the pen rested.)
            if crate::mode() == crate::Mode::Tablet && self.tablet_wants_frames() { Subscription::run(crate::tablet::pen::due_ticks).map(|_| Message::Tablet(crate::tablet::Msg::Frame)) } else { Subscription::none() },
            // The frame clock: a gliding page, a found spot fading, laser pointers.
            if self.glide.is_some() || self.follow_anim.is_some() || self.lasers_moving() || crate::slides::changing(self) || matches!(&self.screen, Screen::Notebook(s) if s.panes.iter().any(|o| o.pages.flash.as_ref().is_some_and(|f| !f.done())) || s.web.as_ref().is_some_and(|w| w.bar_growing())) {
                iced::window::frames().map(Message::Glide)
            } else {
                Subscription::none()
            },
        ])
    }

    pub(crate) fn refresh(&mut self) {
        let lib = self.lib.clone();
        let mut cache = std::mem::take(&mut self.entry_cache);
        let mut entries: Vec<Entry> = Vec::new();
        for id in lib.notebook_ids().unwrap_or_default() {
            let modified = std::fs::metadata(lib.root().join("notebooks").join(&id)).and_then(|m| m.modified()).ok();
            // Every save counts up the stamp (organising also puts the folder's time back).
            let stamp = lib.change_stamp(&id);
            let entry = match cache.remove(&id) {
                Some((s, m, e)) if stamp != 0 && s == stamp && m == modified => e,
                _ => {
                    let Ok(nb) = lib.load_notebook(&id) else { continue };
                    Entry { title: nb.title(), folder: nb.folder(), sheets: nb.sheet_count(), cover: nb.cover(), modified, tags: nb.tags(), pinned: nb.pinned(), id: id.clone() }
                }
            };
            self.entry_cache.insert(id, (stamp, modified, entry.clone()));
            entries.push(entry);
        }
        entries.sort_by(|a, b| (a.folder.to_lowercase(), a.title.to_lowercase()).cmp(&(b.folder.to_lowercase(), b.title.to_lowercase())));
        self.entries = entries;
        self.bundles = find_bundles(&bundle_dirs());
    }

    /// Shows notebook `id`: from the library alone; in a notebook in the pane messages are for
    /// (the same notebook again keeps its search and outline until read again).
    pub(crate) fn open(&mut self, id: &str) -> Result<(), String> {
        let key = match &self.screen {
            Screen::Notebook(s) => s.key(),
            Screen::Library => self.new_key(),
        };
        let mut pane = self.make_pane(key, id)?;
        self.finish_text();
        self.close_text_page();
        match &mut self.screen {
            Screen::Notebook(s) => {
                let i = s.index(key).unwrap_or(0);
                let old = &mut s.panes[i];
                pane.sidebar = old.sidebar || old.folded;
                let same = old.id == id;
                if same {
                    pane.search = std::mem::take(&mut old.search);
                    pane.search.stale = true;
                    pane.outline = std::mem::take(&mut old.outline);
                }
                let before = std::mem::replace(&mut s.panes[i], pane).id;
                if !same {
                    if self.plot_pane == key {
                        self.plot_edit = None;
                    }
                    // The panels belong to the notebook that was there (its invites, its history,
                    // its pages picked for export).
                    if s.active == key {
                        self.close_panels();
                    }
                    self.gone(&before);
                }
            }
            Screen::Library => {
                pane.sidebar = self.sidebar;
                self.headings.clear();
                self.screen = Screen::Notebook(Box::new(Split::new(pane)));
            }
        }
        self.watch(id);
        Ok(())
    }

    /// A new pane key.
    pub(crate) fn new_key(&mut self) -> PaneKey {
        self.last_key += 1;
        self.last_key
    }

    /// A pane showing notebook `id` (its outline on, the first page in view once it has a size),
    /// sharing the document with a pane that shows it already.
    pub(crate) fn make_pane(&self, key: PaneKey, id: &str) -> Result<Open, String> {
        let shared = match &self.screen {
            Screen::Notebook(s) => s.panes.iter().find(|p| p.id == id).map(|p| p.nb.clone()),
            Screen::Library => None,
        };
        let nb = match shared {
            Some(nb) => nb,
            None => Rc::new(self.lib.load_notebook(id).map_err(|e| e.to_string())?),
        };
        let rows = nb.outline(false);
        let pages = self.new_pages(id, nl::layout(&rows, &nb.outline(true), self.settings.layout()));
        Ok(Open {
            key,
            id: id.to_string(),
            marked: nb.marked(),
            rows,
            nb,
            pages,
            camera: Camera::default(),
            sidebar: true,
            search: Search::default(),
            outline: sidebar::Outline::default(),
            text_page: None,
            start: None,
            slides: None,
            zoomed_at: None,
            zoom_lock: false,
            folded: false,
            squeezed: None,
        })
    }

    /// The pages of notebook `id` laid out, read from the library as they come into view.
    pub(crate) fn new_pages(&self, id: &str, layout: nl::Layout) -> Pages {
        let lib = self.lib.clone();
        let nid = id.to_string();
        let pages = Pages::new(
            layout,
            Box::new(move |sheet, open, old| {
                let image = |i: &n0te_core::sheet::ImageObj| lib.blob_path(&i.blob).ok();
                match open {
                    Some(s) => SheetContent::read(s, old, image),
                    None => lib.load_sheet(&nid, sheet).map(|s| SheetContent::read(&s, old, image)).unwrap_or_default(),
                }
            }),
            self.pdf.clone(),
        );
        // Pages read ahead on their own thread, with a handle of their own on the library (only
        // ever reading).
        let mut pages = pages;
        if let Ok(lib) = Library::open_as(self.lib.root(), crate::library_role()) {
            let nid = id.to_string();
            pages.set_fetch(std::sync::Arc::new(move |sheet| {
                let image = |i: &n0te_core::sheet::ImageObj| lib.blob_path(&i.blob).ok();
                lib.load_sheet(&nid, sheet).ok().map(|s| crate::pages::Fetched::read(&s, image))
            }));
            // Big pages (their file over half a megabyte: a page full of dense writing) come from
            // there even when they show: reading one held up the window for up to a second.
            let dir = self.lib.root().join("notebooks").join(id).join("sheets");
            pages.set_big(move |sheet| std::fs::metadata(dir.join(format!("{sheet}.loro"))).is_ok_and(|m| m.len() > BIG_SHEET_BYTES));
        }
        pages.show_remote_frame.set(self.settings.remote_frame);
        pages.own_laser.borrow_mut().look = self.settings.laser;
        pages
    }

    /// Notebook `id` came on screen: saves elsewhere are watched for, its headings read.
    pub(crate) fn watch(&mut self, id: &str) {
        self.stamps.insert(id.to_string(), self.lib.change_stamp(id));
        self.headings_due.entry(id.to_string()).or_default().all = true;
    }

    /// Notes that notebook `id` was opened now (the start's "Zuletzt geöffnet", the ⧉ menu).
    pub(crate) fn opened(&mut self, id: &str) {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        self.settings.opened_now(id, now);
        if self.persist_settings {
            self.settings.save();
        }
        crate::shared_page::opened(self, id);
    }

    /// Notebook `nb` left the screen (its pane closed or shows another one): who saw where I
    /// looked in it sees no frame any more.
    pub(crate) fn gone(&mut self, nb: &str) {
        if matches!(&self.screen, Screen::Notebook(s) if s.shows(nb)) {
            return;
        }
        self.stamps.remove(nb);
        self.headings_due.remove(nb);
        self.presence_at.remove(nb);
        self.tablet_forget(nb);
        crate::shared_page::gone(self, nb);
        // Following its owner (as a guest) or one of its guests ends with it.
        if self.joined.iter().any(|j| j.notebook == nb && self.follow_host.as_deref() == Some(j.owner.as_str())) || self.guests.iter().any(|g| g.notebook == nb && self.follow_host.as_deref() == Some(g.device.as_str())) {
            self.follow_host = None;
        }
        if self.watched(nb)
            && let Some(sync) = &self.sync
        {
            sync.send(&["presence".to_string(), nb.to_string(), String::new()]);
        }
    }

    /// Runs `f` for pane `key` (the pane messages are for meanwhile); None when it isn't open.
    pub(crate) fn in_pane<R>(&mut self, key: PaneKey, f: impl FnOnce(&mut App) -> R) -> Option<R> {
        let Screen::Notebook(s) = &mut self.screen else { return None };
        s.index(key)?;
        let before = s.retarget(key);
        let r = f(self);
        if let Screen::Notebook(s) = &mut self.screen {
            let back = if s.index(before).is_some() { before } else { s.active };
            s.retarget(back);
        }
        Some(r)
    }

    /// The pane messages are for.
    pub(crate) fn pane(&self) -> Option<&Open> {
        match &self.screen {
            Screen::Notebook(s) => Some(&***s),
            Screen::Library => None,
        }
    }

    pub(crate) fn pane_mut(&mut self) -> Option<&mut Open> {
        match &mut self.screen {
            Screen::Notebook(s) => Some(&mut ***s),
            Screen::Library => None,
        }
    }

    /// The pane showing notebook `nb` that speaks for it (see [`Split::owner`]).
    /// Laser pointers to draw (anyone's) or to send (this app's).
    fn lasers_moving(&self) -> bool {
        let now = crate::pages::laser_now();
        matches!(&self.screen, Screen::Notebook(s) if s.panes.iter().any(|o| !o.pages.lasers.borrow().is_empty() || o.pages.own_laser.borrow().busy(now)))
    }

    /// Each frame: this app's pointer goes out in bursts (at most every 33 ms, and its lift),
    /// others' pointers that faded are forgotten.
    pub(crate) fn send_lasers(&mut self) {
        let Screen::Notebook(s) = &self.screen else { return };
        let now = crate::pages::laser_now();
        for o in &s.panes {
            o.pages.lasers.borrow_mut().retain(|_, m| !m.replay.looks(now, m.style).1);
            let mut own = o.pages.own_laser.borrow_mut();
            // Strokes that stayed let go: told a few times over (a laser message may be lost).
            if own.release_out > 0 && now - own.sent_at >= 120.0 {
                own.release_out -= 1;
                own.sent_at = now;
                if let Some(sync) = &self.sync {
                    let l = own.look;
                    sync.send(&["laser".to_string(), o.id.clone(), n0te_core::laser::RELEASE_SHEET.to_string(), "[]".to_string(), "0".to_string(), l.colour.to_string(), l.size.to_string(), l.trail.name().to_string()]);
                }
            }
            let due = own.lift_out || (!own.out.is_empty() && now - own.sent_at >= 33.0);
            let Some(sheet) = own.sheet_id.clone().filter(|_| due) else { continue };
            let samples = std::mem::take(&mut own.out);
            let down = !own.lift_out;
            own.lift_out = false;
            own.sent_at = now;
            if let Some(sync) = &self.sync {
                // With its look (the others draw it so; older services ignore the extra words).
                let l = own.look;
                sync.send(&["laser".to_string(), o.id.clone(), sheet, serde_json::to_string(&samples).unwrap_or_default(), if down { "1" } else { "0" }.to_string(), l.colour.to_string(), l.size.to_string(), l.trail.name().to_string()]);
            }
        }
    }

    pub fn pane_showing(&self, nb: &str) -> Option<PaneKey> {
        match &self.screen {
            Screen::Notebook(s) => s.owner(nb),
            Screen::Library => None,
        }
    }

    /// The panes on screen (keys, left to right).
    fn pane_keys(&self) -> Vec<PaneKey> {
        match &self.screen {
            Screen::Notebook(s) => s.panes.iter().map(|p| p.key).collect(),
            Screen::Library => Vec::new(),
        }
    }

    /// The ids of the outline of the pane messages are for (see [`sidebar::Ids`]).
    fn ids(&self) -> sidebar::Ids {
        sidebar::Ids { other: matches!(&self.screen, Screen::Notebook(s) if s.key() != s.active) }
    }

    /// The panels the toolbar opened close (they belong to the active pane), and a size change
    /// still asking is left.
    pub(crate) fn close_panels(&mut self) {
        self.page_panel = false;
        self.chrome.menu = None;
        self.size_text = None;
        self.size_warning = None;
        self.share = None;
        self.history = None;
        self.show_pdf_import = false;
        self.export = None;
        self.share_map = None;
        self.picture.open = false;
        if let Screen::Notebook(s) = &mut self.screen {
            s.menu = None;
        }
    }

    pub(crate) fn say(&mut self, s: impl Into<String>) {
        self.status = Some(s.into());
        self.status_at = Some(std::time::Instant::now());
        // "Öffnen" belongs to the export just told, not to whatever is said next ("Als Bild
        // speichern" to the cut-out).
        self.last_export = None;
        self.tablet.snipped = None;
    }

    /// Runs a message, then what it left to do in the background: headings to read (again), a
    /// search to run again after the notebook changed.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        if n0te_platform::diag::enabled() {
            crate::cloud_ui::diag_message(&message);
        }
        let typing = self.editing.is_some();
        let task = self.handle(message);
        if typing && self.editing.is_none() {
            // The canvas text box (a field with the focus) is gone.
            self.kb.field = false;
        }
        let task = self.touch_keyboard(task);
        // Between messages they are for the active pane.
        if let Screen::Notebook(s) = &mut self.screen {
            let active = s.active;
            s.retarget(active);
        }
        let more = self.background();
        crate::looks::follow(self);
        if crate::mode() == crate::Mode::Tablet {
            crate::tablet::pen::set_ink_areas(self.ink_areas());
            crate::tablet::pen::set_due(self.tablet_due());
        }
        if more.is_empty() { task } else { Task::batch(std::iter::once(task).chain(more)) }
    }

    pub(crate) fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Open(id) => {
                self.shelf.menu = None;
                self.shelf.drag = None;
                match self.open(&id) {
                    Ok(()) => {
                        self.opened(&id);
                        return sidebar::reveal_current(self);
                    }
                    Err(e) => self.say(trf("Notizbuch nicht lesbar: {}", &[&e])),
                }
            }
            Message::Back => {
                // What is being written is saved, in every pane.
                self.finish_text();
                for key in self.pane_keys() {
                    self.in_pane(key, |app| app.close_text_page());
                }
                self.plot_edit = None;
                self.live_session = None;
                self.follow_host = None;
                self.close_panels();
                self.undo_delete = None;
                if let Screen::Notebook(s) = &self.screen {
                    for nb in s.notebooks() {
                        self.tablet_forget(&nb);
                    }
                }
                self.screen = Screen::Library;
                self.stamps.clear();
                self.headings_due.clear();
                self.presence_at.clear();
                self.refresh();
                // What was written shows in "Zuletzt bearbeitet" and on its cover.
                return library::load_pictures(self);
            }
            Message::Refresh => self.refresh(),
            Message::TextSettle => {
                if let Screen::Notebook(s) = &mut self.screen {
                    for o in s.panes.iter_mut() {
                        if o.zoomed_at.is_some_and(|t| t.elapsed() >= TEXT_SETTLE) {
                            o.zoomed_at = None;
                        }
                    }
                }
            }
            Message::Camera(c) => {
                let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
                let speaks = s.owner(&s.id) == Some(s.key());
                let id = s.id.clone();
                let key = s.key();
                let o = &mut ***s;
                let before = o.camera;
                // Slide mode: the view stays on the slide; pulled past it, it turns.
                let (c, turn) = if o.slides.is_some() { crate::slides::keep(o, c) } else { (c, 0) };
                o.camera = c;
                // Just laid out (opened): the zoom Einstellungen › "Zoom beim Öffnen" asks for.
                if before.viewport.width <= 0.0
                    && o.slides.is_none()
                    && let Some(z) = crate::editor::open_zoom(o, &self.settings.page_scale)
                {
                    o.camera = z;
                }
                if c.zoom != before.zoom {
                    o.zoomed_at = Some(Instant::now());
                }
                // Opened at a page: shown once the view knows its size.
                if c.viewport.width > 0.0
                    && let Some(sheet) = o.start.take()
                    && let Some(i) = o.pages.page_of_sheet(&sheet)
                {
                    let at = o.camera;
                    o.camera = o.pages.camera_for(i, &at);
                }
                // Moved by hand (not resized): following ends (it would snap back). Led by the
                // owner, it doesn't: the view goes back to the owner's when the hand lets go.
                // The hand wins over a view easing to someone else's (no tug of war).
                // pkg G: moved by hand, this view leads the one following it back for a moment.
                if before.viewport == c.viewport && speaks {
                    crate::together::moved_by_hand(self);
                }
                if before.viewport == c.viewport && self.follow_anim.is_some_and(|a| a.0 == key) {
                    self.follow_anim = None;
                }
                if speaks && before.viewport == c.viewport && self.led.contains_key(&id) {
                    self.led_moved = Some(Instant::now());
                } else if speaks && before.viewport == c.viewport && self.follow_host.take().is_some() {
                    self.say(tr("Folgen beendet"));
                }
                // A side panel came or went, or the room beside it changed: the page moves over.
                if before.viewport.width != c.viewport.width {
                    let zoom = if before.viewport.width > 0.0 { before.zoom } else { 0.0 };
                    crate::editor::make_room(self, key, zoom, false);
                }
                self.follow_notes();
                if speaks {
                    self.send_presence(&id);
                }
                // Opened by a summons: there now that the view knows its size.
                if c.viewport.width > 0.0
                    && self.pending_summon.as_ref().is_some_and(|p| p.0 == id)
                    && let Some((_, sheet, r, name)) = self.pending_summon.take()
                    && self.summoned_to(&sheet, r)
                {
                    self.say(trf("{} hat dich zu sich geholt", &[&name]));
                }
                if turn != 0 {
                    return self.handle(Message::Slides(if turn > 0 { crate::slides::Msg::Next } else { crate::slides::Msg::Prev }));
                }
                // Web pages coming into view start, those leaving it stop.
                self.web_pages_follow();
            }
            Message::Fold(node) => {
                let Some(o) = self.pane() else { return Task::none() };
                let collapsed = o.rows.iter().any(|r| matches!(r, OutlineRow::Group { node: n, collapsed: true, .. } if *n == node));
                if o.nb.set_collapsed(&node, !collapsed).is_ok() {
                    let saved = self.lib.save_notebook(&o.nb);
                    let id = o.id.clone();
                    self.report_save(saved);
                    self.relayout_book(&id);
                }
            }
            Message::Jump(sheet) => {
                let want = self.settings.jump_zoom;
                if let Some(o) = self.pane_mut()
                    && let Some(i) = o.pages.page_of_sheet(&sheet)
                {
                    // Zoomed far out: in until the page is as wide as the settings ask (pkg S).
                    let mut c = o.camera;
                    if o.pages.board.is_none() && !o.pages.pages[i].placed.is_board() {
                        let r = o.pages.pages[i].placed.rect;
                        c.zoom = n0te_core::layout::jump_zoom(want, c.viewport.width, c.viewport.height, r.width(), r.height(), c.zoom).clamp(pages::MIN_ZOOM, pages::MAX_ZOOM);
                    }
                    o.camera = o.pages.camera_for(i, &c);
                }
            }
            Message::Zoom(z) => {
                if let Some(o) = self.pane_mut() {
                    let c = o.camera;
                    let (cx, cy) = (c.x + o.pages.middle(&c) / c.zoom, c.y + c.viewport.height / c.zoom / 2.0);
                    let zoom = z.clamp(pages::MIN_ZOOM, pages::MAX_ZOOM);
                    o.camera = o.pages.clamp(Camera { x: cx - o.pages.middle(&c) / zoom, y: cy - c.viewport.height / zoom / 2.0, zoom, ..c });
                }
            }
            Message::ToggleSidebar => {
                let Some(o) = self.pane_mut() else { return Task::none() };
                o.sidebar = !o.sidebar;
                let (key, zoom, shown) = (o.key, o.camera.zoom, o.sidebar);
                self.sidebar = shown;
                crate::editor::make_room(self, key, zoom, true);
                if self.sidebar {
                    return sidebar::reveal_current(self);
                }
            }
            // L held: the mouse is a laser pointer (everyone in the notebook sees it, guests too).
            Message::Key(keyboard::Event::KeyPressed { key: Key::Character(c), modifiers, .. }) if c.as_str() == "l" && modifiers.is_empty() && self.editing.is_none() && self.palette.is_none() && self.pane().is_some_and(|o| o.text_page.is_none()) => {
                if let Some(o) = self.pane() {
                    o.pages.own_laser.borrow_mut().mouse = true;
                }
            }
            Message::Key(keyboard::Event::KeyReleased { key: Key::Character(c), .. }) if c.as_str() == "l" => {
                if let Screen::Notebook(s) = &self.screen {
                    for o in &s.panes {
                        let mut own = o.pages.own_laser.borrow_mut();
                        if own.mouse {
                            own.mouse = false;
                            own.lift(crate::pages::laser_now());
                            // "Solange der Stift da ist": for the mouse, while L is held.
                            if own.look.trail == n0te_core::laser::Trail::Hover {
                                own.release(crate::pages::laser_now());
                            }
                        }
                    }
                }
            }
            // Alt+←: back to where the view was before following a link in a PDF.
            Message::Key(keyboard::Event::KeyPressed { key: Key::Named(Named::ArrowLeft), modifiers, .. }) if modifiers.alt() && !self.link_back.is_empty() && self.editing.is_none() => return self.handle(Message::LinkBack),
            Message::Key(keyboard::Event::ModifiersChanged(m)) => self.mods = m,
            Message::Key(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                // The laser's strokes that stay "bis Taste": a key lets go of them (Esc only that).
                if self.settings.laser.trail == n0te_core::laser::Trail::Hold && self.release_laser() && key == Key::Named(Named::Escape) {
                    return Task::none();
                }
                return self.shortcut(key, modifiers);
            }
            Message::Key(_) => {}
            Message::ShowImports(on) => {
                self.show_imports = on;
                if on {
                    self.bundles = find_bundles(&bundle_dirs());
                    // The panel offers PDFs beside the bundles: the ones there now.
                    self.pdfs = pdf::recent_pdfs();
                    return self.pdf_thumbs();
                }
            }
            Message::Import(path) => match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| self.lib.import_bundle(&b).map_err(|e| e.to_string())) {
                Ok(id) => {
                    self.show_imports = false;
                    self.refresh();
                    let title = self.entries.iter().find(|e| e.id == id).map(|e| e.title.clone()).unwrap_or_default();
                    match &self.screen {
                        Screen::Library => {
                            let _ = self.open(&id);
                        }
                        // On screen: what came in shows where it is open.
                        Screen::Notebook(s) if s.shows(&id) => self.refresh_open(&id, true, &[]),
                        Screen::Notebook(_) => {}
                    }
                    self.say(trf("„{}“ übernommen (mit dem Stand hier zusammengeführt)", &[&title]));
                }
                Err(e) => self.say(trf("Import fehlgeschlagen: {}", &[&e])),
            },
            Message::SendToTablet => {
                // Only through n0bridge (the palette offers it only then).
                if !n0bridge_installed() {
                    return Task::none();
                }
                let Screen::Notebook(o) = &self.screen else { return Task::none() };
                let dir = std::env::temp_dir().join("n0te-out");
                let safe: String = o.nb.title().chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
                let path = dir.join(format!("{}.n0te", safe.trim().replace(' ', "_")));
                let bytes = match self.lib.export_bundle(&o.id) {
                    Ok(b) => b,
                    Err(e) => {
                        self.say(trf("Export fehlgeschlagen: {}", &[&e]));
                        return Task::none();
                    }
                };
                if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, bytes)) {
                    self.say(trf("Export fehlgeschlagen: {}", &[&e]));
                    return Task::none();
                }
                self.say(tr("Sende an das Tablet …"));
                return Task::perform(send_with_n0bridge(path), Message::Sent);
            }
            Message::Sent(r) => self.say(match r {
                Ok(_) => tr("An das Tablet gesendet — dort in n0te: IMPORTIEREN").to_string(),
                Err(e) => trf("Senden fehlgeschlagen: {}", &[&e]),
            }),
            Message::StartCreate => {
                self.creating = Some(String::new());
                // The paper kept last ("Als Standard merken"), in the folder open.
                self.new_paper = self.settings.paper;
                self.new_spacing = self.settings.spacing_for(self.settings.paper);
                self.size_text = None;
                self.shelf.new_in = match &self.shelf.pick {
                    crate::shelf::Pick::Folder(f) => f.clone(),
                    _ => String::new(),
                };
                self.shelf.new_in_name = None;
                self.shelf.new_in_query.clear();
                self.shelf.new_default = false;
                // 1.0: on the desk first (new_notebook.rs), with the cover kept for new ones.
                self.shelf.start_new(&self.settings.new_cover);
                return iced::widget::operation::focus(library::create_id());
            }
            Message::NewPaper(b) => {
                if b != self.new_paper {
                    self.new_paper = b;
                    self.new_spacing = self.settings.spacing_for(b);
                }
            }
            Message::NewSpacing(v) => self.new_spacing = v,
            Message::NewSize(w, h) => {
                self.settings.new_w = w;
                self.settings.new_h = h;
                self.size_text = None;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::NewTitle(t) => self.creating = Some(t),
            Message::CancelCreate => {
                self.creating = None;
                self.size_text = None;
            }
            Message::Create => {
                let title = self.creating.take().unwrap_or_default();
                let title = if title.trim().is_empty() { tr("Neues Notizbuch").to_string() } else { title.trim().to_string() };
                let folder = self.shelf.new_in.clone();
                let (cover, pinned, tags) = (self.shelf.new_cover.clone(), self.shelf.new_pinned, self.shelf.new_tags.clone());
                let made = self.lib.create_notebook(&title).and_then(|nb| {
                    nb.set_cover(&cover)?;
                    if pinned {
                        nb.set_pinned(true)?;
                    }
                    if !tags.is_empty() {
                        nb.set_tags(&tags)?;
                    }
                    let (w, h) = (self.settings.new_w, self.settings.new_h);
                    nb.add_sheet(None, 0, &SheetSpec { width: w, height: h, background: self.new_paper, spacing: self.new_spacing, pdf: None, gaps: Vec::new(), turns: 0, web: None })?;
                    if !folder.is_empty() {
                        nb.set_folder(&folder)?;
                    }
                    self.lib.save_notebook(&nb)?;
                    Ok(nb.id())
                });
                // "Als Standard für neue Notizbücher merken": the paper and its spacing.
                if self.shelf.new_default {
                    self.settings.keep_paper(self.new_paper, self.new_spacing);
                    self.settings.new_cover = cover.clone();
                    if self.persist_settings {
                        self.settings.save();
                    }
                }
                match made {
                    Ok(id) => {
                        self.refresh();
                        self.keep_made();
                        let _ = self.open(&id);
                    }
                    Err(e) => self.say(trf("Anlegen fehlgeschlagen: {}", &[&e])),
                }
            }
            Message::DismissStatus => self.status = None,
            Message::ShowPage(on) => {
                self.page_panel = on;
                self.size_text = None;
                // (The outline sets it again right after, page_menu.rs.)
                self.chrome.page_outline = false;
                if let Some(o) = self.pane_mut() {
                    o.outline.sub = None;
                    o.outline.spacing = None;
                    o.outline.asked = None;
                }
                if !on {
                    self.chrome.page_for = None;
                }
                if on {
                    self.share = None;
                    self.history = None;
                    self.show_pdf_import = false;
                }
            }
            Message::PagePaper(b) => {
                if let Some((node, spec)) = self.page_in_view() {
                    let spacing = if spec.background == b && spec.spacing >= 4.0 { spec.spacing } else { default_spacing(b) };
                    self.edit_notebook(|nb| nb.set_paper(&node, b, spacing));
                }
            }
            Message::PageSize(w, h) => {
                self.size_text = None;
                if let Some((node, _)) = self.page_in_view() {
                    self.resize(vec![node], w, h, None);
                }
            }
            Message::TurnPages(nodes, quarters) => {
                self.chrome.menu = None;
                let nodes = if nodes.is_empty() { self.page_in_view().map(|(n, _)| vec![n]).unwrap_or_default() } else { nodes };
                self.turn_pages(&nodes, quarters, true);
            }
            Message::RotatePage => match self.page_in_view() {
                Some((node, spec)) if spec.pdf.is_none() && !spec.is_board() => {
                    let (w, h) = format::oriented(spec.width, spec.height, spec.width <= spec.height);
                    self.resize(vec![node], w, h, Some(trf("Seite gedreht: {}", &[&sidebar::format_name(w, h)])));
                }
                Some(_) => self.say(tr("Hoch/Quer geht nicht bei PDF-Seiten und Boards · mit Inhalt drehen: Strg+R")),
                None => {}
            },
            Message::PageToAll => {
                if let (Some((_, spec)), Screen::Notebook(o)) = (self.page_in_view(), &self.screen) {
                    let sheets = plain_sheets(&o.nb);
                    let nodes: Vec<String> = sheets.iter().map(|(n, _)| n.clone()).collect();
                    // Paper first (nothing is cut off by it); the size may need a warning.
                    if spec.background != Background::Text {
                        self.edit_notebook(|nb| {
                            for (node, s) in &sheets {
                                // A text page keeps being one, and a text page passes on its size only.
                                if s.background != Background::Text {
                                    nb.set_paper(node, spec.background, spec.spacing)?;
                                }
                            }
                            Ok(())
                        });
                    }
                    let done = trf("{} für {} Seiten übernommen", &[&sidebar::format_name(spec.width, spec.height), &nodes.len()]);
                    self.resize(nodes, spec.width, spec.height, Some(done));
                }
            }
            Message::ConfirmSize(go) => {
                if let Some(w) = self.size_warning.take()
                    && go
                {
                    self.apply_size(&w.nodes, w.w, w.h, w.done);
                }
            }
            Message::CustomSize(open) => {
                self.size_text = open.then(|| {
                    let (w, h) = match (&self.screen, self.page_in_view()) {
                        (Screen::Notebook(_), Some((_, s))) if self.page_panel => (s.width, s.height),
                        _ => (self.settings.new_w, self.settings.new_h),
                    };
                    (format!("{:.0}", format::pt_to_mm(w)), format!("{:.0}", format::pt_to_mm(h)))
                });
            }
            Message::SizeWidth(t) => {
                if let Some((w, _)) = &mut self.size_text {
                    *w = t;
                }
            }
            Message::SizeHeight(t) => {
                if let Some((_, h)) = &mut self.size_text {
                    *h = t;
                }
            }
            Message::WindowOpened(id) => {
                self.diag_window = Some(id);
                // (Windows: the touch keyboard floats over n0te, the window stays put.)
                let gestures = Task::batch([iced::window::run(id, crate::gestures::wayland_display).map(Message::WaylandDisplay), iced::window::run(id, crate::tablet::keyboard::keep_put).discard()]);
                if crate::mode() == crate::Mode::Tablet {
                    return Task::batch([gestures, iced::window::run(id, crate::tablet::pen::attach).map(Message::PenAttached)]);
                }
                return gestures;
            }
            Message::CloseRequested(_) => {
                crate::together::closing(self);
                self.save_all();
                // Stored before the window and the renderer are taken down: should that go wrong
                // (graphics drivers do), nothing is lost.
                crate::saver::flush();
                return iced::exit();
            }
            Message::CheckUpdate => return self.check_update(),
            Message::UpdateStatus(st) => self.update = st,
            Message::UpdateNow => {
                let mode = if crate::mode() == crate::Mode::Tablet { "tablet" } else { "laptop" };
                // Stored before the installer starts: it ends running n0te programs after a
                // moment, also this one if it were still writing then.
                self.save_all();
                crate::saver::flush();
                if crate::updater::install_now(mode) {
                    return iced::exit();
                }
                self.say(tr("Update ließ sich nicht starten"));
            }
            Message::AutoUpdate(on) => {
                self.settings.auto_update = on;
                if self.persist_settings {
                    self.settings.save();
                }
                if on {
                    return self.check_update();
                }
            }
            Message::Pen(e) => {
                // The pen on the page catches gliding pages, as a finger does.
                if e.phase == crate::tablet::pen::Phase::Down {
                    self.glide = None;
                }
                return self.on_pen(e);
            }
            Message::Tablet(m) => return self.on_tablet(m),
            Message::Formula(m) => return self.on_formula(m),
            Message::Chrome(m) => return self.on_chrome(m),
            Message::PenAttached(_) => {}
            Message::WaylandDisplay(display) => {
                if let Some(d) = display {
                    crate::gestures::start(d);
                }
            }
            Message::Gesture(g) => return self.gesture(g),
            Message::Pressed(touch) => {
                let now = Instant::now();
                if touch {
                    self.touched_at = Some(now);
                }
                // A click Windows makes of a tap right after it is still the finger's.
                let recent = self.touched_at.is_some_and(|t| now.saturating_duration_since(t) < std::time::Duration::from_millis(500));
                self.kb.touch = touch || recent;
                self.kb.slate = !self.kb.touch && crate::tablet::keyboard::slate_mode();
                return self.gesture(Gesture::Touch);
            }
            // A field takes the focus on the press, a button's dialog (rename, new folder) right
            // after the lift: a short pause later is when to look.
            Message::Lifted(touch) => {
                if self.led_moved.is_some() {
                    self.back_to_leader();
                }
                // A page dragged in the outline whose row lost the drag (its list scrolled): the
                // release anywhere ends it.
                let end = match &self.screen {
                    Screen::Notebook(s) => s.drag.as_ref().map(|d| (d.from, d.node.clone(), d.sheet.clone(), d.name.clone())),
                    Screen::Library => None,
                };
                let end = match end {
                    Some((from, node, sheet, name)) => self.handle(Message::Pane(from, Box::new(Message::Outline(sidebar::Msg::Drag(node, sheet, name, crate::widgets::Drag::End))))),
                    None => Task::none(),
                };
                if touch || self.kb.touch || self.kb.slate || self.kb.shown {
                    return Task::batch([end, Task::perform(search::after(std::time::Duration::from_millis(120)), |_| Message::FocusLook)]);
                }
                return end;
            }
            Message::FocusLook => return iced::advanced::widget::operate(crate::tablet::keyboard::Focus::default()).map(Message::FieldFocused),
            Message::FieldFocused(f) => {
                self.kb.field = f;
                // A tap into the field brings the keyboard back even if it was closed by its own
                // button (the app can't see that): asked again.
                if f && self.kb.touch {
                    self.kb.shown = false;
                }
            }
            Message::Picture(m) => return self.on_picture(m),
            Message::VideoDl(m) => return crate::ytdlp::update(self, m),
            Message::Video(m) => return crate::video::update(self, m),
            Message::Glide(now) => {
                if let Screen::Notebook(s) = &mut self.screen {
                    for o in s.panes.iter_mut().filter(|o| o.pages.flash.as_ref().is_some_and(|f| f.done())) {
                        o.pages.flash = None;
                    }
                }
                self.send_lasers();
                self.follow_step(now);
                return self.glide_step(now);
            }
            Message::Language(l) => {
                crate::i18n::set_from(&l);
                self.settings.language = l;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::Fling(vx, vy) => {
                if self.settings.momentum
                    && let Screen::Notebook(s) = &self.screen
                {
                    self.glide = Some((s.key(), vx, vy, Instant::now()));
                }
            }
            Message::Momentum(on) => {
                self.settings.momentum = on;
                self.glide = None;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::TileReady => {}
            Message::Saved(saved) => self.on_saved(saved),
            Message::FileDropped(p) => {
                let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                return match ext.as_str() {
                    // A notebook new here asks for its folder; one already here is merged.
                    "n0te" if !crate::importer::bundle_is_new(&self.lib, &p) => self.handle(Message::Import(p)),
                    "n0te" | "pdf" => self.handle(Message::Incoming(crate::importer::Msg::Add(p))),
                    // A picture: onto the page in view.
                    e if crate::images::EXTENSIONS.contains(&e) => self.handle(Message::Picture(crate::images::Msg::Insert(vec![p]))),
                    // A design file (from an AI, or copied from the tablet).
                    "json" | "n0style" => match std::fs::metadata(&p) {
                        Ok(m) if m.len() as usize <= n0te_core::design::MAX_BYTES => self.handle(Message::DesignText(std::fs::read_to_string(&p).ok())),
                        _ => {
                            self.say(tr("Das ist keine Design-Datei"));
                            Task::none()
                        }
                    },
                    _ => {
                        self.say(tr("Nur PDF-, .n0te-, Bild- und Design-Dateien (.json)"));
                        Task::none()
                    }
                };
            }
            Message::ShowPdfImport(on) => {
                self.show_pdf_import = on;
                if on {
                    self.pdfs = pdf::recent_pdfs();
                    return self.pdf_pick_opened();
                }
            }
            Message::PdfPick(m) => return self.on_pdf_pick(m),
            Message::ImportPdf(path) => {
                self.show_pdf_import = false;
                self.import_pdf(&path);
            }
            Message::Incoming(m) => return self.on_incoming(m),
            Message::BoardPages(m) => return self.on_board_pages(m),
            Message::WebPage(m) => return self.on_web_page(m),
            Message::Slides(m) => return self.on_slides(m),
            Message::LibSearch(m) => return self.on_lib_search(m),
            Message::IndexRead(r) => self.on_index_read(r),
            Message::ShowExport(on) => {
                self.export = on.then(HashSet::new);
                self.export_mode = ExportWhat::All;
            }
            // "Auswahl": the pages to pick on the map (share_map.rs).
            Message::ExportMode(ExportWhat::Picked) => return self.on_share_map(crate::share_map::Msg::Open),
            Message::ExportMode(m) => self.export_mode = m,
            Message::ShareMap(m) => return self.on_share_map(m),
            Message::ExportSidesAtEnd(on) => {
                self.settings.export_sides_at_end = on;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::Export(what) => return self.export_pdf(what),
            Message::ExportBundle(id) => return self.export_bundle(id),
            Message::ExportedBundle(r) => {
                self.exporting = false;
                match r {
                    Ok(path) => {
                        self.say(trf("Als .n0te exportiert: {}", &[&path.display()]));
                        // "Öffnen": the folder it is in (the file itself would come back into n0te);
                        // on the iPad the share sheet for it.
                        self.last_export = Some(if cfg!(target_os = "ios") { path.clone() } else { path.parent().map(Path::to_path_buf).unwrap_or(path) });
                    }
                    Err(e) => self.say(trf("Export fehlgeschlagen: {}", &[&e])),
                }
            }
            Message::Exported(r) => {
                self.exporting = false;
                // "Aus n0te: Seiten als PDF" for a web page's file field (pkg2 T).
                if let Some(t) = self.exported_for_upload(&r) {
                    return t;
                }
                match r {
                    Ok((path, pages)) => {
                        self.say(if pages == 1 { trf("1 Seite exportiert: {}", &[&path.display()]) } else { trf("{} Seiten exportiert: {}", &[&pages, &path.display()]) });
                        self.last_export = Some(path);
                    }
                    Err(e) => self.say(trf("Export fehlgeschlagen: {}", &[&e])),
                }
            }
            Message::OpenPath(p) => {
                let _ = n0te_platform::open_path(p);
            }
            Message::NewText(sheet, x, y) => return self.new_text(&sheet, x, y),
            Message::EditText(sheet, id) => return self.edit_text(&sheet, &id),
            Message::FormulaReady => {}
            Message::EditAction(a) => {
                if let Some(e) = &mut self.editing {
                    let edit = a.is_edit();
                    e.content.perform(a);
                    if edit {
                        e.dirty = true;
                        e.last_change = Instant::now();
                    }
                }
            }
            Message::MoveText(d) | Message::ResizeText(d) => {
                let zoom = self.pane().map(|o| o.camera.zoom).unwrap_or(1.0);
                if let Some(e) = &mut self.editing {
                    if matches!(message, Message::MoveText(_)) {
                        e.x += d.x / zoom;
                        e.y += d.y / zoom;
                    } else {
                        e.w = (e.w + d.x / zoom).max(40.0);
                    }
                }
            }
            Message::PlaceText => self.save_text(true),
            Message::TextSize(d) => {
                if let Some(e) = &mut self.editing {
                    e.size = (e.size + d).clamp(6.0, 72.0);
                }
                self.save_text(true);
            }
            Message::DeleteText => {
                if let Some(e) = self.editing.take() {
                    let _ = e.sheet.remove(std::slice::from_ref(&e.box_id));
                    self.store_sheet(&e.notebook, &e.sheet_id, &e.sheet);
                }
            }
            Message::DoneText => self.finish_text(),
            Message::Tick => {
                self.slides_tick();
                self.timer_tick();
                // Finished strokes from elsewhere whose stored stroke never came (scribbled away,
                // or a message lost): gone after a few seconds, also when nobody draws on.
                if let Screen::Notebook(s) = &self.screen {
                    for o in &s.panes {
                        o.pages.live.borrow_mut().retain(|_, l| l.done.is_none_or(|t| t.elapsed().as_secs_f32() < crate::pages::LIVE_DONE_SECS));
                    }
                }
                let due = self.update_at.map_or(self.persist_settings, |t| t.elapsed().as_secs() > 6 * 3600);
                if crate::updater::supported() && self.settings.auto_update && due && self.update != crate::updater::Status::Checking {
                    let first = self.update_at.is_none();
                    // The first look a little after start, not while the window opens.
                    if !first || self.started.elapsed().as_secs() > 20 {
                        let t = self.check_update();
                        let rest = self.handle(Message::TickRest);
                        let tablet = if crate::mode() == crate::Mode::Tablet { self.tablet_tick() } else { Task::none() };
                        return Task::batch([t, rest, tablet]);
                    }
                }
                if crate::mode() == crate::Mode::Tablet {
                    let t = self.tablet_tick();
                    let rest = self.handle(Message::TickRest);
                    return Task::batch([t, rest]);
                }
                return self.handle(Message::TickRest);
            }
            Message::TickRest => {
                // Led and moved by the wheel (no lift): back to the owner's view after a moment.
                if self.led_moved.is_some_and(|t| t.elapsed().as_millis() > 600) {
                    self.back_to_leader();
                }
                // The service hears which notebooks are open here (a guest is "in" one only then).
                self.keep_session();
                // A summons that couldn't be shown yet (the page wasn't laid out): again, a while.
                if let Some((nb, sheet, r, name)) = self.pending_summon.clone() {
                    if self.pending_summon_at.is_some_and(|t| t.elapsed().as_secs() > 20) {
                        self.pending_summon = None;
                        self.pending_summon_at = None;
                    } else if let Some(key) = self.pane_showing(&nb)
                        && self.in_pane(key, |app| app.summoned_to(&sheet, r)) == Some(true)
                    {
                        self.pending_summon = None;
                        self.pending_summon_at = None;
                        self.say(trf("{} hat dich zu sich geholt", &[&name]));
                    }
                }
                // The toast goes by itself (Android's flash): longer with "Öffnen" or "Rückgängig".
                if let (Some(said), Some(at)) = (&self.status, self.status_at) {
                    let action = self.last_export.is_some() || self.undo_delete.is_some() || self.tablet.snipped.is_some() || library::shelf_undo(self);
                    if at.elapsed().as_millis() as u64 >= flash_ms(said, action) {
                        self.status = None;
                        self.status_at = None;
                    }
                }
                if self.editing.as_ref().is_some_and(|e| e.dirty && e.last_change.elapsed().as_millis() > 800) {
                    self.save_text(false);
                }
                // Text pages typed in, after a pause (in every pane).
                let typed: Vec<PaneKey> = match &self.screen {
                    Screen::Notebook(s) => s.panes.iter().filter(|o| o.text_page.as_ref().is_some_and(|t| t.dirty && t.last_change.elapsed().as_millis() > 800)).map(|o| o.key).collect(),
                    Screen::Library => Vec::new(),
                };
                for key in typed {
                    self.in_pane(key, |app| app.save_text_page());
                }
                let mut poll = Task::none();
                if !self.offline {
                    if self.sync.is_none() {
                        self.connect_sync();
                    } else {
                        // The library's sync marks follow sooner than the rest.
                        let library = matches!(self.screen, Screen::Library);
                        let every = if library { 4 } else { 10 };
                        if self.devices_at.is_none_or(|t| t.elapsed().as_secs() >= every) {
                            // Asked on another thread: four round trips to the service (each up to
                            // seconds when it is busy) held up the window every 10 s.
                            self.devices_at = Some(Instant::now());
                            let on_screen = match &self.screen {
                                Screen::Notebook(s) => s.notebooks(),
                                Screen::Library => Vec::new(),
                            };
                            let generation = self.guests_gen;
                            poll = Task::perform(
                                async move {
                                    let guests = live::guests();
                                    let leading = leading_in(&on_screen, &guests);
                                    Box::new(Polled { devices: live::devices(), guests, joined: live::joined_all(), waiting: live::waiting(), generation, marks: library.then(live::sync_marks), leading })
                                },
                                Message::Polled,
                            );
                        }
                    }
                }
                // Saves by another process here (the sync service, a second window), each
                // notebook on screen once.
                let shown = match &self.screen {
                    Screen::Notebook(s) => s.notebooks(),
                    Screen::Library => Vec::new(),
                };
                for nb in shown {
                    let now = self.lib.change_stamp(&nb);
                    // Our own background save: everything it merged is in memory already.
                    let ours = crate::saver::own_stamp(&nb) == Some(now);
                    if self.stamps.insert(nb.clone(), now).is_some_and(|before| before != now) && !ours {
                        self.refresh_open(&nb, true, &[]);
                    }
                }
                // Every page of the notebooks on screen read for the search (indexer.rs).
                // pkg G: this app's news, the others', the shared settings.
                let together = crate::together::tick(self);
                let friends = crate::friends::tick(self);
                return Task::batch([poll, self.index_tick(), together, friends]);
            }
            Message::Polled(p) => {
                self.know_devices(p.devices);
                if let Some(m) = p.marks.filter(|_| self.sync.is_some()) {
                    self.sync_marks = m;
                }
                // Not if the guests were looked at afresh meanwhile (an event): this is older.
                if self.sync.is_some() && p.generation == self.guests_gen {
                    self.guests = p.guests;
                    self.set_joined(p.joined);
                    self.waiting = p.waiting;
                    self.leading = p.leading;
                }
            }
            Message::Live(e) => return self.on_live(e),
            Message::OpenBesideOn(device, sheet) => {
                self.page_panel = false;
                self.chrome.menu = None;
                let Some(nb) = self.notebook_id() else { return Task::none() };
                let name = self.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_else(|| "Tablet".into());
                match &self.sync {
                    Some(s) => {
                        s.send(&["open-beside".into(), device, nb, sheet]);
                        self.say(trf("{} zeigt die Seite daneben", &[&name]));
                    }
                    None => self.say(tr("Kein Gerät online: Tablet koppeln (Einstellungen) und n0te dort öffnen")),
                }
            }
            Message::Together(crate::together::Msg::Front) => {
                let friends = crate::friends::front(self);
                return Task::batch([friends, crate::together::update(self, crate::together::Msg::Front)]);
            }
            Message::Together(m) => return crate::together::update(self, m),
            Message::Friends(m) => return crate::friends::update(self, m),
            Message::StartLive => {
                let Some(d) = self.devices.iter().find(|d| d.online).cloned() else {
                    self.say(tr("Kein Gerät online: Tablet koppeln (Einstellungen) und n0te dort öffnen"));
                    return Task::none();
                };
                // Live goes with ★: the tablet opens the main pane's notebook.
                let Screen::Notebook(s) = &self.screen else { return Task::none() };
                let nb = s.pane(s.main).map(|p| p.id.clone()).unwrap_or_default();
                if let Some(s) = &self.sync {
                    s.send(&["open".into(), d.id.clone(), nb]);
                }
                self.live_session = Some(LiveSession { device: d.id, name: d.name.clone(), follow_them: false, they_follow: false });
                self.send_presence_all();
                self.say(trf("Live mit {}: es öffnet das Notizbuch", &[&d.name]));
            }
            Message::StopLive => {
                // pkg G: two views together end with it.
                let _ = crate::together::update(self, crate::together::Msg::Unpair);
                if let (Some(l), Some(s)) = (&self.live_session, &self.sync)
                    && l.they_follow
                {
                    s.send(&["follow".into(), l.device.clone(), "0".into()]);
                }
                self.live_session = None;
                if let Screen::Notebook(s) = &self.screen {
                    for o in &s.panes {
                        o.pages.remote.borrow_mut().clear();
                    }
                }
            }
            Message::RemoteFrame(on) => {
                self.settings.remote_frame = on;
                if let Screen::Notebook(s) = &self.screen {
                    for o in &s.panes {
                        o.pages.show_remote_frame.set(on);
                    }
                }
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::FollowThem(on) => {
                if let Some(l) = &mut self.live_session {
                    // One direction at a time: following them ends them following us.
                    if on && l.they_follow {
                        l.they_follow = false;
                        if let Some(s) = &self.sync {
                            s.send(&["follow".into(), l.device.clone(), "0".into()]);
                        }
                    }
                    l.follow_them = on;
                }
            }
            Message::TheyFollow(on) => {
                if let Some(l) = &mut self.live_session {
                    l.they_follow = on;
                    if on {
                        l.follow_them = false;
                    }
                    if let Some(s) = &self.sync {
                        s.send(&["follow".into(), l.device.clone(), if on { "1".into() } else { "0".into() }]);
                    }
                }
                self.send_presence_all();
            }
            Message::PairStart => match live::request(&["pair-code"]) {
                Ok(code) => {
                    self.pair_qr = iced::widget::qr_code::Data::new(code.as_bytes()).ok();
                    self.pair_code = Some(code);
                }
                Err(e) => self.say(trf("Koppeln: {}", &[&e])),
            },
            Message::PairEnter(t) => self.pair_enter = t,
            Message::PairAccept => {
                let code = self.pair_enter.trim().to_string();
                if code.is_empty() {
                    return Task::none();
                }
                self.say(tr("Kopple …"));
                // Pairing talks to the other device: the window doesn't wait for it.
                return Task::perform(async move { live::request(&["accept", &code]) }, Message::PairAccepted);
            }
            Message::PairAccepted(r) => match r {
                Ok(name) => {
                    self.pair_enter.clear();
                    // The service says "Gekoppelt mit <name> (<id>)".
                    self.say(if name.trim().is_empty() { tr("Gekoppelt").to_string() } else { name.trim().to_string() });
                    self.know_devices(live::devices());
                }
                Err(e) => self.say(trf("Koppeln: {}", &[&e])),
            },
            // A code the camera read closes the panel: a pair code pairs like a pasted one, an
            // invite goes into the join dialog (in the library).
            Message::Scan(m) => match crate::webcam::update(&mut self.scan, m) {
                crate::webcam::Outcome::Nothing => {}
                crate::webcam::Outcome::Pair(code) => {
                    self.pair_enter = code;
                    return self.handle(Message::PairAccept);
                }
                crate::webcam::Outcome::Friend(code) => return crate::friends::take_code(self, code),
                crate::webcam::Outcome::Invite(link) => {
                    self.show_settings = false;
                    let back = if matches!(self.screen, Screen::Library) { Task::none() } else { self.handle(Message::Back) };
                    return Task::batch([back, self.handle(Message::JoinLink(link))]);
                }
            },
            Message::PairToTablet => {
                let Some(code) = self.pair_code.clone().filter(|_| n0bridge_installed()) else { return Task::none() };
                return Task::perform(
                    async move {
                        let to = tablet_target();
                        n0bridge(vec!["clipboard".into(), "set".into(), "--to".into(), to, code]).await
                    },
                    Message::PairSent,
                );
            }
            Message::PairSent(r) => self.say(match r {
                Ok(_) => tr("Code ist in der Tablet-Zwischenablage: dort n0te → Einstellungen → LAPTOP KOPPELN").to_string(),
                Err(e) => trf("Senden fehlgeschlagen: {}", &[&e]),
            }),
            Message::ShowShare(on) => {
                self.share = if on {
                    let nb = self.notebook_id().unwrap_or_default();
                    Some(live::invites().into_iter().filter(|i| i.notebook == nb).collect())
                } else {
                    None
                };
                // The open invite as a QR code (scan with the tablet / phone).
                self.share_qr = self.share.as_ref().and_then(|v| v.iter().find(|i| Some(i.id.as_str()) == self.invite_open.as_deref() && !i.revoked)).and_then(|i| iced::widget::qr_code::Data::new(i.link.as_bytes()).ok());
                // 1.0: no window any more; the guests and invite menus show the links.
                crate::guests::refresh(self);
            }
            Message::Quellen(m) => return self.on_quellen(m),
            Message::ShowHistory(on) => {
                self.history = if on {
                    let nb = self.notebook_id().unwrap_or_default();
                    match live::request(&["history", &nb]) {
                        Ok(out) => Some(
                            out.lines()
                                .filter_map(|l| {
                                    let mut it = l.splitn(2, ' ');
                                    let at = it.next()?.parse::<u64>().ok()?;
                                    Some((at, it.next().unwrap_or_default().trim().to_string()))
                                })
                                .collect(),
                        ),
                        Err(e) => {
                            self.say(trf("Verlauf: {}", &[&e]));
                            None
                        }
                    }
                } else {
                    None
                };
            }
            Message::Restore(at) => {
                let nb = self.notebook_id().unwrap_or_default();
                match live::request(&["restore", &nb, &at.to_string()]) {
                    Ok(out) => {
                        self.history = None;
                        let id = out.rsplit(' ').next().unwrap_or_default().to_string();
                        self.refresh();
                        if self.entries.iter().any(|e| e.id == id) {
                            let _ = self.open(&id);
                        }
                        self.say(tr("Früherer Stand als neues Notizbuch wiederhergestellt (das aktuelle bleibt unverändert)"));
                    }
                    Err(e) => self.say(trf("Wiederherstellen: {}", &[&e])),
                }
            }
            Message::Invite(rw, days) => {
                let Some(nb) = self.notebook_id() else { return Task::none() };
                let days = days.to_string();
                let mut args = vec!["invite", nb.as_str()];
                if rw {
                    args.push("--rw");
                }
                if self.invite_person {
                    args.push("--person");
                }
                if days != "0" {
                    args.push("--days");
                    args.push(&days);
                }
                match live::request(&args) {
                    Ok(link) => {
                        self.say(tr("Einladung erstellt und kopiert"));
                        // The new link opens (its QR code shows).
                        self.invite_open = live::invites().into_iter().find(|i| i.link == link).map(|i| i.id);
                        let _ = self.handle(Message::ShowShare(true));
                        return iced::clipboard::write(link);
                    }
                    Err(e) => self.say(trf("Einladen: {}", &[&e])),
                }
            }
            Message::InvitePerson(on) => self.invite_person = on,
            Message::LeaveShared(invite) => {
                if let Err(e) = live::request(&["leave", &invite]) {
                    self.say(trf("Entfernen: {}", &[&e]));
                }
                self.refresh_guests();
            }
            Message::SetRole(id, write) => {
                match live::request(&["set-role", &id, if write { "write" } else { "read" }]) {
                    Ok(_) => self.say(if write { tr("Gäste dürfen jetzt mitschreiben") } else { tr("Gäste dürfen jetzt nur lesen") }),
                    Err(e) => self.say(trf("Rechte: {}", &[&e])),
                }
                return self.handle(Message::ShowShare(true));
            }
            Message::GuestFrames(on) => {
                self.settings.guest_frames = on;
                if self.persist_settings {
                    self.settings.save();
                }
                if !on && let Screen::Notebook(s) = &self.screen {
                    let names: Vec<String> = self.guests.iter().map(|g| g.name.clone()).collect();
                    for o in &s.panes {
                        o.pages.remote.borrow_mut().retain(|m| !names.contains(&m.name));
                    }
                }
            }
            Message::ShareView(on) => {
                self.settings.share_view = on;
                if self.persist_settings {
                    self.settings.save();
                }
                if let Some(s) = &self.sync {
                    s.send(&["share-view".to_string(), if on { "on" } else { "off" }.to_string()]);
                }
            }
            Message::JoinReady(id, ready) => {
                self.refresh();
                self.refresh_guests();
                if ready {
                    let _ = self.open(&id);
                    self.say(tr("Beigetreten"));
                } else {
                    // It opens by itself once it arrives (unless something else is open then).
                    self.join_open = Some(id);
                    self.say(tr("Beigetreten — das Notizbuch kommt, sobald der Besitzer erreichbar ist"));
                }
            }
            Message::Summon(device) => {
                // To where I look in this notebook (the main pane's view when it shows it twice).
                let Some(nb) = self.notebook_id() else { return Task::none() };
                let Some((sheet, r)) = self.view_in(&nb) else { return Task::none() };
                let mut args: Vec<String> = vec!["summon".into(), nb, sheet];
                args.extend(r.iter().map(|x| format!("{x:.1}")));
                if let Some(d) = &device {
                    args.push(d.clone());
                }
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                match live::request(&refs) {
                    Ok(_) => self.say(match &device {
                        Some(d) => trf("{} kommt zu dir", &[&self.guests.iter().find(|g| &g.device == d).map(|g| g.name.clone()).unwrap_or_else(|| tr("Der Gast").into())]),
                        None => tr("Alle Gäste kommen zu dir").into(),
                    }),
                    Err(e) => self.say(trf("Holen: {}", &[&e])),
                }
            }
            Message::JumpTo(device) => {
                if let Some((sheet, r)) = self.last_views.get(&device).cloned() {
                    self.look_at(&sheet, r);
                } else {
                    self.say(tr("Diese Ansicht ist gerade nicht bekannt"));
                }
            }
            Message::FollowHost(on) => {
                let nb = self.notebook_id().unwrap_or_default();
                let owner = self.joined.iter().find(|j| j.notebook == nb).map(|j| j.owner.clone());
                self.follow_host = if on { owner } else { None };
                if let Some(d) = self.follow_host.clone()
                    && let Some((sheet, r)) = self.last_views.get(&d).cloned()
                    && let Some(key) = self.pane_showing(&nb)
                {
                    self.in_pane(key, |app| app.look_at(&sheet, r));
                }
            }
            Message::FollowGuest(device, on) => {
                self.follow_host = on.then(|| device.clone());
                if let Some((sheet, r)) = self.last_views.get(&device).cloned().filter(|_| on)
                    && let Some(key) = self.notebook_id().and_then(|nb| self.pane_showing(&nb))
                {
                    self.in_pane(key, |app| app.look_at(&sheet, r));
                }
            }
            Message::Lead(guest, on) => {
                let Some(nb) = self.notebook_id() else { return Task::none() };
                let mut args = vec!["lead", nb.as_str(), if on { "on" } else { "off" }];
                args.extend(guest.as_deref());
                match live::request(&args) {
                    Ok(_) => {
                        let (all, one) = self.leading.entry(nb.clone()).or_default();
                        match &guest {
                            None => *all = on,
                            Some(g) => {
                                one.retain(|x| x != g);
                                if on {
                                    one.push(g.clone());
                                }
                            }
                        }
                        let name = guest.as_ref().map(|g| self.guests.iter().find(|x| &x.device == g).map(|x| x.name.clone()).unwrap_or_else(|| tr("Der Gast").into()));
                        self.say(match (name, on) {
                            (Some(n), true) => trf("{} folgt dir", &[&n]),
                            (Some(n), false) => trf("{} folgt dir nicht mehr", &[&n]),
                            (None, true) => tr("Alle folgen dir").into(),
                            (None, false) => tr("Alle folgen dir nicht mehr").into(),
                        });
                        // Where this view is, right away.
                        if on {
                            self.send_presence_all();
                        }
                    }
                    Err(e) => self.say(trf("Folgen lassen: {}", &[&e])),
                }
            }
            Message::ToggleInvite(id) => {
                self.invite_open = if self.invite_open.as_deref() == Some(id.as_str()) { None } else { Some(id) };
                return self.handle(Message::ShowShare(true));
            }
            Message::Admit(device, yes) => {
                if let Err(e) = live::request(&[if yes { "admit" } else { "deny" }, &device]) {
                    self.say(trf("Einlass: {}", &[&e]));
                }
                self.refresh_guests();
                // (From the guests panel, or the library's strip: only an open panel shows anew.)
                if self.share.is_some() {
                    return self.handle(Message::ShowShare(true));
                }
            }
            Message::RemoveGuest(device) => {
                if self.removing.as_deref() != Some(device.as_str()) {
                    self.removing = Some(device);
                    return Task::none();
                }
                self.removing = None;
                let name = self.guests.iter().find(|g| g.device == device).map(|g| g.name.clone()).unwrap_or_else(|| tr("Der Gast").into());
                match live::request(&["remove-guest", &device]) {
                    Ok(_) => self.say(trf("{} ist entfernt und kommt mit dem Link nicht mehr herein", &[&name])),
                    Err(e) => self.say(trf("Entfernen: {}", &[&e])),
                }
                self.refresh_guests();
                return self.handle(Message::ShowShare(true));
            }
            Message::AllowAgain(invite, device) => {
                if let Err(e) = live::request(&["allow-again", &invite, &device]) {
                    self.say(trf("Zulassen: {}", &[&e]));
                }
                return self.handle(Message::ShowShare(true));
            }
            Message::SetExpiry(invite, days) => {
                if let Err(e) = live::request(&["set-expiry", &invite, &days.to_string()]) {
                    self.say(trf("Ablauf: {}", &[&e]));
                }
                return self.handle(Message::ShowShare(true));
            }
            Message::SetInviteOptions(invite, approve, single) => {
                let mut args = vec!["set-options", invite.as_str()];
                if approve {
                    args.push("--approve");
                }
                if single {
                    args.push("--single");
                }
                if let Err(e) = live::request(&args) {
                    self.say(trf("Einladung: {}", &[&e]));
                }
                return self.handle(Message::ShowShare(true));
            }
            Message::SetPin(invite, on) => {
                let pin = if on { new_pin() } else { "off".into() };
                if let Err(e) = live::request(&["set-pin", &invite, &pin]) {
                    self.say(format!("PIN: {e}"));
                }
                return self.handle(Message::ShowShare(true));
            }
            Message::Revoke(id) => {
                match live::request(&["revoke", &id]) {
                    Ok(_) => self.say(tr("Widerrufen: der Gast ist getrennt")),
                    Err(e) => self.say(trf("Widerrufen: {}", &[&e])),
                }
                return self.handle(Message::ShowShare(true));
            }
            Message::CopyText(t) => {
                self.say(tr("Kopiert"));
                return iced::clipboard::write(t);
            }
            Message::StartJoin => {
                // 1.0: a link in the clipboard shows at once (what it says, guests.rs).
                self.joining = Some(String::new());
                self.guest_ui.join = None;
                self.guest_ui.join_typing = true;
                return iced::clipboard::read().map(|t| Message::Guests(crate::guests::Msg::JoinClip(t)));
            }
            Message::CancelJoin => {
                self.joining = None;
                self.join_pin = None;
            }
            Message::JoinLink(l) => {
                self.joining = Some(l);
                crate::guests::join_changed(self);
            }
            Message::Ios(e) => {
                return match e {
                    crate::ios::Event::Link(l) => self.handle(Message::HandedOver(l)),
                    crate::ios::Event::File(p) => self.handle(Message::FileDropped(p)),
                    crate::ios::Event::PencilTap(a) => self.pencil_tap(a),
                    // The view lays out around it (`ios::insets`); this message redraws.
                    crate::ios::Event::Keyboard(_) => Task::none(),
                    // A folder picked for the cloud (iCloud Drive): connect it with its bookmark.
                    crate::ios::Event::Folder { path, bookmark, name } => self.handle(Message::Cloud(crate::cloud_ui::Msg::Do(vec!["connect".into(), "folder".into(), path, bookmark, name]))),
                };
            }
            Message::PickFiles => crate::ios::pick_files(),
            Message::Tour(step) => return self.tour(step),
            Message::WindowSize(size) => self.window = size,
            Message::HandedOver(l) if crate::handover::file_in(&l).is_some() => {
                // A .n0te file double-clicked while n0te runs: as if dropped on the window.
                let p = crate::handover::file_in(&l).unwrap_or_default();
                return Task::batch([self.handle(Message::FileDropped(p)), iced::window::latest().and_then(iced::window::gain_focus)]);
            }
            Message::HandedOver(l) if crate::friends::code_in(&l).is_some() => {
                return Task::batch([crate::friends::take_code(self, l), iced::window::latest().and_then(iced::window::gain_focus)]);
            }
            Message::HandedOver(l) => {
                // The join dialog is the library's: an invite link opened while a notebook is
                // open goes there (what is open is saved and closed).
                let back = if matches!(self.screen, Screen::Notebook(_)) { self.handle(Message::Back) } else { Task::none() };
                self.joining = Some(l);
                crate::guests::join_changed(self);
                return Task::batch([back, iced::window::latest().and_then(iced::window::gain_focus)]);
            }
            Message::JoinPin(p) => self.join_pin = Some(p.chars().filter(char::is_ascii_digit).take(8).collect()),
            Message::Join => {
                let link = self.joining.take().unwrap_or_default();
                // The link itself, also out of a pasted sentence or its web form.
                let link = crate::invite_in(&link).unwrap_or(link);
                let pin = self.join_pin.take().filter(|p| !p.is_empty());
                self.join_busy = Some(tr("Verbinde mit dem Besitzer …").into());
                // Off the UI thread: with approval the owner may take a while to let us in.
                return Task::perform(
                    async move {
                        let mut args = vec!["join".to_string(), link.trim().to_string()];
                        if let Some(p) = pin {
                            args.extend(["--pin".to_string(), p]);
                        }
                        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                        let r = live::request(&refs);
                        (link, r)
                    },
                    |(link, r)| Message::Joined(link, r),
                );
            }
            Message::Joined(link, r) => {
                self.join_busy = None;
                match r {
                    Err(e) if e.contains("PIN") => {
                        // The invite has a PIN: the field shows, then join again.
                        self.joining = Some(link);
                        self.join_pin = Some(String::new());
                        self.say(if e.contains("falsch") { tr("Die PIN stimmt nicht") } else { tr("Diese Einladung braucht eine PIN") });
                    }
                    Ok(out) => {
                        let id = out.rsplit(' ').next().unwrap_or_default().to_string();
                        self.say(tr("Lade das Notizbuch vom Besitzer …"));
                        // It arrives in the background: open it once it is here (opening it at
                        // once found nothing), waiting at most 45 s.
                        let root = self.lib.root().to_path_buf();
                        return Task::perform(
                            async move {
                                let until = Instant::now() + std::time::Duration::from_secs(45);
                                let mut ready = false;
                                while !ready && Instant::now() < until {
                                    ready = Library::open(&root).and_then(|l| l.load_notebook(&id)).map(|nb| nb.sheet_count() > 0).unwrap_or(false);
                                    if !ready {
                                        std::thread::sleep(std::time::Duration::from_millis(400));
                                    }
                                }
                                (id, ready)
                            },
                            |(id, ready)| Message::JoinReady(id, ready),
                        );
                    }
                    Err(e) => self.say(trf("Beitreten: {}", &[&e])),
                }
            }
            Message::OpenPalette => {
                self.palette = Some((String::new(), 0));
                return iced::widget::operation::focus(palette::input_id());
            }
            Message::ClosePalette => self.palette = None,
            Message::PaletteQuery(q) => self.palette = Some((q, 0)),
            Message::PaletteMove(d) => {
                let n = self.palette_items().len().max(1) as i32;
                if let Some((_, sel)) = &mut self.palette {
                    *sel = ((*sel as i32 + d).rem_euclid(n)) as usize;
                }
            }
            Message::PaletteRun(i) => {
                let Some((_, sel)) = self.palette.clone() else { return Task::none() };
                let items = self.palette_items();
                let Some(it) = items.get(i.unwrap_or(sel)).cloned() else { return Task::none() };
                self.palette = None;
                return self.run(it.cmd);
            }
            Message::ShowHelp(on) => self.show_help = on,
            Message::ShowSettings(on) => {
                self.show_settings = on;
                if on {
                    return crate::settings_ui::opened(self);
                }
            }
            Message::SettingsUi(m) => return crate::settings_ui::update(self, m),
            Message::Laser(m) => crate::laser_ui::update(self, m),
            Message::Guests(m) => return crate::guests::update(self, m),
            Message::Hold(m) => return crate::hold::update(self, m),
            Message::Bar(m) => return crate::bar_editor::update(self, m),
            Message::BarUse(m) => return self.on_bar(m),
            Message::Shared(m) => return crate::shared_page::update(self, m),
            Message::Cloud(m) => return crate::cloud_ui::update(self, m),
            Message::Me(m) => return crate::me::update(self, m),
            Message::DiagTick => {
                crate::cloud_ui::diag_tick(self);
                if let Some(id) = self.diag_window {
                    return iced::window::screenshot(id).map(Message::DiagShot);
                }
            }
            Message::DiagShot(shot) => crate::cloud_ui::diag_frame(shot),
            Message::SetTheme(id) => {
                self.settings.theme = id.to_string();
                if self.persist_settings { self.settings.save(); }
                theme::set_theme(id);
                self.reopen();
            }
            Message::Workshop(m) => return crate::workshop::update(self, m),
            Message::DesignPick => self.design_key.clear(),
            Message::BackdropPick => {
                return Task::perform(crate::dialogs::off_thread(|| crate::dialogs::pick_files(tr("Eigenes Bild wählen"), &[(tr("Bilder"), &crate::images::EXTENSIONS[..])], false)), Message::BackdropPicked);
            }
            Message::BackdropPicked(files) => {
                if let Some(path) = files.into_iter().next() {
                    if let Err(e) = crate::looks::set_picture(&theme::p().id, &path) {
                        self.say(trf("Speichern ging nicht: {}", &[&e]));
                    }
                }
            }
            Message::BackdropRemove => {
                let _ = std::fs::remove_file(crate::looks::picture_path(&theme::p().id));
            }
            Message::FolderDesign(folder, design) => {
                let rules = n0te_core::design_pick::parse_folders(&self.settings.folder_rules);
                let rules = n0te_core::design_pick::set_folder(&rules, &folder, Some(design.as_str()));
                self.settings.folder_rules = n0te_core::design_pick::format_folders(&rules);
                if self.persist_settings { self.settings.save(); }
            }
            Message::DesignPrompt => {
                self.say(tr("KI-Anleitung kopiert: in einen KI-Chat einfügen und beschreiben, wie n0te aussehen soll"));
                return iced::clipboard::write(n0te_core::design::ai_prompt(crate::i18n::lang() == crate::i18n::Lang::En));
            }
            Message::DesignPaste => return iced::clipboard::read().map(Message::DesignText),
            Message::DesignText(text) => match text.filter(|t| !t.trim().is_empty()) {
                None => self.say(tr("Die Zwischenablage ist leer")),
                Some(t) => {
                    self.design_read = Some(DesignRead::read(t));
                    self.show_settings = true;
                }
            },
            Message::DesignSave(apply) => {
                if let Some(DesignRead::Ok { design, .. }) = self.design_read.take() {
                    let mut d = design;
                    d.id = n0te_core::design::free_id(&d, &n0te_core::design::load_dir(&self.designs_dir));
                    match n0te_core::design::save(&self.designs_dir, &d) {
                        Ok(_) => {
                            theme::load_imported(&self.designs_dir);
                            let saved = theme::imported().into_iter().find(|t| t.id == d.id);
                            match saved {
                                Some(t) if apply => return self.handle(Message::SetTheme(t.id.as_str())),
                                _ => self.say(trf("„{}“ gespeichert", &[&d.name])),
                            }
                        }
                        Err(e) => self.say(trf("Speichern ging nicht: {}", &[&e])),
                    }
                }
            }
            Message::DesignDiscard => self.design_read = None,
            Message::DesignCopy(id) => {
                if let Some(t) = theme::all().into_iter().find(|t| t.id == id) {
                    self.say(tr("Design kopiert: auf dem Tablet unter Einstellungen › Design › Aus Zwischenablage einfügen"));
                    return iced::clipboard::write(t.json.clone());
                }
            }
            Message::DesignShare(id) => {
                if let Some(t) = theme::all().into_iter().find(|t| t.id == id) {
                    let path = free_path(&self.export_dir, &format!("n0te-Design {}", t.title()), "json");
                    match n0te_core::store::write_atomic(&path, t.json.as_bytes()) {
                        Ok(()) => {
                            self.say(trf("Design gespeichert: {}", &[&path.display()]));
                            // "Öffnen": its folder (the file opens in n0te's import); on the iPad the share sheet.
                            self.last_export = Some(if cfg!(target_os = "ios") { path.clone() } else { path.parent().map(Path::to_path_buf).unwrap_or(path) });
                        }
                        Err(e) => self.say(trf("Speichern ging nicht: {}", &[&e])),
                    }
                }
            }
            Message::DesignDelete(id) => self.design_deleting = id,
            Message::DesignDeleteConfirmed(id) => {
                self.design_deleting = None;
                if let Err(e) = n0te_core::design::remove(&self.designs_dir, &id) {
                    self.say(trf("Löschen ging nicht: {}", &[&e]));
                }
                theme::load_imported(&self.designs_dir);
                if theme::p().id == id {
                    return self.handle(Message::SetTheme("nothing"));
                }
            }
            Message::CrashCopy => {
                if let Some(report) = self.crash.take() {
                    crate::crash::mark_seen(&crate::crash::dir());
                    self.say(tr("Bericht kopiert"));
                    return iced::clipboard::write(report);
                }
            }
            Message::CrashReport => {
                if let Some(report) = self.crash.take() {
                    crate::crash::mark_seen(&crate::crash::dir());
                    let _ = n0te_platform::open_path(crate::crash::issue_url(&report));
                    self.say(tr("Bericht kopiert: im Browser einfügen"));
                    return iced::clipboard::write(report);
                }
            }
            Message::CrashDismiss => {
                self.crash = None;
                crate::crash::mark_seen(&crate::crash::dir());
            }
            Message::DecorShow(on) => {
                self.settings.decor = on;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::DecorMotion(on) => {
                self.settings.decor_motion = on;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::OpenLink(hit) => match hit {
                crate::pages::LinkHit::Sheet { sheet_id } => {
                    // Beside, in the other pane (the split opens with this notebook), when set;
                    // with another notebook beside it isn't replaced for a link: here.
                    let beside = self.settings.links_beside
                        && matches!(&self.screen, Screen::Notebook(s) if s.other(s.key()).is_none_or(|o| s.pane(o).is_some_and(|p| p.id == s.id)));
                    if beside && let Screen::Notebook(s) = &self.screen {
                        let id = s.id.clone();
                        let task = self.open_beside(&id, Some(sheet_id));
                        self.say(tr("Daneben geöffnet").to_string());
                        return task;
                    }
                    if let Some(o) = self.pane() {
                        self.link_back.push((o.key, o.camera));
                        if self.link_back.len() > 20 {
                            self.link_back.remove(0);
                        }
                    }
                    self.reveal(&sheet_id, [0.0, 0.0, 0.0, 0.0]);
                    self.say(tr("Alt+← springt zurück").to_string());
                }
                // A web page beside the notebook, in n0te, when links open beside.
                crate::pages::LinkHit::Uri(u) if self.settings.links_beside && n0te_core::webshare::is_web(&u) && matches!(self.screen, Screen::Notebook(_)) => return self.open_web(&u),
                crate::pages::LinkHit::Uri(u) => {
                    // Only web and mail links leave n0te (never files or programs).
                    let lower = u.to_ascii_lowercase();
                    if lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:") {
                        // (Tests have no service and open nothing outside.)
                        if !self.offline {
                            let _ = n0te_platform::open_path(&u);
                        }
                        self.say(trf("Öffne {}", &[&u]));
                    } else {
                        self.say(trf("Link nicht geöffnet: {}", &[&u]));
                    }
                }
            },
            Message::Web(m) => return self.on_web(m),
            Message::LinkBack => {
                if let Some((key, cam)) = self.link_back.pop()
                    && let Screen::Notebook(s) = &mut self.screen
                    && let Some(o) = s.pane_mut(key)
                {
                    o.camera = o.pages.clamp(cam);
                }
            }
            Message::LinksBeside(on) => {
                self.settings.links_beside = on;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::ManyPanes(on) => {
                self.settings.many_panes = on;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::PdfChapters(on) => {
                self.settings.pdf_chapters = on;
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::FormulaCenter(on) => {
                self.settings.formula_center = on;
                crate::settings::FORMULA_CENTER.store(on, std::sync::atomic::Ordering::Relaxed);
                if self.persist_settings {
                    self.settings.save();
                }
            }
            Message::SetRowGap(v) => {
                self.settings.row_gap = v;
                if self.persist_settings { self.settings.save(); }
                self.relayout_all();
            }
            Message::SetSideGap(v) => {
                self.settings.side_gap = v;
                if self.persist_settings { self.settings.save(); }
                self.relayout_all();
            }
            Message::OpenTextPage(sheet, docked) => return self.open_text_page(&sheet, docked),
            Message::CloseTextPage => self.close_text_page(),
            Message::Blocks(m) => {
                if let Some(t) = self.pane_mut().and_then(|o| o.text_page.as_mut()) {
                    let task = t.doc.update(m).map(Message::Blocks);
                    if t.doc.to_markdown() != t.saved {
                        t.dirty = true;
                        t.last_change = Instant::now();
                    }
                    return task;
                }
            }
            Message::NewTextPage => {
                let Some(o) = self.pane() else { return Task::none() };
                let current = o.pages.current_number(&o.camera);
                let node = o.pages.index_of_number(current).map(|i| o.pages.pages[i].placed.node.clone());
                let (parent, index) = pdf::position_after(&o.nb, node.as_deref());
                let spec = SheetSpec::a4(Background::Text);
                match o.nb.add_sheet(parent.as_deref(), index, &spec) {
                    Ok((_, sheet)) => {
                        let saved = self.lib.save_notebook(&o.nb);
                        self.report_save(saved);
                        self.relayout();
                        if let Some(o) = self.pane_mut()
                            && let Some(i) = o.pages.page_of_sheet(&sheet)
                        {
                            o.camera = o.pages.camera_for(i, &o.camera);
                        }
                        return self.open_text_page(&sheet, false);
                    }
                    Err(e) => self.say(trf("Textseite: {}", &[&e])),
                }
            }
            Message::SearchQuery(q) => {
                let Some(search) = self.search_mut() else { return Task::none() };
                search.query = q;
                if !search.active() {
                    search.clear();
                    return Task::none();
                }
                search.stale = false;
                return self.search_soon();
            }
            Message::SearchDue(n) => {
                if self.pane().is_some_and(|o| n == o.search.typed && o.search.active()) {
                    return self.start_search();
                }
            }
            Message::Found(generation, query, found) => {
                let list = self.ids().list();
                // pkg2 V: the videos' transcripts, chapters and marks too.
                let videos = crate::video::search(self, &query);
                let Some(search) = self.search_mut() else { return Task::none() };
                search.videos = videos;
                if let Some(pages) = found
                    && generation == search.latest.load(std::sync::atomic::Ordering::Relaxed)
                {
                    search.busy = false;
                    let other_words = search.found.as_ref().is_none_or(|(q, _)| *q != query);
                    search.found = Some((query, pages));
                    // New words: the list starts at the top (the same search again stays put).
                    if other_words {
                        return iced::widget::operation::snap_to(list, iced::widget::operation::RelativeOffset::START);
                    }
                }
            }
            Message::SearchSubmit => {
                let first = self.pane().and_then(|o| o.search.hits().next().map(|(p, h)| (p.sheet_id.clone(), [h.x0, h.y0, h.x1, h.y1])));
                if let Some((sheet, r)) = first {
                    self.reveal(&sheet, r);
                }
            }
            Message::SearchClear => {
                if let Some(search) = self.search_mut() {
                    search.clear();
                }
            }
            Message::FocusSearch => {
                let input = self.ids().input();
                if let Some(o) = self.pane_mut() {
                    o.sidebar = true;
                    // What was searched before is selected: typing replaces it.
                    return iced::widget::operation::focus(input.clone()).chain(iced::widget::operation::select_all(input));
                }
                if self.shelf.selected.is_none() && self.shelf.dialog.is_none() {
                    let id = crate::shelf::search_id();
                    return iced::widget::operation::focus(id.clone()).chain(iced::widget::operation::select_all(id));
                }
            }
            Message::Reveal(sheet, r) => self.reveal(&sheet, r),
            Message::Headings(nb, read) => {
                self.headings_reading = false;
                if matches!(&self.screen, Screen::Notebook(s) if s.shows(&nb)) {
                    self.headings.extend(read);
                }
            }
            Message::ToggleNotes => {
                if self.pane().and_then(|o| o.text_page.as_ref()).is_some_and(|t| t.docked) {
                    self.close_text_page();
                } else {
                    return self.open_notes(true);
                }
            }
            Message::EditPlot(sheet, id) => return self.edit_plot(&sheet, &id),
            Message::InsertPlot => return self.insert_plot(),
            Message::Shelf(m) => {
                // The query changed: the content is searched too (libsearch.rs).
                let before = self.shelf.query.trim().to_string();
                let task = self.on_shelf(m);
                return if self.shelf.query.trim() != before { Task::batch([task, self.content_typed()]) } else { task };
            }
            Message::Outline(m) => return self.on_outline(m),
            Message::Pane(key, m) => return self.in_pane(key, |app| app.handle(*m)).map(|task| split::routed(key, task)).unwrap_or_else(Task::none),
            Message::Activate(key) => self.activate(key),
            Message::Split(m) => return self.on_split(m),
            Message::Plot(m) => {
                use crate::plots::Reply;
                // The panel belongs to the pane it was opened in.
                if matches!(&self.screen, Screen::Notebook(s) if s.key() != self.plot_pane && s.index(self.plot_pane).is_some()) {
                    let key = self.plot_pane;
                    return self.handle(Message::Pane(key, Box::new(Message::Plot(m))));
                }
                let Some(e) = &mut self.plot_edit else { return Task::none() };
                match e.update(m) {
                    Reply::None => {}
                    Reply::Focus(id, at) => return crate::plots::focus(id, at),
                    Reply::Select(id, from, to) => return crate::plots::select(id, from, to),
                    Reply::Cancel => self.plot_edit = None,
                    Reply::Delete => {
                        if let Some(e) = self.plot_edit.take()
                            && self.edit_sheet(&e.sheet_id, |s| s.remove(std::slice::from_ref(&e.original.id)))
                        {
                            self.say(tr("Koordinatensystem gelöscht"));
                        }
                    }
                    Reply::Apply(p) => {
                        if let Some(e) = self.plot_edit.take()
                            && p != e.original
                        {
                            let mut gone = false;
                            self.edit_sheet(&e.sheet_id, |s| {
                                gone = !s.plots().iter().any(|q| q.id == p.id);
                                if gone {
                                    return Err(n0te_core::Error::NotFound(p.id.clone()));
                                }
                                s.set_plot(&p)
                            });
                            if gone {
                                self.say(tr("Das Koordinatensystem wurde inzwischen auf einem anderen Gerät gelöscht"));
                            }
                        }
                    }
                }
            }
        }
        Task::none()
    }

    /// The paper a sheet shows under its ink (boards: dots; PDF pages: none of ours).
    fn paper_of(&self, sheet_id: &str) -> (Background, f32) {
        let Screen::Notebook(o) = &self.screen else { return (Background::Blank, 0.0) };
        match o.pages.pages.iter().map(|p| &p.placed).find(|p| p.sheet_id == sheet_id) {
            Some(p) if p.is_board() => (Background::Dots, p.spec.spacing),
            Some(p) if p.spec.pdf.is_some() => (Background::Blank, 0.0),
            Some(p) => (p.spec.background, p.spec.spacing),
            None => (Background::Blank, 0.0),
        }
    }

    /// Opens the panel for a plot (as stored now), the cursor in its input line.
    fn edit_plot(&mut self, sheet_id: &str, plot_id: &str) -> Task<Message> {
        if self.read_only() {
            self.say(tr("Nur lesen: Koordinatensysteme ändert, wer dich eingeladen hat"));
            return Task::none();
        }
        self.finish_text();
        let Some(nb) = self.notebook_id() else { return Task::none() };
        // n0te Tablet: as kept open here (its file may still be on its way).
        let plots = if crate::mode() == crate::Mode::Tablet { self.tablet_sheet(&nb, sheet_id).map(|s| s.plots()) } else { self.lib.load_sheet(&nb, sheet_id).ok().map(|s| s.plots()) };
        let Some(plot) = plots.and_then(|p| p.into_iter().find(|p| p.id == plot_id)) else { return Task::none() };
        let paper = self.paper_of(sheet_id);
        self.plot_edit = Some(crate::plots::Editor::new(sheet_id, plot, paper));
        self.plot_pane = self.pane().map(|o| o.key).unwrap_or_default();
        crate::plots::focus(crate::plots::input_id(), None)
    }

    /// A new coordinate system in the middle of the view, on the page there (else the current
    /// one), stored at once; its panel opens with the cursor in the input line.
    fn insert_plot(&mut self) -> Task<Message> {
        if self.read_only() {
            self.say(tr("Nur lesen: einfügen kann, wer dich eingeladen hat"));
            return Task::none();
        }
        self.finish_text();
        let Screen::Notebook(o) = &self.screen else { return Task::none() };
        let c = o.camera;
        let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
        let Some(page) = o.pages.sheet_at(cx, cy).or_else(|| o.pages.index_of_number(o.pages.current_number(&c)).map(|i| &o.pages.pages[i].placed)) else { return Task::none() };
        if page.spec.background == Background::Text && !page.is_board() {
            self.say(tr("Auf einer Textseite geht das nicht: Koordinatensysteme gehören auf Papierseiten"));
            return Task::none();
        }
        let sheet_id = page.sheet_id.clone();
        let (pw, ph) = (page.rect.width(), page.rect.height());
        let (cx, cy) = (cx - page.rect.x0, cy - page.rect.y0);
        let paper = self.paper_of(&sheet_id);
        let mut plot = crate::plots::fresh(cx, cy, pw, ph, paper.0, paper.1);
        let mut id = String::new();
        if !self.edit_sheet(&sheet_id, |s| {
            id = s.add_plot(&plot)?;
            Ok(())
        }) {
            return Task::none();
        }
        plot.id = id;
        self.plot_edit = Some(crate::plots::Editor::new(&sheet_id, plot, paper));
        self.plot_pane = self.pane().map(|o| o.key).unwrap_or_default();
        crate::plots::focus(crate::plots::input_id(), None)
    }

    /// Changes a sheet of the open notebook and stores it (it syncs from there); false if it
    /// didn't work (said in the status bar).
    pub(crate) fn edit_sheet(&mut self, sheet_id: &str, f: impl FnOnce(&Sheet) -> n0te_core::Result<()>) -> bool {
        if self.read_only() {
            self.say(tr("Nur lesen: ändern kann, wer dich eingeladen hat"));
            return false;
        }
        let Some(nb) = self.notebook_id() else { return false };
        // n0te Tablet changes its pages through the copies it keeps open: the edit is one step
        // of its undo, and the page's background saves stay in order.
        if crate::mode() == crate::Mode::Tablet {
            let changed = self.edit_kept(&nb, sheet_id, f);
            if changed {
                self.remember(crate::tablet::Edit::Sheet(nb, sheet_id.to_string()));
            }
            return changed;
        }
        let sheet = match self.lib.load_sheet(&nb, sheet_id) {
            Ok(s) => s,
            Err(e) => {
                self.say(trf("Seite nicht lesbar: {}", &[&e]));
                return false;
            }
        };
        if let Err(e) = f(&sheet) {
            self.say(trf("Nicht geändert: {}", &[&e]));
            return false;
        }
        self.store_sheet(&nb, sheet_id, &sheet);
        true
    }

    /// What the last message left to do in the background: headings to read (one read at a
    /// time, the notebooks on screen in turn; what comes due meanwhile waits for the next), a
    /// search to run again in a pane.
    fn background(&mut self) -> Vec<Task<Message>> {
        let mut out = Vec::new();
        let Screen::Notebook(s) = &self.screen else { return out };
        if !self.headings_reading {
            for id in s.notebooks() {
                let Some(due) = self.headings_due.remove(&id).filter(|d| !d.is_empty()) else { continue };
                let Some(o) = s.panes.iter().find(|o| o.id == id) else { continue };
                let sheets: Vec<String> = o
                    .nb
                    .outline(true)
                    .into_iter()
                    .filter_map(|r| match r {
                        OutlineRow::Sheet { sheet_id, .. } => Some(sheet_id),
                        OutlineRow::Group { .. } => None,
                    })
                    .filter(|s| due.all || due.sheets.contains(s) || !self.headings.contains_key(s))
                    .collect();
                if !sheets.is_empty() {
                    self.headings_reading = true;
                    let root = self.lib.root().to_path_buf();
                    out.push(Task::perform(
                        async move {
                            let read = search::read_headings(&root, &id, &sheets);
                            (id, read)
                        },
                        |(nb, read)| Message::Headings(nb, read),
                    ));
                    break;
                }
            }
        }
        let stale: Vec<PaneKey> = s.panes.iter().filter(|o| o.search.stale && o.search.active()).map(|o| o.key).collect();
        for key in stale {
            let soon = self.in_pane(key, |app| {
                if let Some(search) = app.search_mut() {
                    search.stale = false;
                }
                app.search_soon()
            });
            if let Some(task) = soon {
                out.push(split::routed(key, task));
            }
        }
        out
    }

    /// Sheets of notebook `nb` changed (None: maybe all; empty: the notebook's pages): their
    /// headings are read again, new sheets' too, and a search in a pane showing it runs again.
    pub(crate) fn changed(&mut self, nb: &str, sheets: Option<&[String]>) {
        let due = self.headings_due.entry(nb.to_string()).or_default();
        match sheets {
            Some(s) => due.sheets.extend(s.iter().cloned()),
            None => due.all = true,
        }
        due.check = true;
        if let Screen::Notebook(s) = &mut self.screen {
            for o in s.panes.iter_mut().filter(|o| o.id == nb && o.search.active()) {
                o.search.stale = true;
            }
        }
    }

    /// The search of the pane messages are for.
    fn search_mut(&mut self) -> Option<&mut Search> {
        self.pane_mut().map(|o| &mut o.search)
    }

    /// The search runs a moment after the last key ([`search::DEBOUNCE`]).
    fn search_soon(&mut self) -> Task<Message> {
        let Some(search) = self.search_mut() else { return Task::none() };
        search.typed += 1;
        let n = search.typed;
        Task::perform(search::after(search::DEBOUNCE), move |_| Message::SearchDue(n))
    }

    /// Starts the search in the background (one still running stops).
    fn start_search(&mut self) -> Task<Message> {
        let Some(id) = self.notebook_id() else { return Task::none() };
        let open = self.open_sheets(&id);
        let (root, pdf) = (self.lib.root().to_path_buf(), self.pdf.clone());
        let Some(o) = self.pane_mut() else { return Task::none() };
        let generation = o.search.latest.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let job = search::Job { root, notebook: o.id.clone(), query: o.search.query.clone(), targets: search::targets(&o.nb), open, pdf, generation, latest: o.search.latest.clone() };
        o.search.busy = true;
        o.search.stale = false;
        let query = job.query.clone();
        Task::perform(async move { search::run(&job) }, move |found| Message::Found(generation, query.clone(), found))
    }

    /// The sheets of notebook `nb` being edited here as they are on screen (typed, not saved
    /// yet, in any pane): snapshots by sheet id, for the search.
    fn open_sheets(&self, nb: &str) -> HashMap<String, Vec<u8>> {
        let mut out = HashMap::new();
        let copy = |sheet: &Sheet, edit: &dyn Fn(&Sheet)| -> Option<Vec<u8>> {
            let c = Sheet::load(0, &sheet.snapshot().ok()?).ok()?;
            edit(&c);
            c.snapshot().ok()
        };
        if let Some(e) = self.editing.as_ref().filter(|e| e.notebook == nb) {
            let text = e.content.text();
            let text = text.strip_suffix('\n').unwrap_or(&text).to_string();
            if let Some(b) = copy(&e.sheet, &|c| {
                let _ = c.set_text(&e.box_id, &text);
                let _ = c.place_text_box(&e.box_id, e.x, e.y, e.w, e.size);
            }) {
                out.insert(e.sheet_id.clone(), b);
            }
        }
        let panes = match &self.screen {
            Screen::Notebook(s) => s.panes.iter().filter(|o| o.id == nb).collect(),
            Screen::Library => Vec::new(),
        };
        for t in panes.into_iter().filter_map(|o| o.text_page.as_ref()).filter(|t| t.dirty && !t.sheet_id.is_empty()) {
            let md = t.doc.to_markdown();
            if let Some(b) = copy(&t.sheet, &|c| {
                let _ = c.set_page_text(&md);
            }) {
                out.insert(t.sheet_id.clone(), b);
            }
        }
        out
    }

    /// Shows a spot of a sheet (sheet points) in the middle of the view, at the zoom it has,
    /// and lights it up; folded groups around it open first.
    fn reveal(&mut self, sheet: &str, r: [f32; 4]) {
        let Some(o) = self.pane() else { return };
        if o.pages.page_of_sheet(sheet).is_none() {
            let folded = folded_around(&o.nb, sheet);
            if folded.is_empty() {
                return;
            }
            for g in &folded {
                let _ = o.nb.set_collapsed(g, false);
            }
            let saved = self.lib.save_notebook(&o.nb);
            let id = o.id.clone();
            self.report_save(saved);
            self.relayout_book(&id);
        }
        let Some(o) = self.pane_mut() else { return };
        let Some(i) = o.pages.page_of_sheet(sheet) else { return };
        let page = o.pages.pages[i].placed.rect;
        let c = o.camera;
        let (cx, cy) = (page.x0 + (r[0] + r[2]) / 2.0, page.y0 + (r[1] + r[3]) / 2.0);
        o.camera = o.pages.clamp(Camera { x: cx - o.pages.middle(&c) / c.zoom, y: cy - c.viewport.height / c.zoom / 2.0, ..c });
        o.pages.flash = Some(pages::Flash { sheet_id: sheet.to_string(), rect: n0te_core::ink::Rect::new(r[0], r[1], r[2], r[3]), at: Instant::now() });
    }

    /// What the service said about the paired devices (None: nothing, what was known stays).
    pub(crate) fn know_devices(&mut self, told: Option<Vec<live::Device>>) {
        if let Some(d) = told {
            self.devices = d;
            self.devices_known = true;
        }
    }

    fn connect_sync(&mut self) {
        if let Some(s) = live::Session::connect() {
            self.sync = Some(Arc::new(s));
            self.know_devices(live::devices());
                self.refresh_guests();
            self.devices_at = Some(Instant::now());
        }
    }

    /// What the sync service reports.
    fn on_live(&mut self, e: LiveEvent) -> Task<Message> {
        self.live_at = Instant::now();
        match e {
            LiveEvent::Beat => {}
            LiveEvent::Guests => self.refresh_guests(),
            LiveEvent::Hello { node, beats } => {
                // Connected to the sync service: who's around, and whether guests see this view;
                // it hears anew which notebooks are open here (a 0.48 service, still running after
                // an update, knows nothing of that: not asked).
                self.shared.me = node;
                self.open_told = None;
                self.live_beats = beats;
                self.keep_session();
                self.refresh_guests();
                if !self.settings.share_view
                    && let Some(sync) = &self.sync
                {
                    sync.send(&["share-view".to_string(), "off".to_string()]);
                }
                // The browser's lists to n0te-sync (and what came meanwhile back), pkg2 T.
                return self.browser_push();
            }
            // The browser's lists changed through an own device (pkg2 T).
            LiveEvent::Browser { data } => self.browser_came(&data),
            LiveEvent::Changed { notebook, index, sheets } => match &self.screen {
                Screen::Notebook(s) if s.shows(&notebook) => self.refresh_open(&notebook, index, &sheets),
                Screen::Notebook(_) => {}
                Screen::Library => {
                    self.refresh();
                    // Joined a moment ago, and now it is here: open it (as joining would have).
                    if self.join_open.as_deref() == Some(notebook.as_str())
                        && self.lib.load_notebook(&notebook).is_ok_and(|n| n.sheet_count() > 0)
                    {
                        self.join_open = None;
                        if self.open(&notebook).is_ok() {
                            self.say(tr("Beigetreten"));
                        }
                    }
                }
            },
            LiveEvent::Online { .. } | LiveEvent::Offline { .. } | LiveEvent::Paired { .. } => {
                // Reconnected or gone: the other app may have restarted, so nobody follows anyone
                // any more (a stale follow on both sides made the views chase each other).
                if let LiveEvent::Online { id, .. } | LiveEvent::Offline { id } = &e
                    && let Some(l) = self.live_session.as_mut().filter(|l| &l.device == id)
                {
                    l.follow_them = false;
                    l.they_follow = false;
                }
                if let LiveEvent::Paired { name, .. } = &e {
                    self.pair_code = None;
                    self.pair_qr = None;
                    self.say(trf("Gekoppelt mit {}", &[&name]));
                }
                self.know_devices(live::devices());
                self.refresh_guests();
                self.devices_at = Some(Instant::now());
            }
            LiveEvent::Presence { device, notebook, sheet, viewport, laser, .. } => {
                let Some(owner) = self.pane_showing(&notebook) else { return Task::none() };
                match &sheet {
                    Some(s) => _ = self.last_views.insert(device.clone(), (s.clone(), viewport)),
                    // Looking nowhere: nothing to jump to (a guest it leads is free meanwhile).
                    None => _ = self.last_views.remove(&device),
                }
                // Following (a guest the owner, the owner a guest; led by the owner): the pane
                // that speaks for the notebook goes there.
                if (self.follow_host.as_deref() == Some(device.as_str()) || self.led.get(&notebook) == Some(&device))
                    && let Some(s) = &sheet
                {
                    let s = s.clone();
                    self.follow_to(owner, &s, viewport);
                }
                // Named: own device, guest or the owner; guests' frames only when wanted.
                let guest = self.guests.iter().find(|g| g.device == device);
                let host = self.joined.iter().any(|j| j.owner == device);
                if (guest.is_some() || host) && !self.settings.guest_frames {
                    return Task::none();
                }
                let name = self
                    .devices
                    .iter()
                    .find(|d| d.id == device)
                    .map(|d| d.name.clone())
                    .or_else(|| guest.map(|g| g.name.clone()))
                    .or_else(|| self.joined.iter().find(|j| j.owner == device).map(|j| j.owner_name.clone()))
                    .unwrap_or_else(|| tr("Gast").into());
                let following = self.live_session.as_ref().is_some_and(|l| l.follow_them && l.device == device);
                let laser_colour = self.laser_looks.get(&device).map_or(n0te_core::laser::OWN, |l| l.shown_colour(&device, guest.is_some()));
                let Screen::Notebook(s) = &mut self.screen else { return Task::none() };
                let main = s.main;
                // Every pane showing the notebook shows the frame. Looking nowhere (e.g. the owner
                // stopped sharing its view): its frame goes.
                for o in s.panes.iter_mut().filter(|o| o.id == notebook) {
                    let mut marks = o.pages.remote.borrow_mut();
                    marks.retain(|m| m.name != name);
                    if let Some(sheet) = &sheet {
                        marks.push(crate::pages::RemoteMark { sheet_id: sheet.clone(), rect: n0te_core::ink::Rect::new(viewport[0], viewport[1], viewport[2], viewport[3]), laser: laser.map(|l| (l[0], l[1])), name: name.clone(), laser_colour });
                    }
                }
                // Following the tablet: the main pane (★) shows what it shows, easing there.
                // pkg G: two views following each other: not the echo of this view's own move.
                let to = if following { crate::together::follows(self, &device, sheet.as_deref(), viewport) } else { None };
                let Screen::Notebook(s) = &self.screen else { return Task::none() };
                if let (Some(viewport), Some(sheet)) = (to, &sheet)
                    && s.pane(main).is_some_and(|o| o.id == notebook)
                {
                    let sheet = sheet.clone();
                    self.follow_to(main, &sheet, viewport);
                }
            }
            LiveEvent::Stroke { device, notebook, sheet, stroke, brush, samples, done } => {
                // pkg G: the tablet is this one's pen: the big page goes along.
                crate::together::wrote(self, &device, &notebook, &sheet, &samples);
                if let Screen::Notebook(s) = &self.screen {
                    for o in s.panes.iter().filter(|o| o.id == notebook) {
                        o.pages.live_samples(&device, stroke, &sheet, brush, &samples, done);
                    }
                }
            }
            LiveEvent::Cancel { device, notebook, stroke } => {
                if let Screen::Notebook(s) = &self.screen {
                    for o in s.panes.iter().filter(|o| o.id == notebook) {
                        o.pages.live_cancel(&device, stroke);
                    }
                }
            }
            LiveEvent::Erase { notebook, sheet, ids, dabs } => {
                if let Screen::Notebook(s) = &self.screen {
                    for o in s.panes.iter().filter(|o| o.id == notebook) {
                        o.pages.live_erase(&sheet, &ids, &dabs);
                    }
                }
            }
            LiveEvent::Laser { notebook, sheet, who, samples, down, guest } => {
                if let Screen::Notebook(s) = &self.screen {
                    let now = crate::pages::laser_now();
                    // On no sheet: that pointer lets go of its strokes that stay.
                    if sheet == n0te_core::laser::RELEASE_SHEET && !down && samples.is_empty() {
                        for o in s.panes.iter().filter(|o| o.id == notebook) {
                            if let Some(m) = o.pages.lasers.borrow_mut().get_mut(&who) {
                                m.replay.release(now);
                            }
                        }
                        return Task::none();
                    }
                    let burst: Vec<(f32, f32, f32)> = samples.iter().map(|s| (s[0], s[1], s[2])).collect();
                    for o in s.panes.iter().filter(|o| o.id == notebook) {
                        let mut lasers = o.pages.lasers.borrow_mut();
                        if lasers.get(&who).is_some_and(|m| m.sheet_id != sheet) {
                            lasers.remove(&who);
                        }
                        // Its look as it told us, else red (a guest's colour) with our own trail.
                        let look = self.laser_looks.get(&who).copied().unwrap_or_else(|| n0te_core::laser::Pointer::unknown(&self.settings.laser));
                        let m = lasers.entry(who.clone()).or_insert_with(|| crate::pages::LaserMark::new(&sheet, &who, guest, &look));
                        m.replay.add(&burst, down, now);
                    }
                }
            }
            LiveEvent::LaserLook { who, look } => {
                if let Screen::Notebook(s) = &self.screen {
                    for o in &s.panes {
                        if let Some(m) = o.pages.lasers.borrow_mut().get_mut(&who) {
                            m.set_look(&who, &look);
                        }
                    }
                }
                if self.laser_looks.len() >= 256 {
                    self.laser_looks.clear();
                }
                self.laser_looks.insert(who, look);
            }
            // "Auf dem Laptop daneben öffnen" from the tablet: that page in a split beside what is
            // open (the notebook opens with it when none is).
            LiveEvent::OpenBeside { device, notebook, sheet } => {
                let name = self.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_else(|| "Tablet".into());
                if !self.entries.iter().any(|e| e.id == notebook) && self.lib.load_notebook(&notebook).is_err() {
                    return Task::none();
                }
                let task = match &self.screen {
                    Screen::Notebook(_) => self.open_beside(&notebook, Some(sheet)),
                    Screen::Library => {
                        if let Err(e) = self.open(&notebook) {
                            self.say(e);
                            return Task::none();
                        }
                        if let Screen::Notebook(s) = &mut self.screen {
                            s.start = Some(sheet);
                        }
                        Task::none()
                    }
                };
                self.say(trf("{} zeigt hier eine Seite daneben", &[&name]));
                return task;
            }
            LiveEvent::Open { device, notebook } => {
                let name = self.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_else(|| "Tablet".into());
                if self.entries.iter().any(|e| e.id == notebook) || self.lib.load_notebook(&notebook).is_ok() {
                    match &self.screen {
                        // Two side by side: it opens in the main pane (★).
                        Screen::Notebook(s) if s.panes.len() > 1 => {
                            let main = s.main;
                            if s.pane(main).is_some_and(|o| o.id != notebook)
                                && let Err(e) = self.replace_pane(main, &notebook, None)
                            {
                                self.say(trf("Notizbuch nicht lesbar: {}", &[&e]));
                            }
                        }
                        Screen::Notebook(s) if s.id == notebook => {}
                        _ => {
                            let _ = self.open(&notebook);
                        }
                    }
                    // Keep who follows whom when the same device asks again (e.g. "Laptop folgt mir").
                    let (follow_them, they_follow) = self.live_session.as_ref().filter(|l| l.device == device).map(|l| (l.follow_them, l.they_follow)).unwrap_or((false, false));
                    self.live_session = Some(LiveSession { device, name: name.clone(), follow_them, they_follow });
                    // Where this view is, right away (the tablet may want to follow it).
                    self.send_presence_all();
                    self.say(trf("{} hat dieses Notizbuch live geöffnet", &[&name]));
                }
            }
            LiveEvent::Follow { device, on } => {
                if let Some(l) = self.live_session.as_mut().filter(|l| l.device == device) {
                    l.follow_them = on;
                    // They lead now (they stopped following us when they asked).
                    if on {
                        l.they_follow = false;
                    }
                } else if on {
                    let name = self.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_else(|| "Tablet".into());
                    self.live_session = Some(LiveSession { device, name, follow_them: true, they_follow: false });
                }
            }
            LiveEvent::Guest { name, on, device, quiet, .. } => {
                // Following a guest who left ends.
                if !on && self.follow_host.as_deref() == Some(device.as_str()) {
                    self.follow_host = None;
                }
                // (Quiet: only the lists change, e.g. the tablet's guests as it connects.)
                if !quiet {
                    self.say(if on { trf("{} ist dazugekommen", &[&name]) } else { trf("{} ist gegangen", &[&self.guests.iter().find(|g| g.device == device).map(|g| g.name.clone()).unwrap_or_else(|| tr("Ein Gast").into())]) });
                }
                if !on && let Screen::Notebook(s) = &self.screen {
                    let gone = self.guests.iter().find(|g| g.device == device).map(|g| g.name.clone());
                    if let Some(gone) = gone {
                        for o in &s.panes {
                            o.pages.remote.borrow_mut().retain(|m| m.name != gone);
                        }
                    }
                }
                self.refresh_guests();
                // A new guest sees where this laptop looks right away (to jump there / follow).
                if on {
                    self.send_presence_all();
                }
                if self.share.is_some() {
                    return self.handle(Message::ShowShare(true));
                }
            }
            LiveEvent::Waiting { name, on, .. } => {
                self.refresh_guests();
                if on {
                    self.say(trf("{} möchte herein (Teilen → Hereinlassen)", &[&name]));
                }
                if self.share.is_some() {
                    return self.handle(Message::ShowShare(true));
                }
            }
            LiveEvent::JoinWaiting { owner } => self.join_busy = Some(trf("Warte, bis {} dich hereinlässt …", &[&owner])),
            LiveEvent::Summoned { device, notebook, sheet, viewport } => {
                let name = self.joined.iter().find(|j| j.owner == device).map(|j| j.owner_name.clone()).or_else(|| self.devices.iter().find(|d| d.id == device).map(|d| d.name.clone())).unwrap_or_else(|| tr("Der Besitzer").into());
                // The pane that speaks for the notebook goes (the main one when it shows it twice).
                if let Some(key) = self.pane_showing(&notebook) {
                    if self.in_pane(key, |app| app.summoned_to(&sheet, viewport)) == Some(true) {
                        self.say(trf("{} hat dich zu sich geholt", &[&name]));
                    } else {
                        // Its page isn't laid out yet (it just came): tried again each second.
                        self.pending_summon = Some((notebook, sheet, viewport, name));
                        self.pending_summon_at = Some(Instant::now());
                    }
                } else if self.entries.iter().any(|e| e.id == notebook) || self.lib.load_notebook(&notebook).is_ok() {
                    // Not open (closed since, or never opened): opened, as the tablet does, in the
                    // main pane when two are open; there once its view knows its size.
                    let opened = match &self.screen {
                        Screen::Notebook(s) if s.panes.len() > 1 => {
                            let main = s.main;
                            self.replace_pane(main, &notebook, None).is_ok()
                        }
                        _ => self.open(&notebook).is_ok(),
                    };
                    if opened {
                        self.pending_summon = Some((notebook, sheet, viewport, name));
                        self.pending_summon_at = Some(Instant::now());
                    }
                }
            }
            LiveEvent::Lead { device, notebook, on } => {
                let name = self.joined.iter().find(|j| j.owner == device).map(|j| j.owner_name.clone()).unwrap_or_else(|| tr("Der Besitzer").into());
                if !on {
                    if self.led.remove(&notebook).is_some() {
                        self.led_moved = None;
                        self.say(trf("{} führt nicht mehr", &[&name]));
                    }
                    return Task::none();
                }
                self.led.insert(notebook.clone(), device.clone());
                // There at once, if the owner's view is known (its next one comes anyway).
                if let Some((sheet, r)) = self.last_views.get(&device).cloned()
                    && let Some(key) = self.pane_showing(&notebook)
                {
                    self.in_pane(key, |app| app.look_at(&sheet, r));
                }
                self.say(trf("{} führt · deine Ansicht geht mit", &[&name]));
            }
            LiveEvent::Role { write, .. } => {
                self.refresh_guests();
                self.say(if write { tr("Du darfst jetzt mitschreiben") } else { tr("Ab jetzt nur noch lesen") });
            }
            LiveEvent::Revoked { .. } => self.say(tr("Die Einladung zu diesem Notizbuch wurde widerrufen")),
            // n0te-sync put it on the clipboard already (also while no window is open).
            LiveEvent::Clip { name, ok: true } => self.say(trf("Bild von {} in der Zwischenablage", &[&name])),
            LiveEvent::Clip { name, ok: false } => self.say(trf("Bild von {} kam an, aber die Zwischenablage ging nicht", &[&name])),
            // A picture that came after its page: pages look for missing pictures every time
            // they are drawn, and this message makes them draw.
            LiveEvent::Blob { .. } => {}
            // The chip "Gast bei …" shows whether the owner is reachable. Gone while its notebook
            // is open: said (the view would only stand still); back: read afresh, said again.
            LiveEvent::Host { notebook, on } => {
                self.refresh_guests();
                let owner = self.shared_with_me.iter().find(|j| j.notebook == notebook).map(|j| j.owner_name.clone()).unwrap_or_else(|| tr("Besitzer").into());
                let shown = matches!(&self.screen, Screen::Notebook(s) if s.shows(&notebook));
                if !on && shown && self.host_lost.insert(notebook.clone()) {
                    self.say(trf("Verbindung zu {} unterbrochen · wird wiederhergestellt …", &[&owner]));
                } else if on && self.host_lost.remove(&notebook) {
                    if shown {
                        self.refresh_open(&notebook, true, &[]);
                    }
                    self.say(trf("Wieder verbunden mit {}", &[&owner]));
                }
            }
            LiveEvent::Error { message } => self.say(format!("Sync: {message}")),
            LiveEvent::Cloud => return crate::cloud_ui::refresh(),
            // pkg F3: friends.
            LiveEvent::Friends(news) => return crate::friends_api::on_live(self, news),
            LiveEvent::Disconnected => self.sync = None,
            // A shared web page (shared_page.rs).
            e @ (LiveEvent::WebShare { .. } | LiveEvent::WebFrame { .. } | LiveEvent::WebInput { .. } | LiveEvent::WebState { .. } | LiveEvent::WebTiles { .. } | LiveEvent::WebWhole { .. } | LiveEvent::WebMark { .. }) => return crate::shared_page::on_live(self, e),
            // pkg2 V: watching a video together.
            LiveEvent::Watch { device, guest, watch } => return crate::video::heard(self, device, guest, watch),
            // pkg G: own devices working together.
            e @ (LiveEvent::Now { .. } | LiveEvent::Settings | LiveEvent::Knock { .. } | LiveEvent::Renamed { .. } | LiveEvent::OpenAt { .. } | LiveEvent::Copied { .. } | LiveEvent::Together { .. }) => return crate::together::on_live(self, e),
        }
        Task::none()
    }

    /// Another device (or process) changed notebook `nb`: its document is read again once,
    /// every pane showing it lays out and reads its sheets again.
    fn refresh_open(&mut self, nb: &str, index: bool, sheets: &[String]) {
        let lib = self.lib.clone();
        let layout = self.settings.layout();
        // n0te Tablet's pages kept open take in what came, and the view shows them from memory:
        // the file may still lack the last strokes (their save is on its way), and reading it
        // made them blink away until then.
        let kept = self.tablet.kept_of(nb);
        let stamp = lib.change_stamp(nb);
        for (id, sheet) in &kept {
            if sheets.is_empty() || sheets.contains(id) {
                let _ = lib.refresh_sheet(nb, id, sheet);
                self.tablet.caught_up(nb, id, stamp);
            }
        }
        let Screen::Notebook(s) = &mut self.screen else { return };
        let Some(first) = s.panes.iter().find(|o| o.id == nb) else { return };
        if index || sheets.is_empty() {
            let _ = lib.refresh_notebook(&first.nb);
        }
        for o in s.panes.iter_mut().filter(|o| o.id == nb) {
            if index || sheets.is_empty() {
                o.rows = o.nb.outline(false);
                o.marked = o.nb.marked();
                o.pages.relayout(nl::layout(&o.rows, &o.nb.outline(true), layout));
                o.camera = o.pages.clamp(o.camera);
            }
            let all: Vec<String> = if sheets.is_empty() { o.pages.pages.iter().map(|p| p.placed.sheet_id.clone()).collect() } else { sheets.to_vec() };
            for s in &all {
                match kept.get(s) {
                    Some(k) => o.pages.reload_sheet_from(s, k),
                    None => o.pages.reload_sheet(s),
                }
            }
            // An open text page that hasn't been typed in since: show the new text.
            if let Some(t) = &mut o.text_page
                && !t.dirty
                && all.contains(&t.sheet_id)
                && lib.refresh_sheet(nb, &t.sheet_id, &t.sheet).unwrap_or(false)
            {
                t.saved = t.sheet.page_text();
                t.doc = crate::blocks::Doc::from_markdown(&t.saved);
            }
        }
        if let Some(e) = self.editing.as_ref().filter(|e| e.notebook == nb && (sheets.is_empty() || sheets.contains(&e.sheet_id))) {
            let _ = lib.refresh_sheet(nb, &e.sheet_id, &e.sheet);
        }
        // Headings and a search in the field follow (sheets in folded groups too).
        self.changed(nb, if sheets.is_empty() { None } else { Some(sheets) });
    }

    /// Who is connected around our notebooks (guests here, owners of joined ones).
    pub(crate) fn refresh_guests(&mut self) {
        if self.sync.is_some() {
            // A poll on its way is older now.
            self.guests_gen += 1;
            self.guests = live::guests();
            self.set_joined(live::joined_all());
            self.waiting = live::waiting();
            let on_screen = match &self.screen {
                Screen::Notebook(s) => s.notebooks(),
                Screen::Library => Vec::new(),
            };
            self.leading = leading_in(&on_screen, &self.guests);
        }
    }

    /// The notebooks joined: all of them for the library ("Geteilt mit mir"), the ones that still
    /// count for everything else.
    pub fn set_joined(&mut self, all: Vec<live::SharedNb>) {
        self.joined = all.iter().filter(|j| !j.revoked).map(live::SharedNb::joined).collect();
        self.shared_with_me = all;
    }

    /// Tells the sync service which notebooks are on screen when that changed (as a guest that
    /// is being "in" a joined one), and connects anew when the session went silent.
    fn keep_session(&mut self) {
        let Some(sync) = self.sync.clone() else { return };
        if !self.live_beats {
            return;
        }
        // A 0.49 service beats every 5 s: silence that long means a hung session (the view froze).
        if self.live_at.elapsed() > live::SESSION_SILENT {
            self.sync = None;
            self.open_told = None;
            self.live_beats = false;
            self.live_at = Instant::now();
            return;
        }
        let mut open = match &self.screen {
            Screen::Notebook(s) => s.notebooks(),
            Screen::Library => Vec::new(),
        };
        open.sort();
        open.dedup();
        if self.open_told.as_ref() != Some(&open) {
            let args: Vec<String> = std::iter::once("open-notebooks".to_string()).chain(open.iter().cloned()).collect();
            if sync.send(&args) {
                self.open_told = Some(open);
            }
        }
    }

    /// Following someone in pane `key`: there, easing ([`n0te_core::follow`]); a new place on
    /// the way just changes where it goes. Not while the hand moves this view (led: it goes back
    /// when the hand lets go).
    pub(crate) fn follow_to(&mut self, key: PaneKey, sheet: &str, r: [f32; 4]) {
        if self.led_moved.is_some() {
            return;
        }
        let Screen::Notebook(s) = &self.screen else { return };
        let Some(o) = s.pane(key) else { return };
        let Some(page) = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).map(|p| p.placed.rect) else { return };
        if r[2] - r[0] <= 1.0 {
            return;
        }
        let c = o.camera;
        let zoom = (c.viewport.width / (r[2] - r[0])).clamp(pages::MIN_ZOOM, pages::MAX_ZOOM);
        let (cx, cy) = (page.x0 + (r[0] + r[2]) / 2.0, page.y0 + (r[1] + r[3]) / 2.0);
        let to = o.pages.clamp(Camera { x: cx - c.viewport.width / zoom / 2.0, y: cy - c.viewport.height / zoom / 2.0, zoom, ..c });
        let last = self.follow_anim.as_ref().filter(|a| a.0 == key).map_or_else(Instant::now, |a| a.2);
        self.follow_anim = (to != c).then_some((key, to, last));
    }

    /// One frame of following (the frame clock runs while it is on its way).
    fn follow_step(&mut self, now: Instant) {
        let Some((key, to, last)) = self.follow_anim else { return };
        // The pen is writing (n0te Tablet): the page holds still under it; on afterwards.
        if crate::mode() == crate::Mode::Tablet && self.tablet.busy() {
            self.follow_anim = Some((key, to, now));
            return;
        }
        let Screen::Notebook(s) = &mut self.screen else {
            self.follow_anim = None;
            return;
        };
        let Some(o) = s.pane_mut(key) else {
            self.follow_anim = None;
            return;
        };
        let c = o.camera;
        let look = |c: &Camera| n0te_core::follow::Look { cx: c.x + c.viewport.width / c.zoom / 2.0, cy: c.y + c.viewport.height / c.zoom / 2.0, zoom: c.zoom };
        let dt = now.saturating_duration_since(last).as_secs_f32();
        let (next, there) = n0te_core::follow::step(look(&c), look(&to), dt, c.viewport.width, c.viewport.height);
        o.camera = if there { to } else { o.pages.clamp(Camera { x: next.cx - c.viewport.width / next.zoom / 2.0, y: next.cy - c.viewport.height / next.zoom / 2.0, zoom: next.zoom, ..c }) };
        self.follow_anim = (!there).then_some((key, to, now));
    }

    /// Where this laptop looks in notebook `nb`: the view of the pane that speaks for it.
    fn view_in(&self, nb: &str) -> Option<(String, [f32; 4])> {
        let Screen::Notebook(s) = &self.screen else { return None };
        view_of(s.pane(s.owner(nb)?)?)
    }

    /// Shows `r` (sheet points) of `sheet` in the pane messages are for (jump to / follow /
    /// summoned).
    /// Summoned to `r` on `sheet`: a page in a folded group is unfolded first (it isn't laid out
    /// while folded, and the summons did nothing).
    fn summoned_to(&mut self, sheet: &str, r: [f32; 4]) -> bool {
        if self.pane().is_some_and(|o| o.pages.page_of_sheet(sheet).is_none()) {
            self.reveal(sheet, r);
        }
        self.look_at(sheet, r)
    }

    /// Led by the owner and moved by hand: each led view goes back to where the owner looks.
    fn back_to_leader(&mut self) {
        self.led_moved = None;
        let back: Vec<(PaneKey, String, [f32; 4])> = self.led.iter().filter_map(|(nb, d)| Some((self.pane_showing(nb)?, self.last_views.get(d)?.clone()))).map(|(k, (s, r))| (k, s, r)).collect();
        for (key, sheet, r) in back {
            if self.glide.as_ref().is_some_and(|g| g.0 == key) {
                self.glide = None;
            }
            // Easing back, not a jump.
            self.follow_to(key, &sheet, r);
        }
    }

    pub(crate) fn look_at(&mut self, sheet: &str, r: [f32; 4]) -> bool {
        let Some(o) = self.pane_mut() else { return false };
        let Some(page) = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).map(|p| p.placed.rect) else { return false };
        if r[2] - r[0] <= 1.0 {
            return false;
        }
        let c = o.camera;
        // (Beside the outline while a side panel is there: Pages::left.)
        let zoom = ((c.viewport.width - o.pages.left.get()) / (r[2] - r[0])).clamp(pages::MIN_ZOOM, pages::MAX_ZOOM);
        let (cx, cy) = (page.x0 + (r[0] + r[2]) / 2.0, page.y0 + (r[1] + r[3]) / 2.0);
        o.camera = o.pages.clamp(Camera { x: cx - o.pages.middle(&c) / zoom, y: cy - c.viewport.height / zoom / 2.0, zoom, ..c });
        true
    }

    /// Someone sees where this laptop looks in notebook `nb`: the own tablet live, guests in
    /// it, or (as a guest) its owner.
    fn watched(&self, nb: &str) -> bool {
        self.live_session.is_some() || self.guests.iter().any(|g| g.notebook == nb) || self.joined.iter().any(|j| j.notebook == nb && j.online)
    }

    /// What tells others where this laptop looks in notebook `nb` ("presence", notebook, sheet,
    /// the view in its points, zoom): the pane that speaks for it — one frame per notebook,
    /// the main pane's when it is open twice.
    pub fn presence_args(&self, nb: &str) -> Option<Vec<String>> {
        let Screen::Notebook(s) = &self.screen else { return None };
        let o = s.pane(s.owner(nb)?)?;
        let (sheet, r) = view_of(o)?;
        Some(["presence".to_string(), nb.to_string(), sheet].into_iter().chain(r.iter().map(|x| format!("{x:.1}"))).chain([format!("{:.3}", o.camera.zoom)]).collect())
    }

    /// Where this laptop looks in notebook `nb`, to who sees it, at most 10× a second.
    pub(crate) fn send_presence(&mut self, nb: &str) {
        if self.sync.is_none() || !self.watched(nb) || self.presence_at.get(nb).is_some_and(|t| t.elapsed().as_millis() < 100) {
            return;
        }
        let (Some(sync), Some(args)) = (&self.sync, self.presence_args(nb)) else { return };
        sync.send(&args);
        self.presence_at.insert(nb.to_string(), Instant::now());
    }

    /// Where this laptop looks, now, in every notebook on screen.
    pub(crate) fn send_presence_all(&mut self) {
        self.presence_at.clear();
        let shown = match &self.screen {
            Screen::Notebook(s) => s.notebooks(),
            Screen::Library => Vec::new(),
        };
        for nb in shown {
            self.send_presence(&nb);
        }
    }

    /// Live with the tablet goes with ★: it opens the main pane's notebook (after ★ moved, or
    /// another notebook came into the main pane).
    pub(crate) fn live_follows_main(&mut self) {
        let (Some(l), Some(sync), Screen::Notebook(s)) = (&self.live_session, &self.sync, &self.screen) else { return };
        if let Some(o) = s.pane(s.main) {
            sync.send(&["open".to_string(), l.device.clone(), o.id.clone()]);
        }
    }

    fn palette_items(&self) -> Vec<palette::Item> {
        palette::filter(palette::items(self), self.palette.as_ref().map(|(q, _)| q.as_str()).unwrap_or(""))
    }

    /// Runs a palette command.
    fn run(&mut self, cmd: Command) -> Task<Message> {
        match cmd {
            Command::NewNotebook => self.handle(Message::StartCreate),
            Command::ImportPdf | Command::InsertPdf => self.handle(Message::ShowPdfImport(true)),
            Command::ImportBundle => self.handle(Message::ShowImports(true)),
            Command::OpenNotebook(id) => self.handle(Message::Open(id)),
            Command::Library => self.handle(Message::Back),
            Command::NewTextPage => self.handle(Message::NewTextPage),
            Command::Notes => self.handle(Message::ToggleNotes),
            Command::InsertPlot => self.handle(Message::InsertPlot),
            Command::NewTextBox => {
                let ev = keyboard::Event::KeyPressed {
                    key: Key::Character("t".into()),
                    modified_key: Key::Character("t".into()),
                    physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
                    location: keyboard::Location::Standard,
                    modifiers: keyboard::Modifiers::CTRL,
                    text: None,
                    repeat: false,
                };
                self.handle(Message::Key(ev))
            }
            Command::Export => self.handle(Message::ShowExport(true)),
            Command::SendToTablet => self.handle(Message::SendToTablet),
            Command::ToggleSidebar => self.handle(Message::ToggleSidebar),
            Command::Zoom(z) => self.handle(Message::Zoom(z)),
            Command::GoTo(sheet) => self.handle(Message::Jump(sheet)),
            Command::Theme(id) => self.handle(Message::SetTheme(id)),
            Command::Settings => self.handle(Message::ShowSettings(true)),
            Command::Help => self.handle(Message::ShowHelp(true)),
            Command::History => self.handle(Message::ShowHistory(true)),
            Command::Share => {
                crate::guests::open_invite(self);
                Task::none()
            }
            Command::Live => self.handle(Message::StartLive),
            Command::RotatePage => self.handle(Message::RotatePage),
            Command::TurnPage => self.handle(Message::TurnPages(Vec::new(), 1)),
            Command::PageSetup => self.handle(Message::ShowPage(true)),
            Command::Search => self.handle(Message::FocusSearch),
            Command::Again => self.handle(Message::Split(split::Msg::Again)),
            Command::Swap => self.handle(Message::Split(split::Msg::Swap)),
            Command::CloseOther => match &self.screen {
                Screen::Notebook(s) => match s.other(s.active) {
                    Some(k) => self.handle(Message::Split(split::Msg::Close(k))),
                    None => Task::none(),
                },
                Screen::Library => Task::none(),
            },
        }
    }

    /// Draws the notebooks on screen anew (new theme: paper caches), keeping the cameras.
    pub(crate) fn reopen(&mut self) {
        let fresh: Vec<(PaneKey, Pages)> = match &self.screen {
            Screen::Notebook(s) => s.panes.iter().map(|o| (o.key, self.new_pages(&o.id, nl::layout(&o.rows, &o.nb.outline(true), self.settings.layout())))).collect(),
            Screen::Library => return,
        };
        let Screen::Notebook(s) = &mut self.screen else { return };
        for (key, pages) in fresh {
            if let Some(o) = s.pane_mut(key) {
                o.pages = pages;
            }
        }
    }

    /// The current main page's notes sheet (a text side sheet on the right), if any.
    fn notes_sheet(&self) -> Option<(String, String)> {
        let o = self.pane()?;
        let current = o.pages.current_number(&o.camera);
        let main = o.pages.index_of_number(current).map(|i| o.pages.pages[i].placed.node.clone())?;
        let notes = o.pages.pages.iter().map(|p| &p.placed).filter(|p| p.main_node == main && p.side > 0 && p.spec.background == Background::Text).min_by_key(|p| p.side);
        Some((main, notes.map(|p| p.sheet_id.clone()).unwrap_or_default()))
    }

    /// Opens the notes column for the current page; with `create`, makes the notes sheet.
    fn open_notes(&mut self, create: bool) -> Task<Message> {
        let Some((main, mut sheet)) = self.notes_sheet() else { return Task::none() };
        if sheet.is_empty() {
            if !create {
                self.close_text_page();
                return Task::none();
            }
            let Some(o) = self.pane() else { return Task::none() };
            match o.nb.add_side_sheet(&main, n0te_core::notebook::Side::Right, 0, &SheetSpec::a4(Background::Text)) {
                Ok((_, s)) => {
                    let saved = self.lib.save_notebook(&o.nb);
                    self.report_save(saved);
                    sheet = s;
                    self.relayout();
                }
                Err(e) => {
                    self.say(trf("Notizen: {}", &[&e]));
                    return Task::none();
                }
            }
        }
        let task = self.open_text_page(&sheet, true);
        if let Some(t) = self.text_page_mut() {
            t.main_node = Some(main);
        }
        task
    }

    /// The text page of the pane messages are for.
    fn text_page_mut(&mut self) -> Option<&mut TextPage> {
        self.pane_mut().and_then(|o| o.text_page.as_mut())
    }

    /// The docked notes follow the page in view.
    fn follow_notes(&mut self) {
        let Some(t) = self.pane().and_then(|o| o.text_page.as_ref()) else { return };
        if !t.docked {
            return;
        }
        let Some((main, sheet)) = self.notes_sheet() else { return };
        if t.main_node.as_deref() == Some(main.as_str()) {
            return;
        }
        if sheet.is_empty() {
            // This page has no notes yet: keep the column, empty, until the user writes.
            self.save_text_page();
            if let Some(t) = self.text_page_mut() {
                t.main_node = Some(main);
                t.sheet_id.clear();
                t.doc = crate::blocks::Doc::from_markdown("");
                t.saved.clear();
            }
        } else {
            let _ = self.open_text_page(&sheet, true);
            if let Some(t) = self.text_page_mut() {
                t.main_node = Some(main);
            }
        }
    }

    fn open_text_page(&mut self, sheet_id: &str, docked: bool) -> Task<Message> {
        self.finish_text();
        self.close_text_page();
        let Some(nb) = self.notebook_id() else { return Task::none() };
        let Ok(sheet) = self.lib.load_sheet(&nb, sheet_id) else { return Task::none() };
        let md = sheet.page_text();
        let doc = crate::blocks::Doc::from_markdown(&md);
        // The cursor goes to the end of the last block (columns count bytes, as in the editor).
        let end = doc.blocks.last().map(|b| {
            let t = b.text();
            let line = t.split('\n').count().saturating_sub(1);
            let column = t.split('\n').last().map(str::len).unwrap_or(0);
            (b.id, text_editor::Position { line, column })
        });
        let mut tp = TextPage { sheet_id: sheet_id.to_string(), main_node: None, sheet, doc, docked, saved: md, dirty: false, last_change: Instant::now() };
        let task = match end {
            Some((id, position)) => tp.doc.focus_block(id, text_editor::Cursor { position, selection: None }).map(Message::Blocks),
            None => Task::none(),
        };
        if let Some(o) = self.pane_mut() {
            o.text_page = Some(tp);
        }
        task
    }

    fn save_text_page(&mut self) {
        let Some(o) = self.pane() else { return };
        let Some(t) = o.text_page.as_ref() else { return };
        let md = t.doc.to_markdown();
        let nb = o.id.clone();
        if t.sheet_id.is_empty() {
            // Notes for a page that had none: the first words create the notes sheet.
            if md.trim().is_empty() {
                if let Some(t) = self.text_page_mut() {
                    t.dirty = false;
                }
                return;
            }
            let Some(main) = t.main_node.clone() else { return };
            let Ok((_, s)) = o.nb.add_side_sheet(&main, n0te_core::notebook::Side::Right, 0, &SheetSpec::a4(Background::Text)) else { return };
            let saved = self.lib.save_notebook(&o.nb);
            self.report_save(saved);
            let Ok(sheet) = self.lib.load_sheet(&nb, &s) else { return };
            if let Some(t) = self.text_page_mut() {
                t.sheet_id = s;
                t.sheet = sheet;
            }
            self.relayout();
        }
        let Some(t) = self.text_page_mut() else { return };
        let _ = t.sheet.set_page_text(&md);
        t.saved = md;
        t.dirty = false;
        let (id, snap) = (t.sheet_id.clone(), t.sheet.snapshot().unwrap_or_default());
        if let Ok(sheet) = Sheet::load(0, &snap) {
            self.store_sheet(&nb, &id, &sheet);
        }
    }

    /// Closes the text page of the pane messages are for (saved first).
    pub(crate) fn close_text_page(&mut self) {
        if self.pane().and_then(|o| o.text_page.as_ref()).is_some_and(|t| t.dirty) {
            self.save_text_page();
        }
        if let Some(o) = self.pane_mut() {
            o.text_page = None;
        }
    }

    /// The text page editor: a paper column with the block editor (full width, or the docked
    /// notes column).
    fn text_page_view<'a>(&'a self, t: &'a TextPage, o: &'a Open) -> Element<'a, Message> {
        let label = o
            .pages
            .pages
            .iter()
            .find(|p| p.placed.sheet_id == t.sheet_id)
            .map(|p| p.placed.label())
            .or_else(|| t.main_node.as_ref().and_then(|m| o.pages.pages.iter().find(|p| &p.placed.node == m)).map(|p| p.placed.label()))
            .unwrap_or_default();
        let title = if t.docked { trf("NOTIZEN · SEITE {}", &[&label]) } else { trf("TEXTSEITE · {}", &[&label]) };
        let header = row![
            text(title).font(theme::MONO).size(10.5).color(theme::PAPER_MUTED),
            Space::new().width(Length::Fill),
            text(if t.dirty { "…" } else { tr("GESPEICHERT") }).font(theme::MONO).size(10.5).color(theme::PAPER_MUTED),
            Space::new().width(10),
            button(theme::btn_small(tr("Schließen"))).padding([2, 8]).on_press(Message::CloseTextPage).style(theme::text_tool),
        ]
        .align_y(Alignment::Center);
        // Word-like formatting for the block being edited.
        let kind = t.doc.focus.and_then(|id| t.doc.index(id)).map(|i| t.doc.blocks[i].kind.clone());
        let tb = |label: &'static str, msg: crate::blocks::Msg, on: bool, f: iced::Font| {
            button(text(label).font(f).size(13).color(if on { theme::p().accent } else { theme::INK }))
                .padding([3, 8])
                .on_press(Message::Blocks(msg))
                .style(theme::text_tool)
        };
        use crate::blocks::{Kind as K, Msg as B};
        let italic = iced::Font { style: iced::font::Style::Italic, ..theme::SANS };
        let tools = row![
            tb("¶", B::SetKind(K::Paragraph), kind == Some(K::Paragraph), theme::SANS),
            tb("H1", B::SetKind(K::Heading(1)), kind == Some(K::Heading(1)), theme::SANS_BOLD),
            tb("H2", B::SetKind(K::Heading(2)), kind == Some(K::Heading(2)), theme::SANS_BOLD),
            tb("H3", B::SetKind(K::Heading(3)), kind == Some(K::Heading(3)), theme::SANS_BOLD),
            Space::new().width(10),
            tb("B", B::Wrap("**"), false, theme::SANS_BOLD),
            tb("I", B::Wrap("*"), false, italic),
            tb("</>", B::Wrap("`"), false, theme::MONO),
            tb("∑", B::Wrap("$"), false, theme::SANS),
            Space::new().width(10),
            tb("•", B::SetKind(K::Bullet), kind == Some(K::Bullet), theme::SANS),
            tb("1.", B::SetKind(K::Numbered), kind == Some(K::Numbered), theme::SANS),
            tb("☐", B::SetKind(K::Todo(false)), matches!(kind, Some(K::Todo(_))), theme::SANS),
            tb("❝", B::SetKind(K::Quote), kind == Some(K::Quote), theme::SANS),
            tb("$$", B::SetKind(K::Formula), kind == Some(K::Formula), theme::MONO),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .wrap();
        let paper = container(column![header, Space::new().height(8), tools, Space::new().height(12), t.doc.view().map(Message::Blocks)])
            .padding(Padding { top: 28.0, right: if t.docked { 28.0 } else { 64.0 }, bottom: 64.0, left: 28.0 })
            .max_width(if t.docked { 520.0 } else { 820.0 })
            .width(Length::Fill)
            .style(theme::paper);
        let page = container(paper).padding(Padding { top: 20.0, right: 20.0, bottom: 40.0, left: 20.0 }).center_x(Length::Fill);
        container(scrollable(page).style(theme::scroll_dark).height(Length::Fill).width(Length::Fill)).style(theme::surface).width(Length::Fill).height(Length::Fill).into()
    }

    /// The notebook of the pane messages are for.
    pub(crate) fn notebook_id(&self) -> Option<String> {
        self.pane().map(|o| o.id.clone())
    }

    /// The sheet the page menu is about: the one its hold menu was opened on, else the sheet
    /// in focus (a side sheet too, not only the row's main page: deleting "this page" while a
    /// side sheet was in view used to take the whole row): its node and spec.
    pub fn page_in_view(&self) -> Option<(String, SheetSpec)> {
        self.page_target().map(|p| (p.node.clone(), p.spec.clone()))
    }

    /// [`App::page_in_view`] with where the sheet is (side, number, main page).
    pub fn page_target(&self) -> Option<&n0te_core::layout::Placed> {
        let o = self.pane()?;
        let held = self.chrome.page_for.as_deref().and_then(|n| o.pages.pages.iter().map(|p| &p.placed).find(|p| p.node == n));
        held.or_else(|| o.pages.sheet_in_view(&o.camera))
    }

    /// The open notebook is someone else's and we may only read it.
    pub fn read_only(&self) -> bool {
        self.notebook_id().is_some_and(|id| self.read_only_nb(&id))
    }

    /// Notebook `nb` is someone else's and we may only read it.
    pub fn read_only_nb(&self, nb: &str) -> bool {
        self.joined.iter().any(|j| j.notebook == nb && !j.write)
    }

    /// Changes the open notebook, saves it and lays its pages out again (in every pane showing
    /// it: they share the document).
    /// A page edit in the pane's notebook (add, delete, move, rename, paper, size …): one step
    /// that Strg+Z / the undo button takes back, in the same timeline as the ink.
    pub(crate) fn edit_notebook(&mut self, f: impl FnOnce(&Notebook) -> n0te_core::Result<()>) {
        self.change_notebook(true, f);
    }

    /// Turns pages of the pane's notebook by `quarters` quarter turns (−1 back) with everything
    /// on them, PDF pages too (core `Notebook::turn` + `Sheet::turn_page`); boards and PDF pages
    /// with inserted space stay. With `record` one step of the undo timeline (undo turns them
    /// back). How many turned.
    pub(crate) fn turn_pages(&mut self, nodes: &[String], quarters: i32, record: bool) -> usize {
        let Some(nb) = self.pane().map(|o| o.id.clone()) else { return 0 };
        let mut turned: Vec<(String, String, f32, f32)> = Vec::new();
        let mut refused = 0;
        self.edit_notebook_quietly(|n| {
            for node in nodes {
                match n.turn(node, quarters) {
                    Ok((sheet, before, _)) => turned.push((node.clone(), sheet, before.width, before.height)),
                    Err(_) => refused += 1,
                }
            }
            Ok(())
        });
        let q = n0te_core::turn::quarters(quarters);
        // A page whose content can't turn takes its size back (size and content never disagree).
        let mut failed = Vec::new();
        for (node, sheet, w, h) in &turned {
            if !self.edit_kept(&nb, sheet, |s| s.turn_page(q, *w, *h).map(|_| ())) {
                failed.push(node.clone());
            }
        }
        if !failed.is_empty() {
            self.edit_notebook_quietly(|n| {
                for node in &failed {
                    let _ = n.turn(node, -quarters);
                }
                Ok(())
            });
            turned.retain(|t| !failed.contains(&t.0));
            refused += failed.len();
        }
        if record && !turned.is_empty() {
            self.remember(crate::tablet::Edit::Turn(nb, turned.iter().map(|t| t.0.clone()).collect(), quarters));
            self.undo_delete = None;
        }
        if record {
            let n = turned.len();
            let said = match (n, refused) {
                (0, _) if nodes.len() == 1 => tr("Diese Seite dreht sich nicht (Board, Textseite oder PDF mit eingefügtem Platz)").to_string(),
                (0, _) => tr("Keine dieser Seiten dreht sich").to_string(),
                (1, 0) => tr("Seite gedreht").to_string(),
                (n, 0) => trf("{} Seiten gedreht", &[&n]),
                (n, r) => trf("{} Seiten gedreht · {} nicht (Board, Textseite oder PDF mit eingefügtem Platz)", &[&n, &r]),
            };
            self.say(said);
        }
        turned.len()
    }

    /// Like [`App::edit_notebook`] for what is no page edit (a fold, a mark): not undone.
    pub(crate) fn edit_notebook_quietly(&mut self, f: impl FnOnce(&Notebook) -> n0te_core::Result<()>) {
        self.change_notebook(false, f);
    }

    fn change_notebook(&mut self, undoable: bool, f: impl FnOnce(&Notebook) -> n0te_core::Result<()>) {
        if self.read_only() {
            self.say(tr("Nur lesen: Seiten ändert, wer dich eingeladen hat"));
            return;
        }
        let Some(o) = self.pane() else { return };
        let done = if undoable { o.nb.undoable(f) } else { f(&o.nb) };
        // Only a step that changed something (a name confirmed unchanged is none): else the
        // next undo would take back an older page edit.
        if undoable && done.is_ok() && o.nb.last_step_recorded() {
            let id = o.id.clone();
            self.tablet.undo.push(crate::tablet::Edit::Notebook(id));
            self.tablet.redo.clear();
            // "Rückgängig" in the toast belongs to a delete just made, not to an older one.
            self.undo_delete = None;
        }
        let Some(o) = self.pane() else { return };
        let saved = self.lib.save_notebook(&o.nb);
        let id = o.id.clone();
        self.saved_here(&id);
        self.relayout_book(&id);
        self.changed(&id, Some(&[]));
        self.report_save(saved);
        if let Err(e) = done {
            self.say(trf("Nicht geändert: {}", &[&e]));
        }
    }

    /// Lays out every pane showing notebook `id` again (its document changed), keeping their
    /// cameras.
    pub(crate) fn relayout_book(&mut self, id: &str) {
        let layout = self.settings.layout();
        let Screen::Notebook(s) = &mut self.screen else { return };
        for o in s.panes.iter_mut().filter(|o| o.id == id) {
            o.rows = o.nb.outline(false);
            o.marked = o.nb.marked();
            o.pages.relayout(nl::layout(&o.rows, &o.nb.outline(true), layout));
            o.camera = o.pages.clamp(o.camera);
        }
        self.slides_relayout();
    }

    /// Every notebook on screen laid out again (the gaps between pages changed).
    fn relayout_all(&mut self) {
        let shown = match &self.screen {
            Screen::Notebook(s) => s.notebooks(),
            Screen::Library => Vec::new(),
        };
        for id in shown {
            self.relayout_book(&id);
            self.changed(&id, Some(&[]));
        }
    }

    /// Gives `nodes` the size `w` × `h`; first asks when strokes, images or text would end up past
    /// the edge (they stay stored, but are cut off on screen and in the PDF).
    fn resize(&mut self, nodes: Vec<String>, w: f32, h: f32, done: Option<String>) {
        if self.read_only() {
            self.say(tr("Nur lesen: Seiten ändert, wer dich eingeladen hat"));
            return;
        }
        let Some(o) = self.pane() else { return };
        let mut sheet_of = std::collections::HashMap::new();
        for row in o.nb.outline(true) {
            if let OutlineRow::Sheet { node, sheet_id, left, right, .. } = row {
                sheet_of.insert(node, sheet_id);
                sheet_of.extend(left.into_iter().chain(right).map(|s| (s.node, s.sheet_id)));
            }
        }
        let mut total = n0te_core::sheet::Outside::default();
        let mut pages = 0;
        for n in &nodes {
            let Some(sheet) = sheet_of.get(n).and_then(|sid| self.lib.load_sheet(&o.id, sid).ok()) else { continue };
            let out = sheet.outside(w, h);
            if !out.is_empty() {
                pages += 1;
                total.add(out);
            }
        }
        if total.is_empty() {
            self.apply_size(&nodes, w, h, done);
        } else {
            self.size_warning = Some(SizeWarning { nodes, w, h, what: describe_outside(&total), count: total.strokes + total.images + total.texts, pages, done });
        }
    }

    fn apply_size(&mut self, nodes: &[String], w: f32, h: f32, done: Option<String>) {
        self.edit_notebook(|nb| {
            for n in nodes {
                nb.set_size(n, w, h)?;
            }
            Ok(())
        });
        if let Some(d) = done {
            self.say(d);
        }
    }

    /// The warning before a size change cuts content off.
    fn size_warning_view<'a>(&'a self, w: &'a SizeWarning) -> Element<'a, Message> {
        let one = w.count == 1;
        let where_ = if w.pages > 1 { trf(" (auf {} Seiten)", &[&w.pages]) } else { String::new() };
        let col = column![
            theme::heading(tr("Nicht alles passt auf die Seite"), 22.0),
            text(if one {
                trf("{} ragt dann über den Rand{} und wird abgeschnitten, auch im PDF.", &[&w.what, &where_])
            } else {
                trf("{} ragen dann über den Rand{} und werden abgeschnitten, auch im PDF.", &[&w.what, &where_])
            })
            .size(15),
            text(tr("Gelöscht wird nichts: wird die Seite wieder größer, ist alles wieder da.")).size(13).color(theme::p().muted),
            row![
                Space::new().width(Length::Fill),
                crate::ui::btn(tr("Abbrechen"), crate::ui::Kind::Quiet).on_press(Message::ConfirmSize(false)),
                Space::new().width(8),
                crate::ui::btn(tr("Trotzdem ändern"), crate::ui::Kind::Primary).on_press(Message::ConfirmSize(true)),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(14);
        crate::ui::centered(container(col).padding(24).width(Length::Fixed(520.0)).style(theme::panel))
    }

    /// The touch keyboard follows what is wanted (see [`crate::tablet::keyboard::State`]): asked
    /// on the window's thread (Windows; tests only keep the state).
    fn touch_keyboard(&mut self, task: Task<Message>) -> Task<Message> {
        let editing = crate::mode() == crate::Mode::Tablet && self.editing.is_some();
        let want = self.kb.wanted(editing);
        if want == self.kb.shown {
            return task;
        }
        self.kb.shown = want;
        if !self.persist_settings {
            return task;
        }
        let toggle = self.kb.may_toggle(editing);
        let ask = iced::window::latest().and_then(move |id| iced::window::run(id, move |w| crate::tablet::keyboard::set_visible_on(w, want, toggle))).discard();
        Task::batch([task, ask])
    }

    /// A touchpad gesture: a pinch zooms around the fingers (and pans as they move) in the pane
    /// under them, a swipe that ends in motion lets the page glide on (in the active pane: the
    /// swipe scrolled it, which made it active), fingers on the touchpad catch it.
    fn gesture(&mut self, g: Gesture) -> Task<Message> {
        let Screen::Notebook(s) = &self.screen else {
            self.pinch = None;
            self.glide = None;
            return Task::none();
        };
        match g {
            Gesture::PinchBegin { x, y } => {
                self.glide = None;
                // Only over the pages (not the outline, the bars or a panel).
                let under = s.panes.iter().find(|o| {
                    let c = o.camera;
                    let p = Point::new(x - c.origin.x, y - c.origin.y);
                    p.x >= 0.0 && p.y >= 0.0 && p.x <= c.viewport.width && p.y <= c.viewport.height && !crate::editor::floating(self, s, o).iter().any(|r| r.contains(Point::new(x, y)))
                });
                let panel = self.page_panel || self.share.is_some() || self.history.is_some() || self.export.is_some() || self.share_map.is_some() || self.show_settings || self.plot_edit.is_some();
                self.pinch = under.filter(|_| !panel).map(|o| (o.key, o.camera.zoom, Point::new(x - o.camera.origin.x, y - o.camera.origin.y)));
                if let Some((key, ..)) = self.pinch {
                    self.activate(key);
                }
                Task::none()
            }
            Gesture::Pinch { scale, dx, dy } => {
                let Some((key, z0, p)) = self.pinch else { return Task::none() };
                let Some(o) = s.pane(key) else { return Task::none() };
                let c = o.camera;
                // The page point under the fingers stays under them while they move and spread.
                let anchor = Point::new(c.x + p.x / c.zoom, c.y + p.y / c.zoom);
                let p = Point::new(p.x + dx, p.y + dy);
                // The zoom locked (its chip): the fingers only move the pages.
                let zoom = if o.zoom_lock { c.zoom } else { (z0 * scale).clamp(pages::MIN_ZOOM, pages::MAX_ZOOM) };
                let next = o.pages.clamp(Camera { x: anchor.x - p.x / zoom, y: anchor.y - p.y / zoom, zoom, ..c });
                self.pinch = Some((key, z0, p));
                self.handle(Message::Pane(key, Box::new(Message::Camera(next))))
            }
            Gesture::PinchEnd => {
                self.pinch = None;
                Task::none()
            }
            Gesture::Fling { vx, vy } => {
                if self.settings.momentum && self.pinch.is_none() {
                    self.glide = Some((s.active, vx, vy, Instant::now()));
                }
                Task::none()
            }
            Gesture::Touch => {
                self.glide = None;
                Task::none()
            }
        }
    }

    /// One frame of a gliding page: it slows down like on paper (time constant 0.35 s) and stops
    /// at the notebook's edge.
    fn glide_step(&mut self, now: Instant) -> Task<Message> {
        let Some((key, vx, vy, last)) = self.glide else { return Task::none() };
        let Some(o) = (match &self.screen {
            Screen::Notebook(s) => s.pane(key),
            Screen::Library => None,
        }) else {
            self.glide = None;
            return Task::none();
        };
        let dt = now.saturating_duration_since(last).as_secs_f32().min(0.05);
        let c = o.camera;
        let want = Camera { x: c.x + vx * dt / c.zoom, y: c.y + vy * dt / c.zoom, ..c };
        let next = o.pages.clamp(want);
        let decay = (-dt / 0.35).exp();
        // An axis that hit the edge stops; the other glides on.
        let vx = if (next.x - want.x).abs() > 0.01 { 0.0 } else { vx * decay };
        let vy = if (next.y - want.y).abs() > 0.01 { 0.0 } else { vy * decay };
        self.glide = (vx.hypot(vy) > 20.0).then_some((key, vx, vy, now));
        if next == c {
            return Task::none();
        }
        self.handle(Message::Pane(key, Box::new(Message::Camera(next))))
    }

    /// Writes a sheet of notebook `nb` and makes every pane showing it read it again; the same
    /// text page open (and not typed in) in another pane shows the new text.
    pub(crate) fn store_sheet(&mut self, nb: &str, sheet_id: &str, sheet: &Sheet) {
        if let Err(e) = self.lib.save_sheet(nb, sheet_id, sheet) {
            self.say(trf("Speichern fehlgeschlagen: {}", &[&e]));
        }
        self.saved_here(nb);
        self.redraw_sheet(nb, sheet_id, sheet);
    }

    /// A notebook that could not be stored is told (else the change shows on screen but is gone
    /// after a restart).
    fn report_save(&mut self, saved: n0te_core::Result<()>) {
        if let Err(e) = saved {
            self.say(trf("Speichern fehlgeschlagen: {}", &[&e]));
        }
    }

    /// Notebook `nb` was just saved by this app: the next look for saves elsewhere doesn't read
    /// it all again for that.
    pub(crate) fn saved_here(&mut self, nb: &str) {
        if let Some(s) = self.stamps.get_mut(nb) {
            *s = self.lib.change_stamp(nb);
        }
    }

    /// Every pane showing sheet `sheet_id` of notebook `nb` shows it as `sheet` is now (just
    /// stored, or about to be); the same text page open (and not typed in) in another pane
    /// shows the new text.
    pub(crate) fn redraw_sheet(&mut self, nb: &str, sheet_id: &str, sheet: &Sheet) {
        let lib = self.lib.clone();
        if let Screen::Notebook(s) = &mut self.screen {
            let body = sheet.page_text();
            for o in s.panes.iter_mut().filter(|o| o.id == nb) {
                o.pages.reload_sheet_from(sheet_id, sheet);
                if let Some(t) = &mut o.text_page
                    && t.sheet_id == sheet_id
                    && !t.dirty
                    && t.saved != body
                    && lib.refresh_sheet(nb, sheet_id, &t.sheet).unwrap_or(false)
                {
                    t.saved = t.sheet.page_text();
                    t.doc = crate::blocks::Doc::from_markdown(&t.saved);
                }
            }
        }
        self.changed(nb, Some(&[sheet_id.to_string()]));
    }

    /// Saves the box being edited (text, and with `place` its position/size).
    fn save_text(&mut self, place: bool) {
        let Some(e) = self.editing.as_mut() else { return };
        let text = e.content.text();
        let text = text.strip_suffix('\n').unwrap_or(&text).to_string();
        let _ = e.sheet.set_text(&e.box_id, &text);
        if place {
            let _ = e.sheet.place_text_box(&e.box_id, e.x, e.y, e.w, e.size);
        }
        e.dirty = false;
        let (nb, sheet_id, sheet) = (e.notebook.clone(), e.sheet_id.clone(), Sheet::load(0, &e.sheet.snapshot().unwrap_or_default()));
        if let Ok(sheet) = sheet {
            self.store_sheet(&nb, &sheet_id, &sheet);
        }
    }

    /// Everything typed and not stored yet is stored now (the text box being edited, text
    /// pages typed in, in every pane), before the app ends.
    pub fn save_all(&mut self) {
        self.finish_text();
        for key in self.pane_keys() {
            self.in_pane(key, |app| {
                if app.pane().and_then(|o| o.text_page.as_ref()).is_some_and(|t| t.dirty) {
                    app.save_text_page();
                }
            });
        }
    }

    /// Ends editing: saves; an empty box is removed.
    pub(crate) fn finish_text(&mut self) {
        if self.editing.is_none() {
            return;
        }
        self.save_text(true);
        if let Some(e) = self.editing.take()
            && e.content.text().trim().is_empty()
        {
            let _ = e.sheet.remove(std::slice::from_ref(&e.box_id));
            self.store_sheet(&e.notebook, &e.sheet_id, &e.sheet);
        }
    }

    fn edit_text(&mut self, sheet_id: &str, box_id: &str) -> Task<Message> {
        if self.editing.as_ref().is_some_and(|e| e.box_id == box_id) {
            return Task::none();
        }
        self.finish_text();
        let Some(nb) = self.notebook_id() else { return Task::none() };
        let Ok(sheet) = self.lib.load_sheet(&nb, sheet_id) else { return Task::none() };
        // pkg2 Q: a link card opens its link instead.
        if let Some(c) = sheet.card(box_id) {
            return self.handle(Message::OpenLink(crate::pages::LinkHit::Uri(c.info.url)));
        }
        let Some(tb) = sheet.text_boxes().into_iter().find(|t| t.id == box_id) else { return Task::none() };
        let mut content = text_editor::Content::with_text(&tb.text);
        content.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
        let pane = self.pane().map(|o| o.key).unwrap_or_default();
        self.editing = Some(Editing { pane, notebook: nb, sheet_id: sheet_id.to_string(), box_id: box_id.to_string(), sheet, content, x: tb.x, y: tb.y, w: tb.w, size: tb.size, dirty: false, last_change: Instant::now() });
        iced::widget::operation::focus(editor_id())
    }

    fn new_text(&mut self, sheet_id: &str, x: f32, y: f32) -> Task<Message> {
        self.finish_text();
        let Some(nb) = self.notebook_id() else { return Task::none() };
        let page_w = self.pane().and_then(|o| o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet_id)).map(|p| p.placed.rect.width()).unwrap_or(595.0);
        let Ok(sheet) = self.lib.load_sheet(&nb, sheet_id) else { return Task::none() };
        let w = (page_w - x - 24.0).clamp(80.0, 360.0);
        let Ok(id) = sheet.add_text_box(x, y, w, 14.0, "") else { return Task::none() };
        self.store_sheet(&nb, sheet_id, &sheet);
        self.edit_text(sheet_id, &id)
    }

    /// Text boxes over the canvas: the edited one as an editor with grips, the others as
    /// rendered Markdown (a click edits).
    fn text_layers<'a>(&'a self, o: &'a Open) -> Vec<Element<'a, Message>> {
        let cam = o.camera;
        if cam.viewport.width <= 0.0 || cam.zoom < 0.2 {
            return Vec::new();
        }
        let mut out: Vec<Element<'a, Message>> = Vec::new();
        // The box being typed into shows as an editor in its pane only.
        let editing = self.editing.as_ref().filter(|e| e.pane == o.key);
        // While zooming: sizes of a few steps only (each new size shapes all the text anew).
        let z = if o.zoomed_at.is_some_and(|t| t.elapsed() < TEXT_SETTLE) { text_zoom(cam.zoom) } else { cam.zoom };
        // pkg2 Q: link cards, and the lines under pictures and quotes from the web.
        let from_web = o.pages.visible_from_web(&cam);
        let sources_on = self.settings.web_sources;
        let card_of = |sheet: &str, id: &str| from_web.iter().filter(|w| w.0 == sheet).flat_map(|w| w.2.iter()).find(|(c, _)| c.id == id);
        let quote_line = |sheet: &str, id: &str| from_web.iter().filter(|w| w.0 == sheet).flat_map(|w| w.3.iter()).find(|(l, _)| !l.image && l.id == id).map(|(l, _)| l.source.clone());
        for (sheet, page, lines) in from_web.iter().filter(|_| sources_on).map(|w| (&w.0, w.1, &w.3)) {
            let _ = sheet;
            for (l, b) in lines {
                let Some(b) = b else { continue };
                let x = (page.x0 + b.x0 - cam.x) * cam.zoom;
                let y = (page.y0 + b.y1 + n0te_core::sheet::SOURCE_GAP - cam.y) * cam.zoom;
                out.push(pin(crate::webcards::source_line(&l.source, b.width().max(160.0) * z, z)).x(x).y(y).into());
            }
        }
        for (sheet, page, tb) in o.pages.visible_texts(&cam) {
            if editing.is_some_and(|e| e.box_id == tb.id) {
                continue;
            }
            if let Some((c, file)) = card_of(&sheet, &tb.id).filter(|(c, _)| c.angle == 0.0) {
                let x = (page.x0 + c.x - cam.x) * cam.zoom;
                let y = (page.y0 + c.y - cam.y) * cam.zoom;
                out.push(pin(crate::webcards::card(c, file.as_deref(), z)).x(x).y(y).into());
                continue;
            }
            // pkg2 V: a timestamp chip is drawn as one (video/).
            if o.pages.is_chip(&sheet, &tb.id) {
                continue;
            }
            let x = (page.x0 + tb.x - cam.x) * cam.zoom;
            let y = (page.y0 + tb.y - cam.y) * cam.zoom;
            // Turned: drawn turned on a canvas (typing shows it upright).
            if tb.angle != 0.0 {
                let (turned, (dx, dy)) = crate::turned_text::view(&tb, cam.zoom);
                let area = mouse_area(turned).on_press(Message::EditText(sheet.clone(), tb.id.clone())).interaction(iced::mouse::Interaction::Text);
                // A right click on it: selected (n0te Tablet) or the hold menu, as on the page.
                let area = crate::widgets::pointer(area).on_right(|at| Message::Chrome(crate::editor::Msg::Hold(at))).hold_by_touch(false);
                out.push(pin(area).x(x + dx).y(y + dy).into());
                continue;
            }
            let body = crate::markdown::view(&tb.text, tb.size * z, tb.w * z, open_uri);
            // pkg2 Q: a quote from the web: its source under it.
            let body = match quote_line(&sheet, &tb.id).filter(|_| sources_on) {
                Some(src) => column![body, crate::webcards::source_line(&src, tb.w.max(160.0) * z, z)].spacing(n0te_core::sheet::SOURCE_GAP * z).into(),
                None => body,
            };
            let on_press = if tb.id == n0te_core::sheet::BODY_ID {
                let docked = o.pages.pages.iter().any(|p| p.placed.sheet_id == sheet && p.placed.side != 0);
                Message::OpenTextPage(sheet.clone(), docked)
            } else {
                Message::EditText(sheet.clone(), tb.id.clone())
            };
            let area = mouse_area(body).on_press(on_press).interaction(iced::mouse::Interaction::Text);
            let area = crate::widgets::pointer(area).on_right(|at| Message::Chrome(crate::editor::Msg::Hold(at))).hold_by_touch(false);
            out.push(pin(area).x(x).y(y).into());
        }
        if let Some(e) = editing
            && let Some(page) = o.pages.pages.iter().find(|p| p.placed.sheet_id == e.sheet_id).map(|p| p.placed.rect)
        {
            let x = (page.x0 + e.x - cam.x) * cam.zoom;
            let y = (page.y0 + e.y - cam.y) * cam.zoom;
            // Size, delete and done are in the bar (the text tools, as on the tablet); the box
            // keeps its grips to move it and to set its width.
            let tools = row![
                crate::widgets::tip(crate::widgets::grip("⠿", iced::mouse::Interaction::Grab, Message::MoveText, Message::PlaceText), tr("Ziehen: verschieben")),
                Space::new().width(Length::Fill),
                crate::widgets::tip(crate::widgets::grip("↔", iced::mouse::Interaction::ResizingHorizontally, Message::ResizeText, Message::PlaceText), tr("Ziehen: Breite")),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .width(Length::Fixed((e.w * cam.zoom).max(150.0)));
            let editor = text_editor(&e.content)
                .id(editor_id())
                .on_action(Message::EditAction)
                .size(e.size * cam.zoom)
                .font(theme::SANS)
                .padding(4)
                .placeholder(tr("Text, Markdown: # Titel, - Punkt, **fett**, $x^2$"))
                .style(theme::editor_on_paper_framed)
                .highlight_with::<crate::mdstyle::MdInline>((), crate::mdstyle::format);
            out.push(pin(column![tools, container(editor).width(Length::Fixed(e.w * cam.zoom))].spacing(4)).x(x - 4.0).y(y - 32.0).into());
        }
        out
    }

    /// Lays the open notebook out again after a structural change (keeps the cameras).
    fn relayout(&mut self) {
        let Some(id) = self.notebook_id() else { return };
        self.relayout_book(&id);
        self.changed(&id, Some(&[]));
    }

    /// A PDF: in the library a new notebook named after the file, in a notebook new pages
    /// right after the current one.
    fn import_pdf(&mut self, path: &Path) {
        let Some(pdf) = self.pdf.clone() else { return self.say(trf("PDF geht nicht: {} fehlt", &[&pdf::PDFIUM])) };
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => return self.say(trf("Nicht lesbar: {}", &[&e])),
        };
        let name = path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_else(|| "PDF".into());
        self.pdf_used(path);
        match &self.screen {
            Screen::Notebook(o) => {
                // Where "PDF einfügen" says: at the start, after a page (the one in view), at the end.
                let (parent, index) = n0te_core::import::position(&o.nb.outline(true), &self.pdf_pick.place);
                match pdf.import(&self.lib, &o.nb, bytes, parent.as_deref(), index, if self.settings.pdf_chapters { 2 } else { 0 }) {
                    Ok(n) => {
                        self.relayout();
                        self.say(trf("{} Seiten aus „{}“ eingefügt", &[&n, &name]));
                    }
                    Err(e) => self.say(trf("Import fehlgeschlagen: {}", &[&e])),
                }
            }
            Screen::Library => {
                let made = self.lib.create_notebook(&name).map_err(|e| e.to_string()).and_then(|nb| pdf.import(&self.lib, &nb, bytes, None, 0, if self.settings.pdf_chapters { 2 } else { 0 }).map(|_| nb.id()));
                match made {
                    Ok(id) => {
                        self.refresh();
                        let _ = self.open(&id);
                    }
                    Err(e) => self.say(trf("Import fehlgeschlagen: {}", &[&e])),
                }
            }
        }
    }

    /// Notebook `id` as a `.n0te` file in the export folder (on a worker thread: its PDFs and
    /// pictures go in too). Pages still being saved are written first; one export at a time.
    fn export_bundle(&mut self, id: String) -> Task<Message> {
        if self.exporting {
            self.say(tr("Der Export läuft noch …"));
            return Task::none();
        }
        self.exporting = true;
        self.save_all();
        crate::saver::flush();
        let title = self.entries.iter().find(|e| e.id == id).map(|e| e.title.clone()).or_else(|| self.lib.load_notebook(&id).ok().map(|nb| nb.title())).unwrap_or_default();
        let path = free_path(&self.export_dir, if title.trim().is_empty() { tr("Notizbuch") } else { &title }, "n0te");
        let root = self.lib.root().to_path_buf();
        self.say(tr("Exportiere …"));
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let r = Library::open(&root)
                .and_then(|lib| lib.export_bundle(&id))
                .map_err(|e| e.to_string())
                .and_then(|bytes| n0te_core::store::write_atomic(&path, &bytes).map(|_| path).map_err(|e| trf("Speichern fehlgeschlagen: {}", &[&e])));
            let _ = tx.send(r);
        });
        Task::perform(rx, |r| Message::ExportedBundle(r.unwrap_or_else(|_| Err(tr("abgebrochen").into()))))
    }

    /// Writes the PDF to ~/Downloads (a free name) and remembers it for "ÖFFNEN". What was just
    /// typed goes in too; the pages are put together on a worker thread (a long notebook takes a
    /// while), the window carries on meanwhile.
    fn export_pdf(&mut self, what: ExportWhat) -> Task<Message> {
        let Some(pdf) = self.pdf.clone() else {
            self.say(trf("PDF geht nicht: {} fehlt", &[&pdf::PDFIUM]));
            return Task::none();
        };
        if self.exporting {
            self.say(tr("Der Export läuft noch …"));
            return Task::none();
        }
        let Screen::Notebook(o) = &self.screen else { return Task::none() };
        // (The same list the dialog's preview shows.)
        let selected: Option<Vec<String>> = library::export_selection(o, &self.export.clone().unwrap_or_default(), what);
        let order = if self.settings.export_sides_at_end { n0te_pdf::notebook::ExportOrder::SidesAtEnd } else { n0te_pdf::notebook::ExportOrder::Inline };
        self.write_pdf(pdf, selected, order)
    }

    /// 1.0 "Seiten teilen": the pages `ids` as a PDF in exactly that order (share_map.rs).
    pub(crate) fn export_listed(&mut self, ids: Vec<String>) -> Task<Message> {
        let Some(pdf) = self.pdf.clone() else {
            self.say(trf("PDF geht nicht: {} fehlt", &[&pdf::PDFIUM]));
            return Task::none();
        };
        if self.exporting {
            self.say(tr("Der Export läuft noch …"));
            return Task::none();
        }
        self.write_pdf(pdf, Some(ids), n0te_pdf::notebook::ExportOrder::AsListed)
    }

    /// Writes the PDF of `selected` (None: all) in `order` (see [`App::export_pdf`]).
    fn write_pdf(&mut self, pdf: Arc<Pdf>, selected: Option<Vec<String>>, order: n0te_pdf::notebook::ExportOrder) -> Task<Message> {
        let Screen::Notebook(o) = &self.screen else { return Task::none() };
        if selected.as_ref().is_some_and(|s| s.is_empty()) {
            self.say(tr("Keine Seite gewählt"));
            return Task::none();
        }
        let (id, title) = (o.id.clone(), o.nb.title());
        // pkg2 V: a notebook with videos goes out with them as "Videos" says.
        let videos = (!o.nb.videos().is_empty()).then_some(self.video.export);
        // Typed text and n0te Tablet's pages still on their way to disk go into the PDF too.
        self.save_all();
        crate::saver::flush();
        // (For a web page's file field: a folder of its own, named after the notebook; pkg2 T.)
        let path = match self.upload_dir() {
            Some(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                dir.join(n0te_core::webfiles::upload_name(&title, "pdf"))
            }
            None => free_path(&self.export_dir, &title, "pdf"),
        };
        let root = self.lib.root().to_path_buf();
        self.export = None;
        self.exporting = true;
        self.say(tr("Exportiere …"));
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let r = Library::open(&root)
                .and_then(|lib| lib.load_notebook(&id).map(|nb| (lib, nb)))
                .map_err(|e| e.to_string())
                .and_then(|(lib, nb)| match videos {
                    Some(v) => pdf.export_videos(&lib, &nb, selected.as_deref(), order, v),
                    None => pdf.export(&lib, &nb, selected.as_deref(), order),
                })
                .and_then(|(bytes, pages)| n0te_core::store::write_atomic(&path, &bytes).map(|_| (path, pages)).map_err(|e| trf("Speichern fehlgeschlagen: {}", &[&e])));
            let _ = tx.send(r);
        });
        Task::perform(rx, |r| Message::Exported(r.unwrap_or_else(|_| Err(tr("abgebrochen").into()))))
    }

    /// Global shortcuts (keys no focused widget consumed).
    /// Looks for an update on a worker thread (Windows; downloads it when there is one).
    fn check_update(&mut self) -> Task<Message> {
        if !crate::updater::supported() || self.update == crate::updater::Status::Checking {
            return Task::none();
        }
        self.update_at = Some(Instant::now());
        self.update = crate::updater::Status::Checking;
        let repo = self.settings.update_repo.clone();
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::updater::check(&repo));
        });
        Task::perform(rx, |r| Message::UpdateStatus(r.unwrap_or(crate::updater::Status::Idle)))
    }

    fn shortcut(&mut self, key: Key, m: keyboard::Modifiers) -> Task<Message> {
        // The camera panel is on top of everything: Esc closes it (and lets go of the camera).
        if self.scan.is_some() {
            if let Key::Named(Named::Escape) = key.as_ref() {
                self.scan = None;
            }
            return Task::none();
        }
        // pkg F2: a menu, a question, a dialog of friends: Esc closes it, the rest waits.
        if crate::friends::covers_page(self) {
            if let Key::Named(Named::Escape) = key.as_ref() {
                crate::friends::escape(self);
            }
            return Task::none();
        }
        // The palette takes the arrows and Esc while it is open.
        if self.palette.is_some() {
            return match key.as_ref() {
                Key::Named(Named::ArrowDown) => self.handle(Message::PaletteMove(1)),
                Key::Named(Named::ArrowUp) => self.handle(Message::PaletteMove(-1)),
                Key::Named(Named::Escape) => {
                    self.palette = None;
                    Task::none()
                }
                _ => Task::none(),
            };
        }
        if self.size_warning.is_some() {
            return match key.as_ref() {
                Key::Named(Named::Escape) => self.handle(Message::ConfirmSize(false)),
                Key::Named(Named::Enter) => self.handle(Message::ConfirmSize(true)),
                _ => Task::none(),
            };
        }
        // "Seiten teilen": Esc closes it, the rest waits.
        if self.share_map.is_some() {
            return if let Key::Named(Named::Escape) = key.as_ref() { self.handle(Message::ShareMap(crate::share_map::Msg::Close)) } else { Task::none() };
        }
        // "Wohin?" and "In Seiten umwandeln" take the keys while they ask.
        if self.incoming.is_some() || self.board_pages.is_some() {
            if let Key::Named(Named::Escape) = key.as_ref() {
                self.incoming = None;
                self.board_pages = None;
            }
            return Task::none();
        }
        // The plot panel is open: Esc leaves a row being edited or cancels, the rest waits.
        if self.plot_edit.is_some() {
            return match key.as_ref() {
                Key::Named(Named::Escape) => self.handle(Message::Plot(crate::plots::Msg::Escape)),
                _ => Task::none(),
            };
        }
        // pkg2 V: "+ → Video" closes with Esc; the player's keys (Alt+K, J, L, ",", ".", T, S, W).
        if self.video.ask.is_some() {
            if let Key::Named(Named::Escape) = key.as_ref() {
                self.video.ask = None;
            }
            return Task::none();
        }
        if let Some(t) = crate::video::shortcut(self, &key, m) {
            return t;
        }
        // pkg F2: a note opened on the page, the sheet to write on.
        if let Key::Named(Named::Escape) = key.as_ref()
            && crate::friends::escape(self)
        {
            return Task::none();
        }
        // Live web pages: their dialog or menu closes, a page full screen goes back.
        if let Key::Named(Named::Escape) = key.as_ref()
            && self.web_page_escape()
        {
            return Task::none();
        }
        // The bar editor has the keyboard to itself (Esc goes back a step).
        if self.bar_edit.open {
            return crate::bar_editor::key(self, &key, m);
        }
        // A menu of the editor's bar or chips, a dialog over the notebook: Esc closes it.
        if let Key::Named(Named::Escape) = key.as_ref()
            && (self.chrome.menu.is_some() || self.page_panel || self.history.is_some() || self.share.is_some() || self.show_pdf_import)
        {
            self.chrome.menu = None;
            self.page_panel = false;
            self.size_text = None;
            self.history = None;
            self.share = None;
            self.show_pdf_import = false;
            return Task::none();
        }
        // A page menu or rename dialog of the outline, the ⧉ menu: Esc closes them, the rest waits.
        if let Screen::Notebook(s) = &mut self.screen
            && (s.menu.is_some() || s.panes.iter().any(|o| o.outline.menu.is_some() || o.outline.renaming.is_some()))
        {
            if let Key::Named(Named::Escape) = key.as_ref() {
                s.menu = None;
                for o in &mut s.panes {
                    o.outline.menu = None;
                    o.outline.asked = None;
                    o.outline.renaming = None;
                }
            }
            return Task::none();
        }
        // The Werkstatt takes the keys: Esc leaves it (the copy is dropped).
        if self.workshop.is_some() {
            return if let Key::Named(Named::Escape) = key.as_ref() { crate::workshop::update(self, crate::workshop::Msg::Cancel) } else { Task::none() };
        }
        // The settings screen: Esc closes its dialog, then the settings.
        if self.show_settings {
            return if let Key::Named(Named::Escape) = key.as_ref() { crate::settings_ui::escape(self) } else { Task::none() };
        }
        if self.show_help || self.show_settings {
            if let Key::Named(Named::Escape | Named::F1) = key.as_ref() {
                self.show_help = false;
                self.show_settings = false;
            }
            return Task::none();
        }
        // Slide mode: the keys turn the slides (not while typing).
        if self.editing.is_none() && !m.command() && self.pane().is_some_and(|o| o.text_page.is_none())
            && let Some(t) = self.slide_key(&key)
        {
            return t;
        }
        // Writing: Ctrl+B / Ctrl+I format like in a word processor (not the outline toggle).
        if m.command() && !m.shift() && let Key::Character(c @ ("b" | "i")) = key.as_ref() {
            let mark = if c == "b" { "**" } else { "*" };
            if let Some(e) = &mut self.editing {
                crate::blocks::wrap_in(&mut e.content, mark);
                e.dirty = true;
                e.last_change = Instant::now();
                return iced::widget::operation::focus(editor_id());
            }
            if self.pane().is_some_and(|o| o.text_page.is_some()) {
                return self.handle(Message::Blocks(crate::blocks::Msg::Wrap(mark)));
            }
        }
        // n0te Tablet, not typing: undo/redo, copy/cut/paste and delete work on the ink.
        if crate::mode() == crate::Mode::Tablet && self.editing.is_none() && self.pane().is_some_and(|o| o.text_page.is_none()) {
            use crate::tablet::Msg as T;
            let t = match (m.command(), m.shift(), key.as_ref()) {
                (true, false, Key::Character("z")) => Some(T::Undo),
                (true, true, Key::Character("z" | "Z")) | (true, _, Key::Character("y")) => Some(T::Redo),
                (true, _, Key::Character("c")) if self.tablet.selection.is_some() => Some(T::Copy),
                (true, _, Key::Character("x")) if self.tablet.selection.is_some() => Some(T::Cut),
                (true, _, Key::Character("v")) if !self.tablet.clip_is_empty() => Some(T::Paste),
                (false, _, Key::Named(Named::Delete | Named::Backspace)) if self.tablet.selection.is_some() => Some(T::DeleteSelection),
                (false, _, Key::Named(Named::Escape)) if self.tablet.selection.is_some() => Some(T::ClearSelection),
                // 1–6: the favourites on the page the bar shows.
                (false, false, Key::Character(c @ ("1" | "2" | "3" | "4" | "5" | "6"))) if c.parse::<usize>().is_ok_and(|n| self.tablet.favourite_pages().0 * crate::tablet::FAVOURITES_PAGE + n <= self.tablet.favourites.len()) => {
                    c.parse::<usize>().ok().map(|n| T::Favourite(self.tablet.favourite_pages().0 * crate::tablet::FAVOURITES_PAGE + n - 1))
                }
                _ => None,
            };
            if let Some(t) = t {
                return self.handle(Message::Tablet(t));
            }
        }
        // n0te Laptop, not typing: Ctrl+Z / Ctrl+Y take back and redo the page edits (the
        // same timeline as n0te Tablet's above, without ink).
        if m.command() && self.editing.is_none() && self.pane().is_some_and(|o| o.text_page.is_none()) {
            match (m.shift(), key.as_ref()) {
                // Ctrl+V with nothing of n0te's own copied: a picture from the system clipboard.
                (false, Key::Character("v")) => return self.handle(Message::Picture(crate::images::Msg::Paste)),
                (false, Key::Character("z")) => return self.handle(Message::Tablet(crate::tablet::Msg::Undo)),
                (true, Key::Character("z" | "Z")) | (_, Key::Character("y")) => return self.handle(Message::Tablet(crate::tablet::Msg::Redo)),
                _ => {}
            }
        }
        match (m.command(), key.as_ref()) {
            (true, Key::Character("k")) => return self.handle(Message::OpenPalette),
            (_, Key::Named(Named::F1)) => return self.handle(Message::ShowHelp(true)),
            (true, Key::Character(",")) => return self.handle(Message::ShowSettings(true)),
            (true, Key::Character("o")) => return self.handle(Message::ShowPdfImport(true)),
            (true, Key::Character("f")) => return self.handle(Message::FocusSearch),
            _ => {}
        }
        if let Key::Named(Named::Escape) = key.as_ref() {
            // The web pane's menu, list, address bar or find bar (pkg B).
            if self.web_escape() {
                return Task::none();
            }
            if self.editing.is_some() {
                self.finish_text();
                return Task::none();
            }
            // The library: its menu, dialog, a drag, "Auswählen", one at a time.
            if matches!(self.screen, Screen::Library) && self.shelf.escape() {
                return Task::none();
            }
            if self.pane().is_some_and(|o| o.text_page.is_some()) {
                self.close_text_page();
                return Task::none();
            }
            if self.creating.is_some() || self.show_imports || self.joining.is_some() {
                self.creating = None;
                self.show_imports = false;
                self.joining = None;
                self.join_pin = None;
                return Task::none();
            }
            if matches!(self.screen, Screen::Library) && !self.shelf.query.is_empty() {
                self.shelf.query.clear();
                return Task::none();
            }
            // Search results in the sidebar: the outline again.
            if let Some(search) = self.search_mut().filter(|s| s.active()) {
                search.clear();
                return Task::none();
            }
            // Two notebooks: one shown alone comes back beside the other, then the one beside
            // the main pane closes.
            if let Screen::Notebook(s) = &self.screen
                && s.panes.len() > 1
            {
                let side = s.other(s.main).unwrap_or(s.main);
                return self.handle(Message::Split(if s.maxed.is_some() { split::Msg::Alone(None) } else { split::Msg::Close(side) }));
            }
            return self.handle(Message::Back);
        }
        let Screen::Notebook(o) = &mut self.screen else {
            return match (m.command(), key.as_ref()) {
                (true, Key::Character("n")) => self.handle(Message::StartCreate),
                (true, Key::Character("i")) => self.handle(Message::ShowImports(true)),
                _ => Task::none(),
            };
        };
        let c = o.camera;
        if m.command() {
            return match key.as_ref() {
                Key::Character("0") => self.handle(Message::Zoom(1.0)),
                Key::Character("+" | "=") => self.handle(Message::Zoom(c.zoom * 1.25)),
                Key::Character("-") => self.handle(Message::Zoom(c.zoom / 1.25)),
                Key::Character("b") => self.handle(Message::ToggleSidebar),
                Key::Character("n") => self.handle(Message::NewTextPage),
                Key::Character("m") => self.handle(Message::ToggleNotes),
                Key::Character("e") => self.handle(Message::ShowExport(true)),
                Key::Character("h") => self.handle(Message::ShowHistory(true)),
                // Turned for real, with what is on it (Hoch/Quer is in the page menu).
                Key::Character("r") => self.handle(Message::TurnPages(Vec::new(), 1)),
                Key::Character("R") => self.handle(Message::TurnPages(Vec::new(), -1)),
                Key::Character("t") => {
                    // A text box in the middle of the view, on the page there.
                    let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 3.0);
                    match o.pages.sheet_at(cx, cy).filter(|p| !p.is_board()).map(|p| (p.sheet_id.clone(), cx - p.rect.x0, cy - p.rect.y0)) {
                        Some((sheet, x, y)) => self.handle(Message::NewText(sheet, x, y)),
                        None => Task::none(),
                    }
                }
                _ => Task::none(),
            };
        }
        let current = o.pages.current_number(&c);
        let mains = o.pages.mains();
        let pos = mains.iter().position(|&i| o.pages.pages[i].placed.number >= current).unwrap_or(0);
        let target = match key.as_ref() {
            Key::Named(Named::PageDown) | Key::Named(Named::ArrowRight) => mains.get(pos + 1).copied(),
            Key::Named(Named::PageUp) | Key::Named(Named::ArrowLeft) => pos.checked_sub(1).and_then(|p| mains.get(p).copied()),
            Key::Named(Named::Home) => mains.first().copied(),
            Key::Named(Named::End) => mains.last().copied(),
            _ => None,
        };
        if let Some(i) = target {
            o.camera = o.pages.camera_for(i, &c);
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        // The settings are a screen of their own, over whatever was on screen (settings_ui.rs).
        let base = match &self.screen {
            _ if let Some(st) = &self.workshop => crate::workshop::view(self, st),
            _ if self.show_settings => crate::settings_ui::view(self),
            Screen::Library => crate::shelf::layers(self, library::view(self)),
            Screen::Notebook(s) => split::layers(self, s, sidebar::layers(self, self.notebook_view(s))),
        };
        let overlay: Option<Element<'_, Message>> = if let Some(s) = &self.scan {
            Some(crate::webcam::view(s).map(Message::Scan))
        } else if let Some(w) = &self.size_warning {
            Some(self.size_warning_view(w))
        } else if let Some(i) = &self.incoming {
            Some(crate::importer::view(self, i))
        } else if let Some(d) = &self.board_pages {
            Some(crate::board_pages::view(d))
        } else if let Some((q, sel)) = &self.palette {
            Some(palette::view(q, &self.palette_items(), *sel))
        } else if self.show_help {
            Some(self.help_view())
        } else if let (Screen::Notebook(_), Some(pk)) = (&self.screen, &self.share_map) {
            Some(crate::share_map::view(self, pk))
        } else if let (Screen::Notebook(o), Some(picked)) = (&self.screen, &self.export) {
            Some(library::export_dialog(o, picked, self.export_mode, o.pages.current_number(&o.camera), self.settings.export_sides_at_end, shown_path(&self.export_dir), crate::video::export_options(self, o)))
        } else if let (Screen::Notebook(_), Some(e)) = (&self.screen, &self.plot_edit) {
            // Esc in a field cancels too (the field would only let go of the focus). Its
            // messages go to the pane it was opened in.
            let key = self.plot_pane;
            Some(Element::from(crate::widgets::on_escape(e.view(), crate::plots::Msg::Escape)).map(move |m| split::route(key, Message::Plot(m))))
        } else {
            crate::formula_ui::dialog(self)
        };
        // Always the same layers, so what is under an overlay keeps its state (scrolling, a
        // field's text) while one opens and closes.
        let (scrim, overlay): (Element<'_, Message>, Element<'_, Message>) = match (overlay, self.overlay_close()) {
            // A dialog: nothing behind it takes the pointer, a click beside its panel closes it.
            (Some(o), Some(close)) => (crate::ui::scrim_layer(close), o),
            (Some(o), None) => (container(Space::new()).width(Length::Fill).height(Length::Fill).style(theme::scrim).into(), o),
            // The bar editor (bar_editor.rs) over the notebook or the settings.
            (None, _) if self.bar_edit.open => (crate::bar_editor::scrim(self), crate::bar_editor::view(self)),
            (None, _) => (Space::new().into(), Space::new().into()),
        };
        // What n0te said last, at the bottom (Android's toast; there is no status bar).
        let toast = library::toast(self).unwrap_or_else(|| Space::new().into());
        // Test mode: its chip and reminders over every screen.
        let diag = crate::cloud_ui::diag_layer(self).unwrap_or_else(|| Space::new().into());
        // "Wie heißt du?" once (me.rs).
        let me = crate::me::question(self).unwrap_or_else(|| Space::new().into());
        // pkg2 D: "Video herunterladen" and the downloads' cards (ytdlp/).
        let videos = crate::ytdlp::layer(self).unwrap_or_else(|| Space::new().into());
        // pkg2 V: the video player, its panel, "+ → Video".
        let video = crate::video::layer(self);
        // pkg G: Weitermachen, "Gilt auf 4 Geräten", two views together.
        let together = crate::together::layer(self).unwrap_or_else(|| Space::new().into());
        // pkg F2: friends' menus, questions, "{Titel} teilen". (Under a dialog: the camera.)
        let friends = crate::friends::layer(self).unwrap_or_else(|| Space::new().into());
        let all = stack![base, friends, video, scrim, overlay, videos, together, toast, diag, me];
        // The iPad: clear of the screen's rounded corners, the home indicator and the keyboard.
        let out = self.keep_out();
        if crate::ios::supported() || out != Padding::ZERO { container(all).padding(out).into() } else { all.into() }
    }

    /// What of the window the iPad's rounded corners, its home indicator and its keyboard take.
    pub(crate) fn keep_out(&self) -> Padding {
        if crate::ios::supported() { crate::ios::insets() } else { self.edges }
    }

    /// What a click beside the open overlay sends (its panel takes the pointer itself); None
    /// for the ones that see to the pointer themselves (the graph editor). Keep
    /// in step with the overlays in [`App::view`].
    fn overlay_close(&self) -> Option<Message> {
        if self.scan.is_some() {
            Some(Message::Scan(crate::webcam::Msg::Close))
        } else if self.size_warning.is_some() {
            Some(Message::ConfirmSize(false))
        } else if self.incoming.is_some() {
            Some(Message::Incoming(crate::importer::Msg::Cancel))
        } else if self.board_pages.is_some() {
            Some(Message::BoardPages(crate::board_pages::Msg::Cancel))
        } else if self.palette.is_some() {
            Some(Message::ClosePalette)
        } else if self.show_help {
            Some(Message::ShowHelp(false))
        } else if matches!(self.screen, Screen::Notebook(_)) && self.share_map.is_some() {
            Some(Message::ShareMap(crate::share_map::Msg::Close))
        } else if matches!(self.screen, Screen::Notebook(_)) && self.export.is_some() {
            Some(Message::ShowExport(false))
        } else {
            None
        }
    }

    fn help_view(&self) -> Element<'_, Message> {
        let keys = [
            (tr("Strg K"), tr("Befehle, Seiten, Notizbücher suchen")),
            (tr("Strg F"), tr("Im Notizbuch suchen: Handschrift, Text, Überschriften, PDF")),
            (tr("Rechtsklick"), tr("Bibliothek: Menü für Notizbuch, Ordner, Tag")),
            (tr("Karte ziehen"), tr("Auf einen Ordner links: dorthin verschieben")),
            ("Esc", tr("Zurück · Bearbeiten beenden · zweites Notizbuch schließen · Bibliothek")),
            (tr("⧉ in der Leiste"), tr("Daneben öffnen: dieses Notizbuch nochmal oder ein anderes")),
            (tr("Strich zwischen zweien"), tr("Ziehen: Breite (⅓, ½, ⅔) · an den Rand: schließen")),
            (tr("Bild ↑ / ↓, ← / →"), tr("Vorige / nächste Seite")),
            (tr("Pos1 / Ende"), tr("Erste / letzte Seite")),
            (tr("Mausrad · Ziehen"), tr("Verschieben")),
            (tr("Touchpad: zwei Finger"), tr("Verschieben, auseinander / zusammen: zoomen")),
            (tr("Strg + Mausrad, Strg + / −"), tr("Zoomen, Strg 0: 100 %")),
            (tr("Strg R"), tr("Seite drehen (hoch ↔ quer)")),
            (tr("Strg Z"), tr("Gelöschte Seite oder Gruppe zurückholen")),
            (tr("Doppelklick · Strg T"), tr("Textfeld")),
            (tr("Klick auf ein Koordinatensystem"), tr("Funktionen und Bereich ändern (Strg K: einfügen)")),
            (tr("Strg N"), tr("Neue Textseite (Bibliothek: neues Notizbuch)")),
            (tr("Strg M"), tr("Notizen neben der Seite")),
            (tr("Strg O"), tr("PDF einfügen / importieren (oder Datei ins Fenster ziehen)")),
            (tr("Strg E"), tr("PDF exportieren")),
            (tr("Strg B"), tr("Gliederung ein/aus")),
            (tr("Strg H"), tr("Verlauf: frühere Stände wiederherstellen")),
            (tr("Strg I"), tr("Vom Tablet übernehmen (.n0te)")),
            (tr("Strg ,"), tr("Einstellungen")),
            ("F1", tr("Diese Übersicht")),
        ];
        // The keys wrap in their column (the long German ones ran into the text beside them), and
        // the list scrolls in a low window.
        let mut list = column![].spacing(9);
        for (k, what) in keys {
            list = list.push(row![text(k).font(theme::MONO_BOLD).size(12).color(theme::p().text).width(Length::Fixed(250.0)), Space::new().width(14), text(what).size(14).color(theme::p().text).width(Length::Fill)].align_y(Alignment::Center));
        }
        // A dialog like the tablet's: "Schließen" in its head, so it shows however low the window.
        let col = column![
            row![theme::heading(tr("Tastenkürzel"), 22.0), Space::new().width(Length::Fill), crate::ui::btn(tr("Schließen"), crate::ui::Kind::Quiet).on_press(Message::ShowHelp(false))].align_y(Alignment::Center),
            scrollable(list).spacing(8).style(theme::scroll_dark).height(Length::Shrink),
        ]
        .spacing(14);
        crate::ui::centered(container(col).padding(24).width(Length::Fixed(720.0)).style(theme::panel))
    }

    /// The notebook screen: the bar for the active pane (editor.rs), the panes (one, or two side
    /// by side), the status bar; the menus and dialogs of the bar and the chips over them.
    fn notebook_view<'a>(&'a self, s: &'a Split) -> Element<'a, Message> {
        // Presenting (slides.rs): that pane alone, without bars.
        if let Some(o) = s.panes.iter().find(|o| o.slides.as_ref().is_some_and(|sl| sl.present)) {
            return crate::editor::layers(self, s, crate::bar::over_slide(self, s, o, crate::slides::presenting(self, o)));
        }
        let body = crate::bar::around(self, s, split::view(self, s));
        // A page the owner shares, beside it (shared_page.rs).
        // (The conversation right of it: friends/.)
        crate::friends::beside(self, crate::editor::layers(self, s, crate::shared_page::beside(self, body)))
    }

    /// One pane: the pages (or its text page) with the text boxes, the chips at the bottom right
    /// and the outline floating at the left (as on the tablet).
    pub(crate) fn pane_view<'a>(&'a self, o: &'a Open, active: bool) -> Element<'a, Message> {
        let current = o.pages.current_number(&o.camera);
        let page_view = pages::page_view(&o.pages, o.camera, Message::Camera, Message::Fold).zoom_lock(o.zoom_lock).on_fling(Message::Fling);
        // n0te Tablet: the pen (and the mouse) write; laptop: a double click makes a text box.
        let tablet = crate::mode() == crate::Mode::Tablet;
        let page_view: Element<'a, Message> = if tablet {
            let key = o.key;
            let ruler = self.tablet.ruler.filter(|(k, _)| *k == key).map(|(_, r)| r);
            let view = iced::Rectangle::new(o.camera.origin, o.camera.viewport);
            let spots = self.handles_in(key).iter().map(|h| o.camera.to_screen(view, h.at.x, h.at.y)).collect();
            // Links in PDFs: a finger tap follows them (the mouse writes, like the pen).
            let view = page_view.on_pen(Message::Pen).finger_draws(self.tablet.finger_draws).ruler(ruler, move |r| Message::Tablet(crate::tablet::Msg::RulerMoved(key, r))).on_ruler_tap(|at| Message::Chrome(crate::editor::Msg::Open(crate::editor::Menu::Angle, iced::Rectangle::new(at, iced::Size::new(1.0, 1.0))))).pen_spots(spots).on_link_click(Message::OpenLink);
            // A right click (Android's finger held on the page): what can go there.
            // A finger held on the page is the right click (the hold menu), unless fingers write.
            crate::widgets::pointer(view).on_right(|at| Message::Chrome(crate::editor::Msg::Hold(at))).hold_by_touch(!self.tablet.finger_draws).into()
        } else {
            page_view.on_double_click(Message::NewText).on_plot_click(Message::EditPlot).on_link_click(Message::OpenLink).into()
        };
        let mut layers: Vec<Element<'a, Message>> = vec![page_view];
        layers.extend(self.text_layers(o));
        layers.extend(crate::webpages::layers(self, o));
        // pkg2 V: chips, stills' badges, videos on the pages (and the player docked in one).
        layers.extend(crate::video::page_layers(self, o));
        // pkg F2: friends' notes stuck on the pages.
        layers.extend(crate::friends::notes::page_layers(self, o));
        if tablet {
            layers.extend(crate::tablet::overlay::layers(self, o));
        }
        // A notebook without a single page (all deleted, or not synced here yet) says so.
        if o.rows.is_empty() {
            let mut empty = column![theme::heading(tr("Noch keine Seite"), 22.0), text(tr("Dieses Notizbuch ist leer.")).size(14).color(theme::p().muted)].spacing(10).align_x(Alignment::Center);
            if !self.read_only_nb(&o.id) {
                empty = empty.push(button(theme::btn(tr("+ Seite"))).padding(theme::pad()).on_press(split::route(o.key, Message::Outline(sidebar::Msg::AddPage))).style(theme::accent_button));
            }
            layers.push(container(empty).center(Length::Fill).into());
        }
        // Presenting: no chips, no outline; editing slides: Weiter/Zurück below the slide.
        let presenting = o.slides.as_ref().is_some_and(|sl| sl.present);
        if let Screen::Notebook(s) = &self.screen
            && !presenting
        {
            layers.push(crate::editor::chips(self, s, o));
        }
        if o.slides.is_some() && !presenting {
            layers.push(crate::slides::bar(self, o));
        }
        let sidebar = o.sidebar && !presenting;
        // The outline floats over the pages at the left (nothing under it gets the pointer).
        let outline = |o: &'a Open| -> Element<'a, Message> {
            container(iced::widget::opaque(sidebar::view(self, o, current, sidebar::Ids { other: !active })))
                .padding(Padding { top: crate::editor::SIDE_TOP, right: 0.0, bottom: crate::editor::SIDE_BOTTOM, left: crate::editor::SIDE_LEFT })
                .height(Length::Fill)
                .into()
        };
        // A friend's message that just came: over the outline too, where the window is narrow.
        let message = crate::friends::quick::layer(self, o, crate::editor::chips_bottom(self, o) + 38.0);
        match &o.text_page {
            // A text page on its own: the outline beside it (it would cover the text).
            Some(t) if !t.docked => {
                let mut body = row![];
                if sidebar {
                    body = body.push(outline(o));
                }
                body.push(self.text_page_view(t, o)).height(Length::Fill).into()
            }
            Some(t) => {
                if sidebar {
                    layers.push(outline(o));
                }
                layers.push(message);
                let canvas: Element<'a, Message> = iced::widget::Stack::with_children(layers).into();
                row![canvas, container(Space::new()).width(1).height(Length::Fill).style(theme::hairline), container(self.text_page_view(t, o)).width(Length::Fixed(460.0))].height(Length::Fill).into()
            }
            // (A row as with a text page beside it: opening one keeps the pages' widgets.)
            None => {
                if sidebar {
                    layers.push(outline(o));
                }
                layers.push(message);
                let canvas: Element<'a, Message> = iced::widget::Stack::with_children(layers).into();
                row![canvas].height(Length::Fill).into()
            }
        }
    }

    pub fn scroll<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        scrollable(content).style(theme::scroll_dark).height(Length::Fill).width(Length::Fill).into()
    }
}

/// Where a pane looks: the sheet nearest the middle and the view in its points.
pub(crate) fn view_of(o: &Open) -> Option<(String, [f32; 4])> {
    let c = o.camera;
    let (cx, cy) = (c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0);
    let p = o.pages.sheet_at(cx, cy).or_else(|| o.pages.pages.iter().map(|p| &p.placed).min_by(|a, b| (a.rect.y0 - cy).abs().total_cmp(&(b.rect.y0 - cy).abs())))?;
    let v = c.view_rect();
    Some((p.sheet_id.clone(), [v.x0 - p.rect.x0, v.y0 - p.rect.y0, v.x1 - p.rect.x0, v.y1 - p.rect.y0]))
}

/// The folded groups around a sheet (main or side sheet), outermost first.
fn folded_around(nb: &Notebook, sheet: &str) -> Vec<String> {
    let mut groups: Vec<(String, bool)> = Vec::new();
    for row in nb.outline(true) {
        match row {
            OutlineRow::Group { node, depth, collapsed, .. } => {
                groups.truncate(depth as usize);
                groups.push((node, collapsed));
            }
            OutlineRow::Sheet { depth, sheet_id, left, right, .. } => {
                groups.truncate(depth as usize);
                if sheet_id == sheet || left.iter().chain(&right).any(|s| s.sheet_id == sheet) {
                    return groups.into_iter().filter(|g| g.1).map(|g| g.0).collect();
                }
            }
        }
    }
    Vec::new()
}

/// Every plain page of a notebook (main and side sheets; no PDF pages, no boards): (node, spec).
fn plain_sheets(nb: &Notebook) -> Vec<(String, SheetSpec)> {
    let mut out = Vec::new();
    for row in nb.outline(true) {
        if let OutlineRow::Sheet { node, spec, left, right, .. } = row {
            out.push((node, spec));
            out.extend(left.into_iter().chain(right).map(|s| (s.node, s.spec)));
        }
    }
    out.retain(|(_, s)| s.pdf.is_none() && !s.is_board());
    out
}

/// The usual spacing of a paper (pt): 6 mm boxes, 7.8 mm lines, 7 mm dots.
fn default_spacing(b: Background) -> f32 {
    match b {
        Background::Grid => 17.0,
        Background::Dots => 20.0,
        _ => 22.0,
    }
}

/// A folder as people read it: under the home folder with "~" on Linux, else as it is.
pub fn shown_path(p: &Path) -> String {
    if !cfg!(windows)
        && let Some(home) = n0te_platform::paths::home()
        && let Ok(rest) = p.strip_prefix(&home)
    {
        return format!("~/{}", rest.display());
    }
    p.display().to_string()
}

fn downloads() -> PathBuf {
    n0te_platform::paths::downloads().unwrap_or_else(std::env::temp_dir)
}

/// `dir/title.ext`, or `title (2).ext` … if taken; unsafe characters replaced. The name works
/// on Windows too: no dot or space at its end, no device name (CON, NUL, COM1 …) of its own,
/// not too long.
pub fn free_path(dir: &Path, title: &str, ext: &str) -> PathBuf {
    let safe: String = title.chars().map(|c| if c.is_alphanumeric() || " -_.,()".contains(c) { c } else { '_' }).take(120).collect();
    let mut base = safe.trim().trim_end_matches(['.', ' ']).to_string();
    if base.is_empty() {
        base = "n0te".to_string();
    }
    let stem = base.split('.').next().unwrap_or_default().trim().to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    if device {
        // Windows goes by the part before the first dot ("CON.txt" is the device too).
        let at = base.find('.').unwrap_or(base.len());
        base.insert(at, '_');
    }
    let _ = std::fs::create_dir_all(dir);
    (1..)
        .map(|i| dir.join(if i == 1 { format!("{base}.{ext}") } else { format!("{base} ({i}).{ext}") }))
        .find(|p| !p.exists())
        .expect("a free name")
}

/// Every 50 ms (while text boxes wait for a zoom to rest).
fn settle_ticks() -> iced::futures::stream::BoxStream<'static, ()> {
    use iced::futures::StreamExt;
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        while tx.unbounded_send(()).is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    });
    rx.boxed()
}

/// One tick per second (text boxes save after a pause in typing).
/// How long a toast stays (Android's flashMs): 2 s for a short one, longer ones longer (at most
/// 7 s); one with a button ("Öffnen", "Rückgängig") at least 8 s.
pub fn flash_ms(text: &str, action: bool) -> u64 {
    let ms = (1500 + 50 * text.chars().count() as u64).clamp(2000, 7000);
    if action { ms.max(8000) } else { ms }
}

fn ticks() -> iced::futures::stream::BoxStream<'static, ()> {
    use iced::futures::StreamExt;
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        while tx.unbounded_send(()).is_ok() {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
    rx.boxed()
}

/// Runs the n0bridge CLI.
async fn n0bridge(args: Vec<String>) -> Result<String, String> {
    let out = std::process::Command::new("n0bridge").args(&args).output().map_err(|e| trf("n0bridge nicht gefunden ({})", &[&e]))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if out.status.success() { Ok(text.trim().to_string()) } else { Err(text.trim().lines().last().unwrap_or(tr("Fehler")).to_string()) }
}

/// A design file read for import (settings › Design): the design with what was adjusted and
/// a palette to preview it, or everything that is wrong with it.
pub enum DesignRead {
    Ok { design: n0te_core::design::Design, warnings: Vec<String>, preview: &'static theme::Palette },
    Bad { errors: Vec<String> },
}

impl DesignRead {
    pub fn read(text: String) -> Self {
        let en = crate::i18n::lang() == crate::i18n::Lang::En;
        match n0te_core::design::parse(&text) {
            Ok(p) => DesignRead::Ok { preview: theme::preview(&p.design), warnings: p.warnings.iter().map(|w| w.text(en)).collect(), design: p.design },
            Err(e) => DesignRead::Bad { errors: e.iter().map(|p| p.text(en)).collect() },
        }
    }
}

/// Whether the n0bridge CLI is installed (then codes and notebooks can go straight to the
/// tablet). Never on Windows: n0bridge is Linux only.
pub(crate) fn n0bridge_installed() -> bool {
    !cfg!(windows) && std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("n0bridge").is_file()))
}

/// The paired tablet's n0bridge device id (`n0bridge devices`), since not every n0bridge
/// command resolves the word "tablet"; falls back to "tablet".
fn tablet_target() -> String {
    std::process::Command::new("n0bridge")
        .arg("devices")
        .output()
        .ok()
        .and_then(|o| tablet_id(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_else(|| "tablet".into())
}

/// The id of the first device tagged `tablet` in `n0bridge devices` output.
fn tablet_id(devices: &str) -> Option<String> {
    devices.lines().find_map(|l| {
        let mut words = l.split_whitespace();
        let tagged = l.split_whitespace().any(|w| w.starts_with('[') && w.trim_matches(|c| c == '[' || c == ']').split(',').any(|t| t == "tablet"));
        if !tagged {
            return None;
        }
        words.find_map(|w| w.strip_prefix("id=")).map(str::to_string)
    })
}

/// Sends a file to the tablet with the n0bridge CLI.
async fn send_with_n0bridge(path: PathBuf) -> Result<String, String> {
    let out = std::process::Command::new("n0bridge")
        .args(["send", "--to", &tablet_target()])
        .arg(&path)
        .output()
        .map_err(|e| trf("n0bridge nicht gefunden ({})", &[&e]))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if out.status.success() { Ok(text.trim().to_string()) } else { Err(text.trim().lines().last().unwrap_or(tr("Fehler")).to_string()) }
}

#[cfg(test)]
mod name_tests {
    #[test]
    fn export_names_work_on_windows_too() {
        let dir = std::env::temp_dir().join(format!("n0te-names-{}", std::process::id()));
        let name = |t: &str| super::free_path(&dir, t, "pdf").file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name("Analysis I"), "Analysis I.pdf");
        assert_eq!(name("Übung: 3/4"), "Übung_ 3_4.pdf");
        assert_eq!(name("con"), "con_.pdf");
        assert_eq!(name("COM3.notes"), "COM3_.notes.pdf");
        assert_eq!(name("Kapitel 2..."), "Kapitel 2.pdf");
        assert_eq!(name("   "), "n0te.pdf");
        assert!(name(&"x".repeat(400)).len() < 130);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod text_zoom_tests {
    use super::text_zoom;

    #[test]
    fn text_sizes_while_zooming_are_a_few_steps_close_to_the_zoom() {
        assert_eq!(text_zoom(1.0), 1.0);
        assert_eq!(text_zoom(2.0), 2.0);
        let mut z = 0.2f32;
        let mut steps = std::collections::BTreeSet::new();
        while z < 8.0 {
            let t = text_zoom(z);
            assert!((t / z - 1.0).abs() <= 0.022, "{z} -> {t}");
            assert!((text_zoom(t) - t).abs() < 1e-4 * t, "a step stays itself: {t}");
            steps.insert(t.to_bits());
            z *= 1.005;
        }
        // From 0.2 to 8: a little over five doublings, 16 steps each.
        assert!((80..=90).contains(&steps.len()), "{}", steps.len());
    }
}

#[cfg(test)]
mod n0bridge_tests {
    #[test]
    fn finds_the_tablet_id() {
        let out = "Tablet_s7_fe_alex   id=a1b2c3d4e5f60718 [tablet,terminal] app=0.14.6 akku=97%\nphone-3a           id=0f1e2d3c4b5a6978 [phone,primary,auth] app=0.14.2\n";
        assert_eq!(super::tablet_id(out).as_deref(), Some("a1b2c3d4e5f60718"));
        assert_eq!(super::tablet_id("phone id=1 [phone,primary]\n"), None);
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// "3 Striche, 1 Bild und 2 Textfelder" in the app's language (`Outside::describe`, translated;
/// empty when nothing sticks out).
fn describe_outside(o: &n0te_core::sheet::Outside) -> String {
    let n = |k: usize, one: String, many: String| match k {
        0 => None,
        1 => Some(one),
        _ => Some(many),
    };
    let parts: Vec<String> = [
        n(o.strokes, trf("{} Strich", &[&o.strokes]), trf("{} Striche", &[&o.strokes])),
        n(o.images, trf("{} Bild", &[&o.images]), trf("{} Bilder", &[&o.images])),
        n(o.texts, trf("{} Textfeld", &[&o.texts]), trf("{} Textfelder", &[&o.texts])),
    ]
    .into_iter()
    .flatten()
    .collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => trf("{} und {}", &[&rest.join(", "), last]),
    }
}

/// A 4-digit PIN for an invite (random per call: RandomState keys come from the OS).
fn new_pin() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(unix_now());
    format!("{}", 1000 + h.finish() % 9000)
}

/// A link clicked in a text box: opened as a web address (in the browser; never files or programs).
fn open_uri(u: String) -> Message {
    Message::OpenLink(crate::pages::LinkHit::Uri(u))
}
