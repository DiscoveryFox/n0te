//! Sharing a browser page with guests (0.48): the page's pictures and the guests' input, on top
//! of the sessions (see [`Live::WebShare`] and the variants after it).
//!
//! - The device with the page (the sharer) announces it to everyone with the notebook: its own
//!   devices and its guests. An own device passes the announcement on to its guests, so a
//!   tablet's page reaches the guests connected to the laptop.
//! - Pictures go only to those who asked ([`Live::WebWatch`]): guests showing the page, and own
//!   devices for their guests who do (they ask the sharer while one of theirs watches). Each
//!   picture goes on a QUIC stream of its own: per share one slot ([`watch`]) holds the newest
//!   picture, per watcher a task sends whatever is newest whenever fewer than two are on their
//!   way. A slow watcher gets fewer pictures, never a queue, and a new one gets the newest at once.
//! - A watcher's task lives as long as its session: watching on and off only flips a switch, and
//!   a picture already sent to that peer is never sent again (toggling can't force pictures).
//!   Toggles of one peer apply at most once a second; an own device stops asking the sharer only
//!   after [`UNASK`] without anyone watching through it (guests closing and opening their panes
//!   flip nothing upstream).
//! - Input comes from guests with write rights only, for the share that is on, at most
//!   `webshare::INPUTS_PER_S` inputs and `CHARS_PER_S` characters a second per guest; an own
//!   device passes it to the sharer as a relayed guest message ([`Live::Relay`]) and the sharer
//!   checks again (the guest's rights as its owner told it, the notebook, the share, the rate).
//! - Marks (0.50, [`Live::WebMark`]) go the way of input: from guests with write rights, for the
//!   share that is on, counted against the same allowance, made safe with core
//!   `webmark::for_guest`; the sharer's app puts them into the page.

use super::*;
use n0te_core::webmark::{self, WebMark};
use n0te_core::webshare::{self, Page, Tile, WebInput};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::Instant;
use tokio::sync::watch;

/// Toggles of one peer's watching apply at most this often.
const TOGGLE: Duration = Duration::from_secs(1);
/// An own device tells the sharer it wants no more pictures only after nobody watched through it
/// this long.
const UNASK: Duration = Duration::from_secs(10);

/// The shares this engine knows (its own, and others' it shows or passes on), the notebooks
/// whose shared page this app shows, guests' input allowances.
#[derive(Default)]
pub(super) struct WebState {
    shares: HashMap<String, Web>,
    app: HashSet<String>,
    /// By guest id: how much input it may still send ([`webshare::Allowance`]).
    allowances: HashMap<String, webshare::Allowance>,
    /// The engine, for timers (known once a session started: only sessions need them).
    me: std::sync::Weak<Inner>,
}

/// One peer that gets the pictures from here.
struct Watcher {
    session: Arc<Session>,
    /// Watching (pictures go) or not (the task waits).
    on: watch::Sender<bool>,
    /// It takes changed parts ([`Live::WebTake`]), else whole pictures only.
    tiles: watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
    /// When a toggle was last applied; one that came sooner waits here and applies later.
    toggled: Instant,
    pending: Option<bool>,
}

/// One notebook's shared page.
struct Web {
    id: u64,
    page: Page,
    by: String,
    /// Who shares: None this device, else the session it came from (an own device, or the owner
    /// when this device is a guest).
    from: Option<SessionKey>,
    /// The pictures a watcher may need: the newest whole one and the changed parts after it.
    frame: watch::Sender<Arc<Chain>>,
    /// The newest whole picture's size (changed parts must fit it).
    key_size: (u32, u32),
    /// What the app was last told: whole pictures only ([`Event::WebWhole`]).
    whole: bool,
    /// Peers that said they take changed parts ([`Live::WebTake`], before or after watching).
    takes: HashSet<SessionKey>,
    watchers: HashMap<SessionKey, Watcher>,
    /// `from` was asked for pictures.
    asked: bool,
    /// Since when nobody wants pictures (an own device asking for its guests waits [`UNASK`]).
    unask_since: Option<Instant>,
    seq: u32,
    /// Pictures sent from here (tests and the service's `web-json`).
    sent: Arc<AtomicU64>,
    /// Its state for viewers (guests may type, whose field, who typed): see [`Live::WebState`].
    state: Option<(bool, String, String)>,
}

/// What a share's watchers may need: the newest whole picture and the changed parts after it,
/// in order (each painted over the one before).
#[derive(Default)]
struct Chain {
    /// The newest whole picture: its number and the encoded [`Live::WebFrame`].
    key: Option<(u32, Bytes)>,
    /// Changed parts after it: their number and the encoded [`Live::WebTiles`].
    after: Vec<(u32, Bytes)>,
}

/// Changed parts after a whole picture at most (then the next one goes whole).
const MAX_AFTER: usize = 240;

impl Chain {
    fn newest(&self) -> Option<u32> {
        self.after.last().map(|a| a.0).or(self.key.as_ref().map(|k| k.0))
    }

    /// What a watcher that has picture `had` needs now, and what it has then: changed parts
    /// since `had` when it takes them (`tiles`) and `had` is in the chain, else the whole one
    /// (and, taking them, the parts after it). Nothing when it is up to date.
    fn for_watcher(&self, had: Option<u32>, tiles: bool) -> (Vec<Bytes>, Option<u32>) {
        let Some((kseq, key)) = &self.key else { return (Vec::new(), had) };
        if !tiles {
            return if had == Some(*kseq) { (Vec::new(), had) } else { (vec![key.clone()], Some(*kseq)) };
        }
        let newest = self.newest();
        if had == newest {
            return (Vec::new(), had);
        }
        let from = match had {
            Some(h) if h == *kseq => Some(0),
            Some(h) => self.after.iter().position(|a| a.0 == h).map(|i| i + 1),
            None => None,
        };
        match from {
            Some(i) => (self.after[i..].iter().map(|a| a.1.clone()).collect(), newest),
            None => (std::iter::once(key.clone()).chain(self.after.iter().map(|a| a.1.clone())).collect(), newest),
        }
    }
}

/// What is left to do once the lock is let go.
enum Todo {
    Send(SessionKey, Live),
    Later(Duration, Later),
}

/// A timer's job.
enum Later {
    /// Whether `from` must be told now that nobody wants pictures.
    Recheck { nb: String, id: u64 },
    /// A peer's toggle that came too soon.
    Toggle { nb: String, id: u64, key: SessionKey },
}

impl Web {
    fn new(id: u64, page: Page, by: String, from: Option<SessionKey>) -> Web {
        Web { id, page, by, from, frame: watch::channel(Arc::new(Chain::default())).0, key_size: (0, 0), whole: false, takes: HashSet::new(), watchers: HashMap::new(), asked: false, unask_since: None, seq: 0, sent: Arc::new(AtomicU64::new(0)), state: None }
    }

    fn state_live(&self, nb: &str) -> Option<Live> {
        self.state.as_ref().map(|(typing, field, typist)| Live::WebState { notebook: nb.into(), id: self.id, typing: *typing, field: field.clone(), typist: typist.clone() })
    }

    fn live(&self, nb: &str, on: bool) -> Live {
        Live::WebShare { notebook: nb.into(), id: self.id, on, url: self.page.url.clone(), title: self.page.title.clone(), w: self.page.w, h: self.page.h, by: self.by.clone() }
    }

    fn event(&self, device: String, nb: &str, on: bool) -> Event {
        Event::WebShare { device, notebook: nb.into(), id: self.id, on, url: self.page.url.clone(), title: self.page.title.clone(), w: self.page.w, h: self.page.h, by: self.by.clone() }
    }

    fn watching(&self) -> usize {
        self.watchers.values().filter(|w| *w.on.borrow()).count()
    }

    /// Someone watching takes no changed parts: whole pictures only.
    fn wants_whole(&self) -> bool {
        self.watchers.values().any(|w| *w.on.borrow() && !*w.tiles.borrow())
    }

    /// Pictures are wanted here: this app shows the page, or someone watches through us.
    fn wanted(&self, app: bool) -> bool {
        app || self.watching() > 0
    }

    /// Tells `from` what it must hear when wanting changed (or `again`: it is asked anew, e.g.
    /// after a reconnect it may not know of us). An own device that passes pictures on to its
    /// guests stops asking only after [`UNASK`].
    fn ask(&mut self, nb: &str, app: bool, again: bool, todo: &mut Vec<Todo>) {
        let Some(from) = self.from.clone() else { return };
        let id = self.id;
        let watch = |on: bool| Live::WebWatch { notebook: nb.into(), id, on };
        if self.wanted(app) {
            self.unask_since = None;
            if !self.asked || again {
                self.asked = true;
                // As a guest (this app shows it): changed parts are fine (said first, so the
                // sharer never sends whole ones for nothing). An own device passing pictures on
                // asks for whole ones (its guests may be older).
                if from.1.is_some() {
                    todo.push(Todo::Send(from.clone(), Live::WebTake { notebook: nb.into(), id, tiles: true }));
                }
                todo.push(Todo::Send(from, watch(true)));
            }
            return;
        }
        if !self.asked {
            return;
        }
        // As a guest (the owner shares): no more at once. As an own device: after a while.
        let relay = from.1.is_none();
        let now = Instant::now();
        match self.unask_since {
            _ if !relay => {}
            None => {
                self.unask_since = Some(now);
                todo.push(Todo::Later(UNASK, Later::Recheck { nb: nb.into(), id: self.id }));
                return;
            }
            Some(t) if now.duration_since(t) < UNASK => return,
            Some(_) => {}
        }
        self.asked = false;
        self.unask_since = None;
        todo.push(Todo::Send(from, watch(false)));
    }

    /// Ends a watcher (when it is this session's).
    fn drop_watcher(&mut self, key: &SessionKey, s: &Arc<Session>) {
        if self.watchers.get(key).is_some_and(|w| Arc::ptr_eq(&w.session, s))
            && let Some(w) = self.watchers.remove(key)
        {
            w.task.abort();
        }
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        for (_, w) in self.watchers.drain() {
            w.task.abort();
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
    /// Sessions that get its pictures from here (watching right now).
    pub watchers: usize,
    /// Pictures sent from here so far.
    pub frames_sent: u64,
}

/// A device id or a name as a share's state carries it: no control characters, 64 at most.
fn clean_word(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(64).collect()
}

/// A steady clock in ms (the guests' input allowances).
fn now_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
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

    /// Only the changed parts of the next picture of the page this device shares in `notebook`
    /// (`tiles` over the last picture, `w` × `h` px as it was). False (dropped: send it whole)
    /// when there is no whole picture of that size before it or too many parts came since.
    pub fn web_tiles(&self, notebook: &str, w: u32, h: u32, tiles: Vec<Tile>) -> bool {
        self.inner.web_tiles_here(notebook, w, h, tiles)
    }

    /// Whether this app shows the page shared in `notebook` (as a guest): its pictures come as
    /// [`Event::WebFrame`] then (the newest one here at once). Kept for the notebook while on,
    /// also while the owner is away.
    pub fn web_watch(&self, notebook: &str, on: bool) {
        let _rt = self.rt().enter();
        self.inner.web_watch_here(notebook, on);
    }

    /// As a guest with write rights: input for the page shared in `notebook` (the owner checks
    /// again). False when it can't go: nothing shared, read only, the owner not connected.
    pub fn web_input(&self, notebook: &str, input: WebInput) -> bool {
        self.inner.web_input_here(notebook, input)
    }

    /// As a guest with write rights: a mark on the page shared in `notebook` (the owner checks
    /// again). False when it can't go: nothing shared, read only, the owner not connected.
    pub fn web_mark(&self, notebook: &str, mark: WebMark) -> bool {
        self.inner.web_mark_here(notebook, mark)
    }

    /// The state of the page this device shares in `notebook` for its viewers (only when it
    /// changed): guests may type (`typing`), whose tap focused a field (`field`, a guest's device
    /// id, "" none), who typed a moment ago (`typist`, a name, "" no one).
    pub fn web_state(&self, notebook: &str, typing: bool, field: &str, typist: &str) {
        let _rt = self.rt().enter();
        self.inner.web_state_here(notebook, typing, field, typist);
    }

    /// The state of the page shared in `notebook` as known here (guests may type, field, typist).
    pub fn web_state_of(&self, notebook: &str) -> Option<(bool, String, String)> {
        self.inner.web().shares.get(notebook).and_then(|w| w.state.clone())
    }

    /// What is shared in `notebook`, as known here.
    pub fn web_shared(&self, notebook: &str) -> Option<WebShared> {
        let st = self.inner.web();
        st.shares.get(notebook).map(|w| WebShared {
            notebook: notebook.into(),
            id: w.id,
            page: w.page.clone(),
            by: w.by.clone(),
            mine: w.from.is_none(),
            watchers: w.watching(),
            frames_sent: w.sent.load(AtomicOrdering::Relaxed),
        })
    }
}

/// Pictures on their way to one watcher at most (sent, not yet acknowledged): the next goes
/// while the last is still arriving, so a picture doesn't wait a round trip (0.48: one).
const IN_FLIGHT: usize = 2;

/// Sends a watcher what it needs whenever it watches ([`Chain::for_watcher`]): the newest
/// picture at once when it starts (whole, and the changed parts after it if it takes them), then
/// each change as soon as fewer than [`IN_FLIGHT`] pictures are on their way (meanwhile newer
/// whole ones replace each other; changed parts all go, in order). Watching off and on again
/// sends nothing it had. Each on a stream of its own, opened one after another.
async fn send_frames(s: Arc<Session>, mut frames: watch::Receiver<Arc<Chain>>, mut on: watch::Receiver<bool>, mut tiles: watch::Receiver<bool>, count: Arc<AtomicU64>) {
    let mut had: Option<u32> = None;
    let room = Arc::new(tokio::sync::Semaphore::new(IN_FLIGHT));
    loop {
        let watching = { *on.borrow_and_update() };
        tiles.borrow_and_update();
        if watching {
            let Ok(permit) = room.clone().acquire_owned().await else { return };
            // What is needed now (newer pictures may have come while waiting for room).
            let takes = *tiles.borrow();
            let (todo, next) = { frames.borrow_and_update().for_watcher(had, takes) };
            if !todo.is_empty() {
                if s.conn.close_reason().is_some() {
                    return;
                }
                let mut permit = Some(permit);
                for bytes in todo {
                    let p = match permit.take() {
                        Some(p) => p,
                        None => match room.clone().acquire_owned().await {
                            Ok(p) => p,
                            Err(_) => return,
                        },
                    };
                    match send_frame(&s.conn, &bytes).await {
                        Ok(st) => {
                            count.fetch_add(1, AtomicOrdering::Relaxed);
                            // Room again once it arrived (its data acknowledged), or after a while.
                            tokio::spawn(async move {
                                let _ = tokio::time::timeout(Duration::from_secs(10), st.stopped()).await;
                                drop(p);
                            });
                        }
                        Err(()) => drop(p),
                    }
                }
                had = next;
                continue;
            }
            had = next;
        }
        tokio::select! {
            r = frames.changed() => if r.is_err() { return },
            r = on.changed() => if r.is_err() { return },
            r = tiles.changed() => if r.is_err() { return },
        }
    }
}

/// Opens a stream for a picture and writes it (finished); the stream, to wait for its arrival.
async fn send_frame(conn: &Connection, bytes: &[u8]) -> std::result::Result<iroh::endpoint::SendStream, ()> {
    let mut st = conn.open_uni().await.map_err(|_| ())?;
    // Behind the session's own stream (document updates, the laser's look).
    let _ = st.set_priority(-1);
    st.write_all(bytes).await.map_err(|_| ())?;
    st.finish().map_err(|_| ())?;
    Ok(st)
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
        match proto::decode::<Live>(&data) {
            Ok(Live::WebFrame { notebook, id, seq, w, h, jpeg }) => inner.on_web_frame(&s, notebook, id, seq, w, h, jpeg, data),
            Ok(Live::WebTiles { notebook, id, seq, base, w, h, tiles }) => inner.on_web_tiles(&s, notebook, id, seq, base, w, h, tiles, data),
            _ => {}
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

    /// Does what was left to do (outside the lock): messages, and timers on the engine's runtime.
    fn web_todo(&self, todo: Vec<Todo>) {
        for t in todo {
            match t {
                Todo::Send(k, l) => self.send_to_key(&k, l),
                Todo::Later(after, what) => {
                    let me = self.web().me.clone();
                    if let Ok(rt) = tokio::runtime::Handle::try_current() {
                        rt.spawn(async move {
                            tokio::time::sleep(after).await;
                            if let Some(inner) = me.upgrade() {
                                inner.web_later(what);
                            }
                        });
                    }
                }
            }
        }
    }

    fn web_later(&self, what: Later) {
        let mut todo = Vec::new();
        {
            let mut st = self.web();
            let WebState { shares, app, .. } = &mut *st;
            match what {
                Later::Recheck { nb, id } => {
                    if let Some(w) = shares.get_mut(&nb).filter(|w| w.id == id) {
                        w.ask(&nb, app.contains(&nb), false, &mut todo);
                    }
                }
                Later::Toggle { nb, id, key } => {
                    if let Some(w) = shares.get_mut(&nb).filter(|w| w.id == id) {
                        if let Some(x) = w.watchers.get_mut(&key)
                            && let Some(on) = x.pending.take()
                        {
                            x.on.send_replace(on);
                            x.toggled = Instant::now();
                        }
                        w.ask(&nb, app.contains(&nb), false, &mut todo);
                    }
                }
            }
        }
        self.web_todo(todo);
        self.tell_whole();
    }

    /// Whether a guest may send `input` now (its allowance); takes its share if so.
    fn web_allow(&self, guest: &str, input: &WebInput) -> bool {
        let now = now_ms();
        let mut st = self.web();
        if st.allowances.len() > 1024 && !st.allowances.contains_key(guest) {
            st.allowances.clear();
        }
        st.allowances.entry(guest.to_string()).or_insert_with(|| webshare::Allowance::new(now)).take(input, now)
    }

    /// Whether a guest may send a mark now (it counts as an input of its allowance).
    fn web_allow_one(&self, guest: &str) -> bool {
        let now = now_ms();
        let mut st = self.web();
        if st.allowances.len() > 1024 && !st.allowances.contains_key(guest) {
            st.allowances.clear();
        }
        st.allowances.entry(guest.to_string()).or_insert_with(|| webshare::Allowance::new(now)).take_one(now)
    }

    fn web_share_here(&self, nb: &str, page: Option<Page>) {
        let mut todo: Vec<Todo> = Vec::new();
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
                        todo.push(Todo::Send(k, Live::WebWatch { notebook: nb.into(), id: old.id, on: false }));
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
        self.web_todo(todo);
        // To the own devices and guests with the notebook (never as a guest to its owner).
        self.send_message_to(nb, None, |k| !matches!(k, Kind::Host { .. }), msg);
    }

    fn web_state_here(&self, nb: &str, typing: bool, field: &str, typist: &str) {
        let msg = {
            let mut st = self.web();
            let Some(w) = st.shares.get_mut(nb).filter(|w| w.from.is_none()) else { return };
            let next = (typing, clean_word(field), clean_word(typist));
            if w.state.as_ref() == Some(&next) {
                return;
            }
            w.state = Some(next);
            w.state_live(nb)
        };
        if let Some(msg) = msg {
            self.send_message_to(nb, None, |k| !matches!(k, Kind::Host { .. }), msg);
        }
    }

    /// A share's state from where it comes (an own device, or the owner): kept, to the app, and
    /// from an own device on to our guests.
    pub(super) fn on_web_state(&self, s: &Arc<Session>, nb: String, id: u64, typing: bool, field: String, typist: String) {
        let key = s.key();
        let (field, typist) = (clean_word(&field), clean_word(&typist));
        {
            let mut st = self.web();
            let Some(w) = st.shares.get_mut(&nb).filter(|w| w.from.as_ref() == Some(&key) && w.id == id) else { return };
            w.state = Some((typing, field.clone(), typist.clone()));
        }
        (self.emit)(Event::WebState { notebook: nb.clone(), id, typing, field: field.clone(), typist: typist.clone() });
        if s.kind == Kind::Own {
            self.send_message_to(&nb, None, |k| matches!(k, Kind::Guest { .. }), Live::WebState { notebook: nb.clone(), id, typing, field, typist });
        }
    }

    fn web_frame_here(&self, nb: &str, w: u32, h: u32, jpeg: Vec<u8>) -> bool {
        if jpeg.len() > webshare::MAX_FRAME {
            return false;
        }
        let mut st = self.web();
        let Some(s) = st.shares.get_mut(nb).filter(|s| s.from.is_none()) else { return false };
        s.seq = s.seq.wrapping_add(1).max(1);
        let bytes = Bytes::from(proto::encode(&Live::WebFrame { notebook: nb.into(), id: s.id, seq: s.seq, w, h, jpeg }));
        s.key_size = (w, h);
        s.frame.send_replace(Arc::new(Chain { key: Some((s.seq, bytes)), after: Vec::new() }));
        true
    }

    fn web_tiles_here(&self, nb: &str, w: u32, h: u32, tiles: Vec<Tile>) -> bool {
        if tiles.iter().map(|t| t.jpeg.len()).sum::<usize>() > webshare::MAX_FRAME || !webshare::tiles_ok(&tiles, w, h) {
            return false;
        }
        let mut st = self.web();
        let Some(s) = st.shares.get_mut(nb).filter(|s| s.from.is_none()) else { return false };
        let chain = s.frame.borrow().clone();
        let Some(base) = chain.newest().filter(|_| s.key_size == (w, h) && chain.after.len() < MAX_AFTER) else { return false };
        s.seq = s.seq.wrapping_add(1).max(1);
        let bytes = Bytes::from(proto::encode(&Live::WebTiles { notebook: nb.into(), id: s.id, seq: s.seq, base, w, h, tiles }));
        let mut after = chain.after.clone();
        after.push((s.seq, bytes));
        s.frame.send_replace(Arc::new(Chain { key: chain.key.clone(), after }));
        true
    }

    fn web_watch_here(&self, nb: &str, on: bool) {
        let mut todo = Vec::new();
        let cached = {
            let mut st = self.web();
            if on {
                st.app.insert(nb.to_string());
            } else {
                st.app.remove(nb);
            }
            match st.shares.get_mut(nb) {
                Some(w) => {
                    w.ask(nb, on, false, &mut todo);
                    // Shown again: the newest picture here at once (the owner doesn't send one
                    // it sent before): the whole one and the changed parts after it.
                    if on && w.from.is_some() { w.frame.borrow().for_watcher(None, true).0 } else { Vec::new() }
                }
                None => Vec::new(),
            }
        };
        self.web_todo(todo);
        for bytes in cached {
            match proto::decode::<Live>(&bytes) {
                Ok(Live::WebFrame { notebook, id, seq, w, h, jpeg }) => (self.emit)(Event::WebFrame { notebook, id, seq, w, h, jpeg }),
                Ok(Live::WebTiles { notebook, id, seq, base, w, h, tiles }) => (self.emit)(Event::WebTiles { notebook, id, seq, base, w, h, tiles }),
                _ => {}
            }
        }
    }

    fn web_input_here(&self, nb: &str, input: WebInput) -> bool {
        self.to_sharer(nb, |nb, id| Live::WebInput { notebook: nb.into(), id, input })
    }

    fn web_mark_here(&self, nb: &str, mark: WebMark) -> bool {
        self.to_sharer(nb, |nb, id| Live::WebMark { notebook: nb.into(), id, mark })
    }

    /// As a guest with write rights: `live` (made for the share's id) to the owner of the page
    /// shared in `nb`. False when it can't go.
    fn to_sharer(&self, nb: &str, live: impl FnOnce(&str, u64) -> Live) -> bool {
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
        s.send(Msg::Live(proto::encode(&live(nb, id))));
        true
    }

    /// A share from an own device or (as a guest) the owner: on, changed or off.
    pub(super) fn on_web_share(&self, s: &Arc<Session>, nb: String, id: u64, on: bool, page: Page, by: String) {
        let key = s.key();
        let page = page.clean();
        let by: String = by.chars().filter(|c| !c.is_control()).take(64).collect();
        let mut todo: Vec<Todo> = Vec::new();
        let (event, forward) = {
            let mut st = self.web();
            let WebState { shares, app, .. } = &mut *st;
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
                        todo.push(Todo::Send(k, Live::WebWatch { notebook: nb.clone(), id: old.id, on: false }));
                    }
                    shares.insert(nb.clone(), Web::new(id, page.clone(), by.clone(), Some(key.clone())));
                }
                let w = shares.get_mut(&nb).expect("just put");
                w.page = page;
                w.by = by;
                // Asked again each time it is announced while wanted: after a reconnect the
                // sharer may not know of us.
                w.ask(&nb, app, true, &mut todo);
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
        self.web_todo(todo);
        (self.emit)(event);
        // An own device's page goes on to our guests with the notebook.
        if s.kind == Kind::Own {
            self.send_message_to(&nb, None, |k| matches!(k, Kind::Guest { .. }), forward);
        }
    }

    /// A guest (any rights) or an own device (for its guests) wants the pictures, or no longer.
    /// A peer's watcher lives with its session: on and off only flip its switch, at most once a
    /// second (a sooner toggle applies a second after the last).
    pub(super) fn on_web_watch(&self, s: &Arc<Session>, nb: String, id: u64, on: bool) {
        let key = s.key();
        let mut todo = Vec::new();
        {
            let mut st = self.web();
            let WebState { shares, app, .. } = &mut *st;
            let app = app.contains(&nb);
            let Some(w) = shares.get_mut(&nb) else { return };
            // Not for another share, never back to where it comes from.
            if w.id != id || w.from.as_ref() == Some(&key) {
                return;
            }
            let now = Instant::now();
            match w.watchers.get_mut(&key) {
                Some(x) if Arc::ptr_eq(&x.session, s) => {
                    let since = now.duration_since(x.toggled);
                    if since >= TOGGLE && x.pending.is_none() {
                        x.on.send_replace(on);
                        x.toggled = now;
                    } else {
                        if x.pending.is_none() {
                            todo.push(Todo::Later(TOGGLE.saturating_sub(since), Later::Toggle { nb: nb.clone(), id, key: key.clone() }));
                        }
                        x.pending = Some(on);
                    }
                }
                // A first watch (or the peer's new connection): its watcher and task.
                _ if on => {
                    let (tx, rx) = watch::channel(true);
                    let (tiles, tiles_rx) = watch::channel(w.takes.contains(&key));
                    let task = tokio::spawn(send_frames(s.clone(), w.frame.subscribe(), rx, tiles_rx, w.sent.clone()));
                    if let Some(old) = w.watchers.insert(key.clone(), Watcher { session: s.clone(), on: tx, tiles, task, toggled: now, pending: None }) {
                        old.task.abort();
                    }
                }
                _ => {}
            }
            w.ask(&nb, app, false, &mut todo);
        }
        self.web_todo(todo);
        self.tell_whole();
    }

    /// A guest watching takes changed parts (or not).
    pub(super) fn on_web_take(&self, s: &Arc<Session>, nb: String, id: u64, tiles: bool) {
        {
            let mut st = self.web();
            let Some(w) = st.shares.get_mut(&nb).filter(|w| w.id == id) else { return };
            if tiles {
                w.takes.insert(s.key());
            } else {
                w.takes.remove(&s.key());
            }
            if let Some(x) = w.watchers.get(&s.key()).filter(|x| Arc::ptr_eq(&x.session, s)) {
                x.tiles.send_replace(tiles);
            }
        }
        self.tell_whole();
    }

    /// Tells the app when its shares' watchers need whole pictures only, or no longer
    /// ([`Event::WebWhole`]).
    fn tell_whole(&self) {
        let mut out = Vec::new();
        {
            let mut st = self.web();
            for (nb, w) in st.shares.iter_mut().filter(|(_, w)| w.from.is_none()) {
                let whole = w.wants_whole();
                if whole != w.whole {
                    w.whole = whole;
                    out.push(Event::WebWhole { notebook: nb.clone(), on: whole });
                }
            }
        }
        for e in out {
            (self.emit)(e);
        }
    }

    /// Changed parts from the sharer (as a guest; own devices ask for whole pictures): kept on
    /// the picture they belong to, to the app while it shows the page.
    #[allow(clippy::too_many_arguments)]
    fn on_web_tiles(&self, s: &Arc<Session>, nb: String, id: u64, seq: u32, base: u32, w: u32, h: u32, tiles: Vec<Tile>, data: Vec<u8>) {
        let key = s.key();
        if !webshare::frame_ok(w, h, data.len()) || !webshare::tiles_ok(&tiles, w, h) {
            return;
        }
        let app = {
            let st = self.web();
            let Some(sh) = st.shares.get(&nb) else { return };
            if sh.from.as_ref() != Some(&key) || sh.id != id || !s.kind.covers(&nb) {
                return;
            }
            let chain = sh.frame.borrow().clone();
            // Only on the picture it belongs to (the next whole one sets things right).
            if chain.newest() != Some(base) || chain.after.len() >= MAX_AFTER {
                return;
            }
            let mut after = chain.after.clone();
            after.push((seq, Bytes::from(data)));
            sh.frame.send_replace(Arc::new(Chain { key: chain.key.clone(), after }));
            st.app.contains(&nb)
        };
        if app {
            (self.emit)(Event::WebTiles { notebook: nb, id, seq, base, w, h, tiles });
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
            sh.frame.send_replace(Arc::new(Chain { key: Some((seq, Bytes::from(data))), after: Vec::new() }));
            st.app.contains(&nb)
        };
        if app {
            (self.emit)(Event::WebFrame { notebook: nb, id, seq, w, h, jpeg });
        }
    }

    /// A guest's input: only with write rights, for the share that is on, within its allowance;
    /// to the app if this device shares, else to the own device that does.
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
        if !self.web_allow(&s.id(), &input) {
            return;
        }
        match from {
            None => (self.emit)(Event::WebInput { notebook: nb, guest: s.id(), input }),
            Some(k) if k.1.is_none() => self.send_to_key(&k, Live::Relay { guest: s.id(), live: proto::encode(&Live::WebInput { notebook: nb, id, input }) }),
            Some(_) => {}
        }
    }

    /// A guest's input passed on by an own device: only from a guest of it with write rights in
    /// this notebook (as the own device told us), for this device's share, within its allowance.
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
        if let Some(input) = webshare::for_guest(input, page.w, page.h)
            && self.web_allow(&guest, &input)
        {
            (self.emit)(Event::WebInput { notebook: nb, guest, input });
        }
    }

    /// A guest's mark: as its input ([`Self::on_web_input`]): write rights, the share that is on,
    /// within its allowance, made safe for the page; to the app if this device shares, else to the
    /// own device that does.
    pub(super) fn on_web_mark(&self, s: &Arc<Session>, nb: String, id: u64, mark: WebMark) {
        let Kind::Guest { role: Role::ReadWrite, .. } = &s.kind else { return };
        let (from, page) = {
            let st = self.web();
            match st.shares.get(&nb) {
                Some(w) if w.id == id => (w.from.clone(), w.page.clone()),
                _ => return,
            }
        };
        let Some(mark) = webmark::for_guest(mark, page.w, page.h) else { return };
        if !self.web_allow_one(&s.id()) {
            return;
        }
        match from {
            None => (self.emit)(Event::WebMark { notebook: nb, guest: s.id(), mark }),
            Some(k) if k.1.is_none() => self.send_to_key(&k, Live::Relay { guest: s.id(), live: proto::encode(&Live::WebMark { notebook: nb, id, mark }) }),
            Some(_) => {}
        }
    }

    /// A guest's mark passed on by an own device: as [`Self::on_relayed_web_input`].
    pub(super) fn on_relayed_web_mark(&self, s: &Arc<Session>, guest: String, nb: String, id: u64, mark: WebMark) {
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
        if let Some(mark) = webmark::for_guest(mark, page.w, page.h)
            && self.web_allow_one(&guest)
        {
            (self.emit)(Event::WebMark { notebook: nb, guest, mark });
        }
    }

    /// A session began: what is shared goes to it (own devices: this device's own shares, never
    /// one passed on; guests: what is shared in their notebook). A watcher of the same peer's
    /// earlier connection is stale (it sends into the old one): it goes.
    pub(super) fn web_session_started(self: &Arc<Self>, s: &Arc<Session>) {
        let key = s.key();
        let msgs: Vec<Live> = {
            let mut st = self.web();
            st.me = Arc::downgrade(self);
            for w in st.shares.values_mut() {
                if w.watchers.get(&key).is_some_and(|x| !Arc::ptr_eq(&x.session, s))
                    && let Some(x) = w.watchers.remove(&key)
                {
                    x.task.abort();
                }
            }
            st.shares
                .iter()
                .filter(|(nb, w)| match &s.kind {
                    Kind::Own => w.from.is_none(),
                    Kind::Guest { notebook, .. } => notebook == *nb,
                    Kind::Host { .. } => false,
                })
                .flat_map(|(nb, w)| std::iter::once(w.live(nb, true)).chain(w.state_live(nb)))
                .collect()
        };
        for l in msgs {
            s.send(Msg::Live(proto::encode(&l)));
        }
    }

    /// A session is gone but its peer may still be connected (replaced by a newer connection,
    /// or taken out while closing): it watches nothing any more.
    pub(super) fn web_session_dropped(&self, s: &Arc<Session>) {
        let key = s.key();
        let mut todo = Vec::new();
        {
            let mut st = self.web();
            let WebState { shares, app, .. } = &mut *st;
            for (nb, w) in shares.iter_mut() {
                w.drop_watcher(&key, s);
                w.ask(nb, app.contains(nb), false, &mut todo);
            }
        }
        self.web_todo(todo);
        self.tell_whole();
    }

    /// A session ended (closed, revoked, removed, its rights changed): it watches nothing any
    /// more, its allowance goes, and what it shared (or passed on) ends here and for our guests.
    pub(super) fn web_session_ended(&self, s: &Arc<Session>) {
        let key = s.key();
        let mut todo = Vec::new();
        let mut gone: Vec<(String, Event, Live)> = Vec::new();
        {
            let mut st = self.web();
            st.allowances.remove(&s.id());
            let WebState { shares, app, .. } = &mut *st;
            let ended: Vec<String> = shares.iter().filter(|(_, w)| w.from.as_ref() == Some(&key)).map(|(nb, _)| nb.clone()).collect();
            for nb in ended {
                if let Some(w) = shares.remove(&nb) {
                    gone.push((nb.clone(), w.event(s.id(), &nb, false), w.live(&nb, false)));
                }
            }
            for (nb, w) in shares.iter_mut() {
                w.takes.remove(&key);
                w.drop_watcher(&key, s);
                w.ask(nb, app.contains(nb), false, &mut todo);
            }
        }
        self.web_todo(todo);
        for (nb, event, live) in gone {
            (self.emit)(event);
            if s.kind == Kind::Own {
                self.send_message_to(&nb, None, |k| matches!(k, Kind::Guest { .. }), live);
            }
        }
        self.tell_whole();
    }
}
