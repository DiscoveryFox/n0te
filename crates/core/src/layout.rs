//! Where pages go in the notebook view, the same on every device: one column of main sheets
//! (top to bottom, group titles between them), side sheets left and right of their main sheet,
//! boards as landscape frames. Coordinates are page points, x = 0 is the column's centre.

use std::collections::HashMap;

use crate::ink::Rect;
use crate::notebook::{OutlineRow, SheetSpec};

pub const TOP: f32 = 40.0;
pub const HEADER_H: f32 = 34.0;
pub const A4_W: f32 = 595.0;
/// A board's frame in the column (the board itself is infinite).
pub const BOARD_W: f32 = 842.0;
pub const BOARD_H: f32 = 595.0;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Between page rows.
    pub row_gap: f32,
    /// Between a sheet and its side sheets.
    pub side_gap: f32,
}

impl Default for Options {
    fn default() -> Self {
        Options { row_gap: 36.0, side_gap: 28.0 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub sheet_id: String,
    pub node: String,
    /// The main sheet's node (itself for a main sheet).
    pub main_node: String,
    pub spec: SheetSpec,
    pub rect: Rect,
    /// 0 main sheet, -1, -2 … left, 1, 2 … right.
    pub side: i32,
    /// Page number over all pages (folded ones too); side sheets carry their main page's.
    pub number: u32,
}

impl Placed {
    pub fn is_board(&self) -> bool {
        self.spec.is_board()
    }
    /// "3", or "3 L1" / "3 R2" for side sheets.
    pub fn label(&self) -> String {
        match self.side {
            0 => self.number.to_string(),
            s if s < 0 => format!("{} L{}", self.number, -s),
            s => format!("{} R{}", self.number, s),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub node: String,
    pub title: String,
    pub depth: u32,
    pub collapsed: bool,
    pub count: u32,
    pub rect: Rect,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub sheets: Vec<Placed>,
    pub headers: Vec<Header>,
    pub bounds: Rect,
    pub total_pages: u32,
}

/// Size of a sheet in the column (boards get their frame).
pub fn display_size(spec: &SheetSpec) -> (f32, f32) {
    if spec.is_board() { (BOARD_W, BOARD_H) } else { (spec.width, spec.height) }
}

/// Lays out the visible rows (`outline(false)`); `all` (`outline(true)`) numbers the pages.
pub fn layout(visible: &[OutlineRow], all: &[OutlineRow], opt: Options) -> Layout {
    let mut numbers = HashMap::new();
    for row in all {
        if let OutlineRow::Sheet { node, .. } = row {
            let n = numbers.len() as u32 + 1;
            numbers.insert(node.clone(), n);
        }
    }
    let mut out = Layout { bounds: Rect::EMPTY, total_pages: numbers.len() as u32, ..Default::default() };
    let mut y = TOP;
    let mut last = 0;
    for row in visible {
        match row {
            OutlineRow::Group { node, depth, title, collapsed, count } => {
                let left = -A4_W / 2.0 + *depth as f32 * 18.0;
                let r = Rect::new(left, y, A4_W / 2.0, y + HEADER_H);
                out.headers.push(Header { node: node.clone(), title: title.clone(), depth: *depth, collapsed: *collapsed, count: *count, rect: r });
                out.bounds = out.bounds.union(&r);
                y += HEADER_H + 10.0;
            }
            OutlineRow::Sheet { node, sheet_id, spec, left, right, .. } => {
                let number = numbers.get(node).copied().unwrap_or(last + 1);
                last = number;
                let (w, h) = display_size(spec);
                let main = Rect::new(-w / 2.0, y, w / 2.0, y + h);
                out.sheets.push(Placed { sheet_id: sheet_id.clone(), node: node.clone(), main_node: node.clone(), spec: spec.clone(), rect: main, side: 0, number });
                let mut row_h = h;
                let mut x = main.x0;
                for (i, s) in left.iter().enumerate() {
                    let (sw, sh) = display_size(&s.spec);
                    x -= opt.side_gap + sw;
                    out.sheets.push(Placed { sheet_id: s.sheet_id.clone(), node: s.node.clone(), main_node: node.clone(), spec: s.spec.clone(), rect: Rect::new(x, y, x + sw, y + sh), side: -(i as i32 + 1), number });
                    row_h = row_h.max(sh);
                }
                let mut x = main.x1;
                for (i, s) in right.iter().enumerate() {
                    let (sw, sh) = display_size(&s.spec);
                    out.sheets.push(Placed { sheet_id: s.sheet_id.clone(), node: s.node.clone(), main_node: node.clone(), spec: s.spec.clone(), rect: Rect::new(x + opt.side_gap, y, x + opt.side_gap + sw, y + sh), side: i as i32 + 1, number });
                    x += opt.side_gap + sw;
                    row_h = row_h.max(sh);
                }
                y += row_h + opt.row_gap;
            }
        }
    }
    for p in &out.sheets {
        out.bounds = out.bounds.union(&p.rect);
    }
    out
}

/// The zoom for a jump to a page (the outline): zoomed in so that the page is at least `want`
/// times as big as the whole page fitting the view (`view_w` × `view_h` pixels, the page
/// `page_w` × `page_h` points), never zoomed out; `want` 0 (or less): the zoom stays. Zoomed far
/// out, a page tapped in the outline is then readable; at the usual zooms nothing changes.
pub fn jump_zoom(want: f32, view_w: f32, view_h: f32, page_w: f32, page_h: f32, zoom: f32) -> f32 {
    if want <= 0.0 || view_w <= 0.0 || view_h <= 0.0 || page_w <= 0.0 || page_h <= 0.0 {
        return zoom;
    }
    zoom.max(want.min(1.0) * (view_w / page_w).min(view_h / page_h))
}

/// The zooms the zoom menu's − and + step through (%).
pub const ZOOM_STEPS: [f32; 6] = [50.0, 75.0, 100.0, 150.0, 200.0, 300.0];

/// The zoom menu's − (`up` false) or + from `now` (%): the next of [`ZOOM_STEPS`] below or above
/// it (a zoom between two goes to the nearer one that way); past the last that way: `now`.
pub fn zoom_step(now: f32, up: bool) -> f32 {
    let next = if up { ZOOM_STEPS.iter().copied().find(|z| *z > now + 0.5) } else { ZOOM_STEPS.iter().rev().copied().find(|z| *z < now - 0.5) };
    next.unwrap_or(now)
}

/// Which of the main pages (`pages`: top and bottom of each, in order) is the current one in a
/// view showing `top`..`bottom` (page points): the first, from the top, of which at least half
/// shows or that fills at least half the view. Zoomed in that is the page in the middle of the
/// view; zoomed far out, with several pages in view, it is the page at the top (where a jump
/// from the outline puts a page), not the one that happens to be in the middle. Else the page
/// nearest the middle of the view; None without pages.
pub fn current_page(pages: &[(f32, f32)], top: f32, bottom: f32) -> Option<usize> {
    let view = (bottom - top).max(1e-3);
    let shows = |&(t, b): &(f32, f32)| {
        let seen = (b.min(bottom) - t.max(top)).max(0.0);
        seen > 0.0 && (seen >= (b - t) * 0.5 || seen >= view * 0.5)
    };
    if let Some(i) = pages.iter().position(shows) {
        return Some(i);
    }
    let mid = (top + bottom) / 2.0;
    let off = |&(t, b): &(f32, f32)| if mid < t { t - mid } else if mid > b { mid - b } else { 0.0 };
    (0..pages.len()).min_by(|&a, &b| off(&pages[a]).total_cmp(&off(&pages[b])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::{Background, Notebook, Side};

    #[test]
    fn column_side_sheets_groups_and_stable_numbers() {
        let nb = Notebook::create(1, "L").unwrap();
        let (s1, _) = nb.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
        nb.add_side_sheet(&s1, Side::Left, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        nb.add_side_sheet(&s1, Side::Right, 0, &SheetSpec::a4(Background::Blank)).unwrap();
        let g = nb.add_group(None, 1, "Woche 1").unwrap();
        nb.add_sheet(Some(&g), 0, &SheetSpec::a4(Background::Lines)).unwrap();
        nb.add_sheet(None, 2, &SheetSpec::board()).unwrap();
        let l = layout(&nb.outline(false), &nb.outline(true), Options::default());
        assert_eq!(l.total_pages, 3);
        let main = &l.sheets[0];
        assert_eq!((main.rect.x0, main.rect.y0, main.rect.x1), (-297.5, TOP, 297.5));
        let left = l.sheets.iter().find(|p| p.side == -1).unwrap();
        assert_eq!(left.rect.x1, main.rect.x0 - 28.0);
        assert_eq!(left.label(), "1 L1");
        assert_eq!(l.headers.len(), 1);
        assert_eq!(l.headers[0].rect.y0, TOP + 842.0 + 36.0);
        let board = l.sheets.last().unwrap();
        assert!(board.is_board());
        assert_eq!((board.rect.x1 - board.rect.x0, board.number), (BOARD_W, 3));

        // Folding the group hides its page but the board keeps number 3.
        nb.set_collapsed(&g, true).unwrap();
        let folded = layout(&nb.outline(false), &nb.outline(true), Options::default());
        assert_eq!(folded.sheets.last().unwrap().number, 3);
        assert_eq!(folded.sheets.iter().filter(|p| p.side == 0).count(), 2);
    }

    #[test]
    fn the_current_page_is_the_one_at_the_top_when_zoomed_out_and_the_middle_one_zoomed_in() {
        // Pages 842 tall with 40 between them.
        let pages: Vec<(f32, f32)> = (0..10).map(|i| (i as f32 * 882.0, i as f32 * 882.0 + 842.0)).collect();
        // Zoomed far out (the view shows about five pages), page 3 just jumped to (at the top):
        // page 3, though page 5 is in the middle.
        let top = 3.0 * 882.0 - 28.0;
        assert_eq!(current_page(&pages, top, top + 4400.0), Some(3));
        // Scrolled on so that most of page 3 is gone above: page 4.
        let top = 3.0 * 882.0 + 600.0;
        assert_eq!(current_page(&pages, top, top + 4400.0), Some(4));
        // Zoomed in (a third of a page in view): the page in view, also across a page edge.
        assert_eq!(current_page(&pages, 2.0 * 882.0 + 100.0, 2.0 * 882.0 + 380.0), Some(2));
        assert_eq!(current_page(&pages, 2.0 * 882.0 + 760.0, 2.0 * 882.0 + 1040.0), Some(3), "most of the view is page 3");
        assert_eq!(current_page(&pages, 2.0 * 882.0 + 600.0, 2.0 * 882.0 + 900.0), Some(2), "most of the view is page 2");
        // Between pages, past the end: the nearest.
        assert_eq!(current_page(&pages, 9000.0, 9200.0), Some(9));
        assert_eq!(current_page(&[], 0.0, 100.0), None);
    }

    #[test]
    fn the_zoom_steps_go_to_the_next_preset() {
        assert_eq!(zoom_step(100.0, true), 150.0);
        assert_eq!(zoom_step(100.0, false), 75.0);
        // Between two: the next one that way, not the one after.
        assert_eq!(zoom_step(110.0, true), 150.0);
        assert_eq!(zoom_step(110.0, false), 100.0);
        assert_eq!(zoom_step(100.4, false), 75.0, "a hair off a preset counts as on it");
        // Past the ends: it stays (− far out doesn't zoom in, + far in doesn't zoom out).
        assert_eq!(zoom_step(300.0, true), 300.0);
        assert_eq!(zoom_step(420.0, true), 420.0);
        assert_eq!(zoom_step(420.0, false), 300.0);
        assert_eq!(zoom_step(30.0, false), 30.0);
        assert_eq!(zoom_step(30.0, true), 50.0);
    }

    #[test]
    fn a_jump_zooms_in_to_the_size_asked_for_never_out() {
        // An A4 page in a 1200 × 842 px view at zoom 0.2: the whole page fits at 1.0 (its
        // height), three quarters of that asked for.
        assert!((jump_zoom(0.75, 1200.0, 842.0, 595.0, 842.0, 0.2) - 0.75).abs() < 1e-4);
        // A tall view (a tablet): its width decides.
        assert!((jump_zoom(0.5, 1190.0, 2000.0, 595.0, 842.0, 0.2) - 1.0).abs() < 1e-4);
        // Already bigger: the zoom stays; switched off: too.
        assert_eq!(jump_zoom(0.75, 1200.0, 842.0, 595.0, 842.0, 2.0), 2.0);
        assert_eq!(jump_zoom(0.0, 1200.0, 842.0, 595.0, 842.0, 0.2), 0.2);
        assert!((jump_zoom(3.0, 1200.0, 842.0, 595.0, 842.0, 0.2) - 1.0).abs() < 1e-4, "at most the whole page");
    }
}
