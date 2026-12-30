//! Laptop settings: theme and page gaps, how the library and the outline look, folders made
//! here that are still empty, when notebooks were opened, hints already shown — in
//! $XDG_CONFIG_HOME/n0te/laptop.conf (key=value).

use std::path::PathBuf;

use n0te_core::layout::Options;
use n0te_core::notebook::Background;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub theme: String,
    pub row_gap: f32,
    pub side_gap: f32,
    /// Show the other device's view as a red frame (live).
    pub remote_frame: bool,
    /// Guests' frames (where they look); `remote_frame` covers own devices.
    pub guest_frames: bool,
    /// Guests see where this laptop looks.
    pub share_view: bool,
    /// Display formulas ($$…$$, formula blocks) centred.
    pub formula_center: bool,
    /// Touchpad: the page glides on after a two-finger swipe (stops when fingers rest again).
    pub momentum: bool,
    /// Page size (pt) for new notebooks.
    pub new_w: f32,
    pub new_h: f32,
    /// Paper for new notebooks and its spacing (pt) by kind, as the tablet keeps them ("Als
    /// Standard für neue Notizbücher merken").
    pub paper: Background,
    /// 1.0: the cover for new notebooks (core `cover`, as stored; "page": the first page).
    pub new_cover: String,
    pub grid_size: f32,
    pub dot_spacing: f32,
    pub line_spacing: f32,
    /// The library as a list (else cards).
    pub lib_list: bool,
    /// Folders made with "Neuer Ordner" that hold no notebook yet (they live in no document).
    pub lib_folders: Vec<String>,
    /// When notebooks were opened here: (id, unix ms), newest first, at most [`OPENED_KEPT`].
    pub lib_opened: Vec<(String, u64)>,
    /// The outline as page pictures (else the list).
    pub outline_pictures: bool,
    /// The hint on how two notebooks side by side work was shown once.
    pub split_seen: bool,
    /// "Daneben öffnen": the side used last when one notebook was open (0: left / top, 1: right
    /// / bottom) and the tab shown last ("books", "pages", "web"), as the tablet keeps them.
    pub beside_slot: usize,
    pub beside_tab: String,
    /// "auto" (Windows: the system's language; Linux: German), "de" or "en".
    pub language: String,
    /// Windows: new versions download and install by themselves.
    pub auto_update: bool,
    /// Where updates come from (owner/repo on GitHub).
    pub update_repo: String,
    /// PDF export: side pages all at the end (else right after their page).
    pub export_sides_at_end: bool,
    /// The design's decorations behind the library (snow, stars, …).
    pub decor: bool,
    /// Decorations move (off: they hold still).
    pub decor_motion: bool,
    /// Importing a PDF: its table of contents becomes groups.
    pub pdf_chapters: bool,
    /// A link in a PDF to a page of the notebook opens beside, in the split's other pane (else
    /// the view jumps there).
    pub links_beside: bool,
    /// Sharing the web pane with guests who may write was confirmed once (asked no more).
    pub web_share_ok: bool,
    /// Slide mode: side pages are slides too (left ones, the page, right ones); else only the
    /// main pages.
    pub slides_sides: bool,
    /// Presenting: how a slide fills the screen (core `present::Fit` key: "fit", "width",
    /// "height", "fill", "stretch").
    pub slides_fit: String,
    /// Presenting: the controls fade after a few seconds ("Knöpfe ausblenden").
    pub slides_hide: bool,
    /// The round button of friends beside a notebook's chips.
    pub friends_chip: bool,
    /// Formulas set by the installed TeX instead of the built-in engine (latex.rs).
    pub formula_tex: bool,
    /// The person's name for guests, owners and invite links (me.rs); "" until given.
    pub person_name: String,
    /// "Wie heißt du?" was asked once (answered or "Später").
    pub name_asked: bool,
    /// The laser pointer's look (colour, size, trail), here and at the others.
    pub laser: n0te_core::laser::Pointer,
    /// The editor's bar as arranged ("Leiste anpassen"; n0te Laptop shows its part of it).
    pub bars: n0te_core::bars::Bars,
    /// "Leisten gelten": on every device ("all") or only here ("device").
    pub bars_scope: String,
    /// What two and three fingers tapped and the pen tapped twice do (core bars::GESTURES).
    pub gesture_two: String,
    pub gesture_three: String,
    pub gesture_pen: String,
    /// "Für Linkshänder spiegeln".
    pub left_handed: bool,
    // pkg S
    /// A jump to a page (the outline) zooms in until the page is at least this share of the
    /// whole page fitting the view (0: the zoom stays; core `layout::jump_zoom`).
    pub jump_zoom: f32,
    /// The zoom a notebook opens at (0.53.0, Einstellungen › Seiten & Ansicht): "width" (the
    /// page as wide as the view), "page" (whole) or a zoom in % ("100": as before 0.53).
    pub page_scale: String,
    /// The page's paper (squares, lines, dots) under a cut-out ("Ausschnitt") / under a
    /// selection made a picture ("Als Bild").
    pub snip_paper: bool,
    pub picture_paper: bool,
    /// PDFs taken in lately: (path, unix ms), newest first (offered first when importing).
    pub pdf_used: Vec<(String, u64)>,
    /// Presenting: how one slide gives way to the next (core `present::Transition` key) and
    /// how long it takes (ms); `slides_vertical`: the slides go top to bottom (else left to right).
    pub slides_transition: String,
    pub slides_ms: u32,
    pub slides_vertical: bool,
    /// The split may have more than two panes (up to four, any of them split again).
    pub many_panes: bool,
    // pkg B: Einstellungen › Browser (core `browser`)
    /// The address bar's search engine.
    pub web_engine: n0te_core::browser::Engine,
    /// Where new tabs and "+ → Browser" start ("": the search engine's page).
    pub web_home: String,
    /// Pages come in their desktop version (the iPad's engine; the others are desktop browsers).
    pub web_desktop: bool,
    /// Web pages dark in dark designs.
    pub web_dark: bool,
    /// The browser opens with the tabs of last time ([`Settings::web_tabs`]).
    pub web_restore: bool,
    /// The tabs open last (addresses in the strip's order, the place of the one shown).
    pub web_tabs: (Vec<String>, usize),
    /// Guests with write rights may type into a shared page (how sharing starts).
    pub web_guests_type: bool,
    /// The pages seen, with titles and when, newest first: the history and the address bar's
    /// suggestions (0.49.2 kept only addresses as "web_recent").
    pub web_history: Vec<n0te_core::browser::Visit>,
    /// The pages kept with ★, newest first.
    pub web_bookmarks: Vec<n0te_core::browser::Bookmark>,
    /// The zoom of each host (%; only those not at 100).
    pub web_zoom: Vec<(String, u32)>,
    // pkg2 T: Schnellzugriff, the notebooks' own tabs, the lists between own devices, downloads
    /// Schnellzugriff tiles with their scopes (core `quick`).
    pub web_quick: Vec<n0te_core::quick::Quick>,
    /// Each notebook's own tabs (core `webtabs`).
    pub web_nb_tabs: Vec<n0te_core::webtabs::NbTabs>,
    /// What the browser's lists need between devices: when bookmarks came, deletions (core `websync`).
    pub web_ledger: n0te_core::websync::Ledger,
    /// "Lesezeichen abgleichen" (bookmarks, Schnellzugriff, notebook tabs) and "Verlauf abgleichen"
    /// with the own devices.
    pub web_sync_marks: bool,
    pub web_sync_history: bool,
    /// The downloads finished, newest first (core `webfiles`).
    pub web_downloads: Vec<n0te_core::webfiles::Download>,
    // pkg2 Q
    /// A small line under what came from the web (title, address, day); kept either way.
    pub web_sources: bool,
    /// A link into the notes becomes a card (site, title, description, picture).
    pub web_cards: bool,
    // pkg2 D: Einstellungen › Browser › Videos (ytdlp/)
    /// The quality "Video herunterladen" starts with.
    pub video_quality: n0te_core::ytdlp::Quality,
    /// The notice before the first download was read (once per device).
    pub video_notice: bool,
    // pkg2 K: the blocker, marking
    /// "Werbung und Tracker blockieren", "Cookie-Banner ausblenden" (core `blocker`; on by
    /// default: what people want from a browser, the lists come straight from their authors).
    pub web_block_ads: bool,
    pub web_block_cookies: bool,
    /// The hosts with the blocker off ("Blocker auf dieser Seite").
    pub web_block_off: Vec<String>,
    /// "Marker rastet auf Text ein": the marker over text highlights the words it crosses.
    pub web_mark_snap: bool,
    /// "Markierungen merken": a page's marks come back when it is opened again (this device).
    pub web_mark_keep: bool,
    // pkg2 R: the reader view, reading aloud, looking up
    /// How the reader page looks (core `reader::Look::key`).
    pub web_reader_look: String,
    /// How fast "Vorlesen" reads (core `speech::SPEEDS`) and the voice picked ("": the
    /// language's own).
    pub web_say_speed: f32,
    pub web_say_voice: String,
    /// "Nachschlagen" asks Wikipedia and Wiktionary (on: only when tapped).
    pub web_lookup: bool,
    // pkg2 V: videos (Einstellungen › Browser › Videos)
    /// The video pauses while the pen writes and goes on a moment after.
    pub video_pause_writing: bool,
    /// … that many seconds before where it paused (0, 2, 5).
    pub video_back: u8,
    /// Strokes written while a video runs remember its time ("Schrift läuft mit dem Video").
    pub video_ink_time: bool,
    // 1.0 pkg M: the hold menu (core `hold`): "card", "bar" or "ring"; the tiles in their order
    // ("": the standard eight); the pen held still opens it too (n0te Tablet).
    pub hold_menu: String,
    pub hold_tiles: String,
    pub hold_pen: bool,
    // 1.0 Einstellungen (pkg E)
    /// "Lesbarkeit zuerst": n0te's words and readable faces in every design.
    pub plain_first: bool,
    /// 1.0 designs (pkg W): "Töne", a design per folder ("folder\tid" lines), day and night.
    pub sounds_on: bool,
    pub folder_designs: bool,
    pub folder_rules: String,
    pub day_night: bool,
    pub night_design: String,
    pub night_when: String,
    /// "Vorabversionen anbieten": the updater offers GitHub pre-releases too.
    pub update_pre: bool,
    /// The pen's name ("Dieser Stift"; "": "Mein Stift").
    pub pen_name: String,
    /// What was changed in the settings lately, and how often (core `settings_log`, JSON).
    pub settings_log: String,
}

/// How far a jump zooms in unless set otherwise ([`Settings::jump_zoom`]).
pub const JUMP_ZOOM: f32 = 0.75;

/// How many PDFs taken in the settings keep.
pub const PDF_USED_KEPT: usize = 12;

/// How many open times the settings keep.
pub const OPENED_KEPT: usize = 40;

/// Separates folder paths in the settings line (no folder name holds it).
const FOLDER_SEP: char = '\u{1f}';

/// The current `formula_center` (read while drawing text; set from the settings).
pub static FORMULA_CENTER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn formula_center() -> bool {
    FORMULA_CENTER.load(std::sync::atomic::Ordering::Relaxed)
}

/// The current `web_sources` (pkg2 Q: read while drawing and exporting; set from the settings).
pub static WEB_SOURCES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn web_sources() -> bool {
    WEB_SOURCES.load(std::sync::atomic::Ordering::Relaxed)
}

impl Default for Settings {
    fn default() -> Self {
        let o = Options::default();
        Settings {
            theme: "nothing".into(),
            row_gap: o.row_gap,
            side_gap: o.side_gap,
            remote_frame: true,
            formula_center: true,
            pdf_chapters: true,
            links_beside: true,
            web_share_ok: false,
            guest_frames: true,
            share_view: true,
            momentum: true,
            new_w: 595.0,
            new_h: 842.0,
            new_cover: "page".into(),
            paper: Background::Grid,
            grid_size: 17.0,
            dot_spacing: 20.0,
            line_spacing: 22.0,
            lib_list: false,
            lib_folders: Vec::new(),
            lib_opened: Vec::new(),
            outline_pictures: false,
            split_seen: false,
            beside_slot: 1,
            beside_tab: "books".into(),
            language: "auto".into(),
            auto_update: true,
            update_repo: crate::updater::DEFAULT_REPO.into(),
            export_sides_at_end: false,
            decor: true,
            decor_motion: true,
            slides_sides: false,
            slides_fit: "fit".into(),
            slides_hide: false,
            friends_chip: true,
            formula_tex: false,
            person_name: String::new(),
            name_asked: false,
            laser: n0te_core::laser::Pointer::default(),
            bars: n0te_core::bars::Bars::default(),
            bars_scope: "device".into(),
            gesture_two: "undo".into(),
            gesture_three: "redo".into(),
            gesture_pen: "last".into(),
            left_handed: false,
            jump_zoom: JUMP_ZOOM,
            page_scale: "100".into(),
            snip_paper: false,
            picture_paper: true,
            pdf_used: Vec::new(),
            slides_transition: "none".into(),
            slides_ms: 300,
            slides_vertical: false,
            many_panes: false,
            web_engine: n0te_core::browser::Engine::Google,
            web_home: String::new(),
            web_desktop: false,
            web_dark: false,
            web_restore: false,
            web_tabs: (Vec::new(), 0),
            web_guests_type: true,
            web_history: Vec::new(),
            web_bookmarks: Vec::new(),
            web_zoom: Vec::new(),
            web_quick: Vec::new(),
            web_nb_tabs: Vec::new(),
            web_ledger: Default::default(),
            web_sync_marks: true,
            web_sync_history: true,
            web_downloads: Vec::new(),
            web_sources: true,
            web_cards: true,
            video_quality: n0te_core::ytdlp::Quality::P720,
            video_notice: false,
            web_block_ads: true,
            web_block_cookies: true,
            web_block_off: Vec::new(),
            web_mark_snap: true,
            web_mark_keep: true,
            web_reader_look: n0te_core::reader::Look::default().key(),
            web_say_speed: 1.0,
            web_say_voice: String::new(),
            web_lookup: true,
            video_pause_writing: false,
            video_back: 2,
            video_ink_time: true,
            hold_menu: "card".into(),
            hold_tiles: String::new(),
            hold_pen: false,
            plain_first: false,
            sounds_on: false,
            folder_designs: false,
            folder_rules: String::new(),
            day_night: false,
            night_design: "night".into(),
            night_when: "sun".into(),
            update_pre: false,
            pen_name: String::new(),
            settings_log: String::new(),
        }
    }
}

/// The unit tests of this crate never touch the person's own n0te (its folders, its n0te-sync).
#[cfg(test)]
pub(crate) fn keep_apart() {
    n0te_platform::paths::keep_apart(&std::env::temp_dir().join(format!("n0te-unit-tests-{}", std::process::id())));
}

/// The settings file: `$XDG_CONFIG_HOME/n0te/laptop.conf`; Windows
/// `%APPDATA%\n0te\config\laptop.conf`.
pub fn path() -> PathBuf {
    #[cfg(test)]
    keep_apart();
    n0te_platform::paths::config_dir().join("laptop.conf")
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        // 0.49.2's addresses without titles: the history unless there is one.
        let mut recent: Vec<String> = Vec::new();
        let (mut bars, mut old_bar): (Option<String>, Option<String>) = (None, None);
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "theme" => s.theme = v.to_string(),
                "formula_engine" => s.formula_tex = v == "tex",
                "person_name" => s.person_name = v.to_string(),
                "name_asked" => s.name_asked = v == "1",
                // The bars (1.0); the old line alone (0.53 and before) is migrated below.
                "toolbar" => old_bar = Some(v.to_string()),
                n0te_core::bars::KEY => bars = Some(v.to_string()),
                n0te_core::bars::SCOPE_KEY => s.bars_scope = if v == "all" { "all".into() } else { "device".into() },
                "gesture_two" | "gesture_three" | "gesture_pen" => {
                    let to = n0te_core::bars::gesture(k.trim(), Some(v)).to_string();
                    match k.trim() {
                        "gesture_two" => s.gesture_two = to,
                        "gesture_three" => s.gesture_three = to,
                        _ => s.gesture_pen = to,
                    }
                }
                n0te_core::bars::LEFT_KEY => s.left_handed = v == "1",
                "row_gap" => s.row_gap = v.parse().unwrap_or(s.row_gap).clamp(4.0, 200.0),
                "side_gap" => s.side_gap = v.parse().unwrap_or(s.side_gap).clamp(4.0, 200.0),
                "remote_frame" => s.remote_frame = v != "0",
                "formula_center" => s.formula_center = v != "0",
                "pdf_chapters" => s.pdf_chapters = v != "0",
                "links_beside" => s.links_beside = v != "0",
                "web_share_ok" => s.web_share_ok = v == "1",
                "slides_sides" => s.slides_sides = v == "1",
                "slides_fit" => s.slides_fit = n0te_core::present::Fit::from_key(v).key().into(),
                "slides_hide" => s.slides_hide = v == "1",
                "friends_chip" => s.friends_chip = v != "0",
                "guest_frames" => s.guest_frames = v != "0",
                "share_view" => s.share_view = v != "0",
                "momentum" => s.momentum = v != "0",
                "new_w" => s.new_w = v.parse().unwrap_or(s.new_w).clamp(n0te_core::format::MIN_PT, n0te_core::format::MAX_PT),
                "new_h" => s.new_h = v.parse().unwrap_or(s.new_h).clamp(n0te_core::format::MIN_PT, n0te_core::format::MAX_PT),
                "paper" => s.paper = paper_named(v).unwrap_or(s.paper),
                "new_cover" if !v.is_empty() => s.new_cover = v.to_string(),
                "grid_size" => s.grid_size = v.parse().unwrap_or(s.grid_size).clamp(4.0, 60.0),
                "dot_spacing" => s.dot_spacing = v.parse().unwrap_or(s.dot_spacing).clamp(4.0, 60.0),
                "line_spacing" => s.line_spacing = v.parse().unwrap_or(s.line_spacing).clamp(4.0, 60.0),
                "lib_view" => s.lib_list = v == "list",
                "lib_folders" => s.lib_folders = v.split(FOLDER_SEP).map(n0te_core::notebook::folder_path).filter(|f| !f.is_empty()).collect(),
                // "id:ms;id:ms", like the tablet keeps them.
                "lib_opened" => {
                    s.lib_opened = v.split(';').filter_map(|p| p.split_once(':')).filter_map(|(id, t)| Some((id.to_string(), t.parse().ok()?))).collect();
                    s.lib_opened.sort_by(|a, b| b.1.cmp(&a.1));
                    s.lib_opened.truncate(OPENED_KEPT);
                }
                "outline_view" => s.outline_pictures = v == "pictures",
                "split_seen" => s.split_seen = v == "1",
                "beside_slot" => s.beside_slot = usize::from(v != "0"),
                "beside_tab" => s.beside_tab = crate::beside::Tab::from_key(v).key().into(),
                "language" => s.language = if matches!(v, "de" | "en") { v.to_string() } else { "auto".into() },
                "auto_update" => s.auto_update = v != "0",
                "plain_first" => s.plain_first = v == "1",
                "sounds_on" => s.sounds_on = v == "1",
                "folder_designs" => s.folder_designs = v == "1",
                // The rules are kept on one line: "\n" between folders.
                "folder_rules" => s.folder_rules = v.replace("\\n", "\n"),
                "day_night" => s.day_night = v == "1",
                "night_design" => s.night_design = v.to_string(),
                "night_when" => s.night_when = v.to_string(),
                "update_pre" => s.update_pre = v == "1",
                "pen_name" => s.pen_name = v.to_string(),
                "settings_log" => s.settings_log = v.to_string(),
                "update_repo" if v.contains('/') => s.update_repo = v.trim().trim_start_matches("https://github.com/").trim_end_matches('/').to_string(),
                "export_sides" => s.export_sides_at_end = v == "end",
                "decor" => s.decor = v != "0",
                "decor_motion" => s.decor_motion = v != "0",
                // The laser's look (colour as hex AARRGGBB, size times the standard, trail by name).
                "laser_colour" => s.laser = n0te_core::laser::Pointer::new(u32::from_str_radix(v, 16).ok().filter(|c| *c != 0).unwrap_or(s.laser.colour), s.laser.size, s.laser.trail),
                "laser_size" => s.laser = n0te_core::laser::Pointer::new(s.laser.colour, v.parse().unwrap_or(s.laser.size), s.laser.trail),
                "laser_trail" => s.laser.trail = n0te_core::laser::Trail::named(v),
                "jump_zoom" => s.jump_zoom = v.parse().unwrap_or(s.jump_zoom).clamp(0.0, 1.0),
                "page_scale" if matches!(v, "width" | "page") || v.parse::<u16>().is_ok_and(|p| (10..=800).contains(&p)) => s.page_scale = v.into(),
                "snip_paper" => s.snip_paper = v == "1",
                "picture_paper" => s.picture_paper = v != "0",
                // "ms<US>path<RS>ms<US>path" (a path may hold ':' and ';').
                "pdf_used" => {
                    s.pdf_used = v.split('\u{1e}').filter_map(|p| p.split_once(FOLDER_SEP)).filter_map(|(t, p)| Some((p.to_string(), t.parse().ok()?))).filter(|(p, _)| !p.is_empty()).collect();
                    s.pdf_used.truncate(PDF_USED_KEPT);
                }
                "slides_transition" => s.slides_transition = n0te_core::present::Transition::from_key(v).key().into(),
                "slides_ms" => s.slides_ms = v.parse().unwrap_or(s.slides_ms).clamp(100, 2000),
                "slides_vertical" => s.slides_vertical = v == "1",
                "many_panes" => s.many_panes = v == "1",
                // Addresses have no spaces: one line, separated by them.
                "web_recent" => recent = v.split(' ').filter(|u| n0te_core::webshare::is_web(u)).take(n0te_core::webshare::RECENT_MAX).map(str::to_string).collect(),
                "web_engine" => s.web_engine = n0te_core::browser::Engine::from_key(v),
                "web_home" => s.web_home = n0te_core::browser::home_page(v).unwrap_or_default(),
                "web_desktop" => s.web_desktop = v == "1",
                "web_dark" => s.web_dark = v == "1",
                "web_restore" => s.web_restore = v == "1",
                "web_tabs" => s.web_tabs = n0te_core::browser::tabs_parse(v),
                "web_guests_type" => s.web_guests_type = v != "0",
                // (Not trimmed: a title may end in a space before the separator.)
                "web_history" => s.web_history = n0te_core::browser::history_parse(line.split_once('=').map_or("", |(_, v)| v)),
                "web_bookmarks" => s.web_bookmarks = n0te_core::browser::bookmarks_parse(line.split_once('=').map_or("", |(_, v)| v)),
                "web_zoom" => s.web_zoom = n0te_core::browser::zooms_parse(v),
                // pkg2 T (not trimmed: names may end in a space before a separator)
                "web_quick" => s.web_quick = n0te_core::quick::quick_parse(line.split_once('=').map_or("", |(_, v)| v)),
                "web_nb_tabs" => s.web_nb_tabs = n0te_core::webtabs::nb_tabs_parse(v),
                "web_ledger" => s.web_ledger = n0te_core::websync::Ledger::parse(v),
                "web_sync_marks" => s.web_sync_marks = v != "0",
                "web_sync_history" => s.web_sync_history = v != "0",
                "web_downloads" => s.web_downloads = n0te_core::webfiles::downloads_parse(line.split_once('=').map_or("", |(_, v)| v)),
                // pkg2 Q
                "web_sources" => s.web_sources = v != "0",
                "web_cards" => s.web_cards = v != "0",
                // pkg2 D
                "video_quality" => s.video_quality = n0te_core::ytdlp::Quality::from_key(v),
                "video_notice" => s.video_notice = v == "1",
                // pkg2 K
                "web_block_ads" => s.web_block_ads = v != "0",
                "web_block_cookies" => s.web_block_cookies = v != "0",
                "web_block_off" => s.web_block_off = n0te_core::blocker::off_parse(v),
                "web_mark_snap" => s.web_mark_snap = v != "0",
                "web_mark_keep" => s.web_mark_keep = v != "0",
                // pkg2 R
                "web_reader_look" => s.web_reader_look = n0te_core::reader::Look::parse(v).key(),
                "web_say_speed" => s.web_say_speed = n0te_core::speech::speed(v.parse().unwrap_or(1.0)),
                "web_say_voice" => s.web_say_voice = v.chars().filter(|c| !c.is_control()).take(100).collect(),
                "web_lookup" => s.web_lookup = v != "0",
                // pkg2 V
                "video_pause_writing" => s.video_pause_writing = v == "1",
                "video_back" => s.video_back = v.parse::<u8>().unwrap_or(2).min(10),
                "video_ink_time" => s.video_ink_time = v != "0",
                // 1.0 pkg M
                "hold_menu" => s.hold_menu = n0te_core::hold::Style::from_key(v).key().into(),
                "hold_tiles" => s.hold_tiles = n0te_core::hold::text(&n0te_core::hold::parse(v)),
                "hold_pen" => s.hold_pen = v == "1",
                _ => {}
            }
        }
        if s.web_history.is_empty() {
            s.web_history = n0te_core::browser::history_from_recent(&recent);
        }
        s.bars = n0te_core::bars::Bars::load(bars.as_deref(), old_bar.as_deref());
        s
    }

    pub fn load() -> Settings {
        std::fs::read_to_string(path()).map(|t| Settings::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // In one piece: n0te Laptop and n0te Tablet share it, and a crash mid-write must not
        // leave half a file (every setting would be gone).
        let _ = n0te_core::store::write_atomic(&p, self.text().as_bytes());
    }

    /// Notes that notebook `id` was opened now (unix ms `at`): newest first, the oldest beyond
    /// [`OPENED_KEPT`] forgotten.
    pub fn opened_now(&mut self, id: &str, at: u64) {
        self.lib_opened.retain(|(i, _)| i != id);
        // Strictly after the last one: two opens within a millisecond keep their order.
        let at = self.lib_opened.first().map_or(at, |(_, last)| at.max(last + 1));
        self.lib_opened.insert(0, (id.to_string(), at));
        self.lib_opened.sort_by(|a, b| b.1.cmp(&a.1));
        self.lib_opened.truncate(OPENED_KEPT);
    }

    /// The settings file's text (what [`Settings::parse`] reads back).
    pub fn text(&self) -> String {
        let folders: Vec<&str> = self.lib_folders.iter().map(String::as_str).collect();
        let opened: Vec<String> = self.lib_opened.iter().map(|(id, t)| format!("{id}:{t}")).collect();
        // The new notebook's paper (its own line: the keys the tablet uses).
        let paper = format!("paper={}\ngrid_size={}\ndot_spacing={}\nline_spacing={}\n", paper_name(self.paper), self.grid_size, self.dot_spacing, self.line_spacing);
        paper + &format!(
            "theme={}\nrow_gap={}\nside_gap={}\nremote_frame={}\nformula_center={}\nguest_frames={}\nshare_view={}\nmomentum={}\nnew_w={}\nnew_h={}\nlib_view={}\nlib_folders={}\nlib_opened={}\noutline_view={}\nsplit_seen={}\nlanguage={}\nauto_update={}\nupdate_repo={}\nexport_sides={}\ndecor={}\ndecor_motion={}\npdf_chapters={}\nlinks_beside={}\n",
            self.theme,
            self.row_gap,
            self.side_gap,
            if self.remote_frame { 1 } else { 0 },
            if self.formula_center { 1 } else { 0 },
            if self.guest_frames { 1 } else { 0 },
            if self.share_view { 1 } else { 0 },
            if self.momentum { 1 } else { 0 },
            self.new_w,
            self.new_h,
            if self.lib_list { "list" } else { "grid" },
            folders.join(&FOLDER_SEP.to_string()),
            opened.join(";"),
            if self.outline_pictures { "pictures" } else { "list" },
            if self.split_seen { 1 } else { 0 },
            self.language,
            u8::from(self.auto_update),
            self.update_repo,
            if self.export_sides_at_end { "end" } else { "inline" },
            u8::from(self.decor),
            u8::from(self.decor_motion),
            u8::from(self.pdf_chapters),
            u8::from(self.links_beside),
        ) + &format!("slides_sides={}\n", u8::from(self.slides_sides))
            + &format!("web_share_ok={}\n", u8::from(self.web_share_ok))
            + &format!("slides_fit={}\nslides_hide={}\n", self.slides_fit, u8::from(self.slides_hide))
            + &format!("friends_chip={}\n", u8::from(self.friends_chip))
            // The person's name: one line, no line breaks.
            + &format!("person_name={}\nname_asked={}\n", self.person_name.replace(['\n', '\r'], " ").trim(), u8::from(self.name_asked))
            + &format!("formula_engine={}\n", if self.formula_tex { "tex" } else { "builtin" })
            + &format!("laser_colour={:08X}\nlaser_size={}\nlaser_trail={}\n", self.laser.colour, self.laser.size, self.laser.trail.name())
            // (The old line too: an older n0te keeps the bar in use.)
            + &format!("toolbar={}\nbars={}\nbars_scope={}\n", self.bars.active().legacy().text(), self.bars.json(), self.bars_scope)
            + &format!("gesture_two={}\ngesture_three={}\ngesture_pen={}\nleft_handed={}\n", self.gesture_two, self.gesture_three, self.gesture_pen, u8::from(self.left_handed))
            + &format!("jump_zoom={}\nsnip_paper={}\npicture_paper={}\n", self.jump_zoom, u8::from(self.snip_paper), u8::from(self.picture_paper))
            + &format!("page_scale={}\n", self.page_scale)
            + &format!("pdf_used={}\n", self.pdf_used.iter().map(|(p, t)| format!("{t}{FOLDER_SEP}{}", p.replace(['\n', '\r', '\u{1e}'], ""))).collect::<Vec<_>>().join("\u{1e}"))
            + &format!("slides_transition={}\nslides_ms={}\nslides_vertical={}\nmany_panes={}\n", self.slides_transition, self.slides_ms, u8::from(self.slides_vertical), u8::from(self.many_panes))
            + &self.browser_text()
            // pkg2 Q
            + &format!("web_sources={}\nweb_cards={}\n", u8::from(self.web_sources), u8::from(self.web_cards))
            // pkg2 D
            + &format!("video_quality={}\nvideo_notice={}\n", self.video_quality.key(), u8::from(self.video_notice))
            // pkg2 V
            + &format!("video_pause_writing={}\nvideo_back={}\nvideo_ink_time={}\n", u8::from(self.video_pause_writing), self.video_back, u8::from(self.video_ink_time))
            + &self.pkg2t_text()
            + &format!("beside_slot={}\nbeside_tab={}\n", self.beside_slot.min(1), self.beside_tab)
            // 1.0 pkg M ("" tiles: the standard ones, not written)
            + &format!("hold_menu={}\nhold_pen={}\n", self.hold_menu, u8::from(self.hold_pen))
            + &if self.hold_tiles.is_empty() { String::new() } else { format!("hold_tiles={}\n", self.hold_tiles) }
            + &format!("new_cover={}\n", self.new_cover.replace(['\n', '\r'], ""))
            // 1.0 Einstellungen (pkg E): the log is JSON on one line.
            + &format!("plain_first={}\nupdate_pre={}\npen_name={}\nsettings_log={}\n", u8::from(self.plain_first), u8::from(self.update_pre), self.pen_name.replace(['\n', '\r'], " ").trim(), self.settings_log.replace(['\n', '\r'], ""))
            // 1.0 designs (pkg W).
            + &format!(
                "sounds_on={}\nfolder_designs={}\nfolder_rules={}\nday_night={}\nnight_design={}\nnight_when={}\n",
                u8::from(self.sounds_on),
                u8::from(self.folder_designs),
                self.folder_rules.replace('\r', "").replace('\n', "\\n"),
                u8::from(self.day_night),
                self.night_design.replace(['\n', '\r'], ""),
                self.night_when.replace(['\n', '\r'], "")
            )
    }

    /// pkg2 T's lines of the settings file (Schnellzugriff, notebook tabs, sync, downloads).
    fn pkg2t_text(&self) -> String {
        let one_line = |t: String| t.replace(['\n', '\r'], " ");
        format!(
            "web_quick={}\nweb_nb_tabs={}\nweb_ledger={}\nweb_sync_marks={}\nweb_sync_history={}\nweb_downloads={}\n",
            n0te_core::quick::quick_text(&self.web_quick),
            n0te_core::webtabs::nb_tabs_text(&self.web_nb_tabs),
            one_line(self.web_ledger.text()),
            u8::from(self.web_sync_marks),
            u8::from(self.web_sync_history),
            one_line(n0te_core::webfiles::downloads_text(&self.web_downloads)),
        )
    }

    /// Einstellungen › Browser's lines of the settings file (pkg B).
    fn browser_text(&self) -> String {
        use n0te_core::browser as b;
        format!(
            "web_engine={}\nweb_home={}\nweb_desktop={}\nweb_dark={}\nweb_restore={}\nweb_tabs={}\nweb_guests_type={}\nweb_history={}\nweb_bookmarks={}\nweb_zoom={}\n",
            self.web_engine.key(),
            b::home_page(&self.web_home).unwrap_or_default(),
            u8::from(self.web_desktop),
            u8::from(self.web_dark),
            u8::from(self.web_restore),
            b::tabs_text(&self.web_tabs.0, self.web_tabs.1),
            u8::from(self.web_guests_type),
            b::history_text(&self.web_history),
            b::bookmarks_text(&self.web_bookmarks),
            b::zooms_text(&self.web_zoom),
        ) + &format!(
            "web_block_ads={}\nweb_block_cookies={}\nweb_block_off={}\nweb_mark_snap={}\nweb_mark_keep={}\n",
            u8::from(self.web_block_ads),
            u8::from(self.web_block_cookies),
            n0te_core::blocker::off_text(&self.web_block_off),
            u8::from(self.web_mark_snap),
            u8::from(self.web_mark_keep),
        ) + &format!(
            // pkg2 R
            "web_reader_look={}\nweb_say_speed={}\nweb_say_voice={}\nweb_lookup={}\n",
            n0te_core::reader::Look::parse(&self.web_reader_look).key(),
            n0te_core::speech::speed(self.web_say_speed),
            self.web_say_voice.replace(['\n', '\r'], ""),
            u8::from(self.web_lookup),
        )
    }

    /// Where new tabs and "+ → Browser" start (the start page set, else the search engine's).
    pub fn web_start(&self) -> String {
        n0te_core::browser::start(self.web_engine, &self.web_home)
    }

    pub fn layout(&self) -> Options {
        Options { row_gap: self.row_gap, side_gap: self.side_gap }
    }

    /// The spacing kept for a kind of paper (pt).
    pub fn spacing_for(&self, b: Background) -> f32 {
        match b {
            Background::Grid => self.grid_size,
            Background::Dots => self.dot_spacing,
            _ => self.line_spacing,
        }
    }

    /// Keeps a paper and its spacing for new notebooks.
    pub fn keep_paper(&mut self, b: Background, spacing: f32) {
        if matches!(b, Background::Blank | Background::Lines | Background::Grid | Background::Dots | Background::Cornell) {
            self.paper = b;
        }
        match b {
            Background::Grid => self.grid_size = spacing,
            Background::Dots => self.dot_spacing = spacing,
            Background::Lines | Background::Cornell => self.line_spacing = spacing,
            _ => {}
        }
    }
}

/// A paper by the tablet's name for it ("GRID", …); only the ones a new notebook can have.
fn paper_named(v: &str) -> Option<Background> {
    Some(match v {
        "BLANK" => Background::Blank,
        "LINES" => Background::Lines,
        "GRID" => Background::Grid,
        "DOTS" => Background::Dots,
        "CORNELL" => Background::Cornell,
        _ => return None,
    })
}

fn paper_name(b: Background) -> &'static str {
    match b {
        Background::Blank => "BLANK",
        Background::Lines => "LINES",
        Background::Dots => "DOTS",
        Background::Cornell => "CORNELL",
        _ => "GRID",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_clamps() {
        let s = Settings::parse("theme=sepia\nrow_gap=60\nside_gap=9999\njunk\n");
        assert_eq!((s.theme.as_str(), s.row_gap, s.side_gap), ("sepia", 60.0, 200.0));
        assert_eq!(Settings::parse(""), Settings::default());
    }

    #[test]
    fn guest_switches_default_on_and_survive_a_save() {
        let d = Settings::default();
        assert!(d.guest_frames && d.share_view);
        let s = Settings { guest_frames: false, ..Settings::default() };
        let back = Settings::parse(&s.text());
        assert_eq!(back, s);
        assert!(!back.guest_frames && back.share_view);
    }

    #[test]
    fn the_export_order_survives_a_save() {
        assert!(!Settings::default().export_sides_at_end, "side pages next to their page, as always");
        let s = Settings { export_sides_at_end: true, ..Settings::default() };
        assert_eq!(Settings::parse(&s.text()), s);
    }

    #[test]
    fn the_library_view_empty_folders_and_open_times_survive_a_save() {
        let mut s = Settings { lib_list: true, outline_pictures: true, split_seen: true, lib_folders: vec!["Uni".into(), "Uni/WS26 = Winter".into()], ..Settings::default() };
        s.opened_now("a", 10);
        s.opened_now("b", 30);
        s.opened_now("a", 50);
        assert_eq!(s.lib_opened, vec![("a".to_string(), 50), ("b".to_string(), 30)], "newest first, each once");
        assert_eq!(Settings::parse(&s.text()), s);
        for i in 0..60 {
            s.opened_now(&format!("n{i}"), 100 + i);
        }
        assert_eq!(s.lib_opened.len(), OPENED_KEPT);
        assert_eq!(s.lib_opened[0].0, "n59");
        let d = Settings::default();
        assert!(!d.lib_list && !d.outline_pictures && d.lib_folders.is_empty());
    }

    #[test]
    fn pdfs_taken_in_slides_and_panes_survive_a_save() {
        let d = Settings::default();
        assert!(d.pdf_used.is_empty() && d.slides_transition == "none" && !d.slides_vertical && !d.many_panes);
        let s = Settings {
            pdf_used: vec![(r"C:\Users\a;b\Blatt 1.pdf".into(), 30), ("/home/u/Downloads/x:y.pdf".into(), 20)],
            slides_transition: "zoom".into(),
            slides_ms: 450,
            slides_vertical: true,
            many_panes: true,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&s.text()), s);
        // 0.49.2's recent pages become the history (web pages only).
        let old = Settings::parse("web_recent=https://a.de javascript:x  file:///x http://b.de\n").web_history;
        assert_eq!(old.iter().map(|v| v.url.as_str()).collect::<Vec<_>>(), ["https://a.de", "http://b.de"]);
        let bad = Settings::parse("slides_transition=wobble\nslides_ms=99999\npdf_used=x\n");
        assert_eq!((bad.slides_transition.as_str(), bad.slides_ms, bad.pdf_used.len()), ("none", 2000, 0));
    }

    #[test]
    fn the_new_notebook_paper_survives_a_save() {
        let d = Settings::default();
        assert_eq!((d.paper, d.spacing_for(Background::Grid), d.spacing_for(Background::Dots), d.spacing_for(Background::Lines)), (Background::Grid, 17.0, 20.0, 22.0));
        let mut s = Settings::default();
        s.keep_paper(Background::Dots, 14.0);
        assert_eq!((s.paper, s.dot_spacing, s.grid_size), (Background::Dots, 14.0, 17.0));
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("paper=TEXT\n").paper, Background::Grid, "only the papers a new notebook can have");
    }

    #[test]
    fn the_laser_look_survives_a_save_and_older_files_get_the_red_one() {
        use n0te_core::laser::{COLOURS, Pointer, Trail};
        assert_eq!(Settings::parse("theme=sepia\n").laser, Pointer::default(), "a file from before: red, medium, short");
        let s = Settings { laser: Pointer::new(COLOURS[1], 1.6, Trail::Dot), ..Settings::default() };
        assert_eq!(Settings::parse(&s.text()), s);
        let bad = Settings::parse("laser_colour=zz\nlaser_size=99\nlaser_trail=sparkle\n").laser;
        assert_eq!((bad.colour, bad.size, bad.trail), (n0te_core::laser::OWN, 4.0, Trail::Short));
    }

    #[test]
    fn the_bars_survive_a_save_and_old_files_keep_their_bar() {
        use n0te_core::bars::Bars;
        let mut s = Settings::default();
        s.bars.add_bar("draw", None, false);
        s.bars.bars[0].remove("title");
        s.bars.bars[0].colors = 4;
        s.gesture_two = "none".into();
        s.left_handed = true;
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("theme=sepia\n").bars, Bars::default());
        // 0.53's line: the bar as it was arranged; what is written keeps the line for it.
        let mut old = n0te_core::toolbar::Bar::default();
        old.set_shown("laser", false);
        old.one_row = true;
        let new = Settings::parse(&format!("toolbar={}\n", old.text()));
        assert!(!new.bars.active().holds("laser") && new.bars.active().holds("pen"));
        assert_eq!(new.bars.active().rows, n0te_core::bars::Rows::One);
        let line = new.text().lines().find_map(|l| l.strip_prefix("toolbar=").map(str::to_string)).unwrap();
        assert!(!n0te_core::toolbar::Bar::parse(&line).shown("laser"));
    }

    #[test]
    fn the_browser_settings_survive_a_save() {
        use n0te_core::browser::{self, Engine};
        let d = Settings::default();
        assert!(d.web_engine == Engine::Google && d.web_home.is_empty() && !d.web_desktop && !d.web_dark && !d.web_restore && d.web_guests_type && d.links_beside);
        assert_eq!(d.web_start(), "https://www.google.com/");
        let mut s = Settings { web_engine: Engine::DuckDuckGo, web_home: "https://moodle.uni.de/".into(), web_desktop: true, web_dark: true, web_restore: true, web_guests_type: false, ..Settings::default() };
        s.web_tabs = (vec!["https://a.de/".into(), "https://b.de/".into()], 1);
        browser::visited(&mut s.web_history, "https://de.wikipedia.org/wiki/Rust", "Rust – Wikipedia ", 1_765_800_000_000);
        browser::visited(&mut s.web_history, "http://localhost:8080/", "", 1_765_800_000_001);
        browser::toggle_bookmark(&mut s.web_bookmarks, "https://moodle.uni.de/", "Moodle = Uni");
        browser::set_zoom(&mut s.web_zoom, "https://de.wikipedia.org/", 125);
        let back = Settings::parse(&s.text());
        assert_eq!(back, s);
        assert_eq!(back.web_start(), "https://moodle.uni.de/");
        // A history kept wins over 0.49.2's addresses.
        let both = Settings::parse(&format!("web_recent=https://old.de\n{}", s.text()));
        assert_eq!(both.web_history, s.web_history);
        assert_eq!(Settings::parse("web_engine=altavista\nweb_home=javascript:x\n").web_start(), "https://www.google.com/");
    }

    // pkg2 R
    #[test]
    fn the_reading_settings_survive_a_save() {
        let d = Settings::default();
        assert!(d.web_lookup && d.web_say_speed == 1.0 && d.web_say_voice.is_empty() && d.web_reader_look == "4 serif normal auto");
        let s = Settings { web_reader_look: "6 sans wide sepia".into(), web_say_speed: 1.5, web_say_voice: "Anna".into(), web_lookup: false, ..Settings::default() };
        assert_eq!(Settings::parse(&s.text()), s);
        let odd = Settings::parse("web_reader_look=99 comic\nweb_say_speed=7\nweb_say_voice=A\u{7}B\n");
        assert_eq!((odd.web_reader_look.as_str(), odd.web_say_speed, odd.web_say_voice.as_str()), ("8 serif normal auto", 2.0, "AB"));
    }

    #[test]
    fn the_video_settings_survive_a_save() {
        use n0te_core::ytdlp::Quality;
        let d = Settings::default();
        assert!(d.video_quality == Quality::P720 && !d.video_notice, "720p, the notice not read yet");
        let s = Settings { video_quality: Quality::Audio, video_notice: true, ..Settings::default() };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("video_quality=8k\n").video_quality, Quality::P720);
    }

    #[test]
    fn momentum_and_the_new_notebook_size_survive_a_save() {
        let s = Settings { momentum: false, new_w: 842.0, new_h: 595.0, ..Settings::default() };
        assert_eq!(Settings::parse(&s.text()), s);
        assert!(Settings::default().momentum);
        assert_eq!(Settings::parse("new_w=1\n").new_w, n0te_core::format::MIN_PT, "clamped");
    }

    // pkg2 K
    #[test]
    fn the_blocker_and_marking_settings_survive_a_save() {
        let d = Settings::default();
        assert!(d.web_block_ads && d.web_block_cookies && d.web_block_off.is_empty() && d.web_mark_snap && d.web_mark_keep, "on by default");
        let mut s = Settings { web_block_ads: false, web_block_cookies: false, web_mark_snap: false, web_mark_keep: false, ..Settings::default() };
        n0te_core::blocker::set_off(&mut s.web_block_off, "https://www.moodle.uni.de/course", true);
        n0te_core::blocker::set_off(&mut s.web_block_off, "https://news.de/", true);
        let back = Settings::parse(&s.text());
        assert_eq!(back, s);
        assert_eq!(back.web_block_off, vec!["news.de".to_string(), "moodle.uni.de".to_string()]);
        // An old file: everything on.
        let old = Settings::parse("web_engine=google\n");
        assert!(old.web_block_ads && old.web_block_cookies && old.web_mark_snap && old.web_mark_keep);
    }

    /// A person who never changed a setting keeps 0.53.0's value of each (its file of defaults;
    /// the keys that came later aren't in it).
    #[test]
    fn a_setting_never_changed_is_as_in_0_53() {
        let now = Settings::default().text();
        if std::env::var_os("N0TE_PRINT_DEFAULTS").is_some() {
            println!("{now}");
        }
        for line in include_str!("../tests/data/settings-0.53.0.txt").lines() {
            assert!(now.lines().any(|l| l == line), "0.53.0 had {line}");
        }
    }
}
