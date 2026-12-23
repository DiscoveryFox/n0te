//! A finger held on a page (1.0): the menu that opens at it, as the user picked it in
//! Einstellungen › Finger halten — a **card** of big tiles (the default), a **bar** at the finger,
//! or a **ring** (hold, drag in a direction, let go). Which tiles show and in which order is the
//! user's too ("Kacheln auswählen und sortieren"); here also what can work at the spot (a board,
//! a text page, read only, something to paste), so both apps show the same. n0te Laptop/Tablet
//! uses it directly, Android through the FFI.

/// How the hold menu looks (setting `hold_menu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// Big tiles at the finger, everything at a glance.
    #[default]
    Card,
    /// One row at the finger with a preview of what is pasted, the page's row under it.
    Bar,
    /// A ring around the finger: drag towards a tile and let go.
    Ring,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Card, Style::Bar, Style::Ring];

    pub fn key(self) -> &'static str {
        match self {
            Style::Card => "card",
            Style::Bar => "bar",
            Style::Ring => "ring",
        }
    }

    /// Unknown (a newer app's) or missing: the card.
    pub fn from_key(s: &str) -> Style {
        match s.trim() {
            "bar" => Style::Bar,
            "ring" => Style::Ring,
            _ => Style::Card,
        }
    }
}

/// Something the hold menu can do at the spot (a tile of the card, a wedge of the ring).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tile {
    /// Select what is there (on empty paper: the selection tool).
    Select,
    /// A text box at the spot.
    Text,
    /// A picture at the spot.
    Picture,
    /// A graph at the spot.
    Graph,
    /// Insert space (the space tool).
    Space,
    /// The writing magnifier at the spot.
    Loupe,
    /// A live web page as a page of the notebook.
    Web,
    /// A video.
    Video,
    /// A PDF's pages into the notebook.
    Pdf,
    /// The browser beside the notebook.
    Browser,
    /// A web address that was copied, as a link card.
    Link,
    /// A cut-out of the page (the selection's "Ausschnitt").
    Snip,
    /// The ruler (the instrument picked last) on the page.
    Ruler,
    /// The laser pointer.
    Laser,
}

impl Tile {
    /// Every tile, in the order the settings list them.
    pub const ALL: [Tile; 14] = [
        Tile::Select,
        Tile::Text,
        Tile::Picture,
        Tile::Graph,
        Tile::Space,
        Tile::Loupe,
        Tile::Web,
        Tile::Video,
        Tile::Pdf,
        Tile::Browser,
        Tile::Link,
        Tile::Snip,
        Tile::Ruler,
        Tile::Laser,
    ];

    /// The ones a new device shows (the card's two rows of four).
    pub const DEFAULT: [Tile; 8] = [Tile::Select, Tile::Text, Tile::Picture, Tile::Graph, Tile::Space, Tile::Loupe, Tile::Web, Tile::Video];

    pub fn key(self) -> &'static str {
        match self {
            Tile::Select => "select",
            Tile::Text => "text",
            Tile::Picture => "picture",
            Tile::Graph => "graph",
            Tile::Space => "space",
            Tile::Loupe => "loupe",
            Tile::Web => "web",
            Tile::Video => "video",
            Tile::Pdf => "pdf",
            Tile::Browser => "browser",
            Tile::Link => "link",
            Tile::Snip => "snip",
            Tile::Ruler => "ruler",
            Tile::Laser => "laser",
        }
    }

    pub fn from_key(s: &str) -> Option<Tile> {
        Tile::ALL.into_iter().find(|t| t.key() == s.trim())
    }

    /// Its name on a tile (German; the laptop translates).
    pub fn label(self) -> &'static str {
        match self {
            Tile::Select => "Auswählen",
            Tile::Text => "Text",
            Tile::Picture => "Bild",
            Tile::Graph => "Graph",
            Tile::Space => "Platz",
            Tile::Loupe => "Lupe",
            Tile::Web => "Webseite",
            Tile::Video => "Video",
            Tile::Pdf => "PDF",
            Tile::Browser => "Browser",
            Tile::Link => "Link",
            Tile::Snip => "Ausschnitt",
            Tile::Ruler => "Lineal",
            Tile::Laser => "Laser",
        }
    }

    /// Its shorter name where room is tight (the bar, the ring).
    pub fn short(self) -> &'static str {
        match self {
            Tile::Select => "Auswahl",
            Tile::Web => "Web",
            other => other.label(),
        }
    }

    /// Whether it works at `spot`.
    pub fn works(self, spot: &Spot) -> bool {
        let edit = !spot.read_only;
        // On the paper itself (not beside the pages).
        let here = edit && !spot.off_page;
        match self {
            Tile::Select => here,
            Tile::Text => here && (!spot.board || spot.text_on_boards),
            Tile::Graph => here && !spot.text_page,
            Tile::Picture => edit && (!spot.text_page || spot.pictures_on_text),
            Tile::Space => here && spot.space && !spot.text_page && !spot.board,
            Tile::Loupe => here && spot.loupe && !spot.loupe_open && !spot.board,
            Tile::Web | Tile::Video | Tile::Pdf => edit,
            Tile::Link => edit && spot.link,
            Tile::Snip | Tile::Ruler => here && !spot.text_page,
            Tile::Browser | Tile::Laser => true,
        }
    }
}

/// What is true where the finger is held: the hold menu shows only what can work there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spot {
    /// A guest who may only read (or a notebook that can't be changed).
    pub read_only: bool,
    /// On a board (an endless canvas).
    pub board: bool,
    /// On a text page (typed text, no paper).
    pub text_page: bool,
    /// Something to paste (copied in n0te, a picture copied elsewhere, a cut-out on its way).
    pub paste: bool,
    /// A web address in the clipboard.
    pub link: bool,
    /// The writing magnifier is open already.
    pub loupe_open: bool,
    /// The magnifier is offered (its tool is in the bar).
    pub loupe: bool,
    /// The space tool is offered (the selection tool is in the bar).
    pub space: bool,
    /// A text box can go onto a board here (Android: yes; n0te Tablet: not yet).
    pub text_on_boards: bool,
    /// A picture can go onto a text page here (Android: yes; n0te Laptop and Tablet refuse it).
    pub pictures_on_text: bool,
    /// Beside the pages (no page under the finger): nothing that needs the paper.
    pub off_page: bool,
}

impl Spot {
    /// A page anyone may write on, nothing copied, every tool offered.
    pub fn plain() -> Spot {
        Spot { loupe: true, space: true, text_on_boards: true, pictures_on_text: true, ..Spot::default() }
    }
}

/// The user's tiles from the setting `hold_tiles` (keys separated by commas): unknown keys (a
/// newer app's) and repeats are dropped; nothing set: [`Tile::DEFAULT`]; "none": no tiles.
pub fn parse(text: &str) -> Vec<Tile> {
    let text = text.trim();
    if text.is_empty() {
        return Tile::DEFAULT.to_vec();
    }
    if text == "none" {
        return Vec::new();
    }
    let mut out: Vec<Tile> = Vec::new();
    for t in text.split(',').filter_map(Tile::from_key) {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// The setting's text for `tiles` ("none" for none at all).
pub fn text(tiles: &[Tile]) -> String {
    if tiles.is_empty() {
        return "none".into();
    }
    tiles.iter().map(|t| t.key()).collect::<Vec<_>>().join(",")
}

/// The picked tiles that work at `spot`, in the user's order.
pub fn shown(tiles: &[Tile], spot: &Spot) -> Vec<Tile> {
    tiles.iter().copied().filter(|t| t.works(spot)).collect()
}

/// What "Mehr" lists: the tiles that work at `spot` but aren't picked, in the settings' order.
pub fn more(tiles: &[Tile], spot: &Spot) -> Vec<Tile> {
    Tile::ALL.into_iter().filter(|t| !tiles.contains(t) && t.works(spot)).collect()
}

/// Whether the page's row (Seite · Neue · Merken · Drehen) shows: on a page, not for those who
/// only read.
pub fn page_row(spot: &Spot) -> bool {
    !spot.read_only && !spot.off_page
}

/// Whether anything at all can be offered at `spot` (else no menu opens).
pub fn anything(tiles: &[Tile], spot: &Spot) -> bool {
    (spot.paste && !spot.read_only) || page_row(spot) || !shown(tiles, spot).is_empty() || !more(tiles, spot).is_empty()
}

/// Turns tile `i` of `tiles` up (-1) or down (+1) in the order (the settings' sorting).
pub fn moved(tiles: &[Tile], i: usize, d: i32) -> Vec<Tile> {
    let mut out = tiles.to_vec();
    let j = i as i64 + i64::from(d);
    if i < out.len() && j >= 0 && (j as usize) < out.len() {
        out.swap(i, j as usize);
    }
    out
}

/// `tile` picked (at the end) or not any more.
pub fn toggled(tiles: &[Tile], tile: Tile) -> Vec<Tile> {
    let mut out = tiles.to_vec();
    match out.iter().position(|t| *t == tile) {
        Some(i) => {
            out.remove(i);
        }
        None => out.push(tile),
    }
    out
}

/// How many of the shown tiles the bar takes before "Mehr" (the rest goes there).
pub const BAR_TILES: usize = 6;

/// The ring's wedges: seven tiles and "Mehr", or eight tiles when nothing else is left.
pub const RING_WEDGES: usize = 8;

/// What the ring's wedges hold: `Some(tile)`, or `None` for "Mehr" (always the last one when
/// more works than fits). Fewer tiles: fewer wedges (at least the ones there are).
pub fn ring(tiles: &[Tile], spot: &Spot) -> Vec<Option<Tile>> {
    let shown = shown(tiles, spot);
    let rest = more(tiles, spot);
    if shown.len() <= RING_WEDGES && rest.is_empty() {
        return shown.into_iter().map(Some).collect();
    }
    let mut out: Vec<Option<Tile>> = shown.into_iter().take(RING_WEDGES - 1).map(Some).collect();
    out.push(None);
    out
}

/// The middle of wedge `i` of `n` as an angle (radians, screen coordinates: 0 points right,
/// clockwise as y grows down). Wedge 0 is on the right, the rest follow clockwise.
pub fn wedge_angle(i: usize, n: usize) -> f32 {
    std::f32::consts::TAU * i as f32 / n.max(1) as f32
}

/// The wedge a drag from the ring's middle points at (`dx`, `dy` in screen px, y down): none
/// while it is within `dead` px of the middle (the hole: let go there and the ring stays open
/// for a tap).
pub fn ring_wedge(dx: f32, dy: f32, n: usize, dead: f32) -> Option<usize> {
    if n == 0 || !(dx.is_finite() && dy.is_finite()) || dx.hypot(dy) < dead {
        return None;
    }
    let step = std::f32::consts::TAU / n as f32;
    let a = dy.atan2(dx).rem_euclid(std::f32::consts::TAU);
    Some(((a + step / 2.0) / step) as usize % n)
}

/// The ring's size (px): outer radius, inner radius (the hole with "Einfügen").
pub const RING_OUTER: f32 = 150.0;
pub const RING_INNER: f32 = 68.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_and_tiles_round_trip_and_unknowns_fall_back() {
        for s in Style::ALL {
            assert_eq!(Style::from_key(s.key()), s);
        }
        assert_eq!(Style::from_key(""), Style::Card);
        assert_eq!(Style::from_key("cube"), Style::Card);
        for t in Tile::ALL {
            assert_eq!(Tile::from_key(t.key()), Some(t));
            assert!(!t.label().is_empty() && t.short().len() <= t.label().len());
        }
        assert_eq!(Tile::ALL.len(), 14);
        assert_eq!(Tile::DEFAULT.len(), 8, "8 von 14");
    }

    #[test]
    fn the_setting_reads_leniently_and_writes_back() {
        assert_eq!(parse(""), Tile::DEFAULT.to_vec());
        assert_eq!(parse("none"), Vec::<Tile>::new());
        assert_eq!(parse("text, video,hologram,text,laser"), vec![Tile::Text, Tile::Video, Tile::Laser]);
        assert_eq!(parse(&text(&[Tile::Laser, Tile::Select])), vec![Tile::Laser, Tile::Select]);
        assert_eq!(parse(&text(&[])), Vec::<Tile>::new());
    }

    #[test]
    fn only_what_works_at_the_spot_shows() {
        let all = Tile::ALL.to_vec();
        let plain = Spot::plain();
        // On ordinary paper everything but the link (nothing copied) works.
        assert_eq!(shown(&all, &plain).len(), 13);
        assert!(!shown(&all, &plain).contains(&Tile::Link));
        assert!(shown(&all, &Spot { link: true, ..plain }).contains(&Tile::Link));
        // A text page: no graphs, space, cut-outs or ruler; pictures only where the app can put
        // them there. (Both and the magnifier were there in 0.53.0.)
        let text_page = shown(&all, &Spot { text_page: true, ..plain });
        for t in [Tile::Graph, Tile::Space, Tile::Snip, Tile::Ruler] {
            assert!(!text_page.contains(&t), "{t:?}");
        }
        assert!(text_page.contains(&Tile::Text) && text_page.contains(&Tile::Picture) && text_page.contains(&Tile::Loupe));
        assert!(!shown(&all, &Spot { text_page: true, pictures_on_text: false, ..plain }).contains(&Tile::Picture));
        // A board: no space, no magnifier; text only where the app can put it there.
        let board = shown(&all, &Spot { board: true, ..plain });
        assert!(!board.contains(&Tile::Space) && !board.contains(&Tile::Loupe) && board.contains(&Tile::Text));
        assert!(!shown(&all, &Spot { board: true, text_on_boards: false, ..plain }).contains(&Tile::Text));
        // Only reading: the browser and the laser, no page row, nothing to paste.
        let read = Spot { read_only: true, paste: true, ..plain };
        assert_eq!(shown(&all, &read), vec![Tile::Browser, Tile::Laser]);
        assert!(!page_row(&read));
        assert!(anything(&all, &read));
        // No tile picked: "Mehr" still has the browser and the laser.
        assert_eq!(more(&[], &read), vec![Tile::Browser, Tile::Laser]);
        // Beside the pages: what needs no paper (a picture, pages, the browser …), no page row.
        let off = Spot { off_page: true, ..plain };
        let beside = shown(&all, &off);
        assert!(!beside.contains(&Tile::Text) && !beside.contains(&Tile::Select) && !beside.contains(&Tile::Space));
        assert!(beside.contains(&Tile::Picture) && beside.contains(&Tile::Pdf) && beside.contains(&Tile::Browser));
        assert!(!page_row(&off));
        // The magnifier once, and only where its tool is offered.
        assert!(!shown(&all, &Spot { loupe_open: true, ..plain }).contains(&Tile::Loupe));
        assert!(!shown(&all, &Spot { loupe: false, ..plain }).contains(&Tile::Loupe));
        assert!(!shown(&all, &Spot { space: false, ..plain }).contains(&Tile::Space));
    }

    #[test]
    fn the_users_order_stays_and_mehr_holds_the_rest() {
        let mine = vec![Tile::Video, Tile::Text, Tile::Space];
        let plain = Spot::plain();
        assert_eq!(shown(&mine, &plain), mine);
        let rest = more(&mine, &plain);
        assert_eq!(rest.first(), Some(&Tile::Select));
        assert!(!rest.contains(&Tile::Video) && !rest.contains(&Tile::Link));
        assert_eq!(rest.len() + mine.len(), 13);
        assert_eq!(moved(&mine, 0, 1), vec![Tile::Text, Tile::Video, Tile::Space]);
        assert_eq!(moved(&mine, 0, -1), mine, "the first can't go up");
        assert_eq!(moved(&mine, 2, 1), mine, "the last can't go down");
        assert_eq!(toggled(&mine, Tile::Text), vec![Tile::Video, Tile::Space]);
        assert_eq!(toggled(&mine, Tile::Laser), vec![Tile::Video, Tile::Text, Tile::Space, Tile::Laser]);
    }

    #[test]
    fn the_ring_takes_seven_and_mehr_or_all_of_few() {
        let plain = Spot::plain();
        let r = ring(&Tile::DEFAULT, &plain);
        assert_eq!(r.len(), 8);
        assert_eq!(r[7], None, "more works than fits: the last wedge is Mehr");
        assert_eq!(r[0], Some(Tile::Select));
        // Every tile picked but on a spot where only a few work: no Mehr.
        let read = Spot { read_only: true, ..plain };
        assert_eq!(ring(&Tile::ALL, &read), vec![Some(Tile::Browser), Some(Tile::Laser)]);
    }

    #[test]
    fn a_drag_points_at_the_wedge_in_its_direction() {
        let n = 8;
        assert_eq!(ring_wedge(0.0, 0.0, n, 20.0), None);
        assert_eq!(ring_wedge(10.0, 5.0, n, 20.0), None, "inside the hole");
        assert_eq!(ring_wedge(100.0, 0.0, n, 20.0), Some(0), "right");
        assert_eq!(ring_wedge(0.0, 100.0, n, 20.0), Some(2), "down (screen y grows down)");
        assert_eq!(ring_wedge(-100.0, 0.0, n, 20.0), Some(4), "left");
        assert_eq!(ring_wedge(0.0, -100.0, n, 20.0), Some(6), "up");
        assert_eq!(ring_wedge(100.0, -100.0, n, 20.0), Some(7), "up right");
        // Just across a border it is the next one; the middle of a wedge is its angle.
        assert_eq!(ring_wedge(100.0, 40.0, n, 20.0), Some(0));
        assert_eq!(ring_wedge(100.0, 43.0, n, 20.0), Some(1));
        for i in 0..n {
            let a = wedge_angle(i, n);
            assert_eq!(ring_wedge(a.cos() * 90.0, a.sin() * 90.0, n, 20.0), Some(i));
        }
        assert_eq!(ring_wedge(f32::NAN, 1.0, n, 0.0), None);
        assert_eq!(ring_wedge(5.0, 0.0, 0, 0.0), None);
    }
}
