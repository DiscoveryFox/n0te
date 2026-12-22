//! What letters say: the kinds and their contents. Kinds are only ever added.

use serde::{Deserialize, Serialize};

use crate::chat::{ChatId, Have, Known, Marks, MsgId, Record};
use crate::friends::{Friend, Settings};
use crate::group::Group;
use crate::outbox::{ItemId, Rel, Who};
use crate::person::{Cards, PersonId};
use crate::Millis;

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
pub(crate) const REQUEST: u16 = 20;
pub(crate) const REVEAL: u16 = 21;
pub(crate) const CONFIRM: u16 = 22;
pub(crate) const OWN: u16 = 30;
pub(crate) const PASS: u16 = 31;
pub(crate) const OWN_CHAT: u16 = 32;
pub(crate) const SIGNAL: u16 = 40;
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
    pub hints: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Summary {
    pub chat: ChatId,
    pub have: Have,
    pub reply: bool,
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
    pub hints: Vec<String>,
}

/// Between own devices: any part of what they share. Newer parts win, so order doesn't matter.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Own {
    pub cards: Option<Cards>,
    pub friends: Vec<(PersonId, Friend)>,
    pub removed: Vec<(PersonId, u64)>,
    pub groups: Vec<Group>,
    pub settings: Option<Settings>,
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
    pub expires: Millis,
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
