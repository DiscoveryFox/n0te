//! The little of Nostr that n0te needs: an event (NIP-01) that looks like a gift wrap (NIP-59),
//! signed with a key made for it and thrown away, and the answer to a relay that wants to know
//! who asks (NIP-42).
//!
//! A relay sees: a random author, the mailbox address in the place of a recipient, the time, the
//! day after which it may forget the event (NIP-40), and a block of random bytes.

use data_encoding::{BASE64, HEXLOWER, HEXLOWER_PERMISSIVE};
use k256::schnorr::SigningKey;
use rand::RngCore;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// "Gift wrap": relays pass it on without looking into it.
pub const GIFT: u16 = 1059;
const AUTH: u16 = 22_242;
/// The most characters of an event's content that are looked at (an own one has 28 000).
pub const MAX_CONTENT: usize = 48 << 10;

/// A key for one event or one connection.
pub struct Key(SigningKey);

impl Key {
    pub fn throwaway() -> Key {
        loop {
            let mut b = [0u8; 32];
            rand::rng().fill_bytes(&mut b);
            // (One in 2^128 isn't a key.)
            if let Ok(k) = SigningKey::from_slice(&b) {
                return Key(k);
            }
        }
    }

    fn public(&self) -> String {
        HEXLOWER.encode(&self.0.verifying_key().to_bytes())
    }

    fn sign(&self, id: &[u8; 32]) -> String {
        let mut aux = [0u8; 32];
        rand::rng().fill_bytes(&mut aux);
        // Fails only for impossible scalars; then the relay refuses the event, nothing worse.
        self.0.sign_raw(id, &aux).map(|s| HEXLOWER.encode(&s.to_bytes())).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Event {
    pub id: String,
    pub pubkey: String,
    pub created_at: u64,
    pub kind: u16,
    pub tags: Vec<Vec<String>>,
    pub content: String,
    pub sig: String,
}

fn event(key: &Key, created_at: u64, kind: u16, tags: Vec<Vec<String>>, content: String) -> Event {
    let pubkey = key.public();
    let id: [u8; 32] = Sha256::digest(serde_json::to_vec(&(0, &pubkey, created_at, kind, &tags, &content)).expect("plain data")).into();
    Event { id: HEXLOWER.encode(&id), sig: key.sign(&id), pubkey, created_at, kind, tags, content }
}

/// One block for one mailbox. `now` and `until` in seconds, by the relay's clock.
pub fn gift(address: &[u8; 32], wire: &[u8], now: u64, until: u64) -> Event {
    let tags = vec![vec!["p".into(), HEXLOWER.encode(address)], vec!["expiration".into(), until.to_string()]];
    event(&Key::throwaway(), now, GIFT, tags, BASE64.encode(wire))
}

/// The answer to a relay's challenge. None: the challenge isn't one a decent relay would send.
pub fn auth(key: &Key, relay: &str, challenge: &str, now: u64) -> Option<Event> {
    if challenge.is_empty() || challenge.len() > 256 || challenge.chars().any(char::is_control) {
        return None;
    }
    Some(event(key, now, AUTH, vec![vec!["relay".into(), relay.into()], vec!["challenge".into(), challenge.into()]], String::new()))
}

/// An event from a relay, as far as it matters here.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub id: String,
    pub address: [u8; 32],
    pub at: u64,
    pub wire: Vec<u8>,
}

/// Reads an event. The id and the signature aren't checked: they only say that some throwaway
/// key made it; what counts is sealed inside.
pub fn read(v: &Value) -> Option<Found> {
    if v.get("kind")?.as_u64()? != GIFT as u64 {
        return None;
    }
    let content = v.get("content")?.as_str().filter(|c| c.len() <= MAX_CONTENT)?;
    let tag = v.get("tags")?.as_array()?.iter().take(16).filter_map(Value::as_array).find(|t| t.first().and_then(Value::as_str) == Some("p"))?;
    let address = HEXLOWER_PERMISSIVE.decode(tag.get(1)?.as_str().filter(|s| s.len() == 64)?.as_bytes()).ok()?.try_into().ok()?;
    Some(Found { id: v.get("id")?.as_str().filter(|s| s.len() == 64)?.into(), address, at: v.get("created_at")?.as_u64()?, wire: BASE64.decode(content.as_bytes()).ok()? })
}

/// Seconds since 1970 of an HTTP `Date` ("Sun, 06 Nov 1994 08:49:37 GMT").
pub fn http_date(s: &str) -> Option<u64> {
    let mut it = s.split_ascii_whitespace().skip(1);
    let day: u64 = it.next()?.parse().ok()?;
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|m| Some(*m) == it.clone().next())? + 1;
    let year: u64 = it.nth(1)?.parse().ok()?;
    let mut time = it.next()?.split(':').map(|x| x.parse::<u64>().ok());
    let (h, m, sec) = (time.next()??, time.next()??, time.next()??);
    if !(1970..=9999).contains(&year) || !(1..=31).contains(&day) || h > 23 || m > 59 || sec > 60 {
        return None;
    }
    Some(n0te_cloud::backend::http::rfc3339(&format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{sec:02}Z")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::schnorr::{Signature, VerifyingKey};

    fn hex32(s: &str) -> [u8; 32] {
        HEXLOWER_PERMISSIVE.decode(s.as_bytes()).unwrap().try_into().unwrap()
    }

    /// BIP-340's published vectors 0 and 1.
    #[test]
    fn signatures_are_bip340() {
        for (sk, pk, aux, msg, sig) in [
            (
                "0000000000000000000000000000000000000000000000000000000000000003",
                "F9308A019258C31049344F85F89D5229B531C845836F99B08601F113BCE036F9",
                "0000000000000000000000000000000000000000000000000000000000000000",
                "0000000000000000000000000000000000000000000000000000000000000000",
                "E907831F80848D1069A5371B402410364BDF1C5F8307B0084C55F1CE2DCA821525F66A4A85EA8B71E482A74F382D2CE5EBEEE8FDB2172F477DF4900D310536C0",
            ),
            (
                "B7E151628AED2A6ABF7158809CF4F3C762E7160F38B4DA56A784D9045190CFEF",
                "DFF1D77F2A671C5F36183726DB2341BE58FEAE1DA2DECED843240F7B502BA659",
                "0000000000000000000000000000000000000000000000000000000000000001",
                "243F6A8885A308D313198A2E03707344A4093822299F31D0082EFA98EC4E6C89",
                "6896BD60EEAE296DB48A229FF71DFE071BDE413E6D43F917DC8DCF8C78DE33418906D11AC976ABCCB20B091292BFF4EA897EFCB639EA871CFA95F6DE339E4B0A",
            ),
        ] {
            let k = SigningKey::from_slice(&hex32(sk)).unwrap();
            assert_eq!(k.verifying_key().to_bytes()[..], hex32(pk));
            assert_eq!(data_encoding::HEXUPPER.encode(&k.sign_raw(&hex32(msg), &hex32(aux)).unwrap().to_bytes()), sig);
        }
    }

    #[test]
    fn a_gift_is_a_valid_event_with_nothing_of_ours_on_it() {
        let wire = vec![7u8; n0te_friends::parcel::RELAY_PIECE];
        let (a, b) = (gift(&[9; 32], &wire, 1_800_000_000, 1_802_592_000), gift(&[9; 32], &wire, 1_800_000_000, 1_802_592_000));
        assert_ne!(a.pubkey, b.pubkey, "a new key every time");
        for e in [&a, &b] {
            let id: [u8; 32] = Sha256::digest(format!("[0,\"{}\",{},1059,[[\"p\",\"{}\"],[\"expiration\",\"1802592000\"]],\"{}\"]", e.pubkey, e.created_at, "09".repeat(32), e.content)).into();
            assert_eq!(e.id, HEXLOWER.encode(&id));
            let sig = Signature::try_from(&HEXLOWER.decode(e.sig.as_bytes()).unwrap()[..]).unwrap();
            VerifyingKey::from_slice(&hex32(&e.pubkey)).unwrap().verify_raw(&id, &sig).unwrap();
        }
        let json = serde_json::to_string(&("EVENT", &a)).unwrap();
        assert!(json.len() < 30_000, "{}", json.len());
        let back = read(&serde_json::to_value(&a).unwrap()).unwrap();
        assert_eq!((back.address, back.wire, back.at), ([9; 32], wire, 1_800_000_000));
    }

    #[test]
    fn strange_events_are_no_events() {
        let good = serde_json::to_value(gift(&[1; 32], b"x", 5, 6)).unwrap();
        assert!(read(&good).is_some());
        let with = |k: &str, v: Value| {
            let mut g = good.clone();
            g[k] = v;
            read(&g)
        };
        assert!(with("kind", 1.into()).is_none());
        assert!(with("content", "no base64 !".into()).is_none());
        assert!(with("content", "A".repeat(MAX_CONTENT + 4).into()).is_none());
        assert!(with("tags", serde_json::json!([["p", "ab"]])).is_none());
        assert!(with("tags", serde_json::json!([["p"], [], "p", 4])).is_none());
        assert!(with("created_at", (-1).into()).is_none());
        assert!(read(&Value::Null).is_none());
        assert!(auth(&Key::throwaway(), "wss://x.example", "a\nb", 1).is_none());
        assert!(auth(&Key::throwaway(), "wss://x.example", "abc", 1).is_some());
    }

    #[test]
    fn dates() {
        assert_eq!(http_date("Sun, 06 Nov 1994 08:49:37 GMT"), Some(784_111_777));
        for bad in ["", "x", "Sun, 06 Nov", "Sun, 06 Foo 1994 08:49:37 GMT", "Sun, 99 Nov 1994 08:49:37 GMT", "Sun, 06 Nov 1994 8 GMT", "Sun, 06 Nov 99999999999999999999 08:49:37 GMT"] {
            assert_eq!(http_date(bad), None, "{bad}");
        }
    }
}
