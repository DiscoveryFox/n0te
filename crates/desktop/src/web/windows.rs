//! Windows: WebView2 (part of Windows 10 and 11; webview2-com links Microsoft's static loader, so
//! no DLL ships with n0te). Each page lives in a window of its own far off screen (never shown
//! on a monitor, never activated, not in the taskbar) on a thread of its own ("n0te-web", a COM
//! apartment with its own message loop); everything WebView2 is called there.
//!
//! - Pictures: the DevTools protocol's screencast (`Page.startScreencast`): JPEGs only when the
//!   page changed, the next one after the last is acknowledged (no queue builds up), every
//!   second compositor frame (~30 a second at most). The browser's occlusion and background
//!   throttling are off, so the page draws although no one sees its window.
//! - Input: `Input.dispatchMouseEvent` / `dispatchKeyEvent` / `insertText`: real (trusted) input
//!   for the page; focus is emulated, the window never takes the keyboard from n0te.
//! - Links: `NavigationStarting` keeps web pages, hands mail / phone / maps / store links the
//!   person clicked to the system and drops the rest; a new window opens in the same view;
//!   downloads go to the browser; no context menus, dev tools, script dialogs or permissions.
//!
//! Only type-checked on Linux (scripts/wincheck.sh): untested on a real Windows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, ContentLoadingEventHandler, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
    DocumentTitleChangedEventHandler, DownloadStartingEventHandler, ExecuteScriptCompletedHandler, HistoryChangedEventHandler, LaunchingExternalUriSchemeEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, PermissionRequestedEventHandler, SourceChangedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{E_POINTER, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, PostMessageW, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w};

use n0te_core::webshare::{self, Button, Key, Mods, Phase, WebInput};

use super::{Command, Engine, Frame, Options, Outside, Shared, lock, wake};
use crate::i18n::{tr, trf};

/// Where the page windows are: off every monitor.
const OFF: i32 = -32000;
/// The browser's switches: draw although the window is hidden from sight.
const ARGS: &str = "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling";
const WM_JOBS: u32 = WM_APP + 0x4e;

enum Job {
    Open { id: u64, url: String, data_dir: Option<PathBuf>, width: u32, height: u32, scale: f32, shared: Shared },
    Do(u64, Command),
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
        drain();
        return LRESULT(0);
    }
    // SAFETY: the default handling of a window of ours.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn send(job: Job) {
    let Ok(t) = thread() else { return };
    if t.tx.lock().unwrap_or_else(|p| p.into_inner()).send(job).is_ok() {
        // SAFETY: posting to the thread's message window (alive as long as the process).
        let _ = unsafe { PostMessageW(Some(HWND(t.pump as *mut _)), WM_JOBS, WPARAM(0), LPARAM(0)) };
    }
}

fn drain() {
    loop {
        let job = JOBS.with(|j| j.borrow().as_ref().and_then(|rx| rx.try_recv().ok()));
        let Some(job) = job else { break };
        match job {
            Job::Open { id, url, data_dir, width, height, scale, shared } => create(id, url, data_dir, width, height, scale, shared),
            Job::Do(id, c) => command(id, c),
        }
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
    send(Job::Open { id, url: url.to_string(), data_dir: opts.data_dir.clone(), width: opts.width.max(16), height: opts.height.max(16), scale: opts.scale, shared });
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
    /// The mouse button held, and the last press (when, where, how many in a row).
    held: Cell<Option<Button>>,
    clicks: Cell<(Instant, f32, f32, u32)>,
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
fn create(id: u64, url: String, data_dir: Option<PathBuf>, width: u32, height: u32, scale: f32, shared: Shared) {
    let scale = if scale > 0.0 { scale } else { system_scale() };
    let (pw, ph) = px((width, height), scale);
    // SAFETY: a window of our class on this thread, shown without taking the focus.
    let host = unsafe {
        let Ok(host) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("n0te-web"), w!("n0te web"), WS_POPUP, OFF, OFF, pw, ph, None, None, instance(), None) else {
            lock(&shared).failed = Some(tr("WebView2 startet nicht").to_string());
            wake();
            return;
        };
        let _ = ShowWindow(host, SW_SHOWNOACTIVATE);
        host
    };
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
        clicks: Cell::new((Instant::now() - Duration::from_secs(5), 0.0, 0.0, 0)),
    };
    VIEWS.with(|m| m.borrow_mut().insert(id, Rc::new(v)));
    let folder = data_dir.unwrap_or_else(|| std::env::temp_dir().join(format!("n0te-web-{}", std::process::id())));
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
        // SAFETY: the environment's own call, on its thread.
        if let Err(e) = unsafe { env.CreateCoreWebView2Controller(host, &done) } {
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
        *v.web.borrow_mut() = Some(web.clone());
        *v.controller.borrow_mut() = Some(c);
        cdp(&web, "Page.enable", "{}");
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
    cdp(web, "Page.startScreencast", r#"{"format":"jpeg","quality":85,"everyNthFrame":2}"#);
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
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let uri = take(|p| args.Uri(p));
                if webshare::is_web(&uri) || webshare::page_internal(&uri) {
                    progress(id, 0.1, true);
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
                // No second window: the page opens here.
                args.SetHandled(true)?;
                let uri = take(|p| args.Uri(p));
                if let (true, Some(wv)) = (webshare::is_web(&uri), wv) {
                    wv.Navigate(&HSTRING::from(uri))?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |_, _| { refresh(id); Ok(()) })), &mut token)?;
        web.add_DocumentTitleChanged(&DocumentTitleChangedEventHandler::create(Box::new(move |_, _| { refresh(id); Ok(()) })), &mut token)?;
        web.add_HistoryChanged(&HistoryChangedEventHandler::create(Box::new(move |_, _| { refresh(id); Ok(()) })), &mut token)?;
        web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |_, _| { progress(id, 0.5, true); Ok(()) })), &mut token)?;
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |wv, _| {
                progress(id, 1.0, false);
                refresh(id);
                if let Some(wv) = wv {
                    screencast(&wv);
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
                    if webshare::is_web(&uri) {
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
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return };
    let session = v["sessionId"].as_i64().unwrap_or(0);
    let Some(data) = v["data"].as_str().and_then(super::base64_decode) else { return };
    let decoded = ::image::load_from_memory_with_format(&data, ::image::ImageFormat::Jpeg).map(|i| i.to_rgba8());
    cdp(web, "Page.screencastFrameAck", &format!(r#"{{"sessionId":{session}}}"#));
    let (Ok(img), Some(view)) = (decoded, view(id)) else { return };
    let (w, h) = img.dimensions();
    view.seq.set(view.seq.get() + 1);
    let width = view.size.get().0.max(1);
    let f = Frame::new(view.seq.get(), w, h, w as f32 / width as f32, img.into_raw());
    lock(&view.shared).frame = Some(f);
    wake();
}

fn progress(id: u64, p: f32, loading: bool) {
    let Some(v) = view(id) else { return };
    let mut s = lock(&v.shared);
    if s.loading != loading || (s.progress - p).abs() > 0.01 {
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
        let controller = v.controller.borrow_mut().take();
        // SAFETY: WebView2's and the window's own calls on this thread.
        unsafe {
            if let Some(c) = controller {
                let _ = c.Close();
            }
            let _ = DestroyWindow(v.host);
        }
        return;
    }
    if let Command::Resize(w, h, scale) = c {
        v.size.set((w, h));
        if scale > 0.0 {
            v.scale.set(scale);
        }
        let (pw, ph) = px((w, h), v.scale.get());
        let controller = v.controller.borrow().clone();
        // SAFETY: as above.
        unsafe {
            let _ = SetWindowPos(v.host, None, OFF, OFF, pw, ph, SWP_NOACTIVATE | SWP_NOZORDER);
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
            Command::Input(i) => input(id, &v, &web, i),
            Command::Resize(..) | Command::Close => {}
        }
    }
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

fn input(id: u64, v: &View, web: &ICoreWebView2, i: WebInput) {
    match i {
        WebInput::Pointer { phase, x, y, button, mods } => {
            let m = modifiers(mods);
            let (kind, count, b) = match phase {
                Phase::Down => {
                    // Presses close in time and place count up (a double click selects a word).
                    let (t, px, py, n) = v.clicks.get();
                    let n = if t.elapsed() < Duration::from_millis(500) && (px - x).abs() < 5.0 && (py - y).abs() < 5.0 { n + 1 } else { 1 };
                    v.clicks.set((Instant::now(), x, y, n));
                    v.held.set(Some(button));
                    ("mousePressed", n, button)
                }
                Phase::Up => {
                    v.held.set(None);
                    ("mouseReleased", v.clicks.get().3.max(1), button)
                }
                Phase::Move => ("mouseMoved", 0, v.held.get().unwrap_or(Button::None)),
            };
            let held = if phase == Phase::Up { Some(button) } else { v.held.get() };
            let p = serde_json::json!({ "type": kind, "x": x, "y": y, "button": button_name(b), "buttons": buttons_mask(held), "clickCount": count, "modifiers": m });
            cdp(web, "Input.dispatchMouseEvent", &p.to_string());
            if phase == Phase::Up {
                editable(id, web);
            }
        }
        WebInput::Wheel { x, y, dx, dy, mods } => {
            let p = serde_json::json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy, "modifiers": modifiers(mods) });
            cdp(web, "Input.dispatchMouseEvent", &p.to_string());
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
            cdp(web, "Input.dispatchKeyEvent", &p.to_string());
        }
        WebInput::Text(t) => cdp(web, "Input.insertText", &serde_json::json!({ "text": t }).to_string()),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_modifiers_speak_cdp() {
        assert_eq!(modifiers(Mods { shift: true, ctrl: true, ..Mods::NONE }), 10);
        assert_eq!(key_info(Key::Enter).3, Some("\r"));
        let (k, code, vk, _) = key_info(Key::Char('A'));
        assert_eq!((k.as_str(), code.as_str(), vk), ("a", "KeyA", 65));
    }
}
