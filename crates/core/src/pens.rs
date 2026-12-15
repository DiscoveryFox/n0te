//! Pens as the tablet app offers them: pen types, colour palettes, width presets, the marker,
//! and the fountain pen's character (speed, nib, taper) baked into the samples' pressure as
//! they are written. Shared by every app that writes ink (the Android app has the same rules
//! in Kotlin: N0te.kt `PenType`/`Tools`, Settings.kt `Palettes`, Fountain.kt), so a stroke
//! looks the same whoever wrote it.

use crate::ink::{Brush, InkPoint, KIND_MARKER, KIND_PEN, KIND_PENCIL};

/// Pen types: how width follows pressure, how opaque the ink is, how it is drawn (kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PenType {
    /// Füller: the line follows the pressure (and speed, nib, taper; see [`Fountain`]).
    Fountain,
    /// Kugelschreiber: an even line.
    Ballpoint,
    /// Bleistift: graphite, soft at the edge, darker with pressure.
    Pencil,
    /// Pinsel: strongly pressure dependent.
    Brush,
}

impl PenType {
    pub const ALL: [PenType; 4] = [PenType::Fountain, PenType::Ballpoint, PenType::Pencil, PenType::Brush];

    /// Width factor on the chosen width preset.
    pub fn width_mul(self) -> f32 {
        match self {
            PenType::Fountain => 1.0,
            PenType::Ballpoint => 0.8,
            PenType::Pencil => 1.25,
            PenType::Brush => 1.8,
        }
    }
    /// How much pressure changes the width (the fountain pen's comes from its options).
    pub fn thinning(self) -> f32 {
        match self {
            PenType::Fountain => 0.65,
            PenType::Ballpoint => 0.12,
            PenType::Pencil => 0.2,
            PenType::Brush => 0.95,
        }
    }
    /// Ink opacity 0..=255 (the pencil's comes from the pencil settings).
    pub fn alpha(self) -> u8 {
        match self {
            PenType::Pencil => 0xF0,
            _ => 0xFF,
        }
    }
    pub fn kind(self) -> u8 {
        match self {
            PenType::Pencil => KIND_PENCIL,
            _ => KIND_PEN,
        }
    }
    /// Stable name for settings files.
    pub fn key(self) -> &'static str {
        match self {
            PenType::Fountain => "FOUNTAIN",
            PenType::Ballpoint => "BALLPOINT",
            PenType::Pencil => "PENCIL",
            PenType::Brush => "BRUSH",
        }
    }
    pub fn from_key(s: &str) -> Option<PenType> {
        PenType::ALL.into_iter().find(|p| p.key() == s)
    }
}

/// Width presets in page points (the toolbar's four).
pub const WIDTHS: [f32; 4] = [1.2, 2.0, 3.2, 5.0];
/// Range a width preset can be set to: from a hairline of 0.05 mm (tiny writing) to 5 mm.
pub const MIN_WIDTH: f32 = 0.15;
pub const MAX_WIDTH: f32 = 14.0;

/// Where width `w` sits on the width slider (0..1, logarithmic: the thin widths, where a tenth
/// of a millimetre matters, get as much room as the thick ones).
pub fn width_to_slider(w: f32) -> f32 {
    ((w.clamp(MIN_WIDTH, MAX_WIDTH) / MIN_WIDTH).ln() / (MAX_WIDTH / MIN_WIDTH).ln()).clamp(0.0, 1.0)
}

/// The width at slider position `t` (0..1), the inverse of [`width_to_slider`].
pub fn slider_to_width(t: f32) -> f32 {
    (MIN_WIDTH * (MAX_WIDTH / MIN_WIDTH).powf(t.clamp(0.0, 1.0))).clamp(MIN_WIDTH, MAX_WIDTH)
}
/// The marker: this much wider than the width preset, this opaque.
pub const MARKER_WIDTH_MUL: f32 = 5.0;
pub const MARKER_ALPHA: u8 = 0x66;
/// Default pencil opacity (settings: 0..1; never below 40/255).
pub const PENCIL_OPACITY: f32 = 0.85;

/// Colour palettes (six colours each, 0xAARRGGBB), with their names.
pub const PALETTE_NAMES: [&str; 6] = ["Standard", "Pastell", "Neon", "Erde", "Grau", "Textmarker"];
pub const PALETTES: [[u32; 6]; 6] = [
    [0xFF111111, 0xFF1E5BD8, 0xFFD71921, 0xFF138A47, 0xFFE08A00, 0xFF7B3FD0],
    [0xFF6B7FD7, 0xFF8FC1E3, 0xFFF2A2B1, 0xFF9ED9A0, 0xFFF6D186, 0xFFC3A6E8],
    [0xFF00E5FF, 0xFFFF2D95, 0xFF39FF14, 0xFFFFEA00, 0xFFFF6B00, 0xFFB026FF],
    [0xFF5B3A29, 0xFF8C6239, 0xFFA3B18A, 0xFF588157, 0xFFBC6C25, 0xFF3A5A40],
    [0xFF000000, 0xFF333333, 0xFF555555, 0xFF777777, 0xFF999999, 0xFFBBBBBB],
    [0xFFFFE600, 0xFF7CFC00, 0xFF00E1FF, 0xFFFF6EC7, 0xFFFFA500, 0xFFB388FF],
];

/// The marker's own palettes (highlighter colours: it draws see-through, so light, bright
/// colours), with their names; and its own four widths (it draws [`MARKER_WIDTH_MUL`] times as
/// wide: 7, 10, 15 and 22 points).
pub const MARKER_PALETTE_NAMES: [&str; 3] = ["Leuchtfarben", "Sanft", "Kräftig"];
pub const MARKER_PALETTES: [[u32; 6]; 3] = [
    [0xFFFFE600, 0xFF7CFC00, 0xFF00E1FF, 0xFFFF6EC7, 0xFFFFA500, 0xFFB388FF],
    [0xFFFFF176, 0xFFC5E1A5, 0xFFB3E5FC, 0xFFF8BBD0, 0xFFFFCC80, 0xFFD1C4E9],
    [0xFFFFC400, 0xFF00C853, 0xFF2979FF, 0xFFFF1744, 0xFFFF6D00, 0xFFD500F9],
];
pub const MARKER_WIDTHS: [f32; 4] = [1.4, 2.0, 3.0, 4.4];

/// The colour menu's presets (as on the tablet): greys, blues, greens, reds, yellows, violets.
pub const PRESETS: [u32; 18] = [
    0xFF111111, 0xFF4A4A4F, 0xFF8A8A92, 0xFF1E5BD8, 0xFF2F7DF6, 0xFF0AA4B8, 0xFF138A47, 0xFF34B36B, 0xFF8CBF26, 0xFFD71921, 0xFFF0483E, 0xFFE0408A, 0xFFE08A00, 0xFFF5B400, 0xFFFFD60A, 0xFF7B3FD0, 0xFFA066F0, 0xFF8B5A2B,
];

/// A colour (0xAARRGGBB, alpha ignored) as hue (0..360), saturation and brightness (0..1), as
/// the colour menu's picker has it.
pub fn to_hsv(argb: u32) -> (f32, f32, f32) {
    let [r, g, b] = [(argb >> 16) & 0xFF, (argb >> 8) & 0xFF, argb & 0xFF].map(|c| c as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max <= 0.0 { 0.0 } else { d / max }, max)
}

/// The colour (0xFFRRGGBB) of hue `h` (degrees), saturation `s` and brightness `v` (0..1).
pub fn from_hsv(h: f32, s: f32, v: f32) -> u32 {
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let h = if h.is_finite() { h.rem_euclid(360.0) } else { 0.0 };
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let byte = |f: f32| (((f + m) * 255.0).round().clamp(0.0, 255.0)) as u32;
    0xFF00_0000 | (byte(r) << 16) | (byte(g) << 8) | byte(b)
}

/// How a favourite pen is shown in the bar: the short line it draws on a 24 × 24 square, in
/// pieces (x0, y0, x1, y1, width), and how opaque. The fountain pen and the brush swell in the
/// middle and taper, the ballpoint is even, the pencil lighter and grainy (broken), the marker a
/// flat level band; the line is dashed, dotted or dash-dot as the pen's is.
#[derive(Debug, Clone, PartialEq)]
pub struct FavouriteLine {
    pub segments: Vec<(f32, f32, f32, f32, f32)>,
    pub alpha: f32,
}

pub fn favourite_line(marker: bool, pen: PenType, width: f32, dash: u8) -> FavouriteLine {
    let w = if width.is_finite() { width } else { 2.0 };
    if marker {
        // A level band, as wide as the marker is (within the square).
        let h = (3.0 + w * 1.6).clamp(4.0, 11.0);
        return FavouriteLine { segments: vec![(3.0, 12.0, 21.0, 12.0, h)], alpha: 0.55 };
    }
    let base = (0.9 + w * 0.9).clamp(1.0, 7.0);
    // A gentle S from bottom left to top right, in short pieces.
    let n = 24;
    let at = |t: f32| (3.0 + 18.0 * t, 19.0 - 14.0 * t + 3.2 * (t * std::f32::consts::TAU).sin());
    let along = |t: f32| match pen {
        PenType::Fountain => 0.55 + 0.75 * (t * std::f32::consts::PI).sin(),
        PenType::Brush => 0.25 + 1.2 * (t * std::f32::consts::PI).sin(),
        _ => 1.0,
    };
    // Which pieces are drawn: the line's pattern (dashes 4 pieces on 3 off, dots 1 on 2 off,
    // dash-dot), the pencil's grain (every fifth piece left out).
    let drawn = |k: usize| match if pen == PenType::Pencil { 0 } else { dash } {
        1 => k % 7 < 4,
        2 => k.is_multiple_of(3),
        3 => matches!(k % 9, 0..=3 | 6),
        _ => pen != PenType::Pencil || k % 5 != 4,
    };
    let dotted = dash == 2 && pen != PenType::Pencil;
    let segments = (0..n)
        .filter(|&k| drawn(k))
        .map(|k| {
            let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
            let (a, b) = (at(t0), if dotted { at(t0 + 0.001) } else { at(t1) });
            (a.0, a.1, b.0, b.1, (base * along((t0 + t1) / 2.0)).max(0.8))
        })
        .collect();
    FavouriteLine { segments, alpha: if pen == PenType::Pencil { 0.7 } else { 1.0 } }
}

/// One tool's inks as the bar offers them (the pen's, the marker's): its palettes (six colours
/// each, every one can be changed), its four widths, and the colour and width in use. A
/// favourite's colour or width that no slot holds is in use as `free` / `free_width`.
#[derive(Debug, Clone, PartialEq)]
pub struct InkSet {
    pub marker: bool,
    pub palettes: Vec<[u32; 6]>,
    pub palette: usize,
    pub color: usize,
    pub widths: [f32; 4],
    pub width: usize,
    pub free: Option<u32>,
    pub free_width: Option<f32>,
}

impl InkSet {
    /// The pen's: the six named palettes, black, the second width.
    pub fn pen() -> InkSet {
        InkSet { marker: false, palettes: PALETTES.to_vec(), palette: 0, color: 0, widths: WIDTHS, width: 1, free: None, free_width: None }
    }
    /// The marker's: highlighter colours, yellow, the second width.
    pub fn marker() -> InkSet {
        InkSet { marker: true, palettes: MARKER_PALETTES.to_vec(), palette: 0, color: 0, widths: MARKER_WIDTHS, width: 1, free: None, free_width: None }
    }
    /// The palettes' names.
    pub fn names(&self) -> &'static [&'static str] {
        if self.marker { &MARKER_PALETTE_NAMES } else { &PALETTE_NAMES }
    }
    /// The palettes as they come (what "Palette zurücksetzen" goes back to).
    pub fn defaults(&self) -> &'static [[u32; 6]] {
        if self.marker { &MARKER_PALETTES } else { &PALETTES }
    }
    /// The palette shown.
    pub fn colors(&self) -> [u32; 6] {
        self.palettes[self.palette % self.palettes.len()]
    }
    /// Colour slot `i` of the palette shown (0xAARRGGBB).
    pub fn slot(&self, i: usize) -> u32 {
        self.colors()[i % 6] | 0xFF00_0000
    }
    /// The colour in use.
    pub fn ink(&self) -> u32 {
        self.free.unwrap_or_else(|| self.slot(self.color)) | 0xFF00_0000
    }
    /// The width in use (the width preset's, or a favourite's own).
    pub fn width_now(&self) -> f32 {
        self.free_width.unwrap_or(self.widths[self.width % 4])
    }
    /// Picks colour slot `i` (a favourite's own colour lets go).
    pub fn pick(&mut self, i: usize) {
        self.color = i % 6;
        self.free = None;
    }
    /// Picks width slot `i`.
    pub fn pick_width(&mut self, i: usize) {
        self.width = i % 4;
        self.free_width = None;
    }
    /// The palette `d` steps on (back for negative), round and round.
    pub fn turn(&mut self, d: i32) {
        let n = self.palettes.len() as i32;
        self.palette = (self.palette as i32 + d).rem_euclid(n) as usize;
    }
    /// Shows palette `i`.
    pub fn show(&mut self, i: usize) {
        self.palette = i % self.palettes.len();
    }
    /// Colour slot `i` of the palette shown set to `argb` (and picked).
    pub fn set_slot(&mut self, i: usize, argb: u32) {
        let p = self.palette % self.palettes.len();
        self.palettes[p][i % 6] = argb | 0xFF00_0000;
        self.pick(i);
    }
    /// The palette shown back as it comes.
    pub fn reset_palette(&mut self) {
        let p = self.palette % self.palettes.len();
        if let Some(d) = self.defaults().get(p) {
            self.palettes[p] = *d;
        }
    }
    /// Uses colour `argb`: the slot that holds it (in the palette shown first, else another
    /// palette, which is then shown), else as a colour of its own.
    pub fn use_ink(&mut self, argb: u32) {
        let c = argb | 0xFF00_0000;
        let here = self.palette % self.palettes.len();
        let found = std::iter::once(here).chain((0..self.palettes.len()).filter(|&p| p != here)).find_map(|p| self.palettes[p].iter().position(|&x| x | 0xFF00_0000 == c).map(|i| (p, i)));
        match found {
            Some((p, i)) => {
                self.palette = p;
                self.pick(i);
            }
            None => self.free = Some(c),
        }
    }
    /// Uses width `w`: the preset that has it, else as a width of its own.
    pub fn use_width(&mut self, w: f32) {
        match self.widths.iter().position(|x| (x - w).abs() < 0.01) {
            Some(i) => self.pick_width(i),
            None => self.free_width = Some(w.clamp(MIN_WIDTH, MAX_WIDTH)),
        }
    }
    /// The palettes' colours as kept in a settings file: palettes separated by ';', colours by
    /// ',' (RRGGBB hex).
    pub fn colors_text(&self) -> String {
        self.palettes.iter().map(|p| p.iter().map(|c| format!("{:06X}", c & 0x00FF_FFFF)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(";")
    }
    /// Takes the colours of [`colors_text`](Self::colors_text) back (what doesn't read stays as it was).
    pub fn read_colors(&mut self, text: &str) {
        for (p, pal) in text.split(';').enumerate().take(self.palettes.len()) {
            for (i, c) in pal.split(',').enumerate().take(6) {
                if let Ok(v) = u32::from_str_radix(c.trim().trim_start_matches('#'), 16)
                    && v <= 0x00FF_FFFF
                {
                    self.palettes[p][i] = v | 0xFF00_0000;
                }
            }
        }
    }
}

/// The ink opacity a pen type writes with (`pencil_opacity`: the pencil setting, 0..1).
pub fn ink_alpha(pen: PenType, pencil_opacity: f32) -> u8 {
    if pen.kind() == KIND_PENCIL { (pencil_opacity * 255.0).clamp(40.0, 255.0) as u8 } else { pen.alpha() }
}

/// The brush for writing with `pen` in `color` (alpha ignored) at width preset `width`.
pub fn pen_brush(pen: PenType, color: u32, width: f32, fountain: &FountainOptions, pencil_opacity: f32) -> Brush {
    let thinning = if pen == PenType::Fountain { fountain.thinning() } else { pen.thinning() };
    Brush { width: width * pen.width_mul(), thinning, color: (color & 0x00FF_FFFF) | ((ink_alpha(pen, pencil_opacity) as u32) << 24), kind: pen.kind() }
}

/// The marker's brush (see-through, wide, no pressure).
pub fn marker_brush(color: u32, width: f32) -> Brush {
    Brush { width: width * MARKER_WIDTH_MUL, thinning: 0.0, color: (color & 0x00FF_FFFF) | ((MARKER_ALPHA as u32) << 24), kind: KIND_MARKER }
}

/// The fountain pen's nib.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nib {
    Round,
    /// Oblique, 45°.
    Oblique,
    /// Broad / italic, 30°.
    Flat,
}

impl Nib {
    pub fn key(self) -> &'static str {
        match self {
            Nib::Round => "round",
            Nib::Oblique => "oblique",
            Nib::Flat => "flat",
        }
    }
    pub fn from_key(s: &str) -> Nib {
        match s {
            "oblique" => Nib::Oblique,
            "flat" => Nib::Flat,
            _ => Nib::Round,
        }
    }
}

/// The fountain pen's options (the pen menu).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FountainOptions {
    /// How much pressure changes the width (the brush's thinning), 0..1.
    pub sensitivity: f32,
    /// How much a quick stroke thins the line, 0..1.
    pub speed: f32,
    pub nib: Nib,
    /// Strokes start and lift off thin.
    pub taper: bool,
}

impl Default for FountainOptions {
    fn default() -> Self {
        FountainOptions { sensitivity: 0.65, speed: 0.5, nib: Nib::Round, taper: true }
    }
}

impl FountainOptions {
    /// The brush's thinning: a shaped nib needs the full range of pressure to show its angle.
    pub fn thinning(&self) -> f32 {
        if self.nib == Nib::Round { self.sensitivity } else { self.sensitivity.max(0.9) }
    }
}

const TAPER_START: f32 = 5.0;
const TAPER_END: f32 = 7.0;

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The fountain pen running over one stroke: [`Fountain::pressure`] for each new sample,
/// [`Fountain::taper_end`] at pen-up.
#[derive(Debug, Clone)]
pub struct Fountain {
    pub options: FountainOptions,
    n: u32,
    last: (f32, f32, f32),
    length: f32,
    speed: f32,
    dir: (f32, f32),
}

impl Fountain {
    pub fn new(options: FountainOptions) -> Self {
        Fountain { options, n: 0, last: (0.0, 0.0, 0.0), length: 0.0, speed: 0.0, dir: (1.0, 0.0) }
    }

    /// The pressure to store for a new sample at (x, y) page points, pen pressure `p`, time `t` ms.
    pub fn pressure(&mut self, x: f32, y: f32, p: f32, t: f32) -> f32 {
        let o = self.options;
        let mut f = 1.0f32;
        if self.n > 0 {
            let (dx, dy) = (x - self.last.0, y - self.last.1);
            let d = dx.hypot(dy);
            self.length += d;
            let dt = (t - self.last.2).max(1.0);
            self.speed = self.speed * 0.7 + (d / dt) * 0.3;
            if d > 0.05 {
                self.dir = (self.dir.0 * 0.6 + dx / d * 0.4, self.dir.1 * 0.6 + dy / d * 0.4);
            }
        }
        self.n += 1;
        self.last = (x, y, t);
        // Speed (pt/ms): from a calm 0.15 to a quick 1.2 the line thins by up to 45 %.
        f *= 1.0 - o.speed * 0.45 * ((self.speed - 0.15) / 1.05).clamp(0.0, 1.0);
        // Nib: widest across the nib's edge, thinnest along it.
        if o.nib != Nib::Round {
            let (angle, thin) = if o.nib == Nib::Flat { ((-30.0f32).to_radians(), 0.22) } else { ((-45.0f32).to_radians(), 0.45) };
            let dir = self.dir.1.atan2(self.dir.0);
            f *= thin + (1.0 - thin) * (dir - angle).sin().abs();
        }
        if o.taper {
            f *= 0.45 + 0.55 * smooth(0.0, TAPER_START, self.length);
        }
        (p * f).clamp(0.03, 1.0)
    }

    /// At pen-up: the stroke lifts off thin over its last few points.
    pub fn taper_end(&self, points: &mut [InkPoint]) {
        if !self.options.taper || points.len() < 3 {
            return;
        }
        let mut len = 0.0f32;
        for i in (1..points.len()).rev() {
            let k = 0.4 + 0.6 * smooth(0.0, TAPER_END, len);
            if k >= 0.999 {
                break;
            }
            points[i].pressure = (points[i].pressure * k).max(0.03);
            len += (points[i].x - points[i - 1].x).hypot(points[i].y - points[i - 1].y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_width_slider_is_logarithmic_and_round_trips() {
        assert_eq!(width_to_slider(MIN_WIDTH), 0.0);
        assert_eq!(width_to_slider(MAX_WIDTH), 1.0);
        for w in [0.15, 0.3, 1.2, 5.0, 14.0] {
            assert!((slider_to_width(width_to_slider(w)) - w).abs() < 1e-3, "{w}");
        }
        // The thin end gets room: 0.05 mm to 0.5 mm takes about half the slider.
        assert!(width_to_slider(1.4) > 0.45);
    }

    fn pt(x: f32, y: f32, p: f32, t: u32) -> InkPoint {
        InkPoint { x, y, pressure: p, t_ms: t }
    }

    #[test]
    fn pen_and_marker_keep_their_own_colours_and_widths() {
        let (mut pen, mut marker) = (InkSet::pen(), InkSet::marker());
        assert_eq!((pen.ink(), marker.ink()), (0xFF111111, 0xFFFFE600), "black pen, yellow marker");
        assert_eq!((pen.width_now(), marker.width_now() * MARKER_WIDTH_MUL), (2.0, 10.0), "its own widths: a 10 point marker");
        assert_eq!(marker.names()[0], "Leuchtfarben");
        // A colour changed, picked, a palette turned: each set on its own.
        pen.set_slot(2, 0x123456);
        assert_eq!((pen.ink(), pen.color), (0xFF123456, 2));
        marker.turn(-1);
        assert_eq!(marker.palette, MARKER_PALETTES.len() - 1);
        assert_eq!(marker.names()[marker.palette], "Kräftig");
        // Kept and read back; nonsense leaves a colour as it was.
        let mut again = InkSet::pen();
        again.read_colors(&pen.colors_text());
        assert_eq!(again.palettes, pen.palettes);
        again.read_colors("zz,FFFFFF0;;");
        assert_eq!(again.palettes, pen.palettes);
        pen.reset_palette();
        assert_eq!(pen.palettes[0], PALETTES[0]);
        // A favourite's colour: its slot when one holds it (its palette shown), else its own.
        pen.use_ink(PALETTES[2][4]);
        assert_eq!((pen.palette, pen.color, pen.free), (2, 4, None));
        pen.use_ink(0xFF0A0B0C);
        assert_eq!(pen.ink(), 0xFF0A0B0C);
        pen.pick(1);
        assert_eq!((pen.ink(), pen.free), (PALETTES[2][1], None));
        pen.use_width(3.2);
        assert_eq!((pen.width, pen.free_width), (2, None));
        pen.use_width(7.7);
        assert_eq!(pen.width_now(), 7.7);
    }

    #[test]
    fn colours_go_to_hue_saturation_brightness_and_back() {
        for c in PRESETS.iter().chain(PALETTES.iter().flatten()).chain(MARKER_PALETTES.iter().flatten()) {
            let (h, s, v) = to_hsv(*c);
            assert_eq!(from_hsv(h, s, v), *c | 0xFF00_0000, "{c:08X}");
        }
        assert_eq!(to_hsv(0xFFFF0000), (0.0, 1.0, 1.0));
        assert_eq!(from_hsv(120.0, 1.0, 1.0), 0xFF00FF00);
        assert_eq!(from_hsv(f32::NAN, 2.0, -1.0), 0xFF000000);
    }

    #[test]
    fn favourite_pens_look_like_what_they_draw() {
        let solid = favourite_line(false, PenType::Ballpoint, 2.0, 0);
        let dashed = favourite_line(false, PenType::Ballpoint, 2.0, 1);
        let dotted = favourite_line(false, PenType::Ballpoint, 2.0, 2);
        assert!(solid.segments.len() > dashed.segments.len() && dashed.segments.len() > dotted.segments.len());
        // Even, or swelling in the middle (fountain pen, more for the brush).
        let spread = |l: &FavouriteLine| l.segments.iter().map(|s| s.4).fold(0.0f32, f32::max) / l.segments.iter().map(|s| s.4).fold(f32::MAX, f32::min);
        assert!(spread(&solid) < 1.01 && spread(&favourite_line(false, PenType::Fountain, 2.0, 0)) > 1.5);
        assert!(spread(&favourite_line(false, PenType::Brush, 2.0, 0)) > spread(&favourite_line(false, PenType::Fountain, 2.0, 0)));
        // Thicker for a thicker pen; the pencil lighter and broken; the marker one flat band.
        assert!(favourite_line(false, PenType::Ballpoint, 5.0, 0).segments[0].4 > solid.segments[0].4);
        let pencil = favourite_line(false, PenType::Pencil, 2.0, 1);
        assert!(pencil.alpha < 1.0 && pencil.segments.len() < solid.segments.len() && pencil.segments.len() > dashed.segments.len());
        let m = favourite_line(true, PenType::Fountain, 2.0, 0);
        assert_eq!((m.segments.len(), m.alpha), (1, 0.55));
        assert!(m.segments.iter().chain(&solid.segments).all(|s| [s.0, s.1, s.2, s.3].iter().all(|v| (0.0..=24.0).contains(v))));
    }

    #[test]
    fn brushes_match_the_tablet() {
        let f = FountainOptions::default();
        let b = pen_brush(PenType::Fountain, 0xFF1E5BD8, 2.0, &f, PENCIL_OPACITY);
        assert_eq!((b.width, b.thinning, b.color, b.kind), (2.0, 0.65, 0xFF1E5BD8, KIND_PEN));
        let b = pen_brush(PenType::Pencil, 0xFF111111, 2.0, &f, PENCIL_OPACITY);
        assert_eq!((b.width, b.kind, b.color >> 24), (2.5, KIND_PENCIL, 216));
        let b = pen_brush(PenType::Ballpoint, 0x12345678, 3.2, &f, PENCIL_OPACITY);
        assert_eq!(b.color, 0xFF345678);
        let m = marker_brush(0xFFFFE600, 2.0);
        assert_eq!((m.width, m.thinning, m.color, m.kind), (10.0, 0.0, 0x66FFE600, KIND_MARKER));
        let shaped = FountainOptions { nib: Nib::Flat, sensitivity: 0.3, ..f };
        assert_eq!(shaped.thinning(), 0.9);
    }

    #[test]
    fn fountain_tapers_and_thins_when_quick() {
        let mut slow = Fountain::new(FountainOptions::default());
        let mut quick = Fountain::new(FountainOptions::default());
        let mut ps = Vec::new();
        let mut pq = Vec::new();
        for i in 0..40 {
            ps.push(slow.pressure(i as f32 * 0.5, 0.0, 0.8, i as f32 * 10.0));
            pq.push(quick.pressure(i as f32 * 20.0, 0.0, 0.8, i as f32 * 10.0));
        }
        // Starts thin (taper), then full.
        assert!(ps[0] < ps[39] * 0.6, "{} vs {}", ps[0], ps[39]);
        // A quick stroke is thinner than a slow one.
        assert!(pq[39] < ps[39] * 0.8, "{} vs {}", pq[39], ps[39]);
        let mut pts: Vec<InkPoint> = (0..20).map(|i| pt(i as f32, 0.0, 0.8, i * 10)).collect();
        slow.taper_end(&mut pts);
        assert!(pts[19].pressure < 0.8 * 0.5 && pts[0].pressure == 0.8);
    }

    #[test]
    fn oblique_nib_follows_direction() {
        let o = FountainOptions { nib: Nib::Oblique, taper: false, speed: 0.0, ..Default::default() };
        let along = {
            // Along the nib (-45°: up and to the right on screen, y down).
            let mut f = Fountain::new(o);
            (0..20).map(|i| f.pressure(i as f32, -(i as f32), 1.0, i as f32 * 10.0)).last().unwrap()
        };
        let across = {
            let mut f = Fountain::new(o);
            (0..20).map(|i| f.pressure(i as f32, i as f32, 1.0, i as f32 * 10.0)).last().unwrap()
        };
        assert!(along < 0.6 && across > 0.95, "along {along} across {across}");
    }
}
