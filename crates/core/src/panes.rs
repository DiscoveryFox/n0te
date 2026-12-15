//! More than two panes in the split ("Mehr als zwei Bereiche" in the settings), the same on
//! every device: the room is cut again and again — any pane split once more side by side or
//! above each other, up to [`MAX_PANES`]. A closed pane's part goes to the part beside it.

/// A pane's or a part's place (px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// How the room is cut: a pane (its key), or two parts.
#[derive(Debug, Clone, PartialEq)]
pub enum Tile {
    Pane(u64),
    /// Two parts side by side (`across`) or above each other; the first takes `at` of the room.
    Cut { across: bool, at: f32, a: Box<Tile>, b: Box<Tile> },
}

/// At most this many panes.
pub const MAX_PANES: usize = 4;

/// A cut as laid out: its number (for [`Tile::set_at`]), side by side, the part it cuts, its share.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutAt {
    pub index: usize,
    pub across: bool,
    pub room: Room,
    pub at: f32,
}

impl Tile {
    /// Two panes, cut as given.
    pub fn two(across: bool, at: f32, a: u64, b: u64) -> Tile {
        Tile::Cut { across, at, a: Box::new(Tile::Pane(a)), b: Box::new(Tile::Pane(b)) }
    }

    /// The panes in reading order (left before right, top before bottom).
    pub fn keys(&self) -> Vec<u64> {
        match self {
            Tile::Pane(k) => vec![*k],
            Tile::Cut { a, b, .. } => [a.keys(), b.keys()].concat(),
        }
    }

    /// Pane `key` split: `new` beside it (after it), side by side or above each other.
    pub fn split(&mut self, key: u64, new: u64, across: bool) -> bool {
        match self {
            Tile::Pane(k) if *k == key => {
                *self = Tile::two(across, 0.5, key, new);
                true
            }
            Tile::Pane(_) => false,
            Tile::Cut { a, b, .. } => a.split(key, new, across) || b.split(key, new, across),
        }
    }

    /// Without pane `key`: its part goes to the part beside it. None when nothing is left.
    pub fn without(self, key: u64) -> Option<Tile> {
        match self {
            Tile::Pane(k) if k == key => None,
            Tile::Pane(_) => Some(self),
            Tile::Cut { across, at, a, b } => match (a.without(key), b.without(key)) {
                (Some(a), Some(b)) => Some(Tile::Cut { across, at, a: Box::new(a), b: Box::new(b) }),
                (Some(t), None) | (None, Some(t)) => Some(t),
                (None, None) => None,
            },
        }
    }

    /// The pane after `key` in reading order (the first after the last): where "beside" goes.
    pub fn next_after(&self, key: u64) -> Option<u64> {
        let keys = self.keys();
        let i = keys.iter().position(|k| *k == key)?;
        keys.get((i + 1) % keys.len()).copied().filter(|k| *k != key)
    }

    /// Pane `from` is now called `to` (another notebook took its place).
    pub fn rename(&mut self, from: u64, to: u64) {
        match self {
            Tile::Pane(k) if *k == from => *k = to,
            Tile::Pane(_) => {}
            Tile::Cut { a, b, .. } => {
                a.rename(from, to);
                b.rename(from, to);
            }
        }
    }

    /// Pane `key` and the pane beside it in its cut change places (when that is one pane).
    pub fn swap(&mut self, key: u64) -> bool {
        if let Tile::Cut { a, b, .. } = self {
            match (a.as_mut(), b.as_mut()) {
                (Tile::Pane(x), Tile::Pane(y)) if *x == key || *y == key => {
                    std::mem::swap(x, y);
                    return true;
                }
                _ => return a.swap(key) || b.swap(key),
            }
        }
        false
    }

    /// Where the panes are in `room` (`gap` between parts) and where the cuts are.
    pub fn rects(&self, room: Room, gap: f32, panes: &mut Vec<(u64, Room)>, cuts: &mut Vec<CutAt>) {
        match self {
            Tile::Pane(k) => panes.push((*k, room)),
            Tile::Cut { across, at, a, b } => {
                let index = cuts.len();
                let f = at.clamp(0.1, 0.9);
                cuts.push(CutAt { index, across: *across, room, at: f });
                let (before, after) = ((gap / 2.0).floor(), gap - (gap / 2.0).floor());
                let (ra, rb) = if *across {
                    let cut = room.x + (room.w * f).floor();
                    (Room { w: cut - before - room.x, ..room }, Room { x: cut + after, w: room.x + room.w - cut - after, ..room })
                } else {
                    let cut = room.y + (room.h * f).floor();
                    (Room { h: cut - before - room.y, ..room }, Room { y: cut + after, h: room.y + room.h - cut - after, ..room })
                };
                a.rects(ra, gap, panes, cuts);
                b.rects(rb, gap, panes, cuts);
            }
        }
    }

    /// Cut number `index` (in [`Tile::rects`]'s order) rests at share `at` (kept off the edges).
    pub fn set_at(&mut self, index: usize, at: f32) {
        fn walk(t: &mut Tile, index: usize, at: f32, n: &mut usize) -> bool {
            let Tile::Cut { at: here, a, b, .. } = t else { return false };
            if *n == index {
                *here = at.clamp(0.12, 0.88);
                return true;
            }
            *n += 1;
            walk(a, index, at, n) || walk(b, index, at, n)
        }
        walk(self, index, at, &mut 0);
    }

    /// As text, to keep or hand over: "p7" a pane, "a0.5(p1,p2)" side by side, "d0.3(…,…)" above each other.
    pub fn text(&self) -> String {
        match self {
            Tile::Pane(k) => format!("p{k}"),
            Tile::Cut { across, at, a, b } => format!("{}{}({},{})", if *across { 'a' } else { 'd' }, at, a.text(), b.text()),
        }
    }

    /// From [`Tile::text`]; None for anything else.
    pub fn parse(s: &str) -> Option<Tile> {
        fn tile(s: &str) -> Option<(Tile, &str)> {
            let (c, rest) = (s.chars().next()?, &s[1..]);
            match c {
                'p' => {
                    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                    Some((Tile::Pane(rest[..end].parse().ok()?), &rest[end..]))
                }
                'a' | 'd' => {
                    let open = rest.find('(')?;
                    let at: f32 = rest[..open].parse().ok()?;
                    let (a, rest) = tile(&rest[open + 1..])?;
                    let (b, rest) = tile(rest.strip_prefix(',')?)?;
                    Some((Tile::Cut { across: c == 'a', at, a: Box::new(a), b: Box::new(b) }, rest.strip_prefix(')')?))
                }
                _ => None,
            }
        }
        tile(s.trim()).filter(|(_, rest)| rest.is_empty()).map(|(t, _)| t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_panes_are_cut_again_and_again_and_close_into_the_part_beside() {
        // 1 | 2 side by side, then 2 split above/below into 2 and 3, then 1 into 1 and 4.
        let mut t = Tile::two(true, 0.5, 1, 2);
        assert!(t.split(2, 3, false));
        assert!(t.split(1, 4, false));
        assert!(!t.split(9, 5, true), "no pane 9");
        assert_eq!(t.keys(), vec![1, 4, 2, 3]);
        let (mut panes, mut cuts) = (Vec::new(), Vec::new());
        t.rects(Room { x: 0.0, y: 0.0, w: 1000.0, h: 600.0 }, 6.0, &mut panes, &mut cuts);
        let at = |k: u64| panes.iter().find(|(x, _)| *x == k).unwrap().1;
        assert_eq!(at(1), Room { x: 0.0, y: 0.0, w: 497.0, h: 297.0 });
        assert_eq!(at(4), Room { x: 0.0, y: 303.0, w: 497.0, h: 297.0 });
        assert_eq!(at(2), Room { x: 503.0, y: 0.0, w: 497.0, h: 297.0 });
        assert_eq!(at(3), Room { x: 503.0, y: 303.0, w: 497.0, h: 297.0 });
        assert_eq!(cuts.len(), 3);
        // The first cut moved: the left column narrower.
        t.set_at(0, 0.3);
        let (mut panes, mut cuts) = (Vec::new(), Vec::new());
        t.rects(Room { x: 0.0, y: 0.0, w: 1000.0, h: 600.0 }, 6.0, &mut panes, &mut cuts);
        assert_eq!(panes[0].1.w, 297.0);
        // "Beside" is the next one in reading order; swapping goes within a cut.
        assert_eq!((t.next_after(1), t.next_after(3)), (Some(4), Some(1)));
        assert!(t.swap(4));
        assert_eq!(t.keys(), vec![4, 1, 2, 3]);
        let mut r = t.clone();
        r.rename(3, 7);
        assert_eq!(r.keys(), vec![4, 1, 2, 7]);
        // As text and back.
        assert_eq!(Tile::parse(&t.text()), Some(t.clone()));
        assert_eq!(Tile::parse("a0.5(p1,p2)"), Some(Tile::two(true, 0.5, 1, 2)));
        assert_eq!((Tile::parse("x"), Tile::parse("a0.5(p1,p2"), Tile::parse("p1 p2")), (None, None, None));
        // Closing: the part beside takes the room.
        let t = t.without(2).unwrap();
        assert_eq!(t.keys(), vec![4, 1, 3]);
        let t = t.without(4).unwrap().without(1).unwrap();
        assert_eq!(t, Tile::Pane(3));
        assert!(t.without(3).is_none());
    }
}
