//! What the engine remembers, in `<root>/sync/*.json` (and the key in `<root>/device.key`):
//! paired devices, invites we gave out, invites we joined, pending pair secrets.

use std::fs;
use std::path::{Path, PathBuf};

use iroh::{EndpointAddr, SecretKey};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::Result;
use crate::proto::Role;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeviceRecord {
    pub id: String,
    pub name: String,
    pub addr: EndpointAddr,
    pub paired: u64,
    #[serde(default)]
    pub last_seen: u64,
    /// The person's name that device uses for guests (a suggestion when this one asks for one).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub person: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InviteRecord {
    pub id: String,
    pub notebook: String,
    pub title: String,
    pub role: Role,
    pub expires: u64,
    pub created: u64,
    pub revoked: bool,
    pub link: String,
    /// New guests wait until the owner lets them in.
    #[serde(default)]
    pub approve: bool,
    /// Only one device may ever come in with it.
    #[serde(default)]
    pub single: bool,
    /// Asked once from new guests (devices already in don't need it again).
    #[serde(default)]
    pub pin: Option<String>,
    /// Devices that came in (they come back without approval, PIN or single-use checks).
    #[serde(default)]
    pub members: Vec<String>,
    /// Devices the owner removed: they can't come back with this invite.
    #[serde(default)]
    pub banned: Vec<Banned>,
    /// "Für eine Person" (added in 0.49): the first device that comes in binds it; after that
    /// only that device and its own paired devices ([`InviteRecord::household`]) may.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub person: bool,
    /// The bound person's own devices, as its first device told (see `Live::Household`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub household: Vec<String>,
    /// When `expires` was set last (unix seconds; 0: when the invite was made). Added in 0.53 so
    /// the apps can show which validity ("1 Tag", "7 Tage", "30 Tage") was picked.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub expiry_set: u64,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

impl InviteRecord {
    /// The validity picked last, in days: 0 = never expires, 1, 7 or 30 (the apps' choices);
    /// None for any other date.
    pub fn days(&self) -> Option<u32> {
        validity_days(self.expires, if self.expiry_set > 0 { self.expiry_set } else { self.created })
    }
}

/// Which of the apps' validities (0 = never, 1, 7 or 30 days) `expires` is when it was set at
/// `since` (unix seconds): a few minutes either way still count (the app and the engine take
/// the time one after the other). None: another date.
pub fn validity_days(expires: u64, since: u64) -> Option<u32> {
    if expires == 0 {
        return Some(0);
    }
    let span = expires as i64 - since as i64;
    [1u32, 7, 30].into_iter().find(|d| (span - i64::from(*d) * 86_400).abs() <= 600)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Banned {
    pub device: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JoinedRecord {
    pub link: String,
    pub invite: String,
    pub notebook: String,
    pub title: String,
    pub role: Role,
    pub owner: String,
    pub owner_name: String,
    pub revoked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PendingPair {
    pub secret: [u8; 32],
    pub expires: u64,
}

#[derive(Debug, Default)]
pub struct State {
    pub devices: Vec<DeviceRecord>,
    pub invites: Vec<InviteRecord>,
    pub joined: Vec<JoinedRecord>,
    pub pending: Vec<PendingPair>,
    dir: PathBuf,
}

fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn store<T: Serialize>(path: &Path, v: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(v).expect("serializable");
    n0te_core::store::write_atomic(path, &bytes)?;
    Ok(())
}

impl State {
    pub fn load(root: &Path) -> Result<Self> {
        let dir = root.join("sync");
        fs::create_dir_all(&dir)?;
        Ok(State {
            devices: load(&dir.join("devices.json")),
            invites: load(&dir.join("invites.json")),
            joined: load(&dir.join("joined.json")),
            pending: load(&dir.join("pending-pairs.json")),
            dir,
        })
    }

    /// Pending pair secrets may be added by another process (the CLI): re-read them.
    pub fn reload_pending(&mut self) {
        self.pending = load(&self.dir.join("pending-pairs.json"));
    }

    pub fn save_devices(&self) -> Result<()> {
        store(&self.dir.join("devices.json"), &self.devices)
    }
    pub fn save_invites(&self) -> Result<()> {
        store(&self.dir.join("invites.json"), &self.invites)
    }
    /// The person's name (shown to guests, owners and in invite links), as the app last set it.
    pub fn person(&self) -> String {
        fs::read(self.dir.join("person.json")).ok().and_then(|b| serde_json::from_slice::<String>(&b).ok()).unwrap_or_default()
    }
    pub fn save_person(&self, name: &str) -> Result<()> {
        store(&self.dir.join("person.json"), &name.to_string())
    }
    pub fn save_joined(&self) -> Result<()> {
        store(&self.dir.join("joined.json"), &self.joined)
    }
    pub fn save_pending(&self) -> Result<()> {
        store(&self.dir.join("pending-pairs.json"), &self.pending)
    }
}

/// This library's iroh identity (`<root>/device.key`, 32 bytes, owner-only), created once.
pub fn load_or_create_key(root: &Path) -> Result<SecretKey> {
    let path = root.join("device.key");
    if let Ok(b) = fs::read(&path)
        && let Ok(bytes) = <[u8; 32]>::try_from(b.as_slice())
    {
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let key = SecretKey::generate();
    n0te_core::store::write_atomic(&path, &key.to_bytes())?;
    let _ = n0te_platform::fs::make_private(&path);
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_validity_picked_shows_again_also_after_a_change() {
        let day = 86_400;
        assert_eq!(validity_days(0, 1000), Some(0), "never");
        // Made with 7 days (the app took the time a moment before the engine).
        assert_eq!(validity_days(1_000 + 7 * day, 1_002), Some(7));
        assert_eq!(validity_days(1_000 + day, 1_000), Some(1));
        assert_eq!(validity_days(1_000 + 30 * day, 1_000), Some(30));
        // Any other date (the CLI's own, an hour): none of the choices.
        assert_eq!(validity_days(1_000 + 3600, 1_000), None);
        assert_eq!(validity_days(1_000 + 2 * day, 1_000), None);
        // A record: counted from when its date was set last, else from when it was made; an
        // old record (no `expiry_set`) still reads.
        let json = r#"{"id":"a","notebook":"n","title":"T","role":"Read","expires":605000,"created":200,"revoked":false,"link":"l"}"#;
        let mut r: InviteRecord = serde_json::from_str(json).unwrap();
        assert_eq!((r.expiry_set, r.days()), (0, Some(7)));
        r.expires = 5_000_000 + 30 * day;
        r.expiry_set = 5_000_000;
        assert_eq!(r.days(), Some(30));
        let back: InviteRecord = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back.days(), Some(30), "kept");
        r.expiry_set = 0;
        assert!(!serde_json::to_string(&r).unwrap().contains("expiry_set"), "not written while unused");
    }
}
