//! What letters say: the kinds and their contents. Kinds are only ever added, and fields only at the
//! end with `#[serde(default)]` ([`crate::codec`]).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::chat::{ChatId, Check, Have, Known, Marks, MsgId, Record};
use crate::friends::{Friend, Settings};
use crate::group::Group;
use crate::outbox::{ItemId, Rel, Who};
use crate::codec::{dec, enc};
use crate::person::{Cards, Entry, PersonId, StepId};
use crate::store::{unwrap, wrap};
use crate::study::Signed;
use crate::{Millis, Result};

pub(crate) const RECORDS: u16 = 1;
pub(crate) const RECEIPT: u16 = 2;
pub(crate) const READ: u16 = 3;
pub(crate) const CARD: u16 = 4;
pub(crate) const SUMMARY: u16 = 5;
pub(crate) const GROUP: u16 = 6;
pub(crate) const GROUP_OUT: u16 = 7;
pub(crate) const LEAVE: u16 = 8;
pub(crate) const CARRY: u16 = 9;
pub(crate) const TAKEN: u16 = 10;
pub(crate) const CARRIED: u16 = 11;
pub(crate) const FILE_WANT: u16 = 12;
pub(crate) const FILE_READY: u16 = 13;
pub(crate) const LIES_AT: u16 = 14;
pub(crate) const FILE_GOT: u16 = 15;
/// "I don't know any more which of your devices are yours": nothing in it.
pub(crate) const DOUBT: u16 = 16;
/// The timer and the tasks of a group.
pub(crate) const STUDY: u16 = 17;
pub(crate) const REQUEST: u16 = 20;
pub(crate) const REVEAL: u16 = 21;
pub(crate) const CONFIRM: u16 = 22;
pub(crate) const OWN: u16 = 30;
pub(crate) const PASS: u16 = 31;
pub(crate) const OWN_CHAT: u16 = 32;
pub(crate) const SIGNAL: u16 = 40;
/// All of these, for "that is from a later n0te".
pub(crate) const KNOWN: [u16; 24] = [
    RECORDS, RECEIPT, READ, CARD, SUMMARY, GROUP, GROUP_OUT, LEAVE, CARRY, TAKEN, CARRIED, FILE_WANT, FILE_READY, LIES_AT, FILE_GOT, DOUBT, STUDY, REQUEST, REVEAL, CONFIRM, OWN, PASS, OWN_CHAT, SIGNAL,
];
/// Only in the outbox: records after which there is more. They travel as [`RECORDS`].
pub(crate) const RECORDS_MORE: u16 = 1001;

#[derive(Serialize, Deserialize)]
pub(crate) struct Records {
    pub chat: ChatId,
    pub records: Vec<Record>,
    /// There is more: ask again.
    pub more: bool,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Read {
    pub chat: ChatId,
    pub marks: Marks,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct CardNews {
    pub cards: Cards,
}

/// Out of a group, by the founder's list with that number.
#[derive(Serialize, Deserialize)]
pub(crate) struct GroupOut {
    pub chat: ChatId,
    pub epoch: u64,
}

/// "I leave", and the list known then: once taken in again, an old goodbye doesn't count.
#[derive(Serialize, Deserialize)]
pub(crate) struct Leave {
    pub chat: ChatId,
    pub epoch: u64,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct FileWant {
    pub chat: ChatId,
    pub of: MsgId,
    pub hash: [u8; 32],
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Summary {
    pub chat: ChatId,
    pub have: Have,
    pub reply: bool,
    /// Brought before and not believed: not again.
    pub refused: Have,
    /// For each of the recipient's devices.
    pub checks: Vec<Check>,
    /// The list of the group known here: who has a later one brings it.
    pub epoch: u64,
    /// Of a group: the timer and tasks known here, in one number. Who has others sends them.
    #[serde(default)]
    pub study: Option<[u8; 32]>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct StudyNews {
    pub chat: ChatId,
    /// How far the relays' clock is ahead of the sender's.
    pub off: i64,
    pub entries: Vec<Signed>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Carry {
    /// Whom it is for, readable only for someone who knows that person already.
    pub salt: [u8; 16],
    pub tag: [u8; 32],
    pub parcel: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Taken {
    pub item: ItemId,
    pub ok: bool,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct FileReady {
    pub hash: [u8; 32],
    pub place: String,
}

/// A parcel too big for the relays lies somewhere else.
#[derive(Serialize, Deserialize)]
pub(crate) struct LiesAt {
    pub item: ItemId,
    pub place: String,
    /// [`crate::parcel::parcel_hash`]: whoever keeps it can't swap it.
    pub hash: [u8; 16],
    pub size: u32,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Reveal {
    pub code: [u8; 16],
    pub nonce: [u8; 32],
}

/// Between own devices: any part of what they share. Newer parts win, so order doesn't matter.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Own {
    pub cards: Option<Cards>,
    /// Removals in `cards` or elsewhere that don't count there.
    pub refused: BTreeSet<StepId>,
    pub friends: Vec<(PersonId, Friend)>,
    pub removed: Vec<(PersonId, u64)>,
    /// Those of them whose conversation goes too.
    pub forget: Vec<PersonId>,
    pub groups: Vec<Group>,
    pub settings: Option<Settings>,
    /// Groups that are gone for good, up to that list.
    pub left: Vec<(ChatId, u64)>,
    #[serde(default)]
    pub studies: Vec<StudyNews>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct OwnChat {
    pub chat: ChatId,
    pub known: Known,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Pass {
    pub item: ItemId,
    pub rel: Rel,
    pub to: Vec<Who>,
    pub kind: u16,
    pub data: Vec<u8>,
    pub msgs: Option<(ChatId, Vec<MsgId>)>,
    pub created: Millis,
    /// How long it is still tried.
    pub life: Millis,
}

const VAULT: &[u8; 4] = b"n0v1";
const DEVICE: &[u8; 4] = b"n0d1";

impl Bundle {
    pub(crate) fn write(&self) -> Vec<u8> {
        wrap(VAULT, &enc(self))
    }
    pub(crate) fn read(b: &[u8]) -> Result<Bundle> {
        dec(&unwrap(VAULT, b)?)
    }
}
/// What a new device shows the one that puts it on the list.
pub(crate) fn write_entry(e: &Entry) -> Vec<u8> {
    wrap(DEVICE, &enc(e))
}
pub(crate) fn read_entry(b: &[u8]) -> Result<Entry> {
    dec(&unwrap(DEVICE, b)?)
}

/// All a new own device or the vault needs.
#[derive(Serialize, Deserialize)]
pub(crate) struct Bundle {
    pub secret: crate::crypto::Secret,
    pub own: Own,
    /// Signs the next card after every device is lost (vault only).
    pub recovery: Option<crate::crypto::Secret>,
    pub chats: Vec<(ChatId, Vec<u8>)>,
}
