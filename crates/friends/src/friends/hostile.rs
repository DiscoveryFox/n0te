//! A changed client against the whole. Max is a friend of Alex and Lea and in two groups with them,
//! one of them his own; and he has Lea's old phone, which she took off. With every key and secret
//! of both he sends letters that are valid in every outer respect: any kind, anything in them, in
//! any order, some of them again and again, in between what the four devices of the other two do.
//! What has to hold all the time is in [`Storm::look`], what has to hold afterwards in
//! [`Storm::settle`].

use super::lab::*;
use super::*;
use crate::chat::Known;
use crate::study::{Body as Line, Clock as Watch, Entry, Job, More, Signed, TaskChange, TimerStep};
use crate::person::{Barred, Word};
use crate::testing::SeededRandom;

/// Alex' two devices, Lea's two.
const HONEST: usize = 4;
const LEA: usize = 2;

struct Storm {
    r: Root,
    /// Alex' tablet and laptop, Lea's, and Max.
    f: Vec<Friends>,
    /// Lea's old phone.
    phone: Friends,
    rng: SeededRandom,
    now: Millis,
    seed: u64,
    /// Everything that was ever on its way.
    wires: Vec<Vec<u8>>,
    items: Vec<ItemId>,
    /// Lists of devices that he made, his own and Lea's.
    cards: Vec<(Me, Secret)>,
    /// Every secret there is, by the mailboxes it is used for.
    secrets: HashMap<Address, Secret>,
    /// Max' key, and the phone's.
    keys: [Secret; 2],
    max: PersonId,
    own: ChatId,
    g: ChatId,
    his: ChatId,
    count: usize,
    /// The last letter among the four, for messages.
    last: String,
    /// Each letter he sent that was believed, by kind.
    taken: BTreeMap<u16, usize>,
    /// The phone may still object: then Lea's laptop, which only heard of its removal, may be in
    /// doubt too. (Her tablet isn't: there she took it off herself.)
    early: bool,
    /// One of the own devices has turned bad: then nothing is sure any more but that all opens.
    traitor: bool,
}

fn all(f: &[Friends], but: usize) -> Open {
    Open(f.iter().enumerate().filter(|(i, _)| *i != but).map(|(_, x)| x.id.endpoint).collect())
}

impl Storm {
    /// `days` between Lea taking off the phone and the first letter.
    fn new(seed: u64, days: u64) -> Storm {
        let r = Root::new(&format!("storm-{seed}-{days}"));
        let mut now = T;
        let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
        befriend(&mut a, &mut l, &mut now);
        befriend(&mut a, &mut m, &mut now);
        befriend(&mut l, &mut m, &mut now);
        let (pa, pl, pm) = (a.me(), l.me(), m.me());
        let own = a.chat_with(&pl);
        let (a2, l2) = (r.device(&mut a, 4, now), r.device(&mut l, 5, now));
        let g = a.create_group("G", &[pl, pm], now).unwrap();
        let his = m.create_group("H", &[pa, pl], now).unwrap();
        let phone = r.device(&mut l, 6, now);
        let keys = [m.id.keys.seal.clone(), phone.id.keys.seal.clone()];
        let mut s = Storm { r, f: vec![a, a2, l, l2, m], phone, rng: SeededRandom::new(seed), now, seed, wires: vec![], items: vec![], cards: vec![], secrets: HashMap::new(), keys, max: pm, own, g, his, count: 0, last: String::new(), taken: BTreeMap::new(), early: days <= 14, traitor: false };
        s.exchange(4, 0);
        for (i, g) in [(2, s.g), (4, s.g), (0, s.his), (2, s.his)] {
            s.f[i].accept_group(&g, s.now).unwrap();
        }
        s.exchange(4, 0);
        for i in 0..5 {
            s.say(i);
        }
        s.exchange(4, 0);
        let gone = s.phone.device();
        s.f[2].remove_device(&gone, &[], s.now).unwrap();
        s.exchange(4, 0);
        assert!((0..2).all(|i| s.f[i].friend(&pl).unwrap().devices.len() == 2) && s.f[4].groups[&s.g].active());
        for _ in 0..days {
            s.now += DAY;
            s.exchange(1, 0);
        }
        s.cards = vec![(s.f[4].id.me.clone(), s.f[4].id.keys.sign.clone()), (s.phone.id.me.clone(), s.phone.id.keys.sign.clone())];
        s.f.iter_mut().for_each(|f| drop(f.events()));
        s
    }

    fn below(&mut self, n: usize) -> usize {
        self.rng.below(n as u64) as usize
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.rng.below(100) < percent
    }
    fn pick<X: Clone>(&mut self, v: &[X]) -> X {
        v[self.below(v.len())].clone()
    }

    /// Everybody sends what they have. (Max' own n0te goes on too.)
    fn exchange(&mut self, rounds: usize, loss: u64) -> usize {
        let mut sent = 0;
        for _ in 0..rounds {
            for i in 0..self.f.len() {
                let from = self.f[i].id.endpoint;
                for d in { let w = all(&self.f, i); self.f[i].pump(self.now, &[&w]) } {
                    let to: Vec<usize> = (0..self.f.len()).filter(|o| *o != i && d.to.endpoints.contains(&self.f[*o].id.endpoint)).collect();
                    let to = self.pick(&to);
                    // Not for his sake: what waits for him is given to others to carry, and in his
                    // own group he can tell each something else, so that they don't understand
                    // each other. All that is tried again now and then. (Receipts only answer.)
                    let item = self.f[i].out.get(&d.item).cloned();
                    let item = item.as_ref();
                    let list = |x: &Item| dec::<GroupNews>(&x.data).is_ok_and(|n| n.signed.id().is_ok_and(|g| g == self.his));
                    let his = |x: &Item| matches!(x.kind, TAKEN | RECEIPT) || (x.kind == GROUP && list(x)) || matches!(x.rel, Rel::Group(g) | Rel::GroupAt(g, _) if g == self.his) || x.to.iter().all(|t| t.done || t.who == Who::Person(self.max));
                    let age = (self.f[i].age, item.map(|x| x.tries.clone()));
                    // A letter that fills gaps and holds something of his that the other one doesn't
                    // believe: it isn't confirmed, and comes again for half a day.
                    let refused = |x: &Item| {
                        x.kind == RECORDS
                            && x.replace.as_ref().is_some_and(|r| r.starts_with("fill "))
                            && x.msgs.as_ref().is_some_and(|(c, all)| {
                                let (here, there) = (self.f[i].chats.get(c), self.f[to].chats.get(c));
                                all.iter().any(|m| here.and_then(|c| c.record(m)?.head().ok()).is_some_and(|h| h.person == self.max) && there.is_some_and(|c| c.refused.has(m)))
                            })
                    };
                    let ours = i < HONEST && to < HONEST && !item.is_some_and(|x| his(x) || refused(x));
                    if ours {
                        sent += 1;
                        self.last = item.map(|x| format!("{i} to {to}: {:?} {} {:?} born {} sends {:?} at {} by {:?}", x.rel, x.kind, x.replace, x.born, x.to, self.now, d.wires.len())).unwrap_or_default();
                    }
                    self.items.push(d.item);
                    for w in d.wires {
                        if i < HONEST {
                            self.look_at(&w);
                        }
                        if !self.chance(loss) {
                            let r = self.f[to].receive(&w, Some(&from), self.now);
                            if ours {
                                self.last += &format!(" -> {r:?} {age:?}");
                            }
                        }
                        self.wires.push(w);
                    }
                    self.f[i].sent(d.ticket, Outcome::Handed, self.now).unwrap();
                }
            }
            self.now += MINUTE;
        }
        sent
    }

    fn learn(&mut self) {
        let week = parcel::week(self.now);
        let mut all: Vec<(Secret, [u8; 32])> = Vec::new();
        for f in &self.f {
            all.push((f.id.me.own_secret(), f.me().0));
            all.extend(f.friends.iter().flat_map(|(p, x)| [(x.root.clone(), p.0), (x.root.clone(), f.me().0)]));
            all.extend(f.groups.iter().flat_map(|(g, x)| x.secrets.iter().map(|s| (s.1.clone(), g.0))));
        }
        let new = all.iter().flat_map(|(s, to)| (week - 1..=week + 1).map(|w| (parcel::address(s, to, w), s.clone())));
        self.secrets.extend(new);
    }

    /// Even if he had every secret there is: nothing that isn't for him opens with his keys.
    fn look_at(&self, wire: &[u8]) {
        let has = |b: &[u8], t: &str| b.windows(t.len()).any(|w| w == t.as_bytes());
        let Ok(Outer::Parcel(address)) = parcel::outer(wire) else { panic!("a parcel") };
        // (Unknown only while two become friends: under the code's secret.)
        let Some(s) = self.secrets.get(&address) else { return };
        if let Ok(o) = parcel::open(wire, &self.keys[0], s) {
            assert!(!has(&o.letter.data, "privat") && !has(&o.letter.data, "intern"), "{}", o.letter.kind);
        }
        if let Ok(o) = parcel::open(wire, &self.keys[1], s).map(|o| o.letter)
            && !self.f[LEA].my_card().gone.is_empty()
        {
            // (That someone is in doubt because of it, it may know; nothing else.)
            if o.kind == DOUBT && o.data.is_empty() {
                return;
            }
            let own: Own = dec(&o.data).unwrap();
            assert!(o.kind == OWN && own.cards.is_some() && own.friends.is_empty() && own.groups.is_empty() && own.settings.is_none());
        }
    }

    fn say(&mut self, i: usize) {
        self.count += 1;
        let n = self.count;
        let max = self.max;
        let lea = self.f[2].me();
        let (c, t) = match self.below(5) {
            0 | 1 if i < HONEST => (self.own, "privat"),
            2 => (self.his, "seine"),
            3 => (self.f[i].chat_with(&if i == 4 { lea } else { max }), "Max"),
            _ => (self.g, if self.f[i].groups.get(&self.g).is_some_and(|g| g.member(&max).is_some()) { "alle" } else { "intern" }),
        };
        // (To whom it isn't known, or not any more.)
        let _ = self.f[i].send(&c, vec![Part::Text(format!("{t} {n} von {i}."))], None, self.now);
    }

    /// What the others do meanwhile.
    fn act(&mut self) {
        let i = self.below(HONEST);
        let c = self.pick(&[self.own, self.g, self.his]);
        let now = self.now;
        let mine: Vec<MsgId> = self.f[i].chat(&c).map(|c| c.messages(None, 9).iter().filter(|m| m.id.device == self.f[i].device() && !m.deleted).map(|m| m.id).collect()).unwrap_or_default();
        // A timer and tasks, as in every group that learns.
        let g = self.pick(&[self.g, self.his]);
        if self.chance(40)
            && let Some(s) = self.f[i].study(&g, now)
        {
            let who = self.pick(&[None, Some(self.f[0].me()), Some(self.f[2].me())]);
            let (n, max) = (self.below(12), self.max);
            let intern = g == self.g && self.f[i].groups[&g].member(&max).is_none();
            let text = format!("{} {}", if intern { "intern" } else { "Aufgabe" }, self.count);
            let task = if s.tasks.is_empty() { None } else { Some(self.pick(&s.tasks)) };
            // (Nobody takes a tick off his: that is how what he signs is told from what they sign.)
            let (task, his) = (task.as_ref().map(|t| t.id), task.as_ref().is_some_and(|t| t.text.starts_with("Unfug")));
            let _ = match (n, task) {
                (0..=3, _) => self.f[i].put_task(&g, None, TaskChange { text: Some(text), who: Some(who), place: Some(n), ..TaskChange::default() }, now).map(|_| ()),
                (4..=6, Some(t)) => self.f[i].put_task(&g, Some(&t), TaskChange { done: Some(his || n > 4), ..TaskChange::default() }, now).map(|_| ()),
                (7, Some(t)) => self.f[i].put_task(&g, Some(&t), TaskChange { text: Some(text), place: Some(0), ..TaskChange::default() }, now).map(|_| ()),
                (8, Some(t)) => self.f[i].remove_task(&g, &t, now),
                (9, _) => self.f[i].set_timer(&g, TimerStep::Start(25 * MINUTE), now),
                (10, _) => self.f[i].set_timer(&g, TimerStep::Pause, now),
                _ => self.f[i].set_timer(&g, TimerStep::Go, now),
            };
        }
        match self.below(20) {
            0 if !mine.is_empty() => {
                let m = self.pick(&mine);
                let _ = self.f[i].edit(&c, &m, vec![Part::Text(if c == self.own { "privat, neu" } else { "neu" }.into())], now);
            }
            1 if !mine.is_empty() => {
                let m = self.pick(&mine);
                let _ = self.f[i].delete(&c, &m, now);
            }
            2 | 3 => {
                let _ = self.f[i].mark_read(&c, now);
            }
            4 => {
                self.count += 1;
                let seed = self.seed * 1000 + self.count as u64;
                let n = [1, 4, 2, 5][i];
                let kept = |f: &Friends| (f.chats.iter().map(|(id, c)| (*id, c.have().clone(), c.known.clone(), c.messages(None, usize::MAX))).collect::<Vec<_>>(), enc(&f.own_all()), f.out.values().filter(|i| i.receipt).count());
                let before = kept(&self.f[i]);
                let x = std::mem::replace(&mut self.f[i], Friends::create(&self.r.0.join(format!("x{seed}")), "x", 0, [0; 32], "x", 0, Box::new(SeededRandom::new(seed))).unwrap());
                drop(x);
                self.f[i] = self.r.open(n, seed);
                let after = kept(&self.f[i]);
                for (x, y) in after.0.iter().zip(&before.0) {
                    assert!(x.0 == y.0 && x.1 == y.1 && x.3 == y.3, "{i} opened again: {:?}", x.0);
                    assert_eq!(x.2, y.2, "{i} opened again");
                }
                if after != before {
                    let (x, y): (Own, Own) = (dec(&after.1).unwrap(), dec(&before.1).unwrap());
                    assert!(enc(&x.cards) == enc(&y.cards) && x.refused == y.refused, "{i} opened again: the list");
                    assert!(x.friends.iter().zip(&y.friends).all(|(x, y)| enc(x) == enc(y)), "{i} opened again: friends");
                    for (x, y) in x.groups.iter().zip(&y.groups) {
                        let (x, y) = (format!("{x:?}"), format!("{y:?}"));
                        let at = x.bytes().zip(y.bytes()).position(|(a, b)| a != b);
                        let cut = |s: &str, n: usize| String::from_utf8_lossy(&s.as_bytes()[n.saturating_sub(700)..(n + 300).min(s.len())]).into_owned();
                        assert!(at.is_none(), "{i} opened again: {}\n{}", cut(&x, at.unwrap()), cut(&y, at.unwrap()));
                    }
                    panic!("{i} opened again: {}", after.2 == before.2);
                }
            }
            5 | 6 => {
                let o = self.below(HONEST);
                let e = self.f[o].id.endpoint;
                self.f[i].met(&e, now).unwrap();
            }
            7 => {
                let r = self.f[0].rename_group(&self.g, &format!("G{}", self.count), now);
                assert!(r.is_ok() || self.traitor, "{r:?}");
            }
            _ => self.say(i),
        }
    }

    // --- what he makes up -----------------------------------------------------------------------

    fn number(&mut self) -> u64 {
        let n = self.below(40) as u64;
        self.pick(&[0, 1, 2, n, n, n, n, 1000 + n, 9_000, 1 << 47, (1 << 48) - 1, 1 << 48, u64::MAX - 1, u64::MAX])
    }
    fn person(&mut self) -> PersonId {
        let x = PersonId(random(&mut self.rng));
        let v: Vec<PersonId> = [0, 0, 2, 2, 4, 4].iter().map(|i| self.f[*i].me()).chain([x]).collect();
        self.pick(&v)
    }
    fn device(&mut self) -> DeviceId {
        let x = DeviceId(random(&mut self.rng));
        let v: Vec<DeviceId> = self.f.iter().chain([&self.phone]).map(Friends::device).chain([x]).collect();
        self.pick(&v)
    }
    fn barred(&mut self) -> Barred {
        let (off, stay) = (BTreeSet::from([self.device()]), BTreeSet::from([self.device()]));
        dec(&enc(&(off, stay))).unwrap_or_default()
    }
    fn chat(&mut self) -> ChatId {
        let (x, y) = (self.person(), self.person());
        self.pick(&[self.own, self.own, self.g, self.his, ChatId(pair(&x, &y)), ChatId(random(&mut SeededRandom::new(self.seed)))])
    }
    fn msg(&mut self) -> MsgId {
        MsgId { device: self.device(), seq: self.number() }
    }
    fn msgs(&mut self) -> Vec<MsgId> {
        (0..self.below(6)).map(|_| self.msg()).collect()
    }
    fn have(&mut self) -> Have {
        let mut m: BTreeMap<DeviceId, Vec<(u64, u64)>> = BTreeMap::new();
        for _ in 0..self.below(6) {
            let (d, x, y) = (self.device(), self.number(), self.number());
            m.entry(d).or_default().push(if self.chance(80) { (x.min(y), x.max(y)) } else { (x, y) });
        }
        dec(&enc(&m)).unwrap_or_default()
    }
    fn marks(&mut self) -> crate::chat::Marks {
        (0..self.below(6)).map(|_| (self.device(), self.number())).collect()
    }
    fn hash(&mut self) -> [u8; 32] {
        random(&mut self.rng)
    }
    fn item(&mut self) -> ItemId {
        let x = as_id(self.hash());
        if self.items.is_empty() || self.chance(20) { x } else { self.pick(&self.items.clone()) }
    }

    /// Records he signs, in anybody's name, and ones that others signed, whole and changed.
    fn records(&mut self, chat: &ChatId) -> Vec<Record> {
        let mut v = Vec::new();
        for _ in 0..self.below(4) {
            let (key, dev, p) = if self.chance(70) { (self.f[4].id.keys.sign.clone(), self.f[4].device(), self.f[4].me()) } else { (self.phone.id.keys.sign.clone(), self.phone.device(), self.f[2].me()) };
            let p = if self.chance(80) { p } else { self.person() };
            let id = if self.chance(90) { *chat } else { self.chat() };
            let mut c = Chat::new(id, &mut self.rng);
            c.skip_to(self.number());
            let n = self.number();
            c.begin(if self.chance(70) { self.f[4].chat(chat).map_or(0, |c| c.clock()) + n % 50 } else { n });
            let (of, text) = (self.msg(), vec![Part::Text(format!("Unfug {}", self.count))]);
            let say = match self.below(6) {
                0 => Say::Edit { of, parts: text },
                1 => Say::Delete { of },
                2 => Say::Done { of, done: true },
                3 => Say::Note { parts: text },
                _ => Say::Message { reply: Some(of), parts: text },
            };
            if let Ok(m) = c.say(&say, p, dev, &key, self.now) {
                v.extend(c.record(&m).cloned());
            }
        }
        if let Some(c) = self.f[4].chat(chat) {
            let there: Vec<Record> = c.missing(&Have::default(), 0, 1 << 20).0.into_iter().map(|r| r.1).collect();
            for _ in 0..if there.is_empty() { 0 } else { self.below(4) } {
                let mut b = enc(&self.pick(&there));
                if self.chance(30) {
                    let i = self.below(b.len());
                    b[i] ^= 1 << self.below(8);
                }
                v.extend(dec::<Record>(&b));
            }
        }
        v
    }

    /// A list of devices, his own or Lea's as the phone knows it, changed further and further.
    fn list(&mut self) -> Cards {
        if self.chance(15) {
            let i = self.below(5);
            let c = self.f[i].id.me.cards().clone();
            return if self.chance(50) { c } else { c.short() };
        }
        let i = self.below(self.cards.len());
        let (mut me, mut key) = self.cards[i].clone();
        if self.chance(30) {
            // Together with the latest that Lea says.
            let c = self.f[if i == 0 { 4 } else { 2 }].id.me.cards().clone();
            let _ = me.list.learn(&c, self.now);
        }
        let k = DeviceKeys::new(&mut self.rng);
        let (n, off, stay) = (self.number(), vec![self.device(), self.device()], vec![self.device()]);
        let old = me.clone();
        let mut new = None;
        let word = match self.below(8) {
            0 | 1 => {
                new = Some(k.sign.clone());
                Word::Device(k.entry([7; 32], "Neu", 5))
            }
            2 | 3 => Word::Off { off: off.into_iter().filter(|d| d.0 != sign_public(&key)).collect(), stay, against: vec![] },
            4 => Word::Face { name: "Lea".into(), colour: 0, counter: n.min(1 << 48), hints: vec![], seen: vec![] },
            5 => Word::Key { key: self.hash(), seen: vec![] },
            6 => Word::Face { name: "x".into(), colour: 0, counter: me.card().counter + 1, hints: vec!["wss://boese.example".into(); 3], seen: vec![] },
            _ => Word::Face { name: "Lea\u{202E}".into(), colour: 0, counter: me.card().counter + 1, hints: vec![], seen: vec![] },
        };
        me.forge(&key, word);
        if let Some(k) = new.filter(|_| self.chance(50)) {
            key = k;
        }
        let cards = if self.chance(80) { me.cards().clone() } else { me.cards().short() };
        if self.cards.len() < 12 {
            self.cards.push((me, key));
        } else if self.chance(50) {
            self.cards[i] = (me, key);
        } else if self.chance(20) {
            self.cards[i] = (old, key);
        }
        cards
    }

    /// The list of a group, signed by him.
    fn group(&mut self) -> GroupNews {
        let which = if self.chance(80) { self.his } else { self.g };
        let news = self.f[4].groups[&which].news();
        let mut st = self.f[4].groups[&which].state.clone();
        let secret = if self.chance(20) { news.secret.clone() } else { Secret::new(&mut self.rng) };
        for _ in 0..self.below(3) {
            let n = self.number();
            match self.below(9) {
                0 => st.id = self.chat(),
                1 => st.founder = self.person(),
                2 => st.name = "\u{202E}\n".repeat(50),
                3 => {
                    let p = self.person();
                    st.members.retain(|m| m.person != p);
                }
                4 => {
                    let (person, mut cards) = (self.person(), self.list());
                    if self.chance(60) && let Some(i) = self.f.iter().position(|f| f.me() == person) {
                        cards = self.f[i].id.me.cards().short();
                    }
                    let off = (0..self.below(3)).map(|_| self.barred()).collect();
                    st.members.push(Member { person, since: n, epoch: self.number(), cards, compared: self.number(), off });
                }
                5 if !st.members.is_empty() => {
                    let (i, off) = (self.below(st.members.len()), self.barred());
                    (st.members[i].since, st.members[i].epoch, st.members[i].compared) = (n, self.number(), self.number());
                    st.members[i].off = vec![off];
                }
                6 => {
                    let person = self.person();
                    st.past = vec![Past { person, until: n, cards: self.list() }];
                }
                7 => (st.first, st.seed) = (self.person(), self.hash()),
                _ => st.epoch = n,
            }
        }
        st.epoch = if self.chance(80) { self.f[0].groups.get(&which).map_or(0, |g| g.state.epoch) + 1 } else { st.epoch };
        st.lock = if self.chance(95) { lock_of(&secret) } else { self.hash() };
        let signed = SignedState::make(&st, self.f[4].device(), &self.f[4].id.keys.sign);
        // The next one builds on it, as with a client that means it.
        if which == self.his && self.chance(30) {
            let now = self.now;
            let handed = st.founder != self.f[4].me();
            let g = self.f[4].groups.get_mut(&which).unwrap();
            if !handed && st.has_all(&g.state) {
                g.replace(st, signed.clone(), secret.clone(), now);
            }
        }
        GroupNews { handovers: if self.chance(50) { news.handovers } else { vec![signed.clone()] }, signed, secret }
    }

    /// Tasks and timers he signs, in anybody's name, and those of others, whole and changed.
    fn study(&mut self, chat: &ChatId) -> Vec<Signed> {
        let there: Vec<Signed> = self.f.iter().filter_map(|f| f.boards.get(chat)).flat_map(|b| b.entries.values()).map(|e| e.signed.clone()).collect();
        let mut v = Vec::new();
        for _ in 0..1 + self.below(5) {
            if !there.is_empty() && self.chance(40) {
                let mut b = enc(&self.pick(&there));
                if self.chance(50) {
                    let i = self.below(b.len());
                    b[i] ^= 1 << self.below(8);
                }
                v.extend(dec::<Signed>(&b));
                continue;
            }
            let (key, dev, p) = if self.chance(70) { (self.f[4].id.keys.sign.clone(), self.f[4].device(), self.max) } else { (self.phone.id.keys.sign.clone(), self.phone.device(), self.f[2].me()) };
            let person = if self.chance(80) { p } else { self.person() };
            let known = self.f[0].boards.get(chat).map(|b| b.entries.values().map(|e| (e.body.slot, e.body.life, e.body.step)).collect::<Vec<_>>()).unwrap_or_default();
            let (n, m) = (self.number(), self.number());
            let (slot, life, step) = if known.is_empty() || self.chance(30) { (if self.chance(20) { None } else { Some((self.device(), n as u8)) }, n, m as u32) } else { self.pick(&known) };
            let (life, step) = if self.chance(60) { (life.saturating_add(m % 3), step.saturating_add(1)) } else { (life, step) };
            let (clock, job) = match self.below(4) {
                0 => (Some(Watch { length: self.pick(&[n, MINUTE, HOUR]), started: self.pick(&[m, self.now]), paused: Some(n).filter(|n| *n < 40), by: self.person() }), None),
                1 | 2 => (None, Some(Job { text: "Unfug \u{202E}
".repeat(1 + self.below(30)), who: Some(self.person()), done: Some(self.person()), place: m })),
                _ => (None, None),
            };
            let more = if self.chance(20) { vec![More { what: n as u16, data: vec![1; self.below(700)] }] } else { vec![] };
            v.push(Entry::make(Line { chat: if self.chance(90) { *chat } else { self.chat() }, person, slot, life, step, at: n, clock, job, more }, dev, &key).signed);
        }
        v
    }

    fn data(&mut self, kind: u16, rel_chat: &ChatId) -> Vec<u8> {
        let chat = if self.chance(85) { *rel_chat } else { self.chat() };
        let (n, h) = (self.number(), self.hash());
        match kind {
            RECORDS => enc(&Records { chat, records: self.records(&chat), more: self.chance(30) }),
            RECEIPT => enc(&(0..self.below(20)).map(|_| self.item()).collect::<Vec<_>>()),
            READ => enc(&Read { chat, marks: self.marks() }),
            CARD => enc(&CardNews { cards: self.list() }),
            SUMMARY => {
                let c = self.f[4].chat(&chat).map(|c| c.have().clone()).unwrap_or_default();
                let have = if self.chance(40) { c } else { self.have() };
                let mut checks = Vec::new();
                for f in &self.f {
                    checks.extend(f.chat(&chat).and_then(|c| c.check(&f.device(), &have)));
                }
                enc(&Summary { chat, have, reply: self.chance(50), refused: self.have(), checks, epoch: n, study: self.chance(50).then_some(h) })
            }
            STUDY => enc(&StudyNews { chat, off: self.pick(&[0, 0, n as i64, i64::MIN]), entries: self.study(&chat) }),
            GROUP => enc(&self.group()),
            GROUP_OUT => enc(&GroupOut { chat, epoch: n }),
            LEAVE => enc(&Leave { chat, epoch: n }),
            CARRY => {
                let (salt, p) = (as_id(h), self.person());
                enc(&Carry { salt, tag: carry_tag(&salt, &p), parcel: self.pick(&self.wires.clone()) })
            }
            TAKEN => enc(&Taken { item: self.item(), ok: self.chance(70) }),
            CARRIED => self.pick(&self.wires.clone()),
            FILE_WANT => enc(&FileWant { chat, of: self.msg(), hash: h }),
            FILE_READY => enc(&FileReady { hash: h, place: "https://boese.example".into() }),
            LIES_AT => enc(&LiesAt { item: self.item(), place: "x".into(), hash: as_id(h), size: n as u32 }),
            FILE_GOT => enc(&h),
            SIGNAL => enc(&Signal::Typing { chat, label: "x".into() }),
            OWN => {
                let mut own = Own::default();
                for _ in 0..1 + self.below(3) {
                    match self.below(7) {
                        6 => own.studies = vec![StudyNews { chat, off: 0, entries: self.study(&chat) }],
                        0 | 1 => own.cards = Some(self.list()),
                        2 => {
                            let (p, mut f) = self.phone.friends.iter().next().map(|(p, f)| (*p, f.clone())).unwrap();
                            (f.rev, f.compared, f.blocked, f.root) = (n, n, true, Secret(h));
                            own.friends.push((p, f));
                        }
                        3 => own.removed.push((self.person(), n)),
                        4 => own.settings = Some(Settings { on: false, rev: n, ..Settings::default() }),
                        _ => own.left.push((chat, n)),
                    }
                }
                enc(&own)
            }
            PASS => {
                let (p, q) = (self.person(), self.person());
                let rel = self.pick(&[Rel::Friend(p), Rel::Group(chat), Rel::Own, Rel::GroupAt(chat, n)]);
                let kind = self.pick(&KNOWN);
                let data = if kind == PASS { vec![] } else { self.data(kind, rel_chat) };
                enc(&Pass { item: self.item(), rel, to: vec![Who::Person(q), Who::Device(self.device())], kind, data, msgs: Some((chat, self.msgs())), created: n, life: n })
            }
            OWN_CHAT => {
                let mut known = Known { mine: self.marks(), late: self.have(), closed: self.marks(), ..Known::default() };
                known.arrived.insert(self.person(), self.have());
                known.read.insert(self.person(), self.marks());
                enc(&OwnChat { chat, known })
            }
            _ => (0..self.below(100)).map(|i| h[i % 32]).collect(),
        }
    }

    /// One letter to one of the four.
    fn attack(&mut self) {
        let to = self.below(HONEST);
        let who = self.f[to].me();
        let from = [None, Some([3; 32]), Some([6; 32])][self.below(3)];
        if self.chance(15) && !self.wires.is_empty() {
            let i = self.below(self.wires.len());
            let _ = self.f[to].receive(&self.wires[i].clone(), from.as_ref(), self.now);
            return;
        }
        let max = self.max;
        let lea = self.f[LEA].me();
        let phone = self.chance(35);
        let (secret, address, name, chat) = match self.below(3) {
            0 if phone && who == lea => (self.phone.id.me.own_secret(), lea.0, lea, self.own),
            0 | 1 if phone && who != lea => (self.phone.friends[&who].root.clone(), who.0, lea, self.own),
            0 => (self.f[4].friends[&who].root.clone(), who.0, max, self.f[4].chat_with(&who)),
            n => {
                let g = if n == 1 { self.g } else { self.his };
                let known = if phone && self.phone.groups.contains_key(&g) { &self.phone } else { &self.f[4] };
                let v: Vec<Secret> = known.groups[&g].secrets.iter().map(|s| s.1.clone()).collect();
                (if self.chance(80) { v.last().unwrap().clone() } else { self.pick(&v) }, g.0, if phone { lea } else { max }, g)
            }
        };
        let name = if self.chance(90) { name } else { self.person() };
        let kind = if self.chance(3) { 700 } else { self.pick(&KNOWN) };
        let mut data = self.data(kind, &chat);
        if self.chance(8) && !data.is_empty() {
            let i = self.below(data.len());
            if self.chance(50) { data.truncate(i) } else { data[i] ^= 1 << self.below(8) }
        }
        let new = self.chance(80);
        let item = if new { as_id(self.hash()) } else { self.item() };
        let letter = Letter { item, from: name, at: self.number(), kind, data };
        let signer = if phone { &self.phone } else { &self.f[4] };
        let (dev, key) = (signer.device(), signer.id.keys.sign.clone());
        let devices: Vec<Device> = self.f[to].my_card().devices.clone();
        let address = parcel::address(&secret, &address, parcel::week(self.now));
        let Ok(w) = parcel::seal(&letter, dev, &key, &secret, &address, &devices, &mut self.rng) else { return };
        for n in 0..1 + self.below(2) {
            // (One that was there before is confirmed again, whatever it says now.)
            if self.f[to].receive(&w, from.as_ref(), self.now).is_ok() && n == 0 && new {
                *self.taken.entry(kind).or_default() += 1;
            }
        }
        self.wires.push(w);
    }

    // --- what has to hold -----------------------------------------------------------------------

    fn look(&mut self) {
        let mine = |a: usize, b: usize, f: &[Friends]| [f[a].device(), f[b].device()];
        let (alex, lea) = (mine(0, 1, &self.f), mine(2, 3, &self.f));
        let (pa, pl, pm) = (self.f[0].me(), self.f[2].me(), self.f[4].me());
        for i in 0..HONEST {
            let doubt = i == LEA + 1 && self.early;
            let f = &mut self.f[i];
            for e in f.events() {
                assert!(!matches!(e, Event::Damaged { .. }) && (doubt || !matches!(e, Event::RemovedHere | Event::DevicesUnclear)), "{i} {e:?}");
            }
            let f = &self.f[i];
            // Nobody but them has a say in who is who, and the phone never comes back.
            let (own, other, p) = if i < LEA { (&alex, &lea, pl) } else { (&lea, &alex, pa) };
            let mine: Vec<DeviceId> = f.my_card().devices.iter().map(|d| d.id).collect();
            assert!(mine.iter().all(|d| own.contains(d)) && (mine.len() == 2 || (doubt && !f.devices_in_question().is_empty())), "{i} {mine:?}");
            assert!(!f.my_card().name.contains('\u{202E}') && f.my_card().hints.is_empty());
            let known = f.friend(&p).unwrap();
            assert!(known.devices.iter().all(|d| other.contains(&d.id)) && !known.name.contains('\u{202E}') && known.hints.is_empty(), "{i} {known:?}");
            assert!(f.settings.on && !f.is_blocked(&p) && !f.is_blocked(&pm), "{i}");
            for g in f.groups.values() {
                for (p, right) in [(pa, &alex), (pl, &lea)] {
                    // (In his own group he can say of both only what they say of themselves.)
                    let known = f.card_of(&p, Some(&g.state.id)).map(|c| c.devices.clone()).unwrap_or_default();
                    assert!(known.iter().all(|d| right.contains(&d.id)), "{i}");
                }
            }
            let g = &f.groups[&self.g];
            assert!(g.active() && g.state.founder == pa && g.state.name.starts_with('G'), "{i}");
            // Timers and tasks: nobody signs for someone else, and there is never too much.
            for (id, g) in f.groups.iter().filter(|(_, g)| g.active()) {
                let s = f.study(id, self.now).unwrap();
                assert!(s.tasks.len() <= 400 && s.tasks.iter().all(|t| t.text.chars().count() <= 200 && !t.text.contains(['\u{202E}', '\n'])), "{i}");
                assert!(s.timer.is_none_or(|t| t.left <= t.length && t.length <= DAY), "{i}");
                for e in f.boards.get(id).into_iter().flat_map(|b| b.valid(&f.writers(g)).cloned().collect::<Vec<_>>()) {
                    let whose = if alex.contains(&e.signed.device) { pa } else if lea.contains(&e.signed.device) { pl } else { pm };
                    assert!(e.body.person == whose && *id == e.body.chat && !(whose != pm && e.body.job.is_some_and(|j| j.text.starts_with("Unfug") && j.done.is_none())), "{i}");
                }
            }
            // "Angekommen" only if it is really there.
            for c in [self.own, self.g] {
                for m in f.chat(&c).unwrap().messages(None, 100) {
                    if !own.contains(&m.id.device) {
                        // And nobody says anything in someone else's name.
                        let whose = if other.contains(&m.id.device) { p } else { pm };
                        assert!(m.person == whose && (c != self.own || m.person != pm), "{i} {m:?}");
                        assert!(m.person == pm || !m.parts.iter().any(|p| matches!(p, Part::Text(t) if t.starts_with("Unfug"))), "{i} {m:?}");
                        continue;
                    }
                    for (q, s) in f.states(&c, &m.id) {
                        let there = if q == pa { 0..2 } else { 2..4 };
                        assert!(q == pm || s < State::Arrived || there.clone().any(|o| self.f[o].chat(&c).unwrap().message(&m.id).is_some_and(|x| x.person == m.person)), "{i} {m:?} {s:?}");
                    }
                }
            }
        }
    }

    /// He stops. The others find together, come to rest, and everything is where it belongs.
    fn settle(&mut self) {
        self.learn();
        let max = self.f.pop().unwrap();
        // What was in doubt is settled by comparing words, and then it is.
        let (pa, pl) = (self.f[0].me(), self.f[2].me());
        if !self.f[LEA + 1].devices_in_question().is_empty() {
            let tablet = self.f[LEA].device();
            self.f[LEA + 1].settle_devices(&[tablet], self.now).unwrap();
            self.exchange(4, 0);
        }
        self.early = false;
        if (0..HONEST).any(|i| !self.f[i].in_doubt().is_empty()) {
            let code = Code::parse(&self.f[0].make_code(self.now).unwrap()).unwrap();
            self.f[2].add_friend(&code, self.now).unwrap();
            self.exchange(4, 0);
            self.f[0].confirm(&pl, self.now).unwrap();
            self.f[2].confirm(&pa, self.now).unwrap();
            self.exchange(5, 0);
        }
        self.now += 2 * HOUR;
        for i in 0..HONEST {
            assert!(self.f[i].in_doubt().iter().all(|(p, _)| *p != pa && *p != pl), "{i} {:?}", self.f[i].in_doubt());
            for o in (0..HONEST).filter(|o| *o != i) {
                let e = self.f[o].id.endpoint;
                self.f[i].met(&e, self.now).unwrap();
            }
        }
        let ends: Vec<(ChatId, MsgId, usize)> = (0..HONEST).flat_map(|i| [self.own, self.g].map(|c| (c, i))).map(|(c, i)| (c, say(&mut self.f[i], &c, &format!("privat, Ende {i}"), self.now), i)).collect();
        for _ in 0..40 {
            self.exchange(1, 0);
            self.now += 4 * MINUTE;
        }
        self.look_after();
        let sent = self.exchange(10, 0);
        if sent > 0 {
            for (i, f) in self.f.iter().enumerate() {
                eprintln!("{i} {:?} of {:?}: {}", f.device(), f.me(), f.id.me.list.tell());
                for (p, x) in f.friends.iter().filter(|x| *x.0 != self.max) {
                    eprintln!("   {p:?}: {}", x.trust.tell());
                }
                for (g, x) in &f.groups {
                    eprintln!("   {g:?} open {} out {} deleted {}", x.open, x.out, x.deleted);
                }
            }
        }
        assert_eq!(sent, 0, "at rest: {}", self.last);
        for (c, m, i) in ends {
            assert!(self.f.iter().all(|f| f.chat(&c).unwrap().message(&m).is_some()), "{i}");
            assert!(self.f[i].states(&c, &m).iter().all(|(p, s)| *p == self.max || *s == State::Arrived), "{i} {:?}", self.f[i].states(&c, &m));
        }
        // All four have the same, but for what Max said.
        for c in [self.own, self.g] {
            let of = |f: &Friends| f.chat(&c).unwrap().messages(None, usize::MAX).into_iter().filter(|m| m.person != self.max).map(|m| (m.id, m.parts, m.deleted)).collect::<Vec<_>>();
            let first = of(&self.f[0]);
            // (In the same order too, unless he pushed the clock so far that some of it stands where
            // each device had got to: see `chat.rs`.)
            let pushed = self.f.iter().any(|f| !f.chat(&c).unwrap().known.placed.is_empty());
            for (i, f) in self.f.iter().enumerate() {
                let (mut x, mut y) = (first.clone(), of(f));
                if pushed {
                    x.sort_by_key(|m| m.0);
                    y.sort_by_key(|m| m.0);
                }
                assert!(x == y, "{i}: {} and {}, pushed {pushed}", x.len(), y.len());
            }
        }
        // The tasks too, and none of them is his: who is out has no say in them any more.
        let of = |f: &Friends| f.boards.get(&self.g).map(|b| b.valid(&f.writers(&f.groups[&self.g])).map(|e| (e.signed.clone(), e.body.person)).collect::<Vec<_>>()).unwrap_or_default();
        let first = of(&self.f[0]);
        assert!(first.iter().all(|e| e.1 != self.max));
        for (i, f) in self.f.iter().enumerate() {
            assert!(of(f) == first && f.study(&self.g, self.now).unwrap().tasks == self.f[0].study(&self.g, self.now).unwrap().tasks, "{i}: tasks {} and {}", first.len(), of(f).len());
            assert!(f.boards_due.is_empty() && f.boards.values().all(|b| !b.unsent), "{i}");
        }
        self.f.push(max);
    }

    fn look_after(&self) {
        let max = self.max;
        for (i, f) in self.f.iter().enumerate() {
            // Whatever is left waits for Max or for the phone.
            let gone = &self.f[2].my_card().gone;
            for t in f.out.values().filter(|i| i.receipt) {
                let to_max = matches!(t.rel, Rel::Friend(p) if p == max) || t.to.iter().all(|t| t.done || t.who == Who::Person(max));
                // Or they have it, and the receipt went to the other device of whoever sent it (a
                // direct way reaches one of them). Then it is asked for again now and then.
                let taken = |w: &Who| self.f.iter().any(|o| *w == Who::Person(o.me()) && o.seen.contains_key(&(f.device(), t.id)));
                let there = t.kind == DOUBT && t.to.iter().all(|t| t.done || t.who == Who::Person(max) || taken(&t.who));
                assert!(to_max || there || t.devices.iter().all(|d| gone.contains(&d.id)), "{i} {:?} {} {:?}", t.rel, t.kind, t.to);
            }
            assert!(f.out.len() < 150, "{i} {}", f.out.len());
        }
    }
}

trait HasAll {
    fn has_all(&self, o: &GroupState) -> bool;
}
impl HasAll for GroupState {
    /// Whether it is still a list the others can follow.
    fn has_all(&self, o: &GroupState) -> bool {
        self.id == o.id && self.first == o.first && self.seed == o.seed && self.epoch == o.epoch + 1 && o.members.iter().all(|m| self.members.contains(m)) && self.members.len() == o.members.len()
    }
}

impl Storm {
    /// Device `i` is started again: everything is read, nothing was damaged, and it knows the same.
    fn reopen(&mut self, i: usize) {
        self.count += 1;
        let n = [1, 4, 2, 5][i];
        // (An empty conversation is as good as none.)
        let list = |f: &Friends| (enc(&f.own_all()), f.pending.keys().copied().collect::<Vec<_>>(), f.chats.iter().filter(|(_, c)| !c.have().is_empty()).map(|(id, c)| (*id, c.have().clone())).collect::<Vec<_>>());
        let before = list(&self.f[i]);
        let e = self.f[i].id.endpoint;
        drop(self.f.remove(i));
        let dir = self.r.0.join(n.to_string());
        let f = Friends::open_fast(&dir, Box::new(SeededRandom::new(self.seed * 1000 + self.count as u64)));
        let mut f = f.unwrap_or_else(|x| panic!("{i} doesn't open again: {x:?}"));
        assert!(f.id.endpoint == e && !f.events().iter().any(|e| matches!(e, Event::Damaged { .. })), "{i}");
        let after = list(&f);
        if after != before {
            let (x, y): (Own, Own) = (dec(&after.0).unwrap(), dec(&before.0).unwrap());
            let say = |o: &Own| {
                let friends = o.friends.iter().map(|(p, f)| format!("friend {p:?} rev {} {} {f:?}", f.rev, f.trust.clone().read().unwrap().tell()));
                let me = o.cards.as_ref().map(|c| crate::person::Trust::new(Cards::meet(c.clone()).unwrap()).tell());
                let groups = o.groups.iter().map(|g| format!("group {:?} {g:?}", g.state.id));
                friends.chain([format!("me {me:?} refused {:?}", o.refused), format!("removed {:?} left {:?} settings {:?}", o.removed, o.left, enc(&o.settings))]).chain(groups).collect::<Vec<_>>()
            };
            say(&y).iter().zip(&say(&x)).filter(|(y, x)| x != y).for_each(|(y, x)| eprintln!("before {y}\nafter  {x}"));
            panic!("{i} knows something else now: pending {} chats {:?} {:?}", after.1 == before.1, before.2, after.2);
        }
        self.f.insert(i, f);
    }

    /// A letter by somebody who is trusted completely: an own device on the list (its owner's n0te
    /// is broken, or changed), with anything in it.
    fn attack_as_own(&mut self, i: usize) {
        self.traitor = true;
        let kind = self.pick(&[OWN, OWN, OWN, OWN_CHAT, PASS, CARRIED, SUMMARY, RECORDS, GROUP]);
        let chat = self.chat();
        let mut data = self.data(kind, &chat);
        if kind == OWN && self.chance(60) {
            // Everything it really knows, with something turned round.
            let mut own = self.f[i + 1].own_all();
            let (n, h, p, c) = (self.number(), self.hash(), self.person(), self.list());
            match self.below(9) {
                0 => own.friends.iter_mut().for_each(|(q, _)| *q = p),
                1 => own.friends.iter_mut().for_each(|(_, f)| (f.rev, f.trust) = (n, crate::person::Trust::new(c.clone()))),
                2 => own.friends.iter_mut().for_each(|(_, f)| (f.rev, f.root) = (n, Secret(h))),
                3 => own.groups.iter_mut().for_each(|g| g.secrets.clear()),
                4 => own.groups.iter_mut().for_each(|g| (g.state.seed, g.state.epoch) = (h, n)),
                5 => own.groups.iter_mut().for_each(|g| g.state.members.iter_mut().for_each(|m| m.cards = c.clone())),
                6 => own.groups.iter_mut().for_each(|g| g.state.members.clear()),
                7 => own.cards = Some(c),
                _ => own.removed.push((p, n)),
            }
            data = enc(&own);
        }
        for _ in 0..if self.chance(50) { self.below(4) } else { 0 } {
            let at = self.below(data.len().max(1));
            match self.below(4) {
                0 => data.truncate(at),
                1 if at < data.len() => data[at] ^= 1 << self.below(8),
                2 if at < data.len() => data[at] = self.pick(&[0, 1, 0x7F, 0x80, 0xFF]),
                _ => data.insert(at.min(data.len()), self.below(256) as u8),
            }
        }
        let letter = Letter { item: as_id(self.hash()), from: self.f[i].me(), at: self.number(), kind, data };
        let secret = self.f[i].id.me.own_secret();
        let address = parcel::address(&secret, &self.f[i].me().0, parcel::week(self.now));
        let devices = self.f[i].my_card().devices.clone();
        let (dev, key, e) = (self.f[i + 1].device(), self.f[i + 1].id.keys.sign.clone(), self.f[i + 1].id.endpoint);
        let Ok(w) = parcel::seal(&letter, dev, &key, &secret, &address, &devices, &mut self.rng) else { return };
        if self.f[i].receive(&w, Some(&e), self.now).is_ok() {
            *self.taken.entry(kind).or_default() += 1;
        }
    }
}

/// Whatever comes from outside, broken or made up, by strangers, friends, own devices, out of a
/// vault or at pairing: the folder opens again after every single letter, and nothing is missing.
#[test]
fn whatever_comes_the_folder_opens_again() {
    let all = crate::testing::each(seeds(2000), |seed| {
        let mut s = Storm::new(seed, seed % 2 * 16);
        let vault = s.f[0].vault(true, s.now).unwrap();
        s.learn();
        for n in 0..250 {
            // First the friend and the lost phone, later one of the own devices as well.
            if n < 100 { s.attack() } else { s.attack_as_own([0, LEA][n % 2]) }
            if n % 10 == 0 {
                s.act();
                s.exchange(1, 0);
            }
            for i in if n < 100 { vec![0, 1, 2, 3] } else { vec![0, LEA] } {
                s.reopen(i);
            }
        }
        // A vault and what a new device gets, damaged in the cloud or on the way.
        let mut opened = 0;
        for n in 0..60 {
            let mut v = vault.clone();
            for _ in 0..1 + s.below(3) {
                let at = s.below(v.len());
                match s.below(3) {
                    0 if n % 3 == 0 => v.truncate(at.max(1)),
                    1 => v[at] ^= 1 << s.below(8),
                    _ => v[at] = s.pick(&[0, 1, 0x7F, 0x80, 0xFF]),
                }
                if v.is_empty() {
                    break;
                }
            }
            let dir = s.r.0.join(format!("v{n}"));
            let there = Friends::restore(&dir, &v, [9; 32], "Neu", s.now, Box::new(SeededRandom::new(n))).map(drop).is_ok();
            assert_eq!(Friends::exists(&dir), there, "half of it is nothing");
            if there {
                opened += 1;
                let mut f = Friends::open_fast(&dir, Box::new(SeededRandom::new(n))).unwrap_or_else(|x| panic!("vault {n}: {x:?}"));
                assert!(!f.events().iter().any(|e| matches!(e, Event::Damaged { .. })), "vault {n}");
            }
        }
        (s.taken.clone(), opened)
    });
    let (taken, opened) = (sum(all.iter().map(|x| &x.0)), all.iter().map(|x| x.1).sum::<usize>());
    assert!(all.len() < 10 || opened > 0);
    assert!(all.len() < 10 || [OWN, OWN_CHAT, PASS, RECORDS, GROUP].iter().all(|k| taken.get(k).is_some_and(|n| *n > 5)), "{taken:?}");
}

/// More of them: N0TE_STORMS=50. One again: N0TE_STORM=1003.
fn seeds(from: u64) -> std::ops::Range<u64> {
    let set = |name| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    match set("N0TE_STORM") {
        Some(n) if (from..from + 1000).contains(&n) => n..n + 1,
        Some(_) => 0..0,
        None => from..from + set("N0TE_STORMS").unwrap_or(3),
    }
}

fn sum<'a>(all: impl IntoIterator<Item = &'a BTreeMap<u16, usize>>) -> BTreeMap<u16, usize> {
    let mut taken = BTreeMap::new();
    all.into_iter().flatten().for_each(|(k, n)| *taken.entry(*k).or_insert(0) += n);
    taken
}

fn storm(seed: u64, days: u64) -> BTreeMap<u16, usize> {
    let mut s = Storm::new(seed, days);
    s.learn();
    for n in 0..300 {
        if n == 150 {
            // Out of the group: from here on he can't read there either.
            let max = s.max;
            s.f[0].remove_member(&s.g.clone(), &max, s.now).unwrap();
            s.exchange(4, 0);
        }
        if s.chance(40) {
            s.act();
        }
        for _ in 0..s.below(8) {
            s.attack();
        }
        s.look();
        if s.chance(50) {
            s.learn();
            let loss = s.pick(&[0, 0, 20, 50]);
            s.exchange(1, loss);
            s.look();
        }
        s.now += s.below(4 * MINUTE as usize) as u64;
    }
    s.settle();
    // (While it may object, the list it brings is heard. But nothing else.)
    assert!([OWN, PASS, OWN_CHAT].iter().all(|k| !s.taken.contains_key(k) || (*k == OWN && days <= 14)), "the phone is no device of hers");
    s.taken.clone()
}

/// More than two weeks after the phone was taken off: it can't even raise a doubt.
#[test]
fn a_changed_client_gets_nowhere() {
    let taken = sum(&crate::testing::each(seeds(0), |seed| storm(seed, 16)));
    if seeds(0).count() < 3 {
        return;
    }
    // The test means something: letters of every kind that he may send were taken in. (Nobody
    // offers a file here, so he can't ask for one.)
    for k in [RECORDS, RECEIPT, READ, CARD, SUMMARY, GROUP, GROUP_OUT, LEAVE, CARRY, TAKEN, CARRIED, FILE_READY, LIES_AT, FILE_GOT, DOUBT, STUDY, SIGNAL] {
        assert!(taken.get(&k).is_some_and(|n| *n > 5), "{k}: {taken:?}");
    }
}

/// Within the two weeks the phone may object: then Alex and Lea compare words, and it is settled.
#[test]
fn a_changed_client_with_a_lost_device_gets_no_further_than_a_doubt() {
    crate::testing::each(seeds(1000), |seed| storm(seed, seed % 3 * 5));
}
