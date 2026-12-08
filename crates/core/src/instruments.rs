//! Drawing instruments on the page, the same on every device: the ruler, the Geodreieck (a
//! set square with a protractor scale, as German schools use it), the protractor and the
//! compass. Pure geometry in page points, true to size (a page point is 1/72 inch): where an
//! instrument lies, which edge the pen is at and where the pen goes along it, the scale's marks
//! and numbers for drawing, the compass's circle and arcs, and the points a pin snaps to.

use crate::ink::InkPoint;

/// Page points per millimetre.
pub const MM: f32 = 72.0 / 25.4;

/// How an instrument looks, in both apps: a dark body as see-through as the user set it, an
/// opaque edge (dark inside, light outside: seen on white paper and over dark ink alike) and
/// opaque light marks.
pub const BODY_RGB: u32 = 0x1E1E22;
pub const EDGE_LIGHT_ARGB: u32 = 0xCCFFFFFF;
pub const MARK_ARGB: u32 = 0xFFF2F2F4;
/// The body's opacity: by default and the range the instrument menu's slider allows.
pub const OPACITY: f32 = 0.62;
pub const OPACITY_MIN: f32 = 0.25;
pub const OPACITY_MAX: f32 = 0.95;

/// Which instrument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A straight ruler with a millimetre scale on both edges.
    Ruler,
    /// The Geodreieck: a right isosceles triangle, its long side (16 cm) with a millimetre scale
    /// from the 0 in its middle, a degree scale round that 0.
    SetSquare,
    /// A half-circle protractor (10 cm across), its middle on the base line.
    Protractor,
}

/// The ruler's length and width (page points; as on the tablet before the instruments came).
pub const RULER_LEN: f32 = 560.0;
pub const RULER_W: f32 = 56.0;
/// The Geodreieck's long side.
pub const SET_SQUARE_LEN: f32 = 160.0 * MM;
/// The protractor's radius.
pub const PROTRACTOR_R: f32 = 50.0 * MM;

/// How much smaller or larger than true size an instrument may be made (a pinch, its grip, "An
/// Ansicht anpassen"): small enough to see it whole far zoomed in, large enough far out.
pub const SCALE_MIN: f32 = 0.05;
pub const SCALE_MAX: f32 = 6.0;

/// An instrument lying on the pages: its kind, the point it turns about (page points: the
/// ruler's middle, the Geodreieck's 0, the protractor's centre), its angle (radians) and its
/// size (1: true size). Made smaller or larger, its millimetre marks stay true page
/// millimetres (there are more or fewer of them) and its degree marks stay degrees; marks and
/// numbers grow and shrink with it, so they read the same on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Instrument {
    pub kind: Kind,
    pub cx: f32,
    pub cy: f32,
    pub angle: f32,
    pub scale: f32,
}

/// A mark of a scale (instrument coordinates): a line from `a` to `b`, `level` 0 small, 1
/// middle, 2 long.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub level: u8,
}

/// A number on a scale (instrument coordinates): its middle, the text, its turn (radians).
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub turn: f32,
    /// Font size (page points).
    pub size: f32,
}

impl Instrument {
    pub fn new(kind: Kind, cx: f32, cy: f32) -> Instrument {
        Instrument { kind, cx, cy, angle: 0.0, scale: 1.0 }
    }

    /// Its size as used (a scale out of range or no number: within [`SCALE_MIN`]…[`SCALE_MAX`], 1).
    pub fn size(&self) -> f32 {
        if self.scale.is_finite() && self.scale > 0.0 { self.scale.clamp(SCALE_MIN, SCALE_MAX) } else { 1.0 }
    }

    /// Made `scale` times true size (clamped), its turning point staying where it is.
    pub fn scaled(&self, scale: f32) -> Instrument {
        Instrument { scale: if scale.is_finite() { scale.clamp(SCALE_MIN, SCALE_MAX) } else { self.size() }, ..*self }
    }

    /// Made `scale` times true size about the page point (px, py), which stays put (a pinch).
    pub fn scaled_about(&self, scale: f32, px: f32, py: f32) -> Instrument {
        let s = self.scaled(scale);
        let k = s.size() / self.size();
        Instrument { cx: px + (self.cx - px) * k, cy: py + (self.cy - py) * k, ..s }
    }

    /// Its length at true size (page points): the ruler's, the Geodreieck's long side, the
    /// protractor's diameter.
    pub fn true_length(&self) -> f32 {
        match self.kind {
            Kind::Ruler => RULER_LEN,
            Kind::SetSquare => SET_SQUARE_LEN,
            Kind::Protractor => 2.0 * PROTRACTOR_R,
        }
    }

    /// "An Ansicht anpassen": sized and placed to lie whole in the middle of `view` (the part of
    /// the pages on screen, page points), level, about two thirds as long as the view is wide
    /// (or high, if that is less).
    pub fn fitted(&self, view: crate::ink::Rect) -> Instrument {
        let room = (view.width() * 0.66).min(view.height() * if self.kind == Kind::Ruler { 0.9 } else { 1.1 });
        let scale = (room / self.true_length()).clamp(SCALE_MIN, SCALE_MAX);
        let (cx, mut cy) = ((view.x0 + view.x1) / 2.0, (view.y0 + view.y1) / 2.0);
        // The Geodreieck's and the protractor's 0 sits on the long side: the body above it.
        if self.kind != Kind::Ruler {
            cy += self.true_length() * scale * 0.2;
        }
        Instrument { kind: self.kind, cx, cy, angle: 0.0, scale }
    }

    /// Where its grip is (instrument coordinates): dragging it makes the instrument larger or
    /// smaller. At the ruler's right end, the Geodreieck's and the protractor's right corner.
    pub fn grip(&self) -> (f32, f32) {
        let s = self.size();
        match self.kind {
            Kind::Ruler => (RULER_LEN / 2.0 * s - 14.0 * s, 0.0),
            Kind::SetSquare => (SET_SQUARE_LEN / 2.0 * s - 22.0 * s, -8.0 * s),
            Kind::Protractor => (PROTRACTOR_R * s - 14.0 * s, -6.0 * s),
        }
    }

    /// The size its grip, dragged from `from` to `to` (page points), makes: as much larger as
    /// the grip got farther from the turning point.
    pub fn grip_dragged(&self, from: (f32, f32), to: (f32, f32)) -> Instrument {
        let d0 = (from.0 - self.cx).hypot(from.1 - self.cy).max(1e-3);
        let d1 = (to.0 - self.cx).hypot(to.1 - self.cy);
        self.scaled(self.size() * d1 / d0)
    }

    /// A page point in the instrument's own coordinates (x along its base, y across: negative
    /// towards the triangle's tip and the protractor's arc).
    pub fn local(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.cx, y - self.cy);
        let (c, s) = (self.angle.cos(), self.angle.sin());
        (dx * c + dy * s, -dx * s + dy * c)
    }

    /// An instrument point on the page.
    pub fn page(&self, lx: f32, ly: f32) -> (f32, f32) {
        let (c, s) = (self.angle.cos(), self.angle.sin());
        (self.cx + lx * c - ly * s, self.cy + lx * s + ly * c)
    }

    /// Its outline (instrument coordinates), a closed polygon.
    pub fn outline(&self) -> Vec<(f32, f32)> {
        let s = self.size();
        match self.kind {
            Kind::Ruler => {
                let (l, w) = (RULER_LEN / 2.0 * s, RULER_W / 2.0 * s);
                vec![(-l, -w), (l, -w), (l, w), (-l, w)]
            }
            Kind::SetSquare => {
                let h = SET_SQUARE_LEN / 2.0 * s;
                vec![(-h, 0.0), (0.0, -h), (h, 0.0)]
            }
            Kind::Protractor => {
                let r = PROTRACTOR_R * s;
                let mut out: Vec<(f32, f32)> = (0..=60).map(|i| {
                    let a = std::f32::consts::PI * i as f32 / 60.0;
                    (r * a.cos(), -r * a.sin())
                }).collect();
                out.reverse();
                out
            }
        }
    }

    /// Its straight edges a pen can draw along (instrument coordinates).
    pub fn edges(&self) -> Vec<((f32, f32), (f32, f32))> {
        let s = self.size();
        match self.kind {
            Kind::Ruler => {
                let (l, w) = (RULER_LEN / 2.0 * s, RULER_W / 2.0 * s);
                vec![((-l, -w), (l, -w)), ((-l, w), (l, w))]
            }
            Kind::SetSquare => {
                let h = SET_SQUARE_LEN / 2.0 * s;
                vec![((-h, 0.0), (h, 0.0)), ((-h, 0.0), (0.0, -h)), ((0.0, -h), (h, 0.0))]
            }
            Kind::Protractor => vec![((-PROTRACTOR_R * s, 0.0), (PROTRACTOR_R * s, 0.0))],
        }
    }

    /// Whether a page point lies on the instrument.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let (lx, ly) = self.local(x, y);
        let poly = self.outline();
        let mut inside = false;
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + n - 1) % n]);
            if (a.1 > ly) != (b.1 > ly) && lx < (b.0 - a.0) * (ly - a.1) / (b.1 - a.1) + a.0 {
                inside = !inside;
            }
        }
        inside
    }

    /// The edge a pen at a page point is at (within `tol` page points), if any: the nearest.
    pub fn edge_at(&self, x: f32, y: f32, tol: f32) -> Option<usize> {
        let (lx, ly) = self.local(x, y);
        self.edges()
            .iter()
            .enumerate()
            .filter_map(|(i, &(a, b))| {
                let (t, d) = along(lx, ly, a, b);
                (t >= -0.01 && t <= 1.01 && d <= tol).then_some((i, d))
            })
            .min_by(|p, q| p.1.total_cmp(&q.1))
            .map(|(i, _)| i)
    }

    /// A page point moved onto edge `edge`, outside it by half the line `width` (the ink lies
    /// against the instrument, like a pen against a real one).
    pub fn snap(&self, x: f32, y: f32, edge: usize, width: f32) -> (f32, f32) {
        let edges = self.edges();
        let Some(&(a, b)) = edges.get(edge) else { return (x, y) };
        let (lx, ly) = self.local(x, y);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy).max(1e-6);
        let (ux, uy) = (dx / len, dy / len);
        let t = (lx - a.0) * ux + (ly - a.1) * uy;
        // Outward: away from the instrument's middle.
        let (mx, my) = self.middle();
        let (mut nx, mut ny) = (-uy, ux);
        if (a.0 - mx) * nx + (a.1 - my) * ny < 0.0 {
            (nx, ny) = (-nx, -ny);
        }
        let off = width / 2.0;
        self.page(a.0 + ux * t + nx * off, a.1 + uy * t + ny * off)
    }

    /// The middle of the outline (instrument coordinates).
    fn middle(&self) -> (f32, f32) {
        let p = self.outline();
        let n = p.len() as f32;
        (p.iter().map(|q| q.0).sum::<f32>() / n, p.iter().map(|q| q.1).sum::<f32>() / n)
    }

    /// Turned to `raw` radians, snapping to the nearest 45° (ruler) or 15° (the others) within 2°.
    pub fn turned_to(&self, raw: f32) -> Instrument {
        let step = if self.kind == Kind::Ruler { 45.0 } else { 15.0 };
        let deg = raw.to_degrees();
        let near = (deg / step).round() * step;
        let angle = if (deg - near).abs() < 2.0 { near.to_radians() } else { raw };
        Instrument { angle, ..*self }
    }

    /// The angle it lies at (0–359°).
    pub fn degrees(&self) -> f32 {
        (self.angle.to_degrees() % 360.0 + 360.0) % 360.0
    }

    /// The angle as it reads on the instrument and is typed in its angle field: whole degrees
    /// 0–359, counter-clockwise as on paper (30° rises to the right; the page's y runs down, so
    /// that is −30° of [`Self::angle`]).
    pub fn shown_degrees(&self) -> i32 {
        shown_degrees(self.angle)
    }

    /// Turned to `deg` as [`Self::shown_degrees`] reads it, about its turning point (the
    /// ruler's middle, the Geodreieck's 0, the protractor's centre).
    pub fn at_degrees(&self, deg: f32) -> Instrument {
        Instrument { angle: angle_of_degrees(deg), ..*self }
    }

    /// The angle (0–180°) a page point is at, seen from the 0 of a Geodreieck or the centre of a
    /// protractor along its base: what its degree scale reads there. None for the ruler and
    /// below the base.
    pub fn reads(&self, x: f32, y: f32) -> Option<f32> {
        if self.kind == Kind::Ruler {
            return None;
        }
        let (lx, ly) = self.local(x, y);
        if ly > 0.5 || lx.hypot(ly) < 2.0 {
            return None;
        }
        Some((-ly).atan2(lx).to_degrees().clamp(0.0, 180.0))
    }

    /// The scale's marks and numbers (instrument coordinates). Millimetres are page
    /// millimetres at any size: a smaller instrument has fewer of them, a larger one more; the
    /// marks' lengths and the numbers' size go with its size. Made very small (a millimetre
    /// under 1.5 points of mark length), only every fifth and tenth millimetre is marked; very
    /// large, numbers come every centimetre still.
    pub fn scale(&self) -> (Vec<Mark>, Vec<Label>) {
        let mut marks = Vec::new();
        let mut labels = Vec::new();
        let s = self.size();
        // Too small to tell single millimetres apart: only every fifth.
        let step = if s < 0.3 { 5 } else { 1 };
        let mm_marks = |marks: &mut Vec<Mark>, labels: &mut Vec<Label>, from: f32, to: f32, zero: f32, y: f32, dir: f32, numbered: bool| {
            let first = ((from - zero) / MM).ceil() as i32;
            let last = ((to - zero) / MM).floor() as i32;
            for k in first..=last {
                if k % step != 0 {
                    continue;
                }
                let x = zero + k as f32 * MM;
                let (level, len) = if k % 10 == 0 { (2, 12.0) } else if k % 5 == 0 { (1, 8.0) } else { (0, 5.0) };
                marks.push(Mark { a: (x, y), b: (x, y + dir * len * s), level });
                if numbered && k % 10 == 0 {
                    labels.push(Label { x, y: y + dir * 20.0 * s, text: format!("{}", (k / 10).abs()), turn: 0.0, size: 9.0 * s });
                }
            }
        };
        match self.kind {
            Kind::Ruler => {
                let (l, w) = (RULER_LEN / 2.0 * s, RULER_W / 2.0 * s);
                mm_marks(&mut marks, &mut labels, -l + 4.0 * s, l - 4.0 * s, -l + 8.0 * s, -w, 1.0, true);
                mm_marks(&mut marks, &mut labels, -l + 4.0 * s, l - 4.0 * s, -l + 8.0 * s, w, -1.0, false);
            }
            Kind::SetSquare => {
                let h = SET_SQUARE_LEN / 2.0 * s;
                // Millimetres both ways from the 0 in the middle of the long side.
                mm_marks(&mut marks, &mut labels, -h + 6.0 * s, h - 6.0 * s, 0.0, 0.0, -1.0, true);
                // Degrees round the 0, inside the triangle.
                let r = 0.3 * SET_SQUARE_LEN * s;
                degree_marks(&mut marks, &mut labels, r, 6.0 * s, s);
            }
            Kind::Protractor => degree_marks(&mut marks, &mut labels, PROTRACTOR_R * s, 10.0 * s, s),
        }
        (marks, labels)
    }
}

/// Degree marks every degree on the arc of radius `r` about the origin (above the base), a
/// number every 10°; marks and numbers `s` times their true size.
fn degree_marks(marks: &mut Vec<Mark>, labels: &mut Vec<Label>, r: f32, inset: f32, s: f32) {
    let r = r - inset;
    for d in 0..=180 {
        let a = (d as f32).to_radians();
        let (c, sn) = (a.cos(), -a.sin());
        let (level, len) = if d % 10 == 0 { (2, 12.0) } else if d % 5 == 0 { (1, 8.0) } else { (0, 5.0) };
        let len = len * s;
        marks.push(Mark { a: (r * c, r * sn), b: ((r - len) * c, (r - len) * sn), level });
        if d % 10 == 0 && d != 0 && d != 180 {
            let rl = r - 22.0 * s;
            labels.push(Label { x: rl * c, y: rl * sn, text: d.to_string(), turn: std::f32::consts::FRAC_PI_2 - a, size: 8.0 * s });
        }
    }
    marks.push(Mark { a: (0.0, 0.0), b: (0.0, -10.0 * s), level: 2 });
}

/// How far along the segment a–b a point lies (0 at a, 1 at b) and how far from its line.
fn along(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = (dx * dx + dy * dy).max(1e-9);
    let t = ((x - a.0) * dx + (y - a.1) * dy) / l2;
    let (px, py) = (a.0 + dx * t, a.1 + dy * t);
    (t, (x - px).hypot(y - py))
}

/// The compass: its needle and radius (page points).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Compass {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
}

impl Compass {
    /// Where the pencil is when the pen is at (x, y): on the circle, in that direction.
    pub fn point(&self, x: f32, y: f32) -> (f32, f32) {
        let a = self.angle_of(x, y);
        (self.cx + self.r * a.cos(), self.cy + self.r * a.sin())
    }

    /// The direction of (x, y) from the needle (radians).
    pub fn angle_of(&self, x: f32, y: f32) -> f32 {
        (y - self.cy).atan2(x - self.cx)
    }

    /// The arc from angle `a0` turning by `sweep` (radians, either way; ±2π is the whole
    /// circle), as samples about two points apart, `pressure` all along, `t0`…`t1` ms.
    pub fn arc(&self, a0: f32, sweep: f32, pressure: f32, t0: u32, t1: u32) -> Vec<InkPoint> {
        let sweep = sweep.clamp(-std::f32::consts::TAU, std::f32::consts::TAU);
        let n = ((self.r * sweep.abs() / 2.0).ceil() as usize).clamp(2, 4000);
        (0..=n)
            .map(|i| {
                let f = i as f32 / n as f32;
                let a = a0 + sweep * f;
                InkPoint { x: self.cx + self.r * a.cos(), y: self.cy + self.r * a.sin(), pressure, t_ms: t0 + ((t1.saturating_sub(t0)) as f32 * f) as u32 }
            })
            .collect()
    }

    /// The radius as it reads: "3,5 cm" (German decimal comma; `en` for a point).
    pub fn label(&self, en: bool) -> String {
        let cm = self.r / MM / 10.0;
        let s = format!("{cm:.1} cm");
        if en { s } else { s.replace('.', ",") }
    }
}

/// An instrument angle (radians, the page's y running down) as it reads: whole degrees 0–359,
/// counter-clockwise as on paper.
pub fn shown_degrees(angle: f32) -> i32 {
    if !angle.is_finite() {
        return 0;
    }
    ((-angle.to_degrees()).round() as i64).rem_euclid(360) as i32
}

/// The instrument angle (radians, the page's y running down) for `deg` as people read it
/// (counter-clockwise as on paper); any number of turns, negative too, ends up in one turn.
pub fn angle_of_degrees(deg: f32) -> f32 {
    if !deg.is_finite() {
        return 0.0;
    }
    (-deg).rem_euclid(360.0).to_radians()
}

/// Degrees typed into an instrument's angle field: "45", "45°", "45,5", "-30", " 400 " (one turn
/// too many: 40). None for anything else (empty, letters, "1e9").
pub fn parse_degrees(s: &str) -> Option<f32> {
    let t = s.trim().trim_end_matches(['°', 'º']).trim().replace(',', ".");
    if t.is_empty() || t.len() > 12 || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == '+') {
        return None;
    }
    let v: f32 = t.parse().ok()?;
    v.is_finite().then(|| v.rem_euclid(360.0))
}

/// How far the pen turned from angle `from` to `to`, the short way (radians, −π…π): the
/// compass adds these up so an arc can go round more than half a circle.
pub fn turned(from: f32, to: f32) -> f32 {
    let mut d = to - from;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

/// A compass radius snapped: to whole squares on squared paper (`square`: their size), else to
/// half centimetres, when within a sixth of a step.
pub fn snap_radius(r: f32, square: Option<f32>) -> f32 {
    let step = square.filter(|s| *s > 1.0).unwrap_or(5.0 * MM);
    let near = (r / step).round() * step;
    if near > 0.0 && (r - near).abs() < step / 6.0 { near } else { r }
}

/// Where a pin (the compass needle, the Geodreieck's 0) snaps near (x, y): the nearest end of a
/// stroke or crossing of two straight strokes within `radius` page points.
pub fn snap_point(strokes: &[&[InkPoint]], x: f32, y: f32, radius: f32) -> Option<(f32, f32)> {
    let ends: Vec<((f32, f32), (f32, f32), f32)> = strokes
        .iter()
        .filter_map(|s| {
            let (f, l) = (s.first()?, s.last()?);
            let len: f32 = s.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum();
            Some(((f.x, f.y), (l.x, l.y), len))
        })
        .collect();
    snap_point_ends(&ends, x, y, radius)
}

/// [`snap_point`] from each stroke's ends and length (apps that keep only those).
pub fn snap_point_ends(strokes: &[((f32, f32), (f32, f32), f32)], x: f32, y: f32, radius: f32) -> Option<(f32, f32)> {
    let mut best: Option<((f32, f32), f32)> = None;
    let mut consider = |p: (f32, f32)| {
        let d = (p.0 - x).hypot(p.1 - y);
        if d <= radius && best.is_none_or(|b| d < b.1) {
            best = Some((p, d));
        }
    };
    let mut lines: Vec<((f32, f32), (f32, f32))> = Vec::new();
    for &(f, l, len) in strokes {
        consider(f);
        consider(l);
        let chord = (l.0 - f.0).hypot(l.1 - f.1);
        if len > 4.0 && chord >= 0.92 * len {
            lines.push((f, l));
        }
    }
    for (i, a) in lines.iter().enumerate() {
        for b in &lines[i + 1..] {
            if let Some(p) = crossing(*a, *b) {
                consider(p);
            }
        }
    }
    best.map(|b| b.0)
}

/// Where two segments cross, if they do (a little past their ends counts: lines drawn to meet
/// often stop just short).
fn crossing(a: ((f32, f32), (f32, f32)), b: ((f32, f32), (f32, f32))) -> Option<(f32, f32)> {
    let (p, r) = (a.0, (a.1.0 - a.0.0, a.1.1 - a.0.1));
    let (q, s) = (b.0, (b.1.0 - b.0.0, b.1.1 - b.0.1));
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() < 1e-6 {
        return None;
    }
    let t = ((q.0 - p.0) * s.1 - (q.1 - p.1) * s.0) / den;
    let u = ((q.0 - p.0) * r.1 - (q.1 - p.1) * r.0) / den;
    let slack = |len: f32| 4.0 / len.max(1.0);
    let (lr, ls) = (r.0.hypot(r.1), s.0.hypot(s.1));
    ((-slack(lr)..=1.0 + slack(lr)).contains(&t) && (-slack(ls)..=1.0 + slack(ls)).contains(&u)).then(|| (p.0 + r.0 * t, p.1 + r.1 * t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32) -> InkPoint {
        InkPoint { x, y, pressure: 0.5, t_ms: 0 }
    }

    #[test]
    fn the_geodreieck_is_true_to_size_and_the_pen_follows_each_edge() {
        let g = Instrument::new(Kind::SetSquare, 300.0, 400.0);
        assert!((SET_SQUARE_LEN - 453.54).abs() < 0.1, "16 cm");
        assert_eq!(g.edges().len(), 3);
        // Just below the long side (outside): on it, half a line width away.
        assert_eq!(g.edge_at(310.0, 403.0, 6.0), Some(0));
        let (x, y) = g.snap(310.0, 403.0, 0, 2.0);
        assert!((x - 310.0).abs() < 1e-3 && (y - 401.0).abs() < 1e-3, "({x}, {y})");
        // Inside, near the tip: not at an edge; on it.
        assert!(g.contains(300.0, 300.0) && !g.contains(300.0, 450.0));
        // At the left leg (45°): the pen goes along it, outside.
        let at = g.page(-100.0, -SET_SQUARE_LEN / 2.0 + 100.0 - 2.0);
        let e = g.edge_at(at.0, at.1, 6.0);
        assert_eq!(e, Some(1));
        // The degree scale reads 90° straight up from the 0, 45° along the right leg.
        assert!((g.reads(300.0, 300.0).unwrap() - 90.0).abs() < 0.01);
        assert!((g.reads(400.0, 300.0).unwrap() - 45.0).abs() < 0.01);
        let (marks, labels) = g.scale();
        assert!(marks.len() > 300 && labels.iter().any(|l| l.text == "90") && labels.iter().any(|l| l.text == "7"), "{} marks", marks.len());
    }

    #[test]
    fn made_smaller_or_larger_its_millimetres_stay_millimetres() {
        let r = Instrument::new(Kind::Ruler, 0.0, 0.0);
        let half = r.scaled(0.5);
        assert_eq!(half.outline()[1], (RULER_LEN / 4.0, -RULER_W / 4.0));
        // Marks one page millimetre apart, half as many; numbers half as big.
        let (m1, l1) = r.scale();
        let (m2, l2) = half.scale();
        let xs: Vec<f32> = m2.iter().filter(|m| m.a.1 < 0.0).map(|m| m.a.0).collect();
        assert!(xs.windows(2).all(|w| (w[1] - w[0] - MM).abs() < 1e-3));
        assert!((m2.len() as f32 / m1.len() as f32 - 0.5).abs() < 0.05);
        assert!((l2[0].size - l1[0].size / 2.0).abs() < 1e-4);
        // The edge it draws along moved with it.
        assert_eq!(half.edge_at(10.0, -RULER_W / 4.0 - 2.0, 4.0), Some(0));
        // Clamped, and nonsense reads as true size.
        assert_eq!(r.scaled(100.0).size(), SCALE_MAX);
        assert_eq!(Instrument { scale: f32::NAN, ..r }.size(), 1.0);
        // A pinch about a point keeps that point where it is.
        let g = Instrument::new(Kind::SetSquare, 100.0, 100.0);
        let p = g.page(40.0, -30.0);
        let big = g.scaled_about(2.0, p.0, p.1);
        let q = big.page(80.0, -60.0);
        assert!((q.0 - p.0).abs() < 1e-3 && (q.1 - p.1).abs() < 1e-3, "{q:?} {p:?}");
        // The grip: dragged twice as far out, twice as big.
        let grip = g.page(g.grip().0, g.grip().1);
        let to = (100.0 + (grip.0 - 100.0) * 2.0, 100.0 + (grip.1 - 100.0) * 2.0);
        assert!((g.grip_dragged(grip, to).size() - 2.0).abs() < 1e-3);
        // Very small: every fifth millimetre only.
        let tiny = Instrument::new(Kind::Ruler, 0.0, 0.0).scaled(0.1);
        assert!(tiny.scale().0.iter().filter(|m| m.a.1 < 0.0).count() < 8);
    }

    #[test]
    fn fitted_to_the_view_it_lies_whole_in_the_middle() {
        use crate::ink::Rect;
        // Zoomed in far: a view 120 × 80 points.
        let view = Rect::new(1000.0, 500.0, 1120.0, 580.0);
        for kind in [Kind::Ruler, Kind::SetSquare, Kind::Protractor] {
            let f = Instrument::new(kind, 0.0, 0.0).fitted(view);
            assert_eq!(f.angle, 0.0);
            assert!(f.size() < 1.0);
            for (x, y) in f.outline() {
                let (px, py) = f.page(x, y);
                assert!(px >= view.x0 && px <= view.x1 && py >= view.y0 && py <= view.y1, "{kind:?}: ({px}, {py}) outside");
            }
        }
    }

    #[test]
    fn turned_it_snaps_to_fifteen_degrees_and_its_edges_turn_with_it() {
        let g = Instrument::new(Kind::SetSquare, 0.0, 0.0).turned_to(29.0f32.to_radians());
        assert!((g.degrees() - 30.0).abs() < 1e-3);
        assert!((Instrument::new(Kind::Ruler, 0.0, 0.0).turned_to(29.0f32.to_radians()).degrees() - 29.0).abs() < 1e-3, "the ruler snaps to 45° only");
        // The long side now runs at 30°: a point on it projects onto it.
        let on = g.page(50.0, 0.0);
        let (x, y) = g.snap(on.0 + 1.0, on.1 + 1.0, 0, 0.0);
        let (lx, ly) = g.local(x, y);
        assert!(ly.abs() < 1e-3 && (lx - 50.0).abs() < 1.5);
    }

    #[test]
    fn its_angle_reads_counter_clockwise_and_can_be_typed() {
        let g = Instrument::new(Kind::SetSquare, 10.0, 20.0);
        assert_eq!(g.shown_degrees(), 0);
        // 30° as on paper: the long side rises to the right (the page's y runs down).
        let t = g.at_degrees(30.0);
        assert_eq!(t.shown_degrees(), 30);
        assert_eq!((t.cx, t.cy, t.scale), (10.0, 20.0, 1.0), "it turns about its 0");
        let (x, y) = t.page(100.0, 0.0);
        assert!(x > 10.0 && y < 20.0, "rises to the right: ({x}, {y})");
        assert_eq!(g.at_degrees(-90.0).shown_degrees(), 270);
        assert_eq!(g.at_degrees(720.0 + 45.0).shown_degrees(), 45);
        assert_eq!(g.at_degrees(359.6).shown_degrees(), 0, "rounds round to 0, not 360");
        assert_eq!(shown_degrees(f32::NAN), 0);
        assert_eq!(angle_of_degrees(f32::INFINITY), 0.0);
        for (typed, deg) in [("45", 45.0), ("45°", 45.0), (" 45,5 ", 45.5), ("-30", 330.0), ("400", 40.0), ("+15", 15.0), ("0", 0.0), ("360", 0.0)] {
            assert_eq!(parse_degrees(typed), Some(deg), "{typed:?}");
        }
        for typed in ["", "°", "abc", "4 5", "1e9", "--", "45.5.5", "99999999999999"] {
            assert_eq!(parse_degrees(typed), None, "{typed:?}");
        }
    }

    #[test]
    fn the_compass_draws_arcs_round_its_needle_and_its_radius_reads_in_cm() {
        let c = Compass { cx: 100.0, cy: 100.0, r: 5.0 * 10.0 * MM };
        assert_eq!(c.label(false), "5,0 cm");
        let (x, y) = c.point(300.0, 100.0);
        assert!((x - (100.0 + c.r)).abs() < 1e-3 && (y - 100.0).abs() < 1e-3);
        let full = c.arc(0.0, std::f32::consts::TAU, 0.5, 0, 900);
        assert!(full.iter().all(|p| ((p.x - 100.0).hypot(p.y - 100.0) - c.r).abs() < 0.01));
        let (a, b) = (full[0], full[full.len() - 1]);
        assert!((a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01, "closed");
        // Going round past half a circle adds up.
        let mut total = 0.0;
        let mut prev = 0.0f32;
        for k in 1..=10 {
            let a = (k as f32 * 36.0).to_radians();
            total += turned(prev, (a.sin()).atan2(a.cos()));
            prev = (a.sin()).atan2(a.cos());
        }
        assert!((total - std::f32::consts::TAU).abs() < 1e-3);
        assert_eq!(snap_radius(5.0 * MM * 3.02, None), 15.0 * MM);
        assert_eq!(snap_radius(20.0 * 3.1, Some(20.0)), 60.0, "whole squares");
    }

    #[test]
    fn pins_snap_to_stroke_ends_and_crossings() {
        let h: Vec<InkPoint> = (0..=20).map(|i| pt(i as f32 * 10.0, 100.0)).collect();
        let v: Vec<InkPoint> = (0..=20).map(|i| pt(80.0, i as f32 * 10.0)).collect();
        let strokes: Vec<&[InkPoint]> = vec![&h, &v];
        assert_eq!(snap_point(&strokes, 83.0, 97.0, 8.0), Some((80.0, 100.0)), "the crossing");
        assert_eq!(snap_point(&strokes, 198.0, 103.0, 8.0), Some((200.0, 100.0)), "an end");
        assert_eq!(snap_point(&strokes, 140.0, 140.0, 8.0), None);
    }
}
