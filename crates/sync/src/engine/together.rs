//! pkg G (1.0): the person's own devices working together, beyond their notebooks (core
//! `together`): what each device is doing ([`Live::Now`]), the settings they share
//! ([`Live::Settings`]), knocking, renaming another device, opening a place there, what was
//! copied, and two views working together. Only ever between own devices: guests and owners
//! of joined notebooks never send or get any of it.
//!
//! Kept in `<root>/sync/` (owner-only): `now.json` (the other devices' last news, so the device
//! page shows where a device was while it is off), `settings.json` (core `together::Book`),
//! `renames.json` (names given to devices that were off), `heard.bin` (what each device had
//! when it went: "12 Änderungen warten").

use super::*;
use n0te_core::together::{Book, Copied, Mine, Shared, Topic};

pub(super) fn now_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The engine's part of working together (read from the disk lazily).
#[derive(Default)]
pub(super) struct Together {
    /// This device's news as the app set it last.
    mine: Option<Vec<u8>>,
    /// The other devices' last news (device id → core `together::Now` JSON).
    nows: Option<HashMap<String, Vec<u8>>>,
    book: Option<Book>,
    /// Names given here to devices that were off: sent when they connect.
    renames: Option<HashMap<String, String>>,
    /// What each own device had of each notebook when it went (device → notebook → state).
    heard: Option<HashMap<String, HashMap<String, NbState>>>,
    /// Own devices that speak 1.0 (they told their news or settings): [`Live::OpenAt`] goes to them.
    newer: HashSet<EndpointId>,
}

fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(64).collect()
}

impl Inner {
    fn together_dir(&self) -> PathBuf {
        self.root.join("sync")
    }

    fn write_private(&self, name: &str, bytes: &[u8]) {
        let path = self.together_dir().join(name);
        let _ = std::fs::create_dir_all(self.together_dir());
        if n0te_core::store::write_atomic(&path, bytes).is_ok() {
            let _ = n0te_platform::fs::make_private(&path);
        }
    }

    fn nows<'a>(&self, t: &'a mut Together) -> &'a mut HashMap<String, Vec<u8>> {
        let path = self.together_dir().join("now.json");
        t.nows.get_or_insert_with(|| {
            let m: HashMap<String, String> = read_json(&path);
            m.into_iter().map(|(k, v)| (k, v.into_bytes())).collect()
        })
    }

    fn book<'a>(&self, t: &'a mut Together) -> &'a mut Book {
        let path = self.together_dir().join("settings.json");
        t.book.get_or_insert_with(|| std::fs::read(&path).ok().and_then(|b| Book::parse(&b)).unwrap_or_default())
    }

    fn renames<'a>(&self, t: &'a mut Together) -> &'a mut HashMap<String, String> {
        let path = self.together_dir().join("renames.json");
        t.renames.get_or_insert_with(|| read_json(&path))
    }

    fn heard_kept<'a>(&self, t: &'a mut Together) -> &'a mut HashMap<String, HashMap<String, NbState>> {
        let path = self.together_dir().join("heard.bin");
        t.heard.get_or_insert_with(|| std::fs::read(&path).ok().and_then(|b| postcard::from_bytes(&b).ok()).unwrap_or_default())
    }

    fn save_nows(&self, t: &mut Together) {
        let m: HashMap<String, String> = self.nows(t).iter().map(|(k, v)| (k.clone(), String::from_utf8_lossy(v).into_owned())).collect();
        self.write_private("now.json", &serde_json::to_vec(&m).unwrap_or_default());
    }

    fn save_book(&self, t: &mut Together) {
        let bytes = self.book(t).json();
        self.write_private("settings.json", &bytes);
    }

    fn own_sessions(&self) -> Vec<Arc<Session>> {
        self.sessions.lock().expect("sessions").values().filter(|s| s.kind == Kind::Own).cloned().collect()
    }

    fn send_settings(&self, shared: &Shared) {
        let data = shared.json();
        if data.len() > proto::SETTINGS_MAX {
            (self.emit)(Event::SyncError { message: "Gemeinsame Einstellungen zu groß zum Abgleichen".into() });
            return;
        }
        let msg = proto::encode(&Live::Settings { data });
        for s in self.own_sessions() {
            s.send(Msg::Live(msg.clone()));
        }
    }

    /// An own device connected: our news, our shared settings, a name given to it while it was off.
    pub(super) fn together_session_started(&self, s: &Session) {
        let mut t = self.together.lock().expect("together");
        if let Some(mine) = t.mine.clone() {
            s.send(Msg::Live(proto::encode(&Live::Now { data: mine })));
        }
        let shared = self.book(&mut t).shared.clone();
        if shared != Shared::default() {
            s.send(Msg::Live(proto::encode(&Live::Settings { data: shared.json() })));
        }
        if let Some(name) = self.renames(&mut t).get(&s.id()).cloned() {
            s.send(Msg::Live(proto::encode(&Live::Rename { name })));
        }
    }

    /// An own device went: what it had is kept (to say what waits for it).
    pub(super) fn together_session_ended(&self, s: &Session) {
        let heard = s.heard.lock().expect("heard").clone();
        if heard.is_empty() {
            return;
        }
        let mut t = self.together.lock().expect("together");
        t.newer.remove(&s.peer);
        let all = self.heard_kept(&mut t);
        all.entry(s.id()).or_default().extend(heard);
        if let Ok(bytes) = postcard::to_allocvec(&*all) {
            self.write_private("heard.bin", &bytes);
        }
    }

    /// An own device was removed: nothing of it is kept.
    pub(super) fn together_forget(&self, id: &str) {
        let mut t = self.together.lock().expect("together");
        if self.nows(&mut t).remove(id).is_some() {
            self.save_nows(&mut t);
        }
        if self.renames(&mut t).remove(id).is_some() {
            let bytes = serde_json::to_vec(self.renames(&mut t)).unwrap_or_default();
            self.write_private("renames.json", &bytes);
        }
        if self.heard_kept(&mut t).remove(id).is_some()
            && let Ok(bytes) = postcard::to_allocvec(self.heard_kept(&mut t))
        {
            self.write_private("heard.bin", &bytes);
        }
    }

    /// The name to keep for an own device (a name given here wins until it took it on).
    pub(super) fn name_given(&self, id: &str) -> Option<String> {
        let mut t = self.together.lock().expect("together");
        self.renames(&mut t).get(id).cloned()
    }

    /// An own device told its name: a name given here is done once it carries it.
    pub(super) fn rename_done(&self, id: &str, name: &str) -> bool {
        let mut t = self.together.lock().expect("together");
        let r = self.renames(&mut t);
        match r.get(id) {
            Some(given) if given == name => {
                r.remove(id);
                let bytes = serde_json::to_vec(&*r).unwrap_or_default();
                drop(t);
                self.write_private("renames.json", &bytes);
                true
            }
            Some(_) => false,
            None => true,
        }
    }

    /// pkg G news from an own device.
    pub(super) fn on_together(&self, s: &Arc<Session>, live: Live) {
        match live {
            Live::Now { data } => {
                if data.len() > 64 << 10 || n0te_core::together::Now::parse(&data).is_none() {
                    return;
                }
                {
                    let mut t = self.together.lock().expect("together");
                    t.newer.insert(s.peer);
                    self.nows(&mut t).insert(s.id(), data.clone());
                    self.save_nows(&mut t);
                }
                (self.emit)(Event::Now { device: s.id(), data });
            }
            Live::Settings { data } => {
                let Some(theirs) = Shared::parse(&data) else {
                    (self.emit)(Event::SyncError { message: format!("Einstellungen von {}: unlesbar", s.name()) });
                    return;
                };
                let (news, answer) = {
                    let mut t = self.together.lock().expect("together");
                    t.newer.insert(s.peer);
                    let book = self.book(&mut t);
                    let news = book.shared.chosen_in(&theirs);
                    let changed = book.shared.merge(&theirs);
                    // They lack something of ours: ours back (also when nothing changed here).
                    let answer = theirs.lacks_from(&book.shared).then(|| book.shared.clone());
                    if changed {
                        self.save_book(&mut t);
                    }
                    (news, answer)
                };
                if let Some(shared) = answer {
                    self.send_settings(&shared);
                }
                if news {
                    (self.emit)(Event::Settings);
                }
            }
            Live::Knock => (self.emit)(Event::Knock { device: s.id(), name: s.name() }),
            Live::Rename { name } => {
                let name = clean_name(&name);
                if name.is_empty() {
                    return;
                }
                let was = std::mem::replace(&mut *self.name.lock().expect("name"), name.clone());
                if was != name {
                    self.tell_names();
                }
                (self.emit)(Event::Renamed { device: s.id(), by: s.name(), name });
            }
            Live::OpenAt { notebook, sheet, viewport, zoom } => {
                let viewport = if viewport.iter().all(|v| v.is_finite()) { viewport } else { [0.0; 4] };
                (self.emit)(Event::OpenAt { device: s.id(), notebook, sheet, viewport, zoom: if zoom.is_finite() { zoom } else { 0.0 } });
            }
            Live::Copied { data } if data.len() <= MAX_CLIP => {
                if let Ok(copied) = proto::decode::<Copied>(&data) {
                    (self.emit)(Event::Copied { device: s.id(), name: s.name(), copied });
                }
            }
            Live::Together { notebook, mode, on } => (self.emit)(Event::Together { device: s.id(), notebook, mode, on }),
            _ => {}
        }
    }

    /// Changed pages and outlines this device has that own device `id` lacks (as it last told
    /// us, or as it had them when it went).
    fn waiting_for(&self, id: &str, online: Option<&Arc<Session>>) -> u32 {
        let theirs: HashMap<String, NbState> = match online {
            Some(s) => s.heard.lock().expect("heard").clone(),
            None => {
                let mut t = self.together.lock().expect("together");
                self.heard_kept(&mut t).get(id).cloned().unwrap_or_default()
            }
        };
        let marks = self.synced.lock().expect("synced").get(id).cloned().unwrap_or_default();
        let mut n = 0u32;
        for nb in self.lib.notebook_ids().unwrap_or_default() {
            if self.lib.is_trashed(&nb) {
                continue;
            }
            let mine = self.my_state(&nb);
            if mine.index.is_empty() || marks.get(&nb).is_some_and(|d| *d == state_digest(&mine)) {
                continue;
            }
            let t = theirs.get(&nb);
            let doc = |key: Option<&str>| -> Vec<u8> {
                let Some(t) = t else { return Vec::new() };
                match key {
                    None => t.index.clone(),
                    Some(sid) => t.sheets.iter().find(|(k, _)| k == sid).map(|(_, v)| v.clone()).unwrap_or_default(),
                }
            };
            n += u32::from(lacks(&doc(None), &mine.index));
            n += mine.sheets.iter().filter(|(sid, vv)| !vv_pairs(vv).is_empty() && lacks(&doc(Some(sid)), vv)).count() as u32;
        }
        n
    }
}

impl Engine {
    /// What this device is doing now (core `together::Now` as JSON), to the own devices (now
    /// and whenever one connects). The same news again sends nothing.
    pub fn set_now(&self, json: &[u8]) -> Result<()> {
        if n0te_core::together::Now::parse(json).is_none() {
            return Err(Error::Invalid("unlesbar".into()));
        }
        {
            let mut t = self.inner.together.lock().expect("together");
            if t.mine.as_deref() == Some(json) {
                return Ok(());
            }
            t.mine = Some(json.to_vec());
        }
        if let Some(n) = n0te_core::together::Now::parse(json) {
            self.inner.friends.now(&n);
        }
        let msg = proto::encode(&Live::Now { data: json.to_vec() });
        for s in self.inner.own_sessions() {
            s.send(Msg::Live(msg.clone()));
        }
        Ok(())
    }

    /// The other own devices' last news (device id, core `together::Now` JSON), also of those
    /// that are off now.
    pub fn nows(&self) -> Vec<(String, Vec<u8>)> {
        let ids = self.inner.device_ids();
        let mut t = self.inner.together.lock().expect("together");
        let all = self.inner.nows(&mut t);
        ids.into_iter().filter_map(|id| all.get(&id).map(|n| (id, n.clone()))).collect()
    }

    /// Per own device: how many changed pages (and outlines) it hasn't got yet.
    pub fn waiting(&self) -> Vec<(String, u32)> {
        let online: HashMap<String, Arc<Session>> = self.inner.own_sessions().into_iter().map(|s| (s.id(), s)).collect();
        self.inner.device_ids().into_iter().map(|id| (id.clone(), self.inner.waiting_for(&id, online.get(&id)))).collect()
    }

    /// An app's settings as it has them now (core `together::Mine` JSON) → what it has to apply
    /// (core `together::Apply` JSON). `app` names the app on this device ("laptop", "tablet",
    /// "android"). Changes go to the own devices.
    pub fn settings_put(&self, app: &str, json: &[u8]) -> Result<Vec<u8>> {
        let mine: Mine = serde_json::from_slice(json).map_err(|e| Error::Invalid(format!("Einstellungen unlesbar: {e}")))?;
        let me = self.inner.ep.id().to_string();
        let (apply, shared) = {
            let mut t = self.inner.together.lock().expect("together");
            let apply = self.inner.book(&mut t).put(app, &mine, now_ms(), &me);
            if apply.keep {
                self.inner.save_book(&mut t);
            }
            (apply, self.inner.book(&mut t).shared.clone())
        };
        if apply.changed {
            self.inner.send_settings(&shared);
        }
        Ok(serde_json::to_vec(&apply).unwrap_or_default())
    }

    /// What is the same everywhere now (core `together::Apply` JSON, no values).
    pub fn settings_state(&self) -> Vec<u8> {
        let mut t = self.inner.together.lock().expect("together");
        serde_json::to_vec(&self.inner.book(&mut t).state()).unwrap_or_default()
    }

    fn settings_edit(&self, f: impl FnOnce(&mut Book, u64, &str) -> bool) -> Vec<u8> {
        let me = self.inner.ep.id().to_string();
        let (changed, shared, state) = {
            let mut t = self.inner.together.lock().expect("together");
            let changed = f(self.inner.book(&mut t), now_ms(), &me);
            if changed {
                self.inner.save_book(&mut t);
            }
            let b = self.inner.book(&mut t);
            (changed, b.shared.clone(), b.state())
        };
        if changed {
            self.inner.send_settings(&shared);
        }
        serde_json::to_vec(&state).unwrap_or_default()
    }

    /// "Überall gleich" (`same`) or "Je Gerät" for a topic ("design", "bars", "pen", "pages",
    /// "browser"); made the same here, `app`'s values go to the others. Returns the state.
    pub fn settings_topic(&self, app: &str, topic: &str, same: bool) -> Result<Vec<u8>> {
        let t = Topic::from_id(topic).ok_or_else(|| Error::Invalid(format!("kein Thema {topic}")))?;
        Ok(self.settings_edit(|b, now, me| b.set_topic(app, t, same, now, me)))
    }

    /// "Gilt für" of one setting: all devices or this one's own.
    pub fn settings_key(&self, app: &str, key: &str, all: bool) -> Vec<u8> {
        self.settings_edit(|b, now, me| b.set_key(app, key, all, now, me))
    }

    /// A switch of "Zusammenarbeit" ("continue_offer", "clip_everywhere").
    pub fn settings_switch(&self, key: &str, on: bool) -> Vec<u8> {
        self.settings_edit(|b, now, me| b.set_switch(key, on, now, me))
    }

    /// Whether what is copied goes to the clipboards of all devices ("Kopiertes auf allen
    /// Geräten einfügen").
    pub fn clip_everywhere(&self) -> bool {
        let mut t = self.inner.together.lock().expect("together");
        self.inner.book(&mut t).shared.switch_on(n0te_core::together::CLIP_EVERYWHERE)
    }

    /// "Anklopfen": `device` shows a short notice.
    pub fn knock(&self, device: &str) -> Result<()> {
        self.own_session(device)?.send(Msg::Live(proto::encode(&Live::Knock)));
        Ok(())
    }

    /// Gives own device `device` a new name: shown here at once, taken on there now or as soon as
    /// it connects (an older n0te there keeps its own; here it shows this one).
    pub fn rename_device(&self, device: &str, name: &str) -> Result<()> {
        let name = clean_name(name);
        if name.is_empty() {
            return Err(Error::Invalid("Name fehlt".into()));
        }
        {
            let mut st = self.inner.state.lock().expect("state");
            let d = st.devices.iter_mut().find(|d| d.id == device).ok_or_else(|| Error::Invalid(format!("unbekanntes Gerät {device}")))?;
            d.name = name.clone();
            st.save_devices()?;
        }
        let bytes = {
            let mut t = self.inner.together.lock().expect("together");
            let r = self.inner.renames(&mut t);
            r.insert(device.to_string(), name.clone());
            serde_json::to_vec(&*r).unwrap_or_default()
        };
        self.inner.write_private("renames.json", &bytes);
        if let Ok(s) = self.own_session(device) {
            *s.name.lock().expect("name") = name.clone();
            s.send(Msg::Live(proto::encode(&Live::Rename { name })));
        }
        (self.inner.emit)(Event::NamesChanged);
        Ok(())
    }

    /// "Dort öffnen" / "Weitermachen" from here: `device` opens `notebook` at `sheet` showing
    /// `viewport` (all 0: wherever it opens). An older n0te there opens the notebook.
    pub fn open_at(&self, device: &str, notebook: &str, sheet: &str, viewport: [f32; 4], zoom: f32) -> Result<()> {
        let s = self.own_session(device)?;
        let newer = self.inner.together.lock().expect("together").newer.contains(&s.peer);
        if newer {
            s.send(Msg::Live(proto::encode(&Live::OpenAt { notebook: notebook.into(), sheet: sheet.into(), viewport, zoom })));
        } else {
            s.send(Msg::Open { notebook: notebook.into() });
        }
        Ok(())
    }

    /// What was copied here, to every own device connected (their clipboards, n0te's paste).
    /// Returns how many got it.
    pub fn send_copied(&self, copied: &Copied) -> Result<usize> {
        if copied.is_empty() {
            return Ok(0);
        }
        let data = proto::encode(copied);
        if data.len() > MAX_CLIP {
            return Err(Error::Net("Zu groß für die Zwischenablage".into()));
        }
        let msg = proto::encode(&Live::Copied { data });
        let sessions = self.inner.own_sessions();
        for s in &sessions {
            s.send(Msg::Live(msg.clone()));
        }
        Ok(sessions.len())
    }

    /// Two views of `notebook` working together with own device `device` (`on`) or no more:
    /// `mode` [`proto::MUTUAL`], [`proto::BE_MY_PEN`] or [`proto::I_AM_YOUR_PEN`].
    pub fn set_together(&self, device: &str, notebook: &str, mode: u8, on: bool) -> Result<()> {
        self.own_session(device)?.send(Msg::Live(proto::encode(&Live::Together { notebook: notebook.into(), mode, on })));
        Ok(())
    }
}
