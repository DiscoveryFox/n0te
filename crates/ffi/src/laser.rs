//! The laser pointer's look for the tablet (core `laser`): what to draw each frame, the smooth
//! playback of other devices' pointers, and the look's choices (colour, size, trail).

use std::sync::Mutex;

use n0te_core::laser::{self, Look, Pointer, Replay, Style, Trail};

/// What to draw for one pointer now: the trail's `core` and `glow` as four-cornered pieces
/// (x, y of four corners in page points, then alpha: 9 numbers each; fill each, they meet
/// without overlapping); the `dot` as x, y, alpha (empty when there is none); `gone`: forget it.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiLaserLook {
    pub core: Vec<f32>,
    pub glow: Vec<f32>,
    pub dot: Vec<f32>,
    pub gone: bool,
}

/// What the laser's look can be, the same on every device: `colours` (0xAARRGGBB, red first),
/// `sizes` (times the standard size: small, medium, large), `trails` by name ("dot", "short",
/// "long", "keep"); and the defaults.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiLaserChoices {
    pub colours: Vec<u32>,
    pub sizes: Vec<f32>,
    pub trails: Vec<String>,
    pub colour: u32,
    pub size: f32,
    pub trail: String,
}

/// At `px` screen pixels per page point.
fn ffi(l: Look, px: f32) -> FfiLaserLook {
    let core = l.quads(px, 1.0).into_iter().flatten().collect();
    let glow = l.quads(px, 3.0).into_iter().flatten().collect();
    let dot = l.dot.map(|d| vec![d.0, d.1, d.2]).unwrap_or_default();
    FfiLaserLook { core, glow, dot, gone: l.gone }
}

fn triples(v: &[f32]) -> Vec<(f32, f32, f32)> {
    v.chunks_exact(3).map(|c| (c[0], c[1], c[2])).collect()
}

/// A trail ("dot", "short", "long", "keep") at a size (times the standard).
fn style(trail: &str, size: f32) -> Style {
    Style::named(trail).sized(size)
}

/// This device's pointer: its samples (x, y, t triples), `lifted` the time the pen lifted
/// (negative while it is down), the trail ("dot", "short", "long", "keep") and size (times the
/// standard: its dot and width), `px` screen pixels per page point.
#[uniffi::export]
pub fn laser_look(samples: Vec<f32>, now: f32, lifted: f32, trail: String, size: f32, px: f32) -> FfiLaserLook {
    ffi(laser::ribbon(&triples(&samples), now, (lifted >= 0.0).then_some(lifted), style(&trail, size)), px)
}

/// A stroke of this device's pointer that stays ([`Trail::stays`]: "hover", "hold") after the
/// pen lifted: whole, without its dot; `released` when it was let go (negative: not yet), then
/// it fades. `gone`: forget it.
#[uniffi::export]
pub fn laser_kept_look(samples: Vec<f32>, now: f32, released: f32, trail: String, size: f32, px: f32) -> FfiLaserLook {
    let mut m = laser::Marks::default();
    m.keep(triples(&samples));
    if released >= 0.0 {
        m.release(released);
    }
    match m.looks(now, style(&trail, size)).pop() {
        Some(l) => ffi(l, px),
        None => FfiLaserLook { core: Vec::new(), glow: Vec::new(), dot: Vec::new(), gone: true },
    }
}

/// Whether a trail ("hover", "hold") keeps what was pointed after the pen lifts, until let go.
#[uniffi::export]
pub fn laser_trail_stays(trail: String) -> bool {
    Trail::named(&trail).stays()
}

/// The colour (0xAARRGGBB) of a pointer: red for the presenter, a steady colour per guest.
#[uniffi::export]
pub fn laser_colour(who: String, guest: bool) -> u32 {
    laser::colour(&who, guest)
}

/// The colour to draw another device's pointer in: the colour its look gave (0: automatic, red
/// or the guest's colour).
#[uniffi::export]
pub fn laser_shown_colour(colour: u32, who: String, guest: bool) -> u32 {
    Pointer::new(colour, 1.0, Trail::Short).shown_colour(&who, guest)
}

/// How a look (colour aside) shows in a `w` × `h` px preview: a wave with the pen down at its
/// end, in px.
#[uniffi::export]
pub fn laser_preview(size: f32, trail: String, w: f32, h: f32) -> FfiLaserLook {
    ffi(laser::preview(&Pointer::new(laser::OWN, size, Trail::named(&trail)), w, h), 1.0)
}

/// The look's choices and defaults.
#[uniffi::export]
pub fn laser_choices() -> FfiLaserChoices {
    let d = Pointer::default();
    FfiLaserChoices {
        colours: laser::COLOURS.to_vec(),
        sizes: laser::SIZES.to_vec(),
        trails: Trail::ALL.iter().map(|t| t.name().to_string()).collect(),
        colour: d.colour,
        size: d.size,
        trail: d.trail.name().to_string(),
    }
}

/// Another device's pointer, played back smoothly on this device's clock.
#[derive(uniffi::Object, Default)]
pub struct LaserReplay {
    inner: Mutex<Replay>,
}

#[uniffi::export]
impl LaserReplay {
    #[uniffi::constructor]
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self::default())
    }
    /// A burst of samples (x, y, t on the pointing device's clock) received at `now`.
    pub fn add(&self, samples: Vec<f32>, down: bool, now: f32) {
        crate::lock(&self.inner).add(&triples(&samples), down, now);
    }
    /// Its look at `now` with that trail and size (its own, or this device's when it sent none).
    pub fn look(&self, now: f32, trail: String, size: f32, px: f32) -> FfiLaserLook {
        ffi(crate::lock(&self.inner).look(now, style(&trail, size)), px)
    }
    /// Everything to draw at `now`: its strokes that stay (trails "hover", "hold") and the
    /// current one, each a look; the last look's `gone` says whether all of it is gone.
    pub fn looks(&self, now: f32, trail: String, size: f32, px: f32) -> Vec<FfiLaserLook> {
        let mut r = crate::lock(&self.inner);
        r.stays(Trail::named(&trail).stays());
        let (looks, gone) = r.looks(now, style(&trail, size));
        let mut out: Vec<FfiLaserLook> = looks.into_iter().map(|l| ffi(l, px)).collect();
        if gone {
            out.push(FfiLaserLook { core: Vec::new(), glow: Vec::new(), dot: Vec::new(), gone: true });
        }
        out
    }
    /// Whether its trail stays ("hover", "hold": its strokes are kept after each lift); set
    /// before each burst from its look (drawing sets it too).
    pub fn stays(&self, on: bool) {
        crate::lock(&self.inner).stays(on);
    }
    /// The pointing device let go of its strokes that stay (a laser message on no sheet).
    pub fn release(&self, now: f32) {
        crate::lock(&self.inner).release(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_laser_choices_and_a_sized_dot_only_look() {
        let c = laser_choices();
        assert_eq!((c.colours.len(), c.sizes.len(), c.trails.len()), (6, 3, 6));
        assert!(laser_trail_stays("hold".into()) && !laser_trail_stays("keep".into()));
        let kept = laser_kept_look((0..10).flat_map(|i| [i as f32 * 5.0, 0.0, i as f32 * 16.0]).collect(), 60_000.0, -1.0, "hold".into(), 1.0, 1.0);
        assert!(!kept.gone && kept.dot.is_empty() && !kept.core.is_empty());
        assert_eq!((c.colour, c.size, c.trail.as_str()), (laser::OWN, 1.0, "short"));
        assert_eq!(c.trails[0], "dot");
        let samples: Vec<f32> = (0..10).flat_map(|i| [i as f32 * 5.0, 0.0, i as f32 * 16.0]).collect();
        let l = laser_look(samples, 144.0, -1.0, "dot".into(), 1.6, 1.0);
        assert!(l.core.is_empty() && l.glow.is_empty() && l.dot.len() == 3);
        assert_eq!(laser_shown_colour(0, "x".into(), false), laser::OWN);
        assert_eq!(laser_shown_colour(0xFF30D158, "x".into(), true), 0xFF30D158);
    }
}
