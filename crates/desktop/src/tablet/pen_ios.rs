//! The UIKit side of [`super`] (the iPad): the Apple Pencil.
//!
//! winit turns the pencil into a plain touch (its force reaches iced nowhere). So, as the
//! Windows backend subclasses the window, this one replaces winit's view's `touches…`
//! methods: a pencil touch that goes down on the canvas (see [`super::set_ink_areas`]) is ours
//! until it lifts, with every coalesced sample of a frame (240 Hz), the precise position,
//! force and tilt; every other touch (fingers, pencil taps on buttons) goes on to winit as
//! before. Hovering (iPads with pencil hover) comes from a `UIHoverGestureRecognizer`: a
//! hover over the canvas is [`Phase::Hover`], and while the pencil is near the screen touches
//! on the canvas count as a resting palm ([`super::in_range`]).

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSSet};
use objc2_ui_kit::{UIEvent, UIGestureRecognizerState, UIHoverGestureRecognizer, UITouch, UITouchType, UIView};

use super::{IN_RANGE, PenEvent, Phase, Sample, in_areas, pencil_pressure, pencil_tilt, send};

const BEGAN: usize = 0;
const MOVED: usize = 1;
const ENDED: usize = 2;
const CANCELLED: usize = 3;

/// winit's implementations of `touchesBegan/Moved/Ended/Cancelled:withEvent:`.
static ORIG: [AtomicUsize; 4] = [AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)];

struct Pencil {
    /// The pencil touch drawing on the canvas right now (its address), ours until it lifts.
    active: Option<usize>,
    /// The pencil hovers near the screen.
    hovering: bool,
    /// Its last hover was over the canvas (so leaving is told once).
    over: bool,
}

static PENCIL: Mutex<Pencil> = Mutex::new(Pencil { active: None, hovering: false, over: false });

type TouchesFn = extern "C-unwind" fn(&UIView, Sel, &NSSet<UITouch>, Option<&UIEvent>);

extern "C-unwind" fn began(this: &UIView, cmd: Sel, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
    handle(BEGAN, this, cmd, touches, event)
}
extern "C-unwind" fn moved(this: &UIView, cmd: Sel, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
    handle(MOVED, this, cmd, touches, event)
}
extern "C-unwind" fn ended(this: &UIView, cmd: Sel, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
    handle(ENDED, this, cmd, touches, event)
}
extern "C-unwind" fn cancelled(this: &UIView, cmd: Sel, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
    handle(CANCELLED, this, cmd, touches, event)
}

fn pass(which: usize, this: &UIView, cmd: Sel, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
    let f = ORIG[which].load(Ordering::Acquire);
    if f != 0 {
        // SAFETY: winit's implementation of this very method.
        let f: TouchesFn = unsafe { std::mem::transmute(f) };
        f(this, cmd, touches, event);
    }
}

fn handle(which: usize, this: &UIView, cmd: Sel, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
    let mut rest: Vec<Retained<UITouch>> = Vec::new();
    let mut took = false;
    for t in touches.iter() {
        if take(which, this, &t, event) {
            took = true;
        } else {
            rest.push(t);
        }
    }
    if !took {
        pass(which, this, cmd, touches, event);
    } else if !rest.is_empty() {
        pass(which, this, cmd, &NSSet::from_retained_slice(&rest), event);
    }
}

/// One touch sample in the view's (= the window's logical) coordinates.
fn sample(t: &UITouch, view: &UIView) -> Sample {
    let p = t.preciseLocationInView(Some(view));
    let pencil = t.r#type() == UITouchType::Pencil;
    let pressure = if pencil { pencil_pressure(t.force() as f32, t.maximumPossibleForce() as f32) } else { 0.5 };
    let tilt = if pencil { pencil_tilt(t.altitudeAngle() as f32, t.azimuthAngleInView(Some(view)) as f32) } else { (0.0, 0.0) };
    Sample { x: p.x as f32, y: p.y as f32, pressure, tilt, t_ms: (t.timestamp() * 1000.0) as u64 as u32 }
}

/// Every sample of `t` since the last event (240 Hz from the pencil), oldest first.
fn samples(t: &UITouch, event: Option<&UIEvent>, view: &UIView) -> Vec<Sample> {
    let all = event.and_then(|e| e.coalescedTouchesForTouch(t)).map(|a| a.iter().map(|c| sample(&c, view)).collect::<Vec<_>>()).unwrap_or_default();
    if all.is_empty() { vec![sample(t, view)] } else { all }
}

fn event(phase: Phase, samples: Vec<Sample>) -> PenEvent {
    PenEvent { phase, samples, eraser: false, barrel: false, real: true }
}

/// Whether `t` is ours (the pencil drawing on the canvas); sends what it did.
fn take(which: usize, view: &UIView, t: &UITouch, ev: Option<&UIEvent>) -> bool {
    let id = t as *const UITouch as usize;
    let Ok(mut p) = PENCIL.lock() else { return false };
    match which {
        BEGAN => {
            if t.r#type() != UITouchType::Pencil || p.active.is_some() {
                return false;
            }
            let s = sample(t, view);
            if !in_areas(s.x, s.y) {
                return false;
            }
            p.active = Some(id);
            p.over = false;
            drop(p);
            IN_RANGE.store(true, Ordering::Relaxed);
            send(event(Phase::Down, vec![s]));
            true
        }
        MOVED if p.active == Some(id) => {
            drop(p);
            send(event(Phase::Move, samples(t, ev, view)));
            true
        }
        ENDED if p.active == Some(id) => {
            p.active = None;
            let hovering = p.hovering;
            drop(p);
            let mut all = samples(t, ev, view);
            let last = all.pop().unwrap_or_else(|| sample(t, view));
            if !all.is_empty() {
                send(event(Phase::Move, all));
            }
            send(event(Phase::Up, vec![last]));
            IN_RANGE.store(hovering, Ordering::Relaxed);
            true
        }
        CANCELLED if p.active == Some(id) => {
            p.active = None;
            let hovering = p.hovering;
            drop(p);
            send(event(Phase::Cancel, Vec::new()));
            IN_RANGE.store(hovering, Ordering::Relaxed);
            true
        }
        _ => false,
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "N0teHoverTarget"]
    struct HoverTarget;

    unsafe impl NSObjectProtocol for HoverTarget {}

    impl HoverTarget {
        #[unsafe(method(hover:))]
        fn hover(&self, r: &UIHoverGestureRecognizer) {
            hovered(r);
        }
    }
);

impl HoverTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

fn hovered(r: &UIHoverGestureRecognizer) {
    let state: UIGestureRecognizerState = unsafe { msg_send![r, state] };
    let Some(view) = r.view() else { return };
    let Ok(mut p) = PENCIL.lock() else { return };
    let hovering = matches!(state, UIGestureRecognizerState::Began | UIGestureRecognizerState::Changed)
        // A mouse or trackpad pointer hovers at height 0; the pencil above it.
        && r.zOffset() > 0.0;
    if !hovering {
        let leave = p.over;
        p.hovering = false;
        p.over = false;
        let drawing = p.active.is_some();
        drop(p);
        if leave {
            send(event(Phase::Leave, Vec::new()));
        }
        IN_RANGE.store(drawing, Ordering::Relaxed);
        return;
    }
    p.hovering = true;
    let at = r.locationInView(Some(&view));
    let (x, y) = (at.x as f32, at.y as f32);
    let over = in_areas(x, y);
    let was = std::mem::replace(&mut p.over, over);
    drop(p);
    IN_RANGE.store(true, Ordering::Relaxed);
    if over {
        let tilt = pencil_tilt(r.altitudeAngle() as f32, r.azimuthAngleInView(Some(&view)) as f32);
        let t_ms = (std::time::Instant::now().duration_since(*super::CLOCK).as_millis()) as u32;
        send(event(Phase::Hover, vec![Sample { x, y, pressure: 0.0, tilt, t_ms }]));
    } else if was {
        send(event(Phase::Leave, Vec::new()));
    }
}

/// Hooks winit's view class and adds the hover recognizer to `view`.
///
/// # Safety
/// `view` must be winit's live `UIView`; main thread.
pub unsafe fn install(view: *mut c_void) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let Some(cls) = AnyClass::get(c"WinitUIView") else { return false };
    let hooks: [(Sel, TouchesFn); 4] = [
        (sel!(touchesBegan:withEvent:), began),
        (sel!(touchesMoved:withEvent:), moved),
        (sel!(touchesEnded:withEvent:), ended),
        (sel!(touchesCancelled:withEvent:), cancelled),
    ];
    for (i, (sel, f)) in hooks.into_iter().enumerate() {
        // SAFETY: the same signature as UIResponder's touches methods.
        let imp: objc2::runtime::Imp = unsafe { std::mem::transmute::<TouchesFn, objc2::runtime::Imp>(f) };
        let Some(old) = (unsafe { crate::ios::swizzle(cls, sel, imp) }) else { return false };
        ORIG[i].store(old as usize, Ordering::Release);
    }
    // SAFETY: the caller hands winit's view.
    let view: &UIView = unsafe { &*(view as *const UIView) };
    let target = HoverTarget::new(mtm);
    let hover = unsafe { UIHoverGestureRecognizer::initWithTarget_action(UIHoverGestureRecognizer::alloc(mtm), Some(&target), Some(sel!(hover:))) };
    view.addGestureRecognizer(&hover);
    // Both stay as long as the window (the app).
    std::mem::forget(target);
    std::mem::forget(hover);
    true
}
