//! Talking to one relay over one connection (NIP-01): put events there and read them back, ask
//! what lies in mailboxes, stay on the line.
//!
//! Nothing a relay says is believed: "OK" counts only once the event came back unchanged, and
//! what it hands out is taken only if it fits the question and the limits.

use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::time::{Instant, sleep, timeout, timeout_at};
use tokio_websockets::Message;

use crate::address::Relay;
use crate::nostr::{self, Event, Found, GIFT, Key};
use crate::socket::{Socket, Trouble, down};
use crate::{Clock, Pace};

/// Events per page, and how many addresses go into one question.
const PAGE: usize = 100;
const ADDRESSES: usize = 100;
/// What a relay may say in an hour without being asked before it is cut off, and what each
/// message counts on top of its length.
const LINE_BYTES: usize = 16 << 20;
const EACH: usize = 1000;
/// So many remarks of a relay go into the log.
const NOTICES: u32 = 5;
/// How long a relay is asked to keep an event: a week longer than n0te tries to deliver it.
const KEEP: u64 = 37 * 86_400;
/// Things nobody could read, before the relay is given up.
const NONSENSE: u32 = 50;

/// Mailboxes that are asked together.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Group {
    pub since: u64,
    pub until: Option<u64>,
    pub addresses: Vec<[u8; 32]>,
}

#[derive(Debug, Default)]
pub(crate) struct Asked {
    pub found: Vec<Found>,
    /// What didn't fit into this time's budget.
    pub left: Vec<Group>,
    /// The relay's clock when it was asked (seconds).
    pub at: u64,
}

/// How it went with one parcel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    /// Read back whole.
    Yes,
    No,
    /// It said yes but doesn't have it.
    Forgot,
    /// It won't take this one.
    Never,
    /// It takes nothing from us at all.
    Closed,
}

enum Said {
    Event { sub: String, at: u64, found: Option<Found>, size: usize },
    Ok { id: String, yes: bool, text: String },
    End(String),
    Closed { sub: String, text: String },
    Other,
}

enum Put {
    Yes,
    No,
    Never,
    Closed,
}

pub(crate) struct Session<'a> {
    ws: Socket,
    relay: &'a Relay,
    pace: &'a Pace,
    clock: &'a Clock,
    /// For signing in only; every event has a key of its own.
    key: Key,
    challenge: Option<String>,
    signed_in: bool,
    /// The relay's clock minus ours in seconds, if it said, and what the others say.
    offset: Option<i64>,
    world: &'a AtomicI64,
    subs: u32,
    line: Option<String>,
    /// Everything that lay there already has come.
    line_up: bool,
    line_bytes: usize,
    line_since: Instant,
    /// What came over the line.
    pub heard: Vec<Found>,
    pinged: bool,
    nonsense: u32,
    notices: u32,
    sent: u32,
}

fn word(text: &str) -> &str {
    text.split(':').next().unwrap_or("").trim()
}

impl<'a> Session<'a> {
    pub(crate) fn new(ws: Socket, relay: &'a Relay, pace: &'a Pace, clock: &'a Clock, offset: Option<i64>, world: &'a AtomicI64) -> Session<'a> {
        Session {
            ws,
            relay,
            pace,
            clock,
            key: Key::throwaway(),
            challenge: None,
            signed_in: false,
            offset,
            world,
            subs: 0,
            line: None,
            line_up: false,
            line_bytes: 0,
            line_since: Instant::now(),
            heard: vec![],
            pinged: false,
            nonsense: 0,
            notices: 0,
            sent: 0,
        }
    }

    /// The time at the relay, in seconds.
    pub(crate) fn now(&self) -> u64 {
        clock_secs(self.clock).saturating_add_signed(self.offset.unwrap_or_else(|| self.world.load(Relaxed)))
    }

    async fn say(&mut self, v: &Value) -> Result<(), Trouble> {
        match timeout(self.pace.answer, self.ws.send(Message::text(v.to_string()))).await {
            Ok(r) => r.map_err(down),
            Err(_) => Err(Trouble::Down("nimmt nichts mehr an".into())),
        }
    }

    /// The next thing the relay says. What comes over the line goes into `heard` by the way.
    async fn hear(&mut self, until: Instant) -> Result<Said, Trouble> {
        let m = match timeout_at(until, self.ws.next()).await {
            Err(_) => return Err(Trouble::Down("keine Antwort".into())),
            Ok(None) => return Err(Trouble::Down("getrennt".into())),
            Ok(Some(m)) => m.map_err(down)?,
        };
        self.sort(&m)
    }

    /// Sorts what came. What nobody asked for is counted.
    fn sort(&mut self, m: &Message) -> Result<Said, Trouble> {
        let said = self.read(m)?;
        if matches!(said, Said::Other) {
            self.unasked(m)?;
        }
        Ok(said)
    }

    fn unasked(&mut self, m: &Message) -> Result<(), Trouble> {
        if self.line_since.elapsed() > Duration::from_secs(3600) {
            (self.line_since, self.line_bytes) = (Instant::now(), 0);
        }
        self.line_bytes += m.as_payload().len() + EACH;
        if self.line_bytes > LINE_BYTES { Err(Trouble::Slow) } else { Ok(()) }
    }

    fn read(&mut self, m: &Message) -> Result<Said, Trouble> {
        self.pinged = false;
        let Some(text) = m.as_text() else { return Ok(Said::Other) };
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let part = |n: usize| v.get(n).and_then(Value::as_str).unwrap_or("").to_string();
        let said = match part(0).as_str() {
            "EVENT" => {
                let e = v.get(2).unwrap_or(&Value::Null);
                Said::Event { sub: part(1), at: e.get("created_at").and_then(Value::as_u64).unwrap_or(0), found: nostr::read(e), size: text.len() }
            }
            "OK" => Said::Ok { id: part(1), yes: v.get(2).and_then(Value::as_bool).unwrap_or(false), text: part(3) },
            "EOSE" => Said::End(part(1)),
            "CLOSED" => Said::Closed { sub: part(1), text: part(2) },
            "AUTH" => {
                self.challenge = Some(part(1));
                Said::Other
            }
            "NOTICE" => {
                self.notices += 1;
                if self.notices <= NOTICES {
                    n0te_platform::diag::log("freunde", format!("{} sagt: {}", self.relay, n0te_friends::clean(&part(1), 200)));
                }
                Said::Other
            }
            _ => {
                self.nonsense += 1;
                if self.nonsense > NONSENSE {
                    return Err(Trouble::Down("unverständlich".into()));
                }
                Said::Other
            }
        };
        match said {
            Said::Event { sub, found, .. } if self.line.as_ref() == Some(&sub) => {
                self.heard.extend(found);
                Ok(Said::Other)
            }
            Said::End(sub) if self.line.as_ref() == Some(&sub) => {
                // It gives the newest first; what depends on something else comes after it.
                self.heard.sort_by_key(|f| f.at);
                self.line_up = true;
                Ok(Said::Other)
            }
            Said::Closed { sub, text } if self.line.as_ref() == Some(&sub) => {
                self.line = None;
                Err(if word(&text) == "rate-limited" { Trouble::Slow } else { Trouble::Down(format!("Leitung beendet: {}", n0te_friends::clean(&text, 100))) })
            }
            s => Ok(s),
        }
    }

    /// Answers the relay's question who we are, with a key of this connection.
    async fn sign_in(&mut self) -> Result<bool, Trouble> {
        if self.signed_in {
            return Ok(false);
        }
        self.signed_in = true;
        let until = Instant::now() + self.pace.settle * 2;
        while self.challenge.is_none() {
            match timeout_at(until, self.ws.next()).await {
                Err(_) | Ok(None) => return Ok(false),
                Ok(Some(m)) => self.sort(&m.map_err(down)?)?,
            };
        }
        let challenge = self.challenge.clone().unwrap_or_default();
        let Some(e) = nostr::auth(&self.key, &self.relay.url(), &challenge, self.now()) else { return Ok(false) };
        self.say(&json!(["AUTH", e])).await?;
        let until = Instant::now() + self.pace.answer;
        loop {
            if let Said::Ok { id, yes, .. } = self.hear(until).await?
                && id == e.id
            {
                return Ok(yes);
            }
        }
    }

    async fn put(&mut self, e: &Event) -> Result<Put, Trouble> {
        // A long letter in one go is fine, but not hundreds of events at once.
        self.sent += 1;
        if self.sent > 20 {
            sleep(self.pace.gap).await;
        }
        loop {
            self.say(&json!(["EVENT", e])).await?;
            let until = Instant::now() + self.pace.answer;
            let (yes, text) = loop {
                if let Said::Ok { id, yes, text } = self.hear(until).await?
                    && id == e.id
                {
                    break (yes, text);
                }
            };
            return Ok(match word(&text) {
                _ if yes => Put::Yes,
                "duplicate" => Put::Yes,
                "auth-required" => {
                    if self.sign_in().await? {
                        continue;
                    }
                    Put::Closed
                }
                "rate-limited" => return Err(Trouble::Slow),
                "blocked" | "restricted" | "pow" => Put::Closed,
                "invalid" => Put::Never,
                _ => Put::No,
            });
        }
    }

    /// Puts a parcel's pieces into a mailbox and looks whether they are there.
    pub(crate) async fn publish(&mut self, address: &[u8; 32], wires: &[Vec<u8>]) -> Result<Kept, Trouble> {
        let now = self.now();
        let events: Vec<Event> = wires.iter().map(|w| nostr::gift(address, w, now, now + KEEP)).collect();
        for e in &events {
            match self.put(e).await? {
                Put::Yes => {}
                Put::No => return Ok(Kept::No),
                Put::Never => return Ok(Kept::Never),
                Put::Closed => return Ok(Kept::Closed),
            }
        }
        let mut missing: Vec<usize> = (0..events.len()).collect();
        for turn in 0..2 {
            if turn > 0 {
                // Some need a moment until they find what they just took.
                sleep(self.pace.settle).await;
            }
            let ids: Vec<&str> = missing.iter().map(|i| events[*i].id.as_str()).collect();
            let (found, ..) = self.page(json!({"ids": ids, "kinds": [GIFT], "limit": ids.len()}), missing.len()).await?;
            missing.retain(|i| !found.iter().any(|f| f.id == events[*i].id && f.wire == wires[*i] && f.address == *address));
            if missing.is_empty() {
                return Ok(Kept::Yes);
            }
        }
        Ok(Kept::Forgot)
    }

    /// One question and all of its answer: what fits, the oldest time on the page, how many
    /// events and bytes there were in all.
    async fn page(&mut self, filter: Value, most: usize) -> Result<(Vec<Found>, u64, usize, usize), Trouble> {
        loop {
            self.subs += 1;
            let sub = format!("q{}", self.subs);
            self.say(&json!(["REQ", sub, filter])).await?;
            let mut until = Instant::now() + self.pace.answer;
            let (mut found, mut oldest, mut count, mut bytes) = (vec![], u64::MAX, 0, 0);
            loop {
                match self.hear(until).await? {
                    Said::Event { sub: s, at, found: f, size } if s == sub => {
                        until = Instant::now() + self.pace.answer;
                        (count, bytes) = (count + 1, bytes + size);
                        // More than asked for: only a relay that wants to fill the memory does that.
                        if count > most + 10 {
                            return Err(Trouble::Down("schickt zu viel".into()));
                        }
                        oldest = oldest.min(at);
                        found.extend(f);
                    }
                    Said::End(s) if s == sub => {
                        self.say(&json!(["CLOSE", sub])).await?;
                        return Ok((found, oldest, count, bytes));
                    }
                    Said::Closed { sub: s, text } if s == sub => match word(&text) {
                        "auth-required" if self.sign_in().await? => break,
                        "rate-limited" => return Err(Trouble::Slow),
                        _ => return Err(Trouble::Down(format!("gibt nichts heraus: {}", n0te_friends::clean(&text, 100)))),
                    },
                    _ => {}
                }
            }
        }
    }

    /// Fetches what lies in the mailboxes, the newest first, until it is all here or `budget`
    /// bytes or the time are used up. The oldest comes first in the answer.
    pub(crate) async fn ask(&mut self, groups: &[Group], mut budget: usize) -> Result<Asked, Trouble> {
        let mut out = Asked { at: self.now(), ..Asked::default() };
        let end = Instant::now() + self.pace.visit;
        for g in groups {
            for some in g.addresses.chunks(ADDRESSES) {
                let wanted: HashSet<[u8; 32]> = some.iter().copied().collect();
                let names: Vec<String> = some.iter().map(|a| data_encoding::HEXLOWER.encode(a)).collect();
                let mut had: HashSet<String> = HashSet::new();
                let (mut until, mut before) = (g.until, 0);
                loop {
                    if budget == 0 || Instant::now() > end {
                        // (Without an end it would look like a whole new question.)
                        out.left.push(Group { since: g.since, until: until.or(Some(out.at + 3600)), addresses: some.to_vec() });
                        break;
                    }
                    let mut filter = json!({"kinds": [GIFT], "#p": names, "since": g.since, "limit": PAGE});
                    if let Some(u) = until {
                        filter["until"] = u.into();
                    }
                    let (found, oldest, count, bytes) = self.page(filter, PAGE).await?;
                    budget = budget.saturating_sub(bytes);
                    let mut new = 0;
                    for f in found {
                        if wanted.contains(&f.address) && had.insert(f.id.clone()) {
                            new += 1;
                            out.found.push(f);
                        }
                    }
                    // Relays may give less than asked for, so a short page alone doesn't say that
                    // it was the last one. One with nothing new and shorter than before does.
                    if count == 0 || oldest <= g.since || (new == 0 && count < before) {
                        break;
                    }
                    before = count;
                    // The next page ends with the second this one began with; if that brings
                    // nothing new, the one before it.
                    until = match until {
                        Some(u) if oldest >= u && new == 0 => Some(u.saturating_sub(1)),
                        Some(u) => Some(oldest.min(u)),
                        None => Some(oldest),
                    };
                }
            }
        }
        out.found.sort_by_key(|f| f.at);
        Ok(out)
    }

    /// Stays on the line for these mailboxes (instead of those before).
    pub(crate) async fn listen_to(&mut self, addresses: &[[u8; 32]], since: u64) -> Result<(), Trouble> {
        if let Some(old) = self.line.take() {
            self.say(&json!(["CLOSE", old])).await?;
        }
        if addresses.is_empty() {
            return Ok(());
        }
        self.subs += 1;
        let sub = format!("l{}", self.subs);
        let mut req = vec![json!("REQ"), json!(sub)];
        for some in addresses.chunks(ADDRESSES) {
            let names: Vec<String> = some.iter().map(|a| data_encoding::HEXLOWER.encode(a)).collect();
            req.push(json!({"kinds": [GIFT], "#p": names, "since": since, "limit": PAGE}));
        }
        (self.line, self.line_up) = (Some(sub), false);
        self.say(&Value::Array(req)).await
    }

    /// Waits for the next thing on the line. Asks "still there?" only if it was quiet for long.
    pub(crate) async fn listen(&mut self) -> Result<(), Trouble> {
        loop {
            let was_up = self.line_up;
            let wait = if self.pinged || !was_up { self.pace.answer } else { self.pace.quiet };
            match timeout(wait, self.ws.next()).await {
                Ok(None) => return Err(Trouble::Down("getrennt".into())),
                Ok(Some(m)) => {
                    let m = m.map_err(down)?;
                    // (A relay that wants a sign-in for the line says so by closing it.)
                    if !matches!(self.sort(&m)?, Said::Other) {
                        self.unasked(&m)?;
                    }
                    if self.line_up && (!was_up || !self.heard.is_empty()) {
                        return Ok(());
                    }
                }
                Err(_) if self.pinged || !was_up => return Err(Trouble::Down("nicht mehr da".into())),
                Err(_) => {
                    timeout(self.pace.answer, self.ws.send(Message::ping(""))).await.map_err(down)?.map_err(down)?;
                    self.pinged = true;
                }
            }
        }
    }

    pub(crate) async fn close(mut self) {
        let _ = timeout(self.pace.settle, self.ws.close()).await;
    }
}

pub(crate) fn clock_secs(c: &Clock) -> u64 {
    c() / 1000
}
