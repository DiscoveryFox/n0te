//! The browser's lists between the person's own devices (pkg2 T, 0.51): bookmarks, the history,
//! Schnellzugriff and the notebooks' own tabs ([`Live::Browser`], core `websync`).
//!
//! The engine keeps the newest merged lists in `<root>/sync/browser.json` (owner-only), so a
//! device that connects gets them even while the app on the other side isn't running, and the
//! app gets what came meanwhile when it next hands over its own ([`Engine::browser_put`]).
//! What the app doesn't share (its switches, [`websync::Kinds`]) is neither kept nor sent nor
//! taken here. Guests never get any of it.
//!
//! Lists go out when an own device connects and whenever they change; a device merges what it
//! gets and answers only when the other side lacks something, so two devices settle after one
//! round (merging is a union where the newer entry wins and tombstones keep deletions).

use super::*;
use n0te_core::websync::{self, Snapshot};

fn now_ms() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Inner {
    fn browser_path(&self) -> PathBuf {
        self.root.join("sync").join("browser.json")
    }

    /// The lists kept here (read from the disk the first time).
    fn browser_kept<'a>(&self, slot: &'a mut Option<Snapshot>) -> &'a mut Snapshot {
        slot.get_or_insert_with(|| std::fs::read(self.browser_path()).ok().and_then(|b| Snapshot::parse(&b)).unwrap_or_default())
    }

    fn browser_save(&self, s: &Snapshot) {
        let path = self.browser_path();
        if n0te_core::store::write_atomic(&path, &s.json()).is_ok() {
            let _ = n0te_platform::fs::make_private(&path);
        }
    }

    /// To every own device connected now.
    fn browser_send(&self, s: &Snapshot) {
        let msg = proto::encode(&Live::Browser { data: s.json() });
        for session in self.sessions.lock().expect("sessions").values().filter(|s| s.kind == Kind::Own) {
            session.send(Msg::Live(msg.clone()));
        }
    }

    /// An own device connected: our lists (if there are any).
    pub(super) fn browser_session_started(&self, session: &Session) {
        let mut slot = self.browser.lock().expect("browser");
        let kept = self.browser_kept(&mut slot);
        if kept.bookmarks.is_empty() && kept.history.is_empty() && kept.quick.is_empty() && kept.tabs.is_empty() && kept.gone.is_empty() && kept.cleared == 0 {
            return;
        }
        session.send(Msg::Live(proto::encode(&Live::Browser { data: kept.json() })));
    }

    /// An own device's lists: merged into ours; the app hears when ours changed, and the other
    /// devices get ours when they lack something.
    pub(super) fn on_browser(&self, s: &Arc<Session>, data: &[u8]) {
        let Some(theirs) = Snapshot::parse(data) else {
            (self.emit)(Event::SyncError { message: format!("Browser-Listen von {}: unlesbar", s.name()) });
            return;
        };
        let (changed, kept) = {
            let mut slot = self.browser.lock().expect("browser");
            let kept = self.browser_kept(&mut slot);
            let changed = kept.merge(&theirs, now_ms());
            (changed, kept.clone())
        };
        if !changed {
            return;
        }
        self.browser_save(&kept);
        (self.emit)(Event::Browser { data: kept.json() });
        // What they sent lacks something of ours: ours back to every own device.
        let mut theirs_now = theirs.clone();
        theirs_now.kinds = websync::Kinds { marks: theirs.kinds.marks && kept.kinds.marks, history: theirs.kinds.history && kept.kinds.history };
        if theirs_now.merge(&kept, now_ms()) {
            self.browser_send(&kept);
        }
    }
}

impl Engine {
    /// The app's browser lists (core `websync::Snapshot` JSON, made with its switches as
    /// `kinds`): merged into what the engine keeps, which goes to the own devices when it
    /// changed. Returns everything kept now (the app merges it back: what came while it wasn't
    /// running).
    pub fn browser_put(&self, json: &[u8]) -> Result<Vec<u8>> {
        let mine = Snapshot::parse(json).ok_or_else(|| Error::Invalid("Browser-Listen unlesbar".into()))?;
        let (changed, kept) = {
            let mut slot = self.inner.browser.lock().expect("browser");
            let kept = self.inner.browser_kept(&mut slot);
            let before = kept.clone();
            // The app's switches decide what is kept here at all.
            let mut now = std::mem::take(kept).only(mine.kinds);
            now.merge(&mine, now_ms());
            *kept = now;
            (*kept != before, kept.clone())
        };
        if changed {
            self.inner.browser_save(&kept);
            self.inner.browser_send(&kept);
        }
        Ok(kept.json())
    }

    /// What the engine keeps of the browser's lists now (JSON; empty lists before anything came).
    pub fn browser_get(&self) -> Vec<u8> {
        let mut slot = self.inner.browser.lock().expect("browser");
        self.inner.browser_kept(&mut slot).json()
    }
}
