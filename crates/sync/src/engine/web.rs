//! Sharing a browser page with guests (0.48): the page's pictures and the guests' input, on top
//! of the sessions (see [`Live::WebShare`] and the variants after it).
//!
//! - The device with the page (the sharer) announces it to everyone with the notebook: its own
//!   devices and its guests. An own device passes the announcement on to its guests, so a
//!   tablet's page reaches the guests connected to the laptop.
//! - Pictures go only to those who asked ([`Live::WebWatch`]): guests showing the page, and own
//!   devices for their guests who do (they ask the sharer while one of theirs watches). Each
//!   picture goes on a QUIC stream of its own: per share one slot ([`watch`]) holds the newest
//!   picture, per watcher a task sends whatever is newest whenever the last one arrived. A slow
//!   watcher gets fewer pictures, never a queue, and a new one gets the newest at once.
//! - Input comes from guests with write rights only, for the share that is on; an own device
//!   passes it to the sharer as a relayed guest message ([`Live::Relay`]) and the sharer checks
//!   again (the guest's rights as its owner told it, the notebook, the share).

use super::*;
use n0te_core::webshare::{self, Page, WebInput};
use tokio::sync::watch;

/// The shares this engine knows (its own, and others' it shows or passes on) and the notebooks
/// whose shared page this app shows.
#[derive(Default)]
pub(super) struct WebState {
    shares: HashMap<String, Web>,
    app: HashSet<String>,
}

/// One notebook's shared page.
struct Web {
    id: u64,
    page: Page,
    by: String,
    /// Who shares: None this device, else the session it came from (an own device, or the owner
    /// when this device is a guest).
    from: Option<SessionKey>,
    /// The newest picture (an encoded [`Live::WebFrame`]).
    frame: watch::Sender<Option<Bytes>>,
    /// Who gets the pictures from here: the session and its sending task.
    watchers: HashMap<SessionKey, (Arc<Session>, tokio::task::JoinHandle<()>)>,
    /// `from` was asked for pictures.
    asked: bool,
    seq: u32,
}

impl Web {
    fn new(id: u64, page: Page, by: String, from: Option<SessionKey>) -> Web {
        Web { id, page, by, from, frame: watch::channel(None).0, watchers: HashMap::new(), asked: false, seq: 0 }
    }

    fn live(&self, nb: &str, on: bool) -> Live {
        Live::WebShare { notebook: nb.into(), id: self.id, on, url: self.page.url.clone(), title: self.page.title.clone(), w: self.page.w, h: self.page.h, by: self.by.clone() }
    }

    fn event(&self, device: String, nb: &str, on: bool) -> Event {
        Event::WebShare { device, notebook: nb.into(), id: self.id, on, url: self.page.url.clone(), title: self.page.title.clone(), w: self.page.w, h: self.page.h, by: self.by.clone() }
    }

    /// Pictures are wanted here: this app shows the page, or someone watches through us.
    fn wanted(&self, app: bool) -> bool {
        app || !self.watchers.is_empty()
    }

    /// What `from` must be told when wanting changed (or `again`: it is asked anew, e.g. after a
    /// reconnect it may not know of us): to whom and what.
    fn ask(&mut self, nb: &str, app: bool, again: bool) -> Option<(SessionKey, Live)> {
        let from = self.from.clone()?;
        let want = self.wanted(app);
        if want == self.asked && !(again && want) {
            return None;
        }
        self.asked = want;
        Some((from, Live::WebWatch { notebook: nb.into(), id: self.id, on: want }))
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        for (_, (_, task)) in self.watchers.drain() {
            task.abort();
        }
    }
}

/// A page shared in a notebook, as this engine knows it ([`Engine::web_shared`]).
#[derive(Debug, Clone, PartialEq)]
pub struct WebShared {
    pub notebook: String,
    pub id: u64,
    pub page: Page,
    pub by: String,
    /// This device shares it (else it shows or passes on another's).
    pub mine: bool,
    /// Sessions that get its pictures from here.
    pub watchers: usize,
}

impl Engine {
    /// Shares this device's browser page in `notebook` with the notebook's guests (also those
    /// connected to the own devices), or stops (None). Called again when its address, title or
    /// size changes: the same share goes on.
    pub fn web_share(&self, notebook: &str, page: Option<Page>) {
        let _rt = self.rt().enter();
        self.inner.web_share_here(notebook, page);
    }

    /// A picture of the page this device shares in `notebook` (JPEG, `w` × `h` px), for whoever
    /// watches it. False (dropped) when nothing is shared there or it is too large.
    pub fn web_frame(&self, notebook: &str, w: u32, h: u32, jpeg: Vec<u8>) -> bool {
        self.inner.web_frame_here(notebook, w, h, jpeg)
    }

    /// Whether this app shows the page shared in `notebook` (as a guest): its pictures come as
    /// [`Event::WebFrame`] then. Kept for the notebook while on, also while the owner is away.
    pub fn web_watch(&self, notebook: &str, on: bool) {
        self.inner.web_watch_here(notebook, on);
    }

    /// As a guest with write rights: input for the page shared in `notebook` (the owner checks
    /// again). False when it can't go: nothing shared, read only, the owner not connected.
    pub fn web_input(&self, notebook: &str, input: WebInput) -> bool {
        self.inner.web_input_here(notebook, input)
    }

    /// What is shared in `notebook`, as known here.
    pub fn web_shared(&self, notebook: &str) -> Option<WebShared> {
        let st = self.inner.web();
        st.shares.get(notebook).map(|w| WebShared { notebook: notebook.into(), id: w.id, page: w.page.clone(), by: w.by.clone(), mine: w.from.is_none(), watchers: w.watchers.len() })
    }
}

/// Sends the newest picture at once (a new watcher's first), then each newer one once the last
/// arrived; meanwhile newer ones replace each other.
async fn send_frames(s: Arc<Session>, mut rx: watch::Receiver<Option<Bytes>>) {
    let mut first = true;
    loop {
        if !first && rx.changed().await.is_err() {
            return;
        }
        first = false;
        let newest = { rx.borrow_and_update().clone() };
        let Some(bytes) = newest else { continue };
        if s.conn.close_reason().is_some() {
            return;
        }
        let _ = send_frame(&s.conn, &bytes).await;
    }
}

async fn send_frame(conn: &Connection, bytes: &[u8]) -> std::result::Result<(), ()> {
    let mut st = conn.open_uni().await.map_err(|_| ())?;
    // Behind the session's own stream (document updates, the laser's look).
    let _ = st.set_priority(-1);
    st.write_all(bytes).await.map_err(|_| ())?;
    st.finish().map_err(|_| ())?;
    // Until it arrived (its data acknowledged), so a slow link gets the next only then.
    let _ = tokio::time::timeout(Duration::from_secs(10), st.stopped()).await;
    Ok(())
}

/// Reads the pictures `s` sends on streams of their own (as long as the session runs). Only own
/// devices and the owner share; a guest's streams are refused unread.
pub(super) async fn read_frames(inner: Arc<Inner>, s: Arc<Session>) {
    while let Ok(mut r) = s.conn.accept_uni().await {
        if matches!(s.kind, Kind::Guest { .. }) {
            let _ = r.stop(0u32.into());
            continue;
        }
        let Ok(data) = r.read_to_end(webshare::MAX_FRAME + 4096).await else { continue };
        if let Ok(Live::WebFrame { notebook, id, seq, w, h, jpeg }) = proto::decode::<Live>(&data) {
            inner.on_web_frame(&s, notebook, id, seq, w, h, jpeg, data);
        }
    }
}

impl Inner {
    fn web(&self) -> std::sync::MutexGuard<'_, WebState> {
        self.web.lock().expect("web")
    }

    fn send_to_key(&self, key: &SessionKey, live: Live) {
        let s = self.sessions.lock().expect("sessions").get(key).cloned();
        if let Some(s) = s {
            s.send(Msg::Live(proto::encode(&live)));
        }
    }

    fn web_share_here(&self, nb: &str, page: Option<Page>) {
        let mut tell: Vec<(SessionKey, Live)> = Vec::new();
        let msg = {
            let mut st = self.web();
            match page {
                Some(p) => {
                    let (p, by) = (p.clean(), self.person_name());
                    // A new share; one passed on from elsewhere gives way (this device's own goes
                    // first), its watchers ask again when they hear of this one.
                    if !st.shares.get(nb).is_some_and(|w| w.from.is_none())
                        && let Some(old) = st.shares.insert(nb.to_string(), Web::new(rand::random::<u64>() | 1, p.clone(), by.clone(), None))
                        && old.asked
                        && let Some(k) = old.from.clone()
                    {
                        tell.push((k, Live::WebWatch { notebook: nb.into(), id: old.id, on: false }));
                    }
                    let w = st.shares.get_mut(nb).expect("just put");
                    w.page = p;
                    w.by = by;
                    w.live(nb, true)
                }
                None => match st.shares.get(nb) {
                    Some(w) if w.from.is_none() => {
                        let off = w.live(nb, false);
                        st.shares.remove(nb);
                        off
                    }
                    _ => return,
                },
            }
        };
        for (k, l) in tell {
            self.send_to_key(&k, l);
        }
        // To the own devices and guests with the notebook (never as a guest to its owner).
        self.send_message_to(nb, None, |k| !matches!(k, Kind::Host { .. }), msg);
    }

    fn web_frame_here(&self, nb: &str, w: u32, h: u32, jpeg: Vec<u8>) -> bool {
        if jpeg.len() > webshare::MAX_FRAME {
            return false;
        }
        let mut st = self.web();
        let Some(s) = st.shares.get_mut(nb).filter(|s| s.from.is_none()) else { return false };
        s.seq = s.seq.wrapping_add(1);
        let bytes = Bytes::from(proto::encode(&Live::WebFrame { notebook: nb.into(), id: s.id, seq: s.seq, w, h, jpeg }));
        s.frame.send_replace(Some(bytes));
        true
    }

    fn web_watch_here(&self, nb: &str, on: bool) {
        let ask = {
            let mut st = self.web();
            if on {
                st.app.insert(nb.to_string());
            } else {
                st.app.remove(nb);
            }
            st.shares.get_mut(nb).and_then(|w| w.ask(nb, on, false))
        };
        if let Some((k, l)) = ask {
            self.send_to_key(&k, l);
        }
    }

    fn web_input_here(&self, nb: &str, input: WebInput) -> bool {
        let (key, id) = {
            let st = self.web();
            match st.shares.get(nb) {
                Some(Web { from: Some(k), id, .. }) => (k.clone(), *id),
                _ => return false,
            }
        };
        let Some(s) = self.sessions.lock().expect("sessions").get(&key).cloned() else { return false };
        // Only as a guest with write rights (the owner checks again).
        let Kind::Host { role, .. } = &s.kind else { return false };
        if *role != Role::ReadWrite && !self.guest_ignores_role {
            return false;
        }
        s.send(Msg::Live(proto::encode(&Live::WebInput { notebook: nb.into(), id, input })));
        true
    }

    /// A share from an own device or (as a guest) the owner: on, changed or off.
    pub(super) fn on_web_share(&self, s: &Arc<Session>, nb: String, id: u64, on: bool, page: Page, by: String) {
        let key = s.key();
        let page = page.clean();
        let by: String = by.chars().filter(|c| !c.is_control()).take(64).collect();
        let mut tell: Vec<(SessionKey, Live)> = Vec::new();
        let (event, forward) = {
            let mut st = self.web();
            let WebState { shares, app } = &mut *st;
            let app = app.contains(&nb);
            let (mine, same) = match shares.get(&nb) {
                Some(w) => (w.from.is_none(), w.from.as_ref() == Some(&key) && w.id == id),
                None => (false, false),
            };
            // This device shares its own page there: that one goes first.
            if mine {
                return;
            }
            if on {
                if !same {
                    if let Some(old) = shares.remove(&nb)
                        && old.asked
                        && let Some(k) = old.from.clone()
                    {
                        tell.push((k, Live::WebWatch { notebook: nb.clone(), id: old.id, on: false }));
                    }
                    shares.insert(nb.clone(), Web::new(id, page.clone(), by.clone(), Some(key.clone())));
                }
                let w = shares.get_mut(&nb).expect("just put");
                w.page = page;
                w.by = by;
                // Asked again each time it is announced while wanted: after a reconnect the
                // sharer may not know of us.
                tell.extend(w.ask(&nb, app, true));
                (w.event(s.id(), &nb, true), w.live(&nb, true))
            } else {
                // Only the one it came from ends it.
                if !same {
                    return;
                }
                let w = shares.remove(&nb).expect("there");
                (w.event(s.id(), &nb, false), w.live(&nb, false))
            }
        };
        for (k, l) in tell {
            self.send_to_key(&k, l);
        }
        (self.emit)(event);
        // An own device's page goes on to our guests with the notebook.
        if s.kind == Kind::Own {
            self.send_message_to(&nb, None, |k| matches!(k, Kind::Guest { .. }), forward);
        }
    }

    /// A guest (any rights) or an own device (for its guests) wants the pictures, or no longer.
    pub(super) fn on_web_watch(&self, s: &Arc<Session>, nb: String, id: u64, on: bool) {
        let key = s.key();
        let ask = {
            let mut st = self.web();
            let app = st.app.contains(&nb);
            let Some(w) = st.shares.get_mut(&nb) else { return };
            // Not for another share, never back to where it comes from.
            if w.id != id || w.from.as_ref() == Some(&key) {
                return;
            }
            if on {
                // A new connection of the same peer (or a first): a task for it.
                if !w.watchers.get(&key).is_some_and(|(old, _)| Arc::ptr_eq(old, s)) {
                    let task = tokio::spawn(send_frames(s.clone(), w.frame.subscribe()));
                    if let Some((_, old)) = w.watchers.insert(key, (s.clone(), task)) {
                        old.abort();
                    }
                }
            } else if let Some((_, task)) = w.watchers.remove(&key) {
                task.abort();
            }
            w.ask(&nb, app, false)
        };
        if let Some((k, l)) = ask {
            self.send_to_key(&k, l);
        }
    }

    /// A picture from the sharer (or from the own device / owner that passes it on).
    #[allow(clippy::too_many_arguments)]
    fn on_web_frame(&self, s: &Arc<Session>, nb: String, id: u64, seq: u32, w: u32, h: u32, jpeg: Vec<u8>, data: Vec<u8>) {
        let key = s.key();
        let app = {
            let st = self.web();
            let Some(sh) = st.shares.get(&nb) else { return };
            if sh.from.as_ref() != Some(&key) || sh.id != id || !s.kind.covers(&nb) {
                return;
            }
            // The newest, for those watching through us (and the next one to come).
            sh.frame.send_replace(Some(Bytes::from(data)));
            st.app.contains(&nb)
        };
        if app {
            (self.emit)(Event::WebFrame { notebook: nb, id, seq, w, h, jpeg });
        }
    }

    /// A guest's input: only with write rights, for the share that is on; to the app if this
    /// device shares, else to the own device that does.
    pub(super) fn on_web_input(&self, s: &Arc<Session>, nb: String, id: u64, input: WebInput) {
        let Kind::Guest { role: Role::ReadWrite, .. } = &s.kind else { return };
        let (from, page) = {
            let st = self.web();
            match st.shares.get(&nb) {
                Some(w) if w.id == id => (w.from.clone(), w.page.clone()),
                _ => return,
            }
        };
        let Some(input) = webshare::for_guest(input, page.w, page.h) else { return };
        match from {
            None => (self.emit)(Event::WebInput { notebook: nb, guest: s.id(), input }),
            Some(k) if k.1.is_none() => self.send_to_key(&k, Live::Relay { guest: s.id(), live: proto::encode(&Live::WebInput { notebook: nb, id, input }) }),
            Some(_) => {}
        }
    }

    /// A guest's input passed on by an own device: only from a guest of it with write rights in
    /// this notebook (as the own device told us), for this device's share.
    pub(super) fn on_relayed_web_input(&self, s: &Arc<Session>, guest: String, nb: String, id: u64, input: WebInput) {
        let may = self.remote.lock().expect("remote").get(&s.peer).is_some_and(|(g, _)| g.iter().any(|x| x.device == guest && x.notebook == nb && x.write));
        if !may {
            return;
        }
        let page = {
            let st = self.web();
            match st.shares.get(&nb) {
                Some(w) if w.from.is_none() && w.id == id => w.page.clone(),
                _ => return,
            }
        };
        if let Some(input) = webshare::for_guest(input, page.w, page.h) {
            (self.emit)(Event::WebInput { notebook: nb, guest, input });
        }
    }

    /// A session began: what is shared goes to it (own devices: this device's own shares, never
    /// one passed on; guests: what is shared in their notebook). A watcher of the same peer's
    /// earlier connection is stale (it sends into the old one): it goes.
    pub(super) fn web_session_started(&self, s: &Arc<Session>) {
        let key = s.key();
        let msgs: Vec<Live> = {
            let mut st = self.web();
            for w in st.shares.values_mut() {
                if w.watchers.get(&key).is_some_and(|(old, _)| !Arc::ptr_eq(old, s))
                    && let Some((_, task)) = w.watchers.remove(&key)
                {
                    task.abort();
                }
            }
            st.shares
                .iter()
                .filter(|(nb, w)| match &s.kind {
                    Kind::Own => w.from.is_none(),
                    Kind::Guest { notebook, .. } => notebook == *nb,
                    Kind::Host { .. } => false,
                })
                .map(|(nb, w)| w.live(nb, true))
                .collect()
        };
        for l in msgs {
            s.send(Msg::Live(proto::encode(&l)));
        }
    }

    /// A session ended: it watches nothing any more, and what it shared (or passed on) ends
    /// here and for our guests.
    pub(super) fn web_session_ended(&self, s: &Arc<Session>) {
        let key = s.key();
        let mut tell: Vec<(SessionKey, Live)> = Vec::new();
        let mut gone: Vec<(String, Event, Live)> = Vec::new();
        {
            let mut st = self.web();
            let WebState { shares, app } = &mut *st;
            let ended: Vec<String> = shares.iter().filter(|(_, w)| w.from.as_ref() == Some(&key)).map(|(nb, _)| nb.clone()).collect();
            for nb in ended {
                if let Some(w) = shares.remove(&nb) {
                    gone.push((nb.clone(), w.event(s.id(), &nb, false), w.live(&nb, false)));
                }
            }
            for (nb, w) in shares.iter_mut() {
                if let Some((_, task)) = w.watchers.remove(&key) {
                    task.abort();
                }
                tell.extend(w.ask(nb, app.contains(nb), false));
            }
        }
        for (k, l) in tell {
            self.send_to_key(&k, l);
        }
        for (nb, event, live) in gone {
            (self.emit)(event);
            if s.kind == Kind::Own {
                self.send_message_to(&nb, None, |k| matches!(k, Kind::Guest { .. }), live);
            }
        }
    }
}
