//! The user's own Google Drive as a place for big things: what relays can't carry, and files.
//!
//! A parcel or a file goes into n0te's folder there (`friends/`, a random name, sealed as
//! everything else) and gets a link that anyone may read who knows it. Only the friend learns the
//! link, inside a sealed letter, and needs no account. Google sees who puts it there, how big it
//! is, and from which internet address it is fetched.
//!
//! All of this blocks, so it runs on a thread of its own, one thing after the other; the thread
//! only exists once there was something to do.

use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use n0te_cloud::backend::Backend;
use n0te_cloud::backend::gdrive::{GDrive, read_shared};
use n0te_friends::parcel::{MAX_PARCEL, parcel_hash};
use n0te_friends::{FileOffer, OsRandom, PersonId, files};

use crate::driver::Msg;
use crate::state::Lying;

/// The folder in n0te's folder in Drive.
const DIR: &str = "friends";
/// Files go up in parts of this size (kept in memory while they do).
pub const PART: usize = 8 << 20;
/// The largest file that goes over Drive.
pub const MAX_FILE: u64 = 512 << 20;
const PREFIX: &str = "gdrive:";

/// A place where things can be put that others read by a link.
pub trait Store: Send + Sync {
    /// Puts a new file there; the answer is what [`Reader`] needs.
    fn publish(&self, name: &str, data: &[u8]) -> n0te_cloud::Result<String>;
    fn remove(&self, name: &str) -> n0te_cloud::Result<()>;
    /// Names, and when they were put there (seconds, by the store's clock).
    fn list(&self) -> n0te_cloud::Result<Vec<(String, u64)>>;
}

impl Store for GDrive {
    fn publish(&self, name: &str, data: &[u8]) -> n0te_cloud::Result<String> {
        GDrive::publish(self, &format!("{DIR}/{name}"), data)
    }
    fn remove(&self, name: &str) -> n0te_cloud::Result<()> {
        self.delete(&format!("{DIR}/{name}"))
    }
    fn list(&self) -> n0te_cloud::Result<Vec<(String, u64)>> {
        Ok(Backend::list(self, DIR)?.into_iter().map(|e| (e.name, e.modified)).collect())
    }
}

/// How it went with something that blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bad {
    /// Perhaps later.
    Later,
    /// The account doesn't allow it or is full: not again soon.
    Account,
    /// It isn't there any more, or it isn't what it should be: never.
    Never,
}

fn bad(e: &n0te_cloud::Error) -> Bad {
    use n0te_cloud::Error::*;
    match e {
        Auth(_) | Full(_) | NotConfigured(_) => Bad::Account,
        Invalid(_) | Damaged(_) => Bad::Never,
        _ => Bad::Later,
    }
}

pub(crate) enum Job {
    Put { item: [u8; 16], wire: Vec<u8> },
    Fetch { place: String, hash: [u8; 16], size: u32 },
    Give { person: PersonId, offer: FileOffer, path: PathBuf },
    Take { person: PersonId, offer: FileOffer, place: String, to: PathBuf },
    Remove { place: String, names: Vec<String> },
    /// Removes everything put there before `before` (seconds).
    Sweep { before: u64 },
}

/// What was put into Drive.
#[derive(Debug, Clone)]
pub(crate) struct There {
    pub names: Vec<String>,
    pub place: String,
    pub bytes: u64,
}

pub(crate) enum Done {
    Put { item: [u8; 16], hash: [u8; 16], size: u32, how: Result<There, Bad> },
    Fetch { place: String, how: Result<Vec<u8>, Bad> },
    Give { person: PersonId, offer: FileOffer, how: Result<There, Bad> },
    Part { hash: [u8; 32], done: u64, total: u64, giving: bool },
    Take { person: PersonId, offer: FileOffer, to: PathBuf, how: Result<(), Bad> },
    Remove { place: String, ok: bool },
    Sweep { ok: bool },
}

/// The ids in a place, if it is one.
fn ids(place: &str, most: usize) -> Option<Vec<&str>> {
    let v: Vec<&str> = place.strip_prefix(PREFIX)?.split(',').collect();
    let good = |s: &&str| (8..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (v.len() <= most && v.iter().all(good)).then_some(v)
}

fn new_name() -> String {
    let mut b = [0u8; 12];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut b);
    data_encoding::HEXLOWER.encode(&b)
}

/// What to do, and in which Drive.
type Order = (Option<Arc<dyn Store>>, Job);

pub(crate) struct Worker {
    pub store: Option<Arc<dyn Store>>,
    /// Where shared files are read.
    pub shared: Vec<String>,
    /// For files on their way.
    pub tmp: PathBuf,
    pub out: Sender<Msg>,
    tx: Option<Sender<Order>>,
    /// Jobs not done yet.
    pub open: usize,
}

impl Worker {
    pub(crate) fn new(shared: Vec<String>, tmp: PathBuf, out: Sender<Msg>) -> Worker {
        Worker { store: None, shared, tmp, out, tx: None, open: 0 }
    }

    pub(crate) fn give(&mut self, job: Job) {
        self.open += 1;
        let mut what = (self.store.clone(), job);
        if let Some(tx) = &self.tx {
            match tx.send(what) {
                Ok(()) => return,
                Err(e) => what = e.0,
            }
        }
        let (tx, rx) = channel();
        let _ = tx.send(what);
        let hand = Hand { shared: self.shared.clone(), tmp: self.tmp.clone(), out: self.out.clone() };
        match std::thread::Builder::new().name("n0te-friends-drive".into()).spawn(move || hand.run(&rx)) {
            Ok(_) => self.tx = Some(tx),
            Err(e) => {
                n0te_platform::diag::error("freunde", format!("Drive: kein Thread: {e}"));
                self.open -= 1;
            }
        }
    }
}

struct Hand {
    shared: Vec<String>,
    tmp: PathBuf,
    out: Sender<Msg>,
}

impl Hand {
    fn run(self, rx: &Receiver<Order>) {
        for (store, job) in rx {
            let done = self.work(store.as_deref(), job);
            if self.out.send(Msg::Drive(done)).is_err() {
                return;
            }
        }
    }

    fn work(&self, store: Option<&dyn Store>, job: Job) -> Done {
        match job {
            Job::Put { item, wire } => {
                let how = store.ok_or(Bad::Account).and_then(|s| self.put(s, &wire));
                Done::Put { item, hash: parcel_hash(&wire), size: wire.len() as u32, how }
            }
            Job::Fetch { place, hash, size } => {
                let how = self.fetch(&place, hash, size);
                Done::Fetch { place, how }
            }
            Job::Give { person, offer, path } => {
                let how = store.ok_or(Bad::Account).and_then(|s| self.give(s, &offer, &path));
                Done::Give { person, offer, how }
            }
            Job::Take { person, offer, place, to } => {
                let how = self.take(&offer, &place, &to);
                Done::Take { person, offer, to, how }
            }
            Job::Remove { place, names } => {
                let ok = store.is_some_and(|s| names.iter().all(|n| s.remove(n).is_ok()));
                Done::Remove { place, ok }
            }
            Job::Sweep { before } => {
                let ok = store.is_some_and(|s| s.list().is_ok_and(|l| l.iter().filter(|(_, at)| *at > 0 && *at < before).all(|(n, _)| s.remove(n).is_ok())));
                Done::Sweep { ok }
            }
        }
    }

    fn put(&self, store: &dyn Store, wire: &[u8]) -> Result<There, Bad> {
        let name = new_name();
        let id = store.publish(&name, wire).map_err(|e| self.say("hochladen", &e))?;
        let place = format!("{PREFIX}{id}");
        // As with relays: it lies ready once someone without an account can read it.
        match self.fetch(&place, parcel_hash(wire), wire.len() as u32) {
            Ok(_) => Ok(There { names: vec![name], place, bytes: wire.len() as u64 }),
            Err(b) => {
                let _ = store.remove(&name);
                Err(if b == Bad::Never { Bad::Later } else { b })
            }
        }
    }

    fn say(&self, what: &str, e: &n0te_cloud::Error) -> Bad {
        n0te_platform::diag::log("freunde", format!("Drive, {what}: {e}"));
        bad(e)
    }

    fn read(&self, id: &str, max: u64, out: &mut dyn Write) -> Result<u64, Bad> {
        let from: Vec<&str> = self.shared.iter().map(String::as_str).collect();
        read_shared(&from, id, max, out).map_err(|e| self.say("holen", &e))?.ok_or(Bad::Never)
    }

    fn fetch(&self, place: &str, hash: [u8; 16], size: u32) -> Result<Vec<u8>, Bad> {
        let size = size as usize;
        let id = ids(place, 1).filter(|_| size <= MAX_PARCEL).ok_or(Bad::Never)?;
        let mut b = Vec::new();
        self.read(id[0], size as u64, &mut b)?;
        // A web page, or half of it: perhaps it works later.
        if b.len() == size && parcel_hash(&b) == hash { Ok(b) } else { Err(Bad::Later) }
    }

    fn give(&self, store: &dyn Store, offer: &FileOffer, path: &Path) -> Result<There, Bad> {
        if offer.size > MAX_FILE {
            return Err(Bad::Never);
        }
        let file = fs::File::open(path).map_err(|_| Bad::Never)?;
        let mut up = Up { store, there: There { names: vec![], place: String::new(), bytes: 0 }, ids: vec![], buf: Vec::with_capacity(PART.min(files::sealed_size(offer.size) as usize)), bad: Bad::Never, part: |done| drop(self.out.send(Msg::Drive(Done::Part { hash: offer.hash, done, total: files::sealed_size(offer.size), giving: true }))) };
        match files::seal(offer, io::BufReader::new(file), &mut up, &mut OsRandom).ok().and_then(|()| up.send().ok()) {
            Some(()) => {
                up.there.place = format!("{PREFIX}{}", up.ids.join(","));
                Ok(up.there)
            }
            None => {
                // The file changed or isn't there any more, or Drive didn't want it.
                up.there.names.iter().for_each(|n| drop(store.remove(n)));
                Err(up.bad)
            }
        }
    }

    fn take(&self, offer: &FileOffer, place: &str, to: &Path) -> Result<(), Bad> {
        let whole = files::sealed_size(offer.size);
        if offer.size > MAX_FILE {
            return Err(Bad::Never);
        }
        let parts = ids(place, (whole as usize).div_ceil(PART)).ok_or(Bad::Never)?;
        let later = |e: io::Error| {
            n0te_platform::diag::error("freunde", format!("Datei von einem Freund: {e}"));
            Bad::Later
        };
        fs::create_dir_all(&self.tmp).map_err(later)?;
        let sealed = Tmp(self.tmp.join(new_name()));
        let mut out = BufWriter::new(fs::File::create(&sealed.0).map_err(later)?);
        let mut had = 0;
        for id in parts {
            had += self.read(id, (whole - had).min(PART as u64), &mut out)?;
            let _ = self.out.send(Msg::Drive(Done::Part { hash: offer.hash, done: had, total: whole, giving: false }));
        }
        out.flush().map_err(later)?;
        drop(out);
        let near = Tmp(to.with_file_name(format!(".{}.part", new_name())));
        let mut plain = BufWriter::new(fs::File::create(&near.0).map_err(later)?);
        match files::open(offer, io::BufReader::new(fs::File::open(&sealed.0).map_err(later)?), &mut plain).and_then(|()| Ok(plain.flush()?)) {
            Ok(()) => fs::rename(&near.0, to).map_err(later),
            Err(n0te_friends::Error::Io(e)) => Err(later(e)),
            Err(_) => Err(Bad::Later),
        }
    }
}

/// A file that doesn't stay.
struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Puts what is written into it into Drive, part by part.
struct Up<'a, F: Fn(u64)> {
    store: &'a dyn Store,
    there: There,
    ids: Vec<String>,
    buf: Vec<u8>,
    bad: Bad,
    part: F,
}

impl<F: Fn(u64)> Up<'_, F> {
    fn send(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let name = new_name();
        // Known before it is there: if it goes wrong half way, it is removed too.
        self.there.names.push(name.clone());
        match self.store.publish(&name, &self.buf) {
            Ok(id) => {
                self.ids.push(id);
                self.there.bytes += self.buf.len() as u64;
                self.buf.clear();
                (self.part)(self.there.bytes);
                Ok(())
            }
            Err(e) => {
                n0te_platform::diag::log("freunde", format!("Drive, Datei hochladen: {e}"));
                self.bad = bad(&e);
                Err(io::Error::other("Drive"))
            }
        }
    }
}

impl<F: Fn(u64)> Write for Up<'_, F> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = b.len().min(PART - self.buf.len());
        self.buf.extend_from_slice(&b[..n]);
        if self.buf.len() == PART {
            self.send()?;
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// What lies in Drive, for the settings.
pub(crate) fn lying(l: &[Lying]) -> (usize, u64) {
    l.iter().filter(|l| !l.gone).fold((0, 0), |(n, b), l| (n + 1, b + l.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_ids_and_nothing_else() {
        assert_eq!(ids("gdrive:1AbC-def_2", 1), Some(vec!["1AbC-def_2"]));
        assert_eq!(ids("gdrive:aaaaaaaa,bbbbbbbb", 2).map(|v| v.len()), Some(2));
        for bad in ["", "gdrive:", "gdrive:short", "gdrive:aaaaaaaa,", "gdrive:aaaaaaaa,bbbbbbbb", "https://example.org/aaaaaaaa", "gdrive:../../etc/passwd", "gdrive:aaaaaaaa&x=1", "gdrive:http://127.0.0.1/"] {
            assert_eq!(ids(bad, 1), None, "{bad}");
        }
    }
}
