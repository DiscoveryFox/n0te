//! Presenting a slide (slide mode's "Präsentieren", on every device): how the slide fills the
//! screen and where its controls go, so that they never cover it.
//!
//! The fit modes: "Einpassen" (the largest size showing the whole slide), "An Breite" and
//! "An Höhe" (that side fills, the other may scroll), "Füllen" (covers the screen, its edges
//! cropped, pannable) and "Strecken" (fills the screen exactly, across and down scaled
//! differently).
//!
//! The controls (a row at the bottom, or a column at the right side) take a strip of the screen,
//! the one that leaves the slide larger: where the slide leaves a band with room for them (a wide
//! slide on a taller screen, a page on a wide one) the strip costs nothing. Hidden controls
//! ("Knöpfe ausblenden") leave the slide the whole screen; brought back, they go into a band
//! that has room, else over the slide.

use crate::ink::Rect;

/// How a slide fills the screen while presenting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    /// "Einpassen": the largest size showing the whole slide.
    #[default]
    Whole,
    /// "An Breite": the width fills, the height may scroll.
    Width,
    /// "An Höhe": the height fills, the width may scroll.
    Height,
    /// "Füllen": covers the screen, the edges cropped (pannable).
    Fill,
    /// "Strecken": fills the screen exactly, across and down scaled differently (distorts).
    Stretch,
}

impl Fit {
    pub const ALL: [Fit; 5] = [Fit::Whole, Fit::Width, Fit::Height, Fit::Fill, Fit::Stretch];

    /// The settings' word for it.
    pub fn key(self) -> &'static str {
        match self {
            Fit::Whole => "fit",
            Fit::Width => "width",
            Fit::Height => "height",
            Fit::Fill => "fill",
            Fit::Stretch => "stretch",
        }
    }

    /// From the settings' word (anything else, e.g. from a newer app: "Einpassen").
    pub fn from_key(s: &str) -> Fit {
        Fit::ALL.into_iter().find(|f| f.key() == s).unwrap_or_default()
    }

    /// Screen pixels per slide point, across and down (the same unless stretched), fitting a
    /// slide of `slide` (w, h) into an area of `area` (w, h).
    pub fn scale(self, area: (f32, f32), slide: (f32, f32)) -> (f32, f32) {
        let sx = area.0.max(0.0) / slide.0.max(1e-3);
        let sy = area.1.max(0.0) / slide.1.max(1e-3);
        let s = match self {
            Fit::Whole => sx.min(sy),
            Fit::Width => sx,
            Fit::Height => sy,
            Fit::Fill => sx.max(sy),
            Fit::Stretch => return (sx, sy),
        };
        (s, s)
    }
}

/// Where a slide lies fitted into `area` (screen coordinates): centred, except that a slide
/// taller than the area starts at its top (it is read from there; one wider than the area is
/// cropped equally at both sides). Returns the slide's rectangle on the screen and the scale.
pub fn fitted(area: Rect, slide: (f32, f32), fit: Fit) -> (Rect, (f32, f32)) {
    let scale = fit.scale((area.width(), area.height()), slide);
    (placed(area, (slide.0 * scale.0, slide.1 * scale.1)), scale)
}

/// Where a slide of `size` (screen px) lies in `area`: centred, a taller one from its top.
pub fn placed(area: Rect, size: (f32, f32)) -> Rect {
    let (w, h) = size;
    let x = area.x0 + (area.width() - w) / 2.0;
    let y = if h <= area.height() + 0.01 { area.y0 + (area.height() - h) / 2.0 } else { area.y0 };
    Rect { x0: x, y0: y, x1: x + w, y1: y + h }
}

/// The presenting controls' size: as a row (w, h), as a column (w, h; None: only as a row, as
/// the editing bar), and the room kept between them and the screen's edge and the slide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cluster {
    pub row: (f32, f32),
    pub column: Option<(f32, f32)>,
    pub gap: f32,
}

/// Where the controls go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A row at the bottom.
    Bottom,
    /// A column at the right side.
    Right,
}

/// A presented slide laid out on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage {
    /// Where the slide's view lies: the screen, or the screen less the controls' strip.
    pub area: Rect,
    /// The slide on the screen as it first shows (see [`fitted`]; may reach past the area).
    pub slide: Rect,
    /// Screen pixels per slide point, across and down.
    pub scale: (f32, f32),
    pub place: Place,
    /// The controls' rectangle on the screen.
    pub controls: Rect,
    /// The controls lie over the slide (hidden ones brought back where no band has room).
    pub over: bool,
}

/// Lays out a slide of `slide` (w, h, any unit) presented on `screen` (the part of the screen
/// the app may use: cut-outs left out), fitted by `fit`, with the controls `cluster`; `hide`:
/// "Knöpfe ausblenden" (the slide takes the whole screen, the controls float when shown).
pub fn stage(screen: Rect, slide: (f32, f32), fit: Fit, cluster: Cluster, hide: bool) -> Stage {
    let g = cluster.gap;
    let row = cluster.row;
    let bottom_rect = |r: Rect| {
        let x = (r.x0 + r.x1) / 2.0 - row.0 / 2.0;
        Rect { x0: x, y0: r.y1 - g - row.1, x1: x + row.0, y1: r.y1 - g }
    };
    let right_rect = |r: Rect, col: (f32, f32)| {
        let y = (r.y0 + r.y1) / 2.0 - col.1 / 2.0;
        Rect { x0: r.x1 - g - col.0, y0: y, x1: r.x1 - g, y1: y + col.1 }
    };
    // A column only where it fits up the screen; a row that doesn't fit across is still a row
    // when there is nothing better.
    let column = cluster.column.filter(|c| c.1 + 2.0 * g <= screen.height());
    let row_fits = row.0 + 2.0 * g <= screen.width();
    if hide {
        let (s, scale) = fitted(screen, slide, fit);
        let (place, controls, over) = if row_fits && screen.y1 - s.y1 >= row.1 + 2.0 * g {
            (Place::Bottom, bottom_rect(screen), false)
        } else if let Some(c) = column.filter(|c| screen.x1 - s.x1 >= c.0 + 2.0 * g) {
            (Place::Right, right_rect(screen, c), false)
        } else {
            (Place::Bottom, bottom_rect(screen), true)
        };
        return Stage { area: screen, slide: s, scale, place, controls, over };
    }
    let below = Rect { y1: (screen.y1 - row.1 - 2.0 * g).max(screen.y0), ..screen };
    let (s_below, k_below) = fitted(below, slide, fit);
    let bottom = Stage { area: below, slide: s_below, scale: k_below, place: Place::Bottom, controls: bottom_rect(screen), over: false };
    let Some(c) = column else { return bottom };
    let beside = Rect { x1: (screen.x1 - c.0 - 2.0 * g).max(screen.x0), ..screen };
    let (s_beside, k_beside) = fitted(beside, slide, fit);
    let right = Stage { area: beside, slide: s_beside, scale: k_beside, place: Place::Right, controls: right_rect(screen, c), over: false };
    // The larger slide (its area on the screen); the bottom when it is as large.
    let size = |k: (f32, f32)| k.0 * k.1;
    if !row_fits || size(k_beside) > size(k_below) * 1.0001 { right } else { bottom }
}

/// How one slide gives way to the next while presenting (the settings' "Übergang").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Transition {
    /// At once.
    #[default]
    None,
    /// The new slide fades in over the old one.
    Fade,
    /// The slides move: the new one pushes the old one out (left to right, or top to bottom).
    Slide,
    /// The old one grows and fades, the new one comes from a little smaller.
    Zoom,
}

impl Transition {
    pub const ALL: [Transition; 4] = [Transition::None, Transition::Fade, Transition::Slide, Transition::Zoom];

    /// The settings' word for it.
    pub fn key(self) -> &'static str {
        match self {
            Transition::None => "none",
            Transition::Fade => "fade",
            Transition::Slide => "slide",
            Transition::Zoom => "zoom",
        }
    }

    /// From the settings' word (anything else, e.g. from a newer app: none).
    pub fn from_key(s: &str) -> Transition {
        Transition::ALL.into_iter().find(|t| t.key() == s).unwrap_or_default()
    }
}

/// How a slide looks during a change: moved by `dx`, `dy` (shares of the screen), scaled by
/// `scale` about its middle, `alpha` see-through (1: solid).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    pub alpha: f32,
}

impl Look {
    /// As it is when no change runs.
    pub const SHOWN: Look = Look { dx: 0.0, dy: 0.0, scale: 1.0, alpha: 1.0 };
    pub const GONE: Look = Look { dx: 0.0, dy: 0.0, scale: 1.0, alpha: 0.0 };
}

/// Slow at the start and the end (smoothstep), `t` in 0…1.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The old and the new slide at `t` of a change (0: it starts, 1: done). `forward`: to the
/// next slide (it comes from the right, or from below with `vertical`); back: from the other
/// side.
pub fn looks(tr: Transition, t: f32, forward: bool, vertical: bool) -> (Look, Look) {
    let e = ease(t);
    if t >= 1.0 {
        return (Look::GONE, Look::SHOWN);
    }
    let side = if forward { 1.0 } else { -1.0 };
    match tr {
        Transition::None => (Look::GONE, Look::SHOWN),
        Transition::Fade => (Look { alpha: 1.0 - e, ..Look::SHOWN }, Look { alpha: e, ..Look::SHOWN }),
        Transition::Slide => {
            let (old, new) = (-side * e, side * (1.0 - e));
            if vertical { (Look { dy: old, ..Look::SHOWN }, Look { dy: new, ..Look::SHOWN }) } else { (Look { dx: old, ..Look::SHOWN }, Look { dx: new, ..Look::SHOWN }) }
        }
        Transition::Zoom => {
            // Forward: the old one comes towards you, the new one from behind; back: the other way.
            let k = 0.14 * side;
            (Look { scale: 1.0 + k * e, alpha: 1.0 - e, ..Look::SHOWN }, Look { scale: 1.0 - k * (1.0 - e), alpha: e, ..Look::SHOWN })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { x0: 0.0, y0: 0.0, x1: 1600.0, y1: 1000.0 };
    const CLUSTER: Cluster = Cluster { row: (400.0, 46.0), column: Some((46.0, 360.0)), gap: 8.0 };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    fn inside(r: Rect, outer: Rect) -> bool {
        r.x0 >= outer.x0 - 0.01 && r.y0 >= outer.y0 - 0.01 && r.x1 <= outer.x1 + 0.01 && r.y1 <= outer.y1 + 0.01
    }

    fn apart(a: Rect, b: Rect) -> bool {
        a.x1 <= b.x0 + 0.01 || b.x1 <= a.x0 + 0.01 || a.y1 <= b.y0 + 0.01 || b.y1 <= a.y0 + 0.01
    }

    #[test]
    fn the_five_modes_scale_as_named() {
        let area = (1600.0, 1000.0);
        // A4 portrait-ish slide: 1000 × 1414.
        let page = (1000.0, 1414.0);
        let (wx, wy) = Fit::Whole.scale(area, page);
        assert!(close(wx, 1000.0 / 1414.0) && wx == wy, "the whole page fits by its height");
        assert_eq!(Fit::Width.scale(area, page), (1.6, 1.6));
        assert!(close(Fit::Height.scale(area, page).0, 1000.0 / 1414.0));
        assert_eq!(Fit::Fill.scale(area, page), (1.6, 1.6), "covering: the larger scale");
        let (sx, sy) = Fit::Stretch.scale(area, page);
        assert!(close(sx * page.0, 1600.0) && close(sy * page.1, 1000.0), "stretched: both sides fill");
        // A wide slide (16:9) on a 16:10 screen: Füllen crops the sides.
        let wide = (1600.0, 900.0);
        assert!(close(Fit::Fill.scale(area, wide).0, 1000.0 / 900.0));
        assert!(close(Fit::Whole.scale(area, wide).0, 1.0));
    }

    #[test]
    fn keys_go_both_ways_and_unknown_ones_fit_whole() {
        for f in Fit::ALL {
            assert_eq!(Fit::from_key(f.key()), f);
        }
        assert_eq!(Fit::from_key("zoom-later"), Fit::Whole);
        assert_eq!(Fit::from_key(""), Fit::Whole);
    }

    #[test]
    fn a_tall_slide_starts_at_its_top_a_wide_one_is_cropped_evenly() {
        let (r, k) = fitted(SCREEN, (1000.0, 1414.0), Fit::Width);
        assert!(close(r.y0, 0.0) && r.height() > SCREEN.height(), "top aligned, scrolls down: {r:?}");
        assert!(close(r.x0, 0.0) && close(r.x1, 1600.0));
        assert_eq!(k, (1.6, 1.6));
        let (r, _) = fitted(SCREEN, (2000.0, 500.0), Fit::Height);
        assert!(close(r.x0 + r.x1, 1600.0), "centred across: {r:?}");
        assert!(r.x0 < 0.0);
        let (r, _) = fitted(SCREEN, (1000.0, 1414.0), Fit::Whole);
        assert!(close(r.x0 + r.x1, 1600.0) && close(r.y0, 0.0) && close(r.y1, 1000.0));
    }

    #[test]
    fn a_wide_slide_keeps_its_size_and_the_row_goes_into_the_band_below() {
        // 16:9 on 16:10: a band of 100 px; the row needs 62.
        let st = stage(SCREEN, (1600.0, 900.0), Fit::Whole, CLUSTER, false);
        assert_eq!(st.place, Place::Bottom);
        assert!(close(st.scale.0, 1.0), "the slide as large as without controls: {:?}", st.scale);
        assert!(apart(st.slide, st.controls), "{:?} {:?}", st.slide, st.controls);
        assert!(inside(st.controls, SCREEN) && inside(st.slide, st.area));
        assert!(close(st.controls.y1, 992.0) && close(st.controls.x0 + st.controls.x1, 1600.0));
    }

    #[test]
    fn a_page_on_a_wide_screen_gets_the_column_beside_it() {
        let st = stage(SCREEN, (1000.0, 1414.0), Fit::Whole, CLUSTER, false);
        assert_eq!(st.place, Place::Right);
        assert!(close(st.scale.0, 1000.0 / 1414.0), "nothing lost: {:?}", st.scale);
        assert!(apart(st.slide, st.controls) && inside(st.controls, SCREEN));
        assert!(close(st.controls.x1, 1592.0) && close(st.controls.y0 + st.controls.y1, 1000.0));
    }

    #[test]
    fn without_a_band_the_strip_that_costs_least_is_left_free() {
        // Exactly the screen's shape: no band at all, a little is given up for the row.
        let st = stage(SCREEN, (1600.0, 1000.0), Fit::Whole, CLUSTER, false);
        assert!(apart(st.slide, st.controls), "{st:?}");
        assert!(st.scale.0 < 1.0);
        // Losing 62 px of 1000 down costs less than 62 of 1600 across? No: across is cheaper.
        assert_eq!(st.place, Place::Right);
        assert!(close(st.area.x1, 1600.0 - 62.0));
        // Stretched: fills what is left exactly, the controls beside or below it.
        for fit in Fit::ALL {
            let st = stage(SCREEN, (1000.0, 1414.0), fit, CLUSTER, false);
            let shown = Rect { x0: st.slide.x0.max(st.area.x0), y0: st.slide.y0.max(st.area.y0), x1: st.slide.x1.min(st.area.x1), y1: st.slide.y1.min(st.area.y1) };
            assert!(apart(shown, st.controls), "{fit:?}: {st:?}");
            assert!(inside(st.controls, SCREEN), "{fit:?}");
        }
        let st = stage(SCREEN, (1000.0, 1414.0), Fit::Stretch, CLUSTER, false);
        assert!(close(st.slide.x0, st.area.x0) && close(st.slide.x1, st.area.x1) && close(st.slide.y0, st.area.y0) && close(st.slide.y1, st.area.y1));
        assert!(st.scale.0 != st.scale.1);
    }

    #[test]
    fn width_and_fill_leave_the_strip_that_keeps_the_scale() {
        // A page fitted to the width scrolls down: a row below costs no scale, a column would.
        let st = stage(SCREEN, (1000.0, 1414.0), Fit::Width, CLUSTER, false);
        assert_eq!(st.place, Place::Bottom);
        assert!(close(st.scale.0, 1.6));
        assert!(close(st.slide.y0, 0.0), "starts at its top");
        let st = stage(SCREEN, (1000.0, 1414.0), Fit::Height, CLUSTER, false);
        assert_eq!(st.place, Place::Right, "the page's height fills; a band beside it");
    }

    #[test]
    fn only_a_row_where_there_is_no_column() {
        let bar = Cluster { column: None, ..CLUSTER };
        let st = stage(SCREEN, (1000.0, 1414.0), Fit::Whole, bar, false);
        assert_eq!(st.place, Place::Bottom);
        assert!(apart(st.slide, st.controls));
        // A phone held upright: the column doesn't fit up a short screen... here it does not fit
        // across a narrow one: the column then.
        let narrow = Rect { x0: 0.0, y0: 0.0, x1: 380.0, y1: 800.0 };
        let st = stage(narrow, (1600.0, 900.0), Fit::Whole, CLUSTER, false);
        assert_eq!(st.place, Place::Right);
        assert!(apart(st.slide, st.controls) && inside(st.controls, narrow));
    }

    #[test]
    fn hidden_controls_leave_the_whole_screen_and_come_back_into_a_band() {
        let st = stage(SCREEN, (1600.0, 900.0), Fit::Whole, CLUSTER, true);
        assert_eq!(st.area, SCREEN);
        assert!(close(st.scale.0, 1.0));
        // The band below is 50 px: too little for 46 + 16; the column doesn't fit either: over.
        assert!(st.over);
        let st = stage(SCREEN, (1600.0, 800.0), Fit::Whole, CLUSTER, true);
        assert!(!st.over && st.place == Place::Bottom && apart(st.slide, st.controls));
        let st = stage(SCREEN, (1000.0, 1414.0), Fit::Whole, CLUSTER, true);
        assert!(!st.over && st.place == Place::Right && apart(st.slide, st.controls));
        let st = stage(SCREEN, (1000.0, 1414.0), Fit::Stretch, CLUSTER, true);
        assert!(st.over && close(st.slide.width(), 1600.0) && close(st.slide.height(), 1000.0));
    }

    #[test]
    fn an_offset_screen_stays_offset() {
        // The safe area of a screen with a cut-out on the left.
        let safe = Rect { x0: 40.0, y0: 0.0, x1: 1600.0, y1: 1000.0 };
        let st = stage(safe, (1600.0, 900.0), Fit::Stretch, CLUSTER, false);
        assert!(inside(st.slide, safe) && inside(st.controls, safe));
        assert!(close(st.slide.x0, 40.0));
    }

    #[test]
    fn transitions_move_fade_and_zoom_the_two_slides() {
        for tr in Transition::ALL {
            assert_eq!(Transition::from_key(tr.key()), tr);
            // Done: only the new one, as it is.
            assert_eq!(looks(tr, 1.0, true, false), (Look::GONE, Look::SHOWN));
        }
        assert_eq!(Transition::from_key("wobble"), Transition::None);
        assert_eq!(looks(Transition::None, 0.3, true, false), (Look::GONE, Look::SHOWN));
        // Fading: halfway half and half.
        let (o, n) = looks(Transition::Fade, 0.5, true, false);
        assert!((o.alpha - 0.5).abs() < 1e-6 && (n.alpha - 0.5).abs() < 1e-6);
        // Sliding forward: the new one comes from the right (from below upright), back from the left.
        let (o, n) = looks(Transition::Slide, 0.0, true, false);
        assert_eq!((o.dx, n.dx, n.dy), (0.0, 1.0, 0.0));
        let (o, n) = looks(Transition::Slide, 0.5, true, false);
        assert!((o.dx + 0.5).abs() < 1e-6 && (n.dx - 0.5).abs() < 1e-6, "both move together");
        let (_, n) = looks(Transition::Slide, 0.0, false, true);
        assert_eq!((n.dx, n.dy), (0.0, -1.0));
        // Zooming forward: the old one grows, the new one starts smaller.
        let (o, n) = looks(Transition::Zoom, 0.5, true, false);
        assert!(o.scale > 1.0 && n.scale < 1.0 && o.alpha < 1.0 && n.alpha > 0.0);
        assert!(ease(0.25) < 0.25 && ease(0.75) > 0.75 && ease(2.0) == 1.0);
    }
}
