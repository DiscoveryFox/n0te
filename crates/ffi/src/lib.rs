//! UniFFI bindings of n0te-core for the Android app (Kotlin).
//!
//! Hot paths pass packed little-endian f32 bytes (samples as x,y,pressure,t quads; outlines as
//! x,y pairs): UniFFI turns `Vec<f32>` into a boxed `List<Float>` in Kotlin, while `Vec<u8>`
//! arrives as one `ByteArray` (read it with `ByteBuffer.order(LITTLE_ENDIAN).asFloatBuffer()`).
//!
//! PDF (import, tiles, search, export): see [`pdf`].

pub mod design;
pub mod diag;
pub mod pdf;

use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Instant;

use n0te_core::ink::{self, Brush, InkPoint, Rect};
use n0te_core::notebook::{self as nbm, Background, OutlineRow, SheetSpec, Side};

uniffi::setup_scaffolding!();

mod android;
mod bars;
mod browser;
// pkg2 T: Schnellzugriff, notebook tabs, the lists between own devices, downloads, uploads.
mod browsing;
mod edit;
mod follow;
mod formula;
mod import;
mod instruments;
mod laser;
mod looks;
// 1.0 pkg M: hold menu, invite facts, QR codes.
mod menus;
mod panes;
mod reader;
mod present;
// 1.0: "Seiten teilen" as a map.
mod page_map;
mod search;
// 1.0 Einstellungen (pkg E): index, search, log, releases, pen display.
mod settings;
mod snap;
mod tape;
mod toolbar;
pub mod sync;
// pkg G: own devices working together (helpers for the device page, Weitermachen).
mod together;
// pkg F3: friends.
mod friends;
mod webnotes;
mod webmark;
// pkg2 K
mod blocker;
mod covers;
mod webshare;
mod webpage;
mod websource;
mod ytdlp;
mod video;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum N0teError {
    #[error("{msg}")]
    Failed { msg: String },
}

impl From<n0te_core::Error> for N0teError {
    fn from(e: n0te_core::Error) -> Self {
        N0teError::Failed { msg: e.to_string() }
    }
}

type R<T> = Result<T, N0teError>;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding the lock leaves the data usable (every write is a whole op).
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct FfiBrush {
    pub width: f32,
    pub thinning: f32,
    /// 0xAARRGGBB
    pub color: u32,
    /// 0 pen, 1 pencil (grain texture), 2 marker.
    pub kind: u8,
}

impl From<FfiBrush> for Brush {
    fn from(b: FfiBrush) -> Self {
        Brush { width: b.width, thinning: b.thinning, color: b.color, kind: b.kind }
    }
}
impl From<Brush> for FfiBrush {
    fn from(b: Brush) -> Self {
        FfiBrush { width: b.width, thinning: b.thinning, color: b.color, kind: b.kind }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiStroke {
    pub id: String,
    pub brush: FfiBrush,
    /// x0, y0, x1, y1
    pub bounds: Vec<f32>,
    /// Closed outline polygon as packed LE f32 x,y pairs; fill with the nonzero rule.
    pub outline: Vec<u8>,
    /// Pencil only: the middle band and the core (same packing), drawn translucent on top.
    pub layers: Vec<Vec<u8>>,
    /// Where the stroke starts and ends, each with the way it runs there (unit, pointing back
    /// into the stroke): x0, y0, dx0, dy0, x1, y1, dx1, dy1, then its length. For attaching
    /// arrowheads; empty for a dot.
    #[uniffi(default)]
    pub ends: Vec<f32>,
}

/// A stroke's ends and the way it runs there (see [`FfiStroke::ends`]), for arrowheads: where
/// the rest of the stroke points, not how its last millimetres wobbled as the pen landed or
/// rested. A straight stroke (every point near the chord) runs the chord's way; a curved one
/// the way of a line fitted through its last fifth (8–30 pt in from the end: a curving end
/// still points the way it ends). A little flick as the pen lifted (its last few points
/// turning off sharply) is left out: the end is where it began, the way is the stroke's own.
fn stroke_ends(pts: &[ink::InkPoint]) -> Vec<f32> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
    }
    let seg: Vec<f32> = pts.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).collect();
    let len: f32 = seg.iter().sum();
    if len < 1.0 {
        return Vec::new();
    }
    // The point `d` along the stroke from one end (interpolated).
    let along = |from_end: bool, d: f32| -> (f32, f32) {
        let mut acc = 0.0;
        for k in 0..seg.len() {
            let i = if from_end { seg.len() - 1 - k } else { k };
            if acc + seg[i] >= d && seg[i] > 0.0 {
                let f = (d - acc) / seg[i];
                let (p, q) = if from_end { (pts[i + 1], pts[i]) } else { (pts[i], pts[i + 1]) };
                return (p.x + (q.x - p.x) * f, p.y + (q.y - p.y) * f);
            }
            acc += seg[i];
        }
        let p = if from_end { pts[0] } else { pts[n - 1] };
        (p.x, p.y)
    };
    let unit = |x: f32, y: f32| {
        let l = x.hypot(y).max(1e-6);
        (x / l, y / l)
    };
    // Straight: every point within 4 % of the length (1.5 pt at least) of the chord.
    let (a, b) = (pts[0], pts[n - 1]);
    let chord = (b.x - a.x).hypot(b.y - a.y);
    let straight = chord > len * 0.9 && {
        let (ux, uy) = unit(b.x - a.x, b.y - a.y);
        let tol = (len * 0.04).max(1.5);
        pts.iter().all(|p| ((p.x - a.x) * uy - (p.y - a.y) * ux).abs() <= tol)
    };
    // The way a curved end runs: the main axis of the points from 1.5 pt to a fifth in.
    let fitted = |from_end: bool| -> (f32, f32) {
        let (near, far) = (1.5f32.min(len / 8.0), (len * 0.2).clamp(8.0, 30.0).min(len / 2.0));
        let mut q: Vec<(f32, f32)> = vec![along(from_end, near), along(from_end, far)];
        let mut acc = 0.0;
        for k in 0..seg.len() {
            let i = if from_end { seg.len() - 1 - k } else { k };
            acc += seg[i];
            if acc > far {
                break;
            }
            if acc > near {
                let p = if from_end { pts[i] } else { pts[i + 1] };
                q.push((p.x, p.y));
            }
        }
        let (mx, my) = (q.iter().map(|p| p.0).sum::<f32>() / q.len() as f32, q.iter().map(|p| p.1).sum::<f32>() / q.len() as f32);
        let (mut cxx, mut cxy, mut cyy) = (0.0f32, 0.0f32, 0.0f32);
        for (x, y) in &q {
            cxx += (x - mx) * (x - mx);
            cxy += (x - mx) * (y - my);
            cyy += (y - my) * (y - my);
        }
        let t = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
        let (dx, dy) = (t.cos(), t.sin());
        // Pointing back into the stroke.
        let (fx, fy) = (q[1].0 - q[0].0, q[1].1 - q[0].1);
        if dx * fx + dy * fy < 0.0 { (-dx, -dy) } else { (dx, dy) }
    };
    let end = |from_end: bool| -> [f32; 4] {
        let tip = if from_end { pts[n - 1] } else { pts[0] };
        // A flick: the last 4 pt run off at a sharp angle to the 4–12 pt before them.
        let (h0, h1) = (4f32.min(len / 6.0), 12f32.min(len / 2.0));
        let (px, py) = along(from_end, h0);
        let (qx, qy) = along(from_end, h1);
        let (fx, fy) = unit(px - tip.x, py - tip.y);
        let (gx, gy) = unit(qx - px, qy - py);
        let flick = len > 20.0 && fx * gx + fy * gy < 0.5;
        let (dx, dy) = if straight && !flick {
            if from_end { unit(a.x - b.x, a.y - b.y) } else { unit(b.x - a.x, b.y - a.y) }
        } else {
            fitted(from_end)
        };
        if flick { [px, py, dx, dy] } else { [tip.x, tip.y, dx, dy] }
    };
    let a = end(false);
    let b = end(true);
    vec![a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3], len]
}

/// Typed text on a page (Markdown), position and width in page points.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiTextBox {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub text: String,
    /// Turned about its top-left corner (radians, clockwise; core `turn`): typed upright.
    #[uniffi(default)]
    pub angle: f32,
}

/// An image on a page: a blob placed at (x, y), w × h page points.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiImage {
    pub id: String,
    pub blob: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// A coordinate system instead of a picture (blob empty): selected, moved and resized
    /// like an image, drawn from [`plot_strokes`].
    #[uniffi(default)]
    pub plot: Option<FfiPlot>,
    /// Turned about its middle (radians, clockwise; core `turn`).
    #[uniffi(default)]
    pub angle: f32,
}

/// How an object of a construction is drawn (see the core's `Style`). line: 0 solid, 1 dashed,
/// 2 dotted; point: 0 dot, 1 cross, 2 ring; label: 0 off, 1 name, 2 name & value, 3 value,
/// 4 caption; special: zeros 1, highs and lows 2, crossings 4, turning points 8.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiStyle {
    pub color: u32,
    pub width: f32,
    pub line: u8,
    pub point: u8,
    pub size: f32,
    pub fill: f32,
    pub label: u8,
    pub caption: String,
    pub visible: bool,
    pub aux: bool,
    pub fixed: bool,
    pub slider: Option<FfiSlider>,
    pub special: u8,
    pub coords: bool,
    /// Texts and sliders: where in the box (0…1 across, down); empty: by itself.
    pub at: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FfiSlider {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

/// One object of a construction: its definition as typed (name in front), its style, its place
/// in the algebra view.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiObj {
    pub id: String,
    pub def: String,
    pub order: f64,
    pub style: FfiStyle,
}

/// A coordinate system on a page (see the core's `Plot`): box in page points, ranges, look,
/// objects. snap: 0 automatic, 1 grid, 2 off.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiPlot {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub axes: bool,
    pub grid: bool,
    pub minor: bool,
    pub clean: bool,
    pub color: u32,
    pub width: f32,
    pub pi: bool,
    pub x_name: String,
    pub y_name: String,
    pub snap: u8,
    pub align: bool,
    pub interactive: bool,
    pub objs: Vec<FfiObj>,
    /// Turned about its middle (radians, clockwise); `set_plot` leaves the stored angle alone.
    #[uniffi(default)]
    pub angle: f32,
}

impl From<n0te_core::plot::Style> for FfiStyle {
    fn from(s: n0te_core::plot::Style) -> Self {
        use n0te_core::plot::{LabelMode, LineStyle, PointStyle};
        FfiStyle {
            color: s.color,
            width: s.width,
            line: match s.line {
                LineStyle::Solid => 0,
                LineStyle::Dashed => 1,
                LineStyle::Dotted => 2,
            },
            point: match s.point {
                PointStyle::Dot => 0,
                PointStyle::Cross => 1,
                PointStyle::Ring => 2,
            },
            size: s.size,
            fill: s.fill,
            label: match s.label {
                LabelMode::Off => 0,
                LabelMode::Name => 1,
                LabelMode::NameValue => 2,
                LabelMode::Value => 3,
                LabelMode::Caption => 4,
            },
            caption: s.caption,
            visible: s.visible,
            aux: s.aux,
            fixed: s.fixed,
            slider: s.slider.map(|l| FfiSlider { min: l.min, max: l.max, step: l.step }),
            special: s.special,
            coords: s.coords,
            at: s.at.map(|(x, y)| vec![x, y]).unwrap_or_default(),
        }
    }
}

impl From<FfiStyle> for n0te_core::plot::Style {
    fn from(s: FfiStyle) -> Self {
        use n0te_core::plot::{LabelMode, LineStyle, PointStyle, Slider};
        n0te_core::plot::Style {
            color: s.color,
            width: s.width,
            line: match s.line {
                1 => LineStyle::Dashed,
                2 => LineStyle::Dotted,
                _ => LineStyle::Solid,
            },
            point: match s.point {
                1 => PointStyle::Cross,
                2 => PointStyle::Ring,
                _ => PointStyle::Dot,
            },
            size: s.size,
            fill: s.fill,
            label: match s.label {
                1 => LabelMode::Name,
                2 => LabelMode::NameValue,
                3 => LabelMode::Value,
                4 => LabelMode::Caption,
                _ => LabelMode::Off,
            },
            caption: s.caption,
            visible: s.visible,
            aux: s.aux,
            fixed: s.fixed,
            slider: s.slider.map(|l| Slider { min: l.min, max: l.max, step: l.step }),
            special: s.special,
            coords: s.coords,
            at: (s.at.len() == 2).then(|| (s.at[0], s.at[1])),
        }
    }
}

impl From<n0te_core::plot::Plot> for FfiPlot {
    fn from(p: n0te_core::plot::Plot) -> Self {
        use n0te_core::plot::Snap;
        FfiPlot {
            id: p.id,
            x: p.x,
            y: p.y,
            w: p.w,
            h: p.h,
            x_min: p.x_min,
            x_max: p.x_max,
            y_min: p.y_min,
            y_max: p.y_max,
            axes: p.axes,
            grid: p.grid,
            minor: p.minor,
            clean: p.clean,
            color: p.color,
            width: p.width,
            pi: p.pi,
            x_name: p.x_name,
            y_name: p.y_name,
            snap: match p.snap {
                Snap::Auto => 0,
                Snap::Grid => 1,
                Snap::Off => 2,
            },
            align: p.align,
            interactive: p.interactive,
            objs: p.objs.into_iter().map(|o| FfiObj { id: o.id, def: o.def, order: o.order, style: o.style.into() }).collect(),
            angle: p.angle,
        }
    }
}

impl From<FfiPlot> for n0te_core::plot::Plot {
    fn from(p: FfiPlot) -> Self {
        use n0te_core::plot::Snap;
        n0te_core::plot::Plot {
            id: p.id,
            x: p.x,
            y: p.y,
            w: p.w,
            h: p.h,
            x_min: p.x_min,
            x_max: p.x_max,
            y_min: p.y_min,
            y_max: p.y_max,
            axes: p.axes,
            grid: p.grid,
            minor: p.minor,
            clean: p.clean,
            color: p.color,
            width: p.width,
            pi: p.pi,
            x_name: p.x_name,
            y_name: p.y_name,
            snap: match p.snap {
                1 => Snap::Grid,
                2 => Snap::Off,
                _ => Snap::Auto,
            },
            align: p.align,
            interactive: p.interactive,
            objs: p.objs.into_iter().map(|o| n0te_core::plot::Obj { id: o.id, def: o.def, order: o.order, style: o.style.into() }).collect(),
            angle: p.angle,
        }
    }
}

/// An object as the algebra view shows it: name, what kind (German), its value, what is wrong,
/// whether it can be dragged (a free point, a point on an object), a slider's value.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiObjInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub value: String,
    pub error: Option<String>,
    pub draggable: bool,
    pub slider_value: Option<f64>,
    /// "f(x) = 0,5x² − 3", "A = (1 | 2)", "g: y = 2x + 1": the object as GeoGebra lists it.
    pub shown: String,
    /// How it came about ("Schneide(f, c, 1)", "f'(x)"), for objects that depend on others;
    /// empty for free ones, where the value says it all.
    pub definition: String,
    /// The row as LaTeX (set like GeoGebra's algebra list); empty for a mistake.
    pub latex: String,
    /// The row's switch "als Kurve / als Schieberegler": Some(true) a curve of letters
    /// (`a(b) = 3b`), Some(false) a number of one slider (`b = 4 + 3a`); None: no switch.
    pub curve: Option<bool>,
    /// A function's domain: from, to (None: open that way; both None for any function).
    pub domain_from: Option<f64>,
    pub domain_to: Option<f64>,
}

/// A plot as ink (page points), ready to draw like strokes.
#[uniffi::export]
pub fn plot_strokes(plot: FfiPlot) -> Vec<FfiStroke> {
    n0te_core::plot::render_turned(&plot.into())
        .into_iter()
        .map(|(brush, points)| to_ffi(n0te_core::sheet::Stroke { id: String::new(), bounds: n0te_core::sheet::bounds_of(&points, brush.width), brush, points }))
        .collect()
}

/// Every object as the algebra view shows it.
#[uniffi::export]
pub fn plot_info(plot: FfiPlot) -> Vec<FfiObjInfo> {
    use n0te_core::plot::{Kind, Val, format_val, free_point, moved_on};
    let p: n0te_core::plot::Plot = plot.into();
    let vals = p.values();
    let known: std::collections::HashSet<String> = p.objs.iter().map(|o| o.name()).collect();
    p.objs
        .iter()
        .zip(vals)
        .map(|(o, v)| {
            let name = o.name();
            let kind = match &v {
                Ok(v) => match v.kind() {
                    Kind::Number => if o.style.slider.is_some() { "Schieberegler" } else { "Zahl" },
                    Kind::Bool => "Wahrheitswert",
                    Kind::Point => "Punkt",
                    Kind::Points => "Punkte",
                    Kind::Vector => "Vektor",
                    Kind::Function => "Funktion",
                    Kind::Line => "Gerade",
                    Kind::Lines => "Geraden",
                    Kind::Segment => "Strecke",
                    Kind::Ray => "Strahl",
                    Kind::Circle => "Kreis",
                    Kind::Polygon => "Vieleck",
                    Kind::Curve => "Kurve",
                    Kind::Implicit => "Kurve",
                    Kind::Angle => "Winkel",
                    Kind::Area => "Integral",
                    Kind::Text => "Text",
                },
                Err(_) => "",
            }
            .to_string();
            let value = v.as_ref().map(format_val).unwrap_or_default();
            let shown = match &v {
                Ok(val) => n0te_core::plot::row_text(o, val, &known, false),
                Err(_) => o.def.clone(),
            };
            let (domain_from, domain_to) = match &v {
                Ok(Val::Func(e)) => n0te_core::plot::domain_parts(e).map_or((None, None), |(_, lo, hi)| (lo.map(|l| l.0), hi.map(|h| h.0))),
                _ => (None, None),
            };
            FfiObjInfo {
                curve: p.curve_switch(&o.id),
                domain_from,
                domain_to,
                id: o.id.clone(),
                name,
                kind,
                draggable: !o.style.fixed && (free_point(&o.def) || moved_on(&o.def, 0.0).is_some()),
                slider_value: match (&v, o.style.slider) {
                    (Ok(Val::Num(x)), Some(_)) => Some(*x),
                    _ => None,
                },
                definition: if o.style.slider.is_some() { String::new() } else { n0te_core::plot::definition(&o.def, &known).unwrap_or_default() },
                latex: v.as_ref().map(|v| n0te_core::plot::row_latex(o, v, &known)).unwrap_or_default(),
                value,
                error: v.err(),
                shown,
            }
        })
        .collect()
}

/// The plot with a new object from a line of input (GeoGebra's input bar); Err: what is wrong.
#[uniffi::export]
pub fn plot_add(plot: FfiPlot, input: String) -> R<FfiPlot> {
    n0te_core::plot::Plot::from(plot).add(&input).map(Into::into).map_err(|msg| N0teError::Failed { msg })
}

/// The plot with a new point on the object `on` nearest to (x, y) (plot units).
#[uniffi::export]
pub fn plot_add_point_on(plot: FfiPlot, on: String, x: f64, y: f64) -> R<FfiPlot> {
    n0te_core::plot::Plot::from(plot).add_point_on(&on, x, y).map(Into::into).map_err(|msg| N0teError::Failed { msg })
}

/// The plot with an object's definition changed; Err: what is wrong.
#[uniffi::export]
pub fn plot_set_def(plot: FfiPlot, id: String, def: String) -> R<FfiPlot> {
    n0te_core::plot::Plot::from(plot).set_def(&id, &def).map(Into::into).map_err(|msg| N0teError::Failed { msg })
}

/// The plot without an object and what depends on it.
#[uniffi::export]
pub fn plot_remove(plot: FfiPlot, id: String) -> FfiPlot {
    n0te_core::plot::Plot::from(plot).remove(&id).into()
}

/// The names of the objects that go with `id` when it is removed.
#[uniffi::export]
pub fn plot_dependents(plot: FfiPlot, id: String) -> Vec<String> {
    let p = n0te_core::plot::Plot::from(plot);
    let ids = p.dependents(&id);
    p.objs.iter().filter(|o| ids.contains(&o.id)).map(|o| o.name()).collect()
}

/// The plot with an object dragged to (x, y) in plot units (free points snap); None: it can't.
#[uniffi::export]
pub fn plot_drag(plot: FfiPlot, id: String, x: f64, y: f64) -> Option<FfiPlot> {
    n0te_core::plot::Plot::from(plot).drag(&id, x, y).map(Into::into)
}

/// The plot with a slider set (in its range, on its steps).
#[uniffi::export]
pub fn plot_set_slider(plot: FfiPlot, id: String, value: f64) -> Option<FfiPlot> {
    n0te_core::plot::Plot::from(plot).set_slider(&id, value).map(Into::into)
}

/// The object under a page point (within `tol` page points), or None.
#[uniffi::export]
pub fn plot_hit(plot: FfiPlot, x: f32, y: f32, tol: f32) -> Option<String> {
    let p = n0te_core::plot::Plot::from(plot);
    n0te_core::plot::hit(&p, x, y, tol).map(|i| p.objs[i].id.clone())
}

/// A page point in plot units: [x, y].
#[uniffi::export]
pub fn plot_to_plot(plot: FfiPlot, x: f32, y: f32) -> Vec<f64> {
    let (a, b) = n0te_core::plot::Plot::from(plot).to_plot(x, y);
    vec![a, b]
}

/// Plot units on the page: [x, y].
#[uniffi::export]
pub fn plot_to_page(plot: FfiPlot, x: f64, y: f64) -> Vec<f32> {
    let (a, b) = n0te_core::plot::Plot::from(plot).to_page(x, y);
    vec![a, b]
}

/// Where a point put down at (x, y) lands with the plot's Punktfang: [x, y].
#[uniffi::export]
pub fn plot_snapped(plot: FfiPlot, x: f64, y: f64) -> Vec<f64> {
    let (a, b) = n0te_core::plot::Plot::from(plot).snapped(x, y);
    vec![a, b]
}

/// A slider's track on the page: [x0, x1, y], or empty.
#[uniffi::export]
pub fn plot_slider_track(plot: FfiPlot, id: String) -> Vec<f32> {
    let p = n0te_core::plot::Plot::from(plot);
    p.objs.iter().position(|o| o.id == id).and_then(|i| n0te_core::plot::slider_track(&p, i)).map(|(a, b, c)| vec![a, b, c]).unwrap_or_default()
}

/// A y range that shows the plot's functions and points over its x range: [min, max], or empty.
#[uniffi::export]
pub fn plot_fit_y(plot: FfiPlot) -> Vec<f64> {
    n0te_core::plot::Plot::from(plot).fit_y().map(|(a, b)| vec![a, b]).unwrap_or_default()
}

/// A line being typed into the plot's input, set as LaTeX for the preview ("" while it doesn't read yet).
#[uniffi::export]
pub fn plot_input_latex(plot: FfiPlot, input: String) -> String {
    let p = n0te_core::plot::Plot::from(plot);
    let known: std::collections::HashSet<String> = p.objs.iter().map(|o| o.name()).collect();
    n0te_core::plot::latex_input(&input, &known).unwrap_or_default()
}

/// LaTeX from a handwriting recogniser as input for the plot; Err: why it can't be drawn.
#[uniffi::export]
pub fn plot_from_latex(latex: String) -> R<String> {
    n0te_core::plot::latex_to_expr(&latex).map_err(|msg| N0teError::Failed { msg })
}

/// The x range widened to whole π/2 (for an axis in steps of π): [min, max].
#[uniffi::export]
pub fn plot_pi_range(plot: FfiPlot) -> Vec<f64> {
    let (a, b) = n0te_core::plot::Plot::from(plot).pi_range();
    vec![a, b]
}

/// The y range for the same units as across: [min, max].
#[uniffi::export]
pub fn plot_equal_units(plot: FfiPlot) -> Vec<f64> {
    let (a, b) = n0te_core::plot::Plot::from(plot).equal_units();
    vec![a, b]
}

/// Handwriting read as text on the tablet (`f(x)=x2+1`) as input for the plot (`x2` is x²).
#[uniffi::export]
pub fn plot_from_handwriting(text: String) -> String {
    n0te_core::plot::handwritten_input(&text)
}

/// Function `id` defined only from `from` to `to` (None: open that way; both: everywhere).
#[uniffi::export]
pub fn plot_set_domain(plot: FfiPlot, id: String, from: Option<f64>, to: Option<f64>) -> R<FfiPlot> {
    n0te_core::plot::Plot::from(plot).set_domain(&id, from, to).map(Into::into).map_err(|msg| N0teError::Failed { msg })
}

/// An end of a function's domain on the graph: the function and which end (0 from, 1 to).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiDomainEnd {
    pub id: String,
    pub side: u8,
}

/// The end of a function's domain under page point (x, y), within `tol` page points.
#[uniffi::export]
pub fn plot_domain_end_at(plot: FfiPlot, x: f32, y: f32, tol: f32) -> Option<FfiDomainEnd> {
    n0te_core::plot::Plot::from(plot).domain_end_at(x, y, tol).map(|(id, side)| FfiDomainEnd { id, side })
}

/// The plot with an end of function `id`'s domain dragged to x (plot units); None: not there.
#[uniffi::export]
pub fn plot_drag_domain_end(plot: FfiPlot, id: String, side: u8, x: f64) -> Option<FfiPlot> {
    n0te_core::plot::Plot::from(plot).drag_domain_end(&id, side, x).map(Into::into)
}

/// The axis under page point (x, y) within `tol`: 0 none, 1 the x axis, 2 the y axis.
#[uniffi::export]
pub fn plot_axis_at(plot: FfiPlot, x: f32, y: f32, tol: f32) -> u8 {
    use n0te_core::plot::Axis;
    match n0te_core::plot::Plot::from(plot).axis_at(x, y, tol) {
        Some(Axis::X) => 1,
        Some(Axis::Y) => 2,
        None => 0,
    }
}

/// The plot with axis `axis` (1 x, 2 y) grabbed at page position `from` and dragged to `to`
/// (page x for the x axis, y for the y axis): only that axis stretches.
#[uniffi::export]
pub fn plot_axis_dragged(plot: FfiPlot, axis: u8, from: f32, to: f32) -> FfiPlot {
    use n0te_core::plot::Axis;
    let p = n0te_core::plot::Plot::from(plot);
    match axis {
        1 => p.axis_dragged(Axis::X, from, to),
        2 => p.axis_dragged(Axis::Y, from, to),
        _ => p,
    }
    .into()
}

/// Whether page point (x, y) is where the plot's axes cross (within `tol`): grabbed there, the
/// picture moves ([`plot_panned`]).
#[uniffi::export]
pub fn plot_cross_at(plot: FfiPlot, x: f32, y: f32, tol: f32) -> bool {
    n0te_core::plot::Plot::from(plot).cross_at(x, y, tol)
}

/// The plot with its picture moved by (dx, dy) page points (range shifted, units kept).
#[uniffi::export]
pub fn plot_panned(plot: FfiPlot, dx: f32, dy: f32) -> FfiPlot {
    n0te_core::plot::Plot::from(plot).panned(dx, dy).into()
}

/// How axis `axis` (1 x, 2 y) grabbed and dragged by (dx, dy) page points follows: 0 not
/// decided yet (less than `slop`), 1 it stretches (along), 2 it moves (across, the picture with it).
#[uniffi::export]
pub fn plot_axis_grip(axis: u8, dx: f32, dy: f32, slop: f32) -> u8 {
    use n0te_core::plot::{Axis, AxisGrip, axis_grip};
    let a = match axis {
        1 => Axis::X,
        2 => Axis::Y,
        _ => return 0,
    };
    match axis_grip(a, dx, dy, slop) {
        None => 0,
        Some(AxisGrip::Stretch) => 1,
        Some(AxisGrip::Move) => 2,
    }
}

/// The plot with axis `axis` (1 x, 2 y) grabbed at page point (fx, fy) and pulled across itself
/// to (tx, ty): the axis follows (the x axis up and down, the y axis sideways).
#[uniffi::export]
pub fn plot_axis_moved(plot: FfiPlot, axis: u8, fx: f32, fy: f32, tx: f32, ty: f32) -> FfiPlot {
    use n0te_core::plot::Axis;
    let p = n0te_core::plot::Plot::from(plot);
    match axis {
        1 => p.axis_moved(Axis::X, (fx, fy), (tx, ty)),
        2 => p.axis_moved(Axis::Y, (fx, fy), (tx, ty)),
        _ => p,
    }
    .into()
}

/// `b = 4 + 3a` (a a slider) as the curve `b(a) = 4 + 3a` ("als Kurve").
#[uniffi::export]
pub fn plot_as_curve(plot: FfiPlot, id: String) -> R<FfiPlot> {
    n0te_core::plot::Plot::from(plot).as_curve(&id).map(Into::into).map_err(|msg| N0teError::Failed { msg })
}

/// `a(b) = 3b` as the number `a = 3b` with a slider b ("als Schieberegler").
#[uniffi::export]
pub fn plot_as_sliders(plot: FfiPlot, id: String) -> R<FfiPlot> {
    n0te_core::plot::Plot::from(plot).as_sliders(&id).map(Into::into).map_err(|msg| N0teError::Failed { msg })
}

/// A stroke's brush and samples (packed LE f32 x, y, pressure, t_ms), for copy/paste.
/// A stroke's id, box (page points) and kind (0 pen, 1 pencil, 2 highlighter …).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiStrokeBox {
    pub id: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub kind: u8,
}

/// A line of handwriting as the recogniser read it (see the core's `IndexLine`).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiIndexLine {
    pub key: String,
    pub text: String,
    pub alts: Vec<String>,
    pub strokes: Vec<String>,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl From<n0te_core::sheet::IndexLine> for FfiIndexLine {
    fn from(l: n0te_core::sheet::IndexLine) -> Self {
        FfiIndexLine { key: l.key, text: l.text, alts: l.alts, strokes: l.strokes, x0: l.x0, y0: l.y0, x1: l.x1, y1: l.y1 }
    }
}
impl From<FfiIndexLine> for n0te_core::sheet::IndexLine {
    fn from(l: FfiIndexLine) -> Self {
        n0te_core::sheet::IndexLine { key: l.key, text: l.text, alts: l.alts, strokes: l.strokes, x0: l.x0, y0: l.y0, x1: l.x1, y1: l.y1 }
    }
}

/// A heading the user marked: its words, its strokes, where they are now.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiHeading {
    pub id: String,
    pub text: String,
    pub strokes: Vec<String>,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// A heading on a page, for the outline: the page (node, sheet id), the heading's id, words, height on the page.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPageHeading {
    pub node: String,
    pub sheet_id: String,
    pub id: String,
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiHitKind {
    Ink,
    Text,
    Heading,
    Pdf,
    Plot,
    /// What came from the web (a web page's text, a link card).
    Web,
}

/// Something found in a notebook: on which sheet (node and sheet id), what kind, its text, where
/// on the page (page points), how many slips it took to match.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSearchHit {
    pub node: String,
    pub sheet_id: String,
    pub kind: FfiHitKind,
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub slips: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiStrokeData {
    pub brush: FfiBrush,
    pub samples: Vec<u8>,
}

pub(crate) fn pack_points(pts: &[InkPoint]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pts.len() * 16);
    for p in pts {
        for v in [p.x, p.y, p.pressure, p.t_ms as f32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

pub(crate) fn points_of(samples: &[u8]) -> Vec<InkPoint> {
    points(samples)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiBackground {
    Blank,
    Lines,
    Grid,
    Dots,
    Cornell,
    /// Flowing text page (Markdown body).
    Text,
}

impl From<FfiBackground> for Background {
    fn from(b: FfiBackground) -> Self {
        match b {
            FfiBackground::Blank => Background::Blank,
            FfiBackground::Lines => Background::Lines,
            FfiBackground::Grid => Background::Grid,
            FfiBackground::Dots => Background::Dots,
            FfiBackground::Cornell => Background::Cornell,
            FfiBackground::Text => Background::Text,
        }
    }
}
impl From<Background> for FfiBackground {
    fn from(b: Background) -> Self {
        match b {
            Background::Blank => FfiBackground::Blank,
            Background::Lines => FfiBackground::Lines,
            Background::Grid => FfiBackground::Grid,
            Background::Dots => FfiBackground::Dots,
            Background::Cornell => FfiBackground::Cornell,
            Background::Text => FfiBackground::Text,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSheetSpec {
    /// 0 = infinite board
    pub width: f32,
    pub height: f32,
    pub background: FfiBackground,
    pub spacing: f32,
    pub pdf_blob: Option<String>,
    pub pdf_page: u32,
    /// PDF pages: blank space inserted into the PDF, pairs (at, height) in page points down the
    /// PDF as printed; `height` includes it.
    #[uniffi(default)]
    pub gaps: Vec<f32>,
    /// PDF pages: quarter turns clockwise the PDF is drawn with (core `SheetSpec::turns`);
    /// width × height are the page as turned.
    #[uniffi(default)]
    pub turns: u8,
    /// A live web page's address (core `SheetSpec::web`, `webpage`); null for other pages.
    #[uniffi(default)]
    pub web_url: Option<String>,
}

fn pairs(v: &[f32]) -> Vec<(f32, f32)> {
    v.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

fn flat(v: &[(f32, f32)]) -> Vec<f32> {
    v.iter().flat_map(|&(a, b)| [a, b]).collect()
}

impl From<FfiSheetSpec> for SheetSpec {
    fn from(s: FfiSheetSpec) -> Self {
        let gaps = pairs(&s.gaps);
        SheetSpec { width: s.width, height: s.height, background: s.background.into(), spacing: s.spacing, pdf: s.pdf_blob.map(|b| (b, s.pdf_page)), gaps, turns: s.turns % 4, web: s.web_url.filter(|u| n0te_core::webshare::is_web(u)) }
    }
}

/// A stretch of a page's background and where it lies: from `src` (down the background as
/// printed) for `len`, drawn from `dst` down the page.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct FfiBand {
    pub src: f32,
    pub len: f32,
    pub dst: f32,
}

/// Where page point (x, y) of a PDF page is on the PDF page as printed (upright, without
/// inserted space: where its links and text are): [x, y], empty in inserted space.
#[uniffi::export]
pub fn pdf_point(spec: FfiSheetSpec, x: f32, y: f32) -> Vec<f32> {
    SheetSpec::from(spec).pdf_point(x, y).map(|(a, b)| vec![a, b]).unwrap_or_default()
}

/// How a page's background lies on it: one band, one more per gap of inserted space.
#[uniffi::export]
pub fn background_bands(spec: FfiSheetSpec) -> Vec<FfiBand> {
    SheetSpec::from(spec).bands().into_iter().map(|b| FfiBand { src: b.src, len: b.len, dst: b.dst }).collect()
}

/// What lies below a line on a page: its top and bottom (none if nothing does).
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct FfiBelow {
    pub top: Option<f32>,
    pub bottom: Option<f32>,
}

/// Space inserted or taken out: how far what lies below moves, the page's height and gaps after.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSpacePlan {
    pub dy: f32,
    pub height: f32,
    pub gaps: Vec<f32>,
}

/// Space inserted sideways: how far what lies right of the line moves, the page's width after.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct FfiSpacePlanX {
    pub dx: f32,
    pub width: f32,
}

/// Space inserted at `x` (`dx` > 0) or taken out (`dx` < 0) sideways (see the core's
/// `plan_space_x`): what is pushed past the right edge (or nothing at all) makes the page wider.
#[uniffi::export]
pub fn plan_space_x(spec: FfiSheetSpec, x: f32, dx: f32, right: FfiBelow) -> FfiSpacePlanX {
    let p = n0te_core::notebook::plan_space_x(&spec.into(), x, dx, n0te_core::notebook::Below { top: right.top, bottom: right.bottom });
    FfiSpacePlanX { dx: p.dx, width: p.width }
}

/// Space inserted at `y` (`dy` > 0) or taken out (`dy` < 0) on a page (see the core's `plan_space`):
/// nothing leaves the page, a PDF page splits at the line.
#[uniffi::export]
pub fn plan_space(spec: FfiSheetSpec, y: f32, dy: f32, below: FfiBelow) -> FfiSpacePlan {
    let p = n0te_core::notebook::plan_space(&spec.into(), y, dy, n0te_core::notebook::Below { top: below.top, bottom: below.bottom });
    FfiSpacePlan { dy: p.dy, height: p.height, gaps: flat(&p.gaps) }
}
impl From<SheetSpec> for FfiSheetSpec {
    fn from(s: SheetSpec) -> Self {
        let (pdf_blob, pdf_page) = match s.pdf {
            Some((b, p)) => (Some(b), p),
            None => (None, 0),
        };
        let gaps = flat(&s.gaps);
        FfiSheetSpec { width: s.width, height: s.height, background: s.background.into(), spacing: s.spacing, pdf_blob, pdf_page, gaps, turns: s.turns, web_url: s.web }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiSideSheet {
    pub node: String,
    pub sheet_id: String,
    pub spec: FfiSheetSpec,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum FfiOutlineRow {
    Group { node: String, depth: u32, title: String, collapsed: bool, count: u32 },
    Sheet { node: String, depth: u32, sheet_id: String, title: String, spec: FfiSheetSpec, left: Vec<FfiSideSheet>, right: Vec<FfiSideSheet> },
}

fn side_sheets(v: Vec<nbm::SideSheet>) -> Vec<FfiSideSheet> {
    v.into_iter().map(|s| FfiSideSheet { node: s.node, sheet_id: s.sheet_id, spec: s.spec.into() }).collect()
}

impl From<OutlineRow> for FfiOutlineRow {
    fn from(r: OutlineRow) -> Self {
        match r {
            OutlineRow::Group { node, depth, title, collapsed, count } => FfiOutlineRow::Group { node, depth, title, collapsed, count },
            OutlineRow::Sheet { node, depth, sheet_id, title, spec, left, right } => {
                FfiOutlineRow::Sheet { node, depth, sheet_id, title, spec: spec.into(), left: side_sheets(left), right: side_sheets(right) }
            }
        }
    }
}

/// Samples as packed LE f32 x,y,pressure,t_ms quads.
fn points(samples: &[u8]) -> Vec<InkPoint> {
    samples
        .chunks_exact(16)
        .map(|c| {
            let f = |i: usize| f32::from_le_bytes(c[i..i + 4].try_into().expect("4 bytes"));
            InkPoint { x: f(0), y: f(4), pressure: f(8), t_ms: f(12).max(0.0) as u32 }
        })
        .collect()
}

fn pack(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

/// Strokes with their outlines ([`to_ffi`]), worked out on several threads when there are
/// many (a page of handwriting loaded, thousands of strokes pasted): the outlines are most of
/// the work, and each stroke's is its own. Keeps the order.
pub(crate) fn to_ffi_all(strokes: Vec<n0te_core::sheet::Stroke>) -> Vec<FfiStroke> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    if strokes.len() < 256 || threads < 2 {
        return strokes.into_iter().map(to_ffi).collect();
    }
    let per = strokes.len().div_ceil(threads);
    let mut chunks: Vec<Vec<n0te_core::sheet::Stroke>> = Vec::with_capacity(threads);
    let mut it = strokes.into_iter().peekable();
    while it.peek().is_some() {
        chunks.push(it.by_ref().take(per).collect());
    }
    std::thread::scope(|scope| {
        let work: Vec<_> = chunks.into_iter().map(|c| scope.spawn(move || c.into_iter().map(to_ffi).collect::<Vec<_>>())).collect();
        work.into_iter().flat_map(|w| w.join().expect("outline thread")).collect()
    })
}

fn to_ffi(s: n0te_core::sheet::Stroke) -> FfiStroke {
    FfiStroke {
        outline: pack(&ink::outline(&s.points, &s.brush)),
        layers: ink::pencil_layers(&s.points, &s.brush).iter().map(|l| pack(l)).collect(),
        bounds: vec![s.bounds.x0, s.bounds.y0, s.bounds.x1, s.bounds.y1],
        ends: stroke_ends(&s.points),
        brush: s.brush.into(),
        id: s.id,
    }
}

/// Outline of a stroke being drawn (no storage), for the live pen layer. Packed LE f32 in/out.
/// What would stick out of pages made smaller or turned: counts, pages, and a sentence
/// ("3 Striche und 1 Bild").
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiOutside {
    pub strokes: u32,
    pub images: u32,
    pub texts: u32,
    pub pages: u32,
    pub text: String,
}

/// A named paper size, upright (width ≤ height), in page points.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPageFormat {
    pub id: String,
    pub name: String,
    pub width: f32,
    pub height: f32,
}

/// The paper sizes every device offers (A4, A5, …), upright.
#[uniffi::export]
pub fn page_formats() -> Vec<FfiPageFormat> {
    n0te_core::format::FORMATS.iter().map(|f| FfiPageFormat { id: f.id.into(), name: f.name.into(), width: f.width, height: f.height }).collect()
}

/// "A4 hoch", "A5 quer", "Quadrat", or "200 × 150 mm".
#[uniffi::export]
pub fn describe_page_size(width: f32, height: f32) -> String {
    n0te_core::format::describe(width, height)
}

/// The id of the format a page has (either way round), or "" for a size of its own.
#[uniffi::export]
pub fn page_format_id(width: f32, height: f32) -> String {
    n0te_core::format::find(width, height).map(|(f, _)| f.id.to_string()).unwrap_or_default()
}

/// How much of a stroke's length must be inside a lasso to select it (`chord`: start to end,
/// `length`: along it): a straight line a quarter, anything else half.
#[uniffi::export]
pub fn lasso_share(chord: f32, length: f32) -> f32 {
    n0te_core::sheet::lasso_share(chord, length)
}

#[uniffi::export]
pub fn stroke_outline(brush: FfiBrush, samples: Vec<u8>) -> Vec<u8> {
    pack(&ink::outline(&points(&samples), &brush.into()))
}

/// The pencil layers of a stroke being drawn (empty unless the brush is a pencil).
#[uniffi::export]
pub fn stroke_layers(brush: FfiBrush, samples: Vec<u8>) -> Vec<Vec<u8>> {
    ink::pencil_layers(&points(&samples), &brush.into()).iter().map(|l| pack(l)).collect()
}

/// Named so it doesn't clash with JNA's `com.sun.jna.Library` in the generated Kotlin.
#[derive(uniffi::Object)]
pub struct NoteLibrary {
    inner: n0te_core::store::Library,
}

#[uniffi::export]
impl NoteLibrary {
    #[uniffi::constructor]
    pub fn open(root: String) -> R<Arc<Self>> {
        Ok(Arc::new(NoteLibrary { inner: n0te_core::store::Library::open(root)? }))
    }

    pub fn notebook_ids(&self) -> R<Vec<String>> {
        Ok(self.inner.notebook_ids()?)
    }

    pub fn create_notebook(self: Arc<Self>, title: String) -> R<Arc<NotebookHandle>> {
        let nb = self.inner.create_notebook(&title)?;
        Ok(NotebookHandle::new(self, nb))
    }

    pub fn load_notebook(self: Arc<Self>, id: String) -> R<Arc<NotebookHandle>> {
        let nb = self.inner.load_notebook(&id)?;
        Ok(NotebookHandle::new(self, nb))
    }

    pub fn put_blob(&self, data: Vec<u8>) -> R<String> {
        Ok(self.inner.put_blob(&data)?)
    }

    /// Where a blob lives on disk (it may not be there yet: synced in the background).
    pub fn blob_path(&self, id: String) -> R<String> {
        Ok(self.inner.blob_path(&id)?.to_string_lossy().into_owned())
    }

    /// Writes the notebook as a `.n0te` bundle to `path` (to carry it to another device).
    pub fn export_bundle(&self, id: String, path: String) -> R<()> {
        let bytes = self.inner.export_bundle(&id)?;
        std::fs::write(&path, bytes).map_err(|e| N0teError::Failed { msg: e.to_string() })?;
        Ok(())
    }

    /// Writes only the pages `sheets` of a notebook to `path`, as a notebook of its own called
    /// `title` (a `.n0te` bundle). What was deleted from them doesn't travel.
    pub fn export_pages(&self, id: String, sheets: Vec<String>, title: String, path: String) -> R<()> {
        let bytes = self.inner.export_pages(&id, &sheets, &title)?;
        std::fs::write(&path, bytes).map_err(|e| N0teError::Failed { msg: e.to_string() })?;
        Ok(())
    }

    /// Imports a `.n0te` bundle (merging into the copy here, if any); returns the notebook id.
    pub fn import_bundle(&self, path: String) -> R<String> {
        let bytes = std::fs::read(&path).map_err(|e| N0teError::Failed { msg: e.to_string() })?;
        Ok(self.inner.import_bundle(&bytes)?)
    }

    /// Moves a notebook to the trash folder (out of the library, still on disk).
    /// The pages changed last across all notebooks, newest first (at most `limit`).
    pub fn recent_sheets(&self, limit: u32) -> R<Vec<FfiRecentSheet>> {
        Ok(self.inner.recent_sheets(limit as usize)?.into_iter().map(|(notebook, sheet, changed)| FfiRecentSheet { notebook, sheet, changed }).collect())
    }

    pub fn trash_notebook(&self, id: String) -> R<()> {
        Ok(self.inner.trash_notebook(&id)?)
    }
}

#[derive(uniffi::Object)]
pub struct NotebookHandle {
    lib: Arc<NoteLibrary>,
    pub(crate) nb: Mutex<n0te_core::notebook::Notebook>,
    /// Sheets opened through this handle, so an export sees their unsaved strokes.
    open_sheets: Mutex<Vec<(String, Weak<SheetHandle>)>>,
}

impl NotebookHandle {
    fn new(lib: Arc<NoteLibrary>, nb: n0te_core::notebook::Notebook) -> Arc<Self> {
        Arc::new(NotebookHandle { lib, nb: Mutex::new(nb), open_sheets: Mutex::new(Vec::new()) })
    }

    /// The most recently opened live handle of `sheet_id`.
    pub(crate) fn open_sheet_handle(&self, sheet_id: &str) -> Option<Arc<SheetHandle>> {
        lock(&self.open_sheets).iter().rev().filter(|(id, _)| id == sheet_id).find_map(|(_, w)| w.upgrade())
    }
}

#[uniffi::export]
impl NotebookHandle {
    pub fn id(&self) -> String {
        lock(&self.nb).id()
    }
    pub fn title(&self) -> String {
        lock(&self.nb).title()
    }
    pub fn outline(&self, expand_all: bool) -> Vec<FfiOutlineRow> {
        lock(&self.nb).outline(expand_all).into_iter().map(Into::into).collect()
    }
    // Page edits (add, move, delete, rename, paper, size, a PDF imported) are each one step of
    // the notebook's page history: `page_undo` / `page_redo`.
    pub fn add_group(&self, parent: Option<String>, index: u32, title: String) -> R<String> {
        Ok(lock(&self.nb).undoable(|nb| nb.add_group(parent.as_deref(), index as usize, &title))?)
    }
    /// Returns [node, sheet id].
    pub fn add_sheet(&self, parent: Option<String>, index: u32, spec: FfiSheetSpec) -> R<Vec<String>> {
        let (n, s) = lock(&self.nb).undoable(|nb| nb.add_sheet(parent.as_deref(), index as usize, &spec.into()))?;
        Ok(vec![n, s])
    }
    /// Returns [node, sheet id].
    pub fn add_side_sheet(&self, main: String, right: bool, index: u32, spec: FfiSheetSpec) -> R<Vec<String>> {
        let side = if right { Side::Right } else { Side::Left };
        let (n, s) = lock(&self.nb).undoable(|nb| nb.add_side_sheet(&main, side, index as usize, &spec.into()))?;
        Ok(vec![n, s])
    }
    pub fn move_node(&self, node: String, parent: Option<String>, index: u32) -> R<()> {
        Ok(lock(&self.nb).undoable(|nb| nb.move_node(&node, parent.as_deref(), index as usize))?)
    }
    /// Takes back the last page edit (true if there was one).
    pub fn page_undo(&self) -> R<bool> {
        Ok(lock(&self.nb).undo()?)
    }
    /// Does again what `page_undo` took back (true if there was something).
    pub fn page_redo(&self) -> R<bool> {
        Ok(lock(&self.nb).redo()?)
    }
    /// Whether the last page edit changed anything (a name confirmed unchanged is no step: the
    /// app's undo timeline gets no entry for it).
    pub fn last_step_recorded(&self) -> bool {
        lock(&self.nb).last_step_recorded()
    }
    pub fn set_collapsed(&self, group: String, collapsed: bool) -> R<()> {
        Ok(lock(&self.nb).set_collapsed(&group, collapsed)?)
    }
    pub fn delete_node(&self, node: String) -> R<()> {
        Ok(lock(&self.nb).delete_undoable(&node)?)
    }
    /// Takes back the last page edit (kept for older callers; same as `page_undo`).
    pub fn undo_delete(&self) -> R<bool> {
        Ok(lock(&self.nb).undo_delete()?)
    }
    /// "In Seiten umwandeln": what board `sheet_id` becomes — pages of `width` × `height` pt in
    /// a grid, or (width 0) one page around everything: [pages, rows, widest row, page width,
    /// page height] (empty: nothing on the board, or too large for one page; [-1, pages]: the
    /// grid would make more pages than allowed). The board as it is now (an open sheet with its
    /// unsaved strokes).
    pub fn board_plan(&self, sheet_id: String, width: f32, height: f32) -> Vec<f32> {
        let objects = match self.open_sheet_handle(&sheet_id) {
            Some(h) => lock(&h.sheet).object_boxes(),
            None => self.lib.inner.load_sheet(&self.id(), &sheet_id).map(|s| s.object_boxes()).unwrap_or_default(),
        };
        let split = if width > 0.0 { n0te_core::board::Split::Grid { width, height } } else { n0te_core::board::Split::One };
        let pages = if width > 0.0 { n0te_core::board::grid_pages(&objects, width, height) } else { 0 };
        match n0te_core::board::plan_objects(objects, split) {
            Ok(p) => vec![p.pages() as f32, p.rows.len() as f32, p.columns() as f32, p.width, p.height],
            Err(_) if pages > n0te_core::board::MAX_PAGES as u64 => vec![-1.0, pages as f32],
            Err(_) => Vec::new(),
        }
    }
    /// Turns board `node` (sheet `sheet_id`) into pages (see [`NotebookHandle::board_plan`]) with
    /// the paper given: they take its place, one step of the page undo; saved. The new sheet ids,
    /// row by row (each row's main page first).
    pub fn board_to_pages(&self, node: String, sheet_id: String, width: f32, height: f32, background: FfiBackground, spacing: f32) -> R<Vec<String>> {
        let id = self.id();
        let board = match self.open_sheet_handle(&sheet_id) {
            Some(h) => {
                let s = lock(&h.sheet);
                n0te_core::sheet::Sheet::load(self.lib.inner.peer(), &s.snapshot()?)?
            }
            None => self.lib.inner.load_sheet(&id, &sheet_id)?,
        };
        let split = if width > 0.0 { n0te_core::board::Split::Grid { width, height } } else { n0te_core::board::Split::One };
        let plan = n0te_core::board::plan(&board, split)?;
        let nb = lock(&self.nb);
        let rows = n0te_core::board::convert(&self.lib.inner, &nb, &id, &node, &board, &plan, background.into(), spacing)?;
        self.lib.inner.save_notebook(&nb)?;
        Ok(rows.into_iter().flatten().collect())
    }
    pub fn save(&self) -> R<()> {
        Ok(self.lib.inner.save_notebook(&lock(&self.nb))?)
    }
    /// Where the words of `query` are in this notebook, page by page (in order), best first on
    /// each page: headings, handwriting as read, typed text, and with `pdf` the PDF pages' text.
    /// Open sheets are searched as they are now (unsaved strokes too).
    pub fn search(&self, query: String, pdf: Option<Arc<crate::pdf::PdfService>>) -> Vec<FfiSearchHit> {
        use n0te_core::search::{HitKind, words};
        let w = words(&query);
        if w.is_empty() {
            return Vec::new();
        }
        let id = self.id();
        let rows = lock(&self.nb).outline(true);
        let open: Vec<(String, Arc<SheetHandle>)> = lock(&self.open_sheets).iter().filter_map(|(s, h)| h.upgrade().map(|h| (s.clone(), h))).collect();
        let mut sheets: Vec<(String, String, SheetSpec)> = Vec::new();
        for row in rows {
            if let n0te_core::notebook::OutlineRow::Sheet { node, sheet_id, spec, left, right, .. } = row {
                for s in left {
                    sheets.push((s.node, s.sheet_id, s.spec));
                }
                sheets.push((node, sheet_id, spec));
                for s in right {
                    sheets.push((s.node, s.sheet_id, s.spec));
                }
            }
        }
        let mut out = Vec::new();
        for (node, sheet_id, spec) in sheets {
            let kind = |k: HitKind| match k {
                HitKind::Ink => FfiHitKind::Ink,
                HitKind::Text => FfiHitKind::Text,
                HitKind::Heading => FfiHitKind::Heading,
                HitKind::Pdf => FfiHitKind::Pdf,
                HitKind::Plot => FfiHitKind::Plot,
                HitKind::Web => FfiHitKind::Web,
            };
            let mut hits: Vec<FfiSearchHit> = Vec::new();
            let width = if spec.width > 0.0 { spec.width } else { 595.0 };
            let found = match open.iter().find(|(s, _)| *s == sheet_id) {
                Some((_, h)) => lock(&h.sheet).search(&query, width),
                None => self.lib.inner.load_sheet(&id, &sheet_id).map(|s| s.search(&query, width)).unwrap_or_default(),
            };
            for h in found {
                hits.push(FfiSearchHit { node: node.clone(), sheet_id: sheet_id.clone(), kind: kind(h.kind), text: h.text, x0: h.x0, y0: h.y0, x1: h.x1, y1: h.y1, slips: h.slips as u32 });
            }
            if let (Some(svc), Some((blob, page))) = (&pdf, &spec.pdf) {
                let mut lines = svc.page_lines(blob, *page);
                // A scanned page without a text layer: what OCR read (on any device) instead.
                if lines.is_empty() {
                    lines = match open.iter().find(|(s, _)| *s == sheet_id) {
                        Some((_, h)) => lock(&h.sheet).pdf_ocr(),
                        None => self.lib.inner.load_sheet(&id, &sheet_id).ok().and_then(|s| s.pdf_ocr()),
                    }
                    .unwrap_or_default();
                }
                // Where those lines lie now: turned with the page, below space inserted above them.
                for h in n0te_core::search::pdf_hits(&w, &lines, &spec) {
                    hits.push(FfiSearchHit { node: node.clone(), sheet_id: sheet_id.clone(), kind: FfiHitKind::Pdf, text: h.text, x0: h.x0, y0: h.y0, x1: h.x1, y1: h.y1, slips: h.slips as u32 });
                }
            }
            hits.sort_by(|a, b| a.slips.cmp(&b.slips).then(a.y0.total_cmp(&b.y0)));
            out.extend(hits);
        }
        out
    }

    /// Every page's headings (in page order, top to bottom on each), for the outline. Open
    /// sheets as they are now.
    pub fn headings(&self) -> Vec<FfiPageHeading> {
        let id = self.id();
        let rows = lock(&self.nb).outline(true);
        let open: Vec<(String, Arc<SheetHandle>)> = lock(&self.open_sheets).iter().filter_map(|(s, h)| h.upgrade().map(|h| (s.clone(), h))).collect();
        let mut out = Vec::new();
        for row in rows {
            if let n0te_core::notebook::OutlineRow::Sheet { node, sheet_id, .. } = row {
                let hs = match open.iter().find(|(s, _)| *s == sheet_id) {
                    Some((_, h)) => lock(&h.sheet).headings(),
                    None => self.lib.inner.load_sheet(&id, &sheet_id).map(|s| s.headings()).unwrap_or_default(),
                };
                for h in hs {
                    out.push(FfiPageHeading { node: node.clone(), sheet_id: sheet_id.clone(), id: h.id, text: h.text, x0: h.x0, y0: h.y0, x1: h.x1, y1: h.y1 });
                }
            }
        }
        out
    }

    pub fn open_sheet(self: Arc<Self>, sheet_id: String) -> R<Arc<SheetHandle>> {
        let id = self.id();
        let sheet = self.lib.inner.load_sheet(&id, &sheet_id)?;
        let handle = Arc::new(SheetHandle { notebook: self.clone(), sheet_id: sheet_id.clone(), sheet: Mutex::new(sheet) });
        let mut open = lock(&self.open_sheets);
        open.retain(|(_, w)| w.strong_count() > 0);
        open.push((sheet_id, Arc::downgrade(&handle)));
        Ok(handle)
    }
}

#[derive(uniffi::Object)]
pub struct SheetHandle {
    notebook: Arc<NotebookHandle>,
    sheet_id: String,
    pub(crate) sheet: Mutex<n0te_core::sheet::Sheet>,
}

#[uniffi::export]
impl SheetHandle {
    /// Strokes intersecting the rectangle, with outlines ready to fill.
    pub fn strokes_in(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<FfiStroke> {
        let strokes = lock(&self.sheet).strokes_in(Some(Rect::new(x0, y0, x1, y1)));
        to_ffi_all(strokes)
    }
    pub fn all_strokes(&self) -> Vec<FfiStroke> {
        let strokes = lock(&self.sheet).strokes();
        to_ffi_all(strokes)
    }
    /// Stores a finished stroke and returns it with its outline.
    pub fn add_stroke(&self, brush: FfiBrush, samples: Vec<u8>) -> R<FfiStroke> {
        let pts = points(&samples);
        let s = lock(&self.sheet);
        let id = s.add_stroke(brush.into(), &pts)?;
        let stroke = s.stroke(&id)?.ok_or_else(|| N0teError::Failed { msg: "stroke vanished".into() })?;
        Ok(to_ffi(stroke))
    }
    pub fn remove(&self, ids: Vec<String>) -> R<()> {
        Ok(lock(&self.sheet).remove(&ids)?)
    }
    pub fn recolor(&self, ids: Vec<String>, color: u32) -> R<()> {
        Ok(lock(&self.sheet).recolor(&ids, color)?)
    }
    /// The paint bucket on this sheet (core fill::region_of): the area a tap at (x, y) fills
    /// within `area` (x0, y0, x1, y1), its strokes the walls (drawn solid, the gaps a hand leaves
    /// at their ends bridged; those in `skip` left out), gaps narrower than 2 × `gap` closed: the
    /// samples of a fill stroke (packed), empty when the area isn't closed.
    pub fn fill_region(&self, x: f32, y: f32, area: Vec<f32>, gap: f32, skip: Vec<String>) -> Vec<u8> {
        if area.len() < 4 {
            return Vec::new();
        }
        let r = n0te_core::ink::Rect::new(area[0], area[1], area[2], area[3]);
        let walls = n0te_core::fill::walls_of(&lock(&self.sheet).strokes(), &skip);
        match n0te_core::fill::region_of(&walls, x, y, r, gap) {
            Some(poly) => pack_points(&poly.into_iter().map(|(x, y)| InkPoint { x, y, pressure: 0.5, t_ms: 0 }).collect::<Vec<_>>()),
            None => Vec::new(),
        }
    }
    /// Another line for pen strokes (0 solid, 1 dashed, 2 dotted, 3 dash-dot), one step.
    pub fn set_dash(&self, ids: Vec<String>, dash: u8) -> R<()> {
        Ok(lock(&self.sheet).set_dash(&ids, dash)?)
    }
    pub fn transform(&self, ids: Vec<String>, dx: f32, dy: f32, scale: f32, ox: f32, oy: f32) -> R<()> {
        Ok(lock(&self.sheet).transform(&ids, dx, dy, scale, ox, oy)?)
    }
    /// Turns and stretches strokes about (ax, ay) by the complex factor re + i·im (width kept).
    pub fn spin(&self, ids: Vec<String>, ax: f32, ay: f32, re: f32, im: f32) -> R<()> {
        Ok(lock(&self.sheet).spin(&ids, ax, ay, re, im)?)
    }
    pub fn save(&self) -> R<()> {
        let id = self.notebook.id();
        Ok(self.notebook.lib.inner.save_sheet(&id, &self.sheet_id, &lock(&self.sheet))?)
    }

    /// Saves without it counting as an edit (only the search index changed): the page keeps
    /// its place under "Zuletzt bearbeitet".
    pub fn save_quiet(&self) -> R<()> {
        let id = self.notebook.id();
        Ok(self.notebook.lib.inner.save_sheet_quietly(&id, &self.sheet_id, &lock(&self.sheet))?)
    }
}

/// A page changed lately: its notebook, its sheet, when (ms since 1970).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiRecentSheet {
    pub notebook: String,
    pub sheet: String,
    pub changed: i64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct BenchResult {
    pub lines: Vec<String>,
}

/// The M0 speed check, run on the device: a 500-sheet notebook and a dense sheet, through the
/// same code paths the app uses. Writes into `root` (a scratch directory).
#[uniffi::export]
pub fn run_core_bench(root: String) -> R<BenchResult> {
    let mut lines = Vec::new();
    let lib = Arc::new(NoteLibrary { inner: n0te_core::store::Library::open(&root)? });
    let t = Instant::now();
    let nb = lib.clone().create_notebook("Bench".into())?;
    let mut group = None;
    let a4 = FfiSheetSpec { width: 595.0, height: 842.0, background: FfiBackground::Grid, spacing: 20.0, pdf_blob: None, pdf_page: 0, gaps: vec![], turns: 0, web_url: None };
    let mut first_sheet = String::new();
    for i in 0..500u32 {
        if i % 25 == 0 {
            group = Some(nb.add_group(None, u32::MAX, format!("Woche {:02}", i / 25 + 1))?);
        }
        let ids = nb.add_sheet(group.clone(), u32::MAX, a4.clone())?;
        if i == 0 {
            first_sheet = ids[1].clone();
        }
    }
    nb.save()?;
    lines.push(format!("build+save 500 sheets: {:?}", t.elapsed()));
    let t = Instant::now();
    let nb2 = lib.clone().load_notebook(nb.id())?;
    let rows = nb2.outline(true);
    lines.push(format!("open notebook + outline ({} rows): {:?}", rows.len(), t.elapsed()));

    let sheet = nb2.clone().open_sheet(first_sheet.clone())?;
    let brush = FfiBrush { width: 2.0, thinning: 0.6, color: 0xFF111111, kind: 0 };
    let t = Instant::now();
    let mut seed = 7u64;
    for s in 0..400u32 {
        let mut samples = Vec::with_capacity(480);
        for i in 0..120u32 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            samples.extend_from_slice(&[40.0 + (s % 20) as f32 * 25.0 + i as f32 * 0.4, 40.0 + (s / 20) as f32 * 38.0 + ((seed >> 40) % 10) as f32 * 0.3, 0.3 + ((seed >> 33) % 60) as f32 / 100.0, (i * 4) as f32]);
        }
        sheet.add_stroke(brush, pack(&samples))?;
    }
    lines.push(format!("add 400 strokes x 120 samples: {:?} ({:.2} ms each)", t.elapsed(), t.elapsed().as_secs_f64() * 1000.0 / 400.0));
    let t = Instant::now();
    sheet.save()?;
    lines.push(format!("save dense sheet: {:?}", t.elapsed()));
    let t = Instant::now();
    let reopened = nb2.open_sheet(first_sheet)?;
    let all = reopened.all_strokes();
    let verts: usize = all.iter().map(|s| s.outline.len() / 8).sum();
    lines.push(format!("load dense sheet + {} outlines ({} vertices): {:?}", all.len(), verts, t.elapsed()));
    let t = Instant::now();
    let part = reopened.strokes_in(0.0, 0.0, 300.0, 200.0);
    lines.push(format!("cull to viewport ({} strokes): {:?}", part.len(), t.elapsed()));
    let live: Vec<f32> = (0..300).flat_map(|i| [i as f32, (i as f32 * 0.1).sin() * 20.0, 0.5, i as f32 * 4.0]).collect();
    let live = pack(&live);
    let t = Instant::now();
    for _ in 0..100 {
        std::hint::black_box(stroke_outline(brush, live.clone()));
    }
    lines.push(format!("live outline, 300 samples: {:.3} ms per call", t.elapsed().as_secs_f64() * 1000.0 / 100.0));
    Ok(BenchResult { lines })
}

#[cfg(test)]
mod tests {

    fn pt(x: f32, y: f32) -> n0te_core::ink::InkPoint {
        n0te_core::ink::InkPoint { x, y, pressure: 0.5, t_ms: 0 }
    }

    fn angle_between(a: (f32, f32), b: (f32, f32)) -> f32 {
        ((a.0 * b.0 + a.1 * b.1) / (a.0.hypot(a.1) * b.0.hypot(b.1))).clamp(-1.0, 1.0).acos().to_degrees()
    }

    #[test]
    fn line_ends_point_where_the_line_runs_not_where_it_wobbled() {
        // A straight line to the right whose last 5 pt wobble 30° down (the pen landing to rest).
        let mut pts: Vec<_> = (0..=95).map(|i| pt(i as f32, 0.0)).collect();
        for k in 1..=5 {
            pts.push(pt(95.0 + k as f32 * 0.87, k as f32 * 0.5));
        }
        let e = stroke_ends(&pts);
        assert!(angle_between((e[6], e[7]), (-1.0, 0.0)) < 4.0, "back into the line: {:?}", (e[6], e[7]));
        assert!(angle_between((e[2], e[3]), (1.0, 0.0)) < 4.0);
        // A quarter circle (radius 60) from (60, 0) to (0, 60): at its end it runs straight left.
        let arc: Vec<_> = (0..=90).map(|d| { let t = (d as f32).to_radians(); pt(60.0 * t.cos(), 60.0 * t.sin()) }).collect();
        let e = stroke_ends(&arc);
        // Back into the stroke at the end is down-right; the fitted way lies within a few degrees of the tangent.
        assert!(angle_between((e[6], e[7]), (1.0, -0.15)) < 12.0, "{:?}", (e[6], e[7]));
    }

    use super::*;

    #[test]
    fn bench_runs_on_host() {
        let dir = std::env::temp_dir().join(format!("n0te-ffi-bench-{}", n0te_core::ids::new_id(3)));
        let r = run_core_bench(dir.to_string_lossy().into_owned()).unwrap();
        assert_eq!(r.lines.len(), 7, "{:?}", r.lines);
        for l in &r.lines {
            println!("{l}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
