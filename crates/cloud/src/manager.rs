//! The cloud inside the sync engine: the connected accounts, signing in, unlocking, and a worker
//! that uploads after local changes, merges the other devices' changes, takes backups on
//! schedule, thins them and cleans up. Everything the apps do goes through [`Cloud::command`]
//! (JSON in and out), the same for the laptop's service connection and Android's bindings.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::time::Duration;

use n0te_core::store::Library;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::backend::http::TokenSource;
use crate::backend::{Backend, Folder, FolderIo, PlainIo, Quota};
use crate::crypto::Key;
use crate::oauth::{self, Kind, Token};
use crate::repo::{self, Changed, Rekey, Repo, RestoreMode};
use crate::settings::{Account, Offer, PendingKey, Retention, Settings};
use crate::{Error, Result, now_secs};

// pkg F3: the vault's and Drive's part for friends.
pub mod side;

/// What the cloud tells the engine.
#[derive(Debug, Clone, PartialEq)]
pub enum CloudEvent {
    /// Notebooks the cloud changed in the library (merged from other devices, or restored):
    /// reload them, and pass them on to directly connected devices.
    Changed(Vec<Changed>),
    /// Something to show changed (status, a sign-in finished, a backup is done).
    Status,
    /// Accounts to give to the user's other devices (over the paired connection only).
    Share(Vec<u8>),
}

/// Makes the backend of an account (tests put in memory backends).
pub type Factory = Arc<dyn Fn(&Account, Arc<dyn TokenSource>) -> Result<Arc<dyn Backend>> + Send + Sync>;

/// The iPad's access to folders (iCloud Drive), set by the app at start.
pub type FolderIoFactory = fn(&Account) -> Box<dyn FolderIo>;
static FOLDER_IO: OnceLock<FolderIoFactory> = OnceLock::new();

/// Sets how folder accounts reach their files (the iPad: coordinated access to iCloud Drive
/// through the folder's bookmark). Once, before the engine starts.
pub fn set_folder_io(f: FolderIoFactory) {
    let _ = FOLDER_IO.set(f);
}

fn real_backend(acc: &Account, tokens: Arc<dyn TokenSource>) -> Result<Arc<dyn Backend>> {
    Ok(match acc.kind {
        Kind::Google => Arc::new(crate::backend::gdrive::GDrive::new(tokens)),
        Kind::OneDrive => Arc::new(crate::backend::onedrive::OneDrive::new(tokens)),
        Kind::Folder => {
            let io: Box<dyn FolderIo> = match FOLDER_IO.get() {
                Some(f) => f(acc),
                None => Box::new(PlainIo),
            };
            Arc::new(Folder::with_io(&acc.path, io))
        }
    })
}

/// What is going on with an account right now (not stored).
#[derive(Debug, Clone, Default, Serialize)]
struct Live {
    /// "ok", "busy", "error", "locked" (recovery code needed), "login" (sign in again),
    /// "connecting".
    state: String,
    message: String,
    busy: String,
    quota: Option<Quota>,
    /// Unix seconds before which the worker doesn't try again after an error.
    #[serde(skip)]
    retry_at: u64,
    #[serde(skip)]
    failures: u32,
    /// The change generation this account last uploaded.
    #[serde(skip)]
    pushed_gen: u64,
    #[serde(skip)]
    pushed_once: bool,
    /// When the vault was last checked to be the same (unix seconds).
    #[serde(skip)]
    last_probe: u64,
    /// Whether vault.json keeps the key wrapped by a recovery code, as last read (None: not
    /// read yet). What the settings show, not this device's own idea of it.
    #[serde(skip)]
    protected: Option<bool>,
    /// Saving everything of this device: when it was tried, what went wrong.
    #[serde(skip)]
    whole_try: u64,
    whole_error: String,
    /// The last progress shown while sealing everything again (per cent).
    #[serde(skip)]
    rekey_pct: Option<usize>,
}

#[derive(Debug)]
enum Job {
    Attach { id: String, share: bool },
    SyncNow(String),
    Backup { id: String, label: String, manual: bool },
    Restore { id: String, file: String, notebook: Option<String>, mode: RestoreMode },
    Gc(String),
    /// The first start: the notebooks of all devices come (or not), then the account works as usual.
    /// `whole`: this device takes the place of that one (its key, pairings, friends …), at the
    /// app's next start; the account waits until then.
    /// (`at`: as it was then).
    Setup { id: String, files: bool, whole: Option<String>, at: Option<u64> },
    /// Protection on: everything sealed again with a new key (see `repo::Rekey`).
    Rekey(String),
}

struct Login {
    kind: Kind,
    url: String,
    cancel: Arc<AtomicBool>,
    error: String,
}

/// An account as handed to another of the user's devices.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Shared {
    kind: Kind,
    label: String,
    token: Option<Token>,
    vault: String,
    key: String,
    #[serde(default)]
    recovery: String,
    sync: bool,
    backup: bool,
    every_h: u32,
    retention: Retention,
    blobs: bool,
}

pub struct Cloud {
    root: PathBuf,
    lib: Library,
    device: String,
    name: String,
    settings: Mutex<Settings>,
    repos: Mutex<HashMap<String, Arc<Repo>>>,
    live: Mutex<HashMap<String, Live>>,
    change_gen: AtomicU64,
    changed_at: AtomicU64,
    jobs: Mutex<VecDeque<Job>>,
    wake: Condvar,
    shutdown: AtomicBool,
    login: Mutex<Option<Login>>,
    metered: AtomicBool,
    result: Mutex<String>,
    listener: Arc<dyn Fn(CloudEvent) + Send + Sync>,
    factory: Factory,
    me: Mutex<Weak<Cloud>>,
}

/// Where n0te keeps its files in a folder the user chose on a computer: a folder "n0te" inside
/// it, so the chosen folder (OneDrive, Dropbox, …) isn't littered with n0te's files; the chosen
/// folder itself if it is called "n0te" or already holds a vault (connected by an older version,
/// or the n0te folder picked directly).
pub fn vault_folder(chosen: &Path) -> PathBuf {
    let named = chosen.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("n0te"));
    if named || chosen.join("vault.json").is_file() { chosen.to_path_buf() } else { chosen.join("n0te") }
}

fn on(v: &str) -> Result<bool> {
    match v {
        "on" | "1" | "true" | "an" => Ok(true),
        "off" | "0" | "false" | "aus" => Ok(false),
        _ => Err(Error::Invalid(format!("an/aus erwartet, nicht {v:?}"))),
    }
}

impl Cloud {
    /// Starts the cloud for the library at `root` with its worker thread. `device`: this
    /// device's id (stable), `name`: shown to the other devices.
    pub fn start(root: &Path, device: &str, name: &str, listener: Arc<dyn Fn(CloudEvent) + Send + Sync>) -> Result<Arc<Cloud>> {
        Self::start_with(root, device, name, listener, Arc::new(real_backend))
    }

    /// [`Cloud::start`] with other backends (tests of the engine use memory).
    pub fn start_with(root: &Path, device: &str, name: &str, listener: Arc<dyn Fn(CloudEvent) + Send + Sync>, factory: Factory) -> Result<Arc<Cloud>> {
        let c = Self::open(root, device, name, listener, factory)?;
        let me = c.clone();
        std::thread::Builder::new().name("n0te-cloud".into()).spawn(move || me.run())?;
        Ok(c)
    }

    /// Without a worker and with other backends (tests drive [`Cloud::work`] themselves).
    pub fn open(root: &Path, device: &str, name: &str, listener: Arc<dyn Fn(CloudEvent) + Send + Sync>, factory: Factory) -> Result<Arc<Cloud>> {
        let lib = Library::open_as(root, "cloud")?;
        let path = root.join("cloud").join("cloud.json");
        let mut settings: Settings = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let current = env!("CARGO_PKG_VERSION");
        let mut jobs = VecDeque::new();
        let updated = !settings.last_version.is_empty() && settings.last_version != current;
        for a in &settings.accounts {
            jobs.push_back(Job::Attach { id: a.id.clone(), share: false });
        }
        if updated {
            // Remembered until done (offline now: taken once the cloud is reachable).
            let label = format!("Vor dem Update auf {current} (Stand von {})", settings.last_version);
            for a in settings.accounts.iter_mut().filter(|a| a.backup && a.backup_on_update) {
                a.pending_backup = label.clone();
            }
        }
        settings.last_version = current.to_string();
        let c = Arc::new(Cloud {
            root: root.to_path_buf(),
            lib,
            device: device.to_string(),
            name: name.to_string(),
            settings: Mutex::new(settings),
            repos: Mutex::new(HashMap::new()),
            live: Mutex::new(HashMap::new()),
            change_gen: AtomicU64::new(1),
            changed_at: AtomicU64::new(0),
            jobs: Mutex::new(jobs),
            wake: Condvar::new(),
            shutdown: AtomicBool::new(false),
            login: Mutex::new(None),
            metered: AtomicBool::new(false),
            result: Mutex::new(String::new()),
            listener,
            factory,
            me: Mutex::new(Weak::new()),
        });
        *c.me.lock().unwrap() = Arc::downgrade(&c);
        c.save();
        Ok(c)
    }

    fn arc(&self) -> Arc<Cloud> {
        self.me.lock().unwrap().upgrade().expect("cloud alive")
    }

    fn save(&self) {
        let path = self.root.join("cloud").join("cloud.json");
        let _ = std::fs::create_dir_all(path.parent().expect("parent"));
        let bytes = serde_json::to_vec_pretty(&*self.settings.lock().unwrap()).expect("serializable");
        if n0te_core::store::write_atomic(&path, &bytes).is_ok() {
            let _ = n0te_platform::fs::make_private(&path);
        }
    }

    fn emit(&self, e: CloudEvent) {
        (self.listener)(e);
    }

    /// Whether notebook `nb` has changes here that a syncing account's cloud doesn't have yet
    /// (Some(true)), has it all (Some(false)), or None without an attached syncing account.
    pub fn unsynced(&self, nb: &str) -> Option<bool> {
        let ids: Vec<String> = self.settings.lock().unwrap().accounts.iter().filter(|a| a.sync).map(|a| a.id.clone()).collect();
        let repos: Vec<Arc<Repo>> = {
            let r = self.repos.lock().unwrap();
            ids.iter().filter_map(|id| r.get(id).cloned()).collect()
        };
        if repos.is_empty() {
            return None;
        }
        Some(repos.iter().any(|r| r.pending(&self.lib, nb)))
    }

    /// Whether any account is set up (the engine only bothers then).
    pub fn active(&self) -> bool {
        !self.settings.lock().unwrap().accounts.is_empty()
    }

    /// The library changed here (saved, or merged from a directly connected device).
    pub fn note_change(&self) {
        self.change_gen.fetch_add(1, Ordering::Relaxed);
        self.changed_at.store(now_secs(), Ordering::Relaxed);
    }

    /// Android: whether the network is metered (mobile data).
    pub fn set_metered(&self, metered: bool) {
        self.metered.store(metered, Ordering::Relaxed);
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(l) = self.login.lock().unwrap().take() {
            l.cancel.store(true, Ordering::Relaxed);
        }
        self.wake.notify_all();
    }

    fn queue(&self, job: Job) {
        self.jobs.lock().unwrap().push_back(job);
        self.wake.notify_all();
    }

    fn run(self: Arc<Self>) {
        loop {
            {
                let jobs = self.jobs.lock().unwrap();
                if jobs.is_empty() && !self.shutdown.load(Ordering::Relaxed) {
                    let _ = self.wake.wait_timeout(jobs, Duration::from_secs(5));
                }
            }
            if self.shutdown.load(Ordering::Relaxed) {
                break;
            }
            self.work(now_secs());
        }
    }

    /// One round of the worker: queued jobs, then whatever is due at `now`.
    pub fn work(&self, now: u64) {
        loop {
            // Taken off the queue first: the lock must not be held while the job runs (a backup
            // may take minutes, and queueing must never wait for it).
            let job = self.jobs.lock().unwrap().pop_front();
            let Some(job) = job else { break };
            self.run_job(job, now);
        }
        self.tick(now);
    }

    fn account(&self, id: &str) -> Result<Account> {
        self.settings.lock().unwrap().accounts.iter().find(|a| a.id == id).cloned().ok_or_else(|| Error::Invalid(format!("kein Konto {id}")))
    }

    fn update(&self, id: &str, f: impl FnOnce(&mut Account)) {
        if let Some(a) = self.settings.lock().unwrap().accounts.iter_mut().find(|a| a.id == id) {
            f(a);
        }
        self.save();
    }

    fn repo(&self, id: &str) -> Option<Arc<Repo>> {
        self.repos.lock().unwrap().get(id).cloned()
    }

    fn set_live(&self, id: &str, f: impl FnOnce(&mut Live)) {
        f(self.live.lock().unwrap().entry(id.to_string()).or_default());
        self.emit(CloudEvent::Status);
    }

    fn tokens(&self, id: &str, kind: Kind) -> Arc<dyn TokenSource> {
        Arc::new(AccountTokens { cloud: self.me.lock().unwrap().clone(), id: id.to_string(), kind })
    }

    fn backend(&self, acc: &Account) -> Result<Arc<dyn Backend>> {
        (self.factory)(acc, self.tokens(&acc.id, acc.kind))
    }

    /// Opens an account's vault (making one if the account has none yet: unprotected, the user
    /// switches protection on with consent). Without the key (a protected vault this device never
    /// saw) the account waits for the recovery code.
    fn attach(&self, id: &str, share: bool) -> Result<()> {
        let mut acc = self.account(id)?;
        if acc.kind == Kind::Folder && !acc.chosen.is_empty() {
            let want = self.folder_vault(&acc)?;
            if want != acc.path {
                // Another device (0.46, or one that chose the folder itself) keeps the vault
                // elsewhere in the chosen folder: that one it is, so all sync through one. This
                // device's notes go into it; the vault it used stays where it is.
                n0te_platform::diag::log("cloud", format!("{id}: Speicher im gewählten Ordner gefunden, wechsle zu {want}"));
                self.repos.lock().unwrap().remove(id);
                self.update(id, |a| {
                    a.path = want.clone();
                    a.vault.clear();
                    a.key.clear();
                    a.recovery.clear();
                    a.recovery_unconfirmed = false;
                    a.offer = None;
                });
                acc = self.account(id)?;
            }
        }
        if acc.kind != Kind::Folder && acc.token.is_none() {
            self.set_live(id, |l| {
                l.state = "login".into();
                l.message = "Bitte anmelden".into();
            });
            return Ok(());
        }
        let backend = self.backend(&acc)?;
        let now = now_secs();
        let existing = match repo::probe(&*backend)? {
            Some(vf) => vf,
            None => match repo::create_vault(&*backend, false, now)? {
                Some((vf, key, code)) => {
                    self.update(id, |a| {
                        a.vault = vf.id.clone();
                        a.key = key.to_b64();
                        a.recovery = code.clone().unwrap_or_default();
                        a.recovery_unconfirmed = code.is_some();
                        a.last_backup = 0;
                        a.offer = None;
                    });
                    n0te_platform::diag::log("cloud", format!("Neuer Speicher {} in {}", vf.id, acc.kind.label()));
                    self.note_protected(id, vf.protected());
                    return self.opened(id, backend, key, &vf.id, share);
                }
                // Another device made one a moment ago: that one it is.
                None => repo::probe(&*backend)?.ok_or_else(|| Error::Net("vault.json fehlt".into()))?,
            },
        };
        let vf = existing;
        self.note_protected(id, vf.protected());
        let fits = |k: &str| Key::from_b64(k).ok().filter(|k| vf.matches(k));
        // Protection was being switched on here and vault.json names the new key already (it
        // stopped right after the switch): the account follows it (the job finishes the rest).
        if let Some(p) = acc.rekey.clone().filter(|p| p.confirmed && vf.id == p.vault && fits(&p.key).is_some()) {
            self.update(id, |a| {
                a.vault = p.vault.clone();
                a.key = p.key.clone();
                a.recovery = p.code.clone();
                a.recovery_unconfirmed = !p.code_seen;
                if let Some(r) = a.rekey.as_mut() {
                    r.switched = true;
                }
            });
        }
        // A key another own device handed over (protection switched on there, or a new code):
        // taken only if vault.json names it.
        if let Some(o) = acc.offer.clone() {
            let taken = vf.id == o.vault && fits(&o.key).is_some();
            self.update(id, |a| {
                a.offer = None;
                if taken {
                    a.vault = o.vault.clone();
                    a.key = o.key.clone();
                    if !o.recovery.is_empty() && vf.unlock(&o.recovery).is_ok() {
                        a.recovery = o.recovery.clone();
                        a.recovery_unconfirmed = false;
                    }
                }
            });
            if taken {
                n0te_platform::diag::log("cloud", format!("{id}: Schlüssel eines eigenen Geräts übernommen"));
            }
        }
        let acc = self.account(id)?;
        // A different vault than the one this account used: the old one was deleted and a new
        // one made, or someone put another there. Never taken over silently (a vault with its
        // key in the clear could be planted to read along); the user disconnects and connects
        // again to take it. The old key stays.
        if !acc.vault.is_empty() && acc.vault != vf.id && !acc.key.is_empty() {
            self.repos.lock().unwrap().remove(id);
            // Protection switched on on another device (everything has a new key): the new code,
            // or that device (it hands the key on when they meet), opens it.
            let rekeyed = vf.protected() && vf.rekeyed_from.as_deref() == Some(acc.vault.as_str());
            self.set_live(id, |l| {
                if rekeyed {
                    l.state = "locked".into();
                    l.message = "Auf einem anderen Gerät wurde der Schutz mit Wiederherstellungscode eingeschaltet. Gib den neuen Code ein (oder verbinde dich mit diesem Gerät: es gibt den Schlüssel weiter).".into();
                } else {
                    l.state = "replaced".into();
                    l.message = "In dieser Cloud liegt jetzt ein anderer n0te-Speicher als bisher (gelöscht und neu angelegt?). Zum Übernehmen: trennen und neu verbinden.".into();
                }
            });
            return Ok(());
        }
        let own = fits(&acc.key);
        let other = || self.settings.lock().unwrap().accounts.iter().filter(|a| a.vault == vf.id).find_map(|a| fits(&a.key));
        let Some(key) = own.or_else(|| vf.plain_key()).or_else(other) else {
            // Locked: the recovery code (or a paired device) opens it. A key this account had
            // stays (it is only replaced by one that fits).
            self.update(id, |a| a.vault = vf.id.clone());
            self.repos.lock().unwrap().remove(id);
            self.set_live(id, |l| {
                l.state = "locked".into();
                l.message = "Wiederherstellungscode eingeben, um die Daten in dieser Cloud zu öffnen".into();
            });
            return Ok(());
        };
        // The recovery code this device shows must still open the vault (another device may
        // have made a new one, or switched protection off).
        let code_ok = vf.protected() && !acc.recovery.is_empty() && vf.unlock(&acc.recovery).is_ok();
        self.update(id, |a| {
            a.vault = vf.id.clone();
            a.key = key.to_b64();
            a.suggest_code &= !vf.protected();
            if !code_ok {
                a.recovery.clear();
                a.recovery_unconfirmed = false;
            }
        });
        if vf.rekeyed_from.is_some()
            && let Err(e) = repo::finish_staged(&*backend, &key, &vf.id)
        {
            n0te_platform::diag::error("cloud", format!("{id}: neu Verschlüsseltes an seinen Platz: {e}"));
        }
        self.opened(id, backend, key, &vf.id, share)?;
        // New to a vault that has objects already (another device's, or everything after a
        // re-key): ask before uploading what may be there.
        if let Some(r) = self.repo(id).filter(|r| r.fresh()) {
            r.check_existing();
        }
        Ok(())
    }

    /// What vault.json says about protection (the settings show this, not what this device
    /// thinks); tells the apps when it changed.
    fn note_protected(&self, id: &str, protected: bool) {
        let changed = {
            let mut live = self.live.lock().unwrap();
            let l = live.entry(id.to_string()).or_default();
            l.protected.replace(protected) != Some(protected)
        };
        if changed {
            self.emit(CloudEvent::Status);
        }
    }

    /// Where a folder account's vault is: the chosen folder's own (made there by 0.46 or a device
    /// that chose the folder itself) wins, then the one in its "n0te" folder; a new one goes into
    /// "n0te" (the chosen folder itself when it is called n0te). The same on every device.
    fn folder_vault(&self, acc: &Account) -> Result<String> {
        let chosen = PathBuf::from(&acc.chosen);
        let at = |p: &Path| -> Result<bool> {
            let mut a = acc.clone();
            a.path = p.to_string_lossy().into_owned();
            self.backend(&a)?.exists("vault.json")
        };
        let named = chosen.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("n0te"));
        let p = if named || at(&chosen)? { chosen } else { chosen.join("n0te") };
        Ok(p.to_string_lossy().into_owned())
    }

    /// Before writing (and every half hour): is the vault still the one this device writes to?
    /// Another device may have switched protection on (a new key: stop writing with the old one
    /// and take the new key or ask for the code), wiped it, or another vault may have come.
    /// False if this account must not write now.
    fn vault_unchanged(&self, acc: &Account, repo: &Repo, now: u64) -> Result<bool> {
        self.set_live(&acc.id, |l| l.last_probe = now);
        let found = repo::probe(&**repo.backend())?;
        let moved = acc.kind == Kind::Folder && !acc.chosen.is_empty() && self.folder_vault(acc)? != acc.path;
        match found {
            // Protection may have been switched off elsewhere.
            Some(vf) if vf.id == repo.vault && !moved => {
                self.note_protected(&acc.id, vf.protected());
                Ok(true)
            }
            // Protection switched on elsewhere (a new key), a key from an own device waits for
            // it, or the chosen folder's own vault turned up: attaching again sorts it out.
            Some(vf) if moved || vf.rekeyed_from.as_deref() == Some(repo.vault.as_str()) || acc.offer.as_ref().is_some_and(|o| o.vault == vf.id) => {
                self.repos.lock().unwrap().remove(&acc.id);
                self.attach(&acc.id, false)?;
                Ok(false)
            }
            found => {
                self.repos.lock().unwrap().remove(&acc.id);
                let msg = if found.is_none() { "Der n0te-Speicher in dieser Cloud wurde gelöscht. Trennen und neu verbinden legt einen neuen an." } else { "In dieser Cloud liegt jetzt ein anderer n0te-Speicher als bisher. Zum Übernehmen: trennen und neu verbinden." };
                self.set_live(&acc.id, |l| {
                    l.state = "replaced".into();
                    l.message = msg.into();
                    l.busy.clear();
                });
                Ok(false)
            }
        }
    }

    /// Where an account's re-key keeps its progress.
    fn rekey_path(&self, id: &str) -> PathBuf {
        self.root.join("cloud").join(format!("rekey-{}.json", repo::safe_device(id)))
    }

    /// The account's vault is open: its repo, its state.
    fn opened(&self, id: &str, backend: Arc<dyn Backend>, key: Key, vault: &str, share: bool) -> Result<()> {
        let repo = Arc::new(Repo::new(backend.clone(), key, vault, &self.device, &self.name, &self.root.join("cloud").join("vaults")));
        self.repos.lock().unwrap().insert(id.to_string(), repo);
        let quota = backend.quota().ok().flatten();
        self.set_live(id, |l| {
            l.state = "ok".into();
            l.message.clear();
            l.quota = quota;
            l.retry_at = 0;
            l.failures = 0;
        });
        if share && self.settings.lock().unwrap().share_accounts {
            self.emit(CloudEvent::Share(self.share_payload(Some(id))));
        }
        Ok(())
    }

    fn fail(&self, id: &str, e: &Error, now: u64) {
        n0te_platform::diag::error("cloud", format!("{id}: {e}"));
        self.set_live(id, |l| {
            l.failures += 1;
            l.retry_at = now + (60u64 << l.failures.min(5)).min(1800);
            l.busy.clear();
            l.state = match e {
                Error::Auth(_) => "login".into(),
                _ => "error".into(),
            };
            l.message = e.to_string();
        });
    }

    fn run_job(&self, job: Job, now: u64) {
        n0te_platform::diag::log("cloud", format!("Auftrag: {job:?}"));
        let id = match &job {
            Job::Attach { id, .. } | Job::SyncNow(id) | Job::Backup { id, .. } | Job::Restore { id, .. } | Job::Setup { id, .. } | Job::Gc(id) | Job::Rekey(id) => id.clone(),
        };
        let r = (|| -> Result<String> {
            match job {
                Job::Attach { id, share } => {
                    self.attach(&id, share)?;
                    Ok(String::new())
                }
                Job::SyncNow(id) => {
                    let acc = self.account(&id)?;
                    let repo = self.repo(&id).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                    if !self.vault_unchanged(&acc, &repo, now)? {
                        return Ok(String::new());
                    }
                    self.set_live(&id, |l| l.busy = "Lädt hoch …".into());
                    let generation = self.change_gen.load(Ordering::Relaxed);
                    self.push(&repo, &acc, now)?;
                    self.set_live(&id, |l| {
                        l.pushed_gen = generation;
                        l.pushed_once = true;
                        l.busy = "Holt Änderungen …".into();
                    });
                    let rep = repo.pull(&self.lib, acc.blobs)?;
                    self.update(&id, |a| {
                        a.last_push = now;
                        a.last_pull = now;
                    });
                    let n = rep.changed.len();
                    if n > 0 {
                        self.emit(CloudEvent::Changed(rep.changed));
                    }
                    Ok(if rep.errors.is_empty() { format!("Abgeglichen: {n} Notizbücher geändert") } else { format!("Abgeglichen mit Fehlern: {}", rep.errors.join("; ")) })
                }
                Job::Backup { id, label, manual } => {
                    let acc = self.account(&id)?;
                    let repo = self.repo(&id).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                    if !self.vault_unchanged(&acc, &repo, now)? {
                        return Ok(String::new());
                    }
                    self.set_live(&id, |l| l.busy = "Sichert …".into());
                    let b = repo.backup(&self.lib, &label, manual, acc.blobs, now)?;
                    self.update(&id, |a| {
                        a.last_backup = now;
                        a.last_push = now;
                    });
                    let _ = repo.thin(&acc.retention, now);
                    self.save_whole(&acc, &repo, now, manual)?;
                    Ok(format!("Gesichert: {} Notizbücher", b.notebooks.len()))
                }
                Job::Restore { id, file, notebook, mode } => {
                    let repo = self.repo(&id).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                    self.set_live(&id, |l| l.busy = "Stellt wieder her …".into());
                    let scratch = self.root.join("cloud");
                    let rep = repo.restore(&self.lib, &file, notebook.as_deref(), mode, &scratch)?;
                    let n = rep.notebooks.len();
                    let partly = if rep.errors.is_empty() { String::new() } else { format!(" (nicht lesbar: {})", rep.errors.join("; ")) };
                    if !rep.changed.is_empty() {
                        self.note_change();
                        self.emit(CloudEvent::Changed(rep.changed));
                    }
                    Ok(match mode {
                        RestoreMode::Copy => format!("{n} Notizbücher als Kopie wiederhergestellt{partly}"),
                        RestoreMode::Merge => format!("{n} Notizbücher wiederhergestellt{partly}"),
                        RestoreMode::Revert => format!("{n} Notizbücher auf den Stand des Backups gesetzt{partly}"),
                    })
                }
                Job::Setup { id, files, whole, at } => {
                    if whole.is_none() {
                        repo::whole::forget(&self.root);
                    }
                    let acc = self.account(&id)?;
                    let mut msg = String::new();
                    if files {
                        let repo = self.repo(&id).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                        self.set_live(&id, |l| l.busy = "Holt deine Notizbücher …".into());
                        let rep = repo.pull_telling(&self.lib, acc.blobs, &mut |i, n, dev| {
                            self.set_live(&id, |l| l.busy = format!("Holt Notizbücher von {dev}: {i} von {n}"));
                        })?;
                        let n = rep.changed.len();
                        if n > 0 {
                            self.note_change();
                            self.emit(CloudEvent::Changed(rep.changed));
                        }
                        // Some didn't come: the account stays in setup, trying again goes on
                        // with those (what is here already isn't fetched twice).
                        if !rep.errors.is_empty() {
                            return Err(Error::Net(format!("Nicht alles kam an: {}", rep.errors.join("; "))));
                        }
                        msg = format!("{n} Notizbücher geladen");
                        // Only with every notebook here: from then on this device writes the
                        // other one's head, and what is missing in it would be gone.
                        if let Some(device) = whole {
                            let mut shown = u64::MAX;
                            repo.fetch_whole(&self.root, &device, at, &mut |done, all| {
                                let pct = (done * 100).checked_div(all).unwrap_or(100);
                                if shown != pct {
                                    shown = pct;
                                    self.set_live(&id, |l| l.busy = format!("Holt alles andere vom Gerät: {pct} %"));
                                }
                            })?;
                            return Ok(msg);
                        }
                    }
                    self.update(&id, |a| {
                        a.setup = false;
                        a.sync = files;
                        if files {
                            a.last_pull = now;
                        }
                    });
                    // Passed over while it couldn't be opened: tried once more, for the backups.
                    if self.repo(&id).is_none() {
                        self.queue(Job::Attach { id: id.clone(), share: true });
                    }
                    Ok(msg)
                }
                Job::Rekey(id) => self.rekey(&id, now),
                Job::Gc(id) => {
                    let repo = self.repo(&id).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                    self.set_live(&id, |l| l.busy = "Räumt auf …".into());
                    let n = repo.gc(now, repo::GC_GRACE)?;
                    self.update(&id, |a| a.last_gc = now);
                    Ok(format!("{n} alte Dateien gelöscht"))
                }
            }
        })();
        match r {
            Ok(msg) => {
                if !msg.is_empty() {
                    *self.result.lock().unwrap() = msg;
                }
                self.set_live(&id, |l| {
                    l.busy.clear();
                    // A state that needs the user (code, sign-in, a replaced vault) stays.
                    if !matches!(l.state.as_str(), "locked" | "login" | "replaced") {
                        l.state = "ok".into();
                        l.message.clear();
                    }
                    l.failures = 0;
                    l.retry_at = 0;
                });
            }
            Err(e) => {
                *self.result.lock().unwrap() = e.to_string();
                self.fail(&id, &e, now);
            }
        }
    }

    /// Switches protection on: everything sealed again with the new key (see `repo::Rekey`);
    /// started again where it stopped after an error or a restart (the tick does that). Stops
    /// as soon as it isn't wanted any more (cancelled, the account disconnected or wiped).
    fn rekey(&self, id: &str, now: u64) -> Result<String> {
        let acc = self.account(id)?;
        let Some(p) = acc.rekey.clone().filter(|p| p.confirmed) else { return Ok(String::new()) };
        let (old, new) = (Key::from_b64(&p.old_key)?, Key::from_b64(&p.key)?);
        let go = || self.account(id).ok().and_then(|a| a.rekey).is_some_and(|r| r.confirmed && r.key == p.key);
        let backend = self.backend(&acc)?;
        let path = self.rekey_path(id);
        let mut rk = Rekey::open(backend.clone(), old.clone(), new.clone(), &p.vault, &path);
        let mut tell = |done: usize, total: usize| {
            let pct = if total == 0 { 100 } else { (done * 100 / total).min(100) };
            let shown = self.live.lock().unwrap().get(id).and_then(|l| l.rekey_pct);
            if shown != Some(pct) {
                self.set_live(id, |l| {
                    l.rekey_pct = Some(pct);
                    l.busy = format!("Verschlüsselt neu … {pct} %");
                });
            }
        };
        tell(0, 1);
        // Given up before the switch: nothing was switched, nothing old is deleted; the copies
        // are garbage the clean-up takes.
        let give_up = |why: &str| -> Error {
            self.update(id, |a| a.rekey = None);
            let _ = std::fs::remove_file(&path);
            let _ = repo::drop_staged(&*backend, &p.vault);
            self.set_live(id, |l| l.rekey_pct = None);
            Error::Invalid(why.to_string())
        };
        let Some(vf) = repo::probe(&*backend)? else { return Err(give_up("Der n0te-Speicher in dieser Cloud wurde gelöscht; der Schutz ist nicht eingeschaltet")) };
        if !(vf.id == p.vault && vf.matches(&new)) {
            if vf.id != p.old_vault || !vf.matches(&old) {
                return Err(give_up("Der n0te-Speicher wurde inzwischen auf einem anderen Gerät geändert; der Schutz ist nicht eingeschaltet"));
            }
            rk.copy(&mut tell, &go)?;
            rk.switch(&vf, &p.code, now, &mut tell, &go)?;
        }
        // vault.json names the new key: this device follows it at once (stopped from here on,
        // attach and this job go on with the new key).
        self.update(id, |a| {
            a.vault = p.vault.clone();
            a.key = p.key.clone();
            a.recovery = p.code.clone();
            a.recovery_unconfirmed = !p.code_seen;
            if let Some(r) = a.rekey.as_mut() {
                r.switched = true;
            }
        });
        self.note_protected(id, true);
        let map = rk.finish(&mut tell, &|| true)?;
        // This device's memory of the old vault goes over to the new one (also when it went on
        // after a restart): nothing is uploaded again.
        let vaults = self.root.join("cloud").join("vaults");
        repo::carry_over_file(&vaults, &p.old_vault, &p.vault, &map);
        let _ = std::fs::remove_file(vaults.join(format!("{}.json", repo::safe_device(&p.old_vault))));
        self.repos.lock().unwrap().remove(id);
        self.update(id, |a| a.rekey = None);
        self.set_live(id, |l| l.rekey_pct = None);
        // Own devices get the new key (and code) now; others ask for the code.
        self.opened(id, backend, new, &p.vault, true)?;
        Ok("Schutz eingeschaltet: alles in dieser Cloud ist mit einem neuen Schlüssel verschlüsselt. Kopien im Papierkorb oder Versionsverlauf des Anbieters können noch eine Weile mit dem alten lesbar sein.".into())
    }

    /// The due work of every account at `now`.
    pub fn tick(&self, now: u64) {
        let s = self.settings.lock().unwrap().clone();
        if s.paused || (s.wifi_only && self.metered.load(Ordering::Relaxed)) {
            return;
        }
        for acc in &s.accounts {
            if acc.setup {
                continue;
            }
            let Some(repo) = self.repo(&acc.id) else { continue };
            let live = self.live.lock().unwrap().get(&acc.id).cloned().unwrap_or_default();
            if now < live.retry_at {
                continue;
            }
            // Protection being switched on: that first (nothing else meanwhile), again after an
            // error or a restart.
            if acc.rekey.as_ref().is_some_and(|p| p.confirmed) {
                self.run_job(Job::Rekey(acc.id.clone()), now);
                continue;
            }
            let generation = self.change_gen.load(Ordering::Relaxed);
            let r = (|| -> Result<bool> {
                let mut did = false;
                let changed_at = self.changed_at.load(Ordering::Relaxed);
                let due_push = !live.pushed_once || (live.pushed_gen < generation && now.saturating_sub(changed_at) >= s.push_after_s);
                let writes = !acc.pending_backup.is_empty()
                    || ((acc.sync || acc.backup) && due_push)
                    || (acc.backup && now.saturating_sub(acc.last_backup) >= acc.every_h.max(1) as u64 * 3600)
                    || (now.saturating_sub(acc.last_gc) >= 86_400 && acc.last_backup > 0)
                    || self.whole_due(acc, &live, now);
                // Before writing anything (and every half hour): is the vault still the one this
                // device writes to? (Protection switched on elsewhere, a wipe, a new vault: never
                // go on writing with the old key.)
                if (writes || now.saturating_sub(live.last_probe) >= 1800) && !self.vault_unchanged(acc, &repo, now)? {
                    return Ok(false);
                }
                // The backup before an update: first, kept 30 days whatever the retention says.
                if !acc.pending_backup.is_empty() {
                    self.set_live(&acc.id, |l| l.busy = "Sichert den Stand vor dem Update …".into());
                    repo.backup_kept(&self.lib, &acc.pending_backup, false, acc.blobs, now, now + 30 * 86_400)?;
                    self.update(&acc.id, |a| {
                        a.pending_backup.clear();
                        a.last_backup = now;
                    });
                    did = true;
                }
                // Uploading also serves backups (they freeze the heads), so it runs for either.
                if (acc.sync || acc.backup) && due_push {
                    self.set_live(&acc.id, |l| l.busy = "Lädt hoch …".into());
                    self.push(&repo, acc, now)?;
                    self.set_live(&acc.id, |l| {
                        l.pushed_gen = generation;
                        l.pushed_once = true;
                    });
                    self.update(&acc.id, |a| a.last_push = now);
                    did = true;
                }
                let whole = self.whole_due(acc, &live, now);
                if acc.sync && now.saturating_sub(acc.last_pull) >= s.pull_every_s {
                    self.set_live(&acc.id, |l| l.busy = "Holt Änderungen …".into());
                    let rep = repo.pull(&self.lib, acc.blobs)?;
                    self.update(&acc.id, |a| a.last_pull = now);
                    if !rep.changed.is_empty() {
                        self.emit(CloudEvent::Changed(rep.changed));
                    }
                    if let Some(e) = rep.errors.first() {
                        n0te_platform::diag::error("cloud", e);
                    }
                    did = true;
                }
                if acc.backup && now.saturating_sub(acc.last_backup) >= acc.every_h.max(1) as u64 * 3600 {
                    self.set_live(&acc.id, |l| l.busy = "Sichert …".into());
                    repo.backup(&self.lib, "", false, acc.blobs, now)?;
                    self.update(&acc.id, |a| a.last_backup = now);
                    repo.thin(&acc.retention, now)?;
                    did = true;
                }
                if now.saturating_sub(acc.last_gc) >= 86_400 && acc.last_backup > 0 {
                    self.set_live(&acc.id, |l| l.busy = "Räumt auf …".into());
                    if let Err(e) = repo.gc(now, repo::GC_GRACE) {
                        n0te_platform::diag::error("cloud", format!("Aufräumen: {e}"));
                    }
                    self.update(&acc.id, |a| a.last_gc = now);
                    if let Ok(q) = repo.backend().quota() {
                        self.set_live(&acc.id, |l| l.quota = q);
                    }
                    did = true;
                }
                // Last: the first time it may take long. (An error here holds nothing else up.)
                if whole {
                    let _ = self.save_whole(acc, &repo, now, false);
                    did = true;
                }
                Ok(did)
            })();
            match r {
                Ok(true) => self.set_live(&acc.id, |l| {
                    l.busy.clear();
                    l.state = "ok".into();
                    l.message.clear();
                    l.failures = 0;
                }),
                Ok(false) => {}
                Err(e) => self.fail(&acc.id, &e, now),
            }
        }
    }

    /// Uploads the notebooks. The cloud is full: older states of the device make room for them.
    fn push(&self, repo: &Repo, acc: &Account, now: u64) -> Result<()> {
        match repo.push(&self.lib, acc.blobs, now) {
            Err(Error::Full(_)) if repo.drop_older().unwrap_or(false) => repo.push(&self.lib, acc.blobs, now),
            r => r,
        }?;
        Ok(())
    }

    // --- everything else of this device ----------------------------------------------------

    /// Once an hour, and soon again while the first upload isn't through.
    fn whole_due(&self, acc: &Account, live: &Live, now: u64) -> bool {
        acc.whole && (acc.sync || acc.backup) && now.saturating_sub(acc.last_whole) >= 3600 && (live.whole_error.is_empty() || now.saturating_sub(live.whole_try) >= 900) && repo::whole::read_setup(&self.root).is_some()
    }

    /// `all`: to the end (the user asked for it); else it makes room for notebooks now and then.
    fn save_whole(&self, acc: &Account, repo: &Repo, now: u64, all: bool) -> Result<()> {
        let Some(setup) = repo::whole::read_setup(&self.root).filter(|_| acc.whole) else { return Ok(()) };
        self.set_live(&acc.id, |l| {
            l.busy = "Sichert Geräte, Freunde und alles andere …".into();
            l.whole_try = now;
        });
        let began = std::time::Instant::now();
        let go = || {
            let s = self.settings.lock().unwrap();
            let held = s.paused || (s.wifi_only && self.metered.load(Ordering::Relaxed)) || !s.accounts.iter().any(|a| a.id == acc.id && a.whole);
            !held && (all || began.elapsed().as_secs() < 60)
        };
        match repo.push_whole(&self.lib, &setup, acc.blobs, now, &go) {
            Ok(_) => {
                self.set_live(&acc.id, |l| l.whole_error.clear());
                self.update(&acc.id, |a| a.last_whole = now);
                Ok(())
            }
            // It goes on where it stopped.
            Err(Error::Cancelled) => Ok(()),
            Err(e) => {
                n0te_platform::diag::error("cloud", format!("Gerät sichern: {e}"));
                self.set_live(&acc.id, |l| l.whole_error = e.to_string());
                Err(e)
            }
        }
    }

    // --- accounts ------------------------------------------------------------------------

    fn new_id(&self, kind: Kind) -> String {
        let s = self.settings.lock().unwrap();
        (1..).map(|n| format!("{}-{n}", kind.as_str())).find(|id| !s.accounts.iter().any(|a| &a.id == id)).expect("an id")
    }

    /// Starts signing in to Google or Microsoft; returns the page to open. The sign-in finishes
    /// on its own thread (see the status's `login`).
    /// `setup`: at the app's first start (see `Account::setup`).
    pub fn connect(&self, kind: Kind, setup: bool) -> Result<String> {
        let p = oauth::provider(kind).ok_or_else(|| Error::NotConfigured(format!("{} ist in dieser n0te-Version noch nicht eingerichtet (Client-ID fehlt, siehe docs/cloud.md)", kind.label())))?;
        if let Some(old) = self.login.lock().unwrap().take() {
            old.cancel.store(true, Ordering::Relaxed);
        }
        let pending = oauth::begin(p)?;
        let url = pending.url.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        *self.login.lock().unwrap() = Some(Login { kind, url: url.clone(), cancel: cancel.clone(), error: String::new() });
        let me = self.arc();
        std::thread::Builder::new().name("n0te-cloud-login".into()).spawn(move || {
            let r = pending.wait(Duration::from_secs(900), &cancel).and_then(|tok| me.add_account(kind, tok, setup));
            // The lock only while the sign-in's state changes (never while telling anyone).
            let attach = {
                let mut login = me.login.lock().unwrap();
                let current = login.as_ref().is_some_and(|l| Arc::ptr_eq(&l.cancel, &cancel));
                match r {
                    Ok(id) => {
                        if current {
                            *login = None;
                        }
                        Some(id)
                    }
                    Err(Error::Cancelled) => {
                        if current {
                            *login = None;
                        }
                        None
                    }
                    Err(e) => {
                        if current && let Some(l) = login.as_mut() {
                            l.error = e.to_string();
                        }
                        n0te_platform::diag::error("cloud", format!("Anmeldung: {e}"));
                        None
                    }
                }
            };
            if let Some(id) = attach {
                *me.result.lock().unwrap() = format!("Verbunden mit {}", kind.label());
                me.queue(Job::Attach { id, share: true });
            }
            me.emit(CloudEvent::Status);
        })?;
        self.emit(CloudEvent::Status);
        Ok(url)
    }

    fn add_account(&self, kind: Kind, tok: Token, setup: bool) -> Result<String> {
        let label = if tok.email.is_empty() { kind.label().to_string() } else { tok.email.clone() };
        let existing = self.settings.lock().unwrap().accounts.iter().find(|a| a.kind == kind && a.label == label).map(|a| a.id.clone());
        let id = match existing {
            Some(id) => {
                self.update(&id, |a| a.token = Some(tok));
                id
            }
            None => {
                let id = self.new_id(kind);
                let mut a = Account::new(id.clone(), kind, label);
                a.token = Some(tok);
                a.setup = setup;
                a.suggest_code = true;
                self.settings.lock().unwrap().accounts.push(a);
                self.save();
                id
            }
        };
        self.set_live(&id, |l| {
            l.state = "connecting".into();
            l.message = "Verbindet …".into();
        });
        Ok(id)
    }

    /// Connects a folder (iCloud Drive on the iPad; on a computer any folder). Opens or makes
    /// the vault in it on the worker. On a computer n0te keeps its files in a folder "n0te"
    /// inside the chosen one (see [`vault_folder`]); relative paths are refused.
    pub fn connect_folder(&self, path: &str, bookmark: &str, label: &str) -> Result<String> {
        if path.trim().is_empty() {
            return Err(Error::Invalid("kein Ordner gewählt".into()));
        }
        let chosen = PathBuf::from(path.trim());
        let chosen_s = chosen.to_string_lossy().into_owned();
        // The iPad's folder comes with a bookmark scoped to it: taken as it is.
        let (p, label) = if bookmark.is_empty() {
            if !chosen.is_absolute() {
                return Err(Error::Invalid(format!("Bitte einen vollständigen Ordnerpfad angeben (z. B. über „Ordner wählen …“), nicht {path:?}")));
            }
            let p = vault_folder(&chosen);
            std::fs::create_dir_all(&p)?;
            let name = |q: &Path| q.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| q.display().to_string());
            let shown = if p == chosen { name(&p) } else { format!("{} › n0te", name(&chosen)) };
            (p, if label.is_empty() { shown } else { label.to_string() })
        } else {
            let shown = chosen.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string());
            (chosen, if label.is_empty() { shown } else { label.to_string() })
        };
        let path: &str = &p.to_string_lossy();
        let existing = self.settings.lock().unwrap().accounts.iter().find(|a| a.kind == Kind::Folder && (a.path == path || a.path == chosen_s || (!a.chosen.is_empty() && a.chosen == chosen_s))).map(|a| a.id.clone());
        let id = match existing {
            Some(id) => {
                self.update(&id, |a| a.bookmark = bookmark.to_string());
                id
            }
            None => {
                let id = self.new_id(Kind::Folder);
                let mut a = Account::new(id.clone(), Kind::Folder, label);
                a.path = path.to_string();
                // Attaching settles where the vault is (folder_vault), on every device alike.
                a.chosen = chosen_s;
                a.bookmark = bookmark.to_string();
                a.suggest_code = true;
                self.settings.lock().unwrap().accounts.push(a);
                self.save();
                id
            }
        };
        self.set_live(&id, |l| {
            l.state = "connecting".into();
            l.message = "Verbindet …".into();
        });
        self.queue(Job::Attach { id: id.clone(), share: false });
        Ok(id)
    }

    /// Removes an account from this device (its data in the cloud stays).
    pub fn disconnect(&self, id: &str) -> Result<()> {
        let acc = self.account(id)?;
        self.settings.lock().unwrap().accounts.retain(|a| a.id != id);
        self.save();
        self.repos.lock().unwrap().remove(id);
        self.live.lock().unwrap().remove(id);
        let _ = std::fs::remove_file(self.rekey_path(id));
        if !acc.vault.is_empty() && !self.settings.lock().unwrap().accounts.iter().any(|a| a.vault == acc.vault) {
            let _ = std::fs::remove_file(self.root.join("cloud").join("vaults").join(format!("{}.json", repo::safe_device(&acc.vault))));
        }
        self.emit(CloudEvent::Status);
        Ok(())
    }

    /// Opens a protected vault with its recovery code.
    pub fn unlock(&self, id: &str, code: &str) -> Result<()> {
        let acc = self.account(id)?;
        let backend = self.backend(&acc)?;
        let vf = repo::probe(&*backend)?.ok_or_else(|| Error::Invalid("In dieser Cloud ist noch kein n0te-Speicher".into()))?;
        let key = vf.unlock(code)?;
        self.update(id, |a| {
            a.vault = vf.id.clone();
            a.key = key.to_b64();
            a.recovery = crate::crypto::parse_recovery_code(code).map(|_| code.trim().to_uppercase()).unwrap_or_default();
            a.recovery_unconfirmed = false;
        });
        self.attach(id, true)
    }

    /// The accounts to hand to another of the user's devices (`only`: just one).
    pub fn share_payload(&self, only: Option<&str>) -> Vec<u8> {
        let s = self.settings.lock().unwrap();
        let list: Vec<Shared> = s
            .accounts
            .iter()
            // Only accounts whose vault is open here: one still connecting would make a second
            // device race this one to create the vault.
            .filter(|a| a.kind != Kind::Folder && only.is_none_or(|o| o == a.id) && !a.key.is_empty() && !a.vault.is_empty())
            .map(|a| Shared {
                kind: a.kind,
                label: a.label.clone(),
                token: a.token.clone(),
                vault: a.vault.clone(),
                key: a.key.clone(),
                recovery: a.recovery.clone(),
                sync: a.sync,
                backup: a.backup,
                every_h: a.every_h,
                retention: a.retention,
                blobs: a.blobs,
            })
            .collect();
        serde_json::to_vec(&list).expect("serializable")
    }

    /// The accounts to hand to a device that just came online, if sharing is on and there is
    /// something to share.
    pub fn shareable(&self) -> Option<Vec<u8>> {
        let s = self.settings.lock().unwrap();
        if !s.share_accounts || !s.accounts.iter().any(|a| a.kind != Kind::Folder && !a.key.is_empty() && !a.vault.is_empty()) {
            return None;
        }
        drop(s);
        Some(self.share_payload(None))
    }

    /// Accounts another of the user's devices handed over. Returns how many were new or
    /// brought something this device lacked.
    pub fn receive_share(&self, from: &str, bytes: &[u8]) -> Result<usize> {
        if !self.settings.lock().unwrap().share_accounts {
            return Ok(0);
        }
        let list: Vec<Shared> = serde_json::from_slice(bytes).map_err(|e| Error::Protocol(e.to_string()))?;
        let mut n = 0;
        for sh in list {
            if sh.kind == Kind::Folder {
                continue;
            }
            let existing = self.settings.lock().unwrap().accounts.iter().find(|a| a.kind == sh.kind && a.label == sh.label).cloned();
            match existing {
                Some(a) => {
                    let state = self.live.lock().unwrap().get(&a.id).map(|l| l.state.clone()).unwrap_or_default();
                    let wants_key = a.key.is_empty() && !sh.key.is_empty() && (a.vault.is_empty() || a.vault == sh.vault);
                    let wants_token = sh.token.is_some() && (a.token.is_none() || state == "login");
                    // Another key or code than this device's (protection switched on there, or a
                    // newer code; or that device is the one behind): kept as an offer, taken by
                    // attach only if vault.json names it. Not counted: nothing changed yet.
                    let offer = Offer { vault: sh.vault.clone(), key: sh.key.clone(), recovery: sh.recovery.clone() };
                    let differs = sh.key != a.key || sh.vault != a.vault || (!sh.recovery.is_empty() && sh.recovery != a.recovery);
                    if !wants_key && !sh.key.is_empty() && differs && a.offer.as_ref() != Some(&offer) {
                        self.update(&a.id, |x| x.offer = Some(offer));
                        self.queue(Job::Attach { id: a.id.clone(), share: false });
                    }
                    if wants_key || wants_token {
                        self.update(&a.id, |x| {
                            if wants_key {
                                x.vault = sh.vault.clone();
                                x.key = sh.key.clone();
                                if x.recovery.is_empty() {
                                    x.recovery = sh.recovery.clone();
                                }
                            }
                            if wants_token {
                                x.token = sh.token.clone();
                            }
                        });
                        self.queue(Job::Attach { id: a.id.clone(), share: false });
                        n += 1;
                    }
                }
                None => {
                    let id = self.new_id(sh.kind);
                    let mut a = Account::new(id.clone(), sh.kind, sh.label.clone());
                    a.token = sh.token;
                    a.vault = sh.vault;
                    a.key = sh.key;
                    a.recovery = sh.recovery;
                    a.sync = sh.sync;
                    a.backup = sh.backup;
                    a.every_h = sh.every_h;
                    a.retention = sh.retention;
                    a.blobs = sh.blobs;
                    a.shared_from = from.to_string();
                    self.settings.lock().unwrap().accounts.push(a);
                    self.save();
                    self.queue(Job::Attach { id, share: false });
                    n += 1;
                }
            }
        }
        if n > 0 {
            n0te_platform::diag::log("cloud", format!("{n} Konten von {from} übernommen"));
            *self.result.lock().unwrap() = format!("Cloud-Konto von {from} übernommen");
            self.emit(CloudEvent::Status);
        }
        Ok(n)
    }

    // --- commands --------------------------------------------------------------------------

    /// Everything the settings screen shows.
    pub fn status(&self) -> Value {
        let s = self.settings.lock().unwrap().clone();
        let live = self.live.lock().unwrap().clone();
        let config_at = repo::read_config(&self.root).map_or(0, |c| c.at);
        let accounts: Vec<Value> = s
            .accounts
            .iter()
            .map(|a| {
                let l = live.get(&a.id).cloned().unwrap_or_default();
                let state = if l.state.is_empty() { if self.repo(&a.id).is_some() { "ok".to_string() } else { "connecting".to_string() } } else { l.state.clone() };
                json!({
                    "id": a.id,
                    "kind": a.kind.as_str(),
                    "provider": a.kind.label(),
                    "label": a.label,
                    "path": a.path,
                    "state": if !l.busy.is_empty() && state == "ok" { "busy".to_string() } else { state },
                    "message": l.message,
                    "busy": l.busy,
                    "sync": a.sync,
                    "backup": a.backup,
                    "every_h": a.every_h,
                    "retention": a.retention.name(),
                    "blobs": a.blobs,
                    "backup_on_update": a.backup_on_update,
                    "last_push": a.last_push,
                    "last_pull": a.last_pull,
                    "last_backup": a.last_backup,
                    "next_backup": if a.backup && a.last_backup > 0 { a.last_backup + a.every_h.max(1) as u64 * 3600 } else { 0 },
                    "quota": l.quota.map(|q| json!({"used": q.used, "total": q.total})),
                    // As vault.json says (read when attaching and every half hour); before that
                    // read, this device's own idea.
                    "protected": l.protected.unwrap_or(!a.recovery.is_empty() || (a.key.is_empty() && !a.vault.is_empty())),
                    "recovery_unconfirmed": a.recovery_unconfirmed,
                    // Connected here just now, and whoever has the account can read it: the app
                    // offers the recovery code, once ("code-later" or switching it on ends it).
                    "suggest_code": a.suggest_code && !a.setup && l.protected == Some(false) && a.rekey.is_none(),
                    // Switching protection on: "confirm" (the new code is shown, waiting for the
                    // user to have saved it), "running" (sealing everything again), else "".
                    "protecting": match &a.rekey {
                        Some(p) if p.confirmed => "running",
                        Some(_) => "confirm",
                        None => "",
                    },
                    "shared_from": a.shared_from,
                    "setup": a.setup,
                    "whole": a.whole,
                    // Zero: not all of it is there yet.
                    "last_whole": a.last_whole,
                    "whole_error": l.whole_error,
                    // Everything is fetched: the app starts again and it takes its place.
                    "restart": a.setup && repo::whole::waiting(&self.root),
                    // Up to date in the cloud once `last_push` is no older.
                    "config_at": config_at,
                })
            })
            .collect();
        let login = self.login.lock().unwrap().as_ref().map(|l| json!({"kind": l.kind.as_str(), "url": l.url, "error": l.error}));
        json!({
            "accounts": accounts,
            "providers": {
                "google": oauth::provider(Kind::Google).is_some(),
                "onedrive": oauth::provider(Kind::OneDrive).is_some(),
                "folder": true,
            },
            "settings": {
                "pull_every_s": s.pull_every_s,
                "push_after_s": s.push_after_s,
                "share_accounts": s.share_accounts,
                "wifi_only": s.wifi_only,
                "paused": s.paused,
            },
            "metered": self.metered.load(Ordering::Relaxed),
            "login": login,
            "result": self.result.lock().unwrap().clone(),
            "device": self.name,
        })
    }

    /// Runs a command from an app: `args[0]` names it. Answers JSON.
    pub fn command(&self, args: &[String]) -> Result<Value> {
        let a = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
        let shown = match a(0) {
            "unlock" => "unlock …".to_string(),
            "config" => format!("config {} ({} B)", a(1), a(2).len()),
            // A folder's bookmark is a key to it: only the path goes in.
            "connect" => args.iter().take(3).cloned().collect::<Vec<_>>().join(" "),
            _ => args.join(" "),
        };
        n0te_platform::diag::log("cloud", format!("Befehl: {shown}"));
        let done = || Ok(json!({"ok": true}));
        match a(0) {
            "" | "status" => Ok(self.status()),
            "connect" => {
                let kind = Kind::parse(a(1)).ok_or_else(|| Error::Invalid(format!("unbekannter Anbieter {:?}", a(1))))?;
                if kind == Kind::Folder {
                    let id = self.connect_folder(a(2), a(3), a(4))?;
                    return Ok(json!({"id": id}));
                }
                Ok(json!({"url": self.connect(kind, a(2) == "setup")?}))
            }
            // The app's configuration, whenever it changed: goes up with the next upload.
            "config" => {
                if a(1).is_empty() {
                    return Err(Error::Invalid("config: welche App?".into()));
                }
                let changed = repo::write_config(&self.root, a(1), a(2), now_secs())?;
                if changed {
                    self.note_change();
                }
                Ok(json!({"changed": changed}))
            }
            // What the app has beside the library ([`repo::whole::Setup`]): with it everything of
            // this device goes up.
            "whole" => {
                let s: repo::whole::Setup = serde_json::from_str(a(1)).map_err(|e| Error::Invalid(format!("whole: {e}")))?;
                if repo::whole::read_setup(&self.root).as_ref() != Some(&s) {
                    repo::whole::write_setup(&self.root, &s)?;
                    self.wake.notify_all();
                }
                done()
            }
            // What a new device could load; a device's configuration (now, or from a backup).
            "overview" => {
                let repo = self.repo(a(1)).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                Ok(serde_json::to_value(repo.overview()?).expect("serializable"))
            }
            "config-get" => {
                let repo = self.repo(a(1)).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                let c = repo.config_of(a(2), Some(a(3)).filter(|f| !f.is_empty()))?;
                Ok(serde_json::to_value(c).expect("serializable"))
            }
            // The recovery code was offered, and the user doesn't want it now.
            "code-later" => {
                self.account(a(1))?;
                self.update(a(1), |x| x.suggest_code = false);
                self.emit(CloudEvent::Status);
                done()
            }
            // Opening the account failed (no network): again.
            "retry" => {
                self.account(a(1))?;
                self.set_live(a(1), |l| {
                    l.state = "connecting".into();
                    l.message.clear();
                });
                self.queue(Job::Attach { id: a(1).to_string(), share: true });
                Ok(json!({"queued": true}))
            }
            // The first start's choice: the notebooks too (on) or not (off).
            // "rest": on with what came; syncing goes on asking for what didn't.
            "setup" => {
                self.account(a(1))?;
                if a(2) == "rest" {
                    repo::whole::forget(&self.root);
                    self.update(a(1), |x| {
                        x.setup = false;
                        x.sync = true;
                    });
                    self.set_live(a(1), |l| l.retry_at = 0);
                    self.wake.notify_all();
                    return done();
                }
                let files = on(a(2))?;
                self.set_live(a(1), |l| {
                    l.busy = "Bereitet vor …".into();
                    // An earlier try's error is over.
                    if l.state == "error" {
                        l.state = "ok".into();
                        l.message.clear();
                    }
                });
                let whole = Some(a(3)).filter(|d| !d.is_empty()).map(String::from);
                if whole.is_some() && !files {
                    return Err(Error::Invalid("Ein Gerät lässt sich nur zusammen mit den Notizbüchern ersetzen".into()));
                }
                let at = match a(4) {
                    "" => None,
                    t => Some(t.parse().map_err(|_| Error::Invalid(format!("Stand: {t}")))?),
                };
                self.queue(Job::Setup { id: a(1).to_string(), files, whole, at });
                Ok(json!({"queued": true}))
            }
            "cancel-login" => {
                if let Some(l) = self.login.lock().unwrap().take() {
                    l.cancel.store(true, Ordering::Relaxed);
                }
                self.emit(CloudEvent::Status);
                done()
            }
            "disconnect" => {
                self.disconnect(a(1))?;
                done()
            }
            "set" => {
                let (id, key, v) = (a(1), a(2), a(3));
                self.account(id)?;
                let mut err = None;
                self.update(id, |acc| {
                    let r = (|| -> Result<()> {
                        match key {
                            "sync" => acc.sync = on(v)?,
                            "backup" => acc.backup = on(v)?,
                            "blobs" => acc.blobs = on(v)?,
                            "backup_on_update" => acc.backup_on_update = on(v)?,
                            "whole" => {
                                acc.whole = on(v)?;
                                acc.last_whole = 0;
                            }
                            "every_h" => acc.every_h = v.parse::<u32>().ok().filter(|h| (1..=24 * 31).contains(h)).ok_or_else(|| Error::Invalid(format!("Stunden: {v}")))?,
                            "retention" => acc.retention = Retention::preset(v).ok_or_else(|| Error::Invalid(format!("Aufbewahrung: {v}")))?,
                            _ => return Err(Error::Invalid(format!("unbekannte Einstellung {key}"))),
                        }
                        Ok(())
                    })();
                    err = r.err();
                });
                if let Some(e) = err {
                    return Err(e);
                }
                // Not wanted there any more: what is there goes.
                if key == "whole" && v == "off"
                    && let Some(repo) = self.repo(id)
                {
                    repo.drop_whole()?;
                }
                self.emit(CloudEvent::Status);
                self.wake.notify_all();
                done()
            }
            "set-global" => {
                let (key, v) = (a(1), a(2));
                if key == "metered" {
                    self.set_metered(on(v)?);
                    self.wake.notify_all();
                    return done();
                }
                {
                    let mut s = self.settings.lock().unwrap();
                    match key {
                        "share_accounts" => s.share_accounts = on(v)?,
                        "wifi_only" => s.wifi_only = on(v)?,
                        "paused" => s.paused = on(v)?,
                        "pull_every_s" => s.pull_every_s = v.parse::<u64>().ok().filter(|n| (15..=86_400).contains(n)).ok_or_else(|| Error::Invalid(format!("Sekunden: {v}")))?,
                        "push_after_s" => s.push_after_s = v.parse::<u64>().ok().filter(|n| *n <= 3600).ok_or_else(|| Error::Invalid(format!("Sekunden: {v}")))?,
                        _ => return Err(Error::Invalid(format!("unbekannte Einstellung {key}"))),
                    }
                }
                self.save();
                self.emit(CloudEvent::Status);
                self.wake.notify_all();
                done()
            }
            // Protection with a recovery code. On takes two steps with the user's consent:
            // `prepare` makes the new key and code (shown), `on` (the code is saved) seals
            // everything again with it in the background; `cancel` drops a prepared one. Off
            // keeps the key (asked first in the apps). `on` without `prepare` (an older app): both
            // at once, the code still to be confirmed afterwards.
            "protect" => {
                let id = a(1);
                let acc = self.account(id)?;
                let running = acc.rekey.as_ref().is_some_and(|p| p.confirmed);
                match a(2) {
                    "prepare" | "on" | "an" | "1" | "true" => {
                        if running {
                            return Ok(json!({"queued": true}));
                        }
                        let repo = self.repo(id).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                        let step = a(2) == "prepare";
                        let pending = match acc.rekey.clone() {
                            Some(p) => p,
                            None => PendingKey {
                                key: Key::generate().to_b64(),
                                code: crate::crypto::new_recovery_code(),
                                vault: crate::crypto::random_token(9),
                                old_key: acc.key.clone(),
                                old_vault: repo.vault.clone(),
                                confirmed: false,
                                code_seen: false,
                                switched: false,
                            },
                        };
                        let code = pending.code.clone();
                        self.update(id, |x| {
                            let mut p = pending;
                            if !step {
                                p.code_seen = x.rekey.is_some();
                                p.confirmed = true;
                            }
                            x.rekey = Some(p);
                            x.suggest_code = false;
                        });
                        if !step {
                            self.queue(Job::Rekey(id.to_string()));
                        }
                        self.emit(CloudEvent::Status);
                        Ok(json!({"code": code}))
                    }
                    "cancel" => {
                        // Before the switch it stops (the job notices); after it, it must finish.
                        if acc.rekey.as_ref().is_some_and(|p| p.switched) {
                            return Err(Error::Invalid("Der Schutz ist schon eingeschaltet; n0te räumt nur noch auf".into()));
                        }
                        self.update(id, |x| x.rekey = None);
                        let _ = std::fs::remove_file(self.rekey_path(id));
                        self.set_live(id, |l| l.rekey_pct = None);
                        self.emit(CloudEvent::Status);
                        done()
                    }
                    "off" | "aus" | "0" | "false" => {
                        if acc.rekey.as_ref().is_some_and(|p| p.switched) {
                            return Err(Error::Invalid("Der Schutz wird gerade eingeschaltet; danach lässt er sich wieder ausschalten".into()));
                        }
                        // Not switched yet: the vault is as it was; the re-key just stops.
                        if running {
                            let _ = std::fs::remove_file(self.rekey_path(id));
                        }
                        let repo = self.repo(id).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                        let key = Key::from_b64(&acc.key)?;
                        // pkg F3: what a test version may have left in it goes first.
                        side::clear(&**repo.backend())?;
                        repo::set_protection(&**repo.backend(), &key, false)?;
                        self.update(id, |x| {
                            x.recovery.clear();
                            x.recovery_unconfirmed = false;
                            x.rekey = None;
                        });
                        self.note_protected(id, false);
                        self.emit(CloudEvent::Status);
                        Ok(json!({"code": null}))
                    }
                    v => Err(Error::Invalid(format!("an/aus erwartet, nicht {v:?}"))),
                }
            }
            "recovery-code" => {
                let acc = self.account(a(1))?;
                // Protection on its way: the new code (shown before it is used).
                if let Some(p) = acc.rekey.as_ref().filter(|p| !p.switched) {
                    return Ok(json!({"code": p.code, "pending": true}));
                }
                if acc.recovery.is_empty() {
                    return Ok(json!({"code": ""}));
                }
                // Only a code that still opens the vault (another device may have switched
                // protection off, or on with a new key). Offline: the one this device knows.
                match self.backend(&acc).and_then(|b| repo::probe(&*b)) {
                    Ok(Some(vf)) if !(vf.protected() && vf.unlock(&acc.recovery).is_ok()) => {
                        self.update(a(1), |x| {
                            x.recovery.clear();
                            x.recovery_unconfirmed = false;
                        });
                        self.note_protected(a(1), vf.protected());
                        self.emit(CloudEvent::Status);
                        Ok(json!({"code": ""}))
                    }
                    _ => Ok(json!({"code": acc.recovery})),
                }
            }
            "confirm-code" => {
                self.account(a(1))?;
                self.update(a(1), |x| x.recovery_unconfirmed = false);
                self.emit(CloudEvent::Status);
                done()
            }
            "unlock" => {
                self.unlock(a(1), a(2))?;
                done()
            }
            "sync-now" => {
                let ids: Vec<String> = if a(1).is_empty() { self.settings.lock().unwrap().accounts.iter().map(|x| x.id.clone()).collect() } else { vec![a(1).to_string()] };
                for id in ids {
                    self.queue(Job::SyncNow(id));
                }
                Ok(json!({"queued": true}))
            }
            "backup-now" => {
                self.account(a(1))?;
                let label = if args.len() > 2 { args[2..].join(" ") } else { String::new() };
                self.queue(Job::Backup { id: a(1).to_string(), label, manual: true });
                Ok(json!({"queued": true}))
            }
            "gc" => {
                self.account(a(1))?;
                self.queue(Job::Gc(a(1).to_string()));
                Ok(json!({"queued": true}))
            }
            "backups" => {
                let repo = self.repo(a(1)).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                Ok(json!({"backups": repo.backups()?}))
            }
            "restore" => {
                self.account(a(1))?;
                let mode = RestoreMode::parse(a(4)).ok_or_else(|| Error::Invalid(format!("Art: {:?} (copy, merge, revert)", a(4))))?;
                let notebook = match a(3) {
                    "" | "*" => None,
                    n => Some(n.to_string()),
                };
                self.queue(Job::Restore { id: a(1).to_string(), file: a(2).to_string(), notebook, mode });
                Ok(json!({"queued": true}))
            }
            "delete-backup" => {
                let repo = self.repo(a(1)).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                repo.delete_backup(a(2))?;
                self.emit(CloudEvent::Status);
                done()
            }
            "devices" => {
                let repo = self.repo(a(1)).ok_or_else(|| Error::Invalid("Konto nicht bereit".into()))?;
                let list: Vec<Value> = repo.devices()?.into_iter().map(|(id, name, at, app)| json!({"id": id, "name": name, "at": at, "app": app, "me": id == repo.device()})).collect();
                Ok(json!({"devices": list, "usage": repo.usage().unwrap_or(0)}))
            }
            "wipe" => {
                // Everything n0te keeps in this account, then the account itself.
                let acc = self.account(a(1))?;
                // A re-key running stops (it is no longer wanted once the account is gone).
                self.update(a(1), |x| x.rekey = None);
                let backend = self.backend(&acc)?;
                for dir in ["objects", "devices", "backups", repo::whole::DIR, side::DIR, repo::REKEY_DIR] {
                    for e in backend.list(dir)? {
                        backend.delete(&format!("{dir}/{}", e.name))?;
                    }
                }
                backend.delete("vault.json")?;
                self.disconnect(a(1))?;
                done()
            }
            other => Err(Error::Invalid(format!("unbekannter Cloud-Befehl {other:?}"))),
        }
    }
}

/// The tokens of a connected account, refreshed when they run out and kept in `cloud.json`.
struct AccountTokens {
    cloud: Weak<Cloud>,
    id: String,
    kind: Kind,
}

impl TokenSource for AccountTokens {
    fn token(&self) -> Result<String> {
        let cloud = self.cloud.upgrade().ok_or(Error::Cancelled)?;
        let tok = cloud.account(&self.id)?.token.ok_or_else(|| Error::Auth("Bitte anmelden".into()))?;
        if tok.expires > now_secs() + 30 && !tok.access.is_empty() {
            return Ok(tok.access);
        }
        let p = oauth::provider(self.kind).ok_or_else(|| Error::NotConfigured(format!("{}: Client-ID fehlt", self.kind.label())))?;
        let mut new = oauth::refresh(&p, &tok.refresh)?;
        if new.email.is_empty() {
            new.email = tok.email.clone();
        }
        if new.name.is_empty() {
            new.name = tok.name.clone();
        }
        let access = new.access.clone();
        cloud.update(&self.id, |a| a.token = Some(new));
        Ok(access)
    }

    fn invalidate(&self) {
        if let Some(c) = self.cloud.upgrade() {
            c.update(&self.id, |a| {
                if let Some(t) = a.token.as_mut() {
                    t.expires = 0;
                }
            });
        }
    }
}
