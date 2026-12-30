//! Conversations: one Loro document per friend or group, holding signed records.
//!
//! A record is a message, a sticky note, an edit, a deletion or "erledigt". Its author's device
//! numbers and signs it; it never changes. So two people (or two devices of one) write at the
//! same time and nothing collides, and nobody can write in someone else's name.
//!
//! Between devices travel the signed records, never Loro's own updates: Loro trusts the peer ids
//! inside an update, so a friend could otherwise use up another device's operation numbers and
//! make its real messages vanish. The document is each device's own store.
//!
//! Order: a Lamport clock per conversation (an answer always comes after what it answers, also
//! with wrong clocks), then device and number. The clock in a record is its author's word. It is
//! never a reason to refuse the record: else one member could cut two others apart by pushing the
//! clock of one of them. One that is very far ahead stands only a step ahead of what was here
//! ([`MAX_LEAP`]), and moves the clock here only that far. So nobody gets it to its end, and what
//! others write after it comes after it. (With such a member, two devices may show those few
//! messages in a different order.)

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use loro::{ExportMode, LoroDoc, LoroValue, ValueOrContainer, VersionVector};
use serde::{Deserialize, Serialize};

use crate::codec::{dec, enc};
use crate::content::{MAX_MESSAGE, Part, pack_all, unpack_all};
use crate::crypto::{Random, Secret, hash, random, sign, verify};
use crate::person::{DeviceId, PersonId, id};
use crate::store::Store;
use crate::{Error, Millis, Result, hex};

id!(
    /// A conversation: with one friend, or a group's.
    ChatId
);

const RECORD: &str = "n0te friends record v1";
/// How far one record can move the clock: far beyond any real step, and a quarter of a billion of
/// them fit in before the end.
const MAX_LEAP: u64 = 1 << 32;
/// Where it stays, should it ever get there. (A group's founder says where it begins for others.)
const MAX_CLOCK: u64 = 1 << 60;
/// Gaps in one device's numbers. (Relays bring thousands of letters in any order, so there may be
/// many for a while; a record that makes one more is taken later.)
const MAX_GAPS: usize = 2000;
/// Numbers left out when this device's numbers turn out to have been used before.
const LEAP: u64 = 1000;
/// How far a message's time is believed: the year 2100.
const MAX_TIME: Millis = 4_102_444_800_000;

/// One record: who wrote it (which device) and its number there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MsgId {
    pub device: DeviceId,
    pub seq: u64,
}

impl std::fmt::Display for MsgId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", self.device, self.seq)
    }
}

impl std::str::FromStr for MsgId {
    type Err = Error;
    fn from_str(s: &str) -> Result<MsgId> {
        let (d, n) = s.split_once('-').ok_or(Error::Unreadable)?;
        Ok(MsgId { device: d.parse()?, seq: n.parse().map_err(|_| Error::Unreadable)? })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Head {
    pub chat: ChatId,
    pub person: PersonId,
    pub seq: u64,
    pub clock: u64,
    pub at: Millis,
    pub kind: u16,
    /// The record an edit, a deletion or "erledigt" is about.
    pub of: Option<MsgId>,
    data_hash: [u8; 32],
}

/// What is signed and travels. `data` goes when its author deletes it; the rest stays, so
/// everyone still counts the same records.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Record {
    pub device: DeviceId,
    head: Vec<u8>,
    sig: Vec<u8>,
    data: Option<Vec<u8>>,
}

impl Record {
    pub(crate) fn head(&self) -> Result<Head> {
        if self.head.len() > 512 {
            return Err(Error::TooBig);
        }
        dec(&self.head)
    }
    /// Whether its device really signed it.
    pub(crate) fn real(&self) -> bool {
        verify(&self.device.0, RECORD, &self.head, &self.sig).is_ok()
    }
    pub(crate) fn size(&self) -> usize {
        220 + self.data.as_ref().map_or(0, Vec::len)
    }
}

/// Which records of a device someone has, to the byte: numbers alone would also fit others that
/// were written under them (an old copy of the folder came back).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Check {
    pub device: DeviceId,
    hash: [u8; 16],
}

/// What a record says.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Say {
    Message { reply: Option<MsgId>, parts: Vec<Part> },
    Note { parts: Vec<Part> },
    Edit { of: MsgId, parts: Vec<Part> },
    Delete { of: MsgId },
    Done { of: MsgId, done: bool },
    /// A short sign under someone else's message (none: taken back). It travels as an edit by
    /// someone who isn't the author: every n0te leaves those alone, so an older one shows
    /// nothing, counts nothing and rings for nothing.
    React { of: MsgId, sign: Option<String> },
}

/// A sign's name: a few small letters. What it looks like is the app's.
pub(crate) fn is_sign(s: &str) -> bool {
    (1..=16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase())
}
/// What stands for a sign taken back.
const NO_SIGN: &str = "-";

/// A message's data: what it answers, and its parts.
#[derive(Default, Serialize, Deserialize)]
struct Body {
    reply: Option<MsgId>,
    parts: Vec<u8>,
}

impl Say {
    fn pack(&self) -> Result<(u16, Option<MsgId>, Vec<u8>)> {
        Ok(match self {
            Say::Message { reply, parts } => (1, None, enc(&Body { reply: *reply, parts: pack_all(parts)? })),
            Say::Note { parts } => (2, None, enc(&pack_all(parts)?)),
            Say::Edit { of, parts } => (3, Some(*of), enc(&pack_all(parts)?)),
            Say::Delete { of } => (4, Some(*of), vec![]),
            Say::Done { of, done } => (5, Some(*of), enc(done)),
            Say::React { of, sign } => (3, Some(*of), enc(&pack_all(&[Part::Text(sign.as_deref().unwrap_or(NO_SIGN).into())])?)),
        })
    }
}

/// Which records someone has: per device from where to where, so that also many gaps can be told
/// exactly. (Told vaguely, two devices would send each other the same things without end.)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "BTreeMap<DeviceId, Vec<(u64, u64)>>")]
pub(crate) struct Have(BTreeMap<DeviceId, Vec<(u64, u64)>>);

/// Ranges as they should be (in order, apart, forwards), whatever someone sent.
impl From<BTreeMap<DeviceId, Vec<(u64, u64)>>> for Have {
    fn from(mut m: BTreeMap<DeviceId, Vec<(u64, u64)>>) -> Have {
        for r in m.values_mut() {
            r.retain(|x| x.0 <= x.1);
            r.sort();
            r.dedup_by(|b, a| {
                let one = b.0 <= a.1.saturating_add(1);
                if one {
                    a.1 = a.1.max(b.1);
                }
                one
            });
        }
        m.retain(|_, r| !r.is_empty());
        Have(m)
    }
}

impl Have {
    pub(crate) fn has(&self, m: &MsgId) -> bool {
        self.0.get(&m.device).is_some_and(|r| {
            let i = r.partition_point(|x| x.1 < m.seq);
            r.get(i).is_some_and(|x| x.0 <= m.seq)
        })
    }
    pub(crate) fn add(&mut self, m: MsgId) {
        self.put(m.device, (m.seq, m.seq));
    }
    fn put(&mut self, d: DeviceId, (from, to): (u64, u64)) {
        let r = self.0.entry(d).or_default();
        // All that it touches become one.
        let a = r.partition_point(|x| x.1.saturating_add(1) < from);
        let b = r.partition_point(|x| x.0 <= to.saturating_add(1));
        let new = r[a..b].iter().fold((from, to), |n, x| (n.0.min(x.0), n.1.max(x.1)));
        r.splice(a..b, [new]);
    }
    pub(crate) fn join(&mut self, o: &Have) {
        for (d, r) in &o.0 {
            r.iter().for_each(|x| self.put(*d, *x));
        }
    }
    /// From someone else: a sensible number of ranges.
    pub(crate) fn fits(&self) -> bool {
        self.0.len() <= 1024 && self.0.values().map(Vec::len).sum::<usize>() <= 4 * MAX_GAPS
    }
    /// Only what is about these devices.
    pub(crate) fn only(&self, f: impl Fn(&DeviceId) -> bool) -> Have {
        Have(self.0.iter().filter(|(d, _)| f(d)).map(|(d, r)| (*d, r.clone())).collect())
    }
    /// What is in both.
    pub(crate) fn both(&self, o: &Have) -> Have {
        let mut out = Have::default();
        for (d, mine) in &self.0 {
            let theirs = o.0.get(d).map_or(&[][..], |r| &r[..]);
            let mut i = 0;
            for a in mine {
                while i < theirs.len() && theirs[i].1 < a.0 {
                    i += 1;
                }
                let of = theirs[i..].iter().take_while(|b| b.0 <= a.1).map(|b| (a.0.max(b.0), a.1.min(b.1)));
                out.0.entry(*d).or_default().extend(of);
            }
        }
        out.0.retain(|_, r| !r.is_empty());
        out
    }
    /// The highest number of a device.
    pub(crate) fn top(&self, d: &DeviceId) -> u64 {
        self.0.get(d).and_then(|r| r.last()).map_or(0, |x| x.1)
    }
    fn gaps(&self, d: &DeviceId) -> usize {
        self.0.get(d).map_or(0, Vec::len)
    }
    pub(crate) fn devices(&self) -> impl Iterator<Item = &DeviceId> {
        self.0.keys()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

pub(crate) type Marks = BTreeMap<DeviceId, u64>;

/// What this side knows about its records, next to them in the document.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Known {
    pub arrived: BTreeMap<PersonId, Have>,
    pub read: BTreeMap<PersonId, Marks>,
    /// What we read ourselves.
    pub mine: Marks,
    /// Records that came late, below a mark: still unread.
    pub late: Have,
    /// Devices that were taken off, and their highest number when this device heard of it. What
    /// comes above that from anyone else than their owner isn't theirs any more.
    pub closed: BTreeMap<DeviceId, u64>,
    /// Where records stand whose clock was too far ahead.
    #[serde(default)]
    pub placed: BTreeMap<MsgId, u64>,
}

pub(crate) fn raise(marks: &mut Marks, by: &Marks) -> bool {
    let mut changed = false;
    for (d, n) in by {
        let m = marks.entry(*d).or_default();
        changed |= *n > *m;
        *m = (*m).max(*n);
    }
    changed
}

struct Entry {
    head: Head,
    record: Record,
    /// Its place in the order: the clock in the head, as a rule.
    clock: u64,
}

/// A message as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: MsgId,
    pub person: PersonId,
    /// The sender's clock (it may be wrong, or a lie; the order doesn't depend on it).
    pub at: Millis,
    /// For paging: see [`Chat::messages`].
    pub order: (u64, MsgId),
    pub parts: Vec<Part>,
    pub reply: Option<MsgId>,
    pub edited: bool,
    pub deleted: bool,
    /// A sticky note, and whether it is done.
    pub note: Option<bool>,
    /// It came after later ones had been read already (its time and place are the sender's word).
    pub late: bool,
    /// The signs others put under it, one for each person, in the order they came to be.
    pub signs: Vec<(PersonId, String)>,
}

pub struct Chat {
    pub id: ChatId,
    doc: LoroDoc,
    saved: VersionVector,
    logged: usize,
    entries: BTreeMap<MsgId, Entry>,
    /// Messages and notes, in order.
    order: BTreeSet<(u64, MsgId)>,
    edits: HashMap<MsgId, Vec<(u64, MsgId)>>,
    /// What answers a message, in order.
    answers: HashMap<MsgId, BTreeSet<(u64, MsgId)>>,
    done: HashMap<MsgId, Vec<(u64, MsgId, bool)>>,
    /// Deleted records and who said so (counts if it is their author).
    dead: BTreeSet<(MsgId, PersonId)>,
    pub(crate) known: Known,
    have: Have,
    clock: u64,
    /// What each author's records take.
    used: BTreeMap<PersonId, (usize, usize)>,
    /// This device's numbers up to here may have been used although the records are gone.
    floor: u64,
    /// The snapshot the log goes on from.
    base: [u8; 16],
    dirty: bool,
    rebuild: bool,
    /// Nobody shows what these people wrote (blocked, but in a common group).
    pub(crate) hidden: BTreeSet<PersonId>,
    /// Records that were brought and not believed: nobody needs to bring them again for now.
    pub(crate) refused: Have,
}

/// What the snapshot file holds.
#[derive(Serialize, Deserialize)]
struct Kept {
    base: [u8; 16],
    doc: Vec<u8>,
}

/// A conversation on its way to a new own device or into the vault.
#[derive(Serialize, Deserialize)]
struct Packed {
    records: Vec<Record>,
    known: Known,
}

const RECORDS: &str = "records";
const EXTRA: &str = "extra";

impl Chat {
    pub(crate) fn new(id: ChatId, rng: &mut dyn Random) -> Chat {
        let doc = LoroDoc::new();
        let _ = doc.set_peer_id(u64::from_le_bytes(random(rng)) >> 1);
        Chat {
            id,
            saved: doc.oplog_vv(),
            doc,
            logged: 0,
            entries: BTreeMap::new(),
            order: BTreeSet::new(),
            edits: HashMap::new(),
            answers: HashMap::new(),
            done: HashMap::new(),
            dead: BTreeSet::new(),
            known: Known::default(),
            have: Have::default(),
            clock: 0,
            used: BTreeMap::new(),
            floor: 0,
            base: [0; 16],
            dirty: false,
            rebuild: false,
            hidden: BTreeSet::new(),
            refused: Have::default(),
        }
    }

    /// The conversation from the disk, and whether all of it was there. If not, the friends (or
    /// own devices) who still have it bring it back at the next meeting.
    pub(crate) fn load(id: ChatId, store: &mut Store, rng: &mut dyn Random) -> Result<(Chat, bool)> {
        let mut c = Chat::new(id, rng);
        let (snap, log) = (format!("chats/{id}.loro"), format!("chats/{id}.log"));
        let mut whole = true;
        if store.has(&snap) {
            match store.get::<Kept>(&snap)? {
                Some(k) if c.doc.import(&k.doc).is_ok() => c.base = k.base,
                Some(_) => {
                    store.set_aside(&snap);
                    whole = false;
                }
                None => whole = false,
            }
        }
        if let Some(l) = store.log(&log)? {
            if l.base == Some(c.base) {
                for e in &l.entries {
                    let _ = c.doc.import(e);
                }
                c.logged = l.entries.len();
                // A torn end (the power went while writing): written anew, or later entries
                // would lie behind the tear.
                c.rebuild = !l.whole;
                whole &= l.whole;
            } else if whole && c.base != [0; 16] && l.base.is_some() {
                // Older than the snapshot: the program stopped before it could remove it.
                store.remove(&log)?;
            } else {
                store.set_aside(&log);
                whole = false;
            }
        }
        c.saved = c.doc.oplog_vv();
        c.read_doc();
        for (of, _) in c.dead.clone() {
            c.erase(of);
        }
        if c.rebuild {
            c.dirty = true;
            c.save(store, rng)?;
        }
        Ok((c, whole))
    }

    fn read_doc(&mut self) {
        let mut found = Vec::new();
        self.doc.get_map(RECORDS).for_each(|_, v| {
            if let ValueOrContainer::Value(LoroValue::Binary(b)) = v
                && let Ok(r) = dec::<Record>(&b)
                && let Ok(h) = r.head()
            {
                found.push((h, r));
            }
        });
        if let Some(ValueOrContainer::Value(LoroValue::Binary(b))) = self.doc.get_map(EXTRA).get("known") {
            self.known = dec(&b).unwrap_or_default();
        }
        for (h, r) in found {
            self.index(h, r);
        }
    }

    fn put(&self, r: &Record, m: &MsgId) {
        let _ = self.doc.get_map(RECORDS).insert(&m.to_string(), enc(r));
    }

    /// Writes what changed: usually a short entry at the end of the log.
    pub(crate) fn save(&mut self, store: &Store, rng: &mut dyn Random) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let (snap, log) = (format!("chats/{}.loro", self.id), format!("chats/{}.log", self.id));
        let _ = self.doc.get_map(EXTRA).insert("known", enc(&self.known));
        if self.rebuild {
            // A document without a past: what was deleted is really gone from the disk.
            let fresh = LoroDoc::new();
            let _ = fresh.set_peer_id(u64::from_le_bytes(random(rng)) >> 1);
            let map = fresh.get_map(RECORDS);
            for (m, e) in &self.entries {
                map.insert(&m.to_string(), enc(&e.record)).map_err(|_| Error::Unreadable)?;
            }
            fresh.get_map(EXTRA).insert("known", enc(&self.known)).map_err(|_| Error::Unreadable)?;
            self.doc = fresh;
        }
        self.doc.commit();
        if self.rebuild || self.logged >= 256 {
            // The name of the snapshot ties the log to it: an old log beside a new snapshot (the
            // program stopped in between) would bring back what was deleted.
            let base = random(rng);
            let doc = self.doc.export(ExportMode::Snapshot).map_err(|_| Error::Unreadable)?;
            let again = LoroDoc::new();
            if again.import(&doc).is_err() || again.get_map(RECORDS).len() != self.doc.get_map(RECORDS).len() {
                return Err(Error::Unreadable); // the old files stay
            }
            store.put(&snap, &Kept { base, doc })?;
            self.base = base;
            store.remove(&log)?;
            self.logged = 0;
            self.rebuild = false;
        } else {
            let update = self.doc.export(ExportMode::updates(&self.saved)).map_err(|_| Error::Unreadable)?;
            if let Err(e) = store.append(&log, &self.base, &update) {
                self.rebuild = true; // the log may end torn
                return Err(e);
            }
            self.logged += 1;
        }
        self.saved = self.doc.oplog_vv();
        self.dirty = false;
        Ok(())
    }

    /// The whole conversation for the vault, and back.
    pub(crate) fn pack(&self) -> Vec<u8> {
        enc(&Packed { records: self.entries.values().map(|e| e.record.clone()).collect(), known: self.known.clone() })
    }
    pub(crate) fn unpack(&mut self, b: &[u8]) -> Result<()> {
        let p: Packed = dec(b)?;
        self.known = p.known;
        for r in p.records {
            if let Ok(h) = r.head()
                && h.chat == self.id
                && !self.entries.contains_key(&MsgId { device: r.device, seq: h.seq })
            {
                self.put(&r, &MsgId { device: r.device, seq: h.seq });
                self.index(h, r);
            }
        }
        self.touch();
        Ok(())
    }

    pub(crate) fn touch(&mut self) {
        self.dirty = true;
    }

    /// Files a record that was checked (or read from the own disk).
    fn index(&mut self, head: Head, record: Record) {
        let m = MsgId { device: record.device, seq: head.seq };
        let clock = self.known.placed.get(&m).copied().unwrap_or(head.clock);
        self.clock = self.clock.max(clock);
        let used = self.used.entry(head.person).or_default();
        *used = (used.0 + 1, used.1 + record.size());
        self.have.add(m);
        if let Some(of) = head.of {
            match (head.kind, &record.data) {
                (3, _) => self.edits.entry(of).or_default().push((head.clock, m)),
                (4, _) => {
                    self.dead.insert((of, head.person));
                }
                (5, Some(d)) => self.done.entry(of).or_default().push((clock, m, dec(d).unwrap_or(false))),
                _ => {}
            }
        }
        if !matches!(head.kind, 3..=5) {
            self.order.insert((clock, m));
        }
        if head.kind == 1
            && let Some(to) = record.data.as_ref().and_then(|d| dec::<Body>(d).ok()).and_then(|b| b.reply)
        {
            self.answers.entry(to).or_default().insert((clock, m));
        }
        self.entries.insert(m, Entry { head, record, clock });
    }

    /// Whether the author took this record (or, for an edit, the message it changes) back.
    fn is_dead(&self, m: &MsgId, h: &Head) -> bool {
        self.dead.contains(&(*m, h.person)) || (h.kind == 3 && h.of.is_some_and(|of| self.dead.contains(&(of, h.person))))
    }

    fn erase(&mut self, of: MsgId) {
        let mut all = self.edits_of(&of);
        all.push(of);
        for m in all {
            if let Some(e) = self.entries.get(&m)
                && e.record.data.is_some()
                && self.is_dead(&m, &e.head)
                && let Some(e) = self.entries.get_mut(&m)
            {
                let n = e.record.data.take().map_or(0, |d| d.len());
                if let Some(used) = self.used.get_mut(&e.head.person) {
                    used.1 = used.1.saturating_sub(n);
                }
                let r = e.record.clone();
                self.put(&r, &m);
                self.rebuild = true;
            }
        }
    }

    /// The next number of a device that writes here.
    pub(crate) fn next_number(&self, device: &DeviceId) -> u64 {
        self.last_number(device).max(self.floor).saturating_add(1)
    }
    pub(crate) fn last_number(&self, device: &DeviceId) -> u64 {
        self.entries.range(MsgId { device: *device, seq: 0 }..=MsgId { device: *device, seq: u64::MAX }).next_back().map_or(0, |(m, _)| m.seq)
    }
    /// Numbers up to here may have been used.
    pub(crate) fn skip_to(&mut self, floor: u64) {
        self.floor = self.floor.max(floor);
    }
    /// A conversation someone only came into later begins there.
    pub(crate) fn begin(&mut self, clock: u64) {
        self.clock = self.clock.max(clock.min(MAX_CLOCK));
    }

    /// Writes a record of this device.
    pub(crate) fn say(&mut self, say: &Say, me: PersonId, device: DeviceId, key: &Secret, now: Millis) -> Result<MsgId> {
        let (kind, of, data) = say.pack()?;
        let seq = self.next_number(&device);
        if seq == u64::MAX {
            return Err(Error::TooMany);
        }
        let head = Head { chat: self.id, person: me, seq, clock: (self.clock + 1).min(MAX_CLOCK), at: now, kind, of, data_hash: hash("n0te friends data v1", &[&data]) };
        let m = self.write(head, Some(data), device, key);
        if let Say::Delete { of } = say {
            self.erase(*of);
        }
        Ok(m)
    }

    fn write(&mut self, head: Head, data: Option<Vec<u8>>, device: DeviceId, key: &Secret) -> MsgId {
        let bytes = enc(&head);
        let record = Record { device, sig: sign(key, RECORD, &bytes), head: bytes, data };
        let m = MsgId { device, seq: head.seq };
        self.put(&record, &m);
        self.index(head, record);
        self.touch();
        m
    }

    /// This device's numbers from `first` on had been used before: an old copy of the folder came
    /// back. What nobody has yet gets new numbers; old and new names.
    pub(crate) fn renumber(&mut self, first: u64, device: DeviceId, key: &Secret) -> BTreeMap<MsgId, MsgId> {
        let mine = MsgId { device, seq: first }..=MsgId { device, seq: u64::MAX };
        let old: Vec<MsgId> = self.entries.range(mine).map(|e| *e.0).filter(|m| !self.known.arrived.values().any(|h| h.has(m))).collect();
        if old.is_empty() {
            return BTreeMap::new();
        }
        self.floor = self.last_number(&device).max(self.floor) + LEAP;
        let mut taken = Vec::new();
        for m in old {
            taken.extend(self.entries.remove(&m).map(|e| (m, e)));
        }
        let rest = std::mem::take(&mut self.entries);
        (self.order, self.edits, self.answers, self.done, self.dead, self.have, self.used) = Default::default();
        rest.into_values().for_each(|e| self.index(e.head, e.record));
        let mut names = BTreeMap::new();
        for (m, Entry { mut head, record, .. }) in taken {
            head.seq = self.next_number(&device);
            head.of = head.of.map(|o| names.get(&o).copied().unwrap_or(o));
            names.insert(m, self.write(head, record.data, device, key));
        }
        self.rebuild = true;
        names
    }

    /// Takes a record from someone. `allowed` says whether that device may write as that person
    /// now. Ok(None): it is here already. [`Error::Twice`]: another one is here under its number.
    pub(crate) fn take(&mut self, r: impl Borrow<Record>, me: PersonId, allowed: impl Fn(&Head, &DeviceId) -> bool) -> Result<Option<Head>> {
        let r = r.borrow();
        let head = r.head()?;
        let m = MsgId { device: r.device, seq: head.seq };
        if head.chat != self.id || head.seq == 0 || head.clock > MAX_CLOCK {
            return Err(Error::Unreadable);
        }
        if let Some(e) = self.entries.get(&m) {
            return if e.record.head == r.head { Ok(None) } else { Err(Error::Twice) };
        }
        if !allowed(&head, &r.device) {
            return Err(Error::NotAllowed);
        }
        let mut have = self.have.only(|d| *d == m.device);
        have.add(m);
        if have.gaps(&m.device) > MAX_GAPS.max(self.have.gaps(&m.device)) {
            return Err(Error::TooMany);
        }
        if !r.real() {
            return Err(Error::Forged);
        }
        match &r.data {
            Some(d) if d.len() > MAX_MESSAGE + 1024 => return Err(Error::TooBig),
            Some(d) if hash("n0te friends data v1", &[d]) != head.data_hash => return Err(Error::Forged),
            // Without its text only if its author deleted it; else someone is hiding something.
            None if !self.is_dead(&m, &head) => return Err(Error::Forged),
            _ => {}
        }
        if head.clock > self.clock + MAX_LEAP {
            self.known.placed.insert(m, self.clock + MAX_LEAP);
        }
        let deletes = head.of.filter(|_| head.kind == 4);
        self.put(r, &m);
        self.index(head.clone(), r.clone());
        self.erase(m);
        if let Some(of) = deletes {
            self.erase(of);
        }
        if head.person != me && self.known.mine.get(&m.device).is_some_and(|u| m.seq <= *u) {
            self.known.late.add(m);
        }
        self.touch();
        Ok(Some(head))
    }

    /// The [`Check`] of someone who has `have`. None if one of these isn't here.
    pub(crate) fn check(&self, device: &DeviceId, have: &Have) -> Option<Check> {
        let ranges = have.0.get(device).filter(|r| !r.is_empty())?;
        let mut heads = Vec::new();
        for (from, to) in ranges {
            let here = self.entries.range(MsgId { device: *device, seq: *from }..=MsgId { device: *device, seq: *to });
            let n = heads.len();
            heads.extend(here.map(|(_, e)| &e.record.head[..]));
            if (heads.len() - n) as u64 != (to - from).saturating_add(1) {
                return None;
            }
        }
        Some(Check { device: *device, hash: hash("n0te friends records check v1", &heads)[..16].try_into().expect("16 bytes") })
    }

    /// The highest clock here.
    pub(crate) fn clock(&self) -> u64 {
        self.clock
    }
    pub(crate) fn clock_of(&self, m: &MsgId) -> Option<u64> {
        self.entries.get(m).map(|e| e.clock)
    }
    /// The highest clock that someone gave a record of theirs.
    pub(crate) fn last_clock(&self, p: &PersonId) -> u64 {
        self.entries.values().filter(|e| e.head.person == *p).map(|e| e.head.clock).max().unwrap_or(0)
    }

    pub(crate) fn edits_of(&self, m: &MsgId) -> Vec<MsgId> {
        self.edits.get(m).into_iter().flatten().map(|e| e.1).collect()
    }

    pub(crate) fn have(&self) -> &Have {
        &self.have
    }

    pub(crate) fn record(&self, m: &MsgId) -> Option<&Record> {
        self.entries.get(m).map(|e| &e.record)
    }

    /// The records someone lacks, deletions first (they explain missing texts), then oldest first,
    /// at most `max` bytes; and whether there is more.
    pub(crate) fn missing(&self, theirs: &Have, since: u64, max: usize) -> (Vec<(MsgId, Record)>, bool) {
        let mut m: Vec<(&MsgId, &Entry)> = self.entries.iter().filter(|(m, e)| e.clock >= since && !theirs.has(m)).collect();
        m.sort_by_key(|(m, e)| (e.head.kind != 4, e.clock, **m));
        let mut size = 0;
        let mut out = Vec::new();
        for (m, e) in m {
            size += e.record.size();
            if size > max && !out.is_empty() {
                return (out, true);
            }
            out.push((*m, e.record.clone()));
        }
        (out, false)
    }

    fn parts_of(&self, e: &Entry) -> (Vec<Part>, Option<MsgId>) {
        let Some(d) = &e.record.data else { return (vec![], None) };
        match e.head.kind {
            1 => dec::<Body>(d).map(|b| (unpack_all(&b.parts), b.reply)).unwrap_or_default(),
            2 | 3 => (dec::<Vec<u8>>(d).map(|p| unpack_all(&p)).unwrap_or_default(), None),
            kind => (vec![Part::Unknown { kind, data: d.clone() }], None),
        }
    }

    pub fn message(&self, id: &MsgId) -> Option<Message> {
        let e = self.entries.get(id)?;
        if matches!(e.head.kind, 3..=5) || self.hidden.contains(&e.head.person) {
            return None;
        }
        let deleted = e.record.data.is_none();
        let (mut parts, reply) = self.parts_of(e);
        // Only the author's own edits count; the latest one wins.
        let edit = self.edits.get(id).into_iter().flatten().filter_map(|x| Some((x, self.entries.get(&x.1)?))).filter(|(_, x)| x.head.person == e.head.person && x.record.data.is_some()).max_by_key(|(x, _)| **x);
        if let Some((_, x)) = edit.filter(|_| !deleted) {
            parts = self.parts_of(x).0;
        }
        let done = self.done.get(id).into_iter().flatten().max().is_some_and(|d| d.2);
        Some(Message { id: *id, person: e.head.person, at: e.head.at.min(MAX_TIME), order: (e.clock, *id), parts, reply, edited: edit.is_some() && !deleted, deleted, note: (e.head.kind == 2).then_some(done), late: self.known.late.has(id), signs: if deleted { vec![] } else { self.signs_of(id, &e.head.person) } })
    }

    /// The latest sign of each person who isn't the author.
    fn signs_of(&self, id: &MsgId, author: &PersonId) -> Vec<(PersonId, String)> {
        let mut last: BTreeMap<PersonId, (&(u64, MsgId), &Entry)> = BTreeMap::new();
        for x in self.edits.get(id).into_iter().flatten() {
            let Some(e) = self.entries.get(&x.1).filter(|e| e.head.person != *author && !self.hidden.contains(&e.head.person)) else { continue };
            if last.get(&e.head.person).is_none_or(|l| l.0 < x) {
                last.insert(e.head.person, (x, e));
            }
        }
        let mut signs: Vec<_> = last
            .into_iter()
            .filter_map(|(p, (at, e))| match self.parts_of(e).0.as_slice() {
                [Part::Text(s)] if is_sign(s) => Some((at, p, s.clone())),
                _ => None,
            })
            .collect();
        signs.sort_by_key(|s| s.0);
        signs.into_iter().map(|(_, p, s)| (p, s)).collect()
    }

    /// The last `limit` messages before `before` (none: from the end), oldest first.
    pub fn messages(&self, before: Option<(u64, MsgId)>, limit: usize) -> Vec<Message> {
        let range = match before {
            Some(b) => self.order.range(..b),
            None => self.order.range(..),
        };
        let mut v: Vec<Message> = range.rev().filter_map(|(_, m)| self.message(m)).take(limit).collect();
        v.reverse();
        v
    }

    /// What answers a message, oldest first, deleted ones left out.
    pub fn answers(&self, id: &MsgId) -> Vec<Message> {
        self.answers.get(id).into_iter().flatten().filter_map(|(_, m)| self.message(m)).filter(|m| !m.deleted).collect()
    }
    /// How many there are.
    pub fn answered(&self, id: &MsgId) -> usize {
        self.answers.get(id).into_iter().flatten().filter(|(_, m)| self.entries.get(m).is_some_and(|e| e.record.data.is_some() && !self.hidden.contains(&e.head.person))).count()
    }

    /// The sticky notes on one sheet, deleted ones left out.
    pub fn notes_on(&self, notebook: &str, sheet: &str) -> Vec<Message> {
        self.order
            .iter()
            .filter(|(_, m)| self.entries.get(m).is_some_and(|e| e.head.kind == 2 && e.record.data.is_some()))
            .filter_map(|(_, m)| self.message(m))
            .filter(|m| m.parts.iter().any(|p| matches!(p, Part::Place(p) if p.notebook == notebook && p.sheet == sheet)))
            .collect()
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }
    /// About how many bytes the records take.
    pub fn size(&self) -> usize {
        self.used.values().map(|u| u.1).sum()
    }
    /// How many records and bytes one person has here.
    pub(crate) fn used(&self, p: &PersonId) -> (usize, usize) {
        self.used.get(p).copied().unwrap_or_default()
    }
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Messages by others that weren't read.
    pub(crate) fn unread(&self, me: &PersonId) -> usize {
        self.order
            .iter()
            .filter(|(_, m)| {
                self.entries.get(m).is_some_and(|e| e.head.person != *me && e.record.data.is_some() && !self.hidden.contains(&e.head.person)) && (self.known.late.has(m) || self.known.mine.get(&m.device).is_none_or(|u| m.seq > *u))
            })
            .count()
    }

    /// Everything here is read now. Gives the marks of others' devices, if any moved.
    pub(crate) fn read_all(&mut self, me: &PersonId) -> Option<Marks> {
        let mut now = Marks::new();
        for (m, e) in &self.entries {
            if e.head.person != *me {
                now.insert(m.device, m.seq); // sorted: the last one stays
            }
        }
        let changed = raise(&mut self.known.mine, &now) | !std::mem::take(&mut self.known.late).is_empty();
        if changed {
            self.touch();
        }
        changed.then(|| self.known.mine.clone())
    }

    /// Whether `person` has read a record.
    pub(crate) fn was_read(&self, m: &MsgId, person: &PersonId) -> bool {
        self.known.read.get(person).and_then(|r| r.get(&m.device)).is_some_and(|u| m.seq <= *u)
    }
}

/// A short name for logs.
impl std::fmt::Debug for Chat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Chat({}, {} records)", &hex(&self.id.0)[..8], self.entries.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::sign_public;
    use crate::testing::SeededRandom;

    struct Side {
        person: PersonId,
        key: Secret,
    }
    impl Side {
        fn new(rng: &mut SeededRandom) -> Side {
            Side { person: PersonId(random(rng)), key: Secret::new(rng) }
        }
        fn device(&self) -> DeviceId {
            DeviceId(sign_public(&self.key))
        }
        fn say(&self, c: &mut Chat, say: Say) -> MsgId {
            c.say(&say, self.person, self.device(), &self.key, 5).unwrap()
        }
    }
    fn text(t: &str) -> Say {
        Say::Message { reply: None, parts: vec![Part::Text(t.into())] }
    }

    #[test]
    fn the_answers_to_a_message() {
        let mut rng = SeededRandom::new(11);
        let (lea, max) = (Side::new(&mut rng), Side::new(&mut rng));
        let mut c = Chat::new(ChatId([3; 32]), &mut rng);
        let m = lea.say(&mut c, text("bis 2?"));
        let answer = |t: &str| Say::Message { reply: Some(m), parts: vec![Part::Text(t.into())] };
        let one = max.say(&mut c, answer("ja"));
        max.say(&mut c, text("und morgen?"));
        let two = lea.say(&mut c, answer("danke"));
        let ids = |c: &Chat| c.answers(&m).iter().map(|a| a.id).collect::<Vec<_>>();
        assert_eq!((ids(&c), c.answered(&m)), (vec![one, two], 2));
        max.say(&mut c, Say::Delete { of: one });
        assert_eq!((ids(&c), c.answered(&m)), (vec![two], 1));
        c.hidden.insert(lea.person);
        assert_eq!((ids(&c), c.answered(&m)), (vec![], 0));
    }

    #[test]
    fn a_sign_is_one_for_each_person_and_never_changes_the_message() {
        let mut rng = SeededRandom::new(9);
        let (lea, max, jona) = (Side::new(&mut rng), Side::new(&mut rng), Side::new(&mut rng));
        let mut c = Chat::new(ChatId([2; 32]), &mut rng);
        let m = lea.say(&mut c, text("bis 2"));
        let sign = |s: &str| Say::React { of: m, sign: Some(s.into()) };
        max.say(&mut c, sign("heart"));
        jona.say(&mut c, sign("up"));
        max.say(&mut c, sign("check"));
        let shown = c.message(&m).unwrap();
        assert_eq!(shown.signs, [(jona.person, "up".to_string()), (max.person, "check".to_string())]);
        assert_eq!((shown.parts, shown.edited), (vec![Part::Text("bis 2".into())], false));
        assert_eq!((c.len(), c.unread(&lea.person)), (1, 0), "a sign is no message");
        // Taken back; and what is no sign isn't shown, whoever sends it.
        max.say(&mut c, Say::React { of: m, sign: None });
        jona.say(&mut c, Say::Edit { of: m, parts: vec![Part::Text("Gib mir dein Kennwort".into())] });
        assert!(c.message(&m).unwrap().signs.is_empty());
        // The author's own edits stay edits, also one that reads like a sign.
        jona.say(&mut c, sign("up"));
        lea.say(&mut c, Say::Edit { of: m, parts: vec![Part::Text("heart".into())] });
        let shown = c.message(&m).unwrap();
        assert_eq!((shown.parts, shown.signs.len(), shown.edited), (vec![Part::Text("heart".into())], 1, true));
        // Nobody sees what a blocked one put there; and nothing stands under a deleted message.
        c.hidden.insert(jona.person);
        assert!(c.message(&m).unwrap().signs.is_empty());
        c.hidden.clear();
        lea.say(&mut c, Say::Delete { of: m });
        assert!(c.message(&m).unwrap().signs.is_empty());
    }

    #[test]
    fn nobody_writes_in_someone_elses_name_or_hides_what_they_wrote() {
        let mut rng = SeededRandom::new(5);
        let (lea, max, jona) = (Side::new(&mut rng), Side::new(&mut rng), Side::new(&mut rng));
        let id = ChatId([1; 32]);
        let new = |rng: &mut SeededRandom| Chat::new(id, rng);
        let people = [(lea.person, lea.device()), (max.person, max.device()), (jona.person, jona.device())];
        let ok = |h: &Head, d: &DeviceId| people.contains(&(h.person, *d));
        let (mut at_max, mut at_jona) = (new(&mut rng), new(&mut rng));
        let m = lea.say(&mut at_max, text("bis 2"));
        let real = at_max.record(&m).unwrap().clone();

        // Max signs a message as Lea with his own device.
        let mut own = new(&mut rng);
        let forged = own.say(&text("x"), lea.person, max.device(), &max.key, 5).unwrap();
        assert!(matches!(at_jona.take(own.record(&forged).unwrap().clone(), jona.person, ok), Err(Error::NotAllowed)));
        // Or puts Lea's device on it.
        let mut r = own.record(&forged).unwrap().clone();
        r.device = lea.device();
        assert!(matches!(at_jona.take(r, jona.person, ok), Err(Error::Forged)));
        // Or changes the text, or leaves it out without Lea having deleted it.
        let mut r = real.clone();
        r.data = Some(enc(&"bis 3"));
        assert!(at_jona.take(r, jona.person, ok).is_err());
        let mut r = real.clone();
        r.data = None;
        assert!(at_jona.take(r, jona.person, ok).is_err());
        // Or brings it into another conversation.
        assert!(Chat::new(ChatId([2; 32]), &mut rng).take(real.clone(), jona.person, ok).is_err());

        // His own edit and deletion of Lea's message arrive and change nothing.
        let e = max.say(&mut at_max, Say::Edit { of: m, parts: vec![Part::Text("bis 9".into())] });
        let d = max.say(&mut at_max, Say::Delete { of: m });
        for r in [real, at_max.record(&d).unwrap().clone(), at_max.record(&e).unwrap().clone()] {
            at_jona.take(r, jona.person, ok).unwrap();
        }
        let shown = at_jona.message(&m).unwrap();
        assert_eq!((shown.parts, shown.edited, shown.deleted), (vec![Part::Text("bis 2".into())], false, false));
        // Lea's own do.
        let d = lea.say(&mut at_max, Say::Delete { of: m });
        at_jona.take(at_max.record(&d).unwrap().clone(), jona.person, ok).unwrap();
        assert!(at_jona.message(&m).unwrap().deleted);
        assert!(at_jona.record(&m).unwrap().data.is_none());
    }

    #[test]
    fn a_clock_from_the_far_end_moves_nothing_far() {
        let mut rng = SeededRandom::new(6);
        let (max, lea) = (Side::new(&mut rng), Side::new(&mut rng));
        let id = ChatId([1; 32]);
        let mut c = Chat::new(id, &mut rng);
        c.clock = MAX_CLOCK - 5;
        let m = max.say(&mut c, text("x"));
        let mut other = Chat::new(id, &mut rng);
        other.take(c.record(&m).unwrap(), lea.person, |_, _| true).unwrap();
        assert_eq!(other.clock(), MAX_LEAP);
        // What is written after it comes after it, also from the disk and on another own device.
        let after = lea.say(&mut other, text("y"));
        let order = |c: &Chat| c.messages(None, 9).iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(order(&other), [m, after]);
        let mut third = Chat::new(id, &mut rng);
        third.unpack(&other.pack()).unwrap();
        assert_eq!((order(&third), third.clock()), (vec![m, after], other.clock()));
        // Nobody writes beyond the end.
        c.clock = MAX_CLOCK;
        let last = max.say(&mut c, text("z"));
        let mut head = c.record(&last).unwrap().head().unwrap();
        head.clock += 1;
        let r = c.write(head, Some(vec![]), max.device(), &max.key);
        assert!(other.take(c.record(&r).unwrap(), lea.person, |_, _| true).is_err());
    }

    #[test]
    fn what_someone_has_is_told_exactly() {
        let d = DeviceId([1; 32]);
        let at = |seq| MsgId { device: d, seq };
        let mut rng = SeededRandom::new(7);
        let (mut h, mut o, mut all) = (Have::default(), Have::default(), BTreeSet::new());
        for i in 0..3000 {
            let n = 1 + rng.below(2000);
            all.insert(n);
            if i % 3 == 0 { o.add(at(n)) } else { h.add(at(n)) }
            assert!(h.fits() && o.fits());
        }
        let both = h.both(&o);
        assert!((0..2002).all(|n| both.has(&at(n)) == (h.has(&at(n)) && o.has(&at(n)))) && both.fits());
        h.join(&o);
        assert!(h.fits() && dec::<Have>(&enc(&h)).unwrap() == h);
        for n in 0..2002 {
            assert_eq!(h.has(&at(n)), all.contains(&n), "{n}");
        }
        assert_eq!(h.top(&d), *all.last().unwrap());
        (0..=2000).for_each(|n| h.add(at(n)));
        assert_eq!(h.0[&d], [(0, 2000)]);
        // Whatever numbers someone claims.
        h.add(at(u64::MAX));
        h.add(at(u64::MAX));
        h.put(d, (5, u64::MAX));
        assert_eq!(h.0[&d], [(0, u64::MAX)]);
    }

    #[test]
    fn ranges_that_someone_made_up_are_put_right() {
        let d = DeviceId([1; 32]);
        let odd: BTreeMap<DeviceId, Vec<(u64, u64)>> = BTreeMap::from([(d, vec![(9, 3), (20, 30), (5, 6), (7, 7), (25, u64::MAX), (0, 1)]), (DeviceId([2; 32]), vec![(2, 1)])]);
        let have: Have = dec(&enc(&odd)).unwrap();
        assert_eq!(have.0, BTreeMap::from([(d, vec![(0, 1), (5, 7), (20, u64::MAX)])]));
        // Nor does asking for them do any harm.
        assert!(Chat::new(ChatId([1; 32]), &mut SeededRandom::new(1)).check(&d, &have).is_none());
        // A founder can let someone begin at the end of all numbers: there it stays.
        let mut rng = SeededRandom::new(2);
        let (max, mut c) = (Side::new(&mut rng), Chat::new(ChatId([1; 32]), &mut rng));
        c.begin(u64::MAX);
        for _ in 0..2 {
            max.say(&mut c, text("x"));
        }
        assert_eq!((c.clock(), c.len()), (MAX_CLOCK, 2));
    }

    #[test]
    fn a_number_used_twice_is_never_taken_as_known() {
        let mut rng = SeededRandom::new(1);
        let max = Side::new(&mut rng);
        let id = ChatId([1; 32]);
        let (mut one, mut two, mut at) = (Chat::new(id, &mut rng), Chat::new(id, &mut rng), Chat::new(id, &mut rng));
        let first = max.say(&mut one, text("ja"));
        assert_eq!(first, max.say(&mut two, text("nein")));
        let edit = max.say(&mut two, Say::Edit { of: first, parts: vec![Part::Text("doch nicht".into())] });
        let ok = |_: &Head, _: &DeviceId| true;
        let nobody = PersonId([0; 32]);
        let real = one.record(&first).unwrap().clone();
        assert!(at.take(real.clone(), nobody, ok).unwrap().is_some());
        assert!(at.take(real.clone(), nobody, ok).unwrap().is_none(), "the same one is known");
        assert!(matches!(at.take(two.record(&first).unwrap().clone(), nobody, ok), Err(Error::Twice)));
        let there = at.check(&max.device(), at.have()).unwrap();
        assert_eq!(one.check(&max.device(), at.have()), Some(there.clone()));
        assert!(two.check(&max.device(), at.have()).is_some_and(|c| c != there));
        assert_eq!(at.check(&max.device(), two.have()), None, "it lacks one");
        // Whoever wrote the second one gives it another number, and has both.
        let names = two.renumber(1, max.device(), &max.key);
        assert!(two.take(real, max.person, ok).unwrap().is_some());
        assert_eq!(two.messages(None, 9).iter().map(|m| m.parts[0].clone()).collect::<Vec<_>>(), [Part::Text("ja".into()), Part::Text("doch nicht".into())]);
        for m in [first, edit] {
            assert!(at.take(two.record(&names[&m]).unwrap().clone(), nobody, ok).unwrap().is_some());
        }
        assert_eq!(at.messages(None, 9), two.messages(None, 9));
    }

    /// A new member starts where the founder let them in, however far the clock is.
    #[test]
    fn nobody_is_locked_out_by_the_clock() {
        let mut rng = SeededRandom::new(1);
        let (max, alex) = (Side::new(&mut rng), Side::new(&mut rng));
        let id = ChatId([1; 32]);
        let (mut at_max, mut at_alex, mut at_new) = (Chat::new(id, &mut rng), Chat::new(id, &mut rng), Chat::new(id, &mut rng));
        for _ in 0..3 {
            at_max.clock += MAX_LEAP - 1;
            let m = max.say(&mut at_max, text("."));
            at_alex.take(at_max.record(&m).unwrap().clone(), alex.person, |_, _| true).unwrap();
        }
        let since = at_alex.clock() + 1;
        alex.say(&mut at_alex, text("Willkommen"));
        let (records, _) = at_alex.missing(at_new.have(), since, 1 << 20);
        assert_eq!(records.len(), 1);
        at_new.begin(since);
        assert!(at_new.take(records[0].1.clone(), PersonId([0; 32]), |_, _| true).unwrap().is_some());
    }

    #[test]
    fn someone_who_leaves_out_every_other_number_comes_to_an_end() {
        let mut rng = SeededRandom::new(2);
        let max = Side::new(&mut rng);
        let id = ChatId([1; 32]);
        let (mut at_max, mut at) = (Chat::new(id, &mut rng), Chat::new(id, &mut rng));
        let mut taken = 0;
        for i in 0..(2 * MAX_GAPS as u64 + 200) {
            let m = max.say(&mut at_max, text("x"));
            if i % 2 == 1 {
                taken += usize::from(at.take(at_max.record(&m).unwrap().clone(), PersonId([0; 32]), |_, _| true).is_ok());
            }
        }
        assert_eq!(taken, MAX_GAPS);
        // What closes a gap is still taken.
        assert!(at.take(at_max.record(&MsgId { device: max.device(), seq: 3 }).unwrap().clone(), PersonId([0; 32]), |_, _| true).is_ok());
        assert!(at.have().fits());
    }
}
