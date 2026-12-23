//! What the engine remembers about friends besides `n0te_friends`' own folder: addresses, files,
//! what was shared. Nothing in it is a secret key, but whom somebody knows is nobody's business
//! either: the file is this user's only, and it is written beside the profile, never synced.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use iroh::EndpointAddr;
use n0te_core::friends::{PausedDevice, Removed};
use n0te_friends::{FileOffer, Millis};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Notes {
    /// "Sofort" (this device only).
    pub instant: bool,
    /// Conversations muted here (this device only).
    pub muted: BTreeSet<String>,
    /// Person → the last sign of life.
    pub seen: BTreeMap<String, Millis>,
    /// Friends' devices: where they were reached last.
    pub addrs: BTreeMap<String, EndpointAddr>,
    /// Own devices on the profile (device → node id): to know which one it was that is gone.
    pub mine: BTreeMap<String, String>,
    /// Device → node id of the pairing it really came through, or said so over: no mere claim.
    pub through: BTreeMap<String, String>,
    /// Device → node id (that pairing, else what the list claimed) of those that went off the
    /// profile and weren't looked at yet: the own devices disagree.
    pub off: BTreeMap<String, String>,
    /// Devices the user took off on this one: their pairing ends without another question.
    pub taken: BTreeSet<String>,
    /// Paused devices the user was already notified of.
    pub asked: BTreeSet<String>,
    /// Own devices that were taken off here, until the user has read it.
    pub removed: Vec<Removed>,
    /// Node ids of own devices that were taken off the profile: they don't get it back by merely
    /// asking (a lost device is still paired with those that haven't heard of it).
    pub gone: BTreeSet<String>,
    /// Own devices (node ids) this one took on the profile, that haven't shown up with it yet.
    pub awaited: BTreeMap<String, Millis>,
    /// Friends whose n0te is newer, and whose card was refused.
    pub newer: BTreeSet<String>,
    pub odd: BTreeSet<String>,
    pub shares: Vec<SharedWith>,
    /// Files offered from here (hash → where they lie).
    pub offers: BTreeMap<String, Offered>,
    /// Files somebody wants from us.
    pub gives: Vec<Give>,
    /// Files we asked for (hash →).
    pub wants: BTreeMap<String, Want>,
    /// Cloud vaults a test version's copy of the profile was taken out of.
    pub swept: BTreeSet<String>,
}

/// With which own devices sync rests, and why. Beside the profile, so that it holds from the first
/// moment after a start, and without one too. Nothing of the pairing or the notes is touched: such
/// a device counts as one that is off, and what changed meanwhile goes out when the rest ends.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Paused {
    /// This device itself was taken off: with all, but those paired by hand since.
    pub all: bool,
    pub by_hand: BTreeSet<String>,
    /// Node id → the question.
    pub devices: BTreeMap<String, PausedDevice>,
}

impl Paused {
    pub fn read(path: &Path) -> Paused {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn has(&self, node: &str) -> bool {
        self.devices.contains_key(node) || (self.all && !self.by_hand.contains(node))
    }
}

/// A notebook shared with a friend.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SharedWith {
    pub invite: String,
    /// "" for a group.
    pub person: String,
    pub chat: String,
    pub message: String,
    /// What the user chose; the friend's own rule may still say no.
    pub write: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Offered {
    pub path: String,
    pub at: Millis,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Give {
    pub person: String,
    pub offer: FileOffer,
    pub since: Millis,
    /// Drive has the job.
    #[serde(default)]
    pub drive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Want {
    pub person: String,
    pub offer: FileOffer,
    pub since: Millis,
    /// Where it lies, once it is here.
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub gone: bool,
    #[serde(default)]
    pub failed: bool,
}

/// Somebody who names a thousand devices doesn't fill the file.
const MANY: usize = 500;

impl Notes {
    pub fn read(path: &Path) -> Notes {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn write(&self, path: &Path) -> bool {
        let Ok(b) = serde_json::to_vec(self) else { return false };
        n0te_core::store::write_atomic(path, &b).is_ok() && n0te_platform::fs::make_private(path).is_ok()
    }
    /// The user hears of a device that is off, until they say that they read it.
    pub fn tell_removed(&mut self, r: Removed) {
        self.removed.retain(|x| x.id != r.id);
        self.removed.push(r);
        let n = self.removed.len();
        self.removed.drain(..n.saturating_sub(16));
    }
    /// Old things go.
    pub fn tidy(&mut self, now: Millis) {
        const DAY: Millis = n0te_friends::DAY;
        self.gives.retain(|g| now.saturating_sub(g.since) < 14 * DAY);
        self.wants.retain(|_, w| !w.path.is_empty() || now.saturating_sub(w.since) < 45 * DAY);
        while self.addrs.len() > MANY {
            self.addrs.pop_first();
        }
        while self.wants.len() > 4 * MANY {
            self.wants.pop_first();
        }
        let n = self.gives.len();
        self.gives.drain(..n.saturating_sub(MANY));
    }
}
