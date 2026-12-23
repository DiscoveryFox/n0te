//! Leisten for the Android app (see `n0te_core::bars`): the app keeps the bars as their JSON
//! (settings key "bars"), reads them as records to draw ([`bars_view`]) and changes them through
//! the functions here (JSON in, JSON out), so every edit is the core's and fields a newer n0te
//! wrote survive. The drawer's tiles, what a touch can do, the names as drawn, where a dragged
//! bar or button lands, and the finger and pen taps are here too.

use std::sync::Mutex;

use n0te_core::bar_layout::{self as bl, Area, Dragged, Land, View};
use n0te_core::bars::{self, BarDef, Bars, Button, Event, Fit, Pen, Place, Rows, Rule, Situation, Size, Slot, Step, Tab};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiPen {
    /// "FOUNTAIN", "BALLPOINT", "PENCIL", "BRUSH" or "MARKER".
    pub kind: String,
    /// 0xRRGGBB.
    pub color: u32,
    /// Points.
    pub width: f32,
    pub dash: u8,
}

impl From<&Pen> for FfiPen {
    fn from(p: &Pen) -> Self {
        FfiPen { kind: p.kind.clone(), color: p.color, width: p.width, dash: p.dash }
    }
}
impl From<FfiPen> for Pen {
    fn from(p: FfiPen) -> Self {
        Pen { kind: p.kind, color: p.color & 0x00FF_FFFF, width: p.width, dash: p.dash }
    }
}

/// An Ablauf's step: what it is, and as the app shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiStep {
    pub kind: String,
    pub arg: String,
    pub pen: Option<FfiPen>,
    /// "Neue Seite, Cornell" …
    pub name: String,
    /// A core glyph's name.
    pub glyph: String,
}

/// A button behind a Fach.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiInner {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub glyph: String,
    pub pen: Option<FfiPen>,
    pub arg: String,
    pub tap: String,
    pub again: String,
    pub double: String,
    pub hold: String,
    pub pull: String,
}

/// A button of a bar, with what each touch does (the defaults filled in).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiButton {
    pub id: String,
    pub kind: String,
    pub lower: bool,
    /// "s", "m" or "l".
    pub size: String,
    /// Its name under it.
    pub label: bool,
    /// Its own name ("" none).
    pub own_name: String,
    /// The name it shows (its own, its pen's, the kind's).
    pub name: String,
    pub glyph: String,
    pub pen: Option<FfiPen>,
    /// A timer's minutes.
    pub arg: String,
    pub tap: String,
    pub again: String,
    pub double: String,
    pub hold: String,
    pub pull: String,
    pub inner: Vec<FfiInner>,
    pub steps: Vec<FfiStep>,
    /// "Ein Tipp, vier Schritte".
    pub steps_line: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBarDef {
    pub id: String,
    pub name: String,
    pub buttons: Vec<FfiButton>,
    pub colors: u8,
    pub widths: u8,
    /// "top", "bottom", "left", "right", "float".
    pub place: String,
    pub at_x: f32,
    pub at_y: f32,
    /// "auto", "one", "two".
    pub rows: String,
    /// "app", "scroll", "wrap".
    pub fit: String,
    pub folded: bool,
    pub hide_writing: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiRule {
    /// "folder", "presenting", "split", "typing".
    pub when: String,
    pub folder: String,
    pub bar: String,
    pub small: bool,
    /// "Im Ordner Mathe" …
    pub name: String,
    /// "Rechnen", "Schreiben, klein" …
    pub bar_name: String,
    pub glyph: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBars {
    pub bars: Vec<FfiBarDef>,
    /// The bar chosen by hand.
    pub active: String,
    pub rules: Vec<FfiRule>,
}

fn step(s: &Step, all: &Bars, en: bool) -> FfiStep {
    FfiStep { kind: s.kind.clone(), arg: s.arg.clone(), pen: s.pen.as_ref().map(FfiPen::from), name: s.name(all, en), glyph: s.glyph().name() }
}

fn glyph_of(b: &Button) -> String {
    b.kind().map_or_else(|| "SETTINGS".to_string(), |k| k.glyph.name())
}

fn button(b: &Button, all: &Bars, en: bool) -> FfiButton {
    FfiButton {
        id: b.id.clone(),
        kind: b.kind.clone(),
        lower: b.lower,
        size: b.size.key().into(),
        label: b.label,
        own_name: b.name.clone(),
        name: b.name(en),
        glyph: glyph_of(b),
        pen: b.pen.as_ref().map(FfiPen::from),
        arg: b.arg.clone(),
        tap: b.action(Event::Tap).into(),
        again: b.action(Event::Again).into(),
        double: b.action(Event::Double).into(),
        hold: b.action(Event::Hold).into(),
        pull: b.action(Event::Pull).into(),
        inner: b.inner.iter().map(|i| FfiInner { id: i.id.clone(), kind: i.kind.clone(), name: i.name(en), glyph: glyph_of(i), pen: i.pen.as_ref().map(FfiPen::from), arg: i.arg.clone(), tap: i.action(Event::Tap).into(), again: i.action(Event::Again).into(), double: i.action(Event::Double).into(), hold: i.action(Event::Hold).into(), pull: i.action(Event::Pull).into() }).collect(),
        steps: b.steps.iter().map(|s| step(s, all, en)).collect(),
        steps_line: b.steps_line(en),
    }
}

fn bar_def(d: &BarDef, all: &Bars, en: bool) -> FfiBarDef {
    FfiBarDef {
        id: d.id.clone(),
        name: d.name.clone(),
        buttons: d.buttons.iter().map(|b| button(b, all, en)).collect(),
        colors: d.colors,
        widths: d.widths,
        place: d.place.key().into(),
        at_x: d.at[0],
        at_y: d.at[1],
        rows: d.rows.key().into(),
        fit: d.fit.key().into(),
        folded: d.folded,
        hide_writing: d.hide_writing,
    }
}

fn read(json: &str) -> Bars {
    Bars::parse(json).unwrap_or_default()
}

/// The bars changed by `f`, as JSON.
fn with(json: &str, f: impl FnOnce(&mut Bars)) -> String {
    let mut b = read(json);
    f(&mut b);
    b.json()
}

fn with_bar(json: &str, bar: &str, f: impl FnOnce(&mut BarDef)) -> String {
    with(json, |b| {
        if let Some(d) = b.bar_mut(bar) {
            f(d);
        }
    })
}

/// The bars from the settings: `json` (key "bars") when readable, else the old line (key
/// "toolbar") migrated, else the bar n0te comes with.
#[uniffi::export]
pub fn bars_load(json: Option<String>, old: Option<String>) -> String {
    Bars::load(json.as_deref(), old.as_deref()).json()
}

/// The bars as the person's other devices get them (which one is in use stays here).
#[uniffi::export]
pub fn bars_shared(json: String) -> String {
    read(&json).shared()
}

/// The bars chosen on another device, the one in use here kept; None: not readable.
#[uniffi::export]
pub fn bars_taken(json: String, from: String) -> Option<String> {
    read(&json).taken(&from).map(|b| b.json())
}

/// The bars to draw.
#[uniffi::export]
pub fn bars_view(json: String, en: bool) -> FfiBars {
    let b = read(&json);
    FfiBars {
        bars: b.bars.iter().map(|d| bar_def(d, &b, en)).collect(),
        active: b.active().id.clone(),
        rules: b.rules.iter().map(|r| FfiRule { when: r.when.clone(), folder: r.folder.clone(), bar: r.bar.clone(), small: r.small, name: r.name(en), bar_name: r.bar_name(&b, en), glyph: r.glyph().name() }).collect(),
    }
}

/// The bar in use as the old line (key "toolbar"), for older n0te versions.
#[uniffi::export]
pub fn bars_legacy(json: String) -> String {
    read(&json).active().legacy().text()
}

/// What bar `bar` shows, row by row: button ids, "text_tools" while typing. `has`: the kinds the
/// app has here; `two`: the upper and the lower row.
#[uniffi::export]
pub fn bars_rows(json: String, bar: String, has: Vec<String>, two: bool, texting: bool) -> Vec<Vec<String>> {
    let b = read(&json);
    let Some(d) = b.bar(&bar) else { return Vec::new() };
    d.rows(|x| has.iter().any(|h| *h == x.kind), two, texting).into_iter().map(|r| r.iter().map(|s: &Slot<'_>| s.id().to_string()).collect()).collect()
}

/// The bar a situation shows (core `Bars::pick`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiPicked {
    pub bar: String,
    pub small: bool,
    pub text_tools: bool,
}

#[uniffi::export]
pub fn bars_pick(json: String, folder: String, presenting: bool, split: bool, typing: bool) -> FfiPicked {
    let b = read(&json);
    let p = b.pick(&Situation { folder: &folder, presenting, split, typing });
    FfiPicked { bar: b.bars[p.bar].id.clone(), small: p.small, text_tools: p.text_tools }
}

/// The bars with a button inserted, and its id.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiInserted {
    pub json: String,
    pub id: String,
}

/// A button of `kind` (with `pen`) dropped into gap `k` of `row` (the row's ids as shown; `lower`:
/// the row it goes in when the bar shows two, None: as its neighbour).
#[uniffi::export]
pub fn bars_insert(json: String, bar: String, row: Vec<String>, k: u32, lower: Option<bool>, kind: String, pen: Option<FfiPen>, en: bool) -> FfiInserted {
    let mut id = String::new();
    let json = with_bar(&json, &bar, |d| {
        let b = bars::fresh(&kind, pen.map(Pen::from), n0te_core::settings_index::on::ANDROID, en);
        let r: Vec<&str> = row.iter().map(String::as_str).collect();
        id = d.insert(&r, k as usize, lower, b);
    });
    FfiInserted { json, id }
}

/// Button `id` moved into gap `k` of `row` (counted with it still where it is).
#[uniffi::export]
pub fn bars_move(json: String, bar: String, id: String, row: Vec<String>, k: u32, lower: Option<bool>) -> String {
    with_bar(&json, &bar, |d| {
        let r: Vec<&str> = row.iter().map(String::as_str).collect();
        d.move_to(&id, &r, k as usize, lower);
    })
}

/// Whether button `id` can't be taken out (back; ⚙ while the outline isn't in the bar).
#[uniffi::export]
pub fn bars_stays(json: String, bar: String, id: String) -> bool {
    Bars::parse(&json).and_then(|b| b.bar(&bar).map(|d| d.stays(&id))).unwrap_or(false)
}

/// Button `id` taken out (unless it stays, [`bars_stays`]).
#[uniffi::export]
pub fn bars_remove(json: String, bar: String, id: String) -> String {
    with_bar(&json, &bar, |d| {
        d.remove(&id);
    })
}

/// A second button like `id` beside it ("Verdoppeln").
#[uniffi::export]
pub fn bars_duplicate(json: String, bar: String, id: String) -> String {
    with_bar(&json, &bar, |d| {
        d.duplicate(&id);
    })
}

/// What touch `event` ("tap", "again", "double", "hold", "pull") does on button `id`.
#[uniffi::export]
pub fn bars_set_action(json: String, bar: String, id: String, event: String, action: String) -> String {
    with_bar(&json, &bar, |d| {
        if let Some(e) = Event::from_key(&event) {
            d.set_action(&id, e, &action);
        }
    })
}

/// Button `id`'s size, name below, own name, pen, timer minutes (None: as it is).
#[uniffi::export]
pub fn bars_set_button(json: String, bar: String, id: String, size: Option<String>, label: Option<bool>, name: Option<String>, pen: Option<FfiPen>, arg: Option<String>, lower: Option<bool>) -> String {
    with_bar(&json, &bar, |d| {
        d.edit(&id, |b| {
            if let Some(l) = lower {
                b.lower = l;
            }
            if let Some(s) = size {
                b.size = Size::from_key(&s);
            }
            if let Some(l) = label {
                b.label = l;
            }
            if let Some(n) = name {
                b.name = n.trim().to_string();
            }
            if let Some(p) = pen {
                b.pen = Some(p.into());
            }
            if let Some(a) = arg {
                b.arg = a;
            }
        });
    })
}

/// Pen button `id` draws with the pen in use again (no pen of its own), unless that one stands in
/// the bar already.
#[uniffi::export]
pub fn bars_clear_pen(json: String, bar: String, id: String) -> String {
    with_bar(&json, &bar, |d| {
        if !d.holds("pen") {
            d.edit(&id, |b| b.pen = None);
        }
    })
}

/// Step `k` of Ablauf `flow` changed.
#[uniffi::export]
pub fn bars_set_step(json: String, bar: String, flow: String, k: u32, arg: String, pen: Option<FfiPen>) -> String {
    with_bar(&json, &bar, |d| {
        d.edit(&flow, |b| {
            if let Some(s) = b.steps.get_mut(k as usize) {
                s.arg = arg;
                s.pen = pen.map(Pen::from);
            }
        })
    })
}

/// A button of `kind` (with `pen`) into Fach `fach`.
#[uniffi::export]
pub fn bars_add_inner(json: String, bar: String, fach: String, kind: String, pen: Option<FfiPen>) -> String {
    with_bar(&json, &bar, |d| {
        let mut b = Button::new("", &kind);
        b.pen = pen.map(Pen::from);
        d.add_inner(&fach, b);
    })
}

#[uniffi::export]
pub fn bars_remove_inner(json: String, bar: String, fach: String, inner: String) -> String {
    with_bar(&json, &bar, |d| d.remove_inner(&fach, &inner))
}

/// A step into Ablauf `flow`.
#[uniffi::export]
pub fn bars_add_step(json: String, bar: String, flow: String, kind: String, arg: String, pen: Option<FfiPen>) -> String {
    with_bar(&json, &bar, |d| {
        d.add_step(&flow, Step { pen: pen.map(Pen::from), ..Step::new(&kind, &arg) });
    })
}

#[uniffi::export]
pub fn bars_remove_step(json: String, bar: String, flow: String, k: u32) -> String {
    with_bar(&json, &bar, |d| d.remove_step(&flow, k as usize))
}

#[uniffi::export]
pub fn bars_move_step(json: String, bar: String, flow: String, k: u32, to: u32) -> String {
    with_bar(&json, &bar, |d| d.move_step(&flow, k as usize, to as usize))
}

/// What a bar is like (None: as it is).
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct FfiBarSet {
    pub name: Option<String>,
    pub place: Option<String>,
    pub at_x: Option<f32>,
    pub at_y: Option<f32>,
    pub rows: Option<String>,
    pub fit: Option<String>,
    pub folded: Option<bool>,
    pub hide_writing: Option<bool>,
    pub colors: Option<u8>,
    pub widths: Option<u8>,
}

#[uniffi::export]
pub fn bars_set_bar(json: String, bar: String, set: FfiBarSet) -> String {
    with_bar(&json, &bar, |d| {
        if let Some(n) = set.name.filter(|n| !n.trim().is_empty()) {
            d.name = n.trim().to_string();
        }
        if let Some(p) = set.place {
            d.place = Place::from_key(&p);
        }
        if let (Some(x), Some(y)) = (set.at_x, set.at_y) {
            d.at = [x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)];
        }
        if let Some(r) = set.rows {
            d.rows = Rows::from_key(&r);
        }
        if let Some(f) = set.fit {
            d.fit = Fit::from_key(&f);
        }
        if let Some(f) = set.folded {
            d.folded = f;
        }
        if let Some(h) = set.hide_writing {
            d.hide_writing = h;
        }
        if let Some(c) = set.colors {
            d.colors = c.clamp(1, n0te_core::toolbar::MAX_COLORS);
        }
        if let Some(w) = set.widths {
            d.widths = w.clamp(1, n0te_core::toolbar::MAX_WIDTHS);
        }
    })
}

/// Bar `bar`'s buttons as n0te comes with them.
#[uniffi::export]
pub fn bars_reset(json: String, bar: String) -> String {
    with_bar(&json, &bar, BarDef::reset)
}

/// A new bar ("empty", "copy", "draw", "lecture") after `after`; it becomes the one in use.
#[uniffi::export]
pub fn bars_add(json: String, start: String, after: Option<String>, en: bool) -> String {
    with(&json, |b| {
        b.add_bar(&start, after.as_deref(), en);
    })
}

/// Bar `bar` removed (never the last).
#[uniffi::export]
pub fn bars_remove_bar(json: String, bar: String) -> String {
    with(&json, |b| {
        b.remove_bar(&bar);
    })
}

/// Bar `bar` is the one chosen by hand.
#[uniffi::export]
pub fn bars_set_active(json: String, bar: String) -> String {
    with(&json, |b| {
        if b.bar(&bar).is_some() {
            b.active = bar;
        }
    })
}

/// A rule added (`k` None), changed or (`remove`) taken out.
#[uniffi::export]
pub fn bars_set_rule(json: String, k: Option<u32>, when: String, folder: String, bar: String, small: bool, remove: bool) -> String {
    with(&json, |b| {
        let rule = Rule { folder, small, ..Rule::new(&when, &bar) };
        match k.map(|k| k as usize) {
            Some(k) if k < b.rules.len() => {
                if remove {
                    b.rules.remove(k);
                } else {
                    b.rules[k] = rule;
                }
            }
            None if !remove => b.rules.push(rule),
            _ => {}
        }
    })
}

/// Bar `bar` as a small file to share.
#[uniffi::export]
pub fn bars_share(json: String, bar: String) -> Option<String> {
    read(&json).share(&bar)
}

/// A shared bar added (None: not a bar, or full).
#[uniffi::export]
pub fn bars_import(json: String, text: String) -> Option<String> {
    let mut b = read(&json);
    b.import(&text)?;
    Some(b.json())
}

/// The kinds of buttons the Android app has.
#[uniffi::export]
pub fn bars_has() -> Vec<String> {
    bars::KINDS.iter().filter(|k| k.exists_on(n0te_core::settings_index::on::ANDROID)).map(|k| k.id.to_string()).collect()
}

/// Today ("2026-12-22") as a heading says it: "22. Dezember 2026".
#[uniffi::export]
pub fn bars_date(day: String, en: bool) -> String {
    n0te_core::reader::shown_date(&day, en)
}

// --- the catalogue ----------------------------------------------------------------------------------

/// A tile of the drawer.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBarTile {
    pub kind: String,
    pub name: String,
    pub glyph: String,
    pub pen: Option<FfiPen>,
    /// "Eigener Stift": its settings open right after it lands.
    pub own: bool,
    /// Its tab: "pens", "tools", "insert", "actions".
    pub tab: String,
    /// May stand in a bar more than once.
    pub many: bool,
}

/// The drawer's tiles on Android in `tab` (None: all) whose name holds `query`.
#[uniffi::export]
pub fn bars_tiles(tab: Option<String>, query: String, en: bool) -> Vec<FfiBarTile> {
    let tab = tab.as_deref().and_then(Tab::from_key);
    bars::tiles(tab, &query, n0te_core::settings_index::on::ANDROID)
        .into_iter()
        .map(|t| {
            let k = bars::kind(t.kind);
            FfiBarTile { kind: t.kind.into(), name: t.name(en).into(), glyph: t.glyph.name(), pen: t.pen.as_ref().map(FfiPen::from), own: t.own, tab: k.and_then(|k| k.tab).map_or("", |t| t.key()).into(), many: k.is_some_and(|k| k.many) }
        })
        .collect()
}

/// A kind of button.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiKind {
    pub id: String,
    pub name: String,
    pub glyph: String,
    pub tool: bool,
    pub menu: bool,
    pub many: bool,
    pub plain: bool,
    pub pens: bool,
    /// Colours, widths, favourites: a group of small buttons.
    pub group: bool,
    pub toggles: bool,
    /// The design's word for it (core look::WORDS key; "" none).
    pub word: String,
}

#[uniffi::export]
pub fn bars_kind(kind: String, en: bool) -> Option<FfiKind> {
    let k = bars::kind(&kind)?;
    Some(FfiKind { id: k.id.into(), name: k.name(en).into(), glyph: k.glyph.name(), tool: k.tool, menu: k.menu, many: k.many, plain: k.plain, pens: k.pens, group: k.group, toggles: bars::toggles(k.id), word: k.word.into() })
}

/// A choice: its key and name.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiChoice {
    pub key: String,
    pub name: String,
}

fn choices(list: &[(&str, &str, &str)], en: bool) -> Vec<FfiChoice> {
    list.iter().map(|c| FfiChoice { key: c.0.into(), name: (if en { c.2 } else { c.1 }).into() }).collect()
}

/// The touches a button of `kind` tells apart ("Was passiert beim").
#[uniffi::export]
pub fn bars_events(kind: String, en: bool) -> Vec<FfiChoice> {
    bars::kind(&kind).map(|k| Event::of(k).into_iter().map(|e| FfiChoice { key: e.key().into(), name: e.name(en).into() }).collect()).unwrap_or_default()
}

/// What touch `event` can do on a button of `kind` (the first is its default).
#[uniffi::export]
pub fn bars_choices(kind: String, event: String, en: bool) -> Vec<FfiChoice> {
    let (Some(k), Some(e)) = (bars::kind(&kind), Event::from_key(&event)) else { return Vec::new() };
    bars::choices(k, e).into_iter().map(|a| FfiChoice { key: a.into(), name: bars::action_name(k, a, en) }).collect()
}

/// Lists for the menus: "gestures" (key, name; the default after them in `bars_gesture`),
/// "gesture_actions", "steps", "papers", "starts", "whens", "places", "rows".
#[uniffi::export]
pub fn bars_list(which: String, en: bool) -> Vec<FfiChoice> {
    match which.as_str() {
        "gestures" => bars::GESTURES.iter().map(|g| FfiChoice { key: g.0.into(), name: (if en { g.3 } else { g.2 }).into() }).collect(),
        "gesture_actions" => choices(bars::GESTURE_ACTIONS, en),
        "steps" => choices(bars::STEPS, en),
        "papers" => choices(bars::PAPERS, en),
        "starts" => choices(bars::STARTS, en),
        "whens" => choices(bars::WHENS, en),
        "places" => Place::ALL.iter().map(|p| FfiChoice { key: p.key().into(), name: p.name(en).into() }).collect(),
        "rows" => Rows::ALL.iter().map(|r| FfiChoice { key: r.key().into(), name: r.name(en).into() }).collect(),
        _ => Vec::new(),
    }
}

/// What gesture `key` does, its stored value read.
#[uniffi::export]
pub fn bars_gesture(key: String, value: Option<String>) -> String {
    bars::gesture(&key, value.as_deref()).into()
}

/// A pen's name ("Füller blau") and width ("0,5 mm").
#[uniffi::export]
pub fn bars_pen_name(pen: FfiPen, en: bool) -> String {
    Pen::from(pen).name(en)
}

#[uniffi::export]
pub fn bars_mm(width: f32, en: bool) -> String {
    bars::mm(width, en)
}

/// The minutes a timer offers.
#[uniffi::export]
pub fn bars_minutes() -> Vec<u32> {
    bars::MINUTES.to_vec()
}

/// A timer's time left ("89:59").
#[uniffi::export]
pub fn bars_timer_text(secs: u64) -> String {
    bars::timer_text(secs)
}

// --- the editor's geometry (core `bar_layout`) ---------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiArea {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl From<Area> for FfiArea {
    fn from(a: Area) -> Self {
        FfiArea { x: a.x, y: a.y, w: a.w, h: a.h }
    }
}

/// A button and where it is.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiSpot {
    pub id: String,
    pub area: FfiArea,
}

/// Where the big bar, its buttons and the drawer are (dp).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiBarGeo {
    pub place: String,
    pub k: f32,
    pub spots: Vec<FfiSpot>,
    pub frames: Vec<FfiArea>,
    pub grips: Vec<FfiArea>,
    pub gap: Option<FfiArea>,
    pub drawer: FfiArea,
    /// Where the drawer goes while its search is typed in, when the keyboard leaves too little
    /// beside the bar (which isn't drawn then).
    pub searching: Option<FfiArea>,
    /// Where the settings of the button asked for hang.
    pub popover: Option<FfiArea>,
}

/// The window of the editor (dp).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiBarView {
    pub w: f32,
    pub h: f32,
    pub left_handed: bool,
}

impl From<FfiBarView> for View {
    fn from(v: FfiBarView) -> Self {
        View { w: v.w, h: v.h, left_handed: v.left_handed, english: false, platform: n0te_core::settings_index::on::ANDROID }
    }
}

/// Where something dragged lands: `what` is "gap" (`row`, `k`), "fach" (`fach`) or "out".
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiLand {
    pub what: String,
    pub row: u32,
    pub k: u32,
    pub fach: String,
}

/// What is dragged: a button of the bar (`id`), or ("") a new one of `kind` with `pen`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiDragged {
    pub id: String,
    pub kind: String,
    pub pen: Option<FfiPen>,
}

fn dragged(d: FfiDragged) -> Dragged {
    if d.id.is_empty() { Dragged::New(bars::fresh(&d.kind, d.pen.map(Pen::from), n0te_core::settings_index::on::ANDROID, false)) } else { Dragged::Button(d.id) }
}

/// The editor's layout; `skip`: the button being dragged; `land`: where it would land; `open`:
/// the button whose settings show.
#[uniffi::export]
pub fn bars_geo(json: String, bar: String, view: FfiBarView, skip: Option<String>, land: Option<FfiLand>, open: Option<String>) -> Option<FfiBarGeo> {
    let b = read(&json);
    let d = b.bar(&bar)?;
    let v = View::from(view);
    let g = bl::layout(d, &v, skip.as_deref(), land.filter(|l| l.what == "gap").map(|l| (l.row as usize, l.k as usize)));
    Some(FfiBarGeo {
        place: g.place.key().into(),
        k: g.k,
        spots: g.rows.iter().flatten().map(|(id, a)| FfiSpot { id: id.clone(), area: (*a).into() }).collect(),
        frames: g.frames.iter().map(|a| (*a).into()).collect(),
        grips: g.grips.iter().map(|a| (*a).into()).collect(),
        gap: g.gap.map(Into::into),
        drawer: g.drawer.into(),
        searching: g.searching(&v).map(Into::into),
        popover: open.and_then(|o| g.popover(d, &v, &o)).map(Into::into),
    })
}

#[uniffi::export]
pub fn bars_land(json: String, bar: String, view: FfiBarView, what: FfiDragged, open: Option<String>, x: f32, y: f32) -> FfiLand {
    let b = read(&json);
    let to = b.bar(&bar).map_or(Land::Out, |d| bl::land(d, &view.into(), &dragged(what), open.as_deref(), x, y));
    match to {
        Land::Gap { row, k } => FfiLand { what: "gap".into(), row: row as u32, k: k as u32, fach: String::new() },
        Land::Fach(fach) => FfiLand { what: "fach".into(), row: 0, k: 0, fach },
        Land::Out => FfiLand { what: "out".into(), row: 0, k: 0, fach: String::new() },
    }
}

/// Lets something dragged go where [`bars_land`] said (the id: of a new button, else "").
#[uniffi::export]
pub fn bars_drop(json: String, bar: String, view: FfiBarView, what: FfiDragged, land: FfiLand) -> FfiInserted {
    let mut id = String::new();
    let to = match land.what.as_str() {
        "gap" => Land::Gap { row: land.row as usize, k: land.k as usize },
        "fach" => Land::Fach(land.fach),
        _ => Land::Out,
    };
    let json = with_bar(&json, &bar, |d| id = bl::drop(d, &view.into(), dragged(what), &to));
    FfiInserted { json, id }
}

/// A tile tapped: its button at the bar's end or in the open Fach (the id: the button it is now).
#[uniffi::export]
pub fn bars_tap_tile(json: String, bar: String, what: FfiDragged, open: Option<String>) -> FfiInserted {
    let mut id = String::new();
    let json = with_bar(&json, &bar, |d| {
        if let Dragged::New(b) = dragged(what) {
            id = bl::tap_tile(d, b, open.as_deref());
        }
    });
    FfiInserted { json, id }
}

/// `pen` as another kind of pen (a marker is broad, never dashed).
#[uniffi::export]
pub fn bars_pen_as(pen: FfiPen, kind: String) -> FfiPen {
    FfiPen::from(&bl::pen_as(&Pen::from(pen), &kind))
}

// --- geometry and touches -----------------------------------------------------------------------------

/// Where a bar dragged by its grip lands.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiDock {
    pub place: String,
    pub at_x: f32,
    pub at_y: f32,
}

#[uniffi::export]
pub fn bars_dock_at(w: f32, h: f32, x: f32, y: f32, edge: f32) -> FfiDock {
    let (p, at) = bars::dock_at(w, h, x, y, edge);
    FfiDock { place: p.key().into(), at_x: at[0], at_y: at[1] }
}

/// Where the words beside a dragged button go (x, y): beside the finger, off the bar.
#[uniffi::export]
pub fn bars_hint_at(geo: FfiBarGeo, view: FfiBarView, x: f32, y: f32, len: f32) -> Vec<f32> {
    let frames: Vec<Area> = geo.frames.iter().map(|a| Area::new(a.x, a.y, a.w, a.h)).collect();
    let (x, y) = n0te_core::bar_layout::hint_at(Place::from_key(&geo.place), &frames, view.w, view.h, x, y, len);
    vec![x, y]
}

/// A floating bar's top left (x, y).
#[uniffi::export]
pub fn bars_float_origin(w: f32, h: f32, at_x: f32, at_y: f32, bw: f32, bh: f32, margin: f32) -> Vec<f32> {
    let (x, y) = bars::float_origin(w, h, [at_x, at_y], bw, bh, margin);
    vec![x, y]
}

/// The gap a button dragged to `pos` goes into (`mids`: the row's places' middles).
#[uniffi::export]
pub fn bars_gap_at(mids: Vec<f32>, pos: f32) -> u32 {
    bars::gap_at(&mids, pos) as u32
}

/// How far a floating bar moves out of the pen's way.
#[uniffi::export]
pub fn bars_dodge(x: f32, y: f32, bw: f32, bh: f32, px: f32, py: f32, near: f32, h: f32) -> f32 {
    bars::dodge(x, y, bw, bh, px, py, near, h)
}

/// Two or three fingers tapped at once (core `bars::FingerTaps`).
#[derive(uniffi::Object, Default)]
pub struct FingerTaps {
    inner: Mutex<bars::FingerTaps>,
}

#[uniffi::export]
impl FingerTaps {
    #[uniffi::constructor]
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self::default())
    }
    pub fn down(&self, id: u64, x: f32, y: f32, t: u64) {
        crate::lock(&self.inner).down(id, x, y, t);
    }
    pub fn moved(&self, id: u64, x: f32, y: f32, slop: f32) {
        crate::lock(&self.inner).moved(id, x, y, slop);
    }
    /// With the last finger up: 2 or 3 when they tapped, else 0.
    pub fn up(&self, id: u64, t: u64) -> u8 {
        crate::lock(&self.inner).up(id, t).unwrap_or(0)
    }
    pub fn cancel(&self) {
        crate::lock(&self.inner).cancel();
    }
}

/// The pen tapped twice on one spot (core `bars::PenTaps`).
#[derive(uniffi::Object, Default)]
pub struct PenTaps {
    inner: Mutex<bars::PenTaps>,
}

#[uniffi::export]
impl PenTaps {
    #[uniffi::constructor]
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self::default())
    }
    /// A pen touch from `down` to `up` ms: whether it is the second of a double tap.
    pub fn touch(&self, down: u64, up: u64, x: f32, y: f32, moved: f32, slop: f32) -> bool {
        crate::lock(&self.inner).touch(down, up, x, y, moved, slop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_go_through_json_and_edits_apply() {
        let json = bars_load(None, Some("items=undo,back;colors=3".into()));
        let v = bars_view(json.clone(), false);
        assert_eq!(v.bars.len(), 1);
        assert_eq!(v.bars[0].name, "Schreiben");
        assert_eq!(v.bars[0].buttons[0].kind, "undo");
        assert_eq!(v.bars[0].colors, 3);
        let bar = v.active.clone();
        let has: Vec<String> = bars_tiles(None, String::new(), false).into_iter().map(|t| t.kind).chain(["back", "outline", "title", "settings", "colors", "widths", "favourites"].map(String::from)).collect();
        let rows = bars_rows(json.clone(), bar.clone(), has.clone(), false, false);
        // A timer dropped after undo.
        let got = bars_insert(json, bar.clone(), rows[0].clone(), 1, None, "timer".into(), None, false);
        assert_eq!(got.id, "timer");
        let v = bars_view(got.json.clone(), false);
        let t = v.bars[0].buttons.iter().find(|b| b.id == "timer").unwrap();
        assert_eq!((t.arg.as_str(), t.name.as_str(), t.glyph.as_str()), ("25", "Timer 25 Min.", "TIMER"));
        assert_eq!(bars_rows(got.json.clone(), bar.clone(), has.clone(), false, false)[0][1], "timer");
        // Actions, size, name below.
        let json = bars_set_action(got.json, bar.clone(), "timer".into(), "double".into(), "undo".into());
        let json = bars_set_button(json, bar.clone(), "timer".into(), Some("l".into()), Some(true), None, None, Some("90".into()), None);
        let t = bars_view(json.clone(), false).bars[0].buttons.iter().find(|b| b.id == "timer").cloned().unwrap();
        assert_eq!((t.double.as_str(), t.size.as_str(), t.label, t.arg.as_str()), ("undo", "l", true, "90"));
        assert_eq!(t.tap, "use");
        // Another bar, a rule, the pick.
        let json = bars_add(json, "lecture".into(), None, false);
        let v = bars_view(json.clone(), false);
        assert_eq!(v.bars.len(), 2);
        let lecture = v.active.clone();
        let json = bars_set_active(json, bar.clone());
        let json = bars_set_rule(json, None, "presenting".into(), String::new(), lecture.clone(), false, false);
        assert_eq!(bars_pick(json.clone(), String::new(), true, false, false).bar, lecture);
        assert_eq!(bars_pick(json.clone(), String::new(), false, false, false).bar, bar);
        let v = bars_view(json.clone(), false);
        assert_eq!(v.rules[0].name, "Beim Präsentieren");
        assert_eq!(v.rules[0].bar_name, "Vorlesung");
        // Placed at the left, two rows.
        let json = bars_set_bar(json, bar.clone(), FfiBarSet { place: Some("left".into()), rows: Some("two".into()), ..Default::default() });
        let d = bars_view(json.clone(), false).bars.into_iter().find(|d| d.id == bar).unwrap();
        assert_eq!((d.place.as_str(), d.rows.as_str()), ("left", "two"));
        // The old line for older n0te: the bar in use.
        let old = n0te_core::toolbar::Bar::parse(&bars_legacy(json.clone()));
        assert_eq!((old.items[0].id, old.shown("undo"), old.colors), ("undo", true, 3));
        // Shared and loaded.
        let file = bars_share(json.clone(), lecture.clone()).unwrap();
        let other = bars_import(bars_load(None, None), file).unwrap();
        assert_eq!(bars_view(other, false).bars.len(), 2);
        // Removing the lecture bar takes its rule.
        let json = bars_remove_bar(json, lecture);
        assert!(bars_view(json, false).rules.is_empty());
    }

    #[test]
    fn the_catalogue_and_touches() {
        assert!(bars_tiles(Some("pens".into()), String::new(), false).iter().all(|t| t.tab == "pens"));
        assert!(!bars_tiles(None, String::new(), false).iter().any(|t| t.kind == "board"));
        assert_eq!(bars_choices("pen".into(), "again".into(), false)[0].name, "Stift-Menü");
        assert_eq!(bars_events("divider".into(), false).len(), 0);
        assert_eq!(bars_list("gestures".into(), false).len(), 3);
        assert_eq!(bars_gesture("gesture_two".into(), None), "undo");
        assert_eq!(bars_pen_name(FfiPen { kind: "FOUNTAIN".into(), color: 0xFF1E5BD8, width: 1.42, dash: 0 }, false), "Füller blau");
        assert_eq!(bars_dock_at(1000.0, 800.0, 500.0, 400.0, 96.0).place, "float");
        assert_eq!(bars_gap_at(vec![10.0, 50.0], 30.0), 1);
        let f = FingerTaps::new();
        f.down(1, 0.0, 0.0, 0);
        f.down(2, 40.0, 0.0, 20);
        f.up(1, 100);
        assert_eq!(f.up(2, 110), 2);
        let p = PenTaps::new();
        assert!(!p.touch(0, 50, 10.0, 10.0, 0.0, 6.0));
        assert!(p.touch(150, 200, 11.0, 10.0, 0.0, 6.0));
        assert_eq!(bars_timer_text(61), "1:01");
    }
}
