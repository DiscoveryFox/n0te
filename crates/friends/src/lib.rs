//! n0te's friends, without a server: the logic only. No network, no clock, no UI.
//!
//! The engine (n0te-sync, the apps) owns the connections. It hands in the time, received bytes
//! and the ways that are there ([`Friends::receive`], [`Friends::pump`], [`Friends::sent`]) and
//! takes out what to send, what happened ([`Friends::events`]) and where to listen
//! ([`Friends::mailboxes`]). Everything is kept in one folder, which only one process may open.
//!
//! * [`person`]: who someone is. A person key, and a signed card with the list of devices.
//! * [`contact`]: becoming friends with a code, four words and two confirmations.
//! * [`parcel`]: what travels. Sealed to devices, signed inside, no sender outside.
//! * [`chat`], [`content`]: conversations and what a message holds. [`files`]: files on demand.
//! * [`group`]: groups up to eight.
//! * [`outbox`]: on its way, by which way, and the four honest states.
//! * [`friends`]: [`Friends`], which puts it together.
//!
//! The cryptography is listed, with reasons, in [`crypto`].
//!
//! # Who learns what
//!
//! * **Outsiders and relays** see random blocks of a few sizes, when they come and go, the internet
//!   address that brings or fetches them, and mailbox addresses that change weekly. Not who
//!   writes, not to whom, not what. But a relay sees which mailboxes a connection asks for, so it
//!   can tell that these belong to one person (n0te-friends-net spreads them over the relays: each
//!   sees a part). They can drop, delay, repeat and reorder; the
//!   outbox repeats until the receipt comes, and repeated things change nothing.
//! * **Carriers** (mutual friends) can't open what they carry, and the parcel names no sender. But
//!   they know which friend handed it to them and to which friend they give it, and with one hop
//!   that friend *is* the sender. Offering a parcel also tells whether the two know each other.
//! * **A friend** can keep or show around what they were sent, claim not to have got it, and fill
//!   their quota. They can't write in another person's name, change or delete others' messages,
//!   learn of other friends, or reach anyone once blocked. They can give two members of a group
//!   different texts under the same number.
//! * **A lost device** holds the person key and the friendships' secrets until it is removed. After
//!   that friends seal nothing to it and accept nothing from it, and it can't sign itself back.
//!   Whoever holds it can still compute mailbox addresses of friendships that existed then, and
//!   if they remove the *other* devices first, friends who hear that first believe it.
//! * There is no forward secrecy per message: who gets a device's keys *and* recorded parcels can
//!   open those sealed to that device.

pub mod chat;
mod codec;
pub mod contact;
pub mod content;
pub mod crypto;
pub mod files;
pub mod friends;
pub mod group;
mod news;
pub mod outbox;
pub mod parcel;
pub mod person;
mod store;
#[doc(hidden)]
pub mod testing;
pub mod words;

pub use chat::{Chat, ChatId, Message, MsgId};
pub use codec::clean;
pub use contact::Code;
pub use content::{FileKind, FileOffer, Part, Place, Stroke};
pub use crypto::{OsRandom, Random};
pub use friends::{ChatRow, Event, Friends, GroupInfo, Mailbox, NewDevice, PendingInfo, Received, Rules, Settings, Signal};
pub use outbox::{Dispatch, Outcome, State, Target, Way, WayKind};
pub use person::{Card, Device, DeviceId, Endpoint, PersonId};

/// Milliseconds since 1970, as the engine's clock says.
pub type Millis = u64;
pub const MINUTE: Millis = 60_000;
pub const HOUR: Millis = 60 * MINUTE;
pub const DAY: Millis = 24 * HOUR;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("nicht lesbar")]
    Unreadable,
    #[error("nicht echt")]
    Forged,
    #[error("nicht für dieses Gerät")]
    NotForUs,
    #[error("braucht ein neueres n0te")]
    Newer,
    #[error("zu groß")]
    TooBig,
    #[error("zu viele")]
    TooMany,
    #[error("nichts darin")]
    Empty,
    #[error("nicht erlaubt")]
    NotAllowed,
    #[error("kein Gerät, das es öffnen könnte")]
    NoDevice,
    #[error("kein n0te-Freundescode")]
    NotACode,
    #[error("der Code ist abgelaufen")]
    Expired,
    #[error("das bist du selbst")]
    Yourself,
    #[error("blockiert")]
    Blocked,
    #[error("unbekannt")]
    Unknown,
    #[error("die Datei hat sich geändert")]
    Changed,
    #[error("der Freunde-Schlüssel dieses Geräts ist beschädigt")]
    KeyDamaged,
    #[error("Freunde sind schon in einem anderen n0te offen")]
    InUse,
    #[error("Speicher: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn hex(b: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(b)
}
