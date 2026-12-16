//! The iPad: WKWebView, kept in the window behind the app's view (it draws there, no one sees
//! it, it takes no touches). Everything runs on the main thread, as UIKit wants.
//!
//! - Pictures: `takeSnapshotWithConfiguration:` about ten times a second (WKWebView has no
//!   "something drew" signal), drawn into RGBA; only a picture that differs from the last one
//!   counts as new. A page that rests is looked at less often.
//! - Input: iPadOS has no way for an app to give a web view real touches or keys, so input is
//!   EMULATED with JavaScript: a press focuses what is under it and sends pointer and mouse
//!   events, a release clicks; the wheel / a finger drag scrolls the scrollable element under it
//!   (or the page); text goes in with `insertText`, Backspace / Enter / Tab / arrows do what they
//!   do in a field. Pages that insist on real (trusted) events may not react.
//! - Links: a navigation delegate keeps web pages, hands mail / phone / maps / store links the
//!   person tapped to the system and drops the rest; a new window opens in the same view.
//!
//! WKWebView is messaged through the Objective-C runtime (objc2-web-kit declares it for macOS
//! only). Only type-checked on Linux (scripts/ioscheck.sh): untested on a real iPad.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString, NSTimer, NSURL, NSURLRequest};

use n0te_core::webshare::{self, Button, Key, Phase, WebInput};

use super::{Answer, Command, Engine, Frame, Options, Outside, Shared, lock, wake};
use crate::i18n::tr;

// WKWebView's framework (classes are looked up by name).
#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static VIEWS: RefCell<HashMap<u64, View>> = RefCell::new(HashMap::new());
}

struct View {
    wk: Retained<AnyObject>,
    /// Navigation and UI delegate (WKWebView keeps it weakly).
    _delegate: Retained<Delegate>,
    timer: Retained<NSTimer>,
    shared: Shared,
    size: Cell<(u32, u32)>,
    seq: Cell<u64>,
    /// A snapshot is being made; the last picture's fingerprint; ticks since it last changed.
    busy: Cell<bool>,
    last: Cell<u64>,
    still: Cell<u32>,
    ticks: Cell<u64>,
    /// The page's zoom (`pageZoom`, 1.0: 100 %): input comes in view points, the page takes CSS px.
    zoom: Cell<f64>,
    /// pkg2 T, "Aus n0te": a release just went in (ask whether it pressed a file field), and the
    /// field that asked (its mark from core `webfiles::UPLOAD_JS`).
    poll_file: Cell<bool>,
    file_field: RefCell<String>,
}

/// Opens a page (the engine of a [`super::WebView`]).
pub(super) fn open(url: &str, opts: &Options, shared: Shared) -> Result<Box<dyn Engine>, String> {
    let mtm = MainThreadMarker::new().ok_or_else(|| tr("Auf diesem System kann n0te keine Webseiten zeigen").to_string())?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    create(mtm, id, url, opts, shared)?;
    Ok(Box::new(Wk { id }))
}

struct Wk {
    id: u64,
}

impl Engine for Wk {
    fn send(&self, c: Command) {
        let id = self.id;
        match MainThreadMarker::new() {
            Some(_) => command(id, c),
            None => dispatch2::DispatchQueue::main().exec_async(move || command(id, c)),
        }
    }
}

fn class(name: &std::ffi::CStr) -> Result<&'static AnyClass, String> {
    AnyClass::get(name).ok_or_else(|| tr("Auf diesem System kann n0te keine Webseiten zeigen").to_string())
}

fn create(mtm: MainThreadMarker, id: u64, url: &str, opts: &Options, shared: Shared) -> Result<(), String> {
    let (w, h) = (opts.width.max(16), opts.height.max(16));
    // SAFETY: WebKit's and UIKit's classes, messaged with their documented selectors on the main
    // thread.
    let (wk, delegate, timer) = unsafe {
        let config: Retained<AnyObject> = msg_send![class(c"WKWebViewConfiguration")?, new];
        // pkg2 V: videos play in the page (not full screen) and may start from n0te's player
        // (input here is emulated by script: no tap would ever count as the person's).
        let _: () = msg_send![&*config, setAllowsInlineMediaPlayback: true];
        let _: () = msg_send![&*config, setMediaTypesRequiringUserActionForPlayback: 0usize];
        if opts.data_dir.is_none() {
            let store: Retained<AnyObject> = msg_send![class(c"WKWebsiteDataStore")?, nonPersistentDataStore];
            let _: () = msg_send![&*config, setWebsiteDataStore: &*store];
        }
        // pkg2 T: a press on a file field is noted for n0te ("Aus n0te"), before the page's scripts
        // (WKUserScriptInjectionTimeAtDocumentStart = 0), in every frame.
        let ucc: Retained<AnyObject> = msg_send![&*config, userContentController];
        let alloc: Allocated<AnyObject> = msg_send![class(c"WKUserScript")?, alloc];
        let upload: Retained<AnyObject> = msg_send![alloc, initWithSource: &*NSString::from_str(n0te_core::webfiles::UPLOAD_JS), injectionTime: 0isize, forMainFrameOnly: false];
        let _: () = msg_send![&*ucc, addUserScript: &*upload];
        let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64));
        let alloc: Allocated<AnyObject> = msg_send![class(c"WKWebView")?, alloc];
        let wk: Retained<AnyObject> = msg_send![alloc, initWithFrame: frame, configuration: &*config];
        let delegate = Delegate::new(mtm, id);
        let _: () = msg_send![&*wk, setNavigationDelegate: &*delegate];
        let _: () = msg_send![&*wk, setUIDelegate: &*delegate];
        let _: () = msg_send![&*wk, setUserInteractionEnabled: false];
        // Behind the app's view: it draws, no one sees it.
        if let Some(window) = crate::ios::root_view(mtm).and_then(|v| v.window()) {
            let _: () = msg_send![&*window, insertSubview: &*wk, atIndex: 0isize];
        }
        load(&wk, url);
        let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| tick(id));
        let timer = NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.1, true, &block);
        (wk, delegate, timer)
    };
    let v = View { wk, _delegate: delegate, timer, shared, size: Cell::new((w, h)), seq: Cell::new(0), busy: Cell::new(false), last: Cell::new(0), still: Cell::new(0), ticks: Cell::new(0), zoom: Cell::new(1.0), poll_file: Cell::new(false), file_field: RefCell::new(String::new()) };
    VIEWS.with(|m| m.borrow_mut().insert(id, v));
    // The blocker's rules for the first page (pkg2 K; the page started loading above, its
    // requests come after this).
    if let Some(wk) = with(id, |v| v.wk.clone()) {
        block::apply(id, &wk, url, false);
    }
    Ok(())
}

unsafe fn load(wk: &AnyObject, url: &str) {
    let Some(u) = NSURL::URLWithString(&NSString::from_str(url)) else { return };
    let req = NSURLRequest::requestWithURL(&u);
    // SAFETY: loadRequest: on a live web view.
    let _: *mut AnyObject = unsafe { msg_send![wk, loadRequest: &*req] };
}

fn with<R>(id: u64, f: impl FnOnce(&View) -> R) -> Option<R> {
    VIEWS.with(|m| m.borrow().get(&id).map(f))
}

fn command(id: u64, c: Command) {
    if let Command::Close = c {
        if let Some(v) = VIEWS.with(|m| m.borrow_mut().remove(&id)) {
            block::forget(id);
            v.timer.invalidate();
            // SAFETY: UIKit's own calls on the main thread.
            unsafe {
                let _: () = msg_send![&*v.wk, stopLoading];
                let _: () = msg_send![&*v.wk, removeFromSuperview];
            }
        }
        return;
    }
    let js = with(id, |v| -> Option<String> {
        // SAFETY: WKWebView's documented selectors on the main thread.
        unsafe {
            match c {
                Command::Navigate(url) => load(&v.wk, &url),
                Command::Back => {
                    let _: *mut AnyObject = msg_send![&*v.wk, goBack];
                }
                Command::Forward => {
                    let _: *mut AnyObject = msg_send![&*v.wk, goForward];
                }
                Command::Reload => {
                    let _: *mut AnyObject = msg_send![&*v.wk, reload];
                }
                Command::Stop => {
                    let _: () = msg_send![&*v.wk, stopLoading];
                }
                Command::Resize(w, h, _) => {
                    v.size.set((w, h));
                    let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64));
                    let _: () = msg_send![&*v.wk, setFrame: frame];
                }
                // (The page's focus follows the emulated presses.)
                Command::Focus(true | false) | Command::Close => {}
                Command::Input(i) => {
                    // After a release: did it press a file field? (pkg2 T)
                    if matches!(i, WebInput::Pointer { phase: Phase::Up, .. }) {
                        v.poll_file.set(true);
                    }
                    return Some(script(&i, v.zoom.get()));
                }
                Command::Zoom(z) => {
                    let z = (z as f64).clamp(0.25, 5.0);
                    v.zoom.set(z);
                    let _: () = msg_send![&*v.wk, setPageZoom: z];
                }
                Command::Find(q, step) => return Some(format!("{FIND_MARK}{}", super::find_script(&q, step))),
                // UIUserInterfaceStyle dark (2) or as the system (0): pages with a dark look show it.
                Command::Dark(on) => {
                    let _: () = msg_send![&*v.wk, setOverrideUserInterfaceStyle: if on { 2isize } else { 0isize }];
                }
                // Safari on a Mac (iPadOS' WKWebView asks for the mobile version in a narrow pane).
                Command::Desktop(on) => {
                    let agent = on.then(|| NSString::from_str(n0te_core::browser::MAC_SAFARI));
                    let _: () = msg_send![&*v.wk, setCustomUserAgent: agent.as_deref()];
                    let _: *mut AnyObject = msg_send![&*v.wk, reload];
                }
                Command::Script(js, answer) => notes::script(&v.wk, &js, answer),
                Command::Shot(answer) => notes::shot(&v.wk, answer),
                // The page's cookies for a PDF or a download (pkg2 T: picked from all of the store's).
                Command::Cookies(url, answer) => notes::cookies(&v.wk, &url, answer),
                // n0te's file into the field that asked (its bytes as data, core `webfiles`).
                Command::Files(paths) => {
                    let field = std::mem::take(&mut *v.file_field.borrow_mut());
                    if let Some(p) = paths.and_then(|p| p.into_iter().next()).filter(|_| !field.is_empty())
                        && let Ok(bytes) = std::fs::read(&p)
                        && bytes.len() as u64 <= n0te_core::webfiles::UPLOAD_MAX
                    {
                        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "n0te".into());
                        let mime = match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                            "pdf" => "application/pdf",
                            "png" => "image/png",
                            "jpg" | "jpeg" => "image/jpeg",
                            _ => "application/octet-stream",
                        };
                        for js in n0te_core::webfiles::deliver_script(&field, &name, mime, &bytes) {
                            run(&v.wk, &js);
                        }
                    }
                }
                Command::Run(js) => {
                    run(&v.wk, &js);
                }
                // pkg2 R: the reader page from text, its base the article's address; speaking
                // (evaluateJavaScript counts as the person's gesture).
                Command::Html(html, base) => {
                    let url = NSURL::URLWithString(&NSString::from_str(&base)).filter(|_| n0te_core::webshare::is_web(&base));
                    let _: *mut AnyObject = msg_send![&*v.wk, loadHTMLString: &*NSString::from_str(&html), baseURL: url.as_deref()];
                }
                Command::Speak(js) => {
                    run(&v.wk, &js);
                }
            }
        }
        None
    });
    if let Some(Some(js)) = js && !js.is_empty() {
        match js.strip_prefix(FIND_MARK) {
            Some(find) => eval_found(id, find),
            None => eval(id, &js),
        }
        if with(id, |v| v.poll_file.replace(false)) == Some(true) {
            notes::file_poll(id);
        }
    }
}

/// Marks a script of "Auf der Seite suchen" (its answer is "n/m", not the focus).
const FIND_MARK: &str = "\u{1}find:";

/// "Cookies & Anmeldungen löschen": every kind of a site's data WebKit keeps goes.
pub(super) fn clear() {
    let run = || {
        // SAFETY: WKWebsiteDataStore's documented class methods, on the main thread.
        unsafe {
            let Ok(class) = class(c"WKWebsiteDataStore") else { return };
            let store: Retained<AnyObject> = msg_send![class, defaultDataStore];
            let types: Retained<AnyObject> = msg_send![class, allWebsiteDataTypes];
            let Some(date) = AnyClass::get(c"NSDate") else { return };
            let past: Retained<AnyObject> = msg_send![date, distantPast];
            let done = block2::RcBlock::new(|| {});
            let _: () = msg_send![&*store, removeDataOfTypes: &*types, modifiedSince: &*past, completionHandler: &*done];
        }
    };
    match MainThreadMarker::new() {
        Some(_) => run(),
        None => dispatch2::DispatchQueue::main().exec_async(run),
    }
}

/// Runs the search script; its answer ("n/m") goes into the state.
fn eval_found(id: u64, js: &str) {
    let Some(wk) = with(id, |v| v.wk.clone()) else { return };
    let done = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut AnyObject| {
        // SAFETY: the page's answer (an NSString for a string), alive during the call.
        let Some(answer) = (unsafe { result.as_ref() }).and_then(|r| r.downcast_ref::<NSString>()).map(|s| s.to_string()) else { return };
        with(id, |v| super::found(&v.shared, &answer));
    });
    // SAFETY: evaluateJavaScript:completionHandler: on the main thread.
    unsafe {
        let _: () = msg_send![&*wk, evaluateJavaScript: &*NSString::from_str(js), completionHandler: &*done];
    }
}

/// Runs n0te's own script in the page (its marks); its answer isn't used.
fn run(wk: &AnyObject, js: &str) {
    let done = block2::RcBlock::new(|_result: *mut AnyObject, _error: *mut AnyObject| {});
    // SAFETY: evaluateJavaScript:completionHandler: on the main thread.
    unsafe {
        let _: () = msg_send![wk, evaluateJavaScript: &*NSString::from_str(js), completionHandler: &*done];
    }
}

/// Runs `js` in the page; its answer (whether the focus takes text) goes into the state.
fn eval(id: u64, js: &str) {
    let Some(wk) = with(id, |v| v.wk.clone()) else { return };
    let done = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut AnyObject| {
        if result.is_null() {
            return;
        }
        // A Ctrl + click or middle click on a link: "tab:" and its address, for a new tab.
        // SAFETY: the page's answer, alive during the call.
        if let Some(u) = unsafe { &*result }.downcast_ref::<NSString>().map(|s| s.to_string()) {
            if let Some(url) = u.strip_prefix("tab:") {
                new_tab(id, url.to_string());
            }
            return;
        }
        // SAFETY: the page's answer, an NSNumber for a boolean.
        let on: bool = unsafe { msg_send![&*result, boolValue] };
        with(id, |v| {
            let mut s = lock(&v.shared);
            if s.editable != on {
                s.editable = on;
                drop(s);
                wake();
            }
        });
    });
    // SAFETY: evaluateJavaScript:completionHandler: on the main thread.
    unsafe {
        let _: () = msg_send![&*wk, evaluateJavaScript: &*NSString::from_str(js), completionHandler: &*done];
    }
}

/// The emulation (see the module's docs): `k` what, at (`x`, `y`) page px, button `b`, scrolled by
/// (`dx`, `dy`), text or key name `t`, Ctrl / ⌘ held `c`. Answers whether the focus takes text;
/// a middle click or one with Ctrl / ⌘ on a link answers "tab:" and the link (a new tab).
const EMULATE: &str = r#"(function(k,x,y,b,dx,dy,t,c){
var w=window,d=document,n=w.__n0te||(w.__n0te={});
function at(){return d.elementFromPoint(x,y)||d.body;}
function o(btns){return {bubbles:true,cancelable:true,composed:true,clientX:x,clientY:y,screenX:x,screenY:y,button:b,buttons:btns,view:w,pointerId:1,pointerType:'touch',isPrimary:true};}
function fire(e,list,btns){for(var i=0;i<list.length;i++){var C=list[i][0]==='p'&&w.PointerEvent?PointerEvent:MouseEvent;e.dispatchEvent(new C(list[i],o(btns)));}}
var a=d.activeElement;
if(k==='down'){var e=at();n.down=e;fire(e,['pointerdown','mousedown'],1);var f=e.closest('input,textarea,select,[contenteditable],[tabindex]');if(f&&f.focus){f.focus();}else if(a&&a.blur&&a!==d.body){a.blur();}}
else if(k==='up'){var e=at();fire(e,['pointerup','mouseup'],0);var s=n.down;n.down=null;var l=e.closest&&e.closest('a[href]');if(s&&l&&(b===1||c)&&/^https?:/i.test(l.href)){return 'tab:'+l.href;}if(s&&b===0&&(s===e||s.contains(e)||e.contains(s))){e.click();}}
else if(k==='move'){fire(at(),['pointermove','mousemove'],n.down?1:0);}
else if(k==='wheel'){var e=at();while(e&&e!==d.body&&e!==d.documentElement){var c=getComputedStyle(e);if((/(auto|scroll)/.test(c.overflowY)&&e.scrollHeight>e.clientHeight)||(/(auto|scroll)/.test(c.overflowX)&&e.scrollWidth>e.clientWidth)){e.scrollBy(dx,dy);break;}e=e.parentElement;}if(!e||e===d.body||e===d.documentElement){w.scrollBy(dx,dy);}}
else if(k==='text'){if(!d.execCommand('insertText',false,t)&&a&&'value' in a){var p=a.selectionStart==null?a.value.length:a.selectionStart,q=a.selectionEnd==null?p:a.selectionEnd;a.value=a.value.slice(0,p)+t+a.value.slice(q);a.selectionStart=a.selectionEnd=p+t.length;a.dispatchEvent(new InputEvent('input',{bubbles:true,data:t,inputType:'insertText'}));}}
else if(k==='key'){var g=a||d.body,ev={key:t,bubbles:true,cancelable:true};if(g.dispatchEvent(new KeyboardEvent('keydown',ev))){
if(t==='Backspace'){d.execCommand('delete');}else if(t==='Delete'){d.execCommand('forwardDelete');}
else if(t==='Enter'){if(g.tagName==='TEXTAREA'||g.isContentEditable){d.execCommand('insertLineBreak');}else if(g.form){g.form.requestSubmit?g.form.requestSubmit():g.form.submit();}else if(g.click&&g!==d.body){g.click();}}
else if(t==='Tab'){var all=[].slice.call(d.querySelectorAll('input,textarea,select,button,a[href],[tabindex]')).filter(function(e){return !e.disabled&&e.tabIndex>=0;});var i=all.indexOf(g);var nx=all[(i+1)%all.length];if(nx){nx.focus();}}
else if(t==='Escape'){if(g.blur){g.blur();}}
else if((t==='ArrowLeft'||t==='ArrowRight'||t==='Home'||t==='End')&&g.selectionStart!=null){var v=g.value.length,p2=t==='Home'?0:t==='End'?v:g.selectionStart+(t==='ArrowLeft'?-1:1);p2=Math.max(0,Math.min(v,p2));g.selectionStart=g.selectionEnd=p2;}
else if(t==='ArrowUp'||t==='ArrowDown'||t==='PageUp'||t==='PageDown'){w.scrollBy(0,(t.indexOf('Up')>0?-1:1)*(t[0]==='P'?w.innerHeight*0.9:40));}
else if(t==='a'){d.execCommand('selectAll');}else if(t==='z'){d.execCommand('undo');}else if(t==='y'){d.execCommand('redo');}}
g.dispatchEvent(new KeyboardEvent('keyup',ev));}
a=d.activeElement;return !!a&&(a.isContentEditable||/^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName));})"#;

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// The emulation's call for one input (positions from view points to CSS px at `zoom`).
fn script(i: &WebInput, zoom: f64) -> String {
    let z = zoom.max(0.25) as f32;
    let b = |b: Button| match b {
        Button::Middle => 1,
        Button::Right => 2,
        _ => 0,
    };
    let ctrl = matches!(i, WebInput::Pointer { mods, .. } if mods.ctrl || mods.meta);
    let (k, x, y, btn, dx, dy, t) = match i {
        WebInput::Pointer { phase, x, y, button, .. } => (
            match phase {
                Phase::Down => "down",
                Phase::Up => "up",
                Phase::Move => "move",
            },
            *x / z,
            *y / z,
            b(*button),
            0.0,
            0.0,
            String::new(),
        ),
        WebInput::Wheel { x, y, dx, dy, .. } => ("wheel", *x / z, *y / z, 0, *dx, *dy, String::new()),
        WebInput::Text(t) => ("text", 0.0, 0.0, 0, 0.0, 0.0, t.clone()),
        WebInput::Key { key, down: true, .. } => (
            "key",
            0.0,
            0.0,
            0,
            0.0,
            0.0,
            match key {
                Key::Enter => "Enter".into(),
                Key::Tab => "Tab".into(),
                Key::Backspace => "Backspace".into(),
                Key::Delete => "Delete".into(),
                Key::Escape => "Escape".into(),
                Key::Left => "ArrowLeft".into(),
                Key::Right => "ArrowRight".into(),
                Key::Up => "ArrowUp".into(),
                Key::Down => "ArrowDown".into(),
                Key::Home => "Home".into(),
                Key::End => "End".into(),
                Key::PageUp => "PageUp".into(),
                Key::PageDown => "PageDown".into(),
                Key::Char(c) => c.to_ascii_lowercase().to_string(),
            },
        ),
        // A key let go: nothing (the press did it all).
        WebInput::Key { down: false, .. } => return String::new(),
    };
    format!("{EMULATE}({},{x},{y},{btn},{dx},{dy},{},{ctrl})", js_str(k), js_str(&t))
}

// --- pictures and state -------------------------------------------------------------------------------

fn tick(id: u64) {
    let Some(wk) = with(id, |v| v.wk.clone()) else { return };
    refresh(id, &wk);
    // A resting page is looked at three times a second, a changing one ten times.
    let due = with(id, |v| {
        v.ticks.set(v.ticks.get() + 1);
        !v.busy.get() && (v.still.get() < 20 || v.ticks.get() % 3 == 0)
    });
    if due != Some(true) {
        return;
    }
    with(id, |v| v.busy.set(true));
    let done = block2::RcBlock::new(move |image: *mut AnyObject, _error: *mut AnyObject| {
        let pixels = if image.is_null() { None } else { unsafe { pixels_of(&*image) } };
        with(id, |v| {
            v.busy.set(false);
            let Some((rgba, w, h)) = pixels else { return };
            let print = fingerprint(&rgba);
            if print == v.last.get() {
                v.still.set(v.still.get() + 1);
                return;
            }
            v.last.set(print);
            v.still.set(0);
            v.seq.set(v.seq.get() + 1);
            let width = v.size.get().0.max(1);
            lock(&v.shared).frame = Some(Frame::new(v.seq.get(), w, h, w as f32 / width as f32, rgba));
            wake();
        });
    });
    // SAFETY: takeSnapshotWithConfiguration:completionHandler: (nil: the visible area) on the main
    // thread.
    unsafe {
        let _: () = msg_send![&*wk, takeSnapshotWithConfiguration: std::ptr::null::<AnyObject>(), completionHandler: &*done];
    }
}

/// A UIImage's pixels as straight RGBA (opaque pages: premultiplied is the same).
unsafe fn pixels_of(image: &AnyObject) -> Option<(Vec<u8>, u32, u32)> {
    // SAFETY: UIImage's CGImage (owned by the image, alive while it is).
    let cg: *const CGImage = unsafe { msg_send![image, CGImage] };
    let cg = unsafe { cg.as_ref() }?;
    let (w, h) = (CGImage::width(Some(cg)), CGImage::height(Some(cg)));
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    let mut buf = vec![0u8; w * h * 4];
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: the buffer is w × h × 4 bytes, alive while the context draws into it.
    let ctx = unsafe { CGBitmapContextCreate(buf.as_mut_ptr() as *mut c_void, w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0) }?;
    CGContext::draw_image(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(cg));
    drop(ctx);
    Some((buf, w as u32, h as u32))
}

/// A quick fingerprint of a picture (every 61st byte): whether it changed.
fn fingerprint(rgba: &[u8]) -> u64 {
    rgba.iter().step_by(61).fold(0xcbf2_9ce4_8422_2325u64 ^ rgba.len() as u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
}

fn ns(s: Option<Retained<NSString>>) -> String {
    s.map(|s| s.to_string()).unwrap_or_default()
}

/// Reads the page's address, title, loading and history into the state.
fn refresh(id: u64, wk: &AnyObject) {
    // SAFETY: WKWebView's documented properties on the main thread.
    let (url, title, progress, loading, back, forward) = unsafe {
        let u: Option<Retained<NSURL>> = msg_send![wk, URL];
        let t: Option<Retained<NSString>> = msg_send![wk, title];
        let p: f64 = msg_send![wk, estimatedProgress];
        let l: bool = msg_send![wk, isLoading];
        let b: bool = msg_send![wk, canGoBack];
        let f: bool = msg_send![wk, canGoForward];
        (ns(u.and_then(|u| u.absoluteString())), ns(t), p as f32, l, b, f)
    };
    let address = url.clone();
    let loaded = with(id, |v| {
        let mut s = lock(&v.shared);
        let title = if title.trim().is_empty() { if url.is_empty() { s.url.clone() } else { url.clone() } } else { title };
        let changed = (!url.is_empty() && s.url != url) || s.title != title || (s.progress - progress).abs() > 0.01 || s.loading != loading || s.can_back != back || s.can_forward != forward;
        // Loaded just now: a PDF (WKWebView shows them itself)? Asked below, the state let go.
        let loaded = s.loading && !loading && !url.is_empty();
        if changed {
            if !url.is_empty() {
                s.url = url;
            }
            s.title = title;
            s.progress = progress;
            s.finished += u64::from(s.loading && !loading);
            s.loading = loading;
            s.can_back = back;
            s.can_forward = forward;
            drop(s);
            wake();
        }
        loaded
    });
    // The pane asks whether a PDF goes into the notebook (into.rs).
    if loaded == Some(true) {
        notes::pdf_shown(id, wk, &address);
    }
}

// --- into the notes (into.rs): n0te's own scripts, fresh pictures, PDFs -------------------------------

mod notes {
    use super::*;

    /// Runs one of n0te's own scripts; its answer (a string) goes back.
    pub(super) fn script(wk: &AnyObject, js: &str, answer: Answer<String>) {
        let answer = std::cell::RefCell::new(Some(answer));
        let done = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut AnyObject| {
            let Some(a) = answer.borrow_mut().take() else { return };
            if result.is_null() {
                let _ = a.send(Err("script failed".into()));
                return;
            }
            // SAFETY: the script answers JSON.stringify(…): an NSString.
            let text: Option<Retained<NSString>> = unsafe { msg_send![&*result, description] };
            let _ = a.send(Ok(ns(text)));
        });
        // SAFETY: evaluateJavaScript:completionHandler: on the main thread.
        unsafe {
            let _: () = msg_send![wk, evaluateJavaScript: &*NSString::from_str(js), completionHandler: &*done];
        }
    }

    /// A fresh picture of what shows.
    pub(super) fn shot(wk: &AnyObject, answer: Answer<(Vec<u8>, u32, u32)>) {
        let answer = std::cell::RefCell::new(Some(answer));
        let done = block2::RcBlock::new(move |image: *mut AnyObject, _error: *mut AnyObject| {
            let Some(a) = answer.borrow_mut().take() else { return };
            // SAFETY: a UIImage (or nil).
            let pixels = if image.is_null() { None } else { unsafe { pixels_of(&*image) } };
            let _ = a.send(pixels.ok_or_else(|| "no picture".to_string()));
        });
        // SAFETY: takeSnapshotWithConfiguration:completionHandler: (nil: what shows) on the main thread.
        unsafe {
            let _: () = msg_send![wk, takeSnapshotWithConfiguration: std::ptr::null::<AnyObject>(), completionHandler: &*done];
        }
    }

    /// The cookies of the page's data store that go with a request for `url` (`Cookie` header;
    /// WKHTTPCookieStore hands out all of them at once, core `webfiles` picks).
    pub(super) fn cookies(wk: &AnyObject, url: &str, answer: Answer<String>) {
        let url = url.to_string();
        let answer = std::cell::RefCell::new(Some(answer));
        let done = block2::RcBlock::new(move |list: *mut AnyObject| {
            let Some(a) = answer.borrow_mut().take() else { return };
            let mut pairs: Vec<(String, String)> = Vec::new();
            if !list.is_null() {
                // SAFETY: an NSArray of NSHTTPCookie, read with their documented properties.
                unsafe {
                    let n: usize = msg_send![&*list, count];
                    for i in 0..n.min(2000) {
                        let c: *mut AnyObject = msg_send![&*list, objectAtIndex: i];
                        if c.is_null() {
                            continue;
                        }
                        let s = |sel: &str| -> String {
                            let r: Option<Retained<NSString>> = match sel {
                                "name" => msg_send![&*c, name],
                                "value" => msg_send![&*c, value],
                                "domain" => msg_send![&*c, domain],
                                _ => msg_send![&*c, path],
                            };
                            ns(r)
                        };
                        let secure: bool = msg_send![&*c, isSecure];
                        if n0te_core::webfiles::cookie_applies(&url, &s("domain"), &s("path"), secure) {
                            pairs.push((s("name"), s("value")));
                        }
                    }
                }
            }
            let _ = a.send(Ok(n0te_core::webfiles::cookie_header(pairs.iter().map(|(n, v)| (n.as_str(), v.as_str())))));
        });
        // SAFETY: the view's data store's cookie store, asked on the main thread.
        unsafe {
            let config: Retained<AnyObject> = msg_send![wk, configuration];
            let store: Retained<AnyObject> = msg_send![&*config, websiteDataStore];
            let jar: Retained<AnyObject> = msg_send![&*store, httpCookieStore];
            let _: () = msg_send![&*jar, getAllCookies: &*done];
        }
    }

    /// Whether the press just made was on a file field (core `webfiles::FILE_ASK_JS`): then the
    /// pane asks "Aus n0te" (pkg2 T).
    pub(super) fn file_poll(id: u64) {
        let Some(wk) = with(id, |v| v.wk.clone()) else { return };
        let done = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut AnyObject| {
            if result.is_null() {
                return;
            }
            // SAFETY: the script answers a string.
            let text: Option<Retained<NSString>> = unsafe { msg_send![&*result, description] };
            if let Some(a) = n0te_core::webfiles::file_ask(&ns(text)) {
                with(id, |v| {
                    *v.file_field.borrow_mut() = a.field.clone();
                    lock(&v.shared).file_ask = Some((a.accept.clone(), a.multiple));
                });
                wake();
            }
        });
        // SAFETY: evaluateJavaScript:completionHandler: on the main thread.
        unsafe {
            let _: () = msg_send![&*wk, evaluateJavaScript: &*NSString::from_str(n0te_core::webfiles::FILE_ASK_JS), completionHandler: &*done];
        }
    }

    /// A page that just loaded: a PDF by its address, else by what the page says it is.
    pub(super) fn pdf_shown(id: u64, wk: &AnyObject, url: &str) {
        if !webshare::is_web(url) {
            return;
        }
        if n0te_core::webnotes::is_pdf(url, "", "") {
            outside(id, Outside::pdf(url.to_string()));
            return;
        }
        let url = url.to_string();
        let done = block2::RcBlock::new(move |result: *mut AnyObject, _error: *mut AnyObject| {
            if result.is_null() {
                return;
            }
            // SAFETY: document.contentType: an NSString.
            let kind: Option<Retained<NSString>> = unsafe { msg_send![&*result, description] };
            if ns(kind).eq_ignore_ascii_case("application/pdf") {
                outside(id, Outside::pdf(url.clone()));
            }
        });
        // SAFETY: evaluateJavaScript:completionHandler: on the main thread.
        unsafe {
            let _: () = msg_send![wk, evaluateJavaScript: &*NSString::from_str("document.contentType"), completionHandler: &*done];
        }
    }
}

fn outside(id: u64, o: Outside) {
    with(id, |v| lock(&v.shared).outside.push(o));
    wake();
}

/// A tapped link asked for a new window: a new tab of the pane.
fn new_tab(id: u64, url: String) {
    with(id, |v| super::new_tab(&v.shared, url));
}

// --- pkg2 K: the blocker -----------------------------------------------------------------------------

/// The blocker changed (web/block.rs): every page applies it again (on the main thread).
pub(super) fn block_changed() {
    match MainThreadMarker::new() {
        Some(_) => block::changed(),
        None => dispatch2::DispatchQueue::main().exec_async(block::changed),
    }
}

/// The blocker in WKWebView (web/block.rs): the lists as WebKit's content rule lists (compiled
/// once by WebKit into its store, looked up by name the next time), added to each page's user
/// content controller for its address (none where the blocker is off); the CSS that hides what
/// isn't blocked goes into each document when it is there. No count: WebKit doesn't say what it
/// blocked.
mod block {
    use super::*;
    use crate::web::block::WebKitRules;
    use std::sync::Arc;

    enum List {
        Compiling,
        Ready(Retained<AnyObject>),
        Failed,
    }

    #[derive(Default)]
    struct Applied {
        version: u64,
        host: String,
        lists: Vec<Retained<AnyObject>>,
    }

    thread_local! {
        static LISTS: RefCell<HashMap<String, List>> = RefCell::new(HashMap::new());
        static APPLIED: RefCell<HashMap<u64, Applied>> = RefCell::new(HashMap::new());
    }

    fn host(url: &str) -> String {
        url.split_once("://").map_or("", |(_, r)| r).split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").to_lowercase()
    }

    fn controller(wk: &AnyObject) -> Option<Retained<AnyObject>> {
        // SAFETY: WKWebView's configuration and its user content controller, main thread.
        unsafe {
            let config: Option<Retained<AnyObject>> = msg_send![wk, configuration];
            config.and_then(|c| msg_send![&*c, userContentController])
        }
    }

    /// The rule lists of page `id` for `url` (the same version and host again: nothing, unless
    /// `force`).
    pub(super) fn apply(id: u64, wk: &AnyObject, url: &str, force: bool) {
        let active = crate::web::block::active();
        let version = active.as_ref().map_or(0, |a| a.version);
        let host = host(url);
        let old = APPLIED.with(|m| m.borrow_mut().remove(&id)).unwrap_or_default();
        if !force && old.version == version && old.host == host {
            APPLIED.with(|m| m.borrow_mut().insert(id, old));
            return;
        }
        let Some(ucc) = controller(wk) else { return };
        let mut now = Applied { version, host, lists: Vec::new() };
        // SAFETY: WKUserContentController's documented selectors on the main thread.
        unsafe {
            for l in &old.lists {
                let _: () = msg_send![&*ucc, removeContentRuleList: &**l];
            }
            if let Some(a) = active.as_ref().filter(|_| webshare::is_web(url)) {
                for r in a.rules_for(url) {
                    let ready = LISTS.with(|m| m.borrow().get(&r.id).map(|l| match l {
                        List::Ready(l) => Some(l.clone()),
                        _ => None,
                    }));
                    match ready {
                        Some(Some(l)) => {
                            let _: () = msg_send![&*ucc, addContentRuleList: &*l];
                            now.lists.push(l);
                        }
                        Some(None) => {}
                        None => compile(r),
                    }
                }
            }
        }
        APPLIED.with(|m| m.borrow_mut().insert(id, now));
    }

    pub(super) fn forget(id: u64) {
        APPLIED.with(|m| m.borrow_mut().remove(&id));
    }

    /// The blocker changed (or a rule list is ready): every page anew, the CSS into it now.
    pub(super) fn changed() {
        let pages: Vec<(u64, Retained<AnyObject>)> = VIEWS.with(|m| m.borrow().iter().map(|(k, v)| (*k, v.wk.clone())).collect());
        for (id, wk) in pages {
            let url = address(&wk);
            apply(id, &wk, &url, true);
            cosmetic(&wk);
        }
    }

    fn address(wk: &AnyObject) -> String {
        // SAFETY: WKWebView's URL on the main thread.
        let u: Option<Retained<NSURL>> = unsafe { msg_send![wk, URL] };
        ns(u.and_then(|u| u.absoluteString()))
    }

    /// The CSS that hides what the blocker hides on the page shown, into its document.
    pub(super) fn cosmetic(wk: &AnyObject) {
        let Some(a) = crate::web::block::active() else { return };
        let js = a.cosmetic_script(&address(wk));
        if !js.is_empty() {
            run(wk, &js);
        }
    }

    /// A rule list from WebKit's store, else compiled into it; the pages get it when it's ready.
    fn compile(r: Arc<WebKitRules>) {
        LISTS.with(|m| m.borrow_mut().insert(r.id.clone(), List::Compiling));
        let Some(class) = AnyClass::get(c"WKContentRuleListStore") else {
            LISTS.with(|m| m.borrow_mut().insert(r.id.clone(), List::Failed));
            return;
        };
        // SAFETY: WKContentRuleListStore's documented class method, main thread.
        let store: Option<Retained<AnyObject>> = unsafe { msg_send![class, defaultStore] };
        let Some(store) = store else { return };
        let name = NSString::from_str(&r.id);
        let looked = {
            let r = r.clone();
            let store = store.clone();
            block2::RcBlock::new(move |list: *mut AnyObject, _error: *mut AnyObject| {
                // SAFETY: the list WebKit hands over (retained here), or nil.
                if let Some(l) = unsafe { Retained::retain(list) } {
                    ready(&r.id, Some(l));
                    return;
                }
                let r2 = r.clone();
                let store2 = store.clone();
                let done = block2::RcBlock::new(move |list: *mut AnyObject, _error: *mut AnyObject| {
                    // SAFETY: as above.
                    let list = unsafe { Retained::retain(list) };
                    let compiled = list.is_some();
                    ready(&r2.id, list);
                    // New rules compiled: the older ones go from the store.
                    if compiled {
                        tidy(&store2);
                    }
                });
                // SAFETY: compileContentRuleListForIdentifier:encodedContentRuleList:completionHandler:.
                unsafe {
                    let _: () = msg_send![&*store, compileContentRuleListForIdentifier: &*NSString::from_str(&r.id), encodedContentRuleList: &*NSString::from_str(&r.take_json()), completionHandler: &*done];
                }
            })
        };
        // SAFETY: lookUpContentRuleListForIdentifier:completionHandler: (answers on the main thread).
        unsafe {
            let _: () = msg_send![&*store, lookUpContentRuleListForIdentifier: &*name, completionHandler: &*looked];
        }
    }

    /// WebKit's store keeps only the rules worth keeping (core's current ones, the built-in ones).
    fn tidy(store: &Retained<AnyObject>) {
        let Some(keep) = crate::web::block::active().and_then(|a| a.rules_to_keep()) else { return };
        let target = store.clone();
        let got = block2::RcBlock::new(move |ids: *mut AnyObject| {
            // SAFETY: an NSArray of NSStrings WebKit hands over (or nil), alive during the call.
            let Some(arr) = (unsafe { ids.as_ref() }) else { return };
            let n: usize = unsafe { msg_send![arr, count] };
            for i in 0..n {
                let item: *mut AnyObject = unsafe { msg_send![arr, objectAtIndex: i] };
                let Some(id) = (unsafe { item.as_ref() }).and_then(|o| o.downcast_ref::<NSString>()).map(|s| s.to_string()) else { continue };
                if id.starts_with("n0te-") && !keep.contains(&id) {
                    let done = block2::RcBlock::new(|_error: *mut AnyObject| {});
                    // SAFETY: removeContentRuleListForIdentifier:completionHandler: on the store.
                    unsafe {
                        let _: () = msg_send![&*target, removeContentRuleListForIdentifier: &*NSString::from_str(&id), completionHandler: &*done];
                    }
                }
            }
        });
        // SAFETY: getAvailableContentRuleListIdentifiers: on the store (answers on the main thread).
        unsafe {
            let _: () = msg_send![&*store, getAvailableContentRuleListIdentifiers: &*got];
        }
    }

    fn ready(id: &str, list: Option<Retained<AnyObject>>) {
        let ok = list.is_some();
        LISTS.with(|m| m.borrow_mut().insert(id.to_string(), list.map_or(List::Failed, List::Ready)));
        if ok {
            changed();
        }
    }
}

// --- the delegate: which links stay -----------------------------------------------------------------

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "N0teWebDelegate"]
    #[ivars = u64]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    impl Delegate {
        /// WKNavigationDelegate: web pages stay, mail / phone / maps / store links the person
        /// tapped go to the system, the rest is dropped.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, wv: &AnyObject, action: &AnyObject, handler: &block2::DynBlock<dyn Fn(isize)>) {
            // SAFETY: the navigation action's documented properties.
            let (uri, tapped) = unsafe {
                let req: Option<Retained<AnyObject>> = msg_send![action, request];
                let url: Option<Retained<NSURL>> = req.and_then(|r| msg_send![&*r, URL]);
                // WKNavigationTypeLinkActivated = 0.
                let kind: isize = msg_send![action, navigationType];
                (ns(url.and_then(|u| u.absoluteString())), kind == 0)
            };
            if webshare::is_web(&uri) || webshare::page_internal(&uri) {
                // The blocker's rules for the page's new address, before it loads (pkg2 K).
                // SAFETY: the action's target frame (nil for a new window).
                let main = unsafe {
                    let frame: Option<Retained<AnyObject>> = msg_send![action, targetFrame];
                    frame.is_none_or(|f| msg_send![&*f, isMainFrame])
                };
                if main && webshare::is_web(&uri) {
                    block::apply(*self.ivars(), wv, &uri, false);
                }
                handler.call((1,));
                return;
            }
            handler.call((0,));
            if webshare::goes_outside(&uri) && tapped {
                outside(*self.ivars(), Outside::link(uri));
            }
        }

        /// WKNavigationDelegate: the page's document is there (and later complete): the CSS
        /// that hides what the blocker hides goes in (pkg2 K).
        #[unsafe(method(webView:didCommitNavigation:))]
        fn committed(&self, wv: &AnyObject, _navigation: *mut AnyObject) {
            block::cosmetic(wv);
            with(*self.ivars(), |v| lock(&v.shared).loads += 1);
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, wv: &AnyObject, _navigation: *mut AnyObject) {
            block::cosmetic(wv);
        }

        /// WKUIDelegate: no second window; a tapped link's opens as a new tab of the pane, a
        /// page's own here.
        #[unsafe(method(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(&self, wv: &AnyObject, _config: &AnyObject, action: &AnyObject, _features: &AnyObject) -> *mut AnyObject {
            // SAFETY: as above; loading into the same web view.
            unsafe {
                let req: Option<Retained<AnyObject>> = msg_send![action, request];
                let url: Option<Retained<NSURL>> = req.and_then(|r| msg_send![&*r, URL]);
                let uri = ns(url.and_then(|u| u.absoluteString()));
                // WKNavigationTypeLinkActivated (0): a tap on a link.
                let kind: isize = msg_send![action, navigationType];
                if webshare::is_web(&uri) && kind == 0 {
                    new_tab(*self.ivars(), uri);
                } else if webshare::is_web(&uri) {
                    load(wv, &uri);
                }
            }
            std::ptr::null_mut()
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, id: u64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(id);
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}
