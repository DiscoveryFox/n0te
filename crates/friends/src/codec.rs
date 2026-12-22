//! Bytes in and out, for files and parcels alike: small, and made so that n0te can grow.
//!
//! The form is plain: numbers as varints, texts and lists with their length, enums with their
//! number. What makes it grow is one rule: **every struct says how long it is**, wherever it
//! stands. A reader that knows more fields than were written gives the missing ones their default;
//! a reader that knows fewer skips the rest. So today's files open in a later n0te and the other
//! way round, also deep inside lists.
//!
//! What a later version may do: add fields at the end of a struct with `#[serde(default)]`, and
//! add enum variants at the end. Never remove, reorder or change a field, and never use a bare
//! tuple for something that may want another field.

use serde::de::{self, DeserializeOwned, DeserializeSeed, IntoDeserializer, Visitor};
use serde::{Serialize, ser};

use crate::{Error, Result};

pub(crate) fn enc<T: Serialize>(v: &T) -> Vec<u8> {
    let mut w = Writer { out: Vec::new() };
    v.serialize(&mut w).expect("serializable");
    w.out
}

/// What follows the value is ignored.
pub(crate) fn dec<T: DeserializeOwned>(b: &[u8]) -> Result<T> {
    T::deserialize(&mut Reader { b }).map_err(|_| Error::Unreadable)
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
    let odd = |c: char| (c.is_control() && c != '\n') || matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    s.chars().filter(|c| !odd(*c)).take(max).collect()
}

/// Characters nobody sees.
fn unseen(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{034F}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{206F}' | '\u{2800}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{E0000}'..='\u{E0FFF}')
}

/// A name from someone else: one line, nothing invisible, single spaces.
pub(crate) fn clean_name(s: &str, max: usize) -> String {
    let s: String = clean(s, usize::MAX).chars().filter(|c| !unseen(*c)).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// For asking whether two names look the same.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    let plain = |s: &str| clean_name(s, usize::MAX).chars().map(looks_like).collect::<String>().to_lowercase().chars().filter(|c| c.is_alphanumeric()).map(looks_like).collect::<String>();
    let (x, y) = (plain(a), plain(b));
    if x.is_empty() || y.is_empty() { clean_name(a, usize::MAX) == clean_name(b, usize::MAX) } else { x == y }
}

/// The Latin letter that someone would take this one for (the usual ones of Greek and Cyrillic, and
/// wide ones).
fn looks_like(c: char) -> char {
    const LIKE: [(&str, &str); 3] = [
        ("абвгдеёзіїјкӏмнорѕстухһԁԛԝ", "a6brдeeзiijkimhopsctyxhdqw"),
        ("АВЕЁЅІЇЈКМНОРСТУХԚԜӀ", "ABEESIIJKMHOPCTYXQWI"),
        ("αβγεικνοοτυχωΑΒΕΖΗΙΚΜΝΟΡΤΥΧ", "aByeikvooTuxwABEZHIKMNOPTYX"),
    ];
    if let Some(w) = u32::from(c).checked_sub(0xFF01).filter(|w| *w < 94) {
        return char::from(b'!' + w as u8);
    }
    LIKE.iter().find_map(|(from, to)| to.chars().nth(from.chars().position(|f| f == c)?)).unwrap_or(c)
}

// --- the format ---------------------------------------------------------------------------------

#[derive(Debug)]
pub(crate) struct Bad;

impl std::fmt::Display for Bad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("unreadable")
    }
}
impl std::error::Error for Bad {}
impl ser::Error for Bad {
    fn custom<T: std::fmt::Display>(_: T) -> Self {
        Bad
    }
}
impl de::Error for Bad {
    fn custom<T: std::fmt::Display>(_: T) -> Self {
        Bad
    }
}
type Res<T> = std::result::Result<T, Bad>;

struct Writer {
    out: Vec<u8>,
}

/// A number in groups of seven bits, the lowest first.
fn varint(mut n: u64) -> ([u8; 10], usize) {
    let (mut b, mut i) = ([0u8; 10], 0);
    loop {
        b[i] = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            return (b, i + 1);
        }
        b[i] |= 0x80;
        i += 1;
    }
}

impl Writer {
    fn number(&mut self, n: u64) {
        let (b, n) = varint(n);
        self.out.extend_from_slice(&b[..n]);
    }
}

/// A struct under way: its length goes in front once it is known.
struct Fields<'a> {
    w: &'a mut Writer,
    start: usize,
}
impl Fields<'_> {
    fn close(self) {
        let (b, n) = varint((self.w.out.len() - self.start) as u64);
        self.w.out.splice(self.start..self.start, b[..n].iter().copied());
    }
}

macro_rules! numbers {
    ($($f:ident $t:ty),*) => { $(fn $f(self, v: $t) -> Res<()> { self.number(v.into()); Ok(()) })* };
}
macro_rules! signed {
    ($($f:ident $t:ty),*) => { $(fn $f(self, v: $t) -> Res<()> { let v = i64::from(v); self.number(((v << 1) ^ (v >> 63)) as u64); Ok(()) })* };
}

impl<'a> ser::Serializer for &'a mut Writer {
    type Ok = ();
    type Error = Bad;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Fields<'a>;
    type SerializeStructVariant = Fields<'a>;

    numbers!(serialize_u16 u16, serialize_u32 u32, serialize_u64 u64);
    signed!(serialize_i8 i8, serialize_i16 i16, serialize_i32 i32, serialize_i64 i64);
    fn serialize_bool(self, v: bool) -> Res<()> {
        self.serialize_u8(v.into())
    }
    fn serialize_u8(self, v: u8) -> Res<()> {
        self.out.push(v);
        Ok(())
    }
    fn serialize_f32(self, v: f32) -> Res<()> {
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_f64(self, v: f64) -> Res<()> {
        self.out.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_char(self, v: char) -> Res<()> {
        self.serialize_u32(v.into())
    }
    fn serialize_str(self, v: &str) -> Res<()> {
        self.serialize_bytes(v.as_bytes())
    }
    fn serialize_bytes(self, v: &[u8]) -> Res<()> {
        self.number(v.len() as u64);
        self.out.extend_from_slice(v);
        Ok(())
    }
    fn serialize_none(self) -> Res<()> {
        self.serialize_u8(0)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, v: &T) -> Res<()> {
        self.out.push(1);
        v.serialize(self)
    }
    fn serialize_unit(self) -> Res<()> {
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Res<()> {
        Ok(())
    }
    fn serialize_unit_variant(self, _: &'static str, i: u32, _: &'static str) -> Res<()> {
        self.serialize_u32(i)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, v: &T) -> Res<()> {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(self, _: &'static str, i: u32, _: &'static str, v: &T) -> Res<()> {
        self.number(i.into());
        v.serialize(self)
    }
    fn serialize_seq(self, len: Option<usize>) -> Res<Self> {
        self.number(len.ok_or(Bad)? as u64);
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Res<Self> {
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Res<Self> {
        Ok(self)
    }
    fn serialize_tuple_variant(self, _: &'static str, i: u32, _: &'static str, _: usize) -> Res<Self> {
        self.number(i.into());
        Ok(self)
    }
    fn serialize_map(self, len: Option<usize>) -> Res<Self> {
        self.serialize_seq(len)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Res<Fields<'a>> {
        let start = self.out.len();
        Ok(Fields { w: self, start })
    }
    fn serialize_struct_variant(self, name: &'static str, i: u32, _: &'static str, n: usize) -> Res<Fields<'a>> {
        self.number(i.into());
        self.serialize_struct(name, n)
    }
    fn is_human_readable(&self) -> bool {
        false
    }
}

macro_rules! items {
    ($($t:ident $f:ident),*) => { $(impl ser::$t for &mut Writer {
        type Ok = ();
        type Error = Bad;
        fn $f<T: Serialize + ?Sized>(&mut self, v: &T) -> Res<()> { v.serialize(&mut **self) }
        fn end(self) -> Res<()> { Ok(()) }
    })* };
}
items!(SerializeSeq serialize_element, SerializeTuple serialize_element, SerializeTupleStruct serialize_field, SerializeTupleVariant serialize_field);

impl ser::SerializeMap for &mut Writer {
    type Ok = ();
    type Error = Bad;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, v: &T) -> Res<()> {
        v.serialize(&mut **self)
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, v: &T) -> Res<()> {
        v.serialize(&mut **self)
    }
    fn end(self) -> Res<()> {
        Ok(())
    }
}

macro_rules! fields {
    ($($t:ident),*) => { $(impl ser::$t for Fields<'_> {
        type Ok = ();
        type Error = Bad;
        fn serialize_field<T: Serialize + ?Sized>(&mut self, _: &'static str, v: &T) -> Res<()> { v.serialize(&mut *self.w) }
        fn end(self) -> Res<()> { self.close(); Ok(()) }
    })* };
}
fields!(SerializeStruct, SerializeStructVariant);

struct Reader<'de> {
    b: &'de [u8],
}

impl<'de> Reader<'de> {
    fn bytes(&mut self, n: usize) -> Res<&'de [u8]> {
        take(&mut self.b, n).map_err(|_| Bad)
    }
    fn number(&mut self) -> Res<u64> {
        let mut n = 0u64;
        for i in 0..10 {
            let b = self.bytes(1)?[0];
            if i == 9 && b > 1 {
                break;
            }
            n |= u64::from(b & 0x7F) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(n);
            }
        }
        Err(Bad)
    }
    /// A length: never more than what is there.
    fn length(&mut self) -> Res<usize> {
        usize::try_from(self.number()?).ok().filter(|n| *n <= self.b.len()).ok_or(Bad)
    }
}

macro_rules! read_numbers {
    ($($f:ident $v:ident $t:ty),*) => { $(fn $f<V: Visitor<'de>>(self, v: V) -> Res<V::Value> { v.$v(<$t>::try_from(self.number()?).map_err(|_| Bad)?) })* };
}
macro_rules! read_signed {
    ($($f:ident $v:ident $t:ty),*) => { $(fn $f<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        let n = self.number()?;
        v.$v(<$t>::try_from(((n >> 1) as i64) ^ -((n & 1) as i64)).map_err(|_| Bad)?)
    })* };
}

impl<'de> de::Deserializer<'de> for &mut Reader<'de> {
    type Error = Bad;

    read_numbers!(deserialize_u16 visit_u16 u16, deserialize_u32 visit_u32 u32, deserialize_u64 visit_u64 u64);
    read_signed!(deserialize_i8 visit_i8 i8, deserialize_i16 visit_i16 i16, deserialize_i32 visit_i32 i32, deserialize_i64 visit_i64 i64);
    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Res<V::Value> {
        Err(Bad)
    }
    fn deserialize_bool<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        match self.bytes(1)?[0] {
            0 => v.visit_bool(false),
            1 => v.visit_bool(true),
            _ => Err(Bad),
        }
    }
    fn deserialize_u8<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        v.visit_u8(self.bytes(1)?[0])
    }
    fn deserialize_f32<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        v.visit_f32(f32::from_le_bytes(self.bytes(4)?.try_into().map_err(|_| Bad)?))
    }
    fn deserialize_f64<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        v.visit_f64(f64::from_le_bytes(self.bytes(8)?.try_into().map_err(|_| Bad)?))
    }
    fn deserialize_char<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        v.visit_char(u32::try_from(self.number()?).ok().and_then(char::from_u32).ok_or(Bad)?)
    }
    fn deserialize_str<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        let n = self.length()?;
        v.visit_borrowed_str(std::str::from_utf8(self.bytes(n)?).map_err(|_| Bad)?)
    }
    fn deserialize_string<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        self.deserialize_str(v)
    }
    fn deserialize_bytes<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        let n = self.length()?;
        v.visit_borrowed_bytes(self.bytes(n)?)
    }
    fn deserialize_byte_buf<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        self.deserialize_bytes(v)
    }
    fn deserialize_option<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        match self.bytes(1)?[0] {
            0 => v.visit_none(),
            1 => v.visit_some(self),
            _ => Err(Bad),
        }
    }
    fn deserialize_unit<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        v.visit_unit()
    }
    fn deserialize_unit_struct<V: Visitor<'de>>(self, _: &'static str, v: V) -> Res<V::Value> {
        v.visit_unit()
    }
    fn deserialize_newtype_struct<V: Visitor<'de>>(self, _: &'static str, v: V) -> Res<V::Value> {
        v.visit_newtype_struct(self)
    }
    fn deserialize_seq<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        // Every entry takes at least a byte.
        let left = self.length()?;
        v.visit_seq(List { r: self, left })
    }
    fn deserialize_tuple<V: Visitor<'de>>(self, left: usize, v: V) -> Res<V::Value> {
        v.visit_seq(List { r: self, left })
    }
    fn deserialize_tuple_struct<V: Visitor<'de>>(self, _: &'static str, left: usize, v: V) -> Res<V::Value> {
        v.visit_seq(List { r: self, left })
    }
    fn deserialize_map<V: Visitor<'de>>(self, v: V) -> Res<V::Value> {
        let left = self.length()?;
        v.visit_map(List { r: self, left })
    }
    fn deserialize_struct<V: Visitor<'de>>(self, _: &'static str, _: &'static [&'static str], v: V) -> Res<V::Value> {
        let n = self.length()?;
        // Only what is in here; what the visitor leaves is from a later version.
        v.visit_seq(Struct { r: Reader { b: self.bytes(n)? } })
    }
    fn deserialize_enum<V: Visitor<'de>>(self, _: &'static str, _: &'static [&'static str], v: V) -> Res<V::Value> {
        v.visit_enum(Variant { r: self })
    }
    fn deserialize_identifier<V: Visitor<'de>>(self, _: V) -> Res<V::Value> {
        Err(Bad)
    }
    fn deserialize_ignored_any<V: Visitor<'de>>(self, _: V) -> Res<V::Value> {
        Err(Bad)
    }
    fn is_human_readable(&self) -> bool {
        false
    }
}

struct List<'a, 'de> {
    r: &'a mut Reader<'de>,
    left: usize,
}
impl<'de> de::SeqAccess<'de> for List<'_, 'de> {
    type Error = Bad;
    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Res<Option<T::Value>> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        seed.deserialize(&mut *self.r).map(Some)
    }
    fn size_hint(&self) -> Option<usize> {
        Some(self.left)
    }
}
impl<'de> de::MapAccess<'de> for List<'_, 'de> {
    type Error = Bad;
    fn next_key_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Res<Option<T::Value>> {
        de::SeqAccess::next_element_seed(self, seed)
    }
    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Res<T::Value> {
        seed.deserialize(&mut *self.r)
    }
    fn size_hint(&self) -> Option<usize> {
        Some(self.left)
    }
}

/// The fields of a struct, as far as they were written.
struct Struct<'de> {
    r: Reader<'de>,
}
impl<'de> de::SeqAccess<'de> for Struct<'de> {
    type Error = Bad;
    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Res<Option<T::Value>> {
        if self.r.b.is_empty() {
            return Ok(None);
        }
        seed.deserialize(&mut self.r).map(Some)
    }
}

struct Variant<'a, 'de> {
    r: &'a mut Reader<'de>,
}
impl<'de> de::EnumAccess<'de> for Variant<'_, 'de> {
    type Error = Bad;
    type Variant = Self;
    fn variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Res<(T::Value, Self)> {
        let i = u32::try_from(self.r.number()?).map_err(|_| Bad)?;
        Ok((seed.deserialize(de::value::U32Deserializer::<Bad>::from(i.into_deserializer()))?, self))
    }
}
impl<'de> de::VariantAccess<'de> for Variant<'_, 'de> {
    type Error = Bad;
    fn unit_variant(self) -> Res<()> {
        Ok(())
    }
    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Res<T::Value> {
        seed.deserialize(self.r)
    }
    fn tuple_variant<V: Visitor<'de>>(self, len: usize, v: V) -> Res<V::Value> {
        de::Deserializer::deserialize_tuple(self.r, len, v)
    }
    fn struct_variant<V: Visitor<'de>>(self, f: &'static [&'static str], v: V) -> Res<V::Value> {
        de::Deserializer::deserialize_struct(self.r, "", f, v)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::Deserialize;

    use super::*;
    use crate::crypto::Random;
    use crate::testing::SeededRandom;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    enum E {
        One,
        Two(u16),
        Three { a: String, b: Option<i32> },
        Four(u8, bool),
    }
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Id([u8; 4]);
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct All {
        id: Id,
        n: u64,
        neg: i8,
        f: f32,
        c: char,
        list: Vec<E>,
        map: BTreeMap<u32, Vec<u8>>,
        pair: (bool, f64),
        deep: Option<Box<All>>,
    }

    fn all() -> All {
        let e = vec![E::One, E::Two(300), E::Three { a: "ä€".into(), b: Some(-70_000) }, E::Four(9, true)];
        let inner = All { id: Id([1, 2, 3, 4]), n: u64::MAX, neg: -128, f: -0.5, c: '𝄞', list: e, map: [(7, vec![1; 300]), (9, vec![])].into(), pair: (true, 1e300), deep: None };
        All { n: 0, neg: 127, deep: Some(Box::new(inner.clone())), ..inner }
    }

    #[test]
    fn everything_comes_back_as_it_was() {
        let a = all();
        assert_eq!(dec::<All>(&enc(&a)).unwrap(), a);
        for n in [0, 127, 128, 1 << 35, u64::MAX] {
            assert_eq!(dec::<u64>(&enc(&n)).unwrap(), n);
        }
    }

    // The same thing in three versions of n0te.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Then {
        a: u32,
    }
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Today {
        a: u32,
        #[serde(default)]
        b: bool,
    }
    fn seven() -> u8 {
        7
    }
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Later {
        a: u32,
        #[serde(default)]
        b: bool,
        #[serde(default = "seven")]
        c: u8,
        #[serde(default)]
        d: Vec<Then>,
    }

    #[test]
    fn structs_grow_in_both_directions_also_deep_inside_lists() {
        let list = |n: u32| (0..n).map(|a| Today { a, b: a % 2 == 1 }).collect::<Vec<_>>();
        let today = enc(&(list(3), "danach"));
        let (l, s): (Vec<Later>, String) = dec(&today).unwrap();
        assert_eq!(l[1], Later { a: 1, b: true, c: 7, d: vec![] });
        assert_eq!((l.len(), s.as_str()), (3, "danach"));
        let (l, s): (Vec<Then>, String) = dec(&today).unwrap();
        assert_eq!((l[2].a, s.as_str()), (2, "danach"));
        let later = enc(&(vec![Later { a: 1, b: true, c: 1, d: vec![Then { a: 9 }] }, Later { a: 2, b: false, c: 2, d: vec![] }], "danach"));
        let (l, s): (Vec<Today>, String) = dec(&later).unwrap();
        assert_eq!((l, s.as_str()), (vec![Today { a: 1, b: true }, Today { a: 2, b: false }], "danach"));
        // A field that has to be there and isn't is no default.
        assert!(dec::<Today>(&[0]).is_err());
    }

    #[test]
    fn any_bytes_are_an_error_at_worst() {
        let mut rng = SeededRandom::new(3);
        let good = enc(&all());
        for i in 0..20_000 {
            let mut b = good.clone();
            if i % 2 == 0 {
                b.truncate(rng.below(b.len() as u64) as usize);
            }
            for _ in 0..rng.below(4) {
                let at = rng.below(b.len().max(1) as u64) as usize;
                if let Some(x) = b.get_mut(at) {
                    let mut r = [0];
                    rng.fill(&mut r);
                    *x = r[0];
                }
            }
            let _ = dec::<All>(&b);
        }
        // A length of nearly everything reserves nothing.
        assert!(dec::<Vec<u64>>(&enc(&(u64::MAX - 3))).is_err());
    }

    #[test]
    fn names_that_look_the_same() {
        assert!(same_name("Lea", " lea\u{200B}"));
        assert!(same_name("Lea M.", "Lea  M"));
        assert!(!same_name("Lea", "Leo"));
        assert!(!same_name("🦊", "🐻"));
        assert_eq!(clean_name(" Lea\u{202E}\n Marie\u{FEFF} ", 64), "Lea Marie");
    }
}
