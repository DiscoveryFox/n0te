//! Signing in to Google and Microsoft on the iPad: the system's sign-in sheet
//! (ASWebAuthenticationSession). The app stays in front while it shows, so the sync service
//! inside the app is there when the provider sends the browser back to its loopback listener;
//! the listener then sends it on to `n0te://cloud-done`, which closes the sheet.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_authentication_services::{ASPresentationAnchor, ASWebAuthenticationPresentationContextProviding, ASWebAuthenticationSession};
use objc2_foundation::{NSError, NSObjectProtocol, NSString, NSURL};

use super::imp;

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "N0teSignInAnchor"]
    struct Anchor;

    unsafe impl NSObjectProtocol for Anchor {}

    unsafe impl ASWebAuthenticationPresentationContextProviding for Anchor {
        /// The sheet shows over n0te's window.
        #[unsafe(method_id(presentationAnchorForWebAuthenticationSession:))]
        fn anchor(&self, _session: &ASWebAuthenticationSession) -> Retained<ASPresentationAnchor> {
            let mtm = MainThreadMarker::from(self);
            match imp::view(mtm).and_then(|v| v.window()) {
                Some(w) => Retained::into_super(Retained::into_super(Retained::into_super(w))),
                // No window yet (can't happen once settings are open): any object; UIKit then
                // uses the key window.
                None => NSObject::new(),
            }
        }
    }
);

impl Anchor {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

thread_local! {
    /// The session showing (it must live until it finishes) and its anchor.
    static CURRENT: RefCell<Option<(Retained<ASWebAuthenticationSession>, Retained<Anchor>)>> = const { RefCell::new(None) };
}

/// Shows the sign-in page `url` in the sign-in sheet.
pub fn sign_in(url: &str) {
    let Some(mtm) = MainThreadMarker::new() else {
        let url = url.to_string();
        dispatch2::DispatchQueue::main().exec_async(move || sign_in(&url));
        return;
    };
    let Some(nsurl) = NSURL::URLWithString(&NSString::from_str(url)) else { return };
    let done = block2::RcBlock::new(|callback: *mut NSURL, error: *mut NSError| {
        // SAFETY: UIKit passes valid (or null) objects.
        let ok = !callback.is_null();
        let why = if error.is_null() { String::new() } else { unsafe { (*error).localizedDescription() }.to_string() };
        eprintln!("n0te: sign-in sheet closed ({})", if ok { "done".into() } else { why.clone() });
        n0te_platform::diag::log("cloud", format!("Anmeldefenster geschlossen: {}", if ok { "fertig".into() } else { why }));
        // The sync service learns the outcome from its listener; the sheet only had to show.
        if let Some(mtm) = MainThreadMarker::new() {
            let _ = mtm;
            CURRENT.with(|c| c.borrow_mut().take());
        }
    });
    let anchor = Anchor::new(mtm);
    // SAFETY: a valid URL, scheme and block; the session is kept alive in CURRENT until done.
    let session = unsafe {
        #[allow(deprecated)]
        ASWebAuthenticationSession::initWithURL_callbackURLScheme_completionHandler(<ASWebAuthenticationSession as objc2::AnyThread>::alloc(), &nsurl, Some(&NSString::from_str("n0te")), &*done as *const _ as *mut _)
    };
    unsafe {
        session.setPresentationContextProvider(Some(ProtocolObject::from_ref(&*anchor)));
        // The browser's cookies help: an account already signed in in Safari needs no password.
        session.setPrefersEphemeralWebBrowserSession(false);
    }
    let started = unsafe { session.start() };
    n0te_platform::diag::log("cloud", format!("Anmeldefenster geöffnet: {started}"));
    CURRENT.with(|c| *c.borrow_mut() = Some((session, anchor)));
}
