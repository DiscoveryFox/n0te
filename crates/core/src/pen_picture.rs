//! The pen display in Einstellungen › Stift (r7/Stift7): one display that shows what the real
//! pen is doing — the pen drawn as the design's pen picture ([`PenPicture`]), two words ("taste
//! 1 / radiert", "schreibt / füller blau", "halte ihn / hierher"), and how hard it presses as
//! the display's last row. The geometry and the words are here so the tablet, the laptop and the
//! iPad draw the very same display; the apps paint it.
//!
//! A display is laid out for 374 × 400 (its board); [`scale`] fits another size. The pen lies
//! across it at 128° (tip bottom left, eraser end top right), centred at (196, 158), 300 long.

use crate::look::PenPicture;

/// The board's display size.
pub const W: f32 = 374.0;
pub const H: f32 = 400.0;
/// Where the two words stand (board units): left, bottom of the second line, size, line height.
pub const TEXT_LEFT: f32 = 22.0;
pub const TEXT_BOTTOM: f32 = 34.0;
pub const TEXT_SIZE: f32 = 37.0;
pub const TEXT_LINE: f32 = 38.0;

/// What a dot (or a shape) of the display is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// A dot of the display that is off.
    Off,
    Body,
    /// The lit side of the pen.
    Light,
    /// The side in shadow.
    Shade,
    /// The tip, in the ink's colour.
    Tip,
    /// The eraser end (lit: it is used).
    Cap,
    /// The ring before the eraser end.
    Band,
    /// The buttons (lit: pressed).
    Button1,
    Button2,
    /// The whole pen while no pen is there.
    Dim,
    /// The last rows: lit as far as the pen presses.
    Pressure,
    /// The outlines of the drawn pictures.
    Line,
    /// Materials of the drawn pictures.
    Wood,
    Metal,
    Lacquer,
    LacquerLight,
    Rubber,
}

/// What the display shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    /// The input in use: 0 the tip (or nothing), 1 and 2 the buttons, 3 the eraser end.
    pub active: u8,
    /// No pen there: everything dim.
    pub dim: bool,
    /// 0 … 1.
    pub pressure: f32,
}

/// One dot (dot matrix and pixel pictures): its centre in display px, what it is, lit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub x: f32,
    pub y: f32,
    pub part: Part,
    pub lit: bool,
}

/// How much a display of `w` × `h` px is the board's.
pub fn scale(w: f32, h: f32) -> f32 {
    (w / W).min(h / H).max(0.2)
}

/// The pen's centre in a display of `w` × `h` px (`k` from [`scale`]).
fn centre(w: f32, k: f32) -> (f32, f32) {
    (w / 2.0 + 9.0 * k, 158.0 * k)
}

const ANGLE: f32 = 128.0;
/// Half the pen's length, half its width (board units).
const L: f32 = 150.0;
const HW: f32 = 25.0;

/// Display px → the pen's own frame (x along it towards the tip, y across).
fn local(px: f32, py: f32, c: (f32, f32), k: f32) -> (f32, f32) {
    let a = ANGLE.to_radians();
    let (dx, dy) = ((px - c.0) / k, (py - c.1) / k);
    (dx * a.cos() + dy * a.sin(), -dx * a.sin() + dy * a.cos())
}

/// The pen's own frame → display px.
fn screen(x: f32, y: f32, c: (f32, f32), k: f32) -> (f32, f32) {
    let a = ANGLE.to_radians();
    (c.0 + (x * a.cos() - y * a.sin()) * k, c.1 + (x * a.sin() + y * a.cos()) * k)
}

/// The display as dots on an 8-unit grid (the dot-matrix and pixel pictures): every dot of the
/// display, the pen in its parts, the last two rows the pressure. Also the grid's step in px.
pub fn dots(w: f32, h: f32, st: State) -> (f32, Vec<Dot>) {
    let k = scale(w, h);
    let step = 8.0 * k;
    let c = centre(w, k);
    let cols = (w / step).floor().max(1.0) as usize;
    let lit_cols = (cols as f32 * st.pressure.clamp(0.0, 1.0)).round() as usize;
    let mut out = Vec::new();
    let mut gy = 7.0 * k;
    while gy < h - 4.0 * k {
        for i in 0..cols {
            let gx = 7.0 * k + i as f32 * step;
            let (x, y) = local(gx, gy, c, k);
            let mut part = Part::Off;
            let mut lit = false;
            let hw = if x < L - 46.0 { HW } else { HW * (L + 4.0 - x) / 50.0 };
            if (-L..=L + 2.0).contains(&x) && y.abs() <= hw {
                part = if x > L - 16.0 {
                    Part::Tip
                } else if x < -L + 24.0 {
                    Part::Cap
                } else if y > 12.0 {
                    Part::Shade
                } else if y < -10.0 {
                    Part::Light
                } else {
                    Part::Body
                };
                if (-L + 24.0..-L + 32.0).contains(&x) {
                    part = Part::Band;
                }
                if part == Part::Cap && st.active == 3 {
                    lit = true;
                }
            }
            if (14.0..=36.0).contains(&y) {
                if (34.0..=78.0).contains(&x) {
                    part = Part::Button1;
                    lit = st.active == 1;
                } else if (-26.0..=18.0).contains(&x) {
                    part = Part::Button2;
                    lit = st.active == 2;
                }
            }
            if st.dim && part != Part::Off {
                part = Part::Dim;
                lit = false;
            }
            if gy > h - 22.0 * k {
                part = Part::Pressure;
                lit = i < lit_cols;
            }
            out.push(Dot { x: gx, y: gy, part, lit });
        }
        gy += step;
    }
    (step, out)
}

/// A drawn shape of the plain, pencil and brush pictures, in display px.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub part: Part,
    pub lit: bool,
    pub pts: Vec<(f32, f32)>,
    /// Filled (else only its line).
    pub fill: bool,
}

/// The pen as a drawing (pictures `Plain`, `Pencil`, `Brush`; the dotted ones are [`dots`]),
/// back to front, in display px. The pressure is a line along the bottom ([`pressure_bar`]).
pub fn shapes(picture: PenPicture, w: f32, h: f32, st: State) -> Vec<Shape> {
    let k = scale(w, h);
    let c = centre(w, k);
    let poly = |part: Part, lit: bool, fill: bool, pts: &[(f32, f32)]| Shape { part: if st.dim && part != Part::Line { Part::Dim } else { part }, lit: lit && !st.dim, pts: pts.iter().map(|&(x, y)| screen(x, y, c, k)).collect(), fill };
    let rect = |x0: f32, x1: f32, y0: f32, y1: f32| [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let mut v = Vec::new();
    // The buttons: marks on the side that faces down (lit while pressed).
    let buttons = |v: &mut Vec<Shape>, y0: f32, y1: f32, always: bool| {
        if always || st.active == 1 {
            v.push(poly(Part::Button1, st.active == 1, true, &rect(34.0, 78.0, y0, y1)));
        }
        if always || st.active == 2 {
            v.push(poly(Part::Button2, st.active == 2, true, &rect(-26.0, 18.0, y0, y1)));
        }
    };
    match picture {
        PenPicture::Pencil => {
            v.push(poly(Part::Rubber, st.active == 3, true, &rect(-166.0, -150.0, -12.0, 12.0)));
            v.push(poly(Part::Metal, false, true, &rect(-152.0, -138.0, -14.0, 14.0)));
            v.push(poly(Part::Lacquer, false, true, &rect(-138.0, 96.0, -14.0, 14.0)));
            v.push(poly(Part::LacquerLight, false, true, &rect(-138.0, 96.0, -14.0, -5.0)));
            v.push(poly(Part::Wood, false, true, &[(96.0, -14.0), (134.0, -4.5), (134.0, 4.5), (96.0, 14.0)]));
            v.push(poly(Part::Tip, false, true, &[(134.0, -4.5), (151.0, 0.0), (134.0, 4.5)]));
            for s in [rect(-166.0, -150.0, -12.0, 12.0).to_vec(), rect(-152.0, 96.0, -14.0, 14.0).to_vec(), vec![(96.0, -14.0), (151.0, 0.0), (96.0, 14.0)]] {
                v.push(poly(Part::Line, false, false, &s));
            }
            v.push(poly(Part::Line, false, false, &[(-138.0, 5.0), (96.0, 5.0)]));
            buttons(&mut v, 15.0, 21.0, false);
        }
        PenPicture::Brush => {
            v.push(poly(Part::Wood, false, true, &[(-162.0, -6.0), (40.0, -9.0), (40.0, 9.0), (-162.0, 6.0)]));
            v.push(poly(Part::Cap, st.active == 3, true, &rect(-166.0, -156.0, -6.0, 6.0)));
            v.push(poly(Part::Metal, false, true, &rect(40.0, 76.0, -10.0, 10.0)));
            v.push(poly(Part::Tip, false, true, &[(76.0, -10.0), (118.0, -12.5), (152.0, 0.0), (118.0, 12.5), (76.0, 10.0)]));
            buttons(&mut v, 10.0, 16.0, false);
        }
        // Plain (and the dotted pictures drawn without dots): an engraving of a fountain pen.
        _ => {
            v.push(poly(Part::Cap, st.active == 3, true, &rect(-160.0, -150.0, -12.0, 12.0)));
            v.push(poly(Part::Line, false, false, &rect(-160.0, -150.0, -12.0, 12.0)));
            v.push(poly(Part::Line, false, false, &rect(-150.0, 100.0, -14.0, 14.0)));
            v.push(poly(Part::Line, false, false, &[(-122.0, -14.0), (-122.0, 14.0)]));
            // Hatching on the shaded side.
            for y in [6.0, 9.0, 12.0] {
                v.push(poly(Part::Line, false, false, &[(-140.0, y), (96.0, y)]));
            }
            v.push(poly(Part::Line, false, false, &[(100.0, -14.0), (151.0, 0.0), (100.0, 14.0)]));
            v.push(poly(Part::Tip, false, false, &[(112.0, 0.0), (146.0, 0.0)]));
            buttons(&mut v, 14.0, 21.0, true);
        }
    }
    v
}

/// The pressure as a line along the bottom of a drawn picture: from, to (display px).
pub fn pressure_bar(w: f32, h: f32, pressure: f32) -> ((f32, f32), (f32, f32)) {
    let k = scale(w, h);
    let (x0, x1) = (TEXT_LEFT * k, w - TEXT_LEFT * k);
    let y = h - 10.0 * k;
    ((x0, y), (x0 + (x1 - x0) * pressure.clamp(0.0, 1.0), y))
}

/// The display's colours for a design (0xRRGGBB): from its surface, background, text and accent
/// and the ink the page writes with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tones {
    pub ground: u32,
    text: u32,
    accent: u32,
    ink: u32,
    plain: bool,
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * t).round().clamp(0.0, 255.0) as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

impl Tones {
    /// `drawn`: a drawn picture (its ground is the surface; a dotted display is darker).
    pub fn new(dark: bool, surface: u32, background: u32, text: u32, accent: u32, ink: u32, drawn: bool) -> Tones {
        let ground = if drawn { surface } else if dark { mix(surface, 0x000000, 0.5) } else { mix(surface, background, 0.5) };
        Tones { ground, text, accent, ink, plain: drawn }
    }

    /// The colour of `part` (`lit`: pressed, used, pressing).
    pub fn of(&self, part: Part, lit: bool) -> u32 {
        let t = |f: f32| mix(self.ground, self.text, f);
        match part {
            Part::Off => t(0.07),
            Part::Body => t(0.75),
            Part::Light => self.text,
            Part::Shade => t(0.36),
            Part::Tip => self.ink,
            Part::Cap if lit => self.accent,
            Part::Cap => t(0.56),
            Part::Band => t(0.2),
            Part::Button1 | Part::Button2 if lit => self.accent,
            Part::Button1 | Part::Button2 => t(if self.plain { 0.75 } else { 0.48 }),
            Part::Dim => t(0.13),
            Part::Pressure if lit => self.text,
            Part::Pressure => t(0.1),
            Part::Line => t(0.85),
            Part::Wood => 0xD9A066,
            Part::Metal => 0xA9A9B2,
            Part::Lacquer => 0xF2C230,
            Part::LacquerLight => 0xF8DA72,
            Part::Rubber if lit => self.accent,
            Part::Rubber => 0xE9A3AE,
        }
    }
}

/// What the pen is doing, for the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing<'a> {
    /// No pen seen yet (or it went away).
    Waiting,
    /// Over the screen, not touching.
    Hovering,
    /// Writing with its tip.
    Writing,
    /// Button 1 or 2 (or 3: the eraser end) used, doing `action` ("erase", "mark", "select",
    /// "laser", "none").
    Input(u8, &'a str),
    /// A finger (which writes, or moves the page).
    Finger(bool),
    /// The mouse (where there is no pen).
    Mouse,
}

/// The display's two words (in sentence case: the apps write them in the design's heading case)
/// and whether the second is the accent's (a button doing something).
pub fn words(d: Doing<'_>, en: bool) -> (String, String, bool) {
    let verb = |a: &str| -> &'static str {
        match (a, en) {
            ("erase", false) => "radiert",
            ("erase", true) => "erases",
            ("mark", false) => "markiert",
            ("mark", true) => "marks",
            ("select", false) => "wählt aus",
            ("select", true) => "selects",
            ("laser", false) => "zeigt",
            ("laser", true) => "points",
            (_, false) => "schreibt",
            (_, true) => "writes",
        }
    };
    let (a, b, red): (String, String, bool) = match (d, en) {
        (Doing::Waiting, false) => ("Halte ihn".into(), "hierher".into(), false),
        (Doing::Waiting, true) => ("Hold it".into(), "here".into(), false),
        (Doing::Hovering, false) => ("Stift da".into(), "schwebt".into(), false),
        (Doing::Hovering, true) => ("Pen here".into(), "hovering".into(), false),
        (Doing::Writing, false) => ("Schreibt".into(), "Füller blau".into(), false),
        (Doing::Writing, true) => ("Writing".into(), "fountain blue".into(), false),
        (Doing::Input(3, a), false) => ("Radierer".into(), verb(a).into(), a != "none"),
        (Doing::Input(3, a), true) => ("Eraser".into(), verb(a).into(), a != "none"),
        (Doing::Input(n, a), false) => (format!("Taste {n}"), verb(a).into(), a != "none"),
        (Doing::Input(n, a), true) => (format!("Button {n}"), verb(a).into(), a != "none"),
        (Doing::Finger(draws), false) => ("Finger".into(), if draws { "schreibt" } else { "verschiebt" }.into(), false),
        (Doing::Finger(draws), true) => ("Finger".into(), if draws { "writes" } else { "moves" }.into(), false),
        (Doing::Mouse, false) => ("Maus".into(), "schreibt".into(), false),
        (Doing::Mouse, true) => ("Mouse".into(), "writes".into(), false),
    };
    (a, b, red)
}

/// Whether a picture is drawn in dots (dot matrix, pixels) or as a drawing.
pub fn dotted(p: PenPicture) -> bool {
    matches!(p, PenPicture::Dots | PenPicture::Pixel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(d: &[Dot], part: Part) -> Vec<&Dot> {
        d.iter().filter(|x| x.part == part).collect()
    }

    #[test]
    fn the_board_display_dot_for_dot() {
        let (step, d) = dots(W, H, State { active: 1, dim: false, pressure: 0.3 });
        assert_eq!(step, 8.0);
        assert_eq!(d.len(), 46 * 49, "46 columns, 49 rows");
        // The tip is at the bottom left, the eraser end at the top right.
        let tip = at(&d, Part::Tip);
        let cap = at(&d, Part::Cap);
        assert!(!tip.is_empty() && !cap.is_empty());
        let mean = |v: &[&Dot]| (v.iter().map(|d| d.x).sum::<f32>() / v.len() as f32, v.iter().map(|d| d.y).sum::<f32>() / v.len() as f32);
        let (tx, ty) = mean(&tip);
        let (cx, cy) = mean(&cap);
        assert!(tx < cx && ty > cy, "tip ({tx}, {ty}) bottom left of the cap ({cx}, {cy})");
        // Button 1 is lit, button 2 not.
        assert!(at(&d, Part::Button1).iter().all(|d| d.lit) && !at(&d, Part::Button1).is_empty());
        assert!(at(&d, Part::Button2).iter().all(|d| !d.lit) && !at(&d, Part::Button2).is_empty());
        // The last two rows are the pressure, lit for 30 %.
        let p = at(&d, Part::Pressure);
        assert_eq!(p.len(), 2 * 46);
        assert_eq!(p.iter().filter(|d| d.lit).count(), 2 * 14);
        assert!(p.iter().all(|d| d.y > H - 22.0));
        // Nothing of the pen in the words' corner (bottom left, above the pressure).
        assert!(d.iter().filter(|d| d.x < 200.0 && d.y > 290.0 && d.y < 370.0).all(|d| d.part == Part::Off));
    }

    #[test]
    fn no_pen_dims_everything_and_a_smaller_display_scales() {
        let (_, d) = dots(W, H, State { active: 0, dim: true, pressure: 0.0 });
        assert!(d.iter().all(|d| matches!(d.part, Part::Off | Part::Dim | Part::Pressure)));
        assert!(d.iter().all(|d| !d.lit));
        let (step, small) = dots(W / 2.0, H / 2.0, State { active: 3, dim: false, pressure: 1.0 });
        assert_eq!(step, 4.0);
        assert!(at(&small, Part::Cap).iter().all(|d| d.lit), "the eraser end in use");
        assert!(at(&small, Part::Pressure).iter().all(|d| d.lit));
    }

    #[test]
    fn drawn_pictures_lie_where_the_dots_do() {
        for pic in [PenPicture::Plain, PenPicture::Pencil, PenPicture::Brush] {
            let s = shapes(pic, W, H, State { active: 1, dim: false, pressure: 0.5 });
            let tip = s.iter().find(|s| s.part == Part::Tip).expect("a tip");
            let (x, y) = tip.pts[0];
            assert!(x < 187.0 && y > 158.0, "{pic:?}: tip bottom left ({x}, {y})");
            assert!(s.iter().any(|s| s.part == Part::Button1 && s.lit), "{pic:?}: button 1 pressed");
            for sh in &s {
                for &(x, y) in &sh.pts {
                    assert!((0.0..=W).contains(&x) && (0.0..=H).contains(&y), "{pic:?} inside the display: ({x}, {y})");
                }
            }
        }
        let ((x0, y), (x1, _)) = pressure_bar(W, H, 0.5);
        assert!(x0 < x1 && y > H - 20.0);
    }

    #[test]
    fn tones_follow_the_design() {
        // Nothing: the board's colours.
        let t = Tones::new(true, 0x141416, 0x000000, 0xF2F2F4, 0xD71921, 0x1E5BD8, false);
        assert_eq!(t.ground, 0x0A0A0B);
        assert_eq!(t.of(Part::Light, false), 0xF2F2F4);
        assert_eq!(t.of(Part::Button1, true), 0xD71921);
        assert_eq!(t.of(Part::Tip, false), 0x1E5BD8);
        let off = t.of(Part::Off, false);
        assert!((off & 0xFF) > 0x0B && (off & 0xFF) < 0x30, "dark dots: {off:06x}");
        // A light design: dark dots on a light ground.
        let l = Tones::new(false, 0xF4EEDF, 0xFBF7EE, 0x2B2620, 0xB5532A, 0x1E5BD8, false);
        assert!((l.of(Part::Body, false) & 0xFF) < (l.ground & 0xFF));
    }

    #[test]
    fn the_words_say_what_the_pen_does() {
        assert_eq!(words(Doing::Input(1, "erase"), false), ("Taste 1".into(), "radiert".into(), true));
        assert_eq!(words(Doing::Writing, false).1, "Füller blau");
        assert_eq!(words(Doing::Waiting, false), ("Halte ihn".into(), "hierher".into(), false));
        assert_eq!(words(Doing::Input(3, "erase"), true), ("Eraser".into(), "erases".into(), true));
        assert_eq!(words(Doing::Input(2, "none"), false), ("Taste 2".into(), "schreibt".into(), false));
        assert!(dotted(PenPicture::Dots) && dotted(PenPicture::Pixel) && !dotted(PenPicture::Brush));
    }
}
