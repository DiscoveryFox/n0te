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
    /// Formulas set by the installed TeX instead of the built-in engine (latex.rs).
    pub formula_tex: bool,
    /// The person's name for guests, owners and invite links (me.rs); "" until given.
    pub person_name: String,
    /// "Wie heißt du?" was asked once (answered or "Später").
    pub name_asked: bool,
    /// The laser pointer's look (colour, size, trail), here and at the others.
    pub laser: n0te_core::laser::Pointer,
    /// The editor's bar as arranged ("Leiste anpassen"; n0te Laptop shows its part of it).
    pub toolbar: n0te_core::toolbar::Bar,
    // pkg S
    /// A jump to a page (the outline) zooms in until the page is at least this share of the
    /// whole page fitting the view (0: the zoom stays; core `layout::jump_zoom`).
    pub jump_zoom: f32,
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
    /// The web pages opened lately, newest first (core `webshare::remember`): the address bar
    /// suggests them.
    pub web_recent: Vec<String>,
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
            paper: Background::Grid,
            grid_size: 17.0,
            dot_spacing: 20.0,
            line_spacing: 22.0,
            lib_list: false,
            lib_folders: Vec::new(),
            lib_opened: Vec::new(),
            outline_pictures: false,
            split_seen: false,
            language: "auto".into(),
            auto_update: true,
            update_repo: crate::updater::DEFAULT_REPO.into(),
            export_sides_at_end: false,
            decor: true,
            decor_motion: true,
            slides_sides: false,
            slides_fit: "fit".into(),
            slides_hide: false,
            formula_tex: false,
            person_name: String::new(),
            name_asked: false,
            laser: n0te_core::laser::Pointer::default(),
            toolbar: n0te_core::toolbar::Bar::default(),
            jump_zoom: JUMP_ZOOM,
            snip_paper: false,
            picture_paper: true,
            pdf_used: Vec::new(),
            slides_transition: "none".into(),
            slides_ms: 300,
            slides_vertical: false,
            many_panes: false,
            web_recent: Vec::new(),
        }
    }
}

/// The settings file: `$XDG_CONFIG_HOME/n0te/laptop.conf`; Windows
/// `%APPDATA%\n0te\config\laptop.conf`.
pub fn path() -> PathBuf {
    n0te_platform::paths::config_dir().join("laptop.conf")
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "theme" => s.theme = v.to_string(),
                "formula_engine" => s.formula_tex = v == "tex",
                "person_name" => s.person_name = v.to_string(),
                "name_asked" => s.name_asked = v == "1",
                "toolbar" => s.toolbar = n0te_core::toolbar::Bar::parse(v),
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
                "guest_frames" => s.guest_frames = v != "0",
                "share_view" => s.share_view = v != "0",
                "momentum" => s.momentum = v != "0",
                "new_w" => s.new_w = v.parse().unwrap_or(s.new_w).clamp(n0te_core::format::MIN_PT, n0te_core::format::MAX_PT),
                "new_h" => s.new_h = v.parse().unwrap_or(s.new_h).clamp(n0te_core::format::MIN_PT, n0te_core::format::MAX_PT),
                "paper" => s.paper = paper_named(v).unwrap_or(s.paper),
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
                "language" => s.language = if matches!(v, "de" | "en") { v.to_string() } else { "auto".into() },
                "auto_update" => s.auto_update = v != "0",
                "update_repo" if v.contains('/') => s.update_repo = v.trim().trim_start_matches("https://github.com/").trim_end_matches('/').to_string(),
                "export_sides" => s.export_sides_at_end = v == "end",
                "decor" => s.decor = v != "0",
                "decor_motion" => s.decor_motion = v != "0",
                // The laser's look (colour as hex AARRGGBB, size times the standard, trail by name).
                "laser_colour" => s.laser = n0te_core::laser::Pointer::new(u32::from_str_radix(v, 16).ok().filter(|c| *c != 0).unwrap_or(s.laser.colour), s.laser.size, s.laser.trail),
                "laser_size" => s.laser = n0te_core::laser::Pointer::new(s.laser.colour, v.parse().unwrap_or(s.laser.size), s.laser.trail),
                "laser_trail" => s.laser.trail = n0te_core::laser::Trail::named(v),
                "jump_zoom" => s.jump_zoom = v.parse().unwrap_or(s.jump_zoom).clamp(0.0, 1.0),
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
                "web_recent" => s.web_recent = v.split(' ').filter(|u| n0te_core::webshare::is_web(u)).take(n0te_core::webshare::RECENT_MAX).map(str::to_string).collect(),
                _ => {}
            }
        }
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
            // The person's name: one line, no line breaks.
            + &format!("person_name={}\nname_asked={}\n", self.person_name.replace(['\n', '\r'], " ").trim(), u8::from(self.name_asked))
            + &format!("formula_engine={}\n", if self.formula_tex { "tex" } else { "builtin" })
            + &format!("laser_colour={:08X}\nlaser_size={}\nlaser_trail={}\n", self.laser.colour, self.laser.size, self.laser.trail.name())
            + &format!("toolbar={}\n", self.toolbar.text())
            + &format!("jump_zoom={}\nsnip_paper={}\npicture_paper={}\n", self.jump_zoom, u8::from(self.snip_paper), u8::from(self.picture_paper))
            + &format!("pdf_used={}\n", self.pdf_used.iter().map(|(p, t)| format!("{t}{FOLDER_SEP}{}", p.replace(['\n', '\r', '\u{1e}'], ""))).collect::<Vec<_>>().join("\u{1e}"))
            + &format!("slides_transition={}\nslides_ms={}\nslides_vertical={}\nmany_panes={}\n", self.slides_transition, self.slides_ms, u8::from(self.slides_vertical), u8::from(self.many_panes))
            + &format!("web_recent={}\n", self.web_recent.iter().filter(|u| !u.contains(char::is_whitespace)).map(String::as_str).collect::<Vec<_>>().join(" "))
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
        // The address bar's recent pages too (web pages only).
        let s = Settings { web_recent: vec!["https://de.wikipedia.org/wiki/Rust".into(), "http://localhost:8080/".into()], ..Settings::default() };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("web_recent=https://a.de javascript:x  file:///x http://b.de\n").web_recent, ["https://a.de", "http://b.de"]);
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
    fn the_arranged_bar_survives_a_save_and_old_files_get_the_default() {
        let mut s = Settings::default();
        s.toolbar.set_shown("title", false);
        s.toolbar.move_item(5, 0);
        s.toolbar.one_row = true;
        s.toolbar.colors = 4;
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("theme=sepia\n").toolbar, n0te_core::toolbar::Bar::default());
    }

    #[test]
    fn momentum_and_the_new_notebook_size_survive_a_save() {
        let s = Settings { momentum: false, new_w: 842.0, new_h: 595.0, ..Settings::default() };
        assert_eq!(Settings::parse(&s.text()), s);
        assert!(Settings::default().momentum);
        assert_eq!(Settings::parse("new_w=1\n").new_w, n0te_core::format::MIN_PT, "clamped");
    }
}
