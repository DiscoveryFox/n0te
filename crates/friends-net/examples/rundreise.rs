//! One round trip over the real relays, and over a real Google Drive if asked to: two people
//! made up for this run, random words, a new folder that is deleted at the end. Run by hand, never
//! by the tests:
//!
//!     cargo run --locked -p n0te-friends-net --example rundreise
//!     cargo run --locked -p n0te-friends-net --example rundreise -- --drive ~/n0te
//!
//! `--drive` takes a library whose cloud has a Google account. Its `cloud` folder is copied and
//! only the copy is used; in Drive only this run's own two files are made, seen and deleted.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use n0te_cloud::backend::gdrive::GDrive;
use n0te_cloud::manager::{Cloud, Factory};
use n0te_friends::*;
use n0te_friends_net::drive::Store;
use n0te_friends_net::{Config, FileNote, Host, Mode, Net, system_clock};

type Res<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default)]
struct Ears(Mutex<Vec<Event>>, Mutex<Vec<FileNote>>);
impl Host for Ears {
    fn event(&self, e: Event) {
        self.0.lock().unwrap().push(e);
    }
    fn file(&self, n: FileNote) {
        self.1.lock().unwrap().push(n);
    }
}

struct Someone {
    friends: Arc<Mutex<Friends>>,
    net: Net,
    ears: Arc<Ears>,
    dir: PathBuf,
}
impl Someone {
    fn f(&self) -> MutexGuard<'_, Friends> {
        self.friends.lock().unwrap()
    }
    fn id(&self) -> PersonId {
        self.f().my_card().person
    }
    fn with<T>(&self, f: impl FnOnce(&mut Friends, Millis) -> T) -> T {
        let r = f(&mut self.f(), now());
        self.net.poke();
        r
    }
    fn send(&self, to: &PersonId, part: Part) -> Res<MsgId> {
        Ok(self.with(|f, now| {
            let chat = f.chat_with(to);
            f.send(&chat, vec![part], None, now)
        })?)
    }
    fn relays(&self) {
        for r in self.net.status().relays {
            println!("    {:28} {:?} {}", r.name, r.state, r.trouble);
        }
    }
}

struct Beside(Endpoint);
impl Way for Beside {
    fn id(&self) -> String {
        "direct".into()
    }
    fn kind(&self) -> WayKind {
        WayKind::Direct
    }
    fn limit(&self) -> usize {
        1 << 20
    }
    fn delay(&self) -> Millis {
        0
    }
    fn reaches(&self, to: &Target) -> bool {
        to.endpoints.contains(&self.0)
    }
}

/// Only what this run put there: the user's own friends' files are neither seen nor touched.
struct Mine(GDrive, Mutex<BTreeSet<String>>);
impl Store for Mine {
    fn publish(&self, name: &str, data: &[u8]) -> n0te_cloud::Result<String> {
        // Noted first: an answer that got lost leaves something to clear up too.
        self.1.lock().unwrap().insert(name.to_string());
        Store::publish(&self.0, name, data)
    }
    fn remove(&self, name: &str) -> n0te_cloud::Result<()> {
        if !self.1.lock().unwrap().contains(name) {
            return Ok(());
        }
        Store::remove(&self.0, name)
    }
    fn list(&self) -> n0te_cloud::Result<Vec<(String, u64)>> {
        let mine = self.1.lock().unwrap().clone();
        Ok(Store::list(&self.0)?.into_iter().filter(|(n, _)| mine.contains(n)).collect())
    }
}

fn now() -> Millis {
    system_clock()()
}

fn wait(what: &str, most: u64, there: impl Fn() -> bool) -> Res<()> {
    let t = Instant::now();
    while !there() {
        if t.elapsed() > Duration::from_secs(most) {
            return Err(format!("{what}: nicht in {most} s").into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("  {what}: {:.1} s", t.elapsed().as_secs_f32());
    Ok(())
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    OsRandom.fill(&mut b);
    b
}

/// The Google account of the library at `root`, by a copy of its cloud folder.
/// (It asks the cloud for tokens: both have to stay.)
fn drive(root: &Path, dir: &Path) -> Res<(Arc<Cloud>, GDrive)> {
    let to = dir.join("library").join("cloud");
    std::fs::create_dir_all(&to)?;
    for e in std::fs::read_dir(root.join("cloud"))? {
        let e = e?;
        if e.file_type()?.is_file() {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    let none: Factory = Arc::new(|_, _| Err(n0te_cloud::Error::Invalid("rundreise".into())));
    let c = Cloud::open(&dir.join("library"), "rundreise", "rundreise", Arc::new(|_| {}), none)?;
    let d = c.drive().ok_or("In dieser Bibliothek ist kein Google-Konto verknüpft (oder die Cloud ist angehalten).")?.1;
    Ok((c, d))
}

fn main() {
    let dir = std::env::temp_dir().join(format!("n0te-rundreise-{}", std::process::id()));
    let made = std::fs::create_dir(&dir).map_err(Into::into).and_then(|()| private(&dir));
    let r = made.and_then(|()| run(&dir));
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = r {
        println!("\nNICHT GEKLAPPT: {e}");
        std::process::exit(1);
    }
    println!("\nAlles angekommen.");
}

/// It holds a copy of the cloud's keys for a minute.
fn private(dir: &Path) -> Res<()> {
    #[cfg(unix)]
    std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    let _ = dir;
    Ok(())
}

fn run(dir: &Path) -> Res<()> {
    n0te_platform::paths::keep_apart(&dir.join("home"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let library = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => None,
        ["--drive", root] => Some(PathBuf::from(root)),
        _ => return Err("Aufruf: rundreise [--drive BIBLIOTHEK]".into()),
    };
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;

    // Two people who sat side by side: everything up to here stays on this computer.
    let mut two = vec![];
    for name in ["Test A", "Test B"] {
        let e: [u8; 32] = random();
        two.push((Friends::create(&dir.join(name).join("friends"), name, 0xFF336699, e, "Test", now(), Box::new(OsRandom))?, e, name));
    }
    let link = two[0].0.make_code(now())?;
    two[1].0.add_friend(&Code::parse(&link)?, now())?;
    beside(&mut two)?;
    let (a, b) = (two[0].0.my_card().person, two[1].0.my_card().person);
    two[0].0.confirm(&b, now())?;
    two[1].0.confirm(&a, now())?;
    beside(&mut two)?;
    if two[0].0.friend(&b).is_none() || two[1].0.friend(&a).is_none() {
        return Err("Die beiden wurden keine Freunde.".into());
    }
    let mut people = vec![];
    for (f, _, name) in two {
        let (friends, ears, dir) = (Arc::new(Mutex::new(f)), Arc::<Ears>::default(), dir.join(name));
        let net = Net::start(friends.clone(), Config::new(&dir.join("net")), rt.handle().clone(), ears.clone())?;
        net.mode(Mode::Asleep);
        people.push(Someone { friends, net, ears, dir });
    }
    let (a, b) = (&people[0], &people[1]);
    let out = trip(a, b, library.as_deref(), dir);
    println!("\nVermittler, wie A sie sah:");
    a.relays();
    println!("Vermittler, wie B sie sah:");
    b.relays();
    a.net.stop();
    b.net.stop();
    rt.shutdown_timeout(Duration::from_secs(2));
    out
}

fn beside(two: &mut [(Friends, Endpoint, &str)]) -> Res<()> {
    let ends = [two[0].1, two[1].1];
    two[0].0.met(&ends[1], now())?;
    two[1].0.met(&ends[0], now())?;
    for _ in 0..20 {
        for (from, to) in [(0, 1), (1, 0)] {
            for d in two[from].0.pump(now(), &[&Beside(ends[to])]) {
                for w in &d.wires {
                    let _ = two[to].0.receive(w, Some(&ends[from]), now());
                }
                two[from].0.sent(d.ticket, Outcome::Handed, now())?;
            }
        }
    }
    for t in two {
        t.0.events();
    }
    Ok(())
}

fn trip(a: &Someone, b: &Someone, library: Option<&Path>, dir: &Path) -> Res<()> {
    let (ia, ib) = (a.id(), b.id());
    println!("Über die Vermittler, nie beide zugleich:");
    let text = format!("Rundreise {}", random::<16>().iter().map(|b| format!("{b:02x}")).collect::<String>());
    let m = a.send(&ib, Part::Text(text.clone()))?;
    let state = |m: &MsgId| {
        let f = a.f();
        f.states(&f.chat_with(&ib), m).first().map(|s| s.1)
    };
    let look = |who: &Someone, name: &str| {
        let t = Instant::now();
        let r = who.net.round(Duration::from_secs(120));
        println!("  {name} sieht nach: {:.1} s, {} neu, {} wartet, {}", t.elapsed().as_secs_f32(), r.messages, r.waiting, if r.finished { "fertig" } else { "nicht fertig" });
    };
    look(a, "A");
    println!("  A sagt: {:?}", state(&m));
    look(b, "B");
    let has = {
        let f = b.f();
        f.chat(&f.chat_with(&ia)).is_some_and(|c| c.messages(None, 10).iter().any(|x| x.parts.iter().any(|p| matches!(p, Part::Text(t) if *t == text))))
    };
    if !has {
        return Err("Die Nachricht kam nicht an.".into());
    }
    look(a, "A");
    println!("  A sagt: {:?}", state(&m));
    if state(&m) != Some(State::Arrived) {
        return Err("Die Quittung kam nicht zurück.".into());
    }

    println!("Beide zugleich:");
    a.net.mode(Mode::Awake);
    b.net.mode(Mode::Awake);
    let came = |e: &Event| matches!(e, Event::Message { .. });
    let count = || b.ears.0.lock().unwrap().iter().filter(|e| came(e)).count();
    let before = count();
    let m = a.send(&ib, Part::Text("Noch eine".into()))?;
    wait("angekommen", 180, || count() > before)?;
    wait("quittiert", 180, || state(&m) == Some(State::Arrived))?;

    let Some(library) = library else { return Ok(()) };
    println!("Eine Datei über Google Drive:");
    let (_cloud, d) = drive(library, dir)?;
    let store = Arc::new(Mine(d, Mutex::default()));
    let r = file(a, b, store.clone());
    // Whatever happened, nothing of this run stays there.
    let left = Store::list(&*store)?;
    println!("  danach noch in Drive: {} (wird gelöscht)", left.len());
    for (n, _) in left {
        Store::remove(&*store, &n)?;
    }
    r
}

fn file(a: &Someone, b: &Someone, store: Arc<Mine>) -> Res<()> {
    let (ia, ib) = (a.id(), b.id());
    a.net.drive(Some(store));
    let data: Vec<u8> = (0..300_000 / 32).flat_map(|_| random::<32>()).collect();
    let from = a.dir.join("Zufall.bin");
    std::fs::write(&from, &data)?;
    let offer = files::offer("Zufall.bin", FileKind::File, 0, &data[..], &mut OsRandom)?;
    let m = a.send(&ib, Part::File(offer.clone()))?;
    let events = |x: &Someone, f: &dyn Fn(&Event) -> bool| x.ears.0.lock().unwrap().iter().any(f);
    let offered = || {
        let f = b.f();
        f.chat(&f.chat_with(&ia)).is_some_and(|c| c.message(&m).is_some())
    };
    wait("angeboten", 180, offered)?;
    b.with(|f, now| {
        let chat = f.chat_with(&ia);
        f.want_file(&chat, &m, &offer.hash, now)
    })?;
    wait("erbeten", 180, || events(a, &|e| matches!(e, Event::FileWanted { .. })))?;
    a.net.give_file(ib, offer.clone(), &from);
    let place = || b.ears.0.lock().unwrap().iter().find_map(|e| if let Event::FileReady { place, .. } = e { Some(place.clone()) } else { None });
    wait("liegt in Drive bereit", 300, || place().is_some())?;
    let to = b.dir.join("Zufall von A.bin");
    b.net.take_file(ia, offer, &place().ok_or("weg")?, &to);
    wait("geholt", 300, || b.ears.1.lock().unwrap().iter().any(|n| matches!(n, FileNote::Here { .. } | FileNote::Failed { .. })))?;
    if std::fs::read(&to).ok().as_deref() != Some(&data[..]) {
        return Err("Die Datei kam nicht heil an.".into());
    }
    Ok(())
}
