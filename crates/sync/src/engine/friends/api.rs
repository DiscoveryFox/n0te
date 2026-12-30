//! What the apps ask for. Everything here may be called from any thread but a screen's own:
//! some of it waits for the disk, sharing also for the network. While nobody uses friends all of
//! it answers at once and does nothing.

use std::collections::BTreeMap;

use n0te_core::friends as view;
use n0te_core::friends::{File as ShownFile, InkStroke, Member, Message, Overview, Part as Shown, Rules, Sent, SentTo, Share, Stage};
use n0te_friends::{Code, FileKind, MsgId, Place, Rules as Kept, Settings as Choices, Signal, State as Way, Stroke, WayKind};
use n0te_friends_net::RelayState;

use super::notes::SharedWith;
use super::*;

/// How long a message is tried before it counts as not arrived (as in `n0te_friends`).
const PAGE: usize = 200;

pub(super) fn id<T: std::str::FromStr>(text: &str) -> Result<T> {
    text.parse().map_err(|_| Error::Invalid("Das gibt es nicht mehr.".into()))
}

pub(super) fn bad(what: &str) -> Error {
    Error::Invalid(what.into())
}

/// Which pages are here (each notebook is looked at once).
struct Pages<'a> {
    inner: &'a Inner,
    seen: HashMap<String, HashSet<String>>,
}

impl Pages<'_> {
    fn has(&mut self, nb: &str, sheet: &str) -> bool {
        let lib = &self.inner.lib;
        self.seen.entry(nb.to_string()).or_insert_with(|| lib.load_notebook(nb).map(|n| n.sheet_specs().keys().cloned().collect()).unwrap_or_default()).contains(sheet)
    }
}

/// Why something that is still here is still here.
struct Why {
    on: bool,
    online: bool,
    /// "" (some way may take it), "relays", "direct".
    way: &'static str,
}

impl Why {
    fn new(run: &Run, online: bool) -> Why {
        let s = run.read(|f| f.settings().clone());
        let drive = s.drive && run.drive.load(Ordering::Relaxed);
        let relays = run.net.status().relays;
        let way = if drive || !s.on {
            ""
        } else if !s.relays || relays.is_empty() {
            "direct"
        } else if relays.iter().all(|r| matches!(r.state, RelayState::Rests(_) | RelayState::OnlyReads)) {
            "relays"
        } else {
            ""
        };
        Why { on: s.on, online, way }
    }

    fn sent(&self, state: Way, linked: bool) -> Sent {
        let s = |stage, by: &str, why: &str| Sent { stage, by: by.into(), why: why.into() };
        match state {
            Way::Read => s(Stage::Read, "", ""),
            Way::Arrived => s(Stage::Arrived, "", ""),
            Way::Ready(k) => s(
                Stage::Ready,
                match k {
                    WayKind::Relay => "relay",
                    WayKind::Drive => "drive",
                    WayKind::OwnDevice => "own",
                    WayKind::Carrier => "friend",
                    // (Handed over directly and not confirmed yet.)
                    WayKind::Direct | WayKind::SameWifi => return s(Stage::Going, "", ""),
                },
                "",
            ),
            Way::Waiting if !self.on => s(Stage::Here, "", "off"),
            Way::Waiting if linked => s(Stage::Going, "", ""),
            Way::Later => s(Stage::Late, "", ""),
            Way::Waiting if !self.online => s(Stage::Here, "", "offline"),
            Way::Waiting if !self.way.is_empty() => s(Stage::Here, "", self.way),
            Way::Waiting => s(Stage::Going, "", ""),
        }
    }
}

/// A part as the screens show it, as far as it says so itself.
fn show(p: &n0te_friends::Part) -> Shown {
    use n0te_friends::Part as P;
    match p {
        P::Text(t) => Shown::Text { text: t.clone() },
        P::Ink(s) => {
            let (mut w, mut h) = (0.0f32, 0.0f32);
            for p in s.iter().flat_map(|s| s.ink()) {
                (w, h) = (w.max(p.x), h.max(p.y));
            }
            let samples = |s: &Stroke| s.ink().iter().flat_map(|p| [p.x, p.y, p.pressure, p.t_ms as f32]).flat_map(f32::to_le_bytes).collect();
            Shown::Ink { strokes: s.iter().map(|s| InkStroke { width: s.width, thinning: s.thinning, colour: s.colour, kind: s.kind, samples: samples(s) }).collect(), w, h }
        }
        P::Place(p) => Shown::Place { here: false, notebook: p.notebook.clone(), sheet: p.sheet.clone(), at: p.at.map(|a| a.to_vec()).unwrap_or_default(), title: p.title.clone(), label: p.label.clone(), picture: p.picture.clone() },
        P::File(o) => Shown::File { file: files::plain(o) },
        P::Pen(j) => Shown::Pen { json: j.clone() },
        P::Bar(j) => Shown::Bar { json: j.clone() },
        P::Design(j) => Shown::Design { json: j.clone() },
        P::Share { link, title, write } => Shown::Share { link: link.clone(), title: title.clone(), write: *write, notebook: String::new(), taken: false },
        P::Unknown { .. } => Shown::Unknown,
    }
}

/// What an event is to the apps (None: something in the overview, or nothing to them).
pub(super) fn news(f: &Friends, e: &n0te_friends::Event) -> Option<News> {
    use n0te_friends::Event as E;
    let name = |p: &PersonId| f.name_of(p).or_else(|| f.pending().into_iter().find(|x| x.person == *p).map(|x| x.name)).unwrap_or_default();
    Some(match e {
        E::Request { person, name, same_name, again, new_device } => News::Request { person: person.to_string(), name: name.clone(), same_name: same_name.is_some(), again: *again, new_device: *new_device },
        E::Invited { chat, person } => News::Invited { chat: chat.to_string(), title: f.groups().into_iter().find(|g| g.chat == *chat).map(|g| g.name).unwrap_or_default(), person: person.to_string(), name: name(person) },
        E::InDoubt { person, group } => News::InDoubt { person: person.to_string(), name: name(person), group: group.map(|g| g.to_string()).unwrap_or_default() },
        E::DoubtsUs { person } => News::DoubtsUs { person: person.to_string(), name: name(person) },
        E::Words { person } => News::Words { person: person.to_string(), name: name(person) },
        E::Friend { person } => News::Friend { person: person.to_string(), name: name(person) },
        E::Message { chat, id, person, quiet, ask } => {
            let m = f.chat(chat)?.message(id).filter(|m| m.person != f.my_card().person && !m.deleted)?;
            let parts: Vec<Shown> = m.parts.iter().map(show).collect();
            let place = match parts.first() {
                Some(Shown::Place { notebook, sheet, .. }) if m.note.is_some() => (notebook.clone(), sheet.clone()),
                _ => Default::default(),
            };
            News::Message {
                chat: chat.to_string(),
                id: id.to_string(),
                person: person.to_string(),
                name: name(person),
                title: f.groups().into_iter().find(|g| g.chat == *chat).map(|g| g.name).unwrap_or_default(),
                text: view::line(&parts, false, false),
                quiet: *quiet,
                ask: *ask,
                notebook: place.0,
                sheet: place.1,
            }
        }
        E::ChatChanged { chat } | E::GroupLeft { chat } | E::State { chat, .. } => News::Chat { chat: chat.to_string() },
        E::Signal { person, signal: Signal::Typing { chat, label } } => News::Typing { chat: chat.to_string(), person: person.to_string(), name: name(person), label: n0te_friends::clean(label, 100) },
        E::Signal { person, signal: Signal::Nudge } => News::Nudge { person: person.to_string(), name: name(person) },
        E::RemovedHere => News::RemovedHere,
        E::DevicesUnclear => News::DevicesUnclear,
        E::Damaged { .. } => News::Damaged,
        _ => return None,
    })
}

fn shown_rules(r: &Kept) -> Rules {
    Rules { see_online: r.see_online, see_open: r.see_open, see_where: r.see_where, send: r.send, write: r.write, fetch: r.fetch, quiet: r.quiet }
}

impl Inner {
    fn friends_online(&self) -> bool {
        lock(&self.friends.around).online
    }

    /// The parts of a message as the screens show them, with what this device has of it.
    fn show_parts(&self, run: &Run, pages: &mut Pages, m: &n0te_friends::Message, mine: bool) -> Vec<Shown> {
        let part = |p: &n0te_friends::Part, pages: &mut Pages| match (p, show(p)) {
            (n0te_friends::Part::File(o), _) => Shown::File { file: run.shown(o, mine) },
            (_, Shown::Place { notebook, sheet, at, title, label, picture, .. }) => Shown::Place { here: pages.has(&notebook, &sheet), notebook, sheet, at, title, label, picture },
            (_, Shown::Share { link, title, write, .. }) => {
                let (notebook, taken) = self.share_facts(&link, mine);
                Shown::Share { link, title, write, notebook, taken }
            }
            (_, p) => p,
        };
        m.parts.iter().map(|p| part(p, pages)).collect()
    }

    /// A shared notebook's id, and whether this device is in it.
    fn share_facts(&self, link: &str, mine: bool) -> (String, bool) {
        let Ok(i) = SignedInvite::parse_link(link).and_then(|s| s.verify()) else { return Default::default() };
        let taken = mine || self.state.lock().is_ok_and(|st| st.joined.iter().any(|j| j.invite == i.id && !j.revoked));
        (i.notebook, taken)
    }

    fn show_messages(&self, run: &Run, chat: &ChatId, msgs: Vec<n0te_friends::Message>) -> Vec<Message> {
        let why = Why::new(run, self.friends_online());
        let (me, names, states, answers) = run.read(|f| {
            let me = f.my_card().person;
            let names: HashMap<PersonId, String> = msgs.iter().map(|m| m.person).chain(f.groups().into_iter().filter(|g| g.chat == *chat).flat_map(|g| g.members).map(|m| m.0)).chain(f.friends()).chain(msgs.iter().flat_map(|m| m.signs.iter().map(|s| s.0))).map(|p| (p, f.name_of(&p).unwrap_or_default())).collect();
            let states: HashMap<MsgId, Vec<(PersonId, Way)>> = msgs.iter().filter(|m| m.person == me).map(|m| (m.id, f.states(chat, &m.id))).collect();
            let answers: HashMap<MsgId, u32> = f.chat(chat).map(|c| msgs.iter().map(|m| (m.id, c.answered(&m.id) as u32)).collect()).unwrap_or_default();
            (me, names, states, answers)
        });
        let mut linked: HashMap<PersonId, bool> = HashMap::new();
        let mut pages = Pages { inner: self, seen: HashMap::new() };
        let name = |p: &PersonId| names.get(p).cloned().unwrap_or_default();
        msgs.iter()
            .map(|m| {
                let mine = m.person == me;
                let each: Vec<SentTo> = states
                    .get(&m.id)
                    .into_iter()
                    .flatten()
                    .map(|(p, s)| {
                        let l = *linked.entry(*p).or_insert_with(|| !run.links_of(p).is_empty());
                        SentTo { person: p.to_string(), name: name(p), sent: why.sent(*s, l) }
                    })
                    .collect();
                Message {
                    id: m.id.to_string(),
                    chat: chat.to_string(),
                    person: m.person.to_string(),
                    name: name(&m.person),
                    mine,
                    at: m.at,
                    cursor: format!("{}/{}", m.order.0, m.order.1),
                    parts: self.show_parts(run, &mut pages, m, mine),
                    reply: m.reply.map(|r| r.to_string()).unwrap_or_default(),
                    edited: m.edited,
                    deleted: m.deleted,
                    note: m.note.is_some(),
                    done: m.note == Some(true),
                    late: m.late,
                    answers: answers.get(&m.id).copied().unwrap_or(0),
                    signs: view::signed(m.signs.iter().map(|(p, s)| (s.clone(), if *p == me { "Du".to_string() } else { name(p) }, *p == me))),
                    sent: each.iter().min_by_key(|s| s.sent.stage).map(|s| s.sent.clone()),
                    each,
                }
            })
            .collect()
    }

    fn show_message(&self, run: &Run, chat: &ChatId, m: &MsgId) -> Option<Message> {
        let m = run.read(|f| f.chat(chat)?.message(m))?;
        self.show_messages(run, chat, vec![m]).pop()
    }

    fn show_shares(&self, run: &Run) -> Vec<(SharedWith, Share)> {
        let with = lock(&run.notes).shares.clone();
        if with.is_empty() {
            return vec![];
        }
        let open: Vec<String> = self.sessions.lock().map(|s| s.values().filter(|s| s.present()).filter_map(|s| s.kind.invite().map(str::to_string)).collect()).unwrap_or_default();
        let Ok(st) = self.state.lock() else { return vec![] };
        with.into_iter()
            .filter_map(|w| {
                let r = st.invites.iter().find(|r| r.id == w.invite && !r.revoked)?;
                let s = Share { invite: r.id.clone(), notebook: r.notebook.clone(), title: r.title.clone(), write: r.role == Role::ReadWrite, taken: !r.members.is_empty(), open: open.contains(&r.id) };
                Some((w, s))
            })
            .collect()
    }

    /// Everything but the messages.
    fn overview(&self) -> Overview {
        let trouble = lock(&self.friends.trouble).to_string();
        let paused: Vec<_> = lock(&self.friends.paused).devices.values().cloned().collect();
        let Some(run) = self.friends.run() else { return Overview { ready: self.friends.exists(), trouble, paused, ..Overview::default() } };
        let now = run.now();
        let there = lock(&run.there).clone();
        let typing = lock(&run.typing).clone();
        let own = run.links.own();
        let lines: HashMap<n0te_friends::Endpoint, &'static str> = run.links.all().iter().filter(|l| !l.stranger.load(Ordering::Relaxed)).map(|l| (l.id, l.line())).collect();
        let shares = self.show_shares(&run);
        let status = run.net.status();
        let notes = lock(&run.notes).clone();
        let line = |c: &n0te_friends::Card| c.devices.iter().filter_map(|d| lines.get(&d.endpoint)).min_by_key(|l| ["wifi", "direct", "relay"].iter().position(|x| x == *l)).copied();
        let online = |p: &PersonId, c: Option<&n0te_friends::Card>| there.get(p).is_some_and(|t| now.saturating_sub(t.at) < THERE) && c.is_some_and(|c| line(c).is_some());
        let (mut o, last) = run.read(|f| {
            let mine = f.my_card();
            let s = f.settings();
            let name = |p: &PersonId| f.name_of(p).unwrap_or_default();
            let (doubt, doubting, heard, know) = (f.in_doubt(), f.doubting_us(), f.heard(), f.devices_heard());
            let of_mine = |d: &n0te_friends::Device| view::MyDevice {
                id: d.id.to_string(),
                name: d.name.clone(),
                node: node(&d.endpoint),
                this: d.id == f.my_device(),
                online: d.id == f.my_device() || own.contains(&d.endpoint),
                added: d.added,
                heard: d.id == f.my_device() || know.contains(&(d.id, true)),
                brings: f.brought_by(&d.id).iter().map(|d| d.id.to_string()).collect(),
                brings_off: f.brought_by(&d.id).iter().filter(|d| mine.device(&d.id).is_none()).map(|d| view::OffDevice { id: d.id.to_string(), name: n0te_friends::clean(&d.name, 64), added: d.added }).collect(),
            };
            let friends: Vec<view::Friend> = f
                .friends()
                .iter()
                .filter_map(|p| {
                    let c = f.friend(p)?;
                    let key = p.to_string();
                    let on = online(p, Some(c));
                    let t = there.get(p).filter(|_| on).cloned().unwrap_or_default();
                    Some(view::Friend {
                        name: c.name.clone(),
                        colour: c.colour,
                        chat: f.chat_with(p).to_string(),
                        blocked: f.is_blocked(p),
                        online: on,
                        open: t.open,
                        place: t.place,
                        line: line(c).filter(|_| on).unwrap_or("").into(),
                        seen: notes.seen.get(&key).copied().unwrap_or(0),
                        devices: c.devices.iter().map(|d| d.name.clone()).collect(),
                        nodes: c.devices.iter().map(|d| node(&d.endpoint)).collect(),
                        rules: f.rules(p).map(shown_rules).unwrap_or_default(),
                        newer: notes.newer.contains(&key),
                        odd: notes.odd.contains(&key),
                        in_doubt: doubt.contains(&(*p, None)),
                        doubts_us: doubting.contains(p),
                        heard: heard.iter().any(|(x, h)| x == p && *h),
                        shares: shares.iter().filter(|(w, _)| w.person == key).map(|(_, s)| s.clone()).collect(),
                        person: key,
                    })
                })
                .collect();
            let has_name = |n: &str| friends.iter().any(|x| x.name.trim().to_lowercase() == n.trim().to_lowercase());
            let requests = f
                .pending()
                .into_iter()
                .map(|x| view::Request { same_name: !x.again && has_name(&x.name), person: x.person.to_string(), name: x.name, asked: x.asked, words: x.words.map(|w| w.to_vec()).unwrap_or_default(), confirmed: x.confirmed, confirmed_there: x.confirmed_there, again: x.again })
                .collect();
            let rows = f.chats();
            let chats = rows
                .iter()
                .map(|r| view::ChatRow {
                    chat: r.chat.to_string(),
                    title: r.title.clone(),
                    person: r.friend.map(|p| p.to_string()).unwrap_or_default(),
                    group: r.friend.is_none() && r.former.is_none(),
                    unread: r.unread as u32,
                    quiet: notes.muted.contains(&r.chat.to_string()) || r.friend.and_then(|p| f.rules(&p).map(|r| r.quiet)).unwrap_or(false),
                    last: None,
                    former: r.former.map(|p| p.to_string()).unwrap_or_default(),
                    typing: typing.iter().filter(|((c, _), at)| *c == r.chat && now.saturating_sub(**at) < TYPING).map(|((_, p), _)| name(p)).collect(),
                })
                .collect::<Vec<_>>();
            let groups = f
                .groups()
                .into_iter()
                .map(|g| view::Group {
                    chat: g.chat.to_string(),
                    name: g.name,
                    founder: g.founder.to_string(),
                    members: g
                        .members
                        .iter()
                        .map(|(p, n)| {
                            let c = if *p == mine.person { Some(mine) } else { f.friend(p) };
                            Member { person: p.to_string(), name: n.clone(), colour: c.map_or(0, |c| c.colour), friend: f.friends().contains(p), me: *p == mine.person, online: *p != mine.person && online(p, c), leaving: g.leaving.contains(p), waiting: g.waiting.contains(p), in_doubt: doubt.contains(&(*p, Some(g.chat))) || doubt.contains(&(*p, None)) }
                        })
                        .collect(),
                    out: g.out,
                    invited: g.invited.map(|p| name(&p)).unwrap_or_default(),
                    study: study::shown(f, &g.chat, now),
                })
                .collect();
            let (things, bytes) = f.carrying();
            let o = Overview {
                ready: true,
                trouble,
                removed_here: f.is_removed(),
                unclear: f.devices_in_question().iter().map(of_mine).collect(),
                me: view::Me {
                    person: mine.person.to_string(),
                    name: mine.name.clone(),
                    colour: mine.colour,
                    devices: mine
                        .devices
                        .iter()
                        .map(of_mine)
                        .collect(),
                },
                unread: chats.iter().filter(|c| !c.quiet).map(|c| c.unread).sum(),
                friends,
                requests,
                chats,
                groups,
                settings: view::Settings { on: s.on, online: s.online, read_marks: s.read_marks, relays: s.relays, drive: s.drive, carry: s.carry, carriers: s.carriers, relay_list: s.relay_list.clone(), instant: notes.instant },
                waiting: f.waiting() as u32,
                ways: view::Ways { carrying: things as u32, carrying_bytes: bytes as u64, ..view::Ways::default() },
                ..Overview::default()
            };
            (o, rows.into_iter().map(|r| (r.chat, r.last)).collect::<Vec<_>>())
        });
        for (row, (chat, last)) in o.chats.iter_mut().zip(last) {
            row.last = last.and_then(|m| self.show_messages(&run, &chat, vec![m]).pop());
        }
        o.ways.relays = status
            .relays
            .into_iter()
            .map(|r| {
                let (state, until) = match r.state {
                    RelayState::Unknown => ("unknown", 0),
                    RelayState::Good => ("good", 0),
                    RelayState::Line => ("line", 0),
                    RelayState::Rests(t) => ("rests", t),
                    RelayState::OnlyReads => ("reads", 0),
                };
                view::RelayRow { name: r.name, own: r.own, state: state.into(), until, last_ok: r.last_ok, trouble: r.trouble }
            })
            .collect();
        o.ways.drive_linked = run.drive.load(Ordering::Relaxed);
        (o.ways.drive_things, o.ways.drive_bytes, o.ways.drive_rests) = (status.drive.things as u32, status.drive.bytes, status.drive.rests.unwrap_or(0));
        o.ways.clock_off = status.clock_off;
        o.twin = lock(&run.twin).clone();
        o.newer_own = notes.newer.contains(&o.me.person);
        (o.removed, o.paused) = (notes.removed, paused);
        o
    }

    /// Takes some devices out of a shared notebook, and keeps them out.
    fn ban(&self, invite: &str, devices: &[String]) {
        let keys: Vec<Arc<Session>> = {
            let Ok(mut map) = self.sessions.lock() else { return };
            let keys: Vec<SessionKey> = map.iter().filter(|(_, s)| s.kind.invite() == Some(invite) && matches!(s.kind, Kind::Guest { .. }) && devices.contains(&s.id())).map(|(k, _)| k.clone()).collect();
            keys.iter().filter_map(|k| map.remove(k)).collect()
        };
        if let Ok(mut st) = self.state.lock() {
            if let Some(r) = st.invites.iter_mut().find(|r| r.id == invite) {
                r.members.retain(|m| !devices.contains(m));
                for d in devices {
                    if !r.banned.iter().any(|b| b.device == *d) {
                        r.banned.push(Banned { device: d.clone(), name: "Gast".into() });
                    }
                }
            }
            let _ = st.save_invites();
        }
        for s in keys {
            s.conn.close(5u32.into(), b"removed");
            self.web_session_ended(&s);
            self.guest_gone(&s, false);
        }
        self.relay_guests();
    }
}

/// What a screen gives as a file.
fn kind(what: &str) -> FileKind {
    match what {
        "pdf" => FileKind::Pdf,
        "sheets" => FileKind::Sheets,
        "notebook" => FileKind::Notebook,
        "picture" => FileKind::Picture,
        _ => FileKind::File,
    }
}

/// The parts of a message as `n0te_friends` keeps them. `old`: what it held before (its files
/// needn't be offered again).
fn keep_parts(run: &Run, parts: Vec<Shown>, old: &[n0te_friends::Part]) -> Result<Vec<n0te_friends::Part>> {
    use n0te_friends::Part as P;
    let part = |p: Shown| -> Result<Option<P>> {
        Ok(Some(match p {
            Shown::Text { text } if text.trim().is_empty() => return Ok(None),
            Shown::Text { text } => P::Text(text),
            Shown::Ink { strokes, .. } => {
                let stroke = |s: InkStroke| {
                    let f: Vec<f32> = s.samples.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
                    let points: Vec<n0te_core::ink::InkPoint> = f.as_chunks::<4>().0.iter().map(|p| n0te_core::ink::InkPoint { x: p[0], y: p[1], pressure: p[2], t_ms: p[3].max(0.0) as u32 }).collect();
                    // (Small enough for every relay, and nobody sees the difference.)
                    Stroke::thinned(&n0te_core::ink::Brush { width: s.width, thinning: s.thinning, color: s.colour, kind: s.kind }, &points, 0.15)
                };
                P::Ink(strokes.into_iter().map(stroke).collect())
            }
            Shown::Place { notebook, sheet, at, title, label, picture, .. } => P::Place(Place { notebook, sheet, at: <[f32; 2]>::try_from(at).ok(), title, label, picture }),
            Shown::File { file: ShownFile { hash, name, what, pages, path, .. } } => {
                match old.iter().find_map(|p| if let P::File(o) = p { (!hash.is_empty() && hex(&o.hash) == hash).then(|| o.clone()) } else { None }) {
                    Some(o) => P::File(o),
                    None if path.is_empty() => return Err(bad("Die Datei ist nicht mehr da.")),
                    None => P::File(run.offer(Path::new(&path), &name, kind(&what), pages)?),
                }
            }
            Shown::Pen { json } => P::Pen(json),
            Shown::Bar { json } => P::Bar(json),
            Shown::Design { json } => P::Design(json),
            Shown::Share { link, title, write, .. } => P::Share { link, title, write },
            Shown::Unknown => return Ok(None),
        }))
    };
    let mut all = Vec::new();
    for p in parts {
        all.extend(part(p)?);
    }
    Ok(all)
}

fn choose(s: &mut Choices, id: &str, on: bool) -> bool {
    *match id {
        "on" => &mut s.on,
        "online" => &mut s.online,
        "read_marks" => &mut s.read_marks,
        "relays" => &mut s.relays,
        "drive" => &mut s.drive,
        "carriers" => &mut s.carriers,
        "carry" => &mut s.carry,
        _ => return false,
    } = on;
    true
}

fn allow(r: &mut Kept, id: &str, on: bool) -> bool {
    *match id {
        "see_online" => &mut r.see_online,
        "see_open" => &mut r.see_open,
        "see_where" => &mut r.see_where,
        "send" => &mut r.send,
        "write" => &mut r.write,
        "fetch" => &mut r.fetch,
        "quiet" => &mut r.quiet,
        _ => return false,
    } = on;
    true
}

/// Friends. See `n0te_core::friends` for what comes back and for the words.
impl Engine {
    pub(super) fn friends_run(&self) -> Result<Arc<Run>> {
        self.inner.friends.get()
    }

    /// Hands the hub something and waits for the answer.
    pub(super) fn ask_hub(&self, make: impl FnOnce(Sender<Result<()>>) -> Cmd) -> Result<()> {
        if !n0te_core::friends::enabled() {
            return Err(bad("Freunde gibt es in dieser Version nicht."));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.inner.friends.tell(make(tx));
        rx.recv_timeout(Duration::from_secs(60)).map_err(|_| Error::Net("Freunde antworten nicht.".into()))?
    }

    // --- the whole ---

    /// Everything about friends but the messages. Cheap: ask again after every
    /// `News::Changed`.
    pub fn friends(&self) -> Overview {
        self.inner.overview()
    }

    /// Starts using friends on this device, under this name (or changes name and colour). Nobody
    /// is told anything yet, and nothing connects.
    pub fn friends_start(&self, name: &str, colour: u32) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(bad("Wie sollen Freunde dich sehen? Ein Name fehlt."));
        }
        if self.inner.friends.exists() {
            return self.friends_run()?.change(|f, now| f.set_name(name, colour, now));
        }
        let name = name.to_string();
        self.ask_hub(|done| Cmd::Create { name, colour, done })
    }

    /// One of the switches of `n0te_core::friends::SWITCHES`.
    pub fn friends_set(&self, id: &str, on: bool) -> Result<()> {
        let run = self.friends_run()?;
        if id == "instant" {
            run.note(|n| n.instant = on);
            self.inner.friends.tell(Cmd::Around);
            self.inner.friends.tell(Cmd::Look);
            return Ok(());
        }
        let mut s = run.read(|f| f.settings().clone());
        if !choose(&mut s, id, on) {
            return Err(bad("Diesen Schalter gibt es nicht."));
        }
        run.change(|f, now| f.set_settings(s, now))
    }

    /// Own relays in place of n0te's choice (empty: n0te's again).
    pub fn friends_set_relays(&self, relays: &[String]) -> Result<()> {
        let mut list = Vec::new();
        for r in relays.iter().map(|r| r.trim()).filter(|r| !r.is_empty()) {
            let relay = n0te_friends_net::Relay::parse(r).ok_or_else(|| Error::Invalid(format!("„{r}“ ist keine Relay-Adresse.")))?;
            let name = relay.to_string();
            if !list.contains(&name) {
                list.push(name);
            }
        }
        let run = self.friends_run()?;
        let mut s = run.read(|f| f.settings().clone());
        s.relay_list = list;
        run.change(|f, now| f.set_settings(s, now))
    }

    // --- becoming friends ---

    /// A code to show or send: a link, good for one person and 7 days.
    pub fn friends_code(&self) -> Result<String> {
        self.friends_run()?.change(|f, now| f.make_code(now))
    }

    /// What a scanned or pasted code says. Nobody is asked yet.
    pub fn friends_read_code(&self, text: &str) -> Result<view::Code> {
        let c = Code::parse(text).map_err(plain)?;
        let (friend, pending) = self.inner.friends.run().map(|r| r.read(|f| (f.friend(&c.person()).is_some(), f.pending().iter().any(|p| p.person == c.person())))).unwrap_or_default();
        Ok(view::Code { person: c.person().to_string(), name: c.name().to_string(), expires: c.expires(), friend, pending })
    }

    /// Asks the person behind a code. Then both compare the four words ([`News::Words`]).
    pub fn friends_add(&self, text: &str) -> Result<String> {
        let c = Code::parse(text).map_err(plain)?;
        Ok(self.friends_run()?.change(|f, now| f.add_friend(&c, now))?.to_string())
    }

    /// The words are the same (or, for a request without words yet: yes, I want to).
    pub fn friends_confirm(&self, person: &str) -> Result<()> {
        let p = id(person)?;
        self.friends_run()?.change(|f, now| f.confirm(&p, now))
    }

    pub fn friends_decline(&self, person: &str) -> Result<()> {
        let p = id(person)?;
        self.friends_run()?.change(|f, _| f.decline(&p))
    }

    // --- one friend ---

    /// One of [`Rules`]' switches for a friend.
    pub fn friends_rule(&self, person: &str, rule: &str, on: bool) -> Result<()> {
        let (run, p) = (self.friends_run()?, id::<PersonId>(person)?);
        let mut r = run.read(|f| f.rules(&p).cloned()).ok_or_else(|| bad("Das ist kein Freund mehr."))?;
        if !allow(&mut r, rule, on) {
            return Err(bad("Diesen Schalter gibt es nicht."));
        }
        run.change(|f, now| f.set_rules(&p, r, now))?;
        if rule == "write" {
            for (w, _) in self.inner.show_shares(&run).into_iter().filter(|(w, _)| w.person == person) {
                let _ = self.set_role(&w.invite, if w.write && on { Role::ReadWrite } else { Role::Read });
            }
        }
        if rule.starts_with("see_") {
            // What they saw so far goes with the connection.
            for l in run.links_of(&p) {
                run.links.close(&l.id, b"again");
            }
        }
        Ok(())
    }

    /// Ends what is shared with somebody.
    fn unshare_all(&self, run: &Run, person: &str) {
        for (w, _) in self.inner.show_shares(run).into_iter().filter(|(w, _)| w.person == person) {
            let _ = self.revoke(&w.invite);
        }
        run.note(|n| n.shares.retain(|s| s.person != person));
    }

    /// Nothing comes from them and nothing goes to them any more; notebooks shared with them are
    /// taken back. They aren't told.
    pub fn friends_block(&self, person: &str, on: bool) -> Result<()> {
        let (run, p) = (self.friends_run()?, id::<PersonId>(person)?);
        if !on {
            return run.change(|f, now| f.unblock(&p, now));
        }
        run.change(|f, now| f.block(&p, now))?;
        self.unshare_all(&run, person);
        Ok(())
    }

    /// No friends any more. `with_chat`: the conversation goes too (here and on own devices).
    pub fn friends_remove(&self, person: &str, with_chat: bool) -> Result<()> {
        let (run, p) = (self.friends_run()?, id::<PersonId>(person)?);
        self.unshare_all(&run, person);
        run.change(|f, now| f.remove_friend(&p, with_chat, now))
    }

    /// "Anstupsen": arrives if they are connected right now.
    pub fn friends_nudge(&self, person: &str) -> Result<bool> {
        let (run, p) = (self.friends_run()?, id::<PersonId>(person)?);
        let there = !run.links_of(&p).is_empty();
        if there {
            run.change(|f, _| {
                f.signal(&p, Signal::Nudge);
                Ok(())
            })?;
        }
        Ok(there)
    }

    // --- conversations ---

    /// Messages of a conversation, the oldest first: the last `limit`, or those before the one
    /// `before` stands for ([`Message::cursor`]).
    pub fn friends_messages(&self, chat: &str, before: &str, limit: usize) -> Result<Vec<Message>> {
        let (run, chat) = (self.friends_run()?, id::<ChatId>(chat)?);
        let before = match before.split_once('/') {
            Some((n, m)) => Some((n.parse().map_err(|_| bad("unlesbar"))?, id::<MsgId>(m)?)),
            None => None,
        };
        let msgs = run.read(|f| f.chat(&chat).map(|c| c.messages(before, limit.clamp(1, PAGE))).unwrap_or_default());
        Ok(self.inner.show_messages(&run, &chat, msgs))
    }

    pub fn friends_message(&self, chat: &str, message: &str) -> Result<Option<Message>> {
        Ok(self.inner.show_message(&*self.friends_run()?, &id(chat)?, &id(message)?))
    }

    /// Sends a message. Files are given by [`ShownFile::path`] (and `what`, `name`, `pages`): a
    /// copy is kept until friends have fetched it.
    pub fn friends_send(&self, chat: &str, parts: Vec<Shown>, reply: &str) -> Result<String> {
        let (run, chat) = (self.friends_run()?, id::<ChatId>(chat)?);
        let reply = if reply.is_empty() { None } else { Some(id(reply)?) };
        let parts = keep_parts(&run, parts, &[])?;
        Ok(run.change(|f, now| f.send(&chat, parts, reply, now))?.to_string())
    }

    /// Sticks a note on a page: the first part says where ([`Shown::Place`]).
    pub fn friends_stick(&self, chat: &str, parts: Vec<Shown>) -> Result<String> {
        let (run, chat) = (self.friends_run()?, id::<ChatId>(chat)?);
        let mut parts = keep_parts(&run, parts, &[])?;
        if parts.is_empty() || !matches!(parts[0], n0te_friends::Part::Place(_)) {
            return Err(bad("Der Zettel braucht eine Stelle."));
        }
        let n0te_friends::Part::Place(place) = parts.remove(0) else { unreachable!() };
        if parts.is_empty() {
            return Err(plain(n0te_friends::Error::Empty));
        }
        Ok(run.change(|f, now| f.stick(&chat, place, parts, now))?.to_string())
    }

    /// Changes an own message (all its parts are given anew; its files by their `hash`).
    pub fn friends_edit(&self, chat: &str, message: &str, parts: Vec<Shown>) -> Result<()> {
        let (run, chat, m) = (self.friends_run()?, id::<ChatId>(chat)?, id::<MsgId>(message)?);
        let old = run.read(|f| f.chat(&chat)?.message(&m)).map(|m| m.parts).unwrap_or_default();
        let parts = keep_parts(&run, parts, &old)?;
        run.change(|f, now| f.edit(&chat, &m, parts, now))
    }

    /// Takes an own message back. A notebook shared with it that nobody took is taken back too.
    pub fn friends_delete(&self, chat: &str, message: &str) -> Result<()> {
        let (run, c, m) = (self.friends_run()?, id::<ChatId>(chat)?, id::<MsgId>(message)?);
        run.change(|f, now| f.delete(&c, &m, now))?;
        for (w, s) in self.inner.show_shares(&run) {
            if w.message == message && !s.taken {
                self.friends_unshare(&w.invite)?;
            }
        }
        Ok(())
    }

    /// A note is done, or not after all.
    pub fn friends_done(&self, chat: &str, note: &str, done: bool) -> Result<()> {
        let (c, m) = (id(chat)?, id(note)?);
        self.friends_run()?.change(|f, now| f.set_done(&c, &m, done, now))
    }

    /// The messages that answer one, oldest first.
    pub fn friends_answers(&self, chat: &str, message: &str) -> Result<Vec<Message>> {
        let (run, c, m) = (self.friends_run()?, id::<ChatId>(chat)?, id::<MsgId>(message)?);
        let list = run.read(|f| f.chat(&c).map(|x| x.answers(&m))).unwrap_or_default();
        Ok(self.inner.show_messages(&run, &c, list))
    }

    /// Puts a sign under someone else's message in place of the own one ("": takes it back).
    pub fn friends_react(&self, chat: &str, message: &str, sign: &str) -> Result<()> {
        if !sign.is_empty() && !view::SIGNS.iter().any(|s| s.0 == sign) {
            return Err(bad("Das Zeichen gibt es nicht."));
        }
        let (c, m) = (id(chat)?, id(message)?);
        self.friends_run()?.change(|f, now| f.react(&c, &m, Some(sign).filter(|s| !s.is_empty()), now))
    }

    /// The notes on a page, from all conversations. Asked on opening a page, so it never keeps
    /// one waiting: nothing yet while friends are still being opened, or when they are busy for
    /// longer than a moment (`News::Changed` comes when it is worth asking again).
    pub fn friends_notes(&self, notebook: &str, sheet: &str) -> Vec<Message> {
        let part = &self.inner.friends;
        let Some(run) = part.run() else { return vec![] };
        // (Pages that still wait for an answer: then there's no point in asking more.)
        if part.asking.fetch_add(1, Ordering::SeqCst) >= 4 {
            part.asking.fetch_sub(1, Ordering::SeqCst);
            return vec![];
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (inner, notebook, sheet) = (self.inner.clone(), notebook.to_string(), sheet.to_string());
        let look = move || {
            let mut by: BTreeMap<ChatId, Vec<n0te_friends::Message>> = BTreeMap::new();
            for (c, m) in run.read(|f| f.notes_on(&notebook, &sheet)) {
                by.entry(c).or_default().push(m);
            }
            let notes: Vec<Message> = by.into_iter().flat_map(|(c, m)| inner.show_messages(&run, &c, m)).collect();
            inner.friends.asking.fetch_sub(1, Ordering::SeqCst);
            if tx.send(notes).is_err() {
                inner.friends.tell(Cmd::Look);
            }
        };
        if std::thread::Builder::new().name("n0te-friends-notes".into()).spawn(look).is_err() {
            part.asking.fetch_sub(1, Ordering::SeqCst);
        }
        rx.recv_timeout(Duration::from_millis(150)).unwrap_or_default()
    }

    /// The conversation is on the screen: everything in it was seen, and its people are looked
    /// for right away.
    pub fn friends_read(&self, chat: &str) -> Result<()> {
        let (run, c) = (self.friends_run()?, id::<ChatId>(chat)?);
        self.inner.friends.tell(Cmd::Talk(c));
        if run.read(|f| f.chat(&c).is_none()) {
            return Ok(());
        }
        run.change(|f, now| f.mark_read(&c, now))
    }

    /// "Schreibt gerade" (say it again every few seconds while it is true; `label`: the page, if
    /// they are writing on one).
    pub fn friends_typing(&self, chat: &str, label: &str) -> Result<()> {
        let (run, chat) = (self.friends_run()?, id::<ChatId>(chat)?);
        run.change(|f, _| {
            let me = f.my_card().person;
            let people: Vec<PersonId> = match f.groups().into_iter().find(|g| g.chat == chat) {
                Some(g) => g.members.into_iter().map(|m| m.0).filter(|p| *p != me).collect(),
                None => f.friends().into_iter().filter(|p| f.chat_with(p) == chat).collect(),
            };
            for p in people {
                f.signal(&p, Signal::Typing { chat, label: label.to_string() });
            }
            Ok(())
        })
    }

    /// Fetches a file somebody offered ([`News::File`] says how it goes).
    pub fn friends_fetch(&self, chat: &str, message: &str, hash: &str) -> Result<()> {
        let hash = files::hash_of(hash).ok_or_else(|| bad("unlesbar"))?;
        self.friends_run()?.want(&id(chat)?, &id(message)?, &hash)
    }

    // --- groups ---

    /// Invites friends to a new group: they are in it once they said yes
    /// ([`Engine::friends_group_accept`]).
    pub fn friends_group(&self, name: &str, people: &[String]) -> Result<String> {
        let people = people.iter().map(|p| id(p)).collect::<Result<Vec<PersonId>>>()?;
        Ok(self.friends_run()?.change(|f, now| f.create_group(name.trim(), &people, now))?.to_string())
    }

    /// Yes to an invitation ([`view::Group::invited`]). What was written since comes now.
    pub fn friends_group_accept(&self, chat: &str) -> Result<()> {
        let c = id(chat)?;
        self.friends_run()?.change(|f, now| f.accept_group(&c, now))
    }

    /// Out of a group and its conversation away, on all own devices.
    pub fn friends_group_delete(&self, chat: &str) -> Result<()> {
        let c = id(chat)?;
        self.unshare_group(&*self.friends_run()?, chat);
        self.friends_run()?.change(|f, now| f.delete_group(&c, now))
    }

    /// Invites one more.
    pub fn friends_group_add(&self, chat: &str, person: &str) -> Result<()> {
        let (c, p) = (id(chat)?, id(person)?);
        self.friends_run()?.change(|f, now| f.add_member(&c, &p, now))
    }

    /// Takes somebody out of a group, and out of the notebooks this device shared with it.
    pub fn friends_group_remove(&self, chat: &str, person: &str) -> Result<()> {
        let (run, c, p) = (self.friends_run()?, id(chat)?, id(person)?);
        let devices: Vec<String> = run.read(|f| f.friend(&p).map(|c| c.devices.iter().map(|d| node(&d.endpoint)).collect()).unwrap_or_default());
        run.change(|f, now| f.remove_member(&c, &p, now))?;
        for (w, _) in self.inner.show_shares(&run).into_iter().filter(|(w, _)| w.chat == chat && w.person.is_empty()) {
            self.inner.ban(&w.invite, &devices);
        }
        Ok(())
    }

    pub fn friends_group_rename(&self, chat: &str, name: &str) -> Result<()> {
        let c = id(chat)?;
        self.friends_run()?.change(|f, now| f.rename_group(&c, name.trim(), now))
    }

    /// Mutes a conversation on this device: no notification, its messages don't count in
    /// `Overview::unread`. Nobody else hears of it.
    pub fn friends_chat_quiet(&self, chat: &str, on: bool) -> Result<()> {
        let c = id::<ChatId>(chat)?.to_string();
        let run = self.friends_run()?;
        if on && !run.read(|f| f.chats().iter().any(|r| r.chat.to_string() == c)) {
            return Err(bad("Diese Unterhaltung gibt es nicht."));
        }
        run.note(|n| if on { n.muted.insert(c) } else { n.muted.remove(&c) });
        self.inner.friends.tell(Cmd::Look);
        Ok(())
    }

    /// Deletes a conversation that was kept after its friend was removed
    /// ([`view::ChatRow::former`]), on every own device.
    pub fn friends_chat_delete(&self, chat: &str) -> Result<()> {
        let (run, c) = (self.friends_run()?, id::<ChatId>(chat)?);
        run.change(|f, now| f.delete_chat(&c, now))
    }

    /// Out of a group (the conversation stays to be read), or no to an invitation.
    pub fn friends_group_leave(&self, chat: &str) -> Result<()> {
        let (run, c) = (self.friends_run()?, id(chat)?);
        run.change(|f, now| f.leave_group(&c, now))?;
        self.unshare_group(&run, chat);
        Ok(())
    }

    fn unshare_group(&self, run: &Run, chat: &str) {
        for (w, _) in self.inner.show_shares(run).into_iter().filter(|(w, _)| w.chat == chat && w.person.is_empty()) {
            let _ = self.revoke(&w.invite);
        }
    }

    // --- notebooks ---

    /// Shares a notebook in a conversation: an invitation "für eine Person" for a friend, one for
    /// everybody in it for a group. `text` goes with it. Returns the message.
    pub fn friends_share(&self, chat: &str, notebook: &str, write: bool, text: &str) -> Result<String> {
        let (run, c) = (self.friends_run()?, id::<ChatId>(chat)?);
        let who = run.read(|f| f.friends().into_iter().find(|p| f.chat_with(p) == c));
        let person = who.map(|p| p.to_string()).unwrap_or_default();
        let may = write && who.and_then(|p| run.read(|f| f.rules(&p).map(|r| r.write))).unwrap_or(true);
        let role = if may { Role::ReadWrite } else { Role::Read };
        // The same notebook again: the same invitation.
        let old = self.inner.show_shares(&run).into_iter().find(|(w, s)| w.chat == chat && s.notebook == notebook);
        let (invite, link, new) = match old {
            Some((w, _)) => {
                self.set_role(&w.invite, role)?;
                let link = self.list_invites().into_iter().find(|i| i.id == w.invite).map(|i| i.link).unwrap_or_default();
                (w.invite, link, false)
            }
            None => {
                let link = self.create_invite_with(notebook, role, 0, InviteOptions { person: who.is_some(), ..InviteOptions::default() })?;
                let id = self.list_invites().into_iter().find(|i| i.link == link).map(|i| i.id).unwrap_or_default();
                (id, link, true)
            }
        };
        let title = self.inner.lib.load_notebook(notebook)?.title();
        let mut parts = vec![n0te_friends::Part::Share { link, title, write: may }];
        if !text.trim().is_empty() {
            parts.push(n0te_friends::Part::Text(text.to_string()));
        }
        match run.change(|f, now| f.send(&c, parts, None, now)) {
            Ok(m) => {
                run.note(|n| {
                    n.shares.retain(|s| s.invite != invite);
                    n.shares.push(SharedWith { invite, person, chat: chat.to_string(), message: m.to_string(), write });
                });
                Ok(m.to_string())
            }
            Err(e) => {
                if new {
                    let _ = self.revoke(&invite);
                }
                Err(e)
            }
        }
    }

    /// Takes a shared notebook back (they keep what they have, nothing new comes).
    pub fn friends_unshare(&self, invite: &str) -> Result<()> {
        let run = self.friends_run()?;
        self.revoke(invite)?;
        run.note(|n| n.shares.retain(|s| s.invite != invite));
        Ok(())
    }

    // --- own devices ---

    /// Two own devices have friends each ([`Overview::twin`]): this one takes the other's. Its own
    /// profile is put aside, its friends don't reach it any more.
    pub fn friends_use_other(&self, device: &str) -> Result<()> {
        let e = endpoint(device).ok_or_else(|| bad("unbekanntes Gerät"))?;
        self.ask_hub(|done| Cmd::GiveUp { take: Some(e), done })
    }

    /// Takes an own device off the profile (lost, sold): friends are told, nothing more goes to
    /// it. Of those that came by way of it ([`view::MyDevice::brings`]) only `keep` stay. Their
    /// pairing with this device ends too. (Other own devices ask first: [`Overview::paused`].)
    /// `gone`: those the user was shown and didn't tick. Whoever else goes along came while they
    /// were choosing, and is asked about.
    pub fn friends_remove_device(&self, device: &str, keep: &[String], gone: &[String]) -> Result<()> {
        let (run, d) = (self.friends_run()?, id(device)?);
        if run.read(|f| f.my_device() == d) {
            return Err(bad("Das geht nur von einem anderen Gerät aus."));
        }
        let keep = keep.iter().map(|k| id(k)).collect::<Result<Vec<_>>>()?;
        let took = lock(&run.taking);
        let (before, name) = run.read(|f| (own_ids(f), f.my_card().device(&d).map(|d| n0te_friends::clean(&d.name, 64)).unwrap_or_default()));
        run.change(|f, now| f.remove_device(&d, &keep, now))?;
        let left = run.read(own_ids);
        let cloud = self.inner.cloud_linked();
        run.note(|n| {
            n.taken.extend(before.into_iter().filter(|x| !left.contains(x) && (*x == d.to_string() || gone.contains(x))));
            n.tell_removed(view::Removed { id: d.to_string(), name, cloud, ..view::Removed::default() });
        });
        drop(took);
        self.inner.friends.tell(Cmd::Me);
        Ok(())
    }

    /// The notice about a device that was taken off here ([`Overview::removed`]) was read.
    pub fn friends_removed_read(&self, device: &str) -> Result<()> {
        self.friends_run()?.note(|n| n.removed.retain(|r| r.id != device));
        self.inner.friends.tell(Cmd::Me);
        Ok(())
    }

    /// "{name} wurde entfernt. Stimmt das?" ([`Overview::paused`]). Yes: the pairing ends here too.
    /// No, while there is a profile: the user says which devices are theirs, all of them
    /// ([`Engine::friends_settle_devices`]), and sync goes on by that.
    pub fn friends_paused_answer(&self, device: &str, right: bool) -> Result<()> {
        let part = &self.inner.friends;
        let node = lock(&part.paused).devices.iter().find(|(_, q)| q.id == device).map(|(e, _)| e.clone()).ok_or_else(|| bad("Das ist schon beantwortet."))?;
        if !right && part.exists() {
            return Err(bad("Sag n0te, welche Geräte dir gehören."));
        }
        if right {
            self.inner.forget_device(&node);
        }
        part.pause(&self.inner, |p| drop(p.devices.remove(&node)));
        part.tell(Cmd::Me);
        Ok(())
    }

    /// "Diese gehören mir", of the devices in [`Overview::unclear`]: this one always does. All
    /// others go, for good. Also the "no" to a device in [`Overview::paused`]: then of all own
    /// devices and all paused ones. Friends who heard of both sides compare words again.
    /// `others`: the ones that were shown and not chosen; only their pairing ends without a question.
    pub fn friends_settle_devices(&self, mine: &[String], others: &[String]) -> Result<()> {
        let run = self.friends_run()?;
        let part = &self.inner.friends;
        if run.read(|f| f.devices_in_question().is_empty()) && lock(&part.paused).devices.is_empty() {
            return Err(bad("Deine Geräte sind sich einig."));
        }
        let mine = mine.iter().map(|k| id(k)).collect::<Result<Vec<DeviceId>>>()?;
        let took = lock(&run.taking);
        let said: HashSet<String> = mine.iter().map(|d| d.to_string()).collect();
        run.change(|f, now| f.settle_devices(&mine, now))?;
        let left = run.read(own_ids);
        run.note(|n| n.taken.extend(others.iter().filter(|d| !said.contains(*d) && !left.contains(*d)).cloned()));
        drop(took);
        // (Their own word, whatever the list still knows of it.)
        part.pause(&self.inner, |p| p.devices.retain(|_, q| !said.contains(&q.id)));
        self.inner.friends.tell(Cmd::Me);
        Ok(())
    }

    /// Puts this device's profile aside, to start anew: after it was taken off, or when its key
    /// is damaged. An own device with a profile hands it over again if it may.
    pub fn friends_forget(&self) -> Result<()> {
        if !self.inner.friends.exists() {
            return Ok(());
        }
        self.inner.friends.tell(Cmd::Open);
        self.ask_hub(|done| Cmd::GiveUp { take: None, done })
    }

    // --- for tests ---

    /// Where a friend's device is (here there is no lookup).
    #[doc(hidden)]
    pub fn friends_where(&self, addr: EndpointAddr) {
        self.inner.friends.tell(Cmd::Where(addr));
    }
    /// Nobody is answered, asked or waited for. (True too where friends never ran.)
    #[doc(hidden)]
    pub fn friends_idle(&self) -> bool {
        let part = &self.inner.friends;
        let (tx, rx) = std::sync::mpsc::channel();
        part.tell(Cmd::Idle(tx));
        // (No thread: nobody to answer.)
        rx.recv_timeout(Duration::from_secs(5)).unwrap_or(part.run().is_none() && lock(&part.hub).is_none())
    }
    /// Friends hang: everything of theirs waits for so long.
    #[doc(hidden)]
    pub fn friends_hang(&self, how_long: Duration) {
        if let Some(run) = self.inner.friends.run() {
            std::thread::spawn(move || {
                let _f = lock(&run.friends);
                std::thread::sleep(how_long);
            });
        }
    }

    // --- coming and going ---

    /// Phones and tablets: n0te is in front (`true`) or not. Asleep nothing connects and nothing
    /// is asked, except with "Sofort" and in a round.
    pub fn friends_awake(&self, on: bool) {
        self.inner.friends.around(|a| a.awake = on);
    }

    /// How the device is connected (Android tells; the others are always taken as online).
    pub fn friends_network(&self, online: bool, metered: bool) {
        self.inner.friends.around(|a| (a.online, a.metered) = (online, metered));
    }

    /// Whether to wake up for friends, and after how many seconds (0: not at all).
    pub fn friends_wants_waking(&self) -> u64 {
        self.inner.friends.run().map_or(0, |r| wants(&r.friends, r.now()))
    }

    /// Asks everywhere once (background work): blocks for `budget` at most.
    pub fn friends_round(&self, budget: Duration) -> view::Round {
        let Some(run) = self.inner.friends.run() else { return view::Round::default() };
        let r = run.net.round(budget);
        view::Round { news: vec![], waiting: r.waiting as u32, finished: r.finished, again: wants(&run.friends, run.now()) }
    }
}

pub(super) fn wants(f: &Mutex<Friends>, now: Millis) -> u64 {
    Net::wants_waking(&mut lock(f), now).map_or(0, |d| d.as_secs().max(1))
}
