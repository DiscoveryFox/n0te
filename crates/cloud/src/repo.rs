//! One vault in one cloud account: what n0te keeps there and how it gets there and back.
//!
//! ```text
//! vault.json                 plain: format, vault id, key id, the key wrapped by the recovery
//!                            code (or in the clear, if the user chose no protection)
//! objects/<id>               sealed: a document (Loro snapshot), a blob (PDF, picture) or a
//!                            device head kept by a backup; id = keyed hash of the contents
//! devices/<device>.head      sealed: a device's head, its library as object ids + versions
//! backups/<unix>-<device>.bak  sealed: a backup, the heads of all devices at that moment
//! state/<device>.*           sealed: everything else of a device ([`whole`])
//! ```
//!
//! Every device writes only its own head and backups; objects never change once written. So no
//! two devices ever write the same file differently, whatever the provider (a plain folder that
//! another program syncs works as well as Google Drive), and a half-done upload never leaves a
//! head pointing at something missing (objects go up first, the head last).
//!
//! - **Sync**: [`Repo::push`] uploads what changed and the head; [`Repo::pull`] merges the other
//!   devices' heads into the library (Loro merges are idempotent: merging twice, or something
//!   the other device also got by direct sync, changes nothing).
//! - **Backups**: [`Repo::backup`] freezes all heads (no extra upload: their objects are there);
//!   [`Repo::thin`] keeps fewer as they age; manual backups stay until deleted by hand.
//! - **Restore**: a notebook or everything, as a copy, merged, or in place (Loro's revert:
//!   new operations bring the documents back, and every device follows).
//! - **Garbage**: [`Repo::gc`] deletes objects no head and no backup needs any more (only old
//!   ones, so an upload in flight on another device is never taken away).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use n0te_core::store::Library;
use serde::{Deserialize, Serialize};

use crate::backend::{Backend, Entry};
use crate::crypto::{self, Key};
use crate::{Error, Result};

/// Everything else of a device: its key, pairings, friends, trash, videos.
pub mod whole;

pub const FORMAT: u32 = 1;
/// Objects no head or backup refers to are deleted only when older than this (seconds).
pub const GC_GRACE: u64 = 3 * 86_400;

fn b64(b: &[u8]) -> String {
    data_encoding::BASE64URL_NOPAD.encode(b)
}

fn unb64(s: &str) -> Vec<u8> {
    data_encoding::BASE64URL_NOPAD.decode(s.as_bytes()).unwrap_or_default()
}

/// A device id as a file name ([0-9a-zA-Z_-], at most 64).
pub fn safe_device(id: &str) -> String {
    let s: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(64).collect();
    if s.is_empty() { "device".into() } else { s }
}

// --- vault ---------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VaultFile {
    pub format: u32,
    pub id: String,
    pub created: u64,
    pub key_id: String,
    /// The key sealed with the recovery code's key (protected vault).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapped: Option<String>,
    /// The key in the clear (the user chose no protection).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The vault this one replaced when protection was switched on (everything sealed again
    /// with a new key, see [`Rekey`]): devices that knew that one ask for the new code (or take
    /// the new key from a paired device) instead of calling it replaced. Older versions ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rekeyed_from: Option<String>,
}

impl VaultFile {
    pub fn protected(&self) -> bool {
        self.key.is_none()
    }

    /// The key, if the vault keeps it in the clear.
    pub fn plain_key(&self) -> Option<Key> {
        self.key.as_deref().and_then(|k| Key::from_b64(k).ok()).filter(|k| k.id() == self.key_id)
    }

    /// The key from the recovery code.
    pub fn unlock(&self, code: &str) -> Result<Key> {
        let wrapped = self.wrapped.as_deref().ok_or_else(|| Error::Invalid("Dieser Speicher hat keinen Wiederherstellungscode".into()))?;
        let k = crypto::recovery_key(code)?.open(&unb64(wrapped)).map_err(|_| Error::Invalid("Wiederherstellungscode passt nicht".into()))?;
        let key = Key::from_bytes(&k)?;
        if key.id() != self.key_id {
            return Err(Error::Invalid("Wiederherstellungscode passt nicht".into()));
        }
        Ok(key)
    }

    /// Whether `key` is this vault's key.
    pub fn matches(&self, key: &Key) -> bool {
        key.id() == self.key_id
    }
}

/// The vault of an account, if it has one.
pub fn probe(backend: &dyn Backend) -> Result<Option<VaultFile>> {
    match backend.get("vault.json")? {
        None => Ok(None),
        Some(b) => {
            let v: VaultFile = serde_json::from_slice(&b).map_err(|e| Error::Damaged(format!("vault.json: {e}")))?;
            if v.format > FORMAT {
                return Err(Error::Invalid("Dieser Speicher stammt von einer neueren n0te-Version – bitte n0te aktualisieren".into()));
            }
            Ok(Some(v))
        }
    }
}

/// Makes a new vault: a fresh key, protected by a new recovery code (returned) or kept in the
/// clear. None if the account has one already (another device may have made it a moment ago:
/// only one of them wins, see [`Backend::put_new`]; the others then open that one).
pub fn create_vault(backend: &dyn Backend, protected: bool, now: u64) -> Result<Option<(VaultFile, Key, Option<String>)>> {
    if probe(backend)?.is_some() {
        return Ok(None);
    }
    let key = Key::generate();
    let (file, code) = vault_file(&key, crypto::random_token(9), protected, now)?;
    if !backend.put_new("vault.json", &serde_json::to_vec_pretty(&file).expect("serializable"))? {
        return Ok(None);
    }
    Ok(Some((file, key, code)))
}

fn vault_file(key: &Key, id: String, protected: bool, now: u64) -> Result<(VaultFile, Option<String>)> {
    let (wrapped, plain, code) = if protected {
        let code = crypto::new_recovery_code();
        (Some(b64(&crypto::recovery_key(&code)?.seal(key.bytes()))), None, Some(code))
    } else {
        (None, Some(key.to_b64()), None)
    };
    Ok((VaultFile { format: FORMAT, id, created: now, key_id: key.id(), wrapped, key: plain, rekeyed_from: None }, code))
}

/// Switches a vault between protected (a new recovery code, returned) and unprotected. The key
/// stays, so other devices go on as before. The apps switch protection off with it; on takes a
/// new key ([`Rekey`]): a key that was in the clear may have been read.
pub fn set_protection(backend: &dyn Backend, key: &Key, protected: bool) -> Result<Option<String>> {
    let old = probe(backend)?.ok_or_else(|| Error::Invalid("kein Speicher".into()))?;
    if !old.matches(key) {
        return Err(Error::Invalid("falscher Schlüssel".into()));
    }
    let (mut file, code) = vault_file(key, old.id.clone(), protected, old.created)?;
    file.rekeyed_from = old.rekeyed_from.clone();
    backend.put("vault.json", &serde_json::to_vec_pretty(&file).expect("serializable"))?;
    Ok(code)
}

// --- protection on: a new key --------------------------------------------------------------

/// The cloud folder where a re-key keeps the new heads and backups until vault.json names the
/// new key (`<vault>~h~<head file>`, `<vault>~b~<backup file>`, sealed with the new key).
pub const REKEY_DIR: &str = "rekey";

/// Switching protection on: everything in the vault sealed again with a new key, resumable and
/// safe to interrupt anywhere. (The old key was in the clear in vault.json: anyone with access to
/// the account could have read it, so protection needs a new one.)
///
/// 1. [`Rekey::copy`]: every object the heads and backups need is copied, sealed with the new
///    key under its new name; the new heads and backups go into [`REKEY_DIR`] in the cloud, next
///    to the old ones. Nothing old is touched; the vault works on as before meanwhile.
/// 2. [`Rekey::switch`]: vault.json names the new key (a new vault id, the key wrapped by the
///    recovery code, `rekeyed_from` naming the old vault). The point of no return.
/// 3. [`Rekey::finish`]: copies what other devices wrote with the old key in between, moves the
///    new heads and backups into place ([`finish_staged`], which any device holding the new key
///    can do as well: the device that started may be gone), then deletes the old objects.
///
/// Interrupted, it starts again with the same new key (the manager keeps it until the end); its
/// progress (`progress`, on this device) belongs to that key and that vault and is dropped
/// otherwise. Old objects go only once vault.json names the new key and every new head and
/// backup is in place; what is left behind (the starter gone) is old garbage the clean-up takes.
pub struct Rekey {
    backend: Arc<dyn Backend>,
    old: Key,
    new: Key,
    /// The new vault's id.
    vault: String,
    path: PathBuf,
    p: Progress,
    /// Objects copied since the progress was last saved.
    unsaved: usize,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Progress {
    /// Which re-key this is: the new key's id, the old key's id, the new vault's id.
    #[serde(default)]
    key_id: String,
    #[serde(default)]
    old_key_id: String,
    #[serde(default)]
    vault: String,
    /// Old object id → new object id.
    #[serde(default)]
    objects: HashMap<String, String>,
    /// Old objects found missing or unreadable (a head named something gone already).
    #[serde(default)]
    missing: HashSet<String>,
    /// Head file → tag of the old one copied (its copy is staged in the cloud).
    #[serde(default)]
    heads: BTreeMap<String, String>,
    /// Backup file → tag of the old one copied.
    #[serde(default)]
    backups: BTreeMap<String, String>,
}

/// Stops a re-key that is no longer wanted (the account disconnected, cancelled, wiped).
fn wanted(go: &dyn Fn() -> bool) -> Result<()> {
    if go() { Ok(()) } else { Err(Error::Cancelled) }
}

/// The staged copy's name for a head (`h`) or backup (`b`) file of `vault`.
fn staged(vault: &str, kind: char, name: &str) -> String {
    format!("{vault}~{kind}~{name}")
}

/// Moves the new heads and backups a re-key staged for `vault` into place (sealed with `key`,
/// the vault's key now): a head or backup already sealed with it stays (a device writes with
/// the new key already), a backup deleted meanwhile isn't brought back. Any device holding the
/// new key may do it, and again: it is idempotent. Returns how many went into place.
pub fn finish_staged(backend: &dyn Backend, key: &Key, vault: &str) -> Result<usize> {
    let prefix = format!("{vault}~");
    let entries: Vec<Entry> = backend.list(REKEY_DIR)?.into_iter().filter(|e| e.name.starts_with(&prefix)).collect();
    if entries.is_empty() {
        return Ok(0);
    }
    let backups: HashSet<String> = backend.list("backups")?.into_iter().map(|e| e.name).collect();
    let fresh = |path: &str| -> Result<bool> { Ok(backend.get(path)?.is_some_and(|b| key.open(&b).is_ok())) };
    let mut moved = 0;
    for e in entries {
        let rest = &e.name[prefix.len()..];
        let target = match rest.split_once('~') {
            Some(("h", name)) => Some(format!("devices/{name}")),
            Some(("b", name)) if backups.contains(name) => Some(format!("backups/{name}")),
            _ => None,
        };
        let from = format!("{REKEY_DIR}/{}", e.name);
        if let Some(target) = target
            && !fresh(&target)?
            && let Some(data) = backend.get(&from)?
        {
            // Only a copy that is really sealed with the vault's key now.
            if key.open(&data).is_ok() {
                backend.put(&target, &data)?;
                moved += 1;
            }
        }
        backend.delete(&from)?;
    }
    n0te_platform::diag::log("cloud", format!("Neu verschlüsselt: {moved} Köpfe und Backups an ihren Platz"));
    Ok(moved)
}

impl Rekey {
    /// From `old` to `new` (vault `vault`) in `backend`, remembering how far it got in
    /// `progress` (a file). Progress of another re-key (another key or vault) is dropped.
    pub fn open(backend: Arc<dyn Backend>, old: Key, new: Key, vault: &str, progress: &Path) -> Rekey {
        let p: Progress = std::fs::read(progress).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let p = if p.key_id == new.id() && p.old_key_id == old.id() && p.vault == vault {
            p
        } else {
            if !p.key_id.is_empty() {
                n0te_platform::diag::log("cloud", "Neu verschlüsseln: alter Fortschritt gehört zu einem anderen Schlüssel, verworfen");
            }
            Progress { key_id: new.id(), old_key_id: old.id(), vault: vault.to_string(), ..Default::default() }
        };
        Rekey { backend, old, new, vault: vault.to_string(), path: progress.to_path_buf(), p, unsaved: 0 }
    }

    fn save(&mut self, go: &dyn Fn() -> bool) {
        // A re-key nobody wants any more leaves nothing behind (the account was disconnected).
        if !go() {
            return;
        }
        if let Some(d) = self.path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = n0te_core::store::write_atomic(&self.path, &serde_json::to_vec(&self.p).expect("serializable"));
        self.unsaved = 0;
    }

    /// Opens a small file sealed with the old key (a head, a backup) as `T`; None if it isn't
    /// one (damaged, or already sealed with the new key).
    fn open_old<T: serde::de::DeserializeOwned>(&self, sealed: &[u8]) -> Option<T> {
        self.old.open(sealed).ok().and_then(|p| serde_json::from_slice(&p).ok())
    }

    /// The new name of old object `o`, copying it first if needed (`plain`: the new contents
    /// instead of the old ones: a head kept by a backup, whose references change). None if it
    /// is gone or unreadable.
    fn object(&mut self, o: &str, plain: Option<&dyn Fn(&mut Rekey, Vec<u8>, &dyn Fn() -> bool) -> Result<Vec<u8>>>, go: &dyn Fn() -> bool) -> Result<Option<String>> {
        if let Some(n) = self.p.objects.get(o) {
            return Ok(Some(n.clone()));
        }
        if self.p.missing.contains(o) {
            return Ok(None);
        }
        wanted(go)?;
        // A provider's error ends the run (it starts again later); a damaged object stays as
        // damaged as it was.
        let Some(sealed) = self.backend.get(&format!("objects/{o}"))? else {
            self.p.missing.insert(o.to_string());
            return Ok(None);
        };
        let old_plain = match self.old.open(&sealed) {
            Ok(p) if self.old.object_id(&p) == o => p,
            _ => {
                n0te_platform::diag::error("cloud", format!("Neu verschlüsseln: Objekt {o} unlesbar, ausgelassen"));
                self.p.missing.insert(o.to_string());
                return Ok(None);
            }
        };
        let new_plain = match plain {
            Some(f) => f(self, old_plain, go)?,
            None => old_plain,
        };
        let n = self.new.object_id(&new_plain);
        self.backend.put(&format!("objects/{n}"), &self.new.seal(&new_plain))?;
        self.p.objects.insert(o.to_string(), n.clone());
        self.unsaved += 1;
        if self.unsaved >= 25 {
            self.save(go);
        }
        Ok(Some(n))
    }

    /// A head with every reference renamed (copying what it needs). Missing objects keep their
    /// old names (the head was missing them before as well).
    fn new_head(&mut self, h: &Head, go: &dyn Fn() -> bool) -> Result<Head> {
        let mut h = h.clone();
        for nb in h.notebooks.values_mut() {
            if let Some(n) = self.object(&nb.index.o, None, go)? {
                nb.index.o = n;
            }
            for d in nb.sheets.values_mut() {
                if let Some(n) = self.object(&d.o, None, go)? {
                    d.o = n;
                }
            }
        }
        for o in h.blobs.values_mut() {
            if let Some(n) = self.object(o, None, go)? {
                *o = n;
            }
        }
        Ok(h)
    }

    /// Copies everything the heads and backups need that isn't copied yet (also what changed
    /// since an earlier run) and stages the new heads and backups in the cloud.
    /// `progress(done, total)` after each object; `go` false stops it (nothing more written).
    pub fn copy(&mut self, progress: &mut dyn FnMut(usize, usize), go: &dyn Fn() -> bool) -> Result<()> {
        let mut heads: Vec<(String, String, Head)> = Vec::new();
        for e in self.backend.list("devices")? {
            if !e.name.ends_with(".head") || self.p.heads.get(&e.name) == Some(&e.tag) {
                continue;
            }
            let Some(b) = self.backend.get(&format!("devices/{}", e.name))? else { continue };
            match self.open_old::<Head>(&b) {
                Some(h) => heads.push((e.name, e.tag, h)),
                None => n0te_platform::diag::log("cloud", format!("Neu verschlüsseln: Kopf {} nicht mit dem alten Schlüssel lesbar, ausgelassen", e.name)),
            }
        }
        let mut backups: Vec<(String, String, BackupManifest)> = Vec::new();
        for e in self.backend.list("backups")? {
            if !e.name.ends_with(".bak") || self.p.backups.get(&e.name) == Some(&e.tag) {
                continue;
            }
            let Some(b) = self.backend.get(&format!("backups/{}", e.name))? else { continue };
            match self.open_old::<BackupManifest>(&b) {
                Some(m) => backups.push((e.name, e.tag, m)),
                None => n0te_platform::diag::log("cloud", format!("Neu verschlüsseln: Backup {} nicht mit dem alten Schlüssel lesbar, ausgelassen", e.name)),
            }
        }
        // How much there is to do: the objects the heads name, and the heads backups keep (what
        // those name is counted as it comes).
        let mut todo: HashSet<String> = HashSet::new();
        for (_, _, h) in &heads {
            todo.extend(h.refs().filter(|o| !self.p.objects.contains_key(*o)).cloned());
        }
        for (_, _, m) in &backups {
            todo.extend(m.heads.iter().map(|r| r.o.clone()).filter(|o| !self.p.objects.contains_key(o)));
        }
        let total = todo.len();
        let start = self.p.objects.len();
        let mut tell = |me: &Rekey| progress((me.p.objects.len() - start).min(total), total);
        for (name, tag, h) in heads {
            let new = self.new_head(&h, go)?;
            tell(self);
            wanted(go)?;
            self.backend.put(&format!("{REKEY_DIR}/{}", staged(&self.vault, 'h', &name)), &self.new.seal(&serde_json::to_vec(&new).expect("serializable")))?;
            self.p.heads.insert(name, tag);
        }
        for (name, tag, mut m) in backups {
            for r in m.heads.iter_mut() {
                let renamed = |me: &mut Rekey, plain: Vec<u8>, go: &dyn Fn() -> bool| -> Result<Vec<u8>> {
                    let h: Head = serde_json::from_slice(&plain).map_err(|e| Error::Damaged(format!("Kopf: {e}")))?;
                    Ok(serde_json::to_vec(&me.new_head(&h, go)?).expect("serializable"))
                };
                if let Some(n) = self.object(&r.o, Some(&renamed), go)? {
                    r.o = n;
                }
                tell(self);
            }
            wanted(go)?;
            self.backend.put(&format!("{REKEY_DIR}/{}", staged(&self.vault, 'b', &name)), &self.new.seal(&serde_json::to_vec(&m).expect("serializable")))?;
            self.p.backups.insert(name, tag);
        }
        self.save(go);
        Ok(())
    }

    /// Points vault.json to the new key: the new vault whose key the recovery `code` opens. Only
    /// if vault.json is still `expect` (else nothing changes: another device changed the vault
    /// meanwhile). Every copy is checked to be there first (copied again if not).
    pub fn switch(&mut self, expect: &VaultFile, code: &str, now: u64, progress: &mut dyn FnMut(usize, usize), go: &dyn Fn() -> bool) -> Result<VaultFile> {
        for round in 0..3 {
            let there: HashSet<String> = self.backend.list("objects")?.into_iter().map(|e| e.name).collect();
            let staged_now: HashSet<String> = self.backend.list(REKEY_DIR)?.into_iter().map(|e| e.name).collect();
            let lost: Vec<String> = self.p.objects.iter().filter(|(_, n)| !there.contains(*n)).map(|(o, _)| o.clone()).collect();
            let unstaged = self.p.heads.keys().any(|h| !staged_now.contains(&staged(&self.vault, 'h', h))) || self.p.backups.keys().any(|b| !staged_now.contains(&staged(&self.vault, 'b', b)));
            if lost.is_empty() && !unstaged {
                break;
            }
            if round == 2 {
                return Err(Error::Net("Neu verschlüsselte Dateien verschwinden in der Cloud; später noch einmal".into()));
            }
            for o in lost {
                self.p.objects.remove(&o);
            }
            // What named them is made (and staged) again.
            self.p.heads.clear();
            self.p.backups.clear();
            self.copy(progress, go)?;
        }
        wanted(go)?;
        let now_vf = probe(&*self.backend)?.ok_or_else(|| Error::Invalid("Der n0te-Speicher in dieser Cloud wurde gelöscht".into()))?;
        if now_vf.id != expect.id || now_vf.key_id != expect.key_id {
            return Err(Error::Invalid("Der n0te-Speicher wurde inzwischen auf einem anderen Gerät geändert; der Schutz ist nicht eingeschaltet".into()));
        }
        let vf = VaultFile {
            format: FORMAT,
            id: self.vault.clone(),
            created: now,
            key_id: self.new.id(),
            wrapped: Some(b64(&crypto::recovery_key(code)?.seal(self.new.bytes()))),
            key: None,
            rekeyed_from: Some(expect.id.clone()),
        };
        self.backend.put("vault.json", &serde_json::to_vec_pretty(&vf).expect("serializable"))?;
        Ok(vf)
    }

    /// After [`Rekey::switch`]: copies what was written with the old key in between, moves the
    /// new heads and backups into place, then deletes the old objects. Returns old object id →
    /// new one (for this device's memory of the vault, [`carry_over_file`]).
    pub fn finish(&mut self, progress: &mut dyn FnMut(usize, usize), go: &dyn Fn() -> bool) -> Result<HashMap<String, String>> {
        self.copy(progress, go)?;
        finish_staged(&*self.backend, &self.new, &self.vault)?;
        whole::reseal(&*self.backend, &self.old, &self.new, go)?;
        // Every new head and backup is in place: the old objects can go.
        let old: Vec<String> = self.p.objects.keys().cloned().collect();
        for o in old {
            self.backend.delete(&format!("objects/{o}"))?;
        }
        let map = std::mem::take(&mut self.p.objects);
        let _ = std::fs::remove_file(&self.path);
        n0te_platform::diag::log("cloud", format!("Neu verschlüsselt: {} Objekte, {} Köpfe, {} Backups", map.len(), self.p.heads.len(), self.p.backups.len()));
        Ok(map)
    }

    /// The old→new object names copied so far (to carry this device's memory over when the
    /// re-key ends elsewhere).
    pub fn copied(&self) -> &HashMap<String, String> {
        &self.p.objects
    }
}

/// Drops what a re-key staged for vault `vault` (a re-key given up before its switch).
pub fn drop_staged(backend: &dyn Backend, vault: &str) -> Result<()> {
    let prefix = format!("{vault}~");
    for e in backend.list(REKEY_DIR)?.into_iter().filter(|e| e.name.starts_with(&prefix)) {
        backend.delete(&format!("{REKEY_DIR}/{}", e.name))?;
    }
    Ok(())
}

// --- manifests -----------------------------------------------------------------------------

/// A document in the cloud: its object, version (base64 of the Loro version vector), size.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DocRef {
    pub o: String,
    pub v: String,
    pub n: u64,
    /// When it was changed there (ms since 1970; 0: written by an older n0te).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub m: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct NbHead {
    pub title: String,
    pub index: DocRef,
    #[serde(default)]
    pub sheets: BTreeMap<String, DocRef>,
    /// The library blobs (PDFs, pictures) the notebook uses.
    #[serde(default)]
    pub blobs: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Head {
    pub format: u32,
    pub device: String,
    pub name: String,
    pub app: String,
    pub at: u64,
    pub notebooks: BTreeMap<String, NbHead>,
    /// Library blob id → object id (only blobs this device uploaded).
    #[serde(default)]
    pub blobs: BTreeMap<String, String>,
    /// The device's app configuration (settings, pens, designs …). In the head itself, not an
    /// object of its own: an older n0te's clean-up would delete an object it doesn't know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<AppConfig>,
}

/// An app's configuration as the app wrote it: n0te-cloud keeps it, only the app reads it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AppConfig {
    /// Which app it belongs to ("android"): only that one can take it over.
    pub kind: String,
    /// When it last changed (unix seconds).
    pub at: u64,
    pub data: String,
}

/// The most an app's configuration may take (own designs are the big part).
pub const MAX_CONFIG: usize = 8 << 20;

/// Where the app leaves its configuration for the next upload.
fn config_path(lib_root: &Path) -> PathBuf {
    lib_root.join("cloud").join("config.json")
}

pub fn read_config(lib_root: &Path) -> Option<AppConfig> {
    std::fs::read(config_path(lib_root)).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

/// Keeps the app's configuration for the next upload; false if it is what was there already.
pub fn write_config(lib_root: &Path, kind: &str, data: &str, now: u64) -> Result<bool> {
    if data.len() > MAX_CONFIG {
        return Err(Error::Invalid(format!("Einstellungen zu groß für die Cloud: {} KB", data.len() >> 10)));
    }
    if read_config(lib_root).is_some_and(|c| c.kind == kind && c.data == data) {
        return Ok(false);
    }
    let path = config_path(lib_root);
    std::fs::create_dir_all(path.parent().expect("parent"))?;
    let c = AppConfig { kind: kind.to_string(), at: now, data: data.to_string() };
    n0te_core::store::write_atomic(&path, &serde_json::to_vec(&c).expect("serializable"))?;
    let _ = n0te_platform::fs::make_private(&path);
    Ok(true)
}

/// A device's configuration as listed (without its contents).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConfigInfo {
    pub device: String,
    pub name: String,
    pub kind: String,
    pub at: u64,
}

fn config_info(h: &Head) -> Option<ConfigInfo> {
    h.config.as_ref().map(|c| ConfigInfo { device: h.device.clone(), name: h.name.clone(), kind: c.kind.clone(), at: c.at })
}

/// What a device new to the vault could load.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Overview {
    /// Notebook id → title, over all devices.
    pub notebooks: BTreeMap<String, String>,
    /// The devices' configurations, newest first.
    pub configs: Vec<ConfigInfo>,
    /// Everything else of a device ([`whole`]).
    pub wholes: Vec<whole::WholeInfo>,
    /// Devices whose state can't be read.
    pub errors: Vec<String>,
}

impl Head {
    /// Every object the head needs.
    fn refs(&self) -> impl Iterator<Item = &String> {
        self.notebooks.values().flat_map(|n| std::iter::once(&n.index.o).chain(n.sheets.values().map(|d| &d.o))).chain(self.blobs.values())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HeadRef {
    pub device: String,
    pub name: String,
    pub o: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BackupManifest {
    pub format: u32,
    pub at: u64,
    pub device: String,
    pub name: String,
    pub app: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub manual: bool,
    pub heads: Vec<HeadRef>,
    /// Notebook id → title, of every notebook in it (for choosing what to restore).
    #[serde(default)]
    pub notebooks: BTreeMap<String, String>,
    /// Bytes of everything it refers to (documents and blobs, each once).
    #[serde(default)]
    pub bytes: u64,
    /// Thinning leaves it alone until then (unix seconds): the backup taken before an update.
    #[serde(default)]
    pub keep_until: u64,
    /// The configurations in its heads.
    #[serde(default)]
    pub configs: Vec<ConfigInfo>,
}

/// A backup as listed.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BackupInfo {
    pub file: String,
    pub at: u64,
    pub device: String,
    pub name: String,
    pub app: String,
    pub label: String,
    pub manual: bool,
    pub notebooks: BTreeMap<String, String>,
    pub bytes: u64,
    pub mine: bool,
    pub keep_until: u64,
    pub configs: Vec<ConfigInfo>,
}

// --- local memory --------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FileMemo {
    stamp: String,
    o: String,
    v: String,
    n: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LocalState {
    #[serde(default)]
    uploaded: HashSet<String>,
    #[serde(default)]
    files: HashMap<String, FileMemo>,
    /// Notebook id → (stamp of all its files, title, blobs).
    #[serde(default)]
    notebooks: HashMap<String, (String, String, Vec<String>)>,
    /// Head file name → tag already merged.
    #[serde(default)]
    seen: HashMap<String, String>,
    /// Hash of the head last written (without its time).
    #[serde(default)]
    last_head: String,
    /// Opened backup manifests (they never change).
    #[serde(default)]
    backups: BTreeMap<String, BackupManifest>,
    /// Head object id → the objects it needs (heads kept by backups never change).
    #[serde(default)]
    head_refs: HashMap<String, Vec<String>>,
    /// Objects found unneeded by a garbage pass, and when (provider time): deleted only if a
    /// later pass, at least an hour on, still finds them unneeded.
    #[serde(default)]
    gc_candidates: HashMap<String, u64>,
    /// The objects the head last written names.
    #[serde(default)]
    last_refs: HashSet<String>,
}

/// What a push did.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct PushReport {
    pub uploaded: usize,
    pub bytes: u64,
    pub head: bool,
}

/// A notebook a pull changed (reload `sheets`, and the outline if `index`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Changed {
    pub notebook: String,
    pub index: bool,
    pub sheets: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct PullReport {
    pub changed: Vec<Changed>,
    pub fetched: usize,
    pub bytes: u64,
    pub blobs: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreMode {
    /// New notebooks "Titel (Backup …)"; the live ones stay as they are.
    Copy,
    /// Merged into the library (a lost or new device: everything comes back; edits made since
    /// stay too).
    Merge,
    /// The notebooks set back to the backup's state (new operations: all devices follow).
    Revert,
}

impl RestoreMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "copy" => Some(Self::Copy),
            "merge" => Some(Self::Merge),
            "revert" => Some(Self::Revert),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct RestoreReport {
    /// (notebook in the backup, notebook it went to)
    pub notebooks: Vec<(String, String)>,
    pub changed: Vec<Changed>,
    /// What couldn't be read (the rest came back all the same).
    pub errors: Vec<String>,
}

/// This device's memory of vault `old`, carried over to `new`, which replaced it with a new key
/// (`map`: old object id → new one, from [`Rekey::finish`]): nothing is uploaded again.
pub fn carry_over_file(state_dir: &Path, old: &str, new: &str, map: &HashMap<String, String>) {
    let Some(st) = std::fs::read(state_dir.join(format!("{}.json", safe_device(old)))).ok().and_then(|b| serde_json::from_slice::<LocalState>(&b).ok()) else { return };
    let m = |o: &String| map.get(o).cloned();
    let carried = LocalState {
        uploaded: st.uploaded.iter().filter_map(m).collect(),
        files: st.files.iter().filter_map(|(k, f)| m(&f.o).map(|o| (k.clone(), FileMemo { o, ..f.clone() }))).collect(),
        last_refs: st.last_refs.iter().filter_map(m).collect(),
        ..Default::default()
    };
    let _ = std::fs::create_dir_all(state_dir);
    let _ = n0te_core::store::write_atomic(&state_dir.join(format!("{}.json", safe_device(new))), &serde_json::to_vec(&carried).expect("serializable"));
}

// --- the repo ------------------------------------------------------------------------------

pub struct Repo {
    backend: Arc<dyn Backend>,
    key: Key,
    pub vault: String,
    device: String,
    name: String,
    app: String,
    state_path: PathBuf,
    state: Mutex<LocalState>,
    /// Ask the provider before uploading an object this device has no memory of (it may be
    /// there already): a device new to an existing vault, until its first upload is through.
    check_existing: std::sync::atomic::AtomicBool,
    /// What the device's older states may take ([`whole::OLD_MAX`]; tests set less).
    pub older_max: u64,
}

/// Whether the library has a blob (a file of some size: hashing every PDF on each pull would be
/// slow; a damaged one is repaired by direct sync, which checks).
fn has_blob(lib: &Library, b: &str) -> bool {
    lib.blob_path(b).ok().and_then(|p| std::fs::metadata(p).ok()).is_some_and(|m| m.is_file() && m.len() > 0)
}

fn stamp(path: &Path) -> Option<String> {
    let m = std::fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some(format!("{}-{t}", m.len()))
}

/// The time in a [`stamp`], ms since 1970.
fn stamp_ms(s: &str) -> u64 {
    s.rsplit_once('-').and_then(|(_, t)| t.parse::<u128>().ok()).map_or(0, |ns| (ns / 1_000_000) as u64)
}

/// The cloud can't be reached or doesn't let us in, as against something in it being damaged:
/// what it holds isn't known then, and must not be taken for less.
fn out_of_reach(e: &Error) -> bool {
    matches!(e, Error::Net(_) | Error::Auth(_) | Error::Protocol(_))
}

impl Repo {
    /// Opens the vault `vault` with `key`; `state_dir` keeps this device's memory of it (what is
    /// uploaded, what was merged).
    pub fn new(backend: Arc<dyn Backend>, key: Key, vault: &str, device: &str, name: &str, state_dir: &Path) -> Repo {
        let state_path = state_dir.join(format!("{}.json", safe_device(vault)));
        let state = std::fs::read(&state_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Repo {
            backend,
            key,
            vault: vault.to_string(),
            device: safe_device(device),
            name: name.to_string(),
            app: env!("CARGO_PKG_VERSION").to_string(),
            state_path,
            state: Mutex::new(state),
            check_existing: std::sync::atomic::AtomicBool::new(false),
            older_max: whole::OLD_MAX,
        }
    }

    pub fn backend(&self) -> &Arc<dyn Backend> {
        &self.backend
    }

    /// Whether this device has no memory of the vault yet (it never uploaded or merged here).
    pub fn fresh(&self) -> bool {
        !self.state_path.exists()
    }

    /// Asks the provider before uploading objects until the next upload is through (a device
    /// new to a vault that has most of its objects already: after a re-key, another device's
    /// PDFs).
    pub fn check_existing(&self) {
        self.check_existing.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Forgets this device's memory of the vault (it was replaced).
    pub fn forget_memory(&self) {
        let _ = std::fs::remove_file(&self.state_path);
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    fn save_state(&self) {
        let st = self.state.lock().unwrap();
        if let Some(d) = self.state_path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = n0te_core::store::write_atomic(&self.state_path, &serde_json::to_vec(&*st).expect("serializable"));
    }

    /// Forgets what this device thought it had uploaded and merged (the cloud folder was
    /// emptied or replaced): the next push checks and uploads everything again.
    pub fn reset_memory(&self) {
        *self.state.lock().unwrap() = LocalState::default();
        self.save_state();
    }

    fn put_object(&self, o: &str, plain: &[u8], report: &mut PushReport) -> Result<()> {
        if self.state.lock().unwrap().uploaded.contains(o) {
            return Ok(());
        }
        if self.check_existing.load(std::sync::atomic::Ordering::Relaxed) && self.backend.exists(&format!("objects/{o}"))? {
            self.state.lock().unwrap().uploaded.insert(o.to_string());
            return Ok(());
        }
        let sealed = self.key.seal(plain);
        self.backend.put(&format!("objects/{o}"), &sealed)?;
        report.uploaded += 1;
        report.bytes += sealed.len() as u64;
        self.state.lock().unwrap().uploaded.insert(o.to_string());
        Ok(())
    }

    /// An object's contents, checked against its id.
    pub fn fetch(&self, o: &str) -> Result<Vec<u8>> {
        let sealed = self.backend.get(&format!("objects/{o}"))?.ok_or_else(|| Error::Damaged(format!("Objekt {o} fehlt in der Cloud")))?;
        let plain = self.key.open(&sealed)?;
        if self.key.object_id(&plain) != o {
            return Err(Error::Damaged(format!("Objekt {o} passt nicht zu seinem Namen")));
        }
        Ok(plain)
    }

    /// A document file of the library as a reference, uploading it if it changed. None if the
    /// file is gone or damaged (then it isn't announced).
    fn doc_ref(&self, memo_key: &str, path: &Path, report: &mut PushReport) -> Result<Option<DocRef>> {
        let Some(st) = stamp(path) else { return Ok(None) };
        let memo = self.state.lock().unwrap().files.get(memo_key).cloned();
        if let Some(m) = memo.filter(|m| m.stamp == st)
            && self.still_there(&m.o)?
        {
            return Ok(Some(DocRef { o: m.o, v: m.v, n: m.n, m: stamp_ms(&st) }));
        }
        let Ok(bytes) = std::fs::read(path) else { return Ok(None) };
        let Some(v) = n0te_core::store::snapshot_version(&bytes) else { return Ok(None) };
        let o = self.key.object_id(&bytes);
        self.put_object(&o, &bytes, report)?;
        let r = DocRef { o, v: b64(&v), n: bytes.len() as u64, m: stamp_ms(&st) };
        self.state.lock().unwrap().files.insert(memo_key.to_string(), FileMemo { stamp: st, o: r.o.clone(), v: r.v.clone(), n: r.n });
        Ok(Some(r))
    }

    /// Whether a document of notebook `nb` changed here since it was last uploaded (by its
    /// files' size and time, as a push judges it).
    pub fn pending(&self, lib: &Library, nb: &str) -> bool {
        let st = self.state.lock().unwrap();
        let fresh = |key: String, path: Option<PathBuf>| match (path.as_deref().and_then(stamp), st.files.get(&key)) {
            (None, _) => true,
            (Some(now), Some(m)) => m.stamp == now,
            (Some(_), None) => false,
        };
        if !fresh(format!("{nb}/index"), lib.index_file(nb).ok()) {
            return true;
        }
        !lib.sheet_ids_on_disk(nb).unwrap_or_default().into_iter().all(|sid| fresh(format!("{nb}/{sid}"), lib.sheet_file(nb, &sid).ok()))
    }

    /// Whether an object this device thinks is uploaded is still there. Asked of the provider only
    /// for objects the last head didn't name: another device's clean-up may have taken one that
    /// nothing needed for days (a PDF imported again, a notebook back from the trash).
    fn still_there(&self, o: &str) -> Result<bool> {
        let (known, named) = {
            let s = self.state.lock().unwrap();
            (s.uploaded.contains(o), s.last_refs.contains(o))
        };
        if !known {
            return Ok(false);
        }
        if named || self.backend.exists(&format!("objects/{o}"))? {
            return Ok(true);
        }
        self.state.lock().unwrap().uploaded.remove(o);
        Ok(false)
    }

    /// Uploads what changed in the library and writes this device's head (if it changed).
    /// `blobs`: PDFs and pictures too.
    pub fn push(&self, lib: &Library, blobs: bool, now: u64) -> Result<PushReport> {
        let mut report = PushReport::default();
        let mut head = Head { format: FORMAT, device: self.device.clone(), name: self.name.clone(), app: self.app.clone(), at: 0, config: read_config(lib.root()), ..Default::default() };
        let result = (|| -> Result<()> {
            for id in lib.notebook_ids()? {
                if lib.is_trashed(&id) {
                    continue;
                }
                let Some(index) = self.doc_ref(&format!("{id}/index"), &lib.index_file(&id)?, &mut report)? else { continue };
                let mut sheets = BTreeMap::new();
                let mut all_stamps = index.o.clone();
                for sid in lib.sheet_ids_on_disk(&id)? {
                    if let Some(d) = self.doc_ref(&format!("{id}/{sid}"), &lib.sheet_file(&id, &sid)?, &mut report)? {
                        all_stamps.push_str(&d.o);
                        sheets.insert(sid, d);
                    }
                }
                // "Videos abgleichen und sichern": the videos' local copies this device's setting
                // keeps synced (up to CLOUD_VIDEO_MAX each: the cloud encrypts a file whole).
                let videos = n0te_core::ytdlp::read_sync(lib.root());
                all_stamps.push_str(videos.key());
                let memo = self.state.lock().unwrap().notebooks.get(&id).cloned();
                let (title, nb_blobs) = match memo.filter(|m| m.0 == all_stamps) {
                    Some((_, t, b)) => (t, b),
                    None => {
                        let nb = lib.load_notebook(&id)?;
                        let mut b = nb.pdf_blobs();
                        b.extend(lib.image_blobs(&id));
                        for v in n0te_core::ytdlp::video_files_to_sync(&nb, videos) {
                            let size = lib.blob_path(&v).ok().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
                            if size <= n0te_core::ytdlp::CLOUD_VIDEO_MAX {
                                b.push(v);
                            } else {
                                n0te_platform::diag::log("cloud", format!("Videodatei {v} ({} MB) bleibt aus der Cloud: höchstens {} MB", size >> 20, n0te_core::ytdlp::CLOUD_VIDEO_MAX >> 20));
                            }
                        }
                        b.sort();
                        b.dedup();
                        let t = nb.title();
                        self.state.lock().unwrap().notebooks.insert(id.clone(), (all_stamps, t.clone(), b.clone()));
                        (t, b)
                    }
                };
                if blobs {
                    for b in &nb_blobs {
                        if head.blobs.contains_key(b) {
                            continue;
                        }
                        let Ok(path) = lib.blob_path(b) else { continue };
                        let memo_key = format!("blob/{b}");
                        let memo = self.state.lock().unwrap().files.get(&memo_key).cloned();
                        let st = stamp(&path);
                        let reuse = match memo.filter(|m| Some(&m.stamp) == st.as_ref()) {
                            Some(m) if self.still_there(&m.o)? => Some(m),
                            _ => None,
                        };
                        let o = match reuse {
                            Some(m) => m.o,
                            None => {
                                let Ok(data) = lib.blob(b) else { continue };
                                let o = self.key.object_id(&data);
                                self.put_object(&o, &data, &mut report)?;
                                self.state.lock().unwrap().files.insert(memo_key, FileMemo { stamp: st.unwrap_or_default(), o: o.clone(), v: String::new(), n: data.len() as u64 });
                                o
                            }
                        };
                        head.blobs.insert(b.clone(), o);
                    }
                }
                head.notebooks.insert(id, NbHead { title, index, sheets, blobs: nb_blobs });
            }
            let plain = serde_json::to_vec(&head).expect("serializable");
            let hash = blake3::hash(&plain).to_hex().to_string();
            let path = format!("devices/{}.head", self.device);
            let stale = self.state.lock().unwrap().last_head != hash;
            if stale || !self.backend.exists(&path)? {
                head.at = now;
                self.backend.put(&path, &self.key.seal(&serde_json::to_vec(&head).expect("serializable")))?;
                let mut st = self.state.lock().unwrap();
                st.last_head = hash;
                st.last_refs = head.refs().cloned().collect();
                report.head = true;
            }
            Ok(())
        })();
        self.save_state();
        if result.is_ok() {
            self.check_existing.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        n0te_platform::diag::log("cloud", format!("Hochladen: {} Objekte, {} B, Kopf neu: {} {}", report.uploaded, report.bytes, report.head, result.as_ref().err().map(|e| format!("– Fehler: {e}")).unwrap_or_default()));
        result.map(|_| report)
    }

    fn open_head(&self, sealed: &[u8]) -> Result<Head> {
        let h: Head = serde_json::from_slice(&self.key.open(sealed)?).map_err(|e| Error::Damaged(format!("Kopf: {e}")))?;
        if h.format > FORMAT {
            return Err(Error::Invalid(format!("Gerät {} nutzt eine neuere n0te-Version", h.name)));
        }
        Ok(h)
    }

    /// The heads of all devices now: (file name, tag, head). Heads that can't be read are
    /// reported in `bad`.
    fn heads(&self, bad: &mut Vec<String>) -> Result<Vec<(String, String, Head)>> {
        let mut out = Vec::new();
        for e in self.backend.list("devices")? {
            if !e.name.ends_with(".head") {
                continue;
            }
            match self.backend.get(&format!("devices/{}", e.name)) {
                Ok(Some(b)) => match self.open_head(&b) {
                    Ok(h) => out.push((e.name, e.tag, h)),
                    Err(err) => bad.push(format!("{}: {err}", e.name)),
                },
                Ok(None) => bad.push(format!("{}: gelistet, aber nicht lesbar", e.name)),
                Err(err) if out_of_reach(&err) => return Err(err),
                Err(err) => bad.push(format!("{}: {err}", e.name)),
            }
        }
        Ok(out)
    }

    /// Merges one notebook of a head into `lib`. `only_missing`: skip documents `lib` already
    /// has at least at the head's version.
    fn merge_nb(&self, lib: &Library, head: &Head, id: &str, nh: &NbHead, blobs: bool, memo: bool, report: &mut PullReport) -> Result<Changed> {
        let mut ch = Changed { notebook: id.to_string(), index: false, sheets: Vec::new() };
        // (An older n0te didn't write when: at the latest when that device last uploaded.)
        let when = |d: &DocRef| if d.m > 0 { d.m } else { head.at * 1000 };
        let have = lib.notebook_version(id);
        if have.as_deref().is_none_or(|h| !n0te_core::versions::includes(h, &unb64(&nh.index.v))) {
            let b = self.fetch(&nh.index.o)?;
            report.fetched += 1;
            report.bytes += b.len() as u64;
            let before = lib.times(id, None);
            ch.index = lib.merge_notebook(id, &b)?;
            if ch.index {
                lib.came(id, None, before, when(&nh.index));
            }
            if memo {
                self.adopt(&format!("{id}/index"), &lib.index_file(id)?, || lib.notebook_version(id), &nh.index);
            }
        }
        for (sid, d) in &nh.sheets {
            let have = lib.sheet_version(id, sid);
            if have.as_deref().is_some_and(|h| n0te_core::versions::includes(h, &unb64(&d.v))) {
                continue;
            }
            let b = self.fetch(&d.o)?;
            report.fetched += 1;
            report.bytes += b.len() as u64;
            let before = lib.times(id, Some(sid));
            if lib.merge_sheet(id, sid, &b)? {
                lib.came(id, Some(sid), before, when(d));
                ch.sheets.push(sid.clone());
            }
            if memo {
                self.adopt(&format!("{id}/{sid}"), &lib.sheet_file(id, sid)?, || lib.sheet_version(id, sid), d);
            }
        }
        if blobs {
            // Videos' local copies this device's setting keeps out aren't fetched.
            let kept_out = lib.load_notebook(id).map(|nb| n0te_core::ytdlp::video_files_kept_out(&nb, n0te_core::ytdlp::read_sync(lib.root()))).unwrap_or_default();
            for b in &nh.blobs {
                if has_blob(lib, b) || kept_out.contains(b) {
                    continue;
                }
                let Some(o) = head.blobs.get(b) else { continue };
                let data = self.fetch(o)?;
                if n0te_core::store::blob_id(&data) != *b {
                    return Err(Error::Damaged(format!("Blob {b} passt nicht")));
                }
                lib.put_blob(&data)?;
                report.blobs += 1;
                report.bytes += data.len() as u64;
            }
        }
        Ok(ch)
    }

    /// After merging a document: if the library's copy now has exactly the version of the one
    /// in the cloud, this device's head can name that object instead of uploading its own copy
    /// of the same state.
    fn adopt(&self, memo_key: &str, path: &Path, version: impl Fn() -> Option<Vec<u8>>, d: &DocRef) {
        let theirs = unb64(&d.v);
        // The file's stamp before and after reading its version: if the app saved in between,
        // the version may not be the file's, and the memo would hide the new strokes.
        let Some(before) = stamp(path) else { return };
        let Some(have) = version() else { return };
        let Some(st) = stamp(path) else { return };
        if st != before {
            return;
        }
        if !(n0te_core::versions::includes(&have, &theirs) && n0te_core::versions::includes(&theirs, &have)) {
            return;
        }
        let mut s = self.state.lock().unwrap();
        s.files.insert(memo_key.to_string(), FileMemo { stamp: st, o: d.o.clone(), v: d.v.clone(), n: d.n });
        s.uploaded.insert(d.o.clone());
    }

    /// Merges what the other devices uploaded into `lib`. Notebooks trashed here stay trashed.
    pub fn pull(&self, lib: &Library, blobs: bool) -> Result<PullReport> {
        self.pull_telling(lib, blobs, &mut |_, _, _| {})
    }

    /// [`Repo::pull`], telling before each notebook: which one of this device's it is, how many
    /// there are, the device's name (setting up a new device can take minutes).
    pub fn pull_telling(&self, lib: &Library, blobs: bool, tell: &mut dyn FnMut(usize, usize, &str)) -> Result<PullReport> {
        let mut report = PullReport::default();
        let entries = self.backend.list("devices")?;
        for e in entries {
            let Some(dev) = e.name.strip_suffix(".head") else { continue };
            if dev == self.device || self.state.lock().unwrap().seen.get(&e.name) == Some(&e.tag) {
                continue;
            }
            let head = match self.backend.get(&format!("devices/{}", e.name)).and_then(|b| b.ok_or_else(|| Error::Net("Kopf verschwunden".into()))).and_then(|b| self.open_head(&b)) {
                Ok(h) => h,
                Err(err) => {
                    report.errors.push(format!("{dev}: {err}"));
                    continue;
                }
            };
            let mut ok = true;
            for (i, (id, nh)) in head.notebooks.iter().enumerate() {
                if lib.is_trashed(id) {
                    continue;
                }
                tell(i + 1, head.notebooks.len(), &head.name);
                match self.merge_nb(lib, &head, id, nh, blobs, true, &mut report) {
                    Ok(ch) => {
                        if ch.index || !ch.sheets.is_empty() {
                            match report.changed.iter_mut().find(|c| c.notebook == ch.notebook) {
                                Some(c) => {
                                    c.index |= ch.index;
                                    c.sheets.extend(ch.sheets);
                                }
                                None => report.changed.push(ch),
                            }
                        }
                    }
                    Err(err) => {
                        ok = false;
                        report.errors.push(format!("{} / {id}: {err}", head.name));
                    }
                }
            }
            if ok {
                self.state.lock().unwrap().seen.insert(e.name.clone(), e.tag.clone());
            }
        }
        self.save_state();
        n0te_platform::diag::log(
            "cloud",
            format!("Abgleich: {} Notizbücher geändert, {} Dokumente, {} Blobs, {} B, Fehler: {:?}", report.changed.len(), report.fetched, report.blobs, report.bytes, report.errors),
        );
        Ok(report)
    }

    /// Takes a backup: pushes, then freezes every device's head. Returns it as listed.
    pub fn backup(&self, lib: &Library, label: &str, manual: bool, blobs: bool, now: u64) -> Result<BackupInfo> {
        self.backup_kept(lib, label, manual, blobs, now, 0)
    }

    /// [`Repo::backup`] that thinning leaves alone until `keep_until` (the one before an update).
    pub fn backup_kept(&self, lib: &Library, label: &str, manual: bool, blobs: bool, now: u64, keep_until: u64) -> Result<BackupInfo> {
        self.push(lib, blobs, now)?;
        let mut bad = Vec::new();
        let heads = self.heads(&mut bad)?;
        let mut refs = Vec::new();
        let mut notebooks = BTreeMap::new();
        let mut sizes: HashMap<String, u64> = HashMap::new();
        let mut scratch = PushReport::default();
        for (_, _, h) in &heads {
            let plain = serde_json::to_vec(h).expect("serializable");
            let o = self.key.object_id(&plain);
            self.put_object(&o, &plain, &mut scratch)?;
            refs.push(HeadRef { device: h.device.clone(), name: h.name.clone(), o });
            for (id, nh) in &h.notebooks {
                notebooks.entry(id.clone()).or_insert_with(|| nh.title.clone());
                sizes.insert(nh.index.o.clone(), nh.index.n);
                for d in nh.sheets.values() {
                    sizes.insert(d.o.clone(), d.n);
                }
            }
            for o in h.blobs.values() {
                let n = self.state.lock().unwrap().files.values().find(|m| &m.o == o).map(|m| m.n).unwrap_or(0);
                sizes.insert(o.clone(), n);
            }
        }
        let manifest = BackupManifest {
            format: FORMAT,
            at: now,
            device: self.device.clone(),
            name: self.name.clone(),
            app: self.app.clone(),
            label: label.to_string(),
            manual,
            heads: refs,
            notebooks,
            bytes: sizes.values().sum(),
            keep_until,
            configs: heads.iter().filter_map(|(_, _, h)| config_info(h)).collect(),
        };
        let existing: HashSet<String> = self.backend.list("backups")?.into_iter().map(|e| e.name).collect();
        let mut at = now;
        let mut file = format!("{at}-{}.bak", self.device);
        while existing.contains(&file) {
            at += 1;
            file = format!("{at}-{}.bak", self.device);
        }
        self.backend.put(&format!("backups/{file}"), &self.key.seal(&serde_json::to_vec(&manifest).expect("serializable")))?;
        self.state.lock().unwrap().backups.insert(file.clone(), manifest.clone());
        self.save_state();
        n0te_platform::diag::log("cloud", format!("Backup {file}: {} Geräte, {} Notizbücher, {} B, unlesbar: {bad:?}", manifest.heads.len(), manifest.notebooks.len(), manifest.bytes));
        Ok(self.info(&file, &manifest))
    }

    fn info(&self, file: &str, m: &BackupManifest) -> BackupInfo {
        BackupInfo {
            file: file.to_string(),
            at: m.at,
            device: m.device.clone(),
            name: m.name.clone(),
            app: m.app.clone(),
            label: m.label.clone(),
            manual: m.manual,
            notebooks: m.notebooks.clone(),
            bytes: m.bytes,
            mine: m.device == self.device,
            keep_until: m.keep_until,
            configs: m.configs.clone(),
        }
    }

    /// What there is to load for a device new to the vault.
    pub fn overview(&self) -> Result<Overview> {
        let mut o = Overview::default();
        for (_, _, h) in self.heads(&mut o.errors)? {
            o.configs.extend(config_info(&h));
            for (id, nh) in h.notebooks {
                o.notebooks.entry(id).or_insert(nh.title);
            }
        }
        o.configs.sort_by(|a, b| b.at.cmp(&a.at));
        o.wholes = self.wholes()?;
        Ok(o)
    }

    /// The configuration of `device`, as it is now or (`file`) as it was in that backup.
    pub fn config_of(&self, device: &str, file: Option<&str>) -> Result<AppConfig> {
        let heads = match file {
            Some(f) => self.backup_heads(f)?.1,
            None => self.heads(&mut Vec::new())?.into_iter().map(|(_, _, h)| h).collect(),
        };
        heads.into_iter().find(|h| h.device == device).and_then(|h| h.config).ok_or_else(|| Error::Invalid("Von diesem Gerät sind keine Einstellungen gesichert".into()))
    }

    /// Every backup in the vault (all devices'), newest first. Damaged ones are left out.
    pub fn backups(&self) -> Result<Vec<BackupInfo>> {
        let names: Vec<String> = self.backend.list("backups")?.into_iter().map(|e| e.name).filter(|n| n.ends_with(".bak")).collect();
        let mut out = Vec::new();
        for n in &names {
            let cached = self.state.lock().unwrap().backups.get(n).cloned();
            let m = match cached {
                Some(m) => m,
                None => match self.backend.get(&format!("backups/{n}")).and_then(|b| b.ok_or_else(|| Error::Net("weg".into()))).and_then(|b| self.key.open(&b)) {
                    Ok(plain) => match serde_json::from_slice::<BackupManifest>(&plain) {
                        Ok(m) => {
                            self.state.lock().unwrap().backups.insert(n.clone(), m.clone());
                            m
                        }
                        Err(_) => continue,
                    },
                    Err(e) => {
                        n0te_platform::diag::error("cloud", format!("Backup {n} unlesbar: {e}"));
                        continue;
                    }
                },
            };
            out.push(self.info(n, &m));
        }
        {
            let set: HashSet<&String> = names.iter().collect();
            self.state.lock().unwrap().backups.retain(|k, _| set.contains(k));
        }
        self.save_state();
        out.sort_by(|a, b| (b.at, &b.file).cmp(&(a.at, &a.file)));
        Ok(out)
    }

    pub fn delete_backup(&self, file: &str) -> Result<()> {
        if !file.ends_with(".bak") {
            return Err(Error::Invalid(format!("kein Backup: {file}")));
        }
        self.backend.delete(&format!("backups/{file}"))?;
        self.state.lock().unwrap().backups.remove(file);
        self.save_state();
        Ok(())
    }

    /// Deletes this device's automatic backups the retention rule no longer keeps.
    pub fn thin(&self, keep: &crate::settings::Retention, now: u64) -> Result<usize> {
        let mine: Vec<BackupInfo> = self.backups()?.into_iter().filter(|b| b.mine && !b.manual && b.keep_until <= now).collect();
        let times: Vec<u64> = mine.iter().map(|b| b.at).collect();
        let drop = keep.to_delete(&times, now);
        let mut n = 0;
        for b in mine.iter().filter(|b| drop.contains(&b.at)) {
            self.delete_backup(&b.file)?;
            n += 1;
        }
        Ok(n)
    }

    fn backup_heads(&self, file: &str) -> Result<(BackupManifest, Vec<Head>)> {
        let cached = self.state.lock().unwrap().backups.get(file).cloned();
        let m = match cached {
            Some(m) => m,
            None => {
                let b = self.backend.get(&format!("backups/{file}"))?.ok_or_else(|| Error::Invalid(format!("Backup {file} gibt es nicht")))?;
                serde_json::from_slice(&self.key.open(&b)?).map_err(|e| Error::Damaged(e.to_string()))?
            }
        };
        let mut heads = Vec::new();
        for r in &m.heads {
            heads.push(self.open_head_plain(&self.fetch(&r.o)?)?);
        }
        Ok((m, heads))
    }

    /// Restores notebook `only` (None: all) of backup `file` into `lib`. `scratch_dir`: where a
    /// temporary library may go (on the same disk as the library).
    pub fn restore(&self, lib: &Library, file: &str, only: Option<&str>, mode: RestoreMode, scratch_dir: &Path) -> Result<RestoreReport> {
        let (m, heads) = self.backup_heads(file)?;
        if let Some(id) = only
            && !m.notebooks.contains_key(id)
        {
            return Err(Error::Invalid("Dieses Notizbuch ist nicht in dem Backup".into()));
        }
        // Merge every head's copy into a scratch library: the state of all devices at that time.
        let dir = scratch_dir.join(format!("restore-{}", crypto::random_token(6)));
        let result = (|| -> Result<RestoreReport> {
            let scratch = Library::open(&dir)?;
            let mut pr = PullReport::default();
            let mut errors = Vec::new();
            for h in &heads {
                for (id, nh) in &h.notebooks {
                    if only.is_some_and(|o| o != id) {
                        continue;
                    }
                    // One device's copy that can't be read: the others' may hold the same
                    // notebook; it only fails if nobody's copy came through (below).
                    if let Err(e) = self.merge_nb(&scratch, h, id, nh, false, false, &mut pr) {
                        errors.push(format!("{} / {}: {e}", h.name, nh.title));
                        continue;
                    }
                    // PDFs and pictures straight into the library (blobs never change).
                    for b in &nh.blobs {
                        if lib.blob(b).is_err()
                            && let Some(o) = h.blobs.get(b)
                            && let Ok(data) = self.fetch(o)
                            && n0te_core::store::blob_id(&data) == *b
                        {
                            lib.put_blob(&data)?;
                        }
                    }
                }
            }
            let mut report = RestoreReport { errors, ..Default::default() };
            let found = scratch.notebook_ids()?;
            if found.is_empty() && !report.errors.is_empty() {
                return Err(Error::Damaged(format!("nichts lesbar: {}", report.errors.join("; "))));
            }
            for id in found {
                let title = m.notebooks.get(&id).cloned().unwrap_or_default();
                let mode = if lib.is_trashed(&id) && mode != RestoreMode::Copy { RestoreMode::Copy } else { mode };
                match mode {
                    RestoreMode::Copy => {
                        let bundle = scratch.export_bundle_without_blobs(&id)?;
                        let new = lib.import_bundle_as_copy(&bundle, &format!("{title} (Backup {})", n0te_platform::local_time(m.at)))?;
                        report.notebooks.push((id.clone(), new.clone()));
                        report.changed.push(Changed { notebook: new, index: true, sheets: scratch.sheet_ids_on_disk(&id)? });
                    }
                    RestoreMode::Merge | RestoreMode::Revert => {
                        let mut ch = Changed { notebook: id.clone(), index: false, sheets: Vec::new() };
                        let index = std::fs::read(scratch.index_file(&id)?)?;
                        let existed = lib.notebook_version(&id).is_some();
                        let ms = |t: Option<std::time::SystemTime>| t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
                        let before = lib.times(&id, None);
                        ch.index |= lib.merge_notebook(&id, &index)?;
                        // One that was gone comes back with its times; one that is here changes now.
                        if !existed {
                            lib.came(&id, None, before, ms(scratch.times(&id, None).file));
                        }
                        let sheets = scratch.sheet_ids_on_disk(&id)?;
                        for sid in &sheets {
                            let b = std::fs::read(scratch.sheet_file(&id, sid)?)?;
                            let before = lib.times(&id, Some(sid));
                            if lib.merge_sheet(&id, sid, &b)? {
                                if !existed {
                                    lib.came(&id, Some(sid), before, ms(scratch.times(&id, Some(sid)).file));
                                }
                                ch.sheets.push(sid.clone());
                            }
                        }
                        if mode == RestoreMode::Revert && existed {
                            let v = scratch.notebook_version(&id).unwrap_or_default();
                            ch.index |= lib.revert_notebook(&id, &v)?;
                            for sid in &sheets {
                                let v = scratch.sheet_version(&id, sid).unwrap_or_default();
                                if lib.revert_sheet(&id, sid, &v)? && !ch.sheets.contains(sid) {
                                    ch.sheets.push(sid.clone());
                                }
                            }
                            // Pages that were still blank then (no file in the backup) but were
                            // written on since: back to blank.
                            for sid in lib.sheet_ids_on_disk(&id)? {
                                if !sheets.contains(&sid) && lib.revert_sheet(&id, &sid, &[])? && !ch.sheets.contains(&sid) {
                                    ch.sheets.push(sid);
                                }
                            }
                        }
                        report.notebooks.push((id.clone(), id.clone()));
                        if ch.index || !ch.sheets.is_empty() {
                            report.changed.push(ch);
                        }
                    }
                }
            }
            Ok(report)
        })();
        let _ = std::fs::remove_dir_all(&dir);
        n0te_platform::diag::log("cloud", format!("Wiederherstellen aus {file} ({mode:?}, {only:?}): {:?}", result.as_ref().map(|r| r.notebooks.len()).map_err(|e| e.to_string())));
        result
    }

    /// Deletes objects nothing needs any more. Safe against other devices working meanwhile:
    /// - nothing happens if any head or backup can't be read (its objects might look unneeded);
    /// - ages count on the provider's clock (the newest file there), never this device's (a
    ///   clock days ahead must not take uploads in flight);
    /// - an object goes only if it is older than `grace` and a pass at least an hour earlier
    ///   found it unneeded too (a backup being taken elsewhere names its heads' objects late).
    /// Returns how many were deleted.
    pub fn gc(&self, now: u64, grace: u64) -> Result<usize> {
        let mut bad = Vec::new();
        let mut keep: HashSet<String> = HashSet::new();
        let devices = self.backend.list("devices")?;
        for (_, _, h) in self.heads(&mut bad)? {
            keep.extend(h.refs().cloned());
        }
        if !bad.is_empty() {
            return Err(Error::Damaged(format!("Aufräumen ausgelassen, unlesbare Köpfe: {bad:?}")));
        }
        let names: Vec<String> = self.backend.list("backups")?.into_iter().map(|e| e.name).filter(|n| n.ends_with(".bak")).collect();
        let listed = self.backups()?;
        if listed.len() != names.len() {
            return Err(Error::Damaged("Aufräumen ausgelassen: ein Backup ist unlesbar".into()));
        }
        for b in &listed {
            let m = self.state.lock().unwrap().backups.get(&b.file).cloned().ok_or_else(|| Error::Damaged("Backup fehlt".into()))?;
            for r in &m.heads {
                keep.insert(r.o.clone());
                let cached = self.state.lock().unwrap().head_refs.get(&r.o).cloned();
                let refs = match cached {
                    Some(r) => r,
                    None => {
                        let h = self.open_head_plain(&self.fetch(&r.o)?)?;
                        let refs: Vec<String> = h.refs().cloned().collect();
                        self.state.lock().unwrap().head_refs.insert(r.o.clone(), refs.clone());
                        refs
                    }
                };
                keep.extend(refs);
            }
        }
        let objects = self.backend.list("objects")?;
        let provider_now = objects.iter().chain(devices.iter()).map(|e| e.modified).max().unwrap_or(0);
        let reference = provider_now.min(now);
        let candidates = std::mem::take(&mut self.state.lock().unwrap().gc_candidates);
        let mut next = HashMap::new();
        let mut deleted = 0;
        let mut present = HashSet::new();
        for e in objects {
            let old = reference.saturating_sub(e.modified) >= grace;
            if keep.contains(&e.name) || !old {
                present.insert(e.name);
                continue;
            }
            match candidates.get(&e.name) {
                Some(&since) if reference.saturating_sub(since) >= 3600 => {
                    self.backend.delete(&format!("objects/{}", e.name))?;
                    deleted += 1;
                }
                Some(&since) => {
                    next.insert(e.name.clone(), since);
                    present.insert(e.name);
                }
                None => {
                    next.insert(e.name.clone(), reference);
                    present.insert(e.name);
                }
            }
        }
        {
            let mut st = self.state.lock().unwrap();
            // What is really there (another device may have cleaned up too).
            st.uploaded = present;
            st.head_refs.retain(|k, _| keep.contains(k));
            st.gc_candidates = next;
        }
        self.save_state();
        n0te_platform::diag::log("cloud", format!("Aufräumen: {deleted} Objekte gelöscht"));
        Ok(deleted)
    }

    /// A head kept by a backup (plain JSON in an object), refused if from a newer n0te.
    fn open_head_plain(&self, plain: &[u8]) -> Result<Head> {
        let h: Head = serde_json::from_slice(plain).map_err(|e| Error::Damaged(format!("Kopf: {e}")))?;
        if h.format > FORMAT {
            return Err(Error::Invalid(format!("Gerät {} nutzt eine neuere n0te-Version", h.name)));
        }
        Ok(h)
    }

    /// Bytes the vault takes (all files).
    pub fn usage(&self) -> Result<u64> {
        let mut n = 0;
        for d in ["", "objects", "devices", "backups", whole::DIR] {
            n += self.backend.list(d)?.iter().map(|e| e.size).sum::<u64>();
        }
        Ok(n)
    }

    /// The devices that have a head here: (device id, name, when it last wrote, app version).
    pub fn devices(&self) -> Result<Vec<(String, String, u64, String)>> {
        let mut bad = Vec::new();
        Ok(self.heads(&mut bad)?.into_iter().map(|(_, _, h)| (h.device, h.name, h.at, h.app)).collect())
    }
}
