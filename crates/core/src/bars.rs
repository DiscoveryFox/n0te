//! Leisten (1.0): the bars a person builds in the bar editor, shared by the Android app and n0te
//! Tablet / n0te Laptop. A person may keep several bars ("Schreiben", "Zeichnen", "Vorlesung" …),
//! each with its own buttons, place (docked at an edge or floating), rows and size; rules switch
//! between them by themselves (in folder X, while presenting, in a split screen, while typing).
//! The gestures the editor shows beside the rules (two or three fingers tapped, the pen tapped
//! twice, mirrored for left-handed people) are settings of their own ([`GESTURES`]).
//!
//! A bar is a list of [`Button`]s in order: a kind ("pen", "eraser", "timer", "fach" …, see
//! [`KINDS`]), the lower row when the bar takes two, a size (S, M, L), its name below it, an own
//! name, an own pen (colour, width, kind: "Füller blau"), what each touch does ([`Event`] →
//! action), the buttons behind it (a Fach) or the steps it runs (an Ablauf). Dividers and gaps are
//! buttons too ("divider", "space").
//!
//! Kept as JSON under the settings key [`KEY`] (version [`VERSION`]). Older n0te versions don't
//! read it: the apps keep writing the active bar as the old line ([`crate::toolbar::Bar::text`],
//! key "toolbar"), so a device that goes back to an older n0te still has its bar. Reading is
//! lenient both ways: fields this version doesn't know are kept as they were (`more`), kinds it
//! doesn't know stay in the bar but aren't drawn, and the first start migrates the old line
//! without losing anything (hidden buttons go back into the drawer, the dividers that stood
//! between groups become dividers of their own).

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::glyphs::Glyph;
use crate::settings_index::on;
use crate::toolbar::{self, Group};

/// The format's version.
pub const VERSION: u32 = 1;
/// The settings key the bars are kept under (JSON).
pub const KEY: &str = "bars";
/// "Überall gleich" ("all") or only on this device ("device"): one key, so the devices
/// agreeing on settings can carry it later.
pub const SCOPE_KEY: &str = "bars_scope";
/// At most this many bars, buttons in a Fach, steps in an Ablauf.
pub const MAX_BARS: usize = 8;
pub const MAX_INNER: usize = 8;
pub const MAX_STEPS: usize = 8;
/// The button that can't be taken out.
pub const BACK: &str = "back";
/// ⚙ and the outline (its head carries ⚙ while the bar doesn't): one of them stays in a bar, else
/// nothing in the notebook leads to the settings (as with 0.53's bar, toolbar.rs `shown`).
pub const SETTINGS: &str = "settings";
pub const OUTLINE: &str = "outline";
/// The text box's formatting tools in [`BarDef::rows`] (while typing).
pub const TEXT_TOOLS: &str = toolbar::TEXT_TOOLS;
/// A rule's bar "the text tools in the bar in use" (typing, as n0te always did it).
pub const TEXT_RULE: &str = "text";

// --- what a bar can hold -----------------------------------------------------------------------

/// The drawer's tabs ("Alle" shows them all).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Pens,
    Tools,
    Insert,
    Actions,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Pens, Tab::Tools, Tab::Insert, Tab::Actions];
    pub fn key(self) -> &'static str {
        match self {
            Tab::Pens => "pens",
            Tab::Tools => "tools",
            Tab::Insert => "insert",
            Tab::Actions => "actions",
        }
    }
    pub fn from_key(s: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.key() == s)
    }
    pub fn name(self, en: bool) -> &'static str {
        match (self, en) {
            (Tab::Pens, false) => "Stifte",
            (Tab::Pens, true) => "Pens",
            (Tab::Tools, false) => "Werkzeuge",
            (Tab::Tools, true) => "Tools",
            (Tab::Insert, false) => "Einfügen",
            (Tab::Insert, true) => "Insert",
            (Tab::Actions, false) => "Aktionen",
            (Tab::Actions, true) => "Actions",
        }
    }
}

/// A kind of button.
#[derive(Debug, Clone, Copy)]
pub struct Kind {
    pub id: &'static str,
    /// Its drawer tab (None: Fach and Ablauf, which have their own place in the drawer).
    pub tab: Option<Tab>,
    pub name: (&'static str, &'static str),
    pub glyph: Glyph,
    /// The design's word for it ([`crate::look::WORDS`] key; "" none).
    pub word: &'static str,
    /// Picked and stays picked (pen, eraser …): "Nochmal tippen" exists.
    pub tool: bool,
    /// Has a menu of its own.
    pub menu: bool,
    /// May stand in a bar more than once (own pens, dividers, gaps, Fächer, Abläufe, timers).
    pub many: bool,
    /// A pen tool: gives way to the text tools while a text box is typed in.
    pub pens: bool,
    /// Where it exists ([`on`] bits).
    pub on: u8,
    /// A group of small buttons (the colours, the widths, the favourites): each has touches of
    /// its own, the button none.
    pub group: bool,
    /// Its tap opens its menu (+, share, ⧉, present): no "Menü" beside "tippen".
    pub opens: bool,
    /// Nothing to set on it (a divider, a gap, the title): its popover only takes it out.
    pub plain: bool,
}

const fn k(id: &'static str, tab: Option<Tab>, name: (&'static str, &'static str), glyph: Glyph) -> Kind {
    Kind { id, tab, name, glyph, word: "", tool: false, menu: false, many: false, pens: false, on: on::ALL, group: false, opens: false, plain: false }
}
const fn tool(mut k: Kind) -> Kind {
    k.tool = true;
    k
}
const fn menu(mut k: Kind) -> Kind {
    k.menu = true;
    k
}
const fn many(mut k: Kind) -> Kind {
    k.many = true;
    k
}
const fn pens(mut k: Kind) -> Kind {
    k.pens = true;
    k.on = on::PEN;
    k
}
const fn plain(mut k: Kind) -> Kind {
    k.plain = true;
    k
}
const fn group(mut k: Kind) -> Kind {
    k.group = true;
    k
}
const fn opens(mut k: Kind) -> Kind {
    k.opens = true;
    k
}
const fn only(mut k: Kind, on: u8) -> Kind {
    k.on = on;
    k
}
const fn word(mut k: Kind, w: &'static str) -> Kind {
    k.word = w;
    k
}

use Tab::{Actions as A, Insert as I, Pens as P, Tools as T};

/// The instruments' kinds, in the order of the apps' instrument numbers (0 ruler … 3 compass).
pub const INSTRUMENTS: [&str; 4] = ["ruler", "set_square", "protractor", "compass"];

/// Every kind, in the drawer's order. The bar's items before 1.0 are here
/// ([`toolbar::ITEMS`]), under the same ids.
pub const KINDS: &[Kind] = &[
    plain(only(k("back", Some(A), ("Zurück", "Back"), Glyph::Back), on::ALL)),
    k("outline", Some(A), ("Gliederung", "Outline"), Glyph::Menu),
    plain(k("title", Some(A), ("Titel", "Title"), Glyph::Text)),
    word(k("settings", Some(A), ("Einstellungen", "Settings"), Glyph::Settings), "settings"),
    opens(k("split", Some(A), ("Daneben", "Beside"), Glyph::Split)),
    opens(k("present", Some(A), ("Präsentieren", "Present"), Glyph::Play)),
    word(menu(tool(pens(many(k("pen", Some(P), ("Stift", "Pen"), Glyph::Pen))))), "pen"),
    tool(pens(k("marker", Some(P), ("Marker", "Marker"), Glyph::Marker))),
    only(menu(tool(pens(k("tape", Some(T), ("Abdeckband", "Masking tape"), Glyph::Tape)))), on::ANDROID),
    word(menu(tool(pens(k("eraser", Some(T), ("Radierer", "Eraser"), Glyph::Eraser)))), "eraser"),
    word(menu(tool(pens(k("select", Some(T), ("Auswahl", "Selection"), Glyph::Lasso)))), "select"),
    menu(tool(pens(k("laser", Some(T), ("Laser", "Laser"), Glyph::Laser)))),
    word(tool(pens(k("text", Some(T), ("Text", "Text"), Glyph::Text))), "text"),
    group(pens(k("colors", Some(P), ("Farben", "Colours"), Glyph::Palette))),
    group(pens(k("widths", Some(P), ("Breiten", "Widths"), Glyph::Line))),
    group(pens(k("favourites", Some(P), ("Favoriten-Stifte", "Favourite pens"), Glyph::Favorite))),
    k("undo", Some(A), ("Rückgängig", "Undo"), Glyph::Undo),
    k("redo", Some(A), ("Wiederholen", "Redo"), Glyph::Redo),
    only(tool(k("hand", Some(T), ("Mit dem Finger schreiben", "Write with a finger"), Glyph::Hand)), on::PEN),
    only(menu(tool(k("instrument", Some(T), ("Lineal & Instrumente", "Ruler & instruments"), Glyph::Ruler))), on::PEN),
    only(tool(k("loupe", Some(T), ("Schreiblupe", "Writing loupe"), Glyph::Loupe)), on::PEN),
    // 1.0: each instrument as a button of its own (the "Messen" Fach as drawn).
    only(menu(tool(k("ruler", Some(T), ("Lineal", "Ruler"), Glyph::Ruler))), on::PEN),
    only(menu(tool(k("set_square", Some(T), ("Geodreieck", "Set square"), Glyph::SetSquare))), on::PEN),
    only(menu(tool(k("protractor", Some(T), ("Winkel", "Protractor"), Glyph::Protractor))), on::PEN),
    only(menu(tool(k("compass", Some(T), ("Zirkel", "Compass"), Glyph::Compass))), on::PEN),
    only(k("board", Some(I), ("Board", "Board"), Glyph::Board), on::DESKTOP),
    word(opens(k("add", Some(I), ("Neu (+)", "New (+)"), Glyph::Plus)), "insert"),
    word(opens(k("share", Some(A), ("Teilen", "Share"), Glyph::Share)), "share"),
    // 1.0: new in the drawer.
    word(k("page", Some(I), ("Neue Seite", "New page"), Glyph::PageAdd), "new_page"),
    k("picture", Some(I), ("Bild", "Picture"), Glyph::Picture),
    k("pdf", Some(I), ("PDF", "PDF"), Glyph::Pdf),
    k("formula", Some(I), ("Formel", "Formula"), Glyph::Formula),
    k("graph", Some(I), ("Graph", "Graph"), Glyph::Plot),
    k("browser", Some(I), ("Browser", "Browser"), Glyph::Globe),
    word(k("mark", Some(A), ("Merken", "Bookmark"), Glyph::Mark), "bookmark"),
    menu(many(k("timer", Some(A), ("Timer", "Timer"), Glyph::Timer))),
    word(k("friends", Some(A), ("Freunde", "Friends"), Glyph::People), "friends"),
    k("design", Some(A), ("Design", "Design"), Glyph::Palette),
    plain(many(k("divider", Some(A), ("Trennlinie", "Divider"), Glyph::Divider))),
    plain(many(k("space", Some(A), ("Abstand", "Gap"), Glyph::Gap))),
    many(k("fach", None, ("Fach", "Drawer"), Glyph::Grid)),
    many(k("flow", None, ("Ablauf", "Sequence"), Glyph::Play)),
];

/// The kind `id` (None: one this version doesn't know).
pub fn kind(id: &str) -> Option<&'static Kind> {
    // (Without friends its button is one this version doesn't know: kept, not drawn.)
    KINDS.iter().find(|k| k.id == id && k.here())
}

impl Kind {
    pub fn name(&self, en: bool) -> &'static str {
        if en { self.name.1 } else { self.name.0 }
    }
    fn here(&self) -> bool {
        self.id != "friends" || crate::friends::enabled()
    }
    pub fn exists_on(&self, platform: u8) -> bool {
        self.on & platform != 0 && self.here()
    }
}

/// A new button of `kind` as it lands in a bar (its id given by [`BarDef::insert`]): a timer
/// with 25 minutes, a Fach and an Ablauf filled as an example to change ("Messen": the four
/// instruments; "Neue Vorlesung": a Cornell page, the date, a blue pen, 90 minutes).
pub fn fresh(kind: &str, pen: Option<Pen>, platform: u8, en: bool) -> Button {
    let mut b = Button::new("", kind);
    if pen.is_some() && kind == "pen" {
        // As drawn: a new pen's touches all do something (the bar's old buttons stay as they were).
        b.on.double = Some("last".into());
        b.on.hold = Some("colors".into());
        b.on.pull = Some("width".into());
    }
    b.pen = pen;
    let ink = platform & on::PEN != 0;
    let named = |de: &str, e: &str| if en { e.to_string() } else { de.to_string() };
    match kind {
        "timer" => b.arg = "25".into(),
        "fach" => {
            let (name, inner): (String, [&str; 4]) = if ink { (named("Messen", "Measure"), INSTRUMENTS) } else { (named("Einfügen", "Insert"), ["picture", "pdf", "formula", "graph"]) };
            b.name = name;
            b.inner = inner.iter().map(|k| Button::new(*k, k)).collect();
        }
        "flow" => {
            b.name = named("Neue Vorlesung", "New lecture");
            b.steps = vec![Step::new("page", "cornell"), Step::new("date", "")];
            if ink {
                b.steps.push(Step { pen: Some(Pen { kind: "FOUNTAIN".into(), color: FOUNTAIN_BLUE, width: 1.4, dash: 0 }), ..Step::new("pen", "") });
            }
            b.steps.push(Step::new("timer", "90"));
        }
        _ => {}
    }
    b
}

/// One tile of the drawer: a kind, and for pens the pen it starts with.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub kind: &'static str,
    pub pen: Option<Pen>,
    pub name: (&'static str, &'static str),
    pub glyph: Glyph,
    /// "Eigener Stift": its settings open right after it lands.
    pub own: bool,
}

impl Tile {
    pub fn name(&self, en: bool) -> &'static str {
        if en { self.name.1 } else { self.name.0 }
    }
    /// The button it puts into a bar ([`fresh`]).
    pub fn button(&self, platform: u8, en: bool) -> Button {
        fresh(self.kind, self.pen.clone(), platform, en)
    }
}

/// The drawer's pens that start as a pen of their own (as drawn: a blue fountain pen, a red brush).
const FOUNTAIN_BLUE: u32 = 0x1E5BD8;
const BRUSH_RED: u32 = 0xD71921;

/// The drawer as drawn: these tiles first (their German names), what else there is after them.
const DRAWN: [&str; 24] = ["Füller", "Pinsel", "Marker", "Eigener Stift", "Radierer", "Auswahl", "Abdeckband", "Schreiblupe", "Bild", "PDF", "Formel", "Graph", "Browser", "Neue Seite", "Merken", "Freunde", "Timer", "Präsentieren", "Daneben", "Design", "Laser", "Wiederholen", "Trennlinie", "Abstand"];

/// The drawer's tiles on `platform` in `tab` (None: "Alle"), those whose name holds `query`
/// (German and English, case ignored). Fach and Ablauf aren't tiles: they have their own place.
pub fn tiles(tab: Option<Tab>, query: &str, platform: u8) -> Vec<Tile> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    let tile = |k: &Kind| Tile { kind: k.id, pen: None, name: k.name, glyph: k.glyph, own: false };
    for k in KINDS.iter().filter(|k| k.exists_on(platform) && k.tab.is_some()) {
        if k.id == "pen" {
            // The pens first: two of their own as drawn, the pen as it is, one to make.
            out.push(Tile { pen: Some(Pen { kind: "FOUNTAIN".into(), color: FOUNTAIN_BLUE, width: 1.4, dash: 0 }), name: ("Füller", "Fountain pen"), ..tile(k) });
            out.push(Tile { pen: Some(Pen { kind: "BRUSH".into(), color: BRUSH_RED, width: 3.2, dash: 0 }), name: ("Pinsel", "Brush"), ..tile(k) });
            out.push(tile(k));
            out.push(Tile { name: ("Eigener Stift", "Own pen"), glyph: Glyph::Plus, own: true, pen: Some(Pen { kind: "FOUNTAIN".into(), color: 0x111111, width: 2.0, dash: 0 }), ..tile(k) });
            continue;
        }
        out.push(tile(k));
    }
    out.sort_by_key(|t| DRAWN.iter().position(|n| *n == t.name.0).unwrap_or(DRAWN.len() + kind(t.kind).and_then(|k| k.tab).map_or(0, |t| t as usize)));
    out.retain(|t| tab.is_none_or(|tab| kind(t.kind).and_then(|k| k.tab) == Some(tab)));
    if !q.is_empty() {
        out.retain(|t| t.name.0.to_lowercase().contains(&q) || t.name.1.to_lowercase().contains(&q) || t.kind.contains(&q) || kind(t.kind).is_some_and(|k| k.name.0.to_lowercase().contains(&q)));
    }
    out
}

// --- what a touch does ------------------------------------------------------------------------

/// The touches a button tells apart ("Was passiert beim").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Event {
    Tap,
    /// Tapped while its tool is picked already.
    Again,
    Double,
    Hold,
    /// Pulled away from the bar (down from a bar at the top).
    Pull,
}

impl Event {
    pub const ALL: [Event; 5] = [Event::Tap, Event::Again, Event::Double, Event::Hold, Event::Pull];
    pub fn key(self) -> &'static str {
        match self {
            Event::Tap => "tap",
            Event::Again => "again",
            Event::Double => "double",
            Event::Hold => "hold",
            Event::Pull => "pull",
        }
    }
    pub fn from_key(s: &str) -> Option<Event> {
        Event::ALL.into_iter().find(|e| e.key() == s)
    }
    pub fn name(self, en: bool) -> &'static str {
        match (self, en) {
            (Event::Tap, false) => "Tippen",
            (Event::Tap, true) => "Tap",
            (Event::Again, false) => "Nochmal tippen",
            (Event::Again, true) => "Tap again",
            (Event::Double, false) => "Doppelt tippen",
            (Event::Double, true) => "Double tap",
            (Event::Hold, false) => "Halten",
            (Event::Hold, true) => "Hold",
            (Event::Pull, false) => "Herunterziehen",
            (Event::Pull, true) => "Pull down",
        }
    }
    /// The events a kind of button tells apart (tools also "Nochmal tippen"; dividers none).
    pub fn of(k: &Kind) -> Vec<Event> {
        if k.plain || k.group || k.id == "fach" {
            return Vec::new();
        }
        Event::ALL.into_iter().filter(|e| *e != Event::Again || k.tool).collect()
    }
}

/// What a touch can do: the action's id, its German and English name.
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("use", "Auswählen", "Select"),
    ("menu", "Menü", "Menu"),
    ("last", "Letztes Werkzeug", "Last tool"),
    ("colors", "Farben", "Colours"),
    ("width", "Dicker oder dünner", "Thicker or thinner"),
    ("undo", "Rückgängig", "Undo"),
    ("redo", "Wiederholen", "Redo"),
    ("eraser", "Radierer", "Eraser"),
    ("edit", "Leiste anpassen", "Customise the bar"),
    ("none", "Nichts", "Nothing"),
];

/// The actions `event` can do on a button of kind `k`, the first its default (today's behaviour:
/// a tap picks or runs it, a tool tapped again opens its menu, holding opens the menu or the
/// editor, a double tap and a pull do nothing until set).
pub fn choices(k: &Kind, event: Event) -> Vec<&'static str> {
    let m = |v: &mut Vec<&'static str>| {
        if k.menu {
            v.push("menu")
        }
    };
    let mut v = Vec::new();
    match event {
        Event::Tap => {
            v.push("use");
            m(&mut v);
        }
        Event::Again => {
            // The pens' menu; what lies on the page (instrument, loupe) goes away again.
            if k.menu && k.pens {
                v.extend(["menu", "use"]);
            } else {
                v.push("use");
                m(&mut v);
            }
            v.extend(["last", "none"]);
        }
        Event::Double => {
            v.push("none");
            v.extend(["last", "undo", "redo", "eraser"]);
            m(&mut v);
            v.push("colors");
        }
        Event::Hold => {
            if k.menu {
                v.push("menu");
            }
            v.extend(["edit", "colors", "last", "undo", "redo", "eraser", "none"]);
        }
        Event::Pull => {
            v.extend(["none", "width", "colors"]);
            m(&mut v);
        }
    }
    v
}

/// The default action of `event` on kind `k`.
pub fn default_action(k: &Kind, event: Event) -> &'static str {
    choices(k, event)[0]
}

/// Kinds that lie on the page or are a mode: a tap puts them on, the next takes them away.
pub fn toggles(id: &str) -> bool {
    matches!(id, "hand" | "loupe" | "instrument") || INSTRUMENTS.contains(&id)
}

/// An action's name on kind `k` ("Auswählen" for a tool, "Ausführen" else; "Stift-Menü" …).
pub fn action_name(k: &Kind, action: &str, en: bool) -> String {
    match action {
        "use" => match (k.id, k.tool, en) {
            ("fach", _, false) => "Öffnen".into(),
            ("fach", _, true) => "Open".into(),
            ("flow", _, false) => "Abspielen".into(),
            ("flow", _, true) => "Play".into(),
            ("timer", _, false) => "Starten".into(),
            ("timer", _, true) => "Start".into(),
            (id, _, false) if toggles(id) => "Ein und aus".into(),
            (id, _, true) if toggles(id) => "On and off".into(),
            (id, _, _) if kind(id).is_some_and(|k| k.opens) => (if en { "Menu" } else { "Menü" }).into(),
            (_, true, false) => "Auswählen".into(),
            (_, true, true) => "Select".into(),
            (_, false, false) => "Ausführen".into(),
            (_, false, true) => "Run".into(),
        },
        "menu" => match (k.id, en) {
            ("pen", false) => "Stift-Menü".into(),
            ("pen", true) => "Pen menu".into(),
            ("eraser", false) => "Radierer-Menü".into(),
            ("eraser", true) => "Eraser menu".into(),
            (_, false) => "Menü".into(),
            (_, true) => "Menu".into(),
        },
        a => ACTIONS.iter().find(|x| x.0 == a).map_or(a, |x| if en { x.2 } else { x.1 }).into(),
    }
}

/// What each touch does on a button: None is the kind's default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Actions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tap: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub again: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<String>,
}

impl Actions {
    fn is_default(&self) -> bool {
        *self == Actions::default()
    }
    fn slot(&mut self, e: Event) -> &mut Option<String> {
        match e {
            Event::Tap => &mut self.tap,
            Event::Again => &mut self.again,
            Event::Double => &mut self.double,
            Event::Hold => &mut self.hold,
            Event::Pull => &mut self.pull,
        }
    }
    fn get(&self, e: Event) -> Option<&str> {
        match e {
            Event::Tap => self.tap.as_deref(),
            Event::Again => self.again.as_deref(),
            Event::Double => self.double.as_deref(),
            Event::Hold => self.hold.as_deref(),
            Event::Pull => self.pull.as_deref(),
        }
    }
}

// --- a button ----------------------------------------------------------------------------------

/// A button's size ("Größe S | M | L").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Size {
    #[serde(rename = "s")]
    S,
    #[default]
    #[serde(rename = "m")]
    M,
    #[serde(rename = "l")]
    L,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::S, Size::M, Size::L];
    fn is_m(&self) -> bool {
        *self == Size::M
    }
    pub fn key(self) -> &'static str {
        match self {
            Size::S => "s",
            Size::M => "m",
            Size::L => "l",
        }
    }
    pub fn from_key(s: &str) -> Size {
        match s {
            "s" | "S" => Size::S,
            "l" | "L" => Size::L,
            _ => Size::M,
        }
    }
    /// How much bigger than M (the platform's tool size: 38 dp / px).
    pub fn scale(self) -> f32 {
        match self {
            Size::S => 0.84,
            Size::M => 1.0,
            Size::L => 1.21,
        }
    }
}

/// A pen of its own (a pen button's): its kind ("FOUNTAIN", "BALLPOINT", "PENCIL", "BRUSH" as
/// [`crate::pens::PenType::key`], or "MARKER"), colour (0xRRGGBB), width (points) and line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pen {
    pub kind: String,
    pub color: u32,
    pub width: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dash: u8,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}
fn is_false(v: &bool) -> bool {
    !*v
}

impl Pen {
    pub fn marker(&self) -> bool {
        self.kind == "MARKER"
    }
    /// "Füller", "Kugelschreiber" …
    pub fn kind_name(&self, en: bool) -> &'static str {
        match (self.kind.as_str(), en) {
            ("FOUNTAIN", false) => "Füller",
            ("FOUNTAIN", true) => "Fountain pen",
            ("BALLPOINT", false) => "Kuli",
            ("BALLPOINT", true) => "Ballpoint",
            ("PENCIL", false) => "Bleistift",
            ("PENCIL", true) => "Pencil",
            ("BRUSH", false) => "Pinsel",
            ("BRUSH", true) => "Brush",
            ("MARKER", false) => "Marker",
            ("MARKER", true) => "Marker",
            (_, false) => "Stift",
            (_, true) => "Pen",
        }
    }
    /// "Füller blau" / "blue fountain pen".
    pub fn name(&self, en: bool) -> String {
        let c = color_name(self.color, en);
        if en { format!("{c} {}", self.kind_name(true).to_lowercase()) } else { format!("{} {c}", self.kind_name(false)) }
    }
    /// Its width as pens are sold: "0,5 mm" / "0.5 mm".
    pub fn mm(&self, en: bool) -> String {
        mm(self.width, en)
    }
}

/// A width in points as pens are sold: "0,42 mm", "1,8 mm" (German) / "0.42 mm".
pub fn mm(points: f32, en: bool) -> String {
    let mm = points * 0.3528;
    let s = if mm < 1.0 { format!("{mm:.2}") } else { format!("{mm:.1}") };
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    let s = if en { s } else { s.replace('.', ",") };
    format!("{s} mm")
}

/// A colour's everyday name (0xRRGGBB): "blau", "rot" … / "blue", "red" ….
pub fn color_name(rgb: u32, en: bool) -> &'static str {
    let (h, s, v) = crate::pens::to_hsv(rgb | 0xFF00_0000);
    let n = if v < 0.22 {
        0
    } else if s < 0.14 {
        if v > 0.9 { 1 } else { 2 }
    } else if (15.0..45.0).contains(&h) && v < 0.62 {
        3
    } else {
        match h {
            h if !(15.0..345.0).contains(&h) => 4,
            h if h < 42.0 => 5,
            h if h < 70.0 => 6,
            h if h < 165.0 => 7,
            h if h < 195.0 => 8,
            h if h < 255.0 => 9,
            h if h < 290.0 => 10,
            _ => 11,
        }
    };
    const DE: [&str; 12] = ["schwarz", "weiß", "grau", "braun", "rot", "orange", "gelb", "grün", "türkis", "blau", "violett", "pink"];
    const EN: [&str; 12] = ["black", "white", "grey", "brown", "red", "orange", "yellow", "green", "turquoise", "blue", "violet", "pink"];
    if en { EN[n] } else { DE[n] }
}

/// One step of an Ablauf: "page" (a new page; `arg` its paper, "" the paper of the page in view),
/// "date" (today's date as a heading), "pen" (`pen`), "timer" (`arg` minutes), "tool" (`arg` a
/// kind's id: what tapping that button does), "bar" (`arg` a bar's id: that bar).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub arg: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pen: Option<Pen>,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

/// The step kinds "+ Schritt" offers, with their names.
pub const STEPS: &[(&str, &str, &str)] = &[
    ("page", "Neue Seite", "New page"),
    ("date", "Datum als Überschrift", "Date as heading"),
    ("pen", "Stift", "Pen"),
    ("timer", "Timer", "Timer"),
    ("tool", "Knopf", "Button"),
    ("bar", "Leiste wechseln", "Switch bar"),
];

/// The papers a "Neue Seite" step offers (as [`crate::notebook::Background`]).
pub const PAPERS: &[(&str, &str, &str)] = &[("", "wie diese", "like this one"), ("blank", "Leer", "Blank"), ("lines", "Liniert", "Lined"), ("grid", "Kariert", "Squared"), ("dots", "Punkte", "Dotted"), ("cornell", "Cornell", "Cornell")];

/// Minutes a timer offers.
pub const MINUTES: [u32; 8] = [5, 10, 15, 25, 30, 45, 60, 90];

impl Step {
    pub fn new(kind: &str, arg: &str) -> Step {
        Step { kind: kind.into(), arg: arg.into(), pen: None, more: Map::new() }
    }
    /// "Neue Seite, Cornell", "Datum als Überschrift", "Füller blau", "Timer 90 Minuten" …
    pub fn name(&self, bars: &Bars, en: bool) -> String {
        match self.kind.as_str() {
            "page" => {
                let paper = PAPERS.iter().find(|p| p.0 == self.arg).filter(|p| !p.0.is_empty()).map(|p| if en { p.2 } else { p.1 });
                match (paper, en) {
                    (Some(p), false) => format!("Neue Seite, {p}"),
                    (Some(p), true) => format!("New page, {}", p.to_lowercase()),
                    (None, false) => "Neue Seite".into(),
                    (None, true) => "New page".into(),
                }
            }
            "date" => (if en { "Date as heading" } else { "Datum als Überschrift" }).into(),
            "pen" => self.pen.as_ref().map_or_else(|| (if en { "Pen" } else { "Stift" }).into(), |p| p.name(en)),
            "timer" => {
                let m = self.arg.parse::<u32>().unwrap_or(25);
                if en { format!("Timer {m} minutes") } else { format!("Timer {m} Minuten") }
            }
            "tool" => kind(&self.arg).map_or_else(|| self.arg.clone(), |k| k.name(en).into()),
            "bar" => {
                let name = bars.bars.iter().find(|b| b.id == self.arg).map_or("?", |b| b.name.as_str());
                if en { format!("Bar: {name}") } else { format!("Leiste: {name}") }
            }
            other => other.into(),
        }
    }
    /// The icon at the step's end (as drawn: a page, a heading, the pen, the timer).
    pub fn glyph(&self) -> Glyph {
        match self.kind.as_str() {
            "page" => Glyph::PageAdd,
            "date" => Glyph::Heading,
            "pen" => Glyph::Pen,
            "timer" => Glyph::Timer,
            "bar" => Glyph::Toolbar,
            "tool" => kind(&self.arg).map_or(Glyph::Play, |k| k.glyph),
            _ => Glyph::Play,
        }
    }
}

/// A button in a bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Button {
    /// Unique in its bar ("pen", "pen-2", "timer-3" …).
    pub id: String,
    /// Its kind ([`KINDS`]; one this version doesn't know is kept but not drawn).
    pub kind: String,
    /// In the lower row when the bar takes two.
    #[serde(default, skip_serializing_if = "is_false")]
    pub lower: bool,
    #[serde(default, skip_serializing_if = "Size::is_m", deserialize_with = "lenient")]
    pub size: Size,
    /// Its name under it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub label: bool,
    /// A name of its own ("" the kind's, or the pen's).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A pen of its own (pen buttons).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pen: Option<Pen>,
    /// A timer's minutes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub arg: String,
    #[serde(default, skip_serializing_if = "Actions::is_default")]
    pub on: Actions,
    /// A Fach's buttons.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inner: Vec<Button>,
    /// An Ablauf's steps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

impl Button {
    pub fn new(id: impl Into<String>, kind: &str) -> Button {
        Button { id: id.into(), kind: kind.into(), lower: false, size: Size::M, label: false, name: String::new(), pen: None, arg: String::new(), on: Actions::default(), inner: Vec::new(), steps: Vec::new(), more: Map::new() }
    }
    pub fn kind(&self) -> Option<&'static Kind> {
        kind(&self.kind)
    }
    /// What `event` does on it (its own choice when that is one of the kind's, else the default).
    pub fn action(&self, event: Event) -> &str {
        let Some(k) = self.kind() else { return "none" };
        let c = choices(k, event);
        match self.on.get(event) {
            Some(a) if c.contains(&a) => a,
            _ => c[0],
        }
    }
    /// Its name: its own, its pen's ("Füller blau"), else the kind's.
    pub fn name(&self, en: bool) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        if let Some(p) = &self.pen {
            return p.name(en);
        }
        if self.kind == "timer" {
            let m = self.minutes();
            return if en { format!("Timer {m} min") } else { format!("Timer {m} Min.") };
        }
        self.kind().map_or_else(|| self.kind.clone(), |k| k.name(en).to_string())
    }
    /// A timer's minutes (25 when not set).
    pub fn minutes(&self) -> u32 {
        self.arg.parse::<u32>().ok().filter(|m| *m > 0).unwrap_or(25)
    }
    /// A pen tool (it gives way to the text tools while typing).
    pub fn is_pens(&self) -> bool {
        self.kind().is_some_and(|k| k.pens)
    }
    /// "Ein Tipp, vier Schritte" / "One tap, four steps".
    pub fn steps_line(&self, en: bool) -> String {
        let n = self.steps.len();
        let words = ["", "einen", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht"];
        let words_en = ["", "one", "two", "three", "four", "five", "six", "seven", "eight"];
        match (n, en) {
            (0, false) => "Noch keine Schritte".into(),
            (0, true) => "No steps yet".into(),
            (1, false) => "Ein Tipp, ein Schritt".into(),
            (1, true) => "One tap, one step".into(),
            (n, false) => format!("Ein Tipp, {} Schritte", words.get(n).copied().map_or(n.to_string(), str::to_string)),
            (n, true) => format!("One tap, {} steps", words_en.get(n).copied().map_or(n.to_string(), str::to_string)),
        }
    }
}

/// An enum field read leniently: a value this version doesn't know is the default.
fn lenient<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(T::deserialize(v).unwrap_or_default())
}

// --- a bar --------------------------------------------------------------------------------------

/// Where a bar sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
    /// Floating where it was let go ([`BarDef::at`]); smaller, and it gives way to the pen.
    Float,
}

impl Place {
    pub const ALL: [Place; 5] = [Place::Top, Place::Bottom, Place::Left, Place::Right, Place::Float];
    pub fn key(self) -> &'static str {
        match self {
            Place::Top => "top",
            Place::Bottom => "bottom",
            Place::Left => "left",
            Place::Right => "right",
            Place::Float => "float",
        }
    }
    pub fn from_key(s: &str) -> Place {
        Place::ALL.into_iter().find(|p| p.key() == s).unwrap_or_default()
    }
    pub fn name(self, en: bool) -> &'static str {
        match (self, en) {
            (Place::Top, false) => "Oben",
            (Place::Top, true) => "Top",
            (Place::Bottom, false) => "Unten",
            (Place::Bottom, true) => "Bottom",
            (Place::Left, false) => "Links",
            (Place::Left, true) => "Left",
            (Place::Right, false) => "Rechts",
            (Place::Right, true) => "Right",
            (Place::Float, false) => "Frei schwebend",
            (Place::Float, true) => "Floating",
        }
    }
    /// Upright (a column of buttons).
    pub fn upright(self) -> bool {
        matches!(self, Place::Left | Place::Right)
    }
    /// The other side for left-handed people.
    pub fn mirrored(self) -> Place {
        match self {
            Place::Left => Place::Right,
            Place::Right => Place::Left,
            p => p,
        }
    }
}

/// One row or two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rows {
    /// One where it fits, else two (as n0te always did it).
    #[default]
    Auto,
    /// Always one ("Immer eine Leiste").
    One,
    /// Always two (upper and lower).
    Two,
}

impl Rows {
    pub const ALL: [Rows; 3] = [Rows::One, Rows::Two, Rows::Auto];
    pub fn key(self) -> &'static str {
        match self {
            Rows::Auto => "auto",
            Rows::One => "one",
            Rows::Two => "two",
        }
    }
    pub fn from_key(s: &str) -> Rows {
        Rows::ALL.into_iter().find(|r| r.key() == s).unwrap_or_default()
    }
    pub fn name(self, en: bool) -> &'static str {
        match (self, en) {
            (Rows::One, false) => "Eine Reihe",
            (Rows::One, true) => "One row",
            (Rows::Two, false) => "Zwei Reihen",
            (Rows::Two, true) => "Two rows",
            (Rows::Auto, false) => "Zwei, wenn nötig",
            (Rows::Auto, true) => "Two when needed",
        }
    }
}

/// A row too long for the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// As the app does it (Android slides, n0te Tablet / Laptop flow onto another row).
    #[default]
    App,
    /// Slides sideways ("schieben").
    Scroll,
    /// Flows onto another row ("umbrechen").
    Wrap,
}

impl Fit {
    pub fn key(self) -> &'static str {
        match self {
            Fit::App => "app",
            Fit::Scroll => "scroll",
            Fit::Wrap => "wrap",
        }
    }
    pub fn from_key(s: &str) -> Fit {
        match s {
            "scroll" => Fit::Scroll,
            "wrap" => Fit::Wrap,
            _ => Fit::App,
        }
    }
    /// Slides (`android`: the app is the Android one, which slides by default).
    pub fn slides(self, android: bool) -> bool {
        match self {
            Fit::App => android,
            Fit::Scroll => true,
            Fit::Wrap => false,
        }
    }
}

fn six() -> u8 {
    toolbar::MAX_COLORS
}
fn four() -> u8 {
    toolbar::MAX_WIDTHS
}
fn mid_top() -> [f32; 2] {
    [0.5, 0.2]
}

/// A bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarDef {
    pub id: String,
    pub name: String,
    pub buttons: Vec<Button>,
    /// How many of the palette's colours (1..=6) and widths (1..=4) show.
    #[serde(default = "six")]
    pub colors: u8,
    #[serde(default = "four")]
    pub widths: u8,
    #[serde(default, deserialize_with = "lenient")]
    pub place: Place,
    /// Floating: its centre as shares of the window (x, y).
    #[serde(default = "mid_top")]
    pub at: [f32; 2],
    #[serde(default, deserialize_with = "lenient")]
    pub rows: Rows,
    #[serde(default, deserialize_with = "lenient")]
    pub fit: Fit,
    /// "Eingeklappt": a small round button that opens the bar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub folded: bool,
    /// "Beim Schreiben weg": gone while the pen writes, back when it lifts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_writing: bool,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

/// One place of a row of the bar as the apps draw it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Slot<'a> {
    Button(&'a Button),
    /// The text box's formatting tools (while typing).
    TextTools,
}

impl Slot<'_> {
    /// The button's id, or [`TEXT_TOOLS`].
    pub fn id(&self) -> &str {
        match self {
            Slot::Button(b) => &b.id,
            Slot::TextTools => TEXT_TOOLS,
        }
    }
}

impl BarDef {
    /// The bar n0te comes with ("Schreiben"): the bar as it was before it could be arranged.
    pub fn writing() -> BarDef {
        BarDef::from_legacy("b1", "Schreiben", &toolbar::Bar::default())
    }

    /// An empty bar (only back).
    pub fn empty(id: &str, name: &str) -> BarDef {
        BarDef { id: id.into(), name: name.into(), buttons: vec![Button::new(BACK, BACK)], colors: six(), widths: four(), place: Place::Top, at: mid_top(), rows: Rows::Auto, fit: Fit::App, folded: false, hide_writing: false, more: Map::new() }
    }

    /// The old bar (one line, key "toolbar") as a bar of buttons: what showed in order, a divider
    /// wherever one stood between groups (in each of the two rows), hidden buttons out (they are
    /// in the drawer), the colours, widths, one row and sliding as set.
    pub fn from_legacy(id: &str, name: &str, old: &toolbar::Bar) -> BarDef {
        let mut buttons: Vec<Button> = Vec::new();
        // A divider before a button whose group differs from the one before it, in the row of the
        // button after it: then one row and the two rows both look as they did.
        let mut last: Option<Group> = None;
        let mut dividers = 0;
        for it in old.items.iter().filter(|it| old.shown(it.id)) {
            let Some(g) = toolbar::group(it.id) else { continue };
            if last.is_some_and(|l| l != g) {
                dividers += 1;
                let mut d = Button::new(format!("divider-{dividers}"), "divider");
                d.lower = it.lower;
                buttons.push(d);
            }
            last = Some(g);
            let mut b = Button::new(it.id, it.id);
            b.lower = it.lower;
            buttons.push(b);
        }
        let rows = if old.one_row { Rows::One } else { Rows::Auto };
        let fit = match old.scroll {
            Some(true) => Fit::Scroll,
            // "Immer eine Leiste" slid whatever this said (its switch was hidden then).
            Some(false) if old.one_row => Fit::App,
            Some(false) => Fit::Wrap,
            None => Fit::App,
        };
        BarDef { id: id.into(), name: name.into(), buttons, colors: old.colors, widths: old.widths, place: Place::Top, at: mid_top(), rows, fit, folded: false, hide_writing: false, more: Map::new() }
    }

    /// The bar as the old line (for older n0te versions): the old buttons it holds in its order,
    /// the old buttons it doesn't hold hidden behind them.
    pub fn legacy(&self) -> toolbar::Bar {
        let mut items: Vec<toolbar::Item> = Vec::new();
        for b in &self.buttons {
            if let Some(id) = toolbar::ITEMS.iter().map(|(i, _)| *i).find(|i| *i == b.kind && !items.iter().any(|it| it.id == *i)) {
                items.push(toolbar::Item { id, shown: true, lower: b.lower });
            }
        }
        for (id, g) in toolbar::ITEMS {
            if !items.iter().any(|it| it.id == id) {
                items.push(toolbar::Item { id, shown: false, lower: matches!(g, Group::Tools | Group::Colors | Group::Widths | Group::Favourites) });
            }
        }
        let scroll = match self.fit {
            Fit::App => None,
            Fit::Scroll => Some(true),
            Fit::Wrap => Some(false),
        };
        // (Present was switched off in arranged bars by 0.53: here it is as the bar holds it.)
        toolbar::Bar { items, colors: self.colors, widths: self.widths, one_row: self.rows == Rows::One, scroll }.normalized()
    }

    pub fn button(&self, id: &str) -> Option<&Button> {
        self.buttons.iter().find(|b| b.id == id)
    }
    fn button_mut(&mut self, id: &str) -> Option<&mut Button> {
        self.buttons.iter_mut().find(|b| b.id == id)
    }
    /// Holds a button of kind `kind` (for tiles: with no pen of its own).
    pub fn holds(&self, kind: &str) -> bool {
        self.buttons.iter().any(|b| b.kind == kind && b.pen.is_none())
    }

    /// A new id for a button of kind `kind` ("pen", else "pen-2", "pen-3" …); not one in use here
    /// nor in any Fach.
    pub fn new_id(&self, kind: &str) -> String {
        let used = |id: &str| self.buttons.iter().any(|b| b.id == id || b.inner.iter().any(|i| i.id == id));
        if !used(kind) {
            return kind.to_string();
        }
        (2..).map(|n| format!("{kind}-{n}")).find(|id| !used(id)).unwrap_or_default()
    }

    /// What the bar shows, row by row. `has(button)`: the app has it (and it belongs in the bar
    /// now); `two`: split into the upper and the lower row (rows left empty are left out);
    /// `texting`: the text tools take the first pen tool's place and the other pen tools go.
    /// Dividers left at an end or beside another divider go.
    pub fn rows(&self, has: impl Fn(&Button) -> bool, two: bool, texting: bool) -> Vec<Vec<Slot<'_>>> {
        let first_pens = self.buttons.iter().position(|b| b.is_pens());
        let mut placed: Vec<(Slot<'_>, bool)> = Vec::new();
        for (k, b) in self.buttons.iter().enumerate() {
            if b.kind().is_none() {
                continue;
            }
            if texting && b.is_pens() {
                if Some(k) == first_pens {
                    placed.push((Slot::TextTools, b.lower));
                }
                continue;
            }
            if has(b) {
                placed.push((Slot::Button(b), b.lower));
            }
        }
        // Typing with no pen tool in the bar: the text tools still come (the box must be
        // finished somehow), after back.
        if texting && first_pens.is_none() {
            let at = placed.iter().position(|(s, _)| matches!(s, Slot::Button(b) if b.kind == BACK)).map_or(0, |p| p + 1);
            placed.insert(at, (Slot::TextTools, false));
        }
        let rows: Vec<Vec<Slot<'_>>> = if two { vec![placed.iter().filter(|p| !p.1).map(|p| p.0).collect(), placed.iter().filter(|p| p.1).map(|p| p.0).collect()] } else { vec![placed.iter().map(|p| p.0).collect()] };
        rows.into_iter().map(tidy).filter(|r| !r.is_empty()).collect()
    }

    /// The index in [`BarDef::buttons`] to put a button before when it lands in gap `k` of `row`
    /// (the ids of a row as the app shows it, from [`BarDef::rows`]; `skip`: a button being moved,
    /// not counted as a place to land before).
    fn index_for(&self, row: &[&str], k: usize, skip: Option<&str>) -> usize {
        let pos = |id: &str| self.buttons.iter().position(|b| b.id == id);
        let after = row.iter().take(k).rev().find(|id| Some(**id) != skip).and_then(|id| pos(id));
        let before = row.iter().skip(k).find(|id| Some(**id) != skip).and_then(|id| pos(id));
        match (before, after) {
            (Some(b), _) => b,
            (None, Some(a)) => a + 1,
            (None, None) => self.buttons.len(),
        }
    }

    /// The row a button landing in gap `k` of `row` goes in: `lower` when the bar shows two rows,
    /// else its neighbour's.
    fn lower_for(&self, row: &[&str], k: usize, lower: Option<bool>, skip: Option<&str>) -> bool {
        lower.unwrap_or_else(|| {
            let near = row.iter().take(k).rev().chain(row.iter().skip(k)).find(|id| Some(**id) != skip);
            near.and_then(|id| self.button(id)).is_some_and(|b| b.lower)
        })
    }

    /// Puts `button` into gap `k` of `row` (see [`BarDef::index_for`]; `lower`: the row it goes
    /// in when the bar shows two, None: as its neighbour). A kind that may stand only once and is
    /// here already moves there instead. Returns the id it has in the bar.
    pub fn insert(&mut self, row: &[&str], k: usize, lower: Option<bool>, mut button: Button) -> String {
        let single = button.kind().is_some_and(|kd| !kd.many) || (button.kind == "pen" && button.pen.is_none());
        if single && let Some(there) = self.buttons.iter().find(|b| b.kind == button.kind && b.pen.is_none()).map(|b| b.id.clone()) {
            self.move_to(&there, row, k, lower);
            return there;
        }
        if button.id.is_empty() || self.buttons.iter().any(|b| b.id == button.id) {
            button.id = self.new_id(&button.kind);
        }
        for i in &mut button.inner {
            i.id = format!("{}-{}", button.id, i.kind);
        }
        button.lower = self.lower_for(row, k, lower, None);
        let at = self.index_for(row, k, None);
        let id = button.id.clone();
        self.buttons.insert(at.min(self.buttons.len()), button);
        id
    }

    /// Moves button `id` into gap `k` of `row` (the row as the person sees it, the button still in
    /// it when it is that row).
    pub fn move_to(&mut self, id: &str, row: &[&str], k: usize, lower: Option<bool>) {
        let Some(from) = self.buttons.iter().position(|b| b.id == id) else { return };
        let low = self.lower_for(row, k, lower, Some(id));
        let at = self.index_for(row, k, Some(id));
        let mut b = self.buttons.remove(from);
        b.lower = low;
        let at = if at > from { at - 1 } else { at };
        self.buttons.insert(at.min(self.buttons.len()), b);
    }

    /// Whether something in the bar (or in a Fach) other than button `but` leads to the settings.
    fn leads_to_settings(&self, but: &str) -> bool {
        let leads = |b: &Button| matches!(b.kind.as_str(), SETTINGS | OUTLINE);
        self.buttons.iter().filter(|b| b.id != but).any(|b| leads(b) || b.inner.iter().any(leads))
    }

    /// Puts ⚙ in at `at` (in the row of `lower`) when nothing leads to the settings.
    fn keep_settings(&mut self, at: usize, lower: bool) {
        if !self.leads_to_settings("") {
            let mut b = Button::new(self.new_id(SETTINGS), SETTINGS);
            b.lower = lower;
            self.buttons.insert(at.min(self.buttons.len()), b);
        }
    }

    /// Whether button `id` can't be taken out: back, and ⚙ while the outline isn't in the bar.
    pub fn stays(&self, id: &str) -> bool {
        self.button(id).is_some_and(|b| b.kind == BACK || (b.kind == SETTINGS && !self.leads_to_settings(id)))
    }

    /// Takes button `id` out (see [`BarDef::stays`]; ⚙ takes the place of an outline that was the
    /// only way to the settings). Returns whether it went.
    pub fn remove(&mut self, id: &str) -> bool {
        if self.stays(id) {
            return false;
        }
        let Some(at) = self.buttons.iter().position(|b| b.id == id) else { return false };
        let gone = self.buttons.remove(at);
        self.keep_settings(at, gone.lower);
        true
    }

    /// A second button like `id` right after it ("Verdoppeln"; a pen becomes a pen of its own).
    /// Returns the new one's id.
    pub fn duplicate(&mut self, id: &str) -> Option<String> {
        let at = self.buttons.iter().position(|b| b.id == id)?;
        let mut copy = self.buttons[at].clone();
        let k = copy.kind()?;
        if !k.many {
            return None;
        }
        copy.id = self.new_id(&copy.kind);
        for i in &mut copy.inner {
            i.id = format!("{}-{}", copy.id, i.id);
        }
        let new = copy.id.clone();
        self.buttons.insert(at + 1, copy);
        Some(new)
    }

    /// Sets what `event` does on button `id` (the default is kept as None).
    pub fn set_action(&mut self, id: &str, event: Event, action: &str) {
        let Some(b) = self.button_mut(id) else { return };
        let Some(k) = b.kind() else { return };
        if !choices(k, event).contains(&action) {
            return;
        }
        *b.on.slot(event) = (action != default_action(k, event)).then(|| action.to_string());
    }

    /// Changes button `id` with `f`.
    pub fn edit(&mut self, id: &str, f: impl FnOnce(&mut Button)) {
        if let Some(b) = self.button_mut(id) {
            f(b);
        }
    }

    /// Puts a button into Fach `fach` (not another Fach; one of a kind once; at most
    /// [`MAX_INNER`]).
    pub fn add_inner(&mut self, fach: &str, mut button: Button) -> bool {
        if button.kind == "fach" || button.kind().is_none() {
            return false;
        }
        let new_id = self.new_id(&format!("{fach}-{}", button.kind));
        let Some(f) = self.button_mut(fach).filter(|b| b.kind == "fach") else { return false };
        if f.inner.len() >= MAX_INNER || f.inner.iter().any(|i| i.kind == button.kind && i.pen == button.pen && !button.kind().is_some_and(|k| k.many)) {
            return false;
        }
        button.id = new_id;
        button.lower = false;
        f.inner.push(button);
        true
    }

    /// Takes button `inner` out of Fach `fach`.
    pub fn remove_inner(&mut self, fach: &str, inner: &str) {
        if let Some(f) = self.button_mut(fach) {
            f.inner.retain(|i| i.id != inner);
        }
        let at = self.buttons.iter().position(|b| b.id == fach).map_or(self.buttons.len(), |p| p + 1);
        let lower = self.button(fach).is_some_and(|b| b.lower);
        self.keep_settings(at, lower);
    }

    /// Adds a step to Ablauf `flow` (at most [`MAX_STEPS`]).
    pub fn add_step(&mut self, flow: &str, step: Step) -> bool {
        match self.button_mut(flow).filter(|b| b.kind == "flow") {
            Some(f) if f.steps.len() < MAX_STEPS => {
                f.steps.push(step);
                true
            }
            _ => false,
        }
    }

    /// Takes step `k` out of Ablauf `flow`, or moves it to `to`.
    pub fn remove_step(&mut self, flow: &str, k: usize) {
        if let Some(f) = self.button_mut(flow)
            && k < f.steps.len()
        {
            f.steps.remove(k);
        }
    }
    pub fn move_step(&mut self, flow: &str, k: usize, to: usize) {
        if let Some(f) = self.button_mut(flow)
            && k < f.steps.len()
        {
            let s = f.steps.remove(k);
            f.steps.insert(to.min(f.steps.len()), s);
        }
    }

    /// Back where n0te starts: the buttons of the bar it comes with (place, rows and name kept).
    pub fn reset(&mut self) {
        let fresh = BarDef::writing();
        self.buttons = fresh.buttons;
        self.colors = fresh.colors;
        self.widths = fresh.widths;
        self.fit = Fit::App;
    }
}

/// A row without dividers at its ends or beside each other.
fn tidy(row: Vec<Slot<'_>>) -> Vec<Slot<'_>> {
    let is_div = |s: &Slot<'_>| matches!(s, Slot::Button(b) if b.kind == "divider");
    let mut out: Vec<Slot<'_>> = Vec::with_capacity(row.len());
    for s in row {
        if is_div(&s) && out.last().is_none_or(is_div) {
            continue;
        }
        out.push(s);
    }
    while out.last().is_some_and(is_div) {
        out.pop();
    }
    out
}

// --- rules and gestures -------------------------------------------------------------------------

/// "Wann welche Leiste": when `when` holds, bar `bar` (smaller when `small`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// "folder" (in [`Rule::folder`] or below it), "presenting" (slides), "split" (the screen
    /// divided), "typing" (a text box typed in).
    pub when: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    /// A bar's id ([`TEXT_RULE`] for typing: the text tools in the bar in use).
    pub bar: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub small: bool,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

/// The situations a rule can name, with their names ("Im Ordner …" takes the folder's name).
pub const WHENS: &[(&str, &str, &str)] = &[("folder", "Im Ordner", "In folder"), ("presenting", "Beim Präsentieren", "While presenting"), ("split", "Im geteilten Bildschirm", "In split screen"), ("typing", "Beim Tippen", "While typing")];

impl Rule {
    pub fn new(when: &str, bar: &str) -> Rule {
        Rule { when: when.into(), folder: String::new(), bar: bar.into(), small: false, more: Map::new() }
    }
    /// "Im Ordner Mathe", "Beim Präsentieren" …
    pub fn name(&self, en: bool) -> String {
        match self.when.as_str() {
            "folder" => {
                let leaf = self.folder.rsplit('/').next().unwrap_or("");
                if en { format!("In folder {leaf}") } else { format!("Im Ordner {leaf}") }
            }
            w => WHENS.iter().find(|x| x.0 == w).map_or(w.to_string(), |x| (if en { x.2 } else { x.1 }).to_string()),
        }
    }
    /// The icon in front of its row.
    pub fn glyph(&self) -> Glyph {
        match self.when.as_str() {
            "folder" => Glyph::Folder,
            "presenting" => Glyph::Play,
            "split" => Glyph::Split,
            "typing" => Glyph::Text,
            _ => Glyph::Toolbar,
        }
    }
    /// "Rechnen", "Schreiben, klein", "Textwerkzeuge".
    pub fn bar_name(&self, bars: &Bars, en: bool) -> String {
        let name = if self.bar == TEXT_RULE {
            (if en { "Text tools" } else { "Textwerkzeuge" }).to_string()
        } else {
            bars.bars.iter().find(|b| b.id == self.bar).map_or_else(|| "?".to_string(), |b| b.name.clone())
        };
        match (self.small, en) {
            (true, false) => format!("{name}, klein"),
            (true, true) => format!("{name}, small"),
            _ => name,
        }
    }
}

/// What a gesture can do.
pub const GESTURE_ACTIONS: &[(&str, &str, &str)] = &[("undo", "Rückgängig", "Undo"), ("redo", "Wiederholen", "Redo"), ("last", "Letztes Werkzeug", "Last tool"), ("eraser", "Radierer", "Eraser"), ("bar", "Leiste ein/aus", "Bar on/off"), ("none", "Nichts", "Nothing")];

/// The gestures: their settings keys (they belong with the pen and the fingers, not the bars, so
/// they are settings of their own), what they do out of the box, their names. The pen's double
/// tap is the Apple Pencil's own on the iPad, two short taps on one spot elsewhere.
pub const GESTURES: &[(&str, &str, &str, &str)] = &[
    ("gesture_two", "undo", "Mit zwei Fingern tippen", "Tap with two fingers"),
    ("gesture_three", "redo", "Mit drei Fingern tippen", "Tap with three fingers"),
    ("gesture_pen", "last", "Mit dem Stift doppelt tippen", "Double tap with the pen"),
];
/// "Für Linkshänder spiegeln": the bar's buttons the other way round, left and right swapped.
pub const LEFT_KEY: &str = "left_handed";

/// What gesture `key` does, its stored value `value` read (unset or unknown: its default).
pub fn gesture(key: &str, value: Option<&str>) -> &'static str {
    let default = GESTURES.iter().find(|g| g.0 == key).map_or("none", |g| g.1);
    match value.and_then(|v| GESTURE_ACTIONS.iter().find(|a| a.0 == v)) {
        Some(a) => a.0,
        None => default,
    }
}

/// A gesture action's name.
pub fn gesture_action_name(action: &str, en: bool) -> &'static str {
    GESTURE_ACTIONS.iter().find(|x| x.0 == action).map_or("", |x| if en { x.2 } else { x.1 })
}

// --- all bars ------------------------------------------------------------------------------------

/// Everything the bar editor keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bars {
    #[serde(default = "version")]
    pub version: u32,
    pub bars: Vec<BarDef>,
    /// The bar chosen by hand (an id; the first when it names none).
    #[serde(default)]
    pub active: String,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

fn version() -> u32 {
    VERSION
}

impl Default for Bars {
    fn default() -> Self {
        Bars::from_legacy(&toolbar::Bar::default())
    }
}

/// Where the apps are, for the rules.
#[derive(Debug, Clone, Copy, Default)]
pub struct Situation<'a> {
    /// The open notebook's folder ("Uni/Mathe"; "" none).
    pub folder: &'a str,
    pub presenting: bool,
    pub split: bool,
    pub typing: bool,
}

/// The bar a situation shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picked {
    /// Its place in [`Bars::bars`].
    pub bar: usize,
    /// Smaller (a rule said so).
    pub small: bool,
    /// Typing: the text tools take the pens' place (else another bar does the typing).
    pub text_tools: bool,
}

/// The bars a new bar may start from ("+"): its key, German and English name.
pub const STARTS: &[(&str, &str, &str)] = &[("empty", "Leer", "Empty"), ("copy", "Kopie dieser Leiste", "Copy of this bar"), ("draw", "Zeichnen", "Drawing"), ("lecture", "Vorlesung", "Lecture")];

impl Bars {
    /// The old bar (key "toolbar") as the bars: one bar "Schreiben", nothing lost.
    pub fn from_legacy(old: &toolbar::Bar) -> Bars {
        let bar = BarDef::from_legacy("b1", "Schreiben", old);
        Bars { version: VERSION, active: bar.id.clone(), bars: vec![bar], rules: Vec::new(), more: Map::new() }
    }

    /// The stored bars (None: not readable, the caller migrates the old line instead). A bar
    /// without buttons, or without back, gets back, one with nothing that leads to the settings ⚙;
    /// ids are made unique.
    pub fn parse(json: &str) -> Option<Bars> {
        let mut b: Bars = serde_json::from_str(json).ok()?;
        if b.bars.is_empty() {
            return None;
        }
        for bar in &mut b.bars {
            bar.colors = bar.colors.clamp(1, toolbar::MAX_COLORS);
            bar.widths = bar.widths.clamp(1, toolbar::MAX_WIDTHS);
            let mut seen = std::collections::HashSet::new();
            let mut n = 1;
            for btn in &mut bar.buttons {
                while !seen.insert(btn.id.clone()) || btn.id.is_empty() {
                    n += 1;
                    btn.id = format!("{}-{n}", btn.kind);
                }
            }
            if !bar.buttons.iter().any(|x| x.kind == BACK) {
                bar.buttons.insert(0, Button::new(BACK, BACK));
            }
            let back = bar.buttons.iter().position(|x| x.kind == BACK).unwrap_or(0);
            let lower = bar.buttons[back].lower;
            bar.keep_settings(back + 1, lower);
        }
        Some(b)
    }

    /// The bars as stored.
    pub fn json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The bars from the settings: `bars` (this key) when readable, else the old line migrated.
    pub fn load(bars: Option<&str>, old: Option<&str>) -> Bars {
        bars.and_then(Bars::parse).unwrap_or_else(|| Bars::from_legacy(&old.map(toolbar::Bar::parse).unwrap_or_default()))
    }

    /// The bars as the person's other devices get them: not which one is in use (each device's own).
    pub fn shared(&self) -> String {
        Bars { active: String::new(), ..self.clone() }.json()
    }

    /// The bars chosen on another device ([`Bars::shared`]) taken over here: the bar in use stays
    /// while there still is one of its id. None: not readable, these stay.
    pub fn taken(&self, from: &str) -> Option<Bars> {
        let mut b = Bars::parse(from)?;
        b.active = b.bar(&self.active().id).unwrap_or(&b.bars[0]).id.clone();
        Some(b)
    }

    /// The bar chosen by hand.
    pub fn active_index(&self) -> usize {
        self.bars.iter().position(|b| b.id == self.active).unwrap_or(0)
    }
    pub fn active(&self) -> &BarDef {
        &self.bars[self.active_index()]
    }
    pub fn bar(&self, id: &str) -> Option<&BarDef> {
        self.bars.iter().find(|b| b.id == id)
    }
    pub fn bar_mut(&mut self, id: &str) -> Option<&mut BarDef> {
        self.bars.iter_mut().find(|b| b.id == id)
    }

    /// The bar the situation shows: typing, presenting, a split screen, the folder (the deepest
    /// matching rule), else the bar chosen by hand.
    pub fn pick(&self, s: &Situation<'_>) -> Picked {
        let by_hand = self.active_index();
        let found = |r: &Rule| self.bars.iter().position(|b| b.id == r.bar);
        let mut picked = Picked { bar: by_hand, small: false, text_tools: s.typing };
        let rule = |when: &str| self.rules.iter().find(|r| r.when == when);
        let folder_rule = self.rules.iter().filter(|r| r.when == "folder" && !r.folder.is_empty() && in_folder(s.folder, &r.folder)).max_by_key(|r| r.folder.len());
        let mut chosen = None;
        for (on, r) in [(s.presenting, rule("presenting")), (s.split, rule("split")), (!s.folder.is_empty(), folder_rule)] {
            if on && let Some(r) = r.filter(|r| found(r).is_some()) {
                chosen = Some(r);
                break;
            }
        }
        if let Some(r) = chosen {
            picked.bar = found(r).unwrap_or(by_hand);
            picked.small = r.small;
        }
        if s.typing
            && let Some(r) = rule("typing").filter(|r| r.bar != TEXT_RULE)
            && let Some(i) = found(r)
        {
            picked = Picked { bar: i, small: r.small, text_tools: false };
        }
        picked
    }

    /// A new bar's id.
    pub fn new_id(&self) -> String {
        (1..).map(|n| format!("b{n}")).find(|id| !self.bars.iter().any(|b| &b.id == id)).unwrap_or_default()
    }

    /// A new bar after `after` (None: at the end) starting as `start` ([`STARTS`]); it becomes
    /// the one in use. None: there are [`MAX_BARS`] already.
    pub fn add_bar(&mut self, start: &str, after: Option<&str>, en: bool) -> Option<String> {
        if self.bars.len() >= MAX_BARS {
            return None;
        }
        let id = self.new_id();
        let from = after.and_then(|a| self.bar(a)).cloned().unwrap_or_else(|| self.active().clone());
        let named = |de: &str, en_name: &str| if en { en_name.to_string() } else { de.to_string() };
        let mut bar = match start {
            "copy" => BarDef { id: id.clone(), name: format!("{} 2", from.name), ..from.clone() },
            "draw" => preset(&id, &named("Zeichnen", "Drawing"), &[BACK, "outline", "|", "pen", "pen:BRUSH:D71921:3.2", "marker", "eraser", "select", "|", "colors", "|", "widths", "|", "undo", "redo", "|", "instrument", "add"]),
            "lecture" => preset(&id, &named("Vorlesung", "Lecture"), &[BACK, "outline", "title", "|", "pen", "marker", "laser", "|", "colors", "|", "undo", "|", "page", "mark", "timer", "present"]),
            _ => BarDef::empty(&id, &named("Neue Leiste", "New bar")),
        };
        bar.name = self.unique_name(&bar.name);
        bar.keep_settings(1, false);
        let at = after.and_then(|a| self.bars.iter().position(|b| b.id == a)).map_or(self.bars.len(), |p| p + 1);
        self.bars.insert(at, bar);
        self.active = id.clone();
        Some(id)
    }

    fn unique_name(&self, name: &str) -> String {
        if !self.bars.iter().any(|b| b.name == name) {
            return name.to_string();
        }
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
        (2..).map(|n| format!("{base} {n}")).find(|n| !self.bars.iter().any(|b| &b.name == n)).unwrap_or_default()
    }

    /// Removes bar `id` (never the last one); rules naming it go with it.
    pub fn remove_bar(&mut self, id: &str) -> bool {
        if self.bars.len() < 2 || self.bar(id).is_none() {
            return false;
        }
        self.bars.retain(|b| b.id != id);
        self.rules.retain(|r| r.bar != id);
        if self.active == id {
            self.active = self.bars[0].id.clone();
        }
        for bar in &mut self.bars {
            for b in &mut bar.buttons {
                b.steps.retain(|s| !(s.kind == "bar" && s.arg == id));
            }
        }
        true
    }

    /// A bar as a small file to share ("Leiste teilen").
    pub fn share(&self, id: &str) -> Option<String> {
        let bar = self.bar(id)?;
        serde_json::to_string_pretty(&serde_json::json!({ "n0te_bar": VERSION, "bar": bar })).ok()
    }

    /// A shared bar added as a new one ("Leiste laden"; it becomes the one in use). None: not a
    /// bar, or there are [`MAX_BARS`] already.
    pub fn import(&mut self, text: &str) -> Option<String> {
        if self.bars.len() >= MAX_BARS {
            return None;
        }
        let v: Value = serde_json::from_str(text.trim()).ok()?;
        let bar = v.get("bar").cloned().unwrap_or(v);
        let mut bar: BarDef = serde_json::from_value(bar).ok()?;
        bar.id = self.new_id();
        bar.name = self.unique_name(if bar.name.trim().is_empty() { "Leiste" } else { bar.name.trim() });
        // (Read like a stored one: back, unique ids, colours in range.)
        let tmp = Bars { bars: vec![bar], ..Bars::default() };
        let mut bar = Bars::parse(&tmp.json())?.bars.remove(0);
        // A bar step naming a bar of the sharer's means nothing here.
        for b in &mut bar.buttons {
            b.steps.retain(|s| s.kind != "bar");
        }
        let id = bar.id.clone();
        self.bars.push(bar);
        self.active = id.clone();
        Some(id)
    }
}

/// Whether `folder` is `rule` or below it ("Uni/Mathe/Analysis" is in "Uni/Mathe"; a rule of a
/// bare name matches that folder anywhere).
fn in_folder(folder: &str, rule: &str) -> bool {
    let f = folder.trim_matches('/');
    let r = rule.trim_matches('/');
    if r.is_empty() {
        return false;
    }
    f == r || f.starts_with(&format!("{r}/")) || (!r.contains('/') && f.split('/').any(|part| part == r))
}

/// A bar made of `ids` ("|" a divider; "pen:KIND:RRGGBB:width" a pen of its own).
fn preset(id: &str, name: &str, ids: &[&str]) -> BarDef {
    let mut bar = BarDef::empty(id, name);
    bar.buttons.clear();
    for (n, i) in ids.iter().enumerate() {
        let b = if *i == "|" {
            Button::new(format!("divider-{n}"), "divider")
        } else if let Some(p) = i.strip_prefix("pen:") {
            let f: Vec<&str> = p.split(':').collect();
            let mut b = Button::new(format!("pen-{n}"), "pen");
            b.pen = Some(Pen { kind: f[0].into(), color: u32::from_str_radix(f.get(1).unwrap_or(&"111111"), 16).unwrap_or(0x111111), width: f.get(2).and_then(|w| w.parse().ok()).unwrap_or(2.0), dash: 0 });
            b
        } else {
            let mut b = Button::new(*i, i);
            if *i == "timer" {
                b.arg = "90".into();
            }
            b
        };
        bar.buttons.push(b);
    }
    bar
}

// --- geometry -------------------------------------------------------------------------------------

/// Where a bar dragged by its grip lands when let go at (`x`, `y`) in a `w` × `h` window: the
/// nearest edge when within `edge` of it, else floating there (its centre as shares).
pub fn dock_at(w: f32, h: f32, x: f32, y: f32, edge: f32) -> (Place, [f32; 2]) {
    let d = [(y, Place::Top), (h - y, Place::Bottom), (x, Place::Left), (w - x, Place::Right)];
    let (dist, place) = d.into_iter().fold((f32::MAX, Place::Top), |a, b| if b.0 < a.0 { b } else { a });
    if dist <= edge {
        (place, mid_top())
    } else {
        (Place::Float, [(x / w.max(1.0)).clamp(0.0, 1.0), (y / h.max(1.0)).clamp(0.0, 1.0)])
    }
}

/// A floating bar's top left: centred on `at` (shares of the `w` × `h` window), kept `margin`
/// inside it.
pub fn float_origin(w: f32, h: f32, at: [f32; 2], bw: f32, bh: f32, margin: f32) -> (f32, f32) {
    let x = (at[0] * w - bw / 2.0).clamp(margin, (w - bw - margin).max(margin));
    let y = (at[1] * h - bh / 2.0).clamp(margin, (h - bh - margin).max(margin));
    (x, y)
}

/// The gap a button dragged to `pos` (along the bar) goes into: `mids` are the middles of the
/// row's places in order.
pub fn gap_at(mids: &[f32], pos: f32) -> usize {
    mids.iter().take_while(|m| **m < pos).count()
}

/// A floating bar (`x`, `y`, `bw`, `bh`) giving way to the pen at (`px`, `py`): how far it moves
/// up or down (0 when the pen is more than `near` away), staying in the `h` high window.
pub fn dodge(x: f32, y: f32, bw: f32, bh: f32, px: f32, py: f32, near: f32, h: f32) -> f32 {
    let inside = px > x - near && px < x + bw + near && py > y - near && py < y + bh + near;
    if !inside {
        return 0.0;
    }
    // Away from the pen, to the side with room.
    let up = py - near - bh - y;
    let down = py + near - y;
    let fits_up = y + up >= 0.0;
    let fits_down = y + down + bh <= h;
    match (py > y + bh / 2.0, fits_up, fits_down) {
        (true, true, _) | (false, true, false) => up,
        _ if fits_down => down,
        _ => up.max(-y),
    }
}

// --- touches ---------------------------------------------------------------------------------------

/// Two or three fingers tapped at once (and nothing else: short, still).
#[derive(Debug, Clone, Default)]
pub struct FingerTaps {
    down: Vec<(u64, f32, f32)>,
    start: u64,
    most: usize,
    spoilt: bool,
}

/// A tap with fingers lasts at most this long (ms) and moves at most `slop`.
pub const TAP_MS: u64 = 280;

impl FingerTaps {
    /// Finger `id` touched at (`x`, `y`) at `t` ms.
    pub fn down(&mut self, id: u64, x: f32, y: f32, t: u64) {
        if self.down.is_empty() {
            self.start = t;
            self.most = 0;
            self.spoilt = false;
        }
        self.down.retain(|d| d.0 != id);
        self.down.push((id, x, y));
        self.most = self.most.max(self.down.len());
        // A finger coming late is a pinch beginning, not a tap.
        if t.saturating_sub(self.start) > 120 {
            self.spoilt = true;
        }
    }
    /// Finger `id` is at (`x`, `y`): moved more than `slop` from where it touched, no tap.
    pub fn moved(&mut self, id: u64, x: f32, y: f32, slop: f32) {
        if let Some(d) = self.down.iter().find(|d| d.0 == id)
            && ((x - d.1).powi(2) + (y - d.2).powi(2)).sqrt() > slop
        {
            self.spoilt = true;
        }
    }
    /// Finger `id` lifted at `t`: with the last one up, how many fingers tapped (2 or 3), if
    /// they did.
    pub fn up(&mut self, id: u64, t: u64) -> Option<u8> {
        self.down.retain(|d| d.0 != id);
        if !self.down.is_empty() {
            return None;
        }
        let ok = !self.spoilt && t.saturating_sub(self.start) <= TAP_MS && (2..=3).contains(&self.most);
        self.spoilt = true;
        ok.then_some(self.most as u8)
    }
    /// The touch went to something else (cancelled).
    pub fn cancel(&mut self) {
        self.down.clear();
        self.spoilt = true;
    }
}

/// The pen tapped twice on one spot: each tap short and still, the second soon after the first.
#[derive(Debug, Clone, Default)]
pub struct PenTaps {
    last: Option<(u64, f32, f32)>,
}

impl PenTaps {
    /// Whether a tap down at `t` could be the second (a first one was just there).
    pub fn waits(&self, t: u64) -> bool {
        self.last.is_some_and(|(l, _, _)| t.saturating_sub(l) <= 350)
    }
    /// A pen touch from `down` to `up` ms at (`x`, `y`) that moved `moved` (px): whether it is the
    /// second tap of a double tap (`slop`: how far a tap may move and the two may lie apart).
    pub fn touch(&mut self, down: u64, up: u64, x: f32, y: f32, moved: f32, slop: f32) -> bool {
        let tap = up.saturating_sub(down) <= 200 && moved <= slop;
        if !tap {
            self.last = None;
            return false;
        }
        if let Some((t, lx, ly)) = self.last
            && down.saturating_sub(t) <= 350
            && ((x - lx).powi(2) + (y - ly).powi(2)).sqrt() <= slop
        {
            self.last = None;
            return true;
        }
        self.last = Some((up, x, y));
        false
    }
}

/// A timer's time left as "89:59" (minutes and seconds, as a lecture's clock counts).
pub fn timer_text(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: &Button) -> bool {
        true
    }
    fn ids<'a>(r: &'a [Slot<'a>]) -> Vec<&'a str> {
        r.iter().map(|s| s.id()).collect()
    }
    fn kinds<'a>(r: &'a [Slot<'a>]) -> Vec<&'a str> {
        r.iter()
            .map(|s| match s {
                Slot::Button(b) if b.kind == "divider" => "|",
                Slot::Button(b) => b.kind.as_str(),
                Slot::TextTools => TEXT_TOOLS,
            })
            .collect()
    }

    #[test]
    fn the_old_bar_comes_over_as_it_was() {
        let b = Bars::default();
        assert_eq!(b.bars.len(), 1);
        let bar = b.active();
        assert_eq!(bar.name, "Schreiben");
        // The same rows as the old bar drew (dividers explicit now).
        let old = toolbar::Bar::default();
        for two in [false, true] {
            let then: Vec<Vec<&str>> = old.rows(|id| id != "board", two, false);
            let rows = bar.rows(|b| b.kind != "board", two, false);
            let now: Vec<Vec<&str>> = rows.iter().map(|r| kinds(r)).collect();
            assert_eq!(now, then, "two = {two}");
        }
        // Typing: the text tools where the pens were, as before.
        let then = old.rows(|_| true, false, true);
        let rows = bar.rows(all, false, true);
        let now: Vec<Vec<&str>> = rows.iter().map(|r| kinds(r)).collect();
        assert_eq!(now, then);
        // An arranged old bar: hidden ones are out (in the drawer), the order and rows kept.
        let mut arranged = toolbar::Bar::default();
        arranged.set_shown("marker", false);
        arranged.set_lower("undo", true);
        arranged.move_item(16, 0);
        arranged.colors = 3;
        arranged.one_row = true;
        arranged.scroll = Some(false);
        let m = BarDef::from_legacy("b1", "Schreiben", &arranged);
        assert!(!m.holds("marker"));
        assert_eq!(m.buttons[0].kind, "undo");
        assert!(m.button("undo").unwrap().lower);
        // (One bar always slid, whatever was set for two.)
        assert_eq!((m.colors, m.rows, m.fit), (3, Rows::One, Fit::App));
        // …and written back as the old line it is the same bar again.
        let back = m.legacy();
        assert_eq!(back.rows(|_| true, true, false), arranged.rows(|_| true, true, false));
        assert_eq!(back.rows(|_| true, false, false), arranged.rows(|_| true, false, false));
        assert_eq!((back.colors, back.one_row, back.scroll), (3, true, None));
    }

    #[test]
    fn stored_bars_survive_and_keep_what_they_dont_know() {
        let mut b = Bars::default();
        b.add_bar("draw", None, false).unwrap();
        let id = b.active.clone();
        b.rules.push(Rule { folder: "Uni/Mathe".into(), ..Rule::new("folder", &id) });
        let bar = b.bar_mut(&id).unwrap();
        bar.place = Place::Float;
        bar.at = [0.3, 0.6];
        bar.set_action("eraser", Event::Double, "undo");
        let json = b.json();
        assert_eq!(Bars::parse(&json), Some(b.clone()));
        // A newer version's fields, kinds and values: kept, the rest read.
        let mut v: Value = serde_json::from_str(&json).unwrap();
        v["zukunft"] = Value::from(7);
        v["bars"][1]["buttons"][0]["glitzer"] = Value::from(true);
        v["bars"][1]["place"] = Value::from("diagonal");
        v["bars"][1]["buttons"].as_array_mut().unwrap().push(serde_json::json!({ "id": "zauberstab", "kind": "zauberstab" }));
        let newer = Bars::parse(&v.to_string()).unwrap();
        assert_eq!(newer.bars[1].place, Place::Top, "an unknown place: the default");
        assert_eq!(newer.more.get("zukunft"), Some(&Value::from(7)));
        let again: Value = serde_json::from_str(&newer.json()).unwrap();
        assert_eq!(again["bars"][1]["buttons"][0]["glitzer"], Value::from(true));
        assert!(again["bars"][1]["buttons"].as_array().unwrap().iter().any(|x| x["kind"] == "zauberstab"), "an unknown kind stays");
        assert!(!newer.bars[1].rows(all, false, false).iter().flatten().any(|s| s.id() == "zauberstab"), "…but isn't drawn");
        // Nonsense: None (the caller migrates the old line).
        assert_eq!(Bars::parse("[]"), None);
        assert_eq!(Bars::parse("{\"bars\": []}"), None);
        assert_eq!(Bars::load(Some("kaputt"), Some("items=undo,back;colors=2")).active().buttons[0].kind, "undo");
        assert_eq!(Bars::load(None, None), Bars::default());
        // Back comes back, doubled ids become unique, colours in range.
        let odd = Bars::parse(r#"{"bars":[{"id":"x","name":"X","colors":40,"buttons":[{"id":"a","kind":"pen"},{"id":"a","kind":"marker"}]}]}"#).unwrap();
        assert_eq!(odd.bars[0].buttons[0].kind, BACK);
        assert_ne!(odd.bars[0].buttons[1].id, odd.bars[0].buttons[2].id);
        assert_eq!(odd.bars[0].colors, 6);
    }

    #[test]
    fn buttons_go_in_move_and_come_out() {
        let mut bar = BarDef::writing();
        let has = |b: &Button| b.kind != "board";
        let row = |bar: &BarDef, two: bool, r: usize| -> Vec<String> { bar.rows(has, two, false)[r].iter().map(|s| s.id().to_string()).collect() };
        let refs = |v: &[String]| -> Vec<String> { v.to_vec() };
        // "Merken" dragged into the gap after the eraser in the lower row.
        let lower = row(&bar, true, 1);
        let k = lower.iter().position(|id| id == "eraser").unwrap() + 1;
        let ids: Vec<&str> = lower.iter().map(String::as_str).collect();
        let id = bar.insert(&ids, k, Some(true), Button::new("", "mark"));
        assert_eq!(id, "mark");
        assert_eq!(row(&bar, true, 1)[k], "mark");
        assert!(bar.button("mark").unwrap().lower);
        // In one row: the row of its neighbour.
        let one = row(&bar, false, 0);
        let k = one.iter().position(|id| id == "undo").unwrap();
        let ids: Vec<&str> = one.iter().map(String::as_str).collect();
        let t = bar.insert(&ids, k, None, Button::new("", "timer"));
        assert!(!bar.button(&t).unwrap().lower, "beside undo: the upper row");
        assert_eq!(row(&bar, false, 0)[k], t);
        // A kind that stands once moves instead of doubling.
        let upper = refs(&row(&bar, true, 0));
        let ids: Vec<&str> = upper.iter().map(String::as_str).collect();
        let again = bar.insert(&ids, 0, Some(false), Button::new("", "mark"));
        assert_eq!(again, "mark");
        assert_eq!(bar.buttons.iter().filter(|b| b.kind == "mark").count(), 1);
        assert_eq!(row(&bar, true, 0)[0], "mark");
        // Pens of their own and dividers may stand many times.
        let p1 = bar.insert(&ids, 1, Some(false), Tile { kind: "pen", pen: Some(Pen { kind: "BRUSH".into(), color: 0xD71921, width: 3.0, dash: 0 }), name: ("", ""), glyph: Glyph::Pen, own: false }.button(on::ANDROID, false));
        let p2 = bar.duplicate(&p1).unwrap();
        assert_ne!(p1, p2);
        assert_eq!(bar.button(&p2).unwrap().pen, bar.button(&p1).unwrap().pen);
        assert!(bar.duplicate("undo").is_none(), "undo once");
        // Moving within a row: to the end, and one place on (counted with it still there).
        let upper = row(&bar, true, 0);
        let ids: Vec<&str> = upper.iter().map(String::as_str).collect();
        bar.move_to("undo", &ids, ids.len(), Some(false));
        assert_eq!(row(&bar, true, 0).last().unwrap(), "undo");
        let upper = row(&bar, true, 0);
        let ids: Vec<&str> = upper.iter().map(String::as_str).collect();
        let at = ids.iter().position(|i| *i == "outline").unwrap();
        bar.move_to("outline", &ids, at + 2, Some(false));
        let now = row(&bar, true, 0);
        assert_eq!(now[at], upper[at + 1], "the next one moved up");
        assert_eq!(now[at + 1], "outline");
        // Dropped where it is: nothing changes.
        let before = bar.clone();
        let upper = row(&bar, true, 0);
        let ids: Vec<&str> = upper.iter().map(String::as_str).collect();
        let at = ids.iter().position(|i| *i == "outline").unwrap();
        bar.move_to("outline", &ids, at, Some(false));
        bar.move_to("outline", &ids, at + 1, Some(false));
        assert_eq!(bar, before);
        // Back can't be taken out; others can.
        assert!(!bar.remove(BACK));
        assert!(bar.remove("undo"));
        assert!(bar.button("undo").is_none());
        // Reset: the bar n0te comes with.
        bar.reset();
        assert_eq!(bar.buttons, BarDef::writing().buttons);
    }

    #[test]
    fn what_a_touch_does() {
        let mut bar = BarDef::writing();
        let pen = bar.button("pen").unwrap().clone();
        assert_eq!(pen.action(Event::Tap), "use");
        assert_eq!(pen.action(Event::Again), "menu", "the pen tapped again: its menu, as always");
        assert_eq!(pen.action(Event::Hold), "menu");
        assert_eq!(pen.action(Event::Double), "none");
        assert_eq!(pen.action(Event::Pull), "none");
        assert_eq!(bar.button("undo").unwrap().action(Event::Hold), "edit", "no menu: holding opens the editor");
        // As drawn: double → last tool, hold → colours, pull → thicker or thinner.
        bar.set_action("pen", Event::Double, "last");
        bar.set_action("pen", Event::Hold, "colors");
        bar.set_action("pen", Event::Pull, "width");
        bar.set_action("pen", Event::Tap, "last");
        let pen = bar.button("pen").unwrap();
        assert_eq!((pen.action(Event::Double), pen.action(Event::Hold), pen.action(Event::Pull)), ("last", "colors", "width"));
        assert_eq!(pen.action(Event::Tap), "use", "not a choice for a tap: ignored");
        // Back to the default: stored as nothing.
        bar.set_action("pen", Event::Hold, "menu");
        assert_eq!(bar.button("pen").unwrap().on.hold, None);
        // Events per kind: tools have "Nochmal tippen", actions not, dividers nothing.
        assert!(Event::of(kind("pen").unwrap()).contains(&Event::Again));
        assert!(!Event::of(kind("undo").unwrap()).contains(&Event::Again));
        assert!(Event::of(kind("divider").unwrap()).is_empty());
        assert!(Event::of(kind("colors").unwrap()).is_empty(), "each colour has its own touches");
        assert_eq!(default_action(kind("instrument").unwrap(), Event::Again), "use", "the ruler tapped again goes away");
        assert_eq!(default_action(kind("instrument").unwrap(), Event::Hold), "menu");
        assert_eq!(choices(kind("add").unwrap(), Event::Tap), ["use"]);
        assert_eq!(action_name(kind("add").unwrap(), "use", false), "Menü");
        assert_eq!(default_action(kind("share").unwrap(), Event::Hold), "edit");
        assert_eq!(action_name(kind("loupe").unwrap(), "use", false), "Ein und aus");
        assert_eq!(action_name(kind("pen").unwrap(), "menu", false), "Stift-Menü");
        assert_eq!(action_name(kind("pen").unwrap(), "use", false), "Auswählen");
        assert_eq!(action_name(kind("undo").unwrap(), "use", false), "Ausführen");
        // A stored action this version doesn't know: the default.
        let mut odd = Button::new("x", "pen");
        odd.on.hold = Some("zaubern".into());
        assert_eq!(odd.action(Event::Hold), "menu");
    }

    #[test]
    fn names_as_drawn() {
        let p = Pen { kind: "FOUNTAIN".into(), color: 0x1E5BD8, width: 1.42, dash: 0 };
        assert_eq!(p.name(false), "Füller blau");
        assert_eq!(p.name(true), "blue fountain pen");
        assert_eq!(p.mm(false), "0,5 mm");
        assert_eq!(mm(5.1, true), "1.8 mm");
        for (c, n) in [(0x111111, "schwarz"), (0xD71921, "rot"), (0x138A47, "grün"), (0xE08A00, "orange"), (0x7B3FD0, "violett"), (0xFFE600, "gelb"), (0x8B5A2B, "braun"), (0x8A8A92, "grau"), (0xE0408A, "pink"), (0x0AA4B8, "türkis")] {
            assert_eq!(color_name(c, false), n, "{c:06X}");
        }
        let b = Bars::default();
        let mut flow = Button::new("flow", "flow");
        flow.name = "Neue Vorlesung".into();
        flow.steps = vec![Step::new("page", "cornell"), Step::new("date", ""), Step { pen: Some(p.clone()), ..Step::new("pen", "") }, Step::new("timer", "90")];
        let names: Vec<String> = flow.steps.iter().map(|s| s.name(&b, false)).collect();
        assert_eq!(names, ["Neue Seite, Cornell", "Datum als Überschrift", "Füller blau", "Timer 90 Minuten"]);
        assert_eq!(flow.steps_line(false), "Ein Tipp, vier Schritte");
        assert_eq!(flow.name(false), "Neue Vorlesung");
        let mut pen = Button::new("p", "pen");
        assert_eq!(pen.name(false), "Stift");
        pen.pen = Some(p);
        assert_eq!(pen.name(false), "Füller blau");
        assert_eq!(timer_text(90 * 60 - 1), "89:59");
        assert_eq!(timer_text(3 * 3600 + 5), "180:05");
    }

    #[test]
    fn the_drawer_as_drawn() {
        let android = tiles(None, "", on::ANDROID);
        let names: Vec<&str> = android.iter().map(|t| t.name.0).collect();
        for n in ["Füller", "Pinsel", "Marker", "Eigener Stift", "Radierer", "Auswahl", "Abdeckband", "Schreiblupe", "Bild", "PDF", "Formel", "Graph", "Browser", "Neue Seite", "Merken", "Freunde", "Timer", "Präsentieren", "Daneben", "Design", "Laser", "Wiederholen", "Trennlinie", "Abstand"] {
            assert!(names.contains(&n), "{n}");
        }
        assert_eq!(names[..DRAWN.len()], DRAWN, "in the order drawn");
        assert!(!names.contains(&"Board"), "Android opens boards with a chip");
        assert!(!names.contains(&"Fach") && !names.contains(&"Ablauf"), "they have their own place");
        // n0te Laptop writes no ink: no pens.
        let laptop = tiles(None, "", on::LAPTOP);
        assert!(!laptop.iter().any(|t| t.kind == "pen" || t.kind == "eraser"));
        assert!(laptop.iter().any(|t| t.kind == "board"));
        // Tabs and search.
        assert!(tiles(Some(Tab::Pens), "", on::TABLET).iter().all(|t| kind(t.kind).unwrap().tab == Some(Tab::Pens)));
        let found = tiles(None, "merk", on::ANDROID);
        assert_eq!(found.iter().map(|t| t.kind).collect::<Vec<_>>(), ["mark"]);
        assert!(tiles(None, "bookmark", on::ANDROID).iter().any(|t| t.kind == "mark"));
        // The old items all are kinds, under their ids.
        for (id, _) in toolbar::ITEMS {
            assert!(kind(id).is_some(), "{id}");
        }
    }

    #[test]
    fn fach_and_ablauf() {
        let mut bar = BarDef::writing();
        let made = bar.insert(&[BACK], 1, None, fresh("fach", None, on::ANDROID, false));
        let f = bar.button(&made).unwrap();
        assert_eq!((f.name(false).as_str(), f.inner.len()), ("Messen", 4));
        assert_eq!(f.inner[0].id, "fach-ruler");
        assert_eq!(fresh("flow", None, on::ANDROID, false).steps_line(false), "Ein Tipp, vier Schritte");
        assert!(fresh("fach", None, on::LAPTOP, false).inner.iter().all(|i| i.kind().unwrap().exists_on(on::LAPTOP)));
        bar.remove(&made);
        let id = bar.insert(&[BACK], 1, None, Button::new("", "fach"));
        for k in ["instrument", "instrument", "loupe", "fach"] {
            bar.add_inner(&id, Button::new("", k));
        }
        let f = bar.button(&id).unwrap();
        assert_eq!(f.inner.iter().map(|i| i.kind.as_str()).collect::<Vec<_>>(), ["instrument", "loupe"], "once each, no Fach in a Fach");
        let inner = f.inner[0].id.clone();
        bar.remove_inner(&id, &inner);
        assert_eq!(bar.button(&id).unwrap().inner.len(), 1);
        let flow = bar.insert(&[BACK], 1, None, Button::new("", "flow"));
        for _ in 0..10 {
            bar.add_step(&flow, Step::new("date", ""));
        }
        assert_eq!(bar.button(&flow).unwrap().steps.len(), MAX_STEPS);
        bar.edit(&flow, |b| b.steps[0] = Step::new("timer", "90"));
        bar.move_step(&flow, 0, 99);
        assert_eq!(bar.button(&flow).unwrap().steps.last().unwrap().kind, "timer");
        bar.remove_step(&flow, 0);
        assert_eq!(bar.button(&flow).unwrap().steps.len(), MAX_STEPS - 1);
        // Doubled, a Fach keeps its buttons under new ids.
        let copy = bar.duplicate(&id).unwrap();
        let (a, b) = (bar.button(&id).unwrap(), bar.button(&copy).unwrap());
        assert_eq!(a.inner.len(), b.inner.len());
        assert_ne!(a.inner[0].id, b.inner[0].id);
    }

    #[test]
    fn rules_pick_the_bar() {
        let mut b = Bars::default();
        let write = b.active.clone();
        let math = b.add_bar("draw", None, false).unwrap();
        let lecture = b.add_bar("lecture", None, false).unwrap();
        b.active = write.clone();
        b.rules = vec![Rule { folder: "Uni/Mathe".into(), ..Rule::new("folder", &math) }, Rule::new("presenting", &lecture), Rule { small: true, ..Rule::new("split", &write) }];
        let at = |b: &Bars, s: Situation<'_>| {
            let p = b.pick(&s);
            (b.bars[p.bar].id.clone(), p.small, p.text_tools)
        };
        assert_eq!(at(&b, Situation::default()), (write.clone(), false, false));
        assert_eq!(at(&b, Situation { folder: "Uni/Mathe/Analysis", ..Default::default() }), (math.clone(), false, false));
        assert_eq!(at(&b, Situation { folder: "Uni/Physik", ..Default::default() }), (write.clone(), false, false));
        assert_eq!(at(&b, Situation { folder: "Uni/Mathe", presenting: true, ..Default::default() }), (lecture.clone(), false, false), "presenting first");
        assert_eq!(at(&b, Situation { split: true, ..Default::default() }), (write.clone(), true, false));
        // Typing: the text tools in the bar shown, unless a rule names another bar.
        assert_eq!(at(&b, Situation { folder: "Uni/Mathe", typing: true, ..Default::default() }), (math.clone(), false, true));
        b.rules.push(Rule::new("typing", &lecture));
        assert_eq!(at(&b, Situation { typing: true, ..Default::default() }), (lecture.clone(), false, false));
        // A bare folder name matches it anywhere; a rule naming a gone bar is skipped.
        assert!(in_folder("Schule/Mathe", "Mathe") && !in_folder("Mathematik", "Mathe"));
        assert!(b.remove_bar(&math));
        assert!(b.rules.iter().all(|r| r.bar != math));
        assert_eq!(at(&b, Situation { folder: "Uni/Mathe", ..Default::default() }), (write.clone(), false, false));
        // Never the last bar.
        let mut one = Bars::default();
        let only = one.active.clone();
        assert!(!one.remove_bar(&only));
        // Names as drawn.
        let r = Rule { folder: "Uni/Mathe".into(), ..Rule::new("folder", &write) };
        assert_eq!(r.name(false), "Im Ordner Mathe");
        assert_eq!(Rule { small: true, ..Rule::new("split", &write) }.bar_name(&b, false), "Schreiben, klein");
        assert_eq!(Rule::new("typing", TEXT_RULE).bar_name(&b, false), "Textwerkzeuge");
    }

    #[test]
    fn bars_come_and_go_and_travel() {
        let mut b = Bars::default();
        for _ in 0..20 {
            b.add_bar("copy", None, false);
        }
        assert_eq!(b.bars.len(), MAX_BARS);
        let names: std::collections::HashSet<&str> = b.bars.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names.len(), MAX_BARS, "every name its own");
        let mut b = Bars::default();
        let draw = b.add_bar("draw", None, false).unwrap();
        assert_eq!(b.active, draw);
        assert_eq!(b.active().name, "Zeichnen");
        assert!(b.active().buttons.iter().any(|x| x.pen.as_ref().is_some_and(|p| p.kind == "BRUSH")));
        // Shared and loaded on another device: a new bar with the same buttons.
        let file = b.share(&draw).unwrap();
        let mut other = Bars::default();
        let got = other.import(&file).unwrap();
        assert_eq!(other.bar(&got).unwrap().buttons, b.bar(&draw).unwrap().buttons);
        assert_eq!(other.active, got);
        assert!(other.import("kein json").is_none());
        // Loaded twice: its own name.
        let again = other.import(&file).unwrap();
        assert_ne!(other.bar(&got).unwrap().name, other.bar(&again).unwrap().name);
    }

    #[test]
    fn rows_tidy_their_dividers() {
        let mut bar = BarDef::writing();
        // Every pen tool out: no two dividers meet, none at an end.
        bar.buttons.retain(|b| !b.is_pens());
        let r = bar.rows(all, false, false);
        let k = kinds(&r[0]);
        assert!(!k.windows(2).any(|w| w == ["|", "|"]));
        assert_ne!(k.first(), Some(&"|"));
        assert_ne!(k.last(), Some(&"|"));
        // Typing without pen tools: the text tools after back.
        let t = bar.rows(all, false, true);
        assert_eq!(&ids(&t[0])[..2], &[BACK, TEXT_TOOLS]);
        // A two-row bar with nothing below: one row.
        for b in &mut bar.buttons {
            b.lower = false;
        }
        assert_eq!(bar.rows(all, true, false).len(), 1);
    }

    #[test]
    fn dock_float_gap_dodge() {
        let (w, h) = (1280.0, 800.0);
        assert_eq!(dock_at(w, h, 640.0, 20.0, 96.0).0, Place::Top);
        assert_eq!(dock_at(w, h, 640.0, 790.0, 96.0).0, Place::Bottom);
        assert_eq!(dock_at(w, h, 30.0, 400.0, 96.0).0, Place::Left);
        assert_eq!(dock_at(w, h, 1250.0, 300.0, 96.0).0, Place::Right);
        let (p, at) = dock_at(w, h, 320.0, 400.0, 96.0);
        assert_eq!((p, at), (Place::Float, [0.25, 0.5]));
        // Kept inside the window.
        assert_eq!(float_origin(w, h, [0.0, 0.0], 300.0, 50.0, 8.0), (8.0, 8.0));
        assert_eq!(float_origin(w, h, [1.0, 1.0], 300.0, 50.0, 8.0), (w - 308.0, h - 58.0));
        assert_eq!(float_origin(w, h, [0.5, 0.5], 300.0, 50.0, 8.0), (490.0, 375.0));
        // Gaps.
        let mids = [20.0, 60.0, 100.0];
        assert_eq!(gap_at(&mids, 5.0), 0);
        assert_eq!(gap_at(&mids, 70.0), 2);
        assert_eq!(gap_at(&mids, 500.0), 3);
        // The pen near the floating bar: it moves away and stays in the window.
        assert_eq!(dodge(100.0, 300.0, 300.0, 50.0, 900.0, 900.0, 24.0, h), 0.0);
        let dy = dodge(100.0, 300.0, 300.0, 50.0, 200.0, 340.0, 24.0, h);
        assert!(dy != 0.0);
        let (y0, y1) = (300.0 + dy, 350.0 + dy);
        assert!(!(340.0 > y0 - 24.0 && 340.0 < y1 + 24.0), "out of the pen's way: {dy}");
        let top = dodge(100.0, 5.0, 300.0, 50.0, 200.0, 20.0, 24.0, h);
        assert!(top > 0.0, "no room above: down");
    }

    #[test]
    fn taps_with_fingers_and_the_pen() {
        let mut f = FingerTaps::default();
        f.down(1, 10.0, 10.0, 0);
        f.down(2, 80.0, 10.0, 30);
        assert_eq!(f.up(1, 120), None);
        assert_eq!(f.up(2, 150), Some(2));
        // Three.
        for id in 1..=3 {
            f.down(id, id as f32 * 30.0, 0.0, 1000 + id * 10);
        }
        for id in 1..=3 {
            let r = f.up(id, 1200);
            assert_eq!(r, if id == 3 { Some(3) } else { None });
        }
        // A pinch (moved), too long, one finger, a late finger: no tap.
        f.down(1, 0.0, 0.0, 2000);
        f.down(2, 50.0, 0.0, 2010);
        f.moved(2, 90.0, 0.0, 12.0);
        f.up(1, 2100);
        assert_eq!(f.up(2, 2110), None);
        f.down(1, 0.0, 0.0, 3000);
        f.down(2, 50.0, 0.0, 3010);
        f.up(1, 3500);
        assert_eq!(f.up(2, 3500), None);
        f.down(1, 0.0, 0.0, 4000);
        assert_eq!(f.up(1, 4050), None);
        f.down(1, 0.0, 0.0, 5000);
        f.down(2, 50.0, 0.0, 5200);
        f.up(1, 5250);
        assert_eq!(f.up(2, 5260), None);
        // The pen: two short still taps on one spot.
        let mut p = PenTaps::default();
        assert!(!p.touch(0, 80, 100.0, 100.0, 1.0, 6.0));
        assert!(p.touch(200, 260, 102.0, 101.0, 1.0, 6.0));
        // Apart, slow or a stroke: not.
        assert!(!p.touch(1000, 1080, 100.0, 100.0, 0.0, 6.0));
        assert!(!p.touch(1200, 1260, 140.0, 100.0, 0.0, 6.0), "dots of an ü lie apart");
        assert!(!p.touch(2000, 2080, 100.0, 100.0, 0.0, 6.0));
        assert!(!p.touch(2900, 2960, 100.0, 100.0, 0.0, 6.0), "too slow");
        assert!(!p.touch(3000, 3500, 100.0, 100.0, 30.0, 6.0));
    }

    #[test]
    fn gestures_read_leniently() {
        assert_eq!(gesture("gesture_two", None), "undo");
        assert_eq!(gesture("gesture_three", Some("zaubern")), "redo");
        assert_eq!(gesture("gesture_pen", Some("none")), "none");
        assert_eq!(gesture_action_name("last", false), "Letztes Werkzeug");
    }

    #[test]
    fn mirrored_and_legacy_for_older_n0te() {
        assert_eq!(Place::Left.mirrored(), Place::Right);
        assert_eq!(Place::Top.mirrored(), Place::Top);
        // Own pens, Fächer and timers aren't in the old line; the old buttons are, in order.
        let mut b = Bars::default();
        b.add_bar("lecture", None, false);
        let line = b.active().legacy();
        let row = line.rows(|_| true, false, false);
        assert_eq!(&row[0][..3], &["back", "outline", "title"]);
        assert!(!line.shown("eraser"), "not in the lecture bar: hidden in the old line");
        assert!(line.shown("laser") && line.shown("present"));
        assert_eq!(toolbar::Bar::parse(&line.text()), line);
    }

    #[test]
    fn something_in_every_bar_leads_to_the_settings() {
        let kinds = |b: &BarDef| b.buttons.iter().map(|x| x.kind.clone()).collect::<Vec<_>>();
        // The outline there: ⚙ may go (its head carries it); then the outline out: ⚙ is back in its place.
        let mut bar = BarDef::writing();
        assert!(!bar.stays(SETTINGS) && bar.remove(SETTINGS) && !bar.holds(SETTINGS));
        let at = bar.buttons.iter().position(|b| b.kind == OUTLINE).unwrap();
        assert!(bar.remove(OUTLINE));
        assert_eq!(bar.buttons[at].kind, SETTINGS);
        assert!(bar.stays(SETTINGS) && !bar.remove(SETTINGS) && bar.holds(SETTINGS), "it stays now");
        // The outline first: ⚙ stays where it is, once.
        let mut bar = BarDef::writing();
        assert!(bar.remove(OUTLINE) && !bar.remove(SETTINGS));
        assert_eq!(kinds(&bar).iter().filter(|k| *k == SETTINGS).count(), 1);
        // The outline in a Fach leads there too; out of it, ⚙ comes.
        let fach = bar.insert(&[BACK], 1, None, Button::new("", "fach"));
        assert!(bar.add_inner(&fach, Button::new("", OUTLINE)));
        assert!(bar.remove(SETTINGS));
        let inner = bar.button(&fach).unwrap().inner[0].id.clone();
        bar.remove_inner(&fach, &inner);
        assert!(bar.holds(SETTINGS));
        // An empty bar, one stored or shared without either.
        let mut all = Bars::default();
        let id = all.add_bar("empty", None, false).unwrap();
        assert_eq!(kinds(all.bar(&id).unwrap()), [BACK, SETTINGS]);
        all.bar_mut(&id).unwrap().buttons.retain(|b| b.kind == BACK);
        let shared = all.share(&id).unwrap();
        assert_eq!(kinds(Bars::parse(&all.json()).unwrap().bar(&id).unwrap()), [BACK, SETTINGS]);
        let taken = all.import(&shared).unwrap();
        assert_eq!(kinds(all.bar(&taken).unwrap()), [BACK, SETTINGS]);
        for (start, ..) in STARTS {
            let id = all.add_bar(start, None, true).unwrap();
            assert!(all.bar(&id).unwrap().leads_to_settings(""), "{start}");
        }
    }

}
