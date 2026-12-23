//! The folder on disk: one small file per thing, each written whole or not at all, each with a
//! checksum. A damaged file is set aside and the rest goes on without it (a conversation comes back
//! from whoever still has it, see [`crate::chat::Chat::load`]; a damaged key is never replaced).
//!
//! Nothing gets onto the disk that can't be read again: what is written is read back first, with
//! every check that opening the folder makes. If it doesn't pass, the last good state stays. And who
//! this person is, who the friends and groups are lies there twice.
//!
//! Every file begins with two numbers: which format it was written in, and which one is needed to
//! read it. Fields that are only added ([`crate::codec`]) raise the first; anything an older n0te
//! can't make sense of raises the second. Then the older one says "braucht ein neueres n0te" and
//! touches nothing ([`Error::Newer`]). A newer one reads every older format since the first release: it
//! knows the first number. The vault has the same head ([`wrap`]); so has a list of devices its own
//! number.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::codec::{dec, enc};
use crate::{Error, Result};

const MAGIC: &[u8; 4] = b"n0f1";
const LOG_MAGIC: &[u8; 4] = b"n0l1";
/// The format this n0te writes, and which one has to be known to read it.
const FORMAT: u8 = 2;
const NEEDS: u8 = 2;
/// The oldest format that is still read. (1 was only in test versions before the first release with
/// friends.) From here on this number stays: whoever raises FORMAT teaches [`today`] the old one.
const OLDEST: u8 = 2;
/// Magic, the two numbers, checksum.
const HEAD: usize = 14;
/// The same with the snapshot's name in front of the checksum.
const LOG_HEAD: usize = HEAD + 16;

const FOLDERS: [&str; 8] = ["", "friends", "groups", "chats", "out", "codes", "pending", "study"];

pub(crate) struct Store {
    dir: PathBuf,
    /// Wait until the disk has it (off only in tests with thousands of files).
    durable: bool,
    pub damaged: Vec<String>,
}

fn sum(numbers: &[u8], data: &[u8]) -> [u8; 8] {
    let mut h = blake3::Hasher::new();
    h.update(numbers);
    h.update(data);
    h.finalize().as_bytes()[..8].try_into().expect("8 bytes")
}

/// The numbers, a checksum and the bytes: as every file lies on the disk, and the vault too.
pub(crate) fn wrap(magic: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&magic[..], &[FORMAT, NEEDS], &sum(&[FORMAT, NEEDS], data), data].concat()
}
/// Back again. [`Error::Newer`], [`Error::TooOld`], or [`Error::Unreadable`]: really damaged.
pub(crate) fn unwrap(magic: &[u8; 4], b: &[u8]) -> Result<Vec<u8>> {
    if b.len() < HEAD || b[..4] != *magic || b[6..HEAD] != sum(&b[4..6], &b[HEAD..]) {
        return Err(Error::Unreadable);
    }
    known(b[4], b[5])?;
    Ok(today(b[4], b[HEAD..].to_vec()))
}
fn known(format: u8, needs: u8) -> Result<()> {
    if needs > FORMAT {
        Err(Error::Newer)
    } else if format < OLDEST {
        Err(Error::TooOld)
    } else {
        Ok(())
    }
}
/// What an older format said, as this one says it. (There is only one so far. Fields that were only
/// added need nothing here.)
fn today(_format: u8, data: Vec<u8>) -> Vec<u8> {
    data
}

/// What has to hold for something before it counts, from the disk or for it.
pub(crate) trait Whole: Serialize + DeserializeOwned {
    fn whole(self) -> Result<Self>;
}

fn copy_of(name: &str) -> String {
    name.replace(".bin", ".copy")
}

fn log_head(b: &[u8]) -> bool {
    b.len() >= LOG_HEAD && b[..4] == *LOG_MAGIC && b[LOG_HEAD - 8..LOG_HEAD] == sum(&b[4..6], &b[6..LOG_HEAD - 8])
}

/// A log as it lies on the disk.
pub(crate) struct Log {
    /// The snapshot it goes on from; none: its head is damaged.
    pub base: Option<[u8; 16]>,
    /// Up to the first torn one.
    pub entries: Vec<Vec<u8>>,
    pub whole: bool,
}

impl Store {
    pub(crate) fn open(dir: &Path, durable: bool) -> Result<Store> {
        for d in FOLDERS {
            let d = dir.join(d);
            fs::create_dir_all(&d)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&d, fs::Permissions::from_mode(0o700))?;
            }
        }
        Ok(Store { dir: dir.to_path_buf(), durable, damaged: Vec::new() })
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// A file only this user can read, from its first byte on.
    fn create(&self, path: &Path) -> Result<fs::File> {
        let mut o = fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let f = o.open(path)?;
        #[cfg(not(unix))]
        n0te_platform::fs::make_private(path)?;
        Ok(f)
    }

    pub(crate) fn put_bytes(&self, name: &str, data: &[u8]) -> Result<()> {
        let path = self.path(name);
        let tmp = path.with_extension("tmp");
        let mut f = self.create(&tmp)?;
        f.write_all(&wrap(MAGIC, data))?;
        if self.durable {
            f.sync_all()?;
        }
        drop(f);
        fs::rename(&tmp, &path)?;
        #[cfg(unix)]
        if self.durable
            && let Some(d) = path.parent()
        {
            fs::File::open(d)?.sync_all()?;
        }
        Ok(())
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.path(name).exists()
    }

    /// None: there is none, or it was damaged (then it lies beside as `.broken`).
    pub(crate) fn get_bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        let b = match fs::read(self.path(name)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        match unwrap(MAGIC, &b) {
            Ok(b) => Ok(Some(b)),
            Err(Error::Unreadable) => {
                self.set_aside(name);
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Whether another version wrote any of it that can't be read here: asked before anything in
    /// the folder is touched.
    pub(crate) fn ask_version(&self) -> Result<()> {
        // (Not what was set aside, and not "lock": Windows lets nobody read it while it is held.)
        let ours = |f: &PathBuf| f.extension().is_some_and(|e| ["bin", "copy", "loro", "log"].iter().any(|x| e == *x));
        for f in Self::files(&self.path("")).into_iter().filter(ours) {
            let (mut head, mut n) = ([0; 6], 0);
            // What can't be read at all says nothing here; whoever needs it finds out.
            let Ok(mut file) = fs::File::open(&f) else { continue };
            while let Ok(k @ 1..) = file.read(&mut head[n..]) {
                n += k;
            }
            let log = head[..4] == *LOG_MAGIC;
            if n < head.len() || !(log || head[..4] == *MAGIC) || known(head[4], head[5]).is_ok() {
                continue;
            }
            // Only if the numbers are really those that were written: else it is damaged.
            let Ok(b) = fs::read(&f) else { continue };
            let right = if log { log_head(&b) } else { b.len() >= HEAD && b[6..HEAD] == sum(&b[4..6], &b[HEAD..]) };
            if right {
                known(head[4], head[5])?;
            }
        }
        Ok(())
    }

    pub(crate) fn set_aside(&mut self, name: &str) {
        let p = self.path(name);
        let ending = if name.ends_with(".copy") { "broken-copy" } else { "broken" };
        let _ = fs::rename(&p, p.with_extension(ending));
        self.damaged.push(name.to_string());
    }

    pub(crate) fn put<T: Serialize + DeserializeOwned>(&self, name: &str, v: &T) -> Result<()> {
        let b = enc(v);
        dec::<T>(&b)?;
        self.put_bytes(name, &b)
    }

    /// Writes something that has to hold when it is read again, twice; and as it will be read.
    pub(crate) fn keep<T: Whole>(&self, name: &str, v: &T) -> Result<T> {
        let b = enc(v);
        let again = dec::<T>(&b)?.whole()?;
        self.put_bytes(name, &b)?;
        self.put_bytes(&copy_of(name), &b)?;
        Ok(again)
    }

    /// Reads it; from the copy if the first one is damaged.
    pub(crate) fn kept<T: Whole>(&mut self, name: &str) -> Result<Option<T>> {
        for n in [name.to_string(), copy_of(name)] {
            let Some(b) = self.get_bytes(&n)? else { continue };
            match dec::<T>(&b).and_then(T::whole) {
                Ok(v) => {
                    if n != name {
                        self.put_bytes(name, &b)?;
                    }
                    return Ok(Some(v));
                }
                Err(_) => self.set_aside(&n),
            }
        }
        Ok(None)
    }
    pub(crate) fn all_kept<T: Whole>(&mut self, folder: &str) -> Result<Vec<T>> {
        let names: BTreeSet<String> = self.names(folder, "bin")?.into_iter().chain(self.names(folder, "copy")?).collect();
        names.into_iter().filter_map(|n| self.kept(&format!("{folder}/{n}.bin")).transpose()).collect()
    }
    /// (The copy first: alone it would count.)
    pub(crate) fn remove_kept(&self, name: &str) -> Result<()> {
        self.remove(&copy_of(name))?;
        self.remove(name)
    }

    /// Every file in there.
    pub(crate) fn files(dir: &Path) -> BTreeSet<PathBuf> {
        let all = FOLDERS.iter().flat_map(|d| fs::read_dir(dir.join(d)).into_iter().flatten().flatten());
        all.map(|f| f.path()).filter(|p| p.is_file()).collect()
    }
    /// What wasn't there `before` goes: a folder that was only just begun.
    pub(crate) fn clear(&self, before: &BTreeSet<PathBuf>) {
        for f in Self::files(&self.path("")).difference(before).filter(|f| f.file_name().is_some_and(|n| n != "lock")) {
            let _ = fs::remove_file(f);
        }
    }

    pub(crate) fn get<T: DeserializeOwned>(&mut self, name: &str) -> Result<Option<T>> {
        let Some(b) = self.get_bytes(name)? else { return Ok(None) };
        match dec(&b) {
            Ok(v) => Ok(Some(v)),
            Err(_) => {
                self.set_aside(name);
                Ok(None)
            }
        }
    }

    pub(crate) fn remove(&self, name: &str) -> Result<()> {
        match fs::remove_file(self.path(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Io(e)),
            _ => Ok(()),
        }
    }

    /// The names (without ending) of the files with `ending` in a folder.
    pub(crate) fn names(&self, folder: &str, ending: &str) -> Result<Vec<String>> {
        let mut v: Vec<String> = fs::read_dir(self.path(folder))?
            .filter_map(|e| Some(e.ok()?.file_name().to_str()?.strip_suffix(ending)?.strip_suffix('.')?.to_string()))
            .collect();
        v.sort();
        Ok(v)
    }

    pub(crate) fn all<T: DeserializeOwned>(&mut self, folder: &str) -> Result<Vec<(String, T)>> {
        let mut out = Vec::new();
        for n in self.names(folder, "bin")? {
            if let Some(v) = self.get(&format!("{folder}/{n}.bin"))? {
                out.push((n, v));
            }
        }
        Ok(out)
    }

    /// Adds a checked entry to a log file, which goes on from the snapshot `base`.
    pub(crate) fn append(&self, name: &str, base: &[u8; 16], data: &[u8]) -> Result<()> {
        let path = self.path(name);
        let mut e = Vec::with_capacity(LOG_HEAD + 12 + data.len());
        let mut f = if path.exists() {
            fs::OpenOptions::new().append(true).open(&path)?
        } else {
            e.extend_from_slice(LOG_MAGIC);
            e.extend_from_slice(&[FORMAT, NEEDS]);
            e.extend_from_slice(base);
            e.extend_from_slice(&sum(&[FORMAT, NEEDS], base));
            self.create(&path)?
        };
        e.extend_from_slice(&(data.len() as u32).to_le_bytes());
        e.extend_from_slice(&sum(&[], data));
        e.extend_from_slice(data);
        f.write_all(&e)?;
        if self.durable {
            f.sync_data()?;
        }
        Ok(())
    }

    pub(crate) fn log(&self, name: &str) -> Result<Option<Log>> {
        let b = match fs::read(self.path(name)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if !log_head(&b) {
            return Ok(Some(Log { base: None, entries: vec![], whole: false }));
        }
        known(b[4], b[5])?;
        let mut l = Log { base: b[6..LOG_HEAD - 8].try_into().ok(), entries: vec![], whole: true };
        let mut at = LOG_HEAD;
        while at < b.len() {
            let entry = b.get(at..at + 12).and_then(|head| {
                let n = u32::from_le_bytes(head[..4].try_into().expect("4 bytes")) as usize;
                b.get(at + 12..(at + 12).saturating_add(n)).filter(|d| sum(&[], d) == head[4..12])
            });
            let Some(d) = entry else {
                l.whole = false;
                break;
            };
            at += 12 + d.len();
            l.entries.push(d.to_vec());
        }
        Ok(Some(l))
    }
}

#[cfg(test)]
impl Store {
    /// As a later n0te would write it that needs at least itself to be read.
    pub(crate) fn make_newer(&self, name: &str) {
        self.make(name, FORMAT + 3, FORMAT + 1);
    }
    /// As the test versions before the first release wrote it.
    pub(crate) fn make_old(&self, name: &str) {
        self.make(name, 1, 1);
    }
    fn make(&self, name: &str, format: u8, needs: u8) {
        let mut b = fs::read(self.path(name)).unwrap();
        renumber(&mut b, format, needs);
        fs::write(self.path(name), &b).unwrap();
    }
}
#[cfg(test)]
pub(crate) fn renumber(b: &mut [u8], format: u8, needs: u8) {
    (b[4], b[5]) = (format, needs);
    if b[..4] == *LOG_MAGIC {
        let c = sum(&b[4..6], &b[6..LOG_HEAD - 8]);
        b[LOG_HEAD - 8..LOG_HEAD].copy_from_slice(&c);
    } else {
        let c = sum(&b[4..6], &b[HEAD..]);
        b[6..HEAD].copy_from_slice(&c);
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Rule {
        send: bool,
        write: bool,
    }
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Today {
        name: String,
        rules: Vec<(u32, Rule)>,
    }
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct LaterRule {
        send: bool,
        write: bool,
        #[serde(default)]
        call: bool,
    }
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Later {
        name: String,
        rules: Vec<(u32, LaterRule)>,
        #[serde(default)]
        since: u64,
    }

    #[test]
    fn todays_files_and_a_later_versions() {
        let dir = std::env::temp_dir().join(format!("n0te-friends-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = Store::open(&dir, false).unwrap();
        let rule = |send| Rule { send, write: true };
        let today = Today { name: "Lea".into(), rules: vec![(1, rule(true)), (2, rule(false)), (3, rule(true))] };
        s.put("today.bin", &today).unwrap();
        // A later n0te reads it: what it doesn't find has its default, also in the list.
        let l: Later = s.get("today.bin").unwrap().unwrap();
        assert_eq!((l.since, l.rules.iter().map(|r| (r.0, r.1.send, r.1.write, r.1.call)).collect::<Vec<_>>()), (0, vec![(1, true, true, false), (2, false, true, false), (3, true, true, false)]));
        // Today's n0te reads a later one's.
        let more = Later { name: "Lea".into(), rules: today.rules.iter().map(|(n, r)| (*n, LaterRule { send: r.send, write: r.write, call: true })).collect(), since: 7 };
        s.put("later.bin", &more).unwrap();
        assert_eq!(s.get::<Today>("later.bin").unwrap().unwrap(), today);
        assert!(s.damaged.is_empty());
        // What today's can't read is said and stays where it is.
        s.make_newer("later.bin");
        let mut b = fs::read(s.path("later.bin")).unwrap();
        assert!(matches!(s.get::<Today>("later.bin"), Err(Error::Newer)));
        assert!(s.damaged.is_empty() && fs::read(s.path("later.bin")).unwrap() == b);
        // A damaged one is set aside, also if only the numbers are.
        b[5] = 0;
        fs::write(s.path("later.bin"), &b).unwrap();
        assert_eq!(s.get::<Today>("later.bin").unwrap(), None);
        assert_eq!(s.damaged, ["later.bin"]);
        // The same for logs.
        for d in [b"eins", b"zwei"] {
            s.append("x.log", &[4; 16], d).unwrap();
        }
        let l = s.log("x.log").unwrap().unwrap();
        assert_eq!((l.base, l.entries.len(), l.whole), (Some([4; 16]), 2, true));
        let b = fs::read(s.path("x.log")).unwrap();
        for n in 0..b.len() {
            fs::write(s.path("x.log"), &b[..n]).unwrap();
            let l = s.log("x.log").unwrap().unwrap();
            assert!(l.entries.len() < 2 && (l.whole == (n == LOG_HEAD || n == LOG_HEAD + 16)), "{n}");
        }
        drop(s);
        let _ = fs::remove_dir_all(&dir);
    }
}
