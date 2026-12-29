//! Everything of a device that is neither a notebook nor its app's configuration: the device's key
//! (who it is to paired devices, to those who share notebooks with it, to its own guests), what the
//! sync keeps (`sync/`: pairings, invitations, shared notebooks, friends and their messages), the
//! trash, when notebooks last changed, files no notebook in the cloud names (videos), and folders
//! the app adds ([`Setup`]).
//!
//! ```text
//! state/<device>.<id>   sealed: a piece of up to 8 MB; id = keyed hash of the contents
//! state/<device>.all    sealed: which files there are and where in the pieces they lie
//! ```
//!
//! In a folder of its own, not in `objects/`: the clean-up of an older n0te deletes objects it
//! doesn't know. Only the newest state is kept (backups have the notebooks and configurations of
//! earlier days). Whoever can open the vault can become this device and, with the friends' keys,
//! speak as this person.
//!
//! **Never in it: `device`, `device.sync`, `device.cloud`**, the ids this library's writers use in
//! the documents. A writer that comes back to an older state and goes on under its old id would
//! give numbers out twice, and documents would fall apart. A restored library gets new ones.
//!
//! Coming back ([`Repo::fetch_whole`], [`put_in_place`]): the files are fetched beside the library
//! while the new app runs, and take their places at its next start, before anything reads them.

use super::*;

pub const DIR: &str = "state";
const ALL: &str = "all";
const PIECE: usize = 8 << 20;
/// Files from this size on have pieces of their own, which are remembered.
const BIG: u64 = 1 << 20;
/// The library's own files, beside the app's folders.
const LIB: &str = "library";

/// What the app adds (command `whole`), in `<library>/cloud/whole.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Setup {
    /// The device's model: a new device of the same model is taken for the same one, reset.
    pub model: String,
    /// Name → folder.
    #[serde(default)]
    pub dirs: BTreeMap<String, PathBuf>,
}

fn setup_path(root: &Path) -> PathBuf {
    root.join("cloud").join("whole.json")
}

pub fn read_setup(root: &Path) -> Option<Setup> {
    std::fs::read(setup_path(root)).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

pub fn write_setup(root: &Path, s: &Setup) -> Result<()> {
    if s.dirs.keys().any(|k| k == LIB || !plain_name(k)) {
        return Err(Error::Invalid("whole: Ordnername".into()));
    }
    std::fs::create_dir_all(root.join("cloud"))?;
    Ok(n0te_core::store::write_atomic(&setup_path(root), &serde_json::to_vec(s).expect("serializable"))?)
}

fn plain_name(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('.') && !s.contains(['/', '\\', ':', '\0'])
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Part {
    o: String,
    at: usize,
    n: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Item {
    dir: String,
    /// Below the folder, with "/".
    path: String,
    size: u64,
    parts: Vec<Part>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Whole {
    format: u32,
    device: String,
    name: String,
    model: String,
    at: u64,
    files: Vec<Item>,
    /// The notebooks in its library (one that is only in its trash is not among them).
    #[serde(default)]
    notebooks: Vec<String>,
}

/// What waits for the next start.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Ready {
    dirs: BTreeMap<String, PathBuf>,
    notebooks: Vec<String>,
}

/// A device's state as listed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WholeInfo {
    pub device: String,
    pub name: String,
    pub model: String,
    pub at: u64,
    pub bytes: u64,
}

/// What this device remembers of its last upload.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Memo {
    /// The key it was sealed with.
    key: String,
    /// All files with size and time.
    stamp: String,
    big: BTreeMap<String, (String, Vec<Part>)>,
}

struct Found {
    dir: String,
    path: String,
    file: PathBuf,
    stamp: String,
    size: u64,
}

impl Found {
    fn name(&self) -> String {
        format!("{}/{}", self.dir, self.path)
    }
    /// Files that change together share pieces; one that changes leaves the other groups alone.
    fn group(&self) -> String {
        let up = self.path.rsplit_once('/').map_or("", |p| p.0);
        format!("{}/{}", self.dir, up.splitn(3, '/').take(2).collect::<Vec<_>>().join("/"))
    }
}

/// Files below `dir`, by name. `skip` sees the path below `dir`.
fn walk(dir: &Path, below: &str, name: &str, skip: &dyn Fn(&str) -> bool, out: &mut Vec<Found>) {
    let Ok(rd) = std::fs::read_dir(if below.is_empty() { dir.to_path_buf() } else { dir.join(below) }) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let Some(n) = e.file_name().to_str().map(String::from) else { continue };
        let path = if below.is_empty() { n.clone() } else { format!("{below}/{n}") };
        if !plain_name(&n) || n.ends_with(".tmp") || skip(&path) {
            continue;
        }
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            walk(dir, &path, name, skip, out);
        } else if t.is_file() {
            let file = e.path();
            if let Some(stamp) = stamp(&file) {
                let size = std::fs::metadata(&file).map_or(0, |m| m.len());
                out.push(Found { dir: name.into(), path, file, stamp, size });
            }
        }
    }
}

/// What of the library belongs to it.
fn library_file(path: &str) -> bool {
    path == "device.key" || ["sync/", "trash/", "changes/", "blobs/"].iter().any(|d| path.starts_with(d))
}

/// Locks, what is true only of this moment, what is found out again.
fn passing(path: &str) -> bool {
    matches!(path, "sync/service.lock" | "sync/synced.json" | "sync/pending-pairs.json" | "sync/friends/person/lock")
}

impl Repo {
    fn memo_path(&self) -> PathBuf {
        self.state_path.with_extension("whole")
    }

    fn found(&self, lib: &Library, setup: &Setup, blobs: bool) -> Vec<Found> {
        let mut out = Vec::new();
        // Files the notebooks in the cloud name are there already.
        let there: HashSet<String> = {
            let s = self.state.lock().unwrap();
            s.files.iter().filter(|(_, m)| s.last_refs.contains(&m.o)).filter_map(|(k, _)| k.strip_prefix("blob/").map(String::from)).collect()
        };
        let skip = |p: &str| {
            let blob = p.strip_prefix("blobs/");
            // (A folder on the way to one, too.)
            !(library_file(p) || ["sync", "trash", "changes", "blobs"].contains(&p)) || passing(p) || (p == "blobs" && !blobs) || blob.is_some_and(|b| there.contains(b) || b.len() != 64 || !b.bytes().all(|c| c.is_ascii_hexdigit()))
        };
        walk(lib.root(), "", LIB, &skip, &mut out);
        for (name, dir) in &setup.dirs {
            // (Pictures of single pages are made again, the covers only when a notebook is opened.)
            walk(dir, "", name, &|p| name == "thumbs" && p == "pages", &mut out);
        }
        out
    }

    /// Uploads this device's state if it changed; false: it was up to date. `go` false stops it
    /// ([`Error::Cancelled`]); the next time goes on with what is missing.
    pub fn push_whole(&self, lib: &Library, setup: &Setup, blobs: bool, now: u64, go: &dyn Fn() -> bool) -> Result<bool> {
        let mut memo: Memo = std::fs::read(self.memo_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if memo.key != self.key.id() {
            memo = Memo { key: self.key.id(), ..Default::default() };
        }
        let manifest = format!("{DIR}/{}.{ALL}", self.device);
        // What the sync keeps belongs together: if it changes while it is being read, once more.
        let (mut files, mut small) = (Vec::new(), HashMap::new());
        for _ in 0..5 {
            files = self.found(lib, setup, blobs);
            small.clear();
            let of = |f: &Found| f.dir == LIB && (f.path == "device.key" || f.path.starts_with("sync/")) && f.size < BIG;
            for f in files.iter().filter(|f| of(f)) {
                if let Ok(b) = std::fs::read(&f.file) {
                    small.insert(f.name(), b);
                }
            }
            let same = files.iter().filter(|f| of(f)).all(|f| stamp(&f.file).as_deref() == Some(&f.stamp));
            if same {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let mut h = blake3::Hasher::new();
        for f in &files {
            h.update(format!("{}\0{}\n", f.name(), f.stamp).as_bytes());
        }
        let mut notebooks = lib.notebook_ids()?;
        notebooks.sort();
        h.update(format!("{}\0{}\0{notebooks:?}", self.name, setup.model).as_bytes());
        let all = h.finalize().to_hex().to_string();
        if memo.stamp == all && self.backend.exists(&manifest)? {
            return Ok(false);
        }

        let mine = format!("{}.", self.device);
        let mut there: HashSet<String> = self.backend.list(DIR)?.into_iter().map(|e| e.name).filter(|n| n.starts_with(&mine)).collect();
        let had = there.clone();
        let mut items: Vec<Item> = Vec::new();
        let mut put = |data: &[u8]| -> Result<String> {
            let o = self.key.object_id(data);
            let name = format!("{mine}{o}");
            if !there.contains(&name) {
                if !go() {
                    return Err(Error::Cancelled);
                }
                self.backend.put(&format!("{DIR}/{name}"), &self.key.seal(data))?;
                there.insert(name);
            }
            Ok(o)
        };
        // Small files gather in a piece until it is full or another group begins.
        let (mut piece, mut inside, mut group) = (Vec::<u8>::new(), Vec::<usize>::new(), String::new());
        let result = (|| -> Result<()> {
            let flush = |piece: &mut Vec<u8>, inside: &mut Vec<usize>, items: &mut Vec<Item>, put: &mut dyn FnMut(&[u8]) -> Result<String>| -> Result<()> {
                if !piece.is_empty() {
                    let o = put(piece)?;
                    inside.iter().for_each(|i| items[*i].parts.iter_mut().for_each(|p| p.o = o.clone()));
                }
                piece.clear();
                inside.clear();
                Ok(())
            };
            for f in &files {
                let item = Item { dir: f.dir.clone(), path: f.path.clone(), size: 0, parts: vec![] };
                if f.size >= BIG {
                    let known = memo.big.get(&f.name()).filter(|(s, _)| *s == f.stamp).map(|(_, p)| p.clone());
                    let parts = match known {
                        Some(p) if p.iter().all(|p| had.contains(&format!("{mine}{}", p.o))) => p,
                        _ => {
                            let Ok(mut r) = std::fs::File::open(&f.file) else { continue };
                            let mut parts = Vec::new();
                            loop {
                                let mut buf = Vec::new();
                                std::io::Read::read_to_end(&mut std::io::Read::take(&mut r, PIECE as u64), &mut buf)?;
                                if buf.is_empty() {
                                    break;
                                }
                                parts.push(Part { o: put(&buf)?, at: 0, n: buf.len() });
                            }
                            memo.big.insert(f.name(), (f.stamp.clone(), parts.clone()));
                            parts
                        }
                    };
                    items.push(Item { size: parts.iter().map(|p| p.n as u64).sum(), parts, ..item });
                    continue;
                }
                // (Gone meanwhile: left out.)
                let Some(data) = small.remove(&f.name()).or_else(|| std::fs::read(&f.file).ok()) else { continue };
                if group != f.group() || piece.len() + data.len() > PIECE {
                    flush(&mut piece, &mut inside, &mut items, &mut put)?;
                    group = f.group();
                }
                let parts = if data.is_empty() { vec![] } else { vec![Part { o: String::new(), at: piece.len(), n: data.len() }] };
                inside.push(items.len());
                items.push(Item { size: data.len() as u64, parts, ..item });
                piece.extend(data);
            }
            flush(&mut piece, &mut inside, &mut items, &mut put)
        })();
        let keep = |memo: &Memo| {
            let p = self.memo_path();
            let _ = std::fs::create_dir_all(p.parent().expect("parent"));
            if let Err(e) = n0te_core::store::write_atomic(&p, &serde_json::to_vec(memo).expect("serializable")) {
                n0te_platform::diag::error("cloud", format!("{}: {e}", p.display()));
            }
        };
        if let Err(e) = result {
            keep(&memo);
            return Err(e);
        }
        let named: HashSet<String> = items.iter().flat_map(|i| &i.parts).map(|p| format!("{mine}{}", p.o)).collect();
        let names: HashSet<String> = files.iter().map(Found::name).collect();
        let w = Whole { format: FORMAT, device: self.device.clone(), name: self.name.clone(), model: setup.model.clone(), at: now, files: items, notebooks };
        self.backend.put(&manifest, &self.key.seal(&serde_json::to_vec(&w).expect("serializable")))?;
        memo.stamp = all;
        memo.big.retain(|k, _| names.contains(k));
        keep(&memo);
        // Only now what the new list doesn't need.
        for n in there.iter().filter(|n| !named.contains(*n) && **n != format!("{mine}{ALL}")) {
            self.backend.delete(&format!("{DIR}/{n}"))?;
        }
        n0te_platform::diag::log("cloud", format!("Gerät gesichert: {} Dateien, {} Teile", w.files.len(), named.len()));
        Ok(true)
    }

    /// Takes this device's state out of the cloud (the user doesn't want it there).
    pub fn drop_whole(&self) -> Result<()> {
        let mine = format!("{}.", self.device);
        // The list first: what is left without it is nothing.
        self.backend.delete(&format!("{DIR}/{mine}{ALL}"))?;
        for e in self.backend.list(DIR)?.into_iter().filter(|e| e.name.starts_with(&mine)) {
            self.backend.delete(&format!("{DIR}/{}", e.name))?;
        }
        let _ = std::fs::remove_file(self.memo_path());
        Ok(())
    }

    fn whole(&self, device: &str) -> Result<Whole> {
        let b = self.backend.get(&format!("{DIR}/{}.{ALL}", safe_device(device)))?.ok_or_else(|| Error::Invalid("Von diesem Gerät ist nichts gesichert".into()))?;
        let w: Whole = serde_json::from_slice(&self.key.open(&b)?).map_err(|e| Error::Damaged(format!("Gerät: {e}")))?;
        if w.format > FORMAT {
            return Err(Error::Invalid("Das Gerät wurde mit einer neueren n0te-Version gesichert".into()));
        }
        Ok(w)
    }

    /// The devices whose state is here (one that can't be read is left out).
    pub fn wholes(&self) -> Result<Vec<WholeInfo>> {
        let names: Vec<String> = self.backend.list(DIR)?.into_iter().filter_map(|e| e.name.strip_suffix(&format!(".{ALL}")).map(String::from)).collect();
        Ok(names.iter().filter_map(|d| self.whole(d).ok()).map(|w| WholeInfo { bytes: w.files.iter().map(|f| f.size).sum(), device: w.device, name: w.name, model: w.model, at: w.at }).collect())
    }

    /// Fetches the state of `device` beside the library; it takes its place at the next start
    /// ([`put_in_place`]). Interrupted, it goes on with what is missing. `tell(done, all)`: bytes.
    pub fn fetch_whole(&self, root: &Path, device: &str, tell: &mut dyn FnMut(u64, u64)) -> Result<()> {
        let w = self.whole(device)?;
        let dir = incoming(root);
        let mark = blake3::hash(&serde_json::to_vec(&w).expect("serializable")).to_hex().to_string();
        if std::fs::read_to_string(dir.join("from")).ok().as_deref() != Some(&mark) {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("from"), &mark)?;
        }
        let dirs = read_setup(root).unwrap_or_default().dirs;
        let (all, mut done) = (w.files.iter().map(|f| f.size).sum(), 0);
        let mut last: (String, Vec<u8>) = Default::default();
        for f in &w.files {
            tell(done, all);
            // (A folder this app doesn't have, a path that isn't one of ours: not taken.)
            if !(f.dir == LIB && library_file(&f.path) && !passing(&f.path) || dirs.contains_key(&f.dir)) || !f.path.split('/').all(plain_name) {
                continue;
            }
            let to = dir.join("files").join(&f.dir).join(&f.path);
            if std::fs::metadata(&to).is_ok_and(|m| m.len() == f.size) {
                done += f.size;
                continue;
            }
            std::fs::create_dir_all(to.parent().expect("parent"))?;
            let half = dir.join("half");
            let mut out = std::fs::File::create(&half)?;
            for p in &f.parts {
                if last.0 != p.o {
                    let sealed = self.backend.get(&format!("{DIR}/{}.{}", safe_device(device), p.o))?.ok_or_else(|| Error::Damaged(format!("{} fehlt in der Cloud", f.path)))?;
                    let plain = self.key.open(&sealed)?;
                    if self.key.object_id(&plain) != p.o {
                        return Err(Error::Damaged(f.path.clone()));
                    }
                    last = (p.o.clone(), plain);
                }
                let bytes = p.at.checked_add(p.n).and_then(|end| last.1.get(p.at..end)).ok_or_else(|| Error::Damaged(f.path.clone()))?;
                std::io::Write::write_all(&mut out, bytes)?;
                done += p.n as u64;
                tell(done, all);
            }
            out.sync_all()?;
            drop(out);
            let _ = n0te_platform::fs::make_private(&half);
            std::fs::rename(&half, &to)?;
        }
        if !dir.join("files").join(LIB).join("device.key").is_file() {
            return Err(Error::Damaged("Der Schlüssel des Geräts fehlt".into()));
        }
        n0te_core::store::write_atomic(&dir.join("ready"), &serde_json::to_vec(&Ready { dirs, notebooks: w.notebooks }).expect("serializable"))?;
        Ok(())
    }
}

fn incoming(root: &Path) -> PathBuf {
    root.join("cloud").join("incoming")
}

/// A state that was being fetched is not wanted any more.
pub fn forget(root: &Path) {
    let _ = std::fs::remove_file(incoming(root).join("ready"));
    let _ = std::fs::remove_dir_all(incoming(root));
}

/// Whether a fetched state waits for the next start.
pub fn waiting(root: &Path) -> bool {
    incoming(root).join("ready").is_file()
}

/// At the app's start, before the library, the sync or anything else opens a file: a fetched state
/// takes its place, and accounts that waited for it begin. False: there was none. Interrupted, the
/// next start goes on.
pub fn put_in_place(root: &Path) -> Result<bool> {
    let dir = incoming(root);
    let Ok(b) = std::fs::read(dir.join("ready")) else { return Ok(false) };
    let ready: Ready = serde_json::from_slice(&b).map_err(|e| Error::Damaged(e.to_string()))?;
    let files = dir.join("files");
    // Friends as a whole: never one person's folder with another's files in it.
    let friends = files.join(LIB).join("sync").join("friends");
    if friends.is_dir() {
        let to = root.join("sync").join("friends");
        if to.exists() {
            std::fs::remove_dir_all(&to)?;
        }
        std::fs::create_dir_all(root.join("sync"))?;
        std::fs::rename(&friends, &to)?;
    }
    for (name, to) in std::iter::once((LIB.to_string(), root.to_path_buf())).chain(ready.dirs) {
        let mut found = Vec::new();
        walk(&files.join(&name), "", &name, &|_| false, &mut found);
        for f in found {
            let to = to.join(&f.path);
            std::fs::create_dir_all(to.parent().expect("parent"))?;
            std::fs::rename(&f.file, &to)?;
        }
    }
    // In the device's trash, but another device still has it: the notebooks fetched before brought it
    // back. Into the trash again (as a second copy: that one may be newer).
    let lib = Library::open(root)?;
    for id in lib.notebook_ids()? {
        if lib.is_trashed(&id) && !ready.notebooks.contains(&id) {
            lib.trash_notebook(&id)?;
        }
    }
    let path = root.join("cloud").join("cloud.json");
    if let Some(mut s) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<crate::settings::Settings>(&b).ok()) {
        for a in s.accounts.iter_mut().filter(|a| a.setup) {
            (a.setup, a.sync) = (false, true);
        }
        n0te_core::store::write_atomic(&path, &serde_json::to_vec_pretty(&s).expect("serializable"))?;
        let _ = n0te_platform::fs::make_private(&path);
    }
    std::fs::remove_file(dir.join("ready"))?;
    let _ = std::fs::remove_dir_all(&dir);
    n0te_platform::diag::log("cloud", "Gerät wiederhergestellt");
    Ok(true)
}

/// Part of a re-key: seals the devices' states again, each with its new list before the old pieces
/// go. What isn't sealed with the old key is done already.
pub(super) fn reseal(backend: &dyn Backend, old: &Key, new: &Key, go: &dyn Fn() -> bool) -> Result<()> {
    let names: Vec<String> = backend.list(DIR)?.into_iter().map(|e| e.name).collect();
    for n in names.iter().filter(|n| n.ends_with(&format!(".{ALL}"))) {
        let Some(b) = backend.get(&format!("{DIR}/{n}"))? else { continue };
        let Some(mut w) = old.open(&b).ok().and_then(|p| serde_json::from_slice::<Whole>(&p).ok()) else { continue };
        let device = n.strip_suffix(ALL).expect("ends so");
        let mut map: HashMap<String, Option<String>> = HashMap::new();
        for o in w.files.iter().flat_map(|f| &f.parts).map(|p| p.o.clone()) {
            if map.contains_key(&o) {
                continue;
            }
            if !go() {
                return Err(Error::Cancelled);
            }
            let plain = backend.get(&format!("{DIR}/{device}{o}"))?.and_then(|b| old.open(&b).ok());
            let to = match plain {
                Some(p) => {
                    let to = new.object_id(&p);
                    if !names.contains(&format!("{device}{to}")) {
                        backend.put(&format!("{DIR}/{device}{to}"), &new.seal(&p))?;
                    }
                    Some(to)
                }
                None => None,
            };
            map.insert(o, to);
        }
        // (A file with a piece that is gone can't come back anyway.)
        w.files.retain(|f| f.parts.iter().all(|p| map[&p.o].is_some()));
        w.files.iter_mut().flat_map(|f| &mut f.parts).for_each(|p| p.o = map[&p.o].clone().expect("kept"));
        // (The device wrote a new one meanwhile: that one counts.)
        if backend.get(&format!("{DIR}/{n}"))?.as_ref() != Some(&b) {
            continue;
        }
        backend.put(&format!("{DIR}/{n}"), &new.seal(&serde_json::to_vec(&w).expect("serializable")))?;
        for o in map.keys() {
            backend.delete(&format!("{DIR}/{device}{o}"))?;
        }
    }
    // Pieces no list names (an upload or an earlier run that was interrupted): what the old key
    // opens goes.
    let mut named = HashSet::new();
    for e in backend.list(DIR)?.into_iter().filter(|e| e.name.ends_with(&format!(".{ALL}"))) {
        let w = backend.get(&format!("{DIR}/{}", e.name))?.and_then(|b| new.open(&b).ok()).and_then(|p| serde_json::from_slice::<Whole>(&p).ok());
        let device = e.name.strip_suffix(ALL).expect("ends so");
        named.insert(e.name.clone());
        named.extend(w.iter().flat_map(|w| &w.files).flat_map(|f| &f.parts).map(|p| format!("{device}{}", p.o)));
    }
    for n in names.iter().filter(|n| !named.contains(*n)) {
        let path = format!("{DIR}/{n}");
        if backend.get(&path)?.is_some_and(|b| old.open(&b).is_ok()) {
            backend.delete(&path)?;
        }
    }
    Ok(())
}
