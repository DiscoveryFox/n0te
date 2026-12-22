//! What is on its way: items, the ways they can take, and where each one really is.
//!
//! An item stays until every recipient confirmed it or 30 days are over. (Days in which n0te ran:
//! a clock that was wrong and is put right drops nothing.) What others must know in any case stays
//! until they do: which devices are someone's, who is in a group. Each way is tried again with
//! growing pauses. The state only ever says what is known:
//!
//! * [`State::Later`] "Beim nächsten Treffen": it was tried for long enough. It is in the
//!   conversation and comes over as soon as both are connected.
//! * [`State::Waiting`] "Wartet hier": nobody else has it.
//! * [`State::Ready`] "Liegt bereit": an own laptop, a relay, Drive or a mutual friend holds it.
//! * [`State::Arrived`] "Angekommen": a device of the recipient confirmed it, signed.
//! * [`State::Read`] "Gelesen": they told so (only if both sides allow read marks).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::chat::{ChatId, MsgId};
use crate::person::{Device, DeviceId, Endpoint, PersonId};
use crate::{DAY, HOUR, MINUTE, Millis};

/// How long an item is tried.
pub const EXPIRY_DAYS: u64 = 30;
pub const CARRY_DAYS: u64 = 7;
/// What stays until it is confirmed, once it is old: how often it still goes to relays or Drive.
const RARELY: Millis = 14 * DAY;

/// The kinds of ways, the quickest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WayKind {
    /// A connection to a device of the recipient.
    Direct,
    /// The same, found in the same Wi-Fi.
    SameWifi,
    /// An own device takes it and passes it on. [`Friends`](crate::Friends) does this itself
    /// over a direct way to that device; the engine offers no way of this kind.
    OwnDevice,
    Relay,
    Drive,
    /// A mutual friend carries it. Done here too, over a direct way to that friend.
    Carrier,
}

impl WayKind {
    pub fn name(self) -> &'static str {
        match self {
            WayKind::Direct => "Direkt",
            WayKind::SameWifi => "Gleiches WLAN",
            WayKind::OwnDevice => "Eigenes Gerät",
            WayKind::Relay => "Relay",
            WayKind::Drive => "Google Drive",
            WayKind::Carrier => "Gemeinsamer Freund",
        }
    }
    pub(crate) fn direct(self) -> bool {
        matches!(self, WayKind::Direct | WayKind::SameWifi)
    }
}

/// A way the engine offers right now: one relay, Drive, or "direct".
pub trait Way {
    /// Always the same for the same way ("direct", "relay:nos.lol").
    fn id(&self) -> String;
    fn kind(&self) -> WayKind;
    /// The most bytes in one go (a relay: [`crate::parcel::RELAY_PIECE`]).
    fn limit(&self) -> usize;
    /// How many pieces a parcel may be cut into.
    fn pieces(&self) -> usize {
        if self.kind() == WayKind::Relay { 10 } else { 1 }
    }
    /// About how long until it is there, for the order in which ways are tried.
    fn delay(&self) -> Millis;
    /// The order among ways of one kind for this target: relays share the mailboxes out among
    /// themselves, so that none of them sees all.
    fn rank(&self, _to: &Target) -> u64 {
        self.delay()
    }
    /// Smaller parcels aren't worth this way. (What reaches it goes over Drive first, and over
    /// relays only if that doesn't work.)
    fn least(&self) -> usize {
        0
    }
    /// Whether it leads to `to` now. Direct ways: a connection to one of `to.endpoints` is open.
    fn reaches(&self, to: &Target) -> bool;
}

/// Where a parcel goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// None: a whole group's mailbox.
    pub person: Option<PersonId>,
    /// The devices that can open it; one of them is enough.
    pub endpoints: Vec<Endpoint>,
    /// The mailbox (relays: the receiver's tag; Drive: the file's name).
    pub address: [u8; 32],
    /// What the recipient said about where to deliver (relays they read).
    pub hints: Vec<String>,
}

/// Something to send now. The engine says with [`Friends::sent`](crate::Friends::sent) how it went.
#[derive(Debug, Clone)]
pub struct Dispatch {
    pub ticket: u64,
    /// What is on its way: the same over all ways and at every try.
    pub item: [u8; 16],
    /// The [`Way::id`].
    pub way: String,
    pub to: Target,
    /// One parcel, or its pieces. All of them have to go out.
    pub wires: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Given to an open connection. Says nothing about arriving; the receipt does.
    Handed,
    /// It lies there and can be fetched. For relays only after reading it back (some say yes and
    /// keep nothing). Drive says [`Friends::placed`](crate::Friends::placed) instead.
    Stored,
    Failed,
    /// This way will never take it.
    Refused,
}

/// Where a message is for one recipient.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// Nothing is under way any more: it comes over at the next direct connection.
    Later,
    Waiting,
    /// With whom it lies.
    Ready(WayKind),
    Arrived,
    Read,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Later => "Beim nächsten Treffen",
            State::Waiting => "Wartet hier",
            State::Ready(_) => "Liegt bereit",
            State::Arrived => "Angekommen",
            State::Read => "Gelesen",
        }
    }
}

/// The relationship an item belongs to: which secret, which mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(crate) enum Rel {
    Own,
    Friend(PersonId),
    Group(ChatId),
    /// A group under an older list's secret: how a member who isn't our friend gets the next one.
    GroupAt(ChatId, u64),
    /// Becoming friends, under the code's secret, and then under the new friendship's.
    Code(PersonId),
    Root(PersonId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(crate) enum Who {
    Person(PersonId),
    Device(DeviceId),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct To {
    pub who: Who,
    pub done: bool,
    /// Who holds it for them.
    pub stored: Option<WayKind>,
}

impl To {
    pub(crate) fn new(who: Who) -> To {
        To { who, done: false, stored: None }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Try {
    pub count: u32,
    pub next: Millis,
    pub stored: bool,
    pub dead: bool,
}

pub(crate) type ItemId = [u8; 16];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Item {
    pub id: ItemId,
    pub rel: Rel,
    pub to: Vec<To>,
    pub kind: u16,
    pub data: Vec<u8>,
    /// Records go as they are when it leaves (a deleted text doesn't go out any more).
    pub msgs: Option<(ChatId, Vec<MsgId>)>,
    pub created: Millis,
    /// When it was put in, by the time that really passed ([`Item::life`] too), not by the clock
    /// on the wall.
    pub born: Millis,
    /// How long it is tried; [`Item::KEEPS`]: until it is confirmed.
    pub life: Millis,
    /// When it was over, by the time n0te ran: it is tried a little longer then, see `over`.
    pub last: Millis,
    /// When an old one last went where it lies ready.
    pub rested: Millis,
    /// A newer item with the same name takes its place.
    pub replace: Option<String>,
    /// Only over direct ways.
    pub direct: bool,
    /// Stays until confirmed (all but receipts).
    pub receipt: bool,
    /// Taken over from an own device.
    pub passed: bool,
    /// Carried for this friend: goes straight to the recipient or nowhere.
    pub carried: Option<PersonId>,
    /// This one only says where that other one lies.
    pub about: Option<ItemId>,
    /// The letter that says where this one lies.
    pub told_by: Option<ItemId>,
    /// Sealed to exactly these devices (else to those on the card).
    pub devices: Vec<Device>,
    /// The own card it brings.
    pub mark: [u8; 32],
    #[serde(skip)]
    pub tries: BTreeMap<String, Try>,
}

impl Item {
    pub(crate) const KEEPS: Millis = Millis::MAX;

    pub(crate) fn new(id: ItemId, rel: Rel, to: Vec<Who>, kind: u16, data: Vec<u8>, now: Millis) -> Item {
        Item {
            id,
            rel,
            to: to.into_iter().map(To::new).collect(),
            kind,
            data,
            msgs: None,
            created: now,
            born: 0,
            life: EXPIRY_DAYS * DAY,
            last: 0,
            rested: 0,
            replace: None,
            direct: false,
            receipt: true,
            passed: false,
            carried: None,
            about: None,
            told_by: None,
            devices: vec![],
            mark: [0; 32],
            tries: BTreeMap::new(),
        }
    }
    pub(crate) fn open(&self) -> bool {
        self.to.iter().any(|t| !t.done)
    }
    pub(crate) fn old(&self, age: Millis) -> bool {
        age.saturating_sub(self.born) > EXPIRY_DAYS * DAY
    }
    /// An old one that went out not long ago.
    pub(crate) fn rests(&self, age: Millis, now: Millis) -> bool {
        self.old(age) && now.abs_diff(self.rested) < RARELY
    }
}

/// The pause before the next try.
pub(crate) fn pause(o: Outcome, count: u32) -> Millis {
    let n = count.saturating_sub(1).min(20);
    match o {
        // (When a connection opens again, both compare what they have anyway.)
        Outcome::Handed => ((20_000u64) << n).min(if n < 12 { 10 * MINUTE } else { HOUR }),
        // It lies there; only in case the relay forgot it.
        Outcome::Stored => ((6 * HOUR) << n.min(4)).min(3 * DAY),
        _ => ((30_000u64) << n).min(HOUR),
    }
}

/// Whether a try is due. A `next` far ahead comes from a clock that has been put right since.
pub(crate) fn due(t: Option<&Try>, now: Millis) -> bool {
    t.is_none_or(|t| !t.dead && (now >= t.next || t.next - now > 4 * DAY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_grow_and_end() {
        let p: Vec<_> = (1..40).map(|n| pause(Outcome::Failed, n)).collect();
        assert_eq!((p[0], p[1], *p.last().unwrap()), (30_000, 60_000, HOUR));
        assert!(p.is_sorted());
        assert_eq!(pause(Outcome::Stored, 1), 6 * HOUR);
        assert_eq!(pause(Outcome::Stored, 9), 3 * DAY);
        assert!(!due(Some(&Try { next: 100, ..Try::default() }), 50));
        assert!(due(Some(&Try { next: 400 * DAY, ..Try::default() }), 50), "the clock was wrong");
    }
}
