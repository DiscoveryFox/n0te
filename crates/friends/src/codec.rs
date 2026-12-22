//! Bytes in and out: postcard, as the sync protocol uses, with sizes checked first.
//!
//! What follows a value is ignored, so a later n0te can put new fields at the end.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Error, Result};

pub(crate) fn enc<T: Serialize>(v: &T) -> Vec<u8> {
    postcard::to_allocvec(v).expect("serializable")
}

pub(crate) fn dec<T: DeserializeOwned>(b: &[u8]) -> Result<T> {
    postcard::take_from_bytes(b).map(|(v, _)| v).map_err(|_| Error::Unreadable)
}

/// Takes `n` bytes off the front of `b`.
pub(crate) fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    if b.len() < n {
        return Err(Error::Unreadable);
    }
    let (a, rest) = b.split_at(n);
    *b = rest;
    Ok(a)
}

pub(crate) fn take_array<const N: usize>(b: &mut &[u8]) -> Result<[u8; N]> {
    Ok(take(b, N)?.try_into().expect("N bytes"))
}

/// Text from someone else, for showing: no control or direction-changing characters, at most
/// `max` characters.
pub fn clean(s: &str, max: usize) -> String {
    let odd = |c: char| (c.is_control() && c != '\n') || matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    s.chars().filter(|c| !odd(*c)).take(max).collect()
}
