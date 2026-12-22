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
//! with wrong clocks), then device and number.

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
/// How far a record's clock may be ahead of ours (nobody can push it to the end of the numbers).
const MAX_LEAP: u64 = 1_000_000;
/// Records with gaps before them that are listed one by one.
const MAX_EXTRA: usize = 256;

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
    pub(crate) fn size(&self) -> usize {
        220 + self.data.as_ref().map_or(0, Vec::len)
    }
}

/// What a record says.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Say {
    Message { reply: Option<MsgId>, parts: Vec<Part> },
    Note { parts: Vec<Part> },
    Edit { of: MsgId, parts: Vec<Part> },
    Delete { of: MsgId },
    Done { of: MsgId, done: bool },
}

impl Say {
    fn pack(&self) -> Result<(u16, Option<MsgId>, Vec<u8>)> {
        Ok(match self {
            Say::Message { reply, parts } => (1, None, enc(&(reply, pack_all(parts)?))),
            Say::Note { parts } => (2, None, enc(&pack_all(parts)?)),
            Say::Edit { of, parts } => (3, Some(*of), enc(&pack_all(parts)?)),
            Say::Delete { of } => (4, Some(*of), vec![]),
            Say::Done { of, done } => (5, Some(*of), enc(done)),
        })
    }
}

/// Which records someone has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Have {
    /// Everything up to here, per device.
    upto: BTreeMap<DeviceId, u64>,
    extra: BTreeSet<MsgId>,
}

impl Have {
    pub(crate) fn has(&self, m: &MsgId) -> bool {
        self.upto.get(&m.device).is_some_and(|u| m.seq <= *u) || self.extra.contains(m)
    }
    pub(crate) fn add(&mut self, m: MsgId) {
        if self.has(&m) {
            return;
        }
        self.extra.insert(m);
        let upto = self.upto.entry(m.device).or_default();
        while self.extra.remove(&MsgId { device: m.device, seq: upto.saturating_add(1) }) {
            *upto += 1;
        }
        if *upto == 0 {
            self.upto.remove(&m.device);
        }
        while self.extra.len() > MAX_EXTRA {
            self.extra.pop_first();
        }
    }
    pub(crate) fn join(&mut self, o: &Have) {
        for (d, u) in &o.upto {
            let mine = self.upto.entry(*d).or_default();
            *mine = (*mine).max(*u);
        }
        o.extra.iter().for_each(|m| self.add(*m));
        let upto = &self.upto;
        self.extra.retain(|m| upto.get(&m.device).is_none_or(|u| m.seq > *u));
    }
    /// From someone else: a sensible size.
    pub(crate) fn fits(&self) -> bool {
        self.upto.len() <= 512 && self.extra.len() <= MAX_EXTRA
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
    pub late: BTreeSet<MsgId>,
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
}

/// A message as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: MsgId,
    pub person: PersonId,
    /// The sender's clock (it may be wrong; the order doesn't depend on it).
    pub at: Millis,
    /// For paging: see [`Chat::messages`].
    pub order: (u64, MsgId),
    pub parts: Vec<Part>,
    pub reply: Option<MsgId>,
    pub edited: bool,
    pub deleted: bool,
    /// A sticky note, and whether it is done.
    pub note: Option<bool>,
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
    done: HashMap<MsgId, Vec<(u64, MsgId, bool)>>,
    /// Deleted records and who said so (counts if it is their author).
    dead: BTreeSet<(MsgId, PersonId)>,
    pub(crate) known: Known,
    have: Have,
    clock: u64,
    bytes: usize,
    dirty: bool,
    rebuild: bool,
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
            done: HashMap::new(),
            dead: BTreeSet::new(),
            known: Known::default(),
            have: Have::default(),
            clock: 0,
            bytes: 0,
            dirty: false,
            rebuild: false,
        }
    }

    pub(crate) fn load(id: ChatId, store: &mut Store, rng: &mut dyn Random) -> Result<Chat> {
        let mut c = Chat::new(id, rng);
        let (snap, log) = (format!("chats/{id}.loro"), format!("chats/{id}.log"));
        if let Some(b) = store.get_bytes(&snap)?
            && c.doc.import(&b).is_err()
        {
            store.set_aside(&snap);
        }
        let (entries, whole) = store.entries(&log)?;
        for e in &entries {
            let _ = c.doc.import(e);
        }
        c.logged = entries.len();
        // A torn end (the power went while writing): written anew, or later entries would lie
        // behind the tear.
        c.rebuild = !whole;
        c.saved = c.doc.oplog_vv();
        c.read_doc();
        if c.rebuild {
            c.dirty = true;
            c.save(store, rng)?;
        }
        Ok(c)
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
        for (h, r) in found {
            self.index(h, r);
        }
        if let Some(ValueOrContainer::Value(LoroValue::Binary(b))) = self.doc.get_map(EXTRA).get("known") {
            self.known = dec(&b).unwrap_or_default();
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
            store.put_bytes(&snap, &self.doc.export(ExportMode::Snapshot).map_err(|_| Error::Unreadable)?)?;
            store.remove(&log)?;
            self.logged = 0;
            self.rebuild = false;
        } else {
            let update = self.doc.export(ExportMode::updates(&self.saved)).map_err(|_| Error::Unreadable)?;
            if let Err(e) = store.append(&log, &update) {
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
        enc(&(self.entries.values().map(|e| &e.record).collect::<Vec<_>>(), &self.known))
    }
    pub(crate) fn unpack(&mut self, b: &[u8]) -> Result<()> {
        let (records, known): (Vec<Record>, Known) = dec(b)?;
        for r in records {
            if let Ok(h) = r.head()
                && h.chat == self.id
                && !self.entries.contains_key(&MsgId { device: r.device, seq: h.seq })
            {
                self.put(&r, &MsgId { device: r.device, seq: h.seq });
                self.index(h, r);
            }
        }
        self.known = known;
        self.touch();
        Ok(())
    }

    pub(crate) fn touch(&mut self) {
        self.dirty = true;
    }

    /// Files a record that was checked (or read from the own disk).
    fn index(&mut self, head: Head, record: Record) {
        let m = MsgId { device: record.device, seq: head.seq };
        self.clock = self.clock.max(head.clock);
        self.bytes += record.size();
        self.have.add(m);
        if let Some(of) = head.of {
            match (head.kind, &record.data) {
                (3, _) => self.edits.entry(of).or_default().push((head.clock, m)),
                (4, _) => {
                    self.dead.insert((of, head.person));
                }
                (5, Some(d)) => self.done.entry(of).or_default().push((head.clock, m, dec(d).unwrap_or(false))),
                _ => {}
            }
        }
        if !matches!(head.kind, 3..=5) {
            self.order.insert((head.clock, m));
        }
        self.entries.insert(m, Entry { head, record });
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
                self.bytes -= e.record.data.take().map_or(0, |d| d.len());
                let r = e.record.clone();
                self.put(&r, &m);
                self.rebuild = true;
            }
        }
    }

    /// Writes a record of this device.
    pub(crate) fn say(&mut self, say: &Say, me: PersonId, device: DeviceId, key: &Secret, now: Millis) -> Result<MsgId> {
        let (kind, of, data) = say.pack()?;
        let last = self.entries.range(MsgId { device, seq: 0 }..=MsgId { device, seq: u64::MAX }).next_back().map_or(0, |(m, _)| m.seq);
        let head = Head { chat: self.id, person: me, seq: last + 1, clock: self.clock + 1, at: now, kind, of, data_hash: hash("n0te friends data v1", &[&data]) };
        let bytes = enc(&head);
        let record = Record { device, sig: sign(key, RECORD, &bytes), head: bytes, data: Some(data) };
        let m = MsgId { device, seq: head.seq };
        self.put(&record, &m);
        self.index(head, record);
        if let Say::Delete { of } = say {
            self.erase(*of);
        }
        self.touch();
        Ok(m)
    }

    /// Takes a record from someone. `allowed` says whether that device may write as that person
    /// now. Ok(None): nothing new. `ours`: written by this person.
    pub(crate) fn take(&mut self, r: Record, me: PersonId, allowed: impl Fn(&PersonId, &DeviceId) -> bool) -> Result<Option<Head>> {
        let head = r.head()?;
        let m = MsgId { device: r.device, seq: head.seq };
        if head.chat != self.id || head.seq == 0 || head.clock > self.clock.saturating_add(MAX_LEAP) {
            return Err(Error::Unreadable);
        }
        if self.entries.contains_key(&m) {
            return Ok(None);
        }
        if !allowed(&head.person, &r.device) {
            return Err(Error::NotAllowed);
        }
        verify(&r.device.0, RECORD, &r.head, &r.sig)?;
        match &r.data {
            Some(d) if d.len() > MAX_MESSAGE + 1024 => return Err(Error::TooBig),
            Some(d) if hash("n0te friends data v1", &[d]) != head.data_hash => return Err(Error::Forged),
            // Without its text only if its author deleted it; else someone is hiding something.
            None if !self.is_dead(&m, &head) => return Err(Error::Forged),
            _ => {}
        }
        let deletes = head.of.filter(|_| head.kind == 4);
        self.put(&r, &m);
        self.index(head.clone(), r);
        self.erase(m);
        if let Some(of) = deletes {
            self.erase(of);
        }
        if head.person != me && self.known.mine.get(&m.device).is_some_and(|u| m.seq <= *u) {
            self.known.late.insert(m);
        }
        self.touch();
        Ok(Some(head))
    }

    /// The highest clock here.
    pub(crate) fn clock(&self) -> u64 {
        self.clock
    }
    pub(crate) fn clock_of(&self, m: &MsgId) -> Option<u64> {
        self.entries.get(m).map(|e| e.head.clock)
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
        let mut m: Vec<(&MsgId, &Entry)> = self.entries.iter().filter(|(m, e)| e.head.clock >= since && !theirs.has(m)).collect();
        m.sort_by_key(|(m, e)| (e.head.kind != 4, e.head.clock, **m));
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
            1 => dec::<(Option<MsgId>, Vec<u8>)>(d).map(|(r, p)| (unpack_all(&p), r)).unwrap_or_default(),
            2 | 3 => (dec::<Vec<u8>>(d).map(|p| unpack_all(&p)).unwrap_or_default(), None),
                        kind => (vec![Part::Unknown { kind, data: d.clone() }], None),
        }
    }

    pub fn message(&self, id: &MsgId) -> Option<Message> {
        let e = self.entries.get(id)?;
        if matches!(e.head.kind, 3..=5) {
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
        Some(Message { id: *id, person: e.head.person, at: e.head.at, order: (e.head.clock, *id), parts, reply, edited: edit.is_some() && !deleted, deleted, note: (e.head.kind == 2).then_some(done) })
    }

    /// The last `limit` messages before `before` (none: from the end), oldest first.
    pub fn messages(&self, before: Option<(u64, MsgId)>, limit: usize) -> Vec<Message> {
        let range = match before {
            Some(b) => self.order.range(..b),
            None => self.order.range(..),
        };
        let mut v: Vec<Message> = range.rev().take(limit).filter_map(|(_, m)| self.message(m)).collect();
        v.reverse();
        v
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
        self.bytes
    }
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Messages by others that weren't read. `muted`: authors that don't count (blocked).
    pub(crate) fn unread(&self, me: &PersonId, muted: impl Fn(&PersonId) -> bool) -> usize {
        self.order
            .iter()
            .filter(|(_, m)| {
                self.entries.get(m).is_some_and(|e| e.head.person != *me && e.record.data.is_some() && !muted(&e.head.person)) && (self.known.late.contains(m) || self.known.mine.get(&m.device).is_none_or(|u| m.seq > *u))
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
    fn nobody_writes_in_someone_elses_name_or_hides_what_they_wrote() {
        let mut rng = SeededRandom::new(5);
        let (lea, max, jona) = (Side::new(&mut rng), Side::new(&mut rng), Side::new(&mut rng));
        let id = ChatId([1; 32]);
        let new = |rng: &mut SeededRandom| Chat::new(id, rng);
        let people = [(lea.person, lea.device()), (max.person, max.device()), (jona.person, jona.device())];
        let ok = |p: &PersonId, d: &DeviceId| people.contains(&(*p, *d));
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
    fn a_clock_from_the_far_end_is_refused() {
        let mut rng = SeededRandom::new(6);
        let max = Side::new(&mut rng);
        let mut c = Chat::new(ChatId([1; 32]), &mut rng);
        c.clock = u64::MAX - 5;
        let m = max.say(&mut c, text("x"));
        let mut other = Chat::new(ChatId([1; 32]), &mut rng);
        assert!(other.take(c.record(&m).unwrap().clone(), PersonId([0; 32]), |_, _| true).is_err());
    }

    #[test]
    fn what_someone_has_is_counted_with_gaps() {
        let d = DeviceId([1; 32]);
        let at = |seq| MsgId { device: d, seq };
        let mut h = Have::default();
        [1, 2, 5, 4].into_iter().for_each(|n| h.add(at(n)));
        assert!(h.has(&at(2)) && !h.has(&at(3)) && h.has(&at(5)));
        assert_eq!(h.upto[&d], 2);
        let mut o = Have::default();
        o.add(at(3));
        h.join(&o);
        assert_eq!((h.upto[&d], h.extra.len()), (5, 0));
        let mut o = Have::default();
        (1..=9).for_each(|n| o.add(at(n)));
        h.join(&o);
        assert_eq!(h.upto[&d], 9);
    }
}
