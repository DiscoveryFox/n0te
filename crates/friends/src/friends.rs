//! [`Friends`]: everything together, as one state machine.
//!
//! Nothing here waits or connects. Calls change the state and the folder; what has to go out
//! leaves through [`Friends::pump`], what happened through [`Friends::events`].
//!
//! Written down before it can matter: a message's number before the message, the item that brings
//! it before the conversation, a code's use before its answer. So the program can stop anywhere.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::chat::{Chat, ChatId, Have, Head, Message, MsgId, Record, Say, raise};
use crate::codec::{clean_name, dec, enc, same_name};
use crate::contact::{Asked, CODE_DAYS, Code, CodeBody, OwnCode, Pending, Request, code_until, commit, finish};
use crate::content::{FileOffer, Part, Place};
use crate::crypto::{Random, Secret, hash, random, seal_public, sign_public};
use crate::group::{Group, GroupNews, MAX_GROUP_NAME, MAX_JUMP, MAX_MEMBERS, MAX_PAST, Member, Past, SignedState, State as GroupState, group_id, lock_of};
use crate::news::*;
use crate::outbox::{CARRY_DAYS, Dispatch, Item, ItemId, Outcome, Rel, State, Target, To, Way, WayKind, Who, due, pause};
use crate::parcel::{self, Address, Letter, Outer, Pieces};
use crate::person::{Card, Cards, Device, DeviceId, DeviceKeys, Endpoint, Heard, MAX_HINT, MAX_HINTS, Me, PersonId, StepId, Trust, pair};
use crate::store::{Store, Whole};
use crate::study::Board;
use crate::{DAY, Error, HOUR, MINUTE, Millis, Result, hex};

/// How many friends one can have.
const MAX_FRIENDS: usize = 200;
/// Groups one is in. Invitations and groups one has left don't count.
const MAX_GROUPS: usize = 50;
/// So many devices that are off are told so at once.
const MAX_TOLD: usize = 24;
/// Open invitations from one friend, and altogether.
const INVITATIONS: usize = 5;
const MAX_INVITATIONS: usize = 30;
/// Per friend and hour, before letters are left for later.
const HOUR_LETTERS: u32 = 4000;
const HOUR_BYTES: u64 = 64 << 20;
/// The same for the timer and tasks of groups: they take nothing from the messages.
const HOUR_STUDY: (u32, u64) = (1000, 16 << 20);
/// How much of one other person's records a conversation keeps: with a friend, and in a group.
const MAX_CHAT: usize = 100_000;
const MAX_CHAT_BYTES: usize = 128 << 20;
const MAX_MATE_BYTES: usize = 32 << 20;
/// Message numbers are set aside in blocks (see [`Friends::number_for`]).
const NUMBERS: u64 = 32;
/// Own devices' changes from further ahead than this don't count: a lost device can't pin them.
const REV_AHEAD: Millis = 400 * DAY;
/// No clock is right that says it is earlier (October 2026).
const NOT_BEFORE: Millis = 1_790_000_000_000;
/// Files wanted at once.
const MAX_WANTED: usize = 200;
/// What is carried per friend who hands it in, and altogether.
pub const CARRY_COUNT: usize = 50;
pub const CARRY_BYTES: usize = 2 << 20;
const CARRY_ALL: usize = 200;
const CARRY_ALL_BYTES: usize = 10 << 20;
/// Carriers asked per item.
const CARRIERS: usize = 2;
/// Relays used at once per item.
const RELAYS: usize = 3;
/// Records in one letter when catching up, and letters per answer.
const BATCH: usize = 120 << 10;
const BATCHES: usize = 10;
/// Direct tries before the other ways are used as well.
const DIRECT_FIRST: u32 = 2;
const RESTORE_LEAP: u64 = 1000;
/// The most dispatches of one pump.
const PUMP: usize = 256;

/// The person's choices. All of it is quiet while there are no friends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Off: nothing goes out, nothing is taken.
    pub on: bool,
    pub online: bool,
    pub read_marks: bool,
    pub relays: bool,
    pub drive: bool,
    /// Carry sealed parcels between friends who know each other.
    pub carry: bool,
    /// Give own parcels to mutual friends.
    pub carriers: bool,
    /// The relays this person chose. Empty: n0te's own choice.
    pub relay_list: Vec<String>,
    /// Kept by [`Friends::set_settings`]: the later choice counts on all own devices.
    pub rev: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { on: true, online: true, read_marks: true, relays: true, drive: true, carry: true, carriers: true, relay_list: vec![], rev: 0 }
    }
}

/// What one friend may do and see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    pub see_online: bool,
    /// Which notebook is open.
    pub see_open: bool,
    /// Where on the page.
    pub see_where: bool,
    /// Send things (not just words) without being asked first.
    pub send: bool,
    /// Write in shared notebooks.
    pub write: bool,
    /// Fetch me to where they are.
    pub fetch: bool,
    /// No sound for their messages.
    pub quiet: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { see_online: true, see_open: true, see_where: false, send: true, write: true, fetch: false, quiet: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Friend {
    trust: Trust,
    root: Secret,
    blocked: bool,
    rules: Rules,
    since: Millis,
    /// When words were compared: the later time wins on all own devices, whatever else is newer.
    compared: u64,
    /// Counts up with every change here, for the other own devices.
    rev: u64,
    /// The own list they confirmed last ([`Cards::mark`]).
    heard: [u8; 32],
    /// They told that they don't know any more which own device to believe.
    doubts_us: bool,
}

impl Friend {
    fn card(&self) -> &Card {
        self.trust.card()
    }
}

/// Small things that only matter now: sent over an open connection or not at all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Signal {
    /// "schreibt gerade", with the sheet if they are writing on one.
    Typing { chat: ChatId, label: String },
    /// Anstupsen.
    Nudge,
    /// Online, the open notebook's title, and where in it.
    Online { open: Option<String>, label: Option<String> },
}

/// How many parcels one person can have lying somewhere for us at a time: nobody fills the places
/// of the others.
pub const LIES: usize = 25;

/// What happened, for the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Someone wants to be a friend. `same_name`: a friend already has this name (perhaps a new
    /// device without the old key, perhaps someone else: say so, never replace). `again`: it is
    /// the friend themselves, by their key: comparing words settles which devices are theirs.
    /// `new_device`: a friend's key, but a device that isn't known here.
    Request { person: PersonId, name: String, same_name: Option<PersonId>, again: bool, new_device: bool },
    /// The four words are there to compare.
    Words { person: PersonId },
    /// Both confirmed.
    Friend { person: PersonId },
    /// A friend's name, picture or devices changed (or, from an own device, anything about them).
    FriendChanged { person: PersonId },
    /// A device that isn't believed here brought another list of someone's devices. It was
    /// refused, everything stays as it is. If they really have new devices, comparing words
    /// again settles it.
    CardRefused { person: PersonId },
    /// Two lists of someone's devices contradict each other: one of their devices was probably
    /// lost, and it took the others off. "Bei Lea ist unklar, welches Gerät wirklich ihres ist.
    /// Bis ihr die vier Wörter noch einmal vergleicht, geht nichts an sie und kommt nichts an."
    /// See [`Friends::in_doubt`]. `group`: it is only a member of this group, no friend; then the
    /// founder has to compare words with them.
    InDoubt { person: PersonId, group: Option<ChatId> },
    /// The other side of it: "Lea weiß nicht mehr, welches deiner Geräte wirklich deins ist.
    /// Vergleicht die vier Wörter noch einmal."
    DoubtsUs { person: PersonId },
    /// `ask`: it holds things and this friend may not send them without asking.
    Message { chat: ChatId, id: MsgId, person: PersonId, quiet: bool, ask: bool },
    /// Something in a conversation changed (edit, deletion, done, read elsewhere).
    ChatChanged { chat: ChatId },
    State { chat: ChatId, person: PersonId },
    Group { chat: ChatId },
    /// The timer or the tasks of a group changed ([`Friends::study`]). Nothing to notify of.
    Study { chat: ChatId },
    /// `person` invites to a group ([`Friends::accept_group`], or [`Friends::leave_group`]).
    Invited { chat: ChatId, person: PersonId },
    /// Taken out of a group.
    GroupLeft { chat: ChatId },
    /// A friend tapped a file we offered: bring it ([`crate::files::seal`]).
    FileWanted { person: PersonId, offer: FileOffer },
    /// A file we wanted lies at `place` (the engine's own words, a Drive link).
    FileReady { person: PersonId, hash: [u8; 32], place: String },
    /// A friend has the file we brought: it needn't lie there any longer.
    FileTaken { person: PersonId, hash: [u8; 32] },
    /// A parcel for us lies at `place` (the engine's own words): fetch it, check that it has
    /// `size` bytes and this [`crate::parcel::parcel_hash`], and hand it to [`Friends::receive`].
    /// (At most [`LIES`] of one person at a time.)
    Lies { person: PersonId, place: String, hash: [u8; 16], size: u32 },
    Signal { person: PersonId, signal: Signal },
    /// They have a newer n0te: something waits there until this one is updated.
    Newer { person: PersonId },
    /// More than anyone writes: left for later.
    TooMuch { person: PersonId },
    /// The own devices or name changed.
    Me,
    /// This device was taken off the own list: friends stop here. If that wasn't the person:
    /// [`Friends::settle_devices`].
    RemovedHere,
    /// The own devices don't agree which of them are this person's: one of them was probably lost,
    /// and it took others off. "Deine Geräte sind sich nicht einig, welche von ihnen dir gehören."
    /// Ask on this device, with [`Friends::devices_in_question`], and say it with
    /// [`Friends::settle_devices`]. Until then nothing goes from here to those that someone took off.
    DevicesUnclear,
    /// A file in the folder was damaged and set aside. A conversation comes back at the next
    /// meeting; after "settings.bin" friends are off until they are switched on again.
    Damaged { file: String },
}

/// A place to look for parcels: relays (as the receiver's tag) and Drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mailbox {
    pub address: [u8; 32],
    /// Nothing older than this can lie there.
    pub since: Millis,
    /// 0: used this week, -1: last week, 1: next week (by a clock that is ahead) and so on.
    pub week: i8,
    /// A group's: everybody in it asks there.
    pub group: bool,
}

/// What became of received bytes ([`Friends::receive`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Received {
    /// Dealt with: the same bytes needn't come again.
    Done,
    /// A piece; more are missing. All pieces of a parcel share this name. They are only kept in
    /// memory: after a restart they are needed again.
    Piece([u8; 16]),
    /// The last piece: that parcel is complete and dealt with.
    Last([u8; 16]),
}

/// A row in the list of conversations.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatRow {
    pub chat: ChatId,
    pub title: String,
    pub friend: Option<PersonId>,
    /// Someone who isn't a friend any more: only to read, until [`Friends::delete_chat`].
    pub former: Option<PersonId>,
    pub last: Option<Message>,
    pub unread: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupInfo {
    pub chat: ChatId,
    pub name: String,
    pub founder: PersonId,
    pub members: Vec<(PersonId, String)>,
    /// Members who said goodbye. They get nothing from here any more, but until the founder's
    /// n0te took them off the others may still send them what is written: say so.
    pub leaving: Vec<PersonId>,
    /// Invited, and nothing was heard yet that says they accepted: "eingeladen".
    pub waiting: Vec<PersonId>,
    /// Not a member any more.
    pub out: bool,
    /// An invitation from this friend, not accepted yet.
    pub invited: Option<PersonId>,
}

/// Someone who is becoming a friend: before both confirmed, only the name is to be shown.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingInfo {
    pub person: PersonId,
    pub name: String,
    /// We scanned their code (else they asked us).
    pub asked: bool,
    pub words: Option<[String; 4]>,
    pub confirmed: bool,
    pub confirmed_there: bool,
    /// They are a friend already.
    pub again: bool,
}

/// Who pays for a letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Payer {
    /// A device of theirs that was checked; over an open connection or not. (Whoever brings
    /// recorded letters again over a relay doesn't use up what comes straight from them.)
    Person(PersonId, bool),
    /// Not a device known as theirs, but it knows the friendship's secret.
    Odd(PersonId),
    /// Someone who knows the group's secret, whoever they say they are.
    Group(ChatId),
    Code([u8; 16]),
    /// Timers and tasks of groups, from this member.
    Study(PersonId),
}

struct Quota {
    since: Millis,
    letters: u32,
    bytes: u64,
    told: bool,
}

struct Ticket {
    item: ItemId,
    way: String,
    kind: WayKind,
    who: Option<Who>,
    count: u32,
}

/// Which relationship a mailbox belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Box_ {
    Own,
    Friend(PersonId),
    Group(ChatId),
    Code([u8; 16]),
    Root(PersonId),
}

type Boxes = HashMap<Address, (Box_, Secret, i8)>;

#[derive(Serialize, Deserialize)]
struct Identity {
    keys: DeviceKeys,
    endpoint: Endpoint,
    me: Me,
    /// What this device last said about where friends deliver. (What counts is on the card.)
    hints: Vec<String>,
    /// The mark of the list that each other own device showed last.
    shown: BTreeMap<DeviceId, [u8; 32]>,
    /// Own devices that see it differently: whom that is about, and what they said.
    split: BTreeMap<DeviceId, (Vec<DeviceId>, Cards)>,
    /// This device's recovery key, for the vault.
    recovery: Option<Secret>,
    /// Recovery keys that go once a new vault is safe.
    retire: Vec<[u8; 32]>,
}

impl Whole for Identity {
    /// (What another device said can be said again: it isn't worth the rest.)
    fn whole(mut self) -> Result<Identity> {
        self.me.list = self.me.list.read()?;
        self.split = self.split.into_iter().filter_map(|(d, (about, c))| Some((d, (about, Cards::meet(c).ok()?)))).collect();
        if self.me.card().person.0 != sign_public(&self.me.secret) { Err(Error::Unreadable) } else { Ok(self) }
    }
}
impl Whole for Friend {
    fn whole(mut self) -> Result<Friend> {
        self.trust = self.trust.read()?;
        Ok(self)
    }
}
impl Whole for Group {
    fn whole(self) -> Result<Group> {
        self.read()
    }
}
impl Whole for Pending {
    fn whole(mut self) -> Result<Pending> {
        self.cards = Cards::meet(self.cards)?;
        self.code.cards = Cards::meet(self.code.cards)?;
        Ok(self)
    }
}

/// How much time really passed, as far as anyone can tell; see [`Item::born`]. A clock on the wall
/// may be wrong, and put right later, so a step of more than a day counts as one day at first.
/// Once others say that the clock is right, and they had said so before the step too, the rest
/// counts as well.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
struct Age {
    age: Millis,
    /// How long n0te had a chance to do something: a pause of more than a day hardly counts.
    ran: Millis,
    /// The clock on the wall at that moment.
    at: Millis,
    /// The clock and the age when others last said that the clock is right.
    sure: Option<(Millis, Millis)>,
}

impl Age {
    fn step(&mut self, now: Millis, clock: &mut Clock) {
        let gone = if self.at == 0 { 0 } else { now.saturating_sub(self.at) };
        if gone > DAY || self.at.saturating_sub(now) > HOUR {
            // It may have been changed: who said that it is right has to say it again.
            *clock = Clock { off: clock.off, ..Clock::default() };
        }
        self.age += gone.min(DAY);
        // (After a longer pause it only just began to run. Who opens it now and then gets there too.)
        self.ran += if gone > DAY { DAY / 4 } else { gone };
        self.at = now;
        if !clock.right() {
            return;
        }
        if let Some((at, age)) = self.sure {
            self.age = self.age.max(age + now.saturating_sub(at));
        }
        self.sure = Some((now, self.age));
    }
}

/// Whether what began at `born` is over for good. n0te may not have run for weeks: so it gets a
/// last chance, and goes once n0te ran for half a day more (`last`: when that began).
fn over(now: &Age, born: Millis, life: Millis, last: &mut Millis) -> bool {
    if now.age.saturating_sub(born) <= life {
        return false;
    }
    if *last == 0 {
        *last = now.ran.max(1);
    }
    now.ran.saturating_sub(*last) >= DAY / 2
}

/// Who says that this device's clock is right, since it last made a leap.
#[derive(Default)]
struct Clock {
    /// See [`Friends::set_clock_off`].
    off: i64,
    relays: bool,
    /// By the time in a letter that came straight from them.
    people: BTreeSet<PersonId>,
}

impl Clock {
    /// Relays (two of them, see there) or two people. One alone may be wrong, or lie.
    fn right(&self) -> bool {
        self.off.unsigned_abs() < HOUR && (self.relays || self.people.len() >= 2)
    }
}

pub struct Friends {
    store: Store,
    _lock: fs::File,
    rng: Box<dyn Random>,
    id: Identity,
    /// This device is off the own list.
    removed_here: bool,
    /// Groups led here: when a member's devices last gave them a new list, and whether another one
    /// is due.
    renewed: BTreeMap<ChatId, (Millis, bool)>,
    /// Parcels that lie somewhere for us ([`Event::Lies`]) and aren't here yet: who said so.
    offered: BTreeMap<[u8; 16], (PersonId, Millis)>,
    /// Devices that are off and were told why: what they had said, and when that was.
    told_off: BTreeMap<DeviceId, ([u8; 32], Millis)>,
    /// Invitations that were taken back before they were accepted, and as of which list.
    withdrawn: Vec<(ChatId, u64)>,
    settings: Settings,
    friends: BTreeMap<PersonId, Friend>,
    removed: BTreeMap<PersonId, u64>,
    /// Of those: whose conversation went too, and what the others were called.
    forget: BTreeSet<PersonId>,
    former: BTreeMap<ChatId, (PersonId, String)>,
    groups: BTreeMap<ChatId, Group>,
    /// Groups that are gone for good, up to that list.
    left: BTreeMap<ChatId, u64>,
    /// Up to which number this device's messages may have been written, beside the conversations:
    /// no number is used twice, also if a file is damaged.
    numbers: BTreeMap<ChatId, u64>,
    /// Files asked for.
    wanted: BTreeSet<(PersonId, [u8; 32])>,
    age: Age,
    age_kept: Age,
    /// Looked after the start whether everybody knows the own card.
    looked: bool,
    /// Conversations in which someone brought something new and there is more.
    going: BTreeSet<(ChatId, Who)>,
    chats: BTreeMap<ChatId, Chat>,
    boards: BTreeMap<ChatId, Board>,
    boards_due: BTreeMap<ChatId, study::Due>,
    codes: BTreeMap<[u8; 16], OwnCode>,
    pending: BTreeMap<PersonId, Pending>,
    out: BTreeMap<ItemId, Item>,
    receipts: BTreeMap<(Rel, Who, DeviceId), Vec<ItemId>>,
    signals: Vec<(PersonId, Signal)>,
    tickets: HashMap<u64, Ticket>,
    next_ticket: u64,
    /// Items handed to a holder under a name of their own: which item, which holder.
    held_as: HashMap<ItemId, (ItemId, String, Who)>,
    seen: HashMap<(DeviceId, ItemId), Millis>,
    pieces: Pieces,
    boxes: Option<(u64, Boxes)>,
    /// Relays were switched off then: the card that says so may still go there.
    bye: Option<Millis>,
    clock: Clock,
    quotas: BTreeMap<Payer, Quota>,
    events: VecDeque<Event>,
}

fn who_name(w: &Who) -> String {
    match w {
        Who::Person(p) => p.to_string(),
        Who::Device(d) => d.to_string(),
    }
}

fn as_id(h: [u8; 32]) -> ItemId {
    h[..16].try_into().expect("16 bytes")
}

/// A device that wants to be one of the own ones: made on the new device, its [`NewDevice::entry`]
/// goes to an old one over the pairing connection, [`Friends::add_device`] answers with a bundle.
pub struct NewDevice {
    keys: DeviceKeys,
    endpoint: Endpoint,
    name: String,
}

impl NewDevice {
    pub fn new(endpoint: Endpoint, name: &str, rng: &mut dyn Random) -> NewDevice {
        NewDevice { keys: DeviceKeys::new(rng), endpoint, name: name.into() }
    }
    pub fn entry(&self, now: Millis) -> Vec<u8> {
        write_entry(&self.keys.entry(self.endpoint, &self.name, now))
    }
}

impl Identity {
    fn new(keys: DeviceKeys, endpoint: Endpoint, me: Me) -> Identity {
        let hints = me.card().hints.clone();
        Identity { keys, endpoint, me, hints, shown: BTreeMap::new(), split: BTreeMap::new(), recovery: None, retire: vec![] }
    }
}

// --- opening ------------------------------------------------------------------------------------

impl Friends {
    pub fn exists(dir: &Path) -> bool {
        ["me.bin", "me.copy", "me.broken"].iter().any(|f| dir.join(f).exists())
    }

    /// The first device of a new person.
    pub fn create(dir: &Path, name: &str, colour: u32, endpoint: Endpoint, device: &str, now: Millis, mut rng: Box<dyn Random>) -> Result<Friends> {
        let keys = DeviceKeys::new(&mut *rng);
        let me = Me::create(name, colour, keys.entry(endpoint, device, now), &keys, &mut *rng);
        Self::start(dir, Identity::new(keys, endpoint, me), rng, true)
    }

    fn start(dir: &Path, id: Identity, rng: Box<dyn Random>, durable: bool) -> Result<Friends> {
        if Self::exists(dir) {
            return Err(Error::InUse);
        }
        let store = Store::open(dir, durable)?;
        store.keep("me.bin", &id)?;
        drop(store);
        Self::load(dir, rng, durable)
    }

    pub fn open(dir: &Path, rng: Box<dyn Random>) -> Result<Friends> {
        Self::load(dir, rng, true)
    }

    /// For tests with thousands of files: doesn't wait for the disk.
    #[doc(hidden)]
    pub fn open_fast(dir: &Path, rng: Box<dyn Random>) -> Result<Friends> {
        Self::load(dir, rng, false)
    }

    fn load(dir: &Path, mut rng: Box<dyn Random>, durable: bool) -> Result<Friends> {
        let mut store = Store::open(dir, durable)?;
        let lock = fs::OpenOptions::new().write(true).create(true).truncate(false).open(store.path("lock"))?;
        match lock.try_lock() {
            Err(fs::TryLockError::WouldBlock) => return Err(Error::InUse),
            // A file system without locks: go on without.
            Err(fs::TryLockError::Error(_)) | Ok(()) => {}
        }
        store.ask_version()?;
        // Never a new person in place of a damaged one: that has to be said.
        let id: Identity = store.kept("me.bin")?.ok_or(Error::KeyDamaged)?;
        let settings = match store.get::<Settings>("settings.bin")? {
            Some(s) => s,
            // Damaged: rather quiet than something switched on that was off.
            None => Settings { on: !store.damaged.iter().any(|f| f == "settings.bin"), ..Settings::default() },
        };
        let removed = store.get("removed.bin")?.unwrap_or_default();
        let forget = store.get("forget.bin")?.unwrap_or_default();
        let former = store.get("former.bin")?.unwrap_or_default();
        let left = store.get("left.bin")?.unwrap_or_default();
        let withdrawn = store.get("withdrawn.bin")?.unwrap_or_default();
        let numbers: BTreeMap<ChatId, u64> = store.get("numbers.bin")?.unwrap_or_default();
        let wanted = store.get("wanted.bin")?.unwrap_or_default();
        let age: Age = store.get("age.bin")?.unwrap_or_default();
        let friends: BTreeMap<PersonId, Friend> = store.all_kept::<Friend>("friends")?.into_iter().map(|f| (f.card().person, f)).collect();
        let groups: BTreeMap<ChatId, Group> = store.all_kept::<Group>("groups")?.into_iter().map(|g| (g.state.id, g)).collect();
        let codes = store.all::<OwnCode>("codes")?.into_iter().filter_map(|(_, c)| Some((c.body().ok()?.id, c))).collect();
        let pending = store.all_kept::<Pending>("pending")?.into_iter().map(|p| (p.cards.card().person, p)).collect();
        let mut out: BTreeMap<ItemId, Item> = store.all::<Item>("out")?.into_iter().map(|(_, i)| (i.id, i)).collect();
        let mut chats = BTreeMap::new();
        let mut names: BTreeSet<ChatId> = store.names("chats", "loro")?.iter().chain(&store.names("chats", "log")?).filter_map(|n| n.parse().ok()).collect();
        names.extend(numbers.keys());
        for c in names {
            let (mut chat, whole) = Chat::load(c, &mut store, &mut *rng)?;
            // Not all of what this device wrote is there: it goes on behind any number it can
            // have used.
            let used = numbers.get(&c).copied().unwrap_or(0);
            if !whole || chat.last_number(&id.keys.id()) + NUMBERS < used {
                chat.skip_to(used);
            }
            if let Some(g) = groups.get(&c) {
                chat.begin(Group::begins(g));
            }
            chats.insert(c, chat);
        }
        // The item is written before the conversation: without its message it is nothing.
        for i in out.values().filter(|i| i.msgs.as_ref().is_some_and(|(c, m)| chats.get(c).is_none_or(|c: &Chat| m.iter().any(|m| c.record(m).is_none())))).map(|i| i.id).collect::<Vec<_>>() {
            out.remove(&i);
            store.remove(&format!("out/{}.bin", hex(&i)))?;
        }
        let removed_here = id.me.card().device(&id.keys.id()).is_none();
        let boards = store.all("study")?.into_iter().map(|(_, f)| f).collect();
        let events = store.damaged.drain(..).map(|file| Event::Damaged { file }).collect();
        let mut f = Friends {
            store,
            _lock: lock,
            rng,
            id,
            removed_here,
            renewed: BTreeMap::new(),
            offered: BTreeMap::new(),
            told_off: BTreeMap::new(),
            settings,
            friends,
            removed,
            forget,
            former,
            groups,
            left,
            withdrawn,
            numbers,
            wanted,
            age,
            age_kept: age,
            looked: false,
            going: BTreeSet::new(),
            chats,
            boards: BTreeMap::new(),
            boards_due: BTreeMap::new(),
            codes,
            pending,
            out,
            receipts: BTreeMap::new(),
            signals: vec![],
            tickets: HashMap::new(),
            next_ticket: 1,
            held_as: HashMap::new(),
            seen: HashMap::new(),
            pieces: Pieces::default(),
            boxes: None,
            bye: None,
            clock: Clock::default(),
            quotas: BTreeMap::new(),
            events,
        };
        f.hide();
        f.load_boards(boards);
        Ok(f)
    }

    // --- small helpers ---

    fn me(&self) -> PersonId {
        self.id.me.card().person
    }
    fn device(&self) -> DeviceId {
        self.id.keys.id()
    }
    fn new_id(&mut self) -> ItemId {
        random(&mut *self.rng)
    }
    fn others(&self) -> Vec<Who> {
        let me = self.device();
        self.id.me.card().devices.iter().filter(|d| d.id != me).map(|d| Who::Device(d.id)).collect()
    }
    /// (These: what couldn't be read again doesn't count here either, and the last good state does.)
    fn save_me(&mut self) -> Result<()> {
        match self.store.keep("me.bin", &self.id) {
            Ok(again) => self.id.split.retain(|d, _| again.split.contains_key(d)),
            Err(Error::Io(e)) => return Err(Error::Io(e)),
            Err(e) => {
                if let Some(old) = self.store.kept::<Identity>("me.bin")? {
                    self.id = old;
                }
                self.boxes = None;
                return Err(e);
            }
        }
        Ok(())
    }
    /// Writes one, or gives back what counts instead.
    fn save_kept<T: Whole>(store: &mut Store, name: &str, v: Option<&T>) -> std::result::Result<(), (Error, Option<T>)> {
        match v {
            Some(v) => match store.keep(name, v) {
                Ok(_) => Ok(()),
                Err(e) => Err((e, store.kept(name).unwrap_or_default())),
            },
            None => store.remove_kept(name).map_err(|e| (e, None)),
        }
    }
    fn back<K: Ord + Copy, T>(all: &mut BTreeMap<K, T>, k: &K, r: std::result::Result<(), (Error, Option<T>)>) -> Result<()> {
        let Err((e, old)) = r else { return Ok(()) };
        // (If the disk is full, what is here still counts, as long as n0te runs.)
        if !matches!(e, Error::Io(_)) {
            match old {
                Some(old) => all.insert(*k, old),
                None => all.remove(k),
            };
        }
        Err(e)
    }
    fn save_friend(&mut self, p: &PersonId) -> Result<()> {
        self.boxes = None;
        let name = format!("friends/{p}.bin");
        let r = Self::save_kept(&mut self.store, &name, self.friends.get(p));
        Self::back(&mut self.friends, p, r)
    }
    fn save_group(&mut self, g: &ChatId) -> Result<()> {
        self.boxes = None;
        let r = Self::save_kept(&mut self.store, &format!("groups/{g}.bin"), self.groups.get(g));
        Self::back(&mut self.groups, g, r)
    }
    fn save_pending(&mut self, p: &PersonId) -> Result<()> {
        self.boxes = None;
        let r = Self::save_kept(&mut self.store, &format!("pending/{p}.bin"), self.pending.get(p));
        Self::back(&mut self.pending, p, r)
    }
    fn save_chat(&mut self, c: &ChatId) -> Result<()> {
        match self.chats.get_mut(c) {
            Some(x) => x.save(&self.store, &mut *self.rng),
            None => Ok(()),
        }
    }
    fn save_item(&self, i: &Item) -> Result<()> {
        if i.receipt { self.store.put(&format!("out/{}.bin", hex(&i.id)), i) } else { Ok(()) }
    }
    fn drop_item(&mut self, id: &ItemId) {
        if let Some(i) = self.out.remove(id) {
            let _ = self.store.remove(&format!("out/{}.bin", hex(id)));
            // Nobody needs to know any more where it lies.
            if let Some(t) = i.told_by {
                self.drop_item(&t);
            }
        }
    }
    fn drop_items(&mut self, f: impl Fn(&Item) -> bool) {
        let ids: Vec<ItemId> = self.out.values().filter(|i| f(i)).map(|i| i.id).collect();
        ids.iter().for_each(|i| self.drop_item(i));
    }

    /// Puts an item on its way.
    fn enqueue(&mut self, mut item: Item) -> Result<()> {
        if item.to.is_empty() {
            return Ok(());
        }
        (item.born, item.last) = (self.age.age, 0);
        if let Some(r) = item.replace.clone() {
            self.drop_items(|i| i.rel == item.rel && i.replace.as_ref() == Some(&r));
        }
        self.save_item(&item)?;
        self.out.insert(item.id, item);
        Ok(())
    }

    /// Other messages in an item. It becomes a new one: a receipt for the old one, which may be
    /// on its way already, says nothing about what is new in it.
    fn change_item(&mut self, id: &ItemId, change: impl FnOnce(&mut Vec<MsgId>)) -> Result<()> {
        let Some(mut i) = self.out.get(id).cloned() else { return Ok(()) };
        (i.id, i.told_by, i.tries) = (self.new_id(), None, BTreeMap::new());
        i.to.iter_mut().for_each(|t| t.stored = None);
        change(&mut i.msgs.as_mut().ok_or(Error::Unknown)?.1);
        self.enqueue(i)?;
        self.drop_item(id);
        Ok(())
    }

    /// Items that bring one of these messages of a conversation. (Numbers count anew in each.)
    fn items_with(&self, chat: &ChatId, any: impl Fn(&MsgId) -> bool) -> Vec<ItemId> {
        self.out.values().filter(|i| i.msgs.as_ref().is_some_and(|(c, v)| c == chat && v.iter().any(&any))).map(|i| i.id).collect()
    }

    fn post(&mut self, rel: Rel, to: Vec<Who>, kind: u16, data: Vec<u8>, replace: Option<&str>, now: Millis) -> Result<()> {
        let mut i = Item::new(self.new_id(), rel, to, kind, data, now);
        i.replace = replace.map(str::to_string);
        // Who doesn't hear of a lost device or a group's new secret goes on writing to the wrong
        // ones, or can't read any more: that is tried until it is confirmed. (Each has a name, so
        // there is one of a kind at most.)
        if i.replace.is_some() && matches!(kind, CARD | GROUP | GROUP_OUT | OWN) {
            i.life = Item::KEEPS;
        }
        if kind == CARD {
            i.mark = self.id.me.cards().mark();
        }
        self.enqueue(i)
    }

    fn tick(&mut self, now: Millis) {
        self.age.step(now, &mut self.clock);
        let kept = &self.age_kept;
        if self.age.age - kept.age > HOUR || kept.at == 0 || self.age.sure.is_some() != kept.sure.is_some() {
            self.age_kept = self.age;
            let _ = self.store.put("age.bin", &self.age);
        }
    }

    /// Who is blocked isn't shown in common groups either.
    fn hide(&mut self) {
        let who: BTreeSet<PersonId> = self.friends.iter().filter(|(_, f)| f.blocked).map(|(p, _)| *p).collect();
        self.chats.values_mut().for_each(|c| c.hidden = who.clone());
    }

    /// Someone's list or a group changed: what wasn't believed may be now.
    fn forgive(&mut self) {
        self.chats.values_mut().for_each(|c| c.refused.clear());
    }

    /// Devices were taken off someone's list: remembers how far they had written until now.
    /// Whatever they sign from then on, others may bring in good faith.
    fn close(&mut self, p: &PersonId, before: &Card) -> Result<()> {
        let me = self.me();
        for (id, c) in &mut self.chats {
            let group = self.groups.get(id);
            let theirs = *p == me || pair(&me, p) == id.0 || group.is_some_and(|g| g.member(p).is_some());
            let now = if *p == me { Some(self.id.me.card()) } else { self.friends.get(p).map(Friend::card).or_else(|| group.and_then(|g| g.card(p))) };
            let Some(now) = now.filter(|_| theirs) else { continue };
            for d in before.devices.iter().filter(|d| now.device(&d.id).is_none()) {
                let top = c.have().top(&d.id);
                c.known.closed.entry(d.id).or_insert(top);
                c.touch();
            }
            c.save(&self.store, &mut *self.rng)?;
        }
        Ok(())
    }

    /// The best card known of a person: their own as a friend before a group's list.
    fn card_of(&self, p: &PersonId, group: Option<&ChatId>) -> Option<&Card> {
        if *p == self.me() {
            return Some(self.id.me.card());
        }
        if let Some(f) = self.friends.get(p) {
            return Some(f.card());
        }
        match group {
            Some(g) => self.groups.get(g)?.card(p),
            None => self.groups.values().filter(|g| g.active()).filter_map(|g| g.card(p)).max_by_key(|c| (c.gone.len(), c.counter)),
        }
    }

    fn blocked(&self, p: &PersonId) -> bool {
        self.friends.get(p).is_some_and(|f| f.blocked)
    }

    fn active(&self, p: &PersonId) -> Option<&Friend> {
        self.friends.get(p).filter(|f| !f.blocked)
    }
}

// --- the own person -----------------------------------------------------------------------------

impl Friends {
    pub fn my_card(&self) -> &Card {
        self.id.me.card()
    }
    pub fn my_device(&self) -> DeviceId {
        self.device()
    }
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Whoever switches relays off is still announced as gone there, once: friends would go on
    /// putting things where nobody looks. After that nothing goes to a relay.
    pub fn set_settings(&mut self, mut s: Settings, now: Millis) -> Result<()> {
        if s.relay_list.len() > MAX_HINTS || s.relay_list.iter().any(|h| h.len() > MAX_HINT) {
            return Err(Error::TooMany);
        }
        s.rev = now.max(self.settings.rev + 1);
        if self.settings.relays && !s.relays {
            self.bye = Some(now);
        }
        self.settings = s;
        self.store.put("settings.bin", &self.settings)?;
        let own = Own { settings: Some(self.settings.clone()), ..Own::default() };
        self.tell_own(own, "settings", now)
    }

    /// Where friends can deliver (relays this person reads); they are told. It is on the card, one
    /// for all own devices: the one that says something new here last counts. Saying the same again
    /// changes nothing, so two devices that see it differently don't go on answering each other.
    pub fn set_hints(&mut self, hints: Vec<String>, now: Millis) -> Result<()> {
        if hints.len() > MAX_HINTS || hints.iter().any(|h| h.len() > MAX_HINT) {
            return Err(Error::TooMany);
        }
        if hints == self.id.hints || self.removed_here {
            return Ok(());
        }
        self.id.hints = hints.clone();
        if self.my_card().hints == hints { self.save_me() } else { self.change_face(now, |c| c.hints = hints) }
    }

    pub fn set_name(&mut self, name: &str, colour: u32, now: Millis) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error::Empty);
        }
        self.change_face(now, |c| {
            c.name = name.into();
            c.colour = colour;
        })
    }

    fn change_face(&mut self, now: Millis, f: impl FnOnce(&mut Card)) -> Result<()> {
        self.change_card(now, |me, key| me.face(key, f))
    }

    fn change_card(&mut self, now: Millis, f: impl FnOnce(&mut Me, &Secret) -> Result<()>) -> Result<()> {
        if self.removed_here {
            return Err(Error::NotAllowed);
        }
        let (key, before) = (self.id.keys.sign.clone(), self.my_card().clone());
        f(&mut self.id.me, &key)?;
        self.save_me()?;
        let me = self.me();
        self.close(&me, &before)?;
        self.boxes = None;
        self.adopt_all(now)?;
        self.tell_card(now)?;
        self.events.push_back(Event::Me);
        Ok(())
    }

    /// The card to every friend, group and own device.
    fn tell_card(&mut self, now: Millis) -> Result<()> {
        for p in self.friends.iter().filter(|(_, f)| !f.blocked).map(|(p, _)| *p).collect::<Vec<_>>() {
            self.post(Rel::Friend(p), vec![Who::Person(p)], CARD, self.card_news(), Some("card"), now)?;
        }
        for g in self.groups.keys().copied().collect::<Vec<_>>() {
            self.tell_mates(&g, now)?;
        }
        self.tell_own(self.own_cards(), "card", now)
    }

    fn card_news(&self) -> Vec<u8> {
        enc(&CardNews { cards: self.id.me.cards().clone() })
    }

    /// The card to the members of a group who aren't friends.
    fn tell_mates(&mut self, g: &ChatId, now: Millis) -> Result<()> {
        let to = self.mates(g).into_iter().filter(|p| !self.friends.contains_key(p)).map(Who::Person).collect();
        self.post(Rel::Group(*g), to, CARD, self.card_news(), Some("card"), now)
    }

    /// Once after the start: whoever hasn't confirmed the own card and isn't about to get it (the
    /// program stopped in between) gets it now.
    fn look(&mut self, now: Millis) -> Result<()> {
        if std::mem::replace(&mut self.looked, true) {
            return Ok(());
        }
        let mark = self.id.me.cards().mark();
        // (Stopped after the last "Die Wörter stimmen", before it was written down.)
        for p in self.pending.iter().filter(|(_, p)| p.mine && p.theirs).map(|(k, _)| *k).collect::<Vec<_>>() {
            self.complete(&p, now)?;
        }
        let known: Vec<PersonId> = self.friends.iter().filter(|(_, f)| f.blocked || f.heard == mark).map(|(p, _)| *p).collect();
        for p in self.friends.keys().copied().filter(|p| !known.contains(p)).collect::<Vec<_>>() {
            if !self.out.values().any(|i| i.kind == CARD && i.rel == Rel::Friend(p) && i.mark == mark) {
                self.post(Rel::Friend(p), vec![Who::Person(p)], CARD, self.card_news(), Some("card"), now)?;
            }
        }
        let me = self.me();
        let ids = |c: &Card| c.devices.iter().map(|d| d.id).collect::<BTreeSet<_>>();
        let mine = ids(self.my_card());
        for g in self.groups.values().filter(|g| g.active() && g.member(&me).is_some_and(|m| ids(m.cards.card()) != mine)).map(|g| g.state.id).collect::<Vec<_>>() {
            self.tell_mates(&g, now)?;
        }
        // (Stopped before a member's new devices were on the list of a group led here.)
        let old = |g: &&Group| g.active() && g.state.founder == me && g.state.members.iter().any(|m| g.has(&m.person) && self.card_of(&m.person, Some(&g.state.id)).is_some_and(|c| ids(c) != ids(m.cards.card())));
        for g in self.groups.values().filter(old).map(|g| g.state.id).collect::<Vec<_>>() {
            self.renewed.entry(g).or_insert((0, true));
        }
        Ok(())
    }

    /// For "Gerät entfernt": which friends know the own card as it is now. Until they do, they go
    /// on writing to a device that was taken off. (Heard means: one of their devices has.)
    pub fn heard(&self) -> Vec<(PersonId, bool)> {
        let mark = self.id.me.cards().mark();
        self.friends.iter().filter(|(_, f)| !f.blocked).map(|(p, f)| (*p, f.heard == mark)).collect()
    }
    /// The same for the other own devices: which of them have shown that they know the list as it
    /// is here.
    pub fn devices_heard(&self) -> Vec<(DeviceId, bool)> {
        let (mark, me) = (self.id.me.cards().mark(), self.device());
        self.my_card().devices.iter().filter(|d| d.id != me).map(|d| (d.id, self.id.shown.get(&d.id) == Some(&mark))).collect()
    }

    fn tell_own(&mut self, own: Own, name: &str, now: Millis) -> Result<()> {
        let to = self.others();
        self.post(Rel::Own, to, OWN, enc(&own), Some(name), now)
    }

    fn bundle(&self, recovery: Option<Secret>, chats: bool) -> Bundle {
        Bundle {
            secret: self.id.me.secret.clone(),
            own: self.own_all(),
            recovery,
            chats: if chats { self.chats.iter().map(|(id, c)| (*id, c.pack())).collect() } else { vec![] },
        }
    }

    fn own_all(&self) -> Own {
        Own {
            cards: Some(self.id.me.cards().clone()),
            refused: self.id.me.list.refused().clone(),
            friends: self.friends.iter().map(|(p, f)| (*p, f.clone())).collect(),
            removed: self.removed.iter().map(|(p, r)| (*p, *r)).collect(),
            forget: self.forget.iter().copied().collect(),
            groups: self.groups.values().cloned().collect(),
            settings: Some(self.settings.clone()),
            left: self.left.iter().map(|(g, e)| (*g, *e)).collect(),
            studies: self.own_boards(),
        }
    }

    /// Who the own devices are, as this one sees it.
    fn own_cards(&self) -> Own {
        Own { cards: Some(self.id.me.cards().clone()), refused: self.id.me.list.refused().clone(), ..Own::default() }
    }

    /// Whether an own device that was reached there is off the list. It may be the lost one that asks
    /// to come back with a new key: only the person can say whether it is, on the device that would
    /// put it on the list. (Somebody who changed their n0te comes from another endpoint. And not
    /// every device that was off long ago is still known.)
    pub fn had_endpoint(&self, e: &Endpoint) -> bool {
        self.id.me.cards().had_endpoint(e)
    }

    /// Which own device took this one off, only for a sentence like "Handy hat Laptop entfernt". Nobody
    /// if it went with another one, or by a vault's key, or if that isn't known any more. If several
    /// did, one that is still on the list.
    pub fn removed_by(&self, d: &DeviceId) -> Option<Device> {
        self.id.me.cards().removed_by(d)
    }

    /// Puts a new device on the list, by the person's word on this device: never only because some
    /// other device asks, for whoever hasn't heard yet that one is lost would sign for it. The answer
    /// holds the person's secret key and all of this device's friends and conversations: only over
    /// the encrypted pairing connection, and only to `from`, the one that is at its other end.
    pub fn add_device(&mut self, entry: &[u8], from: &Endpoint, now: Millis) -> Result<Vec<u8>> {
        let new = read_entry(entry)?;
        new.check()?;
        let d = &new.device;
        // (Every friend knows the entries of the devices on the list: they prove nothing.)
        if d.endpoint != *from || self.my_card().device(&d.id).is_some_and(|x| x.endpoint != *from) {
            return Err(Error::NotAllowed);
        }
        if d.endpoint == self.id.endpoint {
            return Err(Error::Yourself);
        }
        if self.my_card().devices.iter().any(|x| x.id == d.id) {
            return Ok(self.bundle(None, true).write());
        }
        // The same device again (n0te installed anew there): its old entry goes. (It wasn't lost:
        // nothing else goes with it but the vault keys, as always.)
        self.change_card(now, |me, key| {
            let all: Vec<DeviceId> = me.card().devices.iter().map(|x| x.id).collect();
            for old in me.card().devices.iter().filter(|x| x.endpoint == new.device.endpoint).map(|x| x.id).collect::<Vec<_>>() {
                me.take_off(key, &old, &all, &[])?;
            }
            me.add(key, new)
        })?;
        Ok(self.bundle(None, true).write())
    }

    /// The other side of [`Friends::add_device`].
    pub fn join(dir: &Path, new: NewDevice, bundle: &[u8], rng: Box<dyn Random>) -> Result<Friends> {
        let b = Bundle::read(bundle)?;
        let cards = Cards::meet(b.own.cards.clone().ok_or(Error::Unreadable)?)?;
        if cards.card().person.0 != sign_public(&b.secret) || cards.card().device(&new.keys.id()).is_none() {
            return Err(Error::Forged);
        }
        let me = Me::from(b.secret.clone(), cards);
        let before = Store::files(dir);
        Self::start(dir, Identity::new(new.keys, new.endpoint, me), rng, true)?.filled(b, &before)
    }

    /// All of it or nothing: a half-filled folder doesn't count as this person's.
    fn filled(mut self, b: Bundle, before: &BTreeSet<PathBuf>) -> Result<Friends> {
        match self.fill(b) {
            Ok(()) => Ok(self),
            Err(e) => {
                self.store.clear(before);
                Err(e)
            }
        }
    }

    fn fill(&mut self, b: Bundle) -> Result<()> {
        self.take_own(b.own, None, None)?;
        for (id, bytes) in b.chats {
            self.chat_mut(&id).unpack(&bytes)?;
            self.save_chat(&id)?;
        }
        self.events.clear();
        Ok(())
    }

    /// Own devices that go too when this one is taken off, unless the person says that they have
    /// them: it put them on the list (or they are on it only by its word). Whoever finds a device
    /// can add others with it. "Diese Geräte kamen über das verlorene dazu. Welche hast du?"
    ///
    /// And those that are off already only because it said so: they aren't on [`Friends::my_card`].
    /// To be shown apart ("Wurde schon entfernt. Nur ankreuzen, wenn du es in der Hand hast") and
    /// never ticked beforehand: one of them may be another lost one. Eight of these at most.
    pub fn brought_by(&self, d: &DeviceId) -> Vec<Device> {
        self.id.me.brought(d, &self.device())
    }

    /// Takes a device off the list ("Gerät verloren"): friends are told, nothing is sealed to it
    /// any more, and it is not believed any more. `keep`: those of [`Friends::brought_by`] that
    /// the person has; the others go too, for good. Groups this person founded get new secrets,
    /// and a new vault is due.
    pub fn remove_device(&mut self, d: &DeviceId, keep: &[DeviceId], now: Millis) -> Result<()> {
        self.my_card().device(d).ok_or(Error::Unknown)?;
        if *d == self.device() {
            return Err(Error::NotAllowed);
        }
        let before = self.my_card().devices.clone();
        self.change_card(now, |me, key| me.take_off(key, d, keep, &[]))?;
        self.id.recovery = None;
        self.save_me()?;
        self.drop_done_devices()?;
        let gone = before.into_iter().filter(|x| self.my_card().device(&x.id).is_none()).collect();
        self.tell_off(gone, now)?;
        self.renew_with(&self.me(), now)
    }

    /// Own devices that were taken off are told so (only that): one that isn't lost can then say
    /// that it is the person's ([`Friends::settle_devices`]).
    fn tell_off(&mut self, who: Vec<Device>, now: Millis) -> Result<()> {
        for d in who {
            let own = self.own_cards();
            let mut i = Item::new(self.new_id(), Rel::Own, vec![Who::Device(d.id)], OWN, enc(&own), now);
            let mut there: Vec<(Millis, ItemId)> = self.out.values().filter(|i| i.replace.as_ref().is_some_and(|r| r.starts_with("off "))).map(|i| (i.created, i.id)).collect();
            there.sort();
            for (_, old) in there.iter().take(there.len().saturating_sub(MAX_TOLD - 1)) {
                self.drop_item(old);
            }
            i.replace = Some(format!("off {}", d.id));
            i.devices = vec![d];
            self.enqueue(i)?;
        }
        Ok(())
    }

    /// A new list and secret for every group this person leads and `p` is in.
    fn renew_with(&mut self, p: &PersonId, now: Millis) -> Result<()> {
        let me = self.me();
        for g in self.groups.values().filter(|g| g.state.founder == me && g.active() && g.has(p)).map(|g| g.state.id).collect::<Vec<_>>() {
            self.renew(&g, now, |_| ())?;
        }
        Ok(())
    }

    /// Whether this device was taken off the list ([`Event::RemovedHere`]): then nothing goes out or
    /// comes in, until the person says that it is theirs ([`Friends::settle_devices`]).
    pub fn is_removed(&self) -> bool {
        self.removed_here
    }

    /// Whether the own devices agree, as far as is known here ([`Event::DevicesUnclear`]). If not (or
    /// if this one was taken off): every device it is about, to ask "Welche davon gehören dir?".
    /// Empty: all is well.
    pub fn devices_in_question(&self) -> Vec<Device> {
        let me = &self.id.me;
        let mut who: BTreeSet<DeviceId> = me.clash().into_iter().chain(self.id.split.iter().flat_map(|(d, (about, _))| about.iter().chain([d])).copied()).collect();
        if who.is_empty() && !self.removed_here {
            return vec![];
        }
        who.extend(self.my_card().devices.iter().map(|d| d.id));
        who.insert(self.device());
        who.iter().filter_map(|d| me.cards().entry(d).or_else(|| self.id.split.values().find_map(|(_, c)| c.entry(d)))).collect()
    }

    /// "Diese Geräte gehören mir": the person's own word, on this device, after
    /// [`Event::DevicesUnclear`] or [`Event::RemovedHere`]. This one always belongs to them. What
    /// took one of these off doesn't count here any more, everybody else is off. The other own
    /// devices can't know who said it: those that were in doubt too are asked there as well. And
    /// friends who heard of both sides go on in doubt until words are compared again.
    pub fn settle_devices(&mut self, mine: &[DeviceId], now: Millis) -> Result<()> {
        let (key, before) = (self.id.keys.sign.clone(), self.my_card().clone());
        let said: Vec<Cards> = self.id.split.values().map(|(_, c)| c.clone()).collect();
        self.id.me.settle(&key, mine, &said)?;
        self.id.recovery = None;
        self.id.split.clear();
        self.removed_here = false;
        self.save_me()?;
        self.boxes = None;
        let me = self.me();
        self.close(&me, &before)?;
        self.forgive();
        self.drop_done_devices()?;
        self.tell_card(now)?;
        self.events.push_back(Event::Me);
        self.renew_with(&me, now)
    }

    /// The same because of somebody else's devices. They may change them as often as they like: then
    /// it is collected, or one member could keep a whole group busy.
    fn renew_soon(&mut self, p: &PersonId, now: Millis) -> Result<()> {
        for (g, _) in self.led_with(p) {
            match self.renewed.get(&g) {
                Some((last, _)) if now.abs_diff(*last) < RENEW_PAUSE => {
                    let last = *last;
                    self.renewed.insert(g, (last, true));
                }
                _ => {
                    self.renewed.insert(g, (now, false));
                    self.renew(&g, now, |_| ())?;
                }
            }
        }
        Ok(())
    }
    fn renew_due(&mut self, now: Millis) -> Result<()> {
        for g in self.renewed.iter().filter(|(_, (last, due))| *due && now.abs_diff(*last) >= RENEW_PAUSE).map(|(g, _)| *g).collect::<Vec<_>>() {
            self.renewed.insert(g, (now, false));
            if self.groups.get(&g).is_some_and(|x| x.active() && x.state.founder == self.me()) {
                self.renew(&g, now, |_| ())?;
            }
        }
        Ok(())
    }

    /// Items for own devices that are gone.
    fn drop_done_devices(&mut self) -> Result<()> {
        // One that is theirs after all must not hear later that it is off.
        let told = |i: &Item| i.replace.as_ref().is_some_and(|r| r.starts_with("off ")) && i.devices.iter().any(|d| self.my_card().device(&d.id).is_some());
        for id in self.out.values().filter(|i| told(i)).map(|i| i.id).collect::<Vec<_>>() {
            self.drop_item(&id);
        }
        let own: Vec<Who> = self.others();
        for id in self.out.values().filter(|i| i.rel == Rel::Own && i.devices.is_empty()).map(|i| i.id).collect::<Vec<_>>() {
            let i = self.out.get_mut(&id).expect("listed");
            i.to.retain(|t| own.contains(&t.who));
            if !i.open() {
                self.drop_item(&id);
            }
        }
        Ok(())
    }

    /// Everything for the cloud vault. The caller encrypts it. In it is a recovery key that may
    /// sign the next card after every device is lost; friends learn its public half with the first
    /// vault, later ones hold the same key, so it does no harm if one never reaches the cloud.
    /// Say so with [`Friends::vault_stored`] when one did.
    ///
    /// **Nobody who is off the list may be able to read what lies there**: whoever can is this
    /// person, whatever the list says ([`Friends::restore`]). A lost device often still knows the
    /// cloud's key and is signed in there, so both have to be new after a removal, or the vault stays
    /// away from the cloud.
    ///
    /// The key is worth as much as a device on the list, no more: this device knows it too, so
    /// whoever has the device has the key. [`Friends::remove_device`] makes it worthless; then a
    /// new vault is due ([`Friends::vault_due`]).
    pub fn vault(&mut self, chats: bool, now: Millis) -> Result<Vec<u8>> {
        if self.vault_due() {
            let key = Secret::new(&mut *self.rng);
            let public = sign_public(&key);
            self.change_card(now, |me, key| me.add_key(key, public))?;
            self.id.recovery = Some(key);
            self.save_me()?;
        }
        Ok(self.bundle(self.id.recovery.clone(), chats).write())
    }

    /// What lies in the cloud, before it is opened or replaced: [`Error::Newer`] if another own
    /// device has a newer n0te and wrote what this one doesn't know. Then this one leaves it alone.
    pub fn check_vault(vault: &[u8]) -> Result<()> {
        Cards::meet(Bundle::read(vault)?.own.cards.ok_or(Error::Unreadable)?).map(drop)
    }

    /// Whether the vault in the cloud is worth nothing (there is none yet, or a device was taken
    /// off since). New friends and groups are another reason to make one.
    pub fn vault_due(&self) -> bool {
        self.id.recovery.as_ref().is_none_or(|k| !self.my_card().recovery.contains(&sign_public(k)))
    }

    /// The last [`Friends::vault`] is safe in the cloud: the key this person came back with, which
    /// the lost devices knew, goes now.
    pub fn vault_stored(&mut self, now: Millis) -> Result<()> {
        let old = self.id.retire.iter().find(|k| self.my_card().recovery.contains(*k)).map(|k| DeviceId(*k));
        let (false, Some(old)) = (self.vault_due(), old) else { return Ok(()) };
        let new = sign_public(self.id.recovery.as_ref().expect("not due"));
        self.change_card(now, |me, key| {
            let all: Vec<DeviceId> = me.card().devices.iter().map(|d| d.id).collect();
            me.take_off(key, &old, &all, &[new])
        })?;
        self.id.retire.clear();
        self.save_me()
    }

    /// The person back from the vault, on a new device, after **all** devices were lost: they are
    /// off the list (one that turns up again says [`Event::RemovedHere`]). With one of them still
    /// at hand, pair it instead ([`Friends::add_device`]). No rule stops somebody else who has a
    /// valid vault from doing this: see [`Friends::vault`].
    pub fn restore(dir: &Path, vault: &[u8], endpoint: Endpoint, device: &str, now: Millis, mut rng: Box<dyn Random>) -> Result<Friends> {
        let b = Bundle::read(vault)?;
        let mut me = Me::from(b.secret.clone(), Cards::meet(b.own.cards.clone().ok_or(Error::Unreadable)?)?);
        if me.card().person.0 != sign_public(&me.secret) {
            return Err(Error::Forged);
        }
        let keys = DeviceKeys::new(&mut *rng);
        let entry = keys.entry(endpoint, device, now);
        let key = b.recovery.clone().ok_or(Error::Unreadable)?;
        let before = me.card().devices.clone();
        me.restore(&key, entry)?;
        let cards = me.cards().clone();
        let mut id = Identity::new(keys, endpoint, me);
        // It stays until the next vault is safe: this device may be lost before.
        id.retire = vec![sign_public(&key)];
        let (studies, files) = (b.own.studies.clone(), Store::files(dir));
        let mut f = Self::start(dir, id, rng, true)?.filled(Bundle { own: Own { cards: Some(cards), ..b.own }, ..b }, &files)?;
        f.bring_back(studies, now)?;
        f.tell_card(now)?;
        f.tell_off(before, now)?;
        let mine = f.me();
        for g in f.groups.values().filter(|g| g.state.founder == mine && g.active()).map(|g| g.state.id).collect::<Vec<_>>() {
            f.renew(&g, now, |s| s.epoch += RESTORE_LEAP)?;
        }
        Ok(f)
    }
}

// --- becoming friends ---------------------------------------------------------------------------

/// How long a code answers, and how long someone who has asked is remembered, in days n0te ran.
/// (A confirmed one longer: the other side may be away.)
const CODE_LIFE: Millis = (CODE_DAYS + 1) * DAY;
/// At least this long between two lists that somebody else's devices are the reason for.
/// So many invitations that were taken back are remembered.
const WITHDRAWN: usize = 200;
const RENEW_PAUSE: Millis = 5 * MINUTE;
const CONFIRMED_LIFE: Millis = 31 * DAY;

impl Friends {
    /// A new code to show or send ([`Code::parse`] reads it), good for seven days and one person.
    pub fn make_code(&mut self, now: Millis) -> Result<String> {
        let (eph, nonce) = (Secret::new(&mut *self.rng), random(&mut *self.rng));
        let body = CodeBody {
            id: random(&mut *self.rng),
            cards: self.id.me.cards().short(),
            maker: self.device(),
            secret: Secret::new(&mut *self.rng),
            eph: seal_public(&eph),
            commit: commit(&nonce, &self.me()),
            expires: code_until(now),
        };
        let id = body.id;
        let (code, link) = Code::make(body, &self.id.keys.sign);
        let own = OwnCode { bytes: code.bytes, eph, nonce, used: None, born: self.age.age };
        self.store.put(&format!("codes/{}.bin", hex(&id)), &own)?;
        self.codes.insert(id, own);
        self.boxes = None;
        // Not a drawer full of old ones.
        while self.codes.len() > 20 {
            let Some(old) = self.codes.iter().filter(|(k, _)| **k != id).min_by_key(|(_, c)| c.born).map(|(k, _)| *k) else { break };
            self.drop_code(&old);
        }
        Ok(link)
    }

    fn drop_code(&mut self, id: &[u8; 16]) {
        self.codes.remove(id);
        self.boxes = None;
        let _ = self.store.remove(&format!("codes/{}.bin", hex(id)));
    }

    /// Asks the person whose code this is. Their name can be shown already (it is in the code).
    /// Also for someone who is a friend: comparing words again settles which devices are theirs.
    pub fn add_friend(&mut self, code: &Code, now: Millis) -> Result<PersonId> {
        let person = code.person();
        if self.removed_here {
            return Err(Error::NotAllowed);
        }
        if person == self.me() {
            return Err(Error::Yourself);
        }
        if self.blocked(&person) {
            return Err(Error::Blocked);
        }
        // A day's grace for clocks that are a little off.
        if now > code.expires().saturating_add(DAY) {
            return Err(Error::Expired);
        }
        if !self.friends.contains_key(&person) && self.friends.len() + self.pending.len() >= MAX_FRIENDS {
            return Err(Error::TooMany);
        }
        let eph = Secret::new(&mut *self.rng);
        let request = enc(&Request { code: code.body.id, cards: self.id.me.cards().short(), asker: self.device(), eph: seal_public(&eph), nonce: random(&mut *self.rng) });
        self.forget_pending(&person)?;
        self.pending.insert(
            person,
            Pending {
                cards: code.body.cards.clone(),
                device: code.body.maker,
                code: code.body.clone(),
                code_bytes: code.bytes.clone(),
                asked: Some(Asked { request: request.clone(), eph }),
                root: None,
                words: None,
                mine: false,
                theirs: false,
                born: self.age.age,
                last: 0,
            },
        );
        self.save_pending(&person)?;
        self.post(Rel::Code(person), vec![Who::Device(code.body.maker)], REQUEST, request, Some("request"), now)?;
        Ok(person)
    }

    fn forget_pending(&mut self, p: &PersonId) -> Result<()> {
        self.drop_items(|i| i.rel == Rel::Code(*p) || i.rel == Rel::Root(*p));
        self.pending.remove(p);
        self.save_pending(p)
    }

    pub fn pending(&self) -> Vec<PendingInfo> {
        self.pending
            .iter()
            .map(|(id, p)| PendingInfo {
                person: *id,
                name: p.cards.card().name.clone(),
                asked: p.asked.is_some(),
                words: p.words.clone(),
                confirmed: p.mine,
                confirmed_there: p.theirs,
                again: self.friends.contains_key(id),
            })
            .collect()
    }

    /// "Die Wörter stimmen."
    pub fn confirm(&mut self, person: &PersonId, now: Millis) -> Result<()> {
        let p = self.pending.get(person).ok_or(Error::Unknown)?;
        if p.root.is_none() || self.removed_here {
            return Err(Error::NotAllowed);
        }
        if !p.mine {
            let to = vec![Who::Device(p.device)];
            self.post(Rel::Root(*person), to, CONFIRM, vec![], Some("confirm"), now)?;
        }
        let p = self.pending.get_mut(person).expect("just there");
        (p.mine, p.born, p.last) = (true, self.age.age, 0);
        self.save_pending(person)?;
        self.complete(person, now)
    }

    /// "Nein", or the words differ. The other side isn't told.
    pub fn decline(&mut self, person: &PersonId) -> Result<()> {
        if let Some(p) = self.pending.get(person).filter(|p| p.asked.is_none()) {
            let id = p.code.id;
            self.drop_code(&id);
        }
        self.forget_pending(person)
    }

    fn complete(&mut self, person: &PersonId, now: Millis) -> Result<()> {
        if !self.pending.get(person).is_some_and(|p| p.mine && p.theirs) {
            return Ok(());
        }
        let p = self.pending.remove(person).expect("checked");
        let me = self.me();
        // The own card they have seen: in our code, or in the request that answered theirs.
        let seen = match &p.asked {
            Some(a) => dec::<Request>(&a.request).and_then(|r| Cards::meet(r.cards)),
            None => Ok(p.code.cards.clone()),
        };
        let old = self.friends.get(person).cloned();
        // The words settle who they are: the card they were compared with counts, and what was
        // heard before only where it follows from it and still has that device.
        let mut trust = Trust::new(p.cards);
        if let Some(o) = &old {
            trust = trust.settled(&o.trust, &p.device);
        }
        let rev = now.max(old.as_ref().map_or(0, |o| o.rev + 1)).max(self.removed.get(person).map_or(0, |r| r + 1));
        let friend = Friend {
            trust,
            root: p.root.expect("both confirmed"),
            blocked: false,
            rules: old.as_ref().map(|o| o.rules.clone()).unwrap_or_default(),
            since: old.as_ref().map_or(now, |o| o.since),
            compared: now.max(old.as_ref().map_or(0, |o| o.compared + 1)),
            rev,
            heard: seen.map_or([0; 32], |c| c.mark()),
            doubts_us: false,
        };
        // (Written before the pending one goes: if the program stops here, it completes again.)
        let heard = friend.heard;
        let before = self.card_of(person, None).cloned();
        self.friends.insert(*person, friend);
        self.save_friend(person)?;
        self.drop_items(|i| i.rel == Rel::Code(*person) || (i.rel == Rel::Friend(*person) && matches!(i.kind, CARD | DOUBT)));
        self.save_pending(person)?;
        if p.asked.is_none() {
            self.drop_code(&p.code.id);
        }
        self.chat_mut(&ChatId(pair(&me, person))).touch();
        self.save_chat(&ChatId(pair(&me, person)))?;
        self.events.push_back(Event::Friend { person: *person });
        self.tell_friend(person, now)?;
        if heard != self.id.me.cards().mark() {
            self.post(Rel::Friend(*person), vec![Who::Person(*person)], CARD, self.card_news(), Some("card"), now)?;
        }
        if let Some(b) = before {
            self.close(person, &b)?;
        }
        self.forgive();
        // The groups' members hear from their founder that words were compared.
        self.renew_with(person, now)
    }

    /// A friend, as this device knows them, to the other own devices.
    fn tell_friend(&mut self, p: &PersonId, now: Millis) -> Result<()> {
        let own = match self.friends.get(p) {
            Some(f) => Own { friends: vec![(*p, f.clone())], ..Own::default() },
            None => Own { removed: self.removed.get(p).map(|r| (*p, *r)).into_iter().collect(), forget: self.forget.get(p).copied().into_iter().collect(), ..Own::default() },
        };
        self.tell_own(own, &format!("friend {p}"), now)
    }

    fn on_request(&mut self, letter: &Letter, device: DeviceId, now: Millis) -> Result<bool> {
        let mut r: Request = dec(&letter.data)?;
        r.cards = Cards::meet(r.cards)?;
        let person = r.cards.card().person;
        if person != letter.from || r.asker != device || r.cards.card().device(&device).is_none() {
            return Err(Error::Forged);
        }
        if person == self.me() || self.blocked(&person) {
            return Err(Error::Blocked);
        }
        // Both asked each other at once: the request of the one with the smaller id goes on.
        if self.pending.get(&person).is_some_and(|p| p.asked.is_some()) && self.me() < person {
            return Err(Error::NotAllowed);
        }
        let own = self.codes.get_mut(&r.code).ok_or(Error::Unknown)?;
        let mark = hash("n0te friends request v1", &[&letter.data]);
        let body = own.body()?;
        match own.used {
            // The nonce opens once: only the same request again is fine.
            Some(used) if used != mark => return Err(Error::NotAllowed),
            Some(_) if self.pending.get(&person).is_some_and(|p| p.code.id == r.code) => return Ok(true),
            // (The program stopped before it could answer: the same answer now.)
            Some(_) => {}
            None if now > body.expires.saturating_add(DAY) || self.age.age.saturating_sub(own.born) > CODE_LIFE => return Err(Error::Expired),
            None => own.used = Some(mark),
        }
        let own = own.clone();
        // On the disk before the nonce can leave.
        self.store.put(&format!("codes/{}.bin", hex(&r.code)), &own)?;
        let agreed = finish(&own.bytes, &body.secret, &letter.data, &own.nonce, &own.eph, &r.eph)?;
        self.forget_pending(&person)?;
        let name = r.cards.card().name.clone();
        let data = enc(&Reveal { code: r.code, nonce: own.nonce });
        self.post(Rel::Code(person), vec![Who::Device(device)], REVEAL, data, Some("reveal"), now)?;
        self.pending.insert(person, Pending { cards: r.cards, device, code: body, code_bytes: own.bytes, asked: None, root: Some(agreed.root), words: Some(agreed.words), mine: false, theirs: false, born: self.age.age, last: 0 });
        self.save_pending(&person)?;
        let twin = self.friends.iter().find(|(p, f)| **p != person && same_name(&f.card().name, &name)).map(|(p, _)| *p);
        let known = self.friends.get(&person).map(Friend::card);
        self.events.push_back(Event::Request { person, name, same_name: twin, again: known.is_some(), new_device: known.is_some_and(|c| c.device(&device).is_none()) });
        self.events.push_back(Event::Words { person });
        Ok(true)
    }

    fn on_reveal(&mut self, code: [u8; 16], letter: &Letter, device: DeviceId) -> Result<bool> {
        let r: Reveal = dec(&letter.data)?;
        let person = letter.from;
        let p = self.pending.get_mut(&person).filter(|p| p.code.id == code && r.code == code && p.device == device).ok_or(Error::Unknown)?;
        let Some(asked) = &p.asked else { return Err(Error::NotAllowed) };
        if p.root.is_some() {
            return Ok(true);
        }
        if commit(&r.nonce, &person) != p.code.commit {
            return Err(Error::Forged);
        }
        let agreed = finish(&p.code_bytes, &p.code.secret, &asked.request, &r.nonce, &asked.eph, &p.code.eph)?;
        p.root = Some(agreed.root);
        p.words = Some(agreed.words);
        self.drop_items(|i| i.rel == Rel::Code(person) && i.kind == REQUEST);
        self.save_pending(&person)?;
        self.events.push_back(Event::Words { person });
        Ok(true)
    }
}

// --- friends ------------------------------------------------------------------------------------

impl Friends {
    pub fn friends(&self) -> Vec<PersonId> {
        self.friends.keys().copied().collect()
    }
    /// What a friend says about themselves, with the devices that are believed.
    pub fn friend(&self, p: &PersonId) -> Option<&Card> {
        self.friends.get(p).map(Friend::card)
    }
    pub fn is_blocked(&self, p: &PersonId) -> bool {
        self.blocked(p)
    }
    pub fn rules(&self, p: &PersonId) -> Option<&Rules> {
        self.friends.get(p).map(|f| &f.rules)
    }
    /// The name of a friend or a group mate.
    pub fn name_of(&self, p: &PersonId) -> Option<String> {
        self.card_of(p, None).map(|c| c.name.clone())
    }

    /// Of whom it is unclear which devices are really theirs ([`Event::InDoubt`]), and in which
    /// group if they are no friend.
    pub fn in_doubt(&self) -> Vec<(PersonId, Option<ChatId>)> {
        let friends = self.friends.iter().filter(|(_, f)| f.trust.odd() && !f.blocked).map(|(p, _)| (*p, None));
        let mates = self.groups.values().filter(|g| g.active()).flat_map(|g| g.mates.iter().filter(|(_, m)| m.trust.odd()).map(|(p, _)| (*p, Some(g.state.id))));
        friends.chain(mates.filter(|(p, _)| !self.friends.contains_key(p) && *p != self.me())).collect()
    }
    /// Friends of whom we know that they don't know which own device to believe
    /// ([`Event::DoubtsUs`]).
    pub fn doubting_us(&self) -> Vec<PersonId> {
        self.friends.iter().filter(|(_, f)| f.doubts_us && !f.blocked).map(|(p, _)| *p).collect()
    }
    fn say_doubts(&mut self, before: &[(PersonId, Option<ChatId>)]) {
        let new = self.in_doubt().into_iter().filter(|d| !before.contains(d)).map(|(person, group)| Event::InDoubt { person, group });
        self.events.extend(new);
    }

    fn change_friend(&mut self, p: &PersonId, now: Millis, f: impl FnOnce(&mut Friend)) -> Result<()> {
        let x = self.friends.get_mut(p).ok_or(Error::Unknown)?;
        f(x);
        x.rev = now.max(x.rev + 1);
        self.save_friend(p)?;
        self.hide();
        self.tell_friend(p, now)
    }

    pub fn set_rules(&mut self, p: &PersonId, rules: Rules, now: Millis) -> Result<()> {
        self.change_friend(p, now, |f| f.rules = rules)
    }

    /// At once and silent: nothing is taken from them, nothing goes to them, their mailbox isn't
    /// read, connections are refused ([`Friends::may_connect`]). They only see "Wartet hier" or
    /// "Liegt bereit". In a common group the others still bring what they write there; it is kept
    /// but not shown.
    pub fn block(&mut self, p: &PersonId, now: Millis) -> Result<()> {
        self.decline(p)?;
        self.change_friend(p, now, |f| f.blocked = true)?;
        self.purge(p);
        Ok(())
    }

    /// Stops everything on its way to or for someone who isn't a friend any more or is blocked
    /// (then in common groups too).
    fn purge(&mut self, p: &PersonId) {
        self.drop_items(|i| i.rel == Rel::Friend(*p) || i.rel == Rel::Root(*p) || i.rel == Rel::Code(*p) || i.carried == Some(*p));
        self.signals.retain(|(x, _)| x != p);
        self.receipts.retain(|(r, ..), _| *r != Rel::Friend(*p));
        if self.blocked(p) {
            self.drop_to(p, |r| matches!(r, Rel::Group(_) | Rel::GroupAt(..)));
            self.receipts.retain(|(_, w, _), _| *w != Who::Person(*p));
        }
    }

    /// Items under some relationships don't go to this person any more.
    fn drop_to(&mut self, p: &PersonId, rel: impl Fn(&Rel) -> bool) {
        for id in self.out.values().filter(|i| rel(&i.rel) && i.to.iter().any(|t| t.who == Who::Person(*p))).map(|i| i.id).collect::<Vec<_>>() {
            let i = self.out.get_mut(&id).expect("listed");
            i.to.retain(|t| t.who != Who::Person(*p));
            if !i.open() {
                self.drop_item(&id);
            }
        }
    }

    pub fn unblock(&mut self, p: &PersonId, now: Millis) -> Result<()> {
        self.change_friend(p, now, |f| f.blocked = false)?;
        // What went past them meanwhile.
        self.post(Rel::Friend(*p), vec![Who::Person(*p)], CARD, self.card_news(), Some("card"), now)?;
        for (g, epoch) in self.led_with(p) {
            self.tell_list(&g, p, epoch, now)?;
        }
        self.ask_summary(&self.chat_with(p), Who::Person(*p), true, false, now)
    }

    /// Not friends any more. The other side isn't told. `with_chat`: the conversation goes too, from
    /// all own devices. Else it stays to be read ([`ChatRow::former`]).
    pub fn remove_friend(&mut self, p: &PersonId, with_chat: bool, now: Millis) -> Result<()> {
        let f = self.friends.remove(p).ok_or(Error::Unknown)?;
        self.removed.insert(*p, now.max(f.rev + 1));
        self.store.put("removed.bin", &self.removed)?;
        self.save_friend(p)?;
        self.hide();
        self.decline(p)?;
        self.purge(p);
        self.part(p, f.card().name.clone(), with_chat)?;
        self.tell_friend(p, now)
    }

    /// What becomes of the conversation with someone who isn't a friend any more.
    fn part(&mut self, p: &PersonId, name: String, with_chat: bool) -> Result<()> {
        let c = self.chat_with(p);
        if with_chat {
            self.drop_chat(&c)?;
            self.former.remove(&c);
            self.forget.insert(*p);
        } else {
            self.former.insert(c, (*p, name));
            self.forget.remove(p);
        }
        self.store.put("former.bin", &self.former)?;
        self.store.put("forget.bin", &self.forget)
    }

    /// The conversation with someone who isn't a friend any more goes, from all own devices. (For
    /// a group: [`Friends::delete_group`].)
    pub fn delete_chat(&mut self, id: &ChatId, now: Millis) -> Result<()> {
        if self.friend_of(id).is_some() {
            return Err(Error::NotAllowed);
        }
        let (p, name) = self.former.get(id).cloned().ok_or(Error::Unknown)?;
        let rev = self.removed.entry(p).or_default();
        *rev = now.max(*rev + 1);
        self.store.put("removed.bin", &self.removed)?;
        self.part(&p, name, true)?;
        self.tell_friend(&p, now)
    }

    /// (Which numbers were used is still known: they may become friends again.)
    fn drop_chat(&mut self, c: &ChatId) -> Result<()> {
        self.chats.remove(c);
        self.store.remove(&format!("chats/{c}.loro"))?;
        self.store.remove(&format!("chats/{c}.log"))
    }

    /// Whether to accept (or open) a connection with a device: own devices, friends who aren't
    /// blocked, group mates, and who is just becoming a friend.
    pub fn may_connect(&self, e: &Endpoint) -> bool {
        if self.removed_here || !self.settings.on {
            return false;
        }
        let mate = |g: &Group| g.active() && g.state.members.iter().any(|m| !self.blocked(&m.person) && self.card_of(&m.person, Some(&g.state.id)).is_some_and(|c| c.has_endpoint(e)));
        self.my_card().has_endpoint(e)
            || self.friends.values().any(|f| !f.blocked && f.card().has_endpoint(e))
            || (!self.friends.values().any(|f| f.blocked && f.trust.cards().card().has_endpoint(e)) && (self.groups.values().any(mate) || self.pending.values().any(|p| p.cards.card().has_endpoint(e))))
    }

    /// Whether someone unknown may have something to say: with a code of ours, or as a friend's
    /// device that was taken off and objects. Then unknown devices may connect to deliver one
    /// parcel.
    pub fn expects_strangers(&self, now: Millis) -> bool {
        self.codes.values().any(|c| c.used.is_none() && self.age.age.saturating_sub(c.born) <= CODE_LIFE && c.body().is_ok_and(|b| now <= b.expires.saturating_add(DAY)))
            || self.friends.values().any(|f| !f.blocked && f.trust.may_object(now))
            || self.groups.values().filter(|g| g.active()).any(|g| g.mates.iter().any(|(p, m)| *p != self.me() && m.trust.may_object(now)))
    }

    fn on_card(&mut self, from: PersonId, group: Option<ChatId>, news: CardNews, now: Millis) -> Result<bool> {
        let before = self.card_of(&from, group.as_ref()).cloned().ok_or(Error::Unknown)?;
        let doubts = self.in_doubt();
        let friend = self.friends.contains_key(&from);
        let trust = if let Some(f) = self.friends.get_mut(&from) { &mut f.trust } else { group.and_then(|g| self.groups.get_mut(&g)).and_then(|g| g.mate(&from)).ok_or(Error::Unknown)? };
        let was = trust.clone();
        let heard = trust.learn(&news.cards, now)?;
        let other = *trust != was; // it may remember something although nothing follows from it
        // Only what is believed is confirmed: "Lea weiß es" has to be true.
        let ok = trust.believes(&news.cards);
        if heard == Heard::Nothing {
            match &group {
                _ if !other => {}
                Some(g) if !friend => self.save_group(g)?,
                _ => self.save_friend(&from)?,
            }
            return Ok(ok);
        }
        if friend {
            if let Some(f) = self.friends.get_mut(&from) {
                f.rev += 1;
            }
            self.save_friend(&from)?;
            self.tell_friend(&from, now)?;
        } else if let Some(g) = &group {
            self.save_group(g)?;
        }
        match heard {
            Heard::Refused if friend => {
                self.events.push_back(Event::CardRefused { person: from });
                return Ok(ok);
            }
            Heard::Doubt(devices) if friend => {
                // Both sides hear of it: one of them is the friend, who can do something.
                let mut i = Item::new(self.new_id(), Rel::Friend(from), vec![Who::Person(from)], DOUBT, vec![], now);
                (i.devices, i.life, i.replace) = (devices, 7 * DAY, Some("doubt".into()));
                self.enqueue(i)?;
            }
            Heard::Changed if friend => self.events.push_back(Event::FriendChanged { person: from }),
            Heard::Changed => self.events.extend(group.map(|chat| Event::Group { chat })),
            _ => {}
        }
        self.say_doubts(&doubts);
        self.devices_changed(&from, group.as_ref(), &before, now)?;
        Ok(ok)
    }

    /// Someone's devices may not be those they were.
    fn devices_changed(&mut self, p: &PersonId, group: Option<&ChatId>, before: &Card, now: Millis) -> Result<()> {
        self.forgive();
        self.close(p, before)?;
        let ids = |c: &Card| c.devices.iter().map(|d| d.id).collect::<BTreeSet<_>>();
        // The groups we lead: the others hear of the new device, and one that is off doesn't know
        // the new secret.
        if self.card_of(p, group).is_some_and(|c| ids(c) != ids(before)) { self.renew_soon(p, now) } else { Ok(()) }
    }
}

// --- groups -------------------------------------------------------------------------------------

impl Friends {
    /// Everybody else in a group whom we write to.
    fn mates(&self, g: &ChatId) -> Vec<PersonId> {
        self.groups.get(g).filter(|g| g.active()).map(|g| self.others_in(g)).unwrap_or_default()
    }
    fn others_in(&self, g: &Group) -> Vec<PersonId> {
        let me = self.me();
        g.state.members.iter().map(|m| m.person).filter(|p| *p != me && g.has(p) && !self.blocked(p)).collect()
    }

    /// The groups this person leads and `p` is in, and their number now.
    fn led_with(&self, p: &PersonId) -> Vec<(ChatId, u64)> {
        let me = self.me();
        self.groups.values().filter(|g| g.state.founder == me && g.active() && g.has(p)).map(|g| (g.state.id, g.state.epoch)).collect()
    }

    /// Also the open invitations ([`GroupInfo::invited`]) and the groups one has left.
    pub fn groups(&self) -> Vec<GroupInfo> {
        self.groups
            .values()
            .filter(|g| !g.deleted)
            .map(|g| GroupInfo {
                chat: g.state.id,
                name: g.state.name.clone(),
                founder: g.state.founder,
                members: g.state.members.iter().map(|m| (m.person, self.card_of(&m.person, Some(&g.state.id)).map(|c| c.name.clone()).unwrap_or_default())).collect(),
                waiting: g.state.members.iter().map(|m| m.person).filter(|p| *p != self.me() && *p != g.state.founder && !g.here.contains(p)).collect(),
                leaving: g.leaving.iter().copied().filter(|p| g.member(p).is_some()).collect(),
                out: g.out,
                invited: g.open.then_some(g.by),
            })
            .collect()
    }

    fn room_for_groups(&self) -> Result<()> {
        if self.groups.values().filter(|g| g.active()).count() < MAX_GROUPS { Ok(()) } else { Err(Error::TooMany) }
    }

    /// The others are invited: they are in it once they said yes.
    pub fn create_group(&mut self, name: &str, people: &[PersonId], now: Millis) -> Result<ChatId> {
        self.room_for_groups()?;
        if self.removed_here {
            return Err(Error::NotAllowed);
        }
        let (me, seed) = (self.me(), random(&mut *self.rng));
        let id = group_id(&me, &seed);
        let secret = Secret::new(&mut *self.rng);
        let own = Member { person: me, since: 0, epoch: 1, cards: self.id.me.cards().short(), compared: 0, off: vec![] };
        let mut state = GroupState { id, first: me, seed, name: clean_name(name, MAX_GROUP_NAME), founder: me, epoch: 1, lock: lock_of(&secret), members: vec![own], past: vec![] };
        for p in people {
            if state.member(p).is_none() {
                state.members.push(self.new_member(p, 0, 1)?);
            }
        }
        if state.members.len() > MAX_MEMBERS {
            return Err(Error::TooMany);
        }
        let signed = SignedState::make(&state, self.device(), &self.id.keys.sign);
        self.groups.insert(id, Group::new(state, signed, secret, now));
        self.save_group(&id)?;
        self.chat_mut(&id).touch();
        self.save_chat(&id)?;
        self.tell_group(&id, &[], 0, now)?;
        Ok(id)
    }

    fn new_member(&self, p: &PersonId, since: u64, epoch: u64) -> Result<Member> {
        let f = self.active(p).ok_or(Error::Unknown)?;
        Ok(Member { person: *p, since, epoch, cards: f.trust.cards().short(), compared: f.compared, off: f.trust.barred().to_vec() })
    }

    /// A new list with a new secret (the founder only).
    fn renew(&mut self, id: &ChatId, now: Millis, f: impl FnOnce(&mut GroupState)) -> Result<()> {
        let me = self.me();
        let clock = self.chats.get(id).map_or(0, Chat::clock);
        let g = self.groups.get(id).filter(|g| !g.out && !g.deleted).ok_or(Error::Unknown)?;
        if g.state.founder != me || self.removed_here {
            return Err(Error::NotAllowed);
        }
        let before = g.state.epoch;
        let mut state = g.state.clone();
        state.members.retain(|m| g.has(&m.person));
        f(&mut state);
        state.epoch += 1;
        // The newest cards, so that members who aren't friends of each other have them too.
        for m in &mut state.members {
            if m.person == me {
                m.cards = self.id.me.cards().short();
            } else if let Some(f) = self.friends.get(&m.person) {
                (m.cards, m.compared, m.off) = (f.trust.cards().short(), f.compared, f.trust.barred().to_vec());
            } else {
                g.describe(m);
            }
        }
        // Who is out now: what they wrote until here is still theirs.
        let gone: Vec<Member> = g.state.members.iter().filter(|m| m.person != me && state.member(&m.person).is_none()).cloned().collect();
        let members = &state.members;
        state.past.retain(|p| members.iter().chain(&gone).all(|m| m.person != p.person));
        for mut m in gone.iter().cloned() {
            g.describe(&mut m);
            if let Some(f) = self.friends.get(&m.person) {
                m.cards = f.trust.cards().short();
            }
            // (Their clock may have been ahead of the one here: what is here of them counts.)
            let until = clock.max(self.chats.get(id).map_or(0, |c| c.last_clock(&m.person)));
            state.past.push(Past { person: m.person, until, cards: m.cards });
        }
        let n = state.past.len();
        state.past.drain(..n.saturating_sub(MAX_PAST));
        let secret = Secret::new(&mut *self.rng);
        state.lock = lock_of(&secret);
        let signed = SignedState::make(&state, self.device(), &self.id.keys.sign);
        let g = self.groups.get_mut(id).expect("checked");
        g.replace(state, signed, secret, now);
        g.look(&me);
        self.save_group(id)?;
        let gone: Vec<PersonId> = gone.iter().map(|m| m.person).collect();
        for p in &gone {
            self.leave_items(id, p);
        }
        self.adopt(id, now)?;
        self.tell_group(id, &gone, before, now)
    }

    /// Nothing more of a group goes to someone who isn't in it.
    fn leave_items(&mut self, g: &ChatId, p: &PersonId) {
        self.drop_to(p, |r| matches!(r, Rel::Group(x) | Rel::GroupAt(x, _) if x == g));
    }

    /// The list to every member; and to who is out, that they are. `before`: the number of the
    /// list they know.
    fn tell_group(&mut self, id: &ChatId, gone: &[PersonId], before: u64, now: Millis) -> Result<()> {
        for p in self.others_in(&self.groups[id]) {
            self.tell_list(id, &p, before, now)?;
        }
        let out = enc(&GroupOut { chat: *id, epoch: self.groups[id].state.epoch });
        for p in gone {
            self.post_list(id, p, GROUP_OUT, out.clone(), before, now)?;
        }
        self.events.push_back(Event::Group { chat: *id });
        self.tell_own_group(id, now)
    }

    fn tell_list(&mut self, id: &ChatId, p: &PersonId, known: u64, now: Millis) -> Result<()> {
        let news = enc(&self.groups[id].news());
        self.post_list(id, p, GROUP, news, known, now)
    }

    /// Under the friendship. A founder who took over may not be everybody's friend: then under the
    /// group's secret that this member knows, sealed only to them. (Each list under the one
    /// before, so none of these replaces another.)
    fn post_list(&mut self, id: &ChatId, p: &PersonId, kind: u16, data: Vec<u8>, known: u64, now: Millis) -> Result<()> {
        let to = vec![Who::Person(*p)];
        if self.friends.contains_key(p) {
            return if self.blocked(p) { Ok(()) } else { self.post(Rel::Friend(*p), to, kind, data, Some(&format!("group {id} {p}")), now) };
        }
        self.post(Rel::GroupAt(*id, known), to, kind, data, Some(&format!("group {id} {p}")), now)
    }

    fn tell_own_group(&mut self, id: &ChatId, now: Millis) -> Result<()> {
        let own = Own { groups: self.groups.get(id).filter(|g| !g.deleted).cloned().into_iter().collect(), left: Some(self.left_at(id)).filter(|e| *e > 0).map(|e| (*id, e)).into_iter().collect(), ..Own::default() };
        self.tell_own(own, &format!("group {id}"), now)
    }

    /// New members see what is written from now on, not what was before.
    pub fn add_member(&mut self, id: &ChatId, p: &PersonId, now: Millis) -> Result<()> {
        let g = self.groups.get(id).filter(|g| g.active()).ok_or(Error::Unknown)?;
        if g.has(p) {
            return Ok(());
        }
        if g.state.members.iter().filter(|m| g.has(&m.person)).count() >= MAX_MEMBERS {
            return Err(Error::TooMany);
        }
        let since = self.chats.get(id).map_or(0, |c| c.clock() + 1);
        let new = self.new_member(p, since, g.state.epoch + 1)?;
        self.renew(id, now, |s| {
            s.members.retain(|m| m.person != new.person);
            s.members.push(new);
        })
    }

    pub fn remove_member(&mut self, id: &ChatId, p: &PersonId, now: Millis) -> Result<()> {
        if *p == self.me() {
            return self.leave_group(id, now);
        }
        self.renew(id, now, |s| s.members.retain(|m| m.person != *p))
    }

    pub fn rename_group(&mut self, id: &ChatId, name: &str, now: Millis) -> Result<()> {
        self.renew(id, now, |s| s.name = clean_name(name, MAX_GROUP_NAME))
    }

    /// Yes to an invitation. What was written since it was sent comes now.
    pub fn accept_group(&mut self, id: &ChatId, now: Millis) -> Result<()> {
        self.room_for_groups()?;
        let me = self.me();
        let g = self.groups.get_mut(id).filter(|g| g.open && !g.deleted).ok_or(Error::Unknown)?;
        g.accept(&me);
        self.save_group(id)?;
        self.chat_mut(id).touch();
        self.save_chat(id)?;
        self.events.push_back(Event::Group { chat: *id });
        self.tell_own_group(id, now)?;
        self.tell_mates(id, now)?;
        for p in self.mates(id) {
            self.ask_summary(id, Who::Person(p), true, false, now)?;
        }
        Ok(())
    }

    /// Out of a group, or no to an invitation. The conversation stays, see
    /// [`Friends::delete_group`]. A founder passes it on to the next member first.
    pub fn leave_group(&mut self, id: &ChatId, now: Millis) -> Result<()> {
        let me = self.me();
        let g = self.groups.get(id).filter(|g| !g.out && !g.deleted).ok_or(Error::Unknown)?;
        let (open, mates) = (g.open, self.others_in(g));
        // One who can be reached at all, if there is one.
        let reached = |p: &&PersonId| self.card_of(p, Some(id)).is_some_and(|c| !c.devices.is_empty());
        let next = mates.iter().find(reached).or(mates.first()).copied();
        if let Some(next) = next.filter(|_| g.state.founder == me && g.may_pass_on()) {
            self.renew(id, now, |s| s.founder = next)?;
        }
        self.drop_items(|i| i.rel == Rel::Group(*id));
        // Nobody else has heard of someone who says no.
        let founder = self.groups[id].state.founder;
        self.goodbye(id, if open { vec![founder] } else { mates }, now)?;
        self.save_group(id)?;
        self.events.push_back(Event::GroupLeft { chat: *id });
        if open { self.forget_group(id)? }
        self.tell_own_group(id, now)
    }

    fn goodbye(&mut self, id: &ChatId, to: Vec<PersonId>, now: Millis) -> Result<()> {
        let me = self.me();
        let g = self.groups.get_mut(id).ok_or(Error::Unknown)?;
        g.leave(&me, g.state.epoch);
        let data = enc(&Leave { chat: *id, epoch: g.left });
        self.save_group(id)?;
        let to = to.into_iter().filter(|p| *p != me).map(Who::Person).collect();
        self.post(Rel::Group(*id), to, LEAVE, data, Some("leave"), now)
    }

    /// The group and its conversation go from the own devices (leaves it first).
    pub fn delete_group(&mut self, id: &ChatId, now: Millis) -> Result<()> {
        let g = self.groups.get(id).filter(|g| !g.deleted).ok_or(Error::Unknown)?;
        if !g.out {
            self.leave_group(id, now)?;
        }
        self.forget_group(id)?;
        self.tell_own_group(id, now)
    }

    /// An invitation that was never accepted is taken back. That is remembered for a while only:
    /// anyone can make as many as they like without a tap here.
    fn withdraw(&mut self, id: &ChatId) -> Result<()> {
        let Some(g) = self.groups.get(id) else { return Ok(()) };
        self.withdrawn.retain(|w| w.0 != *id);
        self.withdrawn.push((*id, g.state.epoch));
        let n = self.withdrawn.len();
        self.withdrawn.drain(..n.saturating_sub(WITHDRAWN));
        self.store.put("withdrawn.bin", &self.withdrawn)?;
        self.groups.remove(id);
        self.save_group(id)?;
        self.drop_chat(id)
    }
    /// The last list of a group that this person isn't in any more.
    fn left_at(&self, id: &ChatId) -> u64 {
        let w = self.withdrawn.iter().filter(|w| w.0 == *id).map(|w| w.1).max();
        self.left.get(id).copied().max(w).unwrap_or(0)
    }

    fn forget_group(&mut self, id: &ChatId) -> Result<()> {
        let me = self.me();
        let Some(g) = self.groups.get_mut(id) else { return Ok(()) };
        g.leave(&me, g.state.epoch);
        g.deleted = true;
        let left = self.left.entry(*id).or_default();
        *left = (*left).max(g.left);
        self.store.put("left.bin", &self.left)?;
        self.save_group(id)?;
        self.drop_chat(id)
    }

    fn on_group(&mut self, from: PersonId, news: GroupNews, now: Millis) -> Result<bool> {
        let id = news.signed.id()?;
        let me = self.me();
        let Some(mut g) = self.groups.get(&id).cloned() else { return self.on_invitation(from, id, news, now) };
        let doubts = self.in_doubt();
        let (was_out, was_open) = (g.out, g.open);
        let before: Vec<Card> = g.mates.keys().filter(|p| **p != me && !self.friends.contains_key(p)).filter_map(|p| g.card(p).cloned()).collect();
        if !g.update(news, now, |p| self.card_of(p, Some(&id)).cloned())? {
            return Ok(true);
        }
        g.look(&me);
        let invited = g.open && !was_open;
        if invited {
            // Taken in again is asked again.
            self.room_for_invitation(&g.state.founder)?;
            (g.by, g.deleted) = (g.state.founder, false);
        }
        let (out, open, by, listed) = (g.out, g.open, g.by, g.member(&me).is_some());
        let (still, begins) = (self.others_in(&g), g.begins());
        self.groups.insert(id, g);
        if let Some(c) = self.chats.get_mut(&id) {
            c.begin(begins);
        }
        self.save_group(&id)?;
        self.forgive();
        for c in before {
            self.close(&c.person, &c)?;
        }
        if out {
            self.drop_items(|i| matches!(i.rel, Rel::Group(g) | Rel::GroupAt(g, _) if g == id) && i.kind != LEAVE);
            if !was_out {
                self.events.push_back(Event::GroupLeft { chat: id });
            }
            if listed && !self.out.values().any(|i| i.rel == Rel::Group(id) && i.kind == LEAVE) {
                // They haven't heard the goodbye.
                let founder = self.groups[&id].state.founder;
                self.goodbye(&id, vec![founder], now)?;
            }
        } else if open {
            self.events.push_back(if invited { Event::Invited { chat: id, person: by } } else { Event::Group { chat: id } });
        } else {
            let gone: BTreeSet<PersonId> = self.out.values().filter(|i| i.rel == Rel::Group(id)).flat_map(|i| i.to.iter()).filter_map(|t| if let Who::Person(p) = t.who { Some(p) } else { None }).filter(|p| !still.contains(p)).collect();
            gone.iter().for_each(|p| self.leave_items(&id, p));
            self.events.push_back(Event::Group { chat: id });
            // What was written under secrets that weren't known here.
            if still.contains(&from) {
                self.ask_summary(&id, Who::Person(from), true, true, now)?;
            }
        }
        self.say_doubts(&doubts);
        self.tell_own_group(&id, now)?;
        Ok(true)
    }

    fn room_for_invitation(&self, by: &PersonId) -> Result<()> {
        let open = |f: &dyn Fn(&Group) -> bool| self.groups.values().filter(|g| g.open && !g.deleted && f(g)).count();
        if open(&|g| g.by == *by) < INVITATIONS && open(&|_| true) < MAX_INVITATIONS { Ok(()) } else { Err(Error::TooMany) }
    }

    fn on_invitation(&mut self, from: PersonId, id: ChatId, news: GroupNews, now: Millis) -> Result<bool> {
        // (The id can't be another conversation's, see `group_id`; looked at all the same.)
        if self.friend_of(&id).is_some() || self.chats.get(&id).is_some_and(|c| !c.is_empty()) {
            return Err(Error::Forged);
        }
        let me = self.me();
        let founder = self.active(&from).ok_or(Error::NotAllowed)?.card().clone();
        let mut g = Group::join(news, &founder, now)?;
        if !g.has(&me) {
            return Err(Error::NotAllowed);
        }
        g.leave(&me, self.left_at(&id));
        if g.out {
            // From before it was deleted here.
            return Ok(true);
        }
        self.room_for_invitation(&from)?;
        self.groups.insert(id, g);
        self.save_group(&id)?;
        self.events.push_back(Event::Invited { chat: id, person: from });
        self.tell_own_group(&id, now)?;
        Ok(true)
    }

    fn on_group_out(&mut self, from: PersonId, o: GroupOut, now: Millis) -> Result<bool> {
        let me = self.me();
        let Some(g) = self.groups.get_mut(&o.chat).filter(|g| g.state.founder == from && !g.out && !g.deleted) else { return Ok(true) };
        // An old one doesn't count (and nobody can put one out for good).
        if o.epoch <= g.state.epoch || o.epoch - g.state.epoch > MAX_JUMP {
            return Ok(true);
        }
        let open = g.open;
        g.leave(&me, o.epoch);
        self.drop_items(|i| matches!(i.rel, Rel::Group(g) | Rel::GroupAt(g, _) if g == o.chat));
        self.save_group(&o.chat)?;
        self.events.push_back(Event::GroupLeft { chat: o.chat });
        if open { self.withdraw(&o.chat)? }
        self.tell_own_group(&o.chat, now)?;
        Ok(true)
    }

    fn on_leave(&mut self, from: PersonId, l: Leave, now: Millis) -> Result<bool> {
        let me = self.me();
        let id = l.chat;
        let g = self.groups.get_mut(&id).ok_or(Error::Unknown)?;
        if g.member(&from).is_none_or(|m| l.epoch < m.epoch) || !g.leaving.insert(from) {
            return Ok(true);
        }
        let mine = g.state.founder == me && g.active();
        self.save_group(&id)?;
        self.leave_items(&id, &from);
        self.events.push_back(Event::Group { chat: id });
        if mine { self.renew(&id, now, |_| ())? }
        Ok(true)
    }
}

// --- conversations ------------------------------------------------------------------------------

impl Friends {
    /// The conversation with a friend.
    pub fn chat_with(&self, p: &PersonId) -> ChatId {
        ChatId(pair(&self.me(), p))
    }

    pub fn chat(&self, id: &ChatId) -> Option<&Chat> {
        self.chats.get(id)
    }

    fn chat_mut(&mut self, id: &ChatId) -> &mut Chat {
        let rng = &mut *self.rng;
        let (friends, groups, numbers) = (&self.friends, &self.groups, &self.numbers);
        self.chats.entry(*id).or_insert_with(|| {
            let mut c = Chat::new(*id, rng);
            c.hidden = friends.iter().filter(|(_, f)| f.blocked).map(|(p, _)| *p).collect();
            c.skip_to(numbers.get(id).copied().unwrap_or(0));
            c.begin(groups.get(id).map_or(0, Group::begins));
            c
        })
    }

    fn friend_of(&self, id: &ChatId) -> Option<PersonId> {
        let me = self.me();
        self.friends.keys().copied().find(|p| pair(&me, p) == id.0)
    }

    /// All conversations, the latest first. (Invitations are in [`Friends::groups`].)
    pub fn chats(&self) -> Vec<ChatRow> {
        let me = self.me();
        let mut rows: Vec<(Millis, ChatRow)> = self
            .chats
            .iter()
            .filter_map(|(id, c)| {
                let friend = self.friend_of(id);
                let old = self.former.get(id).filter(|_| friend.is_none() && !c.is_empty());
                let title = match (friend, old) {
                    (Some(p), _) => self.friends[&p].card().name.clone(),
                    (_, Some((_, name))) => name.clone(),
                    _ => self.groups.get(id).filter(|g| !g.open && !g.deleted)?.state.name.clone(),
                };
                let last = c.messages(None, 1).pop();
                Some((last.as_ref().map_or(0, |m| m.at), ChatRow { chat: *id, title, friend, former: old.map(|o| o.0), last, unread: c.unread(&me) }))
            })
            .collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.title.cmp(&b.1.title)));
        rows.into_iter().map(|r| r.1).collect()
    }

    /// Whom a conversation goes to, and under which relationship.
    fn audience(&self, id: &ChatId) -> Result<(Rel, Vec<PersonId>)> {
        if let Some(p) = self.friend_of(id) {
            return if self.blocked(&p) { Err(Error::Blocked) } else { Ok((Rel::Friend(p), vec![p])) };
        }
        let g = self.groups.get(id).ok_or(Error::Unknown)?;
        if g.active() { Ok((Rel::Group(*id), self.mates(id))) } else { Err(Error::NotAllowed) }
    }

    /// Sets a block of message numbers aside, on the disk, before the first of them is used. If
    /// the conversation's file is damaged later, this device goes on behind them: a number used
    /// twice would be taken for the message that is there already.
    fn number_for(&mut self, id: &ChatId) -> Result<()> {
        let device = self.device();
        let next = self.chat_mut(id).next_number(&device);
        if self.numbers.get(id).is_none_or(|n| *n < next) {
            self.numbers.insert(*id, next + NUMBERS - 1);
            self.store.put("numbers.bin", &self.numbers)?;
        }
        Ok(())
    }

    fn say_it(&mut self, id: &ChatId, say: Say, now: Millis) -> Result<MsgId> {
        if self.removed_here {
            return Err(Error::NotAllowed);
        }
        let (rel, people) = self.audience(id)?;
        self.number_for(id)?;
        let (me, device, key) = (self.me(), self.device(), self.id.keys.sign.clone());
        let m = self.chat_mut(id).say(&say, me, device, &key, now)?;
        if let Say::Delete { of } = say {
            // What still waits (the message, its edits) goes out as "deleted", and says so first.
            let mut about = self.chats[id].edits_of(&of);
            about.push(of);
            for i in self.items_with(id, |m| about.contains(m)) {
                self.change_item(&i, |v| v.insert(0, m))?;
            }
        }
        // First what brings it, then the message: the other way round, a stop in between would
        // leave one that says "Wartet hier" and never goes.
        self.post_records(id, rel, people.into_iter().map(Who::Person).collect(), vec![m], false, now)?;
        self.post_records(id, Rel::Own, self.others(), vec![m], false, now)?;
        self.save_chat(id)?;
        Ok(m)
    }

    fn post_records(&mut self, chat: &ChatId, rel: Rel, to: Vec<Who>, msgs: Vec<MsgId>, direct: bool, now: Millis) -> Result<()> {
        if rel == Rel::Own
            && let Some(i) = self.out.values().find(|i| i.rel == rel && i.kind == RECORDS && i.direct == direct && i.tries.is_empty() && i.replace.is_none() && i.to.iter().map(|t| t.who).eq(to.iter().copied()) && i.msgs.as_ref().is_some_and(|(c, m)| c == chat && m.len() + msgs.len() <= 200))
        {
            // The own devices are away: one letter for many messages.
            let has = |c: &Chat, m: &[MsgId]| m.iter().filter_map(|m| c.record(m)).map(Record::size).sum::<usize>();
            let (c, all) = (&self.chats[chat], &i.msgs.as_ref().expect("checked").1);
            if has(c, all) + has(c, &msgs) <= BATCH {
                let id = i.id;
                return self.change_item(&id, |v| v.extend(msgs));
            }
        }
        let mut i = Item::new(self.new_id(), rel, to, RECORDS, vec![], now);
        i.msgs = Some((*chat, msgs));
        i.direct = direct;
        self.enqueue(i)
    }

    /// Sends a message.
    pub fn send(&mut self, chat: &ChatId, parts: Vec<Part>, reply: Option<MsgId>, now: Millis) -> Result<MsgId> {
        self.say_it(chat, Say::Message { reply, parts }, now)
    }

    /// Sticks a note on a sheet: a layer of its own in the conversation, never in the notebook
    /// (so never in a PDF).
    pub fn stick(&mut self, chat: &ChatId, place: Place, mut parts: Vec<Part>, now: Millis) -> Result<MsgId> {
        parts.insert(0, Part::Place(place));
        self.say_it(chat, Say::Note { parts }, now)
    }

    fn own_message(&self, chat: &ChatId, m: &MsgId) -> Result<Message> {
        let msg = self.chats.get(chat).and_then(|c| c.message(m)).filter(|m| !m.deleted).ok_or(Error::Unknown)?;
        if msg.person == self.me() { Ok(msg) } else { Err(Error::NotAllowed) }
    }

    /// Changes an own message or note (all its parts are given anew).
    pub fn edit(&mut self, chat: &ChatId, m: &MsgId, parts: Vec<Part>, now: Millis) -> Result<()> {
        self.own_message(chat, m)?;
        self.say_it(chat, Say::Edit { of: *m, parts }, now).map(|_| ())
    }

    /// Takes an own message back: its contents go on every device that hears of it.
    pub fn delete(&mut self, chat: &ChatId, m: &MsgId, now: Millis) -> Result<()> {
        self.own_message(chat, m)?;
        self.say_it(chat, Say::Delete { of: *m }, now).map(|_| ())
    }

    /// A note is done, or not after all. Anyone in the conversation may say so.
    pub fn set_done(&mut self, chat: &ChatId, note: &MsgId, done: bool, now: Millis) -> Result<()> {
        if self.chats.get(chat).and_then(|c| c.message(note)).is_none_or(|m| m.note.is_none()) {
            return Err(Error::Unknown);
        }
        self.say_it(chat, Say::Done { of: *note, done }, now).map(|_| ())
    }

    /// Puts a short sign under someone else's message, in place of the own one that may be there
    /// (none: takes it back). The same again says nothing.
    pub fn react(&mut self, chat: &ChatId, m: &MsgId, sign: Option<&str>, now: Millis) -> Result<()> {
        let (me, msg) = (self.me(), self.chats.get(chat).and_then(|c| c.message(m)).filter(|m| !m.deleted).ok_or(Error::Unknown)?);
        if msg.person == me || sign.is_some_and(|s| !crate::chat::is_sign(s)) {
            return Err(Error::NotAllowed);
        }
        if msg.signs.iter().find(|s| s.0 == me).map(|s| s.1.as_str()) == sign {
            return Ok(());
        }
        self.say_it(chat, Say::React { of: *m, sign: sign.map(str::to_string) }, now).map(|_| ())
    }

    /// The notes on a sheet, from every conversation.
    pub fn notes_on(&self, notebook: &str, sheet: &str) -> Vec<(ChatId, Message)> {
        self.chats.iter().flat_map(|(id, c)| c.notes_on(notebook, sheet).into_iter().map(|m| (*id, m))).collect()
    }

    /// Everything in a conversation was seen.
    pub fn mark_read(&mut self, chat: &ChatId, now: Millis) -> Result<()> {
        let me = self.me();
        let Some(marks) = self.chats.get_mut(chat).ok_or(Error::Unknown)?.read_all(&me) else { return Ok(()) };
        self.save_chat(chat)?;
        self.tell_known(chat, now)?;
        if self.settings.read_marks
            && let Ok((rel, people)) = self.audience(chat)
        {
            let to = people.into_iter().map(Who::Person).collect();
            self.post(rel, to, READ, enc(&Read { chat: *chat, marks }), Some(&format!("read {chat}")), now)?;
        }
        Ok(())
    }

    /// What this device knows about a conversation (arrived, read), to the own other ones.
    fn tell_known(&mut self, chat: &ChatId, now: Millis) -> Result<()> {
        let Some(c) = self.chats.get(chat) else { return Ok(()) };
        let data = enc(&OwnChat { chat: *chat, known: crate::chat::Known { placed: BTreeMap::new(), ..c.known.clone() } });
        let to = self.others();
        self.post(Rel::Own, to, OWN_CHAT, data, Some(&format!("known {chat}")), now)
    }

    /// Where an own message is, for each recipient. (Empty: there is nobody any more.)
    pub fn states(&self, chat: &ChatId, m: &MsgId) -> Vec<(PersonId, State)> {
        let (Some(c), me) = (self.chats.get(chat), self.me()) else { return vec![] };
        let mut people = match self.groups.get(chat) {
            Some(g) => g.state.members.iter().filter(|x| x.person != me && g.has(&x.person) && c.clock_of(m).is_some_and(|k| k >= x.since)).map(|m| m.person).collect(),
            None => self.friend_of(chat).into_iter().collect::<Vec<_>>(),
        };
        people.retain(|p| !self.blocked(p));
        let held: Vec<&To> = self.items_with(chat, |x| x == m).iter().map(|i| &self.out[i]).filter(|i| i.rel != Rel::Own).flat_map(|i| &i.to).collect();
        let state = |p: &PersonId| {
            if c.known.arrived.get(p).is_some_and(|h| h.has(m)) {
                return if self.settings.read_marks && c.was_read(m, p) { State::Read } else { State::Arrived };
            }
            let mut on = held.iter().filter(|t| t.who == Who::Person(*p) && !t.done).peekable();
            match on.peek() {
                // It waited for thirty days, or the other side was blocked then.
                None => State::Later,
                Some(_) => on.find_map(|t| t.stored).map_or(State::Waiting, State::Ready),
            }
        };
        people.into_iter().map(|p| (p, state(&p))).collect()
    }

    /// Asks for a file someone offered; [`Event::FileWanted`] comes up there, and
    /// [`Event::FileReady`] here once it can be fetched. [`Friends::file_taken`] ends it.
    pub fn want_file(&mut self, chat: &ChatId, m: &MsgId, file: &[u8; 32], now: Millis) -> Result<()> {
        let msg = self.chats.get(chat).and_then(|c| c.message(m)).ok_or(Error::Unknown)?;
        if !msg.parts.iter().any(|p| matches!(p, Part::File(f) if f.hash == *file)) {
            return Err(Error::Unknown);
        }
        let (rel, people) = self.audience(chat)?;
        if !people.contains(&msg.person) {
            return Err(Error::NotAllowed);
        }
        if !self.wanted.contains(&(msg.person, *file)) {
            if self.wanted.len() >= MAX_WANTED {
                return Err(Error::TooMany);
            }
            self.wanted.insert((msg.person, *file));
            self.store.put("wanted.bin", &self.wanted)?;
        }
        self.post(rel, vec![Who::Person(msg.person)], FILE_WANT, enc(&FileWant { chat: *chat, of: *m, hash: *file }), Some(&format!("want {}", hex(file))), now)
    }

    /// Tells a friend where a file they wanted lies now.
    pub fn file_ready(&mut self, p: &PersonId, file: &[u8; 32], place: &str, now: Millis) -> Result<()> {
        let rel = self.way_to(p).ok_or(Error::Unknown)?;
        self.post(rel, vec![Who::Person(*p)], FILE_READY, enc(&FileReady { hash: *file, place: place.into() }), Some(&format!("ready {}", hex(file))), now)
    }

    /// Tells a friend that the file they brought is here, so they can clear it away.
    pub fn file_taken(&mut self, p: &PersonId, file: &[u8; 32], now: Millis) -> Result<()> {
        if self.wanted.remove(&(*p, *file)) {
            self.store.put("wanted.bin", &self.wanted)?;
        }
        let rel = self.way_to(p).ok_or(Error::Unknown)?;
        self.post(rel, vec![Who::Person(*p)], FILE_GOT, enc(file), Some(&format!("got {}", hex(file))), now)
    }

    /// A relationship with a person: the friendship, or a group both are in.
    fn way_to(&self, p: &PersonId) -> Option<Rel> {
        if self.friends.contains_key(p) {
            return self.active(p).map(|_| Rel::Friend(*p));
        }
        self.groups.values().find(|g| g.active() && g.has(p)).map(|g| Rel::Group(g.state.id))
    }

    /// "Schreibt gerade", online, a nudge: only to who is connected, only what they may see.
    pub fn signal(&mut self, p: &PersonId, s: Signal) {
        let Some(f) = self.active(p) else { return };
        let s = match s {
            Signal::Online { .. } if !self.settings.online || !f.rules.see_online => return,
            Signal::Online { open, label } => Signal::Online { label: label.filter(|_| f.rules.see_open && f.rules.see_where), open: open.filter(|_| f.rules.see_open) },
            Signal::Typing { chat, label } => Signal::Typing { chat, label: if f.rules.see_where { label } else { String::new() } },
            s => s,
        };
        if self.signals.len() < 64 {
            self.signals.push((*p, s));
        }
    }

    /// A connection to a device is open: the full state of what both share is compared.
    pub fn met(&mut self, e: &Endpoint, now: Millis) -> Result<()> {
        if !self.may_connect(e) {
            return Ok(());
        }
        if let Some(d) = self.my_card().devices.iter().find(|d| d.endpoint == *e).map(|d| d.id) {
            if d == self.device() {
                return Ok(());
            }
            let to = Who::Device(d);
            self.post_all_own(to, now)?;
            for c in self.chats.keys().copied().filter(|c| self.known_chat(c)).collect::<Vec<_>>() {
                self.ask_summary(&c, to, true, true, now)?;
            }
            return Ok(());
        }
        for p in self.friends.iter().filter(|(_, f)| !f.blocked && f.card().has_endpoint(e)).map(|(p, _)| *p).collect::<Vec<_>>() {
            self.post(Rel::Friend(p), vec![Who::Person(p)], CARD, self.card_news(), Some("card"), now)?;
            self.ask_summary(&self.chat_with(&p), Who::Person(p), true, true, now)?;
        }
        for g in self.groups.keys().copied().collect::<Vec<_>>() {
            for p in self.mates(&g) {
                if self.card_of(&p, Some(&g)).is_some_and(|c| c.has_endpoint(e)) {
                    self.ask_summary(&g, Who::Person(p), true, true, now)?;
                }
            }
        }
        Ok(())
    }

    /// Friends, groups and settings to one own device, in letters of a sensible size.
    fn post_all_own(&mut self, to: Who, now: Millis) -> Result<()> {
        let all = self.own_all();
        let mut letters = vec![Own { cards: all.cards, refused: all.refused, settings: all.settings, ..Own::default() }];
        letters.extend(all.left.chunks(1000).map(|c| Own { left: c.to_vec(), ..Own::default() }));
        letters.extend(all.removed.chunks(1000).map(|c| Own { removed: c.to_vec(), forget: c.iter().map(|r| r.0).filter(|p| self.forget.contains(p)).collect(), ..Own::default() }));
        let (mut some, mut size) = (vec![], 0);
        for f in all.friends {
            let n = enc(&f).len();
            if size + n > BATCH && !some.is_empty() {
                letters.push(Own { friends: std::mem::take(&mut some), ..Own::default() });
                size = 0;
            }
            size += n;
            some.push(f);
        }
        letters.push(Own { friends: some, ..Own::default() });
        for g in all.groups {
            letters.push(Own { groups: vec![g], ..Own::default() });
        }
        for (n, l) in letters.into_iter().enumerate() {
            let mut i = Item::new(self.new_id(), Rel::Own, vec![to], OWN, enc(&l), now);
            i.replace = Some(format!("all {n} {}", who_name(&to)));
            i.direct = true;
            self.enqueue(i)?;
        }
        Ok(())
    }

    /// Tells someone which records we have; they send what we lack.
    fn ask_summary(&mut self, chat: &ChatId, to: Who, reply: bool, direct: bool, now: Millis) -> Result<()> {
        let rel = match to {
            Who::Device(_) => Rel::Own,
            Who::Person(p) if self.chat_with(&p) == *chat => Rel::Friend(p),
            Who::Person(_) => Rel::Group(*chat),
        };
        let mut s = Summary { chat: *chat, have: Have::default(), reply, refused: Have::default(), checks: vec![], epoch: self.groups.get(chat).map_or(0, |g| g.state.epoch), study: self.board_digest(chat) };
        if let Some(c) = self.chats.get(chat) {
            (s.have, s.refused) = (c.have().clone(), c.refused.clone());
            // "Angekommen" there needs more than numbers: that they are the same messages.
            if let Who::Person(p) = to
                && let Some(card) = self.card_of(&p, Some(chat))
            {
                s.checks = card.devices.iter().map(|d| d.id).chain(card.gone.iter().copied()).filter_map(|d| c.check(&d, c.have())).collect();
            }
        }
        let mut i = Item::new(self.new_id(), rel, vec![to], SUMMARY, enc(&s), now);
        i.replace = Some(format!("summary {chat} {}", who_name(&to)));
        i.direct = direct;
        self.enqueue(i)?;
        if rel == Rel::Own { self.tell_known(chat, now) } else { Ok(()) }
    }

    /// Whether a device is or was one of the own ones.
    fn own_device(&self, d: &DeviceId) -> bool {
        self.my_card().device(d).is_some() || self.my_card().gone.contains(d)
    }

    fn on_summary(&mut self, from: PersonId, device: DeviceId, s: Summary, direct: bool, now: Millis) -> Result<bool> {
        let me = self.me();
        if !s.have.fits() || !s.refused.fits() || s.checks.len() > 256 {
            return Err(Error::TooBig);
        }
        let to = if from == me { Who::Device(device) } else { Who::Person(from) };
        let (mut since, mut rel) = (0, Rel::Own);
        if from == me {
            if !self.known_chat(&s.chat) {
                return Ok(true);
            }
        } else if let Some(g) = self.groups.get(&s.chat) {
            since = g.member(&from).map_or(u64::MAX, |m| m.since);
            rel = Rel::Group(s.chat);
            if s.epoch < g.state.epoch {
                // They missed a list, and with it the secret everything is sent under now.
                self.tell_list(&s.chat, &from, s.epoch, now)?;
            }
        } else {
            rel = Rel::Friend(from);
        }
        if from != me
            && let Some(c) = self.chats.get(&s.chat)
        {
            let same = |d: &DeviceId| s.checks.iter().any(|x| x.device == *d && c.check(d, &s.have).as_ref() == Some(x));
            let there = s.have.only(|d| self.own_device(d) && same(d));
            self.arrived(&s.chat, from, &there, now)?;
        }
        // What they lack, in letters of a sensible size.
        let mut theirs = s.have.clone();
        theirs.join(&s.refused);
        for n in 0..BATCHES {
            let Some(c) = self.chats.get(&s.chat) else { break };
            let (records, more) = c.missing(&theirs, since, BATCH);
            if records.is_empty() {
                break;
            }
            // Asking costs them nothing, so answers count as theirs.
            if from != me && !self.allow(Payer::Person(from, direct), records.iter().map(|(_, r)| r.size()).sum(), now) {
                break;
            }
            records.iter().for_each(|(m, _)| theirs.add(*m));
            let mut i = Item::new(self.new_id(), rel, vec![to], if more && n + 1 == BATCHES { RECORDS_MORE } else { RECORDS }, vec![], now);
            i.msgs = Some((s.chat, records.into_iter().map(|r| r.0).collect()));
            i.replace = Some(format!("fill {} {} {n}", s.chat, who_name(&to)));
            // Made anew at the next meeting anyway.
            (i.direct, i.life) = (true, HOUR);
            i.created = now + n as u64; // in this order
            self.enqueue(i)?;
        }
        self.answer_board(&s.chat, s.study, to, direct, now)?;
        if s.reply {
            self.ask_summary(&s.chat, to, false, true, now)?;
        }
        Ok(true)
    }

    fn known_chat(&self, c: &ChatId) -> bool {
        self.friend_of(c).is_some() || self.groups.get(c).is_some_and(|g| !g.open && !g.deleted)
    }

    /// Notes that own records arrived with someone, and lets go of what waited for that.
    fn arrived(&mut self, chat: &ChatId, p: PersonId, what: &Have, now: Millis) -> Result<()> {
        let what = what.only(|d| self.own_device(d));
        let Some(c) = self.chats.get_mut(chat).filter(|_| !what.is_empty()) else { return Ok(()) };
        let mut h = c.known.arrived.get(&p).cloned().unwrap_or_default();
        h.join(&what);
        if c.known.arrived.get(&p) == Some(&h) {
            return Ok(());
        }
        c.known.arrived.insert(p, h);
        c.touch();
        self.save_chat(chat)?;
        self.settle(chat)?;
        self.events.push_back(Event::State { chat: *chat, person: p });
        self.tell_known(chat, now)
    }

    /// Items whose records are all there are done.
    fn settle(&mut self, chat: &ChatId) -> Result<()> {
        let Some(c) = self.chats.get(chat) else { return Ok(()) };
        let mut done = Vec::new();
        for i in self.out.values_mut() {
            let Some((_, msgs)) = i.msgs.as_ref().filter(|(x, _)| x == chat) else { continue };
            let mut changed = false;
            for t in i.to.iter_mut().filter(|t| !t.done) {
                if let Who::Person(p) = t.who
                    && c.known.arrived.get(&p).is_some_and(|h| msgs.iter().all(|m| h.has(m)))
                {
                    t.done = true;
                    changed = true;
                }
            }
            if changed {
                done.push(i.clone());
            }
        }
        for i in done {
            if i.open() { self.save_item(&i)? } else { self.drop_item(&i.id) }
        }
        Ok(())
    }

    /// Whom to believe that a record is by its author.
    fn judge(&self, chat: &ChatId, from: PersonId) -> impl Fn(&Head, &DeviceId) -> bool + use<> {
        let me = self.me();
        let group = self.groups.get(chat);
        let people: Vec<PersonId> = match group {
            Some(g) => g.state.members.iter().map(|m| m.person).collect(),
            None => self.friend_of(chat).into_iter().chain([me]).collect(),
        };
        let cards: Vec<(PersonId, Card)> = people.iter().filter_map(|p| Some((*p, self.card_of(p, Some(chat))?.clone()))).collect();
        let past: Vec<Past> = group.map(|g| g.state.past.clone()).unwrap_or_default();
        let closed = self.chats.get(chat).map(|c| c.known.closed.clone()).unwrap_or_default();
        let own = from == me;
        move |h, d| {
            if let Some((_, c)) = cards.iter().find(|(p, _)| *p == h.person) {
                if c.device(d).is_some() {
                    return true;
                }
                // Taken off the list. What it wrote before is still its owner's: up to the last
                // number known when this device heard of it from anyone (gaps are filled), above
                // that only from the owner or an own device, who looked at it themselves. The
                // owner's own devices believe nobody else about that; one that came later and
                // doesn't know where it ended takes what friends kept for it.
                return c.gone.contains(d)
                    && match closed.get(d) {
                        Some(last) => own || h.seq <= *last || h.person == from,
                        None => own || h.person == from || h.person == me,
                    };
            }
            if let Some(p) = past.iter().find(|p| p.person == h.person) {
                let c = p.cards.card();
                return h.clock <= p.until && (c.device(d).is_some() || c.gone.contains(d));
            }
            // An own device was there when this one wasn't: someone who has left since.
            own
        }
    }

    fn on_records(&mut self, from: PersonId, group: Option<ChatId>, device: DeviceId, r: Records, direct: bool, now: Millis) -> Result<bool> {
        let me = self.me();
        let own = from == me;
        let right = match group {
            Some(g) => r.chat == g,
            None if own => self.known_chat(&r.chat),
            None => r.chat == self.chat_with(&from),
        };
        if !right {
            // An own device may be ahead with a new friend or group; else someone is trying things.
            return if own { Ok(false) } else { Err(Error::NotAllowed) };
        }
        let (chat, more, mine) = (r.chat, r.more, self.device());
        let to = if own { Who::Device(device) } else { Who::Person(from) };
        let allowed = self.judge(&chat, from);
        let most = if self.friend_of(&chat).is_some() { MAX_CHAT_BYTES } else { MAX_MATE_BYTES };
        let (mut all, mut new) = (true, Vec::new());
        // Numbers used twice: by this device, and by the one that brings them.
        let (mut twice, mut theirs, mut full) = (Vec::new(), Vec::new(), None);
        let c = self.chat_mut(&chat);
        for rec in r.records {
            let Ok(h) = rec.head() else {
                all = false;
                continue;
            };
            let id = MsgId { device: rec.device, seq: h.seq };
            if !own && h.person != me && c.record(&id).is_none() {
                let (count, bytes) = c.used(&h.person);
                if count >= MAX_CHAT || bytes + rec.size() > most {
                    (all, full) = (false, Some(h.person));
                    continue;
                }
            }
            match c.take(&rec, me, &allowed) {
                Ok(Some(h)) => new.push((id, h)),
                Ok(None) => {}
                Err(e) => {
                    all = false;
                    match e {
                        Error::Twice if h.person == me && rec.device == mine && rec.real() => twice.push(rec),
                        Error::Twice if h.person == from && rec.device == device => theirs.push(id),
                        // (Only what that device really signed: else someone could keep others
                        // from bringing a message by making up its number.)
                        Error::NotAllowed if rec.real() => {
                            c.refused.add(id);
                            if !c.refused.fits() {
                                c.refused.clear();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(first) = twice.iter().filter_map(|r| r.head().ok()).map(|h| h.seq).min() {
            // An old copy of this device's folder came back, and it went on from there.
            if self.renumber(&chat, first)? {
                let c = self.chat_mut(&chat);
                for rec in twice {
                    if let Ok(Some(h)) = c.take(&rec, me, |_, _| true) {
                        new.push((MsgId { device: rec.device, seq: h.seq }, h));
                    }
                }
                // There may be more that this device wrote and doesn't know.
                self.ask_summary(&chat, to, true, false, now)?;
            }
        }
        self.save_chat(&chat)?;
        if let Some(person) = full {
            self.say_once(Event::TooMuch { person });
        }
        if !theirs.is_empty() {
            // It wrote these numbers before. Here is what is under them, with its own signature.
            // (All that is known of so far in one letter: what is missing in it would be given a
            // new number with the rest.)
            let rel = if own { Rel::Own } else { group.map_or(Rel::Friend(from), Rel::Group) };
            let name = Some(format!("twice {chat} {}", who_name(&to)));
            let before = self.out.values().find(|i| i.rel == rel && i.replace == name).and_then(|i| i.msgs.clone());
            theirs.extend(before.map(|m| m.1).unwrap_or_default());
            theirs.sort();
            theirs.dedup();
            let mut i = Item::new(self.new_id(), rel, vec![to], RECORDS, vec![], now);
            (i.msgs, i.life, i.replace) = (Some((chat, theirs)), DAY, name);
            self.enqueue(i)?;
        }
        for (id, h) in &new {
            if h.person == me || self.blocked(&h.person) || matches!(h.kind, 3..=5) {
                self.events.push_back(Event::ChatChanged { chat });
                continue;
            }
            let rules = self.friends.get(&h.person).map(|f| f.rules.clone()).unwrap_or_default();
            let things = self.chats[&chat].message(id).is_some_and(|m| m.parts.iter().any(|p| !matches!(p, Part::Text(_) | Part::Ink(_) | Part::Place(_))));
            self.events.push_back(Event::Message { chat, id: *id, person: h.person, quiet: rules.quiet, ask: things && !rules.send });
        }
        if !own && !new.is_empty() {
            // They have what they send; and the own other devices want it too.
            let ids: Vec<MsgId> = new.iter().map(|n| n.0).collect();
            let mut there = Have::default();
            ids.iter().for_each(|m| there.add(*m));
            self.arrived(&chat, from, &there, now)?;
            self.post_records(&chat, Rel::Own, self.others(), ids, !direct, now)?;
        }
        // On and on, as long as it brings anything new.
        if !new.is_empty() {
            self.going.insert((chat, to));
        }
        if more && self.going.remove(&(chat, to)) {
            self.ask_summary(&chat, to, false, true, now)?;
        }
        // Something in it wasn't believed: then it isn't confirmed (never a false "Angekommen").
        Ok(all)
    }

    /// Own messages under numbers that were used before get new ones, and go out anew.
    /// (Not those that arrived with someone: those are the ones that count now.)
    fn renumber(&mut self, chat: &ChatId, first: u64) -> Result<bool> {
        let (device, key) = (self.device(), self.id.keys.sign.clone());
        let names = self.chat_mut(chat).renumber(first, device, &key);
        if names.is_empty() {
            return Ok(false);
        }
        self.number_for(chat)?;
        for i in self.items_with(chat, |m| names.contains_key(m)) {
            self.change_item(&i, |v| v.iter_mut().for_each(|m| *m = names.get(m).copied().unwrap_or(*m)))?;
        }
        self.events.push_back(Event::ChatChanged { chat: *chat });
        self.save_chat(chat)?;
        Ok(true)
    }

    fn say_once(&mut self, e: Event) {
        if !self.events.contains(&e) {
            self.events.push_back(e);
        }
    }
}

// --- the own devices ----------------------------------------------------------------------------

impl Friends {
    /// Takes in what another own device knows. `now`: none for a bundle or a vault, which is
    /// taken as it is.
    /// `from`: the device that says so.
    fn take_own(&mut self, own: Own, from: Option<DeviceId>, now: Option<Millis>) -> Result<()> {
        let me = self.me();
        // Nobody can pin a choice by giving it a number that no later one reaches.
        let last = now.map_or(u64::MAX, |n| n.max(NOT_BEFORE) + REV_AHEAD);
        let now = now.unwrap_or(0);
        let doubts = self.in_doubt();
        if let Some(c) = own.cards {
            self.take_cards(Cards::meet(c)?, &own.refused, from, now)?;
            if self.removed_here {
                return Ok(());
            }
        }
        if let Some(s) = own.settings.filter(|s| s.rev <= last && (s.rev, enc(s)) > (self.settings.rev, enc(&self.settings))) {
            self.settings = s;
            self.store.put("settings.bin", &self.settings)?;
        }
        let known = self.left.clone();
        for (id, epoch) in own.left {
            // (Nobody left a later list than there is. A lost device could shut a group for good.)
            let epoch = self.groups.get(&id).map_or(epoch, |g| epoch.min(g.state.epoch));
            if self.left_at(&id) >= epoch {
                continue;
            }
            if self.groups.get(&id).is_some_and(|g| g.open && !g.deleted && g.member(&me).is_none_or(|m| m.epoch <= epoch)) {
                self.drop_items(|i| matches!(i.rel, Rel::Group(g) | Rel::GroupAt(g, _) if g == id));
                self.withdraw(&id)?;
                self.events.push_back(Event::GroupLeft { chat: id });
                continue;
            }
            self.left.insert(id, epoch);
            if self.groups.get(&id).is_some_and(|g| !g.deleted && g.member(&me).is_none_or(|m| m.epoch <= epoch)) {
                self.drop_items(|i| matches!(i.rel, Rel::Group(g) | Rel::GroupAt(g, _) if g == id));
                self.forget_group(&id)?;
                self.events.push_back(Event::GroupLeft { chat: id });
            }
        }
        if self.left != known {
            self.store.put("left.bin", &self.left)?;
        }
        for (p, rev) in own.removed {
            if rev > last || self.friends.get(&p).is_some_and(|f| f.rev >= rev) || self.removed.get(&p).is_some_and(|r| *r >= rev) {
                continue;
            }
            self.removed.insert(p, rev);
            self.store.put("removed.bin", &self.removed)?;
            let forget = own.forget.contains(&p);
            if let Some(f) = self.friends.remove(&p) {
                self.save_friend(&p)?;
                self.purge(&p);
                self.part(&p, f.card().name.clone(), forget)?;
                self.events.push_back(Event::FriendChanged { person: p });
            } else if forget {
                self.part(&p, String::new(), true)?;
                self.events.push_back(Event::FriendChanged { person: p });
            }
        }
        for (p, mut f) in own.friends {
            f.trust = f.trust.read()?;
            if f.card().person != p || p == me || f.rev.max(f.compared) > last || self.removed.get(&p).is_some_and(|r| *r >= f.rev) {
                continue;
            }
            let before = self.card_of(&p, None).cloned();
            let new = match self.friends.get(&p) {
                Some(mine) => match mine.with(&f, now)? {
                    n if n == *mine => continue,
                    n => n,
                },
                None => f,
            };
            let blocked = new.blocked;
            let words = self.friends.get(&p).is_none_or(|f| f.compared < new.compared);
            self.friends.insert(p, new);
            self.save_friend(&p)?;
            if words {
                self.decline(&p)?; // compared over there
            }
            if blocked {
                self.purge(&p);
            }
            let c = self.chat_with(&p);
            self.chat_mut(&c).touch();
            self.save_chat(&c)?;
            if let Some(b) = before {
                self.close(&p, &b)?;
            }
            self.forgive();
            self.events.push_back(Event::FriendChanged { person: p });
        }
        self.hide();
        for g in own.groups {
            let mut g = g.read()?;
            let id = g.state.id;
            let gone = self.left_at(&id);
            if g.member(&me).is_none_or(|m| m.epoch <= gone) && gone > 0 {
                continue; // deleted
            }
            let mine = self.groups.get(&id);
            if let Some(mine) = mine {
                let founder = |g: &Group| self.card_of(&g.state.founder, Some(&id)).cloned();
                let n = mine.with(&g, &me, founder(mine).as_ref(), founder(&g).as_ref(), now);
                if n == *mine {
                    continue;
                }
                g = n;
            }
            let (was_open, was_out) = mine.map_or((false, false), |m| (m.open, m.out));
            (g.deleted, g.left) = (false, g.left.max(gone));
            g.look(&me);
            let (out, open, by) = (g.out, g.open, g.by);
            if let Some(c) = self.chats.get_mut(&id) {
                c.begin(g.begins());
            }
            self.groups.insert(id, g);
            self.save_group(&id)?;
            self.forgive();
            if out {
                self.drop_items(|i| matches!(i.rel, Rel::Group(g) | Rel::GroupAt(g, _) if g == id) && i.kind != LEAVE);
            }
            if !open {
                self.chat_mut(&id).touch();
                self.save_chat(&id)?;
            }
            self.events.push_back(match (open, out) {
                (true, _) if !was_open => Event::Invited { chat: id, person: by },
                (_, true) if !was_out => Event::GroupLeft { chat: id },
                _ => Event::Group { chat: id },
            });
        }
        for s in own.studies {
            self.on_study(me, self.device(), s, None, now)?;
        }
        self.say_doubts(&doubts);
        Ok(())
    }

    fn on_own_chat(&mut self, o: OwnChat) -> Result<bool> {
        if !self.known_chat(&o.chat) {
            // (Of a group that was deleted here, or that nobody accepted yet, it means nothing. Of
            // one that isn't here yet it will.)
            return Ok(self.groups.contains_key(&o.chat));
        }
        let own: BTreeSet<DeviceId> = o.known.arrived.values().flat_map(|h| h.devices()).copied().filter(|d| self.own_device(d)).collect();
        let c = self.chat_mut(&o.chat);
        let before = c.known.clone();
        for (p, h) in o.known.arrived.iter().filter(|(_, h)| h.fits()) {
            c.known.arrived.entry(*p).or_default().join(&h.only(|d| own.contains(d)));
        }
        for (p, m) in &o.known.read {
            raise(c.known.read.entry(*p).or_default(), m);
        }
        if raise(&mut c.known.mine, &o.known.mine) {
            c.known.late = c.known.late.both(&o.known.late);
        }
        for (d, n) in &o.known.closed {
            // Whoever heard first knows best where it ended.
            let last = c.known.closed.entry(*d).or_insert(*n);
            *last = (*last).min(*n);
        }
        if c.known != before {
            c.touch();
            self.save_chat(&o.chat)?;
            self.settle(&o.chat)?;
            self.events.push_back(Event::ChatChanged { chat: o.chat });
        }
        Ok(true)
    }

    /// An own device asks this one to pass something on.
    fn on_pass(&mut self, device: DeviceId, p: Pass, now: Millis) -> Result<bool> {
        if !matches!(p.rel, Rel::Friend(_) | Rel::Group(_) | Rel::GroupAt(..)) || matches!(p.kind, PASS | CARRIED | CARRY | OWN | OWN_CHAT) {
            return Err(Error::NotAllowed);
        }
        if self.out.contains_key(&p.item) {
            return Ok(true);
        }
        if let Some((chat, _)) = &p.msgs {
            let r: Records = dec(&p.data)?;
            if r.chat != *chat || !self.known_chat(chat) {
                return Ok(false);
            }
            self.on_records(self.me(), None, device, r, true, now)?;
        }
        let mut i = Item::new(p.item, p.rel, p.to, p.kind, if p.msgs.is_some() { vec![] } else { p.data }, now);
        (i.created, i.life, i.passed) = (p.created, p.life.min(CONFIRMED_LIFE), true);
        if let Some((c, m)) = p.msgs {
            let Some(chat) = self.chats.get(&c) else { return Ok(false) };
            if m.iter().any(|m| chat.record(m).is_none()) {
                return Ok(false);
            }
            i.msgs = Some((c, m));
        }
        // Only for someone this device knows too (it may hear of a new friend a moment later).
        if self.secret_of(&i.rel).is_none() {
            return Ok(false);
        }
        self.enqueue(i)?;
        Ok(true)
    }
}

impl Friend {
    /// This friend as two own devices know them, put together. The later comparison of words
    /// decides who they are; the later choice what they may do.
    fn with(&self, o: &Friend, now: Millis) -> Result<Friend> {
        let later = if (o.rev, enc(o)) > (self.rev, enc(self)) { o } else { self };
        let mut f = later.clone();
        let words = if o.compared > self.compared { o } else { self };
        (f.trust, f.root, f.compared, f.heard) = (words.trust.clone(), words.root.clone(), words.compared, words.heard);
        if o.compared == self.compared {
            f.trust.join(&o.trust, now)?;
            f.heard = later.heard;
            f.root = later.root.clone();
        } else {
            f.doubts_us = words.doubts_us;
        }
        Ok(f)
    }
}

// --- receiving ----------------------------------------------------------------------------------

impl Friends {
    /// All mailboxes and whose they are, for the weeks in which something may still lie there
    /// (and two ahead, for clocks that are off).
    fn boxes(&mut self, now: Millis) -> &Boxes {
        let week = parcel::week(now.saturating_add_signed(self.clock.off));
        if self.boxes.as_ref().is_none_or(|b| b.0 != week) {
            let me = self.me();
            let mut m = HashMap::new();
            let mut add = |b: Box_, s: &Secret, to: &[u8; 32]| {
                for w in week.saturating_sub(5)..=week + 2 {
                    m.insert(parcel::address(s, to, w), (b, s.clone(), (w as i64 - week as i64) as i8));
                }
            };
            for (id, c) in &self.codes {
                if let Ok(b) = c.body() {
                    add(Box_::Code(*id), &b.secret, &me.0);
                }
            }
            for (p, x) in &self.pending {
                add(Box_::Code(x.code.id), &x.code.secret, &me.0);
                if let Some(r) = &x.root {
                    add(Box_::Root(*p), r, &me.0);
                }
            }
            // (And where a goodbye is still to be confirmed.)
            let left = |id: &ChatId| self.out.values().any(|i| i.rel == Rel::Group(*id) && i.kind == LEAVE);
            for (id, g) in self.groups.iter().filter(|(id, g)| g.active() || left(id)) {
                g.secrets.iter().for_each(|(_, s)| add(Box_::Group(*id), s, &id.0));
            }
            for (p, f) in self.friends.iter().filter(|(_, f)| !f.blocked) {
                add(Box_::Friend(*p), &f.root, &me.0);
            }
            // (With a vault somewhere this person can come back on a device that isn't known here.)
            // Nor may the last one be deaf after a removal: one that went with it may ask.
            if !self.id.me.cards().alone() {
                add(Box_::Own, &self.id.me.own_secret(), &me.0);
            }
            self.boxes = Some((week, m));
        }
        &self.boxes.as_ref().expect("just made").1
    }

    /// Where to look for parcels. Changes every week and when friends change.
    pub fn mailboxes(&mut self, now: Millis) -> Vec<Mailbox> {
        // Nothing while there is nobody (or no own second device with friends).
        if self.removed_here || !self.settings.on || (self.friends.is_empty() && self.groups.is_empty() && self.pending.is_empty() && self.codes.is_empty()) {
            return vec![];
        }
        let since = now.saturating_sub((crate::outbox::EXPIRY_DAYS + 7) * DAY);
        let mut v: Vec<Mailbox> = self.boxes(now).iter().map(|(a, (b, _, week))| Mailbox { address: *a, since, week: *week, group: matches!(b, Box_::Group(_)) }).collect();
        v.sort_by_key(|m| m.address);
        v
    }

    /// Takes received bytes, from anywhere. `from`: the device at the other end of a direct
    /// connection, none for relays and Drive. An error only says why nothing came of it; there is
    /// nothing to do about it.
    pub fn receive(&mut self, bytes: &[u8], from: Option<&Endpoint>, now: Millis) -> Result<Received> {
        if self.removed_here || !self.settings.on {
            return Err(Error::NotAllowed);
        }
        self.tick(now);
        if !self.offered.is_empty() {
            self.offered.remove(&parcel::parcel_hash(bytes));
        }
        self.take_wire(bytes, from, false, now)
    }

    fn take_wire(&mut self, bytes: &[u8], from: Option<&Endpoint>, carried: bool, now: Millis) -> Result<Received> {
        let o = parcel::outer(bytes)?;
        let (Outer::Parcel(address) | Outer::Piece(address)) = o;
        let found = self.boxes(now).get(&address).cloned();
        if let Outer::Piece(_) = o {
            let (_, secret, _) = found.ok_or(Error::NotForUs)?;
            return match self.pieces.add(bytes, &secret, now)? {
                // A parcel inside, never pieces again.
                (id, Some(whole)) if matches!(parcel::outer(&whole), Ok(Outer::Parcel(_))) => self.take_wire(&whole, from, carried, now).map(|_| Received::Last(id)),
                (_, Some(_)) => Err(Error::Unreadable),
                (id, None) => Ok(Received::Piece(id)),
            };
        }
        let (b, opened) = match found {
            Some((b, secret, _)) => (b, parcel::open(bytes, &self.id.keys.seal, &secret)?),
            None => {
                // The sender's clock may be weeks off: over a direct connection we know who it
                // can be from.
                let e = from.ok_or(Error::NotForUs)?;
                let mut tried = BTreeSet::new();
                let candidates: Vec<(Box_, Secret)> = self.boxes(now).values().map(|(b, s, _)| (*b, s.clone())).collect();
                candidates.into_iter().filter(|(b, _)| self.box_of(b, e)).filter(|(_, s)| tried.insert(s.0)).find_map(|(b, s)| Some((b, parcel::open(bytes, &self.id.keys.seal, &s).ok()?))).ok_or(Error::NotForUs)?
            }
        };
        self.take_letter(b, opened.device, opened.letter, from, bytes.len(), carried, now).map(|()| Received::Done)
    }

    /// Whether a device can be at the other end of a relationship.
    fn box_of(&self, b: &Box_, e: &Endpoint) -> bool {
        match b {
            Box_::Own => self.my_card().has_endpoint(e),
            Box_::Friend(p) => self.friends.get(p).is_some_and(|f| f.card().has_endpoint(e)),
            Box_::Group(g) => self.groups.get(g).is_some_and(|x| x.state.members.iter().any(|m| self.card_of(&m.person, Some(g)).is_some_and(|c| c.has_endpoint(e)))),
            Box_::Code(_) | Box_::Root(_) => true,
        }
    }

    fn allow(&mut self, who: Payer, bytes: usize, now: Millis) -> bool {
        let new = || Quota { since: now, letters: 0, bytes: 0, told: false };
        let q = self.quotas.entry(who).or_insert_with(new);
        if now.abs_diff(q.since) > HOUR {
            *q = new();
        }
        q.letters += 1;
        q.bytes += bytes as u64;
        let most = if matches!(who, Payer::Study(_)) { HOUR_STUDY } else { (HOUR_LETTERS, HOUR_BYTES) };
        let ok = q.letters <= most.0 && q.bytes <= most.1;
        if !ok
            && !std::mem::replace(&mut q.told, true)
            && let Payer::Person(person, _) = who
        {
            self.say_once(Event::TooMuch { person });
        }
        ok
    }

    #[allow(clippy::too_many_arguments)]
    fn take_letter(&mut self, b: Box_, device: DeviceId, l: Letter, from: Option<&Endpoint>, size: usize, carried: bool, now: Millis) -> Result<()> {
        // Who is it, and may that device speak for them?
        let me = self.me();
        let direct = from.is_some() && !carried;
        let (rel, payer) = match b {
            Box_::Own => {
                if l.from != me || device == self.device() {
                    return Err(Error::NotAllowed);
                }
                if self.my_card().device(&device).is_none() {
                    return self.on_new_own(device, &l, now).inspect_err(|e| self.newer(e, me));
                }
                (Rel::Own, None)
            }
            Box_::Friend(p) => {
                let f = self.active(&p).filter(|_| l.from == p).ok_or(Error::NotAllowed)?;
                if f.card().device(&device).is_some() {
                    (Rel::Friend(p), Some(Payer::Person(p, direct)))
                } else if self.brings_card(device, &l) {
                    (Rel::Friend(p), Some(Payer::Odd(p)))
                } else {
                    return Err(Error::NotAllowed);
                }
            }
            Box_::Group(g) => {
                if l.from == me || self.blocked(&l.from) {
                    return Err(Error::NotAllowed);
                }
                let group = self.groups.get(&g).ok_or(Error::Unknown)?;
                if !group.active() && l.kind != RECEIPT {
                    return Err(Error::NotAllowed);
                }
                // (Whoever left isn't in it any more when they say so once more.)
                if (group.has(&l.from) || l.kind == LEAVE) && self.card_of(&l.from, Some(&g)).is_some_and(|c| c.device(&device).is_some()) {
                    (Rel::Group(g), Some(Payer::Person(l.from, direct)))
                } else if l.kind == GROUP || (group.has(&l.from) && self.brings_card(device, &l)) {
                    // A founder's successor or a member with a new device may be ahead of our
                    // list. What they bring says itself whom it is from; the name on the letter
                    // is only a claim, so nobody is charged for it.
                    (Rel::Group(g), Some(Payer::Group(g)))
                } else {
                    return Err(Error::NotAllowed);
                }
            }
            Box_::Code(id) => {
                if !self.allow(Payer::Code(id), size, now) {
                    return Err(Error::TooMany);
                }
                if l.kind == REQUEST && self.codes.contains_key(&id) {
                    if self.on_request(&l, device, now)? {
                        self.confirm_to(Rel::Code(l.from), Who::Device(device), device, l.item);
                    }
                    return Ok(());
                }
                if self.pending.get(&l.from).is_none_or(|p| p.device != device || p.code.id != id) {
                    return Err(Error::NotAllowed);
                }
                (Rel::Code(l.from), None)
            }
            Box_::Root(p) => {
                if l.from != p || self.pending.get(&p).is_none_or(|x| x.device != device) {
                    return Err(Error::NotAllowed);
                }
                (Rel::Root(p), Some(Payer::Person(p, direct)))
            }
        };
        let sent_by = payer;
        let payer = match payer {
            Some(Payer::Person(p, _)) if l.kind == STUDY => Some(Payer::Study(p)),
            p => p,
        };
        let who = if matches!(rel, Rel::Friend(_) | Rel::Group(_)) { Who::Person(l.from) } else { Who::Device(device) };
        let key = (device, l.item);
        let transient = matches!(l.kind, RECEIPT | SIGNAL);
        // Whoever left knows only the secret of then.
        let back = match rel {
            Rel::Group(g) if l.kind == LEAVE => Rel::GroupAt(g, dec::<Leave>(&l.data)?.epoch),
            _ => rel,
        };
        if direct && l.at.abs_diff(now) < HOUR {
            match sent_by {
                Some(Payer::Person(p, _)) if matches!(rel, Rel::Friend(_) | Rel::Group(_)) => drop(self.clock.people.insert(p)),
                None if rel == Rel::Own => drop(self.clock.people.insert(me)),
                _ => {}
            }
        }
        // Once more (the receipt got lost, or a relay repeats itself): costs nobody anything.
        if !transient && self.seen.contains_key(&key) {
            self.confirm_to(back, who, device, l.item);
            return Ok(());
        }
        if payer.is_some_and(|p| !self.allow(p, size, now)) {
            return Err(Error::TooMany);
        }
        let (item, name) = (l.item, l.from);
        let taken = self.take_kind(rel, device, l, direct, carried, now).inspect_err(|e| self.newer(e, name))?;
        if taken && !transient {
            if self.seen.len() > 20_000 {
                self.seen.retain(|_, t| now.abs_diff(*t) < DAY);
                if self.seen.len() > 20_000 {
                    self.seen.clear();
                }
            }
            self.seen.insert(key, now);
            // Only to someone who is known by now.
            let known = match rel {
                Rel::Friend(_) => self.card_of(&name, None).is_some_and(|c| c.device(&device).is_some()),
                Rel::Group(g) => self.card_of(&name, Some(&g)).is_some_and(|c| c.device(&device).is_some()),
                _ => true,
            };
            if known {
                self.confirm_to(back, who, device, item);
            }
        }
        Ok(())
    }

    /// Something of theirs that only a newer n0te can read: said once.
    fn newer(&mut self, e: &Error, person: PersonId) {
        if matches!(e, Error::Newer) {
            self.say_once(Event::Newer { person });
        }
    }

    /// What another own device says about who the own devices are.
    fn take_cards(&mut self, c: Cards, refused: &BTreeSet<StepId>, from: Option<DeviceId>, now: Millis) -> Result<()> {
        let (me, dev, before) = (self.me(), self.device(), self.my_card().clone());
        let clear = self.devices_in_question().is_empty();
        let list = self.id.me.list.clone();
        let m = self.id.me.merge(&c, &dev, now)?;
        let other = self.id.me.list != list;
        if let Some(d) = from.filter(|_| !m.out) {
            // Does it count something that doesn't count here, or the other way round?
            let mut about = self.id.me.list.against(&c);
            about.extend(self.id.me.list.denied(&c, refused));
            // One that isn't on the list may ask that once, if nobody has said yet that it goes
            // (it only went with another one). Else a lost one could ask forever.
            if self.my_card().device(&d).is_none() && !self.id.split.contains_key(&d) && !(!about.is_empty() && self.id.me.list.may_ask(&d)) {
                about.clear();
            }
            // (Only of those on the list: whoever is off could name any number of devices.)
            let was = (self.id.shown.get(&d).copied(), self.id.split.remove(&d));
            if self.my_card().device(&d).is_some() {
                self.id.shown.insert(d, c.mark());
            }
            if !about.is_empty() {
                self.id.split.insert(d, (about.into_iter().collect(), c.clone()));
            }
            if !m.changed && was != (self.id.shown.get(&d).copied(), self.id.split.get(&d).cloned()) {
                self.save_me()?;
            }
        }
        if other && !m.changed {
            self.save_me()?; // it may remember something although nothing follows from it
        }
        if m.changed {
            let own = self.my_card().clone();
            let keep = |d: &DeviceId| own.device(d).is_some();
            self.id.shown.retain(|d, _| keep(d));
            self.boxes = None;
            self.save_me()?;
            self.close(&me, &before)?;
            self.forgive();
            self.drop_done_devices()?;
        }
        if m.out {
            self.removed_here = true;
            self.events.push_back(Event::RemovedHere);
            return Ok(());
        }
        if clear && !self.devices_in_question().is_empty() {
            self.events.push_back(Event::DevicesUnclear);
        }
        // Who is off here and doesn't know it (or sees it differently) hears why. (One that went with
        // another one may be unknown here but for what it says itself.)
        if let Some(d) = from.filter(|d| self.my_card().device(d).is_none() && c.mark() != self.id.me.cards().mark())
            && let Some(d) = self.id.me.cards().entry(&d).or_else(|| c.entry(&d))
            && self.told_off.get(&d.id).is_none_or(|(mark, at)| *mark != c.mark() || now.abs_diff(*at) > HOUR)
        {
            self.told_off.insert(d.id, (c.mark(), now));
            while self.told_off.len() > MAX_TOLD {
                let old = *self.told_off.iter().min_by_key(|x| x.1.1).expect("some").0;
                self.told_off.remove(&old);
            }
            self.tell_off(vec![d], now)?;
        }
        if m.changed {
            self.adopt_all(now)?;
            self.events.push_back(Event::Me);
            // What two devices know was put together here: nobody has heard of that yet.
            if c.mark() != self.id.me.cards().mark() {
                self.tell_card(now)?;
                self.renew_with(&me, now)?;
            }
        }
        Ok(())
    }

    /// An own device that isn't on the list here: it was added, or came back from the vault, and
    /// this one hasn't heard yet; or it was taken off and says something else. Only its list
    /// counts, and only what is signed in there.
    fn on_new_own(&mut self, device: DeviceId, l: &Letter, now: Millis) -> Result<()> {
        if l.kind != OWN {
            return Err(Error::NotAllowed);
        }
        let own: Own = dec(&l.data)?;
        let cards = Cards::meet(own.cards.ok_or(Error::NotAllowed)?)?;
        if !cards.names(&device) {
            return Err(Error::NotAllowed);
        }
        self.take_cards(cards, &own.refused, Some(device), now)?;
        // (Confirmed only to who is on the list now.)
        if self.my_card().device(&device).is_some() || self.removed_here { Ok(()) } else { Err(Error::NotAllowed) }
    }

    /// `device`: which one sent it. The others don't know the item, and it would come again.
    fn confirm_to(&mut self, rel: Rel, who: Who, device: DeviceId, item: ItemId) {
        let r = self.receipts.entry((rel, who, device)).or_default();
        if !r.contains(&item) {
            r.push(item);
        }
    }

    /// Cards may come from a device that isn't believed (yet, or any more): a new one, or one that
    /// objects to having been taken off. The person key has to have signed them.
    fn brings_card(&self, device: DeviceId, l: &Letter) -> bool {
        l.kind == CARD && dec::<CardNews>(&l.data).and_then(|n| Cards::meet(n.cards)).is_ok_and(|c| c.card().person == l.from && c.names(&device))
    }

    /// Ok(true): taken and safely stored; it can be confirmed.
    fn take_kind(&mut self, rel: Rel, device: DeviceId, l: Letter, direct: bool, carried: bool, now: Millis) -> Result<bool> {
        let (p, d) = (l.from, &l.data[..]);
        let group = if let Rel::Group(g) = rel { Some(g) } else { None };
        if let Some(g) = group.and_then(|g| self.groups.get_mut(&g)).filter(|g| !matches!(l.kind, LEAVE | CARD) && g.has(&p) && !g.here.contains(&p)) {
            g.here.insert(p);
            let chat = g.state.id;
            self.save_group(&chat)?;
            self.events.push_back(Event::Group { chat });
        }
        match (rel, l.kind) {
            (_, RECEIPT) => {
                let items: Vec<ItemId> = dec(d)?;
                for i in items.into_iter().take(2000) {
                    self.confirmed(rel, p, device, i, now)?;
                }
                Ok(false)
            }
            (Rel::Code(_), REVEAL) => {
                let id = self.pending.get(&p).ok_or(Error::Unknown)?.code.id;
                self.on_reveal(id, &l, device)
            }
            (Rel::Root(_), CONFIRM) => {
                self.pending.get_mut(&p).ok_or(Error::Unknown)?.theirs = true;
                self.save_pending(&p)?;
                self.complete(&p, now)?;
                Ok(true)
            }
            // Their confirmation once more, after we became friends.
            (Rel::Friend(_), CONFIRM) => Ok(true),
            // Nothing else before both confirmed.
            (Rel::Code(_) | Rel::Root(_), _) => Err(Error::NotAllowed),

            (Rel::Own, OWN) => {
                self.take_own(dec(d)?, Some(device), Some(now))?;
                Ok(!self.removed_here)
            }
            (Rel::Own, OWN_CHAT) => self.on_own_chat(dec(d)?),
            (Rel::Own, PASS) => self.on_pass(device, dec(d)?, now),

            (_, RECORDS) => self.on_records(p, group, device, dec(d)?, direct || carried, now),
            (_, SUMMARY) => {
                let s: Summary = dec(d)?;
                let right = match rel {
                    Rel::Group(g) => s.chat == g,
                    Rel::Friend(_) => s.chat == self.chat_with(&p),
                    _ => true,
                };
                if right { self.on_summary(p, device, s, direct, now) } else { Err(Error::NotAllowed) }
            }
            (Rel::Friend(_) | Rel::Group(_), READ) => {
                let r: Read = dec(d)?;
                let chat = group.unwrap_or_else(|| self.chat_with(&p));
                if r.chat != chat {
                    return Err(Error::NotAllowed);
                }
                // Only marks on our own messages say anything to us, and only on those that exist.
                let own: BTreeSet<DeviceId> = r.marks.keys().copied().filter(|d| self.own_device(d)).collect();
                let c = self.chat_mut(&chat);
                let marks: crate::chat::Marks = r.marks.into_iter().filter(|(d, _)| own.contains(d)).map(|(d, n)| (d, n.min(c.last_number(&d)))).filter(|x| x.1 > 0).collect();
                if !marks.is_empty() && raise(c.known.read.entry(p).or_default(), &marks) {
                    c.touch();
                    self.save_chat(&chat)?;
                    self.events.push_back(Event::State { chat, person: p });
                    self.tell_known(&chat, now)?;
                }
                Ok(true)
            }
            (Rel::Friend(_) | Rel::Group(_), CARD) => {
                let mut n: CardNews = dec(d)?;
                n.cards = Cards::meet(n.cards)?;
                self.on_card(p, group, n, now)
            }
            (Rel::Friend(_), DOUBT) => {
                if self.friends.get(&p).is_some_and(|f| !f.doubts_us) {
                    self.change_friend(&p, now, |f| f.doubts_us = true)?;
                    self.events.push_back(Event::DoubtsUs { person: p });
                }
                Ok(true)
            }
            (Rel::Friend(_) | Rel::Group(_), GROUP) => self.on_group(p, dec(d)?, now),
            (Rel::Friend(_) | Rel::Group(_), GROUP_OUT) => {
                let o: GroupOut = dec(d)?;
                if group.is_some_and(|g| g != o.chat) { Err(Error::Forged) } else { self.on_group_out(p, o, now) }
            }
            (Rel::Group(g), LEAVE) => {
                let l: Leave = dec(d)?;
                if l.chat == g { self.on_leave(p, l, now) } else { Err(Error::Forged) }
            }
            (Rel::Group(_) | Rel::Own, STUDY) => {
                let s: StudyNews = dec(d)?;
                if group.is_some_and(|g| g != s.chat) { Err(Error::Forged) } else { self.on_study(p, device, s, direct.then_some(l.at), now) }
            }
            (Rel::Friend(_), CARRY) if !carried => {
                self.on_carry(p, l.item, dec(d)?, now)?;
                Ok(false) // answered with Taken
            }
            (Rel::Friend(_), TAKEN) => {
                let t: Taken = dec(d)?;
                if let Some((item, way, who)) = self.held_as.get(&t.item).filter(|h| h.1.starts_with("carry ") && h.1.ends_with(&p.to_string())).cloned() {
                    self.holder_says(&item, &way, &who, WayKind::Carrier, t.ok, now)?;
                }
                Ok(false)
            }
            (Rel::Friend(_), CARRIED) if !carried => {
                // What is inside is for us or it isn't; the carrier is done either way.
                let _ = self.take_wire(d, None, true, now);
                Ok(true)
            }
            (Rel::Friend(_) | Rel::Group(_), FILE_WANT) => {
                let w: FileWant = dec(d)?;
                if w.chat != group.unwrap_or_else(|| self.chat_with(&p)) {
                    return Err(Error::NotAllowed);
                }
                // Only what we really offered there, and not once it is deleted.
                let offer = self.own_message(&w.chat, &w.of)?.parts.into_iter().find_map(|x| if let Part::File(f) = x { Some(f).filter(|f| f.hash == w.hash) } else { None });
                if let Some(offer) = offer {
                    self.events.push_back(Event::FileWanted { person: p, offer });
                }
                Ok(true)
            }
            (Rel::Friend(_) | Rel::Group(_), FILE_READY) => {
                let f: FileReady = dec(d)?;
                // Only what was asked for: a place is something the engine goes and fetches from.
                if self.wanted.contains(&(p, f.hash)) {
                    self.events.push_back(Event::FileReady { person: p, hash: f.hash, place: clean_name(&f.place, 4000) });
                }
                Ok(true)
            }
            (Rel::Friend(_) | Rel::Group(_), FILE_GOT) => {
                self.events.push_back(Event::FileTaken { person: p, hash: dec(d)? });
                Ok(true)
            }
            (Rel::Friend(_) | Rel::Group(_) | Rel::Own, LIES_AT) => {
                let l: LiesAt = dec(d)?;
                if l.size as usize > parcel::MAX_PARCEL {
                    return Err(Error::TooBig);
                }
                // It may have come another way meanwhile.
                if !self.seen.contains_key(&(device, l.item)) {
                    // Only so many of each, and what isn't taken isn't confirmed: it comes again.
                    self.offered.retain(|_, (_, t)| now.abs_diff(*t) < 7 * DAY);
                    if !self.offered.contains_key(&l.hash) && self.offered.values().filter(|o| o.0 == p).count() >= LIES {
                        return Err(Error::TooMany);
                    }
                    self.offered.insert(l.hash, (p, now));
                    self.events.push_back(Event::Lies { person: p, place: clean_name(&l.place, 4000), hash: l.hash, size: l.size });
                }
                Ok(true)
            }
            (Rel::Friend(_), SIGNAL) => {
                // Only over an open connection: a relay could bring an old one.
                if direct {
                    let signal = match dec::<Signal>(d)? {
                        Signal::Typing { chat, label } => Signal::Typing { chat, label: clean_name(&label, 200) },
                        Signal::Online { open, label } => Signal::Online { open: open.map(|s| clean_name(&s, 200)), label: label.map(|s| clean_name(&s, 200)) },
                        s => s,
                    };
                    self.events.push_back(Event::Signal { person: p, signal });
                }
                Ok(false)
            }
            // The kinds above in the wrong place.
            (_, k) if KNOWN.contains(&k) => Err(Error::NotAllowed),
            // From a later n0te: not confirmed, so it comes again after the update.
            _ => {
                self.say_once(Event::Newer { person: p });
                Ok(false)
            }
        }
    }

    /// A receipt: from a recipient, or from an own device that took something to pass on.
    fn confirmed(&mut self, rel: Rel, p: PersonId, device: DeviceId, item: ItemId, now: Millis) -> Result<()> {
        if rel == Rel::Own
            && let Some((i, way, who)) = self.held_as.get(&item).cloned()
        {
            return self.holder_says(&i, &way, &who, WayKind::OwnDevice, true, now);
        }
        let Some(i) = self.out.get_mut(&item) else { return Ok(()) };
        // Under the relationship it was sent in, by someone it was sent to.
        let same = i.rel == rel || matches!((i.rel, rel), (Rel::Root(a), Rel::Friend(b)) | (Rel::Friend(a), Rel::Root(b)) if a == b) || matches!((i.rel, rel), (Rel::GroupAt(a, _), Rel::Group(b)) if a == b);
        let Some(t) = i.to.iter_mut().find(|t| same && !t.done && (t.who == Who::Person(p) || t.who == Who::Device(device))) else { return Ok(()) };
        t.done = true;
        let who = t.who;
        let (msgs, open, copy) = (i.msgs.clone(), i.open(), i.clone());
        if open { self.save_item(&copy)? } else { self.drop_item(&item) }
        if let Some(a) = copy.about {
            // They know now where it lies.
            self.now_stored(&a, WayKind::Drive, &|t| t.who == who)?;
        }
        if copy.kind == CARD
            && copy.rel == Rel::Friend(p)
            && let Some(f) = self.friends.get_mut(&p).filter(|f| f.heard != copy.mark)
        {
            f.heard = copy.mark;
            self.save_friend(&p)?;
            self.tell_friend(&p, now)?;
        }
        if p != self.me()
            && let Some((chat, msgs)) = msgs
        {
            let mut there = Have::default();
            msgs.iter().for_each(|m| there.add(*m));
            self.arrived(&chat, p, &there, now)?;
        }
        Ok(())
    }

    /// An own device or a mutual friend took an item, or won't.
    fn holder_says(&mut self, item: &ItemId, way: &str, who: &Who, kind: WayKind, ok: bool, now: Millis) -> Result<()> {
        let Some(i) = self.out.get_mut(item) else { return Ok(()) };
        let t = i.tries.entry(way.to_string()).or_default();
        if !ok {
            t.dead = true;
            return Ok(());
        }
        t.stored = true;
        t.next = now + pause(Outcome::Stored, 1);
        if !i.receipt {
            self.drop_item(item);
            return Ok(());
        }
        let everyone = kind == WayKind::OwnDevice;
        self.now_stored(item, kind, &|t| everyone || t.who == *who)
    }

    fn now_stored(&mut self, item: &ItemId, kind: WayKind, f: &dyn Fn(&To) -> bool) -> Result<()> {
        let Some(i) = self.out.get_mut(item) else { return Ok(()) };
        let mut people = Vec::new();
        for t in i.to.iter_mut().filter(|t| !t.done && t.stored.is_none() && f(t)) {
            t.stored = Some(kind);
            people.push(t.who);
        }
        if people.is_empty() {
            return Ok(());
        }
        let copy = i.clone();
        if let Some((chat, _)) = &copy.msgs {
            for w in &people {
                if let Who::Person(person) = w {
                    self.events.push_back(Event::State { chat: *chat, person: *person });
                }
            }
        }
        self.save_item(&copy)?;
        match copy.about {
            // Where it lies can be read now, so it lies ready itself.
            Some(a) => self.now_stored(&a, WayKind::Drive, &|t| people.contains(&t.who)),
            None => Ok(()),
        }
    }

    /// What happened since the last call.
    pub fn events(&mut self) -> Vec<Event> {
        self.events.drain(..).collect()
    }
}

// --- carrying for others ------------------------------------------------------------------------

fn carry_tag(salt: &[u8; 16], p: &PersonId) -> [u8; 32] {
    hash("n0te friends carry v1", &[salt, &p.0])
}

impl Friends {
    fn on_carry(&mut self, from: PersonId, item: ItemId, c: Carry, now: Millis) -> Result<()> {
        let fits = |i: &mut dyn Iterator<Item = &Item>, count: usize, bytes: usize| {
            let (n, b) = i.fold((0, 0), |(n, b), i| (n + 1, b + i.data.len()));
            n < count && b + c.parcel.len() <= bytes
        };
        let to = self.friends.iter().find(|(p, f)| **p != from && !f.blocked && carry_tag(&c.salt, p) == c.tag).map(|(p, _)| *p);
        let held = |i: &&Item| i.carried.is_some();
        // Handed over twice (its answer got lost): still carried, not carried twice.
        let again = self.out.contains_key(&item);
        let ok = self.settings.carry
            && to.is_some()
            && matches!(parcel::outer(&c.parcel), Ok(Outer::Parcel(_)))
            && (again || (fits(&mut self.out.values().filter(|i| i.carried == Some(from)), CARRY_COUNT, CARRY_BYTES) && fits(&mut self.out.values().filter(held), CARRY_ALL, CARRY_ALL_BYTES)));
        if let Some(to) = to.filter(|_| ok && !again) {
            let mut i = Item::new(item, Rel::Friend(to), vec![Who::Person(to)], CARRIED, c.parcel, now);
            i.carried = Some(from);
            i.direct = true;
            i.life = CARRY_DAYS * DAY;
            self.enqueue(i)?;
        }
        let mut i = Item::new(self.new_id(), Rel::Friend(from), vec![Who::Person(from)], TAKEN, enc(&Taken { item, ok }), now);
        (i.receipt, i.life) = (false, DAY);
        self.enqueue(i)
    }

    /// How much is being carried for others: parcels and bytes.
    pub fn carrying(&self) -> (usize, usize) {
        self.out.values().filter(|i| i.carried.is_some()).fold((0, 0), |(n, b), i| (n + 1, b + i.data.len()))
    }
}

// --- sending ------------------------------------------------------------------------------------

impl Friends {
    fn secret_of(&self, rel: &Rel) -> Option<Secret> {
        match rel {
            Rel::Own => Some(self.id.me.own_secret()),
            Rel::Friend(p) => self.active(p).map(|f| f.root.clone()),
            Rel::Group(g) => self.groups.get(g).map(|g| g.secret().clone()),
            Rel::GroupAt(g, n) => self.groups.get(g).and_then(|g| g.secret_at(*n).cloned()),
            Rel::Code(p) => self.pending.get(p).map(|p| p.code.secret.clone()),
            Rel::Root(p) => self.pending.get(p).and_then(|p| p.root.clone()).or_else(|| self.active(p).map(|f| f.root.clone())),
        }
    }

    fn devices_of(&self, rel: &Rel, who: &Who) -> Vec<Device> {
        let one = |c: Option<&Card>, d: &DeviceId| c.and_then(|c| c.device(d)).cloned().into_iter().collect();
        match (rel, who) {
            (Rel::Own, Who::Device(d)) => one(Some(self.my_card()), d),
            (Rel::Group(g) | Rel::GroupAt(g, _), Who::Person(p)) => self.card_of(p, Some(g)).map(|c| c.devices.clone()).unwrap_or_default(),
            (Rel::Friend(p), _) => self.active(p).map(|f| f.card().devices.clone()).unwrap_or_default(),
            (Rel::Code(p) | Rel::Root(p), Who::Device(d)) => one(self.pending.get(p).map(|x| x.cards.card()).or_else(|| self.active(p).map(Friend::card)), d),
            _ => vec![],
        }
    }

    fn target(&self, rel: &Rel, who: Option<&Who>, devices: &[Device], secret: &Secret, now: Millis) -> Target {
        let hints_of = |c: Option<&Card>| c.map(|c| c.hints.clone()).unwrap_or_default();
        let (person, to, hints) = match rel {
            Rel::Own => (Some(self.me()), self.me().0, self.my_card().hints.clone()),
            Rel::Friend(p) => (Some(*p), p.0, hints_of(self.friends.get(p).map(Friend::card))),
            Rel::Code(p) | Rel::Root(p) => (Some(*p), p.0, hints_of(self.pending.get(p).map(|x| x.cards.card()).or_else(|| self.friends.get(p).map(Friend::card)))),
            Rel::Group(g) | Rel::GroupAt(g, _) => {
                // Everybody's relays.
                let hints: BTreeSet<String> = self.groups.get(g).map(|x| self.others_in(x)).unwrap_or_default().iter().filter_map(|p| self.card_of(p, Some(g))).flat_map(|c| c.hints.clone()).collect();
                (who.and_then(|w| if let Who::Person(p) = w { Some(*p) } else { None }), g.0, hints.into_iter().collect())
            }
        };
        Target { person, endpoints: devices.iter().map(|d| d.endpoint).collect(), address: parcel::address(secret, &to, parcel::week(now.saturating_add_signed(self.clock.off))), hints }
    }

    /// What an item says, as it is now.
    fn data_of(&self, i: &Item) -> Vec<u8> {
        match &i.msgs {
            Some((chat, msgs)) => {
                let c = self.chats.get(chat);
                enc(&Records { chat: *chat, records: msgs.iter().filter_map(|m| c?.record(m).cloned()).collect(), more: i.kind == RECORDS_MORE })
            }
            None => i.data.clone(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn seal(&mut self, item: ItemId, kind: u16, data: Vec<u8>, devices: &[Device], to: &Target, secret: &Secret, now: Millis) -> Result<Vec<u8>> {
        let letter = Letter { item, from: self.me(), at: now, kind, data };
        parcel::seal(&letter, self.device(), &self.id.keys.sign, secret, &to.address, devices, &mut *self.rng)
    }

    /// What to send now over the ways that are there. Call it after every change, when a way
    /// appears, and at least every [`Friends::next`].
    pub fn pump(&mut self, now: Millis, ways: &[&dyn Way]) -> Vec<Dispatch> {
        let mut out = Vec::new();
        if self.removed_here || !self.settings.on {
            return out;
        }
        self.tick(now);
        let _ = self.look(now);
        let _ = self.renew_due(now);
        self.tidy();
        let mut ways: Vec<&dyn Way> = ways
            .iter()
            .copied()
            .filter(|w| match w.kind() {
                WayKind::Relay => self.settings.relays || self.bye.is_some_and(|b| now.abs_diff(b) < HOUR),
                WayKind::Drive => self.settings.drive,
                WayKind::OwnDevice | WayKind::Carrier => false,
                _ => true,
            })
            .collect();
        ways.sort_by_key(|w| (w.kind(), w.delay()));
        self.pump_boards(now);

        for (p, s) in std::mem::take(&mut self.signals) {
            let _ = self.pump_signal(&p, &s, &ways, &mut out, now);
        }
        for ((rel, who, device), items) in std::mem::take(&mut self.receipts) {
            let devices: Vec<Device> = self.devices_of(&rel, &who).into_iter().filter(|d| d.id == device).collect();
            for some in items.chunks(2000) {
                let mut i = Item::new(self.new_id(), rel, vec![who], RECEIPT, enc(&some), now);
                (i.receipt, i.life, i.born) = (false, DAY, self.age.age);
                i.devices = devices.clone();
                self.out.insert(i.id, i);
            }
        }
        let mut order: Vec<(bool, Millis, ItemId)> = self.out.values().map(|i| (i.receipt, i.created, i.id)).collect();
        order.sort();
        for (_, _, id) in order {
            if out.len() >= PUMP {
                break;
            }
            // One that can't be sealed (nobody left to open it) waits; the others go on.
            let _ = self.pump_item(&id, &ways, &mut out, now);
        }
        out
    }

    fn pump_signal(&mut self, p: &PersonId, s: &Signal, ways: &[&dyn Way], out: &mut Vec<Dispatch>, now: Millis) -> Result<()> {
        let rel = Rel::Friend(*p);
        let who = Who::Person(*p);
        let (Some(secret), devices) = (self.secret_of(&rel), self.devices_of(&rel, &who)) else { return Ok(()) };
        let to = self.target(&rel, Some(&who), &devices, &secret, now);
        let Some(w) = ways.iter().find(|w| w.kind().direct() && w.reaches(&to)) else { return Ok(()) };
        let id = self.new_id();
        let wire = self.seal(id, SIGNAL, enc(s), &devices, &to, &secret, now)?;
        self.next_ticket += 1;
        out.push(Dispatch { ticket: self.next_ticket, item: id, way: w.id(), to, wires: vec![wire] });
        Ok(())
    }

    /// Expired things go. Messages stay in the conversation and are compared at the next meeting.
    fn tidy(&mut self) {
        self.tidy_boards();
        let age = self.age;
        let (mut old, mut last) = (Vec::new(), Vec::new());
        for i in self.out.values_mut() {
            let was = i.last;
            let unread = matches!(i.rel, Rel::GroupAt(g, n) if self.groups.get(&g).is_none_or(|g| g.secret_at(n).is_none()));
            if unread || over(&age, i.born, i.life, &mut i.last) {
                old.push((i.id, i.msgs.as_ref().map(|m| m.0)));
            } else if i.last != was {
                last.push(i.clone());
            }
        }
        for i in last {
            let _ = self.save_item(&i);
        }
        for (id, chat) in old {
            self.drop_item(&id);
            if let Some(chat) = chat {
                self.say_once(Event::ChatChanged { chat });
            }
        }
        for p in self.pending.iter_mut().filter_map(|(k, p)| over(&age, p.born, if p.mine { CONFIRMED_LIFE } else { CODE_LIFE }, &mut p.last).then_some(*k)).collect::<Vec<_>>() {
            let _ = self.decline(&p);
        }
        for c in self.codes.iter().filter(|(_, c)| c.used.is_none() && age.age.saturating_sub(c.born) > CODE_LIFE).map(|(k, _)| *k).collect::<Vec<_>>() {
            self.drop_code(&c);
        }
        let done = |id: &ChatId| !self.out.values().any(|i| matches!(i.rel, Rel::Group(g) | Rel::GroupAt(g, _) if g == *id));
        for g in self.groups.iter().filter(|(id, g)| g.deleted && done(id)).map(|(id, _)| *id).collect::<Vec<_>>() {
            self.groups.remove(&g);
            let _ = self.save_group(&g);
        }
        if self.tickets.len() > 10_000 {
            self.tickets.clear();
        }
        let out = &self.out;
        self.held_as.retain(|_, (i, _, _)| out.contains_key(i));
    }

    fn pump_item(&mut self, id: &ItemId, ways: &[&dyn Way], out: &mut Vec<Dispatch>, now: Millis) -> Result<()> {
        let item = self.out[id].clone();
        let Some(secret) = self.secret_of(&item.rel) else { return Err(Error::Unknown) };
        let devices = |t: &To| if item.devices.is_empty() { self.devices_of(&item.rel, &t.who) } else { item.devices.clone() };
        let open: Vec<(Who, Vec<Device>)> = item.to.iter().filter(|t| !t.done).map(|t| (t.who, devices(t))).filter(|(_, d)| !d.is_empty()).collect();
        if open.is_empty() {
            return Err(Error::NoDevice);
        }
        let all: Vec<Device> = open.iter().flat_map(|(_, d)| d.clone()).collect();
        let kind = if item.kind == RECORDS_MORE { RECORDS } else { item.kind };
        // Sealed once for everyone still waiting, when the first way needs it.
        let mut sealed: Option<Vec<u8>> = None;
        // Recipients who aren't being reached directly.
        let mut rest: Vec<Who> = Vec::new();

        for (who, devices) in &open {
            let to = self.target(&item.rel, Some(who), devices, &secret, now);
            let mut direct = false;
            for w in ways.iter().filter(|w| w.kind().direct() && w.reaches(&to)) {
                let name = format!("{} {}", w.id(), who_name(who));
                let t = item.tries.get(&name);
                direct |= t.is_none_or(|t| t.count <= DIRECT_FIRST && !t.dead);
                if !due(t, now) {
                    continue;
                }
                let wire = self.sealed(&mut sealed, &item, kind, &all, &to, &secret, now)?;
                self.dispatch(id, *w, name, Some(*who), to.clone(), Some(vec![wire]).filter(|x| x[0].len() <= w.limit()), out, now)?;
            }
            if !direct {
                rest.push(*who);
            }
        }
        let age = self.age.age;
        if rest.is_empty() || item.direct || item.rests(age, now) {
            return Ok(());
        }
        let handed = out.len();

        // An own device that is connected takes it and passes it on.
        if item.receipt && !item.passed && matches!(item.rel, Rel::Friend(_) | Rel::Group(_)) {
            self.pump_pass(&item, &rest, ways, out, now)?;
        }

        // Relays and Drive: one copy for everybody.
        let to = self.target(&item.rel, None, &all, &secret, now);
        let mut relays = 0;
        let bye = item.kind == CARD && self.bye.is_some_and(|b| item.created.abs_diff(b) < MINUTE) && !item.tries.values().any(|t| t.stored);
        let mut stores: Vec<&&dyn Way> = ways.iter().filter(|w| !w.kind().direct() && w.reaches(&to) && (w.kind() != WayKind::Relay || self.settings.relays || bye)).collect();
        stores.sort_by_key(|w| (w.kind(), w.rank(&to)));
        // The same pieces for every relay: whoever fetches from two sees that it is one thing.
        let mut cut: Option<(usize, Vec<Vec<u8>>)> = None;
        // What is big for relays goes into Drive if there is one; from the second try on (it
        // failed, or nobody fetched it for hours) over relays as well.
        let elsewhere = |len: usize| stores.iter().any(|d| d.kind() == WayKind::Drive && (d.least()..=d.limit()).contains(&len) && item.tries.get(&d.id()).is_none_or(|t| !t.dead && t.count <= 1));
        for w in &stores {
            let name = w.id();
            let t = item.tries.get(&name);
            if w.kind() == WayKind::Relay {
                let failed = t.is_some_and(|t| !t.stored && t.count > 0);
                if relays >= RELAYS || t.is_some_and(|t| t.dead) {
                    continue;
                }
                relays += usize::from(!failed);
            }
            if !due(t, now) {
                continue;
            }
            let wire = self.sealed(&mut sealed, &item, kind, &all, &to, &secret, now)?;
            if wire.len() < w.least() || (w.kind() == WayKind::Relay && elsewhere(wire.len())) {
                continue;
            }
            let wires = match (w.kind(), &cut) {
                (WayKind::Relay, Some((limit, pieces))) if *limit == w.limit() => Some(pieces.clone()),
                (WayKind::Relay, _) if parcel::pieces_needed(wire.len(), w.limit()) <= w.pieces() => {
                    // Always in sealed pieces: what a relay sees has no inner form at all.
                    let pieces = parcel::cut(&wire, &secret, &to.address, w.limit(), &mut *self.rng)?;
                    cut = Some((w.limit(), pieces.clone()));
                    Some(pieces)
                }
                (WayKind::Relay, _) => None,
                _ => Some(vec![wire]).filter(|x| x[0].len() <= w.limit()),
            };
            self.dispatch(id, **w, name, None, to.clone(), wires, out, now)?;
        }

        if self.settings.carriers && !matches!(item.rel, Rel::Own | Rel::Code(_) | Rel::Root(_)) && item.carried.is_none() && !matches!(kind, CARRY | TAKEN | CARRIED) {
            for who in &rest {
                if let Who::Person(p) = who {
                    let wire = self.sealed(&mut sealed, &item, kind, &all, &to, &secret, now)?;
                    self.pump_carry(&item, *p, &wire, ways, out, now)?;
                }
            }
        }
        if item.old(age) && out.len() > handed {
            // For someone who hasn't been there for a month: now and then is enough.
            let copy = self.out.get_mut(id).map(|i| {
                i.rested = now;
                i.clone()
            });
            copy.map_or(Ok(()), |i| self.save_item(&i))?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn sealed(&mut self, cache: &mut Option<Vec<u8>>, item: &Item, kind: u16, devices: &[Device], to: &Target, secret: &Secret, now: Millis) -> Result<Vec<u8>> {
        if cache.is_none() {
            let data = self.data_of(item);
            *cache = Some(self.seal(item.id, kind, data, devices, to, secret, now)?);
        }
        Ok(cache.clone().expect("just made"))
    }

    /// `wires`: None if it is too big for this way.
    #[allow(clippy::too_many_arguments)]
    fn dispatch(&mut self, id: &ItemId, w: &dyn Way, name: String, who: Option<Who>, to: Target, wires: Option<Vec<Vec<u8>>>, out: &mut Vec<Dispatch>, now: Millis) -> Result<()> {
        let Some(i) = self.out.get_mut(id) else { return Ok(()) };
        let t = i.tries.entry(name.clone()).or_default();
        let Some(wires) = wires else {
            t.dead = true; // too big for this way
            return Ok(());
        };
        t.count += 1;
        // In case nobody ever says how it went.
        t.next = now + pause(Outcome::Failed, t.count).max(MINUTE);
        self.next_ticket += 1;
        self.tickets.insert(self.next_ticket, Ticket { item: *id, way: name, kind: w.kind(), who, count: t.count });
        out.push(Dispatch { ticket: self.next_ticket, item: *id, way: w.id(), to, wires });
        Ok(())
    }

    fn pump_pass(&mut self, item: &Item, rest: &[Who], ways: &[&dyn Way], out: &mut Vec<Dispatch>, now: Millis) -> Result<()> {
        let secret = self.id.me.own_secret();
        for own in self.others() {
            let devices = self.devices_of(&Rel::Own, &own);
            let to = self.target(&Rel::Own, Some(&own), &devices, &secret, now);
            let name = format!("own {}", who_name(&own));
            let Some(w) = ways.iter().find(|w| w.kind().direct() && w.reaches(&to)) else { continue };
            if !due(item.tries.get(&name), now) {
                continue;
            }
            let as_item = as_id(hash("n0te friends pass v1", &[&item.id, who_name(&own).as_bytes()]));
            let data = enc(&Pass {
                item: item.id,
                rel: item.rel,
                to: rest.to_vec(),
                kind: if item.kind == RECORDS_MORE { RECORDS } else { item.kind },
                data: self.data_of(item),
                msgs: item.msgs.clone(),
                created: item.created,
                life: item.life,
            });
            let wire = self.seal(as_item, PASS, data, &devices, &to, &secret, now)?;
            self.held_as.insert(as_item, (item.id, name.clone(), own));
            self.dispatch(&item.id, *w, name, Some(own), to, Some(vec![wire]).filter(|x| x[0].len() <= w.limit()), out, now)?;
        }
        Ok(())
    }

    fn pump_carry(&mut self, item: &Item, p: PersonId, wire: &[u8], ways: &[&dyn Way], out: &mut Vec<Dispatch>, now: Millis) -> Result<()> {
        let mut asked = item.tries.iter().filter(|(n, t)| n.starts_with(&format!("carry {p}")) && !t.dead).count();
        for m in self.friends.iter().filter(|(m, f)| **m != p && !f.blocked).map(|(m, _)| *m).collect::<Vec<_>>() {
            let (rel, who) = (Rel::Friend(m), Who::Person(m));
            let name = format!("carry {p} {m}");
            let t = item.tries.get(&name);
            if !due(t, now) || (t.is_none() && asked >= CARRIERS) {
                continue;
            }
            let Some(secret) = self.secret_of(&rel) else { continue };
            let devices = self.devices_of(&rel, &who);
            let to = self.target(&rel, Some(&who), &devices, &secret, now);
            let Some(w) = ways.iter().find(|w| w.kind().direct() && w.reaches(&to)) else { continue };
            asked += usize::from(t.is_none());
            let salt = random(&mut *self.rng);
            let as_item = as_id(hash("n0te friends carried v1", &[&item.id, &p.0, &m.0]));
            let data = enc(&Carry { salt, tag: carry_tag(&salt, &p), parcel: wire.to_vec() });
            let bytes = self.seal(as_item, CARRY, data, &devices, &to, &secret, now)?;
            self.held_as.insert(as_item, (item.id, name.clone(), Who::Person(p)));
            self.dispatch(&item.id, *w, name, Some(who), to, Some(vec![bytes]).filter(|x| x[0].len() <= w.limit()), out, now)?;
        }
        Ok(())
    }

    /// How a dispatch went.
    pub fn sent(&mut self, ticket: u64, how: Outcome, now: Millis) -> Result<()> {
        let Some(t) = self.tickets.remove(&ticket) else { return Ok(()) };
        let Some(i) = self.out.get_mut(&t.item) else { return Ok(()) };
        let holder = t.way.starts_with("own ") || t.way.starts_with("carry ");
        if let Some(x) = i.tries.get_mut(&t.way).filter(|x| !(holder && x.stored)) {
            x.next = now + pause(how, t.count);
            x.dead |= how == Outcome::Refused;
            x.stored = how == Outcome::Stored;
        }
        if !i.receipt && !holder && matches!(how, Outcome::Handed | Outcome::Stored) {
            self.drop_item(&t.item);
            return Ok(());
        }
        // Direct ways store nothing, whatever they say.
        if how == Outcome::Stored && matches!(t.kind, WayKind::Relay | WayKind::Drive) {
            self.now_stored(&t.item, t.kind, &|x| t.who.is_none_or(|w| w == x.who))?;
        }
        Ok(())
    }

    /// A dispatch lies somewhere the recipient can't look by themselves (Drive): `place` is told
    /// to them in a small letter, over any way. "Liegt bereit" only counts from when that letter
    /// lies ready or has arrived. `hash` ([`crate::parcel::parcel_hash`]) and `size` are those of
    /// what was put there.
    pub fn placed(&mut self, ticket: u64, place: &str, hash: [u8; 16], size: u32, now: Millis) -> Result<()> {
        let Some(t) = self.tickets.remove(&ticket) else { return Ok(()) };
        let letter = self.new_id();
        let Some(i) = self.out.get_mut(&t.item) else { return Ok(()) };
        if let Some(x) = i.tries.get_mut(&t.way) {
            (x.next, x.stored) = (now + pause(Outcome::Stored, t.count), true);
        }
        let old = i.told_by.replace(letter);
        let to = i.to.iter().filter(|t| !t.done).map(|t| t.who).collect();
        let mut l = Item::new(letter, i.rel, to, LIES_AT, enc(&LiesAt { item: t.item, place: place.into(), hash, size }), now);
        (l.about, l.life) = (Some(t.item), i.life);
        let copy = i.clone();
        self.save_item(&copy)?;
        if let Some(o) = old {
            self.drop_item(&o);
        }
        self.enqueue(l)
    }

    /// Whether an item ([`Dispatch::item`]) is still waiting for a receipt. Once it isn't, what
    /// was put into Drive for it can go.
    pub fn on_its_way(&self, item: &[u8; 16]) -> bool {
        self.out.contains_key(item)
    }

    /// How far the world's clock is ahead of this device's (milliseconds, negative: behind), as
    /// relays say: it decides which week's mailboxes are used. Not kept over a restart.
    ///
    /// Say it whenever at least two relays agree on it, also when it is 0 and nothing changed:
    /// only then the time counts in full that passed while n0te didn't run (else a day at most).
    pub fn set_clock_off(&mut self, off: i64) {
        (self.clock.off, self.clock.relays) = (off, true);
    }

    /// All relays friends named as theirs. (A stranger whose code was scanned can name any address
    /// here: whoever connects takes only wss:// ones, and none in the own network.)
    pub fn hints(&self) -> Vec<String> {
        let friends = self.friends.values().filter(|f| !f.blocked).map(Friend::card);
        let all: BTreeSet<&String> = friends.chain(self.pending.values().map(|p| p.cards.card())).flat_map(|c| &c.hints).collect();
        all.into_iter().cloned().collect()
    }

    /// When to pump again at the latest, if nothing happens before.
    pub fn next(&self, now: Millis) -> Millis {
        let soon = self.out.values().flat_map(|i| i.tries.values()).filter(|t| !t.dead).map(|t| t.next).filter(|t| *t > now).chain(self.boards_next()).min().unwrap_or(now + HOUR);
        let renew = self.renewed.values().filter(|r| r.1).map(|r| r.0 + RENEW_PAUSE).min().unwrap_or(soon);
        soon.min(renew).clamp(now + 1000, now + HOUR)
    }

    /// How many messages haven't reached everybody yet (for "3 warten").
    pub fn waiting(&self) -> usize {
        self.out.values().filter(|i| i.msgs.is_some() && i.rel != Rel::Own).count()
    }
}

mod study;

#[cfg(test)]
mod hostile;
#[cfg(test)]
mod lab;
#[cfg(test)]
mod review;
#[cfg(test)]
mod second;
#[cfg(test)]
mod third;

#[cfg(test)]
mod tests {
    use super::lab::*;
    use super::*;

    #[test]
    fn time_counts_in_full_once_others_agree_before_and_after() {
        let right = || Clock { relays: true, ..Clock::default() };
        // Opened every third day.
        let (mut a, mut alone) = (Age::default(), Age::default());
        for i in 0..=10 {
            let now = T + 3 * i * DAY;
            a.step(now, &mut right()); // the leap: nobody has said anything since
            a.step(now, &mut right());
            alone.step(now, &mut Clock::default());
        }
        assert_eq!((a.age, alone.age), (30 * DAY, 10 * DAY));
        // A clock that stood in 1970 and was put right: that it is right now says nothing about before.
        let mut a = Age::default();
        a.step(DAY, &mut Clock::default());
        for now in [T, T, T + HOUR] {
            a.step(now, &mut right());
        }
        assert_eq!(a.age, DAY + HOUR);
        // A year ahead for a day, and back.
        for (now, right) in [(T + 365 * DAY, Clock::default()), (T + 366 * DAY, Clock::default()), (T + 3 * DAY, Clock::default()), (T + 3 * DAY, right())] {
            a.step(now, &mut { right });
        }
        assert_eq!(a.age, DAY + 3 * DAY);
        // One friend alone may lie, and relays that say it is wrong are believed.
        let people = |n: u8| Clock { people: (0..n).map(|i| PersonId([i; 32])).collect(), ..Clock::default() };
        assert_eq!([1, 2].map(|n| people(n).right()), [false, true]);
        assert!(!Clock { off: 2 * HOUR as i64, relays: true, ..people(2) }.right());
    }

    #[test]
    fn nothing_goes_without_a_last_chance() {
        let at = |age: u64, ran: u64, last: &mut Millis| over(&Age { age: age * DAY + 1, ran: ran * DAY, ..Age::default() }, 0, 30 * DAY, last);
        let mut last = 0;
        assert_eq!([at(29, 29, &mut last), at(30, 30, &mut last), at(31, 31, &mut last)], [false, false, true]);
        // n0te didn't run for a long time, which is counted a moment after it was opened.
        let mut last = 0;
        assert_eq!([at(31, 31, &mut last), at(90, 31, &mut last), at(91, 32, &mut last)], [false, false, true]);
    }

    #[test]
    fn a_pause_is_no_chance_to_do_something() {
        let (mut a, mut last) = (Age::default(), 0);
        let mut to = |now: Millis| {
            a.step(now, &mut Clock::default());
            over(&a, 0, 2 * DAY, &mut last)
        };
        // Over before the pause already: opened again it stays for that day, and goes then.
        assert_eq!([T, T + DAY, T + 2 * DAY, T + 3 * DAY].map(&mut to), [false; 4]);
        let later = T + 60 * DAY;
        assert_eq!([later, later + HOUR, later + 7 * HOUR].map(&mut to), [false, false, true]);
        // Opened every third day only: it goes too.
        let (mut a, mut last) = (Age::default(), 0);
        let gone = (0..20u64).find(|n| {
            a.step(T + n * 3 * DAY, &mut Clock::default());
            over(&a, 0, 2 * DAY, &mut last)
        });
        assert_eq!(gone, Some(5));
    }

    #[test]
    fn who_writes_directly_says_what_time_it_is() {
        let r = Root::new("time");
        let mut now = T;
        let (mut a, mut l, mut m) = (r.person(1, "Alex"), r.person(2, "Lea"), r.person(3, "Max"));
        befriend(&mut a, &mut l, &mut now);
        befriend(&mut a, &mut m, &mut now);
        meet(&mut a, &mut l, &mut now);
        meet(&mut a, &mut m, &mut now);
        assert!(a.clock.right());
        now += 5 * DAY;
        let _ = a.pump(now, &[]);
        assert!(!a.clock.right());
        let (cl, cm) = (l.chat_with(&a.me()), m.chat_with(&a.me()));
        say(&mut l, &cl, "x", now);
        one_way(&mut l, &mut a, now);
        assert!(!a.clock.right(), "one alone isn't enough");
        // Max' clock stands wrong.
        say(&mut m, &cm, "x", now + 3 * HOUR);
        one_way(&mut m, &mut a, now + 3 * HOUR);
        let from = m.id.endpoint;
        let d = m.pump(now + 5 * DAY, &[&Open(vec![a.id.endpoint])]);
        d.iter().flat_map(|d| &d.wires).for_each(|w| drop(a.receive(w, Some(&from), now + 3 * HOUR)));
        assert_eq!(a.clock.people.len(), 2);
    }

    #[test]
    fn a_letter_of_a_later_kind_waits_for_the_update() {
        let (r, mut now) = (Root::new("later"), T);
        let (mut a, mut b) = (r.person(1, "Alex"), r.person(2, "Lea"));
        befriend(&mut a, &mut b, &mut now);
        let (pa, pb) = (a.me(), b.me());
        talk(&mut a, &mut b, &mut now, 2);
        assert!(a.out.is_empty());
        b.events();

        a.post(Rel::Friend(pb), vec![Who::Person(pb)], 700, vec![1, 2, 3], None, now).unwrap();
        let chat = a.chat_with(&pb);
        say(&mut a, &chat, "danach", now);
        talk(&mut a, &mut b, &mut now, 5);
        // What b knows arrives; the other one is said once and stays with the sender.
        assert_eq!(b.chat(&chat).unwrap().len(), 1);
        assert_eq!(b.events().iter().filter(|e| matches!(e, Event::Newer { person } if *person == pa)).count(), 1);
        assert_eq!(a.out.values().map(|i| i.kind).collect::<Vec<_>>(), [700]);
        // It is tried again, for the day b is up to date, but not without end.
        let start = now;
        assert!((0..24 * 60).map(|i| one_way(&mut a, &mut b, start + i * MINUTE).len()).sum::<usize>() >= 1);
        now += DAY;
        assert_eq!(a.out.len(), 1);
        for _ in 0..31 {
            now += DAY;
            talk(&mut a, &mut b, &mut now, 1);
        }
        assert!(a.out.is_empty());
    }
}
