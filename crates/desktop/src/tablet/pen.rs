//! Pen input for n0te Tablet.
//!
//! winit (under iced) turns a pen into plain touches: no pressure, tilt, eraser end, barrel
//! button or hover. On Windows we read the pen ourselves: the window is subclassed and the
//! `WM_POINTER*` messages of pen pointers that go down on the canvas (see [`set_ink_areas`]) are
//! taken before winit sees them; everything else (pen taps on buttons, fingers, the mouse) goes
//! on to winit as before. Positions come from the digitizer's HIMETRIC coordinates mapped onto
//! the screen, so they are finer than a pixel, and every coalesced sample of a frame is kept
//! (`GetPointerPenInfoHistory`). Windows' own pen gestures on the window (press-and-hold right
//! click, flicks, tap feedback) are switched off.
//!
//! On the iPad the Apple Pencil is read the same way (`pen_ios.rs`): winit's view hands
//! pencil touches that go down on the canvas to us, with force, tilt, every 240 Hz sample and
//! hover; fingers and pencil taps on buttons go on to winit.
//!
//! Elsewhere (Linux; tests) there is no pen backend: the page view turns a mouse drag into the
//! same [`PenEvent`]s, so drawing works and can be tested there too.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use iced::futures::channel::mpsc;
use iced::{Rectangle, Subscription};

/// What a pen event is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The pen touched the canvas.
    Down,
    /// It moved while touching.
    Move,
    /// It lifted.
    Up,
    /// It hovers over the canvas (not touching).
    Hover,
    /// It left the canvas or went out of range.
    Leave,
    /// The system took the pen away (e.g. a system gesture): drop what it drew.
    Cancel,
}

/// One pen sample, in window coordinates (logical pixels, like iced's layout).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    /// 0..1 (a mouse: 0.5).
    pub pressure: f32,
    /// Tilt towards x and y, degrees (-90..90).
    pub tilt: (f32, f32),
    /// Milliseconds on some clock (only differences matter).
    pub t_ms: u32,
}

/// A pen event with the samples it brings (oldest first; Down/Up/Hover: one).
#[derive(Debug, Clone, PartialEq)]
pub struct PenEvent {
    pub phase: Phase,
    pub samples: Vec<Sample>,
    /// The eraser end is in use (the pen turned over).
    pub eraser: bool,
    /// Button 1, the barrel (side) button, is held.
    pub barrel: bool,
    /// Button 2 is held: a second side button (Windows reports it as the eraser button while
    /// the pen isn't turned over, as the Lenovo and Surface pens' upper button).
    pub button2: bool,
    /// From a real pen (false: a mouse standing in for one).
    pub real: bool,
}

impl PenEvent {
    /// The newest sample.
    pub fn last(&self) -> Option<Sample> {
        self.samples.last().copied()
    }
}

struct Shared {
    /// Where the pen draws (window logical px): pens going down elsewhere act like fingers.
    areas: Vec<Rectangle>,
    tx: Option<mpsc::UnboundedSender<PenEvent>>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { areas: Vec::new(), tx: None });
/// A pen is near the screen (hovering or touching): touches on the canvas are a resting palm.
static IN_RANGE: AtomicBool = AtomicBool::new(false);
static ATTACHED: AtomicBool = AtomicBool::new(false);

/// Sets the canvas areas (window logical px). An empty list sends every pen to winit (menus,
/// dialogs over the canvas).
pub fn set_ink_areas(areas: Vec<Rectangle>) {
    if let Ok(mut s) = SHARED.lock()
        && s.areas != areas
    {
        s.areas = areas;
    }
}

/// Whether a pen is near the screen right now (palm rejection: ignore touches meanwhile).
pub fn in_range() -> bool {
    IN_RANGE.load(Ordering::Relaxed)
}

/// Whether the pen backend is running (Windows and the iPad, after [`attach`]).
pub fn attached() -> bool {
    ATTACHED.load(Ordering::Relaxed)
}

#[cfg_attr(not(any(windows, target_os = "ios")), allow(dead_code))]
fn send(e: PenEvent) {
    if let Ok(mut s) = SHARED.lock()
        && let Some(tx) = &s.tx
        && tx.unbounded_send(e).is_err()
    {
        s.tx = None;
    }
}

#[cfg_attr(not(any(windows, target_os = "ios")), allow(dead_code))]
fn in_areas(x: f32, y: f32) -> bool {
    SHARED.lock().map(|s| s.areas.iter().any(|r| r.contains(iced::Point::new(x, y)))).unwrap_or(false)
}

/// The pen events of the window [`attach`] was called for.
pub fn subscription() -> Subscription<PenEvent> {
    Subscription::run(|| {
        let (tx, rx) = mpsc::unbounded();
        if let Ok(mut s) = SHARED.lock() {
            s.tx = Some(tx);
        }
        rx
    })
}

/// Starts reading the pen of window `w` (Windows, the iPad; elsewhere false and nothing
/// happens). Runs on the window's thread (`iced::window::run`). On the iPad this also sets up
/// the rest of the app's UIKit side (`crate::ios::attach`).
pub fn attach(w: &dyn iced::window::Window) -> bool {
    #[cfg(target_os = "ios")]
    {
        use raw_window_handle::RawWindowHandle;
        let Ok(handle) = w.window_handle() else { return false };
        let RawWindowHandle::UiKit(h) = handle.as_raw() else { return false };
        if ATTACHED.swap(true, Ordering::SeqCst) {
            return true;
        }
        let view = h.ui_view.as_ptr();
        // SAFETY: winit's live view of this window, on the main thread.
        unsafe { crate::ios::attach(view) };
        let ok = unsafe { ios::install(view) };
        if !ok {
            ATTACHED.store(false, Ordering::SeqCst);
        }
        return ok;
    }
    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        let Ok(handle) = w.window_handle() else { return false };
        let RawWindowHandle::Win32(h) = handle.as_raw() else { return false };
        if ATTACHED.swap(true, Ordering::SeqCst) {
            return true;
        }
        // SAFETY: the handle is the live top-level window of this thread.
        let ok = unsafe { win::install(h.hwnd.get() as *mut core::ffi::c_void) };
        if !ok {
            ATTACHED.store(false, Ordering::SeqCst);
        }
        ok
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        let _ = w;
        false
    }
}

/// The Apple Pencil's force as the 0..1 pressure the ink takes: Apple's scale goes up to
/// `max` (about 4.2), and ordinary writing presses ~0.5–1.5, a quarter of it; the square root
/// spreads that over the range as the S Pen's and Windows pens' readings are (light 0.2,
/// writing ~0.5, hard 0.8).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn pencil_pressure(force: f32, max: f32) -> f32 {
    if !(max > 0.0) || !force.is_finite() {
        return 0.5;
    }
    (force / max).clamp(0.0, 1.0).sqrt().clamp(0.02, 1.0)
}

/// The pencil's tilt towards x and y (degrees, -90..90, 0 = upright) from UIKit's altitude
/// (radians: π/2 upright, 0 lying flat) and azimuth (radians in the view: the direction the
/// pencil's cap points along the screen).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn pencil_tilt(altitude: f32, azimuth: f32) -> (f32, f32) {
    if !altitude.is_finite() || !azimuth.is_finite() {
        return (0.0, 0.0);
    }
    let a = altitude.clamp(0.0, std::f32::consts::FRAC_PI_2);
    let lean = a.cos();
    let up = a.sin();
    let tx = (azimuth.cos() * lean).atan2(up).to_degrees();
    let ty = (azimuth.sin() * lean).atan2(up).to_degrees();
    (tx.clamp(-90.0, 90.0), ty.clamp(-90.0, 90.0))
}

/// Which touches are the stylus's stroke and whether it is near the screen: the decisions of
/// a touch-based pen backend (the iPad's Apple Pencil, `pen_ios.rs`), kept apart from UIKit so
/// they are tested everywhere. A stylus touch that goes down on the canvas is the stroke until it
/// lifts; every other touch (fingers, a second stylus touch, a stylus tap beside the canvas) goes
/// on to the UI. The stylus is "in range" while it draws or hovers (touches on the canvas are a
/// resting palm then).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PencilTracker {
    /// The stroke's touch, ours until it lifts.
    active: Option<usize>,
    hovering: bool,
    /// The last hover was over the canvas (leaving is told once).
    over: bool,
}

/// What a hover sample means for the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverIs {
    /// Over the canvas: a hover event.
    Over,
    /// It just left the canvas (or went away): a leave event.
    Left,
    /// Nothing to tell.
    Quiet,
}

#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
impl PencilTracker {
    /// A touch went down: true if it is the stroke (a stylus on the canvas while none draws).
    pub fn began(&mut self, id: usize, stylus: bool, on_canvas: bool) -> bool {
        if !stylus || self.active.is_some() || !on_canvas {
            return false;
        }
        self.active = Some(id);
        self.over = false;
        true
    }

    /// The touch moved: true if it is the stroke.
    pub fn moved(&self, id: usize) -> bool {
        self.active == Some(id)
    }

    /// The touch lifted (or the system took it): true if it was the stroke, which ends.
    pub fn ended(&mut self, id: usize) -> bool {
        if self.active != Some(id) {
            return false;
        }
        self.active = None;
        true
    }

    /// A hover sample (`hovering`: the stylus is above the screen; `on_canvas`: over the canvas).
    pub fn hover(&mut self, hovering: bool, on_canvas: bool) -> HoverIs {
        if !hovering {
            self.hovering = false;
            return if std::mem::take(&mut self.over) { HoverIs::Left } else { HoverIs::Quiet };
        }
        self.hovering = true;
        let was = std::mem::replace(&mut self.over, on_canvas);
        if on_canvas {
            HoverIs::Over
        } else if was {
            HoverIs::Left
        } else {
            HoverIs::Quiet
        }
    }

    /// Drawing or hovering: touches on the canvas are a resting palm.
    pub fn in_range(&self) -> bool {
        self.active.is_some() || self.hovering
    }
}

#[cfg(test)]
mod pencil_tests {
    use super::*;

    #[test]
    fn pencil_force_spreads_over_the_pressure_range() {
        let max = 4.17;
        assert!((pencil_pressure(1.0, max) - 0.49).abs() < 0.02, "writing ≈ half");
        assert!(pencil_pressure(0.2, max) < 0.25, "light");
        assert!(pencil_pressure(3.5, max) > 0.85, "hard");
        assert_eq!(pencil_pressure(9.0, max), 1.0, "capped");
        assert!(pencil_pressure(0.0, max) > 0.0, "a touch is never no ink");
        assert_eq!(pencil_pressure(1.0, 0.0), 0.5, "no scale: middle");
        assert_eq!(pencil_pressure(f32::NAN, max), 0.5);
    }

    #[test]
    fn the_stylus_on_the_canvas_draws_everything_else_goes_to_the_ui() {
        let mut p = PencilTracker::default();
        assert!(!p.began(1, false, true), "a finger goes to the UI");
        assert!(!p.began(2, true, false), "the stylus tapping a button goes to the UI");
        assert!(!p.in_range());
        assert!(p.began(3, true, true), "the stylus on the canvas draws");
        assert!(p.in_range(), "a palm landing now is ignored");
        assert!(!p.began(4, true, true), "a second stylus touch doesn't steal the stroke");
        assert!(!p.began(5, false, true), "nor does a finger");
        assert!(p.moved(3) && !p.moved(5));
        assert!(!p.ended(5), "a finger lifting isn't the stroke's end");
        assert!(p.ended(3) && !p.in_range(), "lifted: the stroke is over");
        assert!(!p.moved(3) && !p.ended(3), "and nothing of it is ours any more");
        assert!(p.began(6, true, true) && p.ended(6), "the next stroke");
    }

    #[test]
    fn hovering_tells_over_and_leave_once_and_counts_as_in_range() {
        let mut p = PencilTracker::default();
        assert_eq!(p.hover(true, false), HoverIs::Quiet, "above the bars: nothing for the canvas");
        assert!(p.in_range(), "but a palm on the canvas is resting");
        assert_eq!(p.hover(true, true), HoverIs::Over);
        assert_eq!(p.hover(true, true), HoverIs::Over);
        assert_eq!(p.hover(true, false), HoverIs::Left, "left the canvas: told once");
        assert_eq!(p.hover(true, false), HoverIs::Quiet);
        assert_eq!(p.hover(true, true), HoverIs::Over);
        assert_eq!(p.hover(false, false), HoverIs::Left, "went away over the canvas");
        assert!(!p.in_range());
        assert_eq!(p.hover(false, false), HoverIs::Quiet);
        // Hover ends when the stylus touches: the stroke's Down takes over from the hover (no
        // leave after it); in range all the same.
        assert_eq!(p.hover(true, true), HoverIs::Over);
        assert!(p.began(1, true, true));
        assert_eq!(p.hover(false, false), HoverIs::Quiet);
        assert!(p.in_range(), "drawing");
        assert!(p.ended(1));
        assert!(!p.in_range());
    }

    #[test]
    fn pencil_tilt_follows_altitude_and_azimuth() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let (x, y) = pencil_tilt(FRAC_PI_2, 1.0);
        assert!(x.abs() < 0.01 && y.abs() < 0.01, "upright: no tilt ({x}, {y})");
        let (x, y) = pencil_tilt(FRAC_PI_4, 0.0);
        assert!((x - 45.0).abs() < 0.5 && y.abs() < 0.01, "45° towards +x: ({x}, {y})");
        let (x, y) = pencil_tilt(FRAC_PI_4, FRAC_PI_2);
        assert!(x.abs() < 0.01 && (y - 45.0).abs() < 0.5, "45° towards +y: ({x}, {y})");
        let (x, _) = pencil_tilt(0.0, PI);
        assert!((x + 90.0).abs() < 0.5, "flat towards -x: {x}");
        assert_eq!(pencil_tilt(f32::NAN, 0.0), (0.0, 0.0));
    }
}

/// A pen sample's screen position (physical px) from its digitizer position: `h` (HIMETRIC)
/// mapped from the device's rectangle `d` onto the display's `s` (left, top, right, bottom) —
/// finer than a pixel. None when that lands more than a couple of pixels away from the whole
/// pixel the system reports for it (`px`): the mapping is stale (the screen was turned, a
/// monitor added, the resolution changed) or doesn't fit this pen.
#[cfg_attr(not(windows), allow(dead_code))]
fn map_pen(h: (i32, i32), d: [i32; 4], s: [i32; 4], px: (i32, i32)) -> Option<(f32, f32)> {
    let (dw, dh) = ((d[2] - d[0]) as f32, (d[3] - d[1]) as f32);
    if dw <= 0.0 || dh <= 0.0 || s[2] <= s[0] || s[3] <= s[1] {
        return None;
    }
    let x = s[0] as f32 + (h.0 - d[0]) as f32 * (s[2] - s[0]) as f32 / dw;
    let y = s[1] as f32 + (h.1 - d[1]) as f32 * (s[3] - s[1]) as f32 / dh;
    ((x - px.0 as f32).abs() <= 2.5 && (y - px.1 as f32).abs() <= 2.5).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use super::map_pen;

    #[test]
    fn the_digitizer_maps_finer_than_a_pixel_unless_the_mapping_is_stale() {
        // A 1920 × 1080 screen whose digitizer reports 0..29_000 × 0..16_310 HIMETRIC.
        let (d, s) = ([0, 0, 29_000, 16_310], [0, 0, 1920, 1080]);
        let (x, y) = map_pen((14_500, 8_155), d, s, (960, 540)).expect("fits");
        assert!((x - 960.0).abs() < 0.01 && (y - 540.0).abs() < 0.01);
        let (x, _) = map_pen((14_510, 8_155), d, s, (960, 540)).expect("fits");
        assert!(x > 960.0 && x < 961.0, "between pixels: {x}");
        // The screen turned to portrait: the old mapping puts the pen elsewhere.
        assert_eq!(map_pen((14_500, 8_155), d, s, (540, 960)), None);
        assert_eq!(map_pen((1, 1), [0, 0, 0, 10], s, (0, 0)), None, "empty device rect");
    }
}

#[cfg(target_os = "ios")]
#[path = "pen_ios.rs"]
mod ios;

#[cfg(windows)]
mod win {
    //! The Win32 side: a window subclass that reads pen pointers.
    use super::{IN_RANGE, Ordering, PenEvent, Phase, Sample, in_areas, map_pen, send};
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::Controls::{
        FEEDBACK_PEN_BARRELVISUALIZATION, FEEDBACK_PEN_DOUBLETAP, FEEDBACK_PEN_PRESSANDHOLD, FEEDBACK_PEN_RIGHTTAP, FEEDBACK_PEN_TAP, FEEDBACK_TYPE, SetWindowFeedbackSetting,
    };
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::Input::Pointer::{
        GetPointerDeviceRects, GetPointerPenInfo, GetPointerPenInfoHistory, GetPointerType, POINTER_FLAG_CANCELED, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE, POINTER_PEN_INFO,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::TabletPC::{
        TABLET_DISABLE_FLICKFALLBACKKEYS, TABLET_DISABLE_FLICKS, TABLET_DISABLE_PENBARRELFEEDBACK, TABLET_DISABLE_PENTAPFEEDBACK, TABLET_DISABLE_PRESSANDHOLD,
        WM_TABLET_QUERYSYSTEMGESTURESTATUS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PEN_FLAG_BARREL, PEN_FLAG_ERASER, PEN_FLAG_INVERTED, POINTER_INPUT_TYPE, PT_PEN, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_POINTERCAPTURECHANGED, WM_POINTERDOWN, WM_POINTERLEAVE, WM_POINTERUP,
    };

    /// WM_POINTERUPDATE (not exported under this name by every windows-sys version).
    const WM_POINTERUPDATE: u32 = 0x0245;
    const SUBCLASS_ID: usize = 0x6e30_7465; // "n0te"

    struct Pen {
        /// The pointer drawing on the canvas right now (its messages are ours until it lifts).
        active: Option<u32>,
        /// Digitizer → screen mapping per device: (device rect HIMETRIC, display rect px).
        rects: HashMap<usize, Option<(RECT, RECT)>>,
        /// A hovering pen was over the canvas at its last sample (so leaving is told once).
        over: bool,
    }

    static PEN: LazyLock<Mutex<Pen>> = LazyLock::new(|| Mutex::new(Pen { active: None, rects: HashMap::new(), over: false }));

    pub unsafe fn install(hwnd: HWND) -> bool {
        // SAFETY: plain Win32 calls on our own window.
        unsafe {
            let off: i32 = 0;
            for f in [FEEDBACK_PEN_BARRELVISUALIZATION, FEEDBACK_PEN_TAP, FEEDBACK_PEN_DOUBLETAP, FEEDBACK_PEN_PRESSANDHOLD, FEEDBACK_PEN_RIGHTTAP] {
                SetWindowFeedbackSetting(hwnd, f as FEEDBACK_TYPE, 0, std::mem::size_of::<i32>() as u32, &off as *const i32 as *const _);
            }
            SetWindowSubclass(hwnd, Some(proc_), SUBCLASS_ID, 0) != 0
        }
    }

    fn pointer_id(w: WPARAM) -> u32 {
        (w & 0xFFFF) as u32
    }

    /// Screen pixels (fractional) of a pen sample: HIMETRIC through the device's mapping when
    /// it fits the pixel location the system reports, else that integer pixel location. A
    /// mapping that stopped fitting (the screen turned, monitors changed) is asked for again
    /// once; one that still doesn't fit isn't used for that pen any more (until the displays
    /// change: [`proc_`] forgets the mappings then).
    fn screen_xy(info: &POINTER_PEN_INFO, rects: &mut HashMap<usize, Option<(RECT, RECT)>>) -> (f32, f32) {
        let p = &info.pointerInfo;
        let dev = p.sourceDevice as usize;
        let px = (p.ptPixelLocationRaw.x, p.ptPixelLocationRaw.y);
        let h = (p.ptHimetricLocationRaw.x, p.ptHimetricLocationRaw.y);
        let query = || {
            let mut d: RECT = unsafe { std::mem::zeroed() };
            let mut s: RECT = unsafe { std::mem::zeroed() };
            // SAFETY: out-pointers to locals.
            let ok = unsafe { GetPointerDeviceRects(p.sourceDevice as HANDLE, &mut d, &mut s) } != 0;
            (ok && d.right > d.left && d.bottom > d.top && s.right > s.left && s.bottom > s.top).then_some((d, s))
        };
        let r = |r: RECT| [r.left, r.top, r.right, r.bottom];
        let fits = |m: Option<(RECT, RECT)>| m.and_then(|(d, s)| map_pen(h, r(d), r(s), px));
        let cached = *rects.entry(dev).or_insert_with(query);
        if cached.is_some() {
            if let Some(xy) = fits(cached) {
                return xy;
            }
            let fresh = query();
            let xy = fits(fresh);
            rects.insert(dev, if xy.is_some() { fresh } else { None });
            if let Some(xy) = xy {
                return xy;
            }
        }
        (px.0 as f32, px.1 as f32)
    }

    /// A pen sample in window logical px.
    fn sample(hwnd: HWND, info: &POINTER_PEN_INFO, rects: &mut HashMap<usize, Option<(RECT, RECT)>>) -> Sample {
        let (sx, sy) = screen_xy(info, rects);
        let mut origin = POINT { x: 0, y: 0 };
        // SAFETY: our window, out-pointer to a local.
        let dpi = unsafe {
            ClientToScreen(hwnd, &mut origin);
            GetDpiForWindow(hwnd)
        };
        let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
        Sample {
            x: (sx - origin.x as f32) / scale,
            y: (sy - origin.y as f32) / scale,
            pressure: if info.pressure == 0 && info.pointerInfo.pointerFlags & POINTER_FLAG_INCONTACT != 0 { 0.5 } else { (info.pressure as f32 / 1024.0).clamp(0.0, 1.0) },
            tilt: (info.tiltX as f32, info.tiltY as f32),
            t_ms: info.pointerInfo.dwTime,
        }
    }

    /// (eraser end, button 1, button 2): the pen turned over; the barrel button; the side
    /// button Windows calls the eraser button while the pen isn't turned over.
    fn flags(info: &POINTER_PEN_INFO) -> (bool, bool, bool) {
        let f = info.penFlags;
        (f & PEN_FLAG_INVERTED != 0, f & PEN_FLAG_BARREL != 0, f & PEN_FLAG_ERASER != 0 && f & PEN_FLAG_INVERTED == 0)
    }

    unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
        // SAFETY: forwarding to the next window procedure with the same arguments.
        let pass = || unsafe { DefSubclassProc(hwnd, msg, w, l) };
        match msg {
            // Displays changed (turned, resolution, monitors, scaling): the pens' mappings onto
            // the screen are asked for again.
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                if let Ok(mut pen) = PEN.try_lock() {
                    pen.rects.clear();
                }
                pass()
            }
            WM_TABLET_QUERYSYSTEMGESTURESTATUS => {
                (TABLET_DISABLE_PRESSANDHOLD | TABLET_DISABLE_PENTAPFEEDBACK | TABLET_DISABLE_PENBARRELFEEDBACK | TABLET_DISABLE_FLICKS | TABLET_DISABLE_FLICKFALLBACKKEYS) as LRESULT
            }
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERLEAVE | WM_POINTERCAPTURECHANGED => {
                let id = pointer_id(w);
                let mut kind: POINTER_INPUT_TYPE = 0;
                // SAFETY: out-pointer to a local.
                if unsafe { GetPointerType(id, &mut kind) } == 0 || kind != PT_PEN {
                    return pass();
                }
                let Ok(mut pen) = PEN.try_lock() else { return pass() };
                let mut info: POINTER_PEN_INFO = unsafe { std::mem::zeroed() };
                // SAFETY: out-pointer to a local.
                if unsafe { GetPointerPenInfo(id, &mut info) } == 0 {
                    drop(pen);
                    return pass();
                }
                let pflags = info.pointerInfo.pointerFlags;
                IN_RANGE.store(pflags & POINTER_FLAG_INRANGE != 0 && msg != WM_POINTERLEAVE, Ordering::Relaxed);
                let (eraser, barrel, button2) = flags(&info);
                let ours = pen.active == Some(id);
                match msg {
                    WM_POINTERDOWN => {
                        let s = sample(hwnd, &info, &mut pen.rects);
                        if !in_areas(s.x, s.y) {
                            drop(pen);
                            return pass();
                        }
                        pen.active = Some(id);
                        drop(pen);
                        send(PenEvent { phase: Phase::Down, samples: vec![s], eraser, barrel, button2, real: true });
                        0
                    }
                    WM_POINTERUPDATE if ours => {
                        if pflags & POINTER_FLAG_CANCELED != 0 {
                            pen.active = None;
                            drop(pen);
                            send(PenEvent { phase: Phase::Cancel, samples: Vec::new(), eraser, barrel, button2, real: true });
                            return 0;
                        }
                        // Every sample since the last message (the history is newest first).
                        let mut n = info.pointerInfo.historyCount.max(1);
                        let mut hist = vec![unsafe { std::mem::zeroed::<POINTER_PEN_INFO>() }; n as usize];
                        // SAFETY: the buffer holds n entries; n is updated to what was written.
                        let got = unsafe { GetPointerPenInfoHistory(id, &mut n, hist.as_mut_ptr()) } != 0;
                        let rects = &mut pen.rects;
                        let samples: Vec<Sample> = if got { hist[..n as usize].iter().rev().map(|i| sample(hwnd, i, rects)).collect() } else { vec![sample(hwnd, &info, rects)] };
                        drop(pen);
                        send(PenEvent { phase: Phase::Move, samples, eraser, barrel, button2, real: true });
                        0
                    }
                    WM_POINTERUPDATE => {
                        // Hovering (or touching outside the canvas: winit's).
                        if pflags & POINTER_FLAG_INCONTACT == 0 {
                            let s = sample(hwnd, &info, &mut pen.rects);
                            let over = in_areas(s.x, s.y);
                            let was = std::mem::replace(&mut pen.over, over);
                            drop(pen);
                            // Over the canvas every move (its cursor follows); elsewhere (the bars)
                            // only the moment it leaves: each event redraws the whole window.
                            if over {
                                send(PenEvent { phase: Phase::Hover, samples: vec![s], eraser, barrel, button2, real: true });
                            } else if was {
                                send(PenEvent { phase: Phase::Leave, samples: vec![s], eraser, barrel, button2, real: true });
                            }
                        } else {
                            drop(pen);
                        }
                        pass()
                    }
                    WM_POINTERUP if ours => {
                        let s = sample(hwnd, &info, &mut pen.rects);
                        pen.active = None;
                        drop(pen);
                        send(PenEvent { phase: Phase::Up, samples: vec![s], eraser, barrel, button2, real: true });
                        0
                    }
                    WM_POINTERCAPTURECHANGED if ours => {
                        pen.active = None;
                        drop(pen);
                        send(PenEvent { phase: Phase::Cancel, samples: Vec::new(), eraser, barrel, button2, real: true });
                        0
                    }
                    WM_POINTERLEAVE => {
                        pen.over = false;
                        drop(pen);
                        send(PenEvent { phase: Phase::Leave, samples: Vec::new(), eraser, barrel, button2, real: true });
                        pass()
                    }
                    _ => {
                        drop(pen);
                        pass()
                    }
                }
            }
            _ => pass(),
        }
    }
}

/// When the app's hold timers are next due (ms since [`CLOCK`]; 0: none), see [`due_ticks`].
static DUE_MS: AtomicU64 = AtomicU64::new(0);
static CLOCK: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);

fn clock_ms() -> u64 {
    CLOCK.elapsed().as_millis() as u64
}

/// The hold timers are next due at `due` (None: none waits). One already past is looked at
/// again a little later (it may wait for the pen to lift).
pub fn set_due(due: Option<std::time::Instant>) {
    let ms = match due {
        None => 0,
        Some(t) => (t.saturating_duration_since(*CLOCK).as_millis() as u64).max(clock_ms() + 30).max(1),
    };
    DUE_MS.store(ms, Ordering::Relaxed);
}

/// A tick each time the hold timers are due (see [`set_due`]): while a stroke is drawn the app
/// needs to know when the pen has rested long enough, and frames every vsync for that redrew
/// the whole window all the while the pen rested.
pub fn due_ticks() -> iced::futures::stream::BoxStream<'static, ()> {
    use iced::futures::StreamExt;
    let (tx, rx) = mpsc::unbounded();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(8));
            let due = DUE_MS.load(Ordering::Relaxed);
            if due != 0 && clock_ms() >= due {
                // Not again before the app has said when next (or a while later).
                let _ = DUE_MS.compare_exchange(due, clock_ms() + 40, Ordering::Relaxed, Ordering::Relaxed);
                if tx.unbounded_send(()).is_err() {
                    return;
                }
            } else if tx.is_closed() {
                return;
            }
        }
    });
    rx.boxed()
}

#[cfg(test)]
mod due_tests {
    use super::*;

    #[test]
    fn a_due_time_already_past_is_looked_at_a_little_later() {
        let now = std::time::Instant::now();
        set_due(Some(now + std::time::Duration::from_millis(500)));
        let soon = DUE_MS.load(Ordering::Relaxed);
        assert!(soon >= clock_ms() + 400, "in about half a second");
        set_due(Some(now - std::time::Duration::from_secs(1)));
        assert!(DUE_MS.load(Ordering::Relaxed) >= clock_ms() + 20, "past: a little later, not at once again");
        set_due(None);
        assert_eq!(DUE_MS.load(Ordering::Relaxed), 0);
    }
}
