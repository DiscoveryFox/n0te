//! "Folien sammeln": a lecture's slides (or a board) out of its video. The app samples the
//! video about once a second as a tiny grey picture ([`thumb`], [`THUMB_W`] × [`THUMB_H`]); a
//! [`SlideWatch`] says when a new slide has stood still long enough to keep it (a picture taken
//! then goes into the notebook with a link to its time). Fades, black frames and a slide seen
//! before are left out.

/// The grey pictures compared: this wide …
pub const THUMB_W: usize = 32;
/// … and this tall (16:9).
pub const THUMB_H: usize = 18;

/// Two samples this alike (mean difference, 0..1) show the same thing.
pub const STILL: f32 = 0.025;
/// A slide differs at least this much from the last one kept.
pub const CHANGE: f32 = 0.06;
/// A slide this close to any kept before is one seen again (left out).
pub const SEEN: f32 = 0.03;
/// A slide is kept once it stood still this long (s).
pub const STABLE_S: f64 = 2.0;

/// `rgba` (`w` × `h` px) as the tiny grey picture compared: [`THUMB_W`] × [`THUMB_H`] averages
/// of the areas they cover. Nonsense sizes give a black one.
pub fn thumb(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; THUMB_W * THUMB_H];
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return out;
    }
    for ty in 0..THUMB_H {
        let (y0, y1) = (ty * h / THUMB_H, ((ty + 1) * h / THUMB_H).max(ty * h / THUMB_H + 1).min(h));
        for tx in 0..THUMB_W {
            let (x0, x1) = (tx * w / THUMB_W, ((tx + 1) * w / THUMB_W).max(tx * w / THUMB_W + 1).min(w));
            let (mut sum, mut n) = (0u64, 0u64);
            // At most 8 × 8 samples per cell: big frames stay cheap.
            let sy = ((y1 - y0) / 8).max(1);
            let sx = ((x1 - x0) / 8).max(1);
            let mut y = y0;
            while y < y1 {
                let mut x = x0;
                while x < x1 {
                    let i = (y * w + x) * 4;
                    let (r, g, b) = (rgba[i] as u64, rgba[i + 1] as u64, rgba[i + 2] as u64);
                    sum += (r * 299 + g * 587 + b * 114) / 1000;
                    n += 1;
                    x += sx;
                }
                y += sy;
            }
            out[ty * THUMB_W + tx] = (sum / n.max(1)) as u8;
        }
    }
    out
}

/// How different two grey pictures are: the mean difference of their cells, 0..1 (pictures of
/// different sizes: 1).
pub fn diff(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 1.0;
    }
    let s: u64 = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u64).sum();
    s as f32 / (a.len() as f32 * 255.0)
}

/// Whether a grey picture is (nearly) one colour: black between slides, a fade.
pub fn is_flat(a: &[u8]) -> bool {
    if a.is_empty() {
        return true;
    }
    let mean = a.iter().map(|v| *v as f32).sum::<f32>() / a.len() as f32;
    let var = a.iter().map(|v| (*v as f32 - mean).powi(2)).sum::<f32>() / a.len() as f32;
    var.sqrt() < 4.0
}

/// Watches samples for new slides.
#[derive(Debug, Default, Clone)]
pub struct SlideWatch {
    /// What shows now and since when.
    now: Option<(f64, Vec<u8>)>,
    /// Whether what shows now was handled (kept or left out).
    handled: bool,
    /// The slides kept so far (their pictures).
    kept: Vec<Vec<u8>>,
}

impl SlideWatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Slides kept so far.
    pub fn count(&self) -> usize {
        self.kept.len()
    }

    /// A sample at `t` (s): the time of a new slide to keep (when it started to show), once it
    /// stood still for [`STABLE_S`]; else None. Samples going back in time (a seek) start over
    /// from there (the slides kept stay known).
    pub fn feed(&mut self, t: f64, thumb: Vec<u8>) -> Option<f64> {
        if !t.is_finite() || thumb.len() != THUMB_W * THUMB_H {
            return None;
        }
        match &self.now {
            Some((since, cur)) if t >= *since && diff(cur, &thumb) < STILL => {
                if self.handled || t - since < STABLE_S {
                    return None;
                }
                let since = *since;
                self.handled = true;
                let cur = cur.clone();
                if is_flat(&cur) || self.kept.iter().any(|k| diff(k, &cur) < SEEN) {
                    return None;
                }
                if self.kept.last().is_some_and(|k| diff(k, &cur) < CHANGE) {
                    return None;
                }
                self.kept.push(cur);
                Some(since)
            }
            _ => {
                self.now = Some((t, thumb));
                self.handled = false;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slide: a background with a bar of text at row `row`.
    fn slide(bg: u8, row: usize) -> Vec<u8> {
        let mut v = vec![bg; THUMB_W * THUMB_H];
        for x in 4..28 {
            v[row * THUMB_W + x] = 255 - bg;
            v[(row + 1) * THUMB_W + x] = 255 - bg;
        }
        v
    }

    fn noisy(mut v: Vec<u8>, k: u8) -> Vec<u8> {
        for (i, p) in v.iter_mut().enumerate() {
            if i % 7 == 0 {
                *p = p.saturating_add(k);
            }
        }
        v
    }

    #[test]
    fn pictures_shrink_to_grey_cells() {
        let (w, h) = (64, 36);
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let v = if x < w / 2 { 255 } else { 0 };
                rgba[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let t = thumb(&rgba, w, h);
        assert_eq!(t.len(), THUMB_W * THUMB_H);
        assert_eq!((t[0], t[THUMB_W - 1]), (255, 0));
        assert_eq!(thumb(&rgba, 0, 5), vec![0; THUMB_W * THUMB_H]);
        assert_eq!(thumb(&rgba[..10], w, h), vec![0; THUMB_W * THUMB_H]);
        // A frame smaller than the grid still works.
        assert_eq!(thumb(&[9, 9, 9, 255], 1, 1)[5], 9);
        assert_eq!(diff(&t, &t), 0.0);
        assert_eq!(diff(&t, &[]), 1.0);
    }

    #[test]
    fn slides_are_kept_once_they_stand_still_and_only_once() {
        let mut w = SlideWatch::new();
        let (a, b) = (slide(240, 3), slide(240, 10));
        let mut kept = Vec::new();
        // Slide A from 0 s (with noise), a fade to black at 10 s, slide B at 11.5 s, A again at
        // 20 s, B with a pointer moving at 30 s.
        for i in 0..400 {
            let t = i as f64 * 0.1;
            let frame = if t < 10.0 {
                noisy(a.clone(), (i % 3) as u8)
            } else if t < 11.5 {
                vec![0; THUMB_W * THUMB_H]
            } else if t < 20.0 {
                b.clone()
            } else if t < 30.0 {
                a.clone()
            } else {
                let mut p = b.clone();
                p[(i % 20) + 2 * THUMB_W] = 0;
                p
            };
            if let Some(at) = w.feed(t, frame) {
                kept.push(at);
            }
        }
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert!(kept[0] < 0.01 && (kept[1] - 11.5).abs() < 0.11, "{kept:?}");
        assert_eq!(w.count(), 2);
    }

    #[test]
    fn a_seek_back_starts_over_and_junk_is_ignored() {
        let mut w = SlideWatch::new();
        let a = slide(20, 5);
        assert_eq!(w.feed(100.0, a.clone()), None);
        assert_eq!(w.feed(103.0, a.clone()), Some(100.0));
        // Back to 50 s with another slide: it counts from there.
        let b = slide(20, 12);
        assert_eq!(w.feed(50.0, b.clone()), None);
        assert_eq!(w.feed(51.0, b.clone()), None);
        assert_eq!(w.feed(52.5, b.clone()), Some(50.0));
        assert_eq!(w.feed(f64::NAN, b.clone()), None);
        assert_eq!(w.feed(60.0, vec![1, 2, 3]), None);
        assert!(is_flat(&[7; 10]) && !is_flat(&slide(0, 2)));
    }
}
