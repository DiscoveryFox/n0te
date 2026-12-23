//! Windows: WebView2 (part of Windows 10 and 11; webview2-com links Microsoft's static loader, so
//! no DLL ships with n0te). Each page lives in a window of its own far off screen (never shown
//! on a monitor, never activated, not in the taskbar) on a thread of its own ("n0te-web", a COM
//! apartment with its own message loop); everything WebView2 is called there.
//!
//! - Pictures: the DevTools protocol's screencast (`Page.startScreencast`): JPEGs only when the
//!   page changed, the next one after the last is acknowledged (no queue builds up), every
//!   compositor frame (up to 60 a second). The browser's occlusion and background throttling
//!   are off, so the page draws although no one sees its window. Where the screencast gives no
//!   pictures the page is photographed instead (`Page.captureScreenshot`): five times a second
//!   for two seconds after the page was touched, else once a second; a page whose screencast
//!   works is never photographed (two sources of slightly different pictures flickered).
//! - Input: `Input.dispatchMouseEvent` / `dispatchKeyEvent` / `insertText`: real (trusted) input
//!   for the page; focus is emulated, the window never takes the keyboard from n0te.
//! - Links: `NavigationStarting` keeps web pages, hands mail / phone / maps / store links the
//!   person clicked to the system and drops the rest; a new window a click asked for (Ctrl +
//!   click, the middle button, target=_blank) is a new tab of the pane, a page's own opens in
//!   the same view; downloads go to the browser; no context menus, dev tools, script dialogs or
//!   permissions. (Chromium drops input to a page that hasn't painted yet.)
//!
//! Only type-checked on Linux (scripts/wincheck.sh): untested on a real Windows.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CallDevToolsProtocolMethodCompletedHandler, ClearBrowsingDataCompletedHandler, ContentLoadingEventHandler, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
    DocumentTitleChangedEventHandler, DownloadStartingEventHandler, ExecuteScriptCompletedHandler, HistoryChangedEventHandler, LaunchingExternalUriSchemeEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, PermissionRequestedEventHandler, SourceChangedEventHandler, WebResourceRequestedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{E_POINTER, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics, HWND_MESSAGE, KillTimer, MSG, PostMessageW, RegisterClassW, SM_CXVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOZORDER, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w};

use n0te_core::webshare::{self, Button, Key, Mods, Phase, WebInput};

use super::{Answer, Command, Engine, Frame, MAX_BACKLOG, Options, Outside, Shared, lock, wake};
use crate::i18n::{tr, trf};

/// Where a page window is: right of all monitors with room to spare, recomputed whenever it is
/// placed (not at -32000: Windows parks minimised windows there, and Chromium may take a window
/// there for a minimised one that needn't draw).
fn parking() -> (i32, i32) {
    // SAFETY: plain queries.
    let (x, y, w) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN)) };
    parked(x, y, w)
}

/// [`parking`] for a virtual screen at (`x`, `y`), `w` wide.
fn parked(x: i32, y: i32, w: i32) -> (i32, i32) {
    (x.saturating_add(w.max(0)).saturating_add(200), y)
}

/// Without screencast pictures the page is photographed instead (`Page.captureScreenshot`):
/// while it was touched in the last [`BUSY`] this often (the first this long after the touch),
/// else every [`SHOT_IDLE`].
const SHOT_BUSY: Duration = Duration::from_millis(200);
const SHOT_IDLE: Duration = Duration::from_secs(1);
const BUSY: Duration = Duration::from_secs(2);
/// Chromium drops a screencast picture while others are still unanswered and sends the next one
/// only when the page changes again: the last change of all can stay unseen (half a stroke).
/// Once the page has been quiet this long, its screencast starts anew and sends what is there.
const SETTLES: Duration = Duration::from_millis(200);
/// Between two such starts for changes the page makes by itself (a blinking caret).
const SETTLE_IDLE: Duration = Duration::from_secs(2);
/// The page's timer (a photo when due).
const TICK_MS: u32 = 100;
/// The browser's switches: draw although the window is hidden from sight; (pkg2 V) videos may
/// start without a click in the page (the video player starts and steers them by script; every
/// view of the profile shares the switches).
const ARGS: &str = "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling --autoplay-policy=no-user-gesture-required";
const WM_JOBS: u32 = WM_APP + 0x4e;
/// At most this many inputs of a page are with WebView2 and unanswered; the rest wait here,
/// at most [`MAX_BACKLOG`] of them.
const IN_FLIGHT: u32 = 32;
/// Unanswered this long, WebView2 won't answer any more (a page that went away): sent on.
const STUCK: Duration = Duration::from_secs(2);

enum Job {
    Open { id: u64, url: String, data_dir: Option<PathBuf>, width: u32, height: u32, scale: f32, shared: Shared, private: bool },
    Do(u64, Command),
    /// What pages kept in a folder goes (cookies, logins, storage, the cache).
    Clear(PathBuf),
    /// The blocker changed: every page applies it again (pkg2 K).
    Block,
}

struct Thread {
    tx: Mutex<mpsc::Sender<Job>>,
    /// The thread's message window (a raw HWND: woken with WM_JOBS).
    pump: isize,
}

static THREAD: OnceLock<Result<Thread, String>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static JOBS: RefCell<Option<mpsc::Receiver<Job>>> = const { RefCell::new(None) };
    static VIEWS: RefCell<HashMap<u64, Rc<View>>> = RefCell::new(HashMap::new());
}

fn thread() -> Result<&'static Thread, String> {
    THREAD
        .get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            let (ready_tx, ready_rx) = mpsc::channel::<Result<isize, String>>();
            std::thread::Builder::new().name("n0te-web".into()).spawn(move || run(rx, ready_tx)).map_err(|e| e.to_string())?;
            match ready_rx.recv_timeout(Duration::from_secs(10)) {
                Ok(Ok(pump)) => Ok(Thread { tx: Mutex::new(tx), pump }),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(tr("WebView2 startet nicht").to_string()),
            }
        })
        .as_ref()
        .map_err(|e| e.clone())
}

fn instance() -> Option<HINSTANCE> {
    // SAFETY: the module handle of the program itself.
    unsafe { GetModuleHandleW(None) }.ok().map(|h| HINSTANCE(h.0))
}

fn run(rx: mpsc::Receiver<Job>, ready: mpsc::Sender<Result<isize, String>>) {
    // SAFETY: this thread's own COM apartment, window class and message loop.
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            let _ = ready.send(Err(tr("WebView2 startet nicht").to_string()));
            return;
        }
        let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance().unwrap_or_default(), lpszClassName: w!("n0te-web"), ..Default::default() };
        RegisterClassW(&class);
        let Ok(pump) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("n0te-web"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, instance(), None) else {
            let _ = ready.send(Err(tr("WebView2 startet nicht").to_string()));
            return;
        };
        JOBS.with(|j| *j.borrow_mut() = Some(rx));
        let _ = ready.send(Ok(pump.0 as isize));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_JOBS {
        drain(hwnd);
        return LRESULT(0);
    }
    // A page's second-a-time timer (its number is the timer's): a photo when the screencast is quiet.
    if msg == WM_TIMER {
        pump(wp.0 as u64);
        shot(wp.0 as u64);
        settle(wp.0 as u64);
        return LRESULT(0);
    }
    // SAFETY: the default handling of a window of ours.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// A WM_JOBS is on its way. Never more than one: Windows keeps 10 000 messages per thread and
/// drops the rest, WebView2's own wake-ups among them. A flood of input with a message each lost
/// one of those now and then, and no page answered or drew any more.
static WOKEN: AtomicBool = AtomicBool::new(false);
/// So many jobs a wake-up, then WebView2's messages get their turn.
const JOBS_AT_ONCE: usize = 256;

fn send(job: Job) {
    let Ok(t) = thread() else { return };
    if t.tx.lock().unwrap_or_else(|p| p.into_inner()).send(job).is_ok() {
        wake_thread(HWND(t.pump as *mut _));
    }
}

fn wake_thread(pump: HWND) {
    if !WOKEN.swap(true, Ordering::SeqCst) {
        // SAFETY: posting to the thread's message window (alive as long as the process).
        if unsafe { PostMessageW(Some(pump), WM_JOBS, WPARAM(0), LPARAM(0)) }.is_err() {
            WOKEN.store(false, Ordering::SeqCst);
        }
    }
}

fn drain(pump: HWND) {
    // Before the first job is taken: one sent from here on wakes the thread again.
    WOKEN.store(false, Ordering::SeqCst);
    for n in 0.. {
        if n == JOBS_AT_ONCE {
            wake_thread(pump);
            break;
        }
        let job = JOBS.with(|j| j.borrow().as_ref().and_then(|rx| rx.try_recv().ok()));
        let Some(job) = job else { break };
        match job {
            Job::Open { id, url, data_dir, width, height, scale, shared, private } => create(id, url, data_dir, width, height, scale, shared, private),
            Job::Do(id, c) => command(id, c),
            Job::Clear(dir) => clear_here(dir),
            Job::Block => block::changed(),
        }
    }
}

/// The blocker changed (web/block.rs): the pages apply it again (only once pages run here).
pub(super) fn block_changed() {
    if matches!(THREAD.get(), Some(Ok(_))) {
        send(Job::Block);
    }
}

/// "Cookies & Anmeldungen löschen" for the pages that keep their data in `dir`: through an open
/// page's profile (all pages share it), else from the disk.
pub(super) fn clear(dir: PathBuf) {
    if matches!(THREAD.get(), Some(Ok(_))) {
        send(Job::Clear(dir));
    } else {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn clear_here(dir: PathBuf) {
    // A page open on this folder clears its profile (WebView2 holds the files); none: the folder goes.
    let web = VIEWS.with(|m| m.borrow().values().filter(|v| v.folder == dir).find_map(|v| web_of(v)));
    let cleared = web.is_some_and(|web| {
        // SAFETY: WebView2's calls on its thread.
        unsafe {
            web.cast::<ICoreWebView2_13>()
                .and_then(|w| w.Profile())
                .and_then(|p| p.cast::<ICoreWebView2Profile2>())
                .and_then(|p| p.ClearBrowsingDataAll(&ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())))))
                .is_ok()
        }
    });
    if !cleared {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Opens a page (the engine of a [`super::WebView`]).
pub(super) fn open(url: &str, opts: &Options, shared: Shared) -> Result<Box<dyn Engine>, String> {
    // Is WebView2 there at all?
    let mut version = PWSTR::null();
    // SAFETY: the loader's query; the string it gives is ours to free.
    let there = unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) }.is_ok() && !version.is_null();
    if !version.is_null() {
        let _ = take_pwstr(version);
    }
    if !there {
        return Err(tr("WebView2 fehlt (Microsoft Edge WebView2 Runtime installieren)").to_string());
    }
    thread()?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    send(Job::Open { id, url: url.to_string(), data_dir: opts.data_dir.clone(), width: opts.width.max(16), height: opts.height.max(16), scale: opts.scale, shared, private: opts.private });
    Ok(Box::new(Win { id }))
}

struct Win {
    id: u64,
}

impl Engine for Win {
    fn send(&self, c: Command) {
        send(Job::Do(self.id, c));
    }
}

// --- one page (on the web thread) -------------------------------------------------------------------

struct View {
    host: HWND,
    shared: Shared,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    web: RefCell<Option<ICoreWebView2>>,
    /// What was asked before the page was ready.
    waiting: RefCell<Vec<Command>>,
    /// The visible area (page px) and px per page px.
    size: Cell<(u32, u32)>,
    scale: Cell<f32>,
    seq: Cell<u64>,
    /// The mouse button held, and the last press (when, where, how many in a row, which button).
    held: Cell<Option<Button>>,
    clicks: Cell<(Instant, f32, f32, u32, Button)>,
    /// When the screencast last gave a picture; a photo is on its way; the last photo's
    /// fingerprint (an unchanged one isn't a new picture) and when it was asked for; when the
    /// page was last touched (input, a new size, an address); what the log was told already.
    screencast_at: Cell<Option<Instant>>,
    shooting: Cell<bool>,
    last_shot: Cell<u64>,
    shot_at: Cell<Option<Instant>>,
    poked: Cell<Instant>,
    /// When the screencast last started anew to show how things ended, and whether its first
    /// picture is still to come (that one isn't a change).
    settled_at: Cell<Option<Instant>>,
    settling: Cell<bool>,
    /// When the page last changed by its pictures (those of a new start aside).
    changed_at: Cell<Option<Instant>>,
    told: Cell<u8>,
    /// The page's zoom (1.0: 100 %): input comes in pane px, DevTools takes it in CSS px.
    zoom: Cell<f32>,
    /// Where its cookies and logins are kept (its environment's user data folder).
    folder: PathBuf,
    /// The page's file field that asked for a file (pkg2 T; its DevTools node, 0: none).
    chooser: Cell<i64>,
    /// Inputs waiting for the page, how many it has unanswered, and since when the last.
    inputs: RefCell<VecDeque<WebInput>>,
    in_flight: Cell<u32>,
    sent_at: Cell<Instant>,
}

fn view(id: u64) -> Option<Rc<View>> {
    VIEWS.with(|v| v.borrow().get(&id).cloned())
}

fn web_of(v: &View) -> Option<ICoreWebView2> {
    v.web.borrow().clone()
}

/// The system's px per page px (100 % = 1).
fn system_scale() -> f32 {
    // SAFETY: a plain query.
    (unsafe { GetDpiForSystem() } as f32 / 96.0).max(1.0)
}

fn px(size: (u32, u32), scale: f32) -> (i32, i32) {
    ((size.0 as f32 * scale).round() as i32, (size.1 as f32 * scale).round() as i32)
}

fn failed(id: u64, why: String) {
    if let Some(v) = view(id) {
        lock(&v.shared).failed = Some(why);
        wake();
    }
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn create(id: u64, url: String, data_dir: Option<PathBuf>, width: u32, height: u32, scale: f32, shared: Shared, private: bool) {
    let scale = if scale > 0.0 { scale } else { system_scale() };
    let (pw, ph) = px((width, height), scale);
    let (x, y) = parking();
    // SAFETY: a window of our class on this thread, shown without taking the focus; the timer
    // (on the thread's message window, numbered as the page) ends with the page.
    let host = unsafe {
        let Ok(host) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("n0te-web"), w!("n0te web"), WS_POPUP, x, y, pw, ph, None, None, instance(), None) else {
            lock(&shared).failed = Some(tr("WebView2 startet nicht").to_string());
            wake();
            return;
        };
        let _ = ShowWindow(host, SW_SHOWNOACTIVATE);
        if let Ok(t) = thread() {
            SetTimer(Some(HWND(t.pump as *mut _)), id as usize, TICK_MS, None);
        }
        host
    };
    let folder = data_dir.unwrap_or_else(|| std::env::temp_dir().join(format!("n0te-web-{}", std::process::id())));
    let v = View {
        host,
        shared,
        controller: RefCell::new(None),
        web: RefCell::new(None),
        waiting: RefCell::new(Vec::new()),
        size: Cell::new((width, height)),
        scale: Cell::new(scale),
        seq: Cell::new(0),
        held: Cell::new(None),
        clicks: Cell::new((Instant::now() - Duration::from_secs(5), 0.0, 0.0, 0, Button::None)),
        screencast_at: Cell::new(None),
        shooting: Cell::new(false),
        last_shot: Cell::new(0),
        shot_at: Cell::new(None),
        poked: Cell::new(Instant::now()),
        settled_at: Cell::new(None),
        settling: Cell::new(false),
        changed_at: Cell::new(None),
        told: Cell::new(0),
        zoom: Cell::new(1.0),
        folder: folder.clone(),
        chooser: Cell::new(0),
        inputs: RefCell::new(VecDeque::new()),
        in_flight: Cell::new(0),
        sent_at: Cell::new(Instant::now()),
    };
    VIEWS.with(|m| m.borrow_mut().insert(id, Rc::new(v)));
    let options = CoreWebView2EnvironmentOptions::default();
    // SAFETY: the options object is ours until it is handed over below.
    unsafe { options.set_additional_browser_arguments(ARGS.to_string()) };
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let folder = HSTRING::from(folder.as_path());
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
        let env = match (hr, env) {
            (Ok(()), Some(env)) => env,
            (Err(e), _) => {
                failed(id, trf("WebView2: {}", &[&e.message()]));
                return Ok(());
            }
            _ => return Err(windows::core::Error::from(E_POINTER)),
        };
        let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, controller| {
            match (hr, controller) {
                (Ok(()), Some(c)) => {
                    if let Err(e) = ready(id, c, &url) {
                        failed(id, trf("WebView2: {}", &[&e.message()]));
                    }
                }
                (Err(e), _) => failed(id, trf("WebView2: {}", &[&e.message()])),
                _ => failed(id, tr("WebView2 startet nicht").to_string()),
            }
            Ok(())
        }));
        // A private tab (pkg2 T): WebView2's InPrivate profile (nothing kept once it closes).
        let made = match env.cast::<ICoreWebView2Environment10>() {
            // SAFETY: the environment's own calls, on its thread.
            Ok(env10) if private => unsafe { env10.CreateCoreWebView2ControllerOptions().and_then(|o| o.SetIsInPrivateModeEnabled(true).map(|_| o)).and_then(|o| env10.CreateCoreWebView2ControllerWithOptions(host, &o, &done)) },
            // (A WebView2 too old for InPrivate: no private tab rather than one that keeps things.)
            Err(e) if private => Err(e),
            // SAFETY: the environment's own call, on its thread.
            _ => unsafe { env.CreateCoreWebView2Controller(host, &done) },
        };
        if let Err(e) = made {
            failed(id, trf("WebView2: {}", &[&e.message()]));
        }
        Ok(())
    }));
    // SAFETY: the loader's call, on this STA thread.
    if let Err(e) = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, &options, &handler) } {
        failed(id, trf("WebView2: {}", &[&e.message()]));
    }
}

fn ready(id: u64, c: ICoreWebView2Controller, url: &str) -> windows::core::Result<()> {
    let Some(v) = view(id) else {
        // Closed while it was being made.
        // SAFETY: the controller's own call.
        let _ = unsafe { c.Close() };
        return Ok(());
    };
    // SAFETY: WebView2's calls on its thread.
    unsafe {
        let web = c.CoreWebView2()?;
        if let Ok(c3) = c.cast::<ICoreWebView2Controller3>() {
            let _ = c3.SetShouldDetectMonitorScaleChanges(false);
            let _ = c3.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS);
            let _ = c3.SetRasterizationScale(v.scale.get() as f64);
        }
        let (pw, ph) = px(v.size.get(), v.scale.get());
        c.SetBounds(RECT { left: 0, top: 0, right: pw, bottom: ph })?;
        c.SetIsVisible(true)?;
        let s = web.Settings()?;
        let _ = s.SetAreDefaultContextMenusEnabled(false);
        let _ = s.SetAreDevToolsEnabled(false);
        let _ = s.SetIsStatusBarEnabled(false);
        let _ = s.SetAreDefaultScriptDialogsEnabled(false);
        let _ = s.SetAreHostObjectsAllowed(false);
        let _ = s.SetIsWebMessageEnabled(false);
        if let Ok(s3) = s.cast::<ICoreWebView2Settings3>() {
            let _ = s3.SetAreBrowserAcceleratorKeysEnabled(false);
        }
        events(id, &web)?;
        // The blocker: every request asked about, the CSS for the first page (pkg2 K).
        block::attach(id, &web);
        block::apply(id, &web, url, false);
        *v.web.borrow_mut() = Some(web.clone());
        *v.controller.borrow_mut() = Some(c);
        cdp(&web, "Page.enable", "{}");
        // A page's file field asks n0te, never opens a window of its own (pkg2 T, "Aus n0te").
        cdp(&web, "Page.setInterceptFileChooserDialog", r#"{"enabled":true}"#);
        cdp(&web, "Emulation.setFocusEmulationEnabled", r#"{"enabled":true}"#);
        screencast(&web);
        web.Navigate(&HSTRING::from(url))?;
    }
    for c in v.waiting.take() {
        command(id, c);
    }
    Ok(())
}

/// Calls a DevTools protocol method (its answer isn't needed).
fn cdp(web: &ICoreWebView2, method: &str, params: &str) {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    // SAFETY: WebView2's call on its thread.
    let _ = unsafe { web.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &done) };
}

fn screencast(web: &ICoreWebView2) {
    cdp(web, "Page.startScreencast", r#"{"format":"jpeg","quality":85,"everyNthFrame":1}"#);
}

fn take(get: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut p = PWSTR::null();
    if get(&mut p).is_ok() && !p.is_null() { take_pwstr(p) } else { String::new() }
}

fn outside(id: u64, o: Outside) {
    if let Some(v) = view(id) {
        lock(&v.shared).outside.push(o);
        wake();
    }
}

unsafe fn events(id: u64, web: &ICoreWebView2) -> windows::core::Result<()> {
    let mut token = 0i64;
    // SAFETY (whole function): WebView2's calls on its thread; handlers run there too.
    unsafe {
        web.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |wv, args| {
                let Some(args) = args else { return Ok(()) };
                let uri = take(|p| args.Uri(p));
                if webshare::is_web(&uri) || webshare::page_internal(&uri) {
                    progress(id, 0.1, true);
                    // The blocker for the new page, before it asks for anything (pkg2 K).
                    if let Some(wv) = wv {
                        block::navigating(id, &wv, &uri);
                    }
                    return Ok(());
                }
                args.SetCancel(true)?;
                let mut user = BOOL::default();
                let _ = args.IsUserInitiated(&mut user);
                if webshare::goes_outside(&uri) && user.as_bool() {
                    outside(id, Outside::link(uri));
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |wv, args| {
                let Some(args) = args else { return Ok(()) };
                // No second window: a click's opens as a new tab of the pane, a page's own (no
                // click) here.
                args.SetHandled(true)?;
                let uri = take(|p| args.Uri(p));
                let mut user = BOOL::default();
                let _ = args.IsUserInitiated(&mut user);
                if webshare::is_web(&uri) && user.as_bool() {
                    if let Some(v) = view(id) {
                        super::new_tab(&v.shared, uri);
                    }
                } else if let (true, Some(wv)) = (webshare::is_web(&uri), wv) {
                    wv.Navigate(&HSTRING::from(uri))?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |_, _| { refresh(id); Ok(()) })), &mut token)?;
        web.add_DocumentTitleChanged(&DocumentTitleChangedEventHandler::create(Box::new(move |_, _| { refresh(id); Ok(()) })), &mut token)?;
        web.add_HistoryChanged(&HistoryChangedEventHandler::create(Box::new(move |_, _| { refresh(id); Ok(()) })), &mut token)?;
        web.add_ContentLoading(
            &ContentLoadingEventHandler::create(Box::new(move |wv, _| {
                progress(id, 0.5, true);
                // (The CSS once more, should the document have come before it was registered.)
                if let Some(wv) = wv {
                    block::now(&wv);
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |wv, _| {
                progress(id, 1.0, false);
                refresh(id);
                if let Some(wv) = wv {
                    screencast(&wv);
                    notes_pdf_shown(id, &wv);
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                if let Some(a) = args {
                    a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        // A download: for the browser, on the owner's word (the pane decides, see `Outside`).
        if let Ok(w4) = web.cast::<ICoreWebView2_4>() {
            w4.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(a) = args else { return Ok(()) };
                    a.SetCancel(true)?;
                    let op = a.DownloadOperation()?;
                    let uri = take(|p| op.Uri(p));
                    // A PDF: into the notebook? (into.rs) Else for the browser.
                    let (mime, file) = (take(|p| op.MimeType(p)), take(|p| a.ResultFilePath(p)));
                    if webshare::is_web(&uri) && n0te_core::webnotes::is_pdf(&uri, &mime, &file) {
                        outside(id, Outside::pdf(uri));
                    } else if webshare::is_web(&uri) {
                        outside(id, Outside::download(uri));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        // mailto:, tel: … (no system dialog: n0te hands them on itself).
        if let Ok(w18) = web.cast::<ICoreWebView2_18>() {
            w18.add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                    let Some(a) = args else { return Ok(()) };
                    a.SetCancel(true)?;
                    let uri = take(|p| a.Uri(p));
                    let mut user = BOOL::default();
                    let _ = a.IsUserInitiated(&mut user);
                    if webshare::goes_outside(&uri) && user.as_bool() {
                        outside(id, Outside::link(uri));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        // pkg2 T: a file field asked for a file: what it accepts, then the pane asks the person.
        let chooser = web.GetDevToolsProtocolEventReceiver(w!("Page.fileChooserOpened"))?;
        chooser.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |wv, args| {
                let (Some(wv), Some(args)) = (wv, args) else { return Ok(()) };
                let v = serde_json::from_str::<serde_json::Value>(&take(|p| args.ParameterObjectAsJson(p))).unwrap_or_default();
                let (Some(node), multiple) = (v["backendNodeId"].as_i64(), v["mode"].as_str() == Some("selectMultiple")) else { return Ok(()) };
                file_asked(id, &wv, node, multiple);
                Ok(())
            })),
            &mut token,
        )?;
        let receiver = web.GetDevToolsProtocolEventReceiver(w!("Page.screencastFrame"))?;
        receiver.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |wv, args| {
                let (Some(wv), Some(args)) = (wv, args) else { return Ok(()) };
                let json = take(|p| args.ParameterObjectAsJson(p));
                frame(id, &wv, &json);
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}

/// A screencast frame: acknowledged (so the next comes), decoded, the page's new picture.
fn frame(id: u64, web: &ICoreWebView2, json: &str) {
    let v = serde_json::from_str::<serde_json::Value>(json).unwrap_or_default();
    // Acknowledged first, whatever comes of it: without the answer no next picture comes.
    let session = v["sessionId"].as_i64().unwrap_or(0);
    cdp(web, "Page.screencastFrameAck", &format!(r#"{{"sessionId":{session}}}"#));
    let Some(data) = v["data"].as_str() else { return };
    // The page's width in page px as this picture shows it (a picture from before a resize
    // keeps its own scale).
    let css_w = v["metadata"]["deviceWidth"].as_f64().filter(|w| *w > 0.0).map(|w| w as f32);
    if picture(id, data, false, css_w)
        && let Some(view) = view(id)
    {
        view.screencast_at.set(Some(Instant::now()));
        if !view.settling.replace(false) {
            view.changed_at.set(Some(Instant::now()));
        }
        tell(&view, 1, "n0te web (WebView2): pictures from the screencast");
    }
}

/// A picture of the page (base64 JPEG) as its newest frame; `shot`: a photo; one that
/// doesn't differ from the last picture isn't a new one, nor is one of a new start ([`settle`]); `css_w`: the page's width it shows (page px; None: the view's).
/// False when it wasn't one.
fn picture(id: u64, data: &str, shot: bool, css_w: Option<f32>) -> bool {
    let Some(view) = view(id) else { return false };
    let print = data.bytes().step_by(7).fold(0xcbf2_9ce4_8422_2325u64 ^ data.len() as u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let same = print == view.last_shot.replace(print) && lock(&view.shared).frame.is_some();
    if same && (shot || view.settling.get()) {
        return true;
    }
    let Some(bytes) = super::base64_decode(data) else { return false };
    let Ok(img) = ::image::load_from_memory_with_format(&bytes, ::image::ImageFormat::Jpeg).map(|i| i.to_rgba8()) else { return false };
    let (w, h) = img.dimensions();
    view.seq.set(view.seq.get() + 1);
    let width = css_w.unwrap_or(view.size.get().0.max(1) as f32);
    let f = Frame::new(view.seq.get(), w, h, w as f32 / width, img.into_raw());
    lock(&view.shared).frame = Some(f);
    wake();
    true
}

/// Once per page and kind, a line for the log (what a CI run of the web tests shows).
fn tell(v: &View, bit: u8, what: &str) {
    if v.told.get() & bit == 0 {
        v.told.set(v.told.get() | bit);
        eprintln!("{what}");
    }
}

/// The page's timer: a photo of it (`Page.captureScreenshot`, one at a time) when [`shot_due`]
/// says so (WebView2 may not draw a window no one sees for the screencast).
fn shot(id: u64) {
    let Some(v) = view(id) else { return };
    let Some(web) = web_of(&v) else { return };
    if v.shooting.get() || !shot_due(v.screencast_at.get(), v.poked.get(), v.shot_at.get(), Instant::now()) {
        return;
    }
    v.shooting.set(true);
    v.shot_at.set(Some(Instant::now()));
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
        let Some(v) = view(id) else { return Ok(()) };
        v.shooting.set(false);
        let data = serde_json::from_str::<serde_json::Value>(&json).ok().and_then(|j| j["data"].as_str().map(str::to_string));
        match (hr, data) {
            (Ok(()), Some(d)) if picture(id, &d, true, None) => tell(&v, 2, "n0te web (WebView2): no screencast picture, the page is photographed (Page.captureScreenshot)"),
            _ => tell(&v, 4, &format!("n0te web (WebView2): no picture of the page: {json}")),
        }
        Ok(())
    }));
    // SAFETY: WebView2's call on its thread.
    let _ = unsafe { web.CallDevToolsProtocolMethod(w!("Page.captureScreenshot"), w!(r#"{"format":"jpeg","quality":80}"#), &done) };
}

/// The page's timer: when it has come to rest since the last start, the screencast starts anew,
/// so that the picture shown is the last one ([`SETTLES`]).
fn settle(id: u64) {
    let Some(v) = view(id) else { return };
    let Some(web) = web_of(&v) else { return };
    let now = Instant::now();
    if v.screencast_at.get().is_none() || !settle_due(v.poked.get(), v.changed_at.get(), v.settled_at.get(), now) {
        return;
    }
    v.settled_at.set(Some(now));
    v.settling.set(true);
    cdp(&web, "Page.stopScreencast", "{}");
    screencast(&web);
}

/// Whether the screencast starts anew now: once for each time the page came to rest after a
/// touch (`poked`) or a change of its own (`changed`), the latter not more often than every
/// [`SETTLE_IDLE`]; `settled`: the last start.
fn settle_due(poked: Instant, changed: Option<Instant>, settled: Option<Instant>, now: Instant) -> bool {
    let last = changed.map_or(poked, |c| c.max(poked));
    if now.saturating_duration_since(last) < SETTLES {
        return false;
    }
    settled.is_none_or(|s| last >= s && (poked >= s || now.saturating_duration_since(s) >= SETTLE_IDLE))
}

/// Whether the page is photographed now: never once its screencast gave a picture (a photo now
/// and then between screencast pictures flickered: two slightly different sources); else every
/// [`SHOT_BUSY`] for [`BUSY`] after the page was touched (`poked`), every [`SHOT_IDLE`]
/// otherwise. `screencast`: its last picture; `shot`: the last photo asked for.
fn shot_due(screencast: Option<Instant>, poked: Instant, shot: Option<Instant>, now: Instant) -> bool {
    if screencast.is_some() {
        return false;
    }
    let since = now.saturating_duration_since(poked);
    let every = if since < BUSY { SHOT_BUSY } else { SHOT_IDLE };
    since >= SHOT_BUSY && shot.is_none_or(|s| now.saturating_duration_since(s) >= every)
}

fn progress(id: u64, p: f32, loading: bool) {
    let Some(v) = view(id) else { return };
    let mut s = lock(&v.shared);
    if s.loading != loading || (s.progress - p).abs() > 0.01 {
        s.finished += u64::from(s.loading && !loading);
        s.loading = loading;
        s.progress = p;
        drop(s);
        wake();
    }
}

/// Reads the page's address, title and history into the state.
fn refresh(id: u64) {
    let Some(v) = view(id) else { return };
    let Some(web) = web_of(&v) else { return };
    // SAFETY: WebView2's calls on its thread.
    let (url, title, back, forward) = unsafe {
        let mut b = BOOL::default();
        let _ = web.CanGoBack(&mut b);
        let mut f = BOOL::default();
        let _ = web.CanGoForward(&mut f);
        (take(|p| web.Source(p)), take(|p| web.DocumentTitle(p)), b.as_bool(), f.as_bool())
    };
    let mut s = lock(&v.shared);
    if !url.is_empty() {
        s.url = url;
    }
    s.title = if title.trim().is_empty() { s.url.clone() } else { title };
    s.can_back = back;
    s.can_forward = forward;
    drop(s);
    wake();
}

fn command(id: u64, c: Command) {
    let Some(v) = view(id) else { return };
    if let Command::Close = c {
        VIEWS.with(|m| m.borrow_mut().remove(&id));
        block::forget(id);
        let controller = v.controller.borrow_mut().take();
        // SAFETY: WebView2's and the window's own calls on this thread.
        unsafe {
            if let Ok(t) = thread() {
                let _ = KillTimer(Some(HWND(t.pump as *mut _)), id as usize);
            }
            if let Some(c) = controller {
                let _ = c.Close();
            }
            let _ = DestroyWindow(v.host);
        }
        return;
    }
    if !matches!(c, Command::Focus(_)) {
        v.poked.set(Instant::now());
    }
    if let Command::Resize(w, h, scale) = c {
        v.size.set((w, h));
        // The screencast doesn't always send the page again at its new size (seen on a build
        // runner: the old picture stayed): until it does, the page is photographed.
        v.screencast_at.set(None);
        if scale > 0.0 {
            v.scale.set(scale);
        }
        let (pw, ph) = px((w, h), v.scale.get());
        let controller = v.controller.borrow().clone();
        // SAFETY: as above.
        unsafe {
            let (x, y) = parking();
            let _ = SetWindowPos(v.host, None, x, y, pw, ph, SWP_NOACTIVATE | SWP_NOZORDER);
            if let Some(c) = controller {
                if let Ok(c3) = c.cast::<ICoreWebView2Controller3>() {
                    let _ = c3.SetRasterizationScale(v.scale.get() as f64);
                }
                let _ = c.SetBounds(RECT { left: 0, top: 0, right: pw, bottom: ph });
            }
        }
        return;
    }
    let Some(web) = web_of(&v) else {
        v.waiting.borrow_mut().push(c);
        return;
    };
    // SAFETY: WebView2's calls on its thread.
    unsafe {
        match c {
            Command::Navigate(url) => {
                let _ = web.Navigate(&HSTRING::from(url));
            }
            Command::Back => {
                let _ = web.GoBack();
            }
            Command::Forward => {
                let _ = web.GoForward();
            }
            Command::Reload => {
                let _ = web.Reload();
            }
            Command::Stop => {
                let _ = web.Stop();
            }
            // Focus stays emulated (on since the start): a guest may type while the pane hasn't the keyboard.
            Command::Focus(true) => cdp(&web, "Emulation.setFocusEmulationEnabled", r#"{"enabled":true}"#),
            Command::Focus(false) => {}
            Command::Input(i) => {
                super::note_backlog(push_input(&mut v.inputs.borrow_mut(), i));
                pump(id);
            }
            // (WebView2 has no world of its own for it here: the page's.)
            Command::Run(js) => {
                let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = web.ExecuteScript(&HSTRING::from(js), &done);
            }
            Command::Resize(..) | Command::Close => {}
            Command::Zoom(z) => {
                let z = z.clamp(0.25, 5.0);
                v.zoom.set(z);
                if let Some(c) = v.controller.borrow().clone() {
                    let _ = c.SetZoomFactor(z as f64);
                }
            }
            Command::Find(q, step) => find(id, &web, &q, step),
            // Pages with a dark look show it, the others are darkened (Chromium's auto dark mode).
            Command::Dark(on) => {
                if let Ok(p) = web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) {
                    let _ = p.SetPreferredColorScheme(if on { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK } else { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO });
                }
                cdp(&web, "Emulation.setAutoDarkModeOverride", if on { r#"{"enabled":true}"# } else { "{}" });
            }
            // WebView2 is a desktop browser already.
            Command::Desktop(_) => {}
            Command::Script(js, answer) => notes_script(&web, &js, answer),
            Command::Shot(answer) => notes_shot(&web, answer),
            Command::Cookies(url, answer) => notes_cookies(&web, &url, answer),
            // pkg2 T: the answer to the file field (nothing: the page just gets none).
            Command::Files(paths) => {
                let node = v.chooser.replace(0);
                let files: Vec<String> = paths.unwrap_or_default().iter().filter(|p| p.is_absolute() && p.is_file()).map(|p| p.to_string_lossy().into_owned()).collect();
                if node != 0 && !files.is_empty() {
                    cdp(&web, "DOM.setFileInputFiles", &serde_json::json!({ "files": files, "backendNodeId": node }).to_string());
                }
            }
            // pkg2 R: the reader page from text (its <base> makes addresses whole; at most 2 MB,
            // which core's reader page stays under).
            Command::Html(html, _base) => {
                let _ = web.NavigateToString(&HSTRING::from(html));
            }
            // Chromium speaks only after a gesture: the DevTools protocol's run as one.
            Command::Speak(js) => {
                let params = serde_json::json!({ "expression": js, "userGesture": true }).to_string();
                cdp(&web, "Runtime.evaluate", &params);
            }
        }
    }
}

/// A file field of page `id` asked (its DevTools node): what it accepts goes with the question.
fn file_asked(id: u64, web: &ICoreWebView2, node: i64, multiple: bool) {
    let Some(v) = view(id) else { return };
    v.chooser.set(node);
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
        let d = serde_json::from_str::<serde_json::Value>(&json).unwrap_or_default();
        let attrs: Vec<&str> = d["node"]["attributes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
        let accept = attrs.chunks(2).find(|kv| kv.first().is_some_and(|k| k.eq_ignore_ascii_case("accept"))).and_then(|kv| kv.get(1)).map_or(String::new(), |a| a.chars().take(500).collect());
        if let Some(v) = view(id) {
            lock(&v.shared).file_ask = Some((accept, multiple));
            wake();
        }
        Ok(())
    }));
    // SAFETY: WebView2's call on its thread.
    let _ = unsafe { web.CallDevToolsProtocolMethod(w!("DOM.describeNode"), &HSTRING::from(format!(r#"{{"backendNodeId":{node}}}"#)), &done) };
}

/// "Auf der Seite suchen" (web/mod.rs' script); the answer goes into the page's state.
fn find(id: u64, web: &ICoreWebView2, q: &str, step: i32) {
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |hr, result| {
        if hr.is_ok()
            && let Some(v) = view(id)
        {
            let answer = serde_json::from_str::<String>(&result).unwrap_or(result);
            super::found(&v.shared, &answer);
        }
        Ok(())
    }));
    // SAFETY: WebView2's call on its thread.
    let _ = unsafe { web.ExecuteScript(&HSTRING::from(super::find_script(q, step)), &done) };
}

// --- into the notes (into.rs): n0te's own scripts, fresh pictures, cookies, PDFs -----------------------

/// Runs one of n0te's own scripts in the page; its answer (JSON, as WebView2 gives it).
fn notes_script(web: &ICoreWebView2, js: &str, answer: Answer<String>) {
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |hr, result| {
        let _ = answer.send(hr.map(|_| result).map_err(|e| e.to_string()));
        Ok(())
    }));
    // SAFETY: WebView2's call on its thread (no answer comes when it fails: the asker gives up).
    let _ = unsafe { web.ExecuteScript(&HSTRING::from(js), &done) };
}

/// A fresh picture of what shows (`Page.captureScreenshot` as PNG: no JPEG blur where pages
/// are cut apart).
fn notes_shot(web: &ICoreWebView2, answer: Answer<(Vec<u8>, u32, u32)>) {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
        let picture = hr.map_err(|e| e.to_string()).and_then(|_| {
            let v = serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string())?;
            let bytes = v["data"].as_str().and_then(super::base64_decode).ok_or_else(|| "no picture".to_string())?;
            let img = ::image::load_from_memory_with_format(&bytes, ::image::ImageFormat::Png).map_err(|e| e.to_string())?.to_rgba8();
            let (w, h) = img.dimensions();
            Ok((img.into_raw(), w, h))
        });
        let _ = answer.send(picture);
        Ok(())
    }));
    // SAFETY: WebView2's call on its thread.
    let _ = unsafe { web.CallDevToolsProtocolMethod(w!("Page.captureScreenshot"), w!(r#"{"format":"png"}"#), &done) };
}

/// The page's cookies for `url` as a `Cookie` header (`Network.getCookies`).
fn notes_cookies(web: &ICoreWebView2, url: &str, answer: Answer<String>) {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
        let header = hr.map_err(|e| e.to_string()).map(|_| {
            let v = serde_json::from_str::<serde_json::Value>(&json).unwrap_or_default();
            let list = v["cookies"].as_array().cloned().unwrap_or_default();
            list.iter()
                .filter_map(|c| Some((c["name"].as_str()?.to_string(), c["value"].as_str()?.to_string())))
                .filter(|(n, v)| !n.is_empty() && !n.contains([';', '\r', '\n']) && !v.contains([';', '\r', '\n']))
                .map(|(n, v)| format!("{n}={v}"))
                .collect::<Vec<_>>()
                .join("; ")
        });
        let _ = answer.send(header);
        Ok(())
    }));
    let params = serde_json::json!({ "urls": [url] }).to_string();
    // SAFETY: WebView2's call on its thread.
    let _ = unsafe { web.CallDevToolsProtocolMethod(w!("Network.getCookies"), &HSTRING::from(params), &done) };
}

/// After a page loaded: WebView2 shows a PDF in its own viewer; is this one? Then the pane asks
/// whether it goes into the notebook (it stays on show meanwhile).
fn notes_pdf_shown(id: u64, web: &ICoreWebView2) {
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |hr, result| {
        if hr.is_ok()
            && result.trim().trim_matches('"').eq_ignore_ascii_case("application/pdf")
            && let Some(v) = view(id)
            && let Some(web) = web_of(&v)
        {
            let url = take(|p| unsafe { web.Source(p) });
            if webshare::is_web(&url) {
                outside(id, Outside::pdf(url));
            }
        }
        Ok(())
    }));
    // SAFETY: WebView2's call on its thread.
    let _ = unsafe { web.ExecuteScript(w!("document.contentType"), &done) };
}

/// CDP's modifier bits.
fn modifiers(m: Mods) -> u32 {
    u32::from(m.alt) | u32::from(m.ctrl) << 1 | u32::from(m.meta) << 2 | u32::from(m.shift) << 3
}

fn button_name(b: Button) -> &'static str {
    match b {
        Button::None => "none",
        Button::Left => "left",
        Button::Middle => "middle",
        Button::Right => "right",
    }
}

fn buttons_mask(b: Option<Button>) -> u32 {
    match b {
        Some(Button::Left) => 1,
        Some(Button::Right) => 2,
        Some(Button::Middle) => 4,
        _ => 0,
    }
}

/// What CDP calls a key: its name, code, Windows virtual key and the text it types (if any).
fn key_info(k: Key) -> (String, String, u32, Option<&'static str>) {
    let named = |n: &str, vk: u32, text: Option<&'static str>| (n.to_string(), n.to_string(), vk, text);
    match k {
        Key::Enter => named("Enter", 13, Some("\r")),
        Key::Tab => named("Tab", 9, None),
        Key::Backspace => named("Backspace", 8, None),
        Key::Delete => named("Delete", 46, None),
        Key::Escape => named("Escape", 27, None),
        Key::Left => named("ArrowLeft", 37, None),
        Key::Up => named("ArrowUp", 38, None),
        Key::Right => named("ArrowRight", 39, None),
        Key::Down => named("ArrowDown", 40, None),
        Key::Home => named("Home", 36, None),
        Key::End => named("End", 35, None),
        Key::PageUp => named("PageUp", 33, None),
        Key::PageDown => named("PageDown", 34, None),
        Key::Char(c) => {
            let up = c.to_ascii_uppercase();
            let code = if up.is_ascii_alphabetic() { format!("Key{up}") } else if up.is_ascii_digit() { format!("Digit{up}") } else { String::new() };
            (c.to_ascii_lowercase().to_string(), code, if up.is_ascii_alphanumeric() { up as u32 } else { 0 }, None)
        }
    }
}

/// Queues an input; when [`MAX_BACKLOG`] wait already (a guest's flood), the oldest waiting move
/// or scroll goes (the oldest input if there is none: moves never cost a click or a key). Returns
/// how many wait now.
fn push_input(q: &mut VecDeque<WebInput>, i: WebInput) -> usize {
    if q.len() >= MAX_BACKLOG {
        let motion = |i: &WebInput| matches!(i, WebInput::Wheel { .. } | WebInput::Pointer { phase: Phase::Move, .. });
        let oldest = q.iter().position(motion).unwrap_or(0);
        q.remove(oldest);
    }
    q.push_back(i);
    q.len()
}

/// Hands the waiting inputs to the page, [`IN_FLIGHT`] unanswered at a time.
fn pump(id: u64) {
    let Some(v) = view(id) else { return };
    let Some(web) = web_of(&v) else { return };
    if v.in_flight.get() >= IN_FLIGHT && v.sent_at.get().elapsed() > STUCK {
        v.in_flight.set(0);
    }
    while v.in_flight.get() < IN_FLIGHT {
        let next = v.inputs.borrow_mut().pop_front();
        let Some(i) = next else { break };
        input(id, &v, &web, i);
    }
}

/// An input by the DevTools protocol, counted until the page answers.
fn cdp_input(id: u64, v: &View, web: &ICoreWebView2, method: &str, params: &str) {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, _| {
        if let Some(v) = view(id) {
            v.in_flight.set(v.in_flight.get().saturating_sub(1));
        }
        pump(id);
        Ok(())
    }));
    // SAFETY: WebView2's call on its thread; it answers later, on this thread.
    if unsafe { web.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &done) }.is_ok() {
        v.in_flight.set(v.in_flight.get() + 1);
        v.sent_at.set(Instant::now());
    }
}

fn input(id: u64, v: &View, web: &ICoreWebView2, i: WebInput) {
    // Pane px to the page's CSS px (they differ while the page is zoomed).
    let z = v.zoom.get().max(0.25);
    match i {
        WebInput::Pointer { phase, x, y, button, mods } => {
            let (x, y) = (x / z, y / z);
            let m = modifiers(mods);
            let (kind, count, b) = match phase {
                Phase::Down => {
                    // Presses of one button close in time and place count up (a double click
                    // selects a word; a Ctrl + click and then a middle click are two single ones).
                    let (t, px, py, n, last) = v.clicks.get();
                    let n = if last == button && t.elapsed() < Duration::from_millis(500) && (px - x).abs() < 5.0 && (py - y).abs() < 5.0 { n + 1 } else { 1 };
                    v.clicks.set((Instant::now(), x, y, n, button));
                    v.held.set(Some(button));
                    ("mousePressed", n, button)
                }
                Phase::Up => {
                    v.held.set(None);
                    ("mouseReleased", v.clicks.get().3.max(1), button)
                }
                Phase::Move => ("mouseMoved", 0, v.held.get().unwrap_or(Button::None)),
            };
            // `buttons`: those held after the event, so none after a release (as Puppeteer and
            // Playwright send it; with the released one in, Blink makes pointerup a pointermove).
            let p = serde_json::json!({ "type": kind, "x": x, "y": y, "button": button_name(b), "buttons": buttons_mask(v.held.get()), "clickCount": count, "modifiers": m });
            cdp_input(id, v, web, "Input.dispatchMouseEvent", &p.to_string());
            if phase == Phase::Up {
                editable(id, web);
            }
        }
        WebInput::Wheel { x, y, dx, dy, mods } => {
            let p = serde_json::json!({ "type": "mouseWheel", "x": x / z, "y": y / z, "deltaX": dx, "deltaY": dy, "modifiers": modifiers(mods) });
            cdp_input(id, v, web, "Input.dispatchMouseEvent", &p.to_string());
        }
        WebInput::Key { key, down, mods } => {
            let (name, code, vk, text) = key_info(key);
            let kind = if !down {
                "keyUp"
            } else if text.is_some() {
                "keyDown"
            } else {
                "rawKeyDown"
            };
            let mut p = serde_json::json!({ "type": kind, "key": name, "code": code, "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk, "modifiers": modifiers(mods) });
            if let (true, Some(t)) = (down, text) {
                p["text"] = t.into();
            }
            cdp_input(id, v, web, "Input.dispatchKeyEvent", &p.to_string());
        }
        WebInput::Text(t) => cdp_input(id, v, web, "Input.insertText", &serde_json::json!({ "text": t }).to_string()),
    }
}

/// Asks the page whether its focus can take text (the on-screen keyboard may show then).
fn editable(id: u64, web: &ICoreWebView2) {
    const JS: &str = "(()=>{const a=document.activeElement;return !!a&&(a.isContentEditable||/^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName))})()";
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |hr, result| {
        if hr.is_ok()
            && let Some(v) = view(id)
        {
            let on = result.trim() == "true";
            let mut s = lock(&v.shared);
            if s.editable != on {
                s.editable = on;
                drop(s);
                wake();
            }
        }
        Ok(())
    }));
    // SAFETY: WebView2's call on its thread.
    let _ = unsafe { web.ExecuteScript(&HSTRING::from(JS), &done) };
}

// --- pkg2 K: the blocker -----------------------------------------------------------------------------

/// The blocker in WebView2 (web/block.rs): every request of a page is asked about
/// (`WebResourceRequested`); a blocked one gets an empty answer (403) and is counted for the page
/// ([`super::State::blocked`]). The CSS that hides what isn't blocked comes with every new
/// document of the page (`AddScriptToExecuteOnDocumentCreated`, replaced when the address
/// changes host) and once more when its content loads. The page itself is never blocked.
mod block {
    use super::*;

    /// What a page has of the blocker: the address it is going to (its main document's
    /// requests aren't blocked), the version and host its document script was made for, the
    /// script's id.
    #[derive(Default)]
    struct Applied {
        going: String,
        version: u64,
        host: String,
        script: Option<String>,
    }

    thread_local! {
        static APPLIED: RefCell<HashMap<u64, Applied>> = RefCell::new(HashMap::new());
    }

    fn host(url: &str) -> String {
        url.split_once("://").map_or("", |(_, r)| r).split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").to_lowercase()
    }

    /// The rules' name of a WebView2 request kind ("" for the page's own document: decided
    /// by the caller).
    pub(super) fn kind_of(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
        match ctx {
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "sub_frame",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "xmlhttprequest",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
            _ => "other",
        }
    }

    /// Every request of page `id` is asked about from now on.
    pub(super) fn attach(id: u64, web: &ICoreWebView2) {
        let mut token = 0i64;
        // SAFETY: WebView2's calls on its thread; the handler runs there too.
        unsafe {
            if web.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL).is_err() {
                return;
            }
            let _ = web.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |wv, args| {
                    let (Some(wv), Some(args)) = (wv, args) else { return Ok(()) };
                    let Some(a) = crate::web::block::active() else { return Ok(()) };
                    let Some(v) = view(id) else { return Ok(()) };
                    let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                    args.ResourceContext(&mut ctx)?;
                    let uri = take(|p| args.Request()?.Uri(p));
                    // The page itself (where it is going) is never blocked; other documents are frames.
                    let going = APPLIED.with(|m| m.borrow().get(&id).map(|a| a.going.clone()).unwrap_or_default());
                    let page = lock(&v.shared).url.clone();
                    if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && (uri == going || uri == page) {
                        return Ok(());
                    }
                    let page = if going.is_empty() { page } else { going };
                    if !a.blocks(&uri, &page, kind_of(ctx)) {
                        return Ok(());
                    }
                    let env = wv.cast::<ICoreWebView2_2>()?.Environment()?;
                    let empty = env.CreateWebResourceResponse(None::<&windows::Win32::System::Com::IStream>, 403, w!("Blocked"), w!(""))?;
                    args.SetResponse(&empty)?;
                    let mut s = lock(&v.shared);
                    s.blocked = Some(s.blocked.unwrap_or(0).saturating_add(1));
                    Ok(())
                })),
                &mut token,
            );
        }
        lock_count(id, Some(0));
    }

    fn lock_count(id: u64, n: Option<u32>) {
        if let Some(v) = view(id) {
            lock(&v.shared).blocked = n;
        }
    }

    /// Page `id` starts going to `url`: its count starts again, the CSS for the new address.
    pub(super) fn navigating(id: u64, web: &ICoreWebView2, url: &str) {
        APPLIED.with(|m| m.borrow_mut().entry(id).or_default().going = url.to_string());
        lock_count(id, Some(0));
        if let Some(v) = view(id) {
            lock(&v.shared).loads += 1;
        }
        apply(id, web, url, false);
    }

    /// The document script of page `id` for `url` (the same version and host again: nothing,
    /// unless `force`, which also puts the CSS into the document there now).
    pub(super) fn apply(id: u64, web: &ICoreWebView2, url: &str, force: bool) {
        let active = crate::web::block::active();
        let version = active.as_ref().map_or(0, |a| a.version);
        let host = host(url);
        let old = APPLIED.with(|m| {
            let mut m = m.borrow_mut();
            let a = m.entry(id).or_default();
            if !force && a.version == version && a.host == host {
                return None;
            }
            a.version = version;
            a.host = host;
            Some(a.script.take())
        });
        let Some(old) = old else { return };
        // SAFETY: WebView2's calls on its thread.
        unsafe {
            if let Some(old) = old {
                let _ = web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old));
            }
            let js = active.map(|a| a.cosmetic_script(url)).unwrap_or_default();
            if js.is_empty() {
                return;
            }
            let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |hr, script| {
                if hr.is_ok() {
                    APPLIED.with(|m| {
                        let mut m = m.borrow_mut();
                        // (Replaced meanwhile, or the page closed: the script goes again.)
                        match m.get_mut(&id).filter(|a| a.version == version) {
                            Some(a) if a.script.is_none() => a.script = Some(script),
                            _ => {
                                if let Some(web) = view(id).and_then(|v| web_of(&v)) {
                                    let _ = web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(script));
                                }
                            }
                        }
                    });
                }
                Ok(())
            }));
            let _ = web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js.as_str()), &done);
            if force {
                let ran = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = web.ExecuteScript(&HSTRING::from(js), &ran);
            }
        }
    }

    /// The CSS into the document showing now (its content started loading).
    pub(super) fn now(web: &ICoreWebView2) {
        let Some(a) = crate::web::block::active() else { return };
        // SAFETY: WebView2's calls on its thread.
        let url = take(|p| unsafe { web.Source(p) });
        let js = a.cosmetic_script(&url);
        if !js.is_empty() {
            let ran = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
            // SAFETY: as above.
            let _ = unsafe { web.ExecuteScript(&HSTRING::from(js), &ran) };
        }
    }

    /// The blocker changed: every page anew.
    pub(super) fn changed() {
        let views: Vec<(u64, Rc<View>)> = VIEWS.with(|m| m.borrow().iter().map(|(k, v)| (*k, v.clone())).collect());
        for (id, v) in views {
            if let Some(web) = web_of(&v) {
                // SAFETY: WebView2's call on its thread.
                let url = take(|p| unsafe { web.Source(p) });
                apply(id, &web, &url, true);
            }
        }
    }

    pub(super) fn forget(id: u64) {
        APPLIED.with(|m| m.borrow_mut().remove(&id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_windows_wait_right_of_every_monitor_not_where_minimised_ones_go() {
        assert_eq!(parked(-1920, -200, 3840), (2120, -200));
        assert_eq!(parked(0, 0, 2560), (2760, 0));
        assert_ne!(parked(0, 0, 0).0, -32000);
        assert_eq!(parked(i32::MAX - 10, 0, 100).0, i32::MAX);
    }

    #[test]
    fn a_page_whose_screencast_works_is_never_photographed() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        // The screencast gave a picture: no photo, whatever happens.
        assert!(!shot_due(Some(at(50)), at(0), None, at(60_000)));
        assert!(!shot_due(Some(at(50)), at(1000), None, at(2100)));
        // No screencast: photos five times a second after a touch, then once a second.
        assert!(!shot_due(None, at(0), None, at(100)));
        assert!(shot_due(None, at(0), None, at(250)));
        assert!(!shot_due(None, at(0), Some(at(250)), at(400)));
        assert!(shot_due(None, at(0), Some(at(250)), at(460)));
        assert!(!shot_due(None, at(0), Some(at(5000)), at(5500)), "resting: once a second");
        assert!(shot_due(None, at(0), Some(at(5000)), at(6000)));
    }

    #[test]
    fn a_page_at_rest_shows_its_last_picture_once() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        // Touched, and still changing: not yet. At rest: once, not again.
        assert!(!settle_due(at(0), Some(at(500)), None, at(600)));
        assert!(settle_due(at(0), Some(at(500)), None, at(700)));
        assert!(!settle_due(at(0), Some(at(500)), Some(at(700)), at(60_000)));
        // Touched without any new picture: once too.
        assert!(settle_due(at(1000), Some(at(500)), Some(at(700)), at(1200)));
        // A caret that blinks: every two seconds at most.
        assert!(!settle_due(at(0), Some(at(1200)), Some(at(700)), at(1400)));
        assert!(settle_due(at(0), Some(at(2500)), Some(at(700)), at(2700)));
    }

    #[test]
    fn a_flood_of_input_waits_bounded_and_costs_moves_first() {
        let mv = |x: f32| WebInput::Pointer { phase: Phase::Move, x, y: 0.0, button: Button::None, mods: Mods::NONE };
        let mut q = VecDeque::new();
        push_input(&mut q, WebInput::Text("a".into()));
        for n in 0..1000 {
            assert!(push_input(&mut q, mv(n as f32)) <= MAX_BACKLOG);
        }
        assert_eq!((q.len(), &q[0], q.back()), (MAX_BACKLOG, &WebInput::Text("a".into()), Some(&mv(999.0))));
    }

    #[test]
    fn keys_and_modifiers_speak_cdp() {
        assert_eq!(modifiers(Mods { shift: true, ctrl: true, ..Mods::NONE }), 10);
        assert_eq!(key_info(Key::Enter).3, Some("\r"));
        let (k, code, vk, _) = key_info(Key::Char('A'));
        assert_eq!((k.as_str(), code.as_str(), vk), ("a", "KeyA", 65));
    }
}
