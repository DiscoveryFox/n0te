//! For the tests in here: people whose insides can be looked at (and changed).

use super::*;
use crate::testing::SeededRandom;
use std::path::PathBuf;

pub(super) const T: Millis = 1_797_000_000_000;

/// Open connections to these devices.
pub(super) struct Open(pub Vec<Endpoint>);
impl Way for Open {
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
    fn reaches(&self, t: &Target) -> bool {
        t.endpoints.iter().any(|e| self.0.contains(e))
    }
}

pub(super) struct Root(pub PathBuf);
impl Root {
    pub(super) fn new(n: &str) -> Root {
        let r = std::env::temp_dir().join(format!("n0te-friends-in-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(&r).unwrap();
        Root(r)
    }
    fn dir(&self, n: u8) -> PathBuf {
        self.0.join(n.to_string())
    }
    pub(super) fn open(&self, n: u8, seed: u64) -> Friends {
        Friends::open_fast(&self.dir(n), Box::new(SeededRandom::new(seed))).unwrap()
    }
    pub(super) fn open_again(&self, n: u8, f: Friends) -> Friends {
        drop(f);
        self.open(n, 77)
    }
    pub(super) fn person(&self, n: u8, name: &str) -> Friends {
        drop(Friends::create(&self.dir(n), name, 0, [n; 32], "Tablet", T, Box::new(SeededRandom::new(n as u64))).unwrap());
        self.open(n, 100 + n as u64)
    }
    pub(super) fn device(&self, of: &mut Friends, n: u8, now: Millis) -> Friends {
        let mut rng = SeededRandom::new(n as u64);
        let new = NewDevice::new([n; 32], "Zweites", &mut rng);
        let b = of.add_device(&new.entry(now), &[n; 32], now).unwrap();
        drop(Friends::join(&self.dir(n), new, &b, Box::new(rng)).unwrap());
        self.open(n, 100 + n as u64)
    }
    pub(super) fn size_of(&self, n: u8, file: &str) -> u64 {
        std::fs::metadata(self.dir(n).join(file)).map_or(0, |m| m.len())
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What `x` has for `y`, all of it brought; the wires.
pub(super) fn one_way(x: &mut Friends, y: &mut Friends, now: Millis) -> Vec<Vec<u8>> {
    let from = x.id.endpoint;
    let mut all = vec![];
    for d in x.pump(now, &[&Open(vec![y.id.endpoint])]) {
        for w in d.wires {
            let _ = y.receive(&w, Some(&from), now);
            all.push(w);
        }
        x.sent(d.ticket, Outcome::Handed, now).unwrap();
    }
    all
}
pub(super) fn round(a: &mut Friends, b: &mut Friends, now: Millis) -> Vec<Vec<u8>> {
    let mut all = one_way(a, b, now);
    all.extend(one_way(b, a, now));
    all
}
pub(super) fn talk(a: &mut Friends, b: &mut Friends, now: &mut Millis, n: usize) -> Vec<Vec<u8>> {
    let mut v = vec![];
    for _ in 0..n {
        v.extend(round(a, b, *now));
        *now += MINUTE;
    }
    v
}
/// A new direct connection between the two.
pub(super) fn meet(a: &mut Friends, b: &mut Friends, now: &mut Millis) {
    a.met(&b.id.endpoint, *now).unwrap();
    b.met(&a.id.endpoint, *now).unwrap();
    talk(a, b, now, 4);
}
pub(super) fn befriend(a: &mut Friends, b: &mut Friends, now: &mut Millis) {
    let code = Code::parse(&a.make_code(*now).unwrap()).unwrap();
    b.add_friend(&code, *now).unwrap();
    talk(a, b, now, 3);
    let (pa, pb) = (a.me(), b.me());
    a.confirm(&pb, *now).unwrap();
    b.confirm(&pa, *now).unwrap();
    talk(a, b, now, 4);
    assert!(a.friend(&pb).is_some() && b.friend(&pa).is_some());
}
pub(super) fn texts(f: &Friends, c: &ChatId) -> Vec<String> {
    let text = |p| if let Part::Text(t) = p { Some(t) } else { None };
    f.chat(c).map(|c| c.messages(None, usize::MAX).into_iter().flat_map(|m| m.parts).filter_map(text).collect()).unwrap_or_default()
}
pub(super) fn say(f: &mut Friends, c: &ChatId, t: &str, now: Millis) -> MsgId {
    f.send(c, vec![Part::Text(t.into())], None, now).unwrap()
}
