//! The drawing instruments for the tablet (core `instruments`): ruler, Geodreieck, protractor,
//! compass. `kind`: 0 ruler, 1 Geodreieck, 2 protractor; `scale`: its size (1 true size; its
//! millimetres stay page millimetres).

use n0te_core::instruments::{self, Compass, Instrument, Kind};

fn kind(k: u8) -> Kind {
    match k {
        1 => Kind::SetSquare,
        2 => Kind::Protractor,
        _ => Kind::Ruler,
    }
}

fn at(k: u8, cx: f32, cy: f32, angle: f32, scale: f32) -> Instrument {
    Instrument { kind: kind(k), cx, cy, angle, scale }
}

/// How an instrument looks, in its own coordinates (draw it translated to its point and turned
/// by its angle): the `outline` (x, y pairs), the scale's `marks` (x0, y0, x1, y1, level) and
/// numbers.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiInstrumentShape {
    pub outline: Vec<f32>,
    pub edges: Vec<f32>,
    pub marks: Vec<f32>,
    pub labels: Vec<FfiScaleLabel>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiScaleLabel {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub turn: f32,
    pub size: f32,
}

#[uniffi::export]
pub fn instrument_shape(kind: u8, scale: f32) -> FfiInstrumentShape {
    let i = at(kind, 0.0, 0.0, 0.0, scale);
    let (marks, labels) = i.scale();
    FfiInstrumentShape {
        outline: i.outline().into_iter().flat_map(|(x, y)| [x, y]).collect(),
        edges: i.edges().into_iter().flat_map(|(a, b)| [a.0, a.1, b.0, b.1]).collect(),
        marks: marks.into_iter().flat_map(|m| [m.a.0, m.a.1, m.b.0, m.b.1, m.level as f32]).collect(),
        labels: labels.into_iter().map(|l| FfiScaleLabel { x: l.x, y: l.y, text: l.text, turn: l.turn, size: l.size }).collect(),
    }
}

#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn instrument_contains(kind: u8, cx: f32, cy: f32, angle: f32, scale: f32, x: f32, y: f32) -> bool {
    at(kind, cx, cy, angle, scale).contains(x, y)
}

/// The edge a pen at (x, y) is at, within `tol` page points: its index, or -1.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn instrument_edge_at(kind: u8, cx: f32, cy: f32, angle: f32, scale: f32, x: f32, y: f32, tol: f32) -> i32 {
    at(kind, cx, cy, angle, scale).edge_at(x, y, tol).map_or(-1, |e| e as i32)
}

/// (x, y) moved onto edge `edge`, half a line `width` outside it.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn instrument_snap(kind: u8, cx: f32, cy: f32, angle: f32, scale: f32, x: f32, y: f32, edge: u32, width: f32) -> Vec<f32> {
    let (sx, sy) = at(kind, cx, cy, angle, scale).snap(x, y, edge as usize, width);
    vec![sx, sy]
}

/// The angle turned to `raw`, snapping (ruler 45°, the others 15°).
#[uniffi::export]
pub fn instrument_turned(kind: u8, raw: f32) -> f32 {
    at(kind, 0.0, 0.0, 0.0, 1.0).turned_to(raw).angle
}

/// The angle as it reads on the instrument (whole degrees 0–359, counter-clockwise as on paper).
#[uniffi::export]
pub fn instrument_shown_degrees(angle: f32) -> i32 {
    instruments::shown_degrees(angle)
}

/// The instrument angle (radians) for `deg` as people read it (its angle field).
#[uniffi::export]
pub fn instrument_angle_of_degrees(deg: f32) -> f32 {
    instruments::angle_of_degrees(deg)
}

/// Degrees typed into the angle field ("45", "45°", "45,5", "-30"), else null.
#[uniffi::export]
pub fn instrument_parse_degrees(text: String) -> Option<f32> {
    instruments::parse_degrees(&text)
}

/// What the degree scale reads at (x, y) (Geodreieck, protractor), else null.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn instrument_reads(kind: u8, cx: f32, cy: f32, angle: f32, scale: f32, x: f32, y: f32) -> Option<f32> {
    at(kind, cx, cy, angle, scale).reads(x, y)
}

/// "An Ansicht anpassen": the instrument sized and placed to lie whole in the middle of the
/// visible area (x0, y0, x1, y1, page points): (cx, cy, angle, scale).
#[uniffi::export]
pub fn instrument_fitted(kind: u8, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<f32> {
    let f = at(kind, 0.0, 0.0, 0.0, 1.0).fitted(n0te_core::ink::Rect::new(x0, y0, x1, y1));
    vec![f.cx, f.cy, f.angle, f.size()]
}

/// The instrument made `new_scale` times true size about the page point (px, py) (a pinch):
/// (cx, cy, scale).
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn instrument_scaled_about(kind: u8, cx: f32, cy: f32, angle: f32, scale: f32, new_scale: f32, px: f32, py: f32) -> Vec<f32> {
    let s = at(kind, cx, cy, angle, scale).scaled_about(new_scale, px, py);
    vec![s.cx, s.cy, s.size()]
}

/// Where the grip that resizes it is (instrument coordinates, x, y).
#[uniffi::export]
pub fn instrument_grip(kind: u8, scale: f32) -> Vec<f32> {
    let (x, y) = at(kind, 0.0, 0.0, 0.0, scale).grip();
    vec![x, y]
}

/// The size its grip dragged from (fx, fy) to (tx, ty) (page points) makes.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn instrument_grip_dragged(kind: u8, cx: f32, cy: f32, scale: f32, fx: f32, fy: f32, tx: f32, ty: f32) -> f32 {
    at(kind, cx, cy, 0.0, scale).grip_dragged((fx, fy), (tx, ty)).size()
}

/// The compass's arc round (cx, cy) with radius `r` from angle `a0` turning by `sweep`, as
/// stroke samples (packed x, y, pressure, t).
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn compass_arc(cx: f32, cy: f32, r: f32, a0: f32, sweep: f32, pressure: f32, t0: u32, t1: u32) -> Vec<u8> {
    crate::pack_points(&Compass { cx, cy, r }.arc(a0, sweep, pressure, t0, t1))
}

/// The radius as it reads ("3,5 cm").
#[uniffi::export]
pub fn compass_label(r: f32) -> String {
    Compass { cx: 0.0, cy: 0.0, r }.label(false)
}

/// A compass radius snapped to half centimetres, or whole squares (`square` > 0).
#[uniffi::export]
pub fn compass_snap_radius(r: f32, square: f32) -> f32 {
    instruments::snap_radius(r, (square > 0.0).then_some(square))
}

/// Where a pin snaps near (x, y): stroke ends and crossings of straight strokes, from each
/// stroke's `ends` (x0, y0, x1, y1, length: 5 numbers each); empty when nothing is near.
#[uniffi::export]
pub fn snap_pin(ends: Vec<f32>, x: f32, y: f32, radius: f32) -> Vec<f32> {
    let s: Vec<((f32, f32), (f32, f32), f32)> = ends.chunks_exact(5).map(|c| ((c[0], c[1]), (c[2], c[3]), c[4])).collect();
    instruments::snap_point_ends(&s, x, y, radius).map(|(a, b)| vec![a, b]).unwrap_or_default()
}

/// The paint bucket: the area a tap at (x, y) fills on a page `area` (x0, y0, x1, y1), bounded
/// by the strokes' outlines (`walls`), gaps narrower than 2 × `gap` closed: the samples of a
/// fill stroke (packed x, y, pressure, t), empty when the area isn't closed.
#[uniffi::export]
pub fn fill_region(walls: Vec<Vec<f32>>, x: f32, y: f32, area: Vec<f32>, gap: f32) -> Vec<u8> {
    if area.len() < 4 {
        return Vec::new();
    }
    let r = n0te_core::ink::Rect::new(area[0], area[1], area[2], area[3]);
    match n0te_core::fill::region(&walls, x, y, r, gap) {
        Some(poly) => crate::pack_points(&poly.into_iter().map(|(x, y)| n0te_core::ink::InkPoint { x, y, pressure: 0.5, t_ms: 0 }).collect::<Vec<_>>()),
        None => Vec::new(),
    }
}
