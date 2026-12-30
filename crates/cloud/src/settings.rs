//! What the user set for the cloud, per device: the connected accounts and, for each, whether
//! it syncs, whether it keeps backups (how often, how long), and whether PDFs and pictures go
//! up too. Kept with the account's tokens and keys in `<library>/cloud/cloud.json`, readable by
//! this user only.

use serde::{Deserialize, Serialize};

use crate::oauth::{Kind, Token};

/// How long backups are kept: the newest of each hour for `hours` hours, of each day for
/// `days` days, of each week for `weeks` weeks, of each month for `months` months; older ones
/// go. The newest backup always stays. `all`: nothing is ever deleted automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retention {
    pub hours: u32,
    pub days: u32,
    pub weeks: u32,
    pub months: u32,
    #[serde(default)]
    pub all: bool,
}

impl Retention {
    pub const SHORT: Retention = Retention { hours: 24, days: 7, weeks: 4, months: 0, all: false };
    pub const STANDARD: Retention = Retention { hours: 24, days: 14, weeks: 8, months: 12, all: false };
    pub const LONG: Retention = Retention { hours: 48, days: 30, weeks: 26, months: 36, all: false };
    pub const ALL: Retention = Retention { hours: 0, days: 0, weeks: 0, months: 0, all: true };

    pub fn preset(name: &str) -> Option<Retention> {
        match name {
            "short" => Some(Self::SHORT),
            "standard" => Some(Self::STANDARD),
            "long" => Some(Self::LONG),
            "all" => Some(Self::ALL),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match *self {
            Self::SHORT => "short",
            Self::STANDARD => "standard",
            Self::LONG => "long",
            r if r.all => "all",
            _ => "custom",
        }
    }

    /// Which of `times` (unix seconds) to delete at `now`.
    pub fn to_delete(&self, times: &[u64], now: u64) -> Vec<u64> {
        if self.all {
            return Vec::new();
        }
        const H: u64 = 3600;
        const D: u64 = 86_400;
        let mut sorted = times.to_vec();
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        sorted.dedup();
        let mut seen = std::collections::HashSet::new();
        let mut delete = Vec::new();
        for (i, &t) in sorted.iter().enumerate() {
            let age = now.saturating_sub(t);
            let bucket = if age < self.hours as u64 * H {
                Some((0u8, t / H))
            } else if age < self.days as u64 * D {
                Some((1, t / D))
            } else if age < self.weeks as u64 * 7 * D {
                Some((2, t / (7 * D)))
            } else if age < self.months as u64 * 30 * D {
                Some((3, t / (30 * D)))
            } else {
                None
            };
            let keep = i == 0 || bucket.is_some_and(|b| seen.insert(b));
            if i == 0
                && let Some(b) = bucket
            {
                seen.insert(b);
            }
            if !keep {
                delete.push(t);
            }
        }
        delete
    }
}

impl Default for Retention {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// A connected account.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Account {
    /// Local id ("google-1", …).
    pub id: String,
    pub kind: Kind,
    /// The e-mail address, or the folder's name.
    pub label: String,
    /// Folder accounts: the folder.
    #[serde(default)]
    pub path: String,
    /// iPad: the folder's security-scoped bookmark (base64), to reach it after a restart.
    #[serde(default)]
    pub bookmark: String,
    /// Folder accounts: the folder the user chose (`path` is the vault in it: the folder itself
    /// or its "n0te" folder, see `Cloud::folder_vault`). Empty for accounts of older versions
    /// (their `path` is the chosen folder).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chosen: String,
    #[serde(default)]
    pub token: Option<Token>,
    /// The vault this account holds and its key (base64), once known.
    #[serde(default)]
    pub vault: String,
    #[serde(default)]
    pub key: String,
    /// The recovery code, kept so it can be shown again (the key is on this device anyway).
    #[serde(default)]
    pub recovery: String,
    /// The user still has to confirm they saved the recovery code.
    #[serde(default)]
    pub recovery_unconfirmed: bool,
    /// Signed in on this device, and the recovery code wasn't offered yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suggest_code: bool,

    #[serde(default = "yes")]
    pub sync: bool,
    #[serde(default = "yes")]
    pub backup: bool,
    /// Hours between automatic backups.
    #[serde(default = "daily")]
    pub every_h: u32,
    #[serde(default)]
    pub retention: Retention,
    /// PDFs and pictures go up too (for backups that are complete on their own).
    #[serde(default = "yes")]
    pub blobs: bool,
    /// Everything else of this device goes up too ([`crate::repo::whole`]), if the app set it up.
    #[serde(default = "yes")]
    pub whole: bool,
    /// When that was last up to date in the cloud (unix seconds).
    #[serde(default)]
    pub last_whole: u64,
    /// A backup when n0te was updated, before the new version saves anything.
    #[serde(default = "yes")]
    pub backup_on_update: bool,
    /// Came from another of the user's devices (signed in there).
    #[serde(default)]
    pub shared_from: String,

    /// When this device last uploaded, merged, took a backup, cleaned up (unix seconds).
    #[serde(default)]
    pub last_push: u64,
    #[serde(default)]
    pub last_pull: u64,
    #[serde(default)]
    pub last_backup: u64,
    #[serde(default)]
    pub last_gc: u64,
    /// A backup still to take, with this label (the one before an update, when the cloud was
    /// out of reach at the time).
    #[serde(default)]
    pub pending_backup: String,
    /// Protection being switched on (everything sealed again with a new key, `repo::Rekey`):
    /// kept until it is done, so an interrupted run goes on with the same key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rekey: Option<PendingKey>,
    /// A key another of the user's devices handed over that differs from this one's (protection
    /// switched on there, or a new code): taken once vault.json names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offer: Option<Offer>,
    /// Connected at the first start of the app: nothing goes up or down until the user chose
    /// what to load (`setup`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup: bool,
}

/// Protection on its way: the new key, its recovery code and vault id, and the old ones.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PendingKey {
    pub key: String,
    pub code: String,
    pub vault: String,
    pub old_key: String,
    pub old_vault: String,
    /// The user saved the code and said go.
    #[serde(default)]
    pub confirmed: bool,
    /// The code was shown before (else it still has to be confirmed afterwards).
    #[serde(default)]
    pub code_seen: bool,
    /// vault.json names the new key already.
    #[serde(default)]
    pub switched: bool,
}

/// A vault key from another own device.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    pub vault: String,
    pub key: String,
    #[serde(default)]
    pub recovery: String,
}

fn yes() -> bool {
    true
}

fn daily() -> u32 {
    24
}

impl Account {
    pub fn new(id: String, kind: Kind, label: String) -> Self {
        Account {
            id,
            kind,
            label,
            path: String::new(),
            bookmark: String::new(),
            chosen: String::new(),
            token: None,
            vault: String::new(),
            key: String::new(),
            recovery: String::new(),
            recovery_unconfirmed: false,
            suggest_code: false,
            sync: true,
            backup: true,
            every_h: 24,
            retention: Retention::STANDARD,
            blobs: true,
            backup_on_update: true,
            shared_from: String::new(),
            last_push: 0,
            last_pull: 0,
            last_backup: 0,
            last_gc: 0,
            pending_backup: String::new(),
            rekey: None,
            offer: None,
            setup: false,
            whole: true,
            last_whole: 0,
        }
    }
}

/// Everything in `cloud.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    #[serde(default)]
    pub accounts: Vec<Account>,
    /// Seconds between looks at the other devices' changes while n0te runs.
    #[serde(default = "pull_every")]
    pub pull_every_s: u64,
    /// Seconds after the last local change before it goes up.
    #[serde(default = "push_after")]
    pub push_after_s: u64,
    /// Accounts signed in here go to the user's other devices (over the paired, encrypted
    /// connection), so they needn't sign in there again.
    #[serde(default = "yes")]
    pub share_accounts: bool,
    /// Nothing over mobile data (Android tells when the network is metered).
    #[serde(default = "yes")]
    pub wifi_only: bool,
    /// All cloud work paused.
    #[serde(default)]
    pub paused: bool,
    /// The n0te version that last ran (a backup is taken when it changes).
    #[serde(default)]
    pub last_version: String,
}

impl Default for Settings {
    /// The same defaults as a `cloud.json` without the field (not Rust's zeros and falses).
    fn default() -> Self {
        serde_json::from_str("{}").expect("defaults")
    }
}

fn pull_every() -> u64 {
    120
}

fn push_after() -> u64 {
    20
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: u64 = 3600;
    const D: u64 = 86_400;

    #[test]
    fn retention_keeps_one_per_bucket_and_drops_the_oldest() {
        let now = 1000 * D;
        let r = Retention { hours: 24, days: 7, weeks: 4, months: 0, all: false };
        let times = vec![
            now - 10,
            now - 20 * 60, // same hour as the first? (bucket by clock hour)
            now - 5 * H + 600,
            now - 5 * H + 60, // same clock hour: the older goes
            now - 3 * D,
            now - 3 * D - H, // same day: one goes (unless the day boundary splits them)
            now - 20 * D,
            now - 40 * D, // beyond 4 weeks: goes
        ];
        let del = r.to_delete(&times, now);
        assert!(!del.contains(&(now - 10)), "the newest stays");
        assert!(del.contains(&(now - 5 * H + 60)));
        assert!(!del.contains(&(now - 5 * H + 600)));
        assert!(del.contains(&(now - 40 * D)));
        assert!(!del.contains(&(now - 20 * D)));
        assert!(Retention::ALL.to_delete(&times, now).is_empty());
        assert!(r.to_delete(&[now - 400 * D], now).is_empty(), "the only backup stays however old");
    }

    #[test]
    fn retention_is_stable_for_random_times() {
        let mut seed = 11u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            seed >> 20
        };
        let now = 3000 * D;
        for preset in [Retention::SHORT, Retention::STANDARD, Retention::LONG] {
            for _ in 0..200 {
                let times: Vec<u64> = (0..next() % 60).map(|_| now - next() % (500 * D)).collect();
                let del = preset.to_delete(&times, now);
                assert!(del.iter().all(|t| times.contains(t)));
                if let Some(newest) = times.iter().max() {
                    assert!(!del.contains(newest));
                }
                let kept: Vec<u64> = times.iter().filter(|t| !del.contains(t)).copied().collect();
                assert!(preset.to_delete(&kept, now).is_empty(), "thinning twice changes nothing");
                assert!(kept.len() as u32 <= 5 + preset.hours + preset.days + preset.weeks + preset.months, "bounded: {}", kept.len());
            }
        }
    }

    #[test]
    fn presets_have_names_and_settings_have_defaults() {
        for n in ["short", "standard", "long", "all"] {
            assert_eq!(Retention::preset(n).unwrap().name(), n);
        }
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((s.pull_every_s, s.push_after_s, s.share_accounts, s.wifi_only), (120, 20, true, true));
        assert_eq!(Settings::default(), s, "a missing cloud.json means the same defaults");
        let a: Account = serde_json::from_str(r#"{"id":"g","kind":"google","label":"a@b"}"#).unwrap();
        assert!(a.sync && a.backup && a.blobs && a.backup_on_update);
        assert_eq!(a.every_h, 24);
    }
}
