//! Design format, part two (n0te 1.0): how the whole app looks beyond its colours. A design's
//! optional `"look"` object says how corners and lines are drawn, which typefaces speak, what
//! the app calls things, how icons, the background, the tool bar and the pen's picture look,
//! how much moves and sounds, and whether choices show as fields or as text with an arrow.
//!
//! Everything here is optional and has the value that draws n0te as it was before 1.0, so a
//! design without `"look"` looks exactly as it did. The file stays `"n0te_style": 1`: an older
//! n0te opens a 1.0 design too and says "look: unknown, ignored" (its colours still apply).
//!
//! Words a design gives the app ([`Words`]) only rename things: the settings and every
//! explanation keep the plain words, and "Lesbarkeit zuerst" ([`Look::plain`]) brings the plain
//! words and typefaces back everywhere.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// How corners are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// Round, with the design's radii.
    Round,
    /// Square, radii ignored.
    Square,
    /// Cut off at 45°, the radius is the cut.
    Cut,
    /// Drawn by hand: every corner a little different, edges slightly uneven.
    Hand,
}

/// How lines (outlines, rules) are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Solid,
    /// Two thin lines (a newspaper's frames).
    Double,
    Dashed,
    /// Slightly uneven, as with a pen.
    Hand,
}

/// Shadows under cards, menus and dialogs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shadow {
    None,
    /// A soft, blurred shadow.
    Soft,
    /// A hard shadow without blur, moved by (dx, dy) in dp/px, in a colour (0xRRGGBB).
    Hard { dx: f32, dy: f32, color: u32 },
}

/// The shapes of everything drawn around content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub corner: Corner,
    /// Width of outlines (0 none … [`MAX_BORDER`]).
    pub border: f32,
    pub line: Line,
    pub shadow: Shadow,
}

/// The thickest outline a design may ask for.
pub const MAX_BORDER: f32 = 4.0;

/// The typefaces n0te ships (all under the SIL Open Font License).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// Space Grotesk: n0te's normal face.
    Grotesk,
    /// Space Mono.
    Mono,
    /// Doto, dot matrix (headings, written in lower case).
    Dot,
    /// Noto Serif.
    Serif,
    /// Patrick Hand: handwriting.
    Hand,
    /// Playfair Display: a newspaper's serif.
    Display,
    /// UnifrakturCook: blackletter, for headings only.
    Fraktur,
    /// Silkscreen: pixels.
    Pixel,
    /// Cormorant Garamond: a fine old serif.
    Elegant,
    /// VT323: an old terminal.
    Terminal,
}

impl Font {
    pub const ALL: [Font; 10] = [Self::Grotesk, Self::Mono, Self::Dot, Self::Serif, Self::Hand, Self::Display, Self::Fraktur, Self::Pixel, Self::Elegant, Self::Terminal];

    pub fn id(self) -> &'static str {
        match self {
            Self::Grotesk => "grotesk",
            Self::Mono => "mono",
            Self::Dot => "dot",
            Self::Serif => "serif",
            Self::Hand => "hand",
            Self::Display => "display",
            Self::Fraktur => "fraktur",
            Self::Pixel => "pixel",
            Self::Elegant => "elegant",
            Self::Terminal => "terminal",
        }
    }

    /// The font file's family name (what the apps load).
    pub fn family(self) -> &'static str {
        match self {
            Self::Grotesk => "Space Grotesk",
            Self::Mono => "Space Mono",
            Self::Dot => "Doto",
            Self::Serif => "Noto Serif",
            Self::Hand => "Patrick Hand",
            Self::Display => "Playfair Display",
            Self::Fraktur => "UnifrakturCook",
            Self::Pixel => "Silkscreen",
            Self::Elegant => "Cormorant Garamond",
            Self::Terminal => "VT323",
        }
    }

    /// Fit for running text (menus, settings, dialogs). The others are for headings and labels:
    /// asked for as body text, they give way to [`Font::Grotesk`].
    pub fn reads_long(self) -> bool {
        !matches!(self, Self::Dot | Self::Fraktur | Self::Pixel)
    }

    fn from_id(id: &str) -> Option<Font> {
        Some(match norm(id).as_str() {
            "grotesk" | "space_grotesk" | "sans" | "default" => Self::Grotesk,
            "mono" | "space_mono" | "monospace" => Self::Mono,
            "dot" | "doto" | "dot_matrix" | "dotmatrix" => Self::Dot,
            "serif" | "noto_serif" => Self::Serif,
            "hand" | "handwriting" | "patrick_hand" | "script" => Self::Hand,
            "display" | "playfair" | "playfair_display" | "newspaper" => Self::Display,
            "fraktur" | "blackletter" | "gothic" | "unifraktur" => Self::Fraktur,
            "pixel" | "silkscreen" | "8bit" | "retro" => Self::Pixel,
            "elegant" | "garamond" | "cormorant" | "cormorant_garamond" => Self::Elegant,
            "terminal" | "vt323" | "crt" => Self::Terminal,
            _ => return None,
        })
    }
}

/// Upper, lower or as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Keep,
    Upper,
    Lower,
}

/// Which face speaks where, and how large.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fonts {
    /// Running text: menus, settings, dialogs.
    pub body: Font,
    /// Screen and dialog titles.
    pub heading: Font,
    /// Buttons and small labels.
    pub label: Font,
    pub heading_case: Case,
    pub label_case: Case,
    /// All text larger or smaller ([`MIN_SCALE`] … [`MAX_SCALE`]); the system's own text size
    /// applies on top.
    pub scale: f32,
}

pub const MIN_SCALE: f32 = 0.85;
pub const MAX_SCALE: f32 = 1.35;

/// What a design may call things, by key, in German and English. Only these keys exist
/// ([`WORDS`]); everything else keeps n0te's words.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Words {
    pub de: BTreeMap<String, String>,
    pub en: BTreeMap<String, String>,
}

/// The words a design may rename: key, German, English (n0te's own words).
pub const WORDS: &[(&str, &str, &str)] = &[
    ("library", "Bibliothek", "Library"),
    ("notebook", "Notizbuch", "Notebook"),
    ("new_notebook", "Neues Notizbuch", "New notebook"),
    ("new_folder", "Neuer Ordner", "New folder"),
    ("rename", "Umbenennen", "Rename"),
    ("pin", "Anheften", "Pin"),
    ("unpin", "Lösen", "Unpin"),
    ("delete", "Löschen", "Delete"),
    ("move", "Verschieben", "Move"),
    ("copy", "Kopieren", "Copy"),
    ("share", "Teilen", "Share"),
    ("saved", "Gemerkt", "Saved"),
    ("bookmark", "Merken", "Bookmark"),
    ("new_page", "Neue Seite", "New page"),
    ("rotate", "Drehen", "Rotate"),
    ("pen", "Stift", "Pen"),
    ("eraser", "Radierer", "Eraser"),
    ("select", "Auswählen", "Select"),
    ("text", "Text", "Text"),
    ("insert", "Einfügen", "Insert"),
    ("done", "Fertig", "Done"),
    ("settings", "Einstellungen", "Settings"),
    ("search", "Suchen", "Search"),
    ("friends", "Freunde", "Friends"),
];

/// The longest word a design may give.
pub const MAX_WORD: usize = 24;

/// Icons: how thick their strokes are and how they are drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Icons {
    /// Stroke width in dp/px at 24 ([`MIN_STROKE`] … [`MAX_STROKE`]).
    pub stroke: f32,
    pub style: IconStyle,
}

pub const MIN_STROKE: f32 = 1.0;
pub const MAX_STROKE: f32 = 3.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconStyle {
    /// Lines with round ends (n0te's icons).
    Line,
    /// Square ends and corners, drawn on a pixel grid.
    Pixel,
    /// Slightly uneven, as with a pen.
    Hand,
}

/// What lies behind the library, the settings and the menus' screens (the page keeps its paper).
#[derive(Debug, Clone, PartialEq)]
pub struct Backdrop {
    pub kind: BackdropKind,
    /// Colours of the pattern (0xRRGGBB); empty: drawn from the design's colours.
    pub colors: Vec<u32>,
    /// Size of the pattern's step (dp/px, [`MIN_STEP`] … [`MAX_STEP`]).
    pub step: f32,
}

pub const MIN_STEP: f32 = 4.0;
pub const MAX_STEP: f32 = 96.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropKind {
    /// The design's background colour alone.
    Plain,
    /// Ruled lines (a writing pad).
    Lines,
    /// Squares (graph paper, a pixel grid).
    Grid,
    /// A dot grid.
    Dots,
    /// A gradient through the colours, top to bottom.
    Gradient,
    /// Wood grain.
    Wood,
    /// Paper fibres.
    Paper,
    /// Soft blots of colour (watercolour).
    Blots,
    /// The lines of an old screen.
    Scanlines,
}

impl BackdropKind {
    pub const ALL: [BackdropKind; 9] = [Self::Plain, Self::Lines, Self::Grid, Self::Dots, Self::Gradient, Self::Wood, Self::Paper, Self::Blots, Self::Scanlines];

    pub fn id(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Lines => "lines",
            Self::Grid => "grid",
            Self::Dots => "dots",
            Self::Gradient => "gradient",
            Self::Wood => "wood",
            Self::Paper => "paper",
            Self::Blots => "blots",
            Self::Scanlines => "scanlines",
        }
    }

    fn from_id(id: &str) -> Option<BackdropKind> {
        Some(match norm(id).as_str() {
            "plain" | "none" | "solid" => Self::Plain,
            "lines" | "ruled" | "lined" => Self::Lines,
            "grid" | "squares" | "checked" => Self::Grid,
            "dots" | "dotted" => Self::Dots,
            "gradient" => Self::Gradient,
            "wood" => Self::Wood,
            "paper" | "fibres" | "fibers" => Self::Paper,
            "blots" | "watercolour" | "watercolor" | "blobs" => Self::Blots,
            "scanlines" | "crt" => Self::Scanlines,
            _ => return None,
        })
    }
}

/// How much moves (on top of the system's "reduce motion", which always wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Nothing slides or bounces.
    Still,
    /// Short fades.
    Calm,
    /// n0te's usual movements.
    Normal,
    /// Springy, a little overdone.
    Playful,
}

/// Little sounds for taps, toggles and "saved" (off unless the person turns them on).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sounds {
    None,
    Soft,
    Click,
    Retro,
    Paper,
}

/// The tool bar in a notebook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    pub form: BarForm,
    pub labels: BarLabels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarForm {
    /// A floating pill (n0te's bar).
    Pill,
    /// A box with straight edges.
    Box,
    /// A pencil case: the pens stand in it, the chosen one further out.
    PencilCase,
    /// A newspaper's section line: words between rules.
    Paper,
    /// Every tool a blot of paint.
    Blots,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarLabels {
    Icons,
    Words,
    Both,
}

/// The pen's picture in Einstellungen › Stift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenPicture {
    /// On a dot-matrix display.
    Dots,
    /// Drawn plainly.
    Plain,
    /// A wooden pencil.
    Pencil,
    /// Pixels.
    Pixel,
    /// A brush.
    Brush,
}

/// How a choice in the settings shows its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choices {
    /// A field with a small arrow down (opens a list).
    Fields,
    /// The value as text with an arrow to the right (goes to a list).
    Text,
}

/// Everything a design says beyond its colours (see the module).
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub shape: Shape,
    pub fonts: Fonts,
    pub words: Words,
    pub icons: Icons,
    pub backdrop: Option<Backdrop>,
    pub motion: Motion,
    pub sounds: Sounds,
    pub bar: Bar,
    pub pen: PenPicture,
    pub choices: Choices,
}

impl Look {
    /// What a design without `"look"` draws: n0te before 1.0, with the face and label voice of
    /// the design's version-1 fields.
    pub fn legacy(label: super::design::Label, heading: super::design::Heading, fill: super::design::Fill, shadows: bool) -> Look {
        use super::design::{Fill, Heading, Label};
        let (label_font, label_case) = match label {
            Label::MonoCaps => (Font::Mono, Case::Upper),
            Label::Sans => (Font::Grotesk, Case::Keep),
            Label::Serif => (Font::Serif, Case::Keep),
        };
        let (heading, heading_case) = match heading {
            Heading::Dot => (Font::Dot, Case::Lower),
            Heading::Mono => (Font::Mono, Case::Upper),
            Heading::Sans => (Font::Grotesk, Case::Keep),
            Heading::Serif => (Font::Serif, Case::Keep),
        };
        let body = if label == Label::Serif && heading == Font::Serif { Font::Serif } else { Font::Grotesk };
        Look {
            shape: Shape {
                corner: Corner::Round,
                border: if fill == Fill::Tonal { 0.0 } else { 1.0 },
                line: Line::Solid,
                shadow: if shadows { Shadow::Soft } else { Shadow::None },
            },
            fonts: Fonts { body, heading, label: label_font, heading_case, label_case, scale: 1.0 },
            words: Words::default(),
            icons: Icons { stroke: 2.0, style: IconStyle::Line },
            backdrop: None,
            motion: Motion::Normal,
            sounds: Sounds::None,
            bar: Bar { form: BarForm::Pill, labels: BarLabels::Icons },
            pen: PenPicture::Dots,
            choices: Choices::Fields,
        }
    }

    /// "Lesbarkeit zuerst": n0te's words and readable faces, the rest of the design stays.
    pub fn plain(&self) -> Look {
        let readable = |f: Font| if matches!(f, Font::Grotesk | Font::Mono | Font::Serif) { f } else { Font::Grotesk };
        Look {
            fonts: Fonts {
                body: readable(self.fonts.body),
                heading: readable(self.fonts.heading),
                label: readable(self.fonts.label),
                heading_case: Case::Keep,
                label_case: if self.fonts.label_case == Case::Upper && self.fonts.label == Font::Mono { Case::Upper } else { Case::Keep },
                scale: self.fonts.scale.max(1.0),
            },
            words: Words::default(),
            icons: Icons { style: IconStyle::Line, stroke: self.icons.stroke.clamp(1.6, 2.6) },
            bar: Bar { labels: if self.bar.labels == BarLabels::Words { BarLabels::Both } else { self.bar.labels }, ..self.bar },
            ..self.clone()
        }
    }

    /// The word for `key` in this design (n0te's own when the design gives none). Unknown keys
    /// come back as they are (a bug in the caller shows rather than an empty button).
    pub fn word<'a>(&'a self, key: &'a str, english: bool) -> &'a str {
        let own = if english { self.words.en.get(key).or_else(|| self.words.de.get(key)) } else { self.words.de.get(key) };
        if let Some(w) = own {
            return w;
        }
        match WORDS.iter().find(|w| w.0 == key) {
            Some(w) => if english { w.2 } else { w.1 },
            None => key,
        }
    }

    /// The faces this look uses (the apps load these, and only these, fonts).
    pub fn fonts_used(&self) -> Vec<Font> {
        let mut v = vec![Font::Grotesk, self.fonts.body, self.fonts.heading, self.fonts.label];
        v.sort_by_key(|f| f.id());
        v.dedup();
        v
    }
}

// --- reading and writing ----------------------------------------------------------------------

pub(crate) const KEYS: &[&str] = &["shape", "fonts", "words", "words_en", "icons", "backdrop", "motion", "sounds", "bar", "pen", "choices"];

/// What reading found: the look and the problems, as (field, German, English, is_error).
pub(crate) struct Read {
    pub look: Look,
    pub problems: Vec<(String, String, String, bool)>,
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase().replace(['-', ' '], "_")
}

struct R<'a> {
    out: &'a mut Vec<(String, String, String, bool)>,
    /// The object being read ("shape.", "fonts.", … or "" at the top), for the warnings of [`R::word`] and [`R::number`].
    at: &'static str,
}

impl R<'_> {
    fn warn(&mut self, f: &str, de: impl Into<String>, en: impl Into<String>) {
        self.out.push((format!("look.{f}"), de.into(), en.into(), false));
    }
    fn unknown(&mut self, o: &Map<String, Value>, known: &[&str], path: &str) {
        for k in o.keys() {
            if !known.contains(&k.as_str()) {
                let f = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                self.warn(&f, "unbekannt, ignoriert", "unknown, ignored");
            }
        }
    }
    fn word<T: Copy>(&mut self, o: &Map<String, Value>, key: &str, parse: impl Fn(&str) -> Option<T>, allowed: &str) -> Option<T> {
        let field = format!("{}{key}", self.at);
        let key = field.as_str();
        match o.get(&field[self.at.len()..])? {
            Value::String(s) => match parse(s) {
                Some(v) => Some(v),
                None => {
                    self.warn(key, format!("\"{s}\" gibt es nicht (möglich: {allowed}), ignoriert"), format!("\"{s}\" doesn't exist (possible: {allowed}), ignored"));
                    None
                }
            },
            _ => {
                self.warn(key, format!("muss ein Wort sein ({allowed}), ignoriert"), format!("must be a word ({allowed}), ignored"));
                None
            }
        }
    }
    fn number(&mut self, o: &Map<String, Value>, key: &str, lo: f32, hi: f32) -> Option<f32> {
        let v = o.get(key)?;
        let field = format!("{}{key}", self.at);
        let key = field.as_str();
        match v.as_f64() {
            Some(n) if n.is_finite() => {
                let n = n as f32;
                if n < lo || n > hi {
                    self.warn(key, format!("{n} liegt außerhalb von {lo} … {hi}, angepasst"), format!("{n} is outside {lo} … {hi}, adjusted"));
                }
                Some(n.clamp(lo, hi))
            }
            _ => {
                self.warn(key, "muss eine Zahl sein, ignoriert", "must be a number, ignored");
                None
            }
        }
    }
}

fn corner(s: &str) -> Option<Corner> {
    Some(match norm(s).as_str() {
        "round" | "rounded" => Corner::Round,
        "square" | "sharp" => Corner::Square,
        "cut" | "chamfer" | "chamfered" => Corner::Cut,
        "hand" | "sketch" | "drawn" | "wobbly" => Corner::Hand,
        _ => return None,
    })
}
fn line(s: &str) -> Option<Line> {
    Some(match norm(s).as_str() {
        "solid" => Line::Solid,
        "double" => Line::Double,
        "dashed" | "dash" => Line::Dashed,
        "hand" | "sketch" | "drawn" => Line::Hand,
        _ => return None,
    })
}
fn case(s: &str) -> Option<Case> {
    Some(match norm(s).as_str() {
        "keep" | "normal" | "as_written" => Case::Keep,
        "upper" | "caps" | "uppercase" => Case::Upper,
        "lower" | "lowercase" => Case::Lower,
        _ => return None,
    })
}
fn motion(s: &str) -> Option<Motion> {
    Some(match norm(s).as_str() {
        "still" | "none" | "off" => Motion::Still,
        "calm" | "subtle" => Motion::Calm,
        "normal" | "default" => Motion::Normal,
        "playful" | "bouncy" | "lively" => Motion::Playful,
        _ => return None,
    })
}
fn sounds(s: &str) -> Option<Sounds> {
    Some(match norm(s).as_str() {
        "none" | "off" | "silent" => Sounds::None,
        "soft" => Sounds::Soft,
        "click" | "clicky" => Sounds::Click,
        "retro" | "8bit" | "arcade" => Sounds::Retro,
        "paper" | "rustle" => Sounds::Paper,
        _ => return None,
    })
}
fn form(s: &str) -> Option<BarForm> {
    Some(match norm(s).as_str() {
        "pill" | "default" => BarForm::Pill,
        "box" | "square" => BarForm::Box,
        "pencil_case" | "pencilcase" | "case" => BarForm::PencilCase,
        "paper" | "newspaper" | "words" => BarForm::Paper,
        "blots" | "blobs" | "paint" => BarForm::Blots,
        _ => return None,
    })
}
fn labels(s: &str) -> Option<BarLabels> {
    Some(match norm(s).as_str() {
        "icons" | "symbols" => BarLabels::Icons,
        "words" | "text" => BarLabels::Words,
        "both" => BarLabels::Both,
        _ => return None,
    })
}
fn pen(s: &str) -> Option<PenPicture> {
    Some(match norm(s).as_str() {
        "dots" | "dot_matrix" | "matrix" => PenPicture::Dots,
        "plain" | "line" => PenPicture::Plain,
        "pencil" | "wood" => PenPicture::Pencil,
        "pixel" | "pixels" => PenPicture::Pixel,
        "brush" => PenPicture::Brush,
        _ => return None,
    })
}
fn choices(s: &str) -> Option<Choices> {
    Some(match norm(s).as_str() {
        "fields" | "field" | "dropdown" => Choices::Fields,
        "text" | "arrows" | "arrow" => Choices::Text,
        _ => return None,
    })
}
fn icon_style(s: &str) -> Option<IconStyle> {
    Some(match norm(s).as_str() {
        "line" | "round" | "default" => IconStyle::Line,
        "pixel" | "pixels" => IconStyle::Pixel,
        "hand" | "sketch" | "drawn" => IconStyle::Hand,
        _ => return None,
    })
}

/// A colour as in the rest of the file ("#rrggbb", "#rgb", "rgb(…)", names): the design module's parser.
fn color(v: &Value) -> Option<u32> {
    v.as_str().and_then(super::design::parse_color)
}

/// Reads `"look"` on top of `base` (the look the version-1 fields give).
pub(crate) fn read(v: &Value, base: Look) -> Read {
    let mut problems = Vec::new();
    let mut look = base;
    let Value::Object(o) = v else {
        problems.push(("look".into(), "muss ein Objekt sein, ignoriert".into(), "must be an object, ignored".into(), false));
        return Read { look, problems };
    };
    let mut r = R { out: &mut problems, at: "" };
    r.unknown(o, KEYS, "");

    if let Some(Value::Object(s)) = o.get("shape") {
        r.at = "shape.";
        r.unknown(s, &["corners", "corner", "border", "lines", "line", "shadow"], "shape");
        if let Some(c) = r.word(s, if s.contains_key("corners") { "corners" } else { "corner" }, corner, "round, square, cut, hand") {
            look.shape.corner = c;
        }
        if let Some(b) = r.number(s, "border", 0.0, MAX_BORDER) {
            look.shape.border = b;
        }
        if let Some(l) = r.word(s, if s.contains_key("lines") { "lines" } else { "line" }, line, "solid, double, dashed, hand") {
            look.shape.line = l;
        }
        match s.get("shadow") {
            None => {}
            Some(Value::String(w)) => match norm(w).as_str() {
                "none" | "off" => look.shape.shadow = Shadow::None,
                "soft" => look.shape.shadow = Shadow::Soft,
                "hard" => look.shape.shadow = Shadow::Hard { dx: 4.0, dy: 4.0, color: 0x000000 },
                _ => r.warn("shape.shadow", format!("\"{w}\" gibt es nicht (none, soft, hard), ignoriert"), format!("\"{w}\" doesn't exist (none, soft, hard), ignored")),
            },
            Some(Value::Object(h)) => {
                r.unknown(h, &["x", "y", "color", "colour"], "shape.shadow");
                let x = h.get("x").and_then(Value::as_f64).unwrap_or(4.0).clamp(-12.0, 12.0) as f32;
                let y = h.get("y").and_then(Value::as_f64).unwrap_or(4.0).clamp(-12.0, 12.0) as f32;
                let c = h.get("color").or_else(|| h.get("colour")).and_then(color).unwrap_or(0x000000);
                look.shape.shadow = Shadow::Hard { dx: x, dy: y, color: c };
            }
            Some(_) => r.warn("shape.shadow", "muss none, soft, hard oder { x, y, color } sein, ignoriert", "must be none, soft, hard or { x, y, color }, ignored"),
        }
    } else if o.contains_key("shape") {
        r.warn("shape", "muss ein Objekt sein, ignoriert", "must be an object, ignored");
    }

    r.at = "";
    if let Some(Value::Object(f)) = o.get("fonts") {
        r.at = "fonts.";
        r.unknown(f, &["body", "heading", "headings", "label", "labels", "heading_case", "label_case", "scale", "size"], "fonts");
        let names = "grotesk, mono, dot, serif, hand, display, fraktur, pixel, elegant, terminal";
        if let Some(b) = r.word(f, "body", Font::from_id, names) {
            if b.reads_long() {
                look.fonts.body = b;
            } else {
                r.warn("fonts.body", format!("{} ist für längere Texte schwer zu lesen, Space Grotesk genommen", b.family()), format!("{} is hard to read in longer text, Space Grotesk used", b.family()));
                look.fonts.body = Font::Grotesk;
            }
        }
        if let Some(h) = r.word(f, if f.contains_key("headings") { "headings" } else { "heading" }, Font::from_id, names) {
            look.fonts.heading = h;
            look.fonts.heading_case = if h == Font::Dot { Case::Lower } else { Case::Keep };
        }
        if let Some(l) = r.word(f, if f.contains_key("labels") { "labels" } else { "label" }, Font::from_id, names) {
            if l == Font::Fraktur {
                r.warn("fonts.label", "Fraktur nur für Überschriften, Space Grotesk genommen", "blackletter is for headings only, Space Grotesk used");
            } else {
                look.fonts.label = l;
                look.fonts.label_case = Case::Keep;
            }
        }
        if let Some(c) = r.word(f, "heading_case", case, "keep, upper, lower") {
            look.fonts.heading_case = c;
        }
        if let Some(c) = r.word(f, "label_case", case, "keep, upper, lower") {
            look.fonts.label_case = c;
        }
        if let Some(s) = r.number(f, if f.contains_key("size") { "size" } else { "scale" }, MIN_SCALE, MAX_SCALE) {
            look.fonts.scale = s;
        }
    } else if o.contains_key("fonts") {
        r.warn("fonts", "muss ein Objekt sein, ignoriert", "must be an object, ignored");
    }

    r.at = "";
    for (key, english) in [("words", false), ("words_en", true)] {
        match o.get(key) {
            None => {}
            Some(Value::Object(w)) => {
                for (k, v) in w {
                    if !WORDS.iter().any(|x| x.0 == k) {
                        r.warn(&format!("{key}.{k}"), "dieses Wort lässt sich nicht ändern, ignoriert", "this word can't be changed, ignored");
                        continue;
                    }
                    let Some(text) = v.as_str().map(|t| t.trim()) else {
                        r.warn(&format!("{key}.{k}"), "muss Text sein, ignoriert", "must be text, ignored");
                        continue;
                    };
                    if text.is_empty() || text.chars().any(char::is_control) {
                        r.warn(&format!("{key}.{k}"), "leer oder mit Steuerzeichen, ignoriert", "empty or with control characters, ignored");
                        continue;
                    }
                    let t: String = text.chars().take(MAX_WORD).collect();
                    if t.chars().count() < text.chars().count() {
                        r.warn(&format!("{key}.{k}"), format!("länger als {MAX_WORD} Zeichen, gekürzt"), format!("longer than {MAX_WORD} characters, shortened"));
                    }
                    if english { look.words.en.insert(k.clone(), t) } else { look.words.de.insert(k.clone(), t) };
                }
            }
            Some(_) => r.warn(key, "muss ein Objekt sein: { \"rename\": \"Umtaufen\", … }, ignoriert", "must be an object: { \"rename\": \"Rename\", … }, ignored"),
        }
    }

    if let Some(Value::Object(i)) = o.get("icons") {
        r.at = "icons.";
        r.unknown(i, &["stroke", "style"], "icons");
        if let Some(s) = r.number(i, "stroke", MIN_STROKE, MAX_STROKE) {
            look.icons.stroke = s;
        }
        if let Some(s) = r.word(i, "style", icon_style, "line, pixel, hand") {
            look.icons.style = s;
        }
    }

    r.at = "";
    match o.get("backdrop") {
        None => {}
        Some(Value::String(k)) => match BackdropKind::from_id(k) {
            Some(kind) => look.backdrop = Some(Backdrop { kind, colors: vec![], step: 24.0 }),
            None => r.warn("backdrop", format!("\"{k}\" gibt es nicht, ignoriert"), format!("\"{k}\" doesn't exist, ignored")),
        },
        Some(Value::Object(b)) => {
            r.at = "backdrop.";
            r.unknown(b, &["kind", "colors", "colours", "step", "size"], "backdrop");
            let kinds = "plain, lines, grid, dots, gradient, wood, paper, blots, scanlines";
            if let Some(kind) = r.word(b, "kind", BackdropKind::from_id, kinds) {
                let mut colors = Vec::new();
                if let Some(Value::Array(cs)) = b.get("colors").or_else(|| b.get("colours")) {
                    for c in cs.iter().take(4) {
                        match color(c) {
                            Some(c) => colors.push(c),
                            None => r.warn("backdrop.colors", "eine davon ist keine Farbe, ignoriert", "one of them isn't a colour, ignored"),
                        }
                    }
                }
                let step = r.number(b, if b.contains_key("size") { "size" } else { "step" }, MIN_STEP, MAX_STEP).unwrap_or(24.0);
                look.backdrop = Some(Backdrop { kind, colors, step });
            } else if !b.contains_key("kind") {
                r.warn("backdrop.kind", format!("fehlt ({kinds}), ignoriert"), format!("missing ({kinds}), ignored"));
            }
        }
        Some(_) => r.warn("backdrop", "muss ein Wort oder ein Objekt sein, ignoriert", "must be a word or an object, ignored"),
    }

    r.at = "";
    if let Some(m) = r.word(o, "motion", motion, "still, calm, normal, playful") {
        look.motion = m;
    }
    if let Some(s) = r.word(o, "sounds", sounds, "none, soft, click, retro, paper") {
        look.sounds = s;
    }
    if let Some(Value::Object(b)) = o.get("bar") {
        r.at = "bar.";
        r.unknown(b, &["form", "labels"], "bar");
        if let Some(f) = r.word(b, "form", form, "pill, box, pencil_case, paper, blots") {
            look.bar.form = f;
        }
        if let Some(l) = r.word(b, "labels", labels, "icons, words, both") {
            look.bar.labels = l;
        }
    }
    r.at = "";
    if let Some(p) = r.word(o, "pen", pen, "dots, plain, pencil, pixel, brush") {
        look.pen = p;
    }
    if let Some(c) = r.word(o, "choices", choices, "fields, text") {
        look.choices = c;
    }
    if look.bar.labels == BarLabels::Words && look.bar.form == BarForm::Pill {
        // A pill full of words is far too wide; words want the newspaper's line.
        r.warn("bar.labels", "Wörter passen nicht in die Pille, Symbole mit Wörtern genommen", "words don't fit in the pill, icons with words used");
        look.bar.labels = BarLabels::Both;
    }
    Read { look, problems }
}

fn esc(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// `"look"` as JSON (indented by two), or None when it says nothing beyond `base`.
pub(crate) fn write(look: &Look, base: &Look, hex: impl Fn(u32) -> String) -> Option<String> {
    if look == base {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if look.shape != base.shape {
        let s = look.shape;
        let shadow = match s.shadow {
            Shadow::None => "\"none\"".to_string(),
            Shadow::Soft => "\"soft\"".to_string(),
            Shadow::Hard { dx, dy, color } => format!("{{ \"x\": {dx}, \"y\": {dy}, \"color\": \"{}\" }}", hex(color)),
        };
        let corner = match s.corner {
            Corner::Round => "round",
            Corner::Square => "square",
            Corner::Cut => "cut",
            Corner::Hand => "hand",
        };
        let line = match s.line {
            Line::Solid => "solid",
            Line::Double => "double",
            Line::Dashed => "dashed",
            Line::Hand => "hand",
        };
        parts.push(format!("\"shape\": {{ \"corners\": \"{corner}\", \"border\": {}, \"lines\": \"{line}\", \"shadow\": {shadow} }}", s.border));
    }
    if look.fonts != base.fonts {
        let f = look.fonts;
        let c = |c: Case| match c {
            Case::Keep => "keep",
            Case::Upper => "upper",
            Case::Lower => "lower",
        };
        parts.push(format!(
            "\"fonts\": {{ \"body\": \"{}\", \"heading\": \"{}\", \"label\": \"{}\", \"heading_case\": \"{}\", \"label_case\": \"{}\", \"scale\": {} }}",
            f.body.id(),
            f.heading.id(),
            f.label.id(),
            c(f.heading_case),
            c(f.label_case),
            f.scale
        ));
    }
    for (key, map) in [("words", &look.words.de), ("words_en", &look.words.en)] {
        if !map.is_empty() {
            let items: Vec<String> = map.iter().map(|(k, v)| format!("{}: {}", esc(k), esc(v))).collect();
            parts.push(format!("\"{key}\": {{ {} }}", items.join(", ")));
        }
    }
    if look.icons != base.icons {
        let style = match look.icons.style {
            IconStyle::Line => "line",
            IconStyle::Pixel => "pixel",
            IconStyle::Hand => "hand",
        };
        parts.push(format!("\"icons\": {{ \"stroke\": {}, \"style\": \"{style}\" }}", look.icons.stroke));
    }
    if let Some(b) = &look.backdrop {
        let colors: Vec<String> = b.colors.iter().map(|c| format!("\"{}\"", hex(*c))).collect();
        parts.push(format!("\"backdrop\": {{ \"kind\": \"{}\", \"colors\": [{}], \"step\": {} }}", b.kind.id(), colors.join(", "), b.step));
    }
    if look.motion != base.motion {
        parts.push(format!("\"motion\": \"{}\"", match look.motion {
            Motion::Still => "still",
            Motion::Calm => "calm",
            Motion::Normal => "normal",
            Motion::Playful => "playful",
        }));
    }
    if look.sounds != base.sounds {
        parts.push(format!("\"sounds\": \"{}\"", match look.sounds {
            Sounds::None => "none",
            Sounds::Soft => "soft",
            Sounds::Click => "click",
            Sounds::Retro => "retro",
            Sounds::Paper => "paper",
        }));
    }
    if look.bar != base.bar {
        let form = match look.bar.form {
            BarForm::Pill => "pill",
            BarForm::Box => "box",
            BarForm::PencilCase => "pencil_case",
            BarForm::Paper => "paper",
            BarForm::Blots => "blots",
        };
        let labels = match look.bar.labels {
            BarLabels::Icons => "icons",
            BarLabels::Words => "words",
            BarLabels::Both => "both",
        };
        parts.push(format!("\"bar\": {{ \"form\": \"{form}\", \"labels\": \"{labels}\" }}"));
    }
    if look.pen != base.pen {
        parts.push(format!("\"pen\": \"{}\"", match look.pen {
            PenPicture::Dots => "dots",
            PenPicture::Plain => "plain",
            PenPicture::Pencil => "pencil",
            PenPicture::Pixel => "pixel",
            PenPicture::Brush => "brush",
        }));
    }
    if look.choices != base.choices {
        parts.push(format!("\"choices\": \"{}\"", if look.choices == Choices::Text { "text" } else { "fields" }));
    }
    Some(format!("{{\n    {}\n  }}", parts.join(",\n    ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{builtins, parse, to_json};

    const BASE: &str = r##"{ "n0te_style": 1, "name": "Probe", "colors": { "background": "#f7f1e1", "surface": "#ffffff", "text": "#2b2a33", "accent": "#e4572e" } "##;

    fn with_look(look: &str) -> crate::design::Parsed {
        parse(&format!("{BASE}, \"look\": {look} }}")).expect("reads")
    }

    #[test]
    fn a_design_without_look_draws_as_before_and_writes_no_look() {
        for d in builtins() {
            assert_eq!(d.look, Look::legacy(d.label, d.heading, d.fill, d.shadows), "{}", d.id);
            assert!(!to_json(d).contains("\"look\""), "{}: a version-1 design stays version 1", d.id);
        }
        let nothing = builtins().iter().find(|d| d.id == "nothing").unwrap();
        assert_eq!((nothing.look.fonts.heading, nothing.look.fonts.heading_case), (Font::Dot, Case::Lower));
        assert_eq!((nothing.look.fonts.label, nothing.look.fonts.label_case), (Font::Mono, Case::Upper));
    }

    #[test]
    fn a_whole_look_reads_writes_and_reads_back_the_same() {
        let p = with_look(r##"{
            "shape": { "corners": "hand", "border": 2.5, "lines": "hand", "shadow": { "x": 6, "y": 6, "color": "#000" } },
            "fonts": { "body": "hand", "heading": "hand", "label": "hand", "scale": 1.1 },
            "words": { "rename": "Umtaufen", "delete": "Wegwerfen", "saved": "Klebt!" },
            "words_en": { "rename": "Rechristen" },
            "icons": { "stroke": 2.5, "style": "hand" },
            "backdrop": { "kind": "lines", "colors": ["#d8e0ea"], "step": 26 },
            "motion": "playful", "sounds": "paper",
            "bar": { "form": "pencil_case", "labels": "icons" },
            "pen": "pencil", "choices": "text"
        }"##);
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        let l = &p.design.look;
        assert_eq!(l.shape.corner, Corner::Hand);
        assert_eq!(l.shape.shadow, Shadow::Hard { dx: 6.0, dy: 6.0, color: 0 });
        assert_eq!((l.fonts.body, l.fonts.scale), (Font::Hand, 1.1));
        assert_eq!((l.word("rename", false), l.word("rename", true), l.word("delete", true), l.word("pin", false)), ("Umtaufen", "Rechristen", "Wegwerfen", "Anheften"));
        assert_eq!(l.backdrop.as_ref().map(|b| (b.kind, b.step)), Some((BackdropKind::Lines, 26.0)));
        assert_eq!((l.bar.form, l.pen, l.choices, l.motion, l.sounds), (BarForm::PencilCase, PenPicture::Pencil, Choices::Text, Motion::Playful, Sounds::Paper));
        let again = parse(&to_json(&p.design)).expect("written look reads");
        assert_eq!(again.design.look, p.design.look);
        assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    }

    #[test]
    fn mistakes_in_the_look_are_warnings_and_never_break_the_design() {
        let p = with_look(r##"{
            "shape": { "corners": "zigzag", "border": 40 },
            "fonts": { "body": "fraktur", "label": "fraktur", "heading": "comic" },
            "words": { "rename": "", "explode": "Bumm", "delete": 7, "pin": "Ein sehr, sehr, sehr langes Wort für einen Knopf" },
            "bar": { "form": "pill", "labels": "words" },
            "pen": "laser", "colour_scheme": 1
        }"##);
        let fields: Vec<&str> = p.warnings.iter().map(|w| w.field.as_str()).collect();
        for f in ["look.shape.corners", "look.shape.border", "look.fonts.body", "look.fonts.label", "look.fonts.heading", "look.words.rename", "look.words.explode", "look.words.delete", "look.words.pin", "look.bar.labels", "look.pen", "look.colour_scheme"] {
            assert!(fields.contains(&f), "{f} warned: {fields:?}");
        }
        let l = &p.design.look;
        assert_eq!((l.shape.corner, l.shape.border), (Corner::Round, MAX_BORDER));
        assert_eq!((l.fonts.body, l.fonts.label), (Font::Grotesk, Font::Grotesk), "blackletter never for running text or labels");
        assert_eq!(l.bar.labels, BarLabels::Both, "words don't fit the pill alone");
        assert_eq!(l.word("pin", false).chars().count(), MAX_WORD);
        assert_eq!(l.word("explode", false), "explode");
        assert!(parse(&format!("{BASE}, \"look\": 5 }}")).is_ok(), "a wrong look is only a warning");
    }

    #[test]
    fn plain_keeps_the_design_but_gives_words_and_faces_back() {
        let p = with_look(r##"{ "fonts": { "heading": "pixel", "label": "pixel", "scale": 0.9 }, "words": { "delete": "KO" }, "icons": { "style": "pixel", "stroke": 3.5 },
            "shape": { "corners": "square", "border": 4 }, "bar": { "form": "box", "labels": "words" } }"##);
        let plain = p.design.look.plain();
        assert_eq!((plain.fonts.heading, plain.fonts.label, plain.fonts.scale), (Font::Grotesk, Font::Grotesk, 1.0));
        assert_eq!(plain.word("delete", false), "Löschen");
        assert_eq!((plain.icons.style, plain.icons.stroke), (IconStyle::Line, 2.6));
        assert_eq!(plain.bar.labels, BarLabels::Both, "words keep their icons for those who need them");
        assert_eq!((plain.shape.corner, plain.shape.border), (Corner::Square, 4.0), "the shapes stay the design's");
    }

    #[test]
    fn every_word_key_has_both_languages_and_fits() {
        let mut keys: Vec<&str> = WORDS.iter().map(|w| w.0).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), WORDS.len(), "keys are unique");
        for (k, de, en) in WORDS {
            assert!(!de.is_empty() && !en.is_empty() && de.chars().count() <= MAX_WORD && en.chars().count() <= MAX_WORD, "{k}");
        }
        for f in Font::ALL {
            assert_eq!(Font::from_id(f.id()), Some(f));
        }
        for k in BackdropKind::ALL {
            assert_eq!(BackdropKind::from_id(k.id()), Some(k));
        }
    }
}
