//! n0te's friends, without a server: the logic only. No network, no clock, no UI.
//!
//! The engine (n0te-sync, the apps) owns the connections. It hands in the time, received bytes
//! and the ways that are there ([`Friends::receive`], [`Friends::pump`], [`Friends::sent`]) and
//! takes out what to send, what happened ([`Friends::events`]) and where to listen
//! ([`Friends::mailboxes`]). Everything is kept in one folder, which only one process may open.
//!
//! * [`person`]: who someone is. A person key, and a list of devices made of signed steps, with
//!   **the rules** for who may change it and what a removal does.
//! * [`contact`]: becoming friends with a code, four words and two confirmations.
//! * [`parcel`]: what travels. Sealed to devices, signed inside, no sender outside.
//! * [`chat`], [`content`]: conversations and what a message holds. [`files`]: files on demand.
//! * [`group`]: groups up to eight.
//! * [`study`]: the timer and the tasks of a group.
//! * [`outbox`]: on its way, by which way, and the five honest states.
//! * [`friends`]: [`Friends`], which puts it together.
//!
//! The cryptography is listed, with reasons, in [`crypto`].
//!
//! # Who learns what
//!
//! * **Outsiders and relays** see random blocks of a few sizes, when they come and go, the internet
//!   address that brings or fetches them, and mailbox addresses that change weekly. Not who
//!   writes, not to whom, not what. But a relay sees which mailboxes a connection asks for, and
//!   those of the weeks before too: so it can tell that they belong to one person, and follow that
//!   person from week to week (n0te-friends-net spreads them over the relays: each sees a part).
//!   They can drop, delay, repeat and reorder. The outbox goes on until the receipt comes, and
//!   what is repeated changes nothing: lists, group lists, goodbyes and marks carry numbers, and
//!   an old one never counts again, also after a restart.
//! * **Carriers** (mutual friends) can't open what they carry, and the parcel names no sender. But
//!   they know which friend handed it to them and to which friend they give it, and with one hop
//!   that friend *is* the sender. They also see that week's address of that friendship. Offering a
//!   parcel tells whether the two know each other.
//! * **A friend** can keep or show around what they were sent, claim not to have got it, and fill
//!   their own room (32 MiB in a group, 128 MiB alone) and hour. They see the names and iroh ids of
//!   all one's devices, which are on the card. They can't write in another person's name, change or
//!   delete others' messages, or use up what others may send. Once blocked they are neither heard
//!   nor read, in common groups neither; but in those the other members still pass on to them what
//!   is written there, and they see that one is still in it. In a group everybody learns who else
//!   is in it. They can give two members different texts under the same number: then each of the
//!   two keeps the one that came first. And they can say goodbye to some only: who does stays on
//!   the list, marked, until the founder's next one ([`GroupInfo::leaving`]). A group's timer and
//!   tasks belong to everybody in it: each may change and take off all of them. Who changed one
//!   last is signed; who ticked it off or started the timer *before that* is only what they say.
//! * **The founder of a group** says who is in it, and which devices they have. For members who
//!   are friends of each other their own word counts, for the others the founder's.
//! * **A lost device** holds the person key and the friendships' secrets until it is removed. After
//!   that friends seal nothing to it and accept nothing from it, nor from any device or vault key
//!   that came onto the list only through it, and nothing puts it back: not its own signature, not
//!   an own device that hadn't heard, not a list or a vault from before (the rules in [`person`]).
//!   But each friend has to hear of it first. Until then it reads and writes as its owner.
//!
//!   If whoever holds it removes the *other* devices first, whoever hears only that believes it. As
//!   soon as they hear both sides, they believe neither: "in doubt nobody" ([`Event::InDoubt`] for
//!   friends, [`Event::DevicesUnclear`] on the own devices). A device that was taken off can object
//!   like that for [`person::OBJECT_DAYS`] days, no longer: else every device ever sold could do
//!   it. Comparing the four words again settles it for good, and on the own devices the person says
//!   which ones are theirs ([`Friends::settle_devices`]). The price: within those two weeks a thief
//!   can keep friends from hearing the owner until they compare words.
//! * **The vault** is as good as a device. Who can open it can come back as its owner, until a
//!   device is taken off the list (that ends all vaults from before, whoever made them) and friends
//!   hear of it. So after every removal a new one is due ([`Friends::vault_due`]).
//! * There is no forward secrecy per message: who gets a device's keys *and* recorded parcels can
//!   open those sealed to that device.
//!
//! # Formats
//!
//! Every struct is written with its length ([`codec`]), so letters and files may get new fields at
//! the end: a later n0te gives missing ones their default, today's skips what it doesn't know. A
//! file says which version is needed to read it; one from a too new n0te is left alone and said
//! ([`Error::Newer`]). The same goes for the vault ([`Friends::check_vault`]), for lists of devices,
//! and for what lies in Drive or at a relay, which are the parcels.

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
pub mod study;
#[doc(hidden)]
pub mod testing;
pub mod words;

pub use chat::{Chat, ChatId, Message, MsgId};
pub use codec::clean;
pub use contact::Code;
pub use content::{FileKind, FileOffer, Part, Place, Stroke};
pub use crypto::{OsRandom, Random};
pub use friends::{ChatRow, Event, Friends, GroupInfo, LIES, Mailbox, NewDevice, PendingInfo, Received, Rules, Settings, Signal};
pub use outbox::{Dispatch, Outcome, State, Target, Way, WayKind};
pub use study::{Study, Task, TaskChange, TaskId, Timer, TimerStep};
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
    /// A newer n0te wrote this. Nothing was changed: update, and never offer to begin anew.
    #[error("braucht ein neueres n0te")]
    Newer,
    /// Only test versions before the first release with friends wrote this. Nothing was changed.
    /// (Older formats since then are read.)
    #[error("von einer alten Testversion")]
    TooOld,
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
    /// Another message has that number already.
    #[error("die Nummer gibt es schon")]
    Twice,
    #[error("die Datei hat sich geändert")]
    Changed,
    /// Really damaged, both copies of it.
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
