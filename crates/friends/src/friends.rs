//! [`Friends`]: everything together, as one state machine.
//!
//! Nothing here waits or connects. Calls change the state and the folder; what has to go out
//! leaves through [`Friends::pump`], what happened through [`Friends::events`].

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::chat::{Chat, ChatId, Message, MsgId, Say, raise};
use crate::codec::{clean, dec, enc};
use crate::contact::{Code, CodeBody, MAX_HINT, MAX_HINTS, OwnCode, Pending, Request, code_until, commit, finish};
use crate::content::{FileOffer, Part, Place};
use crate::crypto::{Random, Secret, hash, random, seal_public, sign_public};
use crate::group::{Group, GroupNews, MAX_MEMBERS, Member, SignedState, State as GroupState, lock_of};
use crate::news::*;
use crate::outbox::{CARRY_DAYS, Dispatch, Item, ItemId, Outcome, Rel, State, Target, To, Way, WayKind, Who, due, pause};
use crate::parcel::{self, Address, Letter, Outer, Pieces};
use crate::person::{Card, Cards, Device, DeviceId, DeviceKeys, Endpoint, Me, PersonId, pair};
use crate::store::Store;
use crate::{DAY, Error, HOUR, MINUTE, Millis, Result, hex};

/// How many friends one can have.
const MAX_FRIENDS: usize = 200;
const MAX_GROUPS: usize = 50;
/// Per friend and hour, before letters are left for later.
const HOUR_LETTERS: u32 = 4000;
const HOUR_BYTES: u64 = 64 << 20;
/// How much of others' records one conversation keeps.
const MAX_CHAT: usize = 100_000;
const MAX_CHAT_BYTES: usize = 128 << 20;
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
    cards: Cards,
    root: Secret,
    blocked: bool,
    rules: Rules,
    since: Millis,
    hints: Vec<String>,
    /// Counts up with every change here, for the other own devices.
    rev: u64,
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

/// What happened, for the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Someone wants to be a friend. `same_name`: a friend already has this name (perhaps a new
    /// device without the old key, perhaps someone else: say so, never replace).
    Request { person: PersonId, name: String, same_name: Option<PersonId> },
    /// The four words are there to compare.
    Words { person: PersonId },
    /// Both confirmed.
    Friend { person: PersonId },
    /// A friend's name, picture or devices changed (or, from an own device, anything about them).
    FriendChanged { person: PersonId },
    /// A friend's card was refused: signed by a device unknown here. Say that something is odd
    /// and that comparing words again settles it.
    CardRefused { person: PersonId },
    /// `ask`: it holds things and this friend may not send them without asking.
    Message { chat: ChatId, id: MsgId, person: PersonId, quiet: bool, ask: bool },
    /// Something in a conversation changed (edit, deletion, done, read elsewhere).
    ChatChanged { chat: ChatId },
    State { chat: ChatId, person: PersonId },
    Group { chat: ChatId },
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
    Lies { person: PersonId, place: String, hash: [u8; 16], size: u32 },
    Signal { person: PersonId, signal: Signal },
    /// They have a newer n0te: something waits there until this one is updated.
    Newer { person: PersonId },
    /// More than anyone writes: left for later.
    TooMuch { person: PersonId },
    /// The own devices or name changed.
    Me,
    /// This device was taken off the own list: friends stop here.
    RemovedHere,
    /// A file in the folder was damaged and set aside.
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
    pub last: Option<Message>,
    pub unread: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupInfo {
    pub chat: ChatId,
    pub name: String,
    pub founder: PersonId,
    pub members: Vec<(PersonId, String)>,
    /// Not a member any more.
    pub out: bool,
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
    hints: Vec<String>,
}

pub struct Friends {
    store: Store,
    _lock: fs::File,
    rng: Box<dyn Random>,
    id: Identity,
    /// This device is off the own list.
    removed_here: bool,
    settings: Settings,
    friends: BTreeMap<PersonId, Friend>,
    removed: BTreeMap<PersonId, u64>,
    groups: BTreeMap<ChatId, Group>,
    chats: BTreeMap<ChatId, Chat>,
    codes: BTreeMap<[u8; 16], OwnCode>,
    pending: BTreeMap<PersonId, Pending>,
    out: BTreeMap<ItemId, Item>,
    receipts: BTreeMap<(Rel, Who), Vec<ItemId>>,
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
    /// See [`Friends::set_clock_off`].
    clock_off: i64,
    quotas: BTreeMap<PersonId, Quota>,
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
        enc(&self.keys.entry(self.endpoint, &self.name, now))
    }
}

// --- opening ------------------------------------------------------------------------------------

impl Friends {
    pub fn exists(dir: &Path) -> bool {
        dir.join("me.bin").exists() || dir.join("me.broken").exists()
    }

    /// The first device of a new person.
    pub fn create(dir: &Path, name: &str, colour: u32, endpoint: Endpoint, device: &str, now: Millis, mut rng: Box<dyn Random>) -> Result<Friends> {
        let keys = DeviceKeys::new(&mut *rng);
        let me = Me::create(name, colour, keys.entry(endpoint, device, now), &keys, &mut *rng);
        Self::start(dir, Identity { keys, endpoint, me, hints: vec![] }, rng, true)
    }

    fn start(dir: &Path, id: Identity, rng: Box<dyn Random>, durable: bool) -> Result<Friends> {
        if Self::exists(dir) {
            return Err(Error::InUse);
        }
        let store = Store::open(dir, durable)?;
        store.put("me.bin", &id)?;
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
        // Never a new person in place of a damaged one: that has to be said.
        let mut id: Identity = store.get("me.bin")?.ok_or(Error::KeyDamaged)?;
        id.me.cards = Cards::meet(id.me.cards)?;
        let settings = store.get("settings.bin")?.unwrap_or_default();
        let removed = store.get("removed.bin")?.unwrap_or_default();
        let mut friends = BTreeMap::new();
        for (_, mut f) in store.all::<Friend>("friends")? {
            f.cards = Cards::meet(f.cards)?;
            friends.insert(f.cards.card().person, f);
        }
        let mut groups = BTreeMap::new();
        for (_, g) in store.all::<Group>("groups")? {
            let g = g.read()?;
            groups.insert(g.state.id, g);
        }
        let codes = store.all::<OwnCode>("codes")?.into_iter().filter_map(|(_, c)| Some((c.body().ok()?.id, c))).collect();
        let mut pending = BTreeMap::new();
        for (_, mut p) in store.all::<Pending>("pending")? {
            p.cards = Cards::meet(p.cards)?;
            p.code.cards = Cards::meet(p.code.cards)?;
            pending.insert(p.cards.card().person, p);
        }
        let out = store.all::<Item>("out")?.into_iter().map(|(_, i)| (i.id, i)).collect();
        let mut chats = BTreeMap::new();
        let mut names: BTreeSet<String> = store.names("chats", "loro")?.into_iter().collect();
        names.extend(store.names("chats", "log")?);
        for n in names {
            if let Ok(id) = n.parse::<ChatId>() {
                chats.insert(id, Chat::load(id, &mut store, &mut *rng)?);
            }
        }
        let removed_here = id.me.cards.card().device(&id.keys.id()).is_none();
        let events = store.damaged.drain(..).map(|file| Event::Damaged { file }).collect();
        Ok(Friends {
            store,
            _lock: lock,
            rng,
            id,
            removed_here,
            settings,
            friends,
            removed,
            groups,
            chats,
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
            clock_off: 0,
            quotas: BTreeMap::new(),
            events,
        })
    }

    // --- small helpers ---

    fn me(&self) -> PersonId {
        self.id.me.cards.card().person
    }
    fn device(&self) -> DeviceId {
        self.id.keys.id()
    }
    fn new_id(&mut self) -> ItemId {
        random(&mut *self.rng)
    }
    fn others(&self) -> Vec<Who> {
        let me = self.device();
        self.id.me.cards.card().devices.iter().filter(|d| d.id != me).map(|d| Who::Device(d.id)).collect()
    }
    fn save_me(&self) -> Result<()> {
        self.store.put("me.bin", &self.id)
    }
    fn save_friend(&mut self, p: &PersonId) -> Result<()> {
        self.boxes = None;
        let name = format!("friends/{p}.bin");
        match self.friends.get(p) {
            Some(f) => self.store.put(&name, f),
            None => self.store.remove(&name),
        }
    }
    fn save_group(&mut self, g: &ChatId) -> Result<()> {
        self.boxes = None;
        match self.groups.get(g) {
            Some(x) => self.store.put(&format!("groups/{g}.bin"), x),
            None => self.store.remove(&format!("groups/{g}.bin")),
        }
    }
    fn save_pending(&mut self, p: &PersonId) -> Result<()> {
        self.boxes = None;
        match self.pending.get(p) {
            Some(x) => self.store.put(&format!("pending/{p}.bin"), x),
            None => self.store.remove(&format!("pending/{p}.bin")),
        }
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
    fn enqueue(&mut self, item: Item) -> Result<()> {
        if item.to.is_empty() {
            return Ok(());
        }
        if let Some(r) = item.replace.clone() {
            self.drop_items(|i| i.rel == item.rel && i.replace.as_ref() == Some(&r));
        }
        self.save_item(&item)?;
        self.out.insert(item.id, item);
        Ok(())
    }

    fn post(&mut self, rel: Rel, to: Vec<Who>, kind: u16, data: Vec<u8>, replace: Option<&str>, now: Millis) -> Result<()> {
        let mut i = Item::new(self.new_id(), rel, to, kind, data, now);
        i.replace = replace.map(str::to_string);
        self.enqueue(i)
    }

    /// The best card known of a person: their own as a friend before a group's list.
    fn card_of(&self, p: &PersonId, group: Option<&ChatId>) -> Option<&Card> {
        if *p == self.me() {
            return Some(self.id.me.cards.card());
        }
        if let Some(f) = self.friends.get(p) {
            return Some(f.cards.card());
        }
        match group {
            Some(g) => self.groups.get(g)?.card(p),
            None => self.groups.values().filter(|g| !g.out).filter_map(|g| g.card(p)).max_by_key(|c| c.counter),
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
        self.id.me.cards.card()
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

    /// Where friends can deliver (relays this person reads); they are told.
    pub fn set_hints(&mut self, hints: Vec<String>, now: Millis) -> Result<()> {
        if hints.len() > MAX_HINTS || hints.iter().any(|h| h.len() > MAX_HINT) {
            return Err(Error::TooMany);
        }
        if hints != self.id.hints {
            self.id.hints = hints;
            self.save_me()?;
            self.tell_card(now)?;
        }
        Ok(())
    }

    pub fn set_name(&mut self, name: &str, colour: u32, now: Millis) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error::Empty);
        }
        self.change_card(now, |c| {
            c.name = name.into();
            c.colour = colour;
        })
    }

    fn change_card(&mut self, now: Millis, f: impl FnOnce(&mut Card)) -> Result<()> {
        let key = self.id.keys.sign.clone();
        self.id.me.change(&key, f)?;
        self.save_me()?;
        self.boxes = None;
        self.tell_card(now)?;
        self.events.push_back(Event::Me);
        Ok(())
    }

    /// The card to every friend, group and own device.
    fn tell_card(&mut self, now: Millis) -> Result<()> {
        let data = enc(&CardNews { cards: self.id.me.cards.clone(), hints: self.id.hints.clone() });
        for p in self.friends.iter().filter(|(_, f)| !f.blocked).map(|(p, _)| *p).collect::<Vec<_>>() {
            self.post(Rel::Friend(p), vec![Who::Person(p)], CARD, data.clone(), Some("card"), now)?;
        }
        for g in self.groups.keys().copied().collect::<Vec<_>>() {
            let to = self.mates(&g).into_iter().filter(|p| !self.friends.contains_key(p)).map(Who::Person).collect();
            self.post(Rel::Group(g), to, CARD, data.clone(), Some("card"), now)?;
        }
        self.tell_own(Own { cards: Some(self.id.me.cards.clone()), ..Own::default() }, "card", now)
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
            cards: Some(self.id.me.cards.clone()),
            friends: self.friends.iter().map(|(p, f)| (*p, f.clone())).collect(),
            removed: self.removed.iter().map(|(p, r)| (*p, *r)).collect(),
            groups: self.groups.values().cloned().collect(),
            settings: Some(self.settings.clone()),
        }
    }

    /// Puts a new device on the list. The answer holds the person's secret key and all of this
    /// device's friends and conversations: only over the encrypted pairing connection.
    pub fn add_device(&mut self, entry: &[u8], now: Millis) -> Result<Vec<u8>> {
        let d: Device = dec(entry)?;
        if d.endpoint == self.id.endpoint {
            return Err(Error::Yourself);
        }
        if self.my_card().devices.iter().any(|x| x.id == d.id) {
            return Ok(enc(&self.bundle(None, true)));
        }
        // The same device again (n0te installed anew there): its old entry goes.
        self.change_card(now, |c| {
            let old: Vec<DeviceId> = c.devices.iter().filter(|x| x.endpoint == d.endpoint).map(|x| x.id).collect();
            c.devices.retain(|x| !old.contains(&x.id));
            c.gone.extend(old);
            c.devices.push(d);
        })?;
        Ok(enc(&self.bundle(None, true)))
    }

    /// The other side of [`Friends::add_device`].
    pub fn join(dir: &Path, new: NewDevice, bundle: &[u8], rng: Box<dyn Random>) -> Result<Friends> {
        let b: Bundle = dec(bundle)?;
        let cards = Cards::meet(b.own.cards.clone().ok_or(Error::Unreadable)?)?;
        if cards.card().person.0 != sign_public(&b.secret) || cards.card().device(&new.keys.id()).is_none() {
            return Err(Error::Forged);
        }
        let me = Me { secret: b.secret.clone(), cards };
        Self::start(dir, Identity { keys: new.keys, endpoint: new.endpoint, me, hints: vec![] }, rng, true)?.filled(b)
    }

    /// All of it or nothing: a half-filled folder doesn't count as this person's.
    fn filled(mut self, b: Bundle) -> Result<Friends> {
        match self.fill(b) {
            Ok(()) => Ok(self),
            Err(e) => {
                self.store.remove("me.bin")?;
                Err(e)
            }
        }
    }

    fn fill(&mut self, b: Bundle) -> Result<()> {
        self.take_own(b.own)?;
        for (id, bytes) in b.chats {
            self.chat_mut(&id).unpack(&bytes)?;
            self.save_chat(&id)?;
        }
        self.events.clear();
        Ok(())
    }

    /// Takes a device off the list ("Gerät verloren"): friends are told, nothing is sealed to it
    /// any more, and it is not believed any more. Groups this person founded get new secrets.
    pub fn remove_device(&mut self, d: &DeviceId, now: Millis) -> Result<()> {
        if self.my_card().device(d).is_none() {
            return Err(Error::Unknown);
        }
        if *d == self.device() {
            return Err(Error::NotAllowed);
        }
        self.change_card(now, |c| {
            c.devices.retain(|x| x.id != *d);
            c.gone.push(*d);
        })?;
        self.drop_done_devices()?;
        let me = self.me();
        for g in self.groups.values().filter(|g| g.state.founder == me && !g.out).map(|g| g.state.id).collect::<Vec<_>>() {
            self.renew(&g, now, |_| ())?;
        }
        Ok(())
    }

    /// Items for own devices that are gone.
    fn drop_done_devices(&mut self) -> Result<()> {
        let own: Vec<Who> = self.others();
        for id in self.out.values().filter(|i| i.rel == Rel::Own).map(|i| i.id).collect::<Vec<_>>() {
            let i = self.out.get_mut(&id).expect("listed");
            i.to.retain(|t| own.contains(&t.who));
            if !i.open() {
                self.drop_item(&id);
            }
        }
        Ok(())
    }

    /// Everything for the cloud vault. The caller encrypts it. Each call makes a new recovery
    /// key, which only this answer holds (friends learn its public half), so a lost device can't
    /// use it: put the newest answer into the vault, then forget it.
    pub fn vault(&mut self, chats: bool, now: Millis) -> Result<Vec<u8>> {
        let recovery = Secret::new(&mut *self.rng);
        let public = sign_public(&recovery);
        self.change_card(now, |c| {
            c.recovery.push(public);
            let n = c.recovery.len();
            c.recovery.drain(..n.saturating_sub(2));
        })?;
        Ok(enc(&self.bundle(Some(recovery), chats)))
    }

    /// The person back from the vault, on a new device. `lost`: all devices from before are gone
    /// (else they stay on the list).
    #[allow(clippy::too_many_arguments)]
    pub fn restore(dir: &Path, vault: &[u8], endpoint: Endpoint, device: &str, lost: bool, now: Millis, mut rng: Box<dyn Random>) -> Result<Friends> {
        let b: Bundle = dec(vault)?;
        let mut me = Me { secret: b.secret.clone(), cards: Cards::meet(b.own.cards.clone().ok_or(Error::Unreadable)?)? };
        if me.cards.card().person.0 != sign_public(&me.secret) {
            return Err(Error::Forged);
        }
        let keys = DeviceKeys::new(&mut *rng);
        let entry = keys.entry(endpoint, device, now);
        me.change(b.recovery.as_ref().ok_or(Error::Unreadable)?, |c| {
            if lost {
                let old = std::mem::take(&mut c.devices);
                c.gone.extend(old.iter().map(|d| d.id));
            }
            c.devices.push(entry);
            // The vault may be older than the last card friends saw: go well past it.
            c.counter += RESTORE_LEAP;
        })?;
        let cards = me.cards.clone();
        let mut f = Self::start(dir, Identity { keys, endpoint, me, hints: vec![] }, rng, true)?.filled(Bundle { own: Own { cards: Some(cards), ..b.own }, ..b })?;
        f.tell_card(now)?;
        let mine = f.me();
        for g in f.groups.values().filter(|g| g.state.founder == mine && !g.out).map(|g| g.state.id).collect::<Vec<_>>() {
            f.renew(&g, now, |s| s.epoch += RESTORE_LEAP)?;
        }
        Ok(f)
    }
}

// --- becoming friends ---------------------------------------------------------------------------

impl Friends {
    /// A new code to show or send ([`Code::parse`] reads it), good for seven days and one person.
    pub fn make_code(&mut self, now: Millis) -> Result<String> {
        let (eph, nonce) = (Secret::new(&mut *self.rng), random(&mut *self.rng));
        let body = CodeBody {
            id: random(&mut *self.rng),
            cards: self.id.me.cards.short(),
            maker: self.device(),
            secret: Secret::new(&mut *self.rng),
            eph: seal_public(&eph),
            commit: commit(&nonce, &self.me()),
            expires: code_until(now),
            hints: self.id.hints.clone(),
        };
        let id = body.id;
        let (code, link) = Code::make(body, &self.id.keys.sign);
        let own = OwnCode { bytes: code.bytes, eph, nonce, used: None };
        self.store.put(&format!("codes/{}.bin", hex(&id)), &own)?;
        self.codes.insert(id, own);
        self.boxes = None;
        // Not a drawer full of old ones.
        while self.codes.len() > 20 {
            let Some(old) = self.codes.iter().min_by_key(|(_, c)| c.body().map_or(0, |b| b.expires)).map(|(k, _)| *k) else { break };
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
    pub fn add_friend(&mut self, code: &Code, now: Millis) -> Result<PersonId> {
        let person = code.person();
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
        if self.friends.len() + self.pending.len() >= MAX_FRIENDS {
            return Err(Error::TooMany);
        }
        let eph = Secret::new(&mut *self.rng);
        let request = Request { code: code.body.id, cards: self.id.me.cards.short(), asker: self.device(), eph: seal_public(&eph), nonce: random(&mut *self.rng), hints: self.id.hints.clone() };
        self.forget_pending(&person)?;
        self.pending.insert(
            person,
            Pending {
                cards: code.body.cards.clone(),
                device: code.body.maker,
                hints: code.body.hints.clone(),
                code: code.body.clone(),
                code_bytes: code.bytes.clone(),
                asked: Some((request.clone(), eph)),
                root: None,
                words: None,
                mine: false,
                theirs: false,
                until: code_until(now),
            },
        );
        self.save_pending(&person)?;
        self.post(Rel::Code(person), vec![Who::Device(code.body.maker)], REQUEST, enc(&request), Some("request"), now)?;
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
            .map(|(id, p)| PendingInfo { person: *id, name: p.cards.card().name.clone(), asked: p.asked.is_some(), words: p.words.clone(), confirmed: p.mine, confirmed_there: p.theirs })
            .collect()
    }

    /// "Die Wörter stimmen."
    pub fn confirm(&mut self, person: &PersonId, now: Millis) -> Result<()> {
        let p = self.pending.get_mut(person).ok_or(Error::Unknown)?;
        if p.root.is_none() {
            return Err(Error::NotAllowed);
        }
        let (device, first) = (p.device, !p.mine);
        p.mine = true;
        self.save_pending(person)?;
        if first {
            self.post(Rel::Root(*person), vec![Who::Device(device)], CONFIRM, vec![], Some("confirm"), now)?;
        }
        self.complete(person, now)
    }

    /// "Nein", or the words differ. The other side isn't told.
    pub fn decline(&mut self, person: &PersonId) -> Result<()> {
        self.forget_pending(person)
    }

    fn complete(&mut self, person: &PersonId, now: Millis) -> Result<()> {
        if !self.pending.get(person).is_some_and(|p| p.mine && p.theirs) {
            return Ok(());
        }
        let p = self.pending.remove(person).expect("checked");
        self.drop_items(|i| i.rel == Rel::Code(*person));
        let old = self.friends.remove(person);
        let mut cards = p.cards;
        if let Some(o) = &old {
            // Someone who was a friend already: whichever card is newer.
            if o.cards.card().counter > cards.card().counter {
                cards = o.cards.clone();
            }
        }
        let rev = now.max(old.as_ref().map_or(0, |o| o.rev + 1)).max(self.removed.get(person).map_or(0, |r| r + 1));
        let friend = Friend { cards, root: p.root.expect("both confirmed"), blocked: false, rules: old.map(|o| o.rules).unwrap_or_default(), since: now, hints: p.hints, rev };
        self.friends.insert(*person, friend);
        self.save_friend(person)?;
        self.save_pending(person)?;
        self.chat_mut(&ChatId(pair(&self.me(), person))).touch();
        self.save_chat(&ChatId(pair(&self.me(), person)))?;
        self.events.push_back(Event::Friend { person: *person });
        self.tell_friend(person, now)
    }

    /// A friend, as this device knows them, to the other own devices.
    fn tell_friend(&mut self, p: &PersonId, now: Millis) -> Result<()> {
        let own = match self.friends.get(p) {
            Some(f) => Own { friends: vec![(*p, f.clone())], ..Own::default() },
            None => Own { removed: self.removed.get(p).map(|r| (*p, *r)).into_iter().collect(), ..Own::default() },
        };
        self.tell_own(own, &format!("friend {p}"), now)
    }

    fn on_request(&mut self, letter: &Letter, device: DeviceId, now: Millis) -> Result<bool> {
        let mut r: Request = dec(&letter.data)?;
        r.cards = Cards::meet(r.cards)?;
        let person = r.cards.card().person;
        if person != letter.from || r.asker != device || r.cards.card().device(&device).is_none() || r.hints.len() > MAX_HINTS || r.hints.iter().any(|h| h.len() > MAX_HINT) {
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
        let mark = hash("n0te friends request v1", &[&enc(&r)]);
        let body = own.body()?;
        if let Some(used) = own.used {
            // The same request again is fine; any other one is not: the nonce opens once.
            return if used == mark { Ok(true) } else { Err(Error::NotAllowed) };
        }
        if now > body.expires + DAY {
            return Err(Error::Expired);
        }
        own.used = Some(mark);
        let own = own.clone();
        // On the disk before the nonce can leave.
        self.store.put(&format!("codes/{}.bin", hex(&r.code)), &own)?;
        let agreed = finish(&own.bytes, &body, &r, &own.nonce, &own.eph, &r.eph)?;
        self.forget_pending(&person)?;
        let name = r.cards.card().name.clone();
        let hints = std::mem::take(&mut r.hints);
        self.pending.insert(person, Pending { cards: r.cards, device, code: body, code_bytes: own.bytes, asked: None, root: Some(agreed.root), words: Some(agreed.words), mine: false, theirs: false, until: code_until(now), hints });
        self.save_pending(&person)?;
        let data = enc(&Reveal { code: r.code, nonce: own.nonce, hints: self.id.hints.clone() });
        self.post(Rel::Code(person), vec![Who::Device(device)], REVEAL, data, Some("reveal"), now)?;
        let same_name = self.friends.iter().find(|(p, f)| **p != person && f.cards.card().name.to_lowercase() == name.to_lowercase()).map(|(p, _)| *p);
        self.events.push_back(Event::Request { person, name, same_name });
        self.events.push_back(Event::Words { person });
        Ok(true)
    }

    fn on_reveal(&mut self, code: [u8; 16], letter: &Letter, device: DeviceId) -> Result<bool> {
        let r: Reveal = dec(&letter.data)?;
        let person = letter.from;
        let p = self.pending.get_mut(&person).filter(|p| p.code.id == code && r.code == code && p.device == device).ok_or(Error::Unknown)?;
        let Some((request, eph)) = &p.asked else { return Err(Error::NotAllowed) };
        if p.root.is_some() {
            return Ok(true);
        }
        if commit(&r.nonce, &person) != p.code.commit {
            return Err(Error::Forged);
        }
        let agreed = finish(&p.code_bytes, &p.code, request, &r.nonce, eph, &p.code.eph)?;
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
    pub fn friend(&self, p: &PersonId) -> Option<&Card> {
        self.friends.get(p).map(|f| f.cards.card())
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

    fn change_friend(&mut self, p: &PersonId, now: Millis, f: impl FnOnce(&mut Friend)) -> Result<()> {
        let x = self.friends.get_mut(p).ok_or(Error::Unknown)?;
        f(x);
        x.rev = now.max(x.rev + 1);
        self.save_friend(p)?;
        self.tell_friend(p, now)
    }

    pub fn set_rules(&mut self, p: &PersonId, rules: Rules, now: Millis) -> Result<()> {
        self.change_friend(p, now, |f| f.rules = rules)
    }

    /// At once and silent: nothing is taken from them, nothing goes to them, their mailbox isn't
    /// read, connections are refused ([`Friends::may_connect`]). They only see "Wartet hier" or
    /// "Liegt bereit".
    pub fn block(&mut self, p: &PersonId, now: Millis) -> Result<()> {
        self.forget_pending(p)?;
        self.change_friend(p, now, |f| f.blocked = true)?;
        self.purge(p)
    }

    /// Stops everything on its way to or for someone.
    fn purge(&mut self, p: &PersonId) -> Result<()> {
        self.drop_items(|i| i.rel == Rel::Friend(*p) || i.rel == Rel::Root(*p) || i.rel == Rel::Code(*p) || i.carried == Some(*p));
        for id in self.out.values().filter(|i| matches!(i.rel, Rel::Group(_)) && i.to.iter().any(|t| t.who == Who::Person(*p))).map(|i| i.id).collect::<Vec<_>>() {
            let i = self.out.get_mut(&id).expect("listed");
            i.to.retain(|t| t.who != Who::Person(*p));
            if !i.open() {
                self.drop_item(&id);
            }
        }
        self.receipts.retain(|(_, w), _| *w != Who::Person(*p));
        self.signals.retain(|(x, _)| x != p);
        Ok(())
    }

    pub fn unblock(&mut self, p: &PersonId, now: Millis) -> Result<()> {
        self.change_friend(p, now, |f| f.blocked = false)?;
        let me = self.me();
        self.ask_summary(&ChatId(pair(&me, p)), Who::Person(*p), true, false, now)
    }

    /// Not friends any more. The other side isn't told. `with_chat`: the conversation goes too.
    pub fn remove_friend(&mut self, p: &PersonId, with_chat: bool, now: Millis) -> Result<()> {
        let f = self.friends.remove(p).ok_or(Error::Unknown)?;
        self.removed.insert(*p, now.max(f.rev + 1));
        self.store.put("removed.bin", &self.removed)?;
        self.save_friend(p)?;
        self.forget_pending(p)?;
        self.purge(p)?;
        if with_chat {
            let c = ChatId(pair(&self.me(), p));
            self.chats.remove(&c);
            self.store.remove(&format!("chats/{c}.loro"))?;
            self.store.remove(&format!("chats/{c}.log"))?;
        }
        self.tell_friend(p, now)
    }

    /// Whether to accept (or open) a connection with a device: own devices, friends who aren't
    /// blocked, group mates, and who is just becoming a friend.
    pub fn may_connect(&self, e: &Endpoint) -> bool {
        if self.removed_here || !self.settings.on {
            return false;
        }
        let mate = |g: &Group| !g.out && g.state.members.iter().any(|m| !self.blocked(&m.person) && self.card_of(&m.person, Some(&g.state.id)).is_some_and(|c| c.has_endpoint(e)));
        self.my_card().has_endpoint(e)
            || self.friends.values().any(|f| !f.blocked && f.cards.card().has_endpoint(e))
            || (!self.friends.values().any(|f| f.blocked && f.cards.card().has_endpoint(e)) && (self.groups.values().any(mate) || self.pending.values().any(|p| p.cards.card().has_endpoint(e))))
    }

    /// Whether someone may ask with a code of ours: then unknown devices may connect to deliver
    /// one parcel.
    pub fn expects_strangers(&self, now: Millis) -> bool {
        self.codes.values().any(|c| c.used.is_none() && c.body().is_ok_and(|b| now <= b.expires + DAY))
    }

    fn on_card(&mut self, from: PersonId, group: Option<ChatId>, news: CardNews, now: Millis) -> Result<bool> {
        if news.hints.len() > MAX_HINTS || news.hints.iter().any(|h| h.len() > MAX_HINT) {
            return Err(Error::TooMany);
        }
        let before = self.card_of(&from, group.as_ref()).cloned().ok_or(Error::Unknown)?;
        if let Some(f) = self.friends.get_mut(&from) {
            let changed = match f.cards.follow(&news.cards) {
                Ok(c) => c,
                Err(Error::Forged) => {
                    self.events.push_back(Event::CardRefused { person: from });
                    return Ok(true);
                }
                Err(e) => return Err(e),
            };
            if !changed && f.hints == news.hints {
                return Ok(true);
            }
            f.hints = news.hints;
            f.rev += 1;
            self.save_friend(&from)?;
            self.tell_friend(&from, now)?;
            self.events.push_back(Event::FriendChanged { person: from });
        } else if let Some(g) = group.and_then(|g| self.groups.get_mut(&g)) {
            let listed = &g.member(&from).ok_or(Error::Unknown)?.cards;
            let mut c = g.cards.get(&from).filter(|c| c.card().counter > listed.card().counter).unwrap_or(listed).clone();
            if !c.follow(&news.cards)? {
                return Ok(true);
            }
            g.cards.insert(from, c);
            let id = g.state.id;
            self.save_group(&id)?;
            self.events.push_back(Event::Group { chat: id });
        }
        // A device less: the groups we founded get a new secret it doesn't have.
        let after = self.card_of(&from, group.as_ref()).cloned().ok_or(Error::Unknown)?;
        if before.devices.iter().any(|d| after.device(&d.id).is_none()) {
            let me = self.me();
            for g in self.groups.values().filter(|g| g.state.founder == me && !g.out && g.has(&from)).map(|g| g.state.id).collect::<Vec<_>>() {
                self.renew(&g, now, |_| ())?;
            }
        }
        Ok(true)
    }
}

// --- groups -------------------------------------------------------------------------------------

impl Friends {
    /// Everybody else in a group whom we write to.
    fn mates(&self, g: &ChatId) -> Vec<PersonId> {
        let me = self.me();
        self.groups.get(g).filter(|g| !g.out).map(|g| g.state.members.iter().map(|m| m.person).filter(|p| *p != me && g.has(p) && !self.blocked(p)).collect()).unwrap_or_default()
    }

    pub fn groups(&self) -> Vec<GroupInfo> {
        self.groups
            .values()
            .map(|g| GroupInfo {
                chat: g.state.id,
                name: g.state.name.clone(),
                founder: g.state.founder,
                members: g.state.members.iter().filter(|m| g.has(&m.person)).map(|m| (m.person, self.card_of(&m.person, Some(&g.state.id)).map(|c| c.name.clone()).unwrap_or_default())).collect(),
                out: g.out,
            })
            .collect()
    }

    pub fn create_group(&mut self, name: &str, people: &[PersonId], now: Millis) -> Result<ChatId> {
        if self.groups.len() >= MAX_GROUPS {
            return Err(Error::TooMany);
        }
        let id = ChatId(random(&mut *self.rng));
        let me = self.me();
        let secret = Secret::new(&mut *self.rng);
        let mut state = GroupState { id, name: clean(name.trim(), 100), founder: me, epoch: 1, lock: lock_of(&secret), members: vec![Member { person: me, since: 0, cards: self.id.me.cards.short() }] };
        for p in people {
            self.put_in(&mut state, p, 0)?;
        }
        let signed = SignedState::make(&state, self.device(), &self.id.keys.sign);
        let g = Group::new(state, signed, secret);
        self.groups.insert(id, g);
        self.save_group(&id)?;
        self.chat_mut(&id).touch();
        self.save_chat(&id)?;
        self.tell_group(&id, &[], now)?;
        Ok(id)
    }

    fn put_in(&self, s: &mut GroupState, p: &PersonId, since: u64) -> Result<()> {
        let f = self.active(p).ok_or(Error::Unknown)?;
        if s.members.iter().any(|m| m.person == *p) {
            return Ok(());
        }
        if s.members.len() >= MAX_MEMBERS {
            return Err(Error::TooMany);
        }
        s.members.push(Member { person: *p, since, cards: f.cards.short() });
        Ok(())
    }

    /// A new list with a new secret (the founder only).
    fn renew(&mut self, id: &ChatId, now: Millis, f: impl FnOnce(&mut GroupState)) -> Result<()> {
        let me = self.me();
        let g = self.groups.get(id).filter(|g| !g.out).ok_or(Error::Unknown)?;
        if g.state.founder != me {
            return Err(Error::NotAllowed);
        }
        let before: Vec<PersonId> = g.state.members.iter().map(|m| m.person).collect();
        let mut state = g.state.clone();
        state.members.retain(|m| g.has(&m.person));
        f(&mut state);
        state.epoch += 1;
        // The newest cards, so that members who aren't friends of each other have them too.
        for m in &mut state.members {
            if m.person == me {
                m.cards = self.id.me.cards.short();
            } else if let Some(c) = self.friends.get(&m.person) {
                m.cards = c.cards.short();
            } else if let Some(c) = g.cards.get(&m.person).filter(|c| c.card().counter > m.cards.card().counter) {
                m.cards = c.short();
            }
        }
        let secret = Secret::new(&mut *self.rng);
        state.lock = lock_of(&secret);
        let signed = SignedState::make(&state, self.device(), &self.id.keys.sign);
        let gone: Vec<PersonId> = before.into_iter().filter(|p| *p != me && !state.members.iter().any(|m| m.person == *p)).collect();
        self.groups.get_mut(id).expect("checked").replace(state, signed, secret);
        self.save_group(id)?;
        for p in &gone {
            self.leave_items(id, p);
        }
        self.tell_group(id, &gone, now)
    }

    /// Nothing more of a group goes to someone who isn't in it.
    fn leave_items(&mut self, g: &ChatId, p: &PersonId) {
        for id in self.out.values().filter(|i| i.rel == Rel::Group(*g)).map(|i| i.id).collect::<Vec<_>>() {
            let i = self.out.get_mut(&id).expect("listed");
            i.to.retain(|t| t.who != Who::Person(*p));
            if !i.open() {
                self.drop_item(&id);
            }
        }
    }

    /// The list to every member, under the friendship with each; and to who is out, that they are.
    fn tell_group(&mut self, id: &ChatId, gone: &[PersonId], now: Millis) -> Result<()> {
        let g = &self.groups[id];
        let data = enc(&g.news());
        let before = g.secrets.iter().rev().nth(1).map_or(0, |s| s.0);
        for p in self.mates(id) {
            // A founder who took over may not be everybody's friend: then under the group's old
            // secret, sealed only to that member. (Each list under the one before, so none of these
            // replaces another.)
            if self.active(&p).is_some() {
                self.post(Rel::Friend(p), vec![Who::Person(p)], GROUP, data.clone(), Some(&format!("group {id} {p}")), now)?;
            } else {
                self.post(Rel::GroupAt(*id, before), vec![Who::Person(p)], GROUP, data.clone(), None, now)?;
            }
        }
        for p in gone.iter().filter(|p| self.active(p).is_some()).copied().collect::<Vec<_>>() {
            self.post(Rel::Friend(p), vec![Who::Person(p)], GROUP_OUT, enc(id), Some(&format!("group {id} {p}")), now)?;
        }
        self.events.push_back(Event::Group { chat: *id });
        self.tell_own_group(id, now)
    }

    fn tell_own_group(&mut self, id: &ChatId, now: Millis) -> Result<()> {
        let own = Own { groups: self.groups.get(id).cloned().into_iter().collect(), ..Own::default() };
        self.tell_own(own, &format!("group {id}"), now)
    }

    /// New members see what is written from now on, not what was before.
    pub fn add_member(&mut self, id: &ChatId, p: &PersonId, now: Millis) -> Result<()> {
        let since = self.chats.get(id).map_or(0, |c| c.clock() + 1);
        let mut state = self.groups.get(id).ok_or(Error::Unknown)?.state.clone();
        self.put_in(&mut state, p, since)?;
        let new = state.members.pop().expect("just put in");
        self.renew(id, now, |s| {
            if s.members.iter().all(|m| m.person != new.person) {
                s.members.push(new);
            }
        })
    }

    pub fn remove_member(&mut self, id: &ChatId, p: &PersonId, now: Millis) -> Result<()> {
        if *p == self.me() {
            return self.leave_group(id, now);
        }
        self.renew(id, now, |s| s.members.retain(|m| m.person != *p))
    }

    pub fn rename_group(&mut self, id: &ChatId, name: &str, now: Millis) -> Result<()> {
        self.renew(id, now, |s| s.name = clean(name.trim(), 100))
    }

    /// Out of a group. A founder passes it on to the next member first.
    pub fn leave_group(&mut self, id: &ChatId, now: Millis) -> Result<()> {
        let me = self.me();
        let mates = self.mates(id);
        let g = self.groups.get(id).filter(|g| !g.out).ok_or(Error::Unknown)?;
        if g.state.founder == me && !mates.is_empty() {
            let next = mates[0];
            self.renew(id, now, |s| s.founder = next)?;
        }
        let to: Vec<Who> = mates.into_iter().map(Who::Person).collect();
        self.drop_items(|i| i.rel == Rel::Group(*id) && i.kind != GROUP);
        self.post(Rel::Group(*id), to, LEAVE, enc(id), None, now)?;
        self.groups.get_mut(id).expect("checked").out = true;
        self.save_group(id)?;
        self.events.push_back(Event::GroupLeft { chat: *id });
        self.tell_own_group(id, now)
    }

    fn on_group(&mut self, from: PersonId, news: GroupNews, now: Millis) -> Result<bool> {
        let id = news.signed.id()?;
        let me = self.me();
        // Two people's own conversation is no group.
        if self.friends.keys().any(|p| ChatId(pair(&me, p)) == id) {
            return Err(Error::Forged);
        }
        match self.groups.get(&id) {
            Some(g) => {
                let mut g = g.clone();
                if !g.update(news, |p| self.card_of(p, Some(&id)).cloned())? {
                    return Ok(true);
                }
                g.out = !g.state.members.iter().any(|m| m.person == me);
                let out = g.out;
                self.groups.insert(id, g);
                if out {
                    self.drop_items(|i| i.rel == Rel::Group(id));
                    self.events.push_back(Event::GroupLeft { chat: id });
                } else {
                    let still = self.mates(&id);
                    let gone: BTreeSet<PersonId> = self.out.values().filter(|i| i.rel == Rel::Group(id)).flat_map(|i| i.to.iter()).filter_map(|t| if let Who::Person(p) = t.who { Some(p) } else { None }).filter(|p| !still.contains(p)).collect();
                    gone.iter().for_each(|p| self.leave_items(&id, p));
                }
            }
            None => {
                if self.groups.len() >= MAX_GROUPS {
                    return Err(Error::TooMany);
                }
                let founder = self.active(&from).ok_or(Error::NotAllowed)?.cards.card().clone();
                let g = Group::join(news, &founder)?;
                if !g.has(&me) {
                    return Err(Error::NotAllowed);
                }
                self.groups.insert(id, g);
            }
        }
        self.save_group(&id)?;
        self.chat_mut(&id).touch();
        self.save_chat(&id)?;
        self.events.push_back(Event::Group { chat: id });
        self.tell_own_group(&id, now)?;
        Ok(true)
    }

    fn on_leave(&mut self, from: PersonId, id: ChatId, now: Millis) -> Result<bool> {
        let me = self.me();
        let g = self.groups.get_mut(&id).ok_or(Error::Unknown)?;
        g.leaving.insert(from);
        let mine = g.state.founder == me && !g.out;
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
        self.chats.entry(*id).or_insert_with(|| Chat::new(*id, rng))
    }

    fn friend_of(&self, id: &ChatId) -> Option<PersonId> {
        let me = self.me();
        self.friends.keys().copied().find(|p| pair(&me, p) == id.0)
    }

    /// All conversations, the latest first.
    pub fn chats(&self) -> Vec<ChatRow> {
        let me = self.me();
        let mut rows: Vec<(Millis, ChatRow)> = self
            .chats
            .iter()
            .filter_map(|(id, c)| {
                let friend = self.friend_of(id);
                let title = match friend {
                    Some(p) => self.friends[&p].cards.card().name.clone(),
                    None => self.groups.get(id)?.state.name.clone(),
                };
                let last = c.messages(None, 1).pop();
                Some((last.as_ref().map_or(0, |m| m.at), ChatRow { chat: *id, title, friend, last, unread: c.unread(&me, |p| self.blocked(p)) }))
            })
            .collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.title.cmp(&b.1.title)));
        rows.into_iter().map(|r| r.1).collect()
    }

    /// Whom a conversation goes to, and under which relationship.
    fn audience(&self, id: &ChatId) -> Result<(Rel, Vec<PersonId>)> {
        if let Some(g) = self.groups.get(id) {
            return if g.out { Err(Error::NotAllowed) } else { Ok((Rel::Group(*id), self.mates(id))) };
        }
        let p = self.friend_of(id).ok_or(Error::Unknown)?;
        if self.blocked(&p) { Err(Error::Blocked) } else { Ok((Rel::Friend(p), vec![p])) }
    }

    fn say_it(&mut self, id: &ChatId, say: Say, now: Millis) -> Result<MsgId> {
        if self.removed_here {
            return Err(Error::NotAllowed);
        }
        let (rel, people) = self.audience(id)?;
        let (me, device, key) = (self.me(), self.device(), self.id.keys.sign.clone());
        let m = self.chat_mut(id).say(&say, me, device, &key, now)?;
        self.save_chat(id)?;
        if let Say::Delete { of } = say {
            // What still waits (the message, its edits) goes out as "deleted", and says so first.
            let mut about = self.chats[id].edits_of(&of);
            about.push(of);
            for i in self.out.values_mut().filter(|i| i.msgs.as_ref().is_some_and(|(_, v)| v.iter().any(|m| about.contains(m)))) {
                i.msgs.as_mut().expect("checked").1.insert(0, m);
            }
        }
        self.post_records(id, rel, people.into_iter().map(Who::Person).collect(), vec![m], false, now)?;
        self.post_records(id, Rel::Own, self.others(), vec![m], false, now)?;
        Ok(m)
    }

    fn post_records(&mut self, chat: &ChatId, rel: Rel, to: Vec<Who>, msgs: Vec<MsgId>, direct: bool, now: Millis) -> Result<()> {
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

    /// The notes on a sheet, from every conversation.
    pub fn notes_on(&self, notebook: &str, sheet: &str) -> Vec<(ChatId, Message)> {
        self.chats.iter().flat_map(|(id, c)| c.notes_on(notebook, sheet).into_iter().map(|m| (*id, m))).filter(|(_, m)| !self.blocked(&m.person)).collect()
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
        let data = enc(&OwnChat { chat: *chat, known: c.known.clone() });
        let to = self.others();
        self.post(Rel::Own, to, OWN_CHAT, data, Some(&format!("known {chat}")), now)
    }

    /// Where an own message is, for each recipient.
    pub fn states(&self, chat: &ChatId, m: &MsgId) -> Vec<(PersonId, State)> {
        let (Some(c), me) = (self.chats.get(chat), self.me()) else { return vec![] };
        let people = match self.groups.get(chat) {
            Some(g) => g.state.members.iter().filter(|x| x.person != me && c.clock_of(m).is_some_and(|k| k >= x.since)).map(|m| m.person).collect(),
            None => self.friend_of(chat).into_iter().collect::<Vec<_>>(),
        };
        let held: Vec<&To> = self.out.values().filter(|i| i.rel != Rel::Own && i.msgs.as_ref().is_some_and(|(_, v)| v.contains(m))).flat_map(|i| &i.to).collect();
        let state = |p: &PersonId| {
            if self.settings.read_marks && c.was_read(m, p) {
                State::Read
            } else if c.known.arrived.get(p).is_some_and(|h| h.has(m)) {
                State::Arrived
            } else {
                held.iter().find(|t| t.who == Who::Person(*p)).and_then(|t| t.stored).map_or(State::Waiting, State::Ready)
            }
        };
        people.into_iter().map(|p| (p, state(&p))).collect()
    }

    /// Asks for a file someone offered; [`Event::FileWanted`] comes up there.
    pub fn want_file(&mut self, chat: &ChatId, m: &MsgId, file: &[u8; 32], now: Millis) -> Result<()> {
        let msg = self.chats.get(chat).and_then(|c| c.message(m)).ok_or(Error::Unknown)?;
        if !msg.parts.iter().any(|p| matches!(p, Part::File(f) if f.hash == *file)) {
            return Err(Error::Unknown);
        }
        let (rel, people) = self.audience(chat)?;
        if !people.contains(&msg.person) {
            return Err(Error::NotAllowed);
        }
        self.post(rel, vec![Who::Person(msg.person)], FILE_WANT, enc(&(chat, m, file)), Some(&format!("want {}", hex(file))), now)
    }

    /// Tells a friend where a file they wanted lies now.
    pub fn file_ready(&mut self, p: &PersonId, file: &[u8; 32], place: &str, now: Millis) -> Result<()> {
        let rel = self.way_to(p).ok_or(Error::Unknown)?;
        self.post(rel, vec![Who::Person(*p)], FILE_READY, enc(&FileReady { hash: *file, place: place.into() }), Some(&format!("ready {}", hex(file))), now)
    }

    /// Tells a friend that the file they brought is here, so they can clear it away.
    pub fn file_taken(&mut self, p: &PersonId, file: &[u8; 32], now: Millis) -> Result<()> {
        let rel = self.way_to(p).ok_or(Error::Unknown)?;
        self.post(rel, vec![Who::Person(*p)], FILE_GOT, enc(file), Some(&format!("got {}", hex(file))), now)
    }

    /// A relationship with a person: the friendship, or a group both are in.
    fn way_to(&self, p: &PersonId) -> Option<Rel> {
        if self.friends.contains_key(p) {
            return self.active(p).map(|_| Rel::Friend(*p));
        }
        self.groups.values().find(|g| !g.out && g.has(p)).map(|g| Rel::Group(g.state.id))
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
            for c in self.chats.keys().copied().collect::<Vec<_>>() {
                self.ask_summary(&c, to, true, true, now)?;
            }
            return Ok(());
        }
        let news = enc(&CardNews { cards: self.id.me.cards.clone(), hints: self.id.hints.clone() });
        for p in self.friends.iter().filter(|(_, f)| !f.blocked && f.cards.card().has_endpoint(e)).map(|(p, _)| *p).collect::<Vec<_>>() {
            self.post(Rel::Friend(p), vec![Who::Person(p)], CARD, news.clone(), Some("card"), now)?;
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
        let mut letters = vec![Own { cards: all.cards, removed: all.removed, settings: all.settings, ..Own::default() }];
        for f in all.friends.chunks(10) {
            letters.push(Own { friends: f.to_vec(), ..Own::default() });
        }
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
            Who::Person(_) if self.groups.contains_key(chat) => Rel::Group(*chat),
            Who::Person(p) => Rel::Friend(p),
        };
        let have = self.chats.get(chat).map(|c| c.have().clone()).unwrap_or_default();
        let mut i = Item::new(self.new_id(), rel, vec![to], SUMMARY, enc(&Summary { chat: *chat, have, reply }), now);
        i.replace = Some(format!("summary {chat} {}", who_name(&to)));
        i.direct = direct;
        self.enqueue(i)?;
        if rel == Rel::Own { self.tell_known(chat, now) } else { Ok(()) }
    }

    fn on_summary(&mut self, from: PersonId, device: DeviceId, s: Summary, now: Millis) -> Result<bool> {
        let me = self.me();
        if !s.have.fits() {
            return Err(Error::TooBig);
        }
        let to = if from == me { Who::Device(device) } else { Who::Person(from) };
        let mut since = 0;
        let rel = if from == me {
            Rel::Own
        } else if let Some(g) = self.groups.get(&s.chat) {
            since = g.member(&from).map_or(u64::MAX, |m| m.since);
            Rel::Group(s.chat)
        } else {
            Rel::Friend(from)
        };
        if from == me && !self.known_chat(&s.chat) {
            return Ok(true);
        }
        if from != me {
            self.arrived(&s.chat, from, |k| k.join(&s.have), now)?;
        }
        // What they lack, in letters of a sensible size.
        let mut theirs = s.have.clone();
        for n in 0..BATCHES {
            let Some(c) = self.chats.get(&s.chat) else { break };
            let (records, more) = c.missing(&theirs, since, BATCH);
            if records.is_empty() {
                break;
            }
            // Asking costs them nothing, so answers count as theirs.
            if from != me && !self.allow(from, records.iter().map(|(_, r)| r.size()).sum(), now) {
                break;
            }
            records.iter().for_each(|(m, _)| theirs.add(*m));
            let mut i = Item::new(self.new_id(), rel, vec![to], if more && n + 1 == BATCHES { RECORDS_MORE } else { RECORDS }, vec![], now);
            i.msgs = Some((s.chat, records.into_iter().map(|r| r.0).collect()));
            i.replace = Some(format!("fill {} {} {n}", s.chat, who_name(&to)));
            // Made anew at the next meeting anyway.
            (i.direct, i.expires) = (true, now + HOUR);
            i.created = now + n as u64; // in this order
            self.enqueue(i)?;
        }
        if s.reply {
            self.ask_summary(&s.chat, to, false, true, now)?;
        }
        Ok(true)
    }

    fn known_chat(&self, c: &ChatId) -> bool {
        self.groups.contains_key(c) || self.friend_of(c).is_some()
    }

    /// Notes that records arrived with someone, and lets go of what waited for that.
    fn arrived(&mut self, chat: &ChatId, p: PersonId, f: impl FnOnce(&mut crate::chat::Have), now: Millis) -> Result<()> {
        let Some(c) = self.chats.get_mut(chat) else { return Ok(()) };
        let mut h = c.known.arrived.get(&p).cloned().unwrap_or_default();
        let before = h.clone();
        f(&mut h);
        if h == before {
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
        let people: Vec<PersonId> = match self.groups.get(&r.chat) {
            Some(g) => g.state.members.iter().map(|m| m.person).filter(|p| g.has(p)).collect(),
            None => self.friend_of(&r.chat).into_iter().chain([me]).collect(),
        };
        // Whom to believe: devices on the author's card; a device that was taken off only if one
        // that is still on it (or the own person's archive at a friend) brings the record.
        let cards: Vec<(PersonId, Card)> = people.iter().filter_map(|p| Some((*p, self.card_of(p, group.as_ref().or(Some(&r.chat)))?.clone()))).collect();
        let allowed = |p: &PersonId, d: &DeviceId| {
            let vouched = own || *p == from || *p == me;
            cards.iter().any(|(x, c)| x == p && (c.device(d).is_some() || (vouched && c.gone.contains(d))))
        };
        let full = !own && self.chats.get(&r.chat).is_some_and(|c| c.len() > MAX_CHAT || c.size() > MAX_CHAT_BYTES);
        if full {
            let e = Event::TooMuch { person: from };
            if !self.events.contains(&e) {
                self.events.push_back(e);
            }
            return Err(Error::TooMany);
        }
        let (mut all, mut new) = (true, Vec::new());
        let (chat, more) = (r.chat, r.more);
        let c = self.chat_mut(&chat);
        for rec in r.records {
            let id = rec.head().map(|h| MsgId { device: rec.device, seq: h.seq });
            match c.take(rec, me, allowed) {
                Ok(Some(h)) => new.push((id?, h)),
                Ok(None) => {}
                Err(_) => all = false,
            }
        }
        self.save_chat(&chat)?;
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
            self.arrived(&chat, from, |h| ids.iter().for_each(|m| h.add(*m)), now)?;
            self.post_records(&chat, Rel::Own, self.others(), ids, !direct, now)?;
        }
        // On and on, but not for something we refuse.
        if more && (all || !new.is_empty()) {
            let to = if own { Who::Device(device) } else { Who::Person(from) };
            self.ask_summary(&chat, to, false, true, now)?;
        }
        // Something in it wasn't believed: then it isn't confirmed (never a false "Angekommen").
        Ok(all)
    }
}

// --- the own devices ----------------------------------------------------------------------------

impl Friends {
    fn take_own(&mut self, own: Own) -> Result<()> {
        if let Some(c) = own.cards {
            let key = self.id.keys.sign.clone();
            if self.id.me.merge(&c, &key)? {
                self.boxes = None;
                self.save_me()?;
                self.drop_done_devices()?;
                self.events.push_back(Event::Me);
                if self.my_card().device(&self.device()).is_none() {
                    self.removed_here = true;
                    self.events.push_back(Event::RemovedHere);
                    return Ok(());
                }
            }
        }
        if let Some(s) = own.settings.filter(|s| (s.rev, enc(s)) > (self.settings.rev, enc(&self.settings))) {
            self.settings = s;
            self.store.put("settings.bin", &self.settings)?;
        }
        for (p, rev) in own.removed {
            if self.friends.get(&p).is_some_and(|f| f.rev >= rev) || self.removed.get(&p).is_some_and(|r| *r >= rev) {
                continue;
            }
            self.removed.insert(p, rev);
            self.store.put("removed.bin", &self.removed)?;
            if self.friends.remove(&p).is_some() {
                self.save_friend(&p)?;
                self.purge(&p)?;
                self.events.push_back(Event::FriendChanged { person: p });
            }
        }
        for (p, mut f) in own.friends {
            f.cards = Cards::meet(f.cards)?;
            if f.cards.card().person != p || self.removed.get(&p).is_some_and(|r| *r >= f.rev) {
                continue;
            }
            if let Some(mine) = self.friends.get(&p) {
                let mut cards = mine.cards.clone();
                if cards.follow(&f.cards).is_err() && f.rev > mine.rev {
                    cards = f.cards.clone(); // became friends again over there
                }
                if (mine.rev, enc(mine)) >= (f.rev, enc(&f)) {
                    f = mine.clone();
                }
                f.cards = cards;
                if f == *mine {
                    continue;
                }
            }
            let blocked = f.blocked;
            self.friends.insert(p, f);
            self.pending.remove(&p);
            self.save_pending(&p)?;
            self.save_friend(&p)?;
            if blocked {
                self.purge(&p)?;
            }
            let c = self.chat_with(&p);
            self.chat_mut(&c).touch();
            self.save_chat(&c)?;
            self.events.push_back(Event::FriendChanged { person: p });
        }
        for g in own.groups {
            let mut g = g.read()?;
            let id = g.state.id;
            if let Some(mine) = self.groups.get(&id) {
                let (a, b) = (mine.rank(), g.rank());
                if a > b {
                    continue;
                }
                if a == b {
                    let mut m = mine.clone();
                    m.out |= g.out;
                    m.leaving.extend(&g.leaving);
                    for (p, c) in std::mem::take(&mut g.cards) {
                        if m.card(&p).is_none_or(|x| c.card().counter > x.counter) {
                            m.cards.insert(p, c);
                        }
                    }
                    g = m;
                } else {
                    // Parcels under secrets only known here may still be on their way.
                    for s in &mine.secrets {
                        if g.secrets.iter().all(|x| x.1 != s.1) {
                            g.secrets.insert(0, s.clone());
                        }
                    }
                }
            }
            let out = g.out;
            self.groups.insert(id, g);
            self.save_group(&id)?;
            if out {
                self.drop_items(|i| i.rel == Rel::Group(id) && !matches!(i.kind, LEAVE | GROUP));
            }
            self.chat_mut(&id).touch();
            self.save_chat(&id)?;
            self.events.push_back(Event::Group { chat: id });
        }
        Ok(())
    }

    fn on_own_chat(&mut self, o: OwnChat) -> Result<bool> {
        if !self.known_chat(&o.chat) {
            return Ok(false);
        }
        let c = self.chat_mut(&o.chat);
        let before = c.known.clone();
        for (p, h) in o.known.arrived.iter().filter(|(_, h)| h.fits()) {
            c.known.arrived.entry(*p).or_default().join(h);
        }
        for (p, m) in &o.known.read {
            raise(c.known.read.entry(*p).or_default(), m);
        }
        if raise(&mut c.known.mine, &o.known.mine) {
            c.known.late.retain(|m| o.known.late.contains(m));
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
        if matches!(p.rel, Rel::Own) || matches!(p.kind, PASS | CARRIED | CARRY | OWN | OWN_CHAT) {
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
        (i.created, i.expires, i.passed) = (p.created, p.expires.min(now + 31 * DAY), true);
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

// --- receiving ----------------------------------------------------------------------------------

impl Friends {
    /// All mailboxes and whose they are, for the weeks in which something may still lie there
    /// (and two ahead, for clocks that are off).
    fn boxes(&mut self, now: Millis) -> &Boxes {
        let week = parcel::week(now.saturating_add_signed(self.clock_off));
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
            for (id, g) in self.groups.iter().filter(|(_, g)| !g.out) {
                g.secrets.iter().for_each(|(_, s)| add(Box_::Group(*id), s, &id.0));
            }
            for (p, f) in self.friends.iter().filter(|(_, f)| !f.blocked) {
                add(Box_::Friend(*p), &f.root, &me.0);
            }
            if !self.others().is_empty() {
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
            Box_::Friend(p) => self.friends.get(p).is_some_and(|f| f.cards.card().has_endpoint(e)),
            Box_::Group(g) => self.groups.get(g).is_some_and(|x| x.state.members.iter().any(|m| self.card_of(&m.person, Some(g)).is_some_and(|c| c.has_endpoint(e)))),
            Box_::Code(_) | Box_::Root(_) => true,
        }
    }

    fn allow(&mut self, p: PersonId, bytes: usize, now: Millis) -> bool {
        let q = self.quotas.entry(p).or_insert(Quota { since: now, letters: 0, bytes: 0, told: false });
        if now.abs_diff(q.since) > HOUR {
            *q = Quota { since: now, letters: 0, bytes: 0, told: false };
        }
        q.letters += 1;
        q.bytes += bytes as u64;
        let ok = q.letters <= HOUR_LETTERS && q.bytes <= HOUR_BYTES;
        if !ok && !q.told {
            q.told = true;
            self.events.push_back(Event::TooMuch { person: p });
        }
        ok
    }

    #[allow(clippy::too_many_arguments)]
    fn take_letter(&mut self, b: Box_, device: DeviceId, l: Letter, from: Option<&Endpoint>, size: usize, carried: bool, now: Millis) -> Result<()> {
        // Who is it, and may that device speak for them?
        let me = self.me();
        let rel = match b {
            Box_::Own => {
                if l.from != me || self.my_card().device(&device).is_none() || device == self.device() {
                    return Err(Error::NotAllowed);
                }
                Rel::Own
            }
            Box_::Friend(p) => {
                if l.from != p || self.active(&p).is_none_or(|f| f.cards.card().device(&device).is_none()) && !self.brings_new_card(&p, device, &l) {
                    return Err(Error::NotAllowed);
                }
                Rel::Friend(p)
            }
            Box_::Group(g) => {
                let ok = l.from != me && !self.blocked(&l.from) && self.groups.get(&g).is_some_and(|x| x.has(&l.from)) && self.card_of(&l.from, Some(&g)).is_some_and(|c| c.device(&device).is_some());
                // A founder's successor or a member with a new device may be ahead of our list.
                if !ok && !(l.kind == GROUP && l.from != me && !self.blocked(&l.from)) && !self.brings_new_card(&l.from, device, &l) {
                    return Err(Error::NotAllowed);
                }
                Rel::Group(g)
            }
            Box_::Code(id) => {
                if l.kind == REQUEST && self.codes.contains_key(&id) {
                    if self.on_request(&l, device, now)? {
                        let who = Who::Device(device);
                        self.receipts.entry((Rel::Code(l.from), who)).or_default().push(l.item);
                    }
                    return Ok(());
                }
                if self.pending.get(&l.from).is_none_or(|p| p.device != device || p.code.id != id) {
                    return Err(Error::NotAllowed);
                }
                Rel::Code(l.from)
            }
            Box_::Root(p) => {
                if l.from != p || self.pending.get(&p).is_none_or(|x| x.device != device) {
                    return Err(Error::NotAllowed);
                }
                Rel::Root(p)
            }
        };
        if l.from != me && !self.allow(l.from, size, now) {
            return Err(Error::TooMany);
        }
        let who = if matches!(rel, Rel::Friend(_) | Rel::Group(_)) { Who::Person(l.from) } else { Who::Device(device) };
        let key = (device, l.item);
        let transient = matches!(l.kind, RECEIPT | SIGNAL);
        if !transient && self.seen.contains_key(&key) {
            self.receipts.entry((rel, who)).or_default().push(l.item);
            return Ok(());
        }
        let item = l.item;
        if self.take_kind(rel, device, l, from, carried, now)? && !transient {
            if self.seen.len() > 20_000 {
                self.seen.retain(|_, t| now.abs_diff(*t) < DAY);
                if self.seen.len() > 20_000 {
                    self.seen.clear();
                }
            }
            self.seen.insert(key, now);
            self.receipts.entry((rel, who)).or_default().push(item);
        }
        Ok(())
    }

    /// A card may come from a device that is only on the new card (and is checked there).
    fn brings_new_card(&self, p: &PersonId, device: DeviceId, l: &Letter) -> bool {
        let known = |c: &Card| !c.gone.contains(&device);
        l.kind == CARD && l.from == *p && !self.blocked(p) && self.card_of(p, None).is_some_and(known) && dec::<CardNews>(&l.data).ok().and_then(|n| Cards::meet(n.cards).ok()).is_some_and(|c| c.card().device(&device).is_some())
    }

    /// Ok(true): taken and safely stored; it can be confirmed.
    fn take_kind(&mut self, rel: Rel, device: DeviceId, l: Letter, from: Option<&Endpoint>, carried: bool, now: Millis) -> Result<bool> {
        let (p, d) = (l.from, &l.data[..]);
        let group = if let Rel::Group(g) = rel { Some(g) } else { None };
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
                self.take_own(dec(d)?)?;
                Ok(!self.removed_here)
            }
            (Rel::Own, OWN_CHAT) => self.on_own_chat(dec(d)?),
            (Rel::Own, PASS) => self.on_pass(device, dec(d)?, now),

            (_, RECORDS) => self.on_records(p, group, device, dec(d)?, from.is_some() || carried, now),
            (_, SUMMARY) => {
                let s: Summary = dec(d)?;
                let right = match rel {
                    Rel::Group(g) => s.chat == g,
                    Rel::Friend(_) => s.chat == self.chat_with(&p),
                    _ => true,
                };
                if right { self.on_summary(p, device, s, now) } else { Err(Error::NotAllowed) }
            }
            (Rel::Friend(_) | Rel::Group(_), READ) => {
                let r: Read = dec(d)?;
                let chat = group.unwrap_or_else(|| self.chat_with(&p));
                let me = self.me();
                let own: BTreeSet<DeviceId> = r.marks.keys().copied().filter(|d| self.my_card().device(d).is_some() || self.my_card().gone.contains(d)).collect();
                // Only marks on our own messages say anything to us.
                let marks: crate::chat::Marks = r.marks.into_iter().filter(|(d, _)| own.contains(d)).collect();
                if r.chat != chat || p == me {
                    return Err(Error::NotAllowed);
                }
                let c = self.chat_mut(&chat);
                if raise(c.known.read.entry(p).or_default(), &marks) {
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
            (Rel::Friend(_) | Rel::Group(_), GROUP) => self.on_group(p, dec(d)?, now),
            (Rel::Friend(_), GROUP_OUT) => {
                let id: ChatId = dec(d)?;
                if let Some(g) = self.groups.get_mut(&id).filter(|g| g.state.founder == p && !g.out) {
                    g.out = true;
                    self.drop_items(|i| i.rel == Rel::Group(id));
                    self.save_group(&id)?;
                    self.events.push_back(Event::GroupLeft { chat: id });
                    self.tell_own_group(&id, now)?;
                }
                Ok(true)
            }
            (Rel::Group(g), LEAVE) => {
                if dec::<ChatId>(d)? != g {
                    return Err(Error::Forged);
                }
                self.on_leave(p, g, now)
            }
            (Rel::Friend(_), CARRY) if !carried => {
                self.on_carry(p, l.item, dec(d)?, now)?;
                Ok(false) // answered with Taken
            }
            (Rel::Friend(_), TAKEN) => {
                let t: Taken = dec(d)?;
                if let Some((item, way, who)) = self.held_as.get(&t.item).cloned() {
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
                let (chat, m, file): (ChatId, MsgId, [u8; 32]) = dec(d)?;
                if chat != group.unwrap_or_else(|| self.chat_with(&p)) {
                    return Err(Error::NotAllowed);
                }
                // Only what we really offered there, and not once it is deleted.
                let offer = self.own_message(&chat, &m)?.parts.into_iter().find_map(|x| if let Part::File(f) = x { Some(f).filter(|f| f.hash == file) } else { None });
                if let Some(offer) = offer {
                    self.events.push_back(Event::FileWanted { person: p, offer });
                }
                Ok(true)
            }
            (Rel::Friend(_) | Rel::Group(_), FILE_READY) => {
                let f: FileReady = dec(d)?;
                self.events.push_back(Event::FileReady { person: p, hash: f.hash, place: clean(&f.place, 4000) });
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
                    self.events.push_back(Event::Lies { person: p, place: clean(&l.place, 4000), hash: l.hash, size: l.size });
                }
                Ok(true)
            }
            (Rel::Friend(_), SIGNAL) => {
                // Only over an open connection: a relay could bring an old one.
                if from.is_some() && !carried {
                    self.events.push_back(Event::Signal { person: p, signal: dec(d)? });
                }
                Ok(false)
            }
            // The kinds above in the wrong place.
            (_, 1..=22 | OWN | PASS | OWN_CHAT | SIGNAL) => Err(Error::NotAllowed),
            // From a later n0te: not confirmed, so it comes again after the update.
            _ => {
                let e = Event::Newer { person: p };
                if !self.events.contains(&e) {
                    self.events.push_back(e);
                }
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
        if p != self.me()
            && let Some((chat, msgs)) = msgs
        {
            self.arrived(&chat, p, |h| msgs.iter().for_each(|m| h.add(*m)), now)?;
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
            i.expires = now + CARRY_DAYS * DAY;
            self.enqueue(i)?;
        }
        let mut i = Item::new(self.new_id(), Rel::Friend(from), vec![Who::Person(from)], TAKEN, enc(&Taken { item, ok }), now);
        (i.receipt, i.expires) = (false, now + DAY);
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
            Rel::GroupAt(g, n) => self.groups.get(g).map(|g| g.secret_at(*n).clone()),
            Rel::Code(p) => self.pending.get(p).map(|p| p.code.secret.clone()),
            Rel::Root(p) => self.pending.get(p).and_then(|p| p.root.clone()).or_else(|| self.active(p).map(|f| f.root.clone())),
        }
    }

    fn devices_of(&self, rel: &Rel, who: &Who) -> Vec<Device> {
        let one = |c: Option<&Card>, d: &DeviceId| c.and_then(|c| c.device(d)).cloned().into_iter().collect();
        match (rel, who) {
            (Rel::Own, Who::Device(d)) => one(Some(self.my_card()), d),
            (Rel::Group(g) | Rel::GroupAt(g, _), Who::Person(p)) => self.card_of(p, Some(g)).map(|c| c.devices.clone()).unwrap_or_default(),
            (Rel::Friend(p), _) => self.active(p).map(|f| f.cards.card().devices.clone()).unwrap_or_default(),
            (Rel::Code(p) | Rel::Root(p), Who::Device(d)) => one(self.pending.get(p).map(|x| x.cards.card()).or_else(|| self.active(p).map(|f| f.cards.card())), d),
            _ => vec![],
        }
    }

    fn target(&self, rel: &Rel, who: Option<&Who>, devices: &[Device], secret: &Secret, now: Millis) -> Target {
        let (person, to, hints) = match rel {
            Rel::Own => (Some(self.me()), self.me().0, self.id.hints.clone()),
            Rel::Friend(p) => (Some(*p), p.0, self.friends.get(p).map(|f| f.hints.clone()).unwrap_or_default()),
            Rel::Code(p) | Rel::Root(p) => (Some(*p), p.0, self.pending.get(p).map(|x| x.hints.clone()).or_else(|| self.friends.get(p).map(|f| f.hints.clone())).unwrap_or_default()),
            Rel::Group(g) | Rel::GroupAt(g, _) => {
                // Everybody's relays, as far as friends told them.
                let hints: BTreeSet<String> = self.mates(g).iter().filter_map(|p| self.friends.get(p)).flat_map(|f| f.hints.clone()).collect();
                (who.and_then(|w| if let Who::Person(p) = w { Some(*p) } else { None }), g.0, hints.into_iter().collect())
            }
        };
        Target { person, endpoints: devices.iter().map(|d| d.endpoint).collect(), address: parcel::address(secret, &to, parcel::week(now.saturating_add_signed(self.clock_off))), hints }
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
        self.tidy(now);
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

        for (p, s) in std::mem::take(&mut self.signals) {
            let _ = self.pump_signal(&p, &s, &ways, &mut out, now);
        }
        for ((rel, who), mut items) in std::mem::take(&mut self.receipts) {
            items.dedup();
            let mut i = Item::new(self.new_id(), rel, vec![who], RECEIPT, enc(&items), now);
            (i.receipt, i.expires) = (false, now + DAY);
            self.out.insert(i.id, i);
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
    fn tidy(&mut self, now: Millis) {
        let old: Vec<(ItemId, Option<ChatId>)> = self.out.values().filter(|i| now > i.expires).map(|i| (i.id, i.msgs.as_ref().map(|m| m.0))).collect();
        for (id, chat) in old {
            self.drop_item(&id);
            if let Some(chat) = chat {
                self.events.push_back(Event::ChatChanged { chat });
            }
        }
        for p in self.pending.iter().filter(|(_, p)| now > p.until + DAY).map(|(k, _)| *k).collect::<Vec<_>>() {
            let _ = self.forget_pending(&p);
        }
        for c in self.codes.iter().filter(|(_, c)| c.body().map_or(true, |b| now > b.expires + 2 * DAY)).map(|(k, _)| *k).collect::<Vec<_>>() {
            self.drop_code(&c);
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
        let open: Vec<(Who, Vec<Device>)> = item.to.iter().filter(|t| !t.done).map(|t| (t.who, self.devices_of(&item.rel, &t.who))).filter(|(_, d)| !d.is_empty()).collect();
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
        if rest.is_empty() || item.direct {
            return Ok(());
        }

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
                expires: item.expires,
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
        (l.about, l.expires) = (Some(t.item), i.expires);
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
    pub fn set_clock_off(&mut self, off: i64) {
        self.clock_off = off;
    }

    /// All relays friends named as theirs.
    pub fn hints(&self) -> Vec<String> {
        let all: BTreeSet<&String> = self.friends.values().filter(|f| !f.blocked).flat_map(|f| &f.hints).chain(self.pending.values().flat_map(|p| &p.hints)).collect();
        all.into_iter().cloned().collect()
    }

    /// When to pump again at the latest, if nothing happens before.
    pub fn next(&self, now: Millis) -> Millis {
        let soon = self.out.values().flat_map(|i| i.tries.values()).filter(|t| !t.dead).map(|t| t.next).filter(|t| *t > now).min().unwrap_or(now + HOUR);
        soon.clamp(now + 1000, now + HOUR)
    }

    /// How many messages haven't reached everybody yet (for "3 warten").
    pub fn waiting(&self) -> usize {
        self.out.values().filter(|i| i.msgs.is_some() && i.rel != Rel::Own).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MINUTE;
    use crate::testing::SeededRandom;

    struct Open;
    impl Way for Open {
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
        fn reaches(&self, _: &Target) -> bool {
            true
        }
    }

    /// Both send what they have; how many parcels `a` sent.
    fn talk(a: &mut Friends, b: &mut Friends, now: &mut Millis, rounds: usize) -> usize {
        let mut sent = 0;
        for _ in 0..rounds {
            for turn in [true, false] {
                let (x, y) = if turn { (&mut *a, &mut *b) } else { (&mut *b, &mut *a) };
                let from = x.id.endpoint;
                for d in x.pump(*now, &[&Open]) {
                    sent += turn as usize;
                    for w in &d.wires {
                        let _ = y.receive(w, Some(&from), *now);
                    }
                    x.sent(d.ticket, Outcome::Handed, *now).unwrap();
                }
            }
            *now += MINUTE;
        }
        sent
    }

    #[test]
    fn a_letter_of_a_later_kind_waits_for_the_update() {
        let root = std::env::temp_dir().join(format!("n0te-friends-later-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut now = 1_797_000_000_000;
        let new = |n: u8| Friends::create(&root.join(n.to_string()), "x", 0, [n; 32], "Tablet", 1_797_000_000_000, Box::new(SeededRandom::new(n as u64))).unwrap();
        let (mut a, mut b) = (new(1), new(2));
        let code = Code::parse(&a.make_code(now).unwrap()).unwrap();
        b.add_friend(&code, now).unwrap();
        talk(&mut a, &mut b, &mut now, 3);
        let (pa, pb) = (a.me(), b.me());
        a.confirm(&pb, now).unwrap();
        b.confirm(&pa, now).unwrap();
        talk(&mut a, &mut b, &mut now, 5);
        assert!(a.out.is_empty() && b.friend(&pa).is_some());
        b.events();

        a.post(Rel::Friend(pb), vec![Who::Person(pb)], 700, vec![1, 2, 3], None, now).unwrap();
        let chat = a.chat_with(&pb);
        a.send(&chat, vec![Part::Text("danach".into())], None, now).unwrap();
        talk(&mut a, &mut b, &mut now, 5);
        // What b knows arrives; the other one is said once and stays with the sender.
        assert_eq!(b.chat(&chat).unwrap().len(), 1);
        assert_eq!(b.events().iter().filter(|e| matches!(e, Event::Newer { person } if *person == pa)).count(), 1);
        assert_eq!(a.out.values().map(|i| i.kind).collect::<Vec<_>>(), [700]);
        // It is tried again, for the day b is up to date, but not without end.
        assert!(talk(&mut a, &mut b, &mut now, 24 * 60) >= 1);
        assert_eq!(a.out.len(), 1);
        now += 31 * DAY;
        talk(&mut a, &mut b, &mut now, 2);
        assert!(a.out.is_empty());
        drop((a, b));
        let _ = std::fs::remove_dir_all(&root);
    }
}
