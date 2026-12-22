//! What a message can hold. A message is a list of parts; a part of a kind this version doesn't
//! know stays as it came ([`Part::Unknown`]) and shows once n0te is updated.

use n0te_core::ink::{self, Brush, InkPoint};
use serde::{Deserialize, Serialize};

use crate::codec::{clean, clean_name, dec, enc};
use crate::{Error, Result};

pub const MAX_TEXT: usize = 20_000;
/// The largest message with all its parts (bigger things are files).
pub const MAX_MESSAGE: usize = 180 << 10;
const MAX_PARTS: usize = 32;
const MAX_PICTURE: usize = 64 << 10;
/// In pixels: a tiny file can claim to be a picture that fills all memory.
const MAX_SIDE: u32 = 4096;

/// A stroke as pages have it; `points` in core's ink encoding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub width: f32,
    pub thinning: f32,
    pub colour: u32,
    pub kind: u8,
    pub points: Vec<u8>,
}

impl Stroke {
    pub fn new(brush: &Brush, points: &[InkPoint]) -> Stroke {
        Stroke { width: brush.width, thinning: brush.thinning, colour: brush.color, kind: brush.kind, points: ink::encode_points(points) }
    }
    /// The same with fewer points where the pen moved straight on (`tolerance` in points; 0.15
    /// can't be seen): handwriting gets several times smaller for the narrow ways.
    pub fn thinned(brush: &Brush, points: &[InkPoint], tolerance: f32) -> Stroke {
        Stroke::new(brush, &thin(points, tolerance))
    }
    pub fn brush(&self) -> Brush {
        Brush { width: self.width, thinning: self.thinning, color: self.colour, kind: self.kind }
    }
    pub fn ink(&self) -> Vec<InkPoint> {
        ink::decode_points(&self.points).unwrap_or_default()
    }
    fn check(&self) -> bool {
        self.width.is_finite() && (0.0..=1000.0).contains(&self.width) && self.thinning.is_finite() && ink::decode_points(&self.points).is_ok()
    }
}

/// Ramer-Douglas-Peucker, with the pressure as a third direction (a full change of pressure
/// counts like 4 points of way), without recursion.
fn thin(p: &[InkPoint], tolerance: f32) -> Vec<InkPoint> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let v = |i: usize| [p[i].x, p[i].y, p[i].pressure * 4.0];
    let mut keep = vec![false; p.len()];
    keep[0] = true;
    keep[p.len() - 1] = true;
    let mut todo = vec![(0, p.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let (s, e) = (v(a), v(b));
        let d: [f32; 3] = std::array::from_fn(|k| e[k] - s[k]);
        let len2: f32 = d.iter().map(|x| x * x).sum();
        let mut far = (tolerance * tolerance, 0);
        for i in a + 1..b {
            let q = v(i);
            let t = if len2 > 0.0 { ((0..3).map(|k| (q[k] - s[k]) * d[k]).sum::<f32>() / len2).clamp(0.0, 1.0) } else { 0.0 };
            let off: f32 = (0..3).map(|k| (q[k] - s[k] - t * d[k]).powi(2)).sum();
            if off > far.0 {
                far = (off, i);
            }
        }
        if far.1 > 0 {
            keep[far.1] = true;
            todo.extend([(a, far.1), (far.1, b)]);
        }
    }
    p.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// A place in a notebook. The sheet may be gone by now: `picture` shows it as it was.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Place {
    pub notebook: String,
    pub sheet: String,
    /// The spot on the sheet in page units; none: the whole sheet.
    pub at: Option<[f32; 2]>,
    /// "Analysis" and "Seite 4", as they were called then.
    pub title: String,
    pub label: String,
    /// A small PNG or JPEG.
    pub picture: Vec<u8>,
}

/// What a file is, so the app knows what tapping it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileKind {
    File,
    Pdf,
    /// Sheets as a n0te bundle ("3 Seiten").
    Sheets,
    Notebook,
    Picture,
}

/// A file, offered: it only comes when the friend taps it (see [`crate::files`]).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOffer {
    /// The hash of its contents.
    pub hash: [u8; 32],
    /// The key it is sealed with on the way.
    pub key: [u8; 32],
    pub name: String,
    pub size: u64,
    pub kind: FileKind,
    /// How many pages, if that means something.
    pub pages: u32,
}

impl std::fmt::Debug for FileOffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FileOffer({:?}, {} bytes, {:?})", self.name, self.size, self.kind)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    Ink(Vec<Stroke>),
    Place(Place),
    File(FileOffer),
    /// A pen, a bar, a design: core's own JSON.
    Pen(String),
    Bar(String),
    Design(String),
    /// A shared notebook: the invite link for this one person.
    Share { link: String, title: String, write: bool },
    /// From a later n0te.
    Unknown { kind: u16, data: Vec<u8> },
}

/// The size a PNG or JPEG claims to have; anything else isn't a picture here.
fn picture_size(b: &[u8]) -> Option<(u32, u32)> {
    let be = |b: &[u8]| b.iter().fold(0u32, |n, x| n << 8 | u32::from(*x));
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be(b.get(16..20)?), be(b.get(20..24)?)));
    }
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut at = 2;
    loop {
        let (mark, len) = (*b.get(at + 1)?, be(b.get(at + 2..at + 4)?) as usize);
        if b[at] != 0xFF || len < 2 {
            return None;
        }
        // The frame's head, not the tables between.
        if matches!(mark, 0xC0..=0xCF) && !matches!(mark, 0xC4 | 0xC8 | 0xCC) {
            return Some((be(b.get(at + 7..at + 9)?), be(b.get(at + 5..at + 7)?)));
        }
        at += 2 + len;
    }
}

/// An invite link, not something else that opens when it is tapped.
fn is_link(s: &str) -> bool {
    (s.starts_with("n0te://") || s.starts_with("https://")) && s.len() <= 8 << 10 && s.bytes().all(|b| b.is_ascii_graphic())
}

#[derive(Serialize, Deserialize)]
struct Shared {
    link: String,
    title: String,
    write: bool,
}

#[derive(Serialize, Deserialize)]
struct Tagged {
    kind: u16,
    data: Vec<u8>,
}

fn pack(part: &Part) -> Tagged {
    let (kind, data) = match part {
        Part::Text(t) => (1, enc(t)),
        Part::Ink(s) => (2, enc(s)),
        Part::Place(p) => (3, enc(p)),
        Part::File(f) => (4, enc(f)),
        Part::Pen(j) => (5, enc(j)),
        Part::Bar(j) => (6, enc(j)),
        Part::Design(j) => (7, enc(j)),
        Part::Share { link, title, write } => (8, enc(&Shared { link: link.clone(), title: title.clone(), write: *write })),
        Part::Unknown { kind, data } => (*kind, data.clone()),
    };
    Tagged { kind, data }
}

fn unpack(t: Tagged) -> Part {
    let read = || -> Result<Part> {
        let d = &t.data;
        let part = match t.kind {
            1 => Part::Text(clean(&dec::<String>(d)?, MAX_TEXT)),
            2 => Part::Ink(dec(d)?),
            3 => {
                let mut p: Place = dec(d)?;
                p.title = clean_name(&p.title, 200);
                p.label = clean_name(&p.label, 100);
                p.at = p.at.filter(|a| a.iter().all(|v| v.is_finite() && v.abs() < 1e7));
                if !picture_size(&p.picture).is_some_and(|(w, h)| (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h)) {
                    p.picture.clear();
                }
                Part::Place(p)
            }
            4 => {
                let mut f: FileOffer = dec(d)?;
                f.name = crate::files::safe_name(&f.name);
                Part::File(f)
            }
            5 => Part::Pen(dec(d)?),
            6 => Part::Bar(dec(d)?),
            7 => Part::Design(dec(d)?),
            8 => {
                let s: Shared = dec(d)?;
                Part::Share { link: s.link, title: clean_name(&s.title, 200), write: s.write }
            }
            _ => return Err(Error::Newer),
        };
        check(&part)?;
        Ok(part)
    };
    read().unwrap_or(Part::Unknown { kind: t.kind, data: t.data })
}

fn check(p: &Part) -> Result<()> {
    let ok = match p {
        Part::Text(t) => t.chars().count() <= MAX_TEXT,
        Part::Ink(s) => s.iter().all(Stroke::check),
        Part::Place(p) => p.picture.len() <= MAX_PICTURE && p.notebook.len() <= 64 && p.sheet.len() <= 64,
        Part::Share { link, .. } => is_link(link),
        // (Core reads and checks these; here only that nothing unseen is in them.)
        Part::Pen(j) | Part::Bar(j) | Part::Design(j) => !j.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')),
        _ => true,
    };
    if ok { Ok(()) } else { Err(Error::TooBig) }
}

/// For sending: checked, so a friend never gets what they would refuse.
pub(crate) fn pack_all(parts: &[Part]) -> Result<Vec<u8>> {
    if parts.is_empty() {
        return Err(Error::Empty);
    }
    if parts.len() > MAX_PARTS {
        return Err(Error::TooMany);
    }
    parts.iter().try_for_each(check)?;
    let b = enc(&parts.iter().map(pack).collect::<Vec<_>>());
    if b.len() > MAX_MESSAGE { Err(Error::TooBig) } else { Ok(b) }
}

pub(crate) fn unpack_all(b: &[u8]) -> Vec<Part> {
    dec::<Vec<Tagged>>(b).unwrap_or_default().into_iter().take(MAX_PARTS).map(unpack).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(n: usize) -> Vec<InkPoint> {
        (0..n).map(|i| InkPoint { x: i as f32 * 0.4, y: (i as f32 * 0.05).sin() * 12.0, pressure: 0.5 + 0.2 * (i as f32 * 0.02).cos(), t_ms: i as u32 * 4 }).collect()
    }

    #[test]
    fn parts_come_back_and_unknown_ones_are_kept() {
        let parts = vec![
            Part::Text("Kommst du bei Aufgabe 3 weiter?".into()),
            Part::Ink(vec![Stroke::new(&Brush::default(), &wave(20))]),
            Part::Place(Place { notebook: "nb".into(), sheet: "s4".into(), at: Some([10.0, 20.0]), title: "Analysis".into(), label: "Seite 4".into(), picture: png(300, 200) }),
            Part::Pen("{}".into()),
            Part::Share { link: "n0te://invite/x".into(), title: "Analysis".into(), write: true },
            Part::Unknown { kind: 900, data: vec![1, 2, 3] },
        ];
        assert_eq!(unpack_all(&pack_all(&parts).unwrap()), parts);
        assert!(matches!(pack_all(&[]), Err(Error::Empty)));
        assert!(pack_all(&[Part::Text("x".repeat(MAX_TEXT + 1))]).is_err());
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 6, 0, 0, 0, 1, 2, 3, 4]);
        b
    }

    #[test]
    fn what_someone_sends_is_cleaned_once_for_everyone() {
        let back = |p: &Part| unpack(pack(p));
        let place = |picture: Vec<u8>| Part::Place(Place { title: "a\u{202E}b\n c".into(), at: Some([f32::MAX, 1.0]), picture, ..Place::default() });
        let jpeg = |w: u16, h: u16| {
            let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xC4, 0, 3, 9, 0xFF, 0xC2, 0, 11, 8];
            b.extend(h.to_be_bytes());
            b.extend(w.to_be_bytes());
            b.extend([1, 0, 0x11, 0]);
            b
        };
        for (picture, ok) in [(png(4096, 1), true), (png(60_000, 60_000), false), (png(0, 5), false), (jpeg(640, 480), true), (jpeg(640, 65_000), false), (vec![0xFF, 0xD8], false), (b"GIF89a".to_vec(), false)] {
            let Part::Place(p) = back(&place(picture.clone())) else { panic!() };
            assert_eq!((p.title.as_str(), p.at, p.picture == picture), ("ab c", None, ok));
        }
        for n in 0..30 {
            picture_size(&jpeg(640, 480)[..n.min(22)]);
        }
        let share = |link: &str| matches!(back(&Part::Share { link: link.into(), title: "x".into(), write: false }), Part::Share { .. });
        assert!(share("n0te://invite/x") && share("https://example.org/#abc"));
        assert!(!share("file:///etc/passwd") && !share("https://a b") && !share("javascript:1") && !share("n0te://a\u{202E}"));
        assert!(matches!(back(&Part::Pen("{\u{0}}".into())), Part::Unknown { kind: 5, .. }));
    }

    #[test]
    fn a_broken_part_does_not_take_the_others_with_it() {
        let bad = Stroke { points: vec![1, 200, 1], ..Stroke::new(&Brush::default(), &wave(3)) };
        let b = enc(&vec![Tagged { kind: 2, data: enc(&vec![bad]) }, Tagged { kind: 1, data: enc(&"da") }]);
        let p = unpack_all(&b);
        assert!(matches!(p[0], Part::Unknown { kind: 2, .. }));
        assert_eq!(p[1], Part::Text("da".into()));
    }

    #[test]
    fn thinned_ink_keeps_its_shape() {
        let p = wave(500);
        let s = Stroke::thinned(&Brush::default(), &p, 0.15);
        let q = s.ink();
        assert!(q.len() * 4 < p.len(), "{} of {}", q.len(), p.len());
        for a in &p {
            let near = q.windows(2).map(|w| {
                let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
                let t = (((a.x - w[0].x) * dx + (a.y - w[0].y) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                (a.x - w[0].x - t * dx).hypot(a.y - w[0].y - t * dy)
            });
            assert!(near.fold(f32::MAX, f32::min) < 0.2);
        }
    }
}
