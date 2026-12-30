//! n0te Tablet: the app set up for pen and touch, the port of the Android tablet app.
//!
//! The pen writes ink (pen types, colours, widths and the fountain pen's character from
//! [`n0te_core::pens`], the same rules as on the Android tablet), the eraser takes whole
//! strokes or cuts them (eraser end of the pen, or the eraser tool), the lasso selects; fingers
//! pan and zoom. Strokes go live to the other devices while they are drawn (the sync service's
//! "live" command) and are stored at pen-up. Undo / redo work on this app's own edits, across
//! pages, like on the tablet.
//!
//! Pen events come from [`pen`] (Windows: the real pen; elsewhere the page view turns a mouse
//! drag into the same events) in window coordinates; each goes to the pane under it.

pub mod keyboard;
pub mod overlay;
pub mod pen;
pub mod pentest;
pub mod extras;
pub mod recognize;
pub mod toolbar;
pub mod tools;

use std::collections::HashMap;

use iced::{Point, Rectangle, Size, Task};
use n0te_core::ink::{Brush, InkPoint};
use n0te_core::pens::{self, Fountain, FountainOptions, PenType};
use n0te_core::sheet::Sheet;
use n0te_core::snap;

use crate::app::{App, Message, Screen};
use crate::pages::{Camera, LiveInk};
use crate::split::PaneKey;
use pen::{PenEvent, Phase};

/// The device name our own live strokes carry in the page view (other devices use their id).
pub const LOCAL: &str = "";

/// The tool the pen uses (the eraser end of the pen erases whatever the tool).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Marker,
    Eraser,
    Lasso,
    /// A rectangle dragged out selects what it covers (by the lasso's rule).
    Rect,
    /// "Ausschnitt": a rectangle dragged out becomes a picture of that part of the page
    /// (n0te's paste, the system clipboard, "Als Bild speichern").
    Snip,
    /// Tap: a new text box there, or edit the one tapped.
    Text,
    /// A red point the others see (live session, guests).
    Laser,
    /// Put the pen down and drag: space goes into the page there, down or sideways.
    Space,
    /// The paint bucket: a tap fills the closed area there (a tint, or hatching).
    Fill,
}

/// How the eraser erases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EraserMode {
    /// Whole strokes it touches.
    Stroke,
    /// Only where it passes (strokes are cut).
    Area,
}

/// Toolbar actions.
#[derive(Debug, Clone)]
pub enum Msg {
    Tool(Tool),
    Pen(PenType),
    /// Colour slot `i` of the palette: the pen's colour, or (something selected) the selection's
    /// colour while the pen keeps its own.
    Color(usize),
    /// The selection gets this colour (0xAARRGGBB, its bar's swatches); the pen keeps its own.
    Recolor(u32),
    Width(usize),
    /// Palette `i` of the colours shown (the pen's, or the marker's while it is in use).
    Palette(usize),
    /// Colour slot `i` of the palette shown set to a colour (the colour menu), and picked.
    SetColor(usize, u32),
    /// The palette shown back as it comes.
    ResetPalette,
    /// The laser's strokes that stay are let go (the laser button again; trails "hover", "hold").
    LaserClear,
    /// "Farbe aufnehmen" for colour slot `i`: the next touch of the pen on a page takes the ink
    /// there (the colour menu's pipette).
    Pipette(usize),
    /// The colour menu's picker moved: slot, hue, saturation, brightness (not applied yet).
    ColorHsv(usize, f32, f32, f32),
    /// Another slot of the palette in the colour menu: picked, and the menu edits it.
    EditSlot(usize),
    /// 1.0 (pkg M): "Eigene Farbe" let go (the picker's colour is kept: recent, saved).
    ColorDone(usize),
    /// 1.0: "Zurück" in "Eigene Farbe": the slot gets the colour it had before.
    ColorBack(usize),
    /// 1.0: "Als Favoriten-Stift merken": the pen (or marker) with slot `i`'s colour as a favourite.
    FavouriteInk(usize),
    /// The pen's line: solid, dashed, dotted, dash-dot.
    Dash(u8),
    /// Picks a favourite (its index); keys 1–6 do too (on the page shown).
    Favourite(usize),
    /// Keeps the tool as it is now as a favourite.
    AddFavourite,
    /// Keeps filling with the colour in use (a tint or hatching) as a favourite.
    AddFillFavourite,
    /// The next (1) or the previous (-1) page of favourites (a swipe across them).
    FavouritePage(i32),
    /// Lets go of a favourite (right click or the pen's side button on it).
    RemoveFavourite(usize),
    EraserMode(EraserMode),
    Undo,
    Redo,
    FingerDraws(bool),
    /// "Mitwandern" on / off: zoomed in, a lift in the band at the right moves the page on.
    WriteFlow(bool),
    DeleteSelection,
    ClearSelection,
    Copy,
    Cut,
    /// Paste what was copied in the middle of the view.
    Paste,
    /// A frame while drawing (hold timers for shapes and arrows).
    Frame,
    /// Handwriting of a sheet was read (notebook, sheet, lines, keys to drop).
    Indexed(String, String, Vec<n0te_core::sheet::IndexLine>, Vec<String>),
    /// The ruler on / off.
    Ruler(bool),
    /// Fingers moved the ruler (in that pane).
    RulerMoved(PaneKey, tools::Ruler),
    /// Which instrument the ruler button lays down (0 ruler, 1 Geodreieck, 2 protractor, 3 compass).
    Instrument(u8),
    /// How opaque the instruments are (the instrument menu's slider).
    InstrumentOpacity(f32),
    /// "An Ansicht anpassen": the instrument sized and placed to lie whole in the view.
    InstrumentFit,
    /// The instrument turned to this angle as it reads (degrees, counter-clockwise as on paper).
    Angle(f32),
    /// Its angle field typed in (turns it as soon as it reads as degrees).
    AngleText(String),
    /// The writing magnifier on / off.
    Loupe(bool),
    /// Its frame back or on along the line.
    LoupeStep(bool),
    /// Its frame to the next line.
    LoupeNewLine,
    /// A finger slid (or pinched) the paper in its strip: the strip's camera now.
    LoupeCamera(crate::pages::Camera),
    /// The board in view on its own / back to the pages.
    Board(bool),
    /// Width preset `i` set to a width (its slider).
    SetWidth(usize, f32),
    /// The eraser's radius (screen points).
    EraserSize(f32),
    /// The bucket hatches (else a see-through tint).
    FillHatch(bool),
    /// What the barrel button does (a key of [`BARREL`]).
    Barrel(&'static str),
    /// What button 2 and the eraser end do (keys of [`BARREL`]).
    Barrel2(&'static str),
    EraserEnd(&'static str),
    /// "Stift testen": its pad shows (or not); where it is in the window; its trail emptied.
    PenTest(bool),
    PenTestAt(Rectangle),
    /// The settings scrolled: how far, and where they show (the pad moves with them).
    PenTestScroll(f32, Rectangle),
    PenTestClear,
    /// The fountain pen's character (the pen menu).
    Fountain(FountainSet),
    /// The selection's line: the next of solid, dashed, dotted, dash-dot.
    /// The selected strokes that can have one get line `0..4` (solid, dashed, dotted, dash-dot).
    SetSelectionDash(u8),
    /// Arrowheads for the selected lines: 0 none, 1 at the end, 2 at the start, 3 at both.
    SetSelectionArrows(u8),
    /// The selection's lines of handwriting turned level (each about its middle).
    Straighten,
    /// "Als Bild": the selection's part of the page as a picture file in the export folder.
    SelectionPicture,
    /// A cut-out was made (notebook, the pictures or why not, whether it goes into a file).
    Snipped(std::sync::Arc<Result<Snipped, String>>, bool),
    /// "Als Bild speichern" in the toast after a cut-out.
    SavePicture,
    /// The last cut-out onto an own device's clipboard (its id), through n0te-sync.
    SendPicture(String),
}

/// A cut-out made ([`crate::snip`]): as PNG (system clipboard, file) and JPEG (n0te's paste),
/// its pixels and its size in page points.
pub struct Snipped {
    pub png: Vec<u8>,
    pub jpeg: Vec<u8>,
    pub px: (u32, u32),
    pub rgba: Vec<u8>,
    pub size: (f32, f32),
}

impl std::fmt::Debug for Snipped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Snipped({}×{} px)", self.px.0, self.px.1)
    }
}

/// The colour menu's picker while it moves: which slot (of which palette and inks, starting
/// from which colour) and the hue, saturation and brightness so far.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorEdit {
    pub slot: usize,
    pub palette: usize,
    pub marker: bool,
    pub from: u32,
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

/// One of the fountain pen's options, as the pen menu sets it.
#[derive(Debug, Clone, Copy)]
pub enum FountainSet {
    Sensitivity(f32),
    Speed(f32),
    Nib(pens::Nib),
    Taper(bool),
}

/// A stroke being written.
struct Drawing {
    pane: PaneKey,
    notebook: String,
    sheet: String,
    /// The sheet's top-left corner in page coordinates.
    origin: (f32, f32),
    brush: Brush,
    points: Vec<InkPoint>,
    fountain: Option<Fountain>,
    /// Time of the first sample (stored times count from there).
    t0: u32,
    live_id: u64,
    /// Samples already sent live, and how many live messages went out.
    sent: usize,
    seq: u32,
    /// Where the pen last settled (shapes snap when it rests there long enough; the hold
    /// checks run again while it rests on).
    rest: snap::Rest,
    /// The stroke snapped to a shape and follows the pen while it stays down.
    held: Option<snap::Held>,
    snapped: bool,
    /// The hold timers' clock: the latest sample's time (the stroke's own ms) and when it came;
    /// between samples the time counts on from there (one clock, the samples').
    clock: (u32, std::time::Instant),
    /// The strokes around it as possible lines for arrowheads (ids alongside) and the area they
    /// were read from, read when first needed.
    lines: Option<(n0te_core::ink::Rect, (Vec<String>, Vec<n0te_core::arrows::LineStroke>))>,
    /// Strokes the snap replaces (the first barb of a two-barb head).
    replaces: Vec<String>,
    /// Written through the magnifier: its strip's camera (else the pane's).
    map: Option<Camera>,
    /// Along the ruler's edge (-1 top, 1 bottom; 0 free).
    edge: i8,
}

impl Drawing {
    /// Now on the hold timers' clock (the stroke's own ms).
    fn now_ms(&self) -> u32 {
        self.clock.0.saturating_add(self.clock.1.elapsed().as_millis().min(u32::MAX as u128) as u32)
    }
}

/// How long the ring that shows a snap (no buzz on a pen laptop) takes to fade.
pub const PULSE: std::time::Duration = std::time::Duration::from_millis(420);

/// The eraser under way.
struct Erasing {
    pane: PaneKey,
    notebook: String,
    sheet: String,
    origin: (f32, f32),
    mode: EraserMode,
    /// The eraser's path in sheet points (x, y, radius).
    path: Vec<(f32, f32, f32)>,
    /// Strokes touched so far (stroke mode).
    hit: Vec<String>,
    /// Erasing through the magnifier: its strip's camera (else the pane's).
    map: Option<Camera>,
}

/// The selection being moved (or scaled from its bottom-right corner).
struct Moving {
    pane: PaneKey,
    sheet: String,
    origin: (f32, f32),
    /// Where the pen went down (sheet points).
    start: (f32, f32),
    scale_mode: bool,
    /// The selected strokes as they were.
    strokes: Vec<(String, Brush, Vec<InkPoint>)>,
    bounds: n0te_core::ink::Rect,
    dx: f32,
    dy: f32,
    scale: f32,
    /// Turned by the knob above the frame: the angle the pen started at (about the middle of
    /// the selection) and how far it turned (radians; near 15° steps it snaps to them).
    turn: Option<(f32, f32)>,
    /// The selected pictures, graphs, text boxes and tapes as boxes (their outlines move with
    /// the pen; strokes move as ink).
    boxes: Vec<n0te_core::turn::Turned>,
    /// The selection's turned frame ([`Selection::frame`]): it scales from that frame's corner.
    frame: Option<n0te_core::turn::Turned>,
    /// A text box's width grip taken: the box as it was, and its width now.
    widen: Option<(n0te_core::sheet::TextBox, f32)>,
}

impl Moving {
    /// The point scaling keeps where it is: the top-left corner of the frame (as it lies).
    fn anchor(&self) -> (f32, f32) {
        self.frame.map_or((self.bounds.x0, self.bounds.y0), |f| f.to_page(0.0, 0.0))
    }
}

/// A lasso being drawn.
struct Lassoing {
    pane: PaneKey,
    notebook: String,
    sheet: String,
    origin: (f32, f32),
    polygon: Vec<f32>,
    /// A rectangle (the corner it started at, sheet points) instead of a free loop.
    rect: Option<(f32, f32)>,
    /// A cut-out, not a selection.
    snip: bool,
}

/// One of this app's edits, for undo / redo.
#[derive(Debug, Clone)]
pub(crate) enum Edit {
    /// An edit of a sheet (in the sheet's own history): (notebook, sheet).
    Sheet(String, String),
    /// Space put in or taken out: the sheet's part when something moved, and the page's
    /// shape before and after (notebook, sheet, moved, node, before, after).
    Space(String, String, bool, String, extras::Shape, extras::Shape),
    /// A page edit (delete, add, move, rename, paper, size …): one step of the notebook's own
    /// page history (`Notebook::undo`), in the same timeline as the ink.
    Notebook(String),
    /// Pages turned with what is on them (notebook, nodes, quarter turns): undo turns them back.
    Turn(String, Vec<String>, i32),
}

impl Edit {
    /// The notebook the edit was made in.
    fn notebook(&self) -> &str {
        match self {
            Edit::Sheet(nb, _) | Edit::Space(nb, ..) | Edit::Notebook(nb) | Edit::Turn(nb, ..) => nb,
        }
    }
}

/// Selected strokes on one sheet.
#[derive(Debug, Clone)]
pub struct Selection {
    pub notebook: String,
    pub sheet: String,
    pub ids: Vec<String>,
    /// Around the selected strokes, in the sheet's points.
    pub bounds: n0te_core::ink::Rect,
    /// One turned picture, graph, text box or tape selected (no strokes): its own box as it
    /// lies, which the frame, its corner and its knob follow (core `turn::selection_frame`).
    /// None: the upright `bounds` are the frame.
    pub frame: Option<n0te_core::turn::Turned>,
    /// One typed text box selected: the grip on the right side of its frame sets its width
    /// (the text wraps anew).
    pub text: bool,
}

/// What of a selection the pen took ([`Selection::hit`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grip {
    /// The knob: it turns.
    Knob,
    /// The frame's bottom-right corner: it scales.
    Corner,
    /// A text box's right side: its width.
    Width,
    /// Inside: it moves.
    Inside,
}

impl Selection {
    /// The selection's turning knob (sheet points): beyond the side that is the top of its frame.
    pub fn knob(&self, zoom: f32) -> (f32, f32) {
        match &self.frame {
            Some(f) => f.grown(FRAME_PAD_PX / zoom).knob(KNOB_PX / zoom).1,
            None => knob_at(&self.bounds, zoom),
        }
    }

    /// The width grip of one selected text box (sheet points): the middle of its frame's right
    /// side.
    pub fn width_grip(&self, zoom: f32) -> Option<(f32, f32)> {
        if !self.text {
            return None;
        }
        let pad = FRAME_PAD_PX / zoom;
        Some(match &self.frame {
            Some(f) => {
                let g = f.grown(pad);
                g.to_page(g.w, g.h / 2.0)
            }
            None => (self.bounds.x1 + pad, (self.bounds.y0 + self.bounds.y1) / 2.0),
        })
    }

    /// What the pen at `local` (sheet points) takes: the knob, a text box's width grip, the
    /// corner that scales it (bottom-right of its frame), or inside; None: off it.
    fn hit(&self, local: (f32, f32), zoom: f32) -> Option<Grip> {
        let reach = 22.0 / zoom;
        let near = |p: (f32, f32)| (local.0 - p.0).hypot(local.1 - p.1) < reach;
        if near(self.knob(zoom)) {
            return Some(Grip::Knob);
        }
        if self.width_grip(zoom).is_some_and(near) {
            return Some(Grip::Width);
        }
        let (inside, corner) = match &self.frame {
            Some(f) => {
                let c = f.grown(FRAME_PAD_PX / zoom);
                let (x, y) = c.to_page(c.w, c.h);
                (f.grown(10.0 / zoom).contains(local.0, local.1, 0.0), (local.0 - x).hypot(local.1 - y) < reach)
            }
            None => {
                let b = self.bounds.inflate(10.0 / zoom);
                (b.contains(local.0, local.1), (local.0 - b.x1).hypot(local.1 - b.y1) < reach)
            }
        };
        if corner {
            return Some(Grip::Corner);
        }
        inside.then_some(Grip::Inside)
    }
}

/// A favourite: a tool as it was set, picked again with one click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Favourite {
    /// The pen or the marker: its type, colour (0xAARRGGBB), width (points), its line.
    Pen { marker: bool, pen: PenType, color: u32, width: f32, dash: u8 },
    /// The eraser: whole strokes or only an area, its size (px).
    Eraser { area: bool, size: u16 },
    /// A way to select: the lasso, or putting space in.
    Select(Tool),
    Laser,
    /// The paint bucket: a colour, as a tint or hatched.
    Fill { color: u32, hatch: bool },
}

/// At most this many favourites, this many to a page of the bar (a swipe pages through them).
pub const MAX_FAVOURITES: usize = 18;
pub const FAVOURITES_PAGE: usize = 6;

impl Favourite {
    /// As kept in tablet.conf: pens with their own colour and width ("P|pen|#RRGGBB|2.00|line",
    /// "M|…"; before 0.49 a palette and slots: "P|pen|palette|colour|width|line", still read),
    /// the other tools in forms an older app drops ("E|area|12", "S|lasso", "L", "F|#RRGGBB|1").
    fn key(&self) -> String {
        match *self {
            Favourite::Pen { marker, pen, color, width, dash } => format!("{}|{}|#{:06X}|{width:.2}|{dash}", if marker { "M" } else { "P" }, pen.key(), color & 0x00FF_FFFF),
            Favourite::Eraser { area, size } => format!("E|{}|{size}", if area { "area" } else { "stroke" }),
            Favourite::Select(t) => format!("S|{}", match t { Tool::Space => "space", Tool::Rect => "rect", Tool::Snip => "snip", _ => "lasso" }),
            Favourite::Laser => "L".into(),
            Favourite::Fill { color, hatch } => format!("F|#{:06X}|{}", color & 0x00FF_FFFF, u8::from(hatch)),
        }
    }
    /// Reads a [`key`](Self::key); `widths`: the width presets an older pen's slot meant.
    fn from_key(s: &str, widths: &[f32; 4]) -> Option<Favourite> {
        let f: Vec<&str> = s.split('|').collect();
        let n = pens::PALETTES.len();
        let hex = |c: &str| c.strip_prefix('#').and_then(|h| u32::from_str_radix(h, 16).ok()).filter(|v| *v <= 0x00FF_FFFF).map(|v| v | 0xFF00_0000);
        let old = |pa: &str, c: &str| Some(pens::PALETTES[pa.parse::<usize>().ok()? % n][c.parse::<usize>().ok()? % 6]);
        let (m, pen, color, width, dash) = match f.as_slice() {
            ["E", mode, size] => return Some(Favourite::Eraser { area: *mode == "area", size: size.parse::<f32>().ok().filter(|s| s.is_finite())?.clamp(3.0, 60.0) as u16 }),
            ["S", "space"] => return Some(Favourite::Select(Tool::Space)),
            ["S", "lasso"] => return Some(Favourite::Select(Tool::Lasso)),
            ["S", "rect"] => return Some(Favourite::Select(Tool::Rect)),
            ["S", "snip"] => return Some(Favourite::Select(Tool::Snip)),
            ["L"] => return Some(Favourite::Laser),
            ["F", c, h] => return Some(Favourite::Fill { color: hex(c)?, hatch: *h == "1" }),
            ["F", pa, c, h] => return Some(Favourite::Fill { color: old(pa, c)?, hatch: *h == "1" }),
            [m, p, c, w, d] if c.starts_with('#') => (*m, *p, hex(c)?, w.parse::<f32>().ok().filter(|w| w.is_finite())?.clamp(pens::MIN_WIDTH, pens::MAX_WIDTH), *d),
            [m, p, pa, c, w] => (*m, *p, old(pa, c)?, widths[w.parse::<usize>().ok()? % 4], "0"),
            [m, p, pa, c, w, d] => (*m, *p, old(pa, c)?, widths[w.parse::<usize>().ok()? % 4], *d),
            _ => return None,
        };
        if m != "P" && m != "M" {
            return None;
        }
        Some(Favourite::Pen { dash: dash.parse::<u8>().unwrap_or(0).min(3), marker: m == "M", pen: PenType::from_key(pen)?, color, width })
    }
}

#[cfg(test)]
mod favourite_tests {
    use super::*;

    #[test]
    fn every_kind_of_favourite_is_kept_and_old_ones_still_load() {
        let all = [
            Favourite::Pen { marker: false, pen: PenType::Fountain, color: 0xFFF2A2B1, width: 3.2, dash: 1 },
            Favourite::Pen { marker: true, pen: PenType::Ballpoint, color: 0xFFFFE600, width: 1.4, dash: 0 },
            Favourite::Eraser { area: true, size: 24 },
            Favourite::Eraser { area: false, size: 10 },
            Favourite::Select(Tool::Lasso),
            Favourite::Select(Tool::Space),
            Favourite::Select(Tool::Rect),
            Favourite::Select(Tool::Snip),
            Favourite::Laser,
            Favourite::Fill { color: 0xFF7B3FD0, hatch: true },
        ];
        let w = pens::WIDTHS;
        for f in all {
            assert_eq!(Favourite::from_key(&f.key(), &w), Some(f), "{}", f.key());
        }
        // As older versions kept pens (five and six fields: palette and slots) and fills.
        assert_eq!(Favourite::from_key("P|FOUNTAIN|0|2|1", &w), Some(Favourite::Pen { marker: false, pen: PenType::Fountain, color: pens::PALETTES[0][2], width: w[1], dash: 0 }));
        assert_eq!(Favourite::from_key("M|BALLPOINT|1|0|3|0", &[1.0, 2.0, 3.0, 4.5]), Some(Favourite::Pen { marker: true, pen: PenType::Ballpoint, color: pens::PALETTES[1][0], width: 4.5, dash: 0 }));
        assert_eq!(Favourite::from_key("F|0|3|1", &w), Some(Favourite::Fill { color: pens::PALETTES[0][3], hatch: true }));
        // Unknown kinds (from a newer version) are dropped.
        assert_eq!(Favourite::from_key("X|whatever", &w), None);
        assert_eq!(Favourite::from_key("X|FOUNTAIN|#123456|2|0", &w), None);
        assert_eq!(Favourite::from_key("S|zauberstab", &w), None);
    }
}

/// The compass on the page: its needle and radius (page points), and the arc being drawn.
#[derive(Debug, Clone)]
pub struct CompassState {
    pub key: PaneKey,
    /// The notebook and sheet it draws on, and that sheet's top-left (page points).
    pub on: Option<(String, String, (f32, f32))>,
    /// 0 no needle yet, 1 the radius being set, 2 ready to draw.
    pub stage: u8,
    pub c: tools::Compass,
    pub moving: bool,
    /// The arc being drawn: start angle, how far it turned, the last angle, when it began.
    pub arc: Option<(f32, f32, f32, u32)>,
}

/// The barrel button's choices and their names (as the tablet's "Stifttaste").
pub const BARREL: [(&str, &str); 5] = [("erase", "Radieren"), ("mark", "Markieren"), ("select", "Auswählen"), ("laser", "Laserpointer"), ("none", "Nichts")];

pub struct Tablet {
    /// A stroke just snapped to a shape while the pen is held: the ring pulsing out from the pen
    /// (pane, page point, since when).
    pub pulse: Option<(PaneKey, Point, std::time::Instant)>,
    /// The instrument the ruler button lays down (0 ruler, 1 Geodreieck, 2 protractor, 3 compass).
    pub instrument: u8,
    /// How opaque an instrument's body is (core instruments::OPACITY by default).
    pub instrument_opacity: f32,
    /// Which instruments' "how to use it" was said already (bit k: instrument k; 0.53.0).
    pub instrument_hints: u8,
    /// How large each instrument is made (ruler, Geodreieck, protractor; 1 true size), kept.
    pub instrument_scales: [f32; 3],
    /// The pen on an instrument's grip, resizing it: the pane, the instrument as it was, where
    /// the pen went down (page points).
    pub(crate) gripping: Option<(PaneKey, tools::Ruler, (f32, f32))>,
    /// The bucket hatches (else a see-through tint).
    pub fill_hatch: bool,
    /// What the pen's barrel button does while held (as on the tablet): "erase", "mark",
    /// "select", "laser" or "none".
    pub barrel: &'static str,
    /// The same for button 2 and the eraser end (Android's pen_button2, pen_eraser_end).
    pub barrel2: &'static str,
    pub eraser_end: &'static str,
    /// "Stift testen" in the settings, while it shows.
    pub pen_test: Option<pentest::PenTest>,
    /// The compass, while it is chosen and laid down.
    pub compass: Option<CompassState>,
    /// The pen's line (core ink DASH_*: solid, dashed, dotted, dash-dot; pencils stay solid).
    pub dash: u8,
    /// Favourite pens, picked with one tap (or keys 1–6).
    pub favourites: Vec<Favourite>,
    /// The page of favourites the bar shows ([`FAVOURITES_PAGE`] to a page).
    pub fav_page: usize,
    pub tool: Tool,
    /// The tool before the current one (the Apple Pencil's double tap switches back to it).
    pub last_tool: Tool,
    pub pen: PenType,
    /// The pen's and the marker's inks (`[0]` pen, `[1]` marker): each its own palettes,
    /// widths, colour and width in use. The bar shows the one of the tool in use ([`Tablet::set`]).
    pub inks: [pens::InkSet; 2],
    /// The marker was the last of the two in use (the bar shows its inks for the other tools).
    pub marker_last: bool,
    /// The colour menu's picker, moved but not applied yet.
    pub color_edit: Option<ColorEdit>,
    /// Colours set lately in the colour menu (newest first, at most 10).
    pub recent: Vec<u32>,
    /// The colour menu's pipette is out for this colour slot.
    pub pipette: Option<usize>,
    pub fountain: FountainOptions,
    pub pencil_opacity: f32,
    pub eraser_mode: EraserMode,
    /// Eraser radius in screen points (the same size at every zoom).
    pub eraser_size: f32,
    /// A finger writes like the pen (devices without a pen); two fingers still pan and zoom.
    pub finger_draws: bool,
    /// "Mitwandern beim Schreiben" (off by default, like on the tablet).
    pub write_flow: bool,
    /// The line being written with Mitwandern on, and a move due.
    pub flow: Option<extras::Flow>,
    /// Where the pen hovers (pane, page point), for the cursor ring.
    pub hover: Option<(PaneKey, Point)>,
    pub selection: Option<Selection>,
    /// The lasso's outline while it is drawn (page coordinates), for the view.
    pub lasso_outline: Option<(PaneKey, Vec<Point>)>,
    /// The selection being moved, scaled or turned: its pane, sheet, frame and the outlines of
    /// its boxes (pictures, graphs, text, tapes), in the sheet's points, as the pen has them now.
    pub moving_view: Option<(PaneKey, String, [(f32, f32); 4], Vec<[(f32, f32); 4]>)>,
    /// The laser point (pane, page point) while the laser tool touches.
    pub laser: Option<(PaneKey, Point)>,
    /// The ruler on the pages (in that pane).
    pub ruler: Option<(PaneKey, tools::Ruler)>,
    /// The instrument's angle field as typed (its menu, a finger tap on it).
    pub angle_text: String,
    /// The writing magnifier, when open.
    pub loupe: Option<extras::Loupe>,
    /// Space being dragged into a page.
    pub space: Option<extras::SpaceDrag>,
    /// A "+" being tapped or dragged.
    pub handle: Option<extras::HandleDrag>,
    drawing: Option<Drawing>,
    erasing: Option<Erasing>,
    lassoing: Option<Lassoing>,
    moving: Option<Moving>,
    /// Where and when the pen went down (window point, ms): a short touch without moving is a tap.
    down: Option<(Point, u32, u32)>,
    /// Copied strokes, relative to their top-left corner.
    pub clip: Vec<(Brush, Vec<InkPoint>)>,
    /// A cut-out to paste instead (its blob, size in page points).
    pub clip_image: Option<(String, f32, f32)>,
    /// The last cut-out as PNG while the toast offers "Als Bild speichern".
    pub snipped: Option<Vec<u8>>,
    /// 1.0 (pkg M): a cut-out is being made (for n0te's clipboard), and "Einfügen" was asked
    /// for meanwhile: it is pasted as soon as it is there.
    pub snipping: bool,
    pub paste_after_snip: bool,
    /// Sheets whose handwriting is to be read (since when), and whether a read runs.
    index_due: HashMap<(String, String), std::time::Instant>,
    indexing: bool,
    /// Sheets kept open so their undo history lives on: (notebook, sheet) → sheet, and the
    /// notebook's change stamp when it last caught up with its file.
    pub(crate) sheets: HashMap<(String, String), (std::sync::Arc<Sheet>, u64)>,
    /// Each notebook's change stamp as last read, and when (read again after [`STAMP_FRESH`]:
    /// the eraser asks for its sheet with every sample, and reading a file each time adds up).
    stamps: HashMap<String, (std::time::Instant, u64)>,
    /// Our edits, oldest first (undo goes back through them across pages); and what was undone.
    pub(crate) undo: Vec<Edit>,
    pub(crate) redo: Vec<Edit>,
    next_live: u64,
}

impl Default for Tablet {
    fn default() -> Self {
        Tablet {
            tool: Tool::Pen,
            last_tool: Tool::Pen,
            pen: PenType::Fountain,
            inks: [pens::InkSet::pen(), pens::InkSet::marker()],
            marker_last: false,
            color_edit: None,
            recent: Vec::new(),
            pipette: None,
            fountain: FountainOptions::default(),
            pencil_opacity: pens::PENCIL_OPACITY,
            eraser_mode: EraserMode::Stroke,
            eraser_size: 10.0,
            finger_draws: false,
            write_flow: false,
            favourites: Vec::new(),
            fav_page: 0,
            dash: 0,
            instrument: 0,
            pulse: None,
            instrument_opacity: n0te_core::instruments::OPACITY,
            instrument_hints: 0,
            instrument_scales: [1.0; 3],
            gripping: None,
            fill_hatch: false,
            barrel: "erase",
            barrel2: "erase",
            eraser_end: "erase",
            pen_test: None,
            compass: None,
            flow: None,
            hover: None,
            selection: None,
            lasso_outline: None,
            moving_view: None,
            laser: None,
            ruler: None,
            angle_text: String::new(),
            loupe: None,
            space: None,
            handle: None,
            drawing: None,
            erasing: None,
            lassoing: None,
            moving: None,
            down: None,
            clip: Vec::new(),
            clip_image: None,
            snipped: None,
            snipping: false,
            paste_after_snip: false,
            index_due: HashMap::new(),
            indexing: false,
            sheets: HashMap::new(),
            stamps: HashMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            // Unique enough across restarts (live ids only tell strokes apart while drawn).
            next_live: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64 & 0xFFFF_FFFF).unwrap_or(1) << 16,
        }
    }
}

impl Tablet {
    /// The sheets of notebook `nb` kept open here (they may hold edits still on their way to
    /// disk): sheet id → sheet.
    pub(crate) fn kept_of(&self, nb: &str) -> HashMap<String, std::sync::Arc<Sheet>> {
        self.sheets.iter().filter(|((n, _), _)| n == nb).map(|((_, s), (sheet, _))| (s.clone(), sheet.clone())).collect()
    }

    /// Kept sheet `sheet` of `nb` caught up with the notebook's files at change stamp `stamp`.
    pub(crate) fn caught_up(&mut self, nb: &str, sheet: &str, stamp: u64) {
        if let Some(k) = self.sheets.get_mut(&(nb.to_string(), sheet.to_string())) {
            k.1 = stamp;
        }
    }

    /// The pen as it is now as a favourite (None for the other tools).
    pub fn current_favourite(&self) -> Option<Favourite> {
        Some(match self.tool {
            Tool::Pen | Tool::Marker => {
                let marker = self.tool == Tool::Marker;
                Favourite::Pen { dash: if marker { 0 } else { self.dash }, marker, pen: self.pen, color: self.ink(), width: self.set().width_now() }
            }
            Tool::Eraser => Favourite::Eraser { area: self.eraser_mode == EraserMode::Area, size: self.eraser_size.round().clamp(3.0, 60.0) as u16 },
            Tool::Lasso | Tool::Space | Tool::Rect | Tool::Snip => Favourite::Select(self.tool),
            Tool::Laser => Favourite::Laser,
            Tool::Fill => Favourite::Fill { color: self.ink(), hatch: self.fill_hatch },
            Tool::Text => return None,
        })
    }

    /// The page of favourites the bar shows (0…), and how many pages there are.
    pub fn favourite_pages(&self) -> (usize, usize) {
        let pages = self.favourites.len().div_ceil(FAVOURITES_PAGE).max(1);
        (self.fav_page.min(pages - 1), pages)
    }

/// Where the tool choice is kept: tablet.conf next to the app's settings.
    fn conf_path() -> std::path::PathBuf {
        crate::settings::path().with_file_name("tablet.conf")
    }

    /// The tools as last left (pen type, palette, colour, width, the widths, eraser, fountain pen).
    pub fn load() -> Tablet {
        let mut t = Tablet::default();
        let Ok(text) = std::fs::read_to_string(Self::conf_path()) else { return t };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            let num = |d: f32| v.parse::<f32>().unwrap_or(d);
            match k.trim() {
                "pen" => t.pen = PenType::from_key(v).unwrap_or(t.pen),
                "tool" => {
                    t.tool = match v {
                        "marker" => Tool::Marker,
                        "eraser" => Tool::Eraser,
                        "lasso" => Tool::Lasso,
                        "rect" => Tool::Rect,
                        "snip" => Tool::Snip,
                        "text" => Tool::Text,
                        "space" => Tool::Space,
                        _ => Tool::Pen,
                    }
                }
                // The pen's inks (as before 0.49, when the marker shared them), the marker's own.
                "palette" | "marker_palette" => {
                    let set = &mut t.inks[usize::from(k.trim() != "palette")];
                    set.palette = v.parse().unwrap_or(0) % set.palettes.len();
                }
                "color" | "marker_color" => t.inks[usize::from(k.trim() != "color")].color = v.parse().unwrap_or(0) % 6,
                "width" | "marker_width" => t.inks[usize::from(k.trim() != "width")].width = v.parse().unwrap_or(1) % 4,
                "widths" | "marker_widths" => {
                    let set = &mut t.inks[usize::from(k.trim() != "widths")];
                    for (i, w) in v.split(',').filter_map(|w| w.trim().parse::<f32>().ok()).filter(|w| w.is_finite()).take(4).enumerate() {
                        set.widths[i] = w.clamp(pens::MIN_WIDTH, pens::MAX_WIDTH);
                    }
                }
                "colors" => t.inks[0].read_colors(v),
                "marker_colors" => t.inks[1].read_colors(v),
                "marker_last" => t.marker_last = v == "1",
                "recent" => t.recent = v.split(',').filter_map(|c| u32::from_str_radix(c.trim(), 16).ok()).filter(|c| *c <= 0x00FF_FFFF).map(|c| c | 0xFF00_0000).take(10).collect(),
                "eraser" => t.eraser_mode = if v == "area" { EraserMode::Area } else { EraserMode::Stroke },
                "eraser_size" => t.eraser_size = num(t.eraser_size).clamp(3.0, 60.0),
                "fp_sensitivity" => t.fountain.sensitivity = num(t.fountain.sensitivity).clamp(0.0, 1.0),
                "fp_speed" => t.fountain.speed = num(t.fountain.speed).clamp(0.0, 1.0),
                "fp_nib" => t.fountain.nib = pens::Nib::from_key(v),
                "fp_taper" => t.fountain.taper = v != "0",
                "pencil_opacity" => t.pencil_opacity = num(t.pencil_opacity).clamp(0.15, 1.0),
                "finger_draws" => t.finger_draws = v == "1",
                "write_flow" => t.write_flow = v == "1",
                "dash" => t.dash = v.parse::<u8>().unwrap_or(0).min(3),
                "instrument" => t.instrument = v.parse::<u8>().unwrap_or(0).min(3),
                "instrument_hints" => t.instrument_hints = v.parse::<u8>().unwrap_or(0),
                "instrument_opacity" => t.instrument_opacity = v.parse::<f32>().ok().filter(|o| o.is_finite()).map_or(n0te_core::instruments::OPACITY, |o| o.clamp(n0te_core::instruments::OPACITY_MIN, n0te_core::instruments::OPACITY_MAX)),
                "instrument_scales" => {
                    for (i, s) in v.split(',').filter_map(|s| s.trim().parse::<f32>().ok()).take(3).enumerate() {
                        t.instrument_scales[i] = n0te_core::instruments::Instrument::new(n0te_core::instruments::Kind::Ruler, 0.0, 0.0).scaled(s).size();
                    }
                }
                "fill_hatch" => t.fill_hatch = v == "1",
                "barrel" => t.barrel = BARREL.iter().find(|(k, _)| *k == v).map_or("erase", |(k, _)| k),
                "barrel2" => t.barrel2 = BARREL.iter().find(|(k, _)| *k == v).map_or("erase", |(k, _)| k),
                "eraser_end" => t.eraser_end = BARREL.iter().find(|(k, _)| *k == v).map_or("erase", |(k, _)| k),
                "favourites" => t.favourites = v.split(';').filter_map(|f| Favourite::from_key(f, &t.inks[0].widths)).take(MAX_FAVOURITES).collect(),
                _ => {}
            }
        }
        t
    }

    /// Writes the tool choice (n0te Tablet only; tests never do).
    pub fn save(&self) {
        let tool = match self.tool {
            Tool::Marker => "marker",
            Tool::Eraser => "eraser",
            Tool::Lasso => "lasso",
            Tool::Rect => "rect",
            Tool::Snip => "snip",
            Tool::Text => "text",
            Tool::Space => "space",
            Tool::Pen | Tool::Laser | Tool::Fill => "pen",
        };
        let widths = |set: &pens::InkSet| set.widths.iter().map(|w| format!("{w:.2}")).collect::<Vec<_>>().join(",");
        let [pen, marker] = &self.inks;
        let f = &self.fountain;
        let text = format!(
            "pen={}\ntool={tool}\npalette={}\ncolor={}\nwidth={}\nwidths={}\neraser={}\neraser_size={:.1}\nfp_sensitivity={:.2}\nfp_speed={:.2}\nfp_nib={}\nfp_taper={}\npencil_opacity={:.2}\nfinger_draws={}\nwrite_flow={}\nfavourites={}\ndash={}\ninstrument={}\ninstrument_opacity={:.2}\ninstrument_scales={}\nfill_hatch={}\nbarrel={}\n",
            self.pen.key(),
            pen.palette,
            pen.color,
            pen.width,
            widths(pen),
            if self.eraser_mode == EraserMode::Area { "area" } else { "stroke" },
            self.eraser_size,
            f.sensitivity,
            f.speed,
            f.nib.key(),
            u8::from(f.taper),
            self.pencil_opacity,
            u8::from(self.finger_draws),
            u8::from(self.write_flow),
            self.favourites.iter().map(Favourite::key).collect::<Vec<_>>().join(";"),
            self.dash,
            self.instrument,
            self.instrument_opacity,
            self.instrument_scales.iter().map(|s| format!("{s:.3}")).collect::<Vec<_>>().join(","),
            u8::from(self.fill_hatch),
            self.barrel,
        );
        let text = format!("{text}barrel2={}\neraser_end={}\ninstrument_hints={}\n", self.barrel2, self.eraser_end, self.instrument_hints);
        let text = format!(
            "{text}colors={}\nmarker_palette={}\nmarker_color={}\nmarker_width={}\nmarker_widths={}\nmarker_colors={}\nmarker_last={}\nrecent={}\n",
            pen.colors_text(),
            marker.palette,
            marker.color,
            marker.width,
            widths(marker),
            marker.colors_text(),
            u8::from(self.marker_last),
            self.recent.iter().map(|c| format!("{:06X}", c & 0x00FF_FFFF)).collect::<Vec<_>>().join(",")
        );
        let path = Self::conf_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = n0te_core::store::write_atomic(&path, text.as_bytes());
    }

    /// Whether the bar shows the marker's inks: while it is the tool, or (another tool) when it
    /// was the last of pen and marker.
    pub fn marker_shown(&self) -> bool {
        match self.tool {
            Tool::Marker => true,
            Tool::Pen => false,
            _ => self.marker_last,
        }
    }

    /// The inks the bar shows (the pen's or the marker's).
    pub fn set(&self) -> &pens::InkSet {
        &self.inks[usize::from(self.marker_shown())]
    }

    pub fn set_mut(&mut self) -> &mut pens::InkSet {
        let k = usize::from(self.marker_shown());
        &mut self.inks[k]
    }

    /// The colour in use (0xAARRGGBB).
    pub fn ink(&self) -> u32 {
        self.set().ink()
    }

    /// Colour slot `i` of the palette shown (0xAARRGGBB).
    pub fn slot_ink(&self, i: usize) -> u32 {
        self.set().slot(i)
    }

    /// The brush the pen writes with now.
    pub fn brush(&self) -> Brush {
        self.brush_for(self.tool)
    }

    /// The brush of `tool` (the barrel button lends the marker for a stroke): the marker with
    /// its own colour and width, everything else as the pen.
    pub fn brush_for(&self, tool: Tool) -> Brush {
        let [pen, marker] = &self.inks;
        match tool {
            Tool::Marker => pens::marker_brush(marker.ink(), marker.width_now()),
            _ => pens::pen_brush(self.pen, pen.ink(), pen.width_now(), &self.fountain, self.pencil_opacity).with_dash(self.dash),
        }
    }

    /// The tool for a colour or a width picked while another tool is in use: the marker when
    /// its inks show, else the pen.
    fn inking(&self) -> Tool {
        if self.marker_shown() { Tool::Marker } else { Tool::Pen }
    }

    /// Whether something was copied (Einfügen shows).
    pub fn clip_is_empty(&self) -> bool {
        self.clip.is_empty() && self.clip_image.is_none()
    }

    /// 1.0 (pkg M): what was copied is a picture (a cut-out), not strokes.
    pub fn clip_has_picture(&self) -> bool {
        self.clip_image.is_some()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// Whether the pen is doing something right now (drawing, erasing, lasso).
    pub fn busy(&self) -> bool {
        self.drawing.is_some() || self.erasing.is_some() || self.lassoing.is_some() || self.moving.is_some() || self.space.is_some() || self.handle.is_some()
    }
}

/// Where a window point lands: the pane, its camera's screen rectangle, the page point.
/// 1.0 (pkg M): the strokes copied, small (each stroke's points and its ink), for the hold
/// menu's "Einfügen"; None when nothing (or a picture) is copied.
pub fn clip_picture(t: &Tablet) -> Option<Vec<(Vec<(f32, f32)>, u32)>> {
    (!t.clip.is_empty()).then(|| t.clip.iter().map(|(b, pts)| (pts.iter().map(|p| (p.x, p.y)).collect(), b.color)).collect())
}

pub(super) fn locate(app: &App, x: f32, y: f32) -> Option<(PaneKey, Camera, Point)> {
    let Screen::Notebook(s) = &app.screen else { return None };
    let p = Point::new(x, y);
    s.panes.iter().find_map(|o| {
        let r = Rectangle::new(o.camera.origin, o.camera.viewport);
        r.contains(p).then(|| (o.key, o.camera, o.camera.to_page(r, p)))
    })
}

impl App {
    /// The canvas areas of the panes (window coordinates), where the pen writes instead of
    /// tapping; none while a panel or dialog covers the pages.
    pub fn ink_areas(&self) -> Vec<Rectangle> {
        // The settings' pen test: its pad.
        if self.show_settings {
            return self.tablet.pen_test.as_ref().and_then(|t| t.area()).into_iter().collect();
        }
        // The sheet to write a message on by hand (friends/chat.rs), over no page.
        let letter = crate::friends::chat::ink_area(self);
        let Screen::Notebook(s) = &self.screen else { return letter.into_iter().collect() };
        if crate::friends::covers_page(self) {
            return Vec::new();
        }
        if self.palette.is_some() || self.show_settings || self.show_help || self.history.is_some() || self.share.is_some() || self.page_panel || self.show_pdf_import || self.picture.open || self.plot_edit.is_some() || self.chrome.menu.is_some() || self.export.is_some() || self.share_map.is_some() || s.menu.is_some() || self.bar_edit.open || crate::webpages::asking(self) {
            return Vec::new();
        }
        let areas = s.panes.iter().filter(|o| o.text_page.as_ref().is_none_or(|t| t.docked) && !crate::slides::menu_open(o)).map(crate::slides::screen_rect).collect();
        // The outline and the chips float over the pages: the pen taps them like a finger.
        let mut areas = self.without_loupe_controls(areas);
        let toast = crate::library::toast_rect(self, self.window);
        // (Presenting: no outline, no chips; its controls where they float over the slide.)
        let shown = s.panes.iter().filter(|o| !crate::slides::presents(o)).flat_map(|o| crate::editor::floating(self, s, o).into_iter().chain(crate::webpages::bar_rects(o)));
        // pkg2 V: the video player, its panel, chips and the videos' buttons.
        let shown = shown.chain(crate::video::holes(self));
        // pkg F2: friends' notes on the pages: a tap opens them.
        let shown = shown.chain(crate::friends::notes::holes(self)).chain(crate::friends::quick::hole(self));
        // The text box being typed into, with its grips to move it and to set its width: the pen
        // taps and drags there like a finger instead of writing over it (pkg S, item 26).
        let typing = self.editing.as_ref().and_then(|e| {
            let o = s.pane(e.pane)?;
            let page = o.pages.pages.iter().find(|p| p.placed.sheet_id == e.sheet_id)?.placed.rect;
            let c = o.camera;
            let at = c.to_screen(Rectangle::new(c.origin, c.viewport), page.x0 + e.x, page.y0 + e.y);
            let w = (e.w * c.zoom).max(150.0);
            // Its lines as they wrap (about half a letter size per character), at least one.
            let per_line = (e.w / (e.size * 0.5).max(1.0)).max(1.0);
            let lines: f32 = e.content.text().lines().map(|l| (l.chars().count() as f32 / per_line).ceil().max(1.0)).sum::<f32>().max(1.0);
            Some(Rectangle::new(Point::new(at.x - 8.0, at.y - 36.0), Size::new(w + 16.0, 36.0 + lines * e.size * c.zoom * 1.4 + 24.0)))
        });
        // Marking the web page beside: the pen marks its card.
        areas.extend(s.web.as_ref().and_then(|w| w.ink_area()));
        let strip = s.web.as_ref().and_then(|w| w.strip_area());
        // pkg G: Weitermachen's and the pair's chips.
        let chips = crate::together::rects(self, self.window);
        for hole in shown.chain(toast).chain(chips).chain(crate::bar::hole(self)).chain(s.panes.iter().filter_map(crate::slides::floating)).chain(typing).chain(strip) {
            areas = areas.into_iter().flat_map(|a| extras::subtract(a, hole)).collect();
        }
        // (Beside the pages, nothing floats over it.)
        areas.extend(letter);
        areas
    }

    /// The Apple Pencil was double-tapped or squeezed (iPad): to the eraser and back, or back
    /// to the tool before, as the system's Apple Pencil setting says ("show palette" switches
    /// back too: the palette is one tap away in the bar).
    pub(crate) fn pencil_tap(&mut self, action: crate::ios::PencilAction) -> Task<Message> {
        use crate::ios::PencilAction;
        // "Mit dem Stift doppelt tippen" set to something of its own (else the system's setting).
        if self.settings.gesture_pen != "last" {
            let what = self.settings.gesture_pen.clone();
            return self.gesture_action(&what);
        }
        let t = &self.tablet;
        let to = match action {
            PencilAction::Eraser if t.tool != Tool::Eraser => Tool::Eraser,
            PencilAction::Eraser | PencilAction::Previous | PencilAction::Palette => t.last_tool,
        };
        if to == t.tool {
            return Task::none();
        }
        self.on_tablet(Msg::Tool(to))
    }

    /// Toolbar actions.
    pub(crate) fn on_tablet(&mut self, m: Msg) -> Task<Message> {
        let remember = matches!(
            m,
            Msg::Tool(_) | Msg::Pen(_) | Msg::Color(_) | Msg::Width(_) | Msg::Palette(_) | Msg::SetColor(..) | Msg::ResetPalette | Msg::EditSlot(_) | Msg::ColorDone(_) | Msg::ColorBack(_) | Msg::FavouriteInk(_) | Msg::EraserMode(_) | Msg::FingerDraws(_) | Msg::WriteFlow(_) | Msg::Favourite(_) | Msg::AddFavourite | Msg::AddFillFavourite | Msg::RemoveFavourite(_) | Msg::Dash(_) | Msg::Instrument(_) | Msg::InstrumentOpacity(_) | Msg::SetWidth(..) | Msg::EraserSize(_) | Msg::FillHatch(_) | Msg::Barrel(_) | Msg::Fountain(_)
        );
        // A choice in a menu closes it (sliders and switches keep it open).
        // Not a palette: its menu pages through them (arrows, names, swipes) and stays open.
        if matches!(m, Msg::Pen(_) | Msg::EraserMode(_) | Msg::Tool(_) | Msg::Instrument(_) | Msg::SetColor(..) | Msg::Pipette(_)) && !matches!(m, Msg::Pen(PenType::Fountain)) {
            self.chrome.menu = None;
        }
        if let Msg::Tool(t @ (Tool::Space | Tool::Lasso | Tool::Rect | Tool::Snip)) = m {
            self.chrome.select_last = Some(t);
        }
        if let Msg::Favourite(i) = m
            && let Some(Favourite::Select(t)) = self.tablet.favourites.get(i)
        {
            self.chrome.select_last = Some(*t);
        }
        if let Msg::Tool(t) = m
            && t != Tool::Space
            && let Some(sp) = self.tablet.space.take()
        {
            self.end_space(sp, false);
        }
        let before = self.tablet.tool;
        let task = self.tablet_action(m);
        if self.tablet.tool != before {
            self.tablet.last_tool = before;
            // Away from the laser: what it kept fades.
            if before == Tool::Laser {
                self.release_laser();
            }
        }
        // The last of pen and marker: its inks show while another tool is in use.
        match self.tablet.tool {
            Tool::Pen => self.tablet.marker_last = false,
            Tool::Marker => self.tablet.marker_last = true,
            _ => {}
        }
        if remember && self.persist_settings {
            self.tablet.save();
        }
        task
    }

    fn tablet_action(&mut self, m: Msg) -> Task<Message> {
        let t = &mut self.tablet;
        match m {
            Msg::Tool(tool) => {
                self.friends.cutting = None;
                t.tool = tool;
                if !matches!(tool, Tool::Lasso | Tool::Rect) {
                    t.selection = None;
                }
            }
            Msg::Pen(p) => {
                t.pen = p;
                t.tool = Tool::Pen;
            }
            Msg::Color(i) => {
                // Something selected: the colour goes to it; the pen keeps its own (and the tool
                // stays), so recolouring never changes what the bar has picked.
                if let Some(sel) = t.selection.clone() {
                    let color = t.slot_ink(i);
                    self.edit_tracked(&sel.notebook, &sel.sheet, |s| s.recolor(&sel.ids, color));
                } else {
                    t.set_mut().pick(i);
                    if !matches!(t.tool, Tool::Pen | Tool::Marker) {
                        t.tool = t.inking();
                    }
                }
            }
            Msg::Recolor(color) => {
                if let Some(sel) = t.selection.clone() {
                    self.edit_tracked(&sel.notebook, &sel.sheet, |s| s.recolor(&sel.ids, color | 0xFF00_0000));
                }
            }
            Msg::Favourite(i) => {
                match t.favourites.get(i).copied() {
                    Some(Favourite::Pen { marker, pen, color, width, dash }) => {
                        t.tool = if marker { Tool::Marker } else { Tool::Pen };
                        t.pen = pen;
                        let set = &mut t.inks[usize::from(marker)];
                        set.use_ink(color);
                        set.use_width(width);
                        if !marker {
                            t.dash = dash;
                        }
                    }
                    Some(Favourite::Eraser { area, size }) => {
                        t.tool = Tool::Eraser;
                        t.eraser_mode = if area { EraserMode::Area } else { EraserMode::Stroke };
                        t.eraser_size = size as f32;
                    }
                    Some(Favourite::Select(tool)) => t.tool = tool,
                    Some(Favourite::Laser) => t.tool = Tool::Laser,
                    Some(Favourite::Fill { color, hatch }) => {
                        t.tool = Tool::Fill;
                        t.set_mut().use_ink(color);
                        t.fill_hatch = hatch;
                    }
                    None => return Task::none(),
                }
                t.selection = None;
            }
            Msg::FavouritePage(d) => {
                let (at, pages) = t.favourite_pages();
                t.fav_page = (at as i32 + d).rem_euclid(pages as i32) as usize;
            }
            Msg::AddFillFavourite => {
                let f = Favourite::Fill { color: t.ink(), hatch: t.fill_hatch };
                if !t.favourites.contains(&f) && t.favourites.len() < MAX_FAVOURITES {
                    t.favourites.push(f);
                    t.fav_page = (t.favourites.len() - 1) / FAVOURITES_PAGE;
                    self.chrome.menu = None;
                    self.say(crate::i18n::tr("Als Favorit gemerkt · Rechtsklick entfernt").to_string());
                }
            }
            Msg::Dash(d) => {
                t.dash = d.min(3);
                t.tool = Tool::Pen;
            }
            Msg::AddFavourite => {
                if let Some(f) = t.current_favourite()
                    && !t.favourites.contains(&f)
                    && t.favourites.len() < MAX_FAVOURITES
                {
                    t.favourites.push(f);
                    t.fav_page = (t.favourites.len() - 1) / FAVOURITES_PAGE;
                    self.say(crate::i18n::tr("Als Favorit gemerkt · Rechtsklick entfernt").to_string());
                }
            }
            Msg::RemoveFavourite(i) => {
                if i < t.favourites.len() {
                    t.favourites.remove(i);
                    t.fav_page = t.favourite_pages().0;
                }
            }
            Msg::Width(i) => {
                t.set_mut().pick_width(i);
                if !matches!(t.tool, Tool::Pen | Tool::Marker) {
                    t.tool = t.inking();
                }
            }
            Msg::Palette(i) => t.set_mut().show(i),
            Msg::SetColor(i, argb) => {
                let c = argb | 0xFF00_0000;
                t.set_mut().set_slot(i, c);
                t.color_edit = None;
                t.recent.retain(|x| *x != c);
                t.recent.insert(0, c);
                t.recent.truncate(10);
                if !matches!(t.tool, Tool::Pen | Tool::Marker) {
                    t.tool = t.inking();
                }
            }
            Msg::ColorHsv(slot, h, sv, v) => {
                // 1.0: it applies at once (the bar, the pen); the colour before stays for "Zurück".
                let set = t.set();
                let (palette, marker) = (set.palette, t.marker_shown());
                let from = t.color_edit.filter(|e| e.slot == slot && e.palette == palette && e.marker == marker).map_or(set.slot(slot), |e| e.from);
                let (h, sv, v) = (h.clamp(0.0, 360.0), sv.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                t.color_edit = Some(ColorEdit { slot, palette, marker, from, h, s: sv, v });
                t.set_mut().set_slot(slot, pens::from_hsv(h, sv, v) | 0xFF00_0000);
                t.set_mut().pick(slot);
            }
            Msg::ColorDone(slot) => {
                let c = t.set().slot(slot) | 0xFF00_0000;
                t.recent.retain(|x| *x != c);
                t.recent.insert(0, c);
                t.recent.truncate(10);
                if !matches!(t.tool, Tool::Pen | Tool::Marker) {
                    t.tool = t.inking();
                }
            }
            Msg::ColorBack(slot) => {
                if let Some(e) = t.color_edit.take().filter(|e| e.slot == slot) {
                    t.set_mut().set_slot(slot, e.from);
                }
                self.chrome.sub = None;
            }
            Msg::FavouriteInk(i) => {
                let marker = t.marker_shown();
                let f = Favourite::Pen { marker, pen: t.pen, color: t.slot_ink(i) | 0xFF00_0000, width: t.set().width_now(), dash: if marker { 0 } else { t.dash } };
                if !t.favourites.contains(&f) && t.favourites.len() < MAX_FAVOURITES {
                    t.favourites.push(f);
                    t.fav_page = (t.favourites.len() - 1) / FAVOURITES_PAGE;
                    self.chrome.menu = None;
                    self.say(crate::i18n::tr("Als Favorit gemerkt · Rechtsklick entfernt").to_string());
                } else {
                    self.say(crate::i18n::tr("Schon gemerkt oder kein Platz mehr").to_string());
                }
            }
            Msg::LaserClear => {
                self.release_laser();
            }
            Msg::Pipette(i) => {
                self.tablet.pipette = Some(i);
                self.say(crate::i18n::tr("Tippe auf die Farbe, die du aufnehmen willst").to_string());
            }
            Msg::EditSlot(j) => {
                t.set_mut().pick(j);
                t.color_edit = None;
                if !matches!(t.tool, Tool::Pen | Tool::Marker) {
                    t.tool = t.inking();
                }
                // The menu stays where it is and edits that slot now.
                if let Some((crate::editor::Menu::Color(_), at)) = self.chrome.menu {
                    self.chrome.menu = Some((crate::editor::Menu::Color(j), at));
                }
            }
            Msg::ResetPalette => t.set_mut().reset_palette(),
            Msg::EraserMode(mode) => {
                t.eraser_mode = mode;
                t.tool = Tool::Eraser;
            }
            Msg::FingerDraws(on) => t.finger_draws = on,
            Msg::WriteFlow(on) => {
                t.write_flow = on;
                t.flow = None;
            }
            Msg::Undo => self.tablet_undo(true),
            Msg::Redo => self.tablet_undo(false),
            Msg::DeleteSelection => {
                if let Some(sel) = self.tablet.selection.take() {
                    self.edit_tracked(&sel.notebook, &sel.sheet, |s| s.remove(&sel.ids));
                }
            }
            Msg::ClearSelection => self.tablet.selection = None,
            Msg::Copy | Msg::Cut => {
                let Some(sel) = self.tablet.selection.clone() else { return Task::none() };
                let Some(sheet) = self.tablet_sheet(&sel.notebook, &sel.sheet) else { return Task::none() };
                let (x0, y0) = (sel.bounds.x0, sel.bounds.y0);
                let clip: Vec<(Brush, Vec<InkPoint>)> = sel
                    .ids
                    .iter()
                    .filter_map(|id| sheet.stroke(id).ok().flatten())
                    .map(|st| (st.brush, st.points.iter().map(|p| InkPoint { x: p.x - x0, y: p.y - y0, ..*p }).collect()))
                    .collect();
                // Only strokes are copied: only they are cut (pictures and text stay).
                let copied: Vec<String> = sel.ids.iter().filter(|id| sheet.stroke(id).ok().flatten().is_some()).cloned().collect();
                // pkg G: its words, where the tablet read them.
                let words = n0te_core::together::copied_text(&sheet.search_texts(0.0), &copied.iter().cloned().collect(), None);
                self.tablet.clip = clip;
                self.tablet.clip_image = None;
                if matches!(m, Msg::Cut) {
                    self.tablet.selection = None;
                    self.edit_tracked(&sel.notebook, &sel.sheet, |s| s.remove(&copied));
                }
                self.say(crate::i18n::trf("{} Striche kopiert", &[&self.tablet.clip.len()]));
                // pkg G: on the other devices too (n0te's paste there, any program's).
                let clip = self.tablet.clip.clone();
                return crate::together::copied_ink(self, &clip, words);
            }
            Msg::Paste => self.paste_strokes(),
            Msg::SelectionPicture => {
                let Some(sel) = self.tablet.selection.clone() else { return Task::none() };
                return self.start_snip(&sel.notebook, &sel.sheet, sel.bounds.inflate(6.0), true);
            }
            Msg::Snipped(r, to_file) => return self.snipped(&r, to_file),
            Msg::SavePicture => {
                if let Some(png) = self.tablet.snipped.take() {
                    self.save_picture(&png);
                }
            }
            Msg::SendPicture(device) => {
                let Some(png) = self.tablet.snipped.clone() else { return Task::none() };
                let name = self.devices.iter().find(|d| d.id == device).map(|d| d.name.clone()).unwrap_or_default();
                // n0te-sync reads it from a file only this user can open (the runtime folder).
                let path = n0te_platform::paths::runtime_dir().join("n0te-senden.png");
                let sent = std::fs::write(&path, &png).map_err(|e| e.to_string()).and_then(|_| crate::live::request(&["clip", &device, &path.to_string_lossy()]));
                self.say(match sent {
                    Ok(_) => crate::i18n::trf("An {} gesendet · dort in der Zwischenablage", &[&name]),
                    Err(e) => crate::i18n::trf("Senden ging nicht: {}", &[&e]),
                });
            }
            Msg::Frame => self.tablet_frame(),
            Msg::Ruler(on) => {
                self.set_ruler(on);
                self.instrument_hint();
            }
            Msg::InstrumentOpacity(o) => self.tablet.instrument_opacity = o.clamp(n0te_core::instruments::OPACITY_MIN, n0te_core::instruments::OPACITY_MAX),
            Msg::InstrumentFit => self.fit_instrument(),
            Msg::Angle(deg) => {
                if let Some((k, r)) = self.tablet.ruler {
                    let r = r.at_degrees(deg);
                    self.tablet.ruler = Some((k, r));
                    self.tablet.angle_text = r.shown_degrees().to_string();
                }
            }
            Msg::AngleText(s) => {
                let s: String = s.chars().take(7).collect();
                if let (Some(deg), Some((k, r))) = (n0te_core::instruments::parse_degrees(&s), self.tablet.ruler) {
                    self.tablet.ruler = Some((k, r.at_degrees(deg)));
                }
                self.tablet.angle_text = s;
            }
            Msg::Instrument(k) => {
                // The one on the page picked again: laid anew in the middle of the view (it stayed
                // where it was, also out of sight).
                let again = self.tablet.instrument == k.min(3) && (self.tablet.ruler.is_some() || self.tablet.compass.is_some());
                self.tablet.instrument = k.min(3);
                if again {
                    self.tablet.ruler = None;
                }
                // The compass draws with the pen or the marker.
                if k == 3 && !matches!(self.tablet.tool, Tool::Pen | Tool::Marker) {
                    self.tablet.tool = Tool::Pen;
                }
                self.set_ruler(true);
                self.instrument_hint();
            }
            Msg::SetWidth(i, w) => {
                if i < 4 {
                    let set = self.tablet.set_mut();
                    set.widths[i] = w.clamp(pens::MIN_WIDTH, pens::MAX_WIDTH);
                    set.pick_width(i);
                }
            }
            Msg::EraserSize(r) => self.tablet.eraser_size = r.clamp(3.0, 60.0),
            // How a colour dragged into an area fills it (the pen stays the pen).
            Msg::FillHatch(on) => self.tablet.fill_hatch = on,
            Msg::Barrel(b) => self.tablet.barrel = BARREL.iter().find(|(k, _)| *k == b).map_or("erase", |(k, _)| k),
            Msg::Barrel2(b) => {
                self.tablet.barrel2 = BARREL.iter().find(|(k, _)| *k == b).map_or("erase", |(k, _)| k);
                if self.persist_settings {
                    self.tablet.save();
                }
            }
            Msg::EraserEnd(b) => {
                self.tablet.eraser_end = BARREL.iter().find(|(k, _)| *k == b).map_or("erase", |(k, _)| k);
                if self.persist_settings {
                    self.tablet.save();
                }
            }
            Msg::PenTest(on) => self.tablet.pen_test = on.then(pentest::PenTest::default),
            Msg::PenTestAt(r) => {
                if let Some(t) = &mut self.tablet.pen_test {
                    t.bounds = Some(r);
                }
            }
            Msg::PenTestScroll(y, view) => {
                if let Some(t) = &mut self.tablet.pen_test {
                    t.scroll = y;
                    t.view = Some(view);
                }
            }
            Msg::PenTestClear => {
                if let Some(t) = &mut self.tablet.pen_test {
                    t.clear();
                }
            }
            Msg::Fountain(f) => {
                let o = &mut self.tablet.fountain;
                match f {
                    FountainSet::Sensitivity(v) => o.sensitivity = v.clamp(0.0, 1.0),
                    FountainSet::Speed(v) => o.speed = v.clamp(0.0, 1.0),
                    FountainSet::Nib(n) => o.nib = n,
                    FountainSet::Taper(on) => o.taper = on,
                }
            }
            Msg::Straighten => {
                let Some(sel) = self.tablet.selection.clone() else { return Task::none() };
                let Some(s) = self.tablet_sheet(&sel.notebook, &sel.sheet) else { return Task::none() };
                let picked: Vec<n0te_core::sheet::Stroke> = sel.ids.iter().filter_map(|id| s.stroke(id).ok().flatten()).filter(|st| st.brush.base_kind() != n0te_core::ink::KIND_MARKER).collect();
                let boxes: Vec<n0te_core::inklines::Box> = picked
                    .iter()
                    .map(|st| {
                        let b = n0te_core::ink::bounds(&st.points, &st.brush);
                        n0te_core::inklines::Box::new(st.id.clone(), b.x0, b.y0, b.x1, b.y1)
                    })
                    .collect();
                // Each line about its middle, by how far it slopes (a little or too much: as is).
                let mut turns: Vec<(Vec<String>, f32, f32, f32)> = Vec::new();
                for line in n0te_core::inklines::group(&boxes) {
                    let strokes: Vec<&[n0te_core::ink::InkPoint]> = line.iter().filter_map(|b| picked.iter().find(|st| st.id == b.id)).map(|st| st.points.as_slice()).collect();
                    let Some(a) = n0te_core::inklines::slope(&strokes) else { continue };
                    if !(0.6f32.to_radians()..=30f32.to_radians()).contains(&a.abs()) {
                        continue;
                    }
                    let (x0, y0, x1, y1) = line.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |(a, b, c, d), q| (a.min(q.x0), b.min(q.y0), c.max(q.x1), d.max(q.y1)));
                    turns.push((line.iter().map(|b| b.id.clone()).collect(), (x0 + x1) / 2.0, (y0 + y1) / 2.0, a));
                }
                let n = turns.len();
                if n == 0 {
                    self.say(crate::i18n::tr("Schon gerade"));
                    return Task::none();
                }
                self.edit_tracked(&sel.notebook, &sel.sheet, |s| {
                    for (ids, ax, ay, a) in &turns {
                        s.spin(ids, *ax, *ay, a.cos(), -a.sin())?;
                    }
                    Ok(())
                });
                self.tablet.selection = None;
                let (tr, trf) = (crate::i18n::tr, crate::i18n::trf);
                self.say(if n == 1 { tr("1 Zeile gerade gerückt").to_string() } else { trf("{} Zeilen gerade gerückt", &[&n]) });
            }
            Msg::SetSelectionArrows(mode) => {
                self.chrome.menu = None;
                let Some(sel) = self.tablet.selection.clone() else { return Task::none() };
                let Some(s) = self.tablet_sheet(&sel.notebook, &sel.sheet) else { return Task::none() };
                let picked: Vec<n0te_core::sheet::Stroke> = sel.ids.iter().filter_map(|id| s.stroke(id).ok().flatten()).collect();
                // Lines: long enough, their ends known; short strokes touching their ends are heads.
                let all_ends: Vec<Option<n0te_core::arrows::Ends>> = picked.iter().map(|st| n0te_core::arrows::ends(&st.points)).collect();
                let own = |i: usize| all_ends[i].map_or(0.0, |e| e.len);
                // A head: short, touching an end of a clearly longer stroke among them.
                let is_head = |i: usize| {
                    let b = n0te_core::ink::bounds(&picked[i].points, &picked[i].brush);
                    let diag = (b.x1 - b.x0).hypot(b.y1 - b.y0);
                    let near = |x: f32, y: f32| x >= b.x0 - 4.0 && x <= b.x1 + 4.0 && y >= b.y0 - 4.0 && y <= b.y1 + 4.0;
                    all_ends.iter().enumerate().any(|(j, e)| {
                        e.is_some_and(|e| j != i && e.len >= 30.0 && e.len > own(i) * 1.5 && diag <= (e.len * 0.35).max(40.0) && (near(e.start.x, e.start.y) || near(e.end.x, e.end.y)))
                    })
                };
                let head_idx: Vec<usize> = (0..picked.len()).filter(|&i| is_head(i)).collect();
                let shafts: Vec<(usize, n0te_core::arrows::Ends)> = all_ends.iter().enumerate().filter_map(|(i, e)| e.filter(|e| e.len >= 30.0 && !head_idx.contains(&i)).map(|e| (i, e))).collect();
                if shafts.is_empty() {
                    self.say(crate::i18n::tr("Keine Linie ausgewählt"));
                    return Task::none();
                }
                let heads: Vec<String> = head_idx.iter().map(|&i| picked[i].id.clone()).collect();
                let mut items: Vec<(n0te_core::ink::Brush, Vec<n0te_core::ink::InkPoint>)> = Vec::new();
                for (i, e) in &shafts {
                    let line = &picked[*i];
                    // Solid, in the line's colour and width.
                    let brush = line.brush.with_dash(0);
                    let len = n0te_core::arrows::v_head_len(e.len, brush.width);
                    // Out of the line at each end (`ends` gives the way into the stroke at both).
                    if mode == 1 || mode == 3 {
                        items.push((brush, n0te_core::arrows::v_head(e.end.x, e.end.y, -e.end.dx, -e.end.dy, len)));
                    }
                    if mode == 2 || mode == 3 {
                        items.push((brush, n0te_core::arrows::v_head(e.start.x, e.start.y, -e.start.dx, -e.start.dy, len)));
                    }
                }
                let n = shafts.len();
                self.edit_tracked(&sel.notebook, &sel.sheet, |s| {
                    if !heads.is_empty() {
                        s.remove(&heads)?;
                    }
                    if !items.is_empty() {
                        s.add_strokes(&items)?;
                    }
                    Ok(())
                });
                self.tablet.selection = None;
                let (tr, trf) = (crate::i18n::tr, crate::i18n::trf);
                self.say(if mode == 0 { tr("Pfeilspitzen entfernt").to_string() } else if n == 1 { tr("1 Pfeil").to_string() } else { trf("{} Pfeile", &[&n]) });
            }
            Msg::SetSelectionDash(d) => {
                // The menu stays open: its tick moves to the line picked at once (closed, the
                // pick only showed when it was opened again).
                let Some(sel) = self.tablet.selection.clone() else { return Task::none() };
                let d = d.min(3);
                let (mut ids, mut others) = (Vec::new(), 0);
                if let Some(s) = self.tablet_sheet(&sel.notebook, &sel.sheet) {
                    for id in &sel.ids {
                        match s.stroke(id).ok().flatten() {
                            Some(st) if st.brush.dashable() => {
                                if st.brush.dash() != d {
                                    ids.push(id.clone());
                                }
                            }
                            Some(_) => others += 1,
                            None => {}
                        }
                    }
                }
                // Says what happened: nothing (no undo step), or how many, and what stays solid.
                let done = crate::tablet::toolbar::LINE_DONE[d as usize];
                let (tr, trf) = (crate::i18n::tr, crate::i18n::trf);
                let mut said = if ids.is_empty() { trf("Schon {}", &[&tr(done)]) } else if ids.len() == 1 { trf("1 Strich {}", &[&tr(done)]) } else { trf("{} Striche {}", &[&ids.len(), &tr(done)]) };
                if !ids.is_empty() {
                    self.edit_tracked(&sel.notebook, &sel.sheet, |s| s.set_dash(&ids, d));
                }
                if others > 0 && !ids.is_empty() {
                    said = format!("{said} · {}", tr("Bleistift und Marker bleiben durchgezogen"));
                }
                self.say(said);
            }
            Msg::RulerMoved(key, r) => {
                if self.tablet.ruler.is_some_and(|(k, _)| k == key) {
                    self.tablet.ruler = Some((key, r));
                    self.tablet.keep_scale(&r);
                }
            }
            Msg::Loupe(on) => self.set_loupe(on),
            Msg::LoupeStep(forward) => self.loupe_step(forward),
            Msg::LoupeNewLine => self.loupe_new_line(),
            Msg::LoupeCamera(c) => self.loupe_camera(c),
            Msg::Board(on) => self.set_board(on),
            Msg::Indexed(nb, sheet, put, drop) => {
                self.tablet.indexing = false;
                if (!put.is_empty() || !drop.is_empty())
                    && let Some(s) = self.tablet_sheet(&nb, &sheet)
                    && s.set_index(&put, &drop).is_ok()
                {
                    self.store_kept(&nb, &sheet);
                }
                // Read for a notebook that left the screen meanwhile: let go of its page.
                if !matches!(&self.screen, Screen::Notebook(s) if s.shows(&nb)) && !self.tablet.index_due.contains_key(&(nb.clone(), sheet.clone())) {
                    self.tablet.sheets.remove(&(nb, sheet));
                }
            }
        }
        Task::none()
    }

    /// A pen event (window coordinates).
    pub(crate) fn on_pen(&mut self, e: PenEvent) -> Task<Message> {
        // The settings' pen test shows: the pen writes on its pad only.
        if self.show_settings {
            let mut test = self.tablet.pen_test.take();
            if let Some(t) = &mut test {
                t.record(&e, &self.tablet);
            }
            self.tablet.pen_test = test;
            return Task::none();
        }
        // Marking the web page beside (web/pane.rs): its strokes are the page's.
        if let Some(t) = self.web_pen(&e) {
            return t;
        }
        // A message by hand (friends/chat.rs).
        if let Some(t) = crate::friends::chat::pen(self, &e) {
            return t;
        }
        // Presenting stretched: into the pane's own coordinates (slides.rs).
        let mut e = e;
        self.unstretch_pen(&mut e);
        match e.phase {
            Phase::Down => {
                let Some(s) = e.last() else { return Task::none() };
                self.bar_pen(true, Point::new(s.x, s.y));
                self.pen_tapped_twice(true, u64::from(s.t_ms), Point::new(s.x, s.y));
                self.note_first_tap(self.tablet.undo.len(), u64::from(s.t_ms));
                self.tablet.down = Some((Point::new(s.x, s.y), s.t_ms, s.t_ms));
                // pkg2 V: the stroke remembers the video's time; the video may pause.
                let video = crate::video::pen_down(self, Point::new(s.x, s.y));
                return Task::batch([video, self.pen_down(&e, s)]);
            }
            Phase::Move => {
                for s in &e.samples {
                    self.pen_move(*s);
                }
                if let Some(s) = e.last() {
                    self.bar_pen(true, Point::new(s.x, s.y));
                }
                self.send_live(false);
            }
            Phase::Up => {
                if let Some(s) = e.last() {
                    self.pen_move(s);
                }
                let tap = self.tablet.down.take().is_some_and(|(_, t0, far)| far == t0 && e.last().is_none_or(|s| s.t_ms.wrapping_sub(t0) < 400));
                let pointing = self.tablet.laser.is_some();
                let task = self.pen_up(tap);
                if let Some(s) = e.last() {
                    self.bar_pen(false, Point::new(s.x, s.y));
                    // Tapped twice on one spot: its two dots go, the gesture runs.
                    if self.pen_tapped_twice(false, u64::from(s.t_ms), Point::new(s.x, s.y)) {
                        while self.tablet.undo.len() > self.undo_before_taps() {
                            self.tablet_undo(true);
                        }
                        self.tablet.selection = None;
                        let what = self.settings.gesture_pen.clone();
                        return Task::batch([task, self.gesture_action(&what)]);
                    }
                }
                crate::video::pen_up(self);
                // "Solange der Stift da ist" with a mouse or a finger (nothing hovers): a lift lets go.
                if pointing && !e.real && self.settings.laser.trail == n0te_core::laser::Trail::Hover {
                    self.release_laser();
                }
                return task;
            }
            Phase::Cancel => self.pen_cancel(),
            Phase::Hover => self.tablet.hover = e.last().and_then(|s| locate(self, s.x, s.y)).map(|(k, _, at)| (k, at)),
            Phase::Leave => {
                self.tablet.hover = None;
                // The pen left the screen (out of reach: no sample; onto the bars it has one): what
                // it pointed (and kept while it was there) fades.
                if e.samples.is_empty() && self.settings.laser.trail == n0te_core::laser::Trail::Hover {
                    self.release_laser();
                }
            }
        }
        Task::none()
    }

    /// Lets go of this app's laser strokes that stay (trails "hover", "hold"), in every pane:
    /// they fade here and at the others. Whether there were any.
    pub(crate) fn release_laser(&mut self) -> bool {
        let Screen::Notebook(split) = &self.screen else { return false };
        let now = crate::pages::laser_now();
        let mut any = false;
        for o in &split.panes {
            any |= o.pages.own_laser.borrow_mut().release(now);
        }
        any
    }

    /// Whether this app's laser has strokes that stay (the laser button lets go of them).
    pub fn laser_held(&self) -> bool {
        matches!(&self.screen, Screen::Notebook(split) if split.panes.iter().any(|o| o.pages.own_laser.borrow().marks.held() > 0 || { let l = o.pages.own_laser.borrow(); l.look.trail.stays() && l.lifted.is_some() && !l.samples.is_empty() }))
    }

    fn pen_down(&mut self, e: &PenEvent, s: pen::Sample) -> Task<Message> {
        // The laser's strokes that stay: the pen's button lets go of them ("bis Taste").
        if self.tablet.tool == Tool::Laser && (e.barrel || e.button2) && self.release_laser() {
            return Task::none();
        }
        self.pen_cancel();
        let Some((key, cam, at)) = locate(self, s.x, s.y) else { return Task::none() };
        let p = Point::new(s.x, s.y);
        // The magnifier's strip: the pen writes into its frame; on the frame's corner it resizes it.
        if let Some((lcam, lat)) = self.loupe_map(key, p) {
            return self.pen_down_at(e, s, key, lcam, lat, Some(lcam));
        }
        if self.loupe_corner_down(key, p) {
            return Task::none();
        }
        // A "+" beside the current row: a page there (tap, or drag outwards).
        if self.handle_down(key, &cam, p) {
            return Task::none();
        }
        // The instrument's grip: dragging it makes the instrument larger or smaller.
        if self.grip_down(key, &cam, at) {
            return Task::none();
        }
        self.pen_down_at(e, s, key, cam, at, None)
    }

    /// The pen down at page point `at` of pane `key` (`map`: through the magnifier's camera).
    fn pen_down_at(&mut self, e: &PenEvent, s: pen::Sample, key: PaneKey, cam: Camera, at: Point, map: Option<Camera>) -> Task<Message> {
        let Screen::Notebook(split) = &mut self.screen else { return Task::none() };
        split.active = key;
        let Some(o) = split.pane(key) else { return Task::none() };
        let notebook = o.id.clone();
        // The eraser end and the buttons lend what they are set to for this stroke.
        let tool = match pentest::action(&self.tablet, pentest::input(e)) {
            "erase" => Tool::Eraser,
            "mark" => Tool::Marker,
            "select" => Tool::Lasso,
            "laser" => Tool::Laser,
            _ => self.tablet.tool,
        };
        // Through the magnifier only ink and the eraser, on its page.
        if map.is_some() && !matches!(tool, Tool::Pen | Tool::Marker | Tool::Eraser) {
            return Task::none();
        }
        // A tap on a group title folds or unfolds the group.
        if let Some(node) = o.pages.header_node_at(at, cam.zoom) {
            self.fold_group(key, node);
            return Task::none();
        }
        // The pen writes on the sheet it went down on (boards included).
        let Some(placed) = o.pages.sheet_at(at.x, at.y).cloned() else { return Task::none() };
        // The colour menu's pipette: the ink here goes into its slot.
        if let Some(slot) = self.tablet.pipette.take() {
            let (lx, ly) = (at.x - placed.rect.x0, at.y - placed.rect.y0);
            let reach = 6.0 / cam.zoom.max(0.05);
            let found = self.tablet_sheet(&notebook, &placed.sheet_id).and_then(|s| n0te_core::fill::color_at(&s.strokes_in(Some(n0te_core::ink::Rect::new(lx - 30.0, ly - 30.0, lx + 30.0, ly + 30.0))), lx, ly, reach));
            return match found {
                Some(c) => self.on_tablet(Msg::SetColor(slot, c)),
                None => {
                    self.say(crate::i18n::tr("Hier ist keine Farbe").to_string());
                    Task::none()
                }
            };
        }
        let text_hit = o.pages.text_at(at.x, at.y);
        if tool == Tool::Laser {
            self.tablet.laser = Some((key, at));
            o.pages.own_laser.borrow_mut().point(&placed.sheet_id, at.x - placed.rect.x0, at.y - placed.rect.y0, crate::pages::laser_now());
            return Task::none();
        }
        if self.read_only_nb(&notebook) {
            self.say(crate::i18n::tr("Nur lesen: ändern kann, wer dich eingeladen hat"));
            return Task::none();
        }
        if tool == Tool::Space {
            self.space_down(key, &placed, at);
            return Task::none();
        }
        if tool == Tool::Fill {
            self.fill_at(&notebook, &placed, at);
            return Task::none();
        }
        // The compass: the pen sets the needle and the radius, then draws round the needle.
        if matches!(tool, Tool::Pen | Tool::Marker) && map.is_none() && self.tablet.compass.as_ref().is_some_and(|c| c.key == key) {
            self.compass_down(key, &notebook, &placed, at, s.t_ms, cam.zoom);
            return Task::none();
        }
        let origin = (placed.rect.x0, placed.rect.y0);
        let mut local = (at.x - origin.0, at.y - origin.1);
        // On the selection: move it (from its bottom-right corner: scale it).
        if let Some(sel) = self.tablet.selection.clone()
            && sel.notebook == notebook
            && sel.sheet == placed.sheet_id
        {
            // The knob above the frame turns the selection (about its middle).
            let (cx, cy) = ((sel.bounds.x0 + sel.bounds.x1) / 2.0, (sel.bounds.y0 + sel.bounds.y1) / 2.0);
            if let Some(grip) = sel.hit(local, cam.zoom) {
                let (on_knob, corner) = (grip == Grip::Knob, grip == Grip::Corner);
                let Some(sheet) = self.tablet_sheet(&notebook, &placed.sheet_id) else { return Task::none() };
                let strokes = sel.ids.iter().filter_map(|id| sheet.stroke(id).ok().flatten()).map(|st| (st.id, st.brush, st.points)).collect();
                let boxes = selection_boxes(sheet, &sel.ids);
                let widen = if grip == Grip::Width { sheet.text_boxes().into_iter().find(|t| sel.ids.first() == Some(&t.id)).map(|t| (t.clone(), t.w)) } else { None };
                if let Screen::Notebook(split) = &mut self.screen
                    && let Some(o) = split.pane_mut(key)
                {
                    o.pages.live_erase(&placed.sheet_id, &sel.ids, &[]);
                }
                let turn = on_knob.then(|| ((local.1 - cy).atan2(local.0 - cx), 0.0));
                self.tablet.moving = Some(Moving { pane: key, sheet: placed.sheet_id.clone(), origin, start: local, scale_mode: corner, strokes, bounds: sel.bounds, dx: 0.0, dy: 0.0, scale: 1.0, turn, boxes, frame: sel.frame, widen });
                return Task::none();
            }
            self.tablet.selection = None;
        }
        if tool == Tool::Text {
            return match text_hit {
                Some((sheet, id)) => Task::done(Message::EditText(sheet, id)),
                None if !placed.is_board() => Task::done(Message::NewText(placed.sheet_id.clone(), local.0, local.1)),
                None => Task::none(),
            };
        }
        match tool {
            Tool::Pen | Tool::Marker => {
                let t = &mut self.tablet;
                t.selection = None;
                let brush = t.brush_for(tool);
                // At the ruler's edge: the stroke follows it.
                let edge = match t.ruler {
                    Some((k, r)) if k == key && map.is_none() => tools::edge_at(&r, at.x, at.y, tools::RULER_EDGE_PX / cam.zoom),
                    _ => 0,
                };
                if edge != 0
                    && let Some((_, r)) = t.ruler
                {
                    let (x, y) = tools::snap(&r, at.x, at.y, edge, brush.width);
                    local = (x - origin.0, y - origin.1);
                }
                let fountain = (tool == Tool::Pen && t.pen == PenType::Fountain).then(|| Fountain::new(t.fountain));
                t.next_live += 1;
                t.drawing = Some(Drawing {
                    pane: key,
                    notebook,
                    sheet: placed.sheet_id.clone(),
                    origin,
                    brush,
                    points: Vec::new(),
                    fountain,
                    t0: s.t_ms,
                    live_id: t.next_live,
                    sent: 0,
                    seq: 0,
                    rest: snap::Rest::new(local.0, local.1, 0),
                    held: None,
                    snapped: false,
                    clock: (0, std::time::Instant::now()),
                    lines: None,
                    replaces: Vec::new(),
                    map,
                    edge,
                });
                self.pen_move(s);
            }
            Tool::Eraser => {
                let radius = self.tablet.eraser_size / cam.zoom;
                let lent = pentest::input(e) != pentest::Input::Tip && pentest::action(&self.tablet, pentest::input(e)) == "erase";
                let mode = if lent { EraserMode::Stroke } else { self.tablet.eraser_mode };
                self.tablet.erasing = Some(Erasing { pane: key, notebook, sheet: placed.sheet_id.clone(), origin, mode, path: vec![(local.0, local.1, radius)], hit: Vec::new(), map });
                self.erase_step();
            }
            Tool::Lasso | Tool::Rect | Tool::Snip => {
                self.tablet.selection = None;
                let rect = matches!(tool, Tool::Rect | Tool::Snip).then_some(local);
                self.tablet.lassoing = Some(Lassoing { pane: key, notebook, sheet: placed.sheet_id.clone(), origin, polygon: vec![local.0, local.1], rect, snip: tool == Tool::Snip });
                self.tablet.lasso_outline = Some((key, vec![at]));
            }
            Tool::Text | Tool::Laser | Tool::Space | Tool::Fill => {}
        }
        Task::none()
    }

    fn pen_move(&mut self, s: pen::Sample) {
        if self.compass_move(s) {
            return;
        }
        if let Some((p0, t0, far)) = &mut self.tablet.down
            && p0.distance(Point::new(s.x, s.y)) > 4.0
        {
            *far = t0.wrapping_add(1);
        }
        if let Some((key, _)) = self.tablet.laser {
            let Some((k, _, at)) = locate(self, s.x, s.y) else { return };
            if k != key {
                return;
            }
            self.tablet.laser = Some((key, at));
            // On the page it went down on, so the trail stays one piece across page edges.
            if let Screen::Notebook(split) = &self.screen
                && let Some(o) = split.pane(key)
            {
                let mut own = o.pages.own_laser.borrow_mut();
                let page = own.sheet_id.clone().and_then(|id| o.pages.pages.iter().find(|p| p.placed.sheet_id == id).map(|p| p.placed.clone()));
                if let Some(p) = page {
                    own.point(&p.sheet_id, at.x - p.rect.x0, at.y - p.rect.y0, crate::pages::laser_now());
                }
            }
            return;
        }
        if self.extras_move(Point::new(s.x, s.y)) {
            return;
        }
        if let Some(m) = &mut self.tablet.moving {
            let Some(cam) = pane_camera(&self.screen, m.pane) else { return };
            let at = cam.to_page(Rectangle::new(cam.origin, cam.viewport), Point::new(s.x, s.y));
            let (x, y) = (at.x - m.origin.0, at.y - m.origin.1);
            let (cx, cy) = ((m.bounds.x0 + m.bounds.x1) / 2.0, (m.bounds.y0 + m.bounds.y1) / 2.0);
            if let Some((tb, w)) = &mut m.widen {
                // A text box's width grip: as wide as from its left side to the pen.
                *w = tb.turned(tb.height()).to_local(x, y).0.max(20.0);
            } else if let Some((from, now)) = &mut m.turn {
                // Turning: snaps to steps of 15° when close to one (level and square are easy).
                let a = n0te_core::turn::norm((y - cy).atan2(x - cx) - *from);
                let step = 15f32.to_radians();
                let near = (a / step).round() * step;
                *now = if (a - near).abs() < 3f32.to_radians() { near } else { a };
            } else if m.scale_mode {
                m.scale = match &m.frame {
                    // A turned frame: along its own sides, from its corner.
                    Some(f) => f.corner_scale(x, y, 0.1, 10.0),
                    None => {
                        let (w0, h0) = (m.bounds.width().max(1.0), m.bounds.height().max(1.0));
                        ((x - m.bounds.x0) / w0).max((y - m.bounds.y0) / h0).clamp(0.1, 10.0)
                    }
                };
            } else {
                m.dx = x - m.start.0;
                m.dy = y - m.start.1;
            }
            let (sheet, pane) = (m.sheet.clone(), m.pane);
            let ((ox, oy), k, dx, dy) = (m.anchor(), m.scale, m.dx, m.dy);
            let angle = m.turn.map_or(0.0, |t| t.1);
            let (c, s) = (angle.cos(), angle.sin());
            let at_now = |px: f32, py: f32| if m.turn.is_some() { n0te_core::turn::rotate(px, py, cx, cy, c, s) } else { (ox + (px - ox) * k + dx, oy + (py - oy) * k + dy) };
            let previews: Vec<(String, LiveInk)> = m
                .strokes
                .iter()
                .map(|(id, b, pts)| {
                    let points = pts
                        .iter()
                        .map(|p| {
                            let (x, y) = at_now(p.x, p.y);
                            InkPoint { x, y, ..*p }
                        })
                        .collect();
                    let width = if m.turn.is_some() { b.width } else { b.width * k };
                    (format!("sel:{id}"), LiveInk { sheet_id: sheet.clone(), brush: Brush { width, ..*b }, points, ..Default::default() })
                })
                .collect();
            let r = m.bounds;
            let widened = m.widen.as_ref().map(|(tb, w)| n0te_core::turn::Turned { w: *w, ..tb.turned(tb.height()) });
            let frame = match (&widened, &m.frame) {
                (Some(t), _) => t.corners(),
                (None, Some(f)) => f.corners().map(|(x, y)| at_now(x, y)),
                (None, None) => [at_now(r.x0, r.y0), at_now(r.x1, r.y0), at_now(r.x1, r.y1), at_now(r.x0, r.y1)],
            };
            let ghosts: Vec<[(f32, f32); 4]> = m
                .boxes
                .iter()
                .map(|b| {
                    if let Some(t) = &widened {
                        return t.corners();
                    }
                    let t = if m.turn.is_some() { b.spun(cx, cy, c, s) } else { b.scaled(ox, oy, k, dx, dy) };
                    t.corners()
                })
                .collect();
            self.tablet.moving_view = Some((pane, sheet.clone(), frame, ghosts));
            if let Screen::Notebook(split) = &mut self.screen
                && let Some(o) = split.pane_mut(pane)
            {
                let mut live = o.pages.live.borrow_mut();
                for (id, l) in previews {
                    live.insert((LOCAL.to_string(), hash_id(&id)), l);
                }
            }
            return;
        }
        if let Some(d) = &mut self.tablet.drawing {
            let Some(cam) = d.map.or_else(|| pane_camera(&self.screen, d.pane)) else { return };
            let mut at = cam.to_page(Rectangle::new(cam.origin, cam.viewport), Point::new(s.x, s.y));
            // Along the ruler: on its edge.
            if d.edge != 0
                && let Some((_, r)) = self.tablet.ruler
            {
                let (x, y) = tools::snap(&r, at.x, at.y, d.edge, d.brush.width);
                at = Point::new(x, y);
            }
            let (x, y) = (at.x - d.origin.0, at.y - d.origin.1);
            let t = s.t_ms.wrapping_sub(d.t0);
            d.clock = (t, std::time::Instant::now());
            // Snapped: the shape follows the pen (a line's end, a box's corner).
            if let Some(h) = &mut d.held {
                let u = h.pen_at(x, y, t, cam.zoom, 1.0);
                if let Some(pts) = u.points {
                    d.points = pts;
                    self.show_drawing();
                }
                if let Some(free) = u.freed {
                    self.say(crate::i18n::tr(if free { "Linie frei: rastet nicht mehr ein" } else { "Linie rastet wieder ein" }));
                }
                return;
            }
            // Moving on from where it rested: the hold checks start over.
            d.rest.moved(x, y, t, snap::still(cam.zoom, 0.0));
            // Skip samples that hardly move (a resting pen floods them).
            if d.points.last().is_some_and(|p| (p.x - x).hypot(p.y - y) < snap::MIN_STEP_PX / cam.zoom) {
                return;
            }
            let pressure = match &mut d.fountain {
                Some(f) => f.pressure(x, y, s.pressure, t as f32),
                None => s.pressure,
            };
            d.points.push(InkPoint { x, y, pressure, t_ms: t });
            self.show_drawing();
            return;
        }
        if let Some(er) = &mut self.tablet.erasing {
            let Some(cam) = er.map.or_else(|| pane_camera(&self.screen, er.pane)) else { return };
            let at = cam.to_page(Rectangle::new(cam.origin, cam.viewport), Point::new(s.x, s.y));
            let r = self.tablet.eraser_size / cam.zoom;
            er.path.push((at.x - er.origin.0, at.y - er.origin.1, r));
            self.erase_step();
            return;
        }
        if let Some(l) = &mut self.tablet.lassoing {
            let Some(cam) = pane_camera(&self.screen, l.pane) else { return };
            let at = cam.to_page(Rectangle::new(cam.origin, cam.viewport), Point::new(s.x, s.y));
            let (x, y) = (at.x - l.origin.0, at.y - l.origin.1);
            // A rectangle: its four corners (the lasso's rule decides what it takes).
            if let Some((x0, y0)) = l.rect {
                l.polygon = vec![x0, y0, x, y0, x, y, x0, y];
                let (ox, oy) = l.origin;
                if let Some((_, pts)) = &mut self.tablet.lasso_outline {
                    *pts = [(x0, y0), (x, y0), (x, y), (x0, y), (x0, y0)].iter().map(|&(px, py)| Point::new(px + ox, py + oy)).collect();
                }
                return;
            }
            l.polygon.extend([x, y]);
            if let Some((_, pts)) = &mut self.tablet.lasso_outline {
                pts.push(at);
            }
        }
    }

    fn pen_up(&mut self, tap: bool) -> Task<Message> {
        if self.extras_up() {
            return Task::none();
        }
        if self.compass_up() {
            return Task::none();
        }
        // The magnifier: a tap in its strip's right part moves its frame on, a tap on a page
        // puts the frame there (no dot either way).
        if tap && (self.loupe_tap() || self.flow_tap()) {
            self.pen_cancel();
            return Task::none();
        }
        if let Some((key, _)) = self.tablet.laser.take() {
            if let Screen::Notebook(split) = &self.screen
                && let Some(o) = split.pane(key)
            {
                o.pages.own_laser.borrow_mut().lift(crate::pages::laser_now());
            }
            return Task::none();
        }
        if let Some(m) = self.tablet.moving.take() {
            self.tablet.moving_view = None;
            self.end_move_preview(&m);
            let Some(sel) = self.tablet.selection.clone() else {
                if let Some(nb) = self.pane_notebook(m.pane) {
                    self.reload_kept(m.pane, &nb, &m.sheet);
                }
                return Task::none();
            };
            // A text box's width set by its grip: the text wraps anew (one undo step).
            if let Some((tb, w)) = &m.widen {
                if (w - tb.w).abs() > 0.5 {
                    let (id, w) = (tb.id.clone(), *w);
                    self.edit_tracked(&sel.notebook, &sel.sheet, |s| s.place_text_box(&id, tb.x, tb.y, w, tb.size));
                    let b = self.tablet_sheet(&sel.notebook, &sel.sheet).map(|s| (s.bounds_of(&sel.ids), selection_frame_of(s, &sel.ids)));
                    if let (Some(sel), Some((b, frame))) = (&mut self.tablet.selection, b.filter(|b| !b.0.is_empty())) {
                        sel.bounds = b;
                        sel.frame = frame;
                    }
                } else {
                    self.reload_kept(m.pane, &sel.notebook, &m.sheet);
                }
                return Task::none();
            }
            // Turned by the knob: about the middle, everything selected (one undo step).
            if let Some((_, a)) = m.turn {
                if a.abs() > 0.2f32.to_radians() {
                    let (cx, cy) = ((m.bounds.x0 + m.bounds.x1) / 2.0, (m.bounds.y0 + m.bounds.y1) / 2.0);
                    self.edit_tracked(&sel.notebook, &sel.sheet, |s| s.spin(&sel.ids, cx, cy, a.cos(), a.sin()));
                    let b = self.tablet_sheet(&sel.notebook, &sel.sheet).map(|s| (s.bounds_of(&sel.ids), selection_frame_of(s, &sel.ids)));
                    if let (Some(sel), Some((b, frame))) = (&mut self.tablet.selection, b.filter(|b| !b.0.is_empty())) {
                        sel.bounds = b;
                        sel.frame = frame;
                    }
                } else {
                    self.reload_kept(m.pane, &sel.notebook, &m.sheet);
                }
                return Task::none();
            }
            if m.dx != 0.0 || m.dy != 0.0 || m.scale != 1.0 {
                let (dx, dy, k, (ox, oy)) = (m.dx, m.dy, m.scale, m.anchor());
                self.edit_tracked(&sel.notebook, &sel.sheet, |s| s.transform(&sel.ids, dx, dy, k, ox, oy));
                if let Some(sel) = &mut self.tablet.selection {
                    let b = m.bounds;
                    sel.bounds = n0te_core::ink::Rect::new(ox + (b.x0 - ox) * k + dx, oy + (b.y0 - oy) * k + dy, ox + (b.x1 - ox) * k + dx, oy + (b.y1 - oy) * k + dy);
                    sel.frame = sel.frame.map(|f| f.scaled(ox, oy, k, dx, dy));
                }
            } else {
                self.reload_kept(m.pane, &sel.notebook, &m.sheet);
            }
            return Task::none();
        }
        // A tap with the pen on a coordinate system or a text box opens it (no dot).
        if tap && let Some(d) = &self.tablet.drawing {
            let first = d.points.first().copied();
            let target = match (&self.screen, first) {
                (Screen::Notebook(split), Some(p)) => split.pane(d.pane).and_then(|o| {
                    let (x, y) = (p.x + d.origin.0, p.y + d.origin.1);
                    o.pages.plot_at(x, y).map(|(s, id)| Message::EditPlot(s, id)).or_else(|| o.pages.text_at(x, y).map(|(s, id)| Message::EditText(s, id)))
                }),
                _ => None,
            };
            if let Some(m) = target {
                self.pen_cancel();
                return Task::done(m);
            }
        }
        if let Some(mut d) = self.tablet.drawing.take() {
            // Scribbling over ink deletes what it covers (and isn't kept itself); colouring in
            // and hatching stay ink (core scribble).
            if d.brush.kind != n0te_core::ink::KIND_MARKER && !d.snapped && d.edge == 0 && self.scribble_away(&d) {
                return Task::none();
            }
            // Rested long enough before lifting: a shape or an arrowhead after all.
            let mut changed = d.snapped;
            let held = d.rest.held_ms(d.now_ms());
            // Only a pen resting before it lifts makes a shape or a head (else nothing to read);
            // never along the ruler.
            if !d.snapped && d.edge == 0 && d.points.len() > 4 && held > snap::LIFT_HOLD_MS {
                let zoom = pane_camera(&self.screen, d.pane).map(|c| c.zoom).unwrap_or(1.0);
                let lines = self.drawing_lines(&mut d);
                if let Some(sn) = snap::on_lift(&d.points, snap::still(zoom, 0.0), held, &lines.1, self.tablet.snap_options()) {
                    if let Some(i) = sn.delete
                        && let Some(id) = lines.0.get(i)
                    {
                        d.replaces.push(id.clone());
                    }
                    d.points = sn.shape.points;
                    changed = true;
                }
            }
            // The fountain pen lifts off thin, unless the stroke became a shape.
            if let Some(f) = &d.fountain
                && !changed
            {
                f.taper_end(&mut d.points);
            }
            // A dot: a tap leaves a point, as on paper.
            if d.points.len() == 1 {
                let p = d.points[0];
                d.points.push(InkPoint { x: p.x + 0.01, y: p.y + 0.01, ..p });
            }
            let (nb, sheet, brush, points, id) = (d.notebook.clone(), d.sheet.clone(), d.brush, d.points.clone(), d.live_id);
            // Mark the live stroke done: it stays until the stored one is drawn.
            if let Screen::Notebook(split) = &mut self.screen
                && let Some(o) = split.pane_mut(d.pane)
                && let Some(l) = o.pages.live.borrow_mut().get_mut(&(LOCAL.to_string(), id))
            {
                l.points = points.clone();
                l.done = Some(std::time::Instant::now());
            }
            let replaces = d.replaces.clone();
            let (through_loupe, pane) = (d.map.is_some(), d.pane);
            self.tablet.drawing = Some(d);
            self.send_live(true);
            self.tablet.drawing = None;
            // pkg2 V: with the video's time when it ran ("Schrift läuft mit dem Video").
            let at = crate::video::ink_time(self, &nb);
            self.edit_tracked(&nb, &sheet, |s| {
                if !replaces.is_empty() {
                    s.remove(&replaces)?;
                }
                s.add_stroke_at(brush, &points, at.as_ref().map(|(v, t)| (v.as_str(), *t))).map(|_| ())
            });
            crate::video::inked(self, &nb, &sheet, &points);
            if through_loupe {
                self.loupe_after_stroke(&sheet, &points);
            } else {
                self.track_flow(pane, &sheet, &points);
            }
            return Task::none();
        }
        if let Some(er) = self.tablet.erasing.take() {
            let (nb, sheet) = (er.notebook.clone(), er.sheet.clone());
            if let Screen::Notebook(split) = &mut self.screen
                && let Some(o) = split.pane_mut(er.pane)
            {
                o.pages.erasing.borrow_mut().remove(&sheet);
            }
            match er.mode {
                EraserMode::Stroke if !er.hit.is_empty() => self.edit_tracked(&nb, &sheet, |s| s.remove(&er.hit)),
                EraserMode::Area => {
                    let path = er.path.clone();
                    self.edit_tracked(&nb, &sheet, |s| s.erase_area(&path).map(|_| ()));
                }
                _ => {}
            }
            return Task::none();
        }
        if let Some(l) = self.tablet.lassoing.take() {
            self.tablet.lasso_outline = None;
            if l.polygon.len() < 6 {
                return Task::none();
            }
            // A cut-out: the box dragged out, on its page.
            if l.snip {
                let r = l.polygon.chunks_exact(2).fold(n0te_core::ink::Rect::EMPTY, |r, p| r.include(p[0], p[1]));
                if let Some(to) = self.friends.cutting.take() {
                    // (The hint how to cut has done its work.)
                    self.status = None;
                    return crate::friends::give::cut_out(self, &l.notebook, &l.sheet, r, to);
                }
                return self.start_snip(&l.notebook, &l.sheet, r, false);
            }
            let Some(sheet) = self.tablet_sheet(&l.notebook, &l.sheet) else { return Task::none() };
            // Strokes, pictures, graphs, text boxes and tapes (core lasso rules).
            let ids = sheet.lasso_all(&l.polygon);
            let bounds = sheet.bounds_of(&ids);
            let frame = selection_frame_of(sheet, &ids);
            let text = one_text_box(sheet, &ids);
            self.tablet.selection = (!ids.is_empty()).then_some(Selection { notebook: l.notebook, sheet: l.sheet, ids, bounds, frame, text });
        }
        Task::none()
    }

    fn pen_cancel(&mut self) {
        if let Some(d) = self.tablet.drawing.take()
            && let Screen::Notebook(split) = &mut self.screen
            && let Some(o) = split.pane_mut(d.pane)
        {
            o.pages.live.borrow_mut().remove(&(LOCAL.to_string(), d.live_id));
        }
        if let Some(er) = self.tablet.erasing.take() {
            if let Screen::Notebook(split) = &mut self.screen
                && let Some(o) = split.pane_mut(er.pane)
            {
                o.pages.erasing.borrow_mut().remove(&er.sheet);
            }
            self.reload_kept(er.pane, &er.notebook, &er.sheet);
        }
        // A selection being moved stays where it was (its previews go, its strokes show again).
        self.tablet.moving_view = None;
        if let Some(m) = self.tablet.moving.take() {
            self.end_move_preview(&m);
            if let Some(nb) = self.pane_notebook(m.pane) {
                self.reload_kept(m.pane, &nb, &m.sheet);
            }
        }
        self.tablet.lassoing = None;
        self.tablet.lasso_outline = None;
        self.extras_cancel();
    }

    /// The previews of a selection being moved go, its strokes show again where they are.
    fn end_move_preview(&mut self, m: &Moving) {
        if let Screen::Notebook(split) = &mut self.screen
            && let Some(o) = split.pane_mut(m.pane)
        {
            let mut live = o.pages.live.borrow_mut();
            for (id, _, _) in &m.strokes {
                live.remove(&(LOCAL.to_string(), hash_id(&format!("sel:{id}"))));
            }
            drop(live);
            o.pages.erasing.borrow_mut().remove(&m.sheet);
        }
    }

    fn pane_notebook(&self, key: PaneKey) -> Option<String> {
        match &self.screen {
            Screen::Notebook(s) => s.pane(key).map(|o| o.id.clone()),
            Screen::Library => None,
        }
    }

    /// Notebook `nb` left the screen: this app's undo steps, the selection and the sheets kept
    /// open for it go (an undo, or Delete on a selection, must never change a notebook nobody
    /// sees; and its pages no longer stay in memory).
    pub(crate) fn tablet_forget(&mut self, nb: &str) {
        let t = &mut self.tablet;
        t.undo.retain(|e| e.notebook() != nb);
        t.redo.retain(|e| e.notebook() != nb);
        if t.selection.as_ref().is_some_and(|s| s.notebook == nb) {
            t.selection = None;
        }
        // Handwriting still to be read keeps its sheet (it is read once, then let go).
        let due: std::collections::HashSet<&(String, String)> = t.index_due.keys().collect();
        t.sheets.retain(|k, _| k.0 != nb || due.contains(k));
        if t.loupe.as_ref().is_some_and(|l| l.notebook == nb) {
            t.loupe = None;
        }
        t.flow = None;
    }

    /// Shows what the eraser takes so far (hidden strokes / cut area) before it is stored.
    fn erase_step(&mut self) {
        let Some(er) = &self.tablet.erasing else { return };
        let Some(&(x, y, r)) = er.path.last() else { return };
        let (nb, sheet, mode, pane) = (er.notebook.clone(), er.sheet.clone(), er.mode, er.pane);
        let hits = match mode {
            EraserMode::Stroke => self.tablet_sheet(&nb, &sheet).map(|s| s.hit_test(x, y, r)).unwrap_or_default(),
            EraserMode::Area => Vec::new(),
        };
        let er = self.tablet.erasing.as_mut().expect("erasing");
        let new: Vec<String> = hits.into_iter().filter(|h| !er.hit.contains(h)).collect();
        er.hit.extend(new.iter().cloned());
        let dabs: Vec<[f32; 3]> = if mode == EraserMode::Area { vec![[x, y, r]] } else { Vec::new() };
        if let Screen::Notebook(split) = &mut self.screen
            && let Some(o) = split.pane_mut(pane)
        {
            o.pages.live_erase(&sheet, &new, &dabs);
        }
        if let Some(sync) = &self.sync
            && (!new.is_empty() || !dabs.is_empty())
        {
            sync.send(&["erase".into(), nb, sheet, serde_json::to_string(&new).unwrap_or_default(), serde_json::to_string(&dabs).unwrap_or_default()]);
        }
    }

    /// Sends the new samples of the stroke being drawn to the other devices.
    fn send_live(&mut self, done: bool) {
        let Some(sync) = self.sync.clone() else { return };
        let Some(d) = &mut self.tablet.drawing else { return };
        if d.sent >= d.points.len() && !done {
            return;
        }
        let mut bytes = Vec::with_capacity((d.points.len() - d.sent.min(d.points.len())) * 16);
        for p in &d.points[d.sent.min(d.points.len())..] {
            for v in [p.x, p.y, p.pressure, p.t_ms as f32] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        d.sent = d.points.len();
        let b = d.brush;
        sync.send(&[
            "live".into(),
            d.notebook.clone(),
            d.sheet.clone(),
            d.live_id.to_string(),
            d.seq.to_string(),
            b.width.to_string(),
            b.thinning.to_string(),
            b.color.to_string(),
            b.kind.to_string(),
            serde_json::to_string(&bytes).unwrap_or_default(),
            if done { "1".into() } else { "0".into() },
        ]);
        d.seq += 1;
    }

    /// The sheet kept open for edits (and undo), loaded on first use.
    pub(crate) fn tablet_sheet(&mut self, nb: &str, sheet: &str) -> Option<&Sheet> {
        let k = (nb.to_string(), sheet.to_string());
        let now = std::time::Instant::now();
        let stamp = match self.tablet.stamps.get(nb) {
            Some((at, s)) if now.duration_since(*at) < STAMP_FRESH => *s,
            _ => {
                let s = self.lib.change_stamp(nb);
                self.tablet.stamps.insert(nb.to_string(), (now, s));
                s
            }
        };
        if !self.tablet.sheets.contains_key(&k) {
            let s = self.lib.load_sheet(nb, sheet).ok()?;
            self.tablet.sheets.insert(k.clone(), (std::sync::Arc::new(s), stamp));
        }
        let (s, seen) = self.tablet.sheets.get_mut(&k)?;
        // Edits from elsewhere (sync, the other pane) come in first: read the file again only
        // when someone else saved the notebook since (a big page's file takes a while to read).
        if *seen != stamp && crate::saver::own_stamp(nb) != Some(stamp) {
            let _ = self.lib.refresh_sheet(nb, sheet, s);
        }
        *seen = stamp;
        Some(s)
    }

    /// Changes a sheet through its kept-open copy, stores it and remembers the edit for undo.
    pub(crate) fn edit_tracked(&mut self, nb: &str, sheet: &str, f: impl FnOnce(&Sheet) -> n0te_core::Result<()>) {
        if self.edit_kept(nb, sheet, f) {
            self.remember(Edit::Sheet(nb.to_string(), sheet.to_string()));
        }
    }

    /// Changes a sheet through its kept-open copy and stores it (undo is the caller's): whether
    /// it changed.
    pub(crate) fn edit_kept(&mut self, nb: &str, sheet: &str, f: impl FnOnce(&Sheet) -> n0te_core::Result<()>) -> bool {
        self.together.input = crate::together::now_ms();
        if self.read_only_nb(nb) {
            self.say(crate::i18n::tr("Nur lesen: ändern kann, wer dich eingeladen hat"));
            return false;
        }
        let Some(s) = self.tablet_sheet(nb, sheet) else {
            self.say(crate::i18n::tr("Seite nicht lesbar"));
            return false;
        };
        if let Err(e) = f(s) {
            self.say(crate::i18n::trf("Nicht geändert: {}", &[&e]));
            return false;
        }
        self.store_kept(nb, sheet);
        self.tablet.index_due.insert((nb.to_string(), sheet.to_string()), std::time::Instant::now());
        true
    }

    /// An edit to undo later (what was undone can't be redone any more).
    pub(crate) fn remember(&mut self, e: Edit) {
        self.tablet.undo.push(e);
        self.tablet.redo.clear();
    }

    /// Every second: reads the handwriting of a sheet left alone for a moment (one at a time,
    /// on a worker thread). Nothing happens where the system has no handwriting recognizer.
    pub(crate) fn tablet_tick(&mut self) -> Task<Message> {
        if self.tablet.indexing || self.tablet.busy() || self.tablet.index_due.is_empty() {
            return Task::none();
        }
        static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*AVAILABLE.get_or_init(recognize::available) {
            self.tablet.index_due.clear();
            return Task::none();
        }
        let Some(k) = self.tablet.index_due.iter().filter(|(_, t)| t.elapsed().as_millis() > 1500).map(|(k, _)| k.clone()).next() else { return Task::none() };
        self.tablet.index_due.remove(&k);
        let (nb, sheet) = k;
        let Some(input) = self.tablet_sheet(&nb, &sheet).and_then(recognize::prepare) else { return Task::none() };
        self.tablet.indexing = true;
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(recognize::read(input));
        });
        Task::perform(rx, move |r| {
            let (put, drop) = r.unwrap_or_default();
            Message::Tablet(Msg::Indexed(nb.clone(), sheet.clone(), put, drop))
        })
    }

    /// Pane `pane` shows sheet `sheet` again as it is (kept open here: from memory, its file
    /// may still be on its way).
    fn reload_kept(&mut self, pane: PaneKey, nb: &str, sheet: &str) {
        let kept = self.tablet.sheets.get(&(nb.to_string(), sheet.to_string())).map(|k| k.0.clone());
        if let Screen::Notebook(split) = &mut self.screen
            && let Some(o) = split.pane_mut(pane)
        {
            match kept {
                Some(s) => o.pages.reload_sheet_from(sheet, &s),
                None => o.pages.reload_sheet(sheet),
            }
        }
    }

    /// Stores a kept-open sheet (it syncs from there; the file is written in the background)
    /// and redraws the panes showing it (from memory, at once).
    fn store_kept(&mut self, nb: &str, sheet: &str) {
        let Some((s, _)) = self.tablet.sheets.get(&(nb.to_string(), sheet.to_string())) else { return };
        let s = s.clone();
        crate::saver::save(self.root.clone(), nb, sheet, s.clone());
        self.redraw_sheet(nb, sheet, &s);
    }

    /// A kept-open sheet was stored: the panes show what the save merged from disk (others'
    /// edits), and a failed save is told.
    pub(crate) fn on_saved(&mut self, saved: crate::saver::Saved) {
        if let Some(e) = &saved.error {
            self.say(crate::i18n::trf("Speichern fehlgeschlagen: {}", &[e]));
        }
        let k = (saved.notebook.clone(), saved.sheet.clone());
        if let Some((s, seen)) = self.tablet.sheets.get_mut(&k) {
            if let Some(stamp) = crate::saver::own_stamp(&saved.notebook) {
                *seen = stamp;
            }
            let s = s.clone();
            if let Screen::Notebook(split) = &mut self.screen {
                for o in split.panes.iter_mut().filter(|o| o.id == saved.notebook) {
                    o.pages.reload_sheet_from(&saved.sheet, &s);
                }
            }
        }
    }

    /// Undo (or redo) this app's last edit, on whatever page it was.
    pub(crate) fn tablet_undo(&mut self, undo: bool) {
        let entry = if undo { self.tablet.undo.pop() } else { self.tablet.redo.pop() };
        let Some(entry) = entry else { return };
        self.tablet.selection = None;
        let (nb, sheet, moved) = match &entry {
            Edit::Sheet(nb, sheet) => (nb.clone(), sheet.clone(), true),
            Edit::Space(nb, sheet, moved, ..) => (nb.clone(), sheet.clone(), *moved),
            Edit::Notebook(nb) => {
                if self.page_history(nb, undo) {
                    if undo { self.tablet.redo.push(entry) } else { self.tablet.undo.push(entry) }
                }
                return;
            }
            Edit::Turn(nb, nodes, q) => {
                let back = if undo { -*q } else { *q };
                let turned = self.pane_showing(nb).and_then(|key| self.in_pane(key, |app| app.turn_pages(nodes, back, false))).unwrap_or(0);
                if turned > 0 {
                    if undo { self.tablet.redo.push(entry) } else { self.tablet.undo.push(entry) }
                }
                return;
            }
        };
        if moved {
            let Some(s) = self.tablet_sheet(&nb, &sheet) else { return };
            match if undo { s.undo() } else { s.redo() } {
                Ok(true) => self.store_kept(&nb, &sheet),
                Ok(false) => return,
                Err(e) => {
                    self.say(crate::i18n::trf("Rückgängig ging nicht: {}", &[&e]));
                    return;
                }
            }
        }
        // Space: the page takes its shape back (or again).
        if let Edit::Space(_, _, _, node, before, after) = &entry {
            if undo { self.shape_page(&nb, node, after, before) } else { self.shape_page(&nb, node, before, after) }
        }
        if undo { self.tablet.redo.push(entry) } else { self.tablet.undo.push(entry) }
    }

    /// Takes back (or does again) the last page edit of notebook `nb` in a pane showing it;
    /// false when it isn't open or there was nothing to do.
    pub(crate) fn page_history(&mut self, nb: &str, undo: bool) -> bool {
        let Some(key) = self.pane_showing(nb) else { return false };
        let mut done = false;
        self.in_pane(key, |app| {
            app.edit_notebook_quietly(|n| {
                done = if undo { n.undo()? } else { n.redo()? };
                Ok(())
            })
        });
        if done {
            self.undo_delete = None;
        }
        done
    }
}

impl Tablet {
    /// Shape recognition and arrowheads (both on, like the tablet's defaults); heads only with
    /// the pen tool.
    pub fn snap_options(&self) -> snap::Options {
        snap::Options { shapes: true, arrows: true, pen: self.tool == Tool::Pen }
    }

    /// Remembers how large the instrument `r` was made (each kind its own size, kept).
    pub(crate) fn keep_scale(&mut self, r: &tools::Ruler) {
        let k = match r.kind {
            tools::InstrumentKind::Ruler => 0,
            tools::InstrumentKind::SetSquare => 1,
            tools::InstrumentKind::Protractor => 2,
        };
        self.instrument_scales[k] = r.size();
    }
}

impl App {
    /// Shows the stroke being drawn as it is now (live ink in its pane).
    fn show_drawing(&mut self) {
        let Some(d) = &self.tablet.drawing else { return };
        if let Screen::Notebook(split) = &mut self.screen
            && let Some(o) = split.pane_mut(d.pane)
        {
            let mut live = o.pages.live.borrow_mut();
            let l = live.entry((LOCAL.to_string(), d.live_id)).or_default();
            if l.sheet_id != d.sheet {
                l.sheet_id = d.sheet.clone();
            }
            l.brush = d.brush;
            l.points.clear();
            l.points.extend_from_slice(&d.points);
        }
    }

    /// The strokes near the one being drawn as lines for arrowheads (a head is at most 120 pt
    /// big and reaches as far again): none when it can't become a head (too long, not the pen).
    fn drawing_lines(&mut self, d: &mut Drawing) -> (Vec<String>, Vec<n0te_core::arrows::LineStroke>) {
        if d.points.len() > snap::MAX_HEAD_SAMPLES || !self.tablet.snap_options().pen {
            return Default::default();
        }
        let b = d.points.iter().fold(n0te_core::ink::Rect::EMPTY, |r, p| r.include(p.x, p.y)).inflate(140.0);
        if d.lines.as_ref().is_none_or(|(area, _)| !(area.x0 <= b.x0 && area.y0 <= b.y0 && area.x1 >= b.x1 && area.y1 >= b.y1)) {
            let area = b.inflate(60.0);
            let strokes = self.tablet_sheet(&d.notebook, &d.sheet).map(|s| s.strokes_in(Some(area))).unwrap_or_default();
            d.lines = Some((area, strokes.iter().map(|s| (s.id.clone(), n0te_core::arrows::LineStroke::of(s))).unzip()));
        }
        d.lines.as_ref().map(|l| l.1.clone()).unwrap_or_default()
    }

    /// Every frame while the pen draws: the hold checks (a shape from 0.5 s at rest, an arrow
    /// from 0.9 s, looked at again every 0.1 s while the pen rests on), as on the tablet.
    pub(crate) fn tablet_frame(&mut self) {
        self.loupe_timer();
        self.flow_timer();
        if self.tablet.pulse.as_ref().is_some_and(|p| p.2.elapsed() >= PULSE) {
            self.tablet.pulse = None;
        }
        if self.pen_hold_select() {
            return;
        }
        let Some(mut d) = self.tablet.drawing.take() else { return };
        if !d.snapped && d.edge == 0 && d.points.len() >= 5 {
            let o = self.tablet.snap_options();
            let now = d.now_ms();
            if let Some(hold) = d.rest.due(now, o.arrows) {
                let zoom = pane_camera(&self.screen, d.pane).map(|c| c.zoom).unwrap_or(1.0);
                let lines = self.drawing_lines(&mut d);
                if let Some(sn) = snap::on_hold(hold, &d.points, snap::still(zoom, 0.0), &lines.1, o) {
                    if let Some(i) = sn.delete
                        && let Some(id) = lines.0.get(i)
                    {
                        d.replaces.push(id.clone());
                        if let Screen::Notebook(split) = &mut self.screen
                            && let Some(p) = split.pane_mut(d.pane)
                        {
                            p.pages.live_erase(&d.sheet, std::slice::from_ref(id), &[]);
                        }
                    }
                    let pen = d.points.last().map(|p| (p.x, p.y)).unwrap_or_default();
                    d.held = snap::Held::new(&sn.shape, pen.0, pen.1);
                    d.points = sn.shape.points;
                    d.snapped = true;
                    // No buzz on a pen laptop: a ring pulses out from the pen instead.
                    self.tablet.pulse = Some((d.pane, Point::new(pen.0 + d.origin.0, pen.1 + d.origin.1), std::time::Instant::now()));
                }
            }
        }
        self.tablet.drawing = Some(d);
        self.show_drawing();
    }

    /// The pen held still on a picture, graph or typed text box for [`HOLD_SELECT_MS`] at the
    /// start of a stroke (items 6, 8): no dot, the thing is selected (its frame, its grips, the
    /// selection's bar) and the pen, still down, carries it on.
    fn pen_hold_select(&mut self) -> bool {
        let Some(d) = &self.tablet.drawing else { return false };
        if d.snapped || d.edge != 0 || d.map.is_some() || d.now_ms() < HOLD_SELECT_MS {
            return false;
        }
        let Some(first) = d.points.first().copied() else { return false };
        let Some(cam) = pane_camera(&self.screen, d.pane) else { return false };
        let still = 6.0 / cam.zoom;
        if d.points.iter().any(|p| (p.x - first.x).hypot(p.y - first.y) > still) {
            return false;
        }
        let (pane, notebook, sheet_id, origin, live, held) = (d.pane, d.notebook.clone(), d.sheet.clone(), d.origin, d.live_id, d.now_ms());
        let Some(sheet) = self.tablet_sheet(&notebook, &sheet_id) else { return false };
        let Some(id) = object_at(sheet, first.x, first.y, 4.0 / cam.zoom) else {
            // 1.0 (pkg M, "Auch mit dem Stift halten"): resting on nothing a while longer, the
            // pen opens the hold menu there (no dot).
            if self.settings.hold_pen && held >= crate::hold::PEN_MS {
                self.tablet.drawing = None;
                if let Screen::Notebook(split) = &mut self.screen
                    && let Some(o) = split.pane_mut(pane)
                {
                    o.pages.live.borrow_mut().remove(&(LOCAL.to_string(), live));
                }
                let at = cam.to_screen(Rectangle::new(cam.origin, cam.viewport), first.x + origin.0, first.y + origin.1);
                crate::hold::pen_held(self, at);
                return true;
            }
            return false;
        };
        // The dot it would have made goes (here and live at the others).
        self.tablet.drawing = None;
        if let Screen::Notebook(split) = &mut self.screen
            && let Some(o) = split.pane_mut(pane)
        {
            o.pages.live.borrow_mut().remove(&(LOCAL.to_string(), live));
        }
        self.select_object(&notebook, &sheet_id, id);
        // The pen carries it on (lifted where it is, it just stays selected).
        if let Some(sel) = self.tablet.selection.clone()
            && let Some(sheet) = self.tablet_sheet(&notebook, &sheet_id)
        {
            let boxes = selection_boxes(sheet, &sel.ids);
            if let Screen::Notebook(split) = &mut self.screen
                && let Some(o) = split.pane_mut(pane)
            {
                o.pages.live_erase(&sheet_id, &sel.ids, &[]);
            }
            self.tablet.moving = Some(Moving { pane, sheet: sheet_id, origin, start: (first.x, first.y), scale_mode: false, strokes: Vec::new(), bounds: sel.bounds, dx: 0.0, dy: 0.0, scale: 1.0, turn: None, boxes, frame: sel.frame, widen: None });
        }
        self.tablet.pulse = Some((pane, Point::new(first.x + origin.0, first.y + origin.1), std::time::Instant::now()));
        true
    }

    /// Selects one picture, graph or typed text box (by id) on `sheet_id`: its frame and grips
    /// show, and the selection's bar with what it can do.
    pub(crate) fn select_object(&mut self, notebook: &str, sheet_id: &str, id: String) {
        let Some(sheet) = self.tablet_sheet(notebook, sheet_id) else { return };
        let ids = vec![id];
        let bounds = sheet.bounds_of(&ids);
        let frame = selection_frame_of(sheet, &ids);
        let text = one_text_box(sheet, &ids);
        self.tablet.selection = Some(Selection { notebook: notebook.to_string(), sheet: sheet_id.to_string(), ids, bounds, frame, text });
    }

    /// A finger held (or a right click) at window point `at` (n0te Tablet): on a picture, graph
    /// or typed text box it is selected, with its frame, its grips and the selection's bar right
    /// away, instead of the hold menu (items 6, 8). False: nothing there.
    pub(crate) fn hold_select(&mut self, at: Point) -> bool {
        if crate::mode() != crate::Mode::Tablet {
            return false;
        }
        let Some((key, cam, p)) = locate(self, at.x, at.y) else { return false };
        let Screen::Notebook(split) = &self.screen else { return false };
        let Some(o) = split.pane(key) else { return false };
        let notebook = o.id.clone();
        let Some(placed) = o.pages.sheet_at(p.x, p.y).cloned() else { return false };
        if self.read_only_nb(&notebook) {
            return false;
        }
        let (lx, ly) = (p.x - placed.rect.x0, p.y - placed.rect.y0);
        let Some(sheet) = self.tablet_sheet(&notebook, &placed.sheet_id) else { return false };
        let Some(id) = object_at(sheet, lx, ly, 4.0 / cam.zoom) else { return false };
        self.select_object(&notebook, &placed.sheet_id, id);
        true
    }

    /// When the hold timers are next due (a resting pen's shape or arrowhead, the magnifier
    /// moving on, Mitwandern); None when none waits. [`App::tablet_frame`] decides what is due.
    pub fn tablet_due(&self) -> Option<std::time::Instant> {
        let mut due: Option<std::time::Instant> = None;
        let mut at = |t: std::time::Instant| due = Some(due.map_or(t, |d| d.min(t)));
        if let Some(d) = &self.tablet.drawing
            && !d.snapped
            && d.edge == 0
            && d.points.len() >= 5
        {
            at(d.clock.1 + std::time::Duration::from_millis(d.rest.next_due().saturating_sub(d.clock.0) as u64));
        }
        // The snap's pulse: a frame now and then until it has faded.
        if let Some(p) = &self.tablet.pulse {
            at(std::time::Instant::now().min(p.2 + PULSE));
        }
        if let Some(t) = self.tablet.loupe.as_ref().and_then(|l| l.advance_at) {
            at(t);
        }
        if let Some(t) = self.tablet.flow.as_ref().and_then(|f| f.due) {
            at(t);
        }
        due
    }

    /// Whether the hold timers need frames now.
    pub fn tablet_wants_frames(&self) -> bool {
        self.tablet.drawing.as_ref().is_some_and(|d| !d.snapped) || self.tablet.pulse.is_some() || self.tablet.loupe.as_ref().is_some_and(|l| l.advance_at.is_some()) || self.tablet.flow.as_ref().is_some_and(|f| f.due.is_some())
    }
}

/// How long a notebook's change stamp read for [`App::tablet_sheet`] counts as current. Edits
/// from elsewhere merge in the CRDT either way; they show at most this much later.
const STAMP_FRESH: std::time::Duration = std::time::Duration::from_millis(150);

/// A live-ink key for a preview stroke (selection being moved).
/// The time as a file name likes it: 2026-12-08 15-30-12 (local time is not known here: UTC).
fn chrono_stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days since 1970 to a date (Howard Hinnant's civil_from_days).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}-{:02}-{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Today as "2026-12-22" (UTC, as [`chrono_stamp`]).
pub(crate) fn today() -> String {
    chrono_stamp().chars().take(10).collect()
}

/// Where the selection's turning knob is (sheet points): above the middle of its frame.
pub fn knob_at(bounds: &n0te_core::ink::Rect, zoom: f32) -> (f32, f32) {
    ((bounds.x0 + bounds.x1) / 2.0, bounds.y0 - (6.0 + KNOB_PX) / zoom)
}

/// How far above the selection's frame its turning knob sits (px).
pub const KNOB_PX: f32 = 30.0;

/// How far the selection's frame lies outside what it holds (px).
pub const FRAME_PAD_PX: f32 = 6.0;

/// The pen held this long (ms) without moving on a picture, graph or text box selects it.
pub const HOLD_SELECT_MS: u32 = 500;

/// Whether `ids` is one typed text box (its width can be set, see [`Selection::text`]).
pub(crate) fn one_text_box(sheet: &Sheet, ids: &[String]) -> bool {
    matches!(ids, [id] if sheet.text_boxes().iter().any(|t| t.id == *id))
}

/// The typed text box, picture or graph at sheet point (x, y), topmost first (`tol` sheet points
/// around counted in for text boxes).
pub(crate) fn object_at(sheet: &Sheet, x: f32, y: f32, tol: f32) -> Option<String> {
    let texts = sheet.text_boxes();
    if let Some(t) = texts.iter().rev().find(|t| t.turned(sheet.box_height(t)).contains(x, y, tol)) {
        return Some(t.id.clone());
    }
    let images = sheet.images();
    if let Some(i) = images.iter().rev().find(|i| i.turned().contains(x, y, 0.0)) {
        return Some(i.id.clone());
    }
    sheet.plots().iter().rev().find(|p| p.turned().contains(x, y, 0.0)).map(|p| p.id.clone())
}

/// One turned picture, graph, text box or tape selected (no strokes): its own box as it lies
/// (see [`Selection::frame`]).
pub(crate) fn selection_frame_of(sheet: &Sheet, ids: &[String]) -> Option<n0te_core::turn::Turned> {
    let boxes = selection_boxes(sheet, ids);
    n0te_core::turn::selection_frame(&boxes, ids.len().saturating_sub(boxes.len()))
}

/// The selected pictures, graphs, text boxes and tapes as boxes on the page (their outlines
/// follow the pen while the selection moves or turns).
fn selection_boxes(sheet: &Sheet, ids: &[String]) -> Vec<n0te_core::turn::Turned> {
    use n0te_core::turn::{Pivot, Turned};
    let want = |id: &str| ids.iter().any(|i| i == id);
    let mut out: Vec<Turned> = sheet.images().iter().filter(|i| want(&i.id)).map(|i| i.turned()).collect();
    out.extend(sheet.plots().iter().filter(|p| want(&p.id)).map(|p| p.turned()));
    out.extend(sheet.text_boxes().iter().filter(|t| want(&t.id)).map(|t| t.turned(sheet.box_height(t))));
    out.extend(sheet.tapes().iter().filter(|t| want(&t.id)).map(|t| {
        let tp = t.tape;
        let len = tp.length();
        Turned::new((tp.x0 + tp.x1) / 2.0 - len / 2.0, (tp.y0 + tp.y1) / 2.0 - tp.w / 2.0, len, tp.w, (tp.y1 - tp.y0).atan2(tp.x1 - tp.x0), Pivot::Center)
    }));
    out
}

fn hash_id(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish() | 1 << 63
}

impl App {
    /// Pastes the copied strokes in the middle of the active pane's view, on the sheet there.
    fn paste_strokes(&mut self) {
        if let Some((blob, w, h)) = self.tablet.clip_image.clone() {
            return self.paste_image(&blob, w, h);
        }
        if self.tablet.clip.is_empty() {
            return;
        }
        let Screen::Notebook(split) = &self.screen else { return };
        let o = split.active_pane();
        let v = o.camera.view_rect();
        let (cx, cy) = ((v.x0 + v.x1) / 2.0, (v.y0 + v.y1) / 2.0);
        let Some(p) = o.pages.sheet_at(cx, cy).cloned() else { return };
        let nb = o.id.clone();
        let w = self.tablet.clip.iter().flat_map(|(_, pts)| pts.iter().map(|p| p.x)).fold(0.0f32, f32::max);
        let h = self.tablet.clip.iter().flat_map(|(_, pts)| pts.iter().map(|p| p.y)).fold(0.0f32, f32::max);
        let (x0, y0) = (cx - p.rect.x0 - w / 2.0, cy - p.rect.y0 - h / 2.0);
        let items: Vec<(Brush, Vec<InkPoint>)> = self.tablet.clip.iter().map(|(b, pts)| (*b, pts.iter().map(|q| InkPoint { x: q.x + x0, y: q.y + y0, ..*q }).collect())).collect();
        let mut ids = Vec::new();
        self.edit_tracked(&nb, &p.sheet_id, |s| {
            ids = s.add_strokes(&items)?;
            Ok(())
        });
        // (n0te Laptop has no tool to move a selection with.)
        if !ids.is_empty() && crate::mode() == crate::Mode::Tablet {
            if !matches!(self.tablet.tool, Tool::Lasso | Tool::Rect) {
                self.tablet.tool = Tool::Lasso;
            }
            self.tablet.selection = Some(Selection { notebook: nb, sheet: p.sheet_id, ids, bounds: n0te_core::ink::Rect::new(x0, y0, x0 + w, y0 + h), frame: None, text: false });
        }
    }

    /// A cut-out pasted in the middle of the view (a picture on the page there), selected.
    fn paste_image(&mut self, blob: &str, w: f32, h: f32) {
        let Screen::Notebook(split) = &self.screen else { return };
        let o = split.active_pane();
        let v = o.camera.view_rect();
        let (cx, cy) = ((v.x0 + v.x1) / 2.0, (v.y0 + v.y1) / 2.0);
        let Some(p) = o.pages.sheet_at(cx, cy).cloned() else { return };
        let nb = o.id.clone();
        let (x0, y0) = (cx - p.rect.x0 - w / 2.0, cy - p.rect.y0 - h / 2.0);
        let mut id = String::new();
        self.edit_tracked(&nb, &p.sheet_id, |s| {
            id = s.add_image(blob, x0, y0, w, h)?;
            Ok(())
        });
        if !id.is_empty() {
            if !matches!(self.tablet.tool, Tool::Lasso | Tool::Rect) {
                self.tablet.tool = Tool::Lasso;
            }
            self.tablet.selection = Some(Selection { notebook: nb, sheet: p.sheet_id, ids: vec![id], bounds: n0te_core::ink::Rect::new(x0, y0, x0 + w, y0 + h), frame: None, text: false });
        }
    }

    /// Makes a cut-out of `region` (sheet points) of `sheet`, on a worker thread: for n0te's
    /// paste and the system clipboard, or (`to_file`) as a picture in the export folder.
    pub(crate) fn start_snip(&mut self, nb: &str, sheet: &str, region: n0te_core::ink::Rect, to_file: bool) -> Task<Message> {
        let Some((job, words)) = self.snip_job(nb, sheet, region, to_file) else { return Task::none() };
        self.say(crate::i18n::tr(if to_file { "Bild wird erstellt …" } else { "Ausschnitt wird aufgenommen …" }));
        self.tablet.snipping = !to_file;
        self.together.snip_text = words;
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let made = crate::snip::render(job).and_then(|p| {
                let (png, jpeg) = (p.png()?, p.jpeg(93)?);
                Ok(Snipped { png, jpeg, px: (p.pixmap.width(), p.pixmap.height()), rgba: p.rgba(), size: (p.w_pt, p.h_pt) })
            });
            let _ = tx.send(made);
        });
        Task::perform(rx, move |r| Message::Tablet(Msg::Snipped(std::sync::Arc::new(r.unwrap_or_else(|_| Err("abgebrochen".into()))), to_file)))
    }

    /// What a picture of `region` of a sheet is drawn from, and (not `to_file`) the words in it.
    pub(crate) fn snip_job(&mut self, nb: &str, sheet: &str, region: n0te_core::ink::Rect, to_file: bool) -> Option<(crate::snip::Job, String)> {
        let Screen::Notebook(split) = &self.screen else { return None };
        let Some(placed) = split.panes.iter().filter(|o| o.id == nb).find_map(|o| o.pages.pages.iter().find(|p| p.placed.sheet_id == sheet)).map(|p| p.placed.clone()) else { return None };
        let spec = placed.spec.clone();
        // On the page (a board has no edge).
        let r = if placed.is_board() { region } else { n0te_core::ink::Rect::new(region.x0.max(0.0), region.y0.max(0.0), region.x1.min(placed.rect.width()), region.y1.min(placed.rect.height())) };
        if r.is_empty() || r.width() < 4.0 || r.height() < 4.0 {
            return None;
        }
        let pdf = self.pdf.clone();
        let Some(s) = self.tablet_sheet(nb, sheet) else { return None };
        // pkg2 Q: link cards as cards (their edge, picture, words), the lines under things from the web.
        let parts = s.export_parts(placed.rect.width(), crate::settings::web_sources());
        // pkg G: the words in it, for the other devices.
        let words = if to_file { String::new() } else { n0te_core::together::copied_text(&s.search_texts(placed.rect.width()), &Default::default(), Some([r.x0, r.y0, r.x1, r.y1])) };
        let cards: Vec<String> = s.cards().into_iter().map(|c| c.id).collect();
        let mut strokes: Vec<(Vec<InkPoint>, Brush)> = parts.strokes.into_iter().map(|st| (st.points, st.brush)).collect();
        strokes.extend(s.plots().iter().flat_map(n0te_core::plot::render_turned).map(|(b, p)| (p, b)));
        strokes.extend(s.strokes_in(Some(r)).into_iter().map(|st| (st.points, st.brush)));
        let images: Vec<(n0te_core::turn::Turned, String)> = s.images().into_iter().chain(parts.images.into_iter().filter(|i| cards.contains(&i.id))).filter(|i| i.turned().bounds().intersects(&r)).map(|i| (i.turned(), i.blob.clone())).collect();
        let tapes: Vec<([f32; 8], u32)> = s.tapes().iter().map(|t| (t.tape.corners(), t.tape.color)).collect();
        let texts: Vec<crate::snip::TextPiece> = parts
            .texts
            .into_iter()
            .filter(|t| t.turned(t.height()).bounds().intersects(&r))
            .map(|t| crate::snip::TextPiece { x: t.x, y: t.y, w: t.w, size: t.size, angle: t.angle, text: t.text })
            .collect();
        let images: Vec<(n0te_core::turn::Turned, Vec<u8>)> = images.into_iter().filter_map(|(t, b)| self.lib.blob(&b).ok().map(|bytes| (t, bytes))).collect();
        let pdf = match (&spec.pdf, pdf) {
            (Some((blob, page)), Some(pdf)) => Some(crate::snip::PdfPart { pdf, blob: blob.clone(), page: *page, turns: spec.turns, width: spec.width, base: spec.base_height(), bands: spec.bands() }),
            _ => None,
        };
        // The page's paper under it, as the settings say (pkg S: "Ausschnitt" and "Als Bild" each).
        let with_paper = if to_file { self.settings.picture_paper } else { self.settings.snip_paper };
        let paper = (with_paper && pdf.is_none()).then(|| n0te_core::paper::ruling(spec.background, spec.spacing, (!placed.is_board()).then(|| (placed.rect.width(), placed.rect.height())), r));
        let job = crate::snip::Job { region: r, scale: crate::snip::scale_for(r.width(), r.height()), strokes, images, tapes, texts, pdf, paper };
        Some((job, words))
    }

    /// A cut-out arrived: into a file, or onto n0te's clipboard (a picture to paste) and the
    /// system's (other apps), with "Als Bild speichern" in the toast.
    fn snipped(&mut self, r: &Result<Snipped, String>, to_file: bool) -> Task<Message> {
        if !to_file {
            self.tablet.snipping = false;
        }
        let s = match r {
            Ok(s) => s,
            Err(e) => {
                self.tablet.paste_after_snip = false;
                self.say(crate::i18n::trf("Ausschnitt fehlgeschlagen: {}", &[e]));
                return Task::none();
            }
        };
        if to_file {
            self.save_picture(&s.png);
            return Task::none();
        }
        match self.lib.put_blob(&s.jpeg) {
            Ok(blob) => {
                self.tablet.clip_image = Some((blob, s.size.0, s.size.1));
                self.tablet.clip.clear();
            }
            Err(e) => {
                self.say(crate::i18n::trf("Ausschnitt fehlgeschlagen: {}", &[&e]));
                return Task::none();
            }
        }
        // The system clipboard too (not in tests: they never touch the desktop's clipboard).
        let system = self.persist_settings && crate::clip_image::put(&s.png, s.px.0, s.px.1, &s.rgba);
        self.say(crate::i18n::tr(if system { "Ausschnitt in der Zwischenablage · Einfügen setzt ihn auf die Seite" } else { "Ausschnitt kopiert · Einfügen setzt ihn auf die Seite" }));
        self.tablet.snipped = Some(s.png.clone());
        // pkg G: the cut-out on the other devices too.
        let share = crate::together::copied_picture(self, &s.png, s.size.0, s.size.1);
        // "Einfügen" was asked for while it was being made (the hold menu): now it is there.
        if std::mem::take(&mut self.tablet.paste_after_snip) {
            return Task::batch([self.on_tablet(Msg::Paste), share]);
        }
        share
    }

    /// A picture (PNG) into the export folder; the toast says where, "Öffnen" shows it.
    fn save_picture(&mut self, png: &[u8]) {
        let path = crate::app::free_path(&self.export_dir, &format!("n0te {}", chrono_stamp()), "png");
        match n0te_core::store::write_atomic(&path, png) {
            Ok(_) => {
                self.say(crate::i18n::trf("Als Bild gespeichert: {}", &[&path.display()]));
                self.last_export = Some(if cfg!(target_os = "ios") { path.clone() } else { path.parent().map(std::path::Path::to_path_buf).unwrap_or(path) });
            }
            Err(e) => self.say(crate::i18n::trf("Speichern fehlgeschlagen: {}", &[&e])),
        }
    }

    fn fold_group(&mut self, key: PaneKey, node: String) {
        let _ = self.update(Message::Pane(key, Box::new(Message::Fold(node))));
    }
}

fn pane_camera(screen: &Screen, key: PaneKey) -> Option<Camera> {
    match screen {
        Screen::Notebook(s) => s.pane(key).map(|o| o.camera),
        Screen::Library => None,
    }
}
