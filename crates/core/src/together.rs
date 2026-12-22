//! Geräte arbeiten zusammen (1.0, boards r6/Geraete6 and r6/Zusammen6): what the person's own
//! devices share beyond their notebooks, the same on the tablet, the laptop and the iPad.
//!
//! - **Was überall gleich ist**: settings per topic (Design, Leisten, Stift und Gesten, Seiten
//!   Papier und Ansicht, Browser) either the same on every device or each device's own. The
//!   [`Book`] keeps the shared document ([`Shared`]: every value with the time and device of its
//!   change, the newest wins key by key; the topics' choice and single settings' "Gilt für"
//!   likewise) and, per app on this device, what the app had last ([`Book::put`]), so a change
//!   here is told apart from a value that merely came from elsewhere, and a new device's defaults
//!   never win over what the person chose on the others. Names, pen ids, window sizes, the cloud,
//!   updates and the like ([`topic_of`] says None) never leave the device.
//! - **Where a device is** ([`Now`]): the notebook and page open there, its battery, what kind of
//!   device it is; the device page shows it ("Analysis, Seite 4", "Bibliothek") and
//!   **Weitermachen** ([`Continue`]) offers the place another device was at last.
//! - **Zwei Fenster / Tablet als Stift**: two views following each other ([`follows_back`]).
//! - **Kopieren hier, einfügen dort** ([`Copied`]): what was copied, as a picture, as text where
//!   there is text, and as ink for n0te's own paste.
//!
//! Everything travels only between the person's own paired devices (n0te-sync), never to guests.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::settings_index::{self as idx, Area, Kind};

// --- topics ---------------------------------------------------------------------------------------

/// What "Was überall gleich ist" decides about, one row each (plus the collaboration switches,
/// which are always the same everywhere).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Topic {
    Design,
    Bars,
    Pen,
    Pages,
    Browser,
    /// "Zusammenarbeit": the two switches below the topics; always the same on every device.
    Together,
}

impl Topic {
    /// The rows of "Was überall gleich ist", in the board's order.
    pub const SHOWN: [Topic; 5] = [Topic::Design, Topic::Bars, Topic::Pen, Topic::Pages, Topic::Browser];

    /// A stable id (kept in the shared document).
    pub fn id(self) -> &'static str {
        match self {
            Topic::Design => "design",
            Topic::Bars => "bars",
            Topic::Pen => "pen",
            Topic::Pages => "pages",
            Topic::Browser => "browser",
            Topic::Together => "together",
        }
    }

    pub fn from_id(id: &str) -> Option<Topic> {
        [Topic::Design, Topic::Bars, Topic::Pen, Topic::Pages, Topic::Browser, Topic::Together].into_iter().find(|t| t.id() == id)
    }

    pub fn name(self, en: bool) -> &'static str {
        match (self, en) {
            (Topic::Design, _) => "Design",
            (Topic::Bars, false) => "Leisten",
            (Topic::Bars, true) => "Bars",
            (Topic::Pen, false) => "Stift und Gesten",
            (Topic::Pen, true) => "Pen and gestures",
            (Topic::Pages, false) => "Seiten, Papier und Ansicht",
            (Topic::Pages, true) => "Pages, paper and view",
            (Topic::Browser, _) => "Browser",
            (Topic::Together, false) => "Zusammenarbeit",
            (Topic::Together, true) => "Working together",
        }
    }

    /// The line under its name (Geraete6); "" for none.
    pub fn note(self, en: bool) -> &'static str {
        match (self, en) {
            (Topic::Design, false) => "Auch eigene Designs aus der Werkstatt",
            (Topic::Design, true) => "Your own designs from the workshop too",
            (Topic::Bars, false) => "Am Laptop ohne Stift sinnvoll anders",
            (Topic::Bars, true) => "On a laptop without a pen, sensibly different",
            (Topic::Pen, false) => "Jeder Stift ist anders",
            (Topic::Pen, true) => "Every pen is different",
            (Topic::Browser, false) => "Lesezeichen, Verlauf, Schnellzugriff",
            (Topic::Browser, true) => "Bookmarks, history, quick access",
            _ => "",
        }
    }

    /// Its icon: a glyph's name in lower case (core `glyphs`, Android `Glyph`).
    pub fn icon(self) -> &'static str {
        match self {
            Topic::Design => "palette",
            Topic::Bars => "toolbar",
            Topic::Pen => "pen",
            Topic::Pages => "page",
            Topic::Browser => "globe",
            Topic::Together => "swap",
        }
    }

    /// As drawn (Geraete6): design, pages and the browser the same everywhere; the bars and the
    /// pen each device's own (a laptop without a pen wants other bars, every pen is different).
    pub fn same_by_default(self) -> bool {
        matches!(self, Topic::Design | Topic::Pages | Topic::Browser | Topic::Together)
    }
}

/// The two switches of "Zusammenarbeit" (both on out of the box).
pub const CONTINUE: &str = "continue_offer";
pub const CLIP_EVERYWHERE: &str = "clip_everywhere";

/// The bar's old line (core `toolbar::Bar` as text): written from the bars for an older n0te on
/// this device, never handed over (the bars are).
pub const BAR_KEY: &str = "toolbar";
/// The bars of the bar editor (several, with rules; JSON) and its own switch "Gilt für" ("all" |
/// "device"), which is the topic "Leisten" under another name ([`Book::put`] keeps them alike).
pub const BARS_KEY: &str = "bars";
pub const BARS_SCOPE: &str = "bars_scope";
/// The design picked: a value of its own, kept under this key on both platforms.
pub const THEME_KEY: &str = "theme";

/// Settings that stay on their device whatever the topic says: which pen this is, the formula
/// reader's download, the installed TeX, the browser lists' own switches (the Browser topic
/// itself decides about the lists).
const OWN: &[&str] = &["pen_id", "pen_test", "formula_reader", "formula_ui", "formula_tex", "web_sync_marks", "web_sync_history"];

/// Values the apps keep beside the index's rows (behind a "›", or a row that stands for several):
/// the paper's spacing by kind (the row "spacing" shows the one of the paper chosen), the new
/// notebooks' size ("595x842") and cover, the laser's look, the hold menu's tiles, the reader.
const MORE: &[(&str, Topic)] = &[
    ("grid_size", Topic::Pages),
    ("dot_spacing", Topic::Pages),
    ("line_spacing", Topic::Pages),
    ("new_size", Topic::Pages),
    ("new_cover", Topic::Pages),
    ("laser_colour", Topic::Pen),
    ("laser_size", Topic::Pen),
    ("laser_trail", Topic::Pen),
    ("hold_tiles", Topic::Pen),
    ("hold_pen", Topic::Pen),
    ("web_reader_look", Topic::Browser),
    ("web_lookup", Topic::Browser),
    ("web_say_speed", Topic::Browser),
    ("web_block_off", Topic::Browser),
    ("video_quality", Topic::Browser),
    // The folders' own designs ("folder\tdesign" lines, core design_pick).
    ("folder_rules", Topic::Design),
];

/// The setting whose "Gilt für" decides about `key`: the paper's spacings go with the row "spacing".
fn row_of(key: &str) -> &str {
    if matches!(key, "grid_size" | "dot_spacing" | "line_spacing") { SPACING } else { key }
}

/// The row that shows the spacing of the paper chosen: not a value of its own (it changes with
/// the paper), the three behind it are ([`MORE`]).
const SPACING: &str = "spacing";

/// The keys kept beside the index's rows, for the apps' hand-overs.
pub fn more_keys() -> impl Iterator<Item = &'static str> {
    MORE.iter().map(|(k, _)| *k)
}

/// The topic a setting belongs to, or None: it never leaves this device (names, the cloud,
/// updates, test mode, pen ids …).
pub fn topic_of(key: &str) -> Option<Topic> {
    match key {
        CONTINUE | CLIP_EVERYWHERE => return Some(Topic::Together),
        BARS_KEY => return Some(Topic::Bars),
        BAR_KEY | BARS_SCOPE => return None,
        THEME_KEY => return Some(Topic::Design),
        _ => {}
    }
    if OWN.contains(&key) {
        return None;
    }
    if let Some((_, t)) = MORE.iter().find(|(k, _)| *k == key) {
        return Some(*t);
    }
    // Keys the bar and design packages may add beside the index.
    if key.starts_with("bar_") || key.starts_with("toolbar_") {
        return Some(Topic::Bars);
    }
    let e = idx::entry(key)?;
    let value = matches!(e.kind, Kind::Switch | Kind::Segments | Kind::Select | Kind::Counter | Kind::Slider) || key == "web_home";
    if !value {
        return None;
    }
    match e.area {
        Area::Design => Some(Topic::Design),
        Area::Bar => Some(Topic::Bars),
        Area::Pen | Area::Finger | Area::Recognize => Some(Topic::Pen),
        Area::Pages | Area::View => Some(Topic::Pages),
        Area::Browser => Some(Topic::Browser),
        Area::Start | Area::Devices | Area::Cloud | Area::About => None,
    }
}

// --- the shared document --------------------------------------------------------------------------

/// A value with when (unix ms) and where (a device id) it was set: the newer one wins, the
/// larger device id on a tie. `at` 0: nobody chose it (a device's value out of the box): it is
/// kept but never handed to an app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Value {
    pub v: String,
    #[serde(default)]
    pub at: u64,
    #[serde(default)]
    pub by: String,
}

impl Value {
    fn newer_than(&self, other: &Value) -> bool {
        (self.at, &self.by) > (other.at, &other.by)
    }
}

/// The settings the person's devices share (what goes over the wire). New fields stay optional:
/// a device that doesn't know one keeps it unknown and harmless.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    /// Setting key → value.
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
    /// Topic id → "1" the same everywhere, "0" each device's own.
    #[serde(default)]
    pub scopes: BTreeMap<String, Value>,
    /// "Gilt für" of single settings: key → "1" all devices, "0" each device's own (beats its
    /// topic's choice).
    #[serde(default)]
    pub keys: BTreeMap<String, Value>,
    /// The person's own designs (Werkstatt): id → the design file ("" once deleted).
    #[serde(default)]
    pub designs: BTreeMap<String, Value>,
}

/// The largest design file shared (bigger ones stay on their device).
pub const MAX_DESIGN: usize = 512 << 10;

fn merge_map(mine: &mut BTreeMap<String, Value>, theirs: &BTreeMap<String, Value>) -> bool {
    let mut changed = false;
    for (k, v) in theirs {
        let take = match mine.get(k) {
            Some(m) => v.newer_than(m),
            None => true,
        };
        if take {
            mine.insert(k.clone(), v.clone());
            changed = true;
        }
    }
    changed
}

impl Shared {
    pub fn parse(bytes: &[u8]) -> Option<Shared> {
        serde_json::from_slice(bytes).ok()
    }

    pub fn json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Takes in what another device has: per key, the newer value. True when something changed.
    pub fn merge(&mut self, other: &Shared) -> bool {
        let a = merge_map(&mut self.values, &other.values);
        let b = merge_map(&mut self.scopes, &other.scopes);
        let c = merge_map(&mut self.keys, &other.keys);
        let d = merge_map(&mut self.designs, &other.designs);
        a | b | c | d
    }

    /// Whether `other` has something newer than this (it must hear from us otherwise).
    pub fn lacks_from(&self, other: &Shared) -> bool {
        self.lacks(other, 0)
    }

    /// Whether `other` brings something a person chose (worth telling the apps; what a device
    /// has out of the box isn't).
    pub fn chosen_in(&self, other: &Shared) -> bool {
        self.lacks(other, 1)
    }

    fn lacks(&self, other: &Shared, from: u64) -> bool {
        let lacks = |a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>| b.iter().any(|(k, v)| v.at >= from && a.get(k).is_none_or(|m| v.newer_than(m)));
        lacks(&self.values, &other.values) || lacks(&self.scopes, &other.scopes) || lacks(&self.keys, &other.keys) || lacks(&self.designs, &other.designs)
    }

    /// Whether `topic` is the same on every device.
    pub fn topic_same(&self, topic: Topic) -> bool {
        if topic == Topic::Together {
            return true;
        }
        self.scopes.get(topic.id()).map_or(topic.same_by_default(), |v| v.v == "1")
    }

    /// Whether setting `key` is the same on every device ("Gilt für: Alle Geräte").
    pub fn key_same(&self, key: &str) -> bool {
        let Some(t) = topic_of(key) else { return false };
        if t == Topic::Together {
            return true;
        }
        match self.keys.get(row_of(key)) {
            Some(v) => v.v == "1",
            None => self.topic_same(t),
        }
    }

    /// The value the person chose for `key` on some device (None: nobody did yet).
    pub fn chosen(&self, key: &str) -> Option<&str> {
        self.values.get(key).filter(|v| v.at > 0).map(|v| v.v.as_str())
    }

    /// The collaboration switches ([`CONTINUE`], [`CLIP_EVERYWHERE`]): on unless chosen off.
    pub fn switch_on(&self, key: &str) -> bool {
        self.chosen(key).is_none_or(|v| v == "1")
    }
}

/// What a device keeps: the shared document and, per app here, the values the app told last.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Book {
    #[serde(default)]
    pub shared: Shared,
    /// App ("android", "laptop", "tablet" …) → key → value as it last told it.
    #[serde(default)]
    pub base: BTreeMap<String, BTreeMap<String, String>>,
    /// App → design id → the file as it last told it.
    #[serde(default)]
    pub base_designs: BTreeMap<String, BTreeMap<String, String>>,
    /// What was handed to an app to apply (app, "v:key" or "d:design"), until it answered.
    #[serde(skip)]
    offers: BTreeMap<(String, String), Handed>,
}

/// A value handed to an app: which one (its stamp), how often, and whether the app is done with
/// it. An app that can't take a value (an older n0te that doesn't know a choice) keeps its own or
/// makes something else of it: that is its answer, never the person's choice, so it doesn't go
/// back to the devices that can.
#[derive(Debug, Clone, Default, PartialEq)]
struct Handed {
    at: u64,
    by: String,
    tries: u8,
    done: bool,
}

/// How often a value is handed to an app that doesn't take it.
const TRIES: u8 = 3;

type Offers = BTreeMap<(String, String), Handed>;

/// Whether `d` is still to be handed to `app` (and counts it).
fn hand(offers: &mut Offers, app: &str, what: String, d: &Value) -> bool {
    let o = offers.entry((app.to_string(), what)).or_default();
    if (o.at, &o.by) != (d.at, &d.by) {
        *o = Handed { at: d.at, by: d.by.clone(), tries: 0, done: false };
    }
    if o.done || o.tries >= TRIES {
        o.done = true;
        return false;
    }
    o.tries += 1;
    true
}

/// A value of `app` differs from what it told last: whether that answers what was handed to it.
fn answers(offers: &mut Offers, app: &str, what: String) -> bool {
    match offers.get_mut(&(app.to_string(), what)) {
        Some(o) if !o.done => {
            o.done = true;
            true
        }
        _ => false,
    }
}

/// `v` chosen here now: newer than what stands there, even when another device's clock is ahead.
fn stamp(old: Option<&Value>, v: String, now: u64, me: &str) -> Value {
    Value { v, at: now.max(old.map_or(0, |o| o.at + 1)), by: me.to_string() }
}

/// A design's id as a file name may be: letters, digits, "-" (no way out of the folder).
pub fn design_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The files of a designs folder that count (id, path, size, changed). None: they can't be read
/// just now, which must never look like "deleted".
pub fn design_files(dir: &std::path::Path) -> Option<Vec<(String, std::path::PathBuf, u64, std::time::SystemTime)>> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        // No folder yet: no design of one's own.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(out),
        Err(_) => return None,
    };
    for e in entries {
        let path = e.ok()?.path();
        let (Some(id), Some("json")) = (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|x| x.to_str())) else { continue };
        if !design_id(id) {
            continue;
        }
        let m = std::fs::metadata(&path).ok()?;
        // Too big for n0te itself: it shows nowhere.
        if m.len() as usize <= crate::design::MAX_BYTES {
            out.push((id.to_string(), path.clone(), m.len(), m.modified().ok()?));
        }
    }
    out.sort();
    Some(out)
}

/// The person's own designs in `dir` (id → file); None as for [`design_files`].
pub fn designs_in(dir: &std::path::Path) -> Option<BTreeMap<String, String>> {
    design_files(dir)?.into_iter().map(|(id, path, ..)| Some((id, std::fs::read_to_string(path).ok()?))).collect()
}

/// What an app hands over ([`Book::put`]): its values of the settings it has, its own designs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mine {
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    /// Its own designs (id → file); None: this app doesn't share designs.
    #[serde(default)]
    pub designs: Option<BTreeMap<String, String>>,
    /// Its first hand-over since it started: what differs changed while it wasn't running. Many
    /// values at once ([`LOST`]) or a missing design aren't the person's doing then: the settings
    /// file was lost or written anew, and what the devices share comes back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start: bool,
}

/// So many values that differ when an app starts mean its settings file is another one.
const LOST: usize = 4;

/// What an app has to do after [`Book::put`]: values chosen elsewhere, designs to write or delete
/// (an empty file), and the topics' choices as they stand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Apply {
    pub values: BTreeMap<String, String>,
    pub designs: BTreeMap<String, String>,
    /// Topic id → the same everywhere.
    pub topics: BTreeMap<String, bool>,
    /// Keys whose "Gilt für" differs from their topic's: key → all devices.
    pub keys: BTreeMap<String, bool>,
    /// The collaboration switches as chosen.
    pub continue_offer: bool,
    pub clip_everywhere: bool,
    /// Whether the shared document changed (it goes to the other devices).
    pub changed: bool,
    /// Whether the book itself changed (it has to be kept on the disk).
    #[serde(skip)]
    pub keep: bool,
}

impl Mine {
    pub fn json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}

impl Apply {
    pub fn parse(bytes: &[u8]) -> Option<Apply> {
        serde_json::from_slice(bytes).ok()
    }
}

impl Default for Apply {
    /// Before n0te-sync said anything: as out of the box.
    fn default() -> Self {
        Apply { values: BTreeMap::new(), designs: BTreeMap::new(), topics: BTreeMap::new(), keys: BTreeMap::new(), continue_offer: true, clip_everywhere: true, changed: false, keep: false }
    }
}

impl Book {
    pub fn parse(bytes: &[u8]) -> Option<Book> {
        serde_json::from_slice(bytes).ok()
    }

    pub fn json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// An app's values as it has them now (`now` unix ms, `me` this device's id): what it changed
    /// since it last handed them over is stamped and goes out (where the setting is the same
    /// everywhere); what was chosen elsewhere comes back to be applied (the app then hands its
    /// values over again at once). A value seen for the first time counts as nobody's choice, so
    /// a new device takes the others' settings.
    pub fn put(&mut self, app: &str, mine: &Mine, now: u64, me: &str) -> Apply {
        let mut changed = false;
        let mut keep = false;
        let mut apply = Apply::default();
        let mut scope = None;
        let base = self.base.entry(app.to_string()).or_default();
        let lost = mine.start && mine.values.iter().filter(|(k, v)| base.get(*k).is_some_and(|w| w != *v)).count() >= LOST;
        for (k, v) in &mine.values {
            if (topic_of(k).is_none() || k == SPACING) && k != BARS_SCOPE {
                continue;
            }
            let was = base.get(k).cloned();
            if was.as_ref() != Some(v) {
                base.insert(k.clone(), v.clone());
                keep = true;
            }
            let what = format!("v:{k}");
            let moved = was.is_some_and(|w| w != *v);
            // What the app made of a value handed to it is no choice of the person's.
            let here = moved && !answers(&mut self.offers, app, what.clone()) && !lost;
            if k == BARS_SCOPE {
                if here {
                    scope = Some(v == "all");
                }
                continue;
            }
            if !self.shared.key_same(k) {
                continue;
            }
            match self.shared.values.get(k) {
                Some(d) if d.at > 0 && d.v == *v => {}
                d if here => {
                    let v = stamp(d, v.clone(), now, me);
                    self.shared.values.insert(k.clone(), v);
                    changed = true;
                }
                None => {
                    self.shared.values.insert(k.clone(), Value { v: v.clone(), at: 0, by: me.to_string() });
                    changed = true;
                }
                Some(d) if d.at > 0 && hand(&mut self.offers, app, what, d) => {
                    apply.values.insert(k.clone(), d.v.clone());
                }
                Some(_) => {}
            }
        }
        // The bar editor's own switch is the topic "Leisten" (and the other way round).
        if let Some(same) = scope {
            changed |= self.set_topic(app, Topic::Bars, same, now, me);
        }
        if let Some(v) = mine.values.get(BARS_SCOPE) {
            let same = self.shared.topic_same(Topic::Bars);
            if (v == "all") != same {
                apply.values.insert(BARS_SCOPE.into(), if same { "all" } else { "device" }.into());
                let d = self.shared.scopes.get(Topic::Bars.id()).cloned().unwrap_or_default();
                hand(&mut self.offers, app, format!("v:{BARS_SCOPE}"), &d);
            }
        }
        if let Some(designs) = &mine.designs {
            let first = !self.base_designs.contains_key(app);
            let base = self.base_designs.entry(app.to_string()).or_default();
            let same = self.shared.topic_same(Topic::Design);
            // Written or changed here (a design is the person's own work: a new one goes out).
            for (id, file) in designs {
                if file.len() > MAX_DESIGN {
                    continue;
                }
                let was = base.get(id).cloned();
                if was.as_ref() != Some(file) {
                    base.insert(id.clone(), file.clone());
                    keep = true;
                }
                let what = format!("d:{id}");
                let moved = if first { false } else { was.as_ref() != Some(file) };
                let here = moved && !answers(&mut self.offers, app, what.clone());
                if !same {
                    continue;
                }
                match self.shared.designs.get(id) {
                    Some(d) if d.v == *file => {}
                    // A device's first word: another device's version of it stands, but nothing
                    // kept here is thrown away because it was deleted elsewhere once.
                    Some(d) if !here && d.at > 0 && !(first && d.v.is_empty()) => {
                        if hand(&mut self.offers, app, what, d) {
                            apply.designs.insert(id.clone(), d.v.clone());
                        }
                    }
                    d => {
                        let v = stamp(d, file.clone(), now, me);
                        self.shared.designs.insert(id.clone(), v);
                        changed = true;
                    }
                }
            }
            // Deleted here: one at a time, as people do. Several gone at once means the folder
            // was lost, not that they were deleted: they come back (as one gone while the app
            // wasn't running does).
            let gone: Vec<String> = base.keys().filter(|id| !designs.contains_key(*id)).cloned().collect();
            let known: Vec<&String> = gone.iter().filter(|id| self.shared.designs.get(*id).is_some_and(|d| !d.v.is_empty())).collect();
            if same && !mine.start && let [id] = known[..] {
                let v = stamp(self.shared.designs.get(id), String::new(), now, me);
                self.shared.designs.insert(id.clone(), v);
                changed = true;
            }
            for id in &gone {
                base.remove(id);
                keep = true;
            }
            // Made elsewhere.
            if same {
                for (id, d) in &self.shared.designs {
                    if d.at > 0 && !d.v.is_empty() && !designs.contains_key(id) && hand(&mut self.offers, app, format!("d:{id}"), d) {
                        apply.designs.insert(id.clone(), d.v.clone());
                    }
                }
            }
            keep |= first;
        }
        apply.changed = changed;
        apply.keep = changed || keep;
        self.fill(&mut apply);
        apply
    }

    /// The topics, overrides and switches as they stand (for the device page).
    pub fn state(&self) -> Apply {
        let mut a = Apply::default();
        self.fill(&mut a);
        a
    }

    fn fill(&self, a: &mut Apply) {
        for t in Topic::SHOWN {
            a.topics.insert(t.id().to_string(), self.shared.topic_same(t));
        }
        for (k, v) in &self.shared.keys {
            if let Some(t) = topic_of(k)
                && (v.v == "1") != self.shared.topic_same(t)
            {
                a.keys.insert(k.clone(), v.v == "1");
            }
        }
        a.continue_offer = self.shared.switch_on(CONTINUE);
        a.clip_everywhere = self.shared.switch_on(CLIP_EVERYWHERE);
    }

    /// The same everywhere (`same`) or each device's own: when it becomes the same, this app's
    /// values of it go to the others (the device where it was switched leads). True when the
    /// document changed.
    pub fn set_topic(&mut self, app: &str, topic: Topic, same: bool, now: u64, me: &str) -> bool {
        if topic == Topic::Together || self.shared.topic_same(topic) == same {
            return false;
        }
        let v = stamp(self.shared.scopes.get(topic.id()), if same { "1" } else { "0" }.into(), now, me);
        self.shared.scopes.insert(topic.id().to_string(), v);
        if same {
            let base = self.base.get(app).cloned().unwrap_or_default();
            for (k, v) in base {
                if topic_of(&k) == Some(topic) && self.shared.key_same(&k) {
                    let v = stamp(self.shared.values.get(&k), v, now, me);
                    self.shared.values.insert(k, v);
                }
            }
            if topic == Topic::Design
                && let Some(designs) = self.base_designs.get(app).cloned()
            {
                for (id, file) in designs {
                    let v = stamp(self.shared.designs.get(&id), file, now, me);
                    self.shared.designs.insert(id, v);
                }
            }
        }
        true
    }

    /// "Gilt für" of one setting: all devices (`all`) or this one's own. Its value here goes to
    /// the others when it becomes shared.
    pub fn set_key(&mut self, app: &str, key: &str, all: bool, now: u64, me: &str) -> bool {
        let Some(t) = topic_of(key) else { return false };
        if t == Topic::Together || self.shared.key_same(key) == all {
            return false;
        }
        let v = stamp(self.shared.keys.get(key), if all { "1" } else { "0" }.into(), now, me);
        self.shared.keys.insert(key.to_string(), v);
        if all {
            let mine: Vec<(String, String)> = self.base.get(app).map(|b| b.iter().filter(|(k, _)| row_of(k) == key).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
            for (k, v) in mine {
                let v = stamp(self.shared.values.get(&k), v, now, me);
                self.shared.values.insert(k, v);
            }
        }
        true
    }

    /// A collaboration switch, the same on every device.
    pub fn set_switch(&mut self, key: &str, on: bool, now: u64, me: &str) -> bool {
        if topic_of(key) != Some(Topic::Together) {
            return false;
        }
        let v = stamp(self.shared.values.get(key), if on { "1" } else { "0" }.into(), now, me);
        self.shared.values.insert(key.to_string(), v);
        true
    }
}

// --- where a device is ----------------------------------------------------------------------------

/// A place in a notebook: which one, which page, what part of it at what zoom.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub notebook: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub sheet: String,
    /// The page's number (1 …; 0: none, e.g. a board).
    #[serde(default)]
    pub page: u32,
    /// The viewport in the sheet's points (x0, y0, x1, y1); all 0: not known.
    #[serde(default)]
    pub viewport: [f32; 4],
    #[serde(default)]
    pub zoom: f32,
    /// When the device was last used there (unix ms).
    #[serde(default)]
    pub at: u64,
}

impl Place {
    pub fn parse(bytes: &[u8]) -> Option<Place> {
        serde_json::from_slice(bytes).ok()
    }
    pub fn json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
    /// The same notebook and page.
    pub fn same_spot(&self, other: &Place) -> bool {
        self.notebook == other.notebook && self.sheet == other.sheet
    }
}

/// What a device tells its own devices about itself (JSON; every field optional, so older and
/// newer n0te read each other's).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Now {
    /// "tablet", "laptop", "pc", "ipad" or "phone" ("" unknown).
    #[serde(default)]
    pub kind: String,
    /// The notebook open there (None: the library or nothing).
    #[serde(default)]
    pub place: Option<Place>,
    /// The place it was at last, kept when it went back to the library or closed: what
    /// Weitermachen offers then.
    #[serde(default)]
    pub last: Option<Place>,
    /// Battery in percent (None: no battery, or not known).
    #[serde(default)]
    pub battery: Option<u8>,
    #[serde(default)]
    pub charging: bool,
    /// When this was true (unix ms).
    #[serde(default)]
    pub at: u64,
    /// When the device last moved to another place (opened, closed, another page; unix ms).
    #[serde(default)]
    pub moved: u64,
    /// n0te was closed there (the device itself may still sync).
    #[serde(default)]
    pub closed: bool,
}

impl Now {
    pub fn parse(bytes: &[u8]) -> Option<Now> {
        serde_json::from_slice(bytes).ok()
    }
    pub fn json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}

/// A device's picture, drawn in dots as the n0te logo (Geraete6): 13 rows of 21 cells, `#` lit
/// (dim while it is off), `o` its middle (in the accent on this device), `.` faint.
pub fn device_art(kind: &str) -> [&'static str; 13] {
    match kind {
        "laptop" => [
            ".....................",
            "....#############....",
            "....#...........#....",
            "....#...........#....",
            "....#....ooo....#....",
            "....#....ooo....#....",
            "....#....ooo....#....",
            "....#...........#....",
            "....#...........#....",
            "....#############....",
            "..#################..",
            "..#################..",
            ".....................",
        ],
        "pc" => [
            ".....................",
            "...###############...",
            "...#.............#...",
            "...#.....ooo.....#...",
            "...#.....ooo.....#...",
            "...#.....ooo.....#...",
            "...#.............#...",
            "...#.............#...",
            "...###############...",
            ".........###.........",
            "......#########......",
            "......#########......",
            ".....................",
        ],
        "ipad" => [
            "......#########......",
            "......#.......#......",
            "......#.......#......",
            "......#.......#......",
            "......#.......#......",
            "......#..ooo..#......",
            "......#..ooo..#......",
            "......#..ooo..#......",
            "......#.......#......",
            "......#.......#......",
            "......#.......#......",
            "......#.......#......",
            "......#########......",
        ],
        "phone" => [
            ".......#######.......",
            ".......#.....#.......",
            ".......#.....#.......",
            ".......#.....#.......",
            ".......#.....#.......",
            ".......#.ooo.#.......",
            ".......#.ooo.#.......",
            ".......#.ooo.#.......",
            ".......#.....#.......",
            ".......#.....#.......",
            ".......#.....#.......",
            ".......#.....#.......",
            ".......#######.......",
        ],
        _ => [
            ".....................",
            "....#############....",
            "....#...........#....",
            "....#...........#....",
            "....#...........#....",
            "....#....ooo....#....",
            "....#....ooo....#....",
            "....#....ooo....#....",
            "....#...........#....",
            "....#...........#....",
            "....#...........#....",
            "....#############....",
            ".....................",
        ],
    }
}

/// A device's kind from what it says, else from its name (devices before 1.0 say nothing):
/// "tablet", "laptop", "pc", "ipad" or "phone".
pub fn kind_of(told: &str, name: &str) -> &'static str {
    match told {
        "tablet" => return "tablet",
        "laptop" => return "laptop",
        "pc" => return "pc",
        "ipad" => return "ipad",
        "phone" => return "phone",
        _ => {}
    }
    let n = name.to_lowercase();
    if n.contains("ipad") {
        "ipad"
    } else if ["windows", "desktop", "rechner", "computer"].iter().any(|w| n.contains(w)) || n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "pc") {
        "pc"
    } else if ["handy", "phone", "pixel", "iphone"].iter().any(|w| n.contains(w)) {
        "phone"
    } else if ["tablet", "galaxy tab", "tab s"].iter().any(|w| n.contains(w)) || n.ends_with(" tab") {
        "tablet"
    } else {
        "laptop"
    }
}

/// The first line under a device that is on: where it is ("Analysis, Seite 4", "Bibliothek").
pub fn place_line(place: Option<&Place>, en: bool) -> String {
    match place {
        None => if en { "Library" } else { "Bibliothek" }.to_string(),
        Some(p) => {
            let title = if p.title.trim().is_empty() { if en { "Untitled" } else { "Ohne Titel" } } else { p.title.trim() };
            if p.page > 0 { format!("{title}, {} {}", if en { "page" } else { "Seite" }, p.page) } else { title.to_string() }
        }
    }
}

/// The first line under a device that is on, from its last news ([`place_line`], or that n0te is
/// closed there; a device before 1.0 tells nothing).
pub fn now_line(now: Option<&Now>, en: bool) -> String {
    match now {
        None => if en { "Connected" } else { "Verbunden" }.into(),
        Some(n) if n.closed => if en { "n0te is closed there" } else { "n0te ist dort zu" }.into(),
        Some(n) => place_line(n.place.as_ref(), en),
    }
}

/// The first line under a device that is away: since when ("Seit gestern aus", "Seit 14:02 aus").
pub fn away_line(last_seen_ms: u64, now_ms: u64, offset_min: i32, en: bool) -> String {
    if last_seen_ms == 0 {
        return if en { "Not connected yet" } else { "Noch nie verbunden" }.into();
    }
    let day = |ms: u64| (ms as i64 / 1000 + offset_min as i64 * 60).div_euclid(86_400);
    let since = if day(last_seen_ms) == day(now_ms) {
        let secs = (last_seen_ms as i64 / 1000 + offset_min as i64 * 60).rem_euclid(86_400);
        format!("{:02}:{:02}", secs / 3600, secs / 60 % 60)
    } else {
        let w = crate::settings_log::when(last_seen_ms, now_ms, offset_min, en);
        // "am Montag" → "Montag", "am 3. Dez." → "3. Dez."
        w.strip_prefix("am ").or_else(|| w.strip_prefix("on ")).unwrap_or(&w).to_string()
    };
    if en { format!("Off since {since}") } else { format!("Seit {since} aus") }
}

/// The second line under a device: how far it has what this one has.
pub fn sync_line(online: bool, waiting: u32, en: bool) -> String {
    match (online, waiting, en) {
        (true, 0, false) => "Gerade abgeglichen".into(),
        (true, 0, true) => "Just synced".into(),
        (true, _, false) => "Gleicht ab …".into(),
        (true, _, true) => "Syncing …".into(),
        (false, 0, false) => "Alles abgeglichen".into(),
        (false, 0, true) => "All synced".into(),
        (false, 1, false) => "1 Änderung wartet".into(),
        (false, 1, true) => "1 change waiting".into(),
        (false, n, false) => format!("{n} Änderungen warten"),
        (false, n, true) => format!("{n} changes waiting"),
    }
}

/// This device's battery ("Akku 82 %", "Akku 82 % · lädt").
pub fn battery_line(percent: u8, charging: bool, en: bool) -> String {
    match (charging, en) {
        (false, false) => format!("Akku {percent} %"),
        (true, false) => format!("Akku {percent} % · lädt"),
        (false, true) => format!("Battery {percent} %"),
        (true, true) => format!("Battery {percent} % · charging"),
    }
}

/// "Gilt auf 4 Geräten" (after a change of something the same everywhere).
pub fn applies_line(devices: usize, en: bool) -> String {
    match (devices, en) {
        (1, false) => "Gilt auf diesem Gerät".into(),
        (1, true) => "Applies to this device".into(),
        (n, false) => format!("Gilt auf {n} Geräten"),
        (n, true) => format!("Applies to {n} devices"),
    }
}

// --- Weitermachen ---------------------------------------------------------------------------------

/// How old a place may be to be offered (a day's work, not last week's).
pub const OFFER_FOR_MS: u64 = 12 * 3600 * 1000;

/// What "Weitermachen" offers: another device's place.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub device: String,
    pub kind: String,
    pub place: Place,
}

/// The place another device was used at after this one last was (`my_moved`; newest first), not
/// older than [`OFFER_FOR_MS`], and not where this one already is.
pub fn newest_elsewhere(mine: Option<&Place>, my_moved: u64, others: &[(String, Now)], now: u64) -> Option<Offer> {
    others
        .iter()
        .filter_map(|(id, n)| n.place.as_ref().or(n.last.as_ref()).map(|p| (id, n, p)))
        .filter(|(_, _, p)| !p.notebook.is_empty() && p.at > my_moved && now.saturating_sub(p.at) < OFFER_FOR_MS && p.at <= now + 60_000)
        .filter(|(_, _, p)| mine.is_none_or(|m| !m.same_spot(p)))
        .max_by_key(|(_, _, p)| p.at)
        .map(|(id, n, p)| Offer { device: id.clone(), kind: n.kind.clone(), place: p.clone() })
}

/// "Weitermachen" on one device: sitting down at it (the app comes to the front, or another
/// device turns up while this one stood idle) offers exactly the place another device was at
/// last, as a chip ("Seite 4 · Öffnen"). It stays while the other device moves on (its page
/// changes with it) until it is used, put away, or this device moves itself.
#[derive(Debug, Clone, Default)]
pub struct Continue {
    pub offer: Option<Offer>,
    /// The offers put away (device, notebook, sheet): not again for that place.
    away: Vec<(String, String, String)>,
}

/// How long this device must have stood still before a device turning up brings an offer.
pub const IDLE_MS: u64 = 3 * 60 * 1000;

impl Continue {
    fn put_away(&self, o: &Offer) -> bool {
        self.away.iter().any(|(d, n, s)| *d == o.device && *n == o.place.notebook && *s == o.place.sheet)
    }

    /// The app came to the front (started, focused, resumed).
    pub fn front(&mut self, mine: Option<&Place>, my_moved: u64, others: &[(String, Now)], now: u64) {
        self.offer = newest_elsewhere(mine, my_moved, others, now).filter(|o| !self.put_away(o));
    }

    /// Another device told where it is: an offer standing follows it; else, when this device
    /// has stood idle for [`IDLE_MS`] (`idle_since`: its last input), one comes.
    pub fn heard(&mut self, mine: Option<&Place>, my_moved: u64, others: &[(String, Now)], now: u64, idle_since: u64) {
        let next = newest_elsewhere(mine, my_moved, others, now).filter(|o| !self.put_away(o));
        if self.offer.is_some() || now.saturating_sub(idle_since) >= IDLE_MS {
            self.offer = next;
        }
    }

    /// This device moved (opened something, turned a page): the offer goes.
    pub fn moved(&mut self) {
        self.offer = None;
    }

    /// "✕" on the chip: not again for this place.
    pub fn dismiss(&mut self) {
        if let Some(o) = self.offer.take() {
            if self.away.len() >= 32 {
                self.away.remove(0);
            }
            self.away.push((o.device, o.place.notebook, o.place.sheet));
        }
    }

    /// "Öffnen": the place to open (the offer goes).
    pub fn take(&mut self) -> Option<Offer> {
        self.offer.take()
    }
}

// --- two views following each other -------------------------------------------------------------

/// How two views of a notebook work together (n0te-sync's `Live::Together`): following each
/// other ("Ein Heft, zwei Fenster"); the receiver becomes the sender's writing surface ("Tablet
/// als Stift"); the sender is the receiver's writing surface (the receiver shows the page big).
pub const PAIR_MUTUAL: u8 = 0;
pub const PAIR_BE_MY_PEN: u8 = 1;
pub const PAIR_I_AM_YOUR_PEN: u8 = 2;

/// How long a view moved by hand leads: the other one's news doesn't pull it back meanwhile.
pub const LEAD_MS: u64 = 1200;

/// Two views following each other ("Ein Heft, zwei Fenster", "Tablet als Stift"): whether this
/// view should go where the other one is now (`theirs`: its sheet and viewport in sheet points).
/// Not while this view was moved by hand a moment ago (whoever moves leads), and not when it is
/// there already: that is the echo of its own move coming back.
pub fn follows_back(mine: (&str, [f32; 4]), theirs: (&str, [f32; 4]), moved_by_hand_ms: u64, now_ms: u64) -> bool {
    if now_ms.saturating_sub(moved_by_hand_ms) < LEAD_MS {
        return false;
    }
    if mine.0 != theirs.0 {
        return true;
    }
    let (a, b) = (mine.1, theirs.1);
    let w = (a[2] - a[0]).abs().max(1.0);
    let centre = |r: [f32; 4]| ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    let (ca, cb) = (centre(a), centre(b));
    let far = (ca.0 - cb.0).abs() > w * 0.02 || (ca.1 - cb.1).abs() > w * 0.02;
    let zoomed = ((b[2] - b[0]).abs() / w - 1.0).abs() > 0.02;
    far || zoomed
}

/// What a view is in a pair, as each app keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// "Ein Heft, zwei Fenster": both follow each other.
    Mutual,
    /// This one shows the page big; the other one is its pen.
    Screen,
    /// This one is the other one's writing surface ("Tablet als Stift").
    Pen,
}

impl Role {
    /// What this device becomes when the other one asked for `mode` ([`PAIR_MUTUAL`] …).
    pub fn asked(mode: u8) -> Role {
        match mode {
            PAIR_BE_MY_PEN => Role::Pen,
            PAIR_I_AM_YOUR_PEN => Role::Screen,
            _ => Role::Mutual,
        }
    }

    /// The mode the other one is asked for when this device takes the role.
    pub fn mode(self) -> u8 {
        match self {
            Role::Mutual => PAIR_MUTUAL,
            Role::Screen => PAIR_BE_MY_PEN,
            Role::Pen => PAIR_I_AM_YOUR_PEN,
        }
    }
}

/// How much paper shows beside the page on the big screen (share of its width).
const BIG_MARGIN: f32 = 0.02;

/// The page big on the screen of a pair ("Tablet als Stift"): as wide as the screen, at the
/// height of `at_y`, kept where it is (`now`: the part shown) while `at_y` is well inside it.
fn big(page: (f32, f32), aspect: f32, now: Option<[f32; 4]>, at_y: f32) -> [f32; 4] {
    let (pw, ph) = (page.0.max(1.0), page.1.max(1.0));
    let w = pw * (1.0 + 2.0 * BIG_MARGIN);
    let h = w / aspect.clamp(0.1, 10.0);
    let x0 = -pw * BIG_MARGIN;
    let margin = pw * BIG_MARGIN;
    // The whole page fits: it stands in the middle.
    if h >= ph + 2.0 * margin {
        let y0 = (ph - h) / 2.0;
        return [x0, y0, x0 + w, y0 + h];
    }
    let y0 = match now {
        Some(n) if at_y > n[1] + h * 0.15 && at_y < n[1] + h * 0.85 => n[1],
        _ => at_y - h * 0.4,
    }
    .clamp(-margin, ph + margin - h);
    [x0, y0, x0 + w, y0 + h]
}

/// Where this view of a pair goes when the other one tells where it is (`theirs`: sheet and
/// viewport in sheet points; `page`: that sheet's size, `aspect`: this view's width ÷ height);
/// None: it stays. The big screen shows the pen's page as wide as it is, whatever the pen zooms
/// to; the pen turns to the page the big screen turned to and keeps its own zoom.
pub fn pair_view(role: Role, mine: (&str, [f32; 4]), theirs: (&str, [f32; 4]), page: (f32, f32), aspect: f32, moved_by_hand_ms: u64, now_ms: u64) -> Option<[f32; 4]> {
    if now_ms.saturating_sub(moved_by_hand_ms) < LEAD_MS {
        return None;
    }
    match role {
        Role::Mutual => follows_back(mine, theirs, moved_by_hand_ms, now_ms).then_some(theirs.1),
        Role::Pen => (mine.0 != theirs.0).then(|| {
            let (w, h) = (mine.1[2] - mine.1[0], mine.1[3] - mine.1[1]);
            if w <= 1.0 || h <= 1.0 {
                return [0.0, 0.0, page.0, page.1];
            }
            // As much of the new page as it saw of the one before, from where the screen starts.
            let along = |from: f32, seen: f32, all: f32| if seen >= all { (all - seen) / 2.0 } else { from.clamp(0.0, all - seen) };
            let (x, y) = (along(mine.1[0], w, page.0), if h >= page.1 { 0.0 } else { along(theirs.1[1], h, page.1) });
            [x, y, x + w, y + h]
        }),
        Role::Screen => {
            let same = mine.0 == theirs.0;
            // The pen sees the whole page: nothing says where on it; its ink will ([`pair_ink`]).
            let tall = theirs.1[3] - theirs.1[1] > page.1 * 0.8;
            let at = match (tall, same) {
                (true, true) => (mine.1[1] + mine.1[3]) / 2.0,
                (true, false) => 0.0,
                _ => (theirs.1[1] + theirs.1[3]) / 2.0,
            };
            let to = big(page, aspect, same.then_some(mine.1), at);
            (!same || follows_back(mine, (theirs.0, to), 0, now_ms)).then_some(to)
        }
    }
}

/// The pen of a pair writes at `y` on the page the big screen shows (`mine`): where the big
/// screen goes so that it is seen, None when it is. `mine` None: it shows another page.
pub fn pair_ink(mine: Option<[f32; 4]>, y: f32, page: (f32, f32), aspect: f32) -> Option<[f32; 4]> {
    let to = big(page, aspect, None, y);
    let Some(mine) = mine else { return Some(to) };
    let h = mine[3] - mine[1];
    if y > mine[1] + h * 0.05 && y < mine[3] - h * 0.05 {
        return None;
    }
    follows_back(("", mine), ("", to), 0, u64::MAX).then_some(to)
}

// --- Kopieren hier, einfügen dort -----------------------------------------------------------------

/// A stroke of copied ink: its brush (as core `ink::Brush`) and samples (packed LE f32 x, y,
/// pressure, t_ms; points from the copied box's top left).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipStroke {
    pub width: f32,
    pub thinning: f32,
    pub color: u32,
    pub kind: u8,
    pub samples: Vec<u8>,
}

/// What was copied on one device, for the others: a picture (PNG) for any program, the text
/// where there is some (recognised handwriting, typed text), and the ink for n0te's own paste
/// (empty for a cut-out: n0te pastes the picture then). `w` × `h`: the box in points.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Copied {
    #[serde(default)]
    pub png: Vec<u8>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub ink: Vec<ClipStroke>,
    #[serde(default)]
    pub w: f32,
    #[serde(default)]
    pub h: f32,
}

impl Copied {
    /// As JSON for the apps talking to n0te-sync (the picture and the samples as base64).
    pub fn wire(&self) -> serde_json::Value {
        use crate::webshare::base64;
        let ink: Vec<serde_json::Value> = self.ink.iter().map(|s| serde_json::json!([s.width, s.thinning, s.color, s.kind, base64(&s.samples)])).collect();
        serde_json::json!({ "png": base64(&self.png), "text": self.text, "ink": ink, "w": self.w, "h": self.h })
    }

    /// [`Copied::wire`]'s form back (other fields beside it are ignored).
    pub fn from_wire(v: &serde_json::Value) -> Option<Copied> {
        use crate::webshare::unbase64;
        let ink = v["ink"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|s| Some(ClipStroke { width: s[0].as_f64()? as f32, thinning: s[1].as_f64()? as f32, color: s[2].as_u64()? as u32, kind: s[3].as_u64()? as u8, samples: unbase64(s[4].as_str()?)? }))
                    .collect()
            })
            .unwrap_or_default();
        Some(Copied { png: unbase64(v["png"].as_str().unwrap_or(""))?, text: v["text"].as_str().unwrap_or("").to_string(), ink, w: v["w"].as_f64().unwrap_or(0.0) as f32, h: v["h"].as_f64().unwrap_or(0.0) as f32 })
    }

    pub fn is_empty(&self) -> bool {
        self.png.is_empty() && self.text.trim().is_empty() && self.ink.is_empty()
    }
    /// How big it is on the wire (roughly).
    pub fn size(&self) -> usize {
        self.png.len() + self.text.len() + self.ink.iter().map(|s| s.samples.len() + 16).sum::<usize>()
    }
}

/// The words of what was copied: the page's texts (core `Sheet::search_texts`: handwriting as it
/// was read, headings, typed text) the copy took — by its strokes (`strokes`), or lying in the
/// part cut out (`region`) —, line by line from top to bottom. "" when nothing was read yet.
pub fn copied_text(texts: &[crate::search::SearchText], strokes: &std::collections::HashSet<String>, region: Option<[f32; 4]>) -> String {
    use crate::search::HitKind;
    let mut lines: Vec<&crate::search::SearchText> = texts
        .iter()
        .filter(|t| match (region, t.strokes.is_empty()) {
            (Some(r), _) => {
                let (cx, cy) = ((t.x0 + t.x1) / 2.0, (t.y0 + t.y1) / 2.0);
                cx >= r[0] && cx <= r[2] && cy >= r[1] && cy <= r[3]
            }
            // Most of a line's strokes: a word taken out of it isn't the line.
            (None, false) => t.strokes.iter().filter(|s| strokes.contains(*s)).count() * 10 >= t.strokes.len() * 6,
            (None, true) => false,
        })
        .collect();
    // A heading is read as handwriting too: once is enough.
    let heads: Vec<&String> = lines.iter().filter(|t| t.kind == HitKind::Heading).flat_map(|t| &t.strokes).collect();
    let twice: Vec<bool> = lines.iter().map(|t| t.kind == HitKind::Ink && !t.strokes.is_empty() && t.strokes.iter().all(|s| heads.contains(&s))).collect();
    let mut keep = twice.iter().map(|t| !t);
    lines.retain(|_| keep.next().unwrap_or(true));
    lines.sort_by(|a, b| a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0)));
    lines.iter().map(|t| t.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "tablet-id";
    const B: &str = "laptop-id";

    fn mine(pairs: &[(&str, &str)]) -> Mine {
        Mine { values: pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), designs: None, start: false }
    }

    #[test]
    fn topics_cover_what_the_board_lists_and_names_never_leave() {
        assert_eq!(topic_of("theme"), Some(Topic::Design));
        assert_eq!(topic_of("plain_first"), Some(Topic::Design));
        assert_eq!((topic_of("bars"), topic_of("toolbar")), (Some(Topic::Bars), None));
        assert_eq!(topic_of("pen_button"), Some(Topic::Pen));
        assert_eq!(topic_of("double_tap"), Some(Topic::Pen));
        assert_eq!(topic_of("shapes"), Some(Topic::Pen));
        assert_eq!(topic_of("paper"), Some(Topic::Pages));
        assert_eq!(topic_of("page_numbers"), Some(Topic::Pages));
        assert_eq!(topic_of("web_dark"), Some(Topic::Browser));
        assert_eq!(topic_of("web_home"), Some(Topic::Browser));
        assert_eq!(topic_of(CONTINUE), Some(Topic::Together));
        for own in ["display_name", "person_name", "pen_id", "cloud_sync", "update_pre", "language", "formula_tex", "test_mode", "web_sync_marks", "devices"] {
            assert_eq!(topic_of(own), None, "{own} stays on its device");
        }
        // Defaults as drawn.
        let s = Shared::default();
        assert!(s.topic_same(Topic::Design) && s.topic_same(Topic::Pages) && s.topic_same(Topic::Browser));
        assert!(!s.topic_same(Topic::Bars) && !s.topic_same(Topic::Pen));
        assert!(s.switch_on(CONTINUE) && s.switch_on(CLIP_EVERYWHERE));
    }

    /// Two devices: a change on one reaches the other, a new device's defaults never win, the
    /// echo settles.
    #[test]
    fn a_change_goes_everywhere_and_a_new_device_takes_the_others_settings() {
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        // The tablet has used n0te for a while: dots chosen long ago, then lines today.
        tablet.put("android", &mine(&[("paper", "dots"), ("page_numbers", "1")]), 1000, A);
        let a = tablet.put("android", &mine(&[("paper", "lines"), ("page_numbers", "1")]), 5000, A);
        assert!(a.changed && a.values.is_empty());
        assert_eq!(tablet.shared.chosen("paper"), Some("lines"));
        // A new laptop with its defaults: it hears the tablet first, then hands its values over.
        laptop.shared.merge(&tablet.shared);
        let a = laptop.put("laptop", &mine(&[("paper", "grid"), ("page_numbers", "0")]), 6000, B);
        assert_eq!(a.values.get("paper").map(String::as_str), Some("lines"), "the tablet's choice wins over the laptop's default");
        assert!(!a.values.contains_key("page_numbers"), "nobody chose page numbers: the laptop keeps its own");
        // The laptop applied it: the next hand-over is no change (no echo).
        let a = laptop.put("laptop", &mine(&[("paper", "lines"), ("page_numbers", "0")]), 7000, B);
        assert!(a.values.is_empty());
        assert!(!laptop.shared.lacks_from(&tablet.shared));
        // Now the laptop changes it: the tablet takes it.
        let a = laptop.put("laptop", &mine(&[("paper", "blank"), ("page_numbers", "0")]), 8000, B);
        assert!(a.changed);
        assert!(tablet.shared.merge(&laptop.shared));
        let a = tablet.put("android", &mine(&[("paper", "lines"), ("page_numbers", "1")]), 9000, A);
        assert_eq!(a.values.get("paper").map(String::as_str), Some("blank"));
        // Merging again changes nothing (idempotent), both hold the same.
        assert!(!tablet.shared.merge(&laptop.shared));
        assert!(!laptop.shared.merge(&tablet.shared));
    }

    #[test]
    fn per_device_topics_stay_and_a_topic_made_shared_spreads_from_where_it_was_switched() {
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        tablet.put("android", &mine(&[("pen_button", "erase")]), 1000, A);
        tablet.put("android", &mine(&[("pen_button", "mark")]), 2000, A);
        laptop.put("tablet", &mine(&[("pen_button", "select")]), 1000, B);
        laptop.shared.merge(&tablet.shared);
        // The pen is each device's own by default: nothing goes or comes.
        assert!(laptop.put("tablet", &mine(&[("pen_button", "select")]), 3000, B).values.is_empty());
        assert_eq!(laptop.shared.chosen("pen_button"), None);
        // Switched to "Überall gleich" on the tablet: its pen setting goes to the laptop.
        assert!(tablet.set_topic("android", Topic::Pen, true, 4000, A));
        laptop.shared.merge(&tablet.shared);
        let a = laptop.put("tablet", &mine(&[("pen_button", "select")]), 5000, B);
        assert_eq!(a.values.get("pen_button").map(String::as_str), Some("mark"));
        assert_eq!(a.topics.get("pen"), Some(&true));
        // Back to "Je Gerät" on the laptop: its own change stays there.
        assert!(laptop.set_topic("tablet", Topic::Pen, false, 6000, B));
        laptop.put("tablet", &mine(&[("pen_button", "laser")]), 7000, B);
        tablet.shared.merge(&laptop.shared);
        assert!(tablet.put("android", &mine(&[("pen_button", "mark")]), 8000, A).values.is_empty());
        assert!(!tablet.shared.topic_same(Topic::Pen));
    }

    #[test]
    fn gilt_fuer_one_setting_beats_its_topic() {
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        tablet.put("android", &mine(&[("web_dark", "0")]), 1000, A);
        laptop.put("laptop", &mine(&[("web_dark", "0")]), 1000, B);
        // Browser is the same everywhere, but this one setting is the tablet's own.
        assert!(tablet.set_key("android", "web_dark", false, 2000, A));
        laptop.shared.merge(&tablet.shared);
        laptop.put("laptop", &mine(&[("web_dark", "1")]), 3000, B);
        tablet.shared.merge(&laptop.shared);
        assert!(tablet.put("android", &mine(&[("web_dark", "0")]), 4000, A).values.is_empty());
        assert_eq!(tablet.state().keys.get("web_dark"), Some(&false));
        // A setting of a per-device topic made shared: its value goes.
        tablet.put("android", &mine(&[("pen_only", "1")]), 5000, A);
        assert!(tablet.set_key("android", "pen_only", true, 6000, A));
        laptop.shared.merge(&tablet.shared);
        let a = laptop.put("laptop", &mine(&[("pen_only", "0")]), 7000, B);
        assert_eq!(a.values.get("pen_only").map(String::as_str), Some("1"));
        // Names can't be shared at all.
        assert!(!tablet.set_key("android", "display_name", true, 8000, A));
    }

    #[test]
    fn folder_and_night_designs_travel_with_the_design_topic() {
        for key in ["folder_designs", "folder_rules", "day_night", "night_design", "night_when", "sounds_on"] {
            assert_eq!(topic_of(key), Some(Topic::Design), "{key}");
        }
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        let rules = "Uni\twerkbank\nUni/Mathe\tskizzenbuch";
        let fresh = [("folder_rules", ""), ("day_night", "0"), ("night_design", "night")];
        tablet.put("android", &mine(&fresh), 1000, A);
        // Chosen on the tablet: now it is the person's word.
        tablet.put("android", &mine(&[("folder_rules", rules), ("day_night", "1"), ("night_design", "glas")]), 2000, A);
        // A later newcomer (or a device that doesn't know a key) takes what it knows.
        laptop.shared.merge(&tablet.shared);
        let got = laptop.put("desktop", &mine(&fresh), 3000, B);
        assert_eq!(got.values.get("folder_rules").map(String::as_str), Some(rules));
        assert_eq!(got.values.get("night_design").map(String::as_str), Some("glas"));
    }

    #[test]
    fn own_designs_come_and_go_with_the_design_topic() {
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        let with = |pairs: &[(&str, &str)]| Mine { designs: Some(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()), ..Mine::default() };
        tablet.put("android", &with(&[("kreide", "{\"name\":\"Kreide\"}")]), 1000, A);
        laptop.put("laptop", &with(&[]), 1000, B);
        laptop.shared.merge(&tablet.shared);
        let a = laptop.put("laptop", &with(&[]), 2000, B);
        assert_eq!(a.designs.get("kreide").map(String::as_str), Some("{\"name\":\"Kreide\"}"));
        // Written there; then deleted on the laptop: gone on the tablet too.
        laptop.put("laptop", &with(&[("kreide", "{\"name\":\"Kreide\"}")]), 3000, B);
        let a = laptop.put("laptop", &with(&[]), 4000, B);
        assert!(a.changed);
        tablet.shared.merge(&laptop.shared);
        let a = tablet.put("android", &with(&[("kreide", "{\"name\":\"Kreide\"}")]), 5000, A);
        assert_eq!(a.designs.get("kreide").map(String::as_str), Some(""), "an empty file: delete it");
        // Too big to share: stays.
        let big = "x".repeat(MAX_DESIGN + 1);
        tablet.put("android", &with(&[("foto", &big)]), 6000, A);
        assert!(!tablet.shared.designs.contains_key("foto"));
    }

    /// An older n0te that can't take a value (an unknown choice) or a design never sends its
    /// stand-in to the devices that can.
    #[test]
    fn what_a_device_cannot_take_never_goes_back() {
        let (mut tablet, mut old) = (Book::default(), Book::default());
        tablet.put("android", &mine(&[("paper", "grid"), ("jump_zoom", "100")]), 1000, A);
        tablet.put("android", &mine(&[("paper", "hexagons"), ("jump_zoom", "300")]), 2000, A);
        old.shared.merge(&tablet.shared);
        let a = old.put("laptop", &mine(&[("paper", "grid"), ("jump_zoom", "100")]), 3000, B);
        assert_eq!(a.values.len(), 2);
        // It made "lines" of the paper it doesn't know and kept its own zoom.
        let a = old.put("laptop", &mine(&[("paper", "lines"), ("jump_zoom", "100")]), 3001, B);
        assert!(!a.changed && !a.values.contains_key("paper"));
        for t in 0..5 {
            assert!(!old.put("laptop", &mine(&[("paper", "lines"), ("jump_zoom", "100")]), 3002 + t, B).changed);
        }
        assert!(old.put("laptop", &mine(&[("paper", "lines"), ("jump_zoom", "100")]), 3010, B).values.is_empty(), "not asked for ever");
        assert_eq!((old.shared.chosen("paper"), old.shared.chosen("jump_zoom")), (Some("hexagons"), Some("300")));
        // Restarted before it applied anything: still no change of the person's.
        let mut old = Book::parse(&old.json()).unwrap();
        assert!(!old.put("laptop", &mine(&[("paper", "lines"), ("jump_zoom", "100")]), 4000, B).changed);
        // The person really picks something there: that goes.
        old.put("laptop", &mine(&[("paper", "lines"), ("jump_zoom", "300")]), 4001, B);
        let a = old.put("laptop", &mine(&[("paper", "dots"), ("jump_zoom", "300")]), 4002, B);
        assert!(!a.changed, "the answer to what was handed over again");
        assert!(old.put("laptop", &mine(&[("paper", "grid"), ("jump_zoom", "300")]), 4003, B).changed);
        assert_eq!(old.shared.chosen("paper"), Some("grid"));

        // A design it can't read isn't "deleted" by it.
        let with = |pairs: &[(&str, &str)]| Mine { designs: Some(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()), ..Mine::default() };
        let (mut tablet, mut old) = (Book::default(), Book::default());
        tablet.put("android", &with(&[("neu", "{}")]), 1000, A);
        old.shared.merge(&tablet.shared);
        for t in 0..5 {
            assert!(!old.put("laptop", &with(&[]), 2000 + t, B).changed);
        }
        assert_eq!(old.shared.designs["neu"].v, "{}");
        // A folder lost with all designs deletes none of them; a design made again stays.
        tablet.put("android", &with(&[("neu", "{}"), ("alt", "{}")]), 3000, A);
        let a = tablet.put("android", &with(&[]), 4000, A);
        assert!(!a.changed && a.designs.len() == 2, "{a:?}");
        tablet.put("android", &with(&[("neu", "{}"), ("alt", "{}")]), 5000, A);
        tablet.put("android", &with(&[("neu", "{}")]), 6000, A);
        assert_eq!(tablet.shared.designs["alt"].v, "");
        assert!(tablet.put("android", &with(&[("neu", "{}"), ("alt", "{}")]), 7000, A).designs.is_empty());
        assert_eq!(tablet.shared.designs["alt"].v, "{}");
    }

    /// Another paper chosen elsewhere: the spacing the row shows changes with it, and that is no
    /// choice of this device's.
    #[test]
    fn the_papers_spacings_travel_by_kind() {
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        let of = |paper: &str, grid: &str, dots: &str, shown: &str| mine(&[("paper", paper), ("grid_size", grid), ("dot_spacing", dots), ("spacing", shown)]);
        tablet.put("android", &of("grid", "17", "20", "17"), 1, A);
        laptop.put("laptop", &of("grid", "17", "25", "17"), 1, B);
        tablet.put("android", &of("dots", "17", "20", "20"), 100, A);
        laptop.shared.merge(&tablet.shared);
        assert_eq!(laptop.put("laptop", &of("grid", "17", "25", "17"), 200, B).values.len(), 1, "only the paper");
        assert!(!laptop.put("laptop", &of("dots", "17", "25", "25"), 201, B).changed);
        assert_eq!(laptop.shared.chosen("dot_spacing"), None);
        // "Gilt für" at the row "spacing" is about all three.
        assert!(tablet.set_key("android", "spacing", false, 300, A));
        assert!(!tablet.shared.key_same("dot_spacing") && tablet.shared.key_same("paper"));
        assert!(tablet.set_key("android", "spacing", true, 400, A));
        assert_eq!((tablet.shared.chosen("dot_spacing"), tablet.shared.chosen("spacing")), (Some("20"), None));
    }

    /// Another device's clock runs a day ahead: a later change here still counts.
    #[test]
    fn values_nobody_chose_are_kept_without_a_word() {
        let v = |v: &str, at| Value { v: v.into(), at, by: "b".into() };
        let mut a = Shared::default();
        let mut b = Shared::default();
        b.values.insert("paper".into(), v("grid", 0));
        assert!(a.lacks_from(&b) && !a.chosen_in(&b));
        assert!(a.merge(&b));
        b.values.insert("paper".into(), v("dots", 5));
        assert!(a.chosen_in(&b));
    }

    /// The settings file gone or written anew with defaults (a reinstall, a mishap): the other
    /// devices keep theirs, and this one gets the shared settings back.
    #[test]
    fn a_lost_settings_file_never_goes_to_the_other_devices() {
        let old = [("paper", "dots"), ("page_numbers", "1"), ("theme", "ocean"), ("grid_size", "20"), ("page_scale", "page")];
        let new = [("paper", "grid"), ("page_numbers", "0"), ("theme", "nothing"), ("grid_size", "17"), ("page_scale", "width")];
        let mut b = Book::default();
        b.put("laptop", &mine(&new), 1000, A);
        b.put("laptop", &mine(&old), 2000, A);
        let shared = b.shared.clone();
        // Started with the defaults again: nothing chosen, the shared ones come back.
        let a = b.put("laptop", &Mine { start: true, ..mine(&new) }, 9000, A);
        assert!(!a.changed && b.shared == shared);
        assert_eq!(a.values, old.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        assert!(b.put("laptop", &mine(&old), 9100, A).values.is_empty(), "taken");
        // One setting changed just before it closed is still a choice at the next start.
        let mut one = old;
        one[0].1 = "blank";
        assert!(b.put("laptop", &Mine { start: true, ..mine(&one) }, 9900, A).changed);
        assert_eq!(b.shared.chosen("paper"), Some("blank"));
        // While it runs, many at once are the person's ("Zurücksetzen").
        assert!(b.put("laptop", &mine(&new), 10_000, A).changed);
        assert_eq!(b.shared.chosen("theme"), Some("nothing"));
        // A design missing at the start isn't deleted elsewhere.
        let with = |start, d: &[&str]| Mine { designs: Some(d.iter().map(|k| (k.to_string(), "{}".to_string())).collect()), start, ..Mine::default() };
        b.put("laptop", &with(false, &[]), 1, A);
        b.put("laptop", &with(false, &["meins"]), 2, A);
        assert_eq!(b.put("laptop", &with(true, &[]), 3, A).designs.get("meins").map(String::as_str), Some("{}"));
        b.put("laptop", &with(false, &["meins"]), 4, A);
        assert!(b.put("laptop", &with(false, &[]), 5, A).changed, "deleted while it runs: everywhere");
    }

    #[test]
    fn every_kind_has_its_picture() {
        for k in ["tablet", "laptop", "pc", "ipad", "phone"] {
            let art = device_art(k);
            assert!(art.iter().all(|r| r.len() == 21 && r.bytes().all(|b| b"#o.".contains(&b))), "{k}");
            assert_eq!(art.concat().matches('o').count(), 9, "{k}");
        }
    }

    #[test]
    fn a_clock_running_ahead_does_not_win_for_ever() {
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        tablet.put("android", &mine(&[("paper", "grid")]), 1, A);
        tablet.put("android", &mine(&[("paper", "dots")]), 90_000_000, A);
        laptop.shared.merge(&tablet.shared);
        laptop.put("laptop", &mine(&[("paper", "grid")]), 5000, B);
        laptop.put("laptop", &mine(&[("paper", "dots")]), 5001, B);
        assert!(laptop.put("laptop", &mine(&[("paper", "lines")]), 6000, B).changed);
        assert!(tablet.shared.merge(&laptop.shared));
        assert_eq!(tablet.shared.chosen("paper"), Some("lines"));
    }

    /// The bar editor's "Gilt für" and the topic "Leisten" are one thing.
    #[test]
    fn the_bar_editors_scope_is_the_topic_bars() {
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        tablet.put("android", &mine(&[("bars", "[1]"), ("bars_scope", "device")]), 1000, A);
        laptop.put("laptop", &mine(&[("bars", "[2]"), ("bars_scope", "device")]), 1000, B);
        // Switched to all devices in the tablet's bar editor: the topic follows, its bars go.
        let a = tablet.put("android", &mine(&[("bars", "[1]"), ("bars_scope", "all")]), 2000, A);
        assert!(a.changed && a.topics["bars"] && a.values.is_empty());
        laptop.shared.merge(&tablet.shared);
        let a = laptop.put("laptop", &mine(&[("bars", "[2]"), ("bars_scope", "device")]), 3000, B);
        assert_eq!((a.values["bars"].as_str(), a.values["bars_scope"].as_str()), ("[1]", "all"));
        let a = laptop.put("laptop", &mine(&[("bars", "[1]"), ("bars_scope", "all")]), 3001, B);
        assert!(!a.changed && a.values.is_empty());
        // Switched back on the laptop's device page: the editors follow.
        assert!(laptop.set_topic("laptop", Topic::Bars, false, 4000, B));
        let a = laptop.put("laptop", &mine(&[("bars", "[1]"), ("bars_scope", "all")]), 4001, B);
        assert_eq!(a.values["bars_scope"], "device");
        assert!(!laptop.put("laptop", &mine(&[("bars", "[1]"), ("bars_scope", "device")]), 4002, B).changed);
        assert!(!laptop.shared.topic_same(Topic::Bars));
    }

    /// A bar changed on one device: on the other too while "Leisten" is the same everywhere (the
    /// bar in use there stays), never while each device has its own.
    #[test]
    fn a_bar_changed_on_one_device_shows_on_the_other_when_they_are_the_same() {
        use crate::bars::Bars;
        let (mut tablet, mut laptop) = (Book::default(), Book::default());
        let hand = |b: &Bars, all: bool| mine(&[("bars", &b.shared()), ("bars_scope", if all { "all" } else { "device" })]);
        let (mut there, mut here) = (Bars::default(), Bars::default());
        let drawing = here.add_bar("draw", None, false).expect("a second bar");
        here.active = drawing.clone();
        there.add_bar("draw", None, false);
        tablet.put("android", &hand(&there, false), 1000, A);
        laptop.put("laptop", &hand(&here, false), 1000, B);
        // "Je Gerät": what the tablet takes out stays its own business.
        let first = there.bars[0].id.clone();
        there.bar_mut(&first).unwrap().remove("loupe");
        tablet.put("android", &hand(&there, false), 2000, A);
        laptop.shared.merge(&tablet.shared);
        assert!(!laptop.put("laptop", &hand(&here, false), 2001, B).values.contains_key("bars"));
        // "Überall gleich", said on the tablet: its bars are on the laptop, where "Zeichnen" stays in use.
        tablet.put("android", &hand(&there, true), 3000, A);
        laptop.shared.merge(&tablet.shared);
        let a = laptop.put("laptop", &hand(&here, false), 3001, B);
        assert_eq!(a.values["bars_scope"], "all");
        here = here.taken(&a.values["bars"]).expect("bars");
        assert!(!here.bars[0].holds("loupe") && here.active == drawing);
        assert!(laptop.put("laptop", &hand(&here, true), 3002, B).values.is_empty(), "nothing more to do");
        // Another bar picked is no change for the others; a button taken out is.
        here.active = first.clone();
        assert!(!laptop.put("laptop", &hand(&here, true), 4000, B).changed);
        here.bar_mut(&first).unwrap().remove("hand");
        assert!(laptop.put("laptop", &hand(&here, true), 5000, B).changed);
        tablet.shared.merge(&laptop.shared);
        let a = tablet.put("android", &hand(&there, true), 5001, A);
        there = there.taken(&a.values["bars"]).expect("bars");
        assert!(!there.bars[0].holds("hand"));
        // Unreadable bars change nothing.
        assert!(there.taken("{}").is_none() && there.taken("x").is_none());
    }

    #[test]
    fn the_wire_form_reads_back_and_unknown_fields_are_ignored() {
        let mut b = Book::default();
        b.put("android", &mine(&[("paper", "dots")]), 1000, A);
        b.put("android", &mine(&[("paper", "grid")]), 2000, A);
        let bytes = b.shared.json();
        assert_eq!(Shared::parse(&bytes).unwrap(), b.shared);
        // A newer n0te's extra field: read, ignored.
        let newer = br#"{"values":{"paper":{"v":"lines","at":5,"by":"x"}},"future":{"a":1}}"#;
        assert_eq!(Shared::parse(newer).unwrap().values["paper"].v, "lines");
        let now = Now { kind: "tablet".into(), place: Some(Place { notebook: "nb".into(), title: "Analysis".into(), sheet: "s".into(), page: 4, viewport: [0.0, 0.0, 595.0, 842.0], zoom: 1.0, at: 9 }), last: None, battery: Some(82), charging: false, at: 10, moved: 9, closed: false };
        assert_eq!(Now::parse(&now.json()).unwrap(), now);
        assert_eq!(Now::parse(b"{}").unwrap(), Now::default());
    }

    #[test]
    fn lines_under_a_device_read_as_drawn() {
        let p = Place { notebook: "nb".into(), title: "Analysis".into(), page: 4, ..Place::default() };
        assert_eq!(place_line(Some(&p), false), "Analysis, Seite 4");
        assert_eq!(place_line(Some(&p), true), "Analysis, page 4");
        assert_eq!(place_line(None, false), "Bibliothek");
        assert_eq!(now_line(None, false), "Verbunden", "a device before 1.0");
        assert_eq!(now_line(Some(&Now { closed: true, ..Now::default() }), false), "n0te ist dort zu");
        assert_eq!(sync_line(true, 0, false), "Gerade abgeglichen");
        assert_eq!(sync_line(false, 12, false), "12 Änderungen warten");
        assert_eq!(sync_line(false, 1, false), "1 Änderung wartet");
        assert_eq!(battery_line(82, false, false), "Akku 82 %");
        assert_eq!(applies_line(4, false), "Gilt auf 4 Geräten");
        // 2026-12-22 15:00 UTC; yesterday, today at 09:05, a week ago.
        let now = 1_797_951_600_000u64;
        assert_eq!(away_line(now - 86_400_000, now, 0, false), "Seit gestern aus");
        assert_eq!(away_line(now - 6 * 3600_000 + 300_000, now, 0, false), "Seit 09:05 aus");
        assert_eq!(away_line(now - 86_400_000, now, 0, true), "Off since yesterday");
        assert!(away_line(now - 3 * 86_400_000, now, 0, false).starts_with("Seit ") && !away_line(now - 3 * 86_400_000, now, 0, false).contains(" am "));
        assert_eq!(away_line(0, now, 0, false), "Noch nie verbunden");
        assert_eq!(kind_of("", "Windows-PC"), "pc");
        assert_eq!(kind_of("", "iPad von Alex"), "ipad");
        assert_eq!(kind_of("", "Tablet"), "tablet");
        assert_eq!(kind_of("", "ThinkPad"), "laptop");
        assert_eq!(kind_of("tablet", "Laptop"), "tablet", "what it says beats its name");
    }

    fn at(notebook: &str, sheet: &str, page: u32, t: u64) -> Now {
        Now { kind: "tablet".into(), place: Some(Place { notebook: notebook.into(), title: "Analysis".into(), sheet: sheet.into(), page, viewport: [0.0, 100.0, 300.0, 500.0], zoom: 2.0, at: t }), at: t, moved: t, ..Now::default() }
    }

    #[test]
    fn weitermachen_offers_the_place_of_the_device_used_last() {
        let hour = 3600_000u64;
        let now = 100 * hour;
        let mut c = Continue::default();
        // The tablet was at page 4 an hour ago; the laptop last moved this morning.
        let others = vec![("tab".to_string(), at("nb", "s4", 4, now - hour))];
        c.front(None, now - 5 * hour, &others, now);
        let o = c.offer.clone().expect("an offer");
        assert_eq!((o.device.as_str(), o.place.page, o.place.zoom), ("tab", 4, 2.0));
        // The tablet turns the page while it stands: the chip follows it.
        let others = vec![("tab".to_string(), at("nb", "s5", 5, now))];
        c.heard(None, now - 5 * hour, &others, now, now - 10_000);
        assert_eq!(c.offer.as_ref().unwrap().place.page, 5);
        // "Öffnen" takes it.
        assert_eq!(c.take().unwrap().place.sheet, "s5");
        assert!(c.offer.is_none());
        // Used here since: nothing to offer.
        c.front(None, now + 1, &others, now + 2);
        assert!(c.offer.is_none());
        // Back in its library there: still offered.
        let gone = Now { last: others[0].1.place.clone(), ..Now::default() };
        assert!(newest_elsewhere(None, 0, &[("tab".into(), gone)], now + 3).is_some());
        // Already there: nothing.
        let here = others[0].1.place.clone().unwrap();
        c.front(Some(&here), 0, &others, now + 3);
        assert!(c.offer.is_none());
        // Too old: nothing.
        c.front(None, 0, &others, now + OFFER_FOR_MS + 1);
        assert!(c.offer.is_none());
        // Busy here: a device turning up brings no chip; idle for a while: it does.
        let mut c = Continue::default();
        c.heard(None, 0, &others, now + 1000, now);
        assert!(c.offer.is_none());
        c.heard(None, 0, &others, now + IDLE_MS, now);
        assert!(c.offer.is_some());
        // Put away: not again for that place, but for the next one.
        c.dismiss();
        c.front(None, 0, &others, now + 1);
        assert!(c.offer.is_none());
        let next = vec![("tab".to_string(), at("nb", "s6", 6, now + 5))];
        c.front(None, 0, &next, now + 6);
        assert_eq!(c.offer.as_ref().unwrap().place.page, 6);
        // This device moves: it goes.
        c.moved();
        assert!(c.offer.is_none());
    }

    #[test]
    fn two_views_follow_each_other_without_chasing() {
        let r = [0.0, 0.0, 300.0, 400.0];
        // Somewhere else: follow.
        assert!(follows_back(("a", r), ("b", r), 0, 10_000));
        assert!(follows_back(("a", r), ("a", [0.0, 300.0, 300.0, 700.0]), 0, 10_000));
        // The echo of our own move (same centre, same width; the other screen is taller): stay.
        assert!(!follows_back(("a", r), ("a", [0.0, -50.0, 300.0, 450.0]), 0, 10_000));
        // Moved by hand a moment ago: this view leads.
        assert!(!follows_back(("a", r), ("b", r), 9_500, 10_000));
        // Zoomed there: follow.
        assert!(follows_back(("a", r), ("a", [75.0, 100.0, 225.0, 300.0]), 0, 10_000));
    }

    /// "Tablet als Stift": the big screen shows the page as wide as it is, whatever part the
    /// tablet zooms into, and goes along as the pen writes on; the tablet turns with the screen.
    #[test]
    fn the_big_screen_shows_the_pens_page_whatever_the_pen_zooms_to() {
        let (page, wide) = ((600.0, 800.0), 1.6);
        let pen = ("a", [100.0, 500.0, 250.0, 600.0]);
        let to = pair_view(Role::Screen, ("b", [0.0; 4]), pen, page, wide, 0, 10_000).unwrap();
        assert!(to[0] <= 0.0 && to[2] >= 600.0 && to[1] < 550.0 && to[3] > 550.0, "{to:?}");
        // The pen moves a little: the screen holds still; far down: it goes along.
        assert_eq!(pair_view(Role::Screen, ("a", to), ("a", [120.0, 520.0, 270.0, 620.0]), page, wide, 0, 20_000), None);
        let far = pair_view(Role::Screen, ("a", to), ("a", [120.0, 10.0, 270.0, 110.0]), page, wide, 0, 20_000).unwrap();
        assert!(far[1] < 20.0);
        // The pen sees the whole page: the screen stays until ink says where.
        assert_eq!(pair_view(Role::Screen, ("a", far), ("a", [0.0, 0.0, 600.0, 800.0]), page, wide, 0, 20_000), None);
        let ink = pair_ink(Some(far), 700.0, page, wide).unwrap();
        assert!(ink[1] < 700.0 && ink[3] > 700.0);
        assert_eq!(pair_ink(Some(ink), 700.0, page, wide), None);
        // An upright screen shows the whole page.
        let all = pair_view(Role::Screen, ("b", [0.0; 4]), pen, page, 0.6, 0, 10_000).unwrap();
        assert!(all[1] <= 0.0 && all[3] >= 800.0);
        assert_eq!(pair_ink(Some(all), 790.0, page, 0.6), None);
        // The pen: only another page moves it; a screen scrolled by hand leads for a moment.
        assert_eq!(pair_view(Role::Pen, ("a", pen.1), ("a", to), page, wide, 0, 10_000), None);
        // Another page: there, seeing as much of it as before (its own zoom).
        assert_eq!(pair_view(Role::Pen, ("a", pen.1), ("b", [-12.0, 300.0, 612.0, 690.0]), page, wide, 0, 10_000), Some([100.0, 300.0, 250.0, 400.0]));
        assert_eq!(pair_view(Role::Pen, ("a", [-200.0, 90.0, 800.0, 990.0]), ("b", to), page, wide, 0, 10_000), Some([-200.0, 0.0, 800.0, 900.0]));
        assert_eq!(pair_view(Role::Screen, ("b", to), pen, page, wide, 9_900, 10_000), None);
        for r in [Role::Mutual, Role::Screen, Role::Pen] {
            assert_eq!(Role::asked(Role::asked(r.mode()).mode()), r);
        }
    }

    #[test]
    fn a_copy_takes_the_words_it_covers() {
        use crate::search::{HitKind, SearchText};
        let t = |kind, text: &str, strokes: &[&str], y: f32| SearchText { kind, text: text.into(), alts: vec![], strokes: strokes.iter().map(|s| s.to_string()).collect(), x0: 10.0, y0: y, x1: 100.0, y1: y + 20.0 };
        let page = [t(HitKind::Ink, "zweite Zeile", &["c", "d", "e"], 60.0), t(HitKind::Heading, "Analysis", &["a", "b"], 20.0), t(HitKind::Ink, "Analysis", &["a", "b"], 20.0), t(HitKind::Text, "getippt", &[], 300.0)];
        let set = |s: &[&str]| s.iter().map(|x| x.to_string()).collect();
        assert_eq!(copied_text(&page, &set(&["a", "b", "c", "d", "e"]), None), "Analysis\nzweite Zeile");
        assert_eq!(copied_text(&page, &set(&["c"]), None), "", "a word out of a line isn't the line");
        assert_eq!(copied_text(&page, &set(&[]), Some([0.0, 0.0, 200.0, 400.0])), "Analysis\nzweite Zeile\ngetippt");
        assert_eq!(copied_text(&page, &set(&[]), Some([0.0, 250.0, 200.0, 400.0])), "getippt");
    }

    #[test]
    fn a_copy_reads_back() {
        let c = Copied { png: vec![1, 2, 3], text: "Analysis".into(), ink: vec![ClipStroke { width: 2.0, thinning: 0.5, color: 0xFF00_0000, kind: 0, samples: vec![0; 32] }], w: 120.0, h: 40.0 };
        let back: Copied = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        assert_eq!(Copied::from_wire(&c.wire()).unwrap(), c);
        assert!(!c.is_empty() && Copied::default().is_empty());
        assert!(c.size() >= 3 + 8 + 32);
    }
}
