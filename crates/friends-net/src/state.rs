//! What has to survive a restart: when which relay was asked, which blocks were dealt with, and
//! what lies in Drive. All of it can be lost without losing a message; it only costs a second
//! look (and files in Drive then go after a month).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use n0te_friends::{Endpoint, FileOffer, Millis, PersonId};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::plan::{Address, Asks};

/// Blocks remembered as dealt with, and for how long (a little longer than relays keep them).
const SEEN: usize = 20_000;
const SEEN_DAYS: u64 = 40;

pub(crate) type Mark = [u8; 16];

pub(crate) fn mark(wire: &[u8]) -> Mark {
    blake3::hash(wire).as_bytes()[..16].try_into().expect("16 bytes")
}

/// A question that didn't fit into its budget: the rest of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Rest {
    pub relay: String,
    pub since: u64,
    pub until: Option<u64>,
    pub addresses: Vec<Address>,
}

/// Something of ours in Drive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Lying {
    pub names: Vec<String>,
    /// How friends find it (`gdrive:<id>,<id>`).
    pub place: String,
    pub at: Millis,
    pub bytes: u64,
    pub what: What,
    /// Nobody needs it any more.
    pub gone: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum What {
    /// A parcel for an item that is on its way.
    Parcel { item: [u8; 16], hash: [u8; 16], size: u32 },
    /// A file, and who still wants it.
    File { hash: [u8; 32], key: [u8; 32], people: Vec<PersonId> },
}

/// A parcel of a friend's that lies in their Drive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Fetch {
    pub person: PersonId,
    pub place: String,
    pub hash: [u8; 16],
    pub size: u32,
    pub since: Millis,
    pub tries: u32,
    pub next: Millis,
}

/// What waits at most, for everybody together.
const FETCHES: usize = 40 * n0te_friends::friends::LIES;

/// Notes one more. With no room left it takes the place of the latest of whoever has the most
/// waiting: one friend alone can't push out what the others sent.
pub(crate) fn wait_for(list: &mut Vec<Fetch>, new: Fetch) -> bool {
    if list.iter().any(|f| f.place == new.place) {
        return false;
    }
    if list.len() >= FETCHES {
        let mut per: BTreeMap<PersonId, usize> = BTreeMap::new();
        list.iter().for_each(|f| *per.entry(f.person).or_default() += 1);
        let mine = per.get(&new.person).copied().unwrap_or(0);
        let Some((most, n)) = per.into_iter().max_by_key(|(_, n)| *n) else { return false };
        if n <= mine + 1 {
            return false;
        }
        let Some(i) = list.iter().rposition(|f| f.person == most) else { return false };
        list.remove(i);
    }
    list.push(new);
    true
}

/// The hour's bytes fetched so far, by friend.
#[derive(Debug, Default)]
pub(crate) struct Hour {
    pub since: Millis,
    by: BTreeMap<PersonId, usize>,
}
impl Hour {
    pub fn new(since: Millis) -> Hour {
        Hour { since, ..Hour::default() }
    }
    /// Counts it if it still fits: nobody takes more than half of the hour, except with a
    /// single parcel.
    pub fn take(&mut self, person: PersonId, size: usize, most: usize) -> bool {
        let all: usize = self.by.values().sum();
        let mine = self.by.get(&person).copied().unwrap_or(0);
        let ok = all.saturating_add(size) <= most && (mine == 0 || mine.saturating_add(size) <= most / 2);
        if ok {
            *self.by.entry(person).or_default() += size;
        }
        ok
    }
}

/// A file a friend asked for, not in Drive yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Give {
    pub person: PersonId,
    pub offer: FileOffer,
    pub path: PathBuf,
    pub since: Millis,
    pub tries: u32,
    pub next: Millis,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct State {
    pub asks: Asks,
    pub rests: Vec<Rest>,
    /// When the last round began, in seconds.
    pub last_round: u64,
    /// The world's clock minus ours in seconds, as relays say.
    pub offset: i64,
    pub lying: Vec<Lying>,
    pub fetches: Vec<Fetch>,
    pub gives: Vec<Give>,
    /// When Drive was last looked through for forgotten things.
    pub swept: Millis,
    /// For later n0tes.
    pub more: Vec<Endpoint>,
}

/// Blocks that were dealt with. Pieces of a parcel only count once the parcel is whole: until
/// then they are only in memory, and are needed again after a restart.
#[derive(Default)]
pub(crate) struct Seen {
    done: BTreeMap<Mark, u64>,
    now: BTreeSet<Mark>,
    sets: BTreeMap<[u8; 16], Vec<Mark>>,
}

impl Seen {
    pub(crate) fn has(&self, m: &Mark) -> bool {
        self.done.contains_key(m) || self.now.contains(m)
    }
    pub(crate) fn done(&mut self, m: Mark, now: u64) {
        self.done.insert(m, now);
    }
    /// Only until the next start.
    pub(crate) fn for_now(&mut self, m: Mark) {
        if self.now.len() > SEEN {
            self.now.clear();
            self.sets.clear();
        }
        self.now.insert(m);
    }
    pub(crate) fn piece(&mut self, set: [u8; 16], m: Mark) {
        self.for_now(m);
        self.sets.entry(set).or_default().push(m);
    }
    pub(crate) fn whole(&mut self, set: &[u8; 16], last: Mark, now: u64) {
        for m in self.sets.remove(set).into_iter().flatten().chain([last]) {
            self.now.remove(&m);
            self.done.insert(m, now);
        }
    }
    fn tidy(&mut self, now: u64) {
        self.done.retain(|_, t| now.abs_diff(*t) < SEEN_DAYS * 86_400);
        if self.done.len() > SEEN {
            let mut times: Vec<u64> = self.done.values().copied().collect();
            times.sort_unstable();
            let old = times[times.len() - SEEN * 3 / 4];
            self.done.retain(|_, t| *t >= old);
        }
    }
}

/// The folder. Files are written whole or not at all, readable for this user only.
pub(crate) struct Disk {
    dir: PathBuf,
}

const VERSION: u8 = 1;

impl Disk {
    pub(crate) fn new(dir: &Path) -> Disk {
        Disk { dir: dir.to_path_buf() }
    }

    /// Nothing, or unreadable, or from another n0te: starts anew.
    fn get<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let b = std::fs::read(self.dir.join(name)).unwrap_or_default();
        match b.split_first() {
            Some((&VERSION, rest)) => postcard::from_bytes(rest).unwrap_or_default(),
            _ => T::default(),
        }
    }

    fn put<T: Serialize>(&self, name: &str, t: &T) -> std::io::Result<()> {
        let mut b = vec![VERSION];
        b.extend(postcard::to_allocvec(t).map_err(std::io::Error::other)?);
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!("{name}.tmp"));
        std::fs::write(&tmp, [])?;
        n0te_platform::fs::make_private(&tmp)?;
        std::fs::write(&tmp, b)?;
        std::fs::rename(&tmp, self.dir.join(name))
    }

    pub(crate) fn load(&self) -> (State, Seen) {
        (self.get("net.bin"), Seen { done: self.get("seen.bin"), ..Seen::default() })
    }

    pub(crate) fn save(&self, state: &State) -> std::io::Result<()> {
        self.put("net.bin", state)
    }

    pub(crate) fn save_seen(&self, seen: &mut Seen, now: u64) -> std::io::Result<()> {
        seen.tidy(now);
        self.put("seen.bin", &seen.done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_count_once_they_are_whole() {
        let dir = std::env::temp_dir().join(format!("n0te-net-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let disk = Disk::new(&dir);
        let (state, mut seen) = disk.load();
        assert_eq!(state, State::default());
        let m = |n: u8| mark(&[n]);
        seen.done(m(0), 1000);
        seen.piece([1; 16], m(1));
        seen.piece([1; 16], m(2));
        seen.piece([2; 16], m(3));
        assert!((0..4).all(|n| seen.has(&m(n))));
        seen.whole(&[1; 16], m(4), 1000);
        disk.save_seen(&mut seen, 1000).unwrap();
        disk.save(&State { offset: 7, ..State::default() }).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("net.bin")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let (state, seen) = disk.load();
        assert_eq!(state.offset, 7);
        assert!([0, 1, 2, 4].iter().all(|n| seen.has(&m(*n))) && !seen.has(&m(3)), "the unfinished one is needed again");
        // Damage costs nothing but a second look.
        for bytes in [&b""[..], &[1], &[9, 1, 2], &[1, 255, 255, 255, 255, 255, 255]] {
            std::fs::write(dir.join("net.bin"), bytes).unwrap();
            assert_eq!(disk.load().0, State::default());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn one_friend_cant_take_the_others_places() {
        let who = |n: u8| PersonId([n; 32]);
        let one = |p: u8, n: usize| Fetch { person: who(p), place: format!("{p}-{n}"), hash: [0; 16], size: 1, since: 0, tries: 0, next: 0 };
        let count = |l: &[Fetch], p: u8| l.iter().filter(|f| f.person == who(p)).count();
        let mut list = vec![];
        for n in 0..2 * FETCHES {
            wait_for(&mut list, one(1, n));
        }
        assert_eq!(list.len(), FETCHES);
        for n in 0..50 {
            assert!(wait_for(&mut list, one(2, n)), "there is always room for somebody else");
            assert!(!wait_for(&mut list, one(2, n)), "once is enough");
        }
        assert!(!wait_for(&mut list, one(1, 5000)));
        assert_eq!((count(&list, 1), count(&list, 2)), (FETCHES - 50, 50));
        assert_eq!(list[0].place, "1-0", "the first ones stay");

        let mut h = Hour::new(0);
        assert_eq!((0..100).filter(|_| h.take(who(1), 1, 64)).count(), 32);
        assert_eq!((0..100).filter(|_| h.take(who(2), 1, 64)).count(), 32);
        assert!(!h.take(who(3), 1, 64));
        let mut h = Hour::new(0);
        assert!(h.take(who(1), 60, 64) && !h.take(who(1), 1, 64), "a single big one still comes");
        assert!(!h.take(who(2), usize::MAX, 64));
    }

    #[test]
    fn the_memory_of_seen_things_stays_small() {
        let mut s = Seen::default();
        for n in 0..30_000u32 {
            s.done(mark(&n.to_le_bytes()), 1_000_000 + n as u64);
        }
        s.tidy(1_030_000);
        assert!(s.done.len() <= SEEN && s.has(&mark(&29_999u32.to_le_bytes())) && !s.has(&mark(&0u32.to_le_bytes())));
        s.tidy(1_030_000 + 50 * 86_400);
        assert!(s.done.is_empty());
    }
}
