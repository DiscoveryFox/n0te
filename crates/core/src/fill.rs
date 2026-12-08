//! The paint bucket: the area a tap fills, bounded by ink. The ink (its outlines, so a thick
//! line is a thick wall) goes onto a grid, gaps narrower than a few points close, the area
//! reachable from the tap is found, and its outline traced smooth, holes included (an island of
//! ink in it stays clear). If the area runs out to the edge it isn't closed and nothing is
//! filled. The result is the point list of a [`crate::ink::KIND_FILL`] stroke: the outline with
//! its holes joined in by zero-width links (filled with the non-zero rule).
//!
//! Two passes: a coarse grid over the whole page finds whether the area is closed and how far it
//! reaches, then a fine grid over just that reach (cells of a fraction of a point) finds its
//! edge, which runs under the ink up to the middle of each line (the ink is drawn over the
//! fill, so neither a gap nor a halo shows). The edge is traced between cells (marching squares,
//! interpolated) and lightly smoothed, so it follows a round line round, not in steps.
//!
//! The area eraser cuts holes into a fill the same way ([`cut`]): the fill on a fine grid, the
//! eraser's path cleared from it, what remains traced again, one fill per piece.

use crate::ink::Rect;

/// Coarse cells per page side (at most), and fine cells across the reached area (at most).
const COARSE: f32 = 600.0;
const FINE: f32 = 1000.0;
/// The finest cell (page points).
const FINEST: f32 = 0.22;

/// A grid of cells over part of the page: cell (i, j) has its middle at
/// (x0 + (i + 0.5) × cell, y0 + (j + 0.5) × cell); a ring of empty cells all round.
#[derive(Debug, Clone, Copy)]
struct Grid {
    x0: f32,
    y0: f32,
    cell: f32,
    w: usize,
    h: usize,
}

impl Grid {
    /// Over `r` with cells `cell` big, and one more cell all round.
    fn over(r: Rect, cell: f32) -> Grid {
        let w = (r.width() / cell).ceil() as usize + 2;
        let h = (r.height() / cell).ceil() as usize + 2;
        Grid { x0: r.x0 - cell, y0: r.y0 - cell, cell, w, h }
    }

    fn len(&self) -> usize {
        self.w * self.h
    }

    /// The cell a page point lies in (None outside).
    fn at(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let (i, j) = ((x - self.x0) / self.cell, (y - self.y0) / self.cell);
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.w && (j as usize) < self.h).then_some((i as usize, j as usize))
    }

    /// A cell's middle on the page.
    fn mid(&self, i: usize, j: usize) -> (f32, f32) {
        (self.x0 + (i as f32 + 0.5) * self.cell, self.y0 + (j as f32 + 0.5) * self.cell)
    }

    /// Polygons (x, y pairs, non-zero rule) onto the grid: the cells whose middle they cover.
    fn paint(&self, polys: impl IntoIterator<Item = Vec<(f32, f32)>>, out: &mut [bool]) {
        for pts in polys {
            if pts.len() < 3 {
                continue;
            }
            let (py0, py1) = pts.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
            let j0 = ((py0 - self.y0) / self.cell - 0.5).floor().max(0.0) as usize;
            let j1 = (((py1 - self.y0) / self.cell).ceil().max(0.0) as usize).min(self.h - 1);
            for j in j0..=j1 {
                let cy = self.y0 + (j as f32 + 0.5) * self.cell;
                for (a, b) in row_spans(&pts, cy) {
                    // Cells whose middle lies in a..b; a span thinner than a cell still marks one.
                    let fa = (a - self.x0) / self.cell - 0.5;
                    let fb = (b - self.x0) / self.cell - 0.5;
                    let (mut i0, mut i1) = (fa.ceil().max(0.0) as usize, (fb.floor().max(-1.0) + 1.0) as usize);
                    if i1 <= i0 {
                        i0 = (((a + b) / 2.0 - self.x0) / self.cell).max(0.0) as usize;
                        i1 = i0 + 1;
                    }
                    for i in i0.min(self.w)..i1.min(self.w) {
                        out[j * self.w + i] = true;
                    }
                }
            }
        }
    }
}

/// The cells reachable from (ti, tj) through `open` cells (4-neighbours); None when that reaches
/// the grid's outer ring.
fn flood(g: &Grid, open: &[bool], ti: usize, tj: usize) -> Option<Vec<bool>> {
    let mut filled = vec![false; g.len()];
    if !open[tj * g.w + ti] {
        return None;
    }
    let mut stack = vec![(ti, tj)];
    filled[tj * g.w + ti] = true;
    while let Some((i, j)) = stack.pop() {
        if i == 0 || j == 0 || i + 1 >= g.w || j + 1 >= g.h {
            return None;
        }
        for (ni, nj) in [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)] {
            let k = nj * g.w + ni;
            if !filled[k] && open[k] {
                filled[k] = true;
                stack.push((ni, nj));
            }
        }
    }
    Some(filled)
}

/// Distance (page points) from every cell to the nearest cell of `set`.
fn dist_to(g: &Grid, set: &[bool]) -> Vec<f32> {
    let outside: Vec<bool> = set.iter().map(|&s| !s).collect();
    crate::scribble::edt(&outside, g.w, g.h).into_iter().map(|d| d * g.cell).collect()
}

/// The walls (x, y pairs) as point lists, without what isn't a number.
fn wall_polys(walls: &[Vec<f32>], near: Option<Rect>) -> Vec<Vec<(f32, f32)>> {
    walls
        .iter()
        .map(|poly| poly.chunks_exact(2).map(|c| (c[0], c[1])).filter(|p| p.0.is_finite() && p.1.is_finite()).collect::<Vec<_>>())
        .filter(|pts| pts.len() >= 3)
        .filter(|pts| {
            near.is_none_or(|r| {
                let b = pts.iter().fold(Rect::EMPTY, |b, p| b.include(p.0, p.1));
                b.intersects(&r)
            })
        })
        .collect()
}

/// The area a tap at (x, y) fills: everything reachable from it inside `area` without crossing
/// `walls` (filled outline polygons, x, y pairs) or gaps in them narrower than 2 × `gap`. None
/// when it reaches the edge of `area` (not closed) or the tap is on ink.
pub fn region(walls: &[Vec<f32>], x: f32, y: f32, area: Rect, gap: f32) -> Option<Vec<(f32, f32)>> {
    if area.is_empty() || !area.contains(x, y) || !(area.width() * area.height()).is_finite() || !gap.is_finite() {
        return None;
    }
    let gap = gap.max(0.0);
    // Coarse: closed? and how far does it reach?
    let cg = Grid::over(area, (area.width().max(area.height()) / COARSE).max(0.5));
    let polys = wall_polys(walls, None);
    let mut ink = vec![false; cg.len()];
    cg.paint(polys.iter().cloned(), &mut ink);
    let open: Vec<bool> = dist_to(&cg, &ink).iter().map(|&d| d > gap).collect();
    let (ti, tj) = cg.at(x, y)?;
    let coarse = flood(&cg, &open, ti, tj)?;
    let mut reach = Rect::EMPTY;
    for j in 0..cg.h {
        for i in 0..cg.w {
            if coarse[j * cg.w + i] {
                let (cx, cy) = cg.mid(i, j);
                reach = reach.include(cx, cy);
            }
        }
    }
    // Fine: over the reach, with room for the gap band and the walls' far side.
    let margin = gap + 3.0 * cg.cell + 2.0;
    let fr = reach.inflate(margin);
    let fine_cell = (fr.width().max(fr.height()) / FINE).clamp(FINEST, cg.cell);
    let fg = Grid::over(fr, fine_cell);
    let mut ink = vec![false; fg.len()];
    let near: Vec<Vec<(f32, f32)>> = wall_polys(walls, Some(fr));
    fg.paint(near, &mut ink);
    let wall_d = dist_to(&fg, &ink);
    // Only as far as the coarse area went (give or take two of its cells): the fine grid sees
    // gaps a little differently, and a leak there must not run off.
    let coarse_near = {
        let d = dist_to(&cg, &coarse);
        move |px: f32, py: f32| cg.at(px, py).is_some_and(|(i, j)| d[j * cg.w + i] <= 2.0 * cg.cell)
    };
    let open: Vec<bool> = (0..fg.len())
        .map(|k| {
            let (i, j) = (k % fg.w, k / fg.w);
            let (px, py) = fg.mid(i, j);
            wall_d[k] > gap && coarse_near(px, py)
        })
        .collect();
    let (fi, fj) = fg.at(x, y)?;
    let filled = match flood(&fg, &open, fi, fj) {
        Some(f) => f,
        // The tap lies just on a wall the fine grid sees (or it ran out): the coarse area.
        None => return outline_of(&cg, &grown(&cg, &coarse, &vec![false; cg.len()], gap)),
    };
    outline_of(&fg, &grown(&fg, &filled, &ink, gap))
}

/// The reached cells grown back under what the gap took, up to the ink's edge, and into the
/// ink up to its middle (cells nearer this side of a line than the other).
fn grown(g: &Grid, filled: &[bool], ink: &[bool], gap: f32) -> Vec<bool> {
    let to_fill = dist_to(g, filled);
    let mut band: Vec<bool> = (0..g.len()).map(|k| !ink[k] && to_fill[k] <= gap + 0.5 * g.cell).collect();
    if !ink.iter().any(|&i| i) {
        return band;
    }
    let mut other: Vec<bool> = (0..g.len()).map(|k| !ink[k] && !band[k]).collect();
    // Small pockets in the area (the inside of a written o or e): nothing in them farther than
    // the gap from ink, closed off from the edge: filled too, as a hand would colour them in.
    let depth = crate::scribble::edt(&other, g.w, g.h);
    let mut seen = vec![false; g.len()];
    for s in 0..g.len() {
        if !other[s] || seen[s] {
            continue;
        }
        let (mut cells, mut stack, mut deep, mut edge) = (vec![s], vec![s], 0f32, false);
        seen[s] = true;
        while let Some(c) = stack.pop() {
            let (i, j) = (c % g.w, c / g.w);
            deep = deep.max(depth[c] * g.cell);
            edge |= i == 0 || j == 0 || i + 1 >= g.w || j + 1 >= g.h;
            let near = [(i > 0).then(|| c - 1), (i + 1 < g.w).then(|| c + 1), (j > 0).then(|| c - g.w), (j + 1 < g.h).then(|| c + g.w)];
            for n in near.into_iter().flatten() {
                if other[n] && !seen[n] {
                    seen[n] = true;
                    cells.push(n);
                    stack.push(n);
                }
            }
        }
        if !edge && deep <= gap {
            for c in cells {
                other[c] = false;
                band[c] = true;
            }
        }
    }
    let to_band = dist_to(g, &band);
    let to_other = dist_to(g, &other);
    (0..g.len()).map(|k| band[k] || (ink[k] && to_band[k] <= to_other[k] + 0.5 * g.cell)).collect()
}

/// The outline of the set cells as one fill polygon (outer edges one way round, holes the
/// other, joined), traced smooth; None when nothing is set.
fn outline_of(g: &Grid, mask: &[bool]) -> Option<Vec<(f32, f32)>> {
    let loops = contours(g, mask);
    if loops.is_empty() {
        return None;
    }
    Some(join(&loops))
}

/// The edges of the set cells as closed loops on the page (inside on the same side of each, so
/// holes run the other way round): marching squares over the cells softened a little, the
/// crossings interpolated between cell middles, then lightly smoothed and thinned out.
fn contours(g: &Grid, mask: &[bool]) -> Vec<Vec<(f32, f32)>> {
    let (w, h) = (g.w, g.h);
    // Softened: each cell the mean of its 3 × 3 (the edge falls between cells, a line at an
    // angle gets an even edge instead of steps). Outside the grid counts as empty.
    let at = |i: isize, j: isize| -> f32 { if i < 0 || j < 0 || i >= w as isize || j >= h as isize { 0.0 } else if mask[j as usize * w + i as usize] { 1.0 } else { 0.0 } };
    let mut f = vec![0f32; w * h];
    for j in 0..h as isize {
        for i in 0..w as isize {
            let mut s = 0.0;
            for dj in -1..=1 {
                for di in -1..=1 {
                    s += at(i + di, j + dj) * if di == 0 && dj == 0 { 4.0 } else if di == 0 || dj == 0 { 2.0 } else { 1.0 };
                }
            }
            f[j as usize * w + i as usize] = s / 16.0;
        }
    }
    // Squares between cell middles; crossings on their edges. An edge id: (j × w + i) × 2 +
    // (0: from (i, j) to (i + 1, j); 1: from (i, j) to (i, j + 1)).
    let v = |i: usize, j: usize| f[j * w + i];
    let inside = |i: usize, j: usize| v(i, j) > 0.5;
    let n_edges = w * h * 2;
    let mut next = vec![u32::MAX; n_edges];
    let mut pos = vec![(0f32, 0f32); n_edges];
    let cross = |e: usize, pos: &mut Vec<(f32, f32)>| {
        let (k, dir) = (e / 2, e % 2);
        let (i, j) = (k % w, k / w);
        let (i2, j2) = if dir == 0 { (i + 1, j) } else { (i, j + 1) };
        let (a, b) = (v(i, j), v(i2, j2));
        let t = if (b - a).abs() > 1e-6 { ((0.5 - a) / (b - a)).clamp(0.0, 1.0) } else { 0.5 };
        let (pa, pb) = (g.mid(i, j), g.mid(i2, j2));
        pos[e] = (pa.0 + (pb.0 - pa.0) * t, pa.1 + (pb.1 - pa.1) * t);
    };
    for j in 0..h.saturating_sub(1) {
        for i in 0..w.saturating_sub(1) {
            // Corners clockwise on the page (y down): a top left, b top right, c bottom right, d bottom left.
            let corner = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let ins = corner.map(|(ci, cj)| inside(ci, cj));
            if ins.iter().all(|&s| s) || ins.iter().all(|&s| !s) {
                continue;
            }
            // The square's edges in the same order (top, right, bottom, left) as edge ids.
            let edges = [(j * w + i) * 2, (j * w + i + 1) * 2 + 1, ((j + 1) * w + i) * 2, (j * w + i) * 2 + 1];
            // Crossings going round: (edge, true when it goes from inside to outside).
            let mut xs: Vec<(usize, bool)> = Vec::with_capacity(4);
            for s in 0..4 {
                let (p, q) = (ins[s], ins[(s + 1) % 4]);
                if p != q {
                    xs.push((edges[s], p));
                }
            }
            let saddle_in = xs.len() == 4 && (v(i, j) + v(i + 1, j) + v(i + 1, j + 1) + v(i, j + 1)) / 4.0 > 0.5;
            let m = xs.len();
            for (s, &(e, out)) in xs.iter().enumerate() {
                if out {
                    continue;
                }
                // From where it comes in to where it goes out: the next crossing round, or the
                // one before it when the middle of a saddle is inside (inside stays on one side).
                let (to, _) = if saddle_in { xs[(s + m - 1) % m] } else { xs[(s + 1) % m] };
                cross(e, &mut pos);
                cross(to, &mut pos);
                next[e] = to as u32;
            }
        }
    }
    let mut loops = Vec::new();
    let mut seen = vec![false; n_edges];
    for start in 0..n_edges {
        if next[start] == u32::MAX || seen[start] {
            continue;
        }
        let mut l = Vec::new();
        let mut e = start;
        while !seen[e] && next[e] != u32::MAX {
            seen[e] = true;
            l.push(pos[e]);
            e = next[e] as usize;
        }
        if l.len() >= 3 {
            loops.push(l);
        }
    }
    loops
        .into_iter()
        .map(|l| simplify(&smooth_loop(&l), g.cell * 0.12))
        .filter(|l| l.len() >= 3 && loop_area(l).abs() >= g.cell * g.cell * 2.0)
        .collect()
}

/// A closed loop with each point moved halfway to the mean of its neighbours (once).
fn smooth_loop(l: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let n = l.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
            ((a.0 + 2.0 * b.0 + c.0) / 4.0, (a.1 + 2.0 * b.1 + c.1) / 4.0)
        })
        .collect()
}

/// The signed area of a closed loop.
fn loop_area(l: &[(f32, f32)]) -> f32 {
    let n = l.len();
    (0..n).map(|i| l[i].0 * l[(i + 1) % n].1 - l[(i + 1) % n].0 * l[i].1).sum::<f32>() / 2.0
}

/// The area eraser over a fill: `poly` (a fill stroke's points, holes joined in, non-zero
/// rule) with the eraser's path (x, y, radius per point) cut out. None when the path doesn't
/// touch it; else what remains, one fill polygon per separate piece (holes joined in), empty
/// when nothing does.
pub fn cut(poly: &[(f32, f32)], path: &[(f32, f32, f32)]) -> Option<Vec<Vec<(f32, f32)>>> {
    let pts: Vec<(f32, f32)> = poly.iter().copied().filter(|p| p.0.is_finite() && p.1.is_finite()).collect();
    let path: Vec<(f32, f32, f32)> = path.iter().copied().filter(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite()).collect();
    if pts.len() < 3 || path.is_empty() {
        return None;
    }
    let b = pts.iter().fold(Rect::EMPTY, |b, p| b.include(p.0, p.1));
    if !(b.width() * b.height()).is_finite() || b.is_empty() {
        return None;
    }
    let g = Grid::over(b, (b.width().max(b.height()) / FINE).max(FINEST));
    let mut mask = vec![false; g.len()];
    g.paint([pts], &mut mask);
    // Clear what the eraser went over (round dabs joined along its way).
    let mut hit = false;
    for k in 0..path.len() {
        let (ax, ay, ar) = path[k];
        let (bx, by, br) = path[(k + 1).min(path.len() - 1)];
        let r = ar.max(br).max(0.0);
        let (lo_i, lo_j) = (((ax.min(bx) - r - g.x0) / g.cell).floor().max(0.0) as usize, ((ay.min(by) - r - g.y0) / g.cell).floor().max(0.0) as usize);
        let (hi_i, hi_j) = ((((ax.max(bx) + r - g.x0) / g.cell).ceil().max(0.0)) as usize, (((ay.max(by) + r - g.y0) / g.cell).ceil().max(0.0)) as usize);
        for j in lo_j..hi_j.min(g.h) {
            for i in lo_i..hi_i.min(g.w) {
                let c = j * g.w + i;
                if !mask[c] {
                    continue;
                }
                let (px, py) = g.mid(i, j);
                let (dx, dy) = (bx - ax, by - ay);
                let l2 = dx * dx + dy * dy;
                let t = if l2 < 1e-9 { 0.0 } else { (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0) };
                let rr = ar + (br - ar) * t;
                if (px - (ax + dx * t)).hypot(py - (ay + dy * t)) <= rr {
                    mask[c] = false;
                    hit = true;
                }
            }
        }
    }
    if !hit {
        return None;
    }
    // Each piece on its own (4-neighbours), its holes with it.
    let mut label = vec![0u32; g.len()];
    let mut pieces = Vec::new();
    for s in 0..g.len() {
        if !mask[s] || label[s] != 0 {
            continue;
        }
        let id = pieces.len() as u32 + 1;
        let mut cells = vec![s];
        let mut stack = vec![s];
        label[s] = id;
        while let Some(c) = stack.pop() {
            let (i, j) = (c % g.w, c / g.w);
            let mut near = Vec::with_capacity(4);
            if i > 0 {
                near.push(c - 1);
            }
            if i + 1 < g.w {
                near.push(c + 1);
            }
            if j > 0 {
                near.push(c - g.w);
            }
            if j + 1 < g.h {
                near.push(c + g.w);
            }
            for n in near {
                if mask[n] && label[n] == 0 {
                    label[n] = id;
                    cells.push(n);
                    stack.push(n);
                }
            }
        }
        // Crumbs a few cells big are dropped.
        if cells.len() < 6 {
            continue;
        }
        let mut own = vec![false; g.len()];
        for c in cells {
            own[c] = true;
        }
        if let Some(p) = outline_of(&g, &own) {
            pieces.push(p);
        }
    }
    Some(pieces)
}

/// Where a row at `y` is inside a polygon (non-zero rule).
fn row_spans(poly: &[(f32, f32)], y: f32) -> Vec<(f32, f32)> {
    let n = poly.len();
    let mut cross: Vec<(f32, i32)> = Vec::new();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a.1 <= y && b.1 > y) || (b.1 <= y && a.1 > y) {
            cross.push((a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0), if b.1 > a.1 { 1 } else { -1 }));
        }
    }
    cross.sort_by(|p, q| p.0.total_cmp(&q.0));
    let (mut wn, mut start, mut out) = (0, 0.0, Vec::new());
    for (x, d) in cross {
        let was = wn;
        wn += d;
        if was == 0 && wn != 0 {
            start = x;
        } else if was != 0 && wn == 0 {
            out.push((start, x));
        }
    }
    out
}

/// A closed outline with points on straight runs dropped (Douglas–Peucker, `eps` points).
fn simplify(l: &[(f32, f32)], eps: f32) -> Vec<(f32, f32)> {
    if l.len() < 4 {
        return l.to_vec();
    }
    // Split the loop at its first point and the point farthest from it.
    let far = (1..l.len()).max_by(|&a, &b| dist(l[0], l[a]).total_cmp(&dist(l[0], l[b]))).unwrap_or(1);
    let mut out = dp(&l[..=far], eps);
    let mut back: Vec<(f32, f32)> = l[far..].to_vec();
    back.push(l[0]);
    let second = dp(&back, eps);
    out.pop();
    out.extend_from_slice(&second[..second.len() - 1]);
    out
}

fn dp(p: &[(f32, f32)], eps: f32) -> Vec<(f32, f32)> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let (a, b) = (p[0], p[p.len() - 1]);
    let (mut idx, mut dmax) = (0, 0.0);
    for (i, &q) in p.iter().enumerate().take(p.len() - 1).skip(1) {
        let d = seg_dist(q, a, b);
        if d > dmax {
            (idx, dmax) = (i, d);
        }
    }
    if dmax <= eps {
        return vec![a, b];
    }
    let mut left = dp(&p[..=idx], eps);
    let right = dp(&p[idx..], eps);
    left.pop();
    left.extend(right);
    left
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn seg_dist(q: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-9 { 0.0 } else { (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
    dist(q, (a.0 + dx * t, a.1 + dy * t))
}

/// Several outlines as one polygon: each in turn, linked through their first points and back
/// the same way (the links have no area).
fn join(loops: &[Vec<(f32, f32)>]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for l in loops {
        out.extend_from_slice(l);
        out.push(l[0]);
    }
    for l in loops.iter().rev().skip(1) {
        out.push(l[0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::{Brush, InkPoint, KIND_FILL, outline, outline_mesh};

    /// A rectangle's outline as a wall `w` wide (x, y pairs of a filled polygon with a hole).
    fn frame(x0: f32, y0: f32, x1: f32, y1: f32, w: f32) -> Vec<f32> {
        let o = [(x0 - w, y0 - w), (x1 + w, y0 - w), (x1 + w, y1 + w), (x0 - w, y1 + w)];
        let i = [(x0 + w, y0 + w), (x0 + w, y1 - w), (x1 - w, y1 - w), (x1 - w, y0 + w)];
        let mut v = Vec::new();
        for p in o.iter().chain(&[o[0], i[0]]).chain(&i).chain(&[i[0], o[0]]) {
            v.extend_from_slice(&[p.0, p.1]);
        }
        v
    }

    fn winding(x: f32, y: f32, poly: &[(f32, f32)]) -> i32 {
        let n = poly.len();
        let mut w = 0;
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let cross = (b.0 - a.0) * (y - a.1) - (x - a.0) * (b.1 - a.1);
            if a.1 <= y && b.1 > y && cross > 0.0 {
                w += 1;
            } else if b.1 <= y && a.1 > y && cross < 0.0 {
                w -= 1;
            }
        }
        w
    }

    #[test]
    fn a_tap_inside_a_box_fills_the_box_and_leaves_an_island_clear() {
        let page = Rect::new(0.0, 0.0, 400.0, 400.0);
        let walls = vec![frame(100.0, 100.0, 300.0, 250.0, 1.0), frame(180.0, 160.0, 220.0, 190.0, 1.0)];
        let poly = region(&walls, 120.0, 120.0, page, 3.0).expect("closed");
        assert_ne!(winding(150.0, 200.0, &poly), 0, "inside the box");
        assert_eq!(winding(350.0, 350.0, &poly), 0, "outside");
        assert_eq!(winding(200.0, 175.0, &poly), 0, "the island's inside stays clear");
        // Under the ink but not past it.
        assert_ne!(winding(100.5, 200.0, &poly), 0);
        assert_eq!(winding(97.0, 200.0, &poly), 0);
        // As a stroke: drawn the same by every renderer.
        let pts: Vec<InkPoint> = poly.iter().map(|&(x, y)| InkPoint { x, y, pressure: 0.5, t_ms: 0 }).collect();
        let b = Brush { width: 1.0, thinning: 0.0, color: 0x55D71921, kind: KIND_FILL };
        assert!(outline(&pts, &b).len() >= 8);
        let (mut xy, mut idx) = (Vec::new(), Vec::new());
        outline_mesh(&pts, &b, &mut xy, &mut idx);
        assert!(idx.len() > 100);
        // Hatched: bars only inside.
        let hatched = outline(&pts, &b.with_dash(crate::ink::DASH_DASHED));
        assert!(hatched.len() > 40);
    }

    #[test]
    fn an_open_shape_or_a_tap_on_ink_fills_nothing_and_small_gaps_close() {
        let page = Rect::new(0.0, 0.0, 400.0, 400.0);
        assert!(region(&[], 200.0, 200.0, page, 3.0).is_none(), "open: runs out to the edge");
        let walls = vec![frame(100.0, 100.0, 300.0, 250.0, 1.0)];
        assert!(region(&walls, 100.0, 175.0, page, 3.0).is_none(), "on the ink");
        // A gap of 4 points in the frame (a hand-drawn box that didn't quite close) is closed.
        let mut gappy = vec![];
        let seg = |x0: f32, y0: f32, x1: f32, y1: f32| vec![x0, y0, x1, y0, x1, y1, x0, y1];
        gappy.push(seg(99.0, 99.0, 301.0, 101.0)); // top
        gappy.push(seg(99.0, 249.0, 301.0, 251.0)); // bottom
        gappy.push(seg(299.0, 99.0, 301.0, 251.0)); // right
        gappy.push(seg(99.0, 99.0, 101.0, 170.0)); // left, upper
        gappy.push(seg(99.0, 174.0, 101.0, 251.0)); // left, lower (gap 170–174)
        assert!(region(&gappy, 200.0, 175.0, page, 3.0).is_some());
        assert!(region(&gappy, 200.0, 175.0, page, 1.0).is_none(), "too small a gap setting: it leaks");
    }

    /// A ring (a round line `w` wide about (cx, cy) with radius `r`) as a wall.
    fn ring(cx: f32, cy: f32, r: f32, w: f32) -> Vec<f32> {
        let n = 180;
        let pt = |k: usize, rr: f32| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            (cx + rr * a.cos(), cy + rr * a.sin())
        };
        let mut v = Vec::new();
        for k in 0..=n {
            let p = pt(k % n, r + w / 2.0);
            v.extend_from_slice(&[p.0, p.1]);
        }
        for k in (0..=n).rev() {
            let p = pt(k % n, r - w / 2.0);
            v.extend_from_slice(&[p.0, p.1]);
        }
        v
    }

    /// The loops of a fill polygon (split where the zero-width links go back to a loop's start).
    fn edge_points(poly: &[(f32, f32)]) -> Vec<(f32, f32)> {
        poly.to_vec()
    }

    #[test]
    fn a_round_line_is_filled_round_up_to_its_middle() {
        let page = Rect::new(0.0, 0.0, 595.0, 842.0);
        for (r, w) in [(80.0, 1.5), (30.0, 0.5), (200.0, 3.0)] {
            let poly = region(&[ring(300.0, 400.0, r, w)], 300.0, 400.0, page, 3.0).expect("closed");
            // Every point of its edge lies on the line's middle, give or take a little: smooth,
            // no steps of a grid cell, no halo outside a thin line.
            let off = edge_points(&poly).iter().map(|p| ((p.0 - 300.0).hypot(p.1 - 400.0) - r).abs()).fold(0.0f32, f32::max);
            assert!(off < 0.35 + w * 0.25, "radius {r}, width {w}: off by up to {off}");
            assert_ne!(winding(300.0 + r - w, 400.0, &poly), 0);
            assert_eq!(winding(300.0 + r + w / 2.0 + 0.4, 400.0, &poly), 0, "not past the line");
        }
    }

    #[test]
    fn a_whole_page_fills_quickly() {
        let page = Rect::new(0.0, 0.0, 595.0, 842.0);
        let walls = vec![frame(20.0, 20.0, 575.0, 822.0, 1.0), ring(300.0, 400.0, 60.0, 1.0)];
        let t = std::time::Instant::now();
        let poly = region(&walls, 50.0, 50.0, page, 3.0).expect("closed");
        let ms = t.elapsed().as_millis();
        println!("a whole page: {ms} ms, {} points", poly.len());
        // About 0.3 s optimised; an unoptimised (debug) build on a CI runner takes several times that.
        let limit = if cfg!(debug_assertions) { 8000 } else { 1500 };
        assert!(ms < limit, "{ms} ms");
        assert_eq!(winding(300.0, 400.0, &poly), 0, "the ring's inside stays clear");
        assert_ne!(winding(300.0, 300.0, &poly), 0);
    }

    #[test]
    fn the_area_eraser_cuts_holes_and_pieces() {
        let square = vec![(100.0, 100.0), (300.0, 100.0), (300.0, 300.0), (100.0, 300.0), (100.0, 100.0)];
        assert!(cut(&square, &[(400.0, 400.0, 5.0)]).is_none(), "missed");
        // A dab in the middle: one piece with a hole.
        let one = cut(&square, &[(200.0, 200.0, 10.0)]).expect("cut");
        assert_eq!(one.len(), 1);
        assert_eq!(winding(200.0, 200.0, &one[0]), 0, "the hole");
        assert_eq!(winding(207.0, 200.0, &one[0]), 0);
        assert_ne!(winding(215.0, 200.0, &one[0]), 0);
        assert_ne!(winding(101.0, 101.0, &one[0]), 0, "the corner stays sharp enough");
        // Across: two pieces.
        let two = cut(&square, &[(200.0, 50.0, 8.0), (200.0, 350.0, 8.0)]).expect("cut");
        assert_eq!(two.len(), 2);
        // A hole in a fill with a hole (a ring's fill) keeps both.
        let ringed = region(&[ring(200.0, 200.0, 90.0, 1.0), ring(200.0, 200.0, 30.0, 1.0)], 200.0, 140.0, Rect::new(0.0, 0.0, 400.0, 400.0), 3.0).unwrap();
        let cut_ring = cut(&ringed, &[(260.0, 200.0, 8.0)]).expect("cut");
        assert_eq!(cut_ring.len(), 1);
        assert_eq!(winding(200.0, 200.0, &cut_ring[0]), 0, "the old hole");
        assert_eq!(winding(260.0, 200.0, &cut_ring[0]), 0, "the new one");
        assert_ne!(winding(200.0, 140.0, &cut_ring[0]), 0);
        // All of it: nothing left.
        assert_eq!(cut(&square, &[(200.0, 200.0, 200.0)]).map(|v| v.len()), Some(0));
    }
}
