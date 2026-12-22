//! Parcels: what travels. Sealed to the recipient's devices, signed inside.
//!
//! ```text
//! parcel = 1 | 1 | address 32 | ephemeral key 32 | n | n × wrapped key 48 | sealed body
//! body   = padded { sender's device, signature, { item id, sender, time, kind, data } }
//! piece  = 1 | 2 | address 32 | nonce 24 | sealed { parcel hash 16, index, count, bytes }
//! ```
//!
//! * Every parcel has a fresh body key, wrapped once per recipient device. The wrapping key mixes
//!   the X25519 agreement with the relationship's secret (as HPKE's PSK mode does), so a parcel
//!   opens only for that device *and* only within that friendship or group.
//! * Outside there is no sender, only a mailbox address that changes every week and that nobody
//!   without the relationship's secret can link to another one. Wrapped keys are shuffled and
//!   filled up with random ones to 4, 8, 16, …, so the number of devices doesn't show.
//! * The signature covers the relationship and the address: a recipient can't pass a parcel on as
//!   if it had been written for someone else.
//! * Ways with a size limit carry pieces. A piece is sealed with a key from the mailbox's secret:
//!   a relay sees equal random blocks and can't slip in a wrong one.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::codec::{dec, enc, take, take_array};
use crate::crypto::{NONCE, Random, Secret, TAG, agree, hash, lock, random, seal_public, sign, unlock, verify};
use crate::person::{Device, DeviceId, PersonId};
use crate::{DAY, Error, Millis, Result};

const VERSION: u8 = 1;
const PARCEL: u8 = 1;
const PIECE: u8 = 2;
const INNER: &str = "n0te friends parcel v1";
/// The largest parcel anyone may send (files don't travel in parcels).
pub const MAX_PARCEL: usize = 1 << 20;
/// Room for up to eight people with eight devices each.
const MAX_WRAPS: usize = 64;
const WRAP: usize = 32 + TAG;
const HEAD: usize = 2 + 32 + 32 + 1;
const PIECE_HEAD: usize = 2 + 32 + NONCE;
const PIECE_INNER: usize = 16 + 1 + 1 + 4;
/// A good [`crate::Way::limit`] for relays: with base64 and the event around it below 30 000 bytes.
pub const RELAY_PIECE: usize = 21_000;
/// How long a mailbox address is used.
pub const ADDRESS_DAYS: u64 = 7;

pub(crate) type Address = [u8; 32];

/// The mailbox of `to` (a person or a group) in a relationship, in one week.
pub(crate) fn address(secret: &Secret, to: &[u8; 32], week: u64) -> Address {
    secret.derive("n0te friends mailbox v1", &[to, &week.to_le_bytes()]).0
}

pub(crate) fn week(now: Millis) -> u64 {
    now / (ADDRESS_DAYS * DAY)
}

/// What a parcel says inside.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Letter {
    pub item: [u8; 16],
    pub from: PersonId,
    pub at: Millis,
    pub kind: u16,
    pub data: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct Signed {
    device: DeviceId,
    sig: Vec<u8>,
    letter: Vec<u8>,
}

/// A letter whose signature holds; whether that device may speak for `letter.from` is for the
/// caller to say.
#[derive(Debug)]
pub(crate) struct Opened {
    pub device: DeviceId,
    pub letter: Letter,
}

/// The size a body of `n` bytes is filled up to: a power of two up to 16 KiB, above that steps
/// of an eighth (at most 12.5 % more).
fn padded(n: usize) -> usize {
    let n = n.max(512);
    if n <= 16 << 10 { n.next_power_of_two() } else { n.next_multiple_of((n + 1).next_power_of_two() / 16) }
}

fn wrap_key(shared: &Secret, eph: &[u8; 32], device: &[u8; 32], secret: &Secret) -> Secret {
    shared.derive("n0te friends wrap v1", &[eph, device, &secret.0])
}

fn bound(secret: &Secret, address: &Address, letter: &[u8]) -> [u8; 32] {
    hash("n0te friends bound v1", &[&secret.derive("n0te friends binding v1", &[]).0, address, letter])
}

/// Seals a letter to `devices`.
pub(crate) fn seal(letter: &Letter, device: DeviceId, device_key: &Secret, secret: &Secret, address: &Address, devices: &[Device], rng: &mut dyn Random) -> Result<Vec<u8>> {
    if devices.is_empty() {
        return Err(Error::NoDevice);
    }
    if devices.len() > MAX_WRAPS {
        return Err(Error::TooMany);
    }
    let letter = enc(letter);
    let inner = enc(&Signed { device, sig: sign(device_key, INNER, &bound(secret, address, &letter)), letter });
    let mut plain = Vec::with_capacity(padded(inner.len() + 4));
    plain.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    plain.extend_from_slice(&inner);
    plain.resize(padded(plain.len()), 0);

    let eph = Secret::new(rng);
    let eph_public = seal_public(&eph);
    let body_key = Secret::new(rng);
    // Each wrapping key is used for this one parcel and device: a fixed nonce is what HPKE does too.
    let mut wraps: Vec<Vec<u8>> = Vec::new();
    for d in devices {
        // A bad key on someone's card costs only that device, not the whole group.
        if let Ok(shared) = agree(&eph, &d.seal) {
            wraps.push(lock(&wrap_key(&shared, &eph_public, &d.seal, secret), &[0; NONCE], &eph_public, &body_key.0));
        }
    }
    if wraps.is_empty() {
        return Err(Error::NoDevice);
    }
    while wraps.len() < devices.len().next_power_of_two().max(4) {
        wraps.push(random::<WRAP>(rng).to_vec());
    }
    for i in (1..wraps.len()).rev() {
        let j = u32::from_le_bytes(random(rng)) as usize % (i + 1);
        wraps.swap(i, j);
    }
    let mut out = Vec::with_capacity(HEAD + wraps.len() * WRAP + plain.len() + TAG);
    out.extend_from_slice(&[VERSION, PARCEL]);
    out.extend_from_slice(address);
    out.extend_from_slice(&eph_public);
    out.push(wraps.len() as u8);
    wraps.iter().for_each(|w| out.extend_from_slice(w));
    let body = lock(&body_key, &[0; NONCE], &out, &plain);
    out.extend_from_slice(&body);
    if out.len() > MAX_PARCEL { Err(Error::TooBig) } else { Ok(out) }
}

/// Opens a parcel with this device's key and a relationship's secret.
pub(crate) fn open(bytes: &[u8], seal_key: &Secret, secret: &Secret) -> Result<Opened> {
    let Outer::Parcel(address) = outer(bytes)? else { return Err(Error::Unreadable) };
    let mut b = &bytes[2 + 32..];
    let eph: [u8; 32] = take_array(&mut b)?;
    let n = take(&mut b, 1)?[0] as usize;
    if n == 0 || n > MAX_WRAPS {
        return Err(Error::Unreadable);
    }
    let wraps = take(&mut b, n * WRAP)?;
    let key = wrap_key(&agree(seal_key, &eph)?, &eph, &seal_public(seal_key), secret);
    let body_key = wraps.as_chunks::<WRAP>().0.iter().find_map(|w| unlock(&key, &[0; NONCE], &eph, w).ok()).ok_or(Error::NotForUs)?;
    let body_key = Secret(body_key.try_into().map_err(|_| Error::Unreadable)?);
    let plain = unlock(&body_key, &[0; NONCE], &bytes[..HEAD + n * WRAP], b)?;
    let mut p = &plain[..];
    let len = u32::from_le_bytes(take_array(&mut p)?) as usize;
    let signed: Signed = dec(take(&mut p, len)?)?;
    verify(&signed.device.0, INNER, &bound(secret, &address, &signed.letter), &signed.sig)?;
    Ok(Opened { device: signed.device, letter: dec(&signed.letter)? })
}

/// What received bytes are, as far as anyone can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outer {
    Parcel(Address),
    Piece(Address),
}

pub(crate) fn outer(bytes: &[u8]) -> Result<Outer> {
    if bytes.len() > MAX_PARCEL {
        return Err(Error::TooBig);
    }
    let mut b = bytes;
    let version = take(&mut b, 1)?[0];
    let form = take(&mut b, 1)?[0];
    let address = take_array(&mut b)?;
    match (version, form) {
        (VERSION, PARCEL) => Ok(Outer::Parcel(address)),
        (VERSION, PIECE) => Ok(Outer::Piece(address)),
        _ => Err(Error::Newer),
    }
}

/// The name a parcel's pieces share, and what a holder calls it.
pub fn parcel_hash(bytes: &[u8]) -> [u8; 16] {
    hash("n0te friends parcel id v1", &[bytes])[..16].try_into().expect("16 bytes")
}

fn piece_key(secret: &Secret) -> Secret {
    secret.derive("n0te friends piece v1", &[])
}

/// How many pieces of at most `limit` bytes a parcel of `len` bytes needs.
pub(crate) fn pieces_needed(len: usize, limit: usize) -> usize {
    len.div_ceil(limit.saturating_sub(PIECE_HEAD + PIECE_INNER + TAG).max(1))
}

/// Cuts a parcel into pieces of at most `limit` bytes, all of the same size.
pub(crate) fn cut(parcel: &[u8], secret: &Secret, address: &Address, limit: usize, rng: &mut dyn Random) -> Result<Vec<Vec<u8>>> {
    let room = limit.checked_sub(PIECE_HEAD + PIECE_INNER + TAG).filter(|r| *r >= 256).ok_or(Error::TooBig)?;
    let count = parcel.len().div_ceil(room);
    let n = u8::try_from(count).map_err(|_| Error::TooBig)?;
    let (key, id, room) = (piece_key(secret), parcel_hash(parcel), parcel.len().div_ceil(count));
    let piece = |(i, data): (usize, &[u8])| {
        let mut head = vec![VERSION, PIECE];
        head.extend_from_slice(address);
        let nonce: [u8; NONCE] = random(rng);
        let mut plain = id.to_vec();
        plain.extend_from_slice(&[i as u8, n]);
        plain.extend_from_slice(&(data.len() as u32).to_le_bytes());
        plain.extend_from_slice(data);
        plain.resize(PIECE_INNER + room, 0);
        let body = lock(&key, &nonce, &head, &plain);
        head.extend_from_slice(&nonce);
        head.extend_from_slice(&body);
        head
    };
    Ok(parcel.chunks(room).enumerate().map(piece).collect())
}

/// Puts pieces together. Kept in memory only: after a restart the sender or the relay brings
/// them again.
#[derive(Default)]
pub(crate) struct Pieces {
    sets: HashMap<[u8; 16], Set>,
}

struct Set {
    since: Millis,
    /// Which mailbox's secret opened it.
    from: [u8; 32],
    parts: Vec<Option<Vec<u8>>>,
}

impl Set {
    fn bytes(&self) -> usize {
        self.parts.iter().flatten().map(Vec::len).sum()
    }
}

/// Altogether, and for one friend or group: nobody pushes out what others have sent half of.
const MAX_SETS: usize = 64;
const MAX_SET_BYTES: usize = 16 << 20;
const SETS_EACH: usize = 16;
const SET_BYTES_EACH: usize = 4 << 20;

impl Pieces {
    /// Adds a piece; the name its parcel's pieces share, and the whole parcel once the last one is
    /// there.
    pub(crate) fn add(&mut self, bytes: &[u8], secret: &Secret, now: Millis) -> Result<([u8; 16], Option<Vec<u8>>)> {
        let nonce: [u8; NONCE] = bytes.get(34..34 + NONCE).ok_or(Error::Unreadable)?.try_into().expect("24 bytes");
        let plain = unlock(&piece_key(secret), &nonce, &bytes[..34], &bytes[34 + NONCE..])?;
        let mut p = &plain[..];
        let id: [u8; 16] = take_array(&mut p)?;
        let (i, n) = (take(&mut p, 1)?[0] as usize, take(&mut p, 1)?[0] as usize);
        let len = u32::from_le_bytes(take_array(&mut p)?) as usize;
        let data = take(&mut p, len)?;
        if i >= n || n * data.len() > MAX_PARCEL + n * 1024 {
            return Err(Error::Unreadable);
        }
        self.sets.retain(|_, s| now.abs_diff(s.since) < 2 * DAY);
        let from = secret.derive("n0te friends pieces from v1", &[]).0;
        loop {
            let sum = |own: bool| {
                let of = self.sets.iter().filter(|(k, s)| **k != id && (!own || s.from == from));
                of.fold((1, data.len() + self.sets.get(&id).map_or(0, Set::bytes)), |(n, b), (_, s)| (n + 1, b + s.bytes()))
            };
            let (each, all) = (sum(true), sum(false));
            let whose = if each.0 > SETS_EACH || each.1 > SET_BYTES_EACH {
                Some(from)
            } else if all.0 > MAX_SETS || all.1 > MAX_SET_BYTES {
                // Whoever takes the most of what there is too little of.
                let mut most: HashMap<[u8; 32], usize> = HashMap::new();
                let cost = |s: &Set| if all.0 > MAX_SETS { 1 } else { s.bytes() };
                self.sets.iter().filter(|(k, _)| **k != id).for_each(|(_, s)| *most.entry(s.from).or_default() += cost(s));
                most.into_iter().max_by_key(|(_, b)| *b).map(|(f, _)| f)
            } else {
                None
            };
            // Full: the oldest one goes (its sender tries again).
            let old = self.sets.iter().filter(|(k, s)| **k != id && Some(s.from) == whose).min_by_key(|(_, s)| s.since).map(|(k, _)| *k);
            let Some(old) = old else { break };
            self.sets.remove(&old);
        }
        let set = self.sets.entry(id).or_insert_with(|| Set { since: now, from, parts: vec![None; n] });
        if set.from != from || set.parts.len() != n {
            return Err(Error::Unreadable);
        }
        set.parts[i] = Some(data.to_vec());
        if set.parts.iter().any(Option::is_none) {
            return Ok((id, None));
        }
        let whole: Vec<u8> = self.sets.remove(&id).expect("there").parts.into_iter().flatten().flatten().collect();
        if parcel_hash(&whole) == id { Ok((id, Some(whole))) } else { Err(Error::Forged) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::person::DeviceKeys;
    use crate::testing::SeededRandom;

    struct World {
        rng: SeededRandom,
        me: DeviceKeys,
        lea: Vec<DeviceKeys>,
        secret: Secret,
    }

    impl World {
        fn new() -> World {
            let mut rng = SeededRandom::new(9);
            World { me: DeviceKeys::new(&mut rng), lea: (0..3).map(|_| DeviceKeys::new(&mut rng)).collect(), secret: Secret([5; 32]), rng }
        }
        fn seal(&mut self, data: usize) -> Vec<u8> {
            let devices: Vec<Device> = self.lea.iter().map(|k| k.entry([0; 32], "x", 0).device).collect();
            let letter = Letter { item: [1; 16], from: PersonId([2; 32]), at: 7, kind: 3, data: vec![4; data] };
            seal(&letter, self.me.id(), &self.me.sign, &self.secret, &address(&self.secret, &[2; 32], 1), &devices, &mut self.rng).unwrap()
        }
    }

    #[test]
    fn every_device_of_the_recipient_opens_it_and_nobody_else() {
        let mut w = World::new();
        let p = w.seal(100);
        for d in &w.lea {
            let o = open(&p, &d.seal, &w.secret).unwrap();
            assert_eq!((o.device, o.letter.kind, o.letter.data.len()), (w.me.id(), 3, 100));
        }
        assert!(matches!(open(&p, &w.me.seal, &w.secret), Err(Error::NotForUs)));
        assert!(open(&p, &w.lea[0].seal, &Secret([6; 32])).is_err(), "another friendship");
    }

    #[test]
    fn a_changed_or_cut_parcel_never_opens_and_never_panics() {
        let mut w = World::new();
        let p = w.seal(10);
        // Any flipped byte: either the wrapped key of this device breaks or the body does.
        for i in 0..p.len() {
            let mut bad = p.clone();
            bad[i] ^= 0x41;
            assert!(open(&bad, &w.lea[1].seal, &w.secret).is_err(), "byte {i}");
        }
        for n in 0..p.len() {
            assert!(open(&p[..n], &w.lea[1].seal, &w.secret).is_err());
        }
    }

    #[test]
    fn sizes_and_device_counts_come_in_classes() {
        let mut w = World::new();
        let (a, b) = (w.seal(3), w.seal(300));
        assert_eq!(a.len(), b.len());
        w.lea.pop();
        assert_eq!(w.seal(3).len(), a.len());
        assert_eq!((padded(1), padded(513), padded(16 << 10), padded(17_000)), (512, 1024, 16 << 10, 18_432));
        for n in (16 << 10)..40_000 {
            assert!(padded(n) >= n && padded(n) <= n + n / 8 + 1);
        }
    }

    #[test]
    fn pieces_come_in_any_order_twice_and_from_liars() {
        let mut w = World::new();
        let p = w.seal(60_000);
        let to = address(&w.secret, &[2; 32], 1);
        let pieces = cut(&p, &w.secret, &to, RELAY_PIECE, &mut w.rng).unwrap();
        assert_eq!(pieces.len(), pieces_needed(p.len(), RELAY_PIECE));
        assert!(pieces.iter().all(|x| x.len() <= RELAY_PIECE && x.len() == pieces[0].len()));
        assert!(pieces.len() >= 3);
        let mut bag = Pieces::default();
        // A relay's own invention doesn't get in.
        let mut lie = pieces[0].clone();
        *lie.last_mut().unwrap() ^= 1;
        assert!(bag.add(&lie, &w.secret, 0).is_err());
        for x in pieces[1..].iter().rev().chain(&pieces[1..]) {
            assert!(bag.add(x, &w.secret, 0).unwrap().1.is_none());
        }
        assert_eq!(bag.add(&pieces[0], &w.secret, 0).unwrap().1.unwrap(), p);
        assert!(bag.sets.is_empty());
        for n in 0..200 {
            let _ = bag.add(&pieces[0][..n], &w.secret, 0);
        }
    }

    #[test]
    fn half_parcels_have_a_limit_for_each_friend_and_altogether() {
        let mut rng = SeededRandom::new(1);
        let addr = [1u8; 32];
        let mut bag = Pieces::default();
        let mk = |rng: &mut SeededRandom, secret: &Secret, id: u8, i: u8, len: usize| {
            let mut head = vec![VERSION, PIECE];
            head.extend_from_slice(&addr);
            let nonce: [u8; NONCE] = random(rng);
            let mut plain = vec![id; 16];
            plain.extend_from_slice(&[i, 64]);
            plain.extend_from_slice(&(len as u32).to_le_bytes());
            plain.resize(PIECE_INNER + len, 7);
            let body = lock(&piece_key(secret), &nonce, &head, &plain);
            head.extend_from_slice(&nonce);
            head.extend_from_slice(&body);
            head
        };
        let lea = Secret([99; 32]);
        bag.add(&mk(&mut rng, &lea, 200, 0, 500), &lea, 0).unwrap();
        let each = (MAX_PARCEL + 64 * 1024) / 64;
        // First tiny ones, then they grow: seven friends, 16 at once each.
        for i in 0..40 {
            for f in 0..7 {
                let secret = Secret([f; 32]);
                for id in 0..16 {
                    let _ = bag.add(&mk(&mut rng, &secret, f * 16 + id, i, if i == 0 { 1 } else { each }), &secret, 1);
                    let held: usize = bag.sets.values().map(Set::bytes).sum();
                    assert!(held <= MAX_SET_BYTES && bag.sets.len() <= MAX_SETS);
                }
            }
        }
        assert!(bag.sets.values().any(|s| s.bytes() == 500), "Lea's stays, although it is the oldest");
    }
}
