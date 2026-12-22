//! Files between friends: offered in a message, brought when somebody taps them. Straight from
//! device to device if both are there, else through the giver's Drive, else once they meet.
//! Sealed the same way on every road (`n0te_friends::files`), so nobody in between learns
//! anything, and whole or not at all.
//!
//! `files/out/<hash>` holds what this device offered, `files/in/<hash>/<name>` what came.

use std::io::{Read, Write};

use iroh::endpoint::RecvStream;
use n0te_core::friends::{File as Shown, FileState};
use n0te_friends::{FileKind, OsRandom, files as sealed};
use n0te_friends_net::FileNote;

use super::links::{FILE, Link, ours};
use super::notes::{Give, Offered, Want};
use super::*;

/// The other side doesn't have it any more (said in place of where it lies).
const GONE: &str = "gone";
/// How long a file stays ready to be fetched.
const DAYS: Millis = 45 * n0te_friends::DAY;
/// A file that doesn't move for so long is given up; it begins anew the next time.
const STALL: Duration = Duration::from_secs(45);
const CHUNK: usize = 64 << 10;
/// Between two words about how far it is.
const TICK: Duration = Duration::from_millis(300);

/// The start of a file's stream.
#[derive(Serialize, Deserialize)]
struct Head {
    hash: [u8; 32],
    /// Of the sealed file.
    size: u64,
}

pub(super) fn hash_of(text: &str) -> Option<[u8; 32]> {
    data_encoding::HEXLOWER.decode(text.as_bytes()).ok()?.try_into().ok()
}

/// A file as its message says.
pub(super) fn plain(o: &FileOffer) -> Shown {
    let what = match o.kind {
        FileKind::File => "file",
        FileKind::Pdf => "pdf",
        FileKind::Sheets => "sheets",
        FileKind::Notebook => "notebook",
        FileKind::Picture => "picture",
    };
    Shown { hash: hex(&o.hash), name: o.name.clone(), size: o.size, what: what.into(), pages: o.pages, ..Shown::default() }
}

impl Run {
    fn out(&self, hash: &[u8; 32]) -> PathBuf {
        self.dir.join("files").join("out").join(hex(hash))
    }
    fn inbox(&self, hash: &[u8; 32]) -> PathBuf {
        self.dir.join("files").join("in").join(hex(hash))
    }

    /// Takes a file up to offer it: hashed and kept until friends have fetched it (a copy that
    /// shares the disk space where the system can do that).
    pub fn offer(&self, path: &Path, name: &str, what: FileKind, pages: u32) -> Result<FileOffer> {
        let name = if name.is_empty() { path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() } else { name.to_string() };
        let offer = sealed::offer(&name, what, pages, std::fs::File::open(path)?, &mut OsRandom).map_err(super::plain)?;
        let to = self.out(&offer.hash);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::copy(path, &to)?;
        let _ = n0te_platform::fs::make_private(&to);
        let now = self.now();
        self.note(|n| {
            n.offers.insert(hex(&offer.hash), Offered { path: to.to_string_lossy().into_owned(), at: now });
        });
        Ok(offer)
    }

    /// Asks for a file in a message.
    pub fn want(&self, chat: &ChatId, m: &n0te_friends::MsgId, hash: &[u8; 32]) -> Result<()> {
        let (person, offer) = self
            .read(|f| {
                let m = f.chat(chat)?.message(m)?;
                m.parts.into_iter().find_map(|p| if let n0te_friends::Part::File(o) = p { (o.hash == *hash).then_some((m.person, o)) } else { None })
            })
            .ok_or_else(|| Error::Invalid("Das gibt es nicht mehr.".into()))?;
        if self.shown(&offer, false).state == FileState::Here {
            return Ok(());
        }
        let now = self.now();
        self.note(|n| {
            n.wants.insert(hex(hash), Want { person: person.to_string(), offer, since: now, path: String::new(), gone: false, failed: false });
        });
        if let Err(e) = self.change(|f, now| f.want_file(chat, m, hash, now)) {
            self.note(|n| n.wants.remove(&hex(hash)));
            return Err(e);
        }
        self.say(News::File { hash: hex(hash), state: FileState::Asked, done: 0, total: 0, path: String::new() });
        Ok(())
    }

    /// A file as the screens show it.
    pub fn shown(&self, o: &FileOffer, mine: bool) -> Shown {
        let hash = hex(&o.hash);
        let done = lock(&self.moving).get(&o.hash).copied();
        let n = lock(&self.notes);
        let there = |p: &str| !p.is_empty() && Path::new(p).is_file();
        let (state, path) = match (n.wants.get(&hash), n.offers.get(&hash)) {
            (Some(w), _) if there(&w.path) => (FileState::Here, w.path.clone()),
            (_, Some(o)) if there(&o.path) => (FileState::Here, o.path.clone()),
            _ if mine => (FileState::Gone, String::new()),
            (Some(_), _) if done.is_some() => (FileState::Coming, String::new()),
            (Some(w), _) if w.gone => (FileState::Gone, String::new()),
            (Some(w), _) if w.failed => (FileState::Failed, String::new()),
            // (It was here and somebody deleted it.)
            (Some(w), _) if w.path.is_empty() => (FileState::Asked, String::new()),
            _ => (FileState::Offered, String::new()),
        };
        Shown { state, done: done.unwrap_or(0), path, ..plain(o) }
    }

    fn progress(&self, hash: [u8; 32], done: u64, total: u64) {
        lock(&self.moving).insert(hash, done);
        self.say(News::File { hash: hex(&hash), state: FileState::Coming, done, total, path: String::new() });
    }

    /// The end of a file's way here.
    fn landed(&self, person: &PersonId, hash: &[u8; 32], path: Option<&Path>, gone: bool) {
        lock(&self.moving).remove(hash);
        let path = path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let here = !path.is_empty();
        self.note(|n| {
            if let Some(w) = n.wants.get_mut(&hex(hash)).filter(|w| w.path.is_empty() && w.person == person.to_string()) {
                (w.path, w.gone, w.failed) = (path.clone(), gone, !here && !gone);
            }
        });
        let state = if here { FileState::Here } else if gone { FileState::Gone } else { FileState::Failed };
        self.say(News::File { hash: hex(hash), state, done: 0, total: 0, path });
    }

    /// The file this device asked that person for and hasn't got.
    fn wanted_from(&self, p: &PersonId, hash: &[u8; 32]) -> Option<FileOffer> {
        lock(&self.notes).wants.get(&hex(hash)).filter(|w| w.path.is_empty() && w.person == p.to_string()).map(|w| w.offer.clone())
    }

    fn landing(&self, offer: &FileOffer) -> std::io::Result<PathBuf> {
        let dir = self.inbox(&offer.hash);
        std::fs::create_dir_all(&dir)?;
        Ok(dir.join(sealed::safe_name(&offer.name)))
    }
}

/// Old copies go when friends are opened; what came from friends stays.
pub(super) fn tidy(run: &Run) {
    let now = run.now();
    let old: Vec<(String, String)> = lock(&run.notes).offers.iter().filter(|(_, o)| now.saturating_sub(o.at) > DAYS).map(|(h, o)| (h.clone(), o.path.clone())).collect();
    for (h, p) in old {
        let _ = std::fs::remove_file(p);
        run.note(|n| n.offers.remove(&h));
    }
}

/// A friend tapped a file of ours. It may lie on another device of ours: that one hears of it if
/// it isn't here (`pass`).
pub(super) fn wanted(run: &Arc<Run>, person: PersonId, offer: FileOffer, pass: bool) {
    let known = lock(&run.notes).offers.get(&hex(&offer.hash)).map(|o| o.path.clone());
    let now = run.now();
    match known {
        Some(p) if !Path::new(&p).is_file() => {
            let _ = run.change(|f, now| f.file_ready(&person, &offer.hash, GONE, now));
        }
        Some(_) => {
            run.note(|n| {
                n.gives.retain(|g| g.person != person.to_string() || g.offer.hash != offer.hash);
                n.gives.push(Give { person: person.to_string(), offer: offer.clone(), since: now, drive: false });
            });
            give(run, &person, &offer);
        }
        None if pass => {
            // Kept, for own devices that come later.
            run.note(|n| {
                n.gives.retain(|g| g.person != person.to_string() || g.offer.hash != offer.hash);
                n.gives.push(Give { person: person.to_string(), offer: offer.clone(), since: now, drive: false });
            });
            for e in run.links.own() {
                pass_on(run, &e, person, &offer);
            }
        }
        None => {}
    }
}

fn pass_on(run: &Run, e: &n0te_friends::Endpoint, person: PersonId, offer: &FileOffer) {
    run.links.to_own(e, ours(&Ours::Wanted { person, offer: offer.clone() }));
}

/// An own device came: what friends want and this one hasn't got.
pub(super) fn met_own(run: &Run, e: &n0te_friends::Endpoint) {
    for (g, p) in open_gives(run) {
        if !lock(&run.notes).offers.contains_key(&hex(&g.offer.hash)) {
            pass_on(run, e, p, &g.offer);
        }
    }
}

fn open_gives(run: &Run) -> Vec<(Give, PersonId)> {
    lock(&run.notes).gives.iter().filter_map(|g| Some((g.clone(), g.person.parse().ok()?))).collect()
}

/// A friend came: what they still wait for.
pub(super) fn met(run: &Arc<Run>, p: &PersonId) {
    for (g, _) in open_gives(run).into_iter().filter(|(_, x)| x == p) {
        give(run, p, &g.offer);
    }
}

/// A Drive was linked.
pub(super) fn give_all(run: &Arc<Run>) {
    for (g, p) in open_gives(run) {
        give(run, &p, &g.offer);
    }
}

fn given(run: &Run, person: &PersonId, hash: &[u8; 32]) {
    run.note(|n| n.gives.retain(|g| g.person != person.to_string() || g.offer.hash != *hash));
}

/// Brings a file, if there is a road for it now.
fn give(run: &Arc<Run>, person: &PersonId, offer: &FileOffer) {
    let path = run.out(&offer.hash);
    if !path.is_file() {
        return;
    }
    // Straight there. (The person may be connected with a device that didn't ask: it doesn't take
    // it, so all of them are tried.)
    let links = run.links_of(person);
    if !links.is_empty() {
        let (run, person, offer) = (run.clone(), *person, offer.clone());
        run.rt.clone().spawn(async move {
            for l in links {
                if stream(&run, &l, &offer, &path).await {
                    return given(&run, &person, &offer.hash);
                }
            }
            through_drive(&run, &person, &offer, &path);
        });
    } else {
        through_drive(run, person, offer, &path);
    }
}

fn through_drive(run: &Run, person: &PersonId, offer: &FileOffer, path: &Path) {
    let may = run.drive.load(Ordering::Relaxed) && run.read(|f| f.settings().drive);
    let mut first = false;
    if may {
        run.note(|n| {
            if let Some(g) = n.gives.iter_mut().find(|g| g.person == person.to_string() && g.offer.hash == offer.hash) {
                first = !std::mem::replace(&mut g.drive, true);
            }
        });
    }
    if first {
        run.net.give_file(*person, offer.clone(), path);
    }
}

/// Sends a file over a connection. True: the other end took all of it.
async fn stream(run: &Arc<Run>, link: &Link, offer: &FileOffer, path: &Path) -> bool {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(4);
    let (o, p) = (offer.clone(), path.to_path_buf());
    let seal = tokio::task::spawn_blocking(move || -> n0te_friends::Result<()> {
        let to = std::io::BufWriter::with_capacity(CHUNK, Pipe(tx));
        sealed::seal(&o, std::fs::File::open(p)?, to, &mut OsRandom)
    });
    let head = postcard::to_allocvec(&Head { hash: offer.hash, size: sealed::sealed_size(offer.size) }).expect("serializable");
    let go = async {
        let mut s = link.conn.open_uni().await.ok()?;
        // Words go before files.
        let _ = s.set_priority(-1);
        s.write_all(&[FILE, head.len() as u8]).await.ok()?;
        s.write_all(&head).await.ok()?;
        while let Some(b) = rx.recv().await {
            tokio::time::timeout(STALL, s.write_all(&b)).await.ok()?.ok()?;
        }
        // Ended whole, or not at all.
        Some(s)
    };
    let s = go.await;
    drop(rx);
    let whole = matches!(seal.await, Ok(Ok(())));
    let Some(mut s) = s else { return false };
    if !whole {
        let _ = s.reset(1u32.into());
        run.say(News::Changed);
        return false;
    }
    if s.finish().is_err() {
        return false;
    }
    // None: read to the end over there.
    matches!(tokio::time::timeout(STALL, s.stopped()).await, Ok(Ok(None)))
}

/// Takes a file from a friend's stream: only one that was asked for, from whom it was asked of.
pub(super) async fn take(run: Arc<Run>, from: n0te_friends::Endpoint, mut s: RecvStream) {
    let head = async {
        let mut n = [0u8; 1];
        s.read_exact(&mut n).await.ok()?;
        let mut b = vec![0u8; n[0] as usize];
        s.read_exact(&mut b).await.ok()?;
        postcard::from_bytes::<Head>(&b).ok()
    };
    let head = tokio::time::timeout(STALL, head).await.ok().flatten();
    let what = head.and_then(|h| {
        let p = run.person_of(&from).or_else(|| run.mate_of(&from))?;
        let o = run.wanted_from(&p, &h.hash)?;
        // One at a time of each.
        let free = !lock(&run.moving).contains_key(&h.hash);
        (free && h.size == sealed::sealed_size(o.size)).then_some((p, o, h.size))
    });
    let Some((person, offer, size)) = what else {
        let _ = s.stop(1u32.into());
        return;
    };
    run.progress(offer.hash, 0, size);
    let (tx, rx) = tokio::sync::mpsc::channel::<Vec<u8>>(4);
    let (r, o) = (run.clone(), offer.clone());
    let open = tokio::task::spawn_blocking(move || -> n0te_friends::Result<PathBuf> {
        let to = r.landing(&o)?;
        let part = to.with_file_name(".part");
        let how = std::fs::File::create(&part).map_err(n0te_friends::Error::from).and_then(|f| {
            let mut f = std::io::BufWriter::new(f);
            sealed::open(&o, Drip { rx, left: Vec::new(), at: 0 }, &mut f)?;
            f.flush()?;
            Ok(())
        });
        if let Err(e) = how {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        let _ = n0te_platform::fs::make_private(&part);
        std::fs::rename(&part, &to)?;
        Ok(to)
    });
    let (mut done, mut told) = (0u64, Instant::now());
    let mut buf = vec![0u8; CHUNK];
    loop {
        match tokio::time::timeout(STALL, s.read(&mut buf)).await {
            Ok(Ok(Some(n))) => {
                done += n as u64;
                if done > size || tx.send(buf[..n].to_vec()).await.is_err() {
                    let _ = s.stop(2u32.into());
                    break;
                }
                if told.elapsed() > TICK {
                    told = Instant::now();
                    run.progress(offer.hash, done, size);
                }
            }
            _ => break,
        }
    }
    drop(tx);
    match open.await {
        Ok(Ok(path)) => {
            run.landed(&person, &offer.hash, Some(&path), false);
            // Whatever the giver put into Drive for it can go.
            let _ = run.change(|f, now| f.file_taken(&person, &offer.hash, now));
        }
        _ => run.landed(&person, &offer.hash, None, false),
    }
}

/// A friend says where a file lies.
pub(super) fn ready(run: &Run, person: &PersonId, hash: &[u8; 32], place: &str) {
    let Some(offer) = run.wanted_from(person, hash) else { return };
    if place == GONE {
        return run.landed(person, hash, None, true);
    }
    if let Ok(to) = run.landing(&offer) {
        run.progress(*hash, 0, sealed::sealed_size(offer.size));
        run.net.take_file(*person, offer, place, &to);
    }
}

/// The driver's word about files in Drive.
pub(super) fn told(run: &Run, n: FileNote) {
    match n {
        FileNote::Progress { hash, done, total, giving: false } => run.progress(hash, done, total),
        FileNote::Progress { .. } => {}
        FileNote::Here { person, hash, path } => run.landed(&person, &hash, Some(&path), false),
        FileNote::Failed { person, hash, gone } => run.landed(&person, &hash, None, gone),
        FileNote::Given { person, hash, ok: true } => given(run, &person, &hash),
        // Drive wouldn't take it: once they meet.
        FileNote::Given { person, hash, ok: false } => run.note(|n| {
            for g in n.gives.iter_mut().filter(|g| g.person == person.to_string() && g.offer.hash == hash) {
                g.since = g.since.max(1);
            }
        }),
    }
}

/// A writer into a channel (the sealing is not async).
struct Pipe(tokio::sync::mpsc::Sender<Vec<u8>>);

impl Write for Pipe {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.blocking_send(b.to_vec()).map_err(|_| std::io::ErrorKind::BrokenPipe)?;
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// And a reader out of one.
struct Drip {
    rx: tokio::sync::mpsc::Receiver<Vec<u8>>,
    left: Vec<u8>,
    at: usize,
}

impl Read for Drip {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        while self.at == self.left.len() {
            match self.rx.blocking_recv() {
                Some(v) => (self.left, self.at) = (v, 0),
                None => return Ok(0),
            }
        }
        let n = b.len().min(self.left.len() - self.at);
        b[..n].copy_from_slice(&self.left[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}
