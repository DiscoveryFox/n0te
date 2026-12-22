//! A notebook's cover (1.0): a kind and a colour. "Einfarbig" (the colour with the title's
//! initial small in dots), "Initiale" (the initial large), "Streifen", "Punkte", or "Bild" (the
//! notebook's first page, as before).
//!
//! Stored in the notebook's document as one word, so older n0te versions keep reading it: "page"
//! (the first page), a colour ("blue": Einfarbig), a kind alone ("initial", "stripes", "dots": on
//! black, the covers before 1.0), or "kind:colour" ("stripes:blue"). Whatever an older version
//! doesn't know it shows as the first page; whatever this one doesn't know is the first page too.

/// What is drawn on a cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The colour, the title's initial small in dots ("Einfarbig").
    Plain,
    /// The title's initial large in dots.
    Initial,
    Stripes,
    Dots,
    /// The notebook's first page ("Bild").
    Page,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Plain, Kind::Initial, Kind::Stripes, Kind::Dots, Kind::Page];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Plain => "plain",
            Kind::Initial => "initial",
            Kind::Stripes => "stripes",
            Kind::Dots => "dots",
            Kind::Page => "page",
        }
    }

    pub fn from_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Its name in the new notebook and the cover menu (German; the desktop translates it).
    pub fn name(self) -> &'static str {
        match self {
            Kind::Plain => "Einfarbig",
            Kind::Initial => "Initiale",
            Kind::Stripes => "Streifen",
            Kind::Dots => "Punkte",
            Kind::Page => "Bild",
        }
    }
}

/// A cover colour: its id (stored), its name, the colour (0xRRGGBB) and the colour of what is
/// drawn on it (the initial, stripes, dots).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour {
    pub id: &'static str,
    pub name: &'static str,
    pub rgb: u32,
    pub ink: u32,
}

/// The cover colours, in the order they are offered. The first six are the colours of the covers
/// before 1.0 (same values: old notebooks look the same); "cream" is new.
pub const COLOURS: [Colour; 7] = [
    Colour { id: "blue", name: "Blau", rgb: 0x1E5BD8, ink: 0xFFFFFF },
    Colour { id: "red", name: "Rot", rgb: 0xD71921, ink: 0xFFFFFF },
    Colour { id: "green", name: "Grün", rgb: 0x138A47, ink: 0xFFFFFF },
    Colour { id: "orange", name: "Orange", rgb: 0xE08A00, ink: 0xFFFFFF },
    Colour { id: "purple", name: "Lila", rgb: 0x7B3FD0, ink: 0xFFFFFF },
    Colour { id: "black", name: "Schwarz", rgb: 0x161618, ink: 0xF2F2F4 },
    Colour { id: "cream", name: "Creme", rgb: 0xEFE6D4, ink: 0x3B3225 },
];

/// The colour with `id` (None: not a cover colour).
pub fn colour(id: &str) -> Option<&'static Colour> {
    COLOURS.iter().find(|c| c.id == id)
}

/// A cover as stored, read: its kind and its colour's id (the first page keeps the colour asked
/// for last, "blue" when there is none, so switching to a kind again starts from a colour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cover {
    pub kind: Kind,
    pub colour: &'static str,
}

/// The cover a notebook's stored word means ("" or anything unknown: its first page).
pub fn parse(stored: &str) -> Cover {
    let s = stored.trim();
    let page = Cover { kind: Kind::Page, colour: "blue" };
    if let Some((k, c)) = s.split_once(':') {
        return match (Kind::from_id(k), colour(c)) {
            (Some(Kind::Page), Some(c)) => Cover { kind: Kind::Page, colour: c.id },
            (Some(kind), Some(c)) => Cover { kind, colour: c.id },
            _ => page,
        };
    }
    if let Some(c) = colour(s) {
        return Cover { kind: Kind::Plain, colour: c.id };
    }
    match Kind::from_id(s) {
        // The kinds before 1.0 lay on black.
        Some(kind @ (Kind::Initial | Kind::Stripes | Kind::Dots)) => Cover { kind, colour: "black" },
        _ => page,
    }
}

/// The word stored for a cover: what an older n0te reads the same where it can ("blue",
/// "initial"), else "kind:colour".
pub fn compose(kind: Kind, colour_id: &str) -> String {
    let c = colour(colour_id).map(|c| c.id).unwrap_or("blue");
    match kind {
        Kind::Page => "page".into(),
        Kind::Plain => c.into(),
        k if c == "black" => k.id().into(),
        k => format!("{}:{c}", k.id()),
    }
}

/// What the cover is called in a few words ("Blau", "Streifen · Grün", "Bild").
pub fn describe(stored: &str) -> String {
    let c = parse(stored);
    let name = colour(c.colour).map(|c| c.name).unwrap_or("");
    match c.kind {
        Kind::Page => Kind::Page.name().into(),
        Kind::Plain => name.into(),
        k => format!("{} · {name}", k.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_covers_before_1_0_read_as_they_looked() {
        assert_eq!(parse(""), Cover { kind: Kind::Page, colour: "blue" });
        assert_eq!(parse("page"), Cover { kind: Kind::Page, colour: "blue" });
        assert_eq!(parse("initial"), Cover { kind: Kind::Initial, colour: "black" });
        assert_eq!(parse("stripes"), Cover { kind: Kind::Stripes, colour: "black" });
        assert_eq!(parse("dots"), Cover { kind: Kind::Dots, colour: "black" });
        for (id, c) in [("black", "black"), ("red", "red"), ("blue", "blue"), ("green", "green"), ("orange", "orange"), ("purple", "purple")] {
            assert_eq!(parse(id), Cover { kind: Kind::Plain, colour: c });
        }
        // The old colours keep their values.
        assert_eq!(colour("red").map(|c| c.rgb), Some(0xD71921));
        assert_eq!(colour("blue").map(|c| c.rgb), Some(0x1E5BD8));
        assert_eq!(colour("black").map(|c| c.rgb), Some(0x161618));
    }

    #[test]
    fn a_cover_is_stored_so_older_versions_read_what_they_can() {
        assert_eq!(compose(Kind::Plain, "green"), "green");
        assert_eq!(compose(Kind::Initial, "black"), "initial", "the old word");
        assert_eq!(compose(Kind::Stripes, "black"), "stripes");
        assert_eq!(compose(Kind::Stripes, "blue"), "stripes:blue");
        assert_eq!(compose(Kind::Dots, "cream"), "dots:cream");
        assert_eq!(compose(Kind::Page, "red"), "page");
        assert_eq!(compose(Kind::Plain, "nonsense"), "blue", "an unknown colour: blue");
        // Every kind and colour comes back as it was put in (the first page keeps no colour).
        for k in Kind::ALL {
            for c in COLOURS {
                let back = parse(&compose(k, c.id));
                assert_eq!(back.kind, k);
                if k != Kind::Page {
                    assert_eq!(back.colour, c.id, "{k:?} {}", c.id);
                }
            }
        }
    }

    #[test]
    fn unknown_words_are_the_first_page_and_covers_have_short_names() {
        for s in ["gold", "stripes:gold", "sparkles:blue", "::", "page:blue:x"] {
            assert_eq!(parse(s).kind, Kind::Page, "{s}");
        }
        assert_eq!(describe("blue"), "Blau");
        assert_eq!(describe("stripes:green"), "Streifen · Grün");
        assert_eq!(describe("initial"), "Initiale · Schwarz");
        assert_eq!(describe(""), "Bild");
        assert!(COLOURS.iter().all(|c| c.rgb <= 0xFFFFFF && c.ink <= 0xFFFFFF));
    }
}
