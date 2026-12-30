//! A stand-in for n0te-sync that has friends: it answers `friends …` from a small world the test
//! can look into and change, and writes down what it was asked. Never the user's own service,
//! never the network: a socket (Windows: pipe) of this test's own.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use iced::Size;
use n0te_core::friends::{Code, Friend, Group, Member, Me, Message as Note, MyDevice, News, Overview, Part, Request, Rules, Sent, Signed, Stage, ChatRow};
use n0te_core::store::Library;
use n0te_desktop::App;
use n0te_desktop::app::Message;
use n0te_desktop::friends::Msg as F;
use n0te_desktop::live::{Device, LiveEvent, Session};
use n0te_platform::ipc::{Endpoint, Listener};

use crate::harness::{self, Harness};

pub const LINK: &str = "n0te://friend/AAECAwQF-_x9";
/// The world is the process's: one test at a time.
static TURN: Mutex<()> = Mutex::new(());

pub fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Default)]
pub struct World {
    pub o: Overview,
    pub threads: HashMap<String, Vec<Note>>,
    pub asked: Vec<Vec<String>>,
    /// Conversations kept after their friend was removed: (chat, name).
    pub former: Vec<(String, String)>,
    /// Calls that are refused: (command, the sentence).
    pub refuse: HashMap<String, String>,
    /// The own code ("": [`LINK`]).
    pub code: String,
    n: u32,
    /// A real engine that answers instead (friends_engine.rs).
    pub real: Option<Real>,
}
pub type Real = Arc<dyn Fn(&[String]) -> Result<String, String> + Send + Sync>;

fn world() -> &'static Arc<Mutex<World>> {
    static WORLD: OnceLock<Arc<Mutex<World>>> = OnceLock::new();
    WORLD.get_or_init(|| {
        harness::keep_apart();
        let dir = std::env::temp_dir().join(format!("n0te-friends-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: once, before any harness of this binary starts a thread that reads it.
        unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", &dir);
            std::env::set_var("N0TE_LIBRARY", &dir);
        }
        let listener = Listener::bind(&Endpoint::service()).unwrap();
        let w: Arc<Mutex<World>> = Arc::default();
        let out = w.clone();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let w = out.clone();
                std::thread::spawn(move || {
                    let mut to = s.try_clone().unwrap();
                    let mut session = false;
                    for line in BufReader::new(s).lines().map_while(Result::ok) {
                        let args: Vec<String> = serde_json::from_str(&line).unwrap_or_default();
                        session |= args.first().is_some_and(|a| a == "session");
                        if session {
                            continue;
                        }
                        let a: Vec<&str> = args.iter().map(String::as_str).collect();
                        let real = w.lock().unwrap().real.clone();
                        let out = match (a.first() == Some(&"friends"), real) {
                            (true, Some(r)) => r(&args[1..]),
                            (true, None) => w.lock().unwrap().answer(&a[1..]),
                            _ => Ok("{}".into()),
                        };
                        let line = match out {
                            Ok(out) => serde_json::json!({ "ok": true, "out": out }),
                            Err(e) => serde_json::json!({ "ok": false, "out": e, "error": e }),
                        };
                        let _ = writeln!(to, "{line}");
                    }
                });
            }
        });
        w
    })
}

/// Looks into the world, or changes it.
pub fn with<T>(f: impl FnOnce(&mut World) -> T) -> T {
    f(&mut world().lock().unwrap())
}

/// The last call `friends <cmd> …`, without "friends".
#[track_caller]
pub fn heard(cmd: &str) -> Vec<String> {
    with(|w| w.asked.iter().rev().find(|a| a[0] == cmd).cloned()).unwrap_or_else(|| panic!("{cmd} never asked: {:?}", with(|w| w.asked.clone())))
}

pub fn times(cmd: &str) -> usize {
    with(|w| w.asked.iter().filter(|a| a[0] == cmd).count())
}

impl World {
    fn id(&mut self) -> String {
        self.n += 1;
        format!("m{}", self.n)
    }
    /// A message in a conversation; `person` "" = an own one.
    pub fn say(&mut self, chat: &str, person: &str, at: u64, parts: Vec<Part>) -> String {
        let id = self.id();
        let mine = person.is_empty();
        let name = if mine { self.o.me.name.clone() } else { self.name(person) };
        let sent = mine.then(|| Sent { stage: Stage::Ready, by: "relay".into(), why: String::new() });
        let person = if mine { self.o.me.person.clone() } else { person.to_string() };
        self.threads.entry(chat.into()).or_default().push(Note { id: id.clone(), chat: chat.into(), person, name, mine, at, cursor: id.clone(), parts, sent, ..Note::default() });
        id
    }
    fn name(&self, person: &str) -> String {
        self.o.friends.iter().find(|f| f.person == person).map(|f| f.name.clone()).or_else(|| self.o.groups.iter().flat_map(|g| &g.members).find(|m| m.person == person).map(|m| m.name.clone())).unwrap_or_default()
    }
    pub fn note(&mut self, chat: &str, id: &str) -> &mut Note {
        self.threads.get_mut(chat).unwrap().iter_mut().find(|m| m.id == id).unwrap()
    }
    fn overview(&mut self) -> Overview {
        let mut o = self.o.clone();
        let row = |chat: &str, title: &str, person: &str, group: bool| {
            let old = self.o.chats.iter().find(|r| r.chat == chat);
            ChatRow { chat: chat.into(), title: title.into(), person: person.into(), group, former: String::new(), unread: old.map_or(0, |r| r.unread), quiet: old.is_some_and(|r| r.quiet), last: self.threads.get(chat).and_then(|l| l.last().cloned()), typing: vec![] }
        };
        o.chats = o.friends.iter().map(|f| row(&f.chat, &f.name, &f.person, false)).chain(o.groups.iter().map(|g| row(&g.chat, &g.name, "", true))).filter(|r| r.last.is_some()).collect();
        o.chats.extend(self.former.iter().map(|(c, name)| ChatRow { former: format!("was-{name}"), ..row(c, name, "", false) }));
        o.chats.sort_by_key(|r| std::cmp::Reverse(r.last.as_ref().map(|m| m.at)));
        o.unread = o.chats.iter().filter(|r| !r.quiet).map(|r| r.unread).sum();
        self.o.chats = o.chats.clone();
        o
    }

    fn answer(&mut self, a: &[&str]) -> Result<String, String> {
        // (`json!` takes anything that serialises; serde itself isn't a dependency of these tests.)
        macro_rules! j {
            ($v:expr) => {{
                let v = $v;
                Ok(serde_json::to_string(&v).unwrap())
            }};
        }
        self.asked.push(if a.is_empty() { vec!["overview".into()] } else { a.iter().map(|s| s.to_string()).collect() });
        if let Some(e) = a.first().and_then(|c| self.refuse.get(*c)) {
            return Err(e.clone());
        }
        let now = now();
        match a {
            [] => j!(self.overview()),
            ["start", name, colour] => {
                self.o.ready = true;
                self.o.me = Me { person: "me".into(), name: name.to_string(), colour: colour.parse().unwrap(), devices: vec![MyDevice { id: "d1".into(), name: "Laptop".into(), this: true, online: true, ..MyDevice::default() }] };
                j!(serde_json::json!({}))
            }
            ["code"] => j!(serde_json::json!({ "code": if self.code.is_empty() { LINK } else { &self.code } })),
            ["read-code", c] if c.starts_with("n0te://friend/") => j!(Code { person: "nora".into(), name: "Nora".into(), ..Code::default() }),
            ["read-code", _] => Err("Das ist kein Code von n0te.".into()),
            ["add", _] => {
                self.o.requests.push(Request { person: "nora".into(), name: "Nora".into(), asked: true, words: words(), ..Request::default() });
                j!(serde_json::json!({ "person": "nora" }))
            }
            ["confirm", p] => {
                if let Some(i) = self.o.requests.iter().position(|r| r.person == *p) {
                    let r = self.o.requests.remove(i);
                    self.o.friends.push(friend(p, &r.name, 0xFF7A5AF8, true));
                }
                j!(serde_json::json!({}))
            }
            ["decline", p] => {
                self.o.requests.retain(|r| r.person != *p);
                j!(serde_json::json!({}))
            }
            ["messages", c, before, _] => j!(if before.is_empty() { self.threads.get(*c).cloned().unwrap_or_default() } else { vec![] }),
            ["message", c, i] => j!(self.threads.get(*c).and_then(|l| l.iter().find(|m| m.id == *i)).cloned()),
            [how @ ("send" | "stick"), c, parts, rest @ ..] => {
                let id = self.say(c, "", now, serde_json::from_str(parts).unwrap());
                let n = self.note(c, &id);
                n.note = *how == "stick";
                n.reply = rest.first().unwrap_or(&"").to_string();
                j!(serde_json::json!({ "id": id }))
            }
            ["edit", c, i, parts] => {
                let n = self.note(c, i);
                (n.parts, n.edited) = (serde_json::from_str(parts).unwrap(), true);
                j!(serde_json::json!({}))
            }
            ["delete", c, i] => {
                let n = self.note(c, i);
                (n.parts, n.deleted) = (vec![], true);
                j!(serde_json::json!({}))
            }
            ["done", c, i, on] => {
                self.note(c, i).done = *on == "on";
                j!(serde_json::json!({}))
            }
            ["react", c, i, sign] => {
                let me = "Du".to_string();
                let n = self.note(c, i);
                for s in &mut n.signs {
                    s.mine = false;
                    s.names.retain(|x| *x != me);
                }
                if *sign != "-" {
                    match n.signs.iter_mut().find(|s| s.sign == *sign) {
                        Some(s) => (s.mine, _) = (true, s.names.push(me)),
                        None => n.signs.push(Signed { sign: sign.to_string(), names: vec![me], mine: true }),
                    }
                }
                n.signs.retain(|s| !s.names.is_empty());
                j!(serde_json::json!({}))
            }
            ["answers", c, i] => j!(self.threads.get(*c).into_iter().flatten().filter(|m| m.reply == *i && !m.deleted).cloned().collect::<Vec<_>>()),
            ["notes", nb, sheet] => j!(self.threads.values().flatten().filter(|m| m.note && !m.deleted && m.parts.iter().any(|p| matches!(p, Part::Place { notebook, sheet: s, .. } if notebook == nb && s == sheet))).cloned().map(|mut m| { m.answers = self.threads[&m.chat].iter().filter(|a| a.reply == m.id && !a.deleted).count() as u32; m }).collect::<Vec<_>>()),
            ["read", c] => {
                for r in self.o.chats.iter_mut().filter(|r| r.chat == *c) {
                    r.unread = 0;
                }
                j!(serde_json::json!({}))
            }
            ["chat-quiet", c, on] => {
                for r in self.o.chats.iter_mut().filter(|r| r.chat == *c) {
                    r.quiet = *on == "on";
                }
                j!(serde_json::json!({}))
            }
            ["rule", p, r, on] => {
                let on = *on == "on";
                let f = self.o.friends.iter_mut().find(|f| f.person == *p).unwrap();
                match *r {
                    "send" => f.rules.send = on,
                    "write" => f.rules.write = on,
                    "quiet" => f.rules.quiet = on,
                    _ => {}
                }
                j!(serde_json::json!({}))
            }
            ["set", k, on] => {
                let on = *on == "on";
                match *k {
                    "on" => self.o.settings.on = on,
                    "relays" => self.o.settings.relays = on,
                    "drive" => self.o.settings.drive = on,
                    _ => {}
                }
                j!(serde_json::json!({}))
            }
            ["group", name, people @ ..] => {
                let mut members = vec![Member { person: "me".into(), name: self.o.me.name.clone(), colour: self.o.me.colour, me: true, online: true, ..Member::default() }];
                members.extend(people.iter().map(|p| Member { person: p.to_string(), name: self.name(p), colour: 0xFFE0567A, friend: true, ..Member::default() }));
                self.o.groups.push(Group { chat: "g-new".into(), name: name.to_string(), founder: "me".into(), members, ..Group::default() });
                j!(serde_json::json!({ "chat": "g-new" }))
            }
            ["group-accept", c] => {
                self.o.groups.iter_mut().find(|g| g.chat == *c).unwrap().invited.clear();
                j!(serde_json::json!({}))
            }
            ["group-leave" | "group-delete", c] => {
                self.o.groups.retain(|g| g.chat != *c);
                j!(serde_json::json!({}))
            }
            ["share", c, nb, how, _] => {
                let id = self.say(c, "", now, vec![Part::Share { link: "n0te://invite/AAAA".into(), title: "Analysis".into(), write: *how == "write", notebook: nb.to_string(), taken: false }]);
                j!(serde_json::json!({ "id": id }))
            }
            ["nudge", _] => j!(serde_json::json!({ "there": true })),
            ["remove-device", d, keep @ ..] => {
                let keep = keep.split(|x| *x == "--").next().unwrap();
                let brings = self.o.me.devices.iter().find(|x| x.id == *d).map(|x| x.brings.clone()).unwrap_or_default();
                let back: Vec<_> = self.o.me.devices.iter().filter(|x| x.id == *d).flat_map(|x| &x.brings_off).filter(|x| keep.contains(&x.id.as_str())).map(|x| MyDevice { id: x.id.clone(), name: x.name.clone(), added: x.added, ..MyDevice::default() }).collect();
                self.o.me.devices.extend(back);
                self.o.me.devices.retain(|x| x.id != *d && (!brings.contains(&x.id) || keep.contains(&x.id.as_str())));
                for f in &mut self.o.friends {
                    f.heard = f.online;
                }
                j!(serde_json::json!({}))
            }
            ["settle-devices", mine @ ..] => {
                let mine = mine.split(|x| *x == "--").next().unwrap();
                self.o.me.devices.retain(|x| x.this || mine.contains(&x.id.as_str()));
                self.o.unclear.clear();
                self.o.paused.clear();
                self.o.removed_here = false;
                j!(serde_json::json!({}))
            }
            ["paused-answer", d, _] => {
                self.o.paused.retain(|x| x.id != *d);
                j!(serde_json::json!({}))
            }
            ["removed-read", d] => {
                self.o.removed.retain(|x| x.id != *d);
                j!(serde_json::json!({}))
            }
            ["chat-delete", c] => {
                self.former.retain(|(x, _)| x != c);
                self.threads.remove(*c);
                j!(serde_json::json!({}))
            }
            ["study-timer", c, what, s] => {
                let s: u32 = s.parse().unwrap();
                let t = &mut self.o.groups.iter_mut().find(|g| g.chat == *c).unwrap().study.as_mut().unwrap().timer;
                match *what {
                    "start" => {
                        if s > 0 {
                            (t.left, t.total) = (s, s);
                        }
                        (t.running, t.until) = (true, now + t.left as u64 * 1000);
                    }
                    "pause" => (t.running, t.until) = (false, 0),
                    _ => *t = Default::default(),
                }
                j!(serde_json::json!({}))
            }
            ["study-task", c, i, text, person, on] => {
                let new = self.id();
                let id = if *i == "-" { new } else { i.to_string() };
                let person = if *person == "-" { "" } else { person };
                let name = if person == "me" { self.o.me.name.clone() } else { self.name(person) };
                let t = n0te_core::friends::StudyTask { id: id.clone(), text: text.to_string(), person: person.into(), name, done: *on == "on", done_by: if *on == "on" { self.o.me.name.clone() } else { String::new() } };
                let l = &mut self.o.groups.iter_mut().find(|g| g.chat == *c).unwrap().study.as_mut().unwrap().tasks;
                match l.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = t,
                    None => l.push(t),
                }
                j!(serde_json::json!({ "id": id }))
            }
            ["study-task-delete", c, i] => {
                self.o.groups.iter_mut().find(|g| g.chat == *c).unwrap().study.as_mut().unwrap().tasks.retain(|t| t.id != *i);
                j!(serde_json::json!({}))
            }
            ["remove", p, with] => {
                if *with != "on" && !with.contains("chat") {
                    self.former.extend(self.o.friends.iter().find(|f| f.person == *p).map(|f| (f.chat.clone(), f.name.clone())));
                }
                self.o.friends.retain(|f| f.person != *p);
                j!(serde_json::json!({}))
            }
            ["block", p, on] => {
                self.o.friends.iter_mut().find(|f| f.person == *p).unwrap().blocked = *on == "on";
                j!(serde_json::json!({}))
            }
            _ => j!(serde_json::json!({})),
        }
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

pub fn words() -> Vec<String> {
    ["Apfel", "Leuchtturm", "Wolke", "Kompass"].map(String::from).to_vec()
}

pub fn say(t: &str) -> Vec<Part> {
    vec![Part::Text { text: t.into() }]
}

pub fn friend(person: &str, name: &str, colour: u32, online: bool) -> Friend {
    Friend {
        person: person.into(),
        name: name.into(),
        colour,
        chat: format!("c-{person}"),
        online,
        line: if online { "wifi".into() } else { String::new() },
        seen: now() - 7_200_000,
        devices: vec!["Tablet".into()],
        nodes: vec![format!("node-{person}")],
        rules: Rules { see_online: true, see_open: true, see_where: true, send: true, write: true, fetch: true, quiet: false },
        heard: true,
        ..Friend::default()
    }
}

/// n0te with the demo notebook in its library, connected to the stand-in; nobody there yet.
pub fn start(tag: &str, size: Size) -> (Harness, String) {
    with(|w| *w = World::default());
    let root = std::env::temp_dir().join(format!("n0te-friends-{tag}-{}-{}", std::process::id(), n0te_core::ids::new_id(9)));
    let id = n0te_desktop::demo::save_into(&Library::open(&root).unwrap());
    let mut h = Harness::new(App::new(&root), "tiny-skia", size, 1.0).expect("tiny-skia renderer");
    h.message(Message::WindowSize(size));
    h.message(Message::SetTheme("nothing"));
    h.app.sync = Session::connect().map(Arc::new);
    assert!(h.app.sync.is_some());
    h.app.devices = vec![Device { id: "tab".into(), name: "Tablet".into(), online: true }];
    h.app.me.device_now = "Laptop".into();
    h.app.settings.person_name = "Alex".into();
    reload(&mut h);
    (h, id)
}

/// Lea (there), Jonas (away), and the group "Analysis II" with both; some conversation.
pub fn people(notebook: &str) {
    let t = now() - 3_600_000;
    with(|w| {
        w.o.ready = true;
        w.o.me = Me { person: "me".into(), name: "Alex".into(), colour: 0xFF2F6FD6, devices: vec![MyDevice { id: "d1".into(), name: "Laptop".into(), this: true, online: true, ..MyDevice::default() }, MyDevice { id: "d2".into(), name: "Tablet".into(), heard: true, added: now() - 90_000_000_000, ..MyDevice::default() }] };
        w.o.friends = vec![friend("lea", "Lea", 0xFFE0567A, true), friend("jonas", "Jonas", 0xFF1F9D5B, false)];
        (w.o.friends[0].open, w.o.friends[0].place) = ("Analysis".into(), "Seite 3".into());
        w.o.friends[0].shares = vec![n0te_core::friends::Share { invite: "inv1".into(), notebook: notebook.into(), title: "Analysis".into(), write: true, taken: true, open: true }];
        let m = |p: &str, n: &str, c: u32, online: bool| Member { person: p.into(), name: n.into(), colour: c, friend: p != "me", me: p == "me", online, ..Member::default() };
        w.o.groups = vec![Group { chat: "g-ana".into(), name: "Analysis II".into(), founder: "me".into(), members: vec![m("me", "Alex", 0xFF2F6FD6, true), m("lea", "Lea", 0xFFE0567A, true), m("jonas", "Jonas", 0xFF1F9D5B, false)], ..Group::default() }];
        w.say("c-jonas", "jonas", t - 90_000_000, say("Bis morgen!"));
        w.say("g-ana", "lea", t - 600_000, say("Treffen wir uns um drei?"));
        w.say("c-lea", "lea", t, say("Hast du Aufgabe 3 schon?"));
        w.say("c-lea", "", t + 60_000, say("Fast. Beim letzten Schritt hänge ich noch."));
    });
}

pub fn reload(h: &mut Harness) {
    news(h, News::Changed);
}

pub fn news(h: &mut Harness, n: News) {
    h.message(Message::Live(LiveEvent::Friends(n)));
    settle(h);
}

pub fn fm(m: F) -> Message {
    Message::Friends(m)
}

/// (Events first: a frame leaves out what a view tells, as its size.)
pub fn settle(h: &mut Harness) {
    h.events(&[]);
    h.events(&[]);
    h.frame();
}

pub fn shows(h: &mut Harness, label: &str) -> bool {
    [label.to_string(), n0te_desktop::theme::cased(label), label.to_uppercase(), label.to_lowercase()].iter().any(|l| h.find(l.as_str()).is_some())
}

#[track_caller]
pub fn assert_shows(h: &mut Harness, labels: &[&str]) {
    let missing: Vec<&&str> = labels.iter().filter(|l| !shows(h, l)).collect();
    assert!(missing.is_empty(), "not on screen: {missing:?}");
}

#[track_caller]
pub fn assert_not(h: &mut Harness, labels: &[&str]) {
    let there: Vec<&&str> = labels.iter().filter(|l| shows(h, l)).collect();
    assert!(there.is_empty(), "on screen: {there:?}");
}

#[track_caller]
pub fn click(h: &mut Harness, label: &str) {
    let at = [n0te_desktop::theme::cased(label), label.to_string()].iter().find_map(|l| h.find(l.as_str())).unwrap_or_else(|| panic!("{label:?} not on screen"));
    h.click(at.center());
    settle(h);
}

/// A click on a widget of the friends' screens by its name.
#[track_caller]
pub fn tap(h: &mut Harness, name: &str) {
    let at = h.bounds_of(n0te_desktop::friends::id(name)).unwrap_or_else(|| panic!("{name:?} not on screen"));
    h.click(at.center());
    settle(h);
}

/// Types into a field of the friends' screens.
#[track_caller]
pub fn write(h: &mut Harness, name: &str, t: &str) {
    tap(h, name);
    h.type_text(t);
    settle(h);
}

pub fn shots() -> std::path::PathBuf {
    let d = std::env::var_os("N0TE_FRIENDS_SHOTS").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("friends-shots"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub fn shot(h: &mut Harness, name: &str) {
    settle(h);
    h.pictures_settle();
    h.screenshot(shots().join(format!("{name}.png")));
}
