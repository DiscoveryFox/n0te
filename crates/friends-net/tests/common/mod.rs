//! Relays, a Drive and people on this machine. Nothing here leaves 127.0.0.1.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU16, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use k256::schnorr::{Signature, VerifyingKey};
use n0te_friends::testing::SeededRandom;
use n0te_friends::*;
use n0te_friends_net::drive::Store;
use n0te_friends_net::{Config, FileNote, Host, Mode, Net, Network, Pace, Relay, Road, plan};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;
use tokio_websockets::{Message, ServerBuilder, WebSocketStream};

pub fn real_now() -> Millis {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as Millis
}

/// Waits until something is so.
#[track_caller]
pub fn until(what: &str, f: impl FnMut() -> bool) {
    until_in(30, what, f);
}
pub fn until_in(seconds: u64, what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(seconds);
    while !f() {
        assert!(Instant::now() < end, "waited too long: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Long enough for something to happen that mustn't.
pub fn a_while() {
    std::thread::sleep(Duration::from_millis(600));
}

// --- a relay ---------------------------------------------------------------------------------

/// What a relay does wrong.
#[derive(Debug, Clone, Default)]
pub struct How {
    /// Says yes and keeps nothing.
    pub forgets: bool,
    /// Says no, with these words.
    pub refuses: Option<&'static str>,
    /// Wants to know who writes and asks.
    pub auth: bool,
    /// Answers the first request with this status instead of a connection.
    pub status: Option<u16>,
    /// Takes the connection and never says anything.
    pub silent: bool,
    /// Changes what it gives out.
    pub corrupt: bool,
    /// Never stops sending when it is asked something.
    pub floods: bool,
    /// Talks without end once someone is on the line.
    pub chatters: bool,
    /// Hangs up as soon as someone is on the line.
    pub drops: bool,
    /// Says things that aren't Nostr.
    pub babbles: bool,
    /// Gives everything twice.
    pub twice: bool,
    /// Takes no whole pieces, only short letters.
    pub small: bool,
    /// At most so many events per question (0: 500).
    pub page: usize,
    /// How far its clock is off, in seconds.
    pub clock: i64,
    /// Doesn't say what time it is.
    pub no_date: bool,
    /// Hangs up after so many messages (0: never).
    pub hangs_up: usize,
}

#[derive(Default)]
pub struct Seen {
    pub events: Vec<Value>,
    pub how: How,
    pub connections: usize,
    /// Which mailboxes each connection asked for.
    pub asked: Vec<(usize, Vec<String>)>,
    pub published: usize,
    pub pings: usize,
    /// Every text a client sent.
    pub texts: Vec<String>,
    lines: Vec<(usize, String, Value, tokio::sync::mpsc::UnboundedSender<String>)>,
}

#[derive(Clone)]
pub struct FakeRelay {
    pub port: u16,
    seen: Arc<Mutex<Seen>>,
    open: Arc<AtomicUsize>,
    /// Shared with the people: the world's clock.
    world: Arc<AtomicI64>,
}

fn text(v: Value) -> Message {
    Message::text(v.to_string())
}

/// As the real ones do it: id and signature have to be right.
fn valid(e: &Value) -> bool {
    let part = |k: &str| data_encoding::HEXLOWER.decode(e[k].as_str().unwrap_or("").as_bytes()).unwrap_or_default();
    let id = Sha256::digest(json!([0, e["pubkey"], e["created_at"], e["kind"], e["tags"], e["content"]]).to_string());
    let Ok(key) = VerifyingKey::from_slice(&part("pubkey")) else { return false };
    let Ok(sig) = Signature::try_from(&part("sig")[..]) else { return false };
    part("id") == id[..] && key.verify_raw(&id, &sig).is_ok()
}

fn matches(f: &Value, e: &Value) -> bool {
    let among = |list: &Value, x: &Value| list.as_array().is_none_or(|l| l.contains(x));
    let p = e["tags"].as_array().unwrap().iter().find(|t| t[0] == "p").map(|t| t[1].clone()).unwrap_or_default();
    let at = e["created_at"].as_u64().unwrap();
    among(&f["ids"], &e["id"]) && among(&f["kinds"], &e["kind"]) && among(&f["#p"], &p) && f["since"].as_u64().is_none_or(|s| at >= s) && f["until"].as_u64().is_none_or(|u| at <= u)
}

impl FakeRelay {
    pub fn see(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap()
    }
    pub fn how(&self, how: How) {
        self.see().how = how;
    }
    pub fn open(&self) -> usize {
        self.open.load(SeqCst)
    }
    pub fn relay(&self) -> Relay {
        Relay::local(self.port)
    }
    pub fn name(&self) -> String {
        self.relay().name().into()
    }

    async fn serve(self, l: TcpListener) {
        while let Ok((tcp, _)) = l.accept().await {
            let me = self.clone();
            tokio::spawn(async move {
                me.open.fetch_add(1, SeqCst);
                me.client(tcp).await;
                me.open.fetch_sub(1, SeqCst);
            });
        }
    }

    fn now(&self) -> u64 {
        ((real_now() as i64 + self.world.load(SeqCst)) / 1000 + self.see().how.clock) as u64
    }

    async fn client(&self, mut tcp: TcpStream) -> Option<()> {
        let how = self.see().how.clone();
        let n = {
            let mut s = self.see();
            s.connections += 1;
            s.connections
        };
        if how.silent {
            let mut b = [0; 1024];
            while tcp.read(&mut b).await.is_ok_and(|n| n > 0) {}
            return None;
        }
        if let Some(status) = how.status {
            let _ = tcp.read(&mut [0; 2048]).await;
            let _ = tcp.write_all(format!("HTTP/1.1 {status} No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await;
            return None;
        }
        let mut b = ServerBuilder::new();
        if !how.no_date {
            b = b.add_header("date".parse().unwrap(), http_date(self.now()).parse().unwrap()).unwrap();
        }
        let (_, mut ws) = b.accept(tcp).await.ok()?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let mut signed_in = !how.auth;
        if how.auth {
            ws.send(text(json!(["AUTH", format!("challenge-{n}")]))).await.ok()?;
        }
        if how.babbles {
            for t in ["", "null", "[]", "{", "[\"EVENT\"]", "[\"EVENT\",1,{}]", "[\"OK\"]", "[\"EOSE\",{\"a\":[]}]", "[[[[[[]]]]]]", "[\"NOTICE\",\"\u{202e}\\u0007hallo\"]", "[\"EVENT\",\"q1\",{\"kind\":1059,\"tags\":[[\"p\"]],\"content\":\"%%%\",\"created_at\":-5}]"] {
                ws.send(Message::text(t.to_string())).await.ok()?;
            }
            ws.send(Message::binary(vec![0u8; 100_000])).await.ok()?;
        }
        let mut count = 0;
        loop {
            tokio::select! {
                t = rx.recv() => ws.send(Message::text(t?)).await.ok()?,
                m = ws.next() => {
                    let Some(Ok(m)) = m else { break };
                    if m.is_ping() {
                        self.see().pings += 1;
                    }
                    let Some(t) = m.as_text() else { if m.is_close() { break } else { continue } };
                    count += 1;
                    if how.hangs_up > 0 && count > how.hangs_up {
                        break;
                    }
                    self.see().texts.push(t.into());
                    let v: Value = serde_json::from_str(t).unwrap();
                    self.hear(&mut ws, n, &v, &mut signed_in, &tx).await?;
                }
            }
        }
        self.see().lines.retain(|l| l.0 != n);
        Some(())
    }

    async fn hear(&self, ws: &mut WebSocketStream<TcpStream>, n: usize, v: &Value, signed_in: &mut bool, tx: &tokio::sync::mpsc::UnboundedSender<String>) -> Option<()> {
        let how = self.see().how.clone();
        match v[0].as_str().unwrap() {
            "AUTH" => {
                let e = &v[1];
                assert!(valid(e) && e["kind"] == 22242 && e["tags"][0][1] == format!("ws://{}", self.name()) && e["tags"][1][1] == format!("challenge-{n}"));
                *signed_in = true;
                ws.send(text(json!(["OK", e["id"], true, ""]))).await.ok()?;
            }
            "EVENT" => {
                let e = v[1].clone();
                let no = if !*signed_in {
                    Some("auth-required: who are you?")
                } else if let Some(r) = how.refuses {
                    Some(r)
                } else if !valid(&e) {
                    Some("invalid: bad signature")
                } else if e["created_at"].as_u64().unwrap() > self.now() + 900 {
                    Some("invalid: created_at too far in the future")
                } else if e["created_at"].as_u64().unwrap() + 3 * 86_400 < self.now() {
                    Some("invalid: created_at too old")
                } else if e.to_string().len() > if how.small { 16_384 } else { 32_768 } {
                    Some("invalid: too large")
                } else {
                    None
                };
                {
                    let mut s = self.see();
                    if no.is_none() {
                        s.published += 1;
                        if !how.forgets {
                            for (_, sub, req, tx) in &s.lines {
                                if req.as_array().unwrap().iter().skip(2).any(|f| matches(f, &e)) {
                                    let _ = tx.send(json!(["EVENT", sub, e]).to_string());
                                }
                            }
                            s.events.push(e.clone());
                        }
                    }
                }
                ws.send(text(json!(["OK", e["id"], no.is_none(), no.unwrap_or("")]))).await.ok()?;
            }
            "REQ" => {
                let sub = v[1].as_str().unwrap();
                if !*signed_in {
                    ws.send(text(json!(["CLOSED", sub, "auth-required: who are you?"]))).await.ok()?;
                    return Some(());
                }
                let mut out = vec![];
                {
                    let mut s = self.see();
                    for f in v.as_array().unwrap().iter().skip(2) {
                        if let Some(p) = f["#p"].as_array() {
                            assert!(p.len() <= 100);
                            s.asked.push((n, p.iter().map(|x| x.as_str().unwrap().into()).collect()));
                        }
                        let mut some: Vec<Value> = s.events.iter().filter(|e| matches(f, e)).cloned().collect();
                        some.sort_by_key(|e| std::cmp::Reverse(e["created_at"].as_u64()));
                        some.truncate((f["limit"].as_u64().unwrap() as usize).min(if how.page > 0 { how.page } else { 500 }));
                        out.extend(some);
                    }
                    if sub.starts_with('l') {
                        s.lines.push((n, sub.into(), v.clone(), tx.clone()));
                    }
                }
                for mut e in out {
                    if how.corrupt {
                        let c = e["content"].as_str().unwrap();
                        e["content"] = format!("{}{}", if c.starts_with('A') { "B" } else { "A" }, &c[1..]).into();
                    }
                    for _ in 0..1 + usize::from(how.twice) {
                        ws.send(text(json!(["EVENT", sub, e]))).await.ok()?;
                    }
                }
                if how.floods {
                    let e = json!({"id": "0".repeat(64), "kind": 1059, "created_at": 5, "tags": [["p", v[2]["#p"][0]]], "content": "A".repeat(40_000)});
                    // (A flood, with a breath in between: it shares the machine with the good
                    // relays, who have only a second here to answer.)
                    loop {
                        for _ in 0..20 {
                            ws.send(text(json!(["EVENT", sub, e]))).await.ok()?;
                        }
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                }
                ws.send(text(json!(["EOSE", sub]))).await.ok()?;
                if how.drops && sub.starts_with('l') {
                    return None;
                }
                while how.chatters && sub.starts_with('l') {
                    for _ in 0..100 {
                        ws.send(text(json!(["NOTICE", "Hallo?"]))).await.ok()?;
                        ws.send(text(json!(["EVENT", "x", {}]))).await.ok()?;
                    }
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            }
            "CLOSE" => self.see().lines.retain(|l| !(l.0 == n && v[1] == l.1)),
            x => panic!("{x}"),
        }
        Some(())
    }
}

fn http_date(t: u64) -> String {
    let days = t / 86_400;
    let z = days + 719_468;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + z / 146_097 * 400 + u64::from(m <= 2);
    let name = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1];
    format!("Mon, {:02} {name} {y} {:02}:{:02}:{:02} GMT", doy - (153 * mp + 2) / 5 + 1, t / 3600 % 24, t / 60 % 60, t % 60)
}

// --- a Drive ---------------------------------------------------------------------------------

/// Whose it is, its name, when it came, and what is in it.
type InCloud = (String, String, u64, Vec<u8>);

/// Many accounts in one place; whoever knows an id can read it over HTTP.
#[derive(Default)]
pub struct Cloud {
    files: Mutex<BTreeMap<String, InCloud>>,
    next: AtomicU64,
    port: AtomicU16,
    /// Shared files come as a web page.
    pub page: std::sync::atomic::AtomicBool,
    /// Uploads fail: the account is full.
    pub full: std::sync::atomic::AtomicBool,
    pub reads: AtomicUsize,
    pub uploads: AtomicUsize,
    world: Arc<AtomicI64>,
}

impl Cloud {
    pub fn names(&self) -> Vec<String> {
        self.files.lock().unwrap().values().map(|f| f.1.clone()).collect()
    }
    pub fn bytes(&self) -> Vec<Vec<u8>> {
        self.files.lock().unwrap().values().map(|f| f.3.clone()).collect()
    }
    pub fn change(&self, f: impl Fn(&mut Vec<u8>)) {
        self.files.lock().unwrap().values_mut().for_each(|x| f(&mut x.3));
    }
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/download", self.port.load(SeqCst))
    }
    fn answer(&self, line: &str) -> (u16, &'static str, Vec<u8>) {
        self.reads.fetch_add(1, SeqCst);
        if self.page.load(SeqCst) {
            return (200, "text/html", b"<html>zu viele Zugriffe</html>".to_vec());
        }
        let id = line.split("id=").nth(1).and_then(|x| x.split(['&', ' ']).next()).unwrap_or("");
        match self.files.lock().unwrap().get(id) {
            Some(f) => (200, "application/octet-stream", f.3.clone()),
            None => (404, "text/plain", vec![]),
        }
    }
    async fn serve(self: Arc<Self>, l: TcpListener) {
        while let Ok((mut tcp, _)) = l.accept().await {
            let me = self.clone();
            tokio::spawn(async move {
                let mut head = vec![];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    let mut b = [0; 1024];
                    match tcp.read(&mut b).await {
                        Ok(n) if n > 0 => head.extend_from_slice(&b[..n]),
                        _ => return,
                    }
                }
                let head = String::from_utf8_lossy(&head).to_string();
                assert!(!head.to_lowercase().contains("authorization"));
                let (status, kind, body) = me.answer(head.lines().next().unwrap_or(""));
                let _ = tcp.write_all(format!("HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = tcp.write_all(&body).await;
            });
        }
    }
}

/// One person's account.
pub struct Account(pub Arc<Cloud>, pub String);

impl Store for Account {
    fn publish(&self, name: &str, data: &[u8]) -> n0te_cloud::Result<String> {
        self.0.uploads.fetch_add(1, SeqCst);
        if self.0.full.load(SeqCst) {
            return Err(n0te_cloud::Error::Full("voll".into()));
        }
        let id = format!("file-{:08}", self.0.next.fetch_add(1, SeqCst));
        let at = (real_now() as i64 + self.0.world.load(SeqCst)) as u64 / 1000;
        self.0.files.lock().unwrap().insert(id.clone(), (self.1.clone(), name.into(), at, data.to_vec()));
        Ok(id)
    }
    fn remove(&self, name: &str) -> n0te_cloud::Result<()> {
        self.0.files.lock().unwrap().retain(|_, f| !(f.0 == self.1 && f.1 == name));
        Ok(())
    }
    fn list(&self) -> n0te_cloud::Result<Vec<(String, u64)>> {
        Ok(self.0.files.lock().unwrap().values().filter(|f| f.0 == self.1).map(|f| (f.1.clone(), f.2)).collect())
    }
}

// --- people ----------------------------------------------------------------------------------

#[derive(Default)]
pub struct Ears {
    pub events: Mutex<Vec<Event>>,
    pub files: Mutex<Vec<FileNote>>,
}

impl Host for Ears {
    fn event(&self, e: Event) {
        self.events.lock().unwrap().push(e);
    }
    fn file(&self, n: FileNote) {
        self.files.lock().unwrap().push(n);
    }
}

pub struct Person {
    pub name: String,
    pub friends: Arc<Mutex<Friends>>,
    pub net: Option<Net>,
    pub ears: Arc<Ears>,
    pub dir: PathBuf,
    /// How far this device's clock is off, in milliseconds.
    pub skew: Arc<AtomicI64>,
    world: Arc<AtomicI64>,
}

impl Person {
    pub fn now(&self) -> Millis {
        (real_now() as i64 + self.world.load(SeqCst) + self.skew.load(SeqCst)) as Millis
    }
    pub fn f(&self) -> MutexGuard<'_, Friends> {
        self.friends.lock().unwrap()
    }
    pub fn id(&self) -> PersonId {
        self.f().my_card().person
    }
    pub fn net(&self) -> &Net {
        self.net.as_ref().unwrap()
    }
    /// Changes something and lets the driver know.
    pub fn with<T>(&self, f: impl FnOnce(&mut Friends, Millis) -> T) -> T {
        let r = f(&mut self.f(), self.now());
        if let Some(n) = &self.net {
            n.poke();
        }
        r
    }
    pub fn set(&self, f: impl FnOnce(&mut Settings)) {
        self.with(|x, now| {
            let mut s = x.settings().clone();
            f(&mut s);
            x.set_settings(s, now).unwrap();
        });
    }
    pub fn say(&self, to: &Person, text: &str) -> MsgId {
        let id = to.id();
        self.with(|f, now| {
            let chat = f.chat_with(&id);
            f.send(&chat, vec![Part::Text(text.into())], None, now).unwrap()
        })
    }
    pub fn texts(&self, from: &Person) -> Vec<String> {
        let id = from.id();
        let f = self.f();
        let Some(c) = f.chat(&f.chat_with(&id)) else { return vec![] };
        c.messages(None, 1000).iter().flat_map(|m| m.parts.iter().filter_map(|p| if let Part::Text(t) = p { Some(t.clone()) } else { None }).collect::<Vec<_>>()).collect()
    }
    pub fn state(&self, to: &Person, m: &MsgId) -> State {
        let id = to.id();
        let f = self.f();
        f.states(&f.chat_with(&id), m)[0].1
    }
    pub fn events(&self, f: impl Fn(&Event) -> bool) -> usize {
        self.ears.events.lock().unwrap().iter().filter(|e| f(e)).count()
    }
}

pub struct Town {
    pub rt: Runtime,
    pub relays: Vec<FakeRelay>,
    pub cloud: Arc<Cloud>,
    pub people: Vec<Person>,
    /// How far the world's clock is ahead of the real one, in milliseconds.
    pub world: Arc<AtomicI64>,
    root: PathBuf,
}

/// Everything as in life, but quicker.
pub fn quick() -> Pace {
    let ms = Duration::from_millis;
    Pace {
        connect: ms(1500),
        answer: ms(1000),
        visit: ms(8000),
        linger: ms(100),
        quiet: ms(700),
        settle: ms(50),
        gap: ms(1),
        rest: (ms(300), ms(2000)),
        rest_slow: (ms(4000), ms(8000)),
        round: Duration::from_secs(3600),
    }
}

/// The tests share nothing with the n0te of the person at this computer.
fn keep_apart() {
    n0te_platform::paths::keep_apart(&std::env::temp_dir().join(format!("n0te-friends-tests-{}", std::process::id())));
}

/// The good relays have a second to answer here, in life they have twenty. So that they manage
/// on a small machine too, not more tests run at once than it can take: one for two cores.
/// (A seat belongs to the test's thread: some tests have two towns.)
struct Seat;
static TAKEN: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());
impl Seat {
    fn take() -> Seat {
        let seats = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));
        let mut taken = TAKEN.0.lock().unwrap();
        while *taken >= seats {
            taken = TAKEN.1.wait(taken).unwrap();
        }
        *taken += 1;
        Seat
    }
}
impl Drop for Seat {
    fn drop(&mut self) {
        *TAKEN.0.lock().unwrap() -= 1;
        TAKEN.1.notify_one();
    }
}
thread_local!(static SEAT: Seat = Seat::take());

impl Town {
    pub fn new(name: &str, relays: usize) -> Town {
        keep_apart();
        SEAT.with(|_| ());
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("n0te-net-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let world = Arc::new(AtomicI64::new(0));
        let cloud = Arc::new(Cloud { world: world.clone(), ..Cloud::default() });
        let l = rt.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        cloud.port.store(l.local_addr().unwrap().port(), SeqCst);
        rt.spawn(cloud.clone().serve(l));
        let mut t = Town { rt, relays: vec![], cloud, people: vec![], world, root };
        for _ in 0..relays {
            t.relay();
        }
        t
    }

    pub fn relay(&mut self) -> usize {
        let l = self.rt.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let r = FakeRelay { port: l.local_addr().unwrap().port(), seen: Arc::default(), open: Arc::default(), world: self.world.clone() };
        self.rt.spawn(r.clone().serve(l));
        self.relays.push(r);
        self.relays.len() - 1
    }

    /// Time passes for everybody.
    pub fn pass(&self, t: Millis) {
        self.world.fetch_add(t as i64, SeqCst);
        self.people.iter().filter_map(|p| p.net.as_ref()).for_each(Net::poke);
    }

    pub fn person(&mut self, name: &str) -> usize {
        let n = self.people.len();
        let dir = self.root.join(format!("{n}"));
        let f = Friends::create(&dir.join("friends"), name, 1, [n as u8 + 1; 32], "Tablet", real_now(), Box::new(SeededRandom::new(n as u64 + 77))).unwrap();
        self.people.push(Person { name: name.into(), friends: Arc::new(Mutex::new(f)), net: None, ears: Arc::default(), dir, skew: Arc::default(), world: self.world.clone() });
        n
    }

    /// Another device of someone's, paired side by side.
    pub fn device(&mut self, of: usize) -> usize {
        let n = self.people.len();
        let dir = self.root.join(format!("{n}"));
        let mut rng = SeededRandom::new(n as u64 + 77);
        let owner = &self.people[of];
        let (new, now) = (NewDevice::new([n as u8 + 1; 32], "Laptop", &mut rng), owner.now());
        let bundle = owner.f().add_device(&new.entry(now), &[n as u8 + 1; 32], now).unwrap();
        let f = Friends::join(&dir.join("friends"), new, &bundle, Box::new(rng)).unwrap();
        let name = owner.name.clone();
        self.people.push(Person { name, friends: Arc::new(Mutex::new(f)), net: None, ears: Arc::default(), dir, skew: Arc::default(), world: self.world.clone() });
        n
    }

    /// Two devices that are connected. (Unplugged with [`Cable::cut`].)
    pub fn plug(&self, a: usize, b: usize) -> [Arc<Cable>; 2] {
        let (pa, pb) = (&self.people[a], &self.people[b]);
        [(pa, pb), (pb, pa)].map(|(me, other)| {
            let c = Arc::new(Cable { me: end(me), other: end(other), to: Mutex::new(Some((me.net().clone(), other.net().clone()))) });
            me.net().road(c.clone());
            me.net().met(c.other);
            c
        })
    }

    pub fn config(&self, p: usize) -> Config {
        let p = &self.people[p];
        let (world, skew) = (p.world.clone(), p.skew.clone());
        let mut c = Config::new(&p.dir.join("net"));
        c.relays = self.relays.iter().map(FakeRelay::relay).collect();
        c.pace = quick();
        c.clock = Arc::new(move || (real_now() as i64 + world.load(SeqCst) + skew.load(SeqCst)) as Millis);
        c.shared = vec![self.cloud.address()];
        c.local = true;
        c
    }

    /// Lets someone's driver run. Asleep: only rounds.
    pub fn start(&mut self, p: usize, mode: Mode) {
        let c = self.config(p);
        let x = &mut self.people[p];
        let net = Net::start(x.friends.clone(), c, self.rt.handle().clone(), x.ears.clone()).unwrap();
        net.mode(mode);
        x.net = Some(net);
    }

    pub fn stop(&mut self, p: usize) {
        if let Some(n) = self.people[p].net.take() {
            n.stop();
        }
    }

    pub fn link_drive(&self, p: usize) {
        self.people[p].net().drive(Some(Arc::new(Account(self.cloud.clone(), self.people[p].name.clone()))));
        // Until it is known.
        self.round(p);
    }

    /// Two people next to each other, before any driver runs.
    pub fn befriend(&self, a: usize, b: usize) {
        let (pa, pb) = (&self.people[a], &self.people[b]);
        assert!(pa.net.is_none() && pb.net.is_none());
        let now = pa.now();
        let link = pa.f().make_code(now).unwrap();
        pb.f().add_friend(&Code::parse(&link).unwrap(), now).unwrap();
        side_by_side(pa, pb, now);
        let (ia, ib) = (pa.id(), pb.id());
        pa.f().confirm(&ib, now).unwrap();
        pb.f().confirm(&ia, now).unwrap();
        side_by_side(pa, pb, now + 100);
        assert!(pa.f().friend(&ib).is_some() && pb.f().friend(&ia).is_some());
        for p in [pa, pb] {
            p.f().events();
        }
    }

    pub fn round(&self, p: usize) -> n0te_friends_net::Round {
        self.people[p].net().round(Duration::from_secs(20))
    }

    pub fn offline(&self, p: usize) {
        self.people[p].net().network(Network { online: false, metered: false });
    }
    pub fn online(&self, p: usize) {
        self.people[p].net().network(Network { online: true, metered: false });
    }
    /// All events that lie at relays.
    pub fn lying(&self) -> usize {
        self.relays.iter().map(|r| r.see().events.len()).sum()
    }
    pub fn connections(&self) -> usize {
        self.relays.iter().map(|r| r.see().connections).sum()
    }
    /// For a test that failed.
    pub fn tell(&self) -> String {
        self.relays
            .iter()
            .map(|r| {
                let s = r.see();
                format!("\n{}: {} there, {} taken, {} questions, {} connections, {} open, {:?}", r.port, s.events.len(), s.published, s.asked.len(), s.connections, r.open(), s.how)
            })
            .chain(self.people.iter().filter_map(|p| p.net.as_ref().map(|n| format!("\n{}: {:?}", p.name, n.status()))))
            .collect()
    }
    /// The relays an address belongs to.
    pub fn order(&self, address: &[u8; 32]) -> Vec<usize> {
        let all: Vec<Relay> = self.relays.iter().map(FakeRelay::relay).collect();
        plan::order(address, &all).iter().map(|r| all.iter().position(|x| x == r).unwrap()).collect()
    }
}

impl Drop for Town {
    fn drop(&mut self) {
        for p in 0..self.people.len() {
            self.stop(p);
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A connection between two devices, as the engine will have them.
pub struct Cable {
    me: Endpoint,
    other: Endpoint,
    to: Mutex<Option<(Net, Net)>>,
}

impl Cable {
    pub fn cut(&self) {
        self.to.lock().unwrap().take();
    }
}

impl Road for Cable {
    fn ways(&self) -> Vec<Box<dyn Way>> {
        if self.to.lock().unwrap().is_some() { vec![Box::new(Beside(self.other))] } else { vec![] }
    }
    fn send(&self, d: Dispatch) {
        let to = self.to.lock().unwrap().clone();
        if let Some((mine, theirs)) = to {
            for w in d.wires {
                theirs.got(self.me, w);
            }
            mine.sent(d.ticket, Outcome::Handed);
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

fn end(p: &Person) -> Endpoint {
    let f = p.f();
    let d = f.my_device();
    f.my_card().device(&d).unwrap().endpoint
}

/// Hands everything over until there is nothing left to say.
pub fn side_by_side(a: &Person, b: &Person, now: Millis) {
    let (ea, eb) = (end(a), end(b));
    a.f().met(&eb, now).unwrap();
    b.f().met(&ea, now).unwrap();
    for k in 0..20 {
        for (from, to, ef, et) in [(a, b, ea, eb), (b, a, eb, ea)] {
            let out = from.f().pump(now + k, &[&Beside(et)]);
            for d in out {
                for w in &d.wires {
                    let _ = to.f().receive(w, Some(&ef), now + k);
                }
                from.f().sent(d.ticket, Outcome::Handed, now + k).unwrap();
            }
        }
    }
}
