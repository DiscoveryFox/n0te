//! The cloud's folder on the iPad: a folder in iCloud Drive the person picked in Files. The app
//! may reach it only through the security-scoped bookmark made when it was picked (the path
//! alone is refused after a restart), and iCloud's files must be read and written in
//! coordination with the system (`NSFileCoordinator`): a coordinated read downloads a file that
//! is only in the cloud, a coordinated write tells iCloud to upload it. Files iCloud hasn't
//! downloaded yet may show as `.<name>.icloud`; they are listed under their real name.

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::OnceLock;

use n0te_cloud::backend::{Entry, FolderIo, PlainIo};
use n0te_cloud::settings::Account;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::AnyThread;
use objc2_foundation::{NSData, NSError, NSFileCoordinator, NSFileCoordinatorReadingOptions, NSFileCoordinatorWritingOptions, NSString, NSURL, NSURLBookmarkResolutionOptions};

pub struct ICloudIo {
    /// The folder's path when it was picked (what the cloud builds its paths from).
    stored: PathBuf,
    /// Where the bookmark points now (the same, unless iCloud moved the container).
    root: OnceLock<Option<PathBuf>>,
    bookmark: Vec<u8>,
}

/// For `n0te_cloud::manager::set_folder_io`.
pub fn make(acc: &Account) -> Box<dyn FolderIo> {
    let bookmark = data_encoding::BASE64.decode(acc.bookmark.as_bytes()).unwrap_or_default();
    if bookmark.is_empty() {
        // A folder of the app's own (no bookmark): plain access.
        return Box::new(PlainIo);
    }
    // The bookmark is the chosen folder's; the vault may be in its "n0te" folder.
    let stored = if acc.chosen.is_empty() { &acc.path } else { &acc.chosen };
    Box::new(ICloudIo { stored: PathBuf::from(stored), root: OnceLock::new(), bookmark })
}

/// A folder's bookmark (base64) for later access, made while the picker's access is open.
pub fn bookmark(url: &NSURL) -> Option<String> {
    let data = url.bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(objc2_foundation::NSURLBookmarkCreationOptions(0), None, None).ok()?;
    Some(data_encoding::BASE64.encode(&data.to_vec()))
}

fn err(e: Option<Retained<NSError>>) -> io::Error {
    io::Error::other(e.map(|e| e.localizedDescription().to_string()).unwrap_or_else(|| "iCloud Drive: Zugriff fehlgeschlagen".into()))
}

impl ICloudIo {
    /// The folder now, its access opened (kept open while the app runs).
    fn root(&self) -> io::Result<&Path> {
        self.root
            .get_or_init(|| {
                let data = NSData::with_bytes(&self.bookmark);
                let mut stale = Bool::NO;
                // SAFETY: valid bookmark data and out pointer.
                let url = unsafe { NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(&data, NSURLBookmarkResolutionOptions(0), None, &mut stale) }.ok()?;
                // Returns false for folders that need no scope: fine either way.
                // SAFETY: plain call; never stopped while the app runs.
                let _ = unsafe { url.startAccessingSecurityScopedResource() };
                let path = PathBuf::from(url.path()?.to_string());
                n0te_platform::diag::log("cloud", format!("iCloud-Ordner geöffnet (Lesezeichen {})", if stale.as_bool() { "veraltet" } else { "gültig" }));
                Some(path)
            })
            .as_deref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::PermissionDenied, "iCloud-Ordner nicht erreichbar – bitte in den Einstellungen neu wählen"))
    }

    /// `p` (built from the stored path) where the folder is now.
    fn map(&self, p: &Path) -> io::Result<PathBuf> {
        let root = self.root()?;
        Ok(match p.strip_prefix(&self.stored) {
            Ok(rel) => root.join(rel),
            Err(_) => p.to_path_buf(),
        })
    }

    fn url(p: &Path) -> Retained<NSURL> {
        NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()))
    }

    fn coordinated_read<T>(&self, p: &Path, f: impl Fn(&Path) -> io::Result<T>) -> io::Result<T> {
        let coordinator = NSFileCoordinator::initWithFilePresenter(NSFileCoordinator::alloc(), None);
        let out: RefCell<Option<io::Result<T>>> = RefCell::new(None);
        let mut error: Option<Retained<NSError>> = None;
        let block = block2::StackBlock::new(|u: NonNull<NSURL>| {
            // SAFETY: the coordinator passes a valid URL for the time of the call.
            let path = unsafe { u.as_ref() }.path().map(|s| PathBuf::from(s.to_string())).unwrap_or_else(|| p.to_path_buf());
            *out.borrow_mut() = Some(f(&path));
        });
        // SAFETY: valid URL, options, error slot and block; the call is synchronous.
        coordinator.coordinateReadingItemAtURL_options_error_byAccessor(&Self::url(p), NSFileCoordinatorReadingOptions(0), Some(&mut error), &block);
        out.into_inner().unwrap_or_else(|| Err(err(error)))
    }

    fn coordinated_write(&self, p: &Path, options: NSFileCoordinatorWritingOptions, f: impl Fn(&Path) -> io::Result<()>) -> io::Result<()> {
        let coordinator = NSFileCoordinator::initWithFilePresenter(NSFileCoordinator::alloc(), None);
        let out: RefCell<Option<io::Result<()>>> = RefCell::new(None);
        let mut error: Option<Retained<NSError>> = None;
        let block = block2::StackBlock::new(|u: NonNull<NSURL>| {
            // SAFETY: as above.
            let path = unsafe { u.as_ref() }.path().map(|s| PathBuf::from(s.to_string())).unwrap_or_else(|| p.to_path_buf());
            *out.borrow_mut() = Some(f(&path));
        });
        // SAFETY: as above.
        coordinator.coordinateWritingItemAtURL_options_error_byAccessor(&Self::url(p), options, Some(&mut error), &block);
        out.into_inner().unwrap_or_else(|| Err(err(error)))
    }
}

impl FolderIo for ICloudIo {
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        let p = self.map(path)?;
        let placeholder = p.parent().map(|d| d.join(format!(".{}.icloud", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())));
        if !p.exists() && !placeholder.as_ref().is_some_and(|ph| ph.exists()) {
            return Ok(None);
        }
        self.coordinated_read(&p, |real| match std::fs::read(real) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        })
    }

    fn write(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        let p = self.map(path)?;
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        self.coordinated_write(&p, NSFileCoordinatorWritingOptions::ForReplacing, |real| n0te_core::store::write_atomic(real, data).map_err(|e| io::Error::other(e.to_string())))
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        let p = self.map(path)?;
        if !p.exists() {
            return Ok(());
        }
        self.coordinated_write(&p, NSFileCoordinatorWritingOptions::ForDeleting, |real| match std::fs::remove_file(real) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        })
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let d = self.map(dir)?;
        let rd = match std::fs::read_dir(&d) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let raw = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            // Not downloaded yet: `.<name>.icloud` stands for `<name>`.
            let name = match raw.strip_prefix('.').and_then(|r| r.strip_suffix(".icloud")) {
                Some(real) => real.to_string(),
                None if raw.starts_with('.') || raw.ends_with(".tmp") => continue,
                None => raw,
            };
            let t = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            out.push(Entry { name, size: meta.len(), modified: t.map(|d| d.as_secs()).unwrap_or(0), tag: format!("{}-{}", meta.len(), t.map(|d| d.as_nanos()).unwrap_or(0)) });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out.dedup_by(|a, b| a.name == b.name);
        Ok(out)
    }
}
