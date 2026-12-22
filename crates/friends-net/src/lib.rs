//! How n0te's friends get their parcels when they aren't online together.
//!
//! [`n0te_friends`] decides what has to go to whom; this crate carries it:
//!
//! * [`Net`] runs a [`Friends`](n0te_friends::Friends): one thread that asks it what to send,
//!   hands it what came, and sleeps in between. Without a friend (or a code someone could use) it
//!   sleeps for ever: no connection, no timer.
//! * Free Nostr relays as blind mailboxes ([`plan`], [`nostr`]): sealed blocks of at most 30 kB,
//!   at three relays each, reported as lying there only after they were read back.
//! * The user's own Google Drive ([`drive`]) for parcels that relays can't take and for files;
//!   friends read them by a link they get in a sealed letter, without an account.
//! * Connections between devices come from the engine ([`Road`]).
//!
//! # What the others see
//!
//! * A **relay** sees an internet address and the mailboxes it asks for: that these belong to one
//!   person, not to whom, and which of them something came for and when. It sees a part of a
//!   person's mailboxes, not all of them: each address belongs to five of the eight relays by a
//!   hash, each week others, so in a day it is more than half. Relays that compare notes can put
//!   the parts together, by the internet address. Nothing here hides that address.
//! * It can also **recognise a person from one week to the next**, from another network too: an
//!   address is asked for from two weeks before its own week until five weeks after it, so most
//!   of the addresses in a question were in last week's already.
//! * Everybody can see at a relay how many blocks lie in a mailbox and when they came. The
//!   addresses look random and change weekly; they don't say whose they are.
//! * **Google** sees who puts things into their Drive, how big they are, and the internet
//!   addresses that fetch them. Not what they are, and the friend's name nowhere.
//! * A **friend** who names relays of their own learns the internet address of whoever writes to
//!   them there. (Friends connect directly too, so they know it anyway.)
//!
//! Every byte that comes from a relay or from Drive is somebody else's: it is limited before it
//! is kept, read strictly, and counts only if it opens with a friendship's keys.

use std::sync::Arc;
use std::time::Duration;

use n0te_friends::Millis;

pub mod address;
pub mod drive;
mod driver;
pub mod nostr;
pub mod plan;
mod relay;
mod session;
mod socket;
mod state;

pub use address::Relay;
pub use driver::{Config, DriveStatus, FileNote, Host, Mode, Net, Network, RelayState, RelayStatus, Road, Round, Status};

/// The clock: milliseconds since 1970. (Tests have their own.)
pub type Clock = Arc<dyn Fn() -> Millis + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as Millis))
}

/// Relays that took sealed blocks without an account and still had all of them later (measured
/// in December 2026). Which of them are used for a mailbox is decided by [`plan`]. This list may
/// change from version to version; most mailboxes then still have relays in common.
pub const RELAYS: [&str; 8] = ["nos.lol", "relay.primal.net", "nostr.mom", "offchain.pub", "relay.nos.social", "nostr.bitcoiner.social", "relay.ditto.pub", "nostr.data.haus"];

/// How long things may take, and how often they are done.
#[derive(Debug, Clone)]
pub struct Pace {
    /// Until a connection stands.
    pub connect: Duration,
    /// Until a relay says something when it should.
    pub answer: Duration,
    /// For one parcel; twice that for a look into the mailboxes.
    pub visit: Duration,
    /// How long a connection stays open after the last thing to do.
    pub linger: Duration,
    /// How long an open line may be silent before it is asked whether it is still there.
    /// (Below the 100 s after which some relays hang up.)
    pub quiet: Duration,
    /// Until something just stored can be found.
    pub settle: Duration,
    /// Between events once there are many.
    pub gap: Duration,
    /// How long a relay that is down is left alone: the first time, and at most.
    pub rest: (Duration, Duration),
    /// The same for one that has too much to do.
    pub rest_slow: (Duration, Duration),
    /// With a line open: how often other relays are looked into as well.
    pub round: Duration,
}

impl Default for Pace {
    fn default() -> Pace {
        let s = Duration::from_secs;
        Pace {
            connect: s(15),
            answer: s(20),
            visit: s(120),
            linger: s(3),
            quiet: s(90),
            settle: Duration::from_millis(1500),
            gap: Duration::from_millis(250),
            rest: (s(30), s(3600)),
            rest_slow: (s(15 * 60), s(6 * 3600)),
            round: s(3600),
        }
    }
}
