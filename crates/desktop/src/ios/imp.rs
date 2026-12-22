//! UIKit, for [`super`]: the application class and its delegate (links and files opened with
//! n0te), the window's safe area and the keyboard, the background save, the Apple Pencil's
//! double tap and squeeze, and what winit's view controller says about the home indicator and
//! the screen edges.
//!
//! winit (0.30) starts UIKit without an application delegate and runs on notifications; the
//! delegate methods that matter here (`application:openURL:options:`) only reach a delegate.
//! So the Info.plist names [`Application`] as the principal class: UIKit makes it instead of a
//! plain `UIApplication`, and it sets an [`AppDelegate`] of ours when it is made, before UIKit
//! asks for one.
// UIKit's URL options key is marked deprecated in favour of scenes, which winit doesn't use.
#![allow(deprecated)]

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use iced::Padding;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSDictionary, NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSString, NSURL, NSValue};
use objc2_ui_kit::{
    NSValueUIGeometryExtensions, UIApplication, UIApplicationDelegate, UIApplicationDidEnterBackgroundNotification, UIApplicationOpenURLOptionsKey, UIApplicationWillEnterForegroundNotification, UIApplicationWillTerminateNotification,
    UIKeyboardFrameEndUserInfoKey, UIKeyboardWillChangeFrameNotification, UIKeyboardWillHideNotification, UIPencilInteraction, UIPencilInteractionDelegate, UIPencilInteractionPhase,
    UIPencilInteractionSqueeze, UIPencilInteractionTap, UIPencilPreferredAction, UIRectEdge, UIResponder, UIView,
};

use super::{Event, PencilAction};

/// Our application delegate (an `AppDelegate`, kept for good).
static DELEGATE: AtomicUsize = AtomicUsize::new(0);

/// winit's view (a `UIView`), once the window is there; lives as long as the app.
static VIEW: AtomicUsize = AtomicUsize::new(0);
/// The safe area (top, right, bottom, left) and the keyboard's height, logical px, as f32 bits.
static SAFE: [AtomicU32; 4] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
static KEYBOARD: AtomicU32 = AtomicU32::new(0);

/// winit's view, on the main thread.
pub(crate) fn view(_mtm: MainThreadMarker) -> Option<&'static UIView> {
    let p = VIEW.load(Ordering::Acquire);
    // SAFETY: set from the live window's view in `attach`; UIKit keeps it for the app's life.
    (p != 0).then(|| unsafe { &*(p as *const UIView) })
}

pub fn insets() -> Padding {
    let f = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
    let keyboard = f(&KEYBOARD);
    Padding { top: f(&SAFE[0]), right: f(&SAFE[1]), bottom: f(&SAFE[2]).max(keyboard), left: f(&SAFE[3]) }
}

pub fn fallback_fonts() -> Vec<&'static [u8]> {
    use objc2_core_foundation::{CFString, CFURL};
    use objc2_core_text::{CTFont, CTFontUIFontType, kCTFontURLAttribute};
    let mut fonts: Vec<objc2_core_foundation::CFRetained<CTFont>> = Vec::new();
    // SAFETY: plain CoreText lookups; a null matrix is allowed.
    unsafe {
        if let Some(f) = CTFont::new_ui_font_for_language(CTFontUIFontType::System, 12.0, None) {
            fonts.push(f);
        }
        for name in ["Helvetica", "Apple Symbols", "Menlo"] {
            fonts.push(CTFont::with_name(&CFString::from_str(name), 12.0, std::ptr::null()));
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for f in fonts {
        // SAFETY: the URL attribute of a font is a CFURL.
        let Some(url) = (unsafe { f.attribute(kCTFontURLAttribute) }) else { continue };
        let Ok(url) = url.downcast::<CFURL>() else { continue };
        let Some(path) = url.to_file_path() else { continue };
        if !seen.insert(path.clone()) {
            continue;
        }
        // Huge files (emoji, CJK collections) would cost too much memory.
        if let Ok(m) = std::fs::metadata(&path)
            && m.len() <= 40 << 20
            && let Ok(bytes) = std::fs::read(&path)
        {
            out.push(&*Box::leak(bytes.into_boxed_slice()));
        }
    }
    out
}

pub fn device_name() -> String {
    // iPadOS gives apps the model ("iPad"), not the name people gave it.
    "iPad".to_string()
}

// --- the application class and its delegate ----------------------------------------------

define_class!(
    // SAFETY: UIApplication may be subclassed (it is meant to be, through NSPrincipalClass);
    // no Drop.
    #[unsafe(super(UIApplication, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "N0teApplication"]
    pub struct Application;

    impl Application {
        /// UIKit makes the one application object with `init`: our delegate goes in right
        /// away (UIKit reads what a delegate can do when it is set).
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(());
            let app: Option<Retained<Self>> = unsafe { msg_send![super(this), init] };
            if let Some(app) = &app {
                let mtm = MainThreadMarker::from(&**app);
                let delegate = AppDelegate::new(mtm);
                // The application holds its delegate weakly: this one stays for good.
                DELEGATE.store(Retained::into_raw(delegate) as usize, Ordering::Release);
                let ui: &UIApplication = app;
                // SAFETY: plain setter (ours below puts our delegate in).
                unsafe { ui.setDelegate(None) };
                eprintln!("n0te: application class with its delegate");
            }
            app
        }

        /// Our delegate stays the delegate: UIKit (started without one) may set none.
        #[unsafe(method(setDelegate:))]
        fn set_delegate(&self, delegate: Option<&AnyObject>) {
            let ours = DELEGATE.load(Ordering::Acquire);
            // SAFETY: our delegate lives for good (see init).
            let d: Option<&AnyObject> = delegate.or_else(|| (ours != 0).then(|| unsafe { &*(ours as *const AnyObject) }));
            let _: () = unsafe { msg_send![super(self), setDelegate: d] };
        }
    }
);

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "N0teAppDelegate"]
    pub struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl UIApplicationDelegate for AppDelegate {
        /// A link (n0te://invite/…) or a file ("Open in n0te", shared to n0te) opened with us.
        #[unsafe(method(application:openURL:options:))]
        fn open_url(&self, _app: &UIApplication, url: &NSURL, _options: &NSDictionary<UIApplicationOpenURLOptionsKey, AnyObject>) -> bool {
            eprintln!("n0te: opened with n0te: {}", url.absoluteString().map(|s| s.to_string()).unwrap_or_default());
            opened(url)
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// An URL handed to the app: a link becomes [`Event::Link`], a file a copy of it in the app's
/// own folder ([`Event::File`]).
pub(crate) fn opened(url: &NSURL) -> bool {
    if url.isFileURL() {
        match super::files::take_copy(url) {
            Some(path) => {
                super::send(Event::File(path));
                true
            }
            None => false,
        }
    } else {
        let Some(s) = url.absoluteString() else { return false };
        match crate::invite_in(&s.to_string()) {
            Some(link) => {
                super::send(Event::Link(link));
                true
            }
            None => false,
        }
    }
}

// --- before launch ---------------------------------------------------------------------------

pub fn before_launch() {
    // Registers the classes UIKit will look up by name (Info.plist: NSPrincipalClass).
    let _ = <Application as objc2::ClassType>::class();
    let _ = <AppDelegate as objc2::ClassType>::class();
    n0te_platform::set_opener(super::open);
    // The cloud's iCloud Drive folders: through their bookmarks, coordinated with iCloud.
    n0te_cloud::manager::set_folder_io(super::cloudio::make);
    observe_lifecycle();
}

/// Adds a block observer for `name` on the default notification center (kept for good).
fn observe(name: &NSString, f: impl Fn(&NSNotification) + 'static) {
    let center = NSNotificationCenter::defaultCenter();
    let block = block2::RcBlock::new(move |n: NonNull<NSNotification>| {
        // SAFETY: the center passes a live notification.
        f(unsafe { n.as_ref() })
    });
    let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
    std::mem::forget(token);
}

fn observe_lifecycle() {
    // iOS may end a backgrounded app without telling it: whatever is still being stored goes
    // to disk now.
    // SAFETY: UIKit's notification names are plain constant strings.
    let (bg, end) = unsafe { (UIApplicationDidEnterBackgroundNotification, UIApplicationWillTerminateNotification) };
    observe(bg, |_| {
        crate::saver::flush();
        n0te_sync::service::friends_awake(false);
    });
    // SAFETY: as above.
    observe(unsafe { UIApplicationWillEnterForegroundNotification }, |_| n0te_sync::service::friends_awake(true));
    observe(end, |_| {
        crate::saver::flush();
    });
    let (change, hide) = unsafe { (UIKeyboardWillChangeFrameNotification, UIKeyboardWillHideNotification) };
    observe(change, keyboard_changed);
    observe(hide, |_| set_keyboard(0.0));
}

/// The keyboard's new frame: how much of the bottom of the window it covers (a floating or
/// split keyboard covers nothing that counts).
fn keyboard_changed(n: &NSNotification) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(view) = view(mtm) else { return };
    let Some(info) = n.userInfo() else { return };
    // SAFETY: the key is UIKit's constant; its value is an NSValue holding a CGRect (screen
    // coordinates).
    let Some(value) = (unsafe { info.objectForKey(UIKeyboardFrameEndUserInfoKey) }) else { return };
    let Ok(value) = value.downcast::<NSValue>() else { return };
    let screen_rect: CGRect = unsafe { value.CGRectValue() };
    let Some(window) = view.window() else { return };
    let space = window.screen().coordinateSpace();
    let rect: CGRect = unsafe { msg_send![view, convertRect: screen_rect, fromCoordinateSpace: &*space] };
    let height = view.bounds().size.height;
    let bottom = rect.origin.y + rect.size.height;
    let covers = if rect.size.height > 0.0 && bottom >= height - 1.0 { (height - rect.origin.y).max(0.0) } else { 0.0 };
    set_keyboard(covers as f32);
}

fn set_keyboard(h: f32) {
    if KEYBOARD.swap(h.to_bits(), Ordering::Relaxed) != h.to_bits() {
        super::send(Event::Keyboard(h));
    }
}

fn read_safe_area(view: &UIView) {
    let s = view.safeAreaInsets();
    for (a, v) in SAFE.iter().zip([s.top, s.right, s.bottom, s.left]) {
        a.store((v as f32).to_bits(), Ordering::Relaxed);
    }
}

// --- once the window is there ----------------------------------------------------------------

/// Keeps the helper objects (gesture targets, interactions) alive.
static ATTACHED: Mutex<bool> = Mutex::new(false);

pub unsafe fn attach(view_ptr: *mut c_void) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if view_ptr.is_null() {
        return;
    }
    {
        let Ok(mut done) = ATTACHED.lock() else { return };
        if *done {
            return;
        }
        *done = true;
    }
    VIEW.store(view_ptr as usize, Ordering::Release);
    let Some(view) = view(mtm) else { return };
    let app = UIApplication::sharedApplication(mtm);
    // SAFETY: a plain getter.
    eprintln!("n0te: attached; application delegate {}", if unsafe { app.delegate() }.is_some() { "set" } else { "missing" });
    read_safe_area(view);
    hook_view_class();
    hook_view_controller(view);
    // The Apple Pencil's double tap (2nd generation, Pro) and squeeze (Pro).
    let helper = PencilHelper::new(mtm);
    let interaction = UIPencilInteraction::initWithDelegate(UIPencilInteraction::alloc(mtm), ProtocolObject::from_ref(&*helper));
    view.addInteraction(ProtocolObject::from_ref(&*interaction));
    std::mem::forget(helper);
    std::mem::forget(interaction);
}

/// Replaces `sel`'s implementation on `cls` (which defines it itself) and returns the old one.
///
/// # Safety
/// `imp` must have the signature of the method `sel` names.
pub(crate) unsafe fn swizzle(cls: &AnyClass, sel: Sel, imp: objc2::runtime::Imp) -> Option<objc2::runtime::Imp> {
    let m = cls.instance_method(sel)?;
    Some(unsafe { m.set_implementation(imp) })
}

static ORIG_LAYOUT: AtomicUsize = AtomicUsize::new(0);

/// winit's `layoutSubviews` reports new sizes to the app: the safe area is read just before,
/// so the app lays out with the right one.
extern "C-unwind" fn layout_subviews(this: &UIView, cmd: Sel) {
    read_safe_area(this);
    let orig = ORIG_LAYOUT.load(Ordering::Acquire);
    if orig != 0 {
        // SAFETY: winit's own implementation of this method.
        let f: extern "C-unwind" fn(&UIView, Sel) = unsafe { std::mem::transmute(orig) };
        f(this, cmd);
    }
}

fn hook_view_class() {
    let Some(cls) = AnyClass::get(c"WinitUIView") else { return };
    // SAFETY: same signature as -[UIView layoutSubviews].
    if let Some(old) = unsafe { swizzle(cls, sel!(layoutSubviews), std::mem::transmute::<extern "C-unwind" fn(&UIView, Sel), objc2::runtime::Imp>(layout_subviews)) } {
        ORIG_LAYOUT.store(old as usize, Ordering::Release);
    }
}

extern "C-unwind" fn yes(_this: &AnyObject, _cmd: Sel) -> objc2::runtime::Bool {
    objc2::runtime::Bool::YES
}

extern "C-unwind" fn all_edges(_this: &AnyObject, _cmd: Sel) -> UIRectEdge {
    UIRectEdge::All
}

/// What winit's view controller answers: the home indicator fades while writing, the screen
/// edges take a stroke first (a swipe from the edge needs a second swipe), no status bar.
fn hook_view_controller(view: &UIView) {
    let Some(cls) = AnyClass::get(c"WinitUIViewController") else { return };
    // SAFETY: the signatures match the getters (BOOL, UIRectEdge) being replaced.
    unsafe {
        let yes: objc2::runtime::Imp = std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel) -> objc2::runtime::Bool, _>(yes);
        let edges: objc2::runtime::Imp = std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel) -> UIRectEdge, _>(all_edges);
        swizzle(cls, sel!(prefersHomeIndicatorAutoHidden), yes);
        swizzle(cls, sel!(prefersStatusBarHidden), yes);
        swizzle(cls, sel!(preferredScreenEdgesDeferringSystemGestures), edges);
    }
    if let Some(vc) = view.window().and_then(|w| w.rootViewController()) {
        vc.setNeedsUpdateOfHomeIndicatorAutoHidden();
        vc.setNeedsUpdateOfScreenEdgesDeferringSystemGestures();
        vc.setNeedsStatusBarAppearanceUpdate();
    }
}

// --- Apple Pencil double tap / squeeze -------------------------------------------------------

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "N0tePencilHelper"]
    pub struct PencilHelper;

    unsafe impl NSObjectProtocol for PencilHelper {}

    unsafe impl UIPencilInteractionDelegate for PencilHelper {
        /// iPadOS 17.0–17.4.
        #[unsafe(method(pencilInteractionDidTap:))]
        fn did_tap_old(&self, _i: &UIPencilInteraction) {
            pencil(UIPencilInteraction::preferredTapAction(MainThreadMarker::from(self)));
        }

        /// iPadOS 17.5 and later.
        #[unsafe(method(pencilInteraction:didReceiveTap:))]
        fn did_tap(&self, _i: &UIPencilInteraction, _tap: &UIPencilInteractionTap) {
            pencil(UIPencilInteraction::preferredTapAction(MainThreadMarker::from(self)));
        }

        /// Apple Pencil Pro: once per squeeze, when it ends.
        #[unsafe(method(pencilInteraction:didReceiveSqueeze:))]
        fn did_squeeze(&self, _i: &UIPencilInteraction, squeeze: &UIPencilInteractionSqueeze) {
            if squeeze.phase() == UIPencilInteractionPhase::Ended {
                pencil(UIPencilInteraction::preferredSqueezeAction(MainThreadMarker::from(self)));
            }
        }
    }
);

impl PencilHelper {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

fn pencil(action: UIPencilPreferredAction) {
    let a = match action {
        UIPencilPreferredAction::SwitchEraser => PencilAction::Eraser,
        UIPencilPreferredAction::SwitchPrevious => PencilAction::Previous,
        UIPencilPreferredAction::ShowColorPalette | UIPencilPreferredAction::ShowInkAttributes | UIPencilPreferredAction::ShowContextualPalette => PencilAction::Palette,
        _ => return,
    };
    super::send(Event::PencilTap(a));
}
