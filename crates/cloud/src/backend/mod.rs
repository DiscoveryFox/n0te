//! Where the files go: a small set of operations every cloud offers (list a folder, read,
//! write, delete a file), on paths like `objects/<id>` below the app's folder. Folders are only
//! one level deep (`objects`, `devices`, `backups`) and every file has exactly one writer or
//! never changes, so no provider needs locks, versions or rename for n0te to be safe.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::{Error, Result};

pub mod gdrive;
pub mod http;
pub mod onedrive;

/// A file in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    /// Unix seconds.
    pub modified: u64,
    /// Changes whenever the contents change (the provider's version or ETag, or size+time).
    pub tag: String,
}

/// Storage of the account (bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Quota {
    pub used: u64,
    pub total: u64,
}

pub trait Backend: Send + Sync {
    /// The files in `dir` ("" = the app folder itself). A folder that doesn't exist is empty.
    fn list(&self, dir: &str) -> Result<Vec<Entry>>;
    /// A file's contents, None if there is no such file.
    fn get(&self, path: &str) -> Result<Option<Vec<u8>>>;
    /// Writes a file whole (replacing it); readers see the old or the new contents, never a mix.
    fn put(&self, path: &str, data: &[u8]) -> Result<()>;
    /// Deletes a file; one that isn't there is fine.
    fn delete(&self, path: &str) -> Result<()>;
    /// Writes a file only if there is none yet: Ok(false) (and nothing written) if another
    /// device was first. Two devices making the vault at the same moment must not both win.
    fn put_new(&self, path: &str, data: &[u8]) -> Result<bool> {
        if self.get(path)?.is_some() {
            return Ok(false);
        }
        self.put(path, data)?;
        Ok(true)
    }
    /// Whether a file is there (asked fresh, not from memory).
    fn exists(&self, path: &str) -> Result<bool> {
        Ok(self.get(path)?.is_some())
    }
    /// How full the account is, if the provider says.
    fn quota(&self) -> Result<Option<Quota>> {
        Ok(None)
    }
}

/// Splits `dir/name` (one level) and checks both parts.
pub(crate) fn split(path: &str) -> Result<(&str, &str)> {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    for part in [dir, name] {
        if part.contains(['/', '\\']) || part == "." || part == ".." || part.starts_with('.') && !part.is_empty() {
            return Err(Error::Invalid(format!("Pfad {path:?}")));
        }
    }
    if name.is_empty() {
        return Err(Error::Invalid(format!("Pfad {path:?}")));
    }
    Ok((dir, name))
}

/// Everything in memory, for tests: with faults on demand (every n-th write or read fails,
/// writes that are lost, files that come back damaged).
#[derive(Default)]
pub struct Mem {
    files: Mutex<BTreeMap<String, (Vec<u8>, u64, u64)>>,
    clock: Mutex<u64>,
    version: AtomicU32,
    /// Every n-th put fails (0 = never).
    pub fail_puts_every: AtomicU32,
    /// Every n-th get fails (0 = never).
    pub fail_gets_every: AtomicU32,
    /// Every put takes this long (ms): a slow connection.
    pub put_delay_ms: AtomicU32,
    puts: AtomicU32,
    gets: AtomicU32,
    /// Counts of operations (tests check that nothing is uploaded twice).
    pub put_count: AtomicU32,
    pub get_count: AtomicU32,
    pub list_count: AtomicU32,
}

impl Mem {
    pub fn new() -> Self {
        Mem { clock: Mutex::new(1_800_000_000), ..Default::default() }
    }

    /// Sets the time files get as their modification time (unix seconds).
    pub fn set_time(&self, t: u64) {
        *self.clock.lock().unwrap() = t;
    }

    pub fn paths(&self) -> Vec<String> {
        self.files.lock().unwrap().keys().cloned().collect()
    }

    /// Replaces a file's contents behind n0te's back (damage, or another program).
    pub fn tamper(&self, path: &str, data: Vec<u8>) {
        let t = *self.clock.lock().unwrap();
        let v = self.version.fetch_add(1, Ordering::Relaxed) as u64;
        self.files.lock().unwrap().insert(path.to_string(), (data, t, v));
    }

    pub fn raw(&self, path: &str) -> Option<Vec<u8>> {
        self.files.lock().unwrap().get(path).map(|f| f.0.clone())
    }

    pub fn total_bytes(&self) -> u64 {
        self.files.lock().unwrap().values().map(|f| f.0.len() as u64).sum()
    }

    fn fault(counter: &AtomicU32, every: &AtomicU32) -> bool {
        let n = every.load(Ordering::Relaxed);
        n > 0 && (counter.fetch_add(1, Ordering::Relaxed) + 1) % n == 0
    }
}

impl Backend for Mem {
    fn list(&self, dir: &str) -> Result<Vec<Entry>> {
        self.list_count.fetch_add(1, Ordering::Relaxed);
        let files = self.files.lock().unwrap();
        Ok(files
            .iter()
            .filter_map(|(p, (d, t, v))| {
                let (pd, name) = p.rsplit_once('/').unwrap_or(("", p));
                (pd == dir).then(|| Entry { name: name.to_string(), size: d.len() as u64, modified: *t, tag: v.to_string() })
            })
            .collect())
    }

    fn get(&self, path: &str) -> Result<Option<Vec<u8>>> {
        split(path)?;
        self.get_count.fetch_add(1, Ordering::Relaxed);
        if Self::fault(&self.gets, &self.fail_gets_every) {
            return Err(Error::Net("simulierter Lesefehler".into()));
        }
        Ok(self.files.lock().unwrap().get(path).map(|f| f.0.clone()))
    }

    fn put(&self, path: &str, data: &[u8]) -> Result<()> {
        split(path)?;
        if Self::fault(&self.puts, &self.fail_puts_every) {
            return Err(Error::Net("simulierter Schreibfehler".into()));
        }
        let delay = self.put_delay_ms.load(Ordering::Relaxed);
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay as u64));
        }
        self.put_count.fetch_add(1, Ordering::Relaxed);
        let t = *self.clock.lock().unwrap();
        let v = self.version.fetch_add(1, Ordering::Relaxed) as u64;
        self.files.lock().unwrap().insert(path.to_string(), (data.to_vec(), t, v));
        Ok(())
    }

    fn delete(&self, path: &str) -> Result<()> {
        split(path)?;
        self.files.lock().unwrap().remove(path);
        Ok(())
    }

    fn put_new(&self, path: &str, data: &[u8]) -> Result<bool> {
        split(path)?;
        let t = *self.clock.lock().unwrap();
        let mut files = self.files.lock().unwrap();
        if files.contains_key(path) {
            return Ok(false);
        }
        let v = self.version.fetch_add(1, Ordering::Relaxed) as u64;
        files.insert(path.to_string(), (data.to_vec(), t, v));
        self.put_count.fetch_add(1, Ordering::Relaxed);
        Ok(true)
    }

    fn exists(&self, path: &str) -> Result<bool> {
        split(path)?;
        Ok(self.files.lock().unwrap().contains_key(path))
    }

    fn quota(&self) -> Result<Option<Quota>> {
        Ok(Some(Quota { used: self.total_bytes(), total: 15 << 30 }))
    }
}

/// How a folder backend reaches its files. The default is plain file access; the iPad puts in
/// one that coordinates with iCloud Drive (downloads files that are only in the cloud, keeps
/// the folder's access open).
pub trait FolderIo: Send + Sync {
    fn read(&self, path: &std::path::Path) -> std::io::Result<Option<Vec<u8>>>;
    fn write(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<()>;
    fn remove(&self, path: &std::path::Path) -> std::io::Result<()>;
    fn list(&self, dir: &std::path::Path) -> std::io::Result<Vec<Entry>>;
    /// Writes `data` only if there is no file yet; false if there was one.
    fn create_new(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<bool> {
        if self.exists(path)? {
            return Ok(false);
        }
        self.write(path, data)?;
        Ok(true)
    }
    fn exists(&self, path: &std::path::Path) -> std::io::Result<bool> {
        Ok(path.exists())
    }
}

/// Plain file access (desktop folders: iCloud for Windows, Nextcloud, a USB drive …).
pub struct PlainIo;

impl FolderIo for PlainIo {
    fn read(&self, path: &std::path::Path) -> std::io::Result<Option<Vec<u8>>> {
        match std::fs::read(path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn write(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        n0te_core::store::write_atomic(path, data).map_err(|e| std::io::Error::other(e.to_string()))
    }

    fn remove(&self, path: &std::path::Path) -> std::io::Result<()> {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn create_new(&self, path: &std::path::Path, data: &[u8]) -> std::io::Result<bool> {
        // Written aside, then linked into place: the link fails if the name exists, so of two
        // writers exactly one wins, and nobody ever sees half a file.
        let dir = path.parent().ok_or_else(|| std::io::Error::other("no folder"))?;
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{}.new-{}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), crate::crypto::random_token(6)));
        std::fs::write(&tmp, data)?;
        let r = std::fs::hard_link(&tmp, path);
        let _ = std::fs::remove_file(&tmp);
        match r {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            // Folders that can't link (some network and FAT drives): check, then write.
            Err(_) if !path.exists() => {
                self.write(path, data)?;
                Ok(true)
            }
            Err(_) => Ok(false),
        }
    }

    fn list(&self, dir: &std::path::Path) -> std::io::Result<Vec<Entry>> {
        let rd = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // Temp files of atomic writes, hidden files and folders are not n0te's files.
            let Ok(meta) = e.metadata() else { continue };
            if name.starts_with('.') || !meta.is_file() || name.ends_with(".tmp") {
                continue;
            }
            let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            let nanos = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
            out.push(Entry { name, size: meta.len(), modified, tag: format!("{}-{nanos}", meta.len()) });
        }
        Ok(out)
    }
}

/// A folder on this device that some other program may carry into a cloud (iCloud Drive on
/// the iPad, iCloud for Windows, Nextcloud, Dropbox) or that simply is elsewhere (a USB drive).
pub struct Folder {
    root: PathBuf,
    io: Box<dyn FolderIo>,
}

impl Folder {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Folder { root: root.into(), io: Box::new(PlainIo) }
    }

    pub fn with_io(root: impl Into<PathBuf>, io: Box<dyn FolderIo>) -> Self {
        Folder { root: root.into(), io }
    }

    fn path(&self, path: &str) -> Result<PathBuf> {
        let (dir, name) = split(path)?;
        Ok(if dir.is_empty() { self.root.join(name) } else { self.root.join(dir).join(name) })
    }
}

impl Backend for Folder {
    fn list(&self, dir: &str) -> Result<Vec<Entry>> {
        if dir.contains(['/', '\\']) || dir.starts_with('.') {
            return Err(Error::Invalid(format!("Ordner {dir:?}")));
        }
        let d = if dir.is_empty() { self.root.clone() } else { self.root.join(dir) };
        Ok(self.io.list(&d)?)
    }

    fn get(&self, path: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.io.read(&self.path(path)?)?)
    }

    fn put(&self, path: &str, data: &[u8]) -> Result<()> {
        Ok(self.io.write(&self.path(path)?, data)?)
    }

    fn delete(&self, path: &str) -> Result<()> {
        Ok(self.io.remove(&self.path(path)?)?)
    }

    fn put_new(&self, path: &str, data: &[u8]) -> Result<bool> {
        Ok(self.io.create_new(&self.path(path)?, data)?)
    }

    fn exists(&self, path: &str) -> Result<bool> {
        Ok(self.io.exists(&self.path(path)?)?)
    }

    fn quota(&self) -> Result<Option<Quota>> {
        Ok(free_space(&self.root))
    }
}

#[cfg(unix)]
fn free_space(p: &std::path::Path) -> Option<Quota> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs fills the struct we pass; the path is a valid C string.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let total = s.f_blocks as u64 * s.f_frsize as u64;
    let free = s.f_bavail as u64 * s.f_frsize as u64;
    Some(Quota { used: total.saturating_sub(free), total })
}

#[cfg(not(unix))]
fn free_space(_p: &std::path::Path) -> Option<Quota> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exercise(b: &dyn Backend) {
        assert!(b.list("objects").unwrap().is_empty(), "a missing folder is empty");
        assert_eq!(b.get("objects/abc").unwrap(), None);
        b.put("objects/abc", b"one").unwrap();
        b.put("vault.json", b"{}").unwrap();
        assert_eq!(b.get("objects/abc").unwrap().as_deref(), Some(&b"one"[..]));
        let tag1 = b.list("objects").unwrap()[0].tag.clone();
        b.put("objects/abc", b"two!").unwrap();
        let l = b.list("objects").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].name.as_str(), l[0].size), ("abc", 4));
        assert_ne!(l[0].tag, tag1, "the tag changes with the contents");
        assert_eq!(b.list("").unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["vault.json"], "folders aren't files");
        b.delete("objects/abc").unwrap();
        b.delete("objects/abc").unwrap();
        assert_eq!(b.get("objects/abc").unwrap(), None);
        assert!(!b.exists("objects/abc").unwrap());
        assert!(b.put_new("devices/first", b"1").unwrap());
        assert!(!b.put_new("devices/first", b"2").unwrap(), "the second writer loses");
        assert_eq!(b.get("devices/first").unwrap().as_deref(), Some(&b"1"[..]));
        assert!(b.exists("devices/first").unwrap());
        for bad in ["../x", "objects/../x", "a/b/c", "objects/", ".hidden", "objects/.x"] {
            assert!(b.put(bad, b"x").is_err(), "{bad} must be refused");
        }
    }

    #[test]
    fn memory_backend_behaves() {
        exercise(&Mem::new());
    }

    #[test]
    fn folder_backend_behaves_and_ignores_temp_files() {
        let d = std::env::temp_dir().join(format!("n0te-cloud-folder-{}", crate::crypto::random_token(6)));
        let f = Folder::new(&d);
        exercise(&f);
        std::fs::write(d.join("objects").join(".abc.tmp"), b"half").unwrap();
        std::fs::write(d.join("objects").join("x.tmp"), b"half").unwrap();
        assert!(f.list("objects").unwrap().is_empty());
        assert!(f.quota().unwrap().is_some_and(|q| q.total > 0));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn faults_come_when_asked() {
        let m = Mem::new();
        m.fail_puts_every.store(2, Ordering::Relaxed);
        assert!(m.put("a", b"1").is_ok());
        assert!(m.put("b", b"1").is_err());
        assert!(m.put("c", b"1").is_ok());
    }
}
