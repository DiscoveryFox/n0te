//! pkg G: own devices working together, for the Android app (core `together`): the device
//! page's lines, the topics of "Was überall gleich ist", Weitermachen's offer, the guard of two
//! views following each other.

use std::collections::HashMap;
use std::sync::Mutex;

use n0te_core::together::{self as tg, Apply, Continue, Mine, Now, Place, Topic};

use crate::{SheetHandle, lock};

/// Another own device's last news (core `together::Now` JSON).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiNow {
    pub device: String,
    pub data: String,
}

/// How many changed pages an own device hasn't got yet.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiWaiting {
    pub device: String,
    pub count: u32,
}

/// A row of "Was überall gleich ist".
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiTopic {
    pub id: String,
    pub name: String,
    pub note: String,
    /// A Glyph name in lower case.
    pub icon: String,
    /// The same everywhere out of the box.
    pub same: bool,
}

/// Where a device is: a notebook's page (1 …; 0: none) as it is seen (x0, y0, x1, y1 in sheet
/// points) at `zoom`, last used there at `at` (unix ms).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPlace {
    pub notebook: String,
    pub title: String,
    pub sheet: String,
    pub page: u32,
    pub viewport: Vec<f32>,
    pub zoom: f32,
    pub at: u64,
}

/// What to do after a hand-over of the settings, and the choices as they stand (core
/// `together::Apply`): values chosen elsewhere, designs to write or delete (an empty file),
/// topic id → the same everywhere, setting → "Gilt für: Alle Geräte" where it differs.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiApply {
    pub values: HashMap<String, String>,
    pub designs: HashMap<String, String>,
    pub topics: HashMap<String, bool>,
    pub keys: HashMap<String, bool>,
    pub continue_offer: bool,
    pub clip_everywhere: bool,
}

/// A device's tile: its kind ("tablet", "laptop", "pc", "ipad", "phone") and the two lines
/// under its name.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDeviceTile {
    pub kind: String,
    pub line1: String,
    pub line2: String,
    /// Where it is (None: the library, or not known).
    pub notebook: Option<String>,
    pub title: String,
    pub sheet: String,
    pub page: u32,
    pub viewport: Vec<f32>,
    pub zoom: f32,
}

/// What Weitermachen offers: another device's place.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiOffer {
    pub device: String,
    pub kind: String,
    pub notebook: String,
    pub title: String,
    pub sheet: String,
    pub page: u32,
    /// x0, y0, x1, y1 in sheet points (all 0: not known).
    pub viewport: Vec<f32>,
    pub zoom: f32,
}

fn offer(o: tg::Offer) -> FfiOffer {
    FfiOffer { device: o.device, kind: o.kind, notebook: o.place.notebook, title: o.place.title, sheet: o.place.sheet, page: o.place.page, viewport: o.place.viewport.to_vec(), zoom: o.place.zoom }
}

fn others(list: &[FfiNow]) -> Vec<(String, Now)> {
    list.iter().filter_map(|n| Now::parse(n.data.as_bytes()).map(|x| (n.device.clone(), x))).collect()
}

fn place(p: Option<FfiPlace>) -> Option<Place> {
    p.map(|p| Place { viewport: rect(&p.viewport), notebook: p.notebook, title: p.title, sheet: p.sheet, page: p.page, zoom: p.zoom, at: p.at })
}

/// This tablet's news for the own devices (core `together::Now` JSON): where it is, where it was
/// last, its battery in percent, when it last moved (unix ms), whether n0te was left.
#[allow(clippy::too_many_arguments)]
#[uniffi::export]
pub fn together_now(kind: String, here: Option<FfiPlace>, last: Option<FfiPlace>, battery: Option<u8>, charging: bool, moved: u64, closed: bool) -> String {
    let now = Now { kind, place: place(here), last: place(last), battery, charging, at: 0, moved, closed };
    String::from_utf8_lossy(&now.json()).into_owned()
}

/// This app's settings as `settings_put` takes them. `designs`: its own designs (id → file);
/// None: they can't be read just now. `start`: the first since the app started.
#[uniffi::export]
pub fn together_mine(values: HashMap<String, String>, designs: Option<HashMap<String, String>>, start: bool) -> String {
    let m = Mine { values: values.into_iter().collect(), designs: designs.map(|d| d.into_iter().collect()), start };
    String::from_utf8_lossy(&m.json()).into_owned()
}

/// What `settings_put` and its friends answered; None: not readable.
#[uniffi::export]
pub fn together_apply(json: String) -> Option<FfiApply> {
    let a = Apply::parse(json.as_bytes())?;
    Some(FfiApply {
        values: a.values.into_iter().collect(),
        designs: a.designs.into_iter().collect(),
        topics: a.topics.into_iter().collect(),
        keys: a.keys.into_iter().collect(),
        continue_offer: a.continue_offer,
        clip_everywhere: a.clip_everywhere,
    })
}

/// A design another device handed over, written to `dir` under its own id (an empty file:
/// deleted). False: not a design n0te can read (nothing is written).
#[uniffi::export]
pub fn together_design(dir: String, id: String, file: String) -> bool {
    let dir = std::path::Path::new(&dir);
    if !tg::design_id(&id) {
        return false;
    }
    if file.is_empty() {
        return n0te_core::design::remove(dir, &id).is_ok();
    }
    if file.len() > n0te_core::design::MAX_BYTES || n0te_core::design::parse(&file).is_err() || std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    n0te_core::store::write_atomic(&dir.join(format!("{id}.json")), file.as_bytes()).is_ok()
}

/// The own designs in `dir` (id → file); None: they can't be read just now.
#[uniffi::export]
pub fn together_designs(dir: String) -> Option<HashMap<String, String>> {
    tg::designs_in(std::path::Path::new(&dir)).map(|d| d.into_iter().collect())
}

/// The five rows of "Was überall gleich ist" (Geraete6).
#[uniffi::export]
pub fn together_topics(en: bool) -> Vec<FfiTopic> {
    Topic::SHOWN.iter().map(|t| FfiTopic { id: t.id().into(), name: t.name(en).into(), note: t.note(en).into(), icon: t.icon().into(), same: t.same_by_default() }).collect()
}

/// The topic a setting belongs to ("design", "bars", "pen", "pages", "browser", "together"),
/// None: it stays on this device.
#[uniffi::export]
pub fn together_topic_of(key: String) -> Option<String> {
    tg::topic_of(&key).map(|t| t.id().to_string())
}

/// A device's tile: what it is and its two lines ("Analysis, Seite 4" / "Gerade abgeglichen",
/// "Seit gestern aus" / "12 Änderungen warten"). `now_json` its last news ("" none),
/// `last_seen` unix seconds, `now_ms` and `offset_min` (time zone) for "Seit 14:02 aus".
#[uniffi::export]
pub fn together_tile(name: String, online: bool, last_seen: u64, now_json: String, waiting: u32, now_ms: u64, offset_min: i32, en: bool) -> FfiDeviceTile {
    let told = Now::parse(now_json.as_bytes());
    let line = tg::now_line(told.as_ref(), en);
    let now = told.unwrap_or_default();
    let kind = tg::kind_of(&now.kind, &name).to_string();
    let line1 = if online { line } else { tg::away_line(last_seen * 1000, now_ms, offset_min, en) };
    let p = now.place.clone().filter(|_| online);
    FfiDeviceTile {
        kind,
        line1,
        line2: tg::sync_line(online, waiting, en),
        notebook: p.as_ref().map(|p| p.notebook.clone()),
        title: p.as_ref().map(|p| p.title.clone()).unwrap_or_default(),
        sheet: p.as_ref().map(|p| p.sheet.clone()).unwrap_or_default(),
        page: p.as_ref().map_or(0, |p| p.page),
        viewport: p.as_ref().map_or([0.0; 4], |p| p.viewport).to_vec(),
        zoom: p.as_ref().map_or(0.0, |p| p.zoom),
    }
}

/// A device's picture in dots: 13 rows of 21 cells (`#` lit, `o` the middle, `.` faint).
#[uniffi::export]
pub fn together_device_art(kind: String) -> Vec<String> {
    tg::device_art(&kind).iter().map(|r| r.to_string()).collect()
}

/// "Akku 82 %", "Akku 82 % · lädt".
#[uniffi::export]
pub fn together_battery_line(percent: u8, charging: bool, en: bool) -> String {
    tg::battery_line(percent, charging, en)
}

/// "Gilt auf 4 Geräten".
#[uniffi::export]
pub fn together_applies_line(devices: u32, en: bool) -> String {
    tg::applies_line(devices as usize, en)
}

fn rect(v: &[f32]) -> [f32; 4] {
    [0, 1, 2, 3].map(|i| v.get(i).copied().unwrap_or(0.0))
}

/// What a view is in a pair: 0 both follow each other, 1 this one shows the page big (the other
/// is its pen), 2 this one is the writing surface.
fn role(r: u8) -> tg::Role {
    match r {
        1 => tg::Role::Screen,
        2 => tg::Role::Pen,
        _ => tg::Role::Mutual,
    }
}

/// The role this tablet takes when another device asked for `mode` (`Together`'s mode).
#[uniffi::export]
pub fn together_role(mode: u8) -> u8 {
    match tg::Role::asked(mode) {
        tg::Role::Mutual => 0,
        tg::Role::Screen => 1,
        tg::Role::Pen => 2,
    }
}

/// The mode the other device is asked for when this tablet takes `role_`.
#[uniffi::export]
pub fn together_mode(role_: u8) -> u8 {
    role(role_).mode()
}

/// Where this view of a pair goes when the other one tells where it is (sheet points; `w` × `h`
/// that page, `aspect` this view's width ÷ height); None: it stays (core `together::pair_view`).
#[allow(clippy::too_many_arguments)]
#[uniffi::export]
pub fn together_pair_view(role_: u8, my_sheet: String, mine: Vec<f32>, their_sheet: String, theirs: Vec<f32>, w: f32, h: f32, aspect: f32, moved_by_hand_ms: u64, now_ms: u64) -> Option<Vec<f32>> {
    tg::pair_view(role(role_), (&my_sheet, rect(&mine)), (&their_sheet, rect(&theirs)), (w, h), aspect, moved_by_hand_ms, now_ms).map(|r| r.to_vec())
}

/// The pen writes at `y`: where the big screen goes to show it (core `together::pair_ink`).
#[uniffi::export]
pub fn together_pair_ink(mine: Option<Vec<f32>>, y: f32, w: f32, h: f32, aspect: f32) -> Option<Vec<f32>> {
    tg::pair_ink(mine.map(|m| rect(&m)), y, (w, h), aspect).map(|r| r.to_vec())
}

/// The keys a tablet hands over beside the settings index's rows, as its store names them.
#[uniffi::export]
pub fn together_more_keys() -> Vec<String> {
    [tg::BAR_KEY, tg::BARS_KEY, tg::BARS_SCOPE].into_iter().chain(tg::more_keys()).map(String::from).collect()
}

#[uniffi::export]
impl SheetHandle {
    /// The words of a copy from this page: the texts read or typed there that the strokes `ids`
    /// make or, for a cut-out, that lie in `region` (x0, y0, x1, y1); "" when nothing was read.
    pub fn copied_text(&self, ids: Vec<String>, region: Option<Vec<f32>>, page_width: f32) -> String {
        tg::copied_text(&lock(&self.sheet).search_texts(page_width), &ids.into_iter().collect(), region.map(|r| rect(&r)))
    }
}

/// Weitermachen on this tablet (core `together::Continue`): the app tells when it comes to the
/// front, when another device tells where it is, when it moves itself; the chip shows `offer`.
#[derive(uniffi::Object)]
pub struct ContinueOffer {
    c: Mutex<Continue>,
}

impl Default for ContinueOffer {
    fn default() -> Self {
        ContinueOffer { c: Mutex::new(Continue::default()) }
    }
}

#[uniffi::export]
impl ContinueOffer {
    #[uniffi::constructor]
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self::default())
    }
    /// The app came to the front. `mine`: this tablet's place, `my_moved` when it last moved (unix ms).
    pub fn front(&self, mine: Option<FfiPlace>, my_moved: u64, others_now: Vec<FfiNow>, now_ms: u64) -> Option<FfiOffer> {
        let mut c = lock(&self.c);
        c.front(place(mine).as_ref(), my_moved, &others(&others_now), now_ms);
        c.offer.clone().map(offer)
    }
    /// Another device told where it is; `idle_since`: this tablet's last touch (unix ms).
    pub fn heard(&self, mine: Option<FfiPlace>, my_moved: u64, others_now: Vec<FfiNow>, now_ms: u64, idle_since: u64) -> Option<FfiOffer> {
        let mut c = lock(&self.c);
        c.heard(place(mine).as_ref(), my_moved, &others(&others_now), now_ms, idle_since);
        c.offer.clone().map(offer)
    }
    /// This tablet moved (opened something, turned a page): the offer goes.
    pub fn moved(&self) {
        lock(&self.c).moved();
    }
    /// "✕": not again for this place.
    pub fn dismiss(&self) {
        lock(&self.c).dismiss();
    }
    /// "Öffnen": the place to open.
    pub fn take(&self) -> Option<FfiOffer> {
        lock(&self.c).take().map(offer)
    }
    pub fn offer(&self) -> Option<FfiOffer> {
        lock(&self.c).offer.clone().map(offer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_reads_as_drawn_and_the_offer_comes_through() {
        let now = r#"{"kind":"laptop","place":{"notebook":"nb","title":"Analysis","sheet":"s","page":4,"at":5}}"#;
        let t = together_tile("Laptop".into(), true, 0, now.into(), 0, 10, 0, false);
        assert_eq!((t.kind.as_str(), t.line1.as_str(), t.line2.as_str(), t.page), ("laptop", "Analysis, Seite 4", "Gerade abgeglichen", 4));
        let t = together_tile("iPad".into(), false, 1, String::new(), 12, 86_400_000 * 2, 0, false);
        assert_eq!((t.kind.as_str(), t.line2.as_str()), ("ipad", "12 Änderungen warten"));
        assert!(t.line1.starts_with("Seit "));
        let c = ContinueOffer::default();
        let o = c.front(None, 0, vec![FfiNow { device: "d".into(), data: now.into() }], 10).expect("an offer");
        assert_eq!((o.notebook.as_str(), o.page), ("nb", 4));
        assert_eq!(together_topics(false).len(), 5);
        assert_eq!(together_topic_of("paper".into()).as_deref(), Some("pages"));
        let mine = FfiPlace { notebook: "nb".into(), title: "Analysis".into(), sheet: "s".into(), page: 4, viewport: vec![0.0, 0.0, 595.0, 842.0], zoom: 1.0, at: 5 };
        let json = together_now("tablet".into(), Some(mine), None, Some(82), false, 5, false);
        assert_eq!(together_tile("Tablet".into(), true, 0, json, 0, 10, 0, false).line1, "Analysis, Seite 4");
    }

    #[test]
    fn designs_come_and_go_by_their_id_only() {
        let d = std::env::temp_dir().join(format!("n0te-ffi-together-{}", n0te_core::ids::new_id(5))).to_string_lossy().into_owned();
        assert_eq!(together_designs(d.clone()), Some(HashMap::new()), "no folder yet: no design");
        assert!(!together_design(d.clone(), "../oops".into(), "{}".into()));
        assert!(!together_design(d.clone(), "mine".into(), "not a design".into()));
        assert_eq!(together_apply("{}".into()).map(|a| (a.continue_offer, a.clip_everywhere)), Some((true, true)));
        assert!(together_apply("nonsense".into()).is_none());
    }
}
