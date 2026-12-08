//! Where a row dragged in the outline lands: the gap between two rows the pointer is at (a
//! group's middle half: into the group, at its end), and the depth among those the gap allows,
//! picked by how far the pointer moved sideways since the drag started (one level per
//! `level_px`). The same rules as the Android app's `OutlineDrop.compute`.

use std::collections::HashMap;

use crate::notebook::OutlineRow;

/// Where a dragged row goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Into the gap: as the `index`-th row (counted without the dragged one) of `parent`
    /// (None: the main column), `depth` levels in; the line showing it is at `line_y` (the
    /// rows' coordinates).
    Gap { parent: Option<String>, index: usize, depth: u32, line_y: f32 },
    /// Into this group, at its end.
    Into(String),
}

fn node(r: &OutlineRow) -> &str {
    match r {
        OutlineRow::Group { node, .. } | OutlineRow::Sheet { node, .. } => node,
    }
}

fn depth(r: &OutlineRow) -> u32 {
    match r {
        OutlineRow::Group { depth, .. } | OutlineRow::Sheet { depth, .. } => *depth,
    }
}

/// `n` and the rows (of the visible `rows`) inside it.
pub fn subtree<'r>(rows: &'r [OutlineRow], n: &str) -> Vec<&'r str> {
    let Some(i0) = rows.iter().position(|r| node(r) == n) else { return Vec::new() };
    let d0 = depth(&rows[i0]);
    std::iter::once(node(&rows[i0])).chain(rows[i0 + 1..].iter().take_while(|r| depth(r) > d0).map(node)).collect()
}

/// Where `dragged` lands with the pointer at `y` having moved `dx` sideways, among the
/// visible outline `rows` whose top and bottom are in `bounds` (rows without bounds are not
/// shown and are skipped as gaps). None when it can't go anywhere there.
pub fn compute(rows: &[OutlineRow], bounds: &HashMap<String, (f32, f32)>, dragged: &str, dx: f32, y: f32, level_px: f32) -> Option<Target> {
    let i0 = rows.iter().position(|r| node(r) == dragged)?;
    let d0 = depth(&rows[i0]) as i64;
    let skip = subtree(rows, dragged);
    let cand: Vec<&OutlineRow> = rows.iter().filter(|r| !skip.contains(&node(r))).collect();
    if cand.is_empty() {
        return Some(Target::Gap { parent: None, index: 0, depth: 0, line_y: 0.0 });
    }
    let mut g = cand.len();
    for (k, r) in cand.iter().enumerate() {
        let Some(&(top, bottom)) = bounds.get(node(r)) else { continue };
        if y < top {
            g = k;
            break;
        }
        if y <= bottom {
            let f = (y - top) / (bottom - top).max(1.0);
            if matches!(r, OutlineRow::Group { .. }) && (0.25..=0.75).contains(&f) {
                return Some(Target::Into(node(r).to_string()));
            }
            g = if f < 0.5 { k } else { k + 1 };
            break;
        }
    }
    let a = g.checked_sub(1).and_then(|i| cand.get(i)).copied();
    let b = cand.get(g).copied();
    let min_d = b.map_or(0, depth) as i64;
    let below_a = a.map_or(0, |r| match r {
        OutlineRow::Group { depth, collapsed: false, .. } => depth + 1,
        r => depth(r),
    }) as i64;
    let max_d = min_d.max(below_a);
    let steps = if dx.is_nan() || level_px <= 0.0 { 0 } else { (dx / level_px).round() as i64 };
    let d = (d0 + steps).clamp(min_d, max_d);
    let mut parent = None;
    let mut p_idx: i64 = -1;
    if d > 0 {
        let mut k = g as i64 - 1;
        while k >= 0 && depth(cand[k as usize]) as i64 >= d {
            k -= 1;
        }
        match cand.get(usize::try_from(k).ok()?) {
            Some(OutlineRow::Group { node, .. }) => parent = Some(node.clone()),
            _ => return None,
        }
        p_idx = k;
    }
    let index = ((p_idx + 1) as usize..g).filter(|&i| depth(cand[i]) as i64 == d).count();
    let line_y = b.and_then(|r| bounds.get(node(r)).map(|b| b.0)).or_else(|| a.and_then(|r| bounds.get(node(r)).map(|b| b.1))).unwrap_or(0.0);
    Some(Target::Gap { parent, index, depth: d as u32, line_y })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::{Background, SheetSpec};

    fn sheet(n: &str, d: u32) -> OutlineRow {
        OutlineRow::Sheet { node: n.into(), depth: d, sheet_id: format!("s-{n}"), title: String::new(), spec: SheetSpec::a4(Background::Grid), left: Vec::new(), right: Vec::new() }
    }

    fn group(n: &str, d: u32) -> OutlineRow {
        OutlineRow::Group { node: n.into(), depth: d, title: n.into(), collapsed: false, count: 0 }
    }

    /// S1, G(open){ A, B }, S2 — rows 40 px high (the Android app's test).
    fn setup() -> (Vec<OutlineRow>, HashMap<String, (f32, f32)>) {
        let rows = vec![sheet("S1", 0), group("G", 0), sheet("A", 1), sheet("B", 1), sheet("S2", 0)];
        let bounds = rows.iter().enumerate().map(|(i, r)| (node(r).to_string(), (i as f32 * 40.0, i as f32 * 40.0 + 40.0))).collect();
        (rows, bounds)
    }

    fn drop(n: &str, y: f32, dx: f32) -> Option<Target> {
        let (rows, bounds) = setup();
        compute(&rows, &bounds, n, dx, y, 25.0)
    }

    fn gap(parent: Option<&str>, index: usize, depth: u32, line_y: f32) -> Option<Target> {
        Some(Target::Gap { parent: parent.map(str::to_string), index, depth, line_y })
    }

    #[test]
    fn rows_land_in_the_gaps_and_the_sideways_move_picks_the_depth() {
        assert_eq!(drop("S1", 195.0, 0.0), gap(None, 2, 0, 200.0), "the top page to the end");
        assert_eq!(drop("S2", 60.0, 0.0), Some(Target::Into("G".into())), "onto a group's middle: inside");
        assert_eq!(drop("S1", 118.0, 0.0), gap(Some("G"), 1, 1, 120.0), "between a group's pages: in the group");
        // B is G's last page: right below itself one level left, it leaves the group.
        assert_eq!(drop("B", 158.0, -30.0), gap(None, 2, 0, 160.0));
        assert_eq!(drop("B", 158.0, 0.0), gap(Some("G"), 1, 1, 160.0), "without the sideways move it stays");
        // After the last page of a group: one level right goes in at its end.
        assert_eq!(drop("S2", 198.0, 30.0), gap(Some("G"), 2, 1, 160.0));
        // A group never lands inside itself: its rows are skipped.
        let Some(Target::Gap { parent, .. }) = drop("G", 100.0, 0.0) else { panic!("a gap") };
        assert_eq!(parent, None);
        assert_eq!(subtree(&setup().0, "G"), vec!["G", "A", "B"]);
        assert_eq!(drop("gone", 10.0, 0.0), None);
    }
}
