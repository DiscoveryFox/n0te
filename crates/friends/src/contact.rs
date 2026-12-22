//! Becoming friends: a code, a request, four words, two confirmations.
//!
//! ```text
//! A shows a code   : A's card, a one-time secret, an X25519 key, commit = hash(nonce A)
//! B → A  Request   : B's card, an X25519 key, nonce B            (sealed with the one-time secret)
//! A → B  Reveal    : nonce A                                     (B checks it against commit)
//! both show        : words = hash(code, request, nonce A)
//! both → Confirm   : once a person said the words match
//! ```
//!
//! It is the commitment pattern of ZRTP (RFC 6189, section 4.4.1.1) and of Vaudenay's SAS
//! protocol: someone in between has to fix their own values before they see A's nonce, so they
//! get exactly one guess at 44 bits and can't search for keys that give the same words. A code
//! opens its nonce once: the first request uses the code up.
//!
//! The friendship's secret comes from both X25519 keys, the code's secret and both nonces.

use serde::{Deserialize, Serialize};

use crate::codec::{dec, enc};
use crate::crypto::{Secret, agree, hash, sign, verify};
use crate::person::{Cards, DeviceId, PersonId};
use crate::words::words;
use crate::{DAY, Error, Millis, Result};

/// How long a code can be used.
pub const CODE_DAYS: u64 = 7;
const CODE: &str = "n0te friends code v1";
pub const CODE_PREFIX: &str = "n0te://friend/";
const MAX_CODE: usize = 12 << 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CodeBody {
    pub id: [u8; 16],
    pub cards: Cards,
    /// The device that made the code: only it answers (so the nonce opens once).
    pub maker: DeviceId,
    pub secret: Secret,
    pub eph: [u8; 32],
    pub commit: [u8; 32],
    pub expires: Millis,
}

/// A code as shown (QR) or sent (link).
#[derive(Debug, Clone)]
pub struct Code {
    pub(crate) body: CodeBody,
    pub(crate) bytes: Vec<u8>,
}

impl Code {
    pub(crate) fn make(body: CodeBody, device: &Secret) -> (Code, String) {
        let bytes = enc(&body);
        let mut all = vec![1u8];
        all.extend(enc(&(&bytes, sign(device, CODE, &bytes))));
        (Code { body, bytes }, format!("{CODE_PREFIX}{}", data_encoding::BASE64URL_NOPAD.encode(&all)))
    }

    /// Reads a code from what was scanned or pasted, also from inside a sentence.
    pub fn parse(text: &str) -> Result<Code> {
        let at = text.find(CODE_PREFIX).ok_or(Error::NotACode)?;
        let b64: &str = text[at + CODE_PREFIX.len()..].split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).next().unwrap_or("");
        if b64.len() > MAX_CODE * 2 {
            return Err(Error::TooBig);
        }
        let all = data_encoding::BASE64URL_NOPAD.decode(b64.as_bytes()).map_err(|_| Error::NotACode)?;
        match all.split_first() {
            Some((1, rest)) => {
                let (bytes, sig): (Vec<u8>, Vec<u8>) = dec(rest).map_err(|_| Error::NotACode)?;
                let mut body: CodeBody = dec(&bytes).map_err(|_| Error::NotACode)?;
                body.cards = Cards::meet(body.cards)?;
                if body.cards.card().device(&body.maker).is_none() {
                    return Err(Error::Forged);
                }
                verify(&body.maker.0, CODE, &bytes, &sig)?;
                Ok(Code { body, bytes })
            }
            Some(_) => Err(Error::Newer),
            None => Err(Error::NotACode),
        }
    }

    pub fn name(&self) -> &str {
        &self.body.cards.card().name
    }
    pub fn person(&self) -> PersonId {
        self.body.cards.card().person
    }
    pub fn expires(&self) -> Millis {
        self.body.expires
    }
}

pub(crate) fn commit(nonce: &[u8; 32], person: &PersonId) -> [u8; 32] {
    hash("n0te friends commit v1", &[nonce, &person.0])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Request {
    pub code: [u8; 16],
    pub cards: Cards,
    pub asker: DeviceId,
    pub eph: [u8; 32],
    pub nonce: [u8; 32],
}

/// What both sides know once the nonce is open.
pub(crate) struct Agreed {
    pub root: Secret,
    pub words: [String; 4],
}

/// `code` and `request` as they travelled, to the byte: one side may be a later n0te that says
/// more in them.
pub(crate) fn finish(code: &[u8], secret: &Secret, request: &[u8], nonce_a: &[u8; 32], my_eph: &Secret, their_eph: &[u8; 32]) -> Result<Agreed> {
    let transcript = hash("n0te friends transcript v1", &[code, request, nonce_a]);
    let shared = agree(my_eph, their_eph)?;
    Ok(Agreed { root: shared.derive("n0te friends root v1", &[&secret.0, &transcript]), words: words(&hash("n0te friends words v1", &[&transcript])) })
}

/// A code this device made.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct OwnCode {
    pub bytes: Vec<u8>,
    pub eph: Secret,
    pub nonce: [u8; 32],
    /// The request that used it up (its hash): the same one may come twice.
    pub used: Option<[u8; 32]>,
    /// See [`crate::outbox::Item::born`].
    pub born: Millis,
}

impl OwnCode {
    pub(crate) fn body(&self) -> Result<CodeBody> {
        let mut b: CodeBody = dec(&self.bytes)?;
        b.cards = Cards::meet(b.cards)?;
        Ok(b)
    }
}

/// Someone who is becoming a friend. Only the device that began it knows of it until both
/// confirmed; then the friend is told to the other own devices.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Pending {
    pub cards: Cards,
    /// The one device over there that takes part.
    pub device: DeviceId,
    pub code: CodeBody,
    pub code_bytes: Vec<u8>,
    /// Our request as it was sent and its key, if we asked (the code is theirs).
    pub asked: Option<Asked>,
    pub root: Option<Secret>,
    pub words: Option<[String; 4]>,
    pub mine: bool,
    pub theirs: bool,
    /// See [`crate::outbox::Item::born`].
    pub born: Millis,
    /// Like the outbox's (`over`).
    pub last: Millis,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Asked {
    pub request: Vec<u8>,
    pub eph: Secret,
}

pub(crate) fn code_until(now: Millis) -> Millis {
    now + CODE_DAYS * DAY
}
