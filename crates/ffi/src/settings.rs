//! Einstellungen for the Android app (1.0): the areas and every setting with its name, card,
//! help and choices (core `settings_index`), the search with synonyms, the log of changes with
//! undo and "Oft gebraucht" (core `settings_log`), the versions of releases (core `release`) and
//! the pen display (core `pen_picture`). Platform for the index: 1 (core `settings_index::on::ANDROID`).

use n0te_core::look::PenPicture;
use n0te_core::pen_picture as pp;
use n0te_core::settings_index::{self as idx, Area, Kind};
use n0te_core::settings_log::{self, Log};

/// An area of the list on the left.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSettingsArea {
    pub id: String,
    pub name: String,
    /// The heading it stands under ("" for the start page and "Über n0te").
    pub group: String,
    /// A Glyph name in lower case: "home", "laptop", "cloud", "palette", "toolbar", "pen", "hand", "wand", "page", "eye", "globe", "info".
    pub icon: String,
    /// One sentence for the right side while nothing is picked.
    pub about: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSettingsChoice {
    pub value: String,
    pub name: String,
}

/// A setting (or a piece of a page): see core `settings_index::Entry`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSettingsEntry {
    pub key: String,
    pub area: String,
    pub parent: String,
    pub card: String,
    pub name: String,
    pub help: String,
    /// "switch", "segments", "select", "counter", "next", "button", "slider", "text", "block".
    pub kind: String,
    pub choices: Vec<FfiSettingsChoice>,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub unit: String,
    /// "Stift › Seine Tasten".
    pub path: String,
}

fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Switch => "switch",
        Kind::Segments => "segments",
        Kind::Select => "select",
        Kind::Counter => "counter",
        Kind::Next => "next",
        Kind::Button => "button",
        Kind::Slider => "slider",
        Kind::Text => "text",
        Kind::Block => "block",
    }
}

fn entry(e: &idx::Entry, en: bool) -> FfiSettingsEntry {
    FfiSettingsEntry {
        key: e.key.into(),
        area: e.area.id().into(),
        parent: e.parent.into(),
        card: e.card(en).into(),
        name: e.name(en).into(),
        help: e.help(en).into(),
        kind: kind(e.kind).into(),
        choices: e.choices.iter().map(|c| FfiSettingsChoice { value: c.0.into(), name: if en { c.2 } else { c.1 }.into() }).collect(),
        min: e.range.0,
        max: e.range.1,
        step: e.range.2,
        unit: e.unit.into(),
        path: e.path(en),
    }
}

/// The start page and the eleven areas, in order.
#[uniffi::export]
pub fn settings_areas(en: bool) -> Vec<FfiSettingsArea> {
    Area::ALL.iter().map(|a| FfiSettingsArea { id: a.id().into(), name: a.name(en).into(), group: a.group().map(|g| g.name(en)).unwrap_or_default().into(), icon: a.icon().into(), about: a.about(en).into() }).collect()
}

/// The area an id stands for, 0.53's section ids included ("input" → "pen"); "" for none.
#[uniffi::export]
pub fn settings_area_of(id: String) -> String {
    Area::from_id(&id).map(|a| a.id().to_string()).unwrap_or_default()
}

/// Every entry that exists on `platform` (bits of core `settings_index::on`), in screen order:
/// group them by area, parent and card.
#[uniffi::export]
pub fn settings_entries(platform: u8, en: bool) -> Vec<FfiSettingsEntry> {
    idx::ENTRIES.iter().filter(|e| e.exists_on(platform)).map(|e| entry(e, en)).collect()
}

/// A hit: the entry's key and the chars of its name to mark (-1: none).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSettingsHit {
    pub key: String,
    pub mark_start: i32,
    pub mark_end: i32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSettingsHelp {
    pub question: String,
    pub answer: String,
    /// The entry it leads to.
    pub goes: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSettingsFound {
    pub hits: Vec<FfiSettingsHit>,
    pub help: Vec<FfiSettingsHelp>,
}

/// Searches the settings (synonyms, old area names, both languages); `hidden`: keys the app
/// can't show right now.
#[uniffi::export]
pub fn settings_search(query: String, platform: u8, en: bool, hidden: Vec<String>) -> FfiSettingsFound {
    let f = idx::search(&query, platform, en, |e| !hidden.iter().any(|h| h == e.key));
    FfiSettingsFound {
        hits: f.settings.iter().map(|h| FfiSettingsHit { key: h.entry.key.into(), mark_start: h.mark.map_or(-1, |m| m.0 as i32), mark_end: h.mark.map_or(-1, |m| m.1 as i32) }).collect(),
        help: f.help.iter().map(|h| FfiSettingsHelp { question: h.question(en).into(), answer: h.answer(en).into(), goes: h.goes.into() }).collect(),
    }
}

/// What "Oft gebraucht" starts with before anything was changed.
#[uniffi::export]
pub fn settings_often_defaults() -> Vec<String> {
    idx::OFTEN.iter().map(|s| s.to_string()).collect()
}

/// A change of "Zuletzt geändert".
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSettingsChange {
    pub key: String,
    pub old: String,
    pub new: String,
    pub was: String,
    pub now: String,
    pub at: u64,
}

/// The changes kept in `log` (the text the app stores), newest first.
#[uniffi::export]
pub fn settings_log_changes(log: String) -> Vec<FfiSettingsChange> {
    Log::parse(&log).changes.into_iter().map(|c| FfiSettingsChange { key: c.key, old: c.old, new: c.new, was: c.was, now: c.now, at: c.at }).collect()
}

/// `log` with a change recorded (see core `settings_log::Log::record`).
#[uniffi::export]
pub fn settings_log_record(log: String, key: String, old: String, new: String, was: String, now: String, at: u64) -> String {
    let mut l = Log::parse(&log);
    l.record(&key, &old, &new, &was, &now, at);
    l.text()
}

/// `log` without change `i` (undone).
#[uniffi::export]
pub fn settings_log_undo(log: String, i: u32) -> String {
    let mut l = Log::parse(&log);
    l.undo(i as usize);
    l.text()
}

/// "Oft gebraucht": the settings changed most, then the defaults, only those in `available`.
#[uniffi::export]
pub fn settings_often(log: String, available: Vec<String>, n: u32) -> Vec<String> {
    Log::parse(&log).often(|k| available.iter().any(|a| a == k), idx::OFTEN, n as usize)
}

/// "heute", "gestern", "am Montag", "am 12. Dez." (`offset_min`: minutes east of UTC).
#[uniffi::export]
pub fn settings_when(at_ms: u64, now_ms: u64, offset_min: i32, en: bool) -> String {
    settings_log::when(at_ms, now_ms, offset_min, en)
}

/// Whether release version `a` is newer than `b` (tags work too; pre-releases below their release).
#[uniffi::export]
pub fn release_newer(a: String, b: String) -> bool {
    n0te_core::release::newer(&a, &b)
}

/// The version in a tag ("v1.0.0-alpha.1" → "1.0.0-alpha.1"), null without one.
#[uniffi::export]
pub fn release_version_of(tag: String) -> Option<String> {
    n0te_core::release::version_of(&tag)
}

// --- the pen display -------------------------------------------------------------------------

fn picture(p: &str) -> PenPicture {
    match p {
        "plain" => PenPicture::Plain,
        "pencil" => PenPicture::Pencil,
        "pixel" => PenPicture::Pixel,
        "brush" => PenPicture::Brush,
        _ => PenPicture::Dots,
    }
}

/// The display's parts, as [`FfiPenTones`] lists their colours.
fn part_index(p: pp::Part) -> u8 {
    use pp::Part::*;
    match p {
        Off => 0,
        Body => 1,
        Light => 2,
        Shade => 3,
        Tip => 4,
        Cap => 5,
        Band => 6,
        Button1 => 7,
        Button2 => 8,
        Dim => 9,
        Pressure => 10,
        Line => 11,
        Wood => 12,
        Metal => 13,
        Lacquer => 14,
        LacquerLight => 15,
        Rubber => 16,
    }
}

const PARTS: [pp::Part; 17] = {
    use pp::Part::*;
    [Off, Body, Light, Shade, Tip, Cap, Band, Button1, Button2, Dim, Pressure, Line, Wood, Metal, Lacquer, LacquerLight, Rubber]
};

/// The display as dots (pictures "dots" and "pixel"): their centres (px), parts (see
/// [`FfiPenTones`]) and whether each is lit; `step` the grid's.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPenDots {
    pub step: f32,
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    pub parts: Vec<u8>,
    pub lit: Vec<u8>,
}

/// `active`: 0 the tip (or none), 1 and 2 the buttons, 3 the eraser end; `dim`: no pen there.
#[uniffi::export]
pub fn pen_dots(w: f32, h: f32, active: u8, dim: bool, pressure: f32) -> FfiPenDots {
    let (step, dots) = pp::dots(w, h, pp::State { active, dim, pressure });
    FfiPenDots {
        step,
        xs: dots.iter().map(|d| d.x).collect(),
        ys: dots.iter().map(|d| d.y).collect(),
        parts: dots.iter().map(|d| part_index(d.part)).collect(),
        lit: dots.iter().map(|d| u8::from(d.lit)).collect(),
    }
}

/// A shape of a drawn picture ("plain", "pencil", "brush"), in px.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPenShape {
    pub part: u8,
    pub lit: bool,
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    pub fill: bool,
}

#[uniffi::export]
pub fn pen_shapes(picture_id: String, w: f32, h: f32, active: u8, dim: bool) -> Vec<FfiPenShape> {
    pp::shapes(picture(&picture_id), w, h, pp::State { active, dim, pressure: 0.0 })
        .into_iter()
        .map(|s| FfiPenShape { part: part_index(s.part), lit: s.lit, xs: s.pts.iter().map(|p| p.0).collect(), ys: s.pts.iter().map(|p| p.1).collect(), fill: s.fill })
        .collect()
}

/// Whether the picture is drawn in dots ([`pen_dots`]) or as a drawing ([`pen_shapes`]).
#[uniffi::export]
pub fn pen_dotted(picture_id: String) -> bool {
    pp::dotted(picture(&picture_id))
}

/// The pressure as a line along the bottom of a drawn picture: x0, y, x1 (px).
#[uniffi::export]
pub fn pen_pressure_bar(w: f32, h: f32, pressure: f32) -> Vec<f32> {
    let ((x0, y), (x1, _)) = pp::pressure_bar(w, h, pressure);
    vec![x0, y, x1]
}

/// The display's colours (0xRRGGBB) by part index: `unlit[i]`, `lit[i]`, and its ground.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPenTones {
    pub ground: u32,
    pub unlit: Vec<u32>,
    pub lit: Vec<u32>,
}

#[uniffi::export]
pub fn pen_tones(dark: bool, surface: u32, background: u32, text: u32, accent: u32, ink: u32, drawn: bool) -> FfiPenTones {
    let t = pp::Tones::new(dark, surface, background, text, accent, ink, drawn);
    FfiPenTones { ground: t.ground, unlit: PARTS.iter().map(|p| t.of(*p, false)).collect(), lit: PARTS.iter().map(|p| t.of(*p, true)).collect() }
}

/// The display's two words and whether the second is in the accent.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPenWords {
    pub first: String,
    pub second: String,
    pub red: bool,
}

/// `doing`: "waiting", "hovering", "writing", "input" (`n` 1, 2 or 3 the eraser end, doing
/// `action`), "finger", "finger_draws", "mouse".
#[uniffi::export]
pub fn pen_words(doing: String, n: u8, action: String, en: bool) -> FfiPenWords {
    let d = match doing.as_str() {
        "hovering" => pp::Doing::Hovering,
        "writing" => pp::Doing::Writing,
        "input" => pp::Doing::Input(n, &action),
        "finger" => pp::Doing::Finger(false),
        "finger_draws" => pp::Doing::Finger(true),
        "mouse" => pp::Doing::Mouse,
        _ => pp::Doing::Waiting,
    };
    let (first, second, red) = pp::words(d, en);
    FfiPenWords { first, second, red }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_entries_and_search_come_through() {
        let areas = settings_areas(false);
        assert_eq!(areas.len(), 12);
        assert_eq!((areas[0].id.as_str(), areas[5].name.as_str(), areas[5].group.as_str()), ("start", "Stift", "Schreiben"));
        assert_eq!(settings_area_of("input".into()), "pen");
        let all = settings_entries(1, false);
        let b1 = all.iter().find(|e| e.key == "pen_button").unwrap();
        assert_eq!((b1.kind.as_str(), b1.card.as_str(), b1.path.as_str()), ("select", "Seine Tasten", "Stift › Seine Tasten"));
        assert_eq!(b1.choices[0].name, "Radieren");
        assert!(!all.iter().any(|e| e.key == "momentum"), "the laptop's touchpad isn't on the tablet");
        let f = settings_search("radier".into(), 1, false, vec!["scribble_erase".into()]);
        assert_eq!(f.hits[0].key, "pen_eraser_end");
        assert_eq!((f.hits[0].mark_start, f.hits[0].mark_end), (0, 6));
        assert!(!f.hits.iter().any(|h| h.key == "scribble_erase"), "hidden stays hidden");
        assert!(!f.help.is_empty());
    }

    #[test]
    fn the_log_goes_through_text() {
        let t = settings_log_record(String::new(), "web_dark".into(), "0".into(), "1".into(), "Aus".into(), "An".into(), 1000);
        let t = settings_log_record(t, "paper".into(), "grid".into(), "lines".into(), "Kästchen".into(), "Linien".into(), 600_000);
        let c = settings_log_changes(t.clone());
        assert_eq!(c.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), vec!["paper", "web_dark"]);
        let t = settings_log_undo(t, 0);
        assert_eq!(settings_log_changes(t.clone()).len(), 1);
        assert_eq!(settings_often(t, vec!["web_dark".into(), "pen_only".into()], 3), vec!["web_dark", "pen_only"]);
        assert!(release_newer("1.0.0-alpha.1".into(), "0.53.0".into()) && !release_newer("1.0.0-alpha.2".into(), "1.0.0".into()));
    }

    #[test]
    fn the_pen_display_crosses() {
        let d = pen_dots(374.0, 400.0, 1, false, 0.5);
        assert_eq!(d.xs.len(), d.parts.len());
        assert!(d.parts.iter().zip(&d.lit).any(|(p, l)| *p == 7 && *l == 1), "button 1 lit");
        let t = pen_tones(true, 0x141416, 0, 0xF2F2F4, 0xD71921, 0x1E5BD8, false);
        assert_eq!(t.lit[7], 0xD71921);
        assert_eq!(t.unlit.len(), PARTS.len());
        assert!(!pen_shapes("pencil".into(), 374.0, 400.0, 0, false).is_empty());
        assert_eq!(pen_words("input".into(), 1, "erase".into(), false).second, "radiert");
        assert!(pen_dotted("dots".into()) && !pen_dotted("brush".into()));
    }
}
