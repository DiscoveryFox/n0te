//! Everything of a device that is neither a notebook nor its app's configuration: the device's key
//! (who it is to paired devices, to those who share notebooks with it, to its own guests), what the
//! sync keeps (`sync/`: pairings, invitations, shared notebooks, friends and their messages), the
//! trash, when notebooks last changed, files no notebook in the cloud names (videos), and folders
//! the app adds ([`Setup`]).
//!
//! ```text
//! state/<device>.<id>   sealed: a piece of up to 8 MB; id = keyed hash of the contents
//! state/<device>.all    sealed: which files there are and where in the pieces they lie
//! state/<device>.<at>.old   sealed: the same of an earlier state
//! ```
//!
//! In a folder of its own, not in `objects/`: the clean-up of an older n0te deletes objects it
//! doesn't know. Beside the newest state a few older ones stay ([`kept`]), as long as what only
//! they need is no more than [`OLD_MAX`]; they share all pieces that didn't change. A 1.0.0-alpha.3
//! reads the newest and deletes the older ones of a device it runs on. Whoever can open the vault can become this device and, with the friends' keys,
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
const OLD: &str = "old";
const PIECE: usize = 8 << 20;
/// What the older states of a device may take beside the newest one.
pub const OLD_MAX: u64 = 500 << 20;
const DAY: u64 = 86_400;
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

/// A list's device and, of an earlier state, its time.
fn list_of(name: &str) -> Option<(&str, Option<u64>)> {
    let (device, rest) = name.split_once('.')?;
    match rest.split_once('.') {
        None => (rest == ALL).then_some((device, None)),
        Some((at, OLD)) => Some((device, Some(at.parse().ok()?))),
        Some(_) => None,
    }
}

/// Which of the states from `ats` stay beside the one of `now`: the first of the last 24 hours, one
/// a day old, one a few days old, one a week or two old (or, if the device wasn't used, the last
/// before that). `back`: the one that was replaced when the device came back, for a week.
fn kept(ats: &[u64], now: u64, back: u64) -> Vec<u64> {
    let age = |at: &&u64| now.saturating_sub(**at);
    let span = |from: u64, to: u64| ats.iter().filter(move |at| (from..to).contains(&age(at)));
    let mut out: Vec<u64> = [span(0, DAY).min(), span(DAY, 2 * DAY).min(), span(2 * DAY, 7 * DAY).min(), span(7 * DAY, u64::MAX).max(), span(0, 7 * DAY).find(|at| **at == back)].into_iter().flatten().copied().collect();
    out.sort();
    out.dedup();
    out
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

impl Whole {
    fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
    fn pieces(&self) -> HashSet<String> {
        self.files.iter().flat_map(|f| &f.parts).map(|p| p.o.clone()).collect()
    }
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
    /// Earlier states, the newest first.
    #[serde(default)]
    pub older: Vec<State>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct State {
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
    /// The pieces of the older states.
    #[serde(default)]
    old: BTreeMap<u64, HashSet<String>>,
    /// The state that was the newest when this device came to it (see [`kept`]).
    #[serde(default)]
    back: u64,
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
        match self.push_whole_once(lib, setup, blobs, now, go) {
            // The state of today is worth more than those of before.
            Err(Error::Full(e)) => if self.drop_older().unwrap_or(false) { self.push_whole_once(lib, setup, blobs, now, go) } else { Err(Error::Full(e)) },
            r => r,
        }
    }

    fn push_whole_once(&self, lib: &Library, setup: &Setup, blobs: bool, now: u64, go: &dyn Fn() -> bool) -> Result<bool> {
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
        let sizes: HashMap<String, u64> = self.backend.list(DIR)?.into_iter().filter(|e| e.name.starts_with(&mine)).map(|e| (e.name, e.size)).collect();
        let mut there: HashSet<String> = sizes.keys().cloned().collect();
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
        let w = Whole { format: FORMAT, device: self.device.clone(), name: self.name.clone(), model: setup.model.clone(), at: now, files: items, notebooks };
        let names: HashSet<String> = files.iter().map(Found::name).collect();
        memo.big.retain(|k, _| names.contains(k));
        // What was the newest until now may stay as an older one. (Damaged: it goes.)
        let sealed = self.backend.get(&manifest)?;
        let last = sealed.as_ref().and_then(|b| self.open_whole(b).ok()).filter(|l| l.at != now);
        if memo.stamp.is_empty() {
            memo.back = last.as_ref().map_or(0, |l| l.at);
        }
        let mut old = std::mem::take(&mut memo.old);
        let mut before: BTreeMap<u64, HashSet<String>> = BTreeMap::new();
        for at in had.iter().filter_map(|n| list_of(n)?.1) {
            let pieces = match old.remove(&at) {
                Some(p) => p,
                None => match self.whole_at(&self.device, Some(at)) {
                    Ok(w) => w.pieces(),
                    Err(e) if out_of_reach(&e) => {
                        keep(&memo);
                        return Err(e);
                    }
                    Err(_) => continue,
                },
            };
            before.insert(at, pieces);
        }
        if let Some(l) = &last {
            before.entry(l.at).or_insert_with(|| l.pieces());
        }
        let stay = kept(&before.keys().copied().collect::<Vec<_>>(), now, memo.back);
        before.retain(|at, _| stay.contains(at));
        let mut named = w.pieces();
        // Too much that only they need (a long video that is gone): the oldest go first.
        loop {
            let extra: HashSet<&String> = before.values().flatten().filter(|o| !named.contains(*o)).collect();
            if extra.iter().filter_map(|o| sizes.get(&format!("{mine}{o}"))).sum::<u64>() <= self.older_max || before.pop_first().is_none() {
                break;
            }
        }
        let list = |at: u64| format!("{mine}{at}.{OLD}");
        if let (Some(l), Some(b)) = (&last, &sealed)
            && before.contains_key(&l.at)
            && !had.contains(&list(l.at))
        {
            self.backend.put(&format!("{DIR}/{}", list(l.at)), b)?;
        }
        self.backend.put(&manifest, &self.key.seal(&serde_json::to_vec(&w).expect("serializable")))?;
        named.extend(before.values().flatten().cloned());
        let stay: HashSet<String> = named.iter().map(|o| format!("{mine}{o}")).chain(before.keys().map(|at| list(*at))).chain([format!("{mine}{ALL}")]).collect();
        memo.stamp = all;
        memo.old = before;
        keep(&memo);
        // Only now what no list needs; lists before their pieces.
        let mut gone: Vec<&String> = there.iter().filter(|n| !stay.contains(*n)).collect();
        gone.sort_by_key(|n| list_of(n).is_none());
        for n in gone {
            self.backend.delete(&format!("{DIR}/{n}"))?;
        }
        n0te_platform::diag::log("cloud", format!("Gerät gesichert: {} Dateien, {} Teile", w.files.len(), stay.len()));
        Ok(true)
    }

    /// Makes room: this device's older states go. False: there were none.
    pub fn drop_older(&self) -> Result<bool> {
        let names: Vec<String> = self.backend.list(DIR)?.into_iter().map(|e| e.name).collect();
        let ats: Vec<u64> = names.iter().filter_map(|n| list_of(n)).filter(|(d, _)| *d == self.device).filter_map(|(_, at)| at).collect();
        if ats.is_empty() {
            return Ok(false);
        }
        let named = self.whole_at(&self.device, None)?.pieces();
        let mut pieces = HashSet::new();
        for at in &ats {
            match self.whole_at(&self.device, Some(*at)) {
                Ok(w) => pieces.extend(w.pieces()),
                Err(e) if out_of_reach(&e) => return Err(e),
                Err(_) => {}
            }
        }
        for at in &ats {
            self.backend.delete(&format!("{DIR}/{}.{at}.{OLD}", self.device))?;
        }
        for o in pieces.iter().filter(|o| !named.contains(*o)) {
            self.backend.delete(&format!("{DIR}/{}.{o}", self.device))?;
        }
        n0te_platform::diag::log("cloud", format!("Cloud voll: {} ältere Stände des Geräts gelöscht", ats.len()));
        Ok(true)
    }

    /// Takes this device's states out of the cloud (the user doesn't want them there).
    pub fn drop_whole(&self) -> Result<()> {
        let mine = format!("{}.", self.device);
        // The lists first: what is left without them is nothing.
        let mut names: Vec<String> = self.backend.list(DIR)?.into_iter().map(|e| e.name).filter(|n| n.starts_with(&mine)).collect();
        names.sort_by_key(|n| list_of(n).is_none());
        for n in names {
            self.backend.delete(&format!("{DIR}/{n}"))?;
        }
        let _ = std::fs::remove_file(self.memo_path());
        Ok(())
    }

    fn open_whole(&self, sealed: &[u8]) -> Result<Whole> {
        let w: Whole = serde_json::from_slice(&self.key.open(sealed)?).map_err(|e| Error::Damaged(format!("Gerät: {e}")))?;
        if w.format > FORMAT {
            return Err(Error::Invalid("Das Gerät wurde mit einer neueren n0te-Version gesichert".into()));
        }
        Ok(w)
    }

    /// The newest state of `device` (`at`: an earlier one).
    fn whole_at(&self, device: &str, at: Option<u64>) -> Result<Whole> {
        let end = at.map_or(ALL.to_string(), |at| format!("{at}.{OLD}"));
        let b = self.backend.get(&format!("{DIR}/{}.{end}", safe_device(device)))?;
        self.open_whole(&b.ok_or_else(|| Error::Invalid("Dieser Stand des Geräts ist nicht mehr da".into()))?)
    }

    /// The devices whose state is here (what is damaged is left out; if the newest one is, the
    /// next one stands for the device).
    pub fn wholes(&self) -> Result<Vec<WholeInfo>> {
        let mut by: BTreeMap<String, Vec<(Option<u64>, Whole)>> = BTreeMap::new();
        for e in self.backend.list(DIR)? {
            let Some((device, at)) = list_of(&e.name) else { continue };
            match self.whole_at(device, at) {
                Ok(w) => by.entry(device.to_string()).or_default().push((at, w)),
                Err(e) if out_of_reach(&e) => return Err(e),
                Err(e) => n0te_platform::diag::error("cloud", format!("Stand eines Geräts: {e}")),
            }
        }
        Ok(by
            .into_values()
            .map(|mut l| {
                // The newest list first; a copy of it (the upload stopped in between) isn't another one.
                l.sort_by_key(|(at, w)| (at.is_some(), std::cmp::Reverse(w.at)));
                let older = l[1..].iter().filter(|(_, w)| w.at != l[0].1.at).map(|(_, w)| State { at: w.at, bytes: w.bytes() }).collect();
                let w = l.remove(0).1;
                WholeInfo { bytes: w.bytes(), device: w.device, name: w.name, model: w.model, at: w.at, older }
            })
            .collect())
    }

    /// Fetches the state of `device` beside the library (`at`: an older one); it takes its place at
    /// the next start ([`put_in_place`]). Interrupted, it goes on with what is missing.
    /// `tell(done, all)`: bytes.
    pub fn fetch_whole(&self, root: &Path, device: &str, at: Option<u64>, tell: &mut dyn FnMut(u64, u64)) -> Result<()> {
        let w = match (self.whole_at(device, None), at) {
            (Ok(w), None) => w,
            (Ok(w), Some(at)) if at == w.at => w,
            (Err(e), _) if out_of_reach(&e) => return Err(e),
            (_, Some(at)) => self.whole_at(device, Some(at))?,
            // The newest is damaged: the next one, as listed.
            (Err(e), None) => {
                let at = self.wholes()?.into_iter().find(|w| w.device == safe_device(device)).ok_or(e)?.at;
                self.whole_at(device, Some(at))?
            }
        };
        let dir = incoming(root);
        let mark = blake3::hash(&serde_json::to_vec(&w).expect("serializable")).to_hex().to_string();
        if std::fs::read_to_string(dir.join("from")).ok().as_deref() != Some(&mark) {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("from"), &mark)?;
        }
        let dirs = read_setup(root).unwrap_or_default().dirs;
        let (all, mut done) = (w.bytes(), 0);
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
            // A long file goes on with the piece that is missing.
            let half = dir.join(format!("half-{}", blake3::hash(format!("{}/{}", f.dir, f.path).as_bytes()).to_hex()));
            let mut out = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&half)?;
            let (have, mut from, mut skip) = (out.metadata()?.len(), 0, 0);
            for p in &f.parts {
                if from + p.n as u64 > have {
                    break;
                }
                (from, skip) = (from + p.n as u64, skip + 1);
            }
            out.set_len(from)?;
            std::io::Seek::seek(&mut out, std::io::SeekFrom::End(0))?;
            done += from;
            for p in &f.parts[skip..] {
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
                // (What is there after a crash is what was written.)
                if f.parts.len() > 1 {
                    out.sync_data()?;
                }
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
    written_then(&lib);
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

/// Uploaded by an older n0te, which didn't write when a page was changed, notebooks came with the
/// whole second their device last uploaded: when each was changed on the device that comes back is
/// in `changes/`.
fn written_then(lib: &Library) {
    let ms = |t: Option<std::time::SystemTime>| t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
    for id in lib.notebook_ids().unwrap_or_default() {
        let docs: Vec<Option<String>> = std::iter::once(None).chain(lib.sheet_ids_on_disk(&id).unwrap_or_default().into_iter().map(Some)).collect();
        let came: HashSet<u64> = docs.iter().map(|d| ms(lib.times(&id, d.as_deref()).file)).collect();
        let changed = lib.change_stamp(&id) / 1_000_000;
        if came.len() == 1 && came.iter().all(|c| c % 1000 == 0 && changed < *c) {
            docs.iter().for_each(|d| lib.came(&id, d.as_deref(), Default::default(), changed));
        }
    }
}

/// Part of a re-key: seals the devices' states again, the older ones too, each device's pieces
/// first, then its lists, then the old pieces go. What isn't sealed with the old key is done already.
pub(super) fn reseal(backend: &dyn Backend, old: &Key, new: &Key, go: &dyn Fn() -> bool) -> Result<()> {
    let names: Vec<String> = backend.list(DIR)?.into_iter().map(|e| e.name).collect();
    let lists: Vec<&String> = names.iter().filter(|n| list_of(n).is_some()).collect();
    let read = |key: &Key, b: Option<Vec<u8>>| b.and_then(|b| key.open(&b).ok()).and_then(|p| serde_json::from_slice::<Whole>(&p).ok());
    // Old piece → new one (None: it is gone). The states of a device share them.
    let mut map: HashMap<String, Option<String>> = HashMap::new();
    let mut writing: HashSet<String> = HashSet::new();
    for n in &lists {
        let (device, _) = list_of(n).expect("a list");
        let path = format!("{DIR}/{n}");
        let Some(b) = backend.get(&path)? else { continue };
        let Some(mut w) = read(old, Some(b.clone())) else { continue };
        let of = |o: &str| format!("{device}.{o}");
        for o in w.files.iter().flat_map(|f| &f.parts).map(|p| &p.o) {
            if map.contains_key(&of(o)) {
                continue;
            }
            if !go() {
                return Err(Error::Cancelled);
            }
            let plain = backend.get(&format!("{DIR}/{}", of(o)))?.and_then(|b| old.open(&b).ok());
            let to = match plain {
                Some(p) => {
                    let to = new.object_id(&p);
                    if !names.contains(&of(&to)) {
                        backend.put(&format!("{DIR}/{}", of(&to)), &new.seal(&p))?;
                    }
                    Some(to)
                }
                None => None,
            };
            map.insert(of(o), to);
        }
        // (A file with a piece that is gone can't come back anyway.)
        w.files.retain(|f| f.parts.iter().all(|p| map[&of(&p.o)].is_some()));
        w.files.iter_mut().flat_map(|f| &mut f.parts).for_each(|p| p.o = map[&of(&p.o)].clone().expect("kept"));
        // (The device wrote a new one meanwhile: that one counts.)
        if backend.get(&path)?.as_ref() != Some(&b) {
            writing.insert(format!("{device}."));
            continue;
        }
        backend.put(&path, &new.seal(&serde_json::to_vec(&w).expect("serializable")))?;
    }
    for o in map.keys().filter(|o| !writing.iter().any(|d| o.starts_with(d))) {
        backend.delete(&format!("{DIR}/{o}"))?;
    }
    // Pieces no list names (an upload or an earlier run that was interrupted): what the old key
    // opens goes.
    let mut named = HashSet::new();
    for n in backend.list(DIR)?.into_iter().map(|e| e.name) {
        let Some((device, _)) = list_of(&n) else { continue };
        let w = read(new, backend.get(&format!("{DIR}/{n}"))?);
        named.extend(w.iter().flat_map(|w| &w.files).flat_map(|f| &f.parts).map(|p| format!("{device}.{}", p.o)));
        named.insert(n);
    }
    for n in names.iter().filter(|n| !named.contains(*n)) {
        let path = format!("{DIR}/{n}");
        if backend.get(&path)?.is_some_and(|b| old.open(&b).is_ok()) {
            backend.delete(&path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_states_are_few_and_reach_back() {
        // Saved every hour for sixty days.
        let mut have: Vec<u64> = Vec::new();
        for h in 0..24 * 60 {
            let now = 1_000_000 + h * 3600;
            have = kept(&have, now, 0);
            assert!(have.len() <= 4, "{have:?}");
            if h > 24 * 15 {
                let ages: Vec<f64> = have.iter().map(|at| (now - at) as f64 / DAY as f64).collect();
                assert!(ages.iter().any(|a| (7.0..=14.1).contains(a)) && ages.iter().any(|a| (1.0..=7.0).contains(a)) && ages.iter().any(|a| *a < 1.0), "{ages:?}");
            }
            have.push(now);
        }
        // Not used for months: the last one from then stays; one that was replaced by coming back does for a week.
        assert_eq!(kept(&[DAY, 2 * DAY], 200 * DAY, 0), [2 * DAY]);
        assert_eq!(kept(&[100 * DAY, 100 * DAY + 60], 100 * DAY + 90, 100 * DAY + 60), [100 * DAY, 100 * DAY + 60]);
        assert_eq!(kept(&[100 * DAY, 100 * DAY + 60], 108 * DAY, 100 * DAY), [100 * DAY + 60]);
        // A clock that was ahead.
        assert_eq!(kept(&[500 * DAY, 400 * DAY], 100 * DAY, 0), [400 * DAY]);
    }
}
