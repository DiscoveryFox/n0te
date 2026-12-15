//! How a laser pointer looks, the same on every device: a soft glowing dot at the pen and a
//! trail behind it that is smooth (a curve through the samples, not a zigzag of them), gets
//! thinner and fainter towards its end and fades out as a whole when the pen lifts.
//!
//! Renderers keep the samples (x, y in page points, t in ms on their own clock) and ask
//! [`ribbon`] each frame for what to draw: segments with a width (screen pixels, so the
//! pointer looks the same at every zoom) and an opacity, plus the dot.
//!
//! How it looks is the person's choice ([`Pointer`]: colour, size, trail), the same choices on
//! every device; the others are told with the pointer (sync `LaserLook`) and draw it so.

/// Which pointer colour: the presenter's (own devices and the owner) or a guest's.
pub const OWN: u32 = 0xFFFF3B30;
/// Guests' pointers, by who points.
pub const GUESTS: [u32; 6] = [0xFF0A84FF, 0xFF30D158, 0xFFBF5AF2, 0xFFFF9F0A, 0xFF64D2FF, 0xFFFF375F];

/// The colour of a pointer: red for the presenter, else one of the guest colours, always the
/// same for the same guest.
pub fn colour(who: &str, guest: bool) -> u32 {
    if !guest {
        return OWN;
    }
    let h = who.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    GUESTS[(h % GUESTS.len() as u64) as usize]
}

/// A pointer's colour as "automatic" (on the wire, see [`Pointer::wire_colour`]): red for the
/// presenter, a guest's own steady colour for a guest.
pub const AUTO: u32 = 0;

/// The colours to choose from: red (the default), green, blue, yellow, magenta, white.
pub const COLOURS: [u32; 6] = [OWN, 0xFF30D158, 0xFF0A84FF, 0xFFFFD60A, 0xFFFF40FF, 0xFFFFFFFF];

/// The sizes to choose from (times the standard size): small, medium (the standard), large.
pub const SIZES: [f32; 3] = [0.7, 1.0, 1.6];

/// How long the dot stays where the pen rests without moving (ms): a pointer held still keeps
/// showing, one whose lift got lost on the way goes after a while.
pub const HOLD_MS: f32 = 5000.0;

/// How much of the pointer's way it leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Trail {
    /// Only the dot.
    Dot,
    /// The last moment of the way (the default).
    #[default]
    Short,
    /// A few seconds of it.
    Long,
    /// All of it while the pen is down.
    Keep,
    /// Everything pointed stays while the pen is at the tablet (down or hovering) and fades when
    /// it leaves (added in 0.49: older apps show a short trail).
    Hover,
    /// Everything pointed stays until it is cleared: a key, the pen's button, the laser button
    /// again, another tool (added in 0.49: older apps show a short trail).
    Hold,
}

impl Trail {
    pub const ALL: [Trail; 6] = [Trail::Dot, Trail::Short, Trail::Long, Trail::Keep, Trail::Hover, Trail::Hold];

    /// Its name in the settings ("dot", "short", "long", "keep", "hover", "hold").
    pub fn name(self) -> &'static str {
        match self {
            Trail::Dot => "dot",
            Trail::Short => "short",
            Trail::Long => "long",
            Trail::Keep => "keep",
            Trail::Hover => "hover",
            Trail::Hold => "hold",
        }
    }

    /// Whether what is pointed stays after the pen lifts (each stroke of it, whole, without its
    /// dot) until it is let go ([`Marks::release`]): when the pen leaves ([`Trail::Hover`]) or
    /// the marks are cleared ([`Trail::Hold`]).
    pub fn stays(self) -> bool {
        matches!(self, Trail::Hover | Trail::Hold)
    }

    /// By its name; anything else is the short trail.
    pub fn named(name: &str) -> Trail {
        Trail::ALL.into_iter().find(|t| t.name() == name.trim()).unwrap_or_default()
    }

    /// Its number on the wire.
    pub fn code(self) -> u8 {
        self as u8
    }

    /// By its number; an unknown one (a newer app's trail) is the short trail.
    pub fn from_code(c: u8) -> Trail {
        Trail::ALL.get(c as usize).copied().unwrap_or_default()
    }

    pub fn style(self) -> Style {
        match self {
            Trail::Dot => Style::DOT,
            Trail::Short => Style::SHORT,
            Trail::Long => Style::LONG,
            Trail::Keep => Style::KEEP,
            Trail::Hover | Trail::Hold => Style::STAY,
        }
    }
}

/// A pointer's look as the person sets it: colour, size, trail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pointer {
    /// 0xAARRGGBB; [`AUTO`] (others' pointers only): red, or the guest's colour.
    pub colour: u32,
    /// Times the standard size (dot and trail width), 0.25 to 4.
    pub size: f32,
    pub trail: Trail,
}

impl Default for Pointer {
    fn default() -> Self {
        Pointer { colour: OWN, size: 1.0, trail: Trail::Short }
    }
}

impl Pointer {
    /// From the settings' or the wire's values, made safe: the size within 0.25 … 4, the colour
    /// opaque ([`AUTO`] stays automatic).
    pub fn new(colour: u32, size: f32, trail: Trail) -> Pointer {
        let colour = if colour == AUTO { AUTO } else { colour | 0xFF00_0000 };
        let size = if size.is_finite() { size.clamp(0.25, 4.0) } else { 1.0 };
        Pointer { colour, size, trail }
    }

    /// As it arrived from another device ([`Pointer::wire_colour`], size, [`Trail::code`]).
    pub fn from_wire(colour: u32, size: f32, trail: u8) -> Pointer {
        Pointer::new(colour, size, Trail::from_code(trail))
    }

    /// The colour as sent: red, the default, goes as [`AUTO`], so a guest who never chose one
    /// keeps its own guest colour at the others.
    pub fn wire_colour(&self) -> u32 {
        if self.colour == OWN { AUTO } else { self.colour }
    }

    /// The colour to draw it in, for `who` pointing (as a guest or not).
    pub fn shown_colour(&self, who: &str, guest: bool) -> u32 {
        if self.colour == AUTO { colour(who, guest) } else { self.colour }
    }

    /// Its trail at its size.
    pub fn style(&self) -> Style {
        self.trail.style().sized(self.size)
    }

    /// The look of a pointer from an app that sends none (older than 0.48): the standard size,
    /// red (or the guest's colour), with this device's own trail, as before.
    pub fn unknown(own: &Pointer) -> Pointer {
        Pointer { colour: AUTO, size: 1.0, trail: own.trail }
    }
}

/// How long the trail is and how it fades.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// How long a point stays in the trail (ms); infinite: the whole way while the pen is down.
    pub trail_ms: f32,
    /// How long the trail takes to fade out once the pen lifted (ms).
    pub fade_ms: f32,
    /// Trail width at the dot (screen px); it thins to nothing at the end.
    pub width: f32,
    /// The dot's radius (screen px); its glow reaches three times as far.
    pub dot: f32,
}

impl Style {
    /// The short trail (the default): the last moment of the pen's way.
    pub const SHORT: Style = Style { trail_ms: 650.0, fade_ms: 450.0, width: 4.0, dot: 4.5 };
    /// A few seconds of it.
    pub const LONG: Style = Style { trail_ms: 4000.0, fade_ms: 1500.0, width: 4.0, dot: 4.5 };
    /// All of it while the pen is down.
    pub const KEEP: Style = Style { trail_ms: f32::INFINITY, fade_ms: 2000.0, width: 4.0, dot: 4.5 };
    /// No trail: only the dot.
    pub const DOT: Style = Style { trail_ms: 0.0, fade_ms: 300.0, width: 4.0, dot: 4.5 };
    /// Strokes that stay until let go ([`Trail::stays`]): all of each, fading once let go.
    pub const STAY: Style = Style { trail_ms: f32::INFINITY, fade_ms: 1200.0, width: 4.0, dot: 4.5 };

    /// By the setting's name ("dot", "short", "long", "keep").
    pub fn named(name: &str) -> Style {
        Trail::named(name).style()
    }

    /// Dot and trail `k` times as big (0.25 to 4).
    pub fn sized(self, k: f32) -> Style {
        let k = if k.is_finite() { k.clamp(0.25, 4.0) } else { 1.0 };
        Style { width: self.width * k, dot: self.dot * k, ..self }
    }
}

/// One piece of the trail: from (x0, y0) to (x1, y1) in page points, `width` screen px wide
/// (round ends), `alpha` 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub width: f32,
    pub alpha: f32,
}

/// What to draw for one pointer now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    /// The trail, oldest piece first. Draw each twice: a glow 3 × as wide at a quarter of the
    /// opacity, then the core.
    pub pieces: Vec<Piece>,
    /// The dot at the pen (page points) with its opacity, while the pen is down or fading.
    pub dot: Option<(f32, f32, f32)>,
    /// Nothing left to draw: the renderer can forget this pointer.
    pub gone: bool,
}

impl Look {
    /// The trail as four-cornered pieces that join without overlapping (so faint ones don't
    /// add up where they meet): corners x, y (page points) in order around, then the alpha. At
    /// `px` screen pixels per page point; `widen` scales the width (3 for the glow).
    pub fn quads(&self, px: f32, widen: f32) -> Vec<[f32; 9]> {
        let n = self.pieces.len();
        if n == 0 || !(px > 0.0) {
            return Vec::new();
        }
        // Vertices along the trail, each with its half width (page points) and a normal that
        // halves the angle between the pieces meeting there.
        let mut verts: Vec<(f32, f32)> = self.pieces.iter().map(|p| (p.x0, p.y0)).collect();
        verts.push((self.pieces[n - 1].x1, self.pieces[n - 1].y1));
        let half = |i: usize| {
            let w = match (i.checked_sub(1).map(|k| self.pieces[k].width), self.pieces.get(i).map(|p| p.width)) {
                (Some(a), Some(b)) => (a + b) * 0.5,
                (a, b) => a.or(b).unwrap_or(0.0),
            };
            w * widen * 0.5 / px
        };
        let dir = |i: usize| {
            let p = &self.pieces[i];
            let (dx, dy) = (p.x1 - p.x0, p.y1 - p.y0);
            let l = dx.hypot(dy);
            if l < 1e-6 { None } else { Some((dx / l, dy / l)) }
        };
        let mut last = (1.0f32, 0.0f32);
        let normals: Vec<(f32, f32)> = (0..=n)
            .map(|i| {
                let a = i.checked_sub(1).and_then(dir);
                let b = if i < n { dir(i) } else { None };
                let d = match (a, b) {
                    (Some(a), Some(b)) => {
                        let (x, y) = (a.0 + b.0, a.1 + b.1);
                        let l = x.hypot(y);
                        if l < 1e-3 { b } else { (x / l, y / l) }
                    }
                    (Some(a), None) => a,
                    (None, Some(b)) => b,
                    (None, None) => last,
                };
                last = d;
                (-d.1, d.0)
            })
            .collect();
        let corner = |i: usize, side: f32| {
            let (nx, ny) = normals[i];
            let h = half(i) * side;
            (verts[i].0 + nx * h, verts[i].1 + ny * h)
        };
        (0..n)
            .map(|i| {
                let (l0, l1, r1, r0) = (corner(i, 1.0), corner(i + 1, 1.0), corner(i + 1, -1.0), corner(i, -1.0));
                [l0.0, l0.1, l1.0, l1.1, r1.0, r1.1, r0.0, r0.1, self.pieces[i].alpha]
            })
            .collect()
    }
}

/// The pointer's look at `now` from its samples (x, y, t; oldest first), `lifted` the time the
/// pen lifted (None while it is down).
pub fn ribbon(samples: &[(f32, f32, f32)], now: f32, lifted: Option<f32>, style: Style) -> Look {
    let fade = match lifted {
        None => 1.0,
        Some(t) => (1.0 - (now - t) / style.fade_ms.max(1.0)).clamp(0.0, 1.0),
    };
    let valid: Vec<(f32, f32, f32)> = samples.iter().copied().filter(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite() && p.2 <= now + 50.0).collect();
    // The dot stays where the pen rests (for a while, see HOLD_MS), with or without a trail.
    let dot = valid.last().filter(|l| lifted.unwrap_or(now) - l.2 <= style.trail_ms.max(HOLD_MS)).map(|l| (l.0, l.1, fade));
    let live: Vec<(f32, f32, f32)> = valid.iter().copied().filter(|p| now - p.2 <= style.trail_ms).collect();
    if fade <= 0.0 || (live.len() < 2 && dot.is_none()) {
        return Look { gone: fade <= 0.0 || samples.is_empty() || lifted.is_some(), ..Look::default() };
    }
    let curve = smooth(&live);
    let mut pieces = Vec::with_capacity(curve.len());
    for w in curve.windows(2) {
        let (a, b) = (w[0], w[1]);
        // Age of the piece: 0 at the pen, 1 at the end of the trail.
        let age = if style.trail_ms.is_finite() { ((now - (a.2 + b.2) * 0.5) / style.trail_ms).clamp(0.0, 1.0) } else { 0.0 };
        let left = 1.0 - age;
        pieces.push(Piece { x0: a.0, y0: a.1, x1: b.0, y1: b.1, width: style.width * left.powf(0.6).max(0.15), alpha: fade * left.powf(1.4) });
    }
    Look { pieces, dot, gone: false }
}

/// The laser's earlier strokes that stay ([`Trail::stays`]): each as it was drawn (x, y, t),
/// whole and without its dot, until it is let go, then fading over the style's `fade_ms`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    /// The strokes, oldest first, each with when it was let go (None: still there).
    pub strokes: Vec<(Samples, Option<f32>)>,
}

/// A pointer's samples: x, y (page points), t (ms).
pub type Samples = Vec<(f32, f32, f32)>;

/// At most this many strokes stay (the oldest go first).
pub const MARKS_MAX: usize = 200;

impl Marks {
    /// A stroke done (the pen lifted): it stays.
    pub fn keep(&mut self, stroke: Vec<(f32, f32, f32)>) {
        if stroke.iter().any(|p| p.0.is_finite() && p.1.is_finite()) {
            self.strokes.push((stroke, None));
            if self.strokes.len() > MARKS_MAX {
                self.strokes.remove(0);
            }
        }
    }

    /// Everything that stays is let go at `now`: it fades.
    pub fn release(&mut self, now: f32) {
        for s in &mut self.strokes {
            s.1.get_or_insert(now);
        }
    }

    /// Strokes that still stay (not let go).
    pub fn held(&self) -> usize {
        self.strokes.iter().filter(|s| s.1.is_none()).count()
    }

    /// What to draw at `now` (each stroke a look of its own, none with a dot); strokes faded
    /// out are forgotten.
    pub fn looks(&mut self, now: f32, style: Style) -> Vec<Look> {
        let stay = Style { trail_ms: f32::INFINITY, ..style };
        self.strokes.retain(|s| s.1.is_none_or(|t| now - t < stay.fade_ms.max(1.0)));
        self.strokes
            .iter()
            .map(|(pts, released)| {
                let mut l = ribbon(pts, now, *released, stay);
                l.dot = None;
                l
            })
            .filter(|l| !l.pieces.is_empty())
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
    }
}

/// How a look shows in a `w` × `h` preview (the laser menu, the settings): a wave drawn across
/// it, the pen still down at its end; in the preview's own units (one unit a screen pixel).
pub fn preview(look: &Pointer, w: f32, h: f32) -> Look {
    let style = look.style();
    // The wave takes most of the trail's time, so a short trail shows its fading tail.
    let span = if style.trail_ms.is_finite() { (style.trail_ms * 0.9).clamp(300.0, 2000.0) } else { 1500.0 };
    let n = 40;
    let samples: Vec<(f32, f32, f32)> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            (w * (0.12 + 0.76 * t), h * (0.5 - 0.25 * (t * std::f32::consts::TAU).sin()), span * t)
        })
        .collect();
    ribbon(&samples, span, None, style)
}

/// A smooth curve through the samples: Catmull-Rom, four steps between two samples (samples
/// closer than half a point merge first, so a resting pen doesn't make knots).
fn smooth(pts: &[(f32, f32, f32)]) -> Vec<(f32, f32, f32)> {
    let mut p: Vec<(f32, f32, f32)> = Vec::with_capacity(pts.len());
    for &q in pts {
        match p.last_mut() {
            Some(l) if (q.0 - l.0).hypot(q.1 - l.1) < 0.5 => l.2 = q.2,
            _ => p.push(q),
        }
    }
    if p.len() < 3 {
        return p;
    }
    let n = p.len();
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (p[i.saturating_sub(1)], p[i], p[i + 1], p[(i + 2).min(n - 1)]);
        for k in 0..4 {
            let t = k as f32 / 4.0;
            let (t2, t3) = (t * t, t * t * t);
            let c = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
            out.push((c(p0.0, p1.0, p2.0, p3.0), c(p0.1, p1.1, p2.1, p3.1), p1.2 + (p2.2 - p1.2) * t));
        }
    }
    out.push(p[n - 1]);
    out
}

/// Remote pointers arrive in bursts (every 30 ms or so, sometimes later): their samples carry
/// the pointing device's clock. A [`Replay`] maps them onto this device's clock a little late,
/// so the pointer moves as smoothly as it was drawn instead of jumping from burst to burst.
#[derive(Debug, Clone, Default)]
pub struct Replay {
    /// Local time minus remote time, settled on the first burst.
    offset: Option<f32>,
    /// The samples on the local clock.
    pub samples: Vec<(f32, f32, f32)>,
    /// When the pen lifted (local clock).
    pub lifted: Option<f32>,
    last_remote: f32,
    /// Its earlier strokes, when its trail stays ([`Replay::stays`]).
    pub marks: Marks,
    stays: bool,
}

/// How late remote pointers are shown (ms): enough to bridge a late burst.
pub const DELAY_MS: f32 = 90.0;

/// A laser message on this sheet (none, with no samples, the pen up) lets go of the pointer's
/// strokes that stay (0.49; older apps take it for a pointer on a page they don't have and draw
/// nothing).
pub const RELEASE_SHEET: &str = "";

impl Replay {
    /// Takes a burst received at `now` (local clock); `down` false: the pen lifted after it.
    pub fn add(&mut self, burst: &[(f32, f32, f32)], down: bool, now: f32) {
        let fresh: Vec<(f32, f32, f32)> = burst.iter().copied().filter(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite() && (self.offset.is_none() || p.2 > self.last_remote)).collect();
        if let Some(&(_, _, t)) = fresh.last() {
            // A new stroke after a lift, or a clock far off: start over.
            let off = now + DELAY_MS - t;
            if self.offset.is_none_or(|o| self.lifted.is_some() || (o - off).abs() > 1000.0) {
                self.offset = Some(off);
                // A trail that stays keeps the stroke before.
                let done = std::mem::take(&mut self.samples);
                if self.stays && self.lifted.is_some() {
                    self.marks.keep(done);
                }
                self.lifted = None;
            }
            let o = self.offset.unwrap_or(off);
            self.samples.extend(fresh.iter().map(|&(x, y, t)| (x, y, t + o)));
            self.last_remote = t;
        }
        if !down {
            self.lifted = Some(self.samples.last().map_or(now, |s| s.2.max(now)));
        }
        // Keep it bounded (a pointer held down for minutes).
        if self.samples.len() > 4000 {
            self.samples.drain(..self.samples.len() - 4000);
        }
    }

    /// The look at `now` (local clock): only what has "happened" by then. A trail that stays
    /// shows its stroke whole after the lift, without the dot, until let go.
    pub fn look(&self, now: f32, style: Style) -> Look {
        let shown: Vec<(f32, f32, f32)> = self.samples.iter().copied().filter(|s| s.2 <= now).collect();
        let lifted = self.lifted.filter(|&t| t <= now);
        if shown.is_empty() {
            return Look { gone: self.samples.is_empty() && self.lifted.is_some() && self.marks.is_empty(), ..Look::default() };
        }
        if self.stays && lifted.is_some() {
            let mut l = ribbon(&shown, now, None, Style { trail_ms: f32::INFINITY, ..style });
            l.dot = None;
            return l;
        }
        ribbon(&shown, now, lifted, style)
    }

    /// Whether its trail stays ([`Trail::stays`]): set from its look.
    pub fn stays(&mut self, on: bool) {
        if self.stays && !on {
            // No longer: what stayed goes.
            self.marks.release(self.lifted.unwrap_or(0.0));
        }
        self.stays = on;
    }

    /// Its strokes that stayed are let go at `now` (the pointing device let go of them: a
    /// laser message on no sheet, see [`RELEASE_SHEET`]); the last one too once lifted.
    pub fn release(&mut self, now: f32) {
        if self.lifted.is_some() {
            let done = std::mem::take(&mut self.samples);
            self.marks.keep(done);
        }
        self.marks.release(now);
    }

    /// Everything to draw at `now`: the strokes that stay (or fade), then the current one; and
    /// whether it is all gone.
    pub fn looks(&mut self, now: f32, style: Style) -> (Vec<Look>, bool) {
        let mut out = self.marks.looks(now, style);
        let current = self.look(now, style);
        let gone = current.gone && out.is_empty();
        if !current.gone && (!current.pieces.is_empty() || current.dot.is_some()) {
            out.push(current);
        }
        (out, gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: usize, t0: f32) -> Vec<(f32, f32, f32)> {
        (0..n).map(|i| (i as f32 * 5.0, (i as f32 * 0.7).sin() * 4.0, t0 + i as f32 * 16.0)).collect()
    }

    #[test]
    fn the_trail_thins_and_fades_towards_its_end_and_the_dot_is_at_the_pen() {
        let s = line(30, 0.0);
        let now = s[29].2;
        let l = ribbon(&s, now, None, Style::SHORT);
        assert!(l.pieces.len() > 60, "smooth: several pieces between two samples");
        let (first, last) = (l.pieces[0], *l.pieces.last().unwrap());
        assert!(first.width < last.width && first.alpha < last.alpha, "{first:?} {last:?}");
        assert_eq!(l.dot.map(|d| (d.0, d.1)), Some((s[29].0, s[29].1)));
        assert!(!l.gone);
    }

    #[test]
    fn old_points_leave_the_trail_and_a_lift_fades_it_out() {
        let s = line(30, 0.0);
        // 650 ms later only the newest samples are left.
        let later = ribbon(&s, s[29].2 + 500.0, None, Style::SHORT);
        assert!(later.pieces.len() < ribbon(&s, s[29].2, None, Style::SHORT).pieces.len());
        let lift = s[29].2;
        let half = ribbon(&s, lift + 225.0, Some(lift), Style::SHORT);
        assert!((half.dot.unwrap().2 - 0.5).abs() < 0.01, "half faded");
        let done = ribbon(&s, lift + 500.0, Some(lift), Style::SHORT);
        assert!(done.gone && done.pieces.is_empty());
        // Kept: nothing ages while the pen is down.
        let keep = ribbon(&s, s[29].2 + 60_000.0, None, Style::KEEP);
        assert!(keep.pieces.iter().all(|p| p.alpha == 1.0));
    }

    #[test]
    fn a_remote_pointer_plays_back_smoothly_on_the_local_clock() {
        let mut r = Replay::default();
        // The remote clock is far from ours; bursts of two samples every 32 ms.
        let remote: Vec<(f32, f32, f32)> = (0..20).map(|i| (i as f32 * 3.0, 0.0, 90_000.0 + i as f32 * 16.0)).collect();
        for (k, burst) in remote.chunks(2).enumerate() {
            r.add(burst, true, 1000.0 + k as f32 * 32.0 + 16.0);
        }
        // At first only part of it has "happened"; later all of it.
        let early = r.look(1000.0 + 16.0 + DELAY_MS + 40.0, Style::SHORT);
        let late = r.look(1000.0 + 20.0 * 16.0 + DELAY_MS, Style::SHORT);
        assert!(early.dot.unwrap().0 < late.dot.unwrap().0);
        assert_eq!(late.dot.unwrap().0, 57.0);
        // A duplicate burst (it came twice, directly and passed on) adds nothing.
        let n = r.samples.len();
        r.add(&remote[..4], true, 1500.0);
        assert_eq!(r.samples.len(), n);
        // The lift fades it out; then it's gone.
        r.add(&[], false, 1500.0);
        assert!(r.look(5000.0, Style::SHORT).gone);
    }

    #[test]
    fn a_trail_that_stays_keeps_every_stroke_until_let_go() {
        assert!(Trail::Hover.stays() && Trail::Hold.stays() && !Trail::Keep.stays());
        assert_eq!(Trail::from_code(Trail::Hold.code()), Trail::Hold);
        assert_eq!(Trail::named("hover"), Trail::Hover);
        // A remote pointer: two strokes, both stay after their lifts, without a dot, unfaded.
        let mut r = Replay::default();
        r.stays(true);
        let a = line(10, 1000.0);
        let b: Vec<(f32, f32, f32)> = line(10, 3000.0).into_iter().map(|p| (p.0, p.1 + 50.0, p.2)).collect();
        r.add(&a, false, 100.0);
        r.add(&b, false, 2100.0);
        let (looks, gone) = r.looks(60_000.0, Trail::Hold.style());
        assert!(!gone && looks.len() == 2, "{} looks", looks.len());
        assert!(looks.iter().all(|l| l.dot.is_none() && l.pieces.iter().all(|p| p.alpha == 1.0)));
        // Let go: they fade, then they're gone.
        r.release(60_000.0);
        let (fading, _) = r.looks(60_600.0, Trail::Hold.style());
        assert!(fading.len() == 2 && fading.iter().all(|l| l.pieces.iter().all(|p| p.alpha < 0.6)));
        let (none, gone) = r.looks(62_000.0, Trail::Hold.style());
        assert!(none.is_empty() && gone);
        // Marks on their own: kept, counted, let go.
        let mut m = Marks::default();
        m.keep(a.clone());
        m.keep(Vec::new());
        assert_eq!(m.held(), 1);
        m.release(10.0);
        assert_eq!(m.held(), 0);
        // A short trail forgets the stroke before, as ever.
        let mut short = Replay::default();
        short.add(&a, false, 100.0);
        short.add(&b, true, 2100.0);
        assert_eq!(short.looks(2200.0, Style::SHORT).0.len(), 1);
    }

    #[test]
    fn the_trail_is_drawn_as_pieces_that_meet_without_overlapping() {
        let s = line(30, 0.0);
        let l = ribbon(&s, s[29].2, None, Style::SHORT);
        let q = l.quads(2.0, 1.0);
        assert_eq!(q.len(), l.pieces.len());
        for w in q.windows(2) {
            // This piece's far corners are the next one's near corners.
            assert_eq!((w[0][2], w[0][3], w[0][4], w[0][5]), (w[1][0], w[1][1], w[1][6], w[1][7]));
        }
        // At the pen the trail is `width` screen px wide: 2 page points at 2 px per point.
        let last = q[q.len() - 1];
        let w = (last[2] - last[4]).hypot(last[3] - last[5]);
        assert!((w - 2.0).abs() < 0.3, "{w}");
        assert!(l.quads(0.0, 1.0).is_empty());
    }

    #[test]
    fn guests_get_their_own_steady_colours() {
        assert_eq!(colour("anyone", false), OWN);
        let c = colour("guest-1", true);
        assert_ne!(c, OWN);
        assert_eq!(c, colour("guest-1", true));
    }

    #[test]
    fn the_look_choices_keep_their_names_and_numbers_and_hostile_values_are_made_safe() {
        for t in Trail::ALL {
            assert_eq!(Trail::named(t.name()), t);
            assert_eq!(Trail::from_code(t.code()), t);
        }
        assert_eq!((Trail::named("?"), Trail::from_code(200)), (Trail::Short, Trail::Short), "a newer app's trail: the short one");
        assert_eq!((Trail::Dot.code(), Trail::Short.code(), Trail::Long.code(), Trail::Keep.code()), (0, 1, 2, 3), "the wire's numbers never change");
        assert_eq!(Style::named("short"), Style::SHORT, "the old setting's names still work");
        assert_eq!(Style::named("keep"), Style::KEEP);
        let d = Pointer::default();
        assert_eq!((d.colour, d.size, d.trail), (OWN, 1.0, Trail::Short), "red, the standard size, the short trail: as before");
        assert_eq!((COLOURS[0], SIZES.contains(&1.0)), (OWN, true));
        let bad = Pointer::from_wire(0x0000_FF00, f32::NAN, 9);
        assert_eq!((bad.colour, bad.size, bad.trail), (0xFF00_FF00, 1.0, Trail::Short), "opaque, standard size");
        assert_eq!(Pointer::new(OWN, 100.0, Trail::Dot).size, 4.0);
        assert_eq!(Pointer::new(OWN, 0.0, Trail::Dot).size, 0.25);
    }

    #[test]
    fn red_goes_as_automatic_so_guests_keep_their_colours_and_a_chosen_colour_shows_everywhere() {
        let red = Pointer::default();
        assert_eq!(red.wire_colour(), AUTO);
        let arrived = Pointer::from_wire(red.wire_colour(), red.size, red.trail.code());
        assert_eq!(arrived.shown_colour("tablet", false), OWN, "the presenter: red");
        assert_eq!(arrived.shown_colour("guest-1", true), colour("guest-1", true), "a guest: its own colour");
        let green = Pointer::new(COLOURS[1], 1.6, Trail::Long);
        let arrived = Pointer::from_wire(green.wire_colour(), green.size, green.trail.code());
        assert_eq!(arrived, green);
        assert_eq!((arrived.shown_colour("tablet", false), arrived.shown_colour("guest-1", true)), (COLOURS[1], COLOURS[1]));
        // An app that sends no look: red (or the guest's colour) with this device's trail.
        let unknown = Pointer::unknown(&green);
        assert_eq!((unknown.shown_colour("laptop", false), unknown.size, unknown.trail), (OWN, 1.0, Trail::Long));
    }

    #[test]
    fn the_size_scales_dot_and_trail_and_the_dot_only_look_leaves_no_trail() {
        let s = line(30, 0.0);
        let now = s[29].2;
        let big = Pointer::new(OWN, 1.6, Trail::Short).style();
        assert_eq!((big.width, big.dot), (Style::SHORT.width * 1.6, Style::SHORT.dot * 1.6));
        let q = ribbon(&s, now, None, big).quads(2.0, 1.0);
        let last = q[q.len() - 1];
        let w = (last[2] - last[4]).hypot(last[3] - last[5]);
        assert!((w - 3.2).abs() < 0.4, "6.4 px at 2 px per point: {w}");
        // Only the dot: no trail, the dot at the pen; it stays while the pen rests.
        let dot = ribbon(&s, now, None, Style::DOT);
        assert!(dot.pieces.is_empty());
        assert_eq!(dot.dot, Some((s[29].0, s[29].1, 1.0)));
        assert!(ribbon(&s, now + 3000.0, None, Style::DOT).dot.is_some(), "a resting pointer keeps its dot");
        assert!(ribbon(&s, now + 3000.0, None, Style::SHORT).dot.is_some(), "with a trail too (it went after 650 ms before)");
        assert!(ribbon(&s, now + HOLD_MS + 100.0, None, Style::DOT).dot.is_none(), "a lift lost on the way: the dot goes after a while");
        // Lifted: it fades out quickly.
        let lift = now + 10.0;
        assert!(ribbon(&s, lift + 150.0, Some(lift), Style::DOT).dot.is_some_and(|d| (d.2 - 0.5).abs() < 0.01));
        assert!(ribbon(&s, lift + 400.0, Some(lift), Style::DOT).gone);
    }

    #[test]
    fn the_preview_shows_each_trail_inside_its_box() {
        for t in Trail::ALL {
            let l = preview(&Pointer::new(OWN, 1.0, t), 200.0, 60.0);
            let (x, y, a) = l.dot.expect("the dot");
            assert!((0.0..=200.0).contains(&x) && (0.0..=60.0).contains(&y) && a == 1.0);
            assert!(l.pieces.iter().all(|p| (0.0..=200.0).contains(&p.x0) && (0.0..=60.0).contains(&p.y0)));
            assert_eq!(l.pieces.is_empty(), t == Trail::Dot, "{t:?}");
        }
        // The short trail fades towards its end, the whole way doesn't.
        let short = preview(&Pointer::default(), 200.0, 60.0);
        assert!(short.pieces[0].alpha < 0.3);
        let keep = preview(&Pointer::new(OWN, 1.0, Trail::Keep), 200.0, 60.0);
        assert!(keep.pieces.iter().all(|p| p.alpha == 1.0));
    }

    #[test]
    fn hostile_samples_draw_nothing_bad() {
        let bad = [(f32::NAN, 0.0, 0.0), (0.0, f32::INFINITY, 1.0), (1.0, 1.0, f32::NAN)];
        let l = ribbon(&bad, 10.0, None, Style::SHORT);
        assert!(l.pieces.is_empty() && l.dot.is_none());
        let mut r = Replay::default();
        r.add(&bad, true, 0.0);
        assert!(r.samples.is_empty());
    }
}
