//! Geräte arbeiten zusammen on n0te Laptop, n0te Tablet and the iPad (pkg G; boards
//! r6/Geraete6 and r6/Zusammen6), through n0te-sync (core `together`):
//!
//! - this app's news to the person's other devices (where it is, its battery) and theirs here,
//!   for the device page ("Analysis, Seite 4", "Seit gestern aus · 12 Änderungen warten");
//! - **Was überall gleich ist**: the settings of the shared topics handed to n0te-sync whenever
//!   they changed (from anywhere: a menu, the bar editor, the settings), what was chosen on
//!   another device applied here, "Gilt auf 4 Geräten · Rückgängig";
//! - **Weitermachen**: coming to the front offers the place another device was at last
//!   ("Seite 4 · Öffnen"), opened at that page and zoom;
//! - **Kopieren hier, einfügen dort**: what is copied here goes to the other devices (picture,
//!   ink), what was copied there lands in n0te's paste here (n0te-sync puts it on the system
//!   clipboard);
//! - **Ein Heft, zwei Fenster** and **Tablet als Stift**: two views following each other.
//!
//! Only ever with the person's own paired devices.

use std::collections::HashMap;
use std::time::Instant;

use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length, Padding, Task};
use n0te_core::together::{self as tg, Apply, Continue, Mine, Now, Place, Topic};

use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::theme::{self, p};
use crate::ui::{self, Glyph, Kind as BtnKind};

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Two views of a notebook working together with an own device.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub device: String,
    pub name: String,
    pub notebook: String,
    pub role: Role,
}

pub use n0te_core::together::Role;

/// pkg G's state in the app.
#[derive(Default)]
pub struct Together {
    /// The other own devices' last news.
    pub nows: HashMap<String, Now>,
    /// When each own device was last there (unix s) and how many changed pages wait for it.
    pub last_seen: HashMap<String, u64>,
    pub pending: HashMap<String, u32>,
    /// What is the same everywhere: topics, single settings, the two switches.
    pub state: Apply,
    /// n0te-sync said so (or doesn't know topics yet): until then the browser's lists wait.
    pub known: bool,
    /// n0te-sync took this app's settings once since it started (core `Mine::start`).
    greeted: bool,
    /// Where this app is (its main pane) and when it last moved there (unix ms).
    pub mine: Option<Place>,
    pub moved: u64,
    /// The news last sent, and when.
    sent: Option<(Vec<u8>, Instant)>,
    /// Weitermachen.
    pub offer: Continue,
    /// The place it was at last (kept in the library: what the others offer to go on with).
    pub last: Option<Place>,
    /// This app's last input: the page moved by hand, something written (unix ms).
    pub input: u64,
    /// "Gilt auf 4 Geräten" after a change of something shared, what "Rückgängig" sets back
    /// (key, old value), since when.
    pub note: Option<(String, Option<(String, String)>, Instant)>,
    /// Two views together with an own device.
    pub pair: Option<Pair>,
    /// Since when that device is gone.
    lost: Option<Instant>,
    /// When this view was last moved by hand (unix ms): it leads then.
    pub by_hand: u64,
    /// A place to show once its notebook is laid out (sheet, viewport), with its notebook.
    pub show: Option<(String, String, [f32; 4], Instant)>,
    /// The settings as last handed to n0te-sync, and when; one on its way.
    put: Option<(Vec<u8>, Instant)>,
    putting: bool,
    polled: Option<Instant>,
    /// The device page: renaming an own device (its id, the name typed).
    pub renaming: Option<(String, String)>,
    /// This device's battery (percent, charging), read now and then.
    pub battery: Option<(u8, bool)>,
    battery_at: Option<Instant>,
    /// The own designs as read last, with what their files looked like then.
    designs: Option<(Vec<(String, u64, std::time::SystemTime)>, std::collections::BTreeMap<String, String>)>,
    /// Ink copied on another device, with its picture as it went onto the system clipboard:
    /// Ctrl+V of that picture sets the ink in.
    pub came: Option<Vec<u8>>,
    /// The words in the cut-out being made here.
    pub snip_text: String,
    /// The big page or the writing surface: whether the outline was open before.
    outline_was: bool,
}

/// What a poll of n0te-sync brought.
#[derive(Debug, Clone, Default)]
pub struct Polled {
    nows: HashMap<String, Now>,
    /// None: not asked (only the device page shows it).
    pending: Option<HashMap<String, u32>>,
    last_seen: HashMap<String, u64>,
    state: Option<Apply>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The window came to the front.
    Front,
    Polled(Box<Polled>),
    /// The answer to a hand-over of the settings (core `together::Apply` JSON).
    Put(Result<String, String>),
    /// The topics' state after a change here.
    State(Result<String, String>),
    /// Weitermachen: open the offer / put it away.
    Continue,
    Dismiss,
    /// "Überall gleich" / "Je Gerät" for a topic.
    Topic(&'static str, bool),
    /// "Gilt für" of one setting: all devices or this one.
    Key(&'static str, bool),
    /// A switch of "Zusammenarbeit".
    Switch(&'static str, bool),
    /// "Rückgängig" in "Gilt auf 4 Geräten".
    Undo,
    NoteGone,
    Knock(String),
    /// Renaming an own device on the device page: start (its id) / stop.
    Rename(Option<String>),
    RenameText(String),
    RenameSave,
    /// "Dort öffnen": this place on that device.
    OpenThere(String),
    /// Another device's place, opened here (the device page's "Hier weitermachen").
    OpenHere(Place),
    /// Two views together with an own device in the notebook on screen (start here).
    Pair(String, Role),
    Unpair,
    /// The place asked for, once its notebook is laid out (tried again a few times).
    Show(u8),
    /// A request's answer (what to say when it failed).
    Done(Result<String, String>),
}

fn sm(m: Msg) -> Message {
    Message::Together(m)
}

/// This app among the person's apps (the settings' hand-overs are kept per app).
pub fn app_id() -> &'static str {
    if crate::ios::supported() {
        "ipad"
    } else if crate::mode() == crate::Mode::Tablet {
        "tablet"
    } else {
        "laptop"
    }
}

/// What this device is, for the others' device pages.
pub fn kind_here(battery: bool) -> &'static str {
    if crate::ios::supported() {
        "ipad"
    } else if crate::mode() == crate::Mode::Tablet {
        "tablet"
    } else if battery {
        "laptop"
    } else {
        "pc"
    }
}

fn en() -> bool {
    crate::settings_map::en()
}

/// Where this app is: its main pane's notebook, page and view.
fn here(app: &App) -> Option<Place> {
    let Screen::Notebook(s) = &app.screen else { return None };
    let o = s.pane(s.main)?;
    let (sheet, viewport) = crate::app::view_of(o)?;
    Some(Place { notebook: o.id.clone(), title: o.nb.title(), sheet, page: o.pages.current_number(&o.camera), viewport, zoom: o.camera.zoom, at: 0 })
}

fn send(app: &App, args: &[&str]) {
    if let Some(s) = &app.sync {
        s.send(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    }
}

/// A request to n0te-sync off the window's thread (none without a session with it: a window
/// that isn't the person's n0te, as a test's, never reaches their devices).
fn ask(app: &App, args: Vec<String>, then: impl Fn(Result<String, String>) -> Msg + Send + 'static) -> Task<Message> {
    if app.sync.is_none() {
        return Task::none();
    }
    Task::perform(
        crate::dialogs::off_thread(move || {
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            crate::live::request(&a)
        }),
        move |r| sm(then(r)),
    )
}

/// The other devices' news as core wants it.
fn others(app: &App) -> Vec<(String, Now)> {
    app.together.nows.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Every second (the app's tick).
pub fn tick(app: &mut App) -> Task<Message> {
    if app.sync.is_none() || !app.persist_settings {
        return Task::none();
    }
    let now = now_ms();
    // Where this app is: moved to another notebook or page?
    let place = here(app);
    let moved = match (&app.together.mine, &place) {
        (Some(a), Some(b)) => !a.same_spot(b),
        (None, None) => false,
        _ => true,
    };
    if moved {
        app.together.moved = now;
        app.together.offer.moved();
    }
    // Used here last: the last move, or since then something written or scrolled (to 10 s, so
    // that writing doesn't send news every second).
    let used = app.together.moved.max(app.together.input / 10_000 * 10_000);
    app.together.mine = place.map(|p| Place { at: used, ..p });
    if app.together.mine.is_some() {
        app.together.last = app.together.mine.clone();
    }
    // The battery, now and then.
    if app.together.battery_at.is_none_or(|t| t.elapsed().as_secs() >= 60) {
        app.together.battery_at = Some(Instant::now());
        app.together.battery = n0te_platform::battery();
    }
    // The news: at once after a move, a view moved within the page every few seconds.
    let news = Now {
        kind: kind_here(app.together.battery.is_some()).into(),
        place: app.together.mine.clone(),
        last: app.together.last.clone(),
        battery: app.together.battery.map(|b| b.0),
        charging: app.together.battery.is_some_and(|b| b.1),
        at: 0,
        moved: app.together.moved,
        closed: false,
    };
    let json = news.json();
    let due = match &app.together.sent {
        None => true,
        Some((last, at)) => *last != json && (moved || at.elapsed().as_secs() >= 3),
    };
    if due {
        send(app, &["now", &String::from_utf8_lossy(&json)]);
        app.together.sent = Some((json, Instant::now()));
    }
    if app.together.note.as_ref().is_some_and(|n| n.2.elapsed().as_secs() >= 8) {
        app.together.note = None;
    }
    let mut tasks = Vec::new();
    // Two views together: the other device gone for good ends it (a short break doesn't).
    if let Some(p) = &app.together.pair {
        if app.devices.iter().any(|d| d.id == p.device && d.online) {
            app.together.lost = None;
        } else if app.together.lost.get_or_insert_with(Instant::now).elapsed().as_secs() >= 30 {
            let name = p.name.clone();
            app.together.lost = None;
            tasks.push(end_pair(app, false));
            app.say(trf("{} ist weg", &[&name]));
        }
    }
    // The others' news, what waits for them, what is the same everywhere.
    let every = if app.show_settings { 3 } else { 10 };
    if app.together.polled.is_none_or(|t| t.elapsed().as_secs() >= every) {
        app.together.polled = Some(Instant::now());
        let page = app.show_settings;
        tasks.push(Task::perform(crate::dialogs::off_thread(move || poll(page)), |p| sm(Msg::Polled(Box::new(p)))));
    }
    // The settings, when they changed here (or a while passed).
    if !app.together.putting {
        let mut now = mine(app);
        let mine = serde_json::to_vec(&now).unwrap_or_default();
        let due = app.together.put.as_ref().is_none_or(|(last, at)| *last != mine || at.elapsed().as_secs() >= 120);
        if due {
            app.together.putting = true;
            app.together.put = Some((mine, Instant::now()));
            now.start = !app.together.greeted;
            let mine = now.json();
            tasks.push(ask(app, vec!["settings-put".into(), app_id().into(), String::from_utf8_lossy(&mine).into_owned()], Msg::Put));
        }
    }
    Task::batch(tasks)
}

/// This app closes: the others hear that nothing is open here any more, and where it was.
pub fn closing(app: &App) {
    if app.sync.is_some() && app.persist_settings {
        let news = Now {
            kind: kind_here(app.together.battery.is_some()).into(),
            last: app.together.last.clone(),
            battery: app.together.battery.map(|b| b.0),
            charging: app.together.battery.is_some_and(|b| b.1),
            moved: app.together.moved,
            closed: true,
            ..Now::default()
        };
        send(app, &["now", &String::from_utf8_lossy(&news.json())]);
    }
}

/// The place asked for shown, once its notebook is laid out.
fn show_now(app: &mut App) -> bool {
    let Some((nb, sheet, r, at)) = app.together.show.clone() else { return true };
    let shown = app.pane_showing(&nb).and_then(|key| app.in_pane(key, |a| a.pane().is_some_and(|o| o.camera.viewport.width > 0.0) && (r[2] - r[0] <= 1.0 || a.look_at(&sheet, r))));
    if shown == Some(true) || at.elapsed().as_secs() > 10 {
        app.together.show = None;
        return true;
    }
    false
}

/// The rows of the device page's news, asked for off the window's thread (`page`: it is open).
fn poll(page: bool) -> Polled {
    let parse = |cmd: &str| crate::live::request(&[cmd]).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    let mut out = Polled::default();
    if let Some(serde_json::Value::Object(m)) = parse("nows-json") {
        out.nows = m.into_iter().filter_map(|(k, v)| Now::parse(v.to_string().as_bytes()).map(|n| (k, n))).collect();
    }
    if page && let Some(serde_json::Value::Object(m)) = parse("pending-json") {
        out.pending = Some(m.into_iter().map(|(k, v)| (k, v.as_u64().unwrap_or(0) as u32)).collect());
    }
    if let Some(serde_json::Value::Array(a)) = parse("devices-json") {
        out.last_seen = a.iter().filter_map(|d| Some((d["id"].as_str()?.to_string(), d["last_seen"].as_u64().unwrap_or(0)))).collect();
    }
    out.state = crate::live::request(&["settings-json"]).ok().and_then(|s| serde_json::from_str(&s).ok());
    out
}

/// The settings file's own keys handed over beside the index's rows (the same as the tablet's):
/// the bar editor's bars and its "Gilt für", core `together::more_keys`.
fn file_keys() -> impl Iterator<Item = &'static str> {
    [tg::BARS_KEY, tg::BARS_SCOPE].into_iter().chain(tg::more_keys())
}

/// The settings of the shared topics as this app has them (core `together::Mine`).
pub fn mine(app: &mut App) -> Mine {
    let mut values = std::collections::BTreeMap::new();
    for e in n0te_core::settings_index::ENTRIES {
        if tg::topic_of(e.key).is_some()
            && crate::settings_map::has(app, e)
            && let Some(v) = crate::settings_map::get(app, e.key)
        {
            values.insert(e.key.to_string(), v);
        }
    }
    values.insert(tg::THEME_KEY.into(), app.settings.theme.clone());
    let text = app.settings.text();
    let lines: HashMap<&str, &str> = text.lines().filter_map(|l| l.split_once('=')).collect();
    for k in file_keys() {
        if let Some(v) = lines.get(k) {
            values.insert(k.into(), v.to_string());
        }
    }
    values.insert(tg::BARS_KEY.into(), app.settings.bars.shared());
    values.insert("new_size".into(), format!("{}x{}", app.settings.new_w, app.settings.new_h));
    // The folders' designs as core writes them (the settings file escapes its line breaks).
    values.insert("folder_rules".into(), app.settings.folder_rules.clone());
    // A tile order never changed has no line: the standard one.
    values.entry("hold_tiles".into()).or_default();
    Mine { values, designs: own_designs(app), start: false }
}

/// The person's own designs here (id → file; read again only when a file changed). None: they
/// can't be read just now.
fn own_designs(app: &mut App) -> Option<std::collections::BTreeMap<String, String>> {
    let seen: Vec<_> = tg::design_files(&app.designs_dir)?.into_iter().map(|(id, _, len, at)| (id, len, at)).collect();
    if let Some((before, had)) = &app.together.designs
        && *before == seen
    {
        return Some(had.clone());
    }
    let out = tg::designs_in(&app.designs_dir)?;
    app.together.designs = Some((seen, out.clone()));
    Some(out)
}

/// What another device chose, applied here as if picked here (everything that follows a
/// change follows).
fn apply(app: &mut App, a: &Apply) -> Task<Message> {
    let mut tasks = Vec::new();
    let mut theme_changed = false;
    // The ones the settings file keeps under the same names: read in as from the file.
    let mut lines = String::new();
    for (k, v) in &a.values {
        if k == "folder_rules" {
            app.settings.folder_rules = v.clone();
            if app.persist_settings {
                app.settings.save();
            }
            continue;
        }
        if v.contains(['\n', '\r']) {
            continue;
        }
        if k == tg::THEME_KEY {
            theme_changed |= app.settings.theme != *v;
            app.settings.theme = v.clone();
        } else if k == "new_size" {
            if let Some((w, h)) = v.split_once('x') {
                lines += &format!("new_w={w}\nnew_h={h}\n");
            }
        } else if k == tg::BARS_KEY {
            // (The bar in use stays; an open editor goes on with the new ones.)
            if let Some(b) = app.settings.bars.taken(v) {
                lines += &format!("{k}={}\n", b.json());
                app.bar_edit.reloaded();
                app.bar.fold = None;
            }
        } else if file_keys().any(|f| f == k) {
            lines += &format!("{k}={v}\n");
        }
    }
    let bars = lines.contains(&format!("{}=", tg::BARS_KEY));
    if !lines.is_empty() {
        app.settings = crate::settings::Settings::parse(&(app.settings.text() + &lines));
        if app.persist_settings {
            app.settings.save();
        }
        if a.values.contains_key("web_block_off") {
            let ads = app.settings.web_block_ads;
            tasks.push(app.handle(Message::SettingsUi(crate::settings_ui::Msg::WebBlockAds(ads))));
        }
    }
    // A tool that is in no bar any more isn't the one in use either.
    if bars && !app.bar_edit.open {
        tasks.push(crate::bar::settle_tool(app));
    }
    for (k, v) in &a.values {
        if let Some(e) = n0te_core::settings_index::entry(k)
            && k != tg::THEME_KEY
            && !file_keys().any(|f| f == k)
            // (Shown elsewhere: this platform doesn't have it.)
            && crate::settings_map::has(app, e)
        {
            tasks.push(crate::settings_map::apply(app, e.key, v));
        }
    }
    if !a.designs.is_empty() {
        for (id, file) in &a.designs {
            if !tg::design_id(id) {
                continue;
            }
            if file.is_empty() {
                let _ = n0te_core::design::remove(&app.designs_dir, id);
            } else if file.len() <= n0te_core::design::MAX_BYTES && n0te_core::design::parse(file).is_ok() {
                let _ = std::fs::create_dir_all(&app.designs_dir);
                let _ = n0te_core::store::write_atomic(&app.designs_dir.join(format!("{id}.json")), file.as_bytes());
            }
        }
        theme::load_imported(&app.designs_dir);
        theme_changed = true;
    }
    if theme_changed {
        if app.persist_settings {
            app.settings.save();
        }
        theme::set_theme(&app.settings.theme);
        app.reopen();
    }
    Task::batch(tasks)
}

/// How many devices a shared setting is on (this one and the paired ones).
fn devices_count(app: &App) -> usize {
    app.devices.len() + 1
}

/// A setting changed here in the settings (key, old value): "Gilt auf 4 Geräten · Rückgängig"
/// when it is the same everywhere and there are other devices.
pub fn changed(app: &mut App, key: &str, old: &str) {
    if app.devices.is_empty() || !key_same(app, key) {
        return;
    }
    let line = tg::applies_line(devices_count(app), en());
    app.together.note = Some((line, Some((key.to_string(), old.to_string())), Instant::now()));
}

/// Whether setting `key` is the same on every device ("Gilt für: Alle Geräte").
pub fn key_same(app: &App, key: &str) -> bool {
    let Some(t) = tg::topic_of(key) else { return false };
    if let Some(v) = app.together.state.keys.get(key) {
        return *v;
    }
    app.together.state.topics.get(t.id()).copied().unwrap_or(t.same_by_default())
}

/// Whether a topic is the same everywhere.
pub fn topic_same(app: &App, t: Topic) -> bool {
    app.together.state.topics.get(t.id()).copied().unwrap_or(t.same_by_default())
}

pub fn update(app: &mut App, m: Msg) -> Task<Message> {
    match m {
        Msg::Front => {
            let used = app.together.moved.max(app.together.input);
            app.together.offer.front(app.together.mine.as_ref(), used, &others(app), now_ms());
        }
        Msg::Polled(p) => {
            let p = *p;
            if !p.nows.is_empty() || app.together.nows.len() <= p.nows.len() {
                app.together.nows = p.nows;
            }
            if let Some(n) = p.pending {
                app.together.pending = n;
            }
            app.together.last_seen = p.last_seen;
            if let Some(s) = p.state {
                app.together.state = s;
            }
        }
        Msg::Put(r) => {
            app.together.putting = false;
            if !app.together.known {
                app.together.known = true;
                app.browse.dirty = true;
            }
            match r.ok().and_then(|s| serde_json::from_str::<Apply>(&s).ok()) {
                Some(mut a) => {
                    app.together.greeted = true;
                    // Changed here meanwhile: the person's newer choice stays (it goes over next).
                    if let Some(handed) = app.together.put.as_ref().and_then(|(m, _)| serde_json::from_slice::<Mine>(m).ok()) {
                        let have = mine(app).values;
                        a.values.retain(|k, _| have.get(k) == handed.values.get(k));
                    }
                    let handed = !a.values.is_empty() || !a.designs.is_empty();
                    let t = apply(app, &a);
                    app.together.state = Apply { values: Default::default(), designs: Default::default(), ..a };
                    // Applied: handed over again at once, so that what this app made of it counts
                    // as the answer, not as something chosen here.
                    if handed {
                        app.together.put = None;
                    }
                    return t;
                }
                // The service isn't there (or older): asked again in a while.
                None => app.together.put = app.together.put.take().map(|(m, _)| (m, Instant::now())),
            }
        }
        Msg::State(r) => {
            if let Some(a) = r.ok().and_then(|s| serde_json::from_str::<Apply>(&s).ok()) {
                app.together.state = a;
            }
        }
        Msg::Continue => {
            if let Some(o) = app.together.offer.take() {
                return open_place(app, &o.place);
            }
        }
        Msg::Dismiss => app.together.offer.dismiss(),
        Msg::Topic(id, same) => {
            // The bar editor's own switch is this topic.
            if id == Topic::Bars.id() {
                app.settings.bars_scope = if same { "all" } else { "device" }.into();
                if app.persist_settings {
                    app.settings.save();
                }
            }
            if Topic::SHOWN.into_iter().any(|t| t.id() == id && topic_same(app, t) == same) {
                return Task::none();
            }
            app.together.state.topics.insert(id.to_string(), same);
            // The browser's lists (bookmarks, history, quick access) go with the topic.
            if id == Topic::Browser.id() {
                app.browse.dirty = true;
            }
            if !app.devices.is_empty() {
                app.together.note = Some((if same { tg::applies_line(devices_count(app), en()) } else { tr("Ab jetzt hat jedes Gerät seine eigenen").to_string() }, None, Instant::now()));
            }
            // Made the same here: this app's values lead (handed over first).
            app.together.put = None;
            return ask(app, vec!["settings-topic".into(), app_id().into(), id.into(), if same { "1" } else { "0" }.into()], Msg::State);
        }
        Msg::Key(key, all) => {
            if key_same(app, key) == all {
                return Task::none();
            }
            app.together.state.keys.insert(key.to_string(), all);
            return ask(app, vec!["settings-key".into(), app_id().into(), key.into(), if all { "1" } else { "0" }.into()], Msg::State);
        }
        Msg::Switch(key, on) => {
            match key {
                tg::CONTINUE => app.together.state.continue_offer = on,
                _ => app.together.state.clip_everywhere = on,
            }
            if !on && key == tg::CONTINUE {
                app.together.offer.moved();
            }
            return ask(app, vec!["settings-switch".into(), key.into(), if on { "1" } else { "0" }.into()], Msg::State);
        }
        Msg::Undo => {
            if let Some((_, Some((key, old)), _)) = app.together.note.take()
                && let Some(e) = n0te_core::settings_index::entry(&key)
            {
                return crate::settings_map::apply(app, e.key, &old);
            }
        }
        Msg::NoteGone => app.together.note = None,
        Msg::Knock(id) => {
            let name = app.devices.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_default();
            app.say(trf("Bei {} angeklopft", &[&name]));
            return ask(app, vec!["knock".into(), id], Msg::Done);
        }
        Msg::Rename(id) => {
            app.together.renaming = id.map(|id| {
                let name = app.devices.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_default();
                (id, name)
            });
        }
        Msg::RenameText(t) => {
            if let Some(r) = &mut app.together.renaming {
                r.1 = t.chars().filter(|c| !c.is_control()).take(64).collect();
            }
        }
        Msg::RenameSave => {
            let Some((id, name)) = app.together.renaming.take() else { return Task::none() };
            let name = name.trim().to_string();
            if name.is_empty() {
                return Task::none();
            }
            if let Some(d) = app.devices.iter_mut().find(|d| d.id == id) {
                d.name = name.clone();
            }
            return ask(app, vec!["rename-device".into(), id, name], Msg::Done);
        }
        Msg::OpenThere(id) => {
            let name = app.devices.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_default();
            let Some(p) = app.together.mine.clone().or_else(|| here(app)) else {
                app.say(tr("Hier ist gerade kein Notizbuch offen"));
                return Task::none();
            };
            app.say(trf("{} öffnet „{}“", &[&name, &p.title]));
            let v = p.viewport;
            return ask(app, vec!["open-at".into(), id, p.notebook, p.sheet, v[0].to_string(), v[1].to_string(), v[2].to_string(), v[3].to_string(), p.zoom.to_string()], Msg::Done);
        }
        Msg::OpenHere(p) => return open_place(app, &p),
        Msg::Pair(device, role) => return start_pair(app, device, role),
        Msg::Unpair => return end_pair(app, true),
        Msg::Show(tries) => {
            if !show_now(app) && tries > 0 {
                return show_soon(tries - 1);
            }
        }
        Msg::Done(r) => {
            if let Err(e) = r {
                app.say(e);
            }
        }
    }
    Task::none()
}

/// The next try at the place asked for, a moment later.
fn show_soon(tries: u8) -> Task<Message> {
    Task::perform(crate::dialogs::off_thread(|| std::thread::sleep(std::time::Duration::from_millis(60))), move |_| sm(Msg::Show(tries)))
}

/// Opens `p` here: its notebook (in the main pane), at its page, as it was seen there.
pub fn open_place(app: &mut App, p: &Place) -> Task<Message> {
    if !app.entries.iter().any(|e| e.id == p.notebook) && app.lib.load_notebook(&p.notebook).is_err() {
        app.say(tr("Dieses Notizbuch ist noch nicht hier angekommen"));
        return Task::none();
    }
    app.show_settings = false;
    let shown = app.pane_showing(&p.notebook).is_some();
    if !shown {
        let opened = match &app.screen {
            Screen::Notebook(s) if s.panes.len() > 1 => {
                let main = s.main;
                app.replace_pane(main, &p.notebook, None).is_ok()
            }
            _ => app.open(&p.notebook).is_ok(),
        };
        if !opened {
            return Task::none();
        }
        if let Screen::Notebook(s) = &mut app.screen
            && let Some(o) = s.pane_mut(s.main)
            && !p.sheet.is_empty()
        {
            o.start = Some(p.sheet.clone());
        }
    }
    app.together.show = Some((p.notebook.clone(), p.sheet.clone(), p.viewport, Instant::now()));
    app.together.moved = now_ms();
    app.together.offer.moved();
    if show_now(app) { Task::none() } else { show_soon(40) }
}

/// What n0te-sync reports for pkg G.
pub fn on_live(app: &mut App, e: crate::live::LiveEvent) -> Task<Message> {
    use crate::live::LiveEvent as E;
    match e {
        E::Now { device, now } => {
            app.together.nows.insert(device, now);
            if app.together.state.continue_offer && app.together.pair.is_none() && app.live_session.is_none() {
                app.together.offer.heard(app.together.mine.as_ref(), app.together.moved.max(app.together.input), &others(app), now_ms(), app.together.input);
            }
        }
        // Chosen on another device: hand ours over again, what comes back is applied.
        E::Settings => {
            app.together.put = None;
            app.together.polled = None;
        }
        E::Knock { name, .. } => {
            app.say(trf("{} klopft an", &[&name]));
            return iced::window::latest().and_then(|id| iced::window::request_user_attention(id, Some(iced::window::UserAttention::Informational)));
        }
        E::Renamed { name, by, .. } => {
            app.me.device_now = name.clone();
            app.say(trf("{} hat dieses Gerät „{}“ genannt", &[&by, &name]));
        }
        E::OpenAt { device, notebook, sheet, viewport, zoom } => {
            let name = app.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_default();
            let title = app.entries.iter().find(|e| e.id == notebook).map(|e| e.title.clone()).unwrap_or_default();
            app.say(trf("{} hat hier „{}“ geöffnet", &[&name, &title]));
            return open_place(app, &Place { notebook, title, sheet, viewport, zoom, ..Place::default() });
        }
        E::Copied { name, copied, clip } => {
            took(app, &copied);
            app.say(if clip {
                trf("Von {} kopiert · in jedem Programm einfügen", &[&name])
            } else {
                trf("Von {} kopiert · Einfügen setzt es hier ein", &[&name])
            });
        }
        E::Together { device, notebook, mode, on } => {
            let name = app.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_else(|| "Tablet".into());
            if !on {
                if app.together.pair.as_ref().is_some_and(|p| p.device == device) {
                    app.say(trf("{}: wieder getrennt", &[&name]));
                    return end_pair(app, false);
                }
                return Task::none();
            }
            let role = Role::asked(mode);
            if !app.entries.iter().any(|e| e.id == notebook) && app.lib.load_notebook(&notebook).is_err() {
                app.say(tr("Dieses Notizbuch ist noch nicht hier angekommen"));
                return ask(app, vec!["together".into(), device, notebook, "0".into(), "0".into()], Msg::Done);
            }
            app.show_settings = false;
            let opening = if app.pane_showing(&notebook).is_none() { open_place(app, &Place { notebook: notebook.clone(), ..Place::default() }) } else { Task::none() };
            paired(app, Pair { device, name: name.clone(), notebook, role });
            app.say(match role {
                Role::Pen => trf("Schreibfläche für {}: hier schreiben, dort groß", &[&name]),
                Role::Screen => trf("{} ist jetzt dein Stift", &[&name]),
                Role::Mutual => trf("Mit {}: ihr folgt einander", &[&name]),
            });
            return opening;
        }
        _ => {}
    }
    Task::none()
}

/// Something copied on another device: n0te's paste here takes it (the ink as strokes, else the
/// picture).
fn took(app: &mut App, c: &tg::Copied) {
    use n0te_core::ink::{Brush, InkPoint};
    if !c.ink.is_empty() {
        app.tablet.clip = c
            .ink
            .iter()
            .map(|s| {
                let pts: Vec<InkPoint> = s.samples.as_chunks::<16>().0.iter().map(|b| {
                    let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
                    InkPoint { x: f(0), y: f(4), pressure: f(8), t_ms: f(12) as u32 }
                }).collect();
                (Brush { width: s.width, thinning: s.thinning, color: s.color, kind: s.kind }, pts)
            })
            .filter(|(_, p)| !p.is_empty())
            .collect();
        app.tablet.clip_image = None;
        app.together.came = Some(c.png.clone());
    } else if !c.png.is_empty()
        && let Ok(blob) = app.lib.put_blob(&c.png)
    {
        let (w, h) = if c.w > 0.0 && c.h > 0.0 { (c.w, c.h) } else { n0te_platform::clipboard::rgba_of(&c.png).map_or((200.0, 150.0), |(w, h, _)| (w as f32 * 0.75, h as f32 * 0.75)) };
        app.tablet.clip_image = Some((blob, w, h));
        app.tablet.clip.clear();
        app.together.came = None;
    }
}

/// Whether `picture` (from the system clipboard) is the one of the ink `came` with it from
/// another device (some clipboards hand a picture on in another form: compared by its pixels).
pub fn is_ink(came: &[u8], picture: &[u8]) -> bool {
    came == picture || matches!((n0te_platform::clipboard::rgba_of(came), n0te_platform::clipboard::rgba_of(picture)), (Some(a), Some(b)) if a == b)
}

/// What was copied here, to the other devices (when "Kopiertes auf allen Geräten einfügen" is
/// on): the ink (n0te's own paste there) and its picture for any program.
/// `text`: its words, where they were read.
pub fn copied_ink(app: &mut App, clip: &[(n0te_core::ink::Brush, Vec<n0te_core::ink::InkPoint>)], text: String) -> Task<Message> {
    app.together.came = None;
    if !share_copies(app) || clip.is_empty() {
        return Task::none();
    }
    let ink: Vec<tg::ClipStroke> = clip
        .iter()
        .map(|(b, pts)| tg::ClipStroke { width: b.width, thinning: b.thinning, color: b.color, kind: b.kind, samples: pts.iter().flat_map(|q| [q.x, q.y, q.pressure, q.t_ms as f32].map(f32::to_le_bytes)).flatten().collect() })
        .collect();
    let (w, h) = clip.iter().flat_map(|(_, p)| p.iter()).fold((0.0f32, 0.0f32), |(w, h), q| (w.max(q.x), h.max(q.y)));
    let strokes: Vec<(Vec<n0te_core::ink::InkPoint>, n0te_core::ink::Brush)> = clip.iter().map(|(b, p)| (p.clone(), *b)).collect();
    Task::perform(
        crate::dialogs::off_thread(move || {
            // Its picture on white, a little margin around.
            let r = n0te_core::ink::Rect::new(-6.0, -6.0, w + 6.0, h + 6.0);
            let job = crate::snip::Job { region: r, scale: crate::snip::scale_for(r.width(), r.height()), strokes, images: Vec::new(), tapes: Vec::new(), texts: Vec::new(), pdf: None, paper: None };
            let png = crate::snip::render(job).ok().and_then(|p| p.png().ok()).unwrap_or_default();
            send_copied(&tg::Copied { png, text, ink, w, h })
        }),
        |r| sm(Msg::Done(r.map(|_| String::new()))),
    )
}

/// A cut-out made here (PNG), to the other devices.
pub fn copied_picture(app: &mut App, png: &[u8], w: f32, h: f32) -> Task<Message> {
    app.together.came = None;
    let text = std::mem::take(&mut app.together.snip_text);
    if !share_copies(app) {
        return Task::none();
    }
    let c = tg::Copied { png: png.to_vec(), text, ink: Vec::new(), w, h };
    Task::perform(crate::dialogs::off_thread(move || send_copied(&c)), |r| sm(Msg::Done(r.map(|_| String::new()))))
}

fn share_copies(app: &App) -> bool {
    app.sync.is_some() && app.persist_settings && app.together.state.clip_everywhere && app.devices.iter().any(|d| d.online)
}

fn send_copied(c: &tg::Copied) -> Result<String, String> {
    crate::live::request_within(&["copied", &c.wire().to_string()], std::time::Duration::from_secs(20))
}

/// Two views together with own device `device` in the notebook of the main pane.
fn start_pair(app: &mut App, device: String, role: Role) -> Task<Message> {
    let Screen::Notebook(s) = &app.screen else { return Task::none() };
    let Some(nb) = s.pane(s.main).map(|o| o.id.clone()) else { return Task::none() };
    let name = app.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_else(|| "Tablet".into());
    // The other one opens the notebook; told what it is to do (an older n0te: it follows).
    send(app, &["open", &device, &nb]);
    send(app, &["together", &device, &nb, &role.mode().to_string(), "1"]);
    send(app, &["follow", &device, "1"]);
    paired(app, Pair { device, name: name.clone(), notebook: nb, role });
    app.chrome.menu = None;
    app.say(match role {
        Role::Screen => trf("{} wird dein Stift: dort schreiben, hier groß", &[&name]),
        Role::Pen => trf("Schreibfläche für {}", &[&name]),
        Role::Mutual => trf("Mit {}: ihr folgt einander", &[&name]),
    });
    Task::none()
}

/// Two views together from now on; the big page and the writing surface fold their outline away.
fn paired(app: &mut App, pair: Pair) {
    let _ = end_pair(app, false);
    app.live_session = Some(crate::app::LiveSession { device: pair.device.clone(), name: pair.name.clone(), follow_them: true, they_follow: true });
    let (role, nb) = (pair.role, pair.notebook.clone());
    app.together.pair = Some(pair);
    if role != Role::Mutual
        && let Some(key) = app.pane_showing(&nb)
        && let Screen::Notebook(s) = &mut app.screen
        && let Some(o) = s.pane_mut(key)
    {
        app.together.outline_was = std::mem::replace(&mut o.sidebar, false);
        if role == Role::Pen {
            app.send_presence_all();
            return;
        }
        // At once, not only with the pen's next move.
        if let Some((sheet, mine)) = crate::app::view_of(o)
            && let Some(p) = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet)
        {
            let r = p.placed.rect;
            let v = o.camera.viewport;
            let to = tg::pair_view(Role::Screen, ("", mine), (&sheet, mine), (r.width(), r.height()), v.width / v.height.max(1.0), 0, u64::MAX);
            if let Some(to) = to {
                app.follow_to(key, &sheet, to);
            }
        }
    }
    app.send_presence_all();
}

/// The two views go their own ways again (`tell`: the other one hears it).
fn end_pair(app: &mut App, tell: bool) -> Task<Message> {
    let Some(p) = app.together.pair.take() else { return Task::none() };
    if std::mem::take(&mut app.together.outline_was)
        && let Some(key) = app.pane_showing(&p.notebook)
        && let Screen::Notebook(s) = &mut app.screen
        && let Some(o) = s.pane_mut(key)
    {
        o.sidebar = true;
    }
    if tell {
        send(app, &["together", &p.device, &p.notebook, "0", "0"]);
        send(app, &["follow", &p.device, "0"]);
    }
    if let Some(l) = app.live_session.as_mut().filter(|l| l.device == p.device) {
        l.follow_them = false;
        l.they_follow = false;
    }
    Task::none()
}

/// Where this view goes with the presence of `device` (its sheet, its viewport), None: it stays.
/// Outside a pair it goes where the other one is; two views together as core `pair_view` says.
pub fn follows(app: &App, device: &str, sheet: Option<&str>, r: [f32; 4]) -> Option<[f32; 4]> {
    let Some(pair) = app.together.pair.as_ref().filter(|p| p.device == device) else { return Some(r) };
    let sheet = sheet?;
    let Screen::Notebook(s) = &app.screen else { return None };
    let o = s.pane(app.pane_showing(&pair.notebook)?)?;
    let page = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet)?.placed.rect;
    let Some((mine, mr)) = crate::app::view_of(o) else { return Some(r) };
    let v = o.camera.viewport;
    tg::pair_view(pair.role, (&mine, mr), (sheet, r), (page.width(), page.height()), v.width / v.height.max(1.0), app.together.by_hand, now_ms())
}

/// The pen of a pair writes (its live samples): the big screen goes along when it writes out of
/// sight.
pub fn wrote(app: &mut App, device: &str, notebook: &str, sheet: &str, samples: &[u8]) {
    // (Packed: x, y, pressure, time as f32.)
    let Some(y) = samples.as_chunks::<16>().0.last().map(|b| f32::from_le_bytes([b[4], b[5], b[6], b[7]])) else { return };
    if !app.together.pair.as_ref().is_some_and(|p| p.role == Role::Screen && p.device == device && p.notebook == notebook) || now_ms().saturating_sub(app.together.by_hand) < tg::LEAD_MS || app.follow_anim.is_some() {
        return;
    }
    let Some(key) = app.pane_showing(notebook) else { return };
    let to = {
        let Screen::Notebook(s) = &app.screen else { return };
        let Some(o) = s.pane(key) else { return };
        let Some(page) = o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet).map(|p| p.placed.rect) else { return };
        let Some((mine, mr)) = crate::app::view_of(o) else { return };
        let v = o.camera.viewport;
        let aspect = v.width / v.height.max(1.0);
        tg::pair_ink((mine == sheet).then_some(mr), y, (page.width(), page.height()), aspect)
    };
    if let Some(to) = to {
        app.follow_to(key, sheet, to);
    }
}

/// This view was moved by hand (it leads the other one for a moment).
pub fn moved_by_hand(app: &mut App) {
    app.together.by_hand = now_ms();
    app.together.input = app.together.by_hand;
}

// --- on screen ------------------------------------------------------------------------------------

/// The little pictures of the devices (core `together::kind_of`).
pub fn kind_glyph(kind: &str) -> Glyph {
    match kind {
        "laptop" | "pc" => Glyph::Laptop,
        _ => Glyph::Tablet,
    }
}

/// What floats over the screen: Weitermachen's chip, "Gilt auf 4 Geräten · Rückgängig", the
/// pair's chip. None: nothing.
pub fn layer(app: &App) -> Option<Element<'_, Message>> {
    let mut items: Vec<Element<'_, Message>> = Vec::new();
    if let Some((line, undo, _)) = &app.together.note {
        let mut r = row![ui::glyph(Glyph::Swap, p().muted, 14.0), text(line.clone()).font(theme::meta_font()).size(13).color(p().text)].spacing(8).align_y(Alignment::Center);
        if undo.is_some() {
            r = r.push(ui::btn(tr("Rückgängig"), BtnKind::Danger).padding([4, 8]).on_press(sm(Msg::Undo)));
        }
        r = r.push(button(ui::glyph(Glyph::Close, p().muted, 14.0)).padding(5).on_press(sm(Msg::NoteGone)).style(theme::ghost));
        items.push(container(r).padding(Padding { top: 6.0, right: 8.0, bottom: 6.0, left: 14.0 }).style(ui::bar_style(20.0)).into());
    }
    if let Some(chip) = continue_chip(app) {
        items.push(chip);
    }
    if let Some(chip) = pair_chip(app) {
        items.push(chip);
    }
    if items.is_empty() || app.show_settings && app.together.note.is_none() {
        return None;
    }
    let lift = if app.status.is_some() { 76.0 } else { 22.0 };
    Some(container(column(items).spacing(10).align_x(Alignment::Center)).align_bottom(Length::Fill).center_x(Length::Fill).padding(Padding { bottom: lift, ..Padding::ZERO }).into())
}

/// Weitermachen: "[▭] Seite 4  Öffnen ✕" (Zusammen6).
fn continue_chip(app: &App) -> Option<Element<'_, Message>> {
    let o = app.together.offer.offer.as_ref()?;
    if !app.together.state.continue_offer || app.show_settings {
        return None;
    }
    let at = &o.place;
    let what = if at.page > 0 { trf("Seite {}", &[&at.page]) } else { at.title.clone() };
    let title = if at.page > 0 && app.pane_showing(&at.notebook).is_none() { format!("{} · {what}", crate::library::fit(&at.title, 24)) } else { what };
    let r = row![
        ui::glyph(kind_glyph(&o.kind), p().text, 16.0),
        text(title).size(14).color(p().text).wrapping(text::Wrapping::None),
        button(text(tr("Öffnen")).size(14).font(theme::SANS_BOLD).color(p().accent)).padding([4, 6]).on_press(sm(Msg::Continue)).style(theme::ghost),
        crate::widgets::tip(button(ui::glyph(Glyph::Close, p().muted, 13.0)).padding(5).on_press(sm(Msg::Dismiss)).style(theme::ghost), tr("Nicht weitermachen")),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    Some(container(r).padding(Padding { top: 8.0, right: 8.0, bottom: 8.0, left: 18.0 }).style(ui::bar_style(26.0)).into())
}

/// Two views together: who with whom, "Trennen".
fn pair_chip(app: &App) -> Option<Element<'_, Message>> {
    let pair = app.together.pair.as_ref()?;
    if app.pane_showing(&pair.notebook).is_none() || app.show_settings {
        return None;
    }
    let (g, line) = match pair.role {
        Role::Pen => (Glyph::Pen, trf("Schreibfläche für {}", &[&pair.name])),
        Role::Screen => (Glyph::Pen, trf("{} ist dein Stift", &[&pair.name])),
        Role::Mutual => (Glyph::Swap, trf("Mit {} · ihr folgt einander", &[&pair.name])),
    };
    let r = row![ui::glyph(g, p().accent, 15.0), text(line).size(13).font(theme::meta_font()).color(p().text).wrapping(text::Wrapping::None), ui::btn(tr("Trennen"), BtnKind::Quiet).padding([4, 8]).on_press(sm(Msg::Unpair))]
        .spacing(9)
        .align_y(Alignment::Center);
    Some(container(r).padding(Padding { top: 5.0, right: 6.0, bottom: 5.0, left: 14.0 }).style(ui::bar_style(20.0)).into())
}

/// Where the chips are (window px, generous): n0te Tablet's pen taps them instead of writing.
pub fn rects(app: &App, window: iced::Size) -> Vec<iced::Rectangle> {
    let n = app.together.note.is_some() as u8 + (app.together.offer.offer.is_some() && app.together.state.continue_offer) as u8 + app.together.pair.is_some() as u8;
    if n == 0 || app.show_settings {
        return Vec::new();
    }
    let lift = if app.status.is_some() { 76.0 } else { 22.0 };
    let h = n as f32 * 52.0;
    let w = 420.0f32.min(window.width);
    vec![iced::Rectangle::new(iced::Point::new((window.width - w) / 2.0, window.height - lift - h), iced::Size::new(w, h))]
}

/// The rows of the live menu for two views together (editor.rs): with the device online.
pub fn menu_rows<'a>(app: &'a App, device: &crate::live::Device) -> Vec<Element<'a, Message>> {
    if let Some(p) = &app.together.pair {
        let line = match p.role {
            Role::Pen => tr("Diese Seite ist seine Schreibfläche"),
            Role::Screen => tr("Es ist gerade dein Stift"),
            Role::Mutual => tr("Ihr folgt einander"),
        };
        return vec![ui::note(line), ui::item_danger(Glyph::Close, tr("Trennen"), sm(Msg::Unpair))];
    }
    let pen = if crate::mode() == crate::Mode::Laptop { Role::Screen } else { Role::Pen };
    let pen_label = if pen == Role::Screen { trf("{} als Stift", &[&device.name]) } else { trf("Als Stift für {}", &[&device.name]) };
    vec![ui::item(Glyph::Swap, tr("Einander folgen"), None, sm(Msg::Pair(device.id.clone(), Role::Mutual))), ui::item(Glyph::Pen, &pen_label, None, sm(Msg::Pair(device.id.clone(), pen)))]
}

/// A device's tile: (kind, first line, second line).
pub fn tile_lines(app: &App, d: &crate::live::Device) -> (&'static str, String, String) {
    let now = app.together.nows.get(&d.id);
    let kind = tg::kind_of(now.map_or("", |n| n.kind.as_str()), &d.name);
    let waiting = app.together.pending.get(&d.id).copied().unwrap_or(0);
    let line1 = if d.online {
        tg::now_line(now, en())
    } else {
        tg::away_line(app.together.last_seen.get(&d.id).copied().unwrap_or(0) * 1000, now_ms(), crate::settings_ui::utc_offset_min(), en())
    };
    (kind, line1, tg::sync_line(d.online, waiting, en()))
}

/// This device's second line: its battery, else what it is.
pub fn this_line(app: &App) -> String {
    match app.together.battery {
        Some((pct, charging)) => tg::battery_line(pct, charging, en()),
        None => crate::app_name().to_string(),
    }
}

/// "Zusammenarbeit" rows' and topics' messages, for the device page.
pub fn topic_msg(id: &'static str, same: bool) -> Message {
    sm(Msg::Topic(id, same))
}
pub fn key_msg(key: &'static str, all: bool) -> Message {
    sm(Msg::Key(key, all))
}
pub fn switch_msg(key: &'static str, on: bool) -> Message {
    sm(Msg::Switch(key, on))
}
pub fn knock_msg(id: &str) -> Message {
    sm(Msg::Knock(id.to_string()))
}
pub fn open_there_msg(id: &str) -> Message {
    sm(Msg::OpenThere(id.to_string()))
}
pub fn rename_msg(id: Option<String>) -> Message {
    sm(Msg::Rename(id))
}
pub fn rename_text_msg(t: String) -> Message {
    sm(Msg::RenameText(t))
}
pub fn rename_save_msg() -> Message {
    sm(Msg::RenameSave)
}

