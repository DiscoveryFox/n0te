//! Groups up to eight people ("Lerngruppe").
//!
//! The founder keeps the list of members and signs it. Every change gets a new number and a new
//! group secret, sent only to who is in the new list. Parcels to the group are sealed to every
//! member's devices and mixed with the group secret, so whoever was removed reads nothing new:
//! no wrapped key is made for them, and the old secret no longer gives the mailbox address.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::chat::ChatId;
use crate::codec::{clean, dec, enc};
use crate::crypto::{Secret, hash, sign, verify};
use crate::person::{Card, Cards, DeviceId, PersonId};
use crate::{Error, Result};

pub const MAX_MEMBERS: usize = 8;
const GROUP: &str = "n0te friends group v1";
/// Old secrets kept, for parcels still on their way.
const MAX_SECRETS: usize = 6;
const MAX_HANDOVERS: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Member {
    pub person: PersonId,
    /// The conversation's clock when they came in: nobody sends them what was before.
    pub since: u64,
    /// So members who aren't friends of each other can write to each other.
    pub cards: Cards,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct State {
    pub id: ChatId,
    pub name: String,
    pub founder: PersonId,
    pub epoch: u64,
    pub members: Vec<Member>,
}

impl State {
    fn read_cards(&mut self) -> Result<()> {
        for m in &mut self.members {
            m.cards = Cards::meet(m.cards.clone())?;
            if m.cards.card().person != m.person {
                return Err(Error::Forged);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SignedState {
    state: Vec<u8>,
    device: DeviceId,
    sig: Vec<u8>,
}

impl SignedState {
    pub(crate) fn make(state: &State, device: DeviceId, key: &Secret) -> SignedState {
        let bytes = enc(state);
        SignedState { device, sig: sign(key, GROUP, &bytes), state: bytes }
    }
    /// Which group it is about (nothing is checked yet).
    pub(crate) fn id(&self) -> Result<ChatId> {
        dec::<State>(&self.state).map(|s| s.id)
    }
    /// Reads and checks a state that `founder` must have signed.
    fn open(&self, founder: &Card) -> Result<State> {
        let mut s: State = dec(&self.state)?;
        if founder.device(&self.device).is_none() {
            return Err(Error::NotAllowed);
        }
        verify(&self.device.0, GROUP, &self.state, &self.sig)?;
        if s.members.len() > MAX_MEMBERS || s.members.is_empty() {
            return Err(Error::TooMany);
        }
        s.read_cards()?;
        let people: BTreeSet<PersonId> = s.members.iter().map(|m| m.person).collect();
        if people.len() != s.members.len() || !people.contains(&s.founder) {
            return Err(Error::Forged);
        }
        s.name = clean(&s.name, 100);
        Ok(s)
    }
}

/// What the founder sends to each member.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GroupNews {
    pub signed: SignedState,
    /// The states in which one founder passed the group on to the next, oldest first.
    pub handovers: Vec<SignedState>,
    pub secret: Secret,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Group {
    pub state: State,
    pub signed: SignedState,
    pub handovers: Vec<SignedState>,
    /// The latest last.
    pub secrets: Vec<(u64, Secret)>,
    /// Members who said they leave, until the founder's next list.
    pub leaving: BTreeSet<PersonId>,
    /// This person isn't in it any more (the conversation stays readable).
    pub out: bool,
    /// Newer cards than the list's, from the members themselves.
    pub cards: BTreeMap<PersonId, Cards>,
}

/// Which of two lists counts: the higher number, and between two with the same one (two devices
/// of the founder at once) the same one everywhere.
fn rank(s: &SignedState) -> (u64, [u8; 32]) {
    (dec::<State>(&s.state).map_or(0, |s| s.epoch), hash("n0te friends group rank v1", &[&s.state]))
}

impl Group {
    /// A group this person founds or changes.
    pub(crate) fn new(state: State, signed: SignedState, secret: Secret) -> Group {
        let epoch = state.epoch;
        Group { state, signed, handovers: vec![], secrets: vec![(epoch, secret)], leaving: BTreeSet::new(), out: false, cards: BTreeMap::new() }
    }

    /// A group someone put us into.
    pub(crate) fn join(news: GroupNews, founder: &Card) -> Result<Group> {
        let state = news.signed.open(founder)?;
        if state.founder != founder.person {
            return Err(Error::NotAllowed);
        }
        let mut g = Group::new(state, news.signed, news.secret);
        g.handovers = news.handovers;
        g.handovers.truncate(MAX_HANDOVERS);
        Ok(g)
    }

    /// Checks one that was stored or came from an own device.
    pub(crate) fn read(mut self) -> Result<Group> {
        self.state.read_cards()?;
        for c in self.cards.values_mut() {
            *c = Cards::meet(c.clone())?;
        }
        if self.secrets.is_empty() { Err(Error::Unreadable) } else { Ok(self) }
    }

    pub(crate) fn rank(&self) -> (u64, [u8; 32]) {
        rank(&self.signed)
    }

    pub(crate) fn secret(&self) -> &Secret {
        &self.secrets.last().expect("never empty").1
    }

    /// The secret of one list, or the one just before the latest if that is gone.
    pub(crate) fn secret_at(&self, epoch: u64) -> &Secret {
        self.secrets.iter().find(|s| s.0 == epoch).map_or(self.secret(), |s| &s.1)
    }

    pub(crate) fn news(&self) -> GroupNews {
        GroupNews { signed: self.signed.clone(), handovers: self.handovers.clone(), secret: self.secret().clone() }
    }

    pub(crate) fn has(&self, p: &PersonId) -> bool {
        self.state.members.iter().any(|m| m.person == *p) && !self.leaving.contains(p)
    }

    pub(crate) fn member(&self, p: &PersonId) -> Option<&Member> {
        self.state.members.iter().find(|m| m.person == *p)
    }

    pub(crate) fn card(&self, p: &PersonId) -> Option<&Card> {
        let listed = self.member(p)?.cards.card();
        Some(self.cards.get(p).map(Cards::card).filter(|c| c.counter > listed.counter).unwrap_or(listed))
    }

    /// The founder replaces the list (already signed) and the secret.
    pub(crate) fn replace(&mut self, state: State, signed: SignedState, secret: Secret) {
        if state.founder != self.state.founder {
            self.handovers.push(signed.clone());
            let n = self.handovers.len();
            self.handovers.drain(..n.saturating_sub(MAX_HANDOVERS));
        }
        self.secrets.push((state.epoch, secret));
        self.secrets.sort_by_key(|s| s.0);
        let n = self.secrets.len();
        self.secrets.drain(..n.saturating_sub(MAX_SECRETS));
        self.leaving.clear();
        self.state = state;
        self.signed = signed;
    }

    /// Takes a newer list. `card`: the best card known of a person (a friend's own wins over the
    /// list's). Ok(false): nothing new.
    pub(crate) fn update(&mut self, news: GroupNews, card: impl Fn(&PersonId) -> Option<Card>) -> Result<bool> {
        if news.handovers.len() > MAX_HANDOVERS {
            return Err(Error::TooMany);
        }
        if rank(&news.signed) <= rank(&self.signed) {
            return Ok(false);
        }
        // From founder to founder up to the list itself; each step signed by the founder before.
        let (mut now, mut at) = (self.state.clone(), &self.signed);
        for next in news.handovers.iter().chain([&news.signed]) {
            let listed = now.members.iter().find(|m| m.person == now.founder).map(|m| m.cards.card().clone());
            let founder = card(&now.founder).or(listed).ok_or(Error::NotAllowed)?;
            if rank(next) > rank(at)
                && let Ok(s) = next.open(&founder)
                && s.id == self.state.id
            {
                (now, at) = (s, next);
            }
        }
        if *at != news.signed {
            return Err(Error::NotAllowed);
        }
        self.replace(now, news.signed, news.secret);
        self.handovers = news.handovers;
        Ok(true)
    }
}
