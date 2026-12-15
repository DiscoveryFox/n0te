//! Presenting a slide (core `present`): the fit modes and where the controls go.

use n0te_core::ink::Rect;
use n0te_core::present::{self, Cluster, Fit, Place};

/// A presented slide laid out on the screen (rectangles as x0, y0, x1, y1): the slide's view
/// `area`, the `slide` as it first shows, the scale across and down, the controls' rectangle,
/// `right`: a column at the right side (else a row at the bottom), `over`: over the slide.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiStage {
    pub area: Vec<f32>,
    pub slide: Vec<f32>,
    pub scale_x: f32,
    pub scale_y: f32,
    pub controls: Vec<f32>,
    pub right: bool,
    pub over: bool,
}

fn rect(r: Rect) -> Vec<f32> {
    vec![r.x0, r.y0, r.x1, r.y1]
}

/// Lays out a slide (`slide_w` × `slide_h`) presented on `screen` (x0, y0, x1, y1: the safe
/// area) fitted by `fit` ("fit", "width", "height", "fill", "stretch"; else "fit"), with the
/// controls as a row (`row_w` × `row_h`) or a column (`column_w` × `column_h`; 0: only a row),
/// `gap` around them; `hide`: "Knöpfe ausblenden".
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn present_stage(fit: String, screen: Vec<f32>, slide_w: f32, slide_h: f32, row_w: f32, row_h: f32, column_w: f32, column_h: f32, gap: f32, hide: bool) -> FfiStage {
    let s = |i: usize| screen.get(i).copied().unwrap_or(0.0);
    let screen = Rect::new(s(0), s(1), s(2), s(3));
    let column = (column_w > 0.0 && column_h > 0.0).then_some((column_w, column_h));
    let st = present::stage(screen, (slide_w, slide_h), Fit::from_key(&fit), Cluster { row: (row_w, row_h), column, gap }, hide);
    FfiStage { area: rect(st.area), slide: rect(st.slide), scale_x: st.scale.0, scale_y: st.scale.1, controls: rect(st.controls), right: st.place == Place::Right, over: st.over }
}

/// The old and the new slide at `t` (0…1) of a change by `transition` ("none", "fade",
/// "slide", "zoom"; else none), `forward` to the next one, `vertical` top to bottom: [old dx,
/// dy, scale, alpha, new dx, dy, scale, alpha] (dx, dy: shares of the screen).
#[uniffi::export]
pub fn present_looks(transition: String, t: f32, forward: bool, vertical: bool) -> Vec<f32> {
    let (o, n) = present::looks(present::Transition::from_key(&transition), t, forward, vertical);
    vec![o.dx, o.dy, o.scale, o.alpha, n.dx, n.dy, n.scale, n.alpha]
}
