//! The Werkstatt (Einstellungen › Design › Werkstatt, boards r4/Werkstatt4 and r3/Designs2): an
//! editor that works on a COPY of a design. On the left the parts of the app, in the middle the
//! app itself in the copy's look, on the right the controls: "Einfach" the important ones, "Genau"
//! all. This module is the table both apps build their controls from, and what each control
//! does to the copy; plus "Überrasch mich" and "Farben aus einem Foto". The original stays as it
//! is; the copy is saved as an imported design.

use crate::design::{self, Colors, Decor, DecorKind, Design, Problem, contrast, luminance, mix};
use crate::glyphs::Glyph;
use crate::look::{self, Backdrop, BackdropKind, BarForm, Case, Choices, Corner, Font, IconStyle, Line, Motion, PenPicture, Shadow, Sounds};

/// The parts of the app, as the left column lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Everywhere,
    Library,
    Notebook,
    Bar,
    Menus,
    Windows,
    PensPaper,
    FontsWords,
    Backdrops,
    MotionSounds,
    Icons,
}

impl Part {
    pub const ALL: [Part; 11] = [Part::Everywhere, Part::Library, Part::Notebook, Part::Bar, Part::Menus, Part::Windows, Part::PensPaper, Part::FontsWords, Part::Backdrops, Part::MotionSounds, Part::Icons];

    pub fn id(self) -> &'static str {
        match self {
            Part::Everywhere => "everywhere",
            Part::Library => "library",
            Part::Notebook => "notebook",
            Part::Bar => "bar",
            Part::Menus => "menus",
            Part::Windows => "windows",
            Part::PensPaper => "pens",
            Part::FontsWords => "fonts",
            Part::Backdrops => "backdrops",
            Part::MotionSounds => "motion",
            Part::Icons => "icons",
        }
    }

    pub fn from_id(id: &str) -> Option<Part> {
        Part::ALL.iter().copied().find(|p| p.id() == id)
    }

    pub fn name(self, en: bool) -> &'static str {
        match (self, en) {
            (Part::Everywhere, false) => "Überall",
            (Part::Everywhere, true) => "Everywhere",
            (Part::Library, false) => "Bibliothek",
            (Part::Library, true) => "Library",
            (Part::Notebook, false) => "Notizbuch",
            (Part::Notebook, true) => "Notebook",
            (Part::Bar, false) => "Leiste",
            (Part::Bar, true) => "Bar",
            (Part::Menus, false) => "Menüs",
            (Part::Menus, true) => "Menus",
            (Part::Windows, false) => "Fenster",
            (Part::Windows, true) => "Windows",
            (Part::PensPaper, false) => "Stifte & Papier",
            (Part::PensPaper, true) => "Pens & paper",
            (Part::FontsWords, false) => "Schriften & Wörter",
            (Part::FontsWords, true) => "Faces & words",
            (Part::Backdrops, false) => "Hintergründe & Deko",
            (Part::Backdrops, true) => "Backdrops & decor",
            (Part::MotionSounds, false) => "Bewegung & Töne",
            (Part::MotionSounds, true) => "Motion & sounds",
            (Part::Icons, false) => "Symbole",
            (Part::Icons, true) => "Icons",
        }
    }

    pub fn glyph(self) -> Glyph {
        match self {
            Part::Everywhere => Glyph::Group,
            Part::Library => Glyph::Folder,
            Part::Notebook => Glyph::Page,
            Part::Bar => Glyph::Toolbar,
            Part::Menus => Glyph::Menu,
            Part::Windows => Glyph::Maximize,
            Part::PensPaper => Glyph::Palette,
            Part::FontsWords => Glyph::Text,
            Part::Backdrops => Glyph::Picture,
            Part::MotionSounds => Glyph::Play,
            Part::Icons => Glyph::Star,
        }
    }
}

/// How a control shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A few choices side by side (wrapping): Grundstimmung, Ecken, Überschriften (each in its face).
    Segments,
    /// Round colour swatches: Signalfarbe, Papier.
    Swatches,
    /// A row with the value and ›, opening a short list: Rahmen, Schatten, Symbole, Bewegung.
    List,
    /// A slider from lo to hi in steps, the value shown with `unit` ("px", "%").
    Slider { lo: f32, hi: f32, step: f32 },
    Switch,
    /// A colour of the palette (hex field and swatches).
    Color,
    /// The words the design renames (a list of fields, German and English).
    Words,
}

/// One control of the Werkstatt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Control {
    pub key: &'static str,
    pub name: (&'static str, &'static str),
    pub kind: Kind,
    /// The parts it shows under.
    pub parts: &'static [Part],
    /// Shown under "Einfach" too (else only "Genau").
    pub simple: bool,
    /// The unit after a slider's value.
    pub unit: &'static str,
}

impl Control {
    pub fn name(&self, en: bool) -> &'static str {
        if en { self.name.1 } else { self.name.0 }
    }
}

use Part::*;

macro_rules! c {
    ($key:literal, $de:literal, $en:literal, $kind:expr, [$($p:ident),*], $simple:literal) => {
        Control { key: $key, name: ($de, $en), kind: $kind, parts: &[$($p),*], simple: $simple, unit: "" }
    };
    ($key:literal, $de:literal, $en:literal, $kind:expr, [$($p:ident),*], $simple:literal, $unit:literal) => {
        Control { key: $key, name: ($de, $en), kind: $kind, parts: &[$($p),*], simple: $simple, unit: $unit }
    };
}

/// Every control, in the order they show (r4/Werkstatt4: the five big ones, then the rows).
pub const CONTROLS: &[Control] = &[
    c!("mood", "Grundstimmung", "Mood", Kind::Segments, [Everywhere], true),
    c!("accent", "Signalfarbe", "Signal colour", Kind::Swatches, [Everywhere, Bar], true),
    c!("corners", "Ecken", "Corners", Kind::Segments, [Everywhere, Library, Menus, Windows], true),
    c!("heading_font", "Überschriften", "Headings", Kind::Segments, [Everywhere, FontsWords], true),
    c!("bar_form", "Leiste", "Bar", Kind::Segments, [Everywhere, Notebook, Bar], true),
    c!("border", "Rahmen", "Frames", Kind::List, [Everywhere, Menus, Windows], true),
    c!("shadow", "Schatten", "Shadows", Kind::List, [Everywhere, Menus, Windows], true),
    c!("icons", "Symbole", "Icons", Kind::List, [Everywhere, Icons], true),
    c!("words", "Wörter", "Words", Kind::Words, [Everywhere, FontsWords], true),
    c!("motion", "Bewegung", "Motion", Kind::List, [Everywhere, MotionSounds], true),
    c!("lines", "Linien", "Lines", Kind::Segments, [Menus, Windows], true),
    c!("choices", "Auswahl in Einstellungen", "Choices in the settings", Kind::Segments, [Menus], true),
    c!("fill", "Flächen", "Surfaces", Kind::Segments, [Library, Menus], true),
    c!("glass", "Durchscheinend", "See-through", Kind::Slider { lo: 0.0, hi: 60.0, step: 5.0 }, [Windows, Backdrops], true, "%"),
    c!("backdrop", "Hintergrund", "Backdrop", Kind::List, [Library, Backdrops], true),
    c!("backdrop_step", "Muster-Abstand", "Pattern spacing", Kind::Slider { lo: 4.0, hi: 64.0, step: 2.0 }, [Backdrops], false, "px"),
    c!("decor", "Deko", "Decoration", Kind::List, [Library, Backdrops], true),
    c!("greeting", "Begrüßung statt Titel", "A greeting instead of the title", Kind::Switch, [Library, Backdrops], false),
    c!("paper", "Papier", "Paper", Kind::Swatches, [Notebook, PensPaper], true),
    c!("pen_picture", "Stift-Bild", "Pen picture", Kind::List, [Notebook, PensPaper], true),
    c!("body_font", "Text", "Text", Kind::List, [FontsWords], true),
    c!("label_font", "Beschriftung", "Labels", Kind::List, [FontsWords], false),
    c!("label_case", "Beschriftung schreiben", "Labels written", Kind::Segments, [FontsWords], false),
    c!("text_size", "Textgröße", "Text size", Kind::Slider { lo: 85.0, hi: 135.0, step: 5.0 }, [FontsWords], true, "%"),
    c!("sounds", "Töne", "Sounds", Kind::List, [MotionSounds], true),
    c!("icon_stroke", "Strichstärke", "Stroke", Kind::Slider { lo: 1.0, hi: 3.5, step: 0.1 }, [Icons], false, "px"),
    c!("radius_buttons", "Ecken: Knöpfe", "Corners: buttons", Kind::Slider { lo: 0.0, hi: 32.0, step: 1.0 }, [Everywhere, Windows], false, "px"),
    c!("radius_cards", "Ecken: Karten", "Corners: cards", Kind::Slider { lo: 0.0, hi: 32.0, step: 1.0 }, [Everywhere, Library], false, "px"),
    c!("radius_panels", "Ecken: Fenster", "Corners: windows", Kind::Slider { lo: 0.0, hi: 32.0, step: 1.0 }, [Everywhere, Menus, Windows], false, "px"),
    c!("c.background", "Hintergrund", "Background", Kind::Color, [Everywhere, Library], false),
    c!("c.surface", "Flächen", "Surfaces", Kind::Color, [Everywhere, Menus, Windows], false),
    c!("c.text", "Text", "Text", Kind::Color, [Everywhere, FontsWords], false),
    c!("c.muted", "Nebentext", "Secondary text", Kind::Color, [Everywhere, FontsWords], false),
    c!("c.accent", "Signal", "Signal", Kind::Color, [Everywhere, Bar], false),
    c!("c.border", "Rand", "Edges", Kind::Color, [Everywhere, Menus, Windows], false),
    c!("c.paper", "Papier", "Paper", Kind::Color, [Notebook, PensPaper], false),
];

/// The controls of a part, "Einfach" (`exact` false) or "Genau".
pub fn controls(part: Part, exact: bool) -> Vec<&'static Control> {
    CONTROLS.iter().filter(|c| c.parts.contains(&part) && (exact || c.simple)).collect()
}

pub fn control(key: &str) -> Option<&'static Control> {
    CONTROLS.iter().find(|c| c.key == key)
}

/// One choice of a control: its value (a colour as "#rrggbb"), name in German and English, and
/// the face to show its name in (Überschriften show each in its own; "" for n0te's).
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: String,
    pub de: String,
    pub en: String,
    pub face: &'static str,
}

fn o(value: &str, de: &str, en: &str) -> Choice {
    Choice { value: value.into(), de: de.into(), en: en.into(), face: "" }
}

/// Grundstimmung: name, background, surface, border, text (r4/Werkstatt4), muted follows.
const MOODS: [(&str, &str, &str, u32, u32, u32, u32); 4] = [
    ("black", "Schwarz", "Black", 0x000000, 0x141416, 0x2C2C31, 0xF2F2F4),
    ("night", "Nacht", "Night", 0x101A33, 0x1A2747, 0x33446F, 0xEEF2FF),
    ("paper", "Papier", "Paper", 0xEDE3D1, 0xF7F0E3, 0xCBB995, 0x2B2118),
    ("light", "Hell", "Light", 0xF4F4F6, 0xFFFFFF, 0xDCDCE2, 0x16161A),
];

/// Signalfarbe: name, colour (r4/Werkstatt4).
const ACCENTS: [(&str, &str, u32); 6] = [("Rot", "Red", 0xD71921), ("Gelb", "Yellow", 0xF4C95D), ("Blau", "Blue", 0x2F6FED), ("Grün", "Green", 0x1F8A55), ("Violett", "Violet", 0x7B3FD0), ("Schwarzweiß", "Black & white", 0x8F8F98)];

/// Papier: the page's tint on screen (always light).
const PAPERS: [(&str, &str, u32); 5] = [("Weiß", "White", 0xFFFFFF), ("Creme", "Cream", 0xFBF6EA), ("Grau", "Grey", 0xF2F2F4), ("Blau", "Blue", 0xEEF4FB), ("Grün", "Green", 0xEEF6EF)];

/// Ecken: name, corner, radii buttons/cards/panels.
const CORNERS: [(&str, &str, &str, Corner, [f32; 3]); 5] = [
    ("square", "Eckig", "Square", Corner::Square, [0.0, 0.0, 0.0]),
    ("slight", "Leicht", "Slight", Corner::Round, [6.0, 8.0, 10.0]),
    ("round", "Rund", "Round", Corner::Round, [20.0, 18.0, 22.0]),
    ("cut", "Schräg", "Cut", Corner::Cut, [6.0, 8.0, 10.0]),
    ("hand", "Von Hand", "By hand", Corner::Hand, [14.0, 12.0, 16.0]),
];

/// Faces by what people call them.
const FACES: [(Font, &str, &str); 10] = [
    (Font::Dot, "Punkte", "Dots"),
    (Font::Grotesk, "Modern", "Modern"),
    (Font::Serif, "Buch", "Book"),
    (Font::Hand, "Hand", "Hand"),
    (Font::Display, "Zeitung", "Newspaper"),
    (Font::Elegant, "Fein", "Fine"),
    (Font::Mono, "Schreibmaschine", "Typewriter"),
    (Font::Terminal, "Terminal", "Terminal"),
    (Font::Pixel, "Pixel", "Pixel"),
    (Font::Fraktur, "Fraktur", "Blackletter"),
];

/// Symbole: name, stroke, style.
const ICONS: [(&str, &str, &str, f32, IconStyle); 5] = [
    ("thin", "Dünn", "Thin", 1.6, IconStyle::Line),
    ("normal", "Normal", "Normal", 2.0, IconStyle::Line),
    ("bold", "Kräftig", "Bold", 2.8, IconStyle::Line),
    ("pixel", "Pixel", "Pixel", 3.0, IconStyle::Pixel),
    ("hand", "Von Hand", "By hand", 2.3, IconStyle::Hand),
];

/// The choices of a control (Segments, Swatches, List); none for the others.
pub fn options(key: &str) -> Vec<Choice> {
    let face = |f: Font| -> Choice {
        let (_, de, en) = FACES.iter().find(|x| x.0 == f).copied().unwrap_or((f, f.family(), f.family()));
        Choice { value: f.id().into(), de: de.into(), en: en.into(), face: f.id() }
    };
    match key {
        "mood" => MOODS.iter().map(|m| o(m.0, m.1, m.2)).collect(),
        "accent" => ACCENTS.iter().map(|a| o(&design::hex(a.2), a.0, a.1)).collect(),
        "paper" => PAPERS.iter().map(|a| o(&design::hex(a.2), a.0, a.1)).collect(),
        "corners" => CORNERS.iter().map(|c| o(c.0, c.1, c.2)).collect(),
        "heading_font" => FACES.iter().map(|f| face(f.0)).collect(),
        "body_font" => FACES.iter().filter(|f| f.0.reads_long()).map(|f| face(f.0)).collect(),
        "label_font" => FACES.iter().filter(|f| f.0 != Font::Fraktur).map(|f| face(f.0)).collect(),
        "label_case" => vec![o("keep", "Wie geschrieben", "As written"), o("upper", "GROSS", "CAPITALS"), o("lower", "klein", "lower case")],
        "bar_form" => vec![o("pill", "Pille", "Pill"), o("box", "Kasten", "Box"), o("pencil_case", "Federmäppchen", "Pencil case"), o("paper", "Zeitung", "Newspaper"), o("blots", "Kleckse", "Blots")],
        "border" => (0..=4).map(|n| o(&n.to_string(), &format!("{n} px"), &format!("{n} px"))).collect(),
        "lines" => vec![o("solid", "Durchgezogen", "Solid"), o("double", "Doppelt", "Double"), o("dashed", "Gestrichelt", "Dashed"), o("hand", "Von Hand", "By hand")],
        "shadow" => vec![o("none", "Keiner", "None"), o("soft", "Weich", "Soft"), o("hard", "Hart", "Hard")],
        "icons" => ICONS.iter().map(|i| o(i.0, i.1, i.2)).collect(),
        "motion" => vec![o("still", "Still", "Still"), o("calm", "Ruhig", "Calm"), o("normal", "Normal", "Normal"), o("playful", "Verspielt", "Playful")],
        "sounds" => vec![o("none", "Keine", "None"), o("soft", "Weich", "Soft"), o("click", "Klick", "Click"), o("retro", "Retro", "Retro"), o("paper", "Papier", "Paper")],
        "choices" => vec![o("fields", "Felder", "Fields"), o("text", "Text mit ›", "Text with ›")],
        "fill" => vec![o("outline", "Rahmen", "Frames"), o("tonal", "Getönt", "Tinted"), o("rule", "Linien", "Lines")],
        "pen_picture" => vec![o("dots", "Punkte", "Dots"), o("plain", "Einfach", "Plain"), o("pencil", "Bleistift", "Pencil"), o("pixel", "Pixel", "Pixel"), o("brush", "Pinsel", "Brush")],
        "backdrop" => vec![
            o("plain", "Einfarbig", "Plain"),
            o("lines", "Linien", "Lines"),
            o("grid", "Kästchen", "Squares"),
            o("dots", "Punkte", "Dots"),
            o("gradient", "Verlauf", "Gradient"),
            o("wood", "Holz", "Wood"),
            o("paper", "Papier", "Paper"),
            o("blots", "Kleckse", "Blots"),
            o("scanlines", "Bildzeilen", "Scanlines"),
            o("picture", "Eigenes Bild", "Own picture"),
        ],
        "decor" => {
            let mut v = vec![o("none", "Keine", "None")];
            v.extend([("snow", "Schnee", "Snow"), ("lights", "Lichter", "Lights"), ("stars", "Sterne", "Stars"), ("grid", "Raster", "Grid"), ("petals", "Blüten", "Blossoms"), ("leaves", "Blätter", "Leaves"), ("scanlines", "Bildzeilen", "Scanlines")].map(|(a, b, c)| o(a, b, c)));
            v
        }
        _ => Vec::new(),
    }
}

/// The current value of `key` in `d` (as [`options`] name it; numbers as text; "" when none
/// of the choices matches: the design's own).
pub fn get(d: &Design, key: &str) -> String {
    let l = &d.look;
    let c = &d.colors;
    match key {
        "mood" => MOODS.iter().find(|m| m.3 == c.background && m.4 == c.surface).map(|m| m.0.to_string()).unwrap_or_default(),
        "accent" | "c.accent" => design::hex(c.accent),
        "paper" | "c.paper" => design::hex(c.paper),
        "c.background" => design::hex(c.background),
        "c.surface" => design::hex(c.surface),
        "c.text" => design::hex(c.text),
        "c.muted" => design::hex(c.muted),
        "c.border" => design::hex(c.border),
        "corners" => CORNERS.iter().find(|x| x.3 == l.shape.corner && x.4 == d.radius).or_else(|| CORNERS.iter().find(|x| x.3 == l.shape.corner && x.3 != Corner::Round)).map(|x| x.0.to_string()).unwrap_or_default(),
        "heading_font" => l.fonts.heading.id().into(),
        "body_font" => l.fonts.body.id().into(),
        "label_font" => l.fonts.label.id().into(),
        "label_case" => l.fonts.label_case.id().into(),
        "text_size" => format!("{}", (l.fonts.scale * 100.0).round()),
        "bar_form" => l.bar.form.id().into(),
        "border" => format!("{}", l.shape.border.round()),
        "lines" => l.shape.line.id().into(),
        "shadow" => match l.shape.shadow {
            Shadow::None => "none",
            Shadow::Soft => "soft",
            Shadow::Hard { .. } => "hard",
        }
        .into(),
        "icons" => ICONS.iter().find(|i| i.4 == l.icons.style && (i.4 != IconStyle::Line || (i.3 - l.icons.stroke).abs() < 0.05)).map(|i| i.0.to_string()).unwrap_or_default(),
        "icon_stroke" => format!("{:.1}", l.icons.stroke),
        "motion" => l.motion.id().into(),
        "sounds" => l.sounds.id().into(),
        "choices" => l.choices.id().into(),
        "fill" => d.fill.id().into(),
        "glass" => format!("{}", (l.glass * 100.0).round()),
        "pen_picture" => l.pen.id().into(),
        "backdrop" => l.backdrop.as_ref().map(|b| b.kind.id()).unwrap_or("plain").into(),
        "backdrop_step" => format!("{}", l.backdrop.as_ref().map(|b| b.step).unwrap_or(24.0).round()),
        "decor" => d.decor.first().map(|x| x.kind.id()).unwrap_or("none").into(),
        "greeting" => if l.greeting { "1" } else { "0" }.into(),
        "radius_buttons" => format!("{}", d.radius[0].round()),
        "radius_cards" => format!("{}", d.radius[1].round()),
        "radius_panels" => format!("{}", d.radius[2].round()),
        "words" => l.words.de.len().to_string(),
        _ => String::new(),
    }
}

/// What a row shows for `key` ("1 px", "Keiner", "Deutsch").
pub fn shown(d: &Design, key: &str, en: bool) -> String {
    let v = get(d, key);
    if key == "words" {
        let n = d.look.words.de.len();
        return match (n, en) {
            (0, false) => "n0tes".into(),
            (0, true) => "n0te's".into(),
            (n, false) => format!("{n} eigene"),
            (n, true) => format!("{n} own"),
        };
    }
    if let Some(c) = control(key) {
        if let Kind::Slider { .. } = c.kind {
            return format!("{v} {}", c.unit);
        }
    }
    match options(key).into_iter().find(|x| x.value == v) {
        Some(x) => if en { x.en } else { x.de },
        None if v.is_empty() => (if en { "Own" } else { "Eigen" }).into(),
        None => v,
    }
}

/// Colours that follow from the main four when they change: surface steps, border, muted text,
/// the accent's text.
fn derive(c: &mut Colors) {
    c.surface_2 = mix(c.surface, c.text, 0.07);
    c.muted = mix(c.text, c.background, 0.45);
    c.on_accent = on(c.accent);
}

fn on(accent: u32) -> u32 {
    if contrast(0xFFFFFF, accent) >= contrast(0x111111, accent) { 0xFFFFFF } else { 0x111111 }
}

/// The copy with `key` set to `value` (unknown keys or values: unchanged). Colours aren't
/// checked here: see [`problems`].
pub fn set(d: &Design, key: &str, value: &str) -> Design {
    let mut d = d.clone();
    let num = value.trim().replace(',', ".").parse::<f32>().ok();
    let l = &mut d.look;
    match key {
        "mood" => {
            if let Some(m) = MOODS.iter().find(|m| m.0 == value) {
                let c = &mut d.colors;
                c.background = m.3;
                c.surface = m.4;
                c.border = m.5;
                c.text = m.6;
                derive(c);
                d.dark = luminance(c.background) < 0.35;
            }
        }
        "accent" | "c.accent" => {
            if let Some(v) = design::parse_color(value) {
                d.colors.accent = v;
                d.colors.on_accent = on(v);
            }
        }
        "paper" | "c.paper" => {
            if let Some(v) = design::parse_color(value) {
                d.colors.paper = v;
            }
        }
        "c.background" | "c.surface" | "c.text" | "c.muted" | "c.border" => {
            if let Some(v) = design::parse_color(value) {
                let c = &mut d.colors;
                match key {
                    "c.background" => c.background = v,
                    "c.surface" => {
                        c.surface = v;
                        c.surface_2 = mix(v, c.text, 0.07);
                    }
                    "c.text" => c.text = v,
                    "c.muted" => c.muted = v,
                    _ => c.border = v,
                }
                d.dark = luminance(c.background) < 0.35;
            }
        }
        "corners" => {
            if let Some(x) = CORNERS.iter().find(|x| x.0 == value) {
                l.shape.corner = x.3;
                d.radius = x.4;
            }
        }
        "heading_font" => {
            if let Some(f) = Font::parse(value) {
                l.fonts.heading = f;
                l.fonts.heading_case = if f == Font::Dot { Case::Lower } else { Case::Keep };
            }
        }
        "body_font" => {
            if let Some(f) = Font::parse(value).filter(|f| f.reads_long()) {
                l.fonts.body = f;
            }
        }
        "label_font" => {
            if let Some(f) = Font::parse(value).filter(|f| *f != Font::Fraktur) {
                l.fonts.label = f;
            }
        }
        "label_case" => {
            if let Some(c) = Case::parse(value) {
                l.fonts.label_case = c;
            }
        }
        "text_size" => {
            if let Some(n) = num {
                l.fonts.scale = (n / 100.0).clamp(look::MIN_SCALE, look::MAX_SCALE);
            }
        }
        "bar_form" => {
            if let Some(f) = BarForm::parse(value) {
                l.bar.form = f;
                if f == BarForm::Pill && l.bar.labels == look::BarLabels::Words {
                    l.bar.labels = look::BarLabels::Both;
                }
            }
        }
        "border" => {
            if let Some(n) = num {
                l.shape.border = n.clamp(0.0, look::MAX_BORDER);
                if n > 0.0 && d.fill == design::Fill::Tonal {
                    d.fill = design::Fill::Outline;
                }
            }
        }
        "lines" => {
            if let Some(v) = Line::parse(value) {
                l.shape.line = v;
                if l.shape.border <= 0.0 {
                    l.shape.border = 1.0;
                }
            }
        }
        "shadow" => {
            l.shape.shadow = match value {
                "none" => Shadow::None,
                "soft" => Shadow::Soft,
                "hard" => Shadow::Hard { dx: 5.0, dy: 5.0, color: if d.dark { 0x000000 } else { mix(d.colors.text, 0x000000, 0.3) } },
                _ => l.shape.shadow,
            };
            d.shadows = l.shape.shadow == Shadow::Soft;
        }
        "icons" => {
            if let Some(i) = ICONS.iter().find(|i| i.0 == value) {
                l.icons.stroke = i.3;
                l.icons.style = i.4;
            }
        }
        "icon_stroke" => {
            if let Some(n) = num {
                l.icons.stroke = n.clamp(look::MIN_STROKE, look::MAX_STROKE);
            }
        }
        "motion" => {
            if let Some(m) = Motion::parse(value) {
                l.motion = m;
            }
        }
        "sounds" => {
            if let Some(s) = Sounds::parse(value) {
                l.sounds = s;
            }
        }
        "choices" => {
            if let Some(c) = Choices::parse(value) {
                l.choices = c;
            }
        }
        "fill" => {
            d.fill = match value {
                "outline" => design::Fill::Outline,
                "tonal" => design::Fill::Tonal,
                "rule" => design::Fill::Rule,
                _ => d.fill,
            };
        }
        "glass" => {
            if let Some(n) = num {
                l.glass = (n / 100.0).clamp(0.0, look::MAX_GLASS);
            }
        }
        "pen_picture" => {
            if let Some(p) = PenPicture::parse(value) {
                l.pen = p;
            }
        }
        "backdrop" => match BackdropKind::from_id(value) {
            Some(BackdropKind::Plain) => l.backdrop = None,
            Some(kind) => {
                let step = l.backdrop.as_ref().map(|b| b.step).unwrap_or(24.0);
                // A pattern of its own colours only where the kind wants them (wood, blots).
                let colors = match kind {
                    BackdropKind::Wood => vec![0xCFA577, 0xB58658],
                    BackdropKind::Blots | BackdropKind::Picture => vec![mix(d.colors.accent, d.colors.background, 0.3), mix(0x78BEDC, d.colors.background, 0.3), mix(0xB4CD82, d.colors.background, 0.3)],
                    BackdropKind::Gradient => vec![d.colors.background, mix(d.colors.background, d.colors.accent, 0.28)],
                    _ => vec![],
                };
                l.backdrop = Some(Backdrop { kind, colors, step });
            }
            None => {}
        },
        "backdrop_step" => {
            if let (Some(n), Some(b)) = (num, l.backdrop.as_mut()) {
                b.step = n.clamp(look::MIN_STEP, look::MAX_STEP);
            }
        }
        "decor" => {
            d.decor = match DecorKind::from_id(value) {
                Some(kind) => vec![Decor { kind, colors: Vec::new(), amount: 0.5 }],
                None => Vec::new(),
            };
        }
        "greeting" => l.greeting = matches!(value, "1" | "true" | "on"),
        "radius_buttons" | "radius_cards" | "radius_panels" => {
            if let Some(n) = num {
                let i = match key {
                    "radius_buttons" => 0,
                    "radius_cards" => 1,
                    _ => 2,
                };
                d.radius[i] = n.clamp(0.0, design::MAX_RADIUS);
                if l.shape.corner == Corner::Square && n > 0.0 {
                    l.shape.corner = Corner::Round;
                }
            }
        }
        _ => {}
    }
    d
}

/// The copy with the word for `key` set in German or English ("" gives n0te's word back).
pub fn set_word(d: &Design, key: &str, english: bool, word: &str) -> Design {
    let mut d = d.clone();
    if !look::WORDS.iter().any(|w| w.0 == key) {
        return d;
    }
    let w: String = word.trim().chars().filter(|c| !c.is_control()).take(look::MAX_WORD).collect();
    let map = if english { &mut d.look.words.en } else { &mut d.look.words.de };
    if w.is_empty() {
        map.remove(key);
    } else {
        map.insert(key.to_string(), w);
    }
    d
}

/// A copy of `d` to work on: a free id, "<name> (eigen)", not built in, by "ich".
pub fn copy_of(d: &Design, user: &[Design], english: bool) -> Design {
    let mut c = d.clone();
    let suffix = if english { " (own)" } else { " (eigen)" };
    let base: String = d.name.trim_end_matches(" (eigen)").trim_end_matches(" (own)").chars().take(design::MAX_NAME - suffix.chars().count()).collect();
    c.name = format!("{base}{suffix}");
    if !d.name_en.is_empty() {
        let base_en: String = d.name_en.trim_end_matches(" (own)").chars().take(design::MAX_NAME - 6).collect();
        c.name_en = format!("{base_en} (own)");
    }
    c.builtin = false;
    c.id = design::slug(&c.name);
    if c.id.is_empty() {
        c.id = "eigenes-design".into();
    }
    c.id = design::free_id(&c, user);
    // A copy of a copy keeps the name it was given, so its id is the same: still a new one.
    if c.id == d.id {
        c.id = design::free_id(&Design { name: format!("{}-", c.name), ..c.clone() }, user);
        let mut n = 2;
        while c.id == d.id || user.iter().any(|u| u.id == c.id) || design::builtins().iter().any(|b| b.id == c.id) {
            c.id = format!("{}-{n}", design::slug(&c.name));
            n += 1;
        }
    }
    c
}

/// Hard-to-read colours of the copy: (errors, warnings), as on import.
pub fn problems(d: &Design) -> (Vec<Problem>, Vec<Problem>) {
    design::legibility(&d.colors)
}

/// The copy made readable ([`design::make_legible`]), what is on told from what is off.
pub fn fix(d: &Design) -> Design {
    let mut d = d.clone();
    d.colors = design::tell_on_from_off(design::make_legible(d.colors), d.look.glass > 0.0);
    d.dark = luminance(d.colors.background) < 0.35;
    d
}

// --- Überrasch mich ------------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn unit(&mut self) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0
    }
}

/// A colour from hue (0 … 360), saturation and lightness (0 … 1).
pub fn hsl(h: f32, s: f32, l: f32) -> u32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let ch = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(r) << 16) | (ch(g) << 8) | ch(b)
}

/// "Überrasch mich": a new look for the copy from `seed` — a harmonious palette (a hue, its
/// ground light or dark), corners, faces, lines, icons, a backdrop, motion. Always readable.
pub fn surprise(d: &Design, seed: u64) -> Design {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..3 {
        r.next();
    }
    let mut d = d.clone();
    let hue = r.unit() * 360.0;
    let dark = r.below(2) == 0;
    let c = &mut d.colors;
    if dark {
        c.background = hsl(hue, 0.35, 0.07 + 0.05 * r.unit());
        c.surface = hsl(hue, 0.30, 0.13);
        c.border = hsl(hue, 0.25, 0.25);
        c.text = hsl(hue, 0.15, 0.94);
    } else {
        c.background = hsl(hue, 0.35, 0.90 + 0.05 * r.unit());
        c.surface = hsl(hue, 0.4, 0.98);
        c.border = hsl(hue, 0.2, 0.80);
        c.text = hsl(hue, 0.3, 0.12);
    }
    // The accent: the hue's complement or a neighbour, strong.
    let shift = [180.0, 150.0, 210.0, 30.0, -30.0][r.below(5)];
    c.accent = hsl(hue + shift, 0.7 + 0.2 * r.unit(), if dark { 0.6 } else { 0.45 });
    c.paper = if r.below(3) == 0 { hsl(hue, 0.5, 0.97) } else { 0xFFFFFF };
    derive(c);
    d.dark = dark;
    let corner = CORNERS[r.below(CORNERS.len())];
    d.look.shape.corner = corner.3;
    d.radius = corner.4;
    d.look.shape.border = [0.0, 1.0, 1.0, 2.0, 3.0][r.below(5)];
    d.look.shape.line = [Line::Solid, Line::Solid, Line::Double, Line::Dashed, Line::Hand][r.below(5)];
    d.look.shape.shadow = [Shadow::None, Shadow::Soft, Shadow::Hard { dx: 4.0, dy: 4.0, color: 0x000000 }][r.below(3)];
    d.shadows = d.look.shape.shadow == Shadow::Soft;
    d.fill = [design::Fill::Outline, design::Fill::Tonal, design::Fill::Rule][r.below(3)];
    let heading = FACES[r.below(FACES.len())].0;
    d.look.fonts.heading = heading;
    d.look.fonts.heading_case = if heading == Font::Dot { Case::Lower } else { Case::Keep };
    let readable: Vec<Font> = FACES.iter().map(|f| f.0).filter(|f| f.reads_long()).collect();
    d.look.fonts.body = if r.below(2) == 0 { Font::Grotesk } else { readable[r.below(readable.len())] };
    d.look.fonts.label = if r.below(2) == 0 { d.look.fonts.body } else { heading };
    if d.look.fonts.label == Font::Fraktur {
        d.look.fonts.label = Font::Grotesk;
    }
    d.look.fonts.label_case = if d.look.fonts.label == Font::Mono || d.look.fonts.label == Font::Pixel { Case::Upper } else { Case::Keep };
    let icons = ICONS[r.below(ICONS.len())];
    d.look.icons.stroke = icons.3;
    d.look.icons.style = icons.4;
    d.look.motion = Motion::ALL[r.below(4)];
    let kinds = [BackdropKind::Plain, BackdropKind::Lines, BackdropKind::Grid, BackdropKind::Dots, BackdropKind::Gradient, BackdropKind::Paper, BackdropKind::Blots];
    d = set(&d, "backdrop", kinds[r.below(kinds.len())].id());
    d.look.choices = if r.below(2) == 0 { Choices::Fields } else { Choices::Text };
    fix(&d)
}

// --- Farben aus einem Foto -----------------------------------------------------------------------

/// The main colours of a picture (RGBA, `w` × `h`): up to six, the most common first (a small
/// k-means over a sample of the pixels, transparent ones left out).
pub fn palette(rgba: &[u8], w: u32, h: u32) -> Vec<u32> {
    let n = (w as usize * h as usize).min(rgba.len() / 4);
    if n == 0 {
        return Vec::new();
    }
    // About 4000 pixels, evenly spread.
    let stride = (n / 4000).max(1);
    let px: Vec<[f32; 3]> = (0..n).step_by(stride).filter(|i| rgba[i * 4 + 3] > 127).map(|i| [rgba[i * 4] as f32, rgba[i * 4 + 1] as f32, rgba[i * 4 + 2] as f32]).collect();
    if px.is_empty() {
        return Vec::new();
    }
    let k = 6.min(px.len());
    // Start from pixels far apart (k-means++ without the randomness).
    let mut centres: Vec<[f32; 3]> = vec![px[px.len() / 2]];
    let d2 = |a: &[f32; 3], b: &[f32; 3]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2);
    while centres.len() < k {
        let far = px.iter().max_by(|a, b| {
            let da = centres.iter().map(|c| d2(a, c)).fold(f32::MAX, f32::min);
            let db = centres.iter().map(|c| d2(b, c)).fold(f32::MAX, f32::min);
            da.total_cmp(&db)
        });
        match far {
            Some(f) if centres.iter().all(|c| d2(f, c) > 1.0) => centres.push(*f),
            _ => break,
        }
    }
    let mut counts = vec![0usize; centres.len()];
    for _ in 0..8 {
        let mut sums = vec![[0.0_f32; 3]; centres.len()];
        counts = vec![0; centres.len()];
        for p in &px {
            let (i, _) = centres.iter().enumerate().map(|(i, c)| (i, d2(p, c))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
            counts[i] += 1;
            for j in 0..3 {
                sums[i][j] += p[j];
            }
        }
        for (i, c) in centres.iter_mut().enumerate() {
            if counts[i] > 0 {
                *c = [sums[i][0] / counts[i] as f32, sums[i][1] / counts[i] as f32, sums[i][2] / counts[i] as f32];
            }
        }
    }
    let mut out: Vec<(usize, u32)> = centres
        .iter()
        .zip(&counts)
        .filter(|(_, n)| **n > 0)
        .map(|(c, n)| (*n, ((c[0].round() as u32) << 16) | ((c[1].round() as u32) << 8) | c[2].round() as u32))
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, c)| c).collect()
}

/// How colourful a colour is (0 grey … 1).
fn chroma(c: u32) -> f32 {
    let (r, g, b) = (((c >> 16) & 0xFF) as f32, ((c >> 8) & 0xFF) as f32, (c & 0xFF) as f32);
    (r.max(g).max(b) - r.min(g).min(b)) / 255.0
}

/// The copy in a picture's colours: the most common one as the ground (light or dark as it is),
/// the most colourful as the signal, the rest derived; then made readable.
pub fn from_palette(d: &Design, pal: &[u32]) -> Design {
    let Some(&ground) = pal.first() else { return d.clone() };
    let mut d = d.clone();
    let dark = luminance(ground) < 0.35;
    let c = &mut d.colors;
    c.background = ground;
    c.surface = if dark { mix(ground, 0xFFFFFF, 0.08) } else { mix(ground, 0xFFFFFF, 0.55) };
    c.border = mix(ground, if dark { 0xFFFFFF } else { 0x000000 }, 0.2);
    c.text = if dark { mix(0xFFFFFF, ground, 0.08) } else { mix(0x000000, ground, 0.12) };
    let accent = pal.iter().skip(1).copied().max_by(|a, b| (chroma(*a) * contrast(*a, ground)).total_cmp(&(chroma(*b) * contrast(*b, ground))));
    c.accent = accent.unwrap_or(mix(ground, if dark { 0xFFFFFF } else { 0x000000 }, 0.6));
    derive(c);
    d.dark = dark;
    if let Some(b) = d.look.backdrop.as_mut() {
        if matches!(b.kind, BackdropKind::Blots | BackdropKind::Gradient | BackdropKind::Picture) {
            b.colors = pal.iter().skip(1).take(3).copied().collect();
        }
    }
    fix(&d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing() -> Design {
        design::builtins()[0].clone()
    }

    #[test]
    fn every_part_has_controls_and_every_control_its_choices() {
        for p in Part::ALL {
            assert!(!controls(p, false).is_empty(), "{p:?} Einfach");
            assert!(controls(p, true).len() >= controls(p, false).len());
            assert_eq!(Part::from_id(p.id()), Some(p));
        }
        // r4/Werkstatt4: Überall shows these, in this order.
        let keys: Vec<&str> = controls(Part::Everywhere, false).iter().map(|c| c.key).collect();
        assert_eq!(keys, ["mood", "accent", "corners", "heading_font", "bar_form", "border", "shadow", "icons", "words", "motion"]);
        for c in CONTROLS {
            match c.kind {
                Kind::Segments | Kind::Swatches | Kind::List => assert!(options(c.key).len() >= 2, "{}", c.key),
                _ => assert!(options(c.key).is_empty(), "{}", c.key),
            }
        }
        let mut keys: Vec<&str> = CONTROLS.iter().map(|c| c.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), CONTROLS.len(), "keys are unique");
    }

    #[test]
    fn every_choice_is_set_and_read_back() {
        let d = nothing();
        for c in CONTROLS {
            for x in options(c.key) {
                let e = set(&d, c.key, &x.value);
                if c.key == "mood" {
                    assert_eq!(get(&e, c.key), x.value, "{}={}", c.key, x.value);
                    continue;
                }
                assert_eq!(get(&e, c.key), x.value, "{}={}", c.key, x.value);
                // Every edit still writes a file that reads back the same.
                let back = design::parse_lenient(&design::to_json(&e)).expect("reads").design;
                assert_eq!(get(&back, c.key), x.value, "{} written", c.key);
            }
        }
        let e = set(&d, "text_size", "120");
        assert_eq!((e.look.fonts.scale, shown(&e, "text_size", false)), (1.2, "120 %".to_string()));
        assert_eq!(shown(&set(&d, "border", "1"), "border", false), "1 px");
        assert_eq!(shown(&d, "shadow", false), "Keiner");
        assert_eq!(set(&d, "body_font", "pixel").look.fonts.body, d.look.fonts.body, "never pixels for running text");
        assert_eq!(set(&d, "nonsense", "1"), d);
    }

    #[test]
    fn words_are_renamed_and_given_back() {
        let d = set_word(&nothing(), "rename", false, "  Umtaufen ");
        assert_eq!(d.look.word("rename", false), "Umtaufen");
        assert_eq!(shown(&d, "words", false), "1 eigene");
        assert_eq!(set_word(&d, "rename", false, "").look.word("rename", false), "Umbenennen");
        assert_eq!(set_word(&d, "explode", false, "Bumm"), d, "only the keys a design may rename");
        assert_eq!(set_word(&d, "rename", true, &"x".repeat(60)).look.word("rename", true).chars().count(), look::MAX_WORD);
    }

    #[test]
    fn the_copy_never_replaces_the_original() {
        let n = nothing();
        let c = copy_of(&n, &[], false);
        assert_eq!(c.name, "Nothing (eigen)");
        assert!(!c.builtin && c.id != n.id && !design::builtins().iter().any(|b| b.id == c.id));
        let again = copy_of(&c, std::slice::from_ref(&c), false);
        assert_ne!(again.id, c.id, "a copy of a copy is another file");
        assert_eq!(again.name, "Nothing (eigen)");
    }

    #[test]
    fn unreadable_edits_are_reported_and_fixed() {
        let d = set(&nothing(), "c.text", "#050505");
        let (errors, _) = problems(&d);
        assert!(errors.iter().any(|p| p.field == "colors.text"));
        assert!(problems(&fix(&d)).0.is_empty());
        // A mood keeps everything readable.
        for m in MOODS {
            assert!(problems(&set(&nothing(), "mood", m.0)).0.is_empty(), "{}", m.0);
        }
    }

    #[test]
    fn surprises_are_readable_and_different() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..60 {
            let d = surprise(&nothing(), seed);
            assert!(problems(&d).0.is_empty(), "seed {seed}: {:?}", problems(&d).0);
            assert!(d.look.fonts.body.reads_long());
            assert!(design::parse(&design::to_json(&d)).is_ok(), "seed {seed} writes a valid file");
            seen.insert(d.colors.background);
        }
        assert!(seen.len() > 40, "surprising: {}", seen.len());
        assert_eq!(surprise(&nothing(), 7), surprise(&nothing(), 7));
    }

    #[test]
    fn a_surprise_never_makes_on_look_like_off() {
        let (mut light, mut dark, mut moved) = (0, 0, 0);
        for start in design::builtins().iter().filter(|d| d.id == "nothing" || d.look.glass > 0.0) {
            for seed in 0..3000 {
                let d = surprise(start, seed);
                let glass = d.look.glass > 0.0;
                // The track as designed: the accent has moved, not the track.
                let track = mix(d.colors.surface, d.colors.text, if glass { 0.32 } else { 0.18 });
                assert_eq!(design::off_track(d.colors.surface, d.colors.text, d.colors.accent, d.colors.muted, d.dark, glass), track, "{} {seed}", start.id);
                assert!(contrast(d.colors.accent, track) >= 1.4, "{} {seed}: on {:06x}, off {track:06x}", start.id, d.colors.accent);
                assert!(contrast(d.colors.on_accent, d.colors.accent) >= 3.0 && contrast(d.colors.accent, d.colors.background) >= 1.6);
                assert!(problems(&d).0.is_empty());
                if d.dark { dark += 1 } else { light += 1 }
                moved += usize::from(fix(&Design { colors: Colors { accent: track, ..d.colors }, ..d.clone() }).colors.accent != track);
            }
        }
        assert!(light > 1000 && dark > 1000 && moved == light + dark, "{light} light, {dark} dark, {moved}");
    }

    #[test]
    fn a_photo_gives_its_colours() {
        // Half a dark blue, a third sand, a bit of bright orange.
        let (w, h) = (60u32, 60u32);
        let mut px = Vec::new();
        for i in 0..w * h {
            let c: [u8; 4] = if i < 1800 { [20, 30, 70, 255] } else if i < 3000 { [220, 200, 160, 255] } else { [250, 120, 20, 255] };
            px.extend_from_slice(&c);
        }
        let pal = palette(&px, w, h);
        assert_eq!(pal[0], 0x14_1E_46, "the most common first: {pal:x?}");
        assert!(pal.contains(&0xFA_78_14));
        let d = from_palette(&nothing(), &pal);
        assert_eq!(d.colors.background, 0x14_1E_46);
        assert!(d.dark);
        assert_eq!(d.colors.accent, 0xFA_78_14, "the most colourful one signals");
        assert!(problems(&d).0.is_empty());
        assert!(palette(&[], 0, 0).is_empty());
        assert!(palette(&[0, 0, 0, 0], 1, 1).is_empty(), "transparent pixels don't count");
    }

    #[test]
    fn hsl_makes_the_usual_colours() {
        assert_eq!(hsl(0.0, 1.0, 0.5), 0xFF0000);
        assert_eq!(hsl(120.0, 1.0, 0.5), 0x00FF00);
        assert_eq!(hsl(240.0, 1.0, 0.5), 0x0000FF);
        assert_eq!(hsl(0.0, 0.0, 1.0), 0xFFFFFF);
    }
}
