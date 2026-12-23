//! What a group learns with ("Lernraum"): one timer and a short list of tasks.
//!
//! The timer and every task is an entry of its own, signed by who changed it last, and the later
//! change counts. "Later" is counted, not read from a clock: whoever changes something goes one
//! step on from what they saw. Only between two who saw the same does the time decide, and then
//! the hash, so everybody ends up with the same.
//!
//! An entry has lives. Taking a task off begins a new one, and nothing said about an earlier life
//! counts any more: so a task doesn't come back from someone who was offline and ticked it off
//! ten times meanwhile. A device puts its next task where one of its own was before: what is left
//! of tasks that are gone never grows beyond the most there were at once.
//!
//! Entries count while who signed them is in the group with that device. When someone goes, the
//! founder signs what is left of them anew.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::chat::ChatId;
use crate::codec::{clean_name, dec, enc};
use crate::crypto::{Secret, hash, sign, verify};
use crate::person::{DeviceId, PersonId};
use crate::{DAY, Error, MINUTE, Millis, Result};

pub const MAX_TASKS: usize = 50;
/// Characters in a task.
pub const MAX_TASK: usize = 200;
/// The longest a timer may run. (The shortest is a second.)
pub const MAX_TIMER: Millis = DAY;
const STUDY: &str = "n0te friends study v1";
/// Entries kept, with those of tasks that are gone; and how many may come from one person.
const MAX_ENTRIES: usize = 400;
const MAX_EACH: usize = 100;
/// Bytes of one entry, and in it of what only a later n0te understands.
const MAX_ENTRY: usize = 2500;
const MAX_MORE: usize = 512;
/// The highest life that counts at a time: one for every second there was, and a day for clocks that
/// aren't the same. Nobody gets near it who doesn't cheat; who does can't go so far ahead that
/// nobody could follow, since a second later there is another one. And everybody says the same about
/// it, whatever they had heard before and whoever brings it.
pub(crate) fn most(world: Millis) -> u64 {
    world.saturating_add(DAY) / 1000
}
/// So many changes and it goes on in the next life: there is always a later one.
const MAX_STEP: u32 = 1 << 20;
/// Between two tasks, for others to be put there.
const GAP: u64 = 1 << 32;

/// The timer and the tasks of a group, for showing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Study {
    pub timer: Option<Timer>,
    /// In their order.
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timer {
    pub length: Millis,
    /// 0: it is over.
    pub left: Millis,
    pub running: bool,
    /// When it is over by this device's clock, if it runs.
    pub ends: Option<Millis>,
    /// Who started it, as whoever paused it last says.
    pub by: PersonId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub id: TaskId,
    pub text: String,
    /// Who does it. None: "frei".
    pub who: Option<PersonId>,
    /// Who ticked it off, as whoever changed the task last says.
    pub done: Option<PersonId>,
}

/// A task's name. Another one in the same place later has another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId {
    pub device: DeviceId,
    pub slot: u8,
    pub life: u64,
}

impl std::fmt::Display for TaskId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}-{}", self.device, self.slot, self.life)
    }
}
impl std::str::FromStr for TaskId {
    type Err = Error;
    fn from_str(s: &str) -> Result<TaskId> {
        let v: Vec<&str> = s.split('-').collect();
        let [d, slot, life] = v[..] else { return Err(Error::Unreadable) };
        Ok(TaskId { device: d.parse()?, slot: slot.parse().map_err(|_| Error::Unreadable)?, life: life.parse().map_err(|_| Error::Unreadable)? })
    }
}

/// What to do with the timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerStep {
    /// A new one, also in place of one that runs.
    Start(Millis),
    Pause,
    Go,
    /// Away with it.
    Stop,
}

/// What to change about a task; the rest stays.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TaskChange {
    pub text: Option<String>,
    /// `Some(None)`: nobody any more.
    pub who: Option<Option<PersonId>>,
    pub done: Option<bool>,
    /// Which one in the list it is then, from 0.
    pub place: Option<usize>,
}

// --- entries ------------------------------------------------------------------------------------

/// Where a task stands: a device has [`MAX_TASKS`] of these. None: the timer.
pub(crate) type Slot = Option<(DeviceId, u8)>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Clock {
    pub length: Millis,
    /// When it began, or would have without the pauses, by the world's clock.
    pub started: Millis,
    /// How much had passed when it was paused.
    pub paused: Option<Millis>,
    pub by: PersonId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Job {
    pub text: String,
    pub who: Option<PersonId>,
    pub done: Option<PersonId>,
    pub place: u64,
}

/// Something about an entry that only a later n0te knows: stays when this one changes the entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct More {
    pub what: u16,
    pub data: Vec<u8>,
}

/// Later versions put new things into `more`: a field at the end would be lost with the next change
/// by this one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Body {
    pub chat: ChatId,
    pub person: PersonId,
    pub slot: Slot,
    pub life: u64,
    pub step: u32,
    pub at: Millis,
    /// One of the two, or neither: gone.
    pub clock: Option<Clock>,
    pub job: Option<Job>,
    pub more: Vec<More>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Signed {
    body: Vec<u8>,
    pub device: DeviceId,
    sig: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub body: Body,
    pub signed: Signed,
    /// When the timer began by this device's own clock, if that is known better than from
    /// [`Clock::started`].
    pub start: Option<Millis>,
}

impl Entry {
    pub(crate) fn make(body: Body, device: DeviceId, key: &Secret) -> Entry {
        let bytes = enc(&body);
        Entry { signed: Signed { device, sig: sign(key, STUDY, &bytes), body: bytes }, body, start: None }
    }

    pub(crate) fn open(signed: Signed, chat: &ChatId) -> Result<Entry> {
        if signed.body.len() > MAX_ENTRY {
            return Err(Error::TooBig);
        }
        let mut body: Body = dec(&signed.body)?;
        if body.chat != *chat {
            return Err(Error::Forged);
        }
        verify(&signed.device.0, STUDY, &signed.body, &signed.sig)?;
        let right = body.more.iter().map(|m| m.data.len() + 8).sum::<usize>() <= MAX_MORE;
        let right = right
            && match (&body.slot, &mut body.clock, &mut body.job) {
                (Some((_, n)), None, None) => (*n as usize) < MAX_TASKS,
                (None, None, None) => true,
                (None, Some(c), None) => timer_length(c.length) && c.paused.is_none_or(|p| p <= c.length),
                (Some((_, n)), None, Some(j)) => {
                    j.text = clean_name(&j.text, MAX_TASK);
                    (*n as usize) < MAX_TASKS && !j.text.is_empty()
                }
                _ => false,
            };
        if right { Ok(Entry { body, signed, start: None }) } else { Err(Error::Unreadable) }
    }

    pub(crate) fn gone(&self) -> bool {
        self.body.clock.is_none() && self.body.job.is_none()
    }
    pub(crate) fn writer(&self) -> (PersonId, DeviceId) {
        (self.body.person, self.signed.device)
    }
    /// Which of two counts. Between two that saw the same, one that says "gone".
    fn rank(&self) -> (u64, u32, bool, Millis, [u8; 32]) {
        (self.body.life, self.body.step, self.gone(), self.body.at, hash("n0te friends study rank v1", &[&self.signed.body, &self.signed.device.0]))
    }
    /// The numbers of the next change, or of the next life.
    pub(crate) fn next(&self, anew: bool) -> (u64, u32) {
        if anew || self.body.step >= MAX_STEP { (self.body.life.saturating_add(1), 0) } else { (self.body.life, self.body.step + 1) }
    }
    pub(crate) fn id(&self) -> Option<TaskId> {
        self.body.slot.map(|(device, slot)| TaskId { device, slot, life: self.body.life })
    }
    /// `now` by this device's clock, `world` by the relays'.
    pub(crate) fn passed(&self, now: Millis, world: Millis) -> Option<Millis> {
        let c = self.body.clock.as_ref()?;
        let runs = || self.start.map_or(world.saturating_sub(c.started), |s| now.saturating_sub(s));
        Some(c.paused.unwrap_or_else(runs).min(c.length))
    }
}

pub(crate) fn timer_length(l: Millis) -> bool {
    (1000..=MAX_TIMER).contains(&l)
}

// --- all of a group -----------------------------------------------------------------------------

/// Who may have signed: the members, each with the devices believed to be theirs.
pub(crate) type Writers = BTreeSet<(PersonId, DeviceId)>;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    signed: Signed,
    start: Option<Millis>,
}

/// As it lies on the disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct File {
    chat: ChatId,
    entries: Vec<Kept>,
    unsent: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Board {
    pub entries: BTreeMap<Slot, Entry>,
    /// Changed here, and not on its way yet.
    pub unsent: bool,
}

impl Board {
    pub(crate) fn read(f: File) -> (ChatId, Board) {
        let open = |k: Kept| Entry::open(k.signed, &f.chat).ok().map(|e| (e.body.slot, Entry { start: k.start, ..e }));
        (f.chat, Board { entries: f.entries.into_iter().filter_map(open).collect(), unsent: f.unsent })
    }
    pub(crate) fn file(&self, chat: ChatId) -> File {
        File { chat, entries: self.entries.values().map(|e| Kept { signed: e.signed.clone(), start: e.start }).collect(), unsent: self.unsent }
    }

    /// Those that count now.
    pub(crate) fn valid<'a>(&'a self, who: &'a Writers) -> impl Iterator<Item = &'a Entry> {
        self.entries.values().filter(|e| who.contains(&e.writer()))
    }

    /// The same for everybody who has the same.
    pub(crate) fn digest(&self, who: &Writers) -> [u8; 32] {
        let all: Vec<u8> = self.valid(who).flat_map(|e| e.rank().4).collect();
        hash("n0te friends study digest v1", &[&all])
    }

    /// Takes one in if it counts more than what is there. `most`: [`most`] now.
    pub(crate) fn take(&mut self, e: Entry, most: u64, who: &Writers) -> bool {
        if e.body.life > most || !who.contains(&e.writer()) {
            return false;
        }
        let slot = e.body.slot;
        let known = self.entries.get(&slot).filter(|k| who.contains(&k.writer()));
        if known.is_some_and(|k| k.rank() >= e.rank()) {
            return false;
        }
        if !self.entries.contains_key(&slot) && slot.is_some() {
            if self.entries.len() >= MAX_ENTRIES {
                self.entries.retain(|_, e| who.contains(&e.writer()));
            }
            if self.entries.len() >= MAX_ENTRIES || self.entries.values().filter(|x| x.body.person == e.body.person).count() >= MAX_EACH {
                return false;
            }
        }
        self.entries.insert(slot, e);
        true
    }

    /// What a vault says, signed by a device that is off now: it is to be signed anew.
    pub(crate) fn put_back(&mut self, e: Entry) {
        if self.entries.get(&e.body.slot).is_none_or(|k| k.rank() < e.rank()) {
            self.entries.insert(e.body.slot, e);
        }
    }

    /// The tasks, in their order.
    pub(crate) fn jobs<'a>(&'a self, who: &'a Writers) -> Vec<(TaskId, &'a Job)> {
        let mut v: Vec<(TaskId, &Job)> = self.valid(who).filter_map(|e| Some((e.id()?, e.body.job.as_ref()?))).collect();
        v.sort_by_key(|(id, j)| (j.place, *id));
        v
    }

    /// Where the next task of a device goes.
    pub(crate) fn free(&self, device: DeviceId, who: &Writers) -> Option<Slot> {
        (0..MAX_TASKS as u8).map(|n| Some((device, n))).find(|s| self.entries.get(s).is_none_or(|e| e.gone() || !who.contains(&e.writer())))
    }
}

/// The number that puts something at `i` between these (sorted). None: there is no room.
pub(crate) fn between(v: &[u64], i: usize) -> Option<u64> {
    let low = if i == 0 { 0 } else { v[i - 1] };
    match v.get(i) {
        None => low.checked_add(GAP),
        Some(high) => (high.saturating_sub(low) >= 2).then(|| low + (high - low) / 2),
    }
}
/// All of them with room in between.
pub(crate) fn spread(i: usize) -> u64 {
    (i as u64 + 1) * GAP
}

/// Changes that come right after each other go out together: this long after the last one, and
/// this long after the first at the latest.
pub(crate) const WAIT: Millis = 3_000;
pub(crate) const WAIT_MOST: Millis = 10_000;
/// What isn't fetched by then comes when two meet.
pub(crate) const LIFE: Millis = 7 * DAY;
const _: () = assert!(WAIT_MOST < MINUTE);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::sign_public;

    struct Side(PersonId, DeviceId, Secret);
    fn side(n: u8) -> Side {
        let k = Secret([n; 32]);
        Side(PersonId([n; 32]), DeviceId(sign_public(&k)), k)
    }
    const G: ChatId = ChatId([7; 32]);
    const FAR: u64 = 1_000_000;
    impl Side {
        fn entry(&self, slot: Slot, life: u64, step: u32, at: Millis, text: Option<&str>) -> Entry {
            let job = text.map(|t| Job { text: t.into(), who: None, done: None, place: 5 });
            Entry::make(Body { chat: G, person: self.0, slot, life, step, at, clock: None, job, more: vec![] }, self.1, &self.2)
        }
    }
    fn both(a: &Side, b: &Side) -> Writers {
        [(a.0, a.1), (b.0, b.1)].into()
    }

    #[test]
    fn whatever_the_order_everybody_ends_up_with_the_same() {
        let (a, b) = (side(1), side(2));
        let who = both(&a, &b);
        let s = Some((a.1, 0));
        let v = [
            a.entry(s, 1, 0, 9, Some("eins")),
            b.entry(s, 1, 1, 5, Some("zwei")),
            a.entry(s, 1, 1, u64::MAX, Some("Uhr falsch")),
            b.entry(s, 1, 900, 5, Some("oft geändert")),
            a.entry(s, 2, 0, 1, None),
            b.entry(s, 2, 0, 99, Some("gleich weit")),
        ];
        let mut digests = BTreeSet::new();
        for from in 0..v.len() {
            for turn in [1, 5] {
                let mut x = Board::default();
                (0..v.len()).for_each(|i| _ = x.take(v[(from + i * turn) % v.len()].clone(), FAR, &who));
                assert!(x.entries[&s].gone(), "taken off counts before anything about the life before");
                digests.insert(x.digest(&who));
            }
        }
        assert_eq!(digests.len(), 1);
    }

    #[test]
    fn who_isnt_in_it_has_no_say_and_what_they_said_goes() {
        let (a, b) = (side(1), side(2));
        let s = Some((a.1, 0));
        let mut x = Board::default();
        assert!(x.take(a.entry(s, 1, 0, 1, Some("eins")), FAR, &both(&a, &b)));
        assert!(x.take(b.entry(s, 1, 7, 1, Some("böse")), FAR, &both(&a, &b)));
        let left = [(a.0, a.1)].into();
        assert!(x.jobs(&left).is_empty() && !x.take(b.entry(s, 1, 9, 1, Some("böse")), FAR, &left));
        // Whoever still has the one before brings it back.
        assert!(x.take(a.entry(s, 1, 0, 1, Some("eins")), FAR, &left));
        assert_eq!(x.jobs(&left).len(), 1);
    }

    #[test]
    fn nobody_can_pin_an_entry_or_fill_the_list() {
        let (a, b) = (side(1), side(2));
        let who = both(&a, &b);
        let s = Some((a.1, 0));
        let mut x = Board::default();
        assert!(!x.take(b.entry(s, u64::MAX, 0, 1, Some("x")), FAR, &who) && !x.take(b.entry(s, FAR + 1, 0, 1, None), FAR, &who));
        assert!(x.take(b.entry(s, FAR, u32::MAX, u64::MAX, Some("x")), FAR, &who));
        let (life, step) = x.entries[&s].next(false);
        assert!(!x.take(a.entry(s, life, step, 0, Some("weiter")), FAR, &who));
        assert!(x.take(a.entry(s, life, step, 0, Some("weiter")), FAR + 1, &who), "a second later");
        for i in 0..200u8 {
            x.take(b.entry(Some((DeviceId([i; 32]), i % 50)), 1, 0, 1, Some("voll")), FAR, &who);
        }
        assert_eq!(x.entries.len(), 1 + MAX_EACH);
        assert!(x.free(a.1, &who).is_some());
    }

    #[test]
    fn entries_that_make_no_sense_are_refused() {
        let a = side(1);
        let clock = |length, paused| Some(Clock { length, started: u64::MAX, paused, by: a.0 });
        let body = |slot, clock, text: Option<String>| Body { chat: G, person: a.0, slot, life: 1, step: 0, at: 0, clock, job: text.map(|text| Job { text, who: None, done: None, place: 0 }), more: vec![] };
        let open = |b: Body| Entry::open(Entry::make(b, a.1, &a.2).signed, &G);
        let s = Some((a.1, 3));
        assert!(open(body(None, clock(MINUTE, None), None)).is_ok() && open(body(s, None, Some("ja".into()))).is_ok());
        for b in [
            body(None, clock(0, None), None),
            body(None, clock(MAX_TIMER + 1, None), None),
            body(None, clock(MINUTE, Some(MINUTE + 1)), None),
            body(None, None, Some("x".into())),
            body(s, clock(MINUTE, None), None),
            body(s, clock(MINUTE, None), Some("x".into())),
            body(s, None, Some(" \u{202E}\n".into())),
            body(s, None, Some("x".repeat(3000))),
            body(Some((a.1, 50)), None, Some("x".into())),
            Body { more: vec![More { what: 1, data: vec![0; 600] }], ..body(s, None, Some("x".into())) },
            Body { chat: ChatId([8; 32]), ..body(s, None, Some("x".into())) },
        ] {
            assert!(open(b.clone()).is_err(), "{b:?}");
        }
        assert_eq!(open(body(s, None, Some("ä".repeat(300)))).unwrap().body.job.unwrap().text.chars().count(), MAX_TASK);
        // Signed by somebody else.
        let mut e = Entry::make(body(s, None, Some("x".into())), a.1, &a.2).signed;
        e.device = side(2).1;
        assert!(Entry::open(e, &G).is_err());
    }

    #[test]
    fn there_is_room_between_or_it_is_said() {
        assert_eq!((between(&[], 0), between(&[10], 0), between(&[10, 11], 1), between(&[10, 20], 1)), (Some(GAP), Some(5), None, Some(15)));
        assert_eq!((between(&[u64::MAX], 1), between(&[0], 0), between(&[5, 5], 1)), (None, None, None));
        assert!((0..MAX_TASKS).map(spread).is_sorted());
    }

    #[test]
    fn a_tasks_name_is_text_and_back() {
        let id = TaskId { device: side(1).1, slot: 4, life: 77 };
        assert_eq!(id.to_string().parse::<TaskId>().unwrap(), id);
        assert!("x-1".parse::<TaskId>().is_err());
    }
}
