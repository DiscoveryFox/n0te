//! A person: the Ed25519 person key and the signed card (name, colour, list of devices).
//!
//! The person key is on every own device, so a lost device holds it too. A card therefore needs
//! two signatures: the person key's and one of a device on the *previous* card (or of the
//! recovery key that only lies in the cloud vault). Once friends know a card without the lost
//! device, that device can't put itself back. Messages are signed by device keys, never by the
//! person key, for the same reason.

use serde::{Deserialize, Serialize};

use crate::codec::{clean, dec, enc};
use crate::crypto::{Random, Secret, hash, seal_public, sign, sign_public, verify};
use crate::{Error, Millis, Result, hex};

pub const MAX_DEVICES: usize = 8;
const MAX_GONE: usize = 64;
const MAX_NAME: usize = 64;
/// How many cards back a friend may be and still follow the changes.
const MAX_CHAIN: usize = 24;
pub(crate) const MAX_CARD: usize = 8 << 10;

const CARD: &str = "n0te friends card v1";

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub [u8; 32]);
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&hex(&self.0))
            }
        }
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}({})", stringify!($name), &hex(&self.0)[..8])
            }
        }
        impl std::str::FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                let b = data_encoding::HEXLOWER.decode(s.as_bytes()).map_err(|_| Error::Unreadable)?;
                Ok($name(b.try_into().map_err(|_| Error::Unreadable)?))
            }
        }
    };
}
pub(crate) use id;

id!(
    /// A person: their public key. Someone who lost every device and has no vault is a new person.
    PersonId
);
id!(
    /// One device of a person: its public signing key (made for friends, not iroh's).
    DeviceId
);

/// The iroh endpoint id of a device: where to reach it. A hint only, never proof of who is there.
pub type Endpoint = [u8; 32];

/// One device on a card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    /// Its X25519 key: parcels are sealed to it.
    pub seal: [u8; 32],
    pub endpoint: Endpoint,
    pub name: String,
    pub added: Millis,
}

/// What a person tells friends about themselves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub person: PersonId,
    pub name: String,
    /// The colour of the round picture (0xAARRGGBB).
    pub colour: u32,
    /// Counts up with every change; friends never go back.
    pub counter: u64,
    pub devices: Vec<Device>,
    /// Devices taken off the list (their old messages stay readable, new ones don't count).
    pub gone: Vec<DeviceId>,
    /// Keys that may sign the next card although they are no device: the vault's.
    pub recovery: Vec<[u8; 32]>,
}

impl Card {
    pub fn device(&self, id: &DeviceId) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == *id)
    }
    pub fn has_endpoint(&self, e: &Endpoint) -> bool {
        self.devices.iter().any(|d| d.endpoint == *e)
    }
    fn may_sign_next(&self, by: &[u8; 32]) -> bool {
        self.devices.iter().any(|d| d.id.0 == *by) || self.recovery.contains(by)
    }
    fn check(&self) -> Result<()> {
        let ok = (1..=MAX_DEVICES).contains(&self.devices.len())
            && self.gone.len() <= MAX_GONE
            && self.recovery.len() <= 4
            && self.name.chars().count() <= MAX_NAME
            && self.devices.iter().enumerate().all(|(i, d)| d.name.chars().count() <= MAX_NAME && !self.gone.contains(&d.id) && self.devices[..i].iter().all(|e| e.id != d.id));
        if ok { Ok(()) } else { Err(Error::Unreadable) }
    }
}

/// A card with its two signatures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SignedCard {
    card: Vec<u8>,
    /// Who signs besides the person key: a device of the card before (the first card: its device).
    by: [u8; 32],
    sig_person: Vec<u8>,
    sig_by: Vec<u8>,
}

impl SignedCard {
    fn open(&self) -> Result<Card> {
        if self.card.len() > MAX_CARD {
            return Err(Error::TooBig);
        }
        let mut card: Card = dec(&self.card)?;
        card.check()?;
        verify(&card.person.0, CARD, &self.card, &self.sig_person)?;
        verify(&self.by, CARD, &self.card, &self.sig_by)?;
        card.name = clean(&card.name, MAX_NAME);
        card.devices.iter_mut().for_each(|d| d.name = clean(&d.name, MAX_NAME));
        Ok(card)
    }
}

/// The latest cards of a person, oldest first: a friend who missed some follows step by step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cards {
    chain: Vec<SignedCard>,
    #[serde(skip)]
    now: Option<Card>,
}

impl Cards {
    /// Reads a chain from someone met for the first time: every card counts, each signed by the
    /// one before.
    pub(crate) fn meet(mut chain: Cards) -> Result<Cards> {
        if chain.chain.is_empty() || chain.chain.len() > MAX_CHAIN {
            return Err(Error::Unreadable);
        }
        let mut last: Option<Card> = None;
        for s in &chain.chain {
            let c = s.open()?;
            if let Some(l) = &last
                && (c.person != l.person || c.counter <= l.counter || !l.may_sign_next(&s.by))
            {
                return Err(Error::Forged);
            }
            last = Some(c);
        }
        chain.now = last;
        Ok(chain)
    }

    pub(crate) fn card(&self) -> &Card {
        self.now.as_ref().expect("read through meet")
    }

    /// Only the latest card (for a code: small).
    pub(crate) fn short(&self) -> Cards {
        Cards { chain: self.chain.last().cloned().into_iter().collect(), now: self.now.clone() }
    }

    /// Takes over newer cards of the same person. Ok(true): something changed. An error: the
    /// cards are newer but not signed by a device known here (a lost device trying to come
    /// back, or more changes missed than a chain holds).
    pub(crate) fn follow(&mut self, newer: &Cards) -> Result<bool> {
        if newer.chain.len() > MAX_CHAIN {
            return Err(Error::TooBig);
        }
        let mut now = self.card().clone();
        let mut chain = self.chain.clone();
        let mut refused = false;
        for s in &newer.chain {
            // Cheap look first: old cards need no signature checks.
            let Ok(c) = dec::<Card>(&s.card) else { return Err(Error::Unreadable) };
            if c.person != now.person || c.counter <= now.counter {
                continue;
            }
            if !now.may_sign_next(&s.by) {
                refused = true;
                continue;
            }
            now = s.open()?;
            chain.push(s.clone());
        }
        if now.counter == self.card().counter {
            return if refused { Err(Error::Forged) } else { Ok(false) };
        }
        self.chain = chain;
        self.trim();
        self.now = Some(now);
        Ok(true)
    }

    fn trim(&mut self) {
        let n = self.chain.len();
        self.chain.drain(..n.saturating_sub(MAX_CHAIN));
    }
}

/// This device's own two secret keys.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DeviceKeys {
    pub sign: Secret,
    pub seal: Secret,
}

impl DeviceKeys {
    pub(crate) fn new(rng: &mut dyn Random) -> DeviceKeys {
        DeviceKeys { sign: Secret::new(rng), seal: Secret::new(rng) }
    }
    pub(crate) fn id(&self) -> DeviceId {
        DeviceId(sign_public(&self.sign))
    }
    pub(crate) fn entry(&self, endpoint: Endpoint, name: &str, now: Millis) -> Device {
        Device { id: self.id(), seal: seal_public(&self.seal), endpoint, name: clean(name, MAX_NAME), added: now }
    }
}

/// The own person: secret key and cards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Me {
    pub secret: Secret,
    pub cards: Cards,
}

impl Me {
    pub(crate) fn create(name: &str, colour: u32, device: Device, keys: &DeviceKeys, rng: &mut dyn Random) -> Me {
        let secret = Secret::new(rng);
        let card = Card { person: PersonId(sign_public(&secret)), name: clean(name.trim(), MAX_NAME), colour, counter: 1, devices: vec![device], gone: vec![], recovery: vec![] };
        let mut me = Me { secret, cards: Cards { chain: vec![], now: None } };
        me.push(card, &keys.sign);
        me
    }

    fn push(&mut self, card: Card, by: &Secret) {
        let bytes = enc(&card);
        self.cards.chain.push(SignedCard { by: sign_public(by), sig_person: sign(&self.secret, CARD, &bytes), sig_by: sign(by, CARD, &bytes), card: bytes });
        self.cards.trim();
        self.cards.now = Some(card);
    }

    /// The own secret, for everything between the own devices.
    pub(crate) fn own_secret(&self) -> Secret {
        self.secret.derive("n0te friends own devices v1", &[])
    }

    /// Takes the cards of another own device. Two devices that changed the card at the same time
    /// end up with one that holds both changes. Ok(true): the card changed.
    pub(crate) fn merge(&mut self, theirs: &Cards, by: &Secret) -> Result<bool> {
        let theirs = Cards::meet(theirs.clone())?;
        let (mine, other) = (self.cards.card().clone(), theirs.card().clone());
        if other.person != mine.person {
            return Err(Error::Forged);
        }
        let at = |c: &Cards, n: u64| c.chain.iter().find(|s| dec::<Card>(&s.card).is_ok_and(|c| c.counter == n)).map(|s| s.card.clone());
        let low = mine.counter.min(other.counter);
        let forked = matches!((at(&self.cards, low), at(&theirs, low)), (Some(a), Some(b)) if a != b);
        if !forked {
            if other.counter > mine.counter {
                self.cards = theirs;
                return Ok(true);
            }
            return Ok(false);
        }
        let other_first = (other.counter, enc(&other)) > (mine.counter, enc(&mine));
        let (first, second) = if other_first { (other, mine) } else { (mine, other) };
        if other_first {
            self.cards = theirs;
        }
        let mut all = first.clone();
        all.gone.extend(second.gone.iter().filter(|g| !first.gone.contains(g)));
        all.devices.extend(second.devices.iter().filter(|d| first.device(&d.id).is_none()).cloned());
        all.devices.retain(|d| !all.gone.contains(&d.id));
        all.devices.truncate(MAX_DEVICES);
        all.recovery.extend(second.recovery.iter().filter(|r| !first.recovery.contains(r)));
        all.recovery.truncate(4);
        if all != first && all.devices.iter().any(|d| d.id.0 == sign_public(by)) {
            self.change(by, |c| *c = all)?;
        }
        Ok(true)
    }

    /// Signs a changed card. `by`: a device of the current card, or the vault's recovery key.
    pub(crate) fn change(&mut self, by: &Secret, f: impl FnOnce(&mut Card)) -> Result<()> {
        let mut card = self.cards.card().clone();
        if !card.may_sign_next(&sign_public(by)) {
            return Err(Error::NotAllowed);
        }
        f(&mut card);
        card.counter += 1;
        card.name = clean(card.name.trim(), MAX_NAME);
        let n = card.gone.len();
        card.gone.drain(..n.saturating_sub(MAX_GONE));
        card.check().map_err(|_| Error::TooMany)?;
        self.push(card, by);
        Ok(())
    }
}

/// A stable id for the conversation of two people, the same on both sides.
pub(crate) fn pair(a: &PersonId, b: &PersonId) -> [u8; 32] {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    hash("n0te friends pair v1", &[&x.0, &y.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::SeededRandom;

    fn person(rng: &mut SeededRandom) -> (Me, DeviceKeys) {
        let k = DeviceKeys::new(rng);
        (Me::create("Lea", 1, k.entry([1; 32], "Tablet", 5), &k, rng), k)
    }

    #[test]
    fn friends_follow_a_card_step_by_step_and_never_back() {
        let mut rng = SeededRandom::new(1);
        let (mut me, tablet) = person(&mut rng);
        let first = Cards::meet(me.cards.clone()).unwrap();
        let laptop = DeviceKeys::new(&mut rng);
        me.change(&tablet.sign, |c| c.devices.push(laptop.entry([2; 32], "Laptop", 6))).unwrap();
        let second = me.cards.clone();
        // The laptop takes the tablet off: a friend who only knows the first card follows both steps.
        me.change(&laptop.sign, |c| {
            c.devices.retain(|d| d.id != tablet.id());
            c.gone.push(tablet.id());
        })
        .unwrap();
        let mut friend = first.clone();
        assert!(friend.follow(&me.cards).unwrap());
        assert_eq!(friend.card().devices.len(), 1);
        assert!(!friend.follow(&second).unwrap(), "an older card changes nothing");
        assert_eq!(friend.card().counter, 3);
        // Without the step between, the laptop's signature means nothing to that friend.
        let mut friend = first.clone();
        assert!(friend.follow(&me.cards.short()).is_err());
        assert_eq!(friend.card().counter, 1);
    }

    #[test]
    fn a_lost_device_cannot_come_back_with_the_person_key() {
        let mut rng = SeededRandom::new(2);
        let (mut me, tablet) = person(&mut rng);
        let laptop = DeviceKeys::new(&mut rng);
        me.change(&tablet.sign, |c| c.devices.push(laptop.entry([2; 32], "Laptop", 6))).unwrap();
        let mut thief = me.clone();
        me.change(&laptop.sign, |c| {
            c.devices.retain(|d| d.id != tablet.id());
            c.gone.push(tablet.id());
        })
        .unwrap();
        let mut friend = Cards::meet(me.cards.clone()).unwrap();
        for _ in 0..3 {
            thief.change(&tablet.sign, |c| c.name = "Lea!".into()).unwrap();
        }
        assert!(friend.follow(&thief.cards).is_err());
        assert_eq!(friend.card().name, "Lea");
        assert!(me.change(&tablet.sign, |_| ()).is_err(), "nor sign here");
    }

    #[test]
    fn two_own_devices_changing_the_card_at_once_keep_both_changes() {
        let mut rng = SeededRandom::new(4);
        let (mut a, tablet) = person(&mut rng);
        let laptop = DeviceKeys::new(&mut rng);
        a.change(&tablet.sign, |c| c.devices.push(laptop.entry([2; 32], "Laptop", 6))).unwrap();
        let mut b = a.clone();
        let mut friend = Cards::meet(a.cards.clone()).unwrap();
        let phone = DeviceKeys::new(&mut rng);
        a.change(&tablet.sign, |c| c.devices.push(phone.entry([3; 32], "Phone", 7))).unwrap();
        b.change(&laptop.sign, |c| c.colour = 9).unwrap();
        friend.follow(&b.cards).unwrap();
        let (ca, cb) = (a.cards.clone(), b.cards.clone());
        a.merge(&cb, &tablet.sign).unwrap();
        b.merge(&ca, &laptop.sign).unwrap();
        assert_eq!(a.cards.card(), b.cards.card());
        assert_eq!(a.cards.card().devices.len(), 3);
        assert!(!a.merge(&b.cards.clone(), &tablet.sign).unwrap(), "settled");
        friend.follow(&a.cards).unwrap();
        assert_eq!(friend.card(), a.cards.card(), "a friend who saw one side follows");
    }

    #[test]
    fn changed_cards_and_too_many_devices_are_refused() {
        let mut rng = SeededRandom::new(3);
        let (mut me, k) = person(&mut rng);
        let mut bad = me.cards.clone();
        let n = bad.chain[0].card.len();
        bad.chain[0].card[n / 2] ^= 1;
        assert!(Cards::meet(bad).is_err());
        assert!(Cards::meet(Cards { chain: vec![], now: None }).is_err());
        let r = me.change(&k.sign, |c| {
            for i in 0..MAX_DEVICES {
                c.devices.push(DeviceKeys::new(&mut rng).entry([i as u8; 32], "x", 0));
            }
        });
        assert!(matches!(r, Err(Error::TooMany)));
        assert_eq!(me.cards.card().counter, 1);
    }
}
