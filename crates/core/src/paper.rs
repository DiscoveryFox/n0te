//! A page's paper ruling as geometry (lines, the Cornell margin, dots), for pictures of a page
//! made outside the page view: a cut-out ("Ausschnitt") or a selection as a picture ("Als Bild")
//! with the page's background. Same spacing and margins as the page views draw it (the desktop's
//! `pages::draw_pattern`, the tablet's paper, the PDF export).

use crate::ink::Rect;
use crate::notebook::Background;

/// The lines' colour (light blue-grey), the dots', the Cornell margin's (light red): ARGB.
pub const LINE_ARGB: u32 = 0xFFD6_DCE6;
pub const DOT_ARGB: u32 = 0xFFC2_C9D4;
pub const MARGIN_ARGB: u32 = 0xFFEF_999C;
/// Line widths (page points): the ruling, the Cornell margin; a dot's radius.
pub const LINE_W: f32 = 0.5;
pub const MARGIN_W: f32 = 0.8;
pub const DOT_R: f32 = 0.65;

/// What of the ruling lies in a region (page points; lines clipped to the page and the region).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ruling {
    /// Ruled lines: x0, y0, x1, y1.
    pub lines: Vec<[f32; 4]>,
    /// The Cornell margin (red): x0, y0, x1, y1.
    pub margins: Vec<[f32; 4]>,
    /// Dots' middles.
    pub dots: Vec<(f32, f32)>,
}

/// Lines (or dots) of a ruling more than this are not made (a huge region at a small spacing).
const MAX_MARKS: usize = 200_000;

/// The ruling of paper `bg` with lines `spacing` apart on a `w` × `h` page (None: a board, endless
/// paper) in `region` (page points).
pub fn ruling(bg: Background, spacing: f32, page: Option<(f32, f32)>, region: Rect) -> Ruling {
    let mut out = Ruling::default();
    let step = spacing.max(2.0);
    if !region.x0.is_finite() || !region.y0.is_finite() || region.is_empty() {
        return out;
    }
    let (w, h) = page.unwrap_or((f32::INFINITY, f32::INFINITY));
    let (x0, y0) = if page.is_some() { (region.x0.max(0.0), region.y0.max(0.0)) } else { (region.x0, region.y0) };
    let (x1, y1) = (region.x1.min(w), region.y1.min(h));
    if x1 <= x0 || y1 <= y0 {
        return out;
    }
    let ticks = |first: f32, last: f32, lo: f32, hi: f32| {
        let k0 = (lo.max(first) / step).ceil() as i64;
        let k1 = (hi.min(last) / step).floor() as i64;
        (k0..=k1).map(move |k| k as f32 * step)
    };
    match bg {
        Background::Blank | Background::Text => {}
        Background::Lines => {
            out.lines.extend(ticks(step * 2.0, h, y0, y1).take(MAX_MARKS).map(|y| [x0, y, x1, y]));
        }
        Background::Grid => {
            out.lines.extend(ticks(step, w, x0, x1).take(MAX_MARKS).map(|x| [x, y0, x, y1]));
            out.lines.extend(ticks(step, h, y0, y1).take(MAX_MARKS).map(|y| [x0, y, x1, y]));
        }
        Background::Dots => {
            let first = if page.is_some() { 0.0 } else { f32::NEG_INFINITY };
            'rows: for y in ticks(first, h, y0, y1) {
                for x in ticks(first, w, x0, x1) {
                    if out.dots.len() >= MAX_MARKS {
                        break 'rows;
                    }
                    out.dots.push((x, y));
                }
            }
        }
        Background::Cornell => {
            let Some((_, h)) = page else { return out };
            let mut y = 90.0;
            while y < h - 150.0 && out.lines.len() < MAX_MARKS {
                if y >= y0 && y <= y1 {
                    out.lines.push([x0, y, x1, y]);
                }
                y += step;
            }
            let (top, bottom) = (70.0f32.max(y0), (h - 150.0).min(y1));
            if (x0..=x1).contains(&150.0) && top < bottom {
                out.margins.push([150.0, top, 150.0, bottom]);
            }
            for y in [h - 150.0, 70.0] {
                if y >= y0 && y <= y1 {
                    out.margins.push([x0, y, x1, y]);
                }
            }
        }
    }
    out
}

/// How far apart a paper's lines, squares or dots may be (page points: about 2.8 to 14 mm).
pub const MIN_SPACING: f32 = 8.0;
pub const MAX_SPACING: f32 = 40.0;

/// A paper offered at a glance for a new notebook (1.0, "Kästchen 5"): its id, name, ruling and
/// spacing in mm (None: the spacing kept for that ruling).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub background: Background,
    pub mm: Option<f32>,
}

/// The papers of the new notebook's strip, in its order; anything else is "Genau".
pub const PRESETS: [Preset; 7] = [
    Preset { id: "grid4", name: "Kästchen 4", background: Background::Grid, mm: Some(4.0) },
    Preset { id: "grid5", name: "Kästchen 5", background: Background::Grid, mm: Some(5.0) },
    Preset { id: "lines7", name: "Linien 7", background: Background::Lines, mm: Some(7.0) },
    Preset { id: "lines85", name: "Linien 8,5", background: Background::Lines, mm: Some(8.5) },
    Preset { id: "dots", name: "Punkte", background: Background::Dots, mm: None },
    Preset { id: "cornell", name: "Cornell", background: Background::Cornell, mm: None },
    Preset { id: "blank", name: "Leer", background: Background::Blank, mm: None },
];

/// The preset a paper (`spacing` in points) is, if any: squares and lines by their size (within
/// a few hundredths of a millimetre), dots, Cornell and blank paper at any spacing.
pub fn preset_of(background: Background, spacing: f32) -> Option<&'static Preset> {
    let mm = crate::format::pt_to_mm(spacing);
    PRESETS.iter().find(|p| p.background == background && p.mm.is_none_or(|want| (want - mm).abs() < 0.06))
}

/// A spacing stretched by a drag: `from` px became `to` px (the new notebook's "5 mm · ziehen"),
/// within [`MIN_SPACING`] … [`MAX_SPACING`].
pub fn stretched(spacing: f32, from: f32, to: f32) -> f32 {
    if from <= 0.0 || !to.is_finite() {
        return spacing.clamp(MIN_SPACING, MAX_SPACING);
    }
    (spacing * to.max(0.0) / from).clamp(MIN_SPACING, MAX_SPACING)
}

/// "5 mm", "6,5 mm": a spacing as people read it (one decimal only where it has one).
pub fn spacing_label(spacing: f32) -> String {
    let mm = (crate::format::pt_to_mm(spacing) * 10.0).round() / 10.0;
    if (mm - mm.round()).abs() < 0.05 { format!("{:.0} mm", mm) } else { format!("{:.1} mm", mm).replace('.', ",") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_notebooks_papers_are_found_by_their_ruling_and_size() {
        let pt = crate::format::mm_to_pt;
        assert_eq!(preset_of(Background::Grid, pt(5.0)).map(|p| p.id), Some("grid5"));
        assert_eq!(preset_of(Background::Grid, pt(4.0)).map(|p| p.id), Some("grid4"));
        // The old "5 mm" button set 5 / 0.3528 pt: still Kästchen 5.
        assert_eq!(preset_of(Background::Grid, 5.0 / 0.3528).map(|p| p.id), Some("grid5"));
        assert_eq!(preset_of(Background::Lines, pt(8.5)).map(|p| p.id), Some("lines85"));
        assert_eq!(preset_of(Background::Grid, 17.0), None, "6 mm squares: Genau");
        assert_eq!(preset_of(Background::Dots, 33.0).map(|p| p.id), Some("dots"), "dots at any spacing");
        assert_eq!(preset_of(Background::Blank, 0.0).map(|p| p.id), Some("blank"));
        assert_eq!(preset_of(Background::Text, 22.0), None);
        assert!(PRESETS.iter().all(|p| p.mm.is_none_or(|mm| (MIN_SPACING..=MAX_SPACING).contains(&pt(mm)))));
        // Dragged: twice as long, twice the spacing, within the limits.
        assert_eq!(stretched(14.0, 100.0, 200.0), 28.0);
        assert_eq!(stretched(14.0, 100.0, 1000.0), MAX_SPACING);
        assert_eq!(stretched(14.0, 100.0, 1.0), MIN_SPACING);
        assert_eq!(stretched(14.0, 0.0, 50.0), 14.0);
        assert_eq!(spacing_label(pt(5.0)), "5 mm");
        assert_eq!(spacing_label(pt(8.5)), "8,5 mm");
        assert_eq!(spacing_label(17.0), "6 mm");
    }

    #[test]
    fn a_region_of_squared_paper_gets_its_lines_where_the_page_has_them() {
        // Squares 17 pt apart on A4: the region (20..100, 30..60) holds x = 34, 51, 68, 85 and
        // y = 34, 51.
        let r = ruling(Background::Grid, 17.0, Some((595.0, 842.0)), Rect::new(20.0, 30.0, 100.0, 60.0));
        let xs: Vec<f32> = r.lines.iter().filter(|l| l[0] == l[2]).map(|l| l[0]).collect();
        let ys: Vec<f32> = r.lines.iter().filter(|l| l[1] == l[3]).map(|l| l[1]).collect();
        assert_eq!(xs, vec![34.0, 51.0, 68.0, 85.0]);
        assert_eq!(ys, vec![34.0, 51.0]);
        assert!(r.lines.iter().all(|l| l[0] >= 20.0 && l[2] <= 100.0 && l[1] >= 30.0 && l[3] <= 60.0), "cut to the region");
        // Lined paper starts two lines down; blank and text pages have none.
        let l = ruling(Background::Lines, 22.0, Some((595.0, 842.0)), Rect::new(0.0, 0.0, 595.0, 100.0));
        assert_eq!(l.lines.iter().map(|l| l[1]).collect::<Vec<_>>(), vec![44.0, 66.0, 88.0]);
        assert_eq!(ruling(Background::Blank, 17.0, Some((595.0, 842.0)), Rect::new(0.0, 0.0, 100.0, 100.0)), Ruling::default());
        // Dots on a board run on past any edge.
        let d = ruling(Background::Dots, 20.0, None, Rect::new(-30.0, -30.0, 10.0, 10.0));
        assert_eq!(d.dots, vec![(-20.0, -20.0), (0.0, -20.0), (-20.0, 0.0), (0.0, 0.0)]);
        // The Cornell margin is red and stays inside the page.
        let c = ruling(Background::Cornell, 22.0, Some((595.0, 842.0)), Rect::new(100.0, 0.0, 200.0, 842.0));
        assert!(c.margins.contains(&[150.0, 70.0, 150.0, 692.0]) && !c.lines.is_empty());
        // Outside the page: nothing.
        assert!(ruling(Background::Grid, 17.0, Some((595.0, 842.0)), Rect::new(600.0, 0.0, 700.0, 100.0)).lines.is_empty());
    }
}
