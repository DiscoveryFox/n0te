//! A small world: people with devices, connections, relays that behave badly, and a clock.
#![allow(dead_code)]

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

use n0te_friends::testing::SeededRandom;
use n0te_friends::*;

pub const START: Millis = 1_797_000_000_000;

pub struct Dev {
    pub f: Friends,
    pub dir: PathBuf,
    pub endpoint: Endpoint,
    pub online: bool,
    /// How far its clock is off.
    pub skew: i64,
    fetched: HashSet<usize>,
    pub events: Vec<Event>,
}

#[derive(Default)]
pub struct Relay {
    pub kept: Vec<(usize, [u8; 32], Vec<u8>)>,
    pub up: bool,
    /// Says yes and keeps nothing (and doesn't notice).
    pub forgets: bool,
    /// Percent of what is kept that gets lost, doubled or changed when fetched.
    pub loses: u64,
    pub doubles: u64,
    pub lies: u64,
}

pub struct World {
    pub now: Millis,
    pub devs: Vec<Dev>,
    /// Which devices can reach each other directly.
    pub links: BTreeSet<(usize, usize)>,
    pub relays: Vec<Relay>,
    /// Whether there is a Drive where the senders put big things, and what lies in it.
    pub drive: bool,
    pub files: Vec<Vec<u8>>,
    /// Percent of direct sends that vanish.
    pub drop: u64,
    pub rng: SeededRandom,
    root: PathBuf,
    count: usize,
    /// Every byte string that went over a relay or a direct way.
    pub seen: Vec<Vec<u8>>,
}

struct Direct {
    ends: Vec<Endpoint>,
}
impl Way for Direct {
    fn id(&self) -> String {
        "direct".into()
    }
    fn kind(&self) -> WayKind {
        WayKind::Direct
    }
    fn limit(&self) -> usize {
        1 << 20
    }
    fn delay(&self) -> Millis {
        0
    }
    fn reaches(&self, to: &Target) -> bool {
        to.endpoints.iter().any(|e| self.ends.contains(e))
    }
}
struct RelayWay(usize);
impl Way for RelayWay {
    fn id(&self) -> String {
        format!("relay:{}", self.0)
    }
    fn kind(&self) -> WayKind {
        WayKind::Relay
    }
    fn limit(&self) -> usize {
        n0te_friends::parcel::RELAY_PIECE
    }
    fn delay(&self) -> Millis {
        2000
    }
    fn reaches(&self, _: &Target) -> bool {
        true
    }
}

struct DriveWay;
impl Way for DriveWay {
    fn id(&self) -> String {
        "drive".into()
    }
    fn kind(&self) -> WayKind {
        WayKind::Drive
    }
    fn limit(&self) -> usize {
        n0te_friends::parcel::MAX_PARCEL
    }
    fn least(&self) -> usize {
        50_000
    }
    fn delay(&self) -> Millis {
        20_000
    }
    fn reaches(&self, _: &Target) -> bool {
        true
    }
}

impl World {
    pub fn new(name: &str) -> World {
        let root = std::env::temp_dir().join(format!("n0te-friends-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        World { now: START, devs: vec![], links: BTreeSet::new(), relays: vec![], drive: false, files: vec![], drop: 0, rng: SeededRandom::new(77), root, count: 0, seen: vec![] }
    }

    pub fn dir(&mut self) -> (PathBuf, Endpoint, Box<SeededRandom>) {
        self.count += 1;
        let mut e = [0u8; 32];
        e[..8].copy_from_slice(&(self.count as u64).to_le_bytes());
        (self.root.join(format!("d{}", self.count)), e, Box::new(SeededRandom::new(1000 + self.count as u64)))
    }

    pub fn put(&mut self, f: Friends, dir: PathBuf, endpoint: Endpoint) -> usize {
        self.devs.push(Dev { f, dir, endpoint, online: true, skew: 0, fetched: HashSet::new(), events: vec![] });
        self.devs.len() - 1
    }

    pub fn person(&mut self, name: &str) -> usize {
        let (dir, e, rng) = self.dir();
        drop(Friends::create(&dir, name, 0xFF00_88FF, e, "Tablet", self.now, rng).unwrap());
        self.count += 100;
        let f = Friends::open_fast(&dir, Box::new(SeededRandom::new(5000 + self.count as u64))).unwrap();
        self.put(f, dir, e)
    }

    /// Another device of the person of `of`.
    pub fn device(&mut self, of: usize, name: &str) -> usize {
        let (dir, e, mut rng) = self.dir();
        let new = NewDevice::new(e, name, &mut *rng);
        let now = self.now;
        let bundle = self.devs[of].f.add_device(&new.entry(now), &e, now).unwrap();
        let f = Friends::join(&dir, new, &bundle, rng).unwrap();
        self.put(f, dir, e)
    }

    pub fn time(&self, d: usize) -> Millis {
        self.now.saturating_add_signed(self.devs[d].skew)
    }

    pub fn link(&mut self, a: usize, b: usize) {
        self.links.insert((a.min(b), a.max(b)));
        let (ea, eb, ta, tb) = (self.devs[a].endpoint, self.devs[b].endpoint, self.time(a), self.time(b));
        self.devs[a].f.met(&eb, ta).unwrap();
        self.devs[b].f.met(&ea, tb).unwrap();
    }
    pub fn unlink(&mut self, a: usize, b: usize) {
        self.links.remove(&(a.min(b), a.max(b)));
    }
    pub fn relay(&mut self) -> usize {
        self.relays.push(Relay { up: true, ..Relay::default() });
        self.relays.len() - 1
    }

    fn linked(&self, a: usize, b: usize) -> bool {
        self.devs[a].online && self.devs[b].online && self.links.contains(&(a.min(b), a.max(b)))
    }

    /// Once round everybody.
    pub fn step(&mut self) {
        for d in 0..self.devs.len() {
            if !self.devs[d].online {
                continue;
            }
            self.fetch(d);
            let ends: Vec<Endpoint> = (0..self.devs.len()).filter(|o| *o != d && self.linked(d, *o)).map(|o| self.devs[o].endpoint).collect();
            let direct = Direct { ends };
            let relays: Vec<RelayWay> = (0..self.relays.len()).filter(|r| self.relays[*r].up).map(RelayWay).collect();
            let mut ways: Vec<&dyn Way> = vec![&direct];
            ways.extend(relays.iter().map(|r| r as &dyn Way));
            if self.drive {
                ways.push(&DriveWay);
            }
            let t = self.time(d);
            for x in self.devs[d].f.pump(t, &ways) {
                self.seen.extend(x.wires.iter().cloned());
                if x.way == "drive" {
                    let w = x.wires.into_iter().next().unwrap();
                    let (hash, size) = (n0te_friends::parcel::parcel_hash(&w), w.len() as u32);
                    self.files.push(w);
                    self.devs[d].f.placed(x.ticket, &format!("{}", self.files.len() - 1), hash, size, t).unwrap();
                    continue;
                }
                let how = if x.way == "direct" {
                    let to: Vec<usize> = (0..self.devs.len()).filter(|o| self.linked(d, *o) && x.to.endpoints.contains(&self.devs[*o].endpoint)).collect();
                    let o = to[self.rng.below(to.len() as u64) as usize];
                    if self.rng.below(100) >= self.drop {
                        let (me, t) = (self.devs[d].endpoint, self.time(o));
                        for w in &x.wires {
                            let _ = self.devs[o].f.receive(w, Some(&me), t);
                        }
                    }
                    Outcome::Handed
                } else {
                    let r: usize = x.way[6..].parse().unwrap();
                    if !self.relays[r].forgets {
                        for w in x.wires {
                            assert!(w.len() * 4 / 3 + 600 < 30_000, "fits a relay");
                            self.count += 1;
                            let n = self.count;
                            self.relays[r].kept.push((n, x.to.address, w));
                        }
                    }
                    Outcome::Stored
                };
                self.devs[d].f.sent(x.ticket, how, t).unwrap();
            }
            for e in self.devs[d].f.events() {
                if let Event::Lies { place, hash, size, .. } = &e {
                    let w = self.files[place.parse::<usize>().unwrap()].clone();
                    assert!(n0te_friends::parcel::parcel_hash(&w) == *hash && w.len() == *size as usize);
                    self.devs[d].f.receive(&w, None, t).unwrap();
                }
                self.devs[d].events.push(e);
            }
            let e = self.devs[d].f.events();
            self.devs[d].events.extend(e);
        }
    }

    fn fetch(&mut self, d: usize) {
        let t = self.time(d);
        let boxes: HashSet<[u8; 32]> = self.devs[d].f.mailboxes(t).into_iter().map(|m| m.address).collect();
        let mut got = Vec::new();
        for r in self.relays.iter().filter(|r| r.up) {
            for (n, a, b) in &r.kept {
                if !boxes.contains(a) || self.devs[d].fetched.contains(n) {
                    continue;
                }
                self.devs[d].fetched.insert(*n);
                if self.rng.below(100) < r.loses {
                    continue;
                }
                let mut b = b.clone();
                if self.rng.below(100) < r.lies {
                    let i = self.rng.below(b.len() as u64) as usize;
                    b[i] ^= 0x55;
                }
                if self.rng.below(100) < r.doubles {
                    got.push(b.clone());
                }
                got.push(b);
            }
        }
        // In any order.
        for i in (1..got.len()).rev() {
            let j = self.rng.below(i as u64 + 1) as usize;
            got.swap(i, j);
        }
        for b in got {
            let _ = self.devs[d].f.receive(&b, None, t);
        }
    }

    /// `minutes` pass, a step each.
    pub fn run(&mut self, minutes: u64) {
        for _ in 0..minutes {
            self.step();
            self.now += MINUTE;
        }
    }

    /// Days pass, a step each: so n0te notices that they did.
    pub fn days(&mut self, n: u64) {
        for _ in 0..n {
            self.step();
            self.now += DAY;
        }
        self.step();
    }

    /// Everybody asked says yes to a group.
    pub fn accept(&mut self, who: &[usize], g: &ChatId) {
        for d in who {
            let t = self.time(*d);
            self.devs[*d].f.accept_group(g, t).unwrap();
        }
        self.run(2);
    }

    pub fn id(&self, d: usize) -> PersonId {
        self.devs[d].f.my_card().person
    }

    /// Two people become friends over a direct connection, which is gone afterwards.
    pub fn befriend(&mut self, a: usize, b: usize) {
        let (ta, tb) = (self.time(a), self.time(b));
        let link = self.devs[a].f.make_code(ta).unwrap();
        self.devs[b].f.add_friend(&Code::parse(&link).unwrap(), tb).unwrap();
        self.link(a, b);
        self.run(3);
        let (pa, pb) = (self.id(a), self.id(b));
        let words = |w: &World, d: usize, p: PersonId| w.devs[d].f.pending().into_iter().find(|x| x.person == p).unwrap().words.unwrap();
        assert_eq!(words(self, a, pb), words(self, b, pa));
        let (ta, tb) = (self.time(a), self.time(b));
        self.devs[a].f.confirm(&pb, ta).unwrap();
        self.devs[b].f.confirm(&pa, tb).unwrap();
        self.run(3);
        assert!(self.devs[a].f.friend(&pb).is_some() && self.devs[b].f.friend(&pa).is_some());
        self.unlink(a, b);
    }

    pub fn chat(&self, a: usize, b: usize) -> ChatId {
        self.devs[a].f.chat_with(&self.id(b))
    }

    pub fn say(&mut self, d: usize, chat: &ChatId, text: &str) -> MsgId {
        let t = self.time(d);
        self.devs[d].f.send(chat, vec![Part::Text(text.into())], None, t).unwrap()
    }

    pub fn texts(&self, d: usize, chat: &ChatId) -> Vec<String> {
        let Some(c) = self.devs[d].f.chat(chat) else { return vec![] };
        c.messages(None, usize::MAX).into_iter().flat_map(|m| m.parts).filter_map(|p| if let Part::Text(t) = p { Some(t) } else { None }).collect()
    }

    pub fn state(&self, d: usize, chat: &ChatId, m: &MsgId) -> State {
        let s = self.devs[d].f.states(chat, m);
        assert_eq!(s.len(), 1);
        s[0].1
    }

    /// The device's program stops and starts again.
    pub fn restart(&mut self, d: usize) {
        self.replace(d, || ());
    }

    /// The same, and something happens to its folder in between.
    pub fn replace(&mut self, d: usize, f: impl FnOnce()) {
        self.count += 1;
        let (dir, seed) = (self.devs[d].dir.clone(), self.count as u64);
        let dummy = self.root.join(format!("dummy{seed}"));
        let empty = Friends::create(&dummy, "x", 0, [0; 32], "x", 0, Box::new(SeededRandom::new(seed))).unwrap();
        drop(std::mem::replace(&mut self.devs[d].f, empty));
        f();
        self.devs[d].f = Friends::open_fast(&dir, Box::new(SeededRandom::new(9000 + seed))).unwrap();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.devs.clear();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
