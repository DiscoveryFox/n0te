//! The Windows touch keyboard, for both programs. Windows shows it by itself only for text
//! fields it can see through UI Automation, which iced doesn't provide; so n0te asks for it
//! whenever a text field has the focus after a tap with a finger or the pen (or any click while
//! the 2-in-1 is folded into a tablet), and hides it once no field has the focus any more (see
//! [`Focus`] and `App::touch_keyboard`). Canvas text boxes in n0te Tablet ask for it too.
//!
//! The way in is the system's `InputPane` for our window (`IInputPaneInterop::GetForWindow`,
//! then `TryShow` / `TryHide`, on the window's thread: [`set_visible_on`]). Where that fails
//! (older Windows 10) the keyboard host's `ITipInvocation::Toggle` is the fallback, starting
//! TabTip.exe first if it isn't running: a call into another process (and a short wait for TabTip
//! to start), on a thread of its own, in the order asked, so the window never waits for it.
//! Elsewhere all of this does nothing.

use iced::advanced::widget::operation::{Focusable, Operation, Outcome};

/// An operation that tells whether any text field (text input, text editor) has the focus.
/// Fields without an id count too (iced's own `find_focused` skips those).
#[derive(Debug, Default)]
pub struct Focus {
    focused: bool,
}

impl Operation<bool> for Focus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<bool>)) {
        if !self.focused {
            operate(self);
        }
    }
    fn focusable(&mut self, _id: Option<&iced::widget::Id>, _bounds: iced::Rectangle, state: &mut dyn Focusable) {
        self.focused |= state.is_focused();
    }
    fn finish(&self) -> Outcome<bool> {
        Outcome::Some(self.focused)
    }
}

/// What the app knows about the touch keyboard.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// The last press on the window was a finger or the pen.
    pub touch: bool,
    /// It was the mouse (or a touchpad) on a 2-in-1 folded into a tablet: the keyboard comes
    /// through the input pane only, never by toggling the keyboard host.
    pub slate: bool,
    /// A text field had the focus when last looked.
    pub field: bool,
    /// The keyboard was asked to show (and not to hide since).
    pub shown: bool,
}

impl State {
    /// Whether the keyboard should show now: a field has the focus after a touch, or a canvas
    /// text box is being typed in (`editing`, n0te Tablet).
    pub fn wanted(&self, editing: bool) -> bool {
        (self.field && (self.touch || self.slate)) || editing
    }

    /// Whether the keyboard host may be toggled when the input pane doesn't answer: only for a
    /// finger, the pen or a canvas text box (a toggle forced the keyboard up for mouse clicks).
    pub fn may_toggle(&self, editing: bool) -> bool {
        self.touch || editing
    }
}

/// Whether the 2-in-1 is folded into a tablet (Windows' slate mode: no keyboard to type on).
/// Only a device with a built-in touch screen counts: desktop PCs report slate mode too.
pub fn slate_mode() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CONVERTIBLESLATEMODE, SM_DIGITIZER};
        // NID_INTEGRATED_TOUCH and NID_READY (winuser.h).
        const TOUCH_READY: i32 = 0x01 | 0x80;
        // SAFETY: plain system metrics (slate mode: 0).
        unsafe { GetSystemMetrics(SM_DIGITIZER) & TOUCH_READY == TOUCH_READY && GetSystemMetrics(SM_CONVERTIBLESLATEMODE) == 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Shows (`want`) or hides the touch keyboard for window `w`; runs on the window's thread
/// (`iced::window::run`). The system's input pane first; the keyboard host as a fallback if
/// `toggle` allows it (a finger or the pen).
pub fn set_visible_on(w: &dyn iced::window::Window, want: bool, toggle: bool) -> bool {
    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        if let Ok(handle) = w.window_handle()
            && let RawWindowHandle::Win32(h) = handle.as_raw()
            && pane::set(h.hwnd.get() as *mut core::ffi::c_void, want)
        {
            return true;
        }
        toggle && request(want)
    }
    #[cfg(not(windows))]
    {
        let _ = (w, want, toggle);
        false
    }
}

/// Keeps window `w` where it is while the touch keyboard is up (Windows; elsewhere false and
/// nothing happens): the keyboard floats over the bottom of n0te instead of pushing the whole
/// window up or squeezing it (then a moment later back). Runs on the window's thread
/// (`iced::window::run`), once.
///
/// Two ways the system moves a window for its keyboard, both refused: it pans the window (the
/// input pane's `Showing` is answered "the app keeps its field in view itself"), and a docked
/// keyboard shrinks the work area, which resizes a maximised window ([`pushed`] in its
/// `WM_WINDOWPOSCHANGING`, while the keyboard is up).
pub fn keep_put(w: &dyn iced::window::Window) -> bool {
    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        let Ok(handle) = w.window_handle() else { return false };
        let RawWindowHandle::Win32(h) = handle.as_raw() else { return false };
        // SAFETY: winit's live top-level window, on its own thread.
        unsafe { keep::install(h.hwnd.get() as *mut core::ffi::c_void) }
    }
    #[cfg(not(windows))]
    {
        let _ = w;
        false
    }
}

/// Whether a window at `now` (left, top, right, bottom; screen px) asked to go to `to` is being
/// pushed by the touch keyboard: the same left and right edges, but its top higher up or its
/// bottom higher up (shorter). A change of width (another monitor, the user) is never that.
pub fn pushed(now: [i32; 4], to: [i32; 4]) -> bool {
    let [l, t, r, b] = now;
    let [l2, t2, r2, b2] = to;
    l == l2 && r == r2 && (t2 < t || b2 < b) && (t2, b2) != (t, b)
}

/// Shows the touch keyboard through the keyboard host (Windows; true if it was asked to show).
pub fn show() -> bool {
    request(true)
}

/// Hides it again (when typing ends).
pub fn hide() -> bool {
    request(false)
}

#[cfg(windows)]
fn request(want: bool) -> bool {
    use std::sync::OnceLock;
    use std::sync::mpsc::{Sender, channel};
    static TX: OnceLock<Option<Sender<bool>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel::<bool>();
        std::thread::Builder::new()
            .name("n0te-touch-keyboard".into())
            .spawn(move || {
                while let Ok(mut want) = rx.recv() {
                    // Only the last of several quick requests counts.
                    while let Ok(w) = rx.try_recv() {
                        want = w;
                    }
                    win::toggle_visible(want);
                }
            })
            .ok()
            .map(|_| tx)
    });
    tx.as_ref().is_some_and(|tx| tx.send(want).is_ok())
}

#[cfg(not(windows))]
fn request(_want: bool) -> bool {
    false
}

#[cfg(windows)]
mod pane {
    //! `Windows.UI.ViewManagement.InputPane` for a Win32 window (Windows 10 1803 and later).
    use windows::UI::ViewManagement::InputPane;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::System::WinRT::IInputPaneInterop;

    pub fn set(hwnd: *mut core::ffi::c_void, want: bool) -> bool {
        // SAFETY: COM is (normally already) set up on the window's thread; then WinRT calls on
        // our own live window.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let Ok(interop) = windows::core::factory::<InputPane, IInputPaneInterop>() else { return false };
            let Ok(pane) = interop.GetForWindow::<InputPane>(HWND(hwnd)) else { return false };
            if want { pane.TryShow() } else { pane.TryHide() }.unwrap_or(false)
        }
    }
}

#[cfg(windows)]
mod keep {
    //! [`super::keep_put`]: the input pane's events and a window subclass.
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Foundation::TypedEventHandler;
    use windows::UI::ViewManagement::{InputPane, InputPaneVisibilityEventArgs};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::System::WinRT::IInputPaneInterop;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsZoomed, SWP_NOMOVE, SWP_NOSIZE, WINDOWPOS, WM_WINDOWPOSCHANGING};

    const SUBCLASS_ID: usize = 0x6b65_6570; // "keep"
    /// The input pane said it shows (and not yet that it hides).
    static UP: AtomicBool = AtomicBool::new(false);
    static INSTALLED: AtomicBool = AtomicBool::new(false);

    fn pane(hwnd: *mut core::ffi::c_void) -> Option<InputPane> {
        // SAFETY: COM on the window's thread (normally set up already), our own live window.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let interop = windows::core::factory::<InputPane, IInputPaneInterop>().ok()?;
            interop.GetForWindow::<InputPane>(windows::Win32::Foundation::HWND(hwnd)).ok()
        }
    }

    /// Whether the keyboard covers part of the screen now.
    fn keyboard_up(hwnd: *mut core::ffi::c_void) -> bool {
        UP.load(Ordering::Relaxed) || pane(hwnd).and_then(|p| p.OccludedRect().ok()).is_some_and(|r| r.Height > 0.0 && r.Width > 0.0)
    }

    pub unsafe fn install(hwnd: *mut core::ffi::c_void) -> bool {
        if INSTALLED.swap(true, Ordering::SeqCst) {
            return true;
        }
        if let Some(p) = pane(hwnd) {
            // "The app keeps its field in view itself": no panning of the window.
            let _ = p.Showing(&TypedEventHandler::<InputPane, InputPaneVisibilityEventArgs>::new(|_, args| {
                UP.store(true, Ordering::Relaxed);
                if let Some(a) = args.as_ref() {
                    let _ = a.SetEnsuredFocusedElementInView(true);
                }
                Ok(())
            }));
            let _ = p.Hiding(&TypedEventHandler::<InputPane, InputPaneVisibilityEventArgs>::new(|_, args| {
                UP.store(false, Ordering::Relaxed);
                if let Some(a) = args.as_ref() {
                    let _ = a.SetEnsuredFocusedElementInView(true);
                }
                Ok(())
            }));
            // (The handlers live as long as the window; the pane is the window's.)
        }
        // SAFETY: a subclass of our own window on its thread.
        unsafe { SetWindowSubclass(hwnd as HWND, Some(proc_), SUBCLASS_ID, 0) != 0 }
    }

    unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
        // SAFETY: the message's WINDOWPOS (the system's, writable while it is being sent);
        // plain queries of our own window.
        unsafe {
            if msg == WM_WINDOWPOSCHANGING && lp != 0 && IsZoomed(hwnd) != 0 {
                let pos = &mut *(lp as *mut WINDOWPOS);
                if pos.flags & (SWP_NOMOVE | SWP_NOSIZE) != (SWP_NOMOVE | SWP_NOSIZE) {
                    let mut r: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut r);
                    let (x, y) = if pos.flags & SWP_NOMOVE != 0 { (r.left, r.top) } else { (pos.x, pos.y) };
                    let (w, h) = if pos.flags & SWP_NOSIZE != 0 { (r.right - r.left, r.bottom - r.top) } else { (pos.cx, pos.cy) };
                    if super::pushed([r.left, r.top, r.right, r.bottom], [x, y, x + w, y + h]) && keyboard_up(hwnd as *mut _) {
                        pos.flags |= SWP_NOMOVE | SWP_NOSIZE;
                    }
                }
            }
            DefSubclassProc(hwnd, msg, wp, lp)
        }
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Com::{CLSCTX_INPROC_HANDLER, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetDesktopWindow, GetWindowLongW, GWL_STYLE, WS_DISABLED};
    use windows_sys::core::GUID;

    /// CLSID_UIHostNoLaunch: the touch keyboard host.
    const CLSID_UIHOST_NO_LAUNCH: GUID = GUID::from_u128(0x4ce576fa_83dc_4f88_951c_9d0782b4e376);
    /// IID_ITipInvocation.
    const IID_ITIP_INVOCATION: GUID = GUID::from_u128(0x37c994e7_432b_4834_a2f7_dce1f13b834b);

    #[repr(C)]
    struct TipVtbl {
        query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        toggle: unsafe extern "system" fn(*mut c_void, HWND) -> i32,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Whether the keyboard window is up (its frame exists and isn't disabled).
    fn visible() -> bool {
        let class = wide("IPTip_Main_Window");
        // SAFETY: plain window lookups.
        unsafe {
            let w = FindWindowW(class.as_ptr(), std::ptr::null());
            !w.is_null() && (GetWindowLongW(w, GWL_STYLE) as u32 & WS_DISABLED) == 0
        }
    }

    fn start_tabtip() {
        let base = std::env::var("CommonProgramW6432").or_else(|_| std::env::var("CommonProgramFiles")).unwrap_or_else(|_| r"C:\Program Files\Common Files".into());
        let exe = std::path::Path::new(&base).join(r"microsoft shared\ink\TabTip.exe");
        if exe.exists() {
            let _ = n0te_platform::spawn_detached(&exe, &[]);
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }

    pub fn toggle_visible(want: bool) -> bool {
        if visible() == want {
            return want;
        }
        if want {
            start_tabtip();
        }
        // SAFETY: COM on this thread, then one call through the interface's vtable.
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut tip: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(&CLSID_UIHOST_NO_LAUNCH, std::ptr::null_mut(), CLSCTX_INPROC_HANDLER | CLSCTX_LOCAL_SERVER, &IID_ITIP_INVOCATION, &mut tip);
            if hr < 0 || tip.is_null() {
                return false;
            }
            let vtbl = *(tip as *const *const TipVtbl);
            let ok = ((*vtbl).toggle)(tip, GetDesktopWindow()) >= 0;
            ((*vtbl).release)(tip);
            ok
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_wants_a_focused_field_after_a_touch_or_a_canvas_text_box() {
        let mut s = State::default();
        assert!(!s.wanted(false));
        s.field = true;
        assert!(!s.wanted(false), "a mouse click into a field: the hardware keyboard types");
        s.slate = true;
        assert!(s.wanted(false) && !s.may_toggle(false), "a click on a 2-in-1 folded into a tablet: the input pane only");
        s.slate = false;
        s.touch = true;
        assert!(s.wanted(false) && s.may_toggle(false), "a finger or the pen into a field");
        s.field = false;
        assert!(!s.wanted(false), "no field has the focus any more");
        assert!(s.wanted(true), "typing on the page");
    }

    #[test]
    fn only_the_keyboards_push_up_or_squeeze_is_refused() {
        let full = [0, 0, 1920, 1040];
        assert!(pushed(full, [0, 0, 1920, 640]), "a docked keyboard: the work area shrinks");
        assert!(pushed(full, [0, -300, 1920, 740]), "panned up");
        assert!(!pushed(full, full), "nothing changes");
        assert!(!pushed([0, 0, 1920, 640], full), "back to full size when it hides");
        assert!(!pushed(full, [1920, 0, 3840, 1040]), "to another monitor");
        assert!(!pushed(full, [0, 0, 1280, 700]), "another width: not the keyboard");
    }
}
