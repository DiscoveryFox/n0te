//! A person: the Ed25519 person key and the signed list of devices, with name and colour.
//!
//! The person key is on every own device, so a lost device holds it too: it only says who the
//! first device was. Everything else is signed by device keys, messages too.
//!
//! # The rules: who belongs to a person
//!
//! What is said about a person's devices is a set of signed **steps** ([`Cards`]). A step is never
//! changed or taken back. What follows from a set of steps is the same for everybody who has it,
//! in whatever order it came ([`look`]); no count, no clock and no gap has a say in it.
//!
//! 1. **Who may.** The first device is the one that the person key vouches for. Every device that
//!    was ever put on the list, and every vault key, may put devices and vault keys on it, take
//!    them off, and say name, colour and where to deliver. None is worth more than another: nobody
//!    can tell a lost device from one that isn't, before somebody says so.
//! 2. **Who put whom on it** is part of that step, with the signature of who did it, and a device
//!    signs its own entry. So nobody can say that somebody else vouched for a device, or give
//!    somebody else's device another key.
//! 3. **Off is off for good, with all it brought along.** A removal names who goes and who stays;
//!    who signs it stays. A device belongs to the person if no removal names it as gone, and if a
//!    chain of devices, each putting the next one on the list, leads to it from the first one.
//!    Such a chain holds if every removal that takes off somebody in it also names the next one, as
//!    gone or as staying ([`Net::trace`]). So with a device goes everybody who is there only
//!    through it, over any number of steps, also those that the one who signs has never heard of.
//!    The person is asked about devices that would go like this, and about those that only the one
//!    who goes had taken off ([`Me::brought`]); without an answer they go, or stay off.
//! 4. **A removal ends every vault key** but those it names and those that were made knowing of
//!    it: whoever holds a device can have read the vault. The next vault gets a new key. Who came by
//!    a key that ended needs to be named, as in rule 3; and only who can be traced back themselves
//!    can say of a key that it was made knowing of a removal. Who came by a vault key is always asked about, too.
//! 5. **Every removal counts**, also one by a device that is off itself. So two devices that take
//!    each other off are both off, and only who stays by both belongs to the person.
//! 6. **Conflict.** Removals whose signers take each other off (also in a ring) leave it open who
//!    is right. So does a removal by a device that is off itself, if it takes off somebody who
//!    would be on the list else; and one that says of another one that it was not the person
//!    ([`Word::Off`], `against`). That is always said ([`Trust::odd`]). It ends when a device that
//!    all of them leave on the list takes off all the others, or when the person decides: friends
//!    compare the four words again, and the person says on their own device which ones are theirs
//!    ([`Me::settle`]).
//! 7. **Too late.** A device that was on the list here and was taken off can object for
//!    [`OBJECT_DAYS`] days after that was heard of here, and so can those that came by it. Later
//!    removals from there, and those of anybody else who is off, are refused (and that is said once). Where the person
//!    decided themselves, by hand on this device or by comparing words, there is no objection.
//!    A removal that its own signer said was not the person, before it was heard of here, doesn't
//!    count either, if that signer is on the list.
//! 8. **Limits never stop the removal of who fills them.** What is too many are new devices, and
//!    those are refused. A removal is dropped only if the same device says all of it again, with more.
//!    Taking a device off takes everything it made off too, so that always makes room. Names that
//!    nobody ever put on the list mean nothing.
//!
//! What follows for a lost device: until its removal is heard of it can do whatever its owner can.
//! After that nothing remains of what it did, but for this: whom it took off stays off until the
//! person says otherwise, and within the two weeks it can bring its owner into doubt.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::codec::{clean_name, dec, enc};
use crate::crypto::{Random, Secret, hash, seal_public, sign, sign_public, verify};
use crate::{DAY, Error, Millis, Result, hex};

pub const MAX_DEVICES: usize = 8;
const MAX_KEYS: usize = 8;
const MAX_NAME: usize = 64;
pub(crate) const MAX_HINTS: usize = 8;
pub(crate) const MAX_HINT: usize = 256;
/// Far beyond any real count: "one more" never runs over.
const MAX_COUNTER: u64 = 1 << 48;
/// How long a device that was taken off can still bring its person into doubt.
pub const OBJECT_DAYS: u64 = 14;
/// In one letter; and in one step.
const MAX_STEPS: usize = 250;
const MAX_WORD: usize = 16 << 10;
/// How many a removal names as gone. (More than fit stay off through the removals before.)
const MAX_OFF: usize = 128;
const MAX_STAY: usize = 32;
/// Beyond these nothing new is put on the list, and of removals only what matters is kept.
const FULL: usize = 100;
const MANY: usize = 24;
/// So often it is tried whether removals are needless.
const LOOKS: usize = 16;
/// What a device remembers of those that are off, for their old messages.
const MAX_PAST: usize = 256;

/// The format of a list of steps.
const CARDS: u8 = 1;
const STEP: &str = "n0te friends step v1";
const ENTRY: &str = "n0te friends device v1";

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub [u8; 32]);
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&hex(&self.0))
            }
        }
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}({})", stringify!($name), &hex(&self.0)[..8])
            }
        }
        impl std::str::FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                let b = data_encoding::HEXLOWER.decode(s.as_bytes()).map_err(|_| Error::Unreadable)?;
                Ok($name(b.try_into().map_err(|_| Error::Unreadable)?))
            }
        }
    };
}
pub(crate) use id;

id!(
    /// A person: their public key. Someone who lost every device and has no vault is a new person.
    PersonId
);
id!(
    /// One device of a person: its public signing key (made for friends, not iroh's).
    DeviceId
);

/// The iroh endpoint id of a device: where to reach it. A hint only, never proof of who is there.
pub type Endpoint = [u8; 32];

/// One device on a card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    /// Its X25519 key: parcels are sealed to it.
    pub seal: [u8; 32],
    pub endpoint: Endpoint,
    pub name: String,
    pub added: Millis,
}

/// What follows from a person's steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub person: PersonId,
    pub name: String,
    /// The colour of the round picture (0xAARRGGBB).
    pub colour: u32,
    /// Counts up with every change of name, colour or hints. It says nothing about the devices.
    pub counter: u64,
    pub devices: Vec<Device>,
    /// Keys that never count again: devices taken off the list (their old messages stay readable)
    /// and vault keys that ended.
    pub gone: Vec<DeviceId>,
    /// Keys that may sign a step although they are no device: the vault's.
    pub recovery: Vec<[u8; 32]>,
    /// Where friends can deliver, in the engine's own words (relays this person reads).
    pub hints: Vec<String>,
}

impl Card {
    pub fn device(&self, id: &DeviceId) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == *id)
    }
    pub fn has_endpoint(&self, e: &Endpoint) -> bool {
        self.devices.iter().any(|d| d.endpoint == *e)
    }
}

/// A device's entry with its own signature: made on the new device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub device: Device,
    sig: Vec<u8>,
}

impl Entry {
    pub(crate) fn check(&self) -> Result<()> {
        verify(&self.device.id.0, ENTRY, &enc(&self.device), &self.sig)
    }
}

pub(crate) type StepId = [u8; 16];

/// What a step says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Word {
    Device(Entry),
    /// A vault key, and the removals its maker knew of.
    Key { key: [u8; 32], seen: Vec<StepId> },
    /// `against`: removals that were not the person (they decided so; who hears it knows that the
    /// own devices don't agree, no more).
    Off { off: Vec<DeviceId>, stay: Vec<DeviceId>, against: Vec<StepId> },
    /// `seen`: the removals its maker knew of. A removal begins name and colour anew: whoever knows
    /// of more of them counts more, whatever the counter says.
    Face { name: String, colour: u32, counter: u64, hints: Vec<String>, seen: Vec<StepId> },
}

/// A signed step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Step {
    word: Vec<u8>,
    by: [u8; 32],
    sig: Vec<u8>,
    /// The person key's signature: only under the first one.
    root: Vec<u8>,
    #[serde(skip)]
    read: Option<(StepId, Word)>,
}

impl Step {
    fn make(person: &PersonId, word: Word, by: &Secret, root: Option<&Secret>) -> Step {
        let bytes = enc(&word);
        let all = enc(&(person, &bytes));
        let by_id = sign_public(by);
        let id = Self::id_of(person, &bytes, &by_id);
        Step { sig: sign(by, STEP, &all), root: root.map(|r| sign(r, STEP, &all)).unwrap_or_default(), by: by_id, word: bytes, read: Some((id, word)) }
    }
    fn id_of(person: &PersonId, word: &[u8], by: &[u8; 32]) -> StepId {
        hash("n0te friends step id v1", &[&person.0, by, word])[..16].try_into().expect("16 bytes")
    }
    /// Reads and checks one.
    fn open(mut self, person: &PersonId) -> Result<Step> {
        if self.word.len() > MAX_WORD {
            return Err(Error::TooBig);
        }
        let all = enc(&(person, &self.word));
        verify(&self.by, STEP, &all, &self.sig)?;
        if !self.root.is_empty() {
            verify(&person.0, STEP, &all, &self.root)?;
        }
        let word: Word = dec(&self.word)?;
        let ok = match &word {
            Word::Device(e) => {
                e.check()?;
                e.device.name.chars().count() <= MAX_NAME && (self.root.is_empty() || e.device.id.0 == self.by)
            }
            Word::Key { seen, .. } => self.root.is_empty() && seen.len() <= MAX_OFF,
            Word::Off { off, stay, against } => self.root.is_empty() && off.len() <= MAX_OFF && stay.len() <= MAX_STAY && against.len() <= MANY && !off.contains(&DeviceId(self.by)),
            Word::Face { name, counter, hints, seen, .. } => self.root.is_empty() && seen.len() <= MAX_OFF && name.chars().count() <= MAX_NAME && *counter <= MAX_COUNTER && hints.len() <= MAX_HINTS && hints.iter().all(|h| h.len() <= MAX_HINT),
        };
        if !ok {
            return Err(Error::Unreadable);
        }
        self.read = Some((Self::id_of(person, &self.word, &self.by), word));
        Ok(self)
    }
    fn id(&self) -> StepId {
        self.read.as_ref().expect("opened").0
    }
    fn word(&self) -> &Word {
        &self.read.as_ref().expect("opened").1
    }
    fn by(&self) -> DeviceId {
        DeviceId(self.by)
    }
    /// Whom it puts on the list.
    fn adds(&self) -> Option<DeviceId> {
        match self.word() {
            Word::Device(e) => Some(e.device.id),
            Word::Key { key, .. } => Some(DeviceId(*key)),
            _ => None,
        }
    }
    /// The removals that were not the person, as it says.
    fn against(&self) -> &[StepId] {
        if let Word::Off { against, .. } = self.word() { against } else { &[] }
    }
    fn is_key(&self) -> bool {
        matches!(self.word(), Word::Key { .. })
    }
    /// Whom it names as gone.
    fn offs(&self) -> &[DeviceId] {
        if let Word::Off { off, .. } = self.word() { off } else { &[] }
    }
    fn is_off(&self) -> bool {
        matches!(self.word(), Word::Off { .. })
    }
}

type Ids = BTreeSet<DeviceId>;

/// Who put whom on the list.
#[derive(Default)]
struct Net {
    /// Who can be traced back to the first device, and how many steps that takes.
    known: BTreeMap<DeviceId, usize>,
    brought: BTreeMap<DeviceId, Ids>,
    /// Who put whom on it as a device.
    devices: BTreeSet<(DeviceId, DeviceId)>,
    /// Who put which vault key on it, and the removals they knew of each time.
    keys: BTreeMap<(DeviceId, DeviceId), Vec<BTreeSet<StepId>>>,
}

impl Net {
    fn new(steps: &[Step]) -> Net {
        let mut n = Net::default();
        let Some(root) = steps.iter().find(|s| !s.root.is_empty()).map(Step::by) else { return n };
        for s in steps {
            if let Some(d) = s.adds().filter(|d| *d != root && *d != s.by()) {
                n.brought.entry(s.by()).or_default().insert(d);
                if let Word::Key { seen, .. } = s.word() {
                    n.keys.entry((s.by(), d)).or_default().push(seen.iter().copied().collect());
                } else {
                    n.devices.insert((s.by(), d));
                }
            }
        }
        n.known.insert(root, 0);
        let mut next = VecDeque::from([root]);
        while let Some(d) = next.pop_front() {
            let depth = n.known[&d] + 1;
            for c in n.brought.get(&d).into_iter().flatten() {
                if !n.known.contains_key(c) {
                    n.known.insert(*c, depth);
                    next.push_back(*c);
                }
            }
        }
        n
    }

    /// Who can be traced back to the first device by a chain that holds against all these removals
    /// (rule 3), and through whom; and which vault keys end (rule 4).
    fn trace(&self, against: &[Removal]) -> (BTreeMap<DeviceId, DeviceId>, Ids) {
        let Some(root) = self.known.iter().find(|k| *k.1 == 0).map(|k| *k.0) else { return Default::default() };
        let named = |d: &DeviceId| (0..against.len()).filter(|i| against[*i].takes(d)).collect::<BTreeSet<usize>>();
        // A vault key ends by every removal that its maker didn't know of and that doesn't let it stay.
        let ends = |seen: &BTreeSet<StepId>, d: &DeviceId| (0..against.len()).filter(|i| against[*i].ends.is_some_and(|id| !seen.contains(&id) && !against[*i].stay.contains(d))).collect::<BTreeSet<usize>>();
        let mut all = BTreeMap::from([(root, root)]);
        // Which removals take each of them off.
        let mut hit = BTreeMap::from([(root, named(&root))]);
        let mut next = VecDeque::from([root]);
        while let Some(x) = next.pop_front() {
            let of = hit[&x].clone();
            for d in self.brought.get(&x).into_iter().flatten().filter(|d| **d != root) {
                let mut new = named(d);
                let device = self.devices.contains(&(x, *d));
                if device && !of.iter().all(|i| against[*i].names(d)) {
                    continue;
                }
                if !device {
                    // (A key goes with who made it, unless it is named.)
                    new.extend(of.iter().filter(|i| !against[**i].names(d)));
                    let least = self.keys.get(&(x, *d)).into_iter().flatten().map(|seen| ends(seen, d)).reduce(|a, b| &a & &b);
                    new.extend(least.into_iter().flatten());
                }
                // (Several may have brought it: what one of them knew of is enough.)
                let both = hit.get(d).map_or(new.clone(), |old| old & &new);
                if hit.get(d) != Some(&both) {
                    all.entry(*d).or_insert(x);
                    hit.insert(*d, both);
                    next.push_back(*d);
                }
            }
        }
        (all, hit.into_iter().filter(|h| !h.1.is_empty()).map(|h| h.0).collect())
    }
    /// Everybody who is off if these removals count.
    fn gone(&self, against: &[Removal]) -> Ids {
        let (on, ended) = self.trace(against);
        self.known.keys().filter(|d| !on.contains_key(d) || ended.contains(d)).copied().collect()
    }
    /// The first device and everybody whom somebody put on the list as a device.
    fn put(&self) -> Ids {
        self.known.iter().filter(|k| *k.1 == 0).map(|k| *k.0).chain(self.devices.iter().map(|e| e.1)).collect()
    }
    /// `keys`: it ends vault keys too (rule 4).
    fn removal(&self, s: &Step, keys: bool) -> Option<Removal> {
        let Word::Off { off, stay, .. } = s.word() else { return None };
        let stay: Ids = stay.iter().filter(|d| !off.contains(d)).copied().chain([s.by()]).collect();
        // (Names that nobody put on the list mean nothing.)
        Some(Removal { off: off.iter().filter(|d| self.known.contains_key(d)).copied().collect(), stay, ends: keys.then(|| s.id()) })
    }
    /// Whom one removal alone takes off.
    fn removed(&self, s: &Step) -> Ids {
        self.removal(s, false).map(|r| self.gone(&[r])).unwrap_or_default()
    }
}

/// Who goes and who stays.
struct Removal {
    off: Ids,
    stay: Ids,
    /// It ends vault keys, but for those made knowing of this step.
    ends: Option<StepId>,
}

impl Removal {
    fn takes(&self, d: &DeviceId) -> bool {
        self.off.contains(d)
    }
    fn names(&self, d: &DeviceId) -> bool {
        self.off.contains(d) || self.stay.contains(d)
    }
}

/// What a device knows without a step that says so: these are off, and these stay all the same. (The
/// person said it by comparing words, or a group's founder does.)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Barred {
    off: Ids,
    stay: Ids,
}

/// What follows from a set of steps.
#[derive(Debug, Clone, PartialEq)]
struct View {
    card: Card,
    /// The removals that no other one contains, and whom each takes off.
    off: BTreeMap<StepId, (DeviceId, Ids)>,
    /// Everybody who is off.
    gone: Ids,
    /// Who can be traced back, and through whom.
    from: BTreeMap<DeviceId, DeviceId>,
    /// In conflict (rule 6): who signed the removals in question, and whom they take off.
    clash: Ids,
    odd: bool,
    face: StepId,
}

/// The rules, applied.
fn look(person: PersonId, steps: &[Step], out: &[Barred]) -> Result<View> {
    let net = Net::new(steps);
    let all: Vec<&Step> = steps.iter().filter(|s| s.is_off() && net.known.contains_key(&s.by())).collect();
    // What a device says again, with more, makes its earlier word needless. (Only its own: and only
    // the words count for this, not what follows from them, which changes with what else is known.)
    let less = |u: &Step, s: &Step| u.by == s.by && u.offs().iter().all(|d| s.offs().contains(d)) && u.against().iter().all(|a| s.against().contains(a));
    let within = |u: &Step, s: &Step| u.id() != s.id() && less(u, s) && (!less(s, u) || s.id() < u.id());
    let left: Vec<&Step> = all.iter().filter(|u| !all.iter().any(|s| within(u, s))).copied().collect();
    let mut count: Vec<Removal> = left.iter().filter_map(|s| net.removal(s, true)).collect();
    let off: BTreeMap<StepId, (DeviceId, Ids)> = left.iter().zip(&count).map(|(s, r)| (s.id(), (s.by(), net.gone(std::slice::from_ref(r))))).collect();
    let named: Ids = count.iter().flat_map(|r| &r.off).copied().collect();
    count.extend(out.iter().map(|b| Removal { off: b.off.clone(), stay: b.stay.clone(), ends: None }));
    let (from, gone) = (net.trace(&count).0, net.gone(&count));
    // Conflicts: take away every removal whose signer nobody left takes off; what remains is a ring.
    // (Who is taken off by somebody who is on the list doesn't contradict them: that settled it.)
    let mut ring: BTreeMap<DeviceId, Ids> = BTreeMap::new();
    off.values().for_each(|(by, o)| ring.entry(*by).or_default().extend(o.iter().copied()));
    let settled: Ids = off.values().filter(|(by, _)| !gone.contains(by)).flat_map(|o| &o.1).copied().collect();
    ring.retain(|by, _| !settled.contains(by));
    loop {
        let hit: Ids = ring.values().flatten().copied().collect();
        let n = ring.len();
        ring.retain(|by, _| hit.contains(by));
        if ring.len() == n {
            break;
        }
    }
    let mut clash: Ids = ring.iter().flat_map(|(by, o)| o.iter().chain([by])).copied().collect();
    let denied: BTreeSet<StepId> = all.iter().filter(|s| off.contains_key(&s.id()) && !gone.contains(&s.by())).flat_map(|s| s.against()).copied().collect();
    // And who is off only by the word of somebody who is off themselves, and would be on the list
    // else: nobody who belongs to the person says so.
    let theirs = count.into_iter().zip(left.iter().map(|s| gone.contains(&s.by())).chain(std::iter::repeat(false))).filter(|x| !x.1).map(|x| x.0).collect::<Vec<Removal>>();
    let without = net.gone(&theirs);
    let who: Ids = net.put().into_iter().filter(|d| gone.contains(d) && !without.contains(d)).collect();
    if !who.is_empty() {
        // (Those who said so; also if it only follows from several of them together.)
        let said: Vec<&(DeviceId, Ids)> = off.values().filter(|(by, _)| gone.contains(by)).collect();
        let named: Vec<DeviceId> = said.iter().filter(|x| !x.1.is_disjoint(&who)).map(|x| x.0).collect();
        clash.extend(if named.is_empty() { said.iter().map(|x| x.0).collect() } else { named });
        clash.extend(who);
    }
    clash.extend(off.iter().filter(|(id, _)| denied.contains(*id)).flat_map(|(_, (by, o))| o.iter().chain([by])).copied());

    let mut devices: BTreeMap<DeviceId, (StepId, &Entry)> = BTreeMap::new();
    let mut faces: Vec<(bool, (usize, u64, StepId), &Step)> = vec![];
    for s in steps.iter().filter(|s| net.known.contains_key(&s.by())) {
        match s.word() {
            Word::Device(e) if !gone.contains(&e.device.id) => {
                let new = (s.id(), e);
                devices.entry(e.device.id).and_modify(|d| if new.0 < d.0 { *d = new }).or_insert(new);
            }
            Word::Face { .. } => faces.push((!gone.contains(&s.by()), face_rank(s, &off, &gone), s)),
            _ => {}
        }
    }
    let mut list: Vec<Device> = devices.into_values().map(|(_, e)| Device { name: clean_name(&e.device.name, MAX_NAME), ..e.device.clone() }).collect();
    list.sort_by_key(|d| (net.known[&d.id], d.added, d.id));
    list.truncate(MAX_DEVICES);
    let on = |k: &&DeviceId| net.known.contains_key(k) && !gone.contains(k) && list.iter().all(|d| d.id != **k);
    let mut recovery: Vec<DeviceId> = net.keys.keys().map(|k| &k.1).filter(on).copied().collect::<Ids>().into_iter().collect();
    recovery.sort_by_key(|k| (net.known[k], *k));
    recovery.truncate(MAX_KEYS);
    let (said, _, face) = faces.into_iter().max_by_key(|(on, n, _)| (*on, *n)).ok_or(Error::Unreadable)?;
    let Word::Face { name, colour, counter, hints, .. } = face.word() else { unreachable!("a face") };
    let card = Card {
        person,
        name: clean_name(name, MAX_NAME),
        colour: *colour,
        counter: *counter,
        gone: gone.iter().chain(&named).filter(|d| list.iter().all(|x| x.id != **d) && !recovery.contains(d)).copied().collect::<Ids>().into_iter().collect(),
        devices: list,
        recovery: recovery.iter().map(|k| k.0).collect(),
        // (A name is needed, also one by somebody who is off. Where to deliver isn't: never there.)
        hints: hints.iter().filter(|h| said && !h.is_empty() && h.chars().all(|c| !c.is_control() && !c.is_whitespace())).cloned().collect(),
    };
    Ok(View { card, off, gone, from, odd: !clash.is_empty(), clash, face: face.id() })
}

/// Which of two names counts: one by who knows of more removals (by devices that are on the list),
/// then the later one.
fn face_rank(s: &Step, off: &BTreeMap<StepId, (DeviceId, Ids)>, gone: &Ids) -> (usize, u64, StepId) {
    let Word::Face { counter, seen, .. } = s.word() else { return (0, 0, s.id()) };
    (off.iter().filter(|(o, (by, _))| !gone.contains(by) && seen.contains(o)).count(), *counter, s.id())
}

/// Of a set of steps, what is needed for the same to follow from it, and for others to check it.
/// `all`: also vault keys, and what others say of name and colour.
fn needed(v: &View, steps: &[Step], all: bool, me: Option<DeviceId>) -> Vec<Step> {
    let net = Net::new(steps);
    let on = |d: &DeviceId| v.card.device(d).is_some();
    let count = |s: &Step| matches!(s.word(), Word::Face { .. }).then(|| face_rank(s, &v.off, &v.gone));
    let last = |s: &Step| !steps.iter().any(|o| o.by == s.by && count(o) > count(s));
    let keep = |s: &&Step| match s.word() {
        Word::Off { .. } => v.off.contains_key(&s.id()),
        Word::Face { .. } => s.id() == v.face || (all && on(&s.by()) && last(s)),
        _ => !s.root.is_empty(),
    };
    let mut kept: Vec<&Step> = steps.iter().filter(keep).collect();
    // Who was taken off by name and would be on the list else: nobody would know them. And who is
    // in question.
    let mut taken: Vec<DeviceId> = v.clash.iter().filter(|d| net.known.contains_key(d)).copied().collect();
    taken.sort_by_key(|d| net.known[d]);
    taken.truncate(2 * MAX_DEVICES);
    for s in kept.iter().filter(|s| s.is_off()) {
        let (Word::Off { off, .. }, set) = (s.word(), net.removed(s)) else { continue };
        taken.extend(off.iter().filter(|d| net.known.contains_key(d) && net.brought.iter().any(|(b, c)| !set.contains(b) && c.contains(d))));
    }
    taken.extend(me.filter(|d| net.known.contains_key(d)));
    // And who is on the list or signed something, with those who brought them, back to the first.
    // Who is on the list: by everybody who vouches for them, so that nobody can drag them along.
    let mut next: Vec<DeviceId> = taken.into_iter().chain(kept.iter().map(|s| s.by())).chain(v.card.devices.iter().map(|d| d.id)).chain(v.card.recovery.iter().filter(|_| all).map(|k| DeviceId(*k))).collect();
    let mut done = Ids::new();
    while let Some(d) = next.pop() {
        if !done.insert(d) {
            continue;
        }
        let short = |s: &Step| net.known.get(&s.by()).filter(|n| **n < net.known[&d]).map(|n| (*n, s.id()));
        let adds: Vec<&Step> = steps.iter().filter(|s| s.root.is_empty() && s.adds() == Some(d) && net.known.contains_key(&s.by()) && s.by() != d).collect();
        let first: Option<&&Step> = match v.from.get(&d) {
            Some(b) => adds.iter().filter(|s| s.by() == *b && !s.is_key()).min_by_key(|s| s.id()),
            None => adds.iter().filter(|s| short(s).is_some()).min_by_key(|s| short(s)),
        };
        // About a vault key everybody's word counts who can be traced back: they know of different
        // removals, and what one of them knew is enough. (Of each only what no other word of theirs
        // says too; and if somebody made very many, those by who is on the list.)
        let knew = |s: &Step| if let Word::Key { seen, .. } = s.word() { seen.iter().filter(|r| v.off.contains_key(*r)).copied().collect::<BTreeSet<StepId>>() } else { BTreeSet::new() };
        let mut keys: Vec<(BTreeSet<StepId>, &Step)> = adds.iter().filter(|s| s.is_key() && v.from.contains_key(&s.by())).map(|s| (knew(s), *s)).collect();
        keys.sort_by_key(|(k, s)| (v.from.get(&d) != Some(&s.by()), v.gone.contains(&s.by()), std::cmp::Reverse(k.len()), s.id()));
        let mut said: Vec<(BTreeSet<StepId>, &Step)> = vec![];
        for (k, s) in keys {
            if !said.iter().any(|(o, x)| x.by == s.by && k.is_subset(o)) {
                said.push((k, s));
            }
        }
        // (By whoever it is traced through one is enough, if others are there.)
        said.sort_by_key(|(k, s)| (v.gone.contains(&s.by()), std::cmp::Reverse(k.len()), s.id()));
        let through = said.iter().map(|x| x.1).find(|s| v.from.get(&d) == Some(&s.by()));
        let keys = through.into_iter().chain(said.iter().map(|x| x.1).take(MAX_KEYS));
        // (Somebody called a vault key a device as well: then it doesn't end like one.)
        let both = adds.iter().filter(|s| !s.is_key() && v.from.contains_key(&s.by()) && adds.iter().any(|s| s.is_key())).copied().take(MAX_DEVICES);
        let once = |s: &Step| s.is_key() || !adds.iter().any(|o| o.by == s.by && !o.is_key() && o.id() < s.id());
        let others = adds.iter().filter(|s| all && !v.gone.contains(&d) && !v.gone.contains(&s.by()) && once(s)).take(MAX_DEVICES + MAX_KEYS);
        let add: Vec<&Step> = first.into_iter().chain(others).copied().chain(keys).chain(both).collect();
        next.extend(add.iter().map(|s| s.by()));
        kept.extend(add);
    }
    let kept: BTreeSet<StepId> = kept.iter().map(|s| s.id()).collect();
    let mut seen = BTreeSet::new();
    steps.iter().filter(|s| kept.contains(&s.id()) && seen.insert(s.id())).cloned().collect()
}

/// What can be read again: one first device, everybody in it traced back to that, nothing twice.
fn whole(steps: &[Step], net: &Net) -> bool {
    let mut ids = BTreeSet::new();
    steps.len() <= MAX_STEPS && steps.iter().filter(|s| !s.root.is_empty()).count() == 1 && steps.iter().all(|s| ids.insert(s.id()) && net.known.contains_key(&s.by()))
}

/// A person's steps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cards {
    person: PersonId,
    steps: Vec<Step>,
    /// Which format has to be known to read these. (A later n0te says more here if there are words
    /// in it that mean nothing to this one, and only then.)
    needs: u8,
    #[serde(skip)]
    now: Option<View>,
}

impl Cards {
    /// Reads and checks steps from anywhere: each signed, by someone who is on the list through
    /// others in here.
    pub(crate) fn meet(cards: Cards) -> Result<Cards> {
        if cards.needs > CARDS {
            return Err(Error::Newer);
        }
        if cards.steps.len() > MAX_STEPS {
            return Err(Error::TooMany);
        }
        let person = cards.person;
        let steps = cards.steps.into_iter().map(|s| s.open(&person)).collect::<Result<Vec<Step>>>()?;
        let net = Net::new(&steps);
        if !whole(&steps, &net) {
            return Err(Error::Forged);
        }
        Cards { person, steps, needs: CARDS, now: None }.looked(&[])
    }

    fn looked(mut self, out: &[Barred]) -> Result<Cards> {
        self.now = Some(look(self.person, &self.steps, out)?);
        Ok(self)
    }
    fn view(&self) -> &View {
        self.now.as_ref().expect("read through meet")
    }
    pub(crate) fn card(&self) -> &Card {
        &self.view().card
    }
    fn has(&self, id: &StepId) -> bool {
        self.steps.iter().any(|s| s.id() == *id)
    }
    /// There never was another device or a vault key.
    pub(crate) fn alone(&self) -> bool {
        self.steps.iter().filter(|s| s.adds().is_some()).count() < 2
    }
    /// Whether a device was ever put on the list.
    pub(crate) fn names(&self, d: &DeviceId) -> bool {
        self.steps.iter().any(|s| s.adds() == Some(*d))
    }
    fn root(&self) -> DeviceId {
        self.steps.iter().find(|s| !s.root.is_empty()).expect("read through meet").by()
    }

    /// The entry of a device, on the list or not.
    pub(crate) fn entry(&self, d: &DeviceId) -> Option<Device> {
        self.steps.iter().find_map(|s| if let Word::Device(e) = s.word() { (e.device.id == *d).then(|| e.device.clone()) } else { None })
    }

    /// Whether a device that is known in here, but not on the list any more, was reached there.
    pub(crate) fn had_endpoint(&self, at: &Endpoint) -> bool {
        self.steps.iter().any(|s| matches!(s.word(), Word::Device(e) if e.device.endpoint == *at && self.card().device(&e.device.id).is_none()))
    }

    /// Which device signed a removal that counts and names `d`.
    pub(crate) fn removed_by(&self, d: &DeviceId) -> Option<Device> {
        let v = self.view();
        let who = self.steps.iter().filter(|s| v.gone.contains(d) && v.off.contains_key(&s.id()) && s.offs().contains(d));
        who.filter_map(|s| self.entry(&s.by())).min_by_key(|x| (v.gone.contains(&x.id), x.id))
    }

    /// Only what others need to follow (for a code: small).
    pub(crate) fn short(&self) -> Cards {
        Cards { steps: needed(self.view(), &self.steps, false, None), ..self.clone() }
    }

    /// Stands for all of it that concerns others: who has heard of the same is as far as this. It
    /// can't be guessed before it was signed.
    pub(crate) fn mark(&self) -> [u8; 32] {
        let v = self.view();
        let mut devices: Vec<DeviceId> = v.card.devices.iter().map(|d| d.id).collect();
        devices.sort();
        // (What those said who are off themselves may differ from device to device.)
        let off: Vec<&StepId> = v.off.iter().filter(|(_, (by, _))| !v.gone.contains(by)).map(|x| x.0).collect();
        hash("n0te friends list mark v1", &[&enc(&(self.person, devices, off, v.face))])
    }
}

// --- what is believed ---------------------------------------------------------------------------

/// What this device believes about someone, themselves included.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Trust {
    cards: Cards,
    out: Vec<Barred>,
    /// Who is off, and when that was first heard of here. 0: nobody can object to it (rule 7).
    since: BTreeMap<DeviceId, Millis>,
    /// Removals that don't count here: too late, or not the person.
    refused: BTreeSet<StepId>,
    /// Those of them that came too late, by somebody who was off: they count if that one belongs to
    /// the person after all.
    late: BTreeSet<StepId>,
    /// Whose steps were refused: said once each.
    told: Ids,
    /// Of the own list: this device. How it came onto it stays known, also when it is off.
    me: Option<DeviceId>,
}

/// What came of someone's cards.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Heard {
    Nothing,
    Changed,
    /// A removal that doesn't count, for the first time from this signer.
    Refused,
    /// From now on in doubt: the devices that aren't believed any more, or not yet.
    Doubt(Vec<Device>),
}

impl Trust {
    /// Someone's cards that count as they are: after comparing words, or for the first time.
    pub(crate) fn new(cards: Cards) -> Trust {
        let mut t = Trust { cards, out: vec![], since: BTreeMap::new(), refused: BTreeSet::new(), late: BTreeSet::new(), told: Ids::new(), me: None };
        let _ = t.sum(0);
        // What the person said was not them never counts from here on.
        let not_them = t.cards.steps.iter().filter(|s| t.view().off.contains_key(&s.id()) && !t.view().gone.contains(&s.by()));
        t.refused = not_them.flat_map(Step::against).filter(|id| !t.cards.has(id)).copied().collect();
        t
    }

    /// One that was stored or came from an own device.
    pub(crate) fn read(mut self) -> Result<Trust> {
        self.cards = Cards::meet(self.cards)?.looked(&self.out)?;
        self.remember();
        Ok(self)
    }

    /// Who was on the list once is still known as gone, also when no step speaks of them any more.
    fn remember(&mut self) {
        let Some(v) = &mut self.cards.now else { return };
        let gone: Ids = self.since.keys().chain(&v.card.gone).filter(|d| v.card.device(d).is_none() && !v.card.recovery.contains(&d.0)).copied().collect();
        v.card.gone = gone.into_iter().collect();
    }

    /// Works out what follows, and remembers since when who is off.
    fn sum(&mut self, now: Millis) -> Result<()> {
        let v = look(self.cards.person, &self.cards.steps, &self.out)?;
        self.cards.steps = needed(&v, &self.cards.steps, true, self.me);
        if v.off.len() > MANY {
            self.thin(&v)?;
        }
        if !whole(&self.cards.steps, &Net::new(&self.cards.steps)) {
            return Err(Error::Forged); // or it could never be opened again
        }
        let v = look(self.cards.person, &self.cards.steps, &self.out)?;
        self.since.retain(|d, _| v.card.device(d).is_none());
        let was = self.cards.now.as_ref().map(|v| &v.card.devices[..]).unwrap_or_default();
        // (Also who isn't known any more, because they were there only through somebody who is off.)
        for d in was.iter().map(|d| d.id).filter(|d| v.card.device(d).is_none()) {
            self.since.entry(d).or_insert(now);
        }
        for d in &v.gone {
            self.since.entry(*d).or_insert(0);
        }
        while self.since.len() > MAX_PAST {
            let Some(old) = self.since.iter().min_by_key(|(d, t)| (!v.gone.contains(d), **t)).map(|(d, _)| *d) else { break };
            self.since.remove(&old);
        }
        self.cards.now = Some(v);
        self.remember();
        Ok(())
    }

    /// So many removals that nobody means them: only as many stay as are needed to keep off who is
    /// off, and in doubt who is.
    fn thin(&mut self, v: &View) -> Result<()> {
        // What someone who is off said is needless if whoever took them off says all of it.
        let theirs = |id: &StepId| v.off.get(id).is_some_and(|(by, o)| v.off.values().any(|(x, s)| !v.gone.contains(x) && s.contains(by) && o.is_subset(s)));
        self.cards.steps.retain(|s| !theirs(&s.id()));
        let mut order: Vec<&StepId> = v.off.keys().collect();
        // Of those that are off first, and of them those by who made the most.
        let made = |by: &DeviceId| v.off.values().filter(|o| o.0 == *by).count();
        let net = Net::new(&self.cards.steps);
        order.sort_by_key(|id| {
            let by = &v.off[*id].0;
            (!v.gone.contains(by), std::cmp::Reverse((made(by), net.known.get(by).copied())), **id)
        });
        // Many at once, then fewer. Not for ever: somebody may have made so many to keep us busy.
        let (mut some, mut looks) = (order.len(), 0);
        while some > 0 && looks < LOOKS {
            for ids in order.chunks(some) {
                let ids: Vec<&&StepId> = ids.iter().filter(|id| self.cards.has(id)).collect();
                if ids.is_empty() || looks >= LOOKS || self.cards.steps.iter().filter(|s| s.is_off()).count() <= MANY {
                    continue;
                }
                looks += 1;
                let less: Vec<Step> = self.cards.steps.iter().filter(|s| !ids.iter().any(|i| ***i == s.id())).cloned().collect();
                let l = look(self.cards.person, &less, &self.out)?;
                if (&l.gone, l.odd, &l.card.recovery) == (&v.gone, v.odd, &v.card.recovery) {
                    self.cards.steps = less;
                }
            }
            some /= 2;
        }
        Ok(())
    }

    fn view(&self) -> &View {
        self.cards.view()
    }
    pub(crate) fn card(&self) -> &Card {
        self.cards.card()
    }
    pub(crate) fn cards(&self) -> &Cards {
        &self.cards
    }
    pub(crate) fn odd(&self) -> bool {
        self.view().odd
    }
    /// Whom this device doesn't believe for a reason that isn't in the cards.
    pub(crate) fn barred(&self) -> &[Barred] {
        &self.out
    }
    /// Whether some device could still object to having been taken off.
    pub(crate) fn may_object(&self, now: Millis) -> bool {
        self.since.values().any(|t| Self::in_time(*t, now))
    }
    fn in_time(t: Millis, now: Millis) -> bool {
        t > 0 && now.abs_diff(t) <= OBJECT_DAYS * DAY
    }
    /// The removals that count in `c`, who signed them, and whom each takes off as far as this
    /// device and `o` know together.
    fn off_with(&self, o: &Cards, c: &Cards) -> Vec<(StepId, DeviceId, Ids)> {
        let net = Net::new(&self.cards.steps.iter().chain(&o.steps).filter(|s| !s.is_off()).cloned().collect::<Vec<_>>());
        c.steps.iter().filter(|s| c.view().off.contains_key(&s.id())).filter_map(|s| net.removal(s, true).map(|r| (s.id(), s.by(), net.gone(&[r])))).collect()
    }
    /// Whether these cards hold nothing that isn't believed here.
    pub(crate) fn believes(&self, o: &Cards) -> bool {
        let gone = |d: &DeviceId| self.view().gone.contains(d) || self.card().gone.contains(d);
        let on = |d: &DeviceId| self.card().device(d).is_some() || self.card().recovery.contains(&d.0);
        let last = o.steps.iter().find(|s| s.id() == o.view().face);
        let list = o.card().devices.iter().all(|d| on(&d.id));
        !self.odd() && list && last.is_some_and(|s| on(&s.by()) || self.cards.has(&s.id())) && self.off_with(o, o).iter().all(|(id, _, off)| self.cards.has(id) || off.iter().all(gone))
    }
    /// Whether these cards take off someone who belongs to the person as far as is known here, by a
    /// removal that doesn't count here.
    pub(crate) fn against(&self, o: &Cards) -> Ids {
        let here = |d: &DeviceId| self.card().device(d).is_some();
        self.off_with(o, o).into_iter().filter(|(id, _, off)| !self.cards.has(id) && off.iter().any(here)).flat_map(|(_, by, off)| off.into_iter().chain([by])).collect()
    }

    /// The removals that don't count here.
    pub(crate) fn refused(&self) -> &BTreeSet<StepId> {
        &self.refused
    }
    /// The other way round: another own device refuses these removals. Whom that is about, if it
    /// goes on listing somebody who is off here.
    pub(crate) fn denied(&self, o: &Cards, refused: &BTreeSet<StepId>) -> Ids {
        let there = |d: &DeviceId| o.card().device(d).is_some();
        self.off_with(o, &self.cards).into_iter().filter(|(id, _, off)| refused.contains(id) && off.iter().any(there)).flat_map(|(_, by, off)| off.into_iter().chain([by])).collect()
    }

    /// Whether a device that is off here may ask the person about that: once, and only if no removal
    /// names it.
    fn unnamed(&self, d: &DeviceId) -> bool {
        !self.cards.steps.iter().any(|s| matches!(s.word(), Word::Off { off, .. } if off.contains(d)) && !self.view().gone.contains(&s.by()))
    }
    pub(crate) fn may_ask(&mut self, d: &DeviceId) -> bool {
        self.unnamed(d) && self.told.len() < MANY && self.told.insert(*d)
    }

    /// Takes in cards that came from anywhere.
    pub(crate) fn learn(&mut self, newer: &Cards, now: Millis) -> Result<Heard> {
        // All of it or nothing: with an error nobody hears that something changed.
        let mut t = self.clone();
        let heard = t.follow(newer, false, now)?;
        *self = t;
        Ok(heard)
    }

    fn follow(&mut self, newer: &Cards, all: bool, now: Millis) -> Result<Heard> {
        if newer.person != self.cards.person || newer.root() != self.cards.root() {
            return Err(Error::Forged);
        }
        // (The first step is the same one, or it is not this person's list.)
        let new: Vec<&Step> = newer.steps.iter().filter(|s| s.root.is_empty() && !self.cards.has(&s.id()) && (!self.refused.contains(&s.id()) || self.late.contains(&s.id()))).collect();
        let before = self.cards.clone();
        let mut refused = false;
        // Who is on the list and who is off before the new removals, but with everybody new.
        // (If those are too many: only who has a say in a removal.)
        let mut adds: Vec<Step> = new.iter().filter(|s| !s.is_off()).map(|s| (*s).clone()).collect();
        if self.cards.steps.len() + adds.len() > FULL {
            let mut who: Ids = new.iter().filter(|s| s.is_off()).map(|s| s.by()).collect();
            while let Some(d) = adds.iter().find(|s| s.adds().is_some_and(|d| who.contains(&d)) && !who.contains(&s.by())).map(Step::by) {
                who.insert(d);
            }
            adds.retain(|s| s.adds().is_some_and(|d| who.contains(&d)));
        }
        self.cards.steps.extend(adds);
        let was = look(self.cards.person, &self.cards.steps, &self.out)?;
        let net = Net::new(&self.cards.steps);
        // Who may still object: who was on the list here, and who came by one of those.
        let mut in_time = Ids::new();
        let mut next: Vec<DeviceId> = self.since.iter().filter(|(_, t)| Self::in_time(**t, now)).map(|x| *x.0).collect();
        while let Some(d) = next.pop() {
            if was.gone.contains(&d) && in_time.insert(d) {
                next.extend(net.brought.get(&d).into_iter().flatten());
            }
        }
        for s in new.iter().filter(|s| s.is_off()) {
            if self.late.contains(&s.id()) {
                if was.gone.contains(&s.by()) && !all {
                    continue;
                }
                self.late.remove(&s.id());
                self.refused.remove(&s.id());
            }
            // Taken back already by who made it, who is on the list.
            if !all && !was.gone.contains(&s.by()) && before.steps.iter().any(|o| o.by == s.by && o.against().contains(&s.id())) {
                if self.refused.len() < MAX_PAST {
                    self.refused.insert(s.id());
                }
                continue;
            }
            if was.gone.contains(&s.by()) && !all {
                let known = |d: &DeviceId| was.gone.contains(d) || was.card.gone.contains(d);
                if !in_time.contains(&s.by()) {
                    if net.removed(s).iter().all(known) && s.offs().iter().all(known) && net.removal(s, true).is_some_and(|r| net.gone(&[r]).iter().all(known)) {
                        continue; // it says nothing new
                    }
                    if self.refused.len() < MAX_PAST {
                        self.refused.insert(s.id());
                        self.late.insert(s.id());
                    }
                    refused |= self.told.len() < MANY && self.told.insert(s.by());
                    continue;
                }
            }
            self.cards.steps.push((*s).clone());
        }
        self.sum(now.max(1))?;
        if self.cards.steps.len() > 2 * FULL {
            return Err(Error::TooMany); // without the removal of whoever makes it so many
        }
        let (old, v) = (before.view(), self.view());
        if v.odd && (!old.odd || old.card.devices != v.card.devices) {
            let on = |d: &&Device| v.card.device(&d.id).is_none();
            let mut who: Vec<Device> = old.card.devices.iter().filter(on).cloned().collect();
            who.extend(newer.steps.iter().filter_map(|s| if let Word::Device(e) = s.word() { Some(&e.device) } else { None }).filter(on).cloned());
            who.sort_by_key(|d| d.id);
            who.dedup_by_key(|d| d.id);
            who.truncate(2 * MAX_DEVICES);
            return Ok(Heard::Doubt(who));
        }
        // (What changes nothing for anybody is only remembered.)
        let same = old.card == v.card && old.odd == v.odd && old.clash == v.clash && before.mark() == self.cards.mark();
        Ok(match (same, refused) {
            (false, _) => Heard::Changed,
            (_, true) => Heard::Refused,
            _ => Heard::Nothing,
        })
    }

    /// Doesn't believe these, whatever the cards say.
    pub(crate) fn distrust(&mut self, who: &[Barred]) {
        let new: Vec<Barred> = who.iter().filter(|b| !self.out.contains(b) && b.off.len().max(b.stay.len()) <= MAX_OFF).cloned().collect();
        self.out.extend(new);
        let n = self.out.len();
        self.out.drain(..n.saturating_sub(MAX_DEVICES));
        let _ = self.sum(0);
    }

    /// After words were compared with `device`: what was known before counts only where it doesn't
    /// contradict, and whoever took that device off wasn't the person (but for the devices that the
    /// person says are theirs).
    pub(crate) fn settled(self, before: &Trust, device: &DeviceId) -> Trust {
        let mut t = self.clone();
        if t.follow(&before.cards, false, 0).is_ok() && !t.odd() && t.card().device(device).is_some() && t.against(&before.cards).is_empty() {
            return t;
        }
        let mut t = self;
        let off: Ids = before.view().off.values().filter(|(by, off)| off.contains(device) && t.card().device(by).is_none()).map(|(by, _)| *by).collect();
        if !off.is_empty() {
            let stay = t.card().devices.iter().map(|d| d.id).filter(|d| !off.contains(d)).collect();
            t.distrust(&[Barred { off, stay }]);
        }
        t
    }

    /// Takes in what another own device believes of them. Both compared the same words.
    pub(crate) fn join(&mut self, o: &Trust, now: Millis) -> Result<()> {
        let mut t = self.clone();
        // What one of us let count counts.
        t.refused.extend(&o.refused);
        t.refused.retain(|r| !self.cards.has(r) && !o.cards.has(r));
        t.late.extend(&o.late);
        t.late.retain(|r| t.refused.contains(r) && (o.late.contains(r) || !o.refused.contains(r)) && (self.late.contains(r) || !self.refused.contains(r)));
        t.distrust(&o.out);
        for (d, at) in &o.since {
            let x = t.since.entry(*d).or_insert(*at);
            *x = (*x).min(*at);
        }
        t.follow(&o.cards, true, now)?;
        t.told.extend(&o.told);
        *self = t;
        Ok(())
    }
}

/// This device's own two secret keys.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DeviceKeys {
    pub sign: Secret,
    pub seal: Secret,
}

impl DeviceKeys {
    pub(crate) fn new(rng: &mut dyn Random) -> DeviceKeys {
        DeviceKeys { sign: Secret::new(rng), seal: Secret::new(rng) }
    }
    pub(crate) fn id(&self) -> DeviceId {
        DeviceId(sign_public(&self.sign))
    }
    pub(crate) fn entry(&self, endpoint: Endpoint, name: &str, now: Millis) -> Entry {
        let device = Device { id: self.id(), seal: seal_public(&self.seal), endpoint, name: clean_name(name, MAX_NAME), added: now };
        Entry { sig: sign(&self.sign, ENTRY, &enc(&device)), device }
    }
}

/// The own person: the secret key, and what this device knows of the own devices.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Me {
    pub secret: Secret,
    pub list: Trust,
}

/// What came of another own device's cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Merged {
    pub changed: bool,
    /// This device was on the list and isn't any more.
    pub out: bool,
}

impl Me {
    pub(crate) fn create(name: &str, colour: u32, device: Entry, keys: &DeviceKeys, rng: &mut dyn Random) -> Me {
        let secret = Secret::new(rng);
        let person = PersonId(sign_public(&secret));
        let face = Word::Face { name: clean_name(name, MAX_NAME), colour, counter: 1, hints: vec![], seen: vec![] };
        let steps = vec![Step::make(&person, Word::Device(device), &keys.sign, Some(&secret)), Step::make(&person, face, &keys.sign, None)];
        let cards = Cards { person, steps, needs: CARDS, now: None }.looked(&[]).expect("complete");
        Me { secret, list: Trust::new(cards) }
    }
    pub(crate) fn from(secret: Secret, cards: Cards) -> Me {
        Me { secret, list: Trust::new(cards) }
    }

    pub(crate) fn card(&self) -> &Card {
        self.list.card()
    }
    pub(crate) fn cards(&self) -> &Cards {
        self.list.cards()
    }

    /// The own secret, for everything between the own devices.
    pub(crate) fn own_secret(&self) -> Secret {
        self.secret.derive("n0te friends own devices v1", &[])
    }

    /// Takes the cards of another own device.
    pub(crate) fn merge(&mut self, theirs: &Cards, me: &DeviceId, now: Millis) -> Result<Merged> {
        let on = self.card().device(me).is_some();
        self.list.me = Some(*me);
        let heard = self.list.learn(theirs, now)?;
        Ok(Merged { changed: matches!(heard, Heard::Changed | Heard::Doubt(_)), out: on && self.card().device(me).is_none() })
    }

    /// Signs steps. `by`: a device on the list, or a vault key.
    pub(crate) fn sign(&mut self, by: &Secret, words: Vec<Word>) -> Result<()> {
        let id = sign_public(by);
        let off = |l: &Trust| l.view().gone.contains(&DeviceId(id));
        if off(&self.list) || !Net::new(&self.cards().steps).known.contains_key(&DeviceId(id)) {
            return Err(Error::NotAllowed);
        }
        let mut list = self.list.clone();
        list.cards.steps.extend(words.into_iter().map(|w| Step::make(&self.cards().person, w, by, None)));
        // (By the person's own hand: nobody objects to that here.)
        list.sum(0)?;
        if off(&list) {
            return Err(Error::NotAllowed);
        }
        self.list = list;
        Ok(())
    }

    /// Name, colour and hints. Nothing if they are the same.
    pub(crate) fn face(&mut self, by: &Secret, f: impl FnOnce(&mut Card)) -> Result<()> {
        let mut c = self.card().clone();
        f(&mut c);
        if c.counter >= MAX_COUNTER || c.hints.len() > MAX_HINTS {
            return Err(Error::TooMany);
        }
        let name = clean_name(&c.name, MAX_NAME);
        self.sign(by, vec![Word::Face { name, colour: c.colour, counter: c.counter + 1, hints: c.hints, seen: self.seen() }])
    }

    pub(crate) fn add(&mut self, by: &Secret, device: Entry) -> Result<()> {
        device.check()?;
        if self.card().gone.contains(&device.device.id) {
            return Err(Error::NotAllowed); // off for good
        }
        if self.card().devices.len() >= MAX_DEVICES || self.cards().steps.len() >= FULL {
            return Err(Error::TooMany);
        }
        self.sign(by, vec![Word::Device(device)])
    }

    /// Puts a vault key on the list.
    pub(crate) fn add_key(&mut self, by: &Secret, key: [u8; 32]) -> Result<()> {
        if self.card().recovery.len() >= MAX_KEYS {
            return Err(Error::TooMany);
        }
        self.sign(by, vec![Word::Key { key, seen: self.seen() }])
    }
    /// The removals known here.
    fn seen(&self) -> Vec<StepId> {
        self.list.view().off.keys().copied().take(MAX_OFF).collect()
    }

    /// Devices that go with `d` unless the person says that they have them: those that came onto
    /// the list through it, or that are still on it only by its word; and those that are off only
    /// because it said so.
    pub(crate) fn brought(&self, d: &DeviceId, me: &DeviceId) -> Vec<Device> {
        let (net, v) = (Net::new(&self.cards().steps), self.list.view());
        let off: Ids = v.gone.iter().copied().chain([*d]).collect();
        // Sure is whom this device put on the list or named as staying, and so on from there; and
        // the first one with those it brought.
        let root = self.cards().root();
        let mut sure = Ids::new();
        let mut next = vec![*me, root];
        while let Some(x) = next.pop() {
            // (Whoever has the device can have read the vault: its key makes nobody sure.)
            if !off.contains(&x) && sure.insert(x) {
                next.extend(net.devices.iter().filter(|e| e.0 == x).map(|e| e.1));
                let kept = self.cards().steps.iter().filter(|s| s.by() == x && v.off.contains_key(&s.id()));
                next.extend(kept.filter_map(|s| net.removal(s, false)).flat_map(|r| r.stay));
            }
        }
        let mut ask: Vec<Device> = v.card.devices.iter().filter(|x| x.id != *d && !sure.contains(&x.id)).cloned().collect();
        // And whom only it took off, or one that goes with it, or somebody with a vault key, or who is
        // off already: that may not have been the person.
        let stays = |x: &DeviceId| x != d && v.card.device(x).is_some() && ask.iter().all(|a| a.id != *x);
        let others: Vec<Removal> = self.cards().steps.iter().filter(|s| v.off.contains_key(&s.id()) && stays(&s.by())).filter_map(|s| net.removal(s, true)).collect();
        let off = net.gone(&others);
        let mut more: Vec<DeviceId> = net.put().into_iter().filter(|x| x != d && v.gone.contains(x) && !off.contains(x)).collect();
        // Those that didn't come by `d` first: of its own ones it may have put very many on the list
        // and taken them off again. (Only so many fit.)
        let without: Vec<Removal> = others.into_iter().chain([Removal { off: Ids::from([*d]), stay: Ids::new(), ends: None }]).collect();
        let by_it = net.gone(&without);
        let mut more: Vec<(bool, Device)> = more.drain(..).filter_map(|x| Some((by_it.contains(&x), self.cards().entry(&x)?))).collect();
        more.sort_by_key(|(by, x)| (*by, net.known[&x.id], x.added, x.id));
        ask.extend(more.into_iter().map(|x| x.1).take(MAX_DEVICES));
        ask
    }

    /// Takes `off` off the list; `keep`: devices that would go with it but don't. `keys`: vault
    /// keys that stay.
    pub(crate) fn take_off(&mut self, by: &Secret, off: &DeviceId, keep: &[DeviceId], keys: &[[u8; 32]]) -> Result<()> {
        let me = DeviceId(sign_public(by));
        let ask: Ids = self.brought(off, &me).iter().map(|d| d.id).collect();
        // One that `off` had taken off is theirs all the same: that removal was not the person.
        if keep.iter().any(|d| ask.contains(d) && self.card().device(d).is_none()) {
            let mine: Vec<DeviceId> = self.card().devices.iter().map(|d| d.id).filter(|d| d != off && !ask.contains(d)).chain(ask.iter().filter(|d| keep.contains(d)).copied()).collect();
            return self.settle(by, &mine, &[]);
        }
        let stay: Ids = self.card().devices.iter().map(|d| d.id).filter(|d| d != off && (!ask.contains(d) || keep.contains(d))).chain(keys.iter().map(|k| DeviceId(*k))).collect();
        self.only(by, Some(*off), stay, vec![])
    }

    /// From now on only these.
    fn only(&mut self, by: &Secret, first: Option<DeviceId>, mut stay: Ids, against: Vec<StepId>) -> Result<()> {
        let me = DeviceId(sign_public(by));
        stay.insert(me);
        let net = Net::new(&self.cards().steps);
        // Everybody else who is known, the ones that matter most in front (those who brought who
        // stays): if there are more than fit, the rest goes with whoever brought them.
        // (Vault keys end anyway. One that somebody calls a device too is named.)
        let devices: Ids = net.devices.iter().map(|e| e.1).chain([self.cards().root()]).collect();
        let mut off: Vec<DeviceId> = net.known.keys().filter(|d| !stay.contains(d) && devices.contains(d)).copied().collect();
        let (mut above, mut next) = (Ids::new(), stay.iter().copied().collect::<Vec<_>>());
        while let Some(d) = next.pop() {
            next.extend(net.brought.iter().filter(|(b, c)| c.contains(&d) && !above.contains(*b)).map(|x| *x.0).collect::<Vec<_>>());
            above.insert(d);
        }
        off.sort_by_key(|d| (first != Some(*d), !above.contains(d), net.known[d], *d));
        off.truncate(MAX_OFF);
        let off = Step::make(&self.cards().person, Word::Off { off, stay: stay.iter().filter(|d| **d != me).copied().collect(), against }, by, None);
        // Name and colour begin anew with it: as whoever said them last said them, or if that one is
        // off now, as one of those that stay did, else as they are.
        let v = self.list.view();
        let faces = || self.cards().steps.iter().filter(|s| matches!(s.word(), Word::Face { .. }));
        let last = faces().find(|s| s.id() == v.face).filter(|s| stay.contains(&s.by()));
        let last = last.or_else(|| faces().filter(|s| stay.contains(&s.by())).max_by_key(|s| face_rank(s, &v.off, &v.gone))).or_else(|| faces().find(|s| s.id() == v.face)).expect("there is one");
        let mut face = last.word().clone();
        if let Word::Face { counter, seen, .. } = &mut face {
            *counter = 1;
            *seen = self.seen().into_iter().take(MAX_OFF - 1).chain([off.id()]).collect();
        }
        let words = vec![off.word().clone(), face];
        self.sign(by, words)
    }

    /// Back from the vault: only the new device, on the word of the vault's key.
    pub(crate) fn restore(&mut self, key: &Secret, device: Entry) -> Result<()> {
        let id = device.device.id;
        self.sign(key, vec![Word::Device(device)])?;
        self.only(key, None, Ids::from([id]), vec![])
    }

    /// The person says which devices are theirs. Whatever takes one of them off was not them and
    /// doesn't count here; everybody else is off. `said`: what other own devices say, with devices
    /// that this one may not know.
    pub(crate) fn settle(&mut self, by: &Secret, mine: &[DeviceId], said: &[Cards]) -> Result<()> {
        let mut m = self.clone();
        for s in said.iter().filter(|c| c.root() == self.cards().root()).flat_map(|c| &c.steps).filter(|s| !s.is_off() && s.root.is_empty()) {
            if !m.cards().has(&s.id()) {
                m.list.cards.steps.push(s.clone());
            }
        }
        let mut stay: Ids = mine.iter().copied().collect();
        stay.insert(DeviceId(sign_public(by)));
        if stay.len() > MAX_DEVICES {
            return Err(Error::TooMany);
        }
        let net = Net::new(&m.cards().steps);
        // Every removal that takes one of them off, or that breaks the shortest chain to one.
        let (from, mut chain) = (net.trace(&[]).0, BTreeSet::new());
        for d in &stay {
            let mut d = *d;
            while let Some(x) = from.get(&d).filter(|x| **x != d) {
                chain.insert((*x, d));
                d = *x;
            }
        }
        let against = |r: &Removal| stay.iter().any(|d| r.takes(d)) || chain.iter().any(|(x, d)| r.takes(x) && !r.names(d));
        let mut wrong: Vec<&Step> = m.cards().steps.iter().filter(|s| net.removal(s, false).is_some_and(|r| against(&r)) || !net.removed(s).is_disjoint(&stay)).collect();
        // (If not all can be named: those by devices that are theirs. Nobody counts the others.)
        wrong.sort_by_key(|s| !stay.contains(&s.by()));
        let mut wrong: Vec<StepId> = wrong.into_iter().map(Step::id).collect();
        m.list.cards.steps.retain(|s| !wrong.contains(&s.id()));
        // If one of them is off all the same (by several together, or because a vault key ends that
        // brought it), more goes, until none is: this answer must never fail because of what
        // somebody signed. First what each alone does with vault keys, then all by devices that are
        // not theirs, then all. (Everybody else is named again below.)
        for more in 0..3 {
            let net = Net::new(&m.cards().steps);
            let gone = look(m.cards().person, &m.cards().steps, &[])?.gone;
            if stay.is_disjoint(&gone) {
                break;
            }
            let bad = |s: &&Step| s.is_off() && match more {
                0 => net.removal(s, true).is_some_and(|r| !net.gone(&[r]).is_disjoint(&stay)),
                1 => !stay.contains(&s.by()),
                _ => true,
            };
            let ids: Vec<StepId> = m.cards().steps.iter().filter(bad).map(Step::id).collect();
            m.list.cards.steps.retain(|s| !ids.contains(&s.id()));
            wrong.extend(ids);
        }
        m.list.refused.extend(&wrong);
        m.list.late.retain(|r| !wrong.contains(r));
        m.list.out.clear();
        m.list.since.clear();
        // (Not `sum`: whoever isn't one of these has to be known until they are off.)
        m.list.cards = m.list.cards.clone().looked(&[])?;
        m.only(by, None, stay, wrong.into_iter().take(MANY).collect())?;
        *self = m;
        Ok(())
    }

    /// Everybody a contradiction is about: who signed the removals in question, and whom they take
    /// off. Empty while there is none.
    pub(crate) fn clash(&self) -> Vec<DeviceId> {
        self.list.view().clash.iter().copied().collect()
    }
}

/// A stable id for the conversation of two people, the same on both sides.
pub(crate) fn pair(a: &PersonId, b: &PersonId) -> [u8; 32] {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    hash("n0te friends pair v1", &[&x.0, &y.0])
}

#[cfg(test)]
impl Trust {
    /// All of it in short, for looking at.
    pub(crate) fn tell(&self) -> String {
        let n = |b: &[u8]| hex(b)[..4].to_string();
        let ns = |v: &[DeviceId]| v.iter().map(|d| n(&d.0)).collect::<Vec<_>>().join(",");
        let ids = |v: &[StepId]| v.iter().map(|d| n(d)).collect::<Vec<_>>().join(",");
        let steps = self.cards.steps.iter().map(|s| {
            let word = match s.word() {
                Word::Device(e) => format!("device {}{}", n(&e.device.id.0), if s.root.is_empty() { "" } else { " first" }),
                Word::Key { key, seen } => format!("key {} seen {}", n(key), ids(seen)),
                Word::Off { off, stay, against } => format!("off {} stay {} against {}", ns(off), ns(stay), ids(against)),
                Word::Face { name, counter, seen, .. } => format!("face {name:?} {counter} seen {}", ids(seen)),
            };
            format!("\n      {} by {}: {word}", n(&s.id()), n(&s.by))
        });
        let since = self.since.iter().map(|(d, t)| format!("{}@{t}", n(&d.0))).collect::<Vec<_>>().join(",");
        let some = |v: &BTreeSet<StepId>| ids(&v.iter().copied().collect::<Vec<_>>());
        format!("on {} odd {} since {since} refused {} late {} told {}{}", ns(&self.card().devices.iter().map(|d| d.id).collect::<Vec<_>>()), self.odd(), some(&self.refused), some(&self.late), ns(&self.told.iter().copied().collect::<Vec<_>>()), steps.collect::<String>())
    }
}

#[cfg(test)]
impl Entry {
    /// Somebody else's device, called one's own.
    pub(crate) fn claimed(device: Device) -> Entry {
        Entry { device, sig: vec![0; 64] }
    }
}

#[cfg(test)]
impl Me {
    /// What a changed client does: signs anything, whoever is off.
    pub(crate) fn forge(&mut self, by: &Secret, word: Word) {
        let (person, before) = (self.cards().person, self.list.cards.clone());
        self.list.cards.steps.push(Step::make(&person, word, by, None));
        match self.list.cards.clone().looked(&[]) {
            Ok(c) => self.list.cards = c,
            Err(_) => self.list.cards = before,
        }
    }
    /// K brings K2, K2 says that K knew of the removals, K brings a device.
    pub(crate) fn come_back(&mut self, k: &Secret, told: &Cards, e: &Entry, rng: &mut dyn Random) {
        let p = self.cards().person;
        let mut steps = self.cards().steps.clone();
        steps.retain(|s| !s.is_off());
        steps.extend(told.steps.iter().filter(|s| !self.cards().has(&s.id())).cloned());
        let r: Vec<StepId> = steps.iter().filter(|s| s.is_off()).map(Step::id).collect();
        let k2 = Secret::new(rng);
        steps.push(Step::make(&p, Word::Key { key: sign_public(&k2), seen: r.clone() }, k, None));
        steps.push(Step::make(&p, Word::Key { key: sign_public(k), seen: r }, &k2, None));
        if !steps.iter().any(|s| s.adds() == Some(e.device.id)) {
            steps.push(Step::make(&p, Word::Device(e.clone()), k, None));
        }
        self.list = Trust::new(Cards::meet(dec(&enc(&Cards { person: p, steps, needs: CARDS, now: None })).unwrap()).unwrap());
    }
    /// the first device with a second entry in place of the first.
    pub(crate) fn second_root(&mut self, by: &Secret, e: &Entry) {
        let p = self.cards().person;
        let mut steps = self.cards().steps.clone();
        steps.retain(|s| s.root.is_empty());
        steps.push(Step::make(&p, Word::Device(e.clone()), by, Some(&self.secret)));
        self.list = Trust::new(Cards { person: p, steps, needs: CARDS, now: None }.looked(&[]).unwrap());
    }
    /// As a later n0te would write it that says something new.
    pub(crate) fn make_newer(&mut self) {
        self.list.cards.needs = CARDS + 1;
    }
    /// Both the right first step and this one: never read again.
    pub(crate) fn two_roots(&mut self, by: &Secret, e: &Entry) {
        let step = Step::make(&self.cards().person, Word::Device(e.clone()), by, Some(&self.secret));
        self.list.cards.steps.push(step);
    }
    pub(crate) fn known(&self) -> Vec<DeviceId> {
        Net::new(&self.cards().steps).known.into_keys().collect()
    }
}

#[cfg(test)]
mod tests {
    mod third;
    use super::*;
    use crate::testing::SeededRandom;

    const T: Millis = 100 * DAY;

    struct Dev {
        me: Me,
        keys: DeviceKeys,
    }
    impl Dev {
        fn id(&self) -> DeviceId {
            self.keys.id()
        }
        fn first(rng: &mut SeededRandom) -> Dev {
            let keys = DeviceKeys::new(rng);
            Dev { me: Me::create("Lea", 1, keys.entry([1; 32], "Tablet", 5), &keys, rng), keys }
        }
        /// Puts a new device on the list; it knows what this one knows.
        fn add(&mut self, n: u8, rng: &mut SeededRandom) -> Dev {
            let keys = DeviceKeys::new(rng);
            self.me.add(&self.keys.sign, keys.entry([n; 32], "Gerät", 6)).unwrap();
            Dev { me: Me::from(self.me.secret.clone(), self.cards()), keys }
        }
        fn off(&mut self, d: &Dev, keep: &[DeviceId]) {
            self.me.take_off(&self.keys.sign, &d.id(), keep, &[]).unwrap();
        }
        fn name(&mut self, n: &str) {
            self.me.face(&self.keys.sign, |c| c.name = n.into()).unwrap();
        }
        fn cards(&self) -> Cards {
            Cards::meet(dec(&enc(self.me.cards())).unwrap()).unwrap()
        }
        fn hear(&mut self, o: &Cards, now: Millis) -> Merged {
            let id = self.id();
            self.me.merge(o, &id, now).unwrap()
        }
        fn ids(&self) -> Vec<DeviceId> {
            ids(self.me.card())
        }
    }
    fn trust(d: &Dev) -> Trust {
        Trust::new(d.cards())
    }
    fn ids(c: &Card) -> Vec<DeviceId> {
        let mut v: Vec<DeviceId> = c.devices.iter().map(|d| d.id).collect();
        v.sort();
        v
    }
    fn set(d: &[&Dev]) -> Vec<DeviceId> {
        let mut v: Vec<DeviceId> = d.iter().map(|d| d.id()).collect();
        v.sort();
        v
    }

    #[test]
    fn friends_follow_whatever_they_missed_and_never_back() {
        let mut rng = SeededRandom::new(1);
        let mut tablet = Dev::first(&mut rng);
        let first = trust(&tablet);
        let mut laptop = tablet.add(2, &mut rng);
        let second = laptop.cards();
        laptop.off(&tablet, &[]);
        for i in 0..40 {
            laptop.name(&format!("Lea {i}"));
        }
        let mut friend = first.clone();
        assert_eq!(friend.learn(&laptop.cards(), T).unwrap(), Heard::Changed);
        assert_eq!((ids(friend.card()), friend.card().name.as_str()), (set(&[&laptop]), "Lea 39"));
        assert_eq!(friend.learn(&second, T).unwrap(), Heard::Nothing, "older ones change nothing");
        assert_eq!(friend.learn(&laptop.cards(), T).unwrap(), Heard::Nothing);
        assert!(friend.believes(&laptop.cards()) && !friend.believes(&tablet.cards()));
        // What is told stays small, and what a code holds even more so.
        assert!(laptop.cards().steps.len() <= 5 && laptop.cards().short().steps.len() <= 5);
        assert_eq!(Trust::new(Cards::meet(laptop.cards().short()).unwrap()).card().devices, friend.card().devices);
        assert_eq!(laptop.cards().short().mark(), laptop.cards().mark());
    }

    /// Rule 3, M1 and M2: over any number of steps, whoever knows of it.
    #[test]
    fn whoever_goes_takes_along_everybody_they_brought() {
        let mut rng = SeededRandom::new(2);
        let mut tablet = Dev::first(&mut rng);
        let mut phone = tablet.add(2, &mut rng);
        let laptop = tablet.add(3, &mut rng);
        let mut friend = trust(&tablet);
        let mut n = phone.add(8, &mut rng);
        let m = n.add(9, &mut rng);
        for _ in 0..50 {
            n.name("Lea!");
        }
        friend.learn(&n.cards(), T).unwrap();
        assert_eq!(friend.card().devices.len(), 5);
        // The tablet knows of neither.
        tablet.off(&phone, &[]);
        for own in [&mut tablet, &mut { Dev { me: laptop.me.clone(), keys: laptop.keys.clone() } }] {
            own.hear(&m.cards(), T);
        }
        assert_eq!(tablet.ids(), set(&[&tablet, &laptop]));
        assert_eq!(friend.learn(&tablet.cards(), T).unwrap(), Heard::Changed);
        assert_eq!(ids(friend.card()), set(&[&tablet, &laptop]));
        assert_eq!(friend.card().name, "Lea", "nor does the name it gave last");
        for c in [phone.cards(), n.cards(), m.cards()] {
            assert_eq!(friend.learn(&c, T).unwrap(), Heard::Nothing);
        }
        assert!(!friend.believes(&n.cards()) && !friend.believes(&m.cards()));
        // Nor can it drag anybody along who came later, by pretending to have brought them.
        let pc = tablet.add(5, &mut rng);
        phone.me.forge(&phone.keys.sign, Word::Device(pc.keys.entry([5; 32], "Gerät", 6)));
        for c in [tablet.cards(), phone.cards(), tablet.cards()] {
            friend.learn(&c, T).unwrap();
            tablet.hear(&c, T);
        }
        assert_eq!((ids(friend.card()), tablet.ids()), (set(&[&tablet, &laptop, &pc]), set(&[&tablet, &laptop, &pc])));
        // In the other order it is the same.
        let mut late = trust(&tablet);
        late.learn(&m.cards(), T).unwrap();
        assert_eq!(late.card().devices, friend.card().devices);
    }

    #[test]
    fn the_person_is_asked_who_else_goes() {
        let mut rng = SeededRandom::new(3);
        let mut phone = Dev::first(&mut rng);
        let mut tablet = phone.add(2, &mut rng);
        let laptop = phone.add(3, &mut rng);
        let strange = phone.add(4, &mut rng);
        tablet.hear(&phone.cards(), T);
        let ask = |d: &Dev, o: &Dev| { let mut v: Vec<DeviceId> = d.me.brought(&o.id(), &d.id()).iter().map(|d| d.id).collect(); v.sort(); v };
        assert_eq!(ask(&tablet, &phone), set(&[&laptop, &strange]), "the first device was lost: all the others came by it");
        assert!(ask(&tablet, &laptop).is_empty());
        let mut strict = Dev { me: tablet.me.clone(), keys: tablet.keys.clone() };
        strict.off(&phone, &[]);
        assert_eq!(strict.ids(), set(&[&tablet]));
        tablet.off(&phone, &[laptop.id()]);
        assert_eq!(tablet.ids(), set(&[&tablet, &laptop]));
        // From then on the laptop is there by the tablet's word, and asks go by that.
        let pc = tablet.add(5, &mut rng);
        assert!(ask(&tablet, &laptop).is_empty());
        let mut laptop = laptop;
        laptop.hear(&tablet.cards(), T);
        // (The phone too: only the tablet says that it is off.)
        assert_eq!(ask(&laptop, &tablet), set(&[&pc, &phone]));
        laptop.off(&tablet, &[pc.id()]);
        assert_eq!(laptop.ids(), set(&[&laptop, &pc]));
        // And off is for good.
        assert!(laptop.me.add(&laptop.keys.sign, tablet.keys.entry([2; 32], "Tablet", 7)).is_err());
    }

    /// Rule 4, M3.
    #[test]
    fn a_removal_ends_every_vault_key_from_before() {
        let mut rng = SeededRandom::new(4);
        let mut tablet = Dev::first(&mut rng);
        let mut phone = tablet.add(2, &mut rng);
        let mut friend = trust(&tablet);
        let (theirs, ours) = (Secret::new(&mut rng), Secret::new(&mut rng));
        phone.me.add_key(&phone.keys.sign, sign_public(&theirs)).unwrap();
        // One that nobody but the finder ever heard of; and the tablet's own.
        tablet.me.add_key(&tablet.keys.sign, sign_public(&ours)).unwrap();
        tablet.off(&phone, &[]);
        tablet.hear(&phone.cards(), T);
        assert!(tablet.me.card().recovery.is_empty());
        friend.learn(&tablet.cards(), T).unwrap();
        let later = T + 60 * DAY;
        for key in [&theirs, &ours] {
            let mut x = Dev { me: phone.me.clone(), keys: DeviceKeys::new(&mut rng) };
            x.me.list.learn(&tablet.cards(), 0).unwrap();
            let e = x.keys.entry([9; 32], "Neu", 7);
            assert!(x.me.restore(key, e.clone()).is_err());
            x.me = phone.me.clone();
            x.me.forge(key, Word::Device(e));
            x.me.forge(key, Word::Off { off: vec![tablet.id()], stay: vec![x.id()], against: vec![] });
            if key == &theirs {
                assert_eq!(friend.learn(&x.cards(), later).unwrap(), Heard::Refused);
                assert_eq!(tablet.me.list.learn(&x.cards(), later).unwrap(), Heard::Refused);
            }
            assert_eq!((ids(friend.card()), tablet.ids()), (set(&[&tablet]), set(&[&tablet])));
        }
        // A key made after it counts, and brings the person back.
        let new = Secret::new(&mut rng);
        tablet.me.add_key(&tablet.keys.sign, sign_public(&new)).unwrap();
        let keys = DeviceKeys::new(&mut rng);
        let mut back = Dev { me: Me::from(tablet.me.secret.clone(), tablet.cards()), keys };
        let e = back.keys.entry([7; 32], "Neu", 9);
        back.me.restore(&new, e).unwrap();
        friend.learn(&back.cards(), later).unwrap();
        assert_eq!((ids(friend.card()), friend.odd()), (set(&[&back]), false));
    }

    #[test]
    fn two_that_take_each_other_off_are_both_off_until_someone_says() {
        let mut rng = SeededRandom::new(6);
        let mut tablet = Dev::first(&mut rng);
        let mut phone = tablet.add(2, &mut rng);
        let laptop = tablet.add(3, &mut rng);
        phone.hear(&tablet.cards(), T);
        let friend = trust(&tablet);
        tablet.off(&phone, &[]);
        phone.off(&tablet, &[laptop.id()]);
        let extra = phone.add(9, &mut rng);
        for (one, two) in [(&tablet, &phone), (&phone, &tablet)] {
            let mut f = friend.clone();
            assert_eq!(f.learn(&one.cards(), T).unwrap(), Heard::Changed);
            let mut late = f.clone();
            let Heard::Doubt(who) = f.learn(&two.cards(), T + 13 * DAY).unwrap() else { panic!() };
            assert!([&tablet, &phone].iter().any(|d| who.iter().any(|x| x.id == d.id())));
            for c in [one.cards(), two.cards()] {
                assert_eq!(f.learn(&c, T + 13 * DAY).unwrap(), Heard::Nothing);
                assert_eq!((ids(f.card()), f.odd()), (set(&[&laptop]), true));
                assert!(!f.believes(&c));
            }
            assert!(f.card().device(&extra.id()).is_none());
            // Too late to object: it stays as it is, but that is said, once.
            assert_eq!(late.learn(&two.cards(), T + 15 * DAY).unwrap(), Heard::Refused);
            assert_eq!(late.learn(&two.cards(), T + 15 * DAY).unwrap(), Heard::Nothing);
            assert!(!late.odd());
            // The laptop hears both, knows that they don't agree, and the person says it there.
            let mut own = Dev { me: Me::from(laptop.me.secret.clone(), laptop.cards()), keys: laptop.keys.clone() };
            own.hear(&one.cards(), T);
            assert!(own.me.clash().is_empty() && !own.hear(&two.cards(), T).out);
            assert!([&tablet, &phone].iter().all(|d| own.me.clash().contains(&d.id())));
            assert_eq!(own.ids(), set(&[&laptop]));
            let mut alone = Dev { me: own.me.clone(), keys: own.keys.clone() };
            alone.me.settle(&alone.keys.sign, &[], &[]).unwrap();
            assert!(alone.me.clash().is_empty() && alone.ids() == set(&[&laptop]));
            // Off by all of them, by one that all leave on the list: nobody is left to doubt.
            let mut g = f.clone();
            assert_eq!(g.learn(&alone.cards(), T).unwrap(), Heard::Changed);
            assert_eq!((ids(g.card()), g.odd()), (set(&[&laptop]), false));
            // Or the tablet is theirs: then friends have to hear it from the person.
            own.me.settle(&own.keys.sign, &[tablet.id()], &[]).unwrap();
            assert_eq!((own.ids(), own.me.clash().len()), (set(&[&tablet, &laptop]), 0));
            f.learn(&own.cards(), T).unwrap();
            assert!(f.odd() && ids(f.card()) == set(&[&laptop]));
            let f = Trust::new(Cards::meet(own.cards().short()).unwrap()).settled(&f, &own.id());
            assert_eq!((ids(f.card()), f.odd()), (set(&[&tablet, &laptop]), false));
            // The tablet refuses the phone's by itself: its person took the phone off there.
            let mut t = Dev { me: tablet.me.clone(), keys: tablet.keys.clone() };
            assert!(!t.hear(&phone.cards(), T).out);
            assert!(!t.me.list.against(&phone.cards()).is_empty() && t.me.list.against(&own.cards()).is_empty());
            t.hear(&own.cards(), T);
            assert_eq!((t.ids(), t.cards().mark()), (own.ids(), { let mut o = Dev { me: own.me.clone(), keys: own.keys.clone() }; o.hear(&t.cards(), T); o.cards().mark() }));
        }
    }

    #[test]
    fn it_was_not_me() {
        let mut rng = SeededRandom::new(7);
        let mut tablet = Dev::first(&mut rng);
        let mut phone = tablet.add(2, &mut rng);
        let mut friend = trust(&tablet);
        phone.off(&tablet, &[]);
        let extra = phone.add(9, &mut rng);
        assert!(tablet.hear(&extra.cards(), T).out);
        assert!(tablet.me.face(&tablet.keys.sign, |c| c.name = "x".into()).is_err());
        friend.learn(&extra.cards(), T).unwrap();
        tablet.me.settle(&tablet.keys.sign, &[], &[]).unwrap();
        assert_eq!(tablet.ids(), set(&[&tablet]));
        // Whatever the phone says from now on, the tablet stays.
        phone.me.forge(&phone.keys.sign, Word::Off { off: vec![tablet.id(), DeviceId([7; 32])], stay: vec![], against: vec![] });
        for c in [extra.cards(), phone.cards()] {
            assert!(!tablet.hear(&c, T).out);
            assert_eq!(tablet.ids(), set(&[&tablet]));
        }
        assert!(matches!(friend.learn(&tablet.cards(), T).unwrap(), Heard::Doubt(_)));
        assert!(friend.card().devices.is_empty());
    }

    #[test]
    fn what_is_only_half_valid_changes_nothing() {
        let mut rng = SeededRandom::new(9);
        let mut tablet = Dev::first(&mut rng);
        let mut phone = tablet.add(2, &mut rng);
        let friend = trust(&tablet);
        tablet.off(&phone, &[]);
        let good = tablet.cards();
        let bad = |f: &dyn Fn(&mut Vec<Step>)| {
            let mut c = good.clone();
            f(&mut c.steps);
            assert!(Cards::meet(c).is_err());
        };
        let n = good.steps.len() - 1;
        bad(&|s| s[n].word[3] ^= 1);
        bad(&|s| s[n].by = phone.id().0);
        bad(&|s| s[0].root.clear());
        bad(&|s| s.remove(0).root.clear());
        bad(&|s| s.clear());
        // Someone unknown; a second first device; somebody else's entry with another key.
        let other = Dev::first(&mut rng);
        bad(&|s| s.push(Step::make(&good.person, Word::Off { off: vec![], stay: vec![], against: vec![] }, &other.keys.sign, None)));
        bad(&|s| s.push(Step::make(&good.person, Word::Device(other.keys.entry([3; 32], "x", 1)), &other.keys.sign, Some(&tablet.me.secret))));
        let mut e = tablet.keys.entry([1; 32], "Tablet", 5);
        e.device.seal = [9; 32];
        bad(&|s| s.push(Step::make(&good.person, Word::Device(e.clone()), &phone.keys.sign, None)));
        assert_eq!(friend.clone().learn(&other.cards(), T).unwrap_err().to_string(), Error::Forged.to_string());
        // Another first device with the same person key: not the one that is known.
        let mut twin = other.me.clone();
        let steps = vec![Step::make(&good.person, Word::Device(other.keys.entry([3; 32], "x", 1)), &other.keys.sign, Some(&tablet.me.secret)), Step::make(&good.person, Word::Face { name: "x".into(), colour: 0, counter: 9, hints: vec![], seen: vec![] }, &other.keys.sign, None)];
        twin.list.cards = Cards::meet(Cards { person: good.person, steps, needs: CARDS, now: None }).unwrap();
        assert!(friend.clone().learn(twin.cards(), T).is_err());
        // The phone's list has the same devices as the real one: that is no objection.
        let mut f = friend.clone();
        f.learn(&good, T).unwrap();
        phone.me.forge(&phone.keys.sign, Word::Off { off: vec![], stay: vec![tablet.id()], against: vec![] });
        assert_eq!(f.learn(&phone.cards(), T).unwrap(), Heard::Nothing);
        assert!(!f.odd() && ids(f.card()) == set(&[&tablet]));
    }

    #[test]
    fn two_own_devices_changing_things_at_once_keep_both() {
        let mut rng = SeededRandom::new(4);
        let mut a = Dev::first(&mut rng);
        let mut b = a.add(2, &mut rng);
        let old = a.add(4, &mut rng);
        b.hear(&a.cards(), T);
        let mut friend = trust(&a);
        let third = a.add(3, &mut rng);
        b.name("Lea B.");
        b.off(&old, &[]);
        friend.learn(&b.cards(), T).unwrap();
        let (ca, cb) = (a.cards(), b.cards());
        assert!(a.hear(&cb, T).changed && b.hear(&ca, T).changed);
        assert_eq!((a.ids(), a.me.card().name.as_str()), (set(&[&a, &b, &third]), "Lea B."));
        assert_eq!((a.cards().mark(), a.hear(&b.cards(), T).changed), (b.cards().mark(), false), "settled at once");
        friend.learn(&a.cards(), T).unwrap();
        assert_eq!(friend.card().devices, a.me.card().devices);
    }

    #[test]
    fn a_full_list_and_the_end_of_all_numbers() {
        let mut rng = SeededRandom::new(5);
        let mut tablet = Dev::first(&mut rng);
        let mut phone = tablet.add(2, &mut rng);
        let mut friend = trust(&tablet);
        phone.me.forge(&phone.keys.sign, Word::Face { name: "x".into(), colour: 0, counter: MAX_COUNTER, hints: vec![], seen: vec![] });
        friend.learn(&phone.cards(), T).unwrap();
        assert!(phone.me.face(&phone.keys.sign, |_| ()).is_err(), "nothing beyond the end");
        // The finder fills the list and all the room there is.
        let mut chain = vec![phone.keys.clone()];
        for i in 0..130u32 {
            let k = DeviceKeys::new(&mut rng);
            let by = chain[if i % 3 == 0 { 0 } else { chain.len() - 1 }].sign.clone();
            phone.me.forge(&by, Word::Device(k.entry([3; 32], "Puppe", 0)));
            phone.me.forge(&k.sign, Word::Off { off: vec![DeviceId([i as u8; 32]), chain[chain.len() / 2].id(), tablet.id()], stay: vec![], against: vec![] });
            chain.push(k);
            let _ = friend.learn(&Cards::meet(phone.me.cards().clone()).unwrap_or(phone.me.list.cards.clone()), T);
            assert!(friend.cards.steps.len() <= 2 * FULL);
        }
        assert!(tablet.me.add(&tablet.keys.sign, DeviceKeys::new(&mut rng).entry([4; 32], "x", 0)).is_ok());
        // The removal gets through, and all of that is gone.
        tablet.off(&phone, &[]);
        friend.learn(&tablet.cards(), T).unwrap();
        assert!(chain.iter().all(|k| friend.card().device(&k.id()).is_none()));
        assert!(friend.cards.steps.len() < FULL, "{}", friend.cards.steps.len());
        let mut words = Trust::new(tablet.cards()).settled(&friend, &tablet.id());
        assert_eq!(ids(words.card()), tablet.ids());
        tablet.name("Lea B.");
        words.learn(&tablet.cards(), T).unwrap();
        assert_eq!(words.card().name, "Lea B.");
        for i in 0..6 {
            tablet.add(i, &mut rng);
        }
        assert!(matches!(tablet.me.add(&tablet.keys.sign, DeviceKeys::new(&mut rng).entry([4; 32], "x", 0)), Err(Error::TooMany)));
    }

    // --- a lost device with a changed client does anything it can ---------------------------------

    /// The finder: the phone, and every key they ever made; several versions of what they say.
    struct Finder {
        keys: Vec<Secret>,
        lists: Vec<Me>,
    }

    impl Finder {
        fn act(&mut self, rng: &mut SeededRandom, heard: &[Cards]) {
            let below = |r: &mut SeededRandom, n: usize| r.below(n as u64) as usize;
            let i = below(rng, self.lists.len());
            let mut m = self.lists[i].clone();
            if below(rng, 3) == 0 {
                // Together with whatever the others say.
                let mut steps = m.cards().steps.clone();
                steps.extend(heard[below(rng, heard.len())].steps.iter().filter(|s| !m.cards().has(&s.id())).cloned().collect::<Vec<_>>());
                if let Ok(c) = Cards::meet(Cards { steps, ..m.cards().clone() }) {
                    m.list.cards = c;
                }
            }
            let known = m.known();
            let some = |r: &mut SeededRandom| (0..r.below(4)).map(|_| if r.below(6) == 0 { DeviceId(crate::crypto::random(r)) } else { known[r.below(known.len() as u64) as usize] }).collect::<Vec<_>>();
            let removals: Vec<StepId> = m.cards().steps.iter().filter(|s| s.is_off()).map(Step::id).collect();
            let by = self.keys[below(rng, self.keys.len())].clone();
            let word = match below(rng, 10) {
                0..=2 => {
                    let k = DeviceKeys::new(rng);
                    self.keys.push(k.sign.clone());
                    let old: Vec<Entry> = m.cards().steps.iter().filter_map(|s| if let Word::Device(e) = s.word() { Some(e.clone()) } else { None }).collect();
                    if below(rng, 4) == 0 {
                        Word::Device(old[below(rng, old.len())].clone()) // somebody else's entry, copied
                    } else {
                        Word::Device(k.entry([9; 32], "Fund", rng.below(9)))
                    }
                }
                3 => {
                    let mut k = Secret::new(rng);
                    if below(rng, 2) == 0 {
                        k = self.keys[below(rng, self.keys.len())].clone();
                    }
                    self.keys.push(k.clone());
                    Word::Key { key: sign_public(&k), seen: removals }
                }
                4 => Word::Face { name: "Böse".into(), colour: 0, counter: rng.below(MAX_COUNTER), hints: vec!["wss://boese.example".into()], seen: removals },
                _ => Word::Off { off: some(rng).into_iter().filter(|d| d.0 != sign_public(&by)).collect(), stay: some(rng), against: if below(rng, 3) == 0 { removals } else { vec![] } },
            };
            // (Known in this version of the list, else nobody reads it.)
            if known.contains(&DeviceId(sign_public(&by))) {
                m.forge(&by, word);
                // Steps can be left out, as long as the rest hangs together.
                if below(rng, 4) == 0 {
                    let mut c = m.cards().clone();
                    let n = below(rng, c.steps.len());
                    c.steps.remove(n);
                    if let Ok(c) = Cards::meet(c) {
                        m.list.cards = c;
                    }
                }
                if self.lists.len() < 12 {
                    self.lists.push(m);
                } else {
                    self.lists[i] = m;
                }
            }
        }
        fn says(&self, rng: &mut SeededRandom) -> Cards {
            let m = &self.lists[rng.below(self.lists.len() as u64) as usize];
            m.cards().clone()
        }
    }

    /// For a failing test: the removals, and who is on.
    fn say(t: &Trust) -> impl std::fmt::Debug + '_ {
        let v = t.view();
        (v.off.iter().map(|(i, (by, o))| (hex(&i[..3]), *by, o.clone(), v.gone.contains(by))).collect::<Vec<_>>(), ids(&v.card), hex(&v.face[..3]), &t.since)
    }

    /// Whether a removal of this device counts here.
    fn removed(t: &Trust, d: &DeviceId) -> bool {
        t.view().off.values().any(|(_, off)| off.contains(d))
    }

    fn finder(seed: u64) {
        let mut rng = SeededRandom::new(seed);
        let mut now = T;
        // The lost one may have been the first of all, or brought the others.
        let mut own = vec![Dev::first(&mut rng)];
        for i in 0..3 {
            let by = rng.below(own.len() as u64) as usize;
            let d = own[by].add(2 + i, &mut rng);
            let c = d.cards();
            own.iter_mut().for_each(|o| assert!(!o.hear(&c, now).out));
            own.push(d);
        }
        for o in 0..4 {
            let c = own[(o + 1) % 4].cards();
            own[o].hear(&c, now);
        }
        let lost = own.remove(rng.below(4) as usize);
        let honest = set(&own.iter().collect::<Vec<_>>());
        let mut friends = vec![trust(&lost), trust(&own[0]), trust(&own[1])];
        let mut f = Finder { keys: vec![lost.keys.sign.clone()], lists: vec![lost.me.clone()] };
        let ours = |c: &Card| c.devices.iter().all(|d| honest.contains(&d.id));
        let mut vaults = vec![];
        let (start, mut told) = (rng.below(30), false);
        for n in 0..90 {
            let heard: Vec<Cards> = own.iter().map(Dev::cards).collect();
            f.act(&mut rng, &heard);
            now += rng.below(DAY / 2);
            // The finder speaks to anybody, and so do the others among each other.
            let c = f.says(&mut rng);
            match rng.below(6) {
                0 => drop({ let o = &mut own[rng.below(3) as usize]; let d = o.id(); o.me.merge(&c, &d, now) }),
                1 | 2 => drop(friends[rng.below(3) as usize].learn(&c, now)),
                3 => {
                    let c = heard[rng.below(3) as usize].clone();
                    friends[rng.below(3) as usize].learn(&c, now).unwrap();
                }
                4 => {
                    let c = heard[rng.below(3) as usize].clone();
                    { let o = &mut own[rng.below(3) as usize]; let d = o.id(); o.me.merge(&c, &d, now) }.unwrap();
                }
                _ => {
                    let o = &mut own[rng.below(3) as usize];
                    let k = Secret::new(&mut rng);
                    if o.me.add_key(&o.keys.sign, sign_public(&k)).is_ok() {
                        if told {
                            vaults.push(sign_public(&k));
                        } else {
                            f.keys.push(k); // it has read that vault
                        }
                    }
                }
            }
            if n >= start && !told {
                // The owner takes it off somewhere where that is still possible, and keeps what is theirs.
                let gone = lost.id();
                for o in &mut own {
                    if !told && [gone, o.keys.id()].iter().all(|d| o.me.card().device(d).is_some()) {
                        told = o.me.take_off(&o.keys.sign, &gone, &honest, &[]).is_ok();
                        assert!(told && ours(o.me.card()), "{seed}");
                    }
                }
            }
            // Whoever has heard of a removal of it believes nobody who came by it, always.
            for t in own.iter().map(|o| &o.me.list).chain(&friends) {
                let by_owner = t.view().off.values().any(|(by, off)| honest.contains(by) && off.contains(&lost.id()));
                assert!(!by_owner || ours(t.card()), "{seed} {n}: {:?}", t.card());
                assert!(!by_owner || t.card().recovery.iter().all(|k| !f.keys.iter().any(|x| sign_public(x) == *k)), "{seed} {n}");
                // And nobody who belongs to them is missing without a word.
                assert!(!by_owner || t.odd() || honest.iter().all(|d| !t.cards.names(d) || t.card().device(d).is_some()), "{seed} {n} {}", t.tell());
                assert!(t.cards.steps.len() <= 2 * FULL);
                let again: Trust = dec::<Trust>(&enc(t)).unwrap().read().unwrap();
                assert!(again == *t, "{seed}: read back");
                // What goes into a code, and to friends, says the same.
                if t.out.is_empty() {
                    let c = Cards::meet(dec(&enc(&t.cards.short())).unwrap()).unwrap();
                    assert_eq!((ids(c.card()), c.view().odd), (ids(t.card()), t.odd()), "{seed} {n}: short {}\n{}", Trust::new(t.cards.short()).tell(), t.tell());
                }
            }
        }
        // The own devices meet: they agree, or say that they don't.
        for _ in 0..3 {
            for (i, o) in [(0, 1), (1, 2), (2, 0), (0, 2), (2, 1), (1, 0)] {
                let c = own[i].cards();
                own[o].hear(&c, now);
            }
        }
        let says = |own: &[Dev], i: usize| !own[i].me.clash().is_empty() || own[i].me.card().device(&own[i].id()).is_none() || own.iter().any(|o| !own[i].me.list.against(&o.cards()).is_empty() || !own[i].me.list.denied(&o.cards(), o.me.list.refused()).is_empty());
        for i in 0..3 {
            for o in 0..3 {
                assert!(own[i].ids() == own[o].ids() || (says(&own, i) && says(&own, o)), "{seed}: {i} {o}\n{:?}\n{:?}", say(&own[i].me.list), say(&own[o].me.list));
            }
        }
        // Wherever that is asked the person says which are theirs (of those that are known there).
        for round in 0.. {
            assert!(round < 6, "{seed}: asks forever {:?}", own.iter().map(|o| (say(&o.me.list), o.me.clash())).collect::<Vec<_>>());
            let ask: Vec<usize> = (0..3).filter(|i| says(&own, *i) || own[*i].ids() != honest).collect();
            if ask.is_empty() {
                break;
            }
            for i in ask {
                let said: Vec<Cards> = own.iter().map(Dev::cards).collect();
                let known: Vec<DeviceId> = own.iter().flat_map(|o| o.me.known()).collect();
                let mine: Vec<DeviceId> = honest.iter().filter(|d| known.contains(d)).copied().collect();
                let o = &mut own[i];
                o.me.settle(&o.keys.sign, &mine, &said).unwrap();
            }
            for (i, o) in [(0, 1), (1, 2), (2, 0), (0, 2), (2, 1), (1, 0)] {
                let c = own[i].cards();
                own[o].hear(&c, now);
            }
        }
        // After the two weeks nothing the finder says matters, unless it could still read a vault
        // that was made later (it made a key and took itself off with that, so nobody took it off).
        // That key is as good as a device: then they agree or say that they don't, no more.
        let holds = own.iter().any(|o| o.me.card().recovery.iter().any(|k| f.keys.iter().any(|x| sign_public(x) == *k)));
        now += 15 * DAY;
        for n in 0..40 {
            let heard: Vec<Cards> = own.iter().map(Dev::cards).collect();
            f.act(&mut rng, &heard);
            let to = rng.below(3) as usize;
            let (c, d) = (f.says(&mut rng), own[to].id());
            let _ = own[to].me.merge(&c, &d, now);
            let c = own[(to + 1 + n % 2) % 3].cards();
            own[to].hear(&c, now);
        }
        for _ in 0..2 {
            for (i, o) in [(0, 1), (1, 2), (2, 0)] {
                let c = own[i].cards();
                own[o].hear(&c, now);
            }
        }
        if holds {
            for i in 0..3 {
                assert!((0..3).all(|o| own[i].ids() == own[o].ids() || (says(&own, i) && says(&own, o))), "{seed}: {i}");
                assert!(own[i].ids() == honest || says(&own, i), "{seed}: {i}");
            }
            return;
        }
        for o in &own {
            assert_eq!((o.ids(), o.me.clash().len()), (honest.clone(), 0), "{seed}");
            assert_eq!(o.cards().mark(), own[0].cards().mark(), "{seed} {:?}\n{:?}", say(&o.me.list), say(&own[0].me.list));
            for x in &own {
                assert!(o.me.list.against(&x.cards()).is_empty(), "{seed}: {:?}\n{:?}\n{:?}", o.me.list.against(&x.cards()), say(&o.me.list), say(&x.me.list));
            }
        }
        // And words settle it for every friend, whatever they had heard.
        for t in friends {
            let mut t = Trust::new(Cards::meet(own[0].cards().short()).unwrap()).settled(&t, &own[0].id());
            for _ in 0..10 {
                let _ = t.learn(&f.says(&mut rng), now);
            }
            assert_eq!((ids(t.card()), t.odd()), (honest.clone(), false), "{seed} lost {}\nhere {:?} {:?}\nown {:?}", lost.id(), say(&t), t.refused.iter().map(|r| hex(&r[..3])).collect::<Vec<_>>(), say(&own[0].me.list));
            assert_eq!(t.card().name, own[0].me.card().name, "{seed}");
        }
    }

    /// More of them: N0TE_STORMS=5000. One again: N0TE_STORM=17.
    #[test]
    fn a_lost_device_does_anything_it_can() {
        many(200, finder);
    }
    /// All of `least` seeds and more.
    fn many(least: u64, f: fn(u64)) {
        let var = |n| std::env::var(n).ok().and_then(|n| n.parse::<u64>().ok());
        crate::testing::each(var("N0TE_STORM").map_or(0..least.max(20 * var("N0TE_STORMS").unwrap_or(0)), |n| n..n + 1), f);
    }

    /// Someone who came by two lost devices, each taken off by somebody who doesn't know of the other.
    #[test]
    fn nobody_stays_because_of_two_that_are_both_off() {
        let mut rng = SeededRandom::new(11);
        let mut a = Dev::first(&mut rng);
        let mut x = a.add(2, &mut rng);
        let mut y = a.add(3, &mut rng);
        let b = a.add(4, &mut rng);
        x.hear(&a.cards(), T);
        let mut b = Dev { me: Me::from(b.me.secret.clone(), a.cards()), keys: b.keys };
        let mut n = x.add(8, &mut rng);
        y.hear(&n.cards(), T);
        y.me.forge(&y.keys.sign, Word::Device(n.keys.entry([8; 32], "Gerät", 6)));
        n.hear(&y.cards(), T);
        // It tries to stand on its own feet as well, and has brought another one.
        n.me.forge(&n.keys.sign, Word::Off { off: vec![DeviceId([1; 32]), x.id()], stay: vec![a.id(), b.id()], against: vec![] });
        let m = n.add(9, &mut rng);
        a.off(&x, &[]);
        b.off(&y, &[]);
        let mut f = trust(&m);
        for c in [a.cards(), b.cards(), m.cards()] {
            f.learn(&c, T).unwrap();
            a.hear(&c, T);
        }
        assert_eq!((ids(f.card()), f.odd()), (set(&[&a, &b]), false));
        assert_eq!(a.ids(), set(&[&a, &b]));
    }

    /// The same steps in any order lead to the same.
    #[test]
    fn the_order_does_not_matter() {
        for seed in 0..100 {
            let mut rng = SeededRandom::new(seed);
            let mut a = Dev::first(&mut rng);
            let mut b = a.add(2, &mut rng);
            let lost = a.add(3, &mut rng);
            let start = trust(&a);
            b.hear(&a.cards(), T);
            let mut f = Finder { keys: vec![lost.keys.sign.clone()], lists: vec![lost.me.clone()] };
            for _ in 0..12 {
                f.act(&mut rng, &[a.cards(), b.cards()]);
            }
            a.off(&lost, &[]);
            b.name("Lea B.");
            let mut all: Vec<Cards> = f.lists.iter().map(|m| m.cards().clone()).chain([a.cards(), b.cards()]).collect();
            let mut seen: Vec<(Vec<Device>, bool, Vec<[u8; 32]>)> = vec![];
            let mut log = vec![];
            for _ in 0..6 {
                for i in (1..all.len()).rev() {
                    all.swap(i, rng.below(i as u64 + 1) as usize);
                }
                let mut t = start.clone();
                all.iter().for_each(|c| drop(t.learn(c, T).unwrap()));
                assert!(removed(&t, &lost.id()));
                log.push(format!("{:?} {:?}", say(&t), t.refused));
                // What was refused for being too late is a matter of what came first.
                assert!(t.card().devices.iter().all(|d| d.id == a.id() || d.id == b.id()));
                if t.refused.is_empty() {
                    seen.push((t.card().devices.clone(), t.odd(), t.card().recovery.clone()));
                }
            }
            assert!(seen.iter().all(|s| *s == seen[0]), "{seed} a {} b {} lost {}\n{}", a.id(), b.id(), lost.id(), log.join("\n"));
        }
    }
}
