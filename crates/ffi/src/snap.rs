//! Shapes and arrowheads while the pen draws (core `snap`, `shapes`, `arrows`): the Android
//! tablet asks the same rules as n0te Tablet. Samples are packed (x, y, pressure, t) as
//! everywhere in the FFI.

use std::sync::{Arc, Mutex};

use n0te_core::arrows::{Ends, LineEnd, LineStroke};
use n0te_core::ink::Rect;
use n0te_core::snap::{self, Held, Hold, Options, Rest};

use crate::{pack_points, points_of};

/// A stroke on the page as a line a head may sit at the end of: its box (x0, y0, x1, y1) and its
/// `FfiStroke.ends` (9 numbers, empty when it has none).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiLineStroke {
    pub bounds: Vec<f32>,
    pub ends: Vec<f32>,
}

/// What the user has switched on: shapes, arrows, and whether the pen tool (not the marker)
/// draws (only it makes heads at a line's end).
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct FfiSnapOptions {
    pub shapes: bool,
    pub arrows: bool,
    pub pen: bool,
}

/// What a stroke became: its kind ("line", "triangle", "rectangle", "quad", "polygon",
/// "ellipse", "arrow", "arc"), its samples, the index (into the lines passed) of an earlier barb
/// stroke that goes, and (from a hold, for a line or closed shape) what moving the held pen does.
#[derive(uniffi::Record)]
pub struct FfiSnap {
    pub kind: String,
    pub samples: Vec<u8>,
    pub delete: Option<u32>,
    pub held: Option<Arc<SnapHeld>>,
}

/// Moving the held pen changed the snapped stroke: its new samples (null: as it shows), a tick
/// (a new angle step, a square or circle), a wiggle that freed (true) or caught (false) the line.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiHeldUpdate {
    pub samples: Option<Vec<u8>>,
    pub tick: bool,
    pub freed: Option<bool>,
}

/// A snapped stroke while the pen stays down (core `snap::Held`).
#[derive(uniffi::Object)]
pub struct SnapHeld(Mutex<Held>);

#[uniffi::export]
impl SnapHeld {
    /// The pen at (x, y) (sheet points) at `t_ms` (since the stroke began); `scale`: screen px
    /// per sheet point, `density`: screen px per dp.
    pub fn pen_at(&self, x: f32, y: f32, t_ms: u32, scale: f32, density: f32) -> FfiHeldUpdate {
        let u = self.0.lock().unwrap_or_else(|e| e.into_inner()).pen_at(x, y, t_ms, scale, density);
        FfiHeldUpdate { samples: u.points.map(|p| pack_points(&p)), tick: u.tick, freed: u.freed }
    }

    /// Whether a wiggle let the held line go free of the angle steps.
    pub fn free(&self) -> bool {
        matches!(&*self.0.lock().unwrap_or_else(|e| e.into_inner()), Held::Line(l) if l.free())
    }
}

/// Where the pen rests while it draws, and when to look at the stroke again (core `snap::Rest`).
#[derive(uniffi::Object)]
pub struct SnapRest(Mutex<Rest>);

#[uniffi::export]
impl SnapRest {
    /// The pen went down at (x, y) (sheet points) at `t_ms` (since the stroke began).
    #[uniffi::constructor]
    pub fn new(x: f32, y: f32, t_ms: u32) -> Arc<Self> {
        Arc::new(SnapRest(Mutex::new(Rest::new(x, y, t_ms))))
    }

    /// The pen at (x, y) at `t_ms`: true when it moved off where it rested (the checks start over).
    pub fn moved(&self, x: f32, y: f32, t_ms: u32, still: f32) -> bool {
        self.lock().moved(x, y, t_ms, still)
    }

    /// The hold check due at `now_ms` (0 shape, 1 arrow; it counts as run), or null.
    pub fn due(&self, now_ms: u32, arrows: bool) -> Option<u8> {
        self.lock().due(now_ms, arrows).map(|h| match h {
            Hold::Shape => 0,
            Hold::Arrow => 1,
        })
    }

    /// When the next check is due (ms since the stroke began).
    pub fn next_due(&self) -> u32 {
        self.lock().next_due()
    }

    /// How long the pen has rested at `now_ms`.
    pub fn held_ms(&self, now_ms: u32) -> u32 {
        self.lock().held_ms(now_ms)
    }

    /// The stroke goes on on another page from (x, y) (that page's points).
    pub fn relocate(&self, x: f32, y: f32) {
        self.lock().relocate(x, y)
    }
}

impl SnapRest {
    fn lock(&self) -> std::sync::MutexGuard<'_, Rest> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// How far (sheet points) the pen may tremble and still rest: 6 screen px or a millimetre of
/// glass (`px_per_mm`), whichever is more, at `scale` screen px per sheet point.
#[uniffi::export]
pub fn snap_still(scale: f32, px_per_mm: f32) -> f32 {
    snap::still(scale, px_per_mm)
}

fn lines_of(lines: &[FfiLineStroke]) -> Vec<LineStroke> {
    lines
        .iter()
        .map(|l| {
            let b = &l.bounds;
            let bounds = if b.len() >= 4 { Rect::new(b[0], b[1], b[2], b[3]) } else { Rect::EMPTY };
            let e = &l.ends;
            let ends = (e.len() >= 9).then(|| Ends { start: LineEnd { x: e[0], y: e[1], dx: e[2], dy: e[3] }, end: LineEnd { x: e[4], y: e[5], dx: e[6], dy: e[7] }, len: e[8] });
            LineStroke { bounds, ends }
        })
        .collect()
}

fn options(o: FfiSnapOptions) -> Options {
    Options { shapes: o.shapes, arrows: o.arrows, pen: o.pen }
}

fn snapped(s: snap::Snap, pen: Option<(f32, f32)>) -> FfiSnap {
    let held = pen.and_then(|(x, y)| Held::new(&s.shape, x, y)).map(|h| Arc::new(SnapHeld(Mutex::new(h))));
    FfiSnap { kind: s.shape.kind.name().to_string(), samples: pack_points(&s.shape.points), delete: s.delete.map(|d| d as u32), held }
}

/// A hold check (`arrow`: the arrow hold, else the shape hold) on the stroke drawn so far: what
/// it becomes, or null (it goes on as drawn).
#[uniffi::export]
pub fn snap_on_hold(arrow: bool, samples: Vec<u8>, still: f32, lines: Vec<FfiLineStroke>, options_: FfiSnapOptions) -> Option<FfiSnap> {
    let pts = points_of(&samples);
    let hold = if arrow { Hold::Arrow } else { Hold::Shape };
    let pen = pts.last().map(|p| (p.x, p.y));
    snap::on_hold(hold, &pts, still, &lines_of(&lines), options(options_)).map(|s| snapped(s, pen))
}

/// The pen lifted after resting `held_ms` at the end of a stroke that did not snap: what it
/// becomes, or null (stored as drawn).
#[uniffi::export]
pub fn snap_on_lift(samples: Vec<u8>, still: f32, held_ms: u32, lines: Vec<FfiLineStroke>, options_: FfiSnapOptions) -> Option<FfiSnap> {
    let pts = points_of(&samples);
    snap::on_lift(&pts, still, held_ms, &lines_of(&lines), options(options_)).map(|s| snapped(s, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use n0te_core::ink::InkPoint;

    fn pack(pts: &[(f32, f32)], rest: usize) -> Vec<u8> {
        let mut v: Vec<InkPoint> = Vec::new();
        for w in pts.windows(2) {
            for k in 0..40 {
                let f = k as f32 / 40.0;
                v.push(InkPoint { x: w[0].0 + (w[1].0 - w[0].0) * f, y: w[0].1 + (w[1].1 - w[0].1) * f, pressure: 0.5, t_ms: v.len() as u32 * 8 });
            }
        }
        let l = pts[pts.len() - 1];
        for _ in 0..=rest {
            v.push(InkPoint { x: l.0, y: l.1, pressure: 0.5, t_ms: v.len() as u32 * 8 });
        }
        pack_points(&v)
    }

    #[test]
    fn a_held_rectangle_snaps_and_its_corner_follows_the_pen() {
        let o = FfiSnapOptions { shapes: true, arrows: true, pen: true };
        let rect = pack(&[(100.0, 100.0), (300.0, 100.0), (300.0, 220.0), (100.0, 220.0), (100.0, 100.0)], 10);
        let s = snap_on_hold(false, rect.clone(), snap_still(1.0, 0.0), vec![], o).expect("a rectangle");
        assert_eq!(s.kind, "rectangle");
        assert_eq!(s.samples.len() % 16, 0);
        let held = s.held.expect("held: its corner follows");
        assert!(held.pen_at(101.0, 101.0, 900, 1.0, 1.0).samples.is_none(), "a little play");
        assert!(held.pen_at(80.0, 90.0, 950, 1.0, 1.0).samples.is_some());
        assert!(!held.free());
        // Lifted without a rest: as drawn; after one: the same rectangle.
        assert!(snap_on_lift(rect.clone(), 6.0, 100, vec![], o).is_none());
        let lifted = snap_on_lift(rect, 6.0, 700, vec![], o).expect("after a rest");
        assert_eq!((lifted.kind.as_str(), lifted.held.is_none()), ("rectangle", true));
    }

    #[test]
    fn the_rest_says_when_to_look_and_heads_find_their_line() {
        let r = SnapRest::new(0.0, 0.0, 0);
        assert_eq!((r.due(400, true), r.due(500, true), r.due(560, true), r.next_due()), (None, Some(0), None, 600));
        assert_eq!(r.due(950, true), Some(1));
        assert!(r.moved(30.0, 0.0, 1000, 6.0));
        assert_eq!(r.held_ms(1200), 200);
        // A V at the end of a line: a head at the arrow hold.
        let line = FfiLineStroke { bounds: vec![100.0, 198.0, 300.0, 204.0], ends: vec![100.0, 200.0, 1.0, 0.0, 300.0, 202.0, -1.0, 0.0, 200.0] };
        let vee = pack(&[(282.0, 186.0), (302.0, 199.0), (279.0, 217.0)], 0);
        let o = FfiSnapOptions { shapes: true, arrows: true, pen: true };
        assert!(snap_on_hold(false, vee.clone(), 6.0, vec![line.clone()], o).is_none(), "waits for the arrow hold");
        assert_eq!(snap_on_hold(true, vee, 6.0, vec![line], o).map(|s| s.kind).as_deref(), Some("arrow"));
    }
}
