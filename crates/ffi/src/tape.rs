//! Masking tape for the tablet app (see `n0te_core::tape`): laid by dragging, opened and
//! covered by tapping (that is the app's own state, not stored), taken away by the eraser.

use crate::{N0teError, SheetHandle, lock};
use n0te_core::tape::{self, Tape};

type R<T> = Result<T, N0teError>;

/// A tape as drawn: the band's ends and width (page points), its colour, and ready geometry:
/// `corners` (4 x, y pairs) and, for covering tape, `stripes` (x0, y0, x1, y1 per stripe) in
/// `stripe_color`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiTape {
    pub id: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub w: f32,
    pub color: u32,
    pub stripe_color: u32,
    pub corners: Vec<f32>,
    pub stripes: Vec<f32>,
}

/// The gap between stripes on covering tape (page points).
const STRIPE_GAP: f32 = 7.0;

fn ffi(id: String, t: &Tape) -> FfiTape {
    FfiTape {
        id,
        x0: t.x0,
        y0: t.y0,
        x1: t.x1,
        y1: t.y1,
        w: t.w,
        color: t.color,
        stripe_color: tape::stripe_color(t.color),
        corners: t.corners().to_vec(),
        stripes: t.stripes(STRIPE_GAP).into_iter().flatten().collect(),
    }
}

/// The band a drag from (x0, y0) to (x1, y1) lays (level when nearly level), for the preview
/// while dragging; None while it is still a tap.
#[uniffi::export]
pub fn tape_preview(x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: u32) -> Option<FfiTape> {
    Tape::drawn(x0, y0, x1, y1, w, color).map(|t| ffi(String::new(), &t))
}

/// The band width for the pen width the tool's width dots give.
#[uniffi::export]
pub fn tape_width(pen_width: f32) -> f32 {
    tape::width_for(pen_width)
}

/// The tape colour for the chosen ink colour (ARGB, opaque).
#[uniffi::export]
pub fn tape_color(ink: u32) -> u32 {
    tape::color_for(ink)
}

/// Alpha (0..255) of an open tape's fill (it is outlined too).
#[uniffi::export]
pub fn tape_open_alpha() -> u32 {
    tape::OPEN_ALPHA
}

#[uniffi::export]
impl SheetHandle {
    /// Lays the band a drag from (x0, y0) to (x1, y1) makes; its id, or None for a tap. One
    /// undo step.
    pub fn add_tape(&self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: u32) -> R<Option<String>> {
        match Tape::drawn(x0, y0, x1, y1, w, color) {
            Some(t) => Ok(Some(lock(&self.sheet).add_tape(&t)?)),
            None => Ok(None),
        }
    }
    /// The page's tapes, bottom to top.
    pub fn tapes(&self) -> Vec<FfiTape> {
        lock(&self.sheet).tapes().into_iter().map(|t| ffi(t.id, &t.tape)).collect()
    }
    /// The topmost tape at (x, y), `tol` page points around counted in.
    pub fn tape_at(&self, x: f32, y: f32, tol: f32) -> Option<String> {
        lock(&self.sheet).tape_at(x, y, tol)
    }
    /// The tapes an eraser path touches (packed LE f32 x, y, radius triples); remove them with
    /// `remove`.
    pub fn tapes_on(&self, path: Vec<u8>) -> Vec<String> {
        let f: Vec<f32> = path.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().expect("4 bytes"))).collect();
        let t: Vec<(f32, f32, f32)> = f.chunks_exact(3).map(|c| (c[0], c[1], c[2])).collect();
        lock(&self.sheet).tapes_on(&t)
    }
}
