//! Linux: the system's WebKitGTK (webkit2gtk-4.1), loaded with `dlopen` when the first page
//! opens, so building n0te needs no WebKit and n0te without it still runs (the pane says it is
//! missing). Each page is a WebKitWebView in a `GtkOffscreenWindow` (nothing shows on screen);
//! GTK runs on a thread of its own ("n0te-web") with its own main loop, every GTK call happens
//! there.
//!
//! - Pictures: the offscreen window's `damage-event` says the page drew something; then (at
//!   most ~30 times a second, never two at once) `webkit_web_view_get_snapshot` paints the
//!   visible area in the page's process at the screen's scale (crisp on HiDPI).
//! - Input: synthesized GDK events (button, motion, smooth scroll, key) handed to the view: the
//!   page gets them as real (trusted) input. Text goes in key by key (`gdk_unicode_to_keyval`).
//! - Hardware acceleration is off: an offscreen GDK window has no GL, and WebKit would abort.
//! - Links: `decide-policy` keeps web pages in the view (a new window opens in the same view),
//!   hands mail / phone / maps / store links clicked by the person to the system, downloads to
//!   the browser, and drops the rest; no context menus, file choosers, script dialogs or
//!   password prompts (they would be windows of their own, or invisible).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use n0te_core::webshare::{self, Button, Key, Mods, Phase, WebInput};

use super::{Answer, Command, Cursor, Engine, Frame, MAX_BACKLOG, Options, Outside, Shared, lock, wake};

type P = *mut c_void;
type Callback = unsafe extern "C" fn();
type SourceFn = unsafe extern "C" fn(P) -> c_int;
type AsyncReady = unsafe extern "C" fn(P, P, P);

/// The C functions used, found in WebKitGTK and the libraries it brings (GTK 3, GDK, GLib,
/// GObject, cairo).
#[allow(clippy::type_complexity)]
struct Api {
    gtk_disable_setlocale: unsafe extern "C" fn(),
    gtk_init_check: unsafe extern "C" fn(*mut c_int, *mut c_void) -> c_int,
    gtk_offscreen_window_new: unsafe extern "C" fn() -> P,
    gtk_container_add: unsafe extern "C" fn(P, P),
    gtk_widget_show_all: unsafe extern "C" fn(P),
    gtk_widget_set_size_request: unsafe extern "C" fn(P, c_int, c_int),
    gtk_window_resize: unsafe extern "C" fn(P, c_int, c_int),
    gtk_widget_destroy: unsafe extern "C" fn(P),
    gtk_widget_get_window: unsafe extern "C" fn(P) -> P,
    gtk_widget_event: unsafe extern "C" fn(P, P) -> c_int,
    gtk_widget_grab_focus: unsafe extern "C" fn(P),
    gdk_event_new: unsafe extern "C" fn(c_int) -> P,
    gdk_event_free: unsafe extern "C" fn(P),
    gdk_event_set_device: unsafe extern "C" fn(P, P),
    gdk_display_get_default: unsafe extern "C" fn() -> P,
    gdk_display_get_default_seat: unsafe extern "C" fn(P) -> P,
    gdk_seat_get_pointer: unsafe extern "C" fn(P) -> P,
    gdk_seat_get_keyboard: unsafe extern "C" fn(P) -> P,
    gdk_keymap_get_for_display: unsafe extern "C" fn(P) -> P,
    gdk_keymap_get_entries_for_keyval: unsafe extern "C" fn(P, c_uint, *mut *mut KeymapKey, *mut c_int) -> c_int,
    gdk_unicode_to_keyval: unsafe extern "C" fn(u32) -> c_uint,
    g_object_ref: unsafe extern "C" fn(P) -> P,
    g_object_unref: unsafe extern "C" fn(P),
    g_signal_connect_data: unsafe extern "C" fn(P, *const c_char, Callback, P, P, c_int) -> u64,
    g_free: unsafe extern "C" fn(P),
    g_error_free: unsafe extern "C" fn(P),
    g_timeout_add: unsafe extern "C" fn(c_uint, SourceFn, P) -> c_uint,
    g_main_context_iteration: unsafe extern "C" fn(P, c_int) -> c_int,
    cairo_surface_flush: unsafe extern "C" fn(P),
    cairo_image_surface_get_data: unsafe extern "C" fn(P) -> *mut u8,
    cairo_image_surface_get_width: unsafe extern "C" fn(P) -> c_int,
    cairo_image_surface_get_height: unsafe extern "C" fn(P) -> c_int,
    cairo_image_surface_get_stride: unsafe extern "C" fn(P) -> c_int,
    cairo_surface_destroy: unsafe extern "C" fn(P),
    webkit_website_data_manager_new: unsafe extern "C" fn(*const c_char, ...) -> P,
    webkit_website_data_manager_new_ephemeral: unsafe extern "C" fn() -> P,
    webkit_web_context_new_with_website_data_manager: unsafe extern "C" fn(P) -> P,
    webkit_web_view_new_with_context: unsafe extern "C" fn(P) -> P,
    // 0.52.0: the video player's view with its sound allowed (website policies).
    webkit_web_view_get_type: unsafe extern "C" fn() -> usize,
    webkit_website_policies_new_with_policies: unsafe extern "C" fn(*const c_char, ...) -> P,
    g_object_new: unsafe extern "C" fn(usize, *const c_char, ...) -> P,
    webkit_web_view_get_settings: unsafe extern "C" fn(P) -> P,
    webkit_settings_set_hardware_acceleration_policy: unsafe extern "C" fn(P, c_int),
    webkit_settings_set_enable_developer_extras: unsafe extern "C" fn(P, c_int),
    webkit_settings_set_javascript_can_open_windows_automatically: unsafe extern "C" fn(P, c_int),
    webkit_web_view_load_uri: unsafe extern "C" fn(P, *const c_char),
    webkit_web_view_go_back: unsafe extern "C" fn(P),
    webkit_web_view_go_forward: unsafe extern "C" fn(P),
    webkit_web_view_reload: unsafe extern "C" fn(P),
    webkit_web_view_stop_loading: unsafe extern "C" fn(P),
    webkit_web_view_get_uri: unsafe extern "C" fn(P) -> *const c_char,
    webkit_web_view_get_title: unsafe extern "C" fn(P) -> *const c_char,
    webkit_web_view_get_estimated_load_progress: unsafe extern "C" fn(P) -> f64,
    webkit_web_view_is_loading: unsafe extern "C" fn(P) -> c_int,
    webkit_web_view_can_go_back: unsafe extern "C" fn(P) -> c_int,
    webkit_web_view_can_go_forward: unsafe extern "C" fn(P) -> c_int,
    webkit_web_view_get_snapshot: unsafe extern "C" fn(P, c_int, c_int, P, AsyncReady, P),
    webkit_web_view_get_snapshot_finish: unsafe extern "C" fn(P, P, *mut P) -> P,
    webkit_navigation_policy_decision_get_navigation_action: unsafe extern "C" fn(P) -> P,
    webkit_navigation_action_get_request: unsafe extern "C" fn(P) -> P,
    webkit_navigation_action_is_user_gesture: unsafe extern "C" fn(P) -> c_int,
    webkit_response_policy_decision_get_request: unsafe extern "C" fn(P) -> P,
    webkit_response_policy_decision_is_mime_type_supported: unsafe extern "C" fn(P) -> c_int,
    webkit_uri_request_get_uri: unsafe extern "C" fn(P) -> *const c_char,
    webkit_policy_decision_use: unsafe extern "C" fn(P),
    webkit_policy_decision_ignore: unsafe extern "C" fn(P),
    webkit_hit_test_result_get_context: unsafe extern "C" fn(P) -> c_uint,
    webkit_file_chooser_request_cancel: unsafe extern "C" fn(P),
    // pkg2 T: "Aus n0te" answers the page's file field.
    webkit_file_chooser_request_get_mime_types: unsafe extern "C" fn(P) -> *const *const c_char,
    webkit_file_chooser_request_get_select_multiple: unsafe extern "C" fn(P) -> c_int,
    webkit_file_chooser_request_select_files: unsafe extern "C" fn(P, *const *const c_char),
    webkit_authentication_request_cancel: unsafe extern "C" fn(P),
    webkit_web_view_evaluate_javascript: unsafe extern "C" fn(P, *const c_char, isize, *const c_char, *const c_char, P, AsyncReady, P),
    webkit_web_view_evaluate_javascript_finish: unsafe extern "C" fn(P, P, *mut P) -> P,
    jsc_value_to_boolean: unsafe extern "C" fn(P) -> c_int,
    // pkg B: zoom, find, dark pages, clearing the data, links into new tabs.
    webkit_web_view_set_zoom_level: unsafe extern "C" fn(P, f64),
    jsc_value_to_string: unsafe extern "C" fn(P) -> *mut c_char,
    gtk_settings_get_default: unsafe extern "C" fn() -> P,
    g_object_set: unsafe extern "C" fn(P, *const c_char, ...),
    webkit_web_context_get_website_data_manager: unsafe extern "C" fn(P) -> P,
    webkit_website_data_manager_clear: unsafe extern "C" fn(P, c_uint, i64, P, P, P),
    webkit_navigation_action_get_navigation_type: unsafe extern "C" fn(P) -> c_int,
    webkit_navigation_action_get_mouse_button: unsafe extern "C" fn(P) -> c_uint,
    webkit_navigation_action_get_modifiers: unsafe extern "C" fn(P) -> c_uint,
}

// SAFETY: plain function pointers into loaded libraries (which stay loaded).
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

#[repr(C)]
struct KeymapKey {
    keycode: c_uint,
    group: c_int,
    level: c_int,
}

/// The library: the 4.1 API (GTK 3; webkitgtk-6.0 is GTK 4, which has no offscreen windows).
const LIBRARY: &str = "libwebkit2gtk-4.1.so.0";

static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn api() -> &'static Api {
    match API.get() {
        Some(Ok(a)) => a,
        _ => unreachable!("WebKitGTK used before it was loaded"),
    }
}

/// Loads WebKitGTK (once).
fn load() -> Result<&'static Api, String> {
    API.get_or_init(|| unsafe { load_api() }).as_ref().map_err(|e| e.clone())
}

unsafe fn load_api() -> Result<Api, String> {
    let name = CString::new(LIBRARY).unwrap_or_default();
    // SAFETY: dlopen with a valid C string; the library stays loaded for the process's life.
    let lib = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if lib.is_null() {
        return Err(crate::i18n::tr("WebKitGTK fehlt (Paket webkit2gtk-4.1)").to_string());
    }
    unsafe fn sym<T: Copy>(lib: P, name: &str) -> Result<T, String> {
        let c = CString::new(name).unwrap_or_default();
        // SAFETY: dlsym on a handle from dlopen; the caller's field type is the function's.
        let p = unsafe { libc::dlsym(lib, c.as_ptr()) };
        if p.is_null() {
            return Err(crate::i18n::trf("WebKitGTK ist zu alt ({} fehlt)", &[&name]));
        }
        debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<P>());
        // SAFETY: T is a function pointer type of pointer size (asserted above).
        Ok(unsafe { std::mem::transmute_copy::<P, T>(&p) })
    }
    macro_rules! load {
        ($($f:ident),* $(,)?) => { Api { $($f: unsafe { sym(lib, stringify!($f))? },)* } };
    }
    Ok(load!(
        gtk_disable_setlocale,
        gtk_init_check,
        gtk_offscreen_window_new,
        gtk_container_add,
        gtk_widget_show_all,
        gtk_widget_set_size_request,
        gtk_window_resize,
        gtk_widget_destroy,
        gtk_widget_get_window,
        gtk_widget_event,
        gtk_widget_grab_focus,
        gdk_event_new,
        gdk_event_free,
        gdk_event_set_device,
        gdk_display_get_default,
        gdk_display_get_default_seat,
        gdk_seat_get_pointer,
        gdk_seat_get_keyboard,
        gdk_keymap_get_for_display,
        gdk_keymap_get_entries_for_keyval,
        gdk_unicode_to_keyval,
        g_object_ref,
        g_object_unref,
        g_signal_connect_data,
        g_free,
        g_error_free,
        g_timeout_add,
        g_main_context_iteration,
        cairo_surface_flush,
        cairo_image_surface_get_data,
        cairo_image_surface_get_width,
        cairo_image_surface_get_height,
        cairo_image_surface_get_stride,
        cairo_surface_destroy,
        webkit_website_data_manager_new,
        webkit_website_data_manager_new_ephemeral,
        webkit_web_context_new_with_website_data_manager,
        webkit_web_view_new_with_context,
        webkit_web_view_get_type,
        webkit_website_policies_new_with_policies,
        g_object_new,
        webkit_web_view_get_settings,
        webkit_settings_set_hardware_acceleration_policy,
        webkit_settings_set_enable_developer_extras,
        webkit_settings_set_javascript_can_open_windows_automatically,
        webkit_web_view_load_uri,
        webkit_web_view_go_back,
        webkit_web_view_go_forward,
        webkit_web_view_reload,
        webkit_web_view_stop_loading,
        webkit_web_view_get_uri,
        webkit_web_view_get_title,
        webkit_web_view_get_estimated_load_progress,
        webkit_web_view_is_loading,
        webkit_web_view_can_go_back,
        webkit_web_view_can_go_forward,
        webkit_web_view_get_snapshot,
        webkit_web_view_get_snapshot_finish,
        webkit_navigation_policy_decision_get_navigation_action,
        webkit_navigation_action_get_request,
        webkit_navigation_action_is_user_gesture,
        webkit_response_policy_decision_get_request,
        webkit_response_policy_decision_is_mime_type_supported,
        webkit_uri_request_get_uri,
        webkit_policy_decision_use,
        webkit_policy_decision_ignore,
        webkit_hit_test_result_get_context,
        webkit_file_chooser_request_cancel,
        webkit_file_chooser_request_get_mime_types,
        webkit_file_chooser_request_get_select_multiple,
        webkit_file_chooser_request_select_files,
        webkit_authentication_request_cancel,
        webkit_web_view_evaluate_javascript,
        webkit_web_view_evaluate_javascript_finish,
        jsc_value_to_boolean,
        webkit_web_view_set_zoom_level,
        jsc_value_to_string,
        gtk_settings_get_default,
        g_object_set,
        webkit_web_context_get_website_data_manager,
        webkit_website_data_manager_clear,
        webkit_navigation_action_get_navigation_type,
        webkit_navigation_action_get_mouse_button,
        webkit_navigation_action_get_modifiers,
    ))
}

// --- GDK's events (GTK 3's public structs, gdkevents.h) -------------------------------------------

const GDK_MOTION_NOTIFY: c_int = 3;
const GDK_BUTTON_PRESS: c_int = 4;
const GDK_BUTTON_RELEASE: c_int = 7;
const GDK_KEY_PRESS: c_int = 8;
const GDK_KEY_RELEASE: c_int = 9;
const GDK_FOCUS_CHANGE: c_int = 12;
const GDK_SCROLL: c_int = 31;
const GDK_SCROLL_SMOOTH: c_int = 4;

const SHIFT_MASK: c_uint = 1;
const CONTROL_MASK: c_uint = 1 << 2;
const MOD1_MASK: c_uint = 1 << 3;
const SUPER_MASK: c_uint = 1 << 26;
const META_MASK: c_uint = 1 << 28;
const BUTTON1_MASK: c_uint = 1 << 8;

#[repr(C)]
struct EventButton {
    kind: c_int,
    window: P,
    send_event: i8,
    time: u32,
    x: f64,
    y: f64,
    axes: *mut f64,
    state: c_uint,
    button: c_uint,
    device: P,
    x_root: f64,
    y_root: f64,
}

#[repr(C)]
struct EventMotion {
    kind: c_int,
    window: P,
    send_event: i8,
    time: u32,
    x: f64,
    y: f64,
    axes: *mut f64,
    state: c_uint,
    is_hint: i16,
    device: P,
    x_root: f64,
    y_root: f64,
}

#[repr(C)]
struct EventScroll {
    kind: c_int,
    window: P,
    send_event: i8,
    time: u32,
    x: f64,
    y: f64,
    state: c_uint,
    direction: c_int,
    device: P,
    x_root: f64,
    y_root: f64,
    delta_x: f64,
    delta_y: f64,
    is_stop: c_uint,
}

#[repr(C)]
struct EventKey {
    kind: c_int,
    window: P,
    send_event: i8,
    time: u32,
    state: c_uint,
    keyval: c_uint,
    length: c_int,
    string: *mut c_char,
    hardware_keycode: u16,
    group: u8,
    is_modifier: c_uint,
}

#[repr(C)]
struct EventFocus {
    kind: c_int,
    window: P,
    send_event: i8,
    focus_in: i16,
}

/// WebKit scrolls 40 px for one smooth-scroll unit (Scrollbar::pixelsPerLineStep).
const PX_PER_SCROLL_UNIT: f64 = 40.0;

/// At most this often a new picture (ms between the starts of two snapshots).
const FRAME_GAP_MS: u64 = 33;

// --- the thread ----------------------------------------------------------------------------------

enum Job {
    Open { id: u64, url: String, data_dir: Option<PathBuf>, width: u32, height: u32, media: bool, shared: Shared },
    Do(u64, Command),
    /// What pages kept in a folder goes (cookies, logins, storage, the cache).
    Clear(PathBuf),
    /// What private tabs had goes (WebKit's ephemeral data, pkg2 T).
    ClearPrivate,
    /// The blocker changed: every page applies it again (pkg2 K).
    Block,
}

impl Job {
    /// Input for page `id` (what a flood is made of).
    fn is_input_for(&self, id: u64) -> bool {
        matches!(self, Job::Do(i, Command::Input(_)) if *i == id)
    }

    /// A move or a scroll for page `id`: what goes first when too much waits (a press, a key or
    /// text only when nothing else is left to drop).
    fn is_motion_for(&self, id: u64) -> bool {
        matches!(self, Job::Do(i, Command::Input(WebInput::Pointer { phase: Phase::Move, .. } | WebInput::Wheel { .. })) if *i == id)
    }
}

/// What waits for the GTK thread. Bounded: a page has at most [`MAX_BACKLOG`] inputs waiting,
/// beyond that its oldest input goes (a flood of a guest's input can neither freeze the pane
/// nor grow without end); opening, closing, navigating and resizing are never dropped.
struct Thread {
    jobs: Mutex<std::collections::VecDeque<Job>>,
}

static THREAD: OnceLock<Result<Thread, String>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// A drain of the job queue is already asked for on the GTK thread.
static DRAIN_QUEUED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static VIEWS: RefCell<HashMap<u64, Rc<View>>> = RefCell::new(HashMap::new());
    /// One web context per place pages keep their data (None: nothing kept).
    static CONTEXTS: RefCell<HashMap<Option<PathBuf>, usize>> = RefCell::new(HashMap::new());
}

fn thread() -> Result<&'static Thread, String> {
    THREAD
        .get_or_init(|| {
            load()?;
            let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
            std::thread::Builder::new()
                .name("n0te-web".into())
                .spawn(move || run(ready_tx))
                .map_err(|e| e.to_string())?;
            match ready_rx.recv_timeout(Duration::from_secs(15)) {
                Ok(Ok(())) => Ok(Thread { jobs: Mutex::new(std::collections::VecDeque::new()) }),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(crate::i18n::tr("WebKitGTK startet nicht").to_string()),
            }
        })
        .as_ref()
        .map_err(|e| e.clone())
}

fn run(ready: mpsc::Sender<Result<(), String>>) {
    let a = api();
    // SAFETY: GTK is initialised and used on this thread only. setlocale stays as it is (GTK
    // would set the whole process's C locale: decimal commas in other libraries' numbers).
    unsafe {
        (a.gtk_disable_setlocale)();
        if (a.gtk_init_check)(std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
            let _ = ready.send(Err(crate::i18n::tr("Keine Anzeige für Webseiten (GTK startet nicht)").to_string()));
            return;
        }
    }
    let _ = ready.send(Ok(()));
    loop {
        // SAFETY: the default main context, iterated on this thread only.
        unsafe { (a.g_main_context_iteration)(std::ptr::null_mut(), 1) };
    }
}

fn send(job: Job) {
    let Ok(t) = thread() else { return };
    let backlog = push(&mut t.jobs.lock().unwrap_or_else(|p| p.into_inner()), job);
    super::note_backlog(backlog);
    if !DRAIN_QUEUED.swap(true, Ordering::AcqRel) {
        // SAFETY: g_timeout_add may be called from any thread (the default main context). A
        // timeout of 0 at the default priority, not an idle source: a busy page can't starve it.
        unsafe { (api().g_timeout_add)(0, drain, std::ptr::null_mut()) };
    }
}

/// Queues `job`; for an input, when [`MAX_BACKLOG`] of the page's inputs wait already, its oldest
/// waiting move or scroll goes (its oldest input if there is none: a flood of moves never costs
/// a click or a key). Returns how many inputs of that page wait now (0 for other jobs).
fn push(q: &mut std::collections::VecDeque<Job>, job: Job) -> usize {
    let mut waiting = 0;
    if let Job::Do(id, Command::Input(_)) = &job {
        let id = *id;
        waiting = q.iter().filter(|j| j.is_input_for(id)).count();
        if waiting >= MAX_BACKLOG
            && let Some(oldest) = q.iter().position(|j| j.is_motion_for(id)).or_else(|| q.iter().position(|j| j.is_input_for(id)))
        {
            q.remove(oldest);
            waiting -= 1;
        }
        waiting += 1;
    }
    q.push_back(job);
    waiting
}

unsafe extern "C" fn drain(_: P) -> c_int {
    DRAIN_QUEUED.store(false, Ordering::Release);
    let Ok(t) = thread() else { return 0 };
    // All that waits now, taken at once (what comes meanwhile asks for the next drain).
    let jobs = std::mem::take(&mut *t.jobs.lock().unwrap_or_else(|p| p.into_inner()));
    for job in jobs {
        match job {
            Job::Open { id, url, data_dir, width, height, media, shared } => create(id, &url, data_dir, width, height, media, shared),
            Job::Do(id, c) => command(id, c),
            Job::Clear(dir) => clear_here(dir),
            Job::ClearPrivate => {
                if let Some(ctx) = CONTEXTS.with(|c| c.borrow().get(&None).copied()) {
                    // SAFETY: GTK thread; the context lives as long as the thread.
                    unsafe {
                        let a = api();
                        let manager = (a.webkit_web_context_get_website_data_manager)(ctx as P);
                        (a.webkit_website_data_manager_clear)(manager, WEBSITE_DATA_ALL, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
                    }
                }
            }
            Job::Block => block::changed(),
        }
    }
    0
}

/// The blocker changed (web/block.rs): the pages apply it again (only once pages run here).
pub(super) fn block_changed() {
    if matches!(THREAD.get(), Some(Ok(_))) {
        send(Job::Block);
    }
}

/// Every kind of a site's data WebKit keeps (WEBKIT_WEBSITE_DATA_ALL).
const WEBSITE_DATA_ALL: c_uint = (1 << 14) - 1;

/// "Cookies & Anmeldungen löschen" for the pages that keep their data in `dir`: through WebKit
/// while it runs, else from the disk.
pub(super) fn clear(dir: PathBuf) {
    if matches!(THREAD.get(), Some(Ok(_))) {
        send(Job::Clear(dir));
    } else {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn clear_here(dir: PathBuf) {
    let a = api();
    match CONTEXTS.with(|c| c.borrow().get(&Some(dir.clone())).copied()) {
        // SAFETY: GTK thread; the context lives as long as the thread, its data manager with it.
        Some(ctx) => unsafe {
            let manager = (a.webkit_web_context_get_website_data_manager)(ctx as P);
            (a.webkit_website_data_manager_clear)(manager, WEBSITE_DATA_ALL, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        },
        None => {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// The last private tab closed: what they had goes (cookies, storage, the cache).
pub(super) fn forget_private() {
    if matches!(THREAD.get(), Some(Ok(_))) {
        send(Job::ClearPrivate);
    }
}

/// Opens a page (the engine of a [`super::WebView`]).
pub(super) fn open(url: &str, opts: &Options, shared: Shared) -> Result<Box<dyn Engine>, String> {
    thread()?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    send(Job::Open { id, url: url.to_string(), data_dir: opts.data_dir.clone(), width: opts.width.max(16), height: opts.height.max(16), media: opts.media, shared });
    Ok(Box::new(Gtk { id }))
}

struct Gtk {
    id: u64,
}

impl Engine for Gtk {
    fn send(&self, c: Command) {
        send(Job::Do(self.id, c));
    }
}

// --- one page (on the GTK thread) -----------------------------------------------------------------

/// A page. Its changing parts are cells: GTK may call a handler (which looks the page up again)
/// while a call into GTK made for it is still running, so nothing holds a borrow across them.
struct View {
    id: u64,
    win: P,
    wv: P,
    shared: Shared,
    width: Cell<u32>,
    /// A snapshot is being made / something drew since it started / a timer for the next one.
    busy: Cell<bool>,
    dirty: Cell<bool>,
    timer: Cell<bool>,
    last: Cell<Instant>,
    seq: Cell<u64>,
    /// Mouse buttons held (GDK's masks).
    buttons: Cell<c_uint>,
    /// Keys and text (and what came after them) waiting for presses before them (see [`queue`]).
    held: RefCell<std::collections::VecDeque<WebInput>>,
    /// Mouse events that keys must wait for, sent and known to be handled (a lower bound), and
    /// a round trip to the page on its way ([`trip`]).
    sent: Cell<u64>,
    done: Cell<u64>,
    trip: Cell<bool>,
    /// After a release is handled, ask whether the page's focus takes text.
    ask_editable: Cell<bool>,
    started: Instant,
    /// The page's file field asks (pkg2 T): WebKit's request, kept until n0te answers it.
    chooser: Cell<P>,
}

fn view(id: u64) -> Option<Rc<View>> {
    VIEWS.with(|v| v.borrow().get(&id).cloned())
}

fn id_of(data: P) -> u64 {
    data as usize as u64
}

fn context(data_dir: Option<PathBuf>) -> P {
    let a = api();
    if let Some(c) = CONTEXTS.with(|c| c.borrow().get(&data_dir).copied()) {
        return c as P;
    }
    // SAFETY: GTK thread; the data manager is handed to the context (which keeps it).
    let ctx = unsafe {
        let manager = match &data_dir {
            Some(dir) => {
                let data = CString::new(dir.join("data").to_string_lossy().as_bytes()).unwrap_or_default();
                let cache = CString::new(dir.join("cache").to_string_lossy().as_bytes()).unwrap_or_default();
                (a.webkit_website_data_manager_new)(c"base-data-directory".as_ptr(), data.as_ptr(), c"base-cache-directory".as_ptr(), cache.as_ptr(), std::ptr::null::<c_char>())
            }
            None => (a.webkit_website_data_manager_new_ephemeral)(),
        };
        let ctx = (a.webkit_web_context_new_with_website_data_manager)(manager);
        (a.g_object_unref)(manager);
        ctx
    };
    CONTEXTS.with(|c| c.borrow_mut().insert(data_dir, ctx as usize));
    ctx
}

fn connect(obj: P, signal: &CStr, f: Callback, id: u64) {
    // SAFETY: a signal of `obj` with a handler of the signal's signature (cast to GCallback);
    // the data is the page's number, looked up again when it fires.
    unsafe { (api().g_signal_connect_data)(obj, signal.as_ptr(), f, id as usize as P, std::ptr::null_mut(), 0) };
}

macro_rules! cb {
    ($f:expr) => {
        // SAFETY: GObject calls handlers through a generic function pointer (GCallback).
        unsafe { std::mem::transmute::<*const (), Callback>($f as *const ()) }
    };
}

fn create(id: u64, url: &str, data_dir: Option<PathBuf>, width: u32, height: u32, media: bool, shared: Shared) {
    let a = api();
    let ctx = context(data_dir);
    // SAFETY: GTK thread; the view is a child of the window, both destroyed in `close`.
    let (win, wv) = unsafe {
        let wv = if media {
            // The video player (0.52.0): videos may start with their sound (WebKit's default lets
            // them start only muted; YouTube then stays muted). WEBKIT_AUTOPLAY_ALLOW = 0; the
            // policies can only be given when the view is made.
            let policies = (a.webkit_website_policies_new_with_policies)(c"autoplay".as_ptr(), 0 as c_int, std::ptr::null::<c_char>());
            let wv = (a.g_object_new)((a.webkit_web_view_get_type)(), c"web-context".as_ptr(), ctx, c"website-policies".as_ptr(), policies, std::ptr::null::<c_char>());
            (a.g_object_unref)(policies);
            wv
        } else {
            (a.webkit_web_view_new_with_context)(ctx)
        };
        let settings = (a.webkit_web_view_get_settings)(wv);
        (a.webkit_settings_set_hardware_acceleration_policy)(settings, 2);
        (a.webkit_settings_set_enable_developer_extras)(settings, 0);
        (a.webkit_settings_set_javascript_can_open_windows_automatically)(settings, 0);
        let win = (a.gtk_offscreen_window_new)();
        (a.gtk_container_add)(win, wv);
        (a.gtk_widget_set_size_request)(wv, width as c_int, height as c_int);
        (a.gtk_window_resize)(win, width as c_int, height as c_int);
        (a.gtk_widget_show_all)(win);
        (win, wv)
    };
    connect(win, c"damage-event", cb!(on_damage as unsafe extern "C" fn(P, P, P) -> c_int), id);
    connect(wv, c"notify", cb!(on_notify as unsafe extern "C" fn(P, P, P)), id);
    connect(wv, c"load-changed", cb!(on_load as unsafe extern "C" fn(P, c_int, P)), id);
    connect(wv, c"decide-policy", cb!(on_policy as unsafe extern "C" fn(P, P, c_int, P) -> c_int), id);
    connect(wv, c"mouse-target-changed", cb!(on_target as unsafe extern "C" fn(P, P, c_uint, P)), id);
    connect(wv, c"context-menu", cb!(on_context_menu as unsafe extern "C" fn(P, P, P, P, P) -> c_int), id);
    connect(wv, c"run-file-chooser", cb!(on_file_chooser as unsafe extern "C" fn(P, P, P) -> c_int), id);
    connect(wv, c"script-dialog", cb!(on_script_dialog as unsafe extern "C" fn(P, P, P) -> c_int), id);
    connect(wv, c"authenticate", cb!(on_authenticate as unsafe extern "C" fn(P, P, P) -> c_int), id);
    let now = Instant::now();
    let v = View {
        id,
        win,
        wv,
        shared,
        width: Cell::new(width),
        busy: Cell::new(false),
        dirty: Cell::new(false),
        timer: Cell::new(false),
        last: Cell::new(now - Duration::from_secs(1)),
        seq: Cell::new(0),
        buttons: Cell::new(0),
        held: RefCell::new(std::collections::VecDeque::new()),
        sent: Cell::new(0),
        done: Cell::new(0),
        trip: Cell::new(false),
        ask_editable: Cell::new(false),
        started: now,
        chooser: Cell::new(std::ptr::null_mut()),
    };
    VIEWS.with(|m| m.borrow_mut().insert(id, Rc::new(v)));
    // The blocker's rules and CSS for the first page (pkg2 K).
    if let Some(v) = view(id) {
        block::apply(&v, url, false);
    }
    let uri = CString::new(url).unwrap_or_default();
    // SAFETY: GTK thread, a live view.
    unsafe { (a.webkit_web_view_load_uri)(wv, uri.as_ptr()) };
}

fn command(id: u64, c: Command) {
    let a = api();
    if let Command::Close = c {
        let Some(v) = VIEWS.with(|v| v.borrow_mut().remove(&id)) else { return };
        answer_chooser(&v, None);
        block::forget(&v);
        // SAFETY: GTK thread; destroying the window destroys the view in it. Handlers that
        // still fire find no page with this number.
        unsafe {
            (a.webkit_web_view_stop_loading)(v.wv);
            (a.gtk_widget_destroy)(v.win);
        }
        return;
    }
    let Some(v) = view(id) else { return };
    // SAFETY: GTK thread, a live view.
    unsafe {
        match c {
            Command::Navigate(url) => {
                let uri = CString::new(url).unwrap_or_default();
                (a.webkit_web_view_load_uri)(v.wv, uri.as_ptr());
            }
            Command::Back => (a.webkit_web_view_go_back)(v.wv),
            Command::Forward => (a.webkit_web_view_go_forward)(v.wv),
            Command::Reload => (a.webkit_web_view_reload)(v.wv),
            Command::Stop => (a.webkit_web_view_stop_loading)(v.wv),
            Command::Resize(w, h, _scale) => {
                v.width.set(w);
                (a.gtk_widget_set_size_request)(v.wv, w as c_int, h as c_int);
                (a.gtk_window_resize)(v.win, w as c_int, h as c_int);
            }
            Command::Input(i) => queue(&v, i),
            // In n0te's own world: the page's scripts can't reach n0te's (they see its marks).
            Command::Run(js) => {
                let js = CString::new(js).unwrap_or_default();
                (a.webkit_web_view_evaluate_javascript)(v.wv, js.as_ptr(), -1, c"n0te".as_ptr(), std::ptr::null(), std::ptr::null_mut(), on_script, std::ptr::null_mut());
            }
            // Only into focus: a page that lost it would drop the keys a guest types into it.
            Command::Focus(on) => {
                if on {
                    focus(&v, true);
                }
            }
            Command::Close => {}
            Command::Zoom(z) => (a.webkit_web_view_set_zoom_level)(v.wv, z.clamp(0.25, 5.0) as f64),
            Command::Find(q, step) => find(&v, &q, step),
            // Pages that have a dark look show it (WebKitGTK follows GTK's dark preference).
            Command::Dark(on) => (a.g_object_set)((a.gtk_settings_get_default)(), c"gtk-application-prefer-dark-theme".as_ptr(), c_int::from(on), std::ptr::null::<c_char>()),
            // WebKitGTK is a desktop browser already.
            Command::Desktop(_) => {}
            Command::Script(js, answer) => notes::script(&v, &js, answer),
            Command::Shot(answer) => notes::shot(&v, answer),
            Command::Cookies(url, answer) => notes::cookies(&v, &url, answer),
            Command::Files(paths) => answer_chooser(&v, paths),
            // pkg2 R: the reader page; speaking needs no gesture here.
            Command::Html(html, base) => reading::load_html(&v, &html, &base),
            Command::Speak(js) => {
                let js = CString::new(js).unwrap_or_default();
                (a.webkit_web_view_evaluate_javascript)(v.wv, js.as_ptr(), -1, c"n0te".as_ptr(), std::ptr::null(), std::ptr::null_mut(), on_script, std::ptr::null_mut());
            }
        }
    }
}

/// pkg2 R: the reader page (web/reading.rs), with `webkit_web_view_load_html` found when first
/// needed (every WebKitGTK 2.x has it; without it the reader page simply doesn't come).
mod reading {
    use super::*;

    type LoadHtml = unsafe extern "C" fn(P, *const c_char, *const c_char);
    static LOAD_HTML: OnceLock<Option<LoadHtml>> = OnceLock::new();

    fn load_html_fn() -> Option<LoadHtml> {
        *LOAD_HTML.get_or_init(|| {
            let name = CString::new(LIBRARY).ok()?;
            // SAFETY: the library is loaded already (NOLOAD: the same handle, no second copy).
            let lib = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD) };
            if lib.is_null() {
                return None;
            }
            // SAFETY: dlsym on a live handle.
            let p = unsafe { libc::dlsym(lib, c"webkit_web_view_load_html".as_ptr()) };
            // SAFETY: the symbol is that function (pointer size).
            (!p.is_null()).then(|| unsafe { std::mem::transmute::<P, LoadHtml>(p) })
        })
    }

    /// Loads `html` as the page, its base `base` (a web address, else none).
    pub(super) fn load_html(v: &View, html: &str, base: &str) {
        let Some(f) = load_html_fn() else { return };
        let html = CString::new(html.replace('\0', "")).unwrap_or_default();
        let base = CString::new(if webshare::is_web(base) { base } else { "" }).unwrap_or_default();
        // SAFETY: GTK thread, a live view; WebKit copies both strings.
        unsafe { f(v.wv, html.as_ptr(), if base.as_bytes().is_empty() { std::ptr::null() } else { base.as_ptr() }) };
    }
}

/// "Auf der Seite suchen" (web/mod.rs' script, in n0te's own world: the page's scripts can't
/// see or change it); the answer comes to [`on_found`].
fn find(v: &View, q: &str, step: i32) {
    let js = CString::new(super::find_script(q, step)).unwrap_or_default();
    // SAFETY: GTK thread, a live view; the answer comes with the page's number.
    unsafe { (api().webkit_web_view_evaluate_javascript)(v.wv, js.as_ptr(), -1, c"n0te".as_ptr(), std::ptr::null(), std::ptr::null_mut(), on_found, v.id as usize as P) };
}

unsafe extern "C" fn on_found(source: P, result: P, data: P) {
    let a = api();
    let mut error: P = std::ptr::null_mut();
    // SAFETY: the evaluation's own source and result; the value and its text are ours to free.
    let answer = unsafe {
        let value = (a.webkit_web_view_evaluate_javascript_finish)(source, result, &mut error);
        if !error.is_null() {
            (a.g_error_free)(error);
        }
        if value.is_null() {
            return;
        }
        let t = (a.jsc_value_to_string)(value);
        let s = text(t);
        if !t.is_null() {
            (a.g_free)(t as P);
        }
        (a.g_object_unref)(value);
        s
    };
    if let Some(v) = view(id_of(data)) {
        super::found(&v.shared, &answer);
    }
}

/// The window's GdkWindow (or the view's), with a reference for the event that frees it.
unsafe fn event_window(widget: P) -> P {
    let a = api();
    // SAFETY: GTK thread, a realized widget.
    unsafe {
        let w = (a.gtk_widget_get_window)(widget);
        if !w.is_null() {
            (a.g_object_ref)(w);
        }
        w
    }
}

fn mask(m: Mods) -> c_uint {
    let mut s = 0;
    if m.shift {
        s |= SHIFT_MASK;
    }
    if m.ctrl {
        s |= CONTROL_MASK;
    }
    if m.alt {
        s |= MOD1_MASK;
    }
    if m.meta {
        s |= SUPER_MASK | META_MASK;
    }
    s
}

fn button_number(b: Button) -> c_uint {
    match b {
        Button::None | Button::Left => 1,
        Button::Middle => 2,
        Button::Right => 3,
    }
}

/// Hands a synthesized event to the view and frees it.
unsafe fn dispatch(v: &View, ev: P) {
    let a = api();
    // SAFETY: GTK thread; `ev` came from gdk_event_new and its window holds a reference.
    unsafe {
        (a.gtk_widget_event)(v.wv, ev);
        (a.gdk_event_free)(ev);
    }
}

unsafe fn pointer_device() -> P {
    let a = api();
    // SAFETY: GTK thread, GTK initialised.
    unsafe { (a.gdk_seat_get_pointer)((a.gdk_display_get_default_seat)((a.gdk_display_get_default)())) }
}

fn is_key(i: &WebInput) -> bool {
    matches!(i, WebInput::Key { .. } | WebInput::Text(_))
}

/// Input in the order it came. WebKit sends mouse and key events to the page on queues of their
/// own, so a key right after a click could reach the page before the click that focuses its
/// field: keys (and whatever comes after them) wait until every press and release sent so far
/// is known to be handled ([`View::sent`] / [`View::done`], see [`on_trip`]).
fn queue(v: &View, i: WebInput) {
    if !v.held.borrow().is_empty() || (is_key(&i) && v.done.get() < v.sent.get()) {
        let mut held = v.held.borrow_mut();
        // Bounded like the job queue: the oldest move or scroll goes (else the oldest).
        if held.len() >= MAX_BACKLOG {
            let motion = held.iter().position(|w| matches!(w, WebInput::Pointer { phase: Phase::Move, .. } | WebInput::Wheel { .. }));
            held.remove(motion.unwrap_or(0));
        }
        held.push_back(i);
        super::note_backlog(held.len());
        drop(held);
        trip(v);
        return;
    }
    send_input(v, i);
}

fn send_input(v: &View, i: WebInput) {
    // SAFETY: GTK thread, a live view.
    unsafe { input(v, i) };
}

/// A round trip to the page (a script in n0te's own world that does nothing), unless one is on
/// its way. WebKit has one mouse event at the page at a time and sends the next when the page
/// says it handled it; the page answers in order, so when the script's answer is back, at least
/// one more of the mouse events queued before it is handled.
fn trip(v: &View) {
    if v.done.get() < v.sent.get() && !v.trip.replace(true) {
        // SAFETY: GTK thread, a live view; the answer comes to `on_trip` with the number.
        unsafe { (api().webkit_web_view_evaluate_javascript)(v.wv, c"0".as_ptr(), -1, c"n0te".as_ptr(), std::ptr::null(), std::ptr::null_mut(), on_trip, v.id as usize as P) };
    }
}

/// n0te's script ran (its answer isn't used: only freed).
unsafe extern "C" fn on_script(source: P, result: P, _data: P) {
    let a = api();
    let mut error: P = std::ptr::null_mut();
    // SAFETY: the evaluation's own source and result; what comes back is ours to release.
    unsafe {
        let value = (a.webkit_web_view_evaluate_javascript_finish)(source, result, &mut error);
        if !value.is_null() {
            (a.g_object_unref)(value);
        }
        if !error.is_null() {
            (a.g_error_free)(error);
        }
    }
}

unsafe extern "C" fn on_trip(source: P, result: P, data: P) {
    let a = api();
    let mut error: P = std::ptr::null_mut();
    // SAFETY: the evaluation's own source and result; what comes back is ours to release.
    unsafe {
        let value = (a.webkit_web_view_evaluate_javascript_finish)(source, result, &mut error);
        if !value.is_null() {
            (a.g_object_unref)(value);
        }
        if !error.is_null() {
            (a.g_error_free)(error);
        }
    }
    let Some(v) = view(id_of(data)) else { return };
    v.trip.set(false);
    // (An error is an answer too: the page went on past it.)
    if v.done.get() < v.sent.get() {
        v.done.set(v.done.get() + 1);
    }
    // What waited and may go now (a press among it waits for its own round trips again).
    loop {
        let next = v.held.borrow().front().cloned();
        let Some(i) = next else { break };
        if is_key(&i) && v.done.get() < v.sent.get() {
            break;
        }
        v.held.borrow_mut().pop_front();
        send_input(&v, i);
    }
    if v.done.get() < v.sent.get() {
        trip(&v);
    } else if v.ask_editable.replace(false) {
        // The click is handled: can the page's focus take text now?
        // SAFETY: GTK thread, a live view.
        unsafe { (a.webkit_web_view_evaluate_javascript)(v.wv, EDITABLE_JS.as_ptr(), -1, c"n0te".as_ptr(), std::ptr::null(), std::ptr::null_mut(), on_editable, data) };
    }
}

unsafe fn input(v: &View, i: WebInput) {
    let a = api();
    let time = v.started.elapsed().as_millis() as u32;
    // SAFETY: GTK thread; every event is filled in its public struct and dispatched once.
    unsafe {
        let window = event_window(v.wv);
        if window.is_null() {
            return;
        }
        (a.g_object_unref)(window);
        match i {
            WebInput::Pointer { phase, x, y, button, mods } => {
                let (x, y) = (x as f64, y as f64);
                let held = BUTTON1_MASK << (button_number(button) - 1);
                if phase == Phase::Down {
                    // Where the press is first (a finger has no hover before it): links and
                    // fields under it are known.
                    motion(v, x, y, mask(mods) | v.buttons.get(), time);
                }
                if phase == Phase::Move {
                    motion(v, x, y, mask(mods) | v.buttons.get(), time);
                    return;
                }
                let ev = (a.gdk_event_new)(if phase == Phase::Down { GDK_BUTTON_PRESS } else { GDK_BUTTON_RELEASE });
                let e = &mut *(ev as *mut EventButton);
                e.window = event_window(v.wv);
                e.send_event = 1;
                e.time = time;
                e.x = x;
                e.y = y;
                e.x_root = x;
                e.y_root = y;
                e.button = button_number(button);
                // A release says the button was held (as GDK's own do).
                e.state = mask(mods) | v.buttons.get() | if phase == Phase::Up { held } else { 0 };
                (a.gdk_event_set_device)(ev, pointer_device());
                if phase == Phase::Down {
                    v.buttons.set(v.buttons.get() | held);
                } else {
                    v.buttons.set(v.buttons.get() & !held);
                }
                dispatch(v, ev);
                // Keys wait until this is handled: the press or release itself, and up to two
                // queued mouse moves before it (WebKit coalesces moves to one sent, one waiting).
                v.sent.set(v.sent.get() + 3);
                if phase == Phase::Up {
                    // Once the page has handled it: can its focus take text there?
                    v.ask_editable.set(true);
                }
                trip(v);
            }
            WebInput::Wheel { x, y, dx, dy, mods } => {
                let ev = (a.gdk_event_new)(GDK_SCROLL);
                let e = &mut *(ev as *mut EventScroll);
                e.window = event_window(v.wv);
                e.send_event = 1;
                e.time = time;
                e.x = x as f64;
                e.y = y as f64;
                e.x_root = e.x;
                e.y_root = e.y;
                e.state = mask(mods);
                e.direction = GDK_SCROLL_SMOOTH;
                e.delta_x = dx as f64 / PX_PER_SCROLL_UNIT;
                e.delta_y = dy as f64 / PX_PER_SCROLL_UNIT;
                (a.gdk_event_set_device)(ev, pointer_device());
                dispatch(v, ev);
            }
            WebInput::Key { key, down, mods } => {
                let keyval = match key {
                    Key::Enter => 0xff0d,
                    Key::Tab if mods.shift => 0xfe20,
                    Key::Tab => 0xff09,
                    Key::Backspace => 0xff08,
                    Key::Delete => 0xffff,
                    Key::Escape => 0xff1b,
                    Key::Left => 0xff51,
                    Key::Up => 0xff52,
                    Key::Right => 0xff53,
                    Key::Down => 0xff54,
                    Key::Home => 0xff50,
                    Key::End => 0xff57,
                    Key::PageUp => 0xff55,
                    Key::PageDown => 0xff56,
                    Key::Char(c) => (a.gdk_unicode_to_keyval)(c.to_ascii_lowercase() as u32),
                };
                key_event(v, keyval, down, mask(mods), time);
            }
            WebInput::Text(t) => {
                for c in t.chars() {
                    let keyval = match c {
                        '\n' | '\r' => 0xff0d,
                        '\t' => 0xff09,
                        c => (a.gdk_unicode_to_keyval)(c as u32),
                    };
                    key_event(v, keyval, true, 0, time);
                    key_event(v, keyval, false, 0, time);
                }
            }
        }
    }
}

/// Whether the page's focus takes text (asked in a world of its own, apart from the page's
/// scripts).
const EDITABLE_JS: &CStr = c"(()=>{const a=document.activeElement;return !!a&&(a.isContentEditable||/^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName))})()";

unsafe extern "C" fn on_editable(source: P, result: P, data: P) {
    let a = api();
    let mut error: P = std::ptr::null_mut();
    // SAFETY: the evaluation's own source and result; the value is ours to release.
    let value = unsafe { (a.webkit_web_view_evaluate_javascript_finish)(source, result, &mut error) };
    if !error.is_null() {
        // SAFETY: a GError we own.
        unsafe { (a.g_error_free)(error) };
    }
    if value.is_null() {
        return;
    }
    // SAFETY: a JSCValue we own.
    let on = unsafe {
        let on = (a.jsc_value_to_boolean)(value) != 0;
        (a.g_object_unref)(value);
        on
    };
    let Some(v) = view(id_of(data)) else { return };
    let mut s = lock(&v.shared);
    if s.editable != on {
        s.editable = on;
        drop(s);
        wake();
    }
}

unsafe fn motion(v: &View, x: f64, y: f64, state: c_uint, time: u32) {
    let a = api();
    // SAFETY: as in `input`.
    unsafe {
        let ev = (a.gdk_event_new)(GDK_MOTION_NOTIFY);
        let e = &mut *(ev as *mut EventMotion);
        e.window = event_window(v.wv);
        e.send_event = 1;
        e.time = time;
        e.x = x;
        e.y = y;
        e.x_root = x;
        e.y_root = y;
        e.state = state;
        (a.gdk_event_set_device)(ev, pointer_device());
        dispatch(v, ev);
    }
}

unsafe fn key_event(v: &View, keyval: c_uint, down: bool, state: c_uint, time: u32) {
    let a = api();
    // SAFETY: as in `input`; the keymap's array is freed with g_free.
    unsafe {
        let display = (a.gdk_display_get_default)();
        let mut keys: *mut KeymapKey = std::ptr::null_mut();
        let mut n: c_int = 0;
        let mut code: u16 = 0;
        if (a.gdk_keymap_get_entries_for_keyval)((a.gdk_keymap_get_for_display)(display), keyval, &mut keys, &mut n) != 0 && !keys.is_null() {
            if n > 0 {
                code = (*keys).keycode as u16;
            }
            (a.g_free)(keys as P);
        }
        let ev = (a.gdk_event_new)(if down { GDK_KEY_PRESS } else { GDK_KEY_RELEASE });
        let e = &mut *(ev as *mut EventKey);
        e.window = event_window(v.wv);
        e.send_event = 1;
        e.time = time;
        e.state = state;
        e.keyval = keyval;
        e.hardware_keycode = code;
        (a.gdk_event_set_device)(ev, (a.gdk_seat_get_keyboard)((a.gdk_display_get_default_seat)(display)));
        dispatch(v, ev);
    }
}

unsafe fn focus(v: &View, on: bool) {
    let a = api();
    // SAFETY: GTK thread; the focus event goes to the offscreen window (which then is the
    // active window with the view focused: the page shows its caret).
    unsafe {
        if on {
            (a.gtk_widget_grab_focus)(v.wv);
        }
        let ev = (a.gdk_event_new)(GDK_FOCUS_CHANGE);
        let e = &mut *(ev as *mut EventFocus);
        e.window = event_window(v.win);
        e.send_event = 1;
        e.focus_in = i16::from(on);
        (a.gtk_widget_event)(v.win, ev);
        (a.gdk_event_free)(ev);
    }
}

// --- pictures --------------------------------------------------------------------------------------

/// Something drew: a new picture soon (now, or when the last one is far enough back).
fn picture_due(id: u64) {
    let Some(v) = view(id) else { return };
    v.dirty.set(true);
    if v.busy.get() || v.timer.get() {
        return;
    }
    let gap = Duration::from_millis(FRAME_GAP_MS);
    let since = v.last.get().elapsed();
    if since < gap {
        v.timer.set(true);
        let wait = (gap - since).as_millis().max(1) as c_uint;
        // SAFETY: GTK thread; the timer's data is the page's number.
        unsafe { (api().g_timeout_add)(wait, on_timer, id as usize as P) };
        return;
    }
    snapshot(id, &v);
}

fn snapshot(id: u64, v: &View) {
    v.busy.set(true);
    v.dirty.set(false);
    v.last.set(Instant::now());
    // SAFETY: GTK thread; region VISIBLE (0), with the selection (1); the callback gets the
    // page's number.
    unsafe { (api().webkit_web_view_get_snapshot)(v.wv, 0, 1, std::ptr::null_mut(), on_snapshot, id as usize as P) };
}

unsafe extern "C" fn on_timer(data: P) -> c_int {
    let id = id_of(data);
    if let Some(v) = view(id) {
        v.timer.set(false);
        if v.dirty.get() && !v.busy.get() {
            snapshot(id, &v);
        }
    }
    0
}

unsafe extern "C" fn on_snapshot(source: P, result: P, data: P) {
    let a = api();
    let id = id_of(data);
    let mut error: P = std::ptr::null_mut();
    // SAFETY: the snapshot's own source and result; the surface is ours to destroy.
    let surface = unsafe { (a.webkit_web_view_get_snapshot_finish)(source, result, &mut error) };
    if !error.is_null() {
        // SAFETY: a GError we own.
        unsafe { (a.g_error_free)(error) };
    }
    let again = view(id).map(|v| {
        v.busy.set(false);
        if !surface.is_null() {
            // SAFETY: an image surface (ARGB32, premultiplied, native byte order).
            let pixels = unsafe { read_surface(surface) };
            if let Some((rgba, w, h)) = pixels {
                v.seq.set(v.seq.get() + 1);
                let width = v.width.get();
                let scale = if width > 0 { w as f32 / width as f32 } else { 1.0 };
                let frame = Frame::new(v.seq.get(), w, h, scale, rgba);
                lock(&v.shared).frame = Some(frame);
                wake();
            }
        }
        v.dirty.get()
    });
    if !surface.is_null() {
        // SAFETY: our reference.
        unsafe { (a.cairo_surface_destroy)(surface) };
    }
    if again == Some(true) {
        picture_due(id);
    }
}

/// A cairo image surface's pixels as straight RGBA.
unsafe fn read_surface(s: P) -> Option<(Vec<u8>, u32, u32)> {
    let a = api();
    // SAFETY: a live image surface; rows are `stride` bytes apart, `w * 4` of them pixels.
    unsafe {
        (a.cairo_surface_flush)(s);
        let (w, h, stride) = ((a.cairo_image_surface_get_width)(s), (a.cairo_image_surface_get_height)(s), (a.cairo_image_surface_get_stride)(s));
        let data = (a.cairo_image_surface_get_data)(s);
        if data.is_null() || w <= 0 || h <= 0 || stride < w * 4 {
            return None;
        }
        let (w, h, stride) = (w as usize, h as usize, stride as usize);
        let src = std::slice::from_raw_parts(data, stride * h);
        Some((argb_to_rgba(src, w, h, stride), w as u32, h as u32))
    }
}

/// Cairo's premultiplied native-endian ARGB32 (B, G, R, A in memory on little-endian) to
/// straight RGBA.
fn argb_to_rgba(src: &[u8], w: usize, h: usize, stride: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let row = &src[y * stride..y * stride + w * 4];
        let dst = &mut out[y * w * 4..(y + 1) * w * 4];
        for (d, s) in dst.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
            let px = u32::from_ne_bytes([s[0], s[1], s[2], s[3]]);
            let (a, r, g, b) = ((px >> 24) as u8, (px >> 16) as u8, (px >> 8) as u8, px as u8);
            if a == 255 || a == 0 {
                d.copy_from_slice(&[r, g, b, a]);
            } else {
                let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
                d.copy_from_slice(&[un(r), un(g), un(b), a]);
            }
        }
    }
    out
}

// --- what WebKit says ---------------------------------------------------------------------------------

unsafe extern "C" fn on_damage(_w: P, _e: P, data: P) -> c_int {
    picture_due(id_of(data));
    0
}

unsafe extern "C" fn on_notify(_o: P, _spec: P, data: P) {
    refresh(id_of(data));
}

unsafe extern "C" fn on_load(wv: P, event: c_int, data: P) {
    // Started (0), redirected (1), committed (2): the blocker for the page's address, before
    // the page asks for anything (pkg2 K).
    if (0..=2).contains(&event)
        && let Some(v) = view(id_of(data))
    {
        // SAFETY: GTK thread, a live view.
        let uri = text(unsafe { (api().webkit_web_view_get_uri)(wv) });
        block::apply(&v, &uri, false);
        if event == 2 {
            lock(&v.shared).loads += 1;
        }
    }
    refresh(id_of(data));
}

fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: a NUL-terminated string WebKit owns, read at once.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// Reads the page's address, title, loading and history into the state.
fn refresh(id: u64) {
    let a = api();
    let Some(v) = view(id) else { return };
    // SAFETY: GTK thread, a live view.
    let (url, title, progress, loading, back, forward) = unsafe {
        (
            text((a.webkit_web_view_get_uri)(v.wv)),
            text((a.webkit_web_view_get_title)(v.wv)),
            (a.webkit_web_view_get_estimated_load_progress)(v.wv) as f32,
            (a.webkit_web_view_is_loading)(v.wv) != 0,
            (a.webkit_web_view_can_go_back)(v.wv) != 0,
            (a.webkit_web_view_can_go_forward)(v.wv) != 0,
        )
    };
    let mut s = lock(&v.shared);
    let mut changed = false;
    if !url.is_empty() && s.url != url {
        s.url = url;
        changed = true;
    }
    // A page without a title is called by its address.
    let title = if title.trim().is_empty() { s.url.clone() } else { title };
    if s.title != title {
        s.title = title;
        changed = true;
    }
    if (s.progress - progress).abs() > 0.01 || s.loading != loading || s.can_back != back || s.can_forward != forward {
        s.finished += u64::from(s.loading && !loading);
        s.progress = progress;
        s.loading = loading;
        s.can_back = back;
        s.can_forward = forward;
        changed = true;
    }
    drop(s);
    if changed {
        wake();
    }
}

unsafe extern "C" fn on_policy(wv: P, decision: P, kind: c_int, data: P) -> c_int {
    let a = api();
    let id = id_of(data);
    // SAFETY: GTK thread; the decision and what it points to live through the handler.
    unsafe {
        match kind {
            // Navigation (0) and a new window (1).
            0 | 1 => {
                let action = (a.webkit_navigation_policy_decision_get_navigation_action)(decision);
                let uri = text((a.webkit_uri_request_get_uri)((a.webkit_navigation_action_get_request)(action)));
                let gesture = (a.webkit_navigation_action_is_user_gesture)(action) != 0;
                if webshare::is_web(&uri) || webshare::page_internal(&uri) {
                    // Ctrl + click or a middle click on a link: a new tab of the pane (this page
                    // stays), as in a browser.
                    let tab = kind == 0
                        && gesture
                        && webshare::is_web(&uri)
                        && (a.webkit_navigation_action_get_navigation_type)(action) == 0
                        && ((a.webkit_navigation_action_get_mouse_button)(action) == 2 || (a.webkit_navigation_action_get_modifiers)(action) & CONTROL_MASK != 0);
                    if tab {
                        (a.webkit_policy_decision_ignore)(decision);
                        if let Some(v) = view(id) {
                            super::new_tab(&v.shared, uri);
                        }
                    } else if kind == 0 {
                        (a.webkit_policy_decision_use)(decision);
                    } else {
                        // No second window: a click's opens as a new tab of the pane, a page's own
                        // (no click) here.
                        (a.webkit_policy_decision_ignore)(decision);
                        if webshare::is_web(&uri) && gesture {
                            if let Some(v) = view(id) {
                                super::new_tab(&v.shared, uri);
                            }
                        } else if webshare::is_web(&uri) {
                            let c = CString::new(uri).unwrap_or_default();
                            (a.webkit_web_view_load_uri)(wv, c.as_ptr());
                        }
                    }
                } else {
                    (a.webkit_policy_decision_ignore)(decision);
                    if webshare::goes_outside(&uri) && gesture {
                        outside(id, Outside::link(uri));
                    }
                }
                1
            }
            // A response the view can't show: a download (the pane hands it to the browser only on
            // the owner's word: see `Outside`).
            2 => {
                // A PDF: the pane asks whether it goes into the notebook (into.rs).
                if notes::pdf_response(decision) {
                    let uri = text((a.webkit_uri_request_get_uri)((a.webkit_response_policy_decision_get_request)(decision)));
                    if webshare::is_web(&uri) {
                        (a.webkit_policy_decision_ignore)(decision);
                        outside(id, Outside::pdf(uri));
                        return 1;
                    }
                }
                if (a.webkit_response_policy_decision_is_mime_type_supported)(decision) != 0 {
                    return 0;
                }
                let uri = text((a.webkit_uri_request_get_uri)((a.webkit_response_policy_decision_get_request)(decision)));
                (a.webkit_policy_decision_ignore)(decision);
                if webshare::is_web(&uri) {
                    outside(id, Outside::download(uri));
                }
                1
            }
            _ => 0,
        }
    }
}

fn outside(id: u64, o: Outside) {
    if let Some(v) = view(id) {
        lock(&v.shared).outside.push(o);
        wake();
    }
}

unsafe extern "C" fn on_target(_wv: P, hit: P, _mods: c_uint, data: P) {
    // SAFETY: the hit test result lives through the handler.
    let ctx = unsafe { (api().webkit_hit_test_result_get_context)(hit) };
    let cursor = if ctx & (1 << 2) != 0 {
        Cursor::Pointer
    } else if ctx & (1 << 5) != 0 {
        Cursor::Text
    } else {
        Cursor::Default
    };
    let Some(v) = view(id_of(data)) else { return };
    let mut s = lock(&v.shared);
    if s.cursor != cursor {
        s.cursor = cursor;
        drop(s);
        wake();
    }
}

unsafe extern "C" fn on_context_menu(_wv: P, _menu: P, _event: P, _hit: P, _data: P) -> c_int {
    1
}

/// A page's file field asks for a file (pkg2 T): n0te asks the person ("Aus n0te" or a file of
/// their own, files.rs) and answers later ([`answer_chooser`]); no window of GTK's own.
unsafe extern "C" fn on_file_chooser(_wv: P, request: P, data: P) -> c_int {
    let a = api();
    let Some(v) = view(id_of(data)) else {
        // SAFETY: the request lives through the handler.
        unsafe { (a.webkit_file_chooser_request_cancel)(request) };
        return 1;
    };
    // One question at a time: an older one is answered with nothing.
    answer_chooser(&v, None);
    // SAFETY: the request lives through the handler; kept with a reference of ours until
    // answered. Its MIME types are a NULL-terminated array of C strings it owns.
    let (accept, multiple) = unsafe {
        v.chooser.set((a.g_object_ref)(request));
        let mut types = Vec::new();
        let list = (a.webkit_file_chooser_request_get_mime_types)(request);
        if !list.is_null() {
            let mut i = 0;
            while !(*list.add(i)).is_null() && i < 64 {
                types.push(CStr::from_ptr(*list.add(i)).to_string_lossy().into_owned());
                i += 1;
            }
        }
        (types.join(","), (a.webkit_file_chooser_request_get_select_multiple)(request) != 0)
    };
    lock(&v.shared).file_ask = Some((accept, multiple));
    wake();
    1
}

/// n0te's answer to the page's file field: these files (absolute paths), or none (cancelled).
fn answer_chooser(v: &View, paths: Option<Vec<PathBuf>>) {
    let request = v.chooser.replace(std::ptr::null_mut());
    if request.is_null() {
        return;
    }
    let a = api();
    let files: Vec<CString> = paths.unwrap_or_default().iter().filter(|p| p.is_absolute() && p.is_file()).filter_map(|p| CString::new(p.to_string_lossy().as_bytes()).ok()).collect();
    // SAFETY: GTK thread; our own reference to the request, given up here once.
    unsafe {
        if files.is_empty() {
            (a.webkit_file_chooser_request_cancel)(request);
        } else {
            let mut ptrs: Vec<*const c_char> = files.iter().map(|f| f.as_ptr()).collect();
            ptrs.push(std::ptr::null());
            (a.webkit_file_chooser_request_select_files)(request, ptrs.as_ptr());
        }
        (a.g_object_unref)(request);
    }
}

unsafe extern "C" fn on_script_dialog(_wv: P, _dialog: P, _data: P) -> c_int {
    1
}

unsafe extern "C" fn on_authenticate(_wv: P, request: P, _data: P) -> c_int {
    // SAFETY: the request lives through the handler.
    unsafe { (api().webkit_authentication_request_cancel)(request) };
    1
}

// --- into the notes (into.rs): n0te's own scripts, fresh pictures, cookies, PDFs ---------------------

/// The page's part of "Ganze Seite als Seiten" and "PDFs ins Notizbuch": functions found when
/// first asked for (an older WebKitGTK without some of them answers with an error, or without
/// cookies, instead of not loading at all).
mod notes {
    use super::*;

    #[allow(clippy::type_complexity)]
    struct Extra {
        jsc_value_to_string: Option<unsafe extern "C" fn(P) -> *mut c_char>,
        webkit_web_view_get_context: Option<unsafe extern "C" fn(P) -> P>,
        webkit_web_context_get_website_data_manager: Option<unsafe extern "C" fn(P) -> P>,
        webkit_website_data_manager_get_cookie_manager: Option<unsafe extern "C" fn(P) -> P>,
        webkit_cookie_manager_get_cookies: Option<unsafe extern "C" fn(P, *const c_char, P, AsyncReady, P)>,
        webkit_cookie_manager_get_cookies_finish: Option<unsafe extern "C" fn(P, P, *mut P) -> P>,
        soup_cookie_get_name: Option<unsafe extern "C" fn(P) -> *const c_char>,
        soup_cookie_get_value: Option<unsafe extern "C" fn(P) -> *const c_char>,
        soup_cookie_free: Option<unsafe extern "C" fn(P)>,
        g_list_free: Option<unsafe extern "C" fn(P)>,
        webkit_response_policy_decision_get_response: Option<unsafe extern "C" fn(P) -> P>,
        webkit_response_policy_decision_is_main_frame_main_resource: Option<unsafe extern "C" fn(P) -> c_int>,
        webkit_uri_response_get_mime_type: Option<unsafe extern "C" fn(P) -> *const c_char>,
        webkit_uri_response_get_suggested_filename: Option<unsafe extern "C" fn(P) -> *const c_char>,
    }

    // SAFETY: plain function pointers into loaded libraries (which stay loaded).
    unsafe impl Send for Extra {}
    unsafe impl Sync for Extra {}

    static EXTRA: OnceLock<Extra> = OnceLock::new();

    fn extra() -> &'static Extra {
        EXTRA.get_or_init(|| {
            let name = CString::new(LIBRARY).unwrap_or_default();
            // SAFETY: the library is loaded already (NOLOAD: the same handle, no second copy).
            let lib = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD) };
            fn sym<T: Copy>(lib: P, name: &str) -> Option<T> {
                if lib.is_null() {
                    return None;
                }
                let c = CString::new(name).ok()?;
                // SAFETY: dlsym on a live handle; the field's type is the function's.
                let p = unsafe { libc::dlsym(lib, c.as_ptr()) };
                // SAFETY: T is a function pointer type of pointer size.
                (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<P, T>(&p) })
            }
            macro_rules! load {
                ($($f:ident),* $(,)?) => { Extra { $($f: sym(lib, stringify!($f)),)* } };
            }
            load!(
                jsc_value_to_string,
                webkit_web_view_get_context,
                webkit_web_context_get_website_data_manager,
                webkit_website_data_manager_get_cookie_manager,
                webkit_cookie_manager_get_cookies,
                webkit_cookie_manager_get_cookies_finish,
                soup_cookie_get_name,
                soup_cookie_get_value,
                soup_cookie_free,
                g_list_free,
                webkit_response_policy_decision_get_response,
                webkit_response_policy_decision_is_main_frame_main_resource,
                webkit_uri_response_get_mime_type,
                webkit_uri_response_get_suggested_filename,
            )
        })
    }

    /// An answer on its way through GLib's callback (its data pointer).
    fn boxed<T>(answer: Answer<T>) -> P {
        Box::into_raw(Box::new(answer)) as P
    }

    /// The answer back from the data pointer (once).
    unsafe fn unboxed<T>(data: P) -> Answer<T> {
        // SAFETY: made by `boxed` with the same T, taken back once.
        *unsafe { Box::from_raw(data as *mut Answer<T>) }
    }

    /// Runs `js` in n0te's own world of the page (apart from its scripts); its answer as text.
    pub(super) fn script(v: &View, js: &str, answer: Answer<String>) {
        if extra().jsc_value_to_string.is_none() {
            let _ = answer.send(Err("WebKitGTK: jsc_value_to_string".into()));
            return;
        }
        let c = CString::new(js).unwrap_or_default();
        // SAFETY: GTK thread, a live view; the answer comes to `on_script` with its sender.
        unsafe { (api().webkit_web_view_evaluate_javascript)(v.wv, c.as_ptr(), -1, c"n0te".as_ptr(), std::ptr::null(), std::ptr::null_mut(), on_script, boxed(answer)) };
    }

    unsafe extern "C" fn on_script(source: P, result: P, data: P) {
        let a = api();
        // SAFETY: the sender `script` boxed.
        let answer: Answer<String> = unsafe { unboxed(data) };
        let mut error: P = std::ptr::null_mut();
        // SAFETY: the evaluation's own source and result; value and error are ours to free.
        let value = unsafe { (a.webkit_web_view_evaluate_javascript_finish)(source, result, &mut error) };
        if !error.is_null() {
            // SAFETY: a GError we own.
            unsafe { (a.g_error_free)(error) };
        }
        if value.is_null() {
            let _ = answer.send(Err("script failed".into()));
            return;
        }
        let text = match extra().jsc_value_to_string {
            // SAFETY: a JSCValue we own; the string is ours to g_free.
            Some(f) => unsafe {
                let p = f(value);
                let t = super::text(p);
                if !p.is_null() {
                    (a.g_free)(p as P);
                }
                t
            },
            None => String::new(),
        };
        // SAFETY: our reference.
        unsafe { (a.g_object_unref)(value) };
        let _ = answer.send(Ok(text));
    }

    /// A fresh picture of what shows (not the pane's last frame: one taken after what was asked before).
    pub(super) fn shot(v: &View, answer: Answer<(Vec<u8>, u32, u32)>) {
        // SAFETY: GTK thread, a live view; region VISIBLE (0), no selection (0).
        unsafe { (api().webkit_web_view_get_snapshot)(v.wv, 0, 0, std::ptr::null_mut(), on_shot, boxed(answer)) };
    }

    unsafe extern "C" fn on_shot(source: P, result: P, data: P) {
        let a = api();
        // SAFETY: the sender `shot` boxed.
        let answer: Answer<(Vec<u8>, u32, u32)> = unsafe { unboxed(data) };
        let mut error: P = std::ptr::null_mut();
        // SAFETY: the snapshot's own source and result; the surface is ours to destroy.
        let surface = unsafe { (a.webkit_web_view_get_snapshot_finish)(source, result, &mut error) };
        if !error.is_null() {
            // SAFETY: a GError we own.
            unsafe { (a.g_error_free)(error) };
        }
        if surface.is_null() {
            let _ = answer.send(Err("no picture".into()));
            return;
        }
        // SAFETY: an image surface; destroyed after reading.
        let pixels = unsafe { read_surface(surface) };
        unsafe { (a.cairo_surface_destroy)(surface) };
        let _ = answer.send(pixels.ok_or_else(|| "no picture".to_string()));
    }

    /// The page's cookies for `url` ("name=value; …"); "" when this WebKitGTK can't say.
    pub(super) fn cookies(v: &View, url: &str, answer: Answer<String>) {
        let x = extra();
        let (Some(context), Some(manager), Some(cookies), Some(get)) = (x.webkit_web_view_get_context, x.webkit_web_context_get_website_data_manager, x.webkit_website_data_manager_get_cookie_manager, x.webkit_cookie_manager_get_cookies) else {
            let _ = answer.send(Ok(String::new()));
            return;
        };
        let c = CString::new(url).unwrap_or_default();
        // SAFETY: GTK thread; the view's context, its data manager and cookie manager are the
        // view's (not ours to free); the answer comes to `on_cookies`.
        unsafe {
            let cm = cookies(manager(context(v.wv)));
            if cm.is_null() {
                let _ = answer.send(Ok(String::new()));
                return;
            }
            get(cm, c.as_ptr(), std::ptr::null_mut(), on_cookies, boxed(answer));
        }
    }

    #[repr(C)]
    struct GList {
        data: P,
        next: *mut GList,
        prev: *mut GList,
    }

    unsafe extern "C" fn on_cookies(source: P, result: P, data: P) {
        // SAFETY: the sender `cookies` boxed.
        let answer: Answer<String> = unsafe { unboxed(data) };
        let x = extra();
        let (Some(finish), Some(name), Some(value), Some(free), Some(list_free)) = (x.webkit_cookie_manager_get_cookies_finish, x.soup_cookie_get_name, x.soup_cookie_get_value, x.soup_cookie_free, x.g_list_free) else {
            let _ = answer.send(Ok(String::new()));
            return;
        };
        let mut error: P = std::ptr::null_mut();
        let mut out: Vec<String> = Vec::new();
        // SAFETY: the call's own source and result; the list and its cookies are ours to free.
        unsafe {
            let list = finish(source, result, &mut error) as *mut GList;
            if !error.is_null() {
                (api().g_error_free)(error);
            }
            let mut l = list;
            while !l.is_null() {
                let cookie = (*l).data;
                if !cookie.is_null() {
                    let (n, v) = (super::text(name(cookie)), super::text(value(cookie)));
                    if !n.is_empty() && !n.contains([';', '\r', '\n']) && !v.contains([';', '\r', '\n']) {
                        out.push(format!("{n}={v}"));
                    }
                    free(cookie);
                }
                l = (*l).next;
            }
            if !list.is_null() {
                list_free(list as P);
            }
        }
        let _ = answer.send(Ok(out.join("; ")));
    }

    /// Whether a response the page got is a PDF (core `webnotes::is_pdf`; the page itself, not
    /// one of its frames, when WebKitGTK can tell).
    pub(super) fn pdf_response(decision: P) -> bool {
        let x = extra();
        let (Some(response), Some(mime)) = (x.webkit_response_policy_decision_get_response, x.webkit_uri_response_get_mime_type) else { return false };
        // SAFETY: the decision and its response live through the handler.
        unsafe {
            if let Some(main) = x.webkit_response_policy_decision_is_main_frame_main_resource
                && main(decision) == 0
            {
                return false;
            }
            let r = response(decision);
            if r.is_null() {
                return false;
            }
            let name = x.webkit_uri_response_get_suggested_filename.map(|f| super::text(f(r))).unwrap_or_default();
            let uri = super::text((api().webkit_uri_request_get_uri)((api().webkit_response_policy_decision_get_request)(decision)));
            n0te_core::webnotes::is_pdf(&uri, &super::text(mime(r)), &name)
        }
    }
}

// --- pkg2 K: the blocker -----------------------------------------------------------------------------

/// The blocker in WebKitGTK (web/block.rs): the lists as WebKit's content filters (compiled by
/// WebKit once, kept in its store, added to each page's user content manager), the CSS that
/// hides what isn't blocked as a user style sheet (above the page's own rules), and the script
/// that undoes a cookie banner's scroll lock in n0te's own world. Each page gets what its address
/// asks for when a load starts; nothing where the blocker is off. Its functions are found when
/// first needed (a WebKitGTK without them shows pages unblocked). No count: WebKit doesn't say
/// what its filters blocked.
mod block {
    use super::*;
    use crate::web::block::{Active, WebKitRules};
    use std::sync::Arc;

    #[allow(clippy::type_complexity)]
    struct Api {
        webkit_web_view_get_user_content_manager: unsafe extern "C" fn(P) -> P,
        webkit_user_content_manager_add_filter: unsafe extern "C" fn(P, P),
        webkit_user_content_manager_remove_filter: unsafe extern "C" fn(P, P),
        webkit_user_content_filter_store_new: unsafe extern "C" fn(*const c_char) -> P,
        webkit_user_content_filter_store_save: unsafe extern "C" fn(P, *const c_char, P, P, AsyncReady, P),
        webkit_user_content_filter_store_save_finish: unsafe extern "C" fn(P, P, *mut P) -> P,
        webkit_user_content_filter_store_load: unsafe extern "C" fn(P, *const c_char, P, AsyncReady, P),
        webkit_user_content_filter_store_load_finish: unsafe extern "C" fn(P, P, *mut P) -> P,
        webkit_user_content_manager_add_style_sheet: unsafe extern "C" fn(P, P),
        webkit_user_content_manager_remove_style_sheet: unsafe extern "C" fn(P, P),
        webkit_user_style_sheet_new: unsafe extern "C" fn(*const c_char, c_int, c_int, *const *const c_char, *const *const c_char) -> P,
        webkit_user_style_sheet_unref: unsafe extern "C" fn(P),
        webkit_user_script_new_for_world: unsafe extern "C" fn(*const c_char, c_int, c_int, *const c_char, *const *const c_char, *const *const c_char) -> P,
        webkit_user_content_manager_add_script: unsafe extern "C" fn(P, P),
        webkit_user_content_manager_remove_script: unsafe extern "C" fn(P, P),
        webkit_user_script_unref: unsafe extern "C" fn(P),
        g_bytes_new: unsafe extern "C" fn(*const c_void, usize) -> P,
        g_bytes_unref: unsafe extern "C" fn(P),
    }

    // SAFETY: plain function pointers into loaded libraries (which stay loaded).
    unsafe impl Send for Api {}
    unsafe impl Sync for Api {}

    /// Tidying the store (older rules go once new ones are compiled); without them it only grows.
    #[allow(clippy::type_complexity)]
    struct Tidy {
        webkit_user_content_filter_store_fetch_identifiers: unsafe extern "C" fn(P, P, AsyncReady, P),
        webkit_user_content_filter_store_fetch_identifiers_finish: unsafe extern "C" fn(P, P) -> *mut *mut c_char,
        webkit_user_content_filter_store_remove: unsafe extern "C" fn(P, *const c_char, P, AsyncReady, P),
        webkit_user_content_filter_store_remove_finish: unsafe extern "C" fn(P, P, *mut P) -> c_int,
        g_strfreev: unsafe extern "C" fn(*mut *mut c_char),
    }

    // SAFETY: as above.
    unsafe impl Send for Tidy {}
    unsafe impl Sync for Tidy {}

    static API: OnceLock<Option<Api>> = OnceLock::new();
    static TIDY: OnceLock<Option<Tidy>> = OnceLock::new();

    fn tidy_api() -> Option<&'static Tidy> {
        TIDY.get_or_init(|| {
            let name = CString::new(LIBRARY).unwrap_or_default();
            // SAFETY: the library is loaded already (NOLOAD).
            let lib = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD) };
            if lib.is_null() {
                return None;
            }
            fn sym<T: Copy>(lib: P, name: &str) -> Option<T> {
                let c = CString::new(name).ok()?;
                // SAFETY: dlsym on a live handle; the field's type is the function's.
                let p = unsafe { libc::dlsym(lib, c.as_ptr()) };
                // SAFETY: T is a function pointer type of pointer size.
                (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<P, T>(&p) })
            }
            Some(Tidy {
                webkit_user_content_filter_store_fetch_identifiers: sym(lib, "webkit_user_content_filter_store_fetch_identifiers")?,
                webkit_user_content_filter_store_fetch_identifiers_finish: sym(lib, "webkit_user_content_filter_store_fetch_identifiers_finish")?,
                webkit_user_content_filter_store_remove: sym(lib, "webkit_user_content_filter_store_remove")?,
                webkit_user_content_filter_store_remove_finish: sym(lib, "webkit_user_content_filter_store_remove_finish")?,
                g_strfreev: sym(lib, "g_strfreev")?,
            })
        })
        .as_ref()
    }

    /// The store keeps only the rules in use now (the week's lists): the others go.
    fn tidy(store: P) {
        let Some(t) = tidy_api() else { return };
        // SAFETY: GTK thread; the store lives as long as the thread.
        unsafe { (t.webkit_user_content_filter_store_fetch_identifiers)(store, std::ptr::null_mut(), on_identifiers, std::ptr::null_mut()) };
    }

    unsafe extern "C" fn on_identifiers(source: P, result: P, _data: P) {
        let Some(t) = tidy_api() else { return };
        let Some(keep) = crate::web::block::active().and_then(|a| a.rules_to_keep()) else { return };
        // SAFETY: the store's own result: a NULL-terminated array of strings we free.
        unsafe {
            let ids = (t.webkit_user_content_filter_store_fetch_identifiers_finish)(source, result);
            if ids.is_null() {
                return;
            }
            let mut i = 0;
            while !(*ids.add(i)).is_null() {
                let id = super::text(*ids.add(i));
                if id.starts_with("n0te-") && !keep.contains(&id) {
                    (t.webkit_user_content_filter_store_remove)(source, *ids.add(i), std::ptr::null_mut(), on_removed, std::ptr::null_mut());
                }
                i += 1;
            }
            (t.g_strfreev)(ids);
        }
    }

    unsafe extern "C" fn on_removed(source: P, result: P, _data: P) {
        let Some(t) = tidy_api() else { return };
        let mut error: P = std::ptr::null_mut();
        // SAFETY: the store's own result.
        unsafe {
            (t.webkit_user_content_filter_store_remove_finish)(source, result, &mut error);
            if !error.is_null() {
                (super::api().g_error_free)(error);
            }
        }
    }

    fn api() -> Option<&'static Api> {
        API.get_or_init(|| {
            let name = CString::new(LIBRARY).unwrap_or_default();
            // SAFETY: the library is loaded already (NOLOAD: the same handle, no second copy).
            let lib = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD) };
            if lib.is_null() {
                return None;
            }
            fn sym<T: Copy>(lib: P, name: &str) -> Option<T> {
                let c = CString::new(name).ok()?;
                // SAFETY: dlsym on a live handle; the field's type is the function's.
                let p = unsafe { libc::dlsym(lib, c.as_ptr()) };
                // SAFETY: T is a function pointer type of pointer size.
                (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<P, T>(&p) })
            }
            macro_rules! load {
                ($($f:ident),* $(,)?) => { Some(Api { $($f: sym(lib, stringify!($f))?,)* }) };
            }
            load!(
                webkit_web_view_get_user_content_manager,
                webkit_user_content_manager_add_filter,
                webkit_user_content_manager_remove_filter,
                webkit_user_content_filter_store_new,
                webkit_user_content_filter_store_save,
                webkit_user_content_filter_store_save_finish,
                webkit_user_content_filter_store_load,
                webkit_user_content_filter_store_load_finish,
                webkit_user_content_manager_add_style_sheet,
                webkit_user_content_manager_remove_style_sheet,
                webkit_user_style_sheet_new,
                webkit_user_style_sheet_unref,
                webkit_user_script_new_for_world,
                webkit_user_content_manager_add_script,
                webkit_user_content_manager_remove_script,
                webkit_user_script_unref,
                g_bytes_new,
                g_bytes_unref,
            )
        })
        .as_ref()
    }

    /// A content filter: being compiled, ready (WebKit's object, kept for the thread's life),
    /// or WebKit refused it.
    enum Filter {
        Compiling,
        Ready(usize),
        Failed,
    }

    /// What a page has of the blocker: for which version and host, the filters, the style sheet
    /// and the script added to its user content manager.
    #[derive(Default)]
    struct Applied {
        version: u64,
        host: String,
        filters: Vec<usize>,
        sheet: usize,
        script: usize,
    }

    thread_local! {
        static FILTERS: RefCell<HashMap<String, Filter>> = RefCell::new(HashMap::new());
        static APPLIED: RefCell<HashMap<u64, Applied>> = RefCell::new(HashMap::new());
        /// WebKit's filter store (its folder, the object).
        static STORE: RefCell<Option<(PathBuf, usize)>> = const { RefCell::new(None) };
    }

    /// A page's host as the CSS depends on it (with "www.", which some rules name).
    fn host(url: &str) -> String {
        url.split_once("://").map_or("", |(_, r)| r).split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").to_lowercase()
    }

    /// The blocker for page `v` at `url`: what it had goes, what the address asks for comes (the
    /// same version and host again: nothing, unless `force`).
    pub(super) fn apply(v: &View, url: &str, force: bool) {
        let Some(b) = api() else { return };
        let active = crate::web::block::active();
        let version = active.as_ref().map_or(0, |a| a.version);
        let host = host(url);
        let old = APPLIED.with(|m| m.borrow_mut().remove(&v.id)).unwrap_or_default();
        if !force && old.version == version && old.host == host {
            APPLIED.with(|m| m.borrow_mut().insert(v.id, old));
            return;
        }
        let mut now = Applied { version, host, ..Applied::default() };
        // SAFETY: GTK thread, a live view; what was added is removed with the same manager and
        // released once (filters are the thread's, never released).
        unsafe {
            let ucm = (b.webkit_web_view_get_user_content_manager)(v.wv);
            for f in &old.filters {
                (b.webkit_user_content_manager_remove_filter)(ucm, *f as P);
            }
            if old.sheet != 0 {
                (b.webkit_user_content_manager_remove_style_sheet)(ucm, old.sheet as P);
                (b.webkit_user_style_sheet_unref)(old.sheet as P);
            }
            if old.script != 0 {
                (b.webkit_user_content_manager_remove_script)(ucm, old.script as P);
                (b.webkit_user_script_unref)(old.script as P);
            }
            if let Some(a) = active.as_ref().filter(|_| webshare::is_web(url)) {
                for r in a.rules_for(url) {
                    match FILTERS.with(|f| f.borrow().get(&r.id).map(|f| match f {
                        Filter::Ready(p) => Some(*p),
                        _ => None,
                    })) {
                        Some(Some(f)) => {
                            (b.webkit_user_content_manager_add_filter)(ucm, f as P);
                            now.filters.push(f);
                        }
                        Some(None) => {}
                        None => compile(a, r),
                    }
                }
                if let Some(c) = a.cosmetic(url) {
                    if let Some(css) = CString::new(c.css).ok().filter(|c| !c.is_empty()) {
                        // All frames, the user's level: above the page's own rules.
                        let sheet = (b.webkit_user_style_sheet_new)(css.as_ptr(), 0, 0, std::ptr::null(), std::ptr::null());
                        if !sheet.is_null() {
                            (b.webkit_user_content_manager_add_style_sheet)(ucm, sheet);
                            now.sheet = sheet as usize;
                        }
                    }
                    if c.unlock {
                        let js = CString::new(format!("({})();", n0te_core::blocker::UNLOCK_JS)).unwrap_or_default();
                        // The top frame, at the document's end, in n0te's own world.
                        let script = (b.webkit_user_script_new_for_world)(js.as_ptr(), 1, 1, c"n0te".as_ptr(), std::ptr::null(), std::ptr::null());
                        if !script.is_null() {
                            (b.webkit_user_content_manager_add_script)(ucm, script);
                            now.script = script as usize;
                        }
                    }
                }
            }
        }
        APPLIED.with(|m| m.borrow_mut().insert(v.id, now));
    }

    /// Page `v` closes: what it had is let go of.
    pub(super) fn forget(v: &View) {
        let Some(old) = APPLIED.with(|m| m.borrow_mut().remove(&v.id)) else { return };
        let Some(b) = api() else { return };
        // SAFETY: GTK thread; our own references.
        unsafe {
            if old.sheet != 0 {
                (b.webkit_user_style_sheet_unref)(old.sheet as P);
            }
            if old.script != 0 {
                (b.webkit_user_script_unref)(old.script as P);
            }
        }
    }

    /// The blocker changed (or a filter is ready): every page anew.
    pub(super) fn changed() {
        let views: Vec<Rc<View>> = VIEWS.with(|m| m.borrow().values().cloned().collect());
        for v in views {
            // SAFETY: GTK thread, a live view.
            let url = text(unsafe { (super::api().webkit_web_view_get_uri)(v.wv) });
            let url = if url.is_empty() { lock(&v.shared).url.clone() } else { url };
            apply(&v, &url, true);
        }
    }

    /// WebKit's filter store in `dir` (made once).
    fn store(dir: &std::path::Path) -> Option<P> {
        let b = api()?;
        if let Some(s) = STORE.with(|s| s.borrow().as_ref().filter(|(d, _)| d == dir).map(|(_, p)| *p)) {
            return Some(s as P);
        }
        let _ = std::fs::create_dir_all(dir);
        let path = CString::new(dir.to_string_lossy().as_bytes()).ok()?;
        // SAFETY: GTK thread; the store lives as long as the thread.
        let s = unsafe { (b.webkit_user_content_filter_store_new)(path.as_ptr()) };
        if s.is_null() {
            return None;
        }
        STORE.with(|st| *st.borrow_mut() = Some((dir.to_path_buf(), s as usize)));
        Some(s)
    }

    /// What a compile is about (handed through WebKit's callbacks).
    struct Job {
        rules: Arc<WebKitRules>,
        store: usize,
    }

    /// Filter `r` from WebKit's store, else compiled into it; the pages get it when it's ready.
    fn compile(a: &Active, r: Arc<WebKitRules>) {
        let Some(b) = api() else { return };
        let Some(store) = store(&a.store) else { return };
        FILTERS.with(|f| f.borrow_mut().insert(r.id.clone(), Filter::Compiling));
        let id = CString::new(r.id.clone()).unwrap_or_default();
        let job = Box::into_raw(Box::new(Job { rules: r, store: store as usize }));
        // SAFETY: GTK thread; the job comes back to `on_loaded` once.
        unsafe { (b.webkit_user_content_filter_store_load)(store, id.as_ptr(), std::ptr::null_mut(), on_loaded, job as P) };
    }

    unsafe extern "C" fn on_loaded(source: P, result: P, data: P) {
        let Some(b) = api() else { return };
        // SAFETY: our job, handed over once.
        let job = unsafe { Box::from_raw(data as *mut Job) };
        let mut error: P = std::ptr::null_mut();
        // SAFETY: the store's own result.
        let filter = unsafe { (b.webkit_user_content_filter_store_load_finish)(source, result, &mut error) };
        if !error.is_null() {
            // SAFETY: a GError we own.
            unsafe { (super::api().g_error_free)(error) };
        }
        if !filter.is_null() {
            ready(&job.rules.id, filter);
            return;
        }
        // Not in the store yet: compiled now (WebKit does it aside).
        let json = job.rules.take_json();
        if json.is_empty() {
            FILTERS.with(|f| f.borrow_mut().insert(job.rules.id.clone(), Filter::Failed));
            return;
        }
        let json = json.as_bytes();
        let id = CString::new(job.rules.id.clone()).unwrap_or_default();
        let store = job.store as P;
        // SAFETY: the bytes are copied into the GBytes; the job comes back to `on_saved` once.
        unsafe {
            let bytes = (b.g_bytes_new)(json.as_ptr() as *const c_void, json.len());
            (b.webkit_user_content_filter_store_save)(store, id.as_ptr(), bytes, std::ptr::null_mut(), on_saved, Box::into_raw(job) as P);
            (b.g_bytes_unref)(bytes);
        }
    }

    unsafe extern "C" fn on_saved(source: P, result: P, data: P) {
        let Some(b) = api() else { return };
        // SAFETY: our job, handed over once.
        let job = unsafe { Box::from_raw(data as *mut Job) };
        let mut error: P = std::ptr::null_mut();
        // SAFETY: the store's own result.
        let filter = unsafe { (b.webkit_user_content_filter_store_save_finish)(source, result, &mut error) };
        if !error.is_null() {
            // SAFETY: a GError we own.
            unsafe { (super::api().g_error_free)(error) };
        }
        if filter.is_null() {
            FILTERS.with(|f| f.borrow_mut().insert(job.rules.id.clone(), Filter::Failed));
            return;
        }
        ready(&job.rules.id, filter);
        // New rules compiled: the older ones go from the store.
        tidy(job.store as P);
    }

    fn ready(id: &str, filter: P) {
        FILTERS.with(|f| f.borrow_mut().insert(id.to_string(), Filter::Ready(filter as usize)));
        changed();
    }

    /// Whether WebKit's filters of the blocker now are all ready (tests wait for them).
    pub(super) fn filters_ready() -> bool {
        let Some(a) = crate::web::block::active() else { return true };
        a.rules.iter().all(|r| FILTERS.with(|f| matches!(f.borrow().get(&r.id), Some(Filter::Ready(_) | Filter::Failed))))
    }
}

/// Whether WebKit's filters of the blocker are compiled (asked on the GTK thread; tests wait
/// for it).
pub(super) fn block_filters_ready() -> bool {
    if !matches!(THREAD.get(), Some(Ok(_))) {
        return false;
    }
    let (tx, rx) = mpsc::channel::<bool>();
    unsafe extern "C" fn ask(data: P) -> c_int {
        // SAFETY: the sender handed over below, once.
        let tx = unsafe { Box::from_raw(data as *mut mpsc::Sender<bool>) };
        let _ = tx.send(block::filters_ready());
        0
    }
    // SAFETY: g_timeout_add may be called from any thread; `ask` runs once on the GTK thread.
    unsafe { (api().g_timeout_add)(0, ask, Box::into_raw(Box::new(tx)) as P) };
    rx.recv_timeout(Duration::from_secs(5)).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_of_input_drops_the_oldest_and_keeps_everything_else() {
        let input = |id: u64, n: u32| Job::Do(id, Command::Input(WebInput::Text(n.to_string())));
        let mut q = std::collections::VecDeque::new();
        push(&mut q, Job::Do(1, Command::Navigate("https://x.org/".into())));
        push(&mut q, input(2, 0));
        let mut most = 0;
        for n in 0..5000 {
            most = most.max(push(&mut q, input(1, n)));
            if n == 2500 {
                push(&mut q, Job::Do(1, Command::Resize(10, 10, 1.0)));
            }
        }
        assert_eq!(most, MAX_BACKLOG);
        let ones: Vec<&Job> = q.iter().filter(|j| j.is_input_for(1)).collect();
        assert_eq!(ones.len(), MAX_BACKLOG, "page 1: only the newest inputs wait");
        assert!(matches!(ones.last(), Some(Job::Do(_, Command::Input(WebInput::Text(t)))) if t == "4999"));
        assert!(matches!(q.front(), Some(Job::Do(1, Command::Navigate(_)))), "navigating is never dropped");
        assert!(q.iter().any(|j| matches!(j, Job::Do(1, Command::Resize(..)))), "nor resizing");
        assert!(q.iter().any(|j| j.is_input_for(2)), "another page's input stays");
        // A flood of moves after a click: the moves go, the click and the typing stay.
        let mut q = std::collections::VecDeque::new();
        let pointer = |phase| Job::Do(3, Command::Input(WebInput::Pointer { phase, x: 1.0, y: 1.0, button: Button::Left, mods: Mods::NONE }));
        push(&mut q, pointer(Phase::Down));
        push(&mut q, pointer(Phase::Up));
        for _ in 0..5000 {
            assert!(push(&mut q, pointer(Phase::Move)) <= MAX_BACKLOG);
        }
        push(&mut q, input(3, 7));
        assert!(matches!(q.front(), Some(Job::Do(3, Command::Input(WebInput::Pointer { phase: Phase::Down, .. })))), "the click stays");
        assert!(matches!(q.get(1), Some(Job::Do(3, Command::Input(WebInput::Pointer { phase: Phase::Up, .. })))));
        assert!(matches!(q.back(), Some(Job::Do(3, Command::Input(WebInput::Text(_))))), "the typing stays");
        assert_eq!(q.len(), MAX_BACKLOG);
    }

    #[test]
    fn cairo_pixels_become_straight_rgba() {
        // One opaque red pixel, one half-transparent premultiplied white, then 4 bytes of
        // padding (stride 12).
        let red = 0xFFFF_0000u32.to_ne_bytes();
        let half = 0x8080_8080u32.to_ne_bytes();
        let src = [red, half, [9, 9, 9, 9]].concat();
        assert_eq!(argb_to_rgba(&src, 2, 1, 12), vec![255, 0, 0, 255, 255, 255, 255, 128]);
    }
}
