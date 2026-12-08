//! The iPad app's side of iPadOS (n0te Tablet on iPadOS; the app is the `n0te-tablet` binary in
//! an .app, see packaging/ios). winit gives the window, touches and the on-screen keyboard; this
//! adds what the Android app gets from Android and n0te Tablet on Windows from Windows:
//!
//! - links and files opened with n0te (an invite link tapped in Messages, a PDF or `.n0te`
//!   shared to n0te, "Open in n0te" in Files), and files picked in Files ([`pick_files`]),
//!   arrive as [`Event`]s through [`subscription`];
//! - [`open`] hands a file to the share sheet (save to Files, AirDrop, mail …) and a link to
//!   the browser (`n0te_platform::open_path` lands there);
//! - the Apple Pencil's double tap and squeeze ([`Event::PencilTap`], as the system's
//!   Apple Pencil settings say), the pencil itself goes through `tablet::pen` like the Windows
//!   pen;
//! - how much of the window the keyboard and the screen's rounded corners / home indicator
//!   take ([`insets`], [`Event::Keyboard`]);
//! - pages still being stored go to disk when n0te goes to the background (iOS may end it
//!   there without asking).
//!
//! Everywhere else these do nothing ([`supported`] is false), so the app needs no `cfg`s.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use iced::futures::channel::mpsc;
use iced::{Padding, Subscription};

#[cfg(target_os = "ios")]
mod imp;
#[cfg(target_os = "ios")]
mod auth;
#[cfg(target_os = "ios")]
pub(crate) mod cloudio;
#[cfg(target_os = "ios")]
pub(crate) mod files;
#[cfg(target_os = "ios")]
pub(crate) mod vision;
#[cfg(target_os = "ios")]
pub(crate) use imp::swizzle;
#[cfg(target_os = "ios")]
pub(crate) use imp::view as root_view;

/// What iPadOS tells the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An invite link opened with n0te (`n0te://invite/…`, or its web form).
    Link(String),
    /// A file opened with n0te or picked in Files: a copy in the app's own folder.
    File(PathBuf),
    /// The Apple Pencil was double-tapped or squeezed: what the system setting says to do.
    PencilTap(PencilAction),
    /// The on-screen keyboard now covers this much of the window's bottom (logical px; 0:
    /// hidden).
    Keyboard(f32),
    /// A folder picked for the cloud (iCloud Drive): its path, a bookmark to reach it again
    /// after a restart (base64), and its name as shown.
    Folder { path: String, bookmark: String, name: String },
}

/// What a double tap / squeeze of the Apple Pencil should do (Settings › Apple Pencil).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PencilAction {
    /// "Switch between current tool and eraser".
    Eraser,
    /// "Switch between current tool and last used".
    Previous,
    /// "Show color palette" / ink attributes / tool palette.
    Palette,
}

/// Whether this is the iPad app (else nothing here does anything).
pub fn supported() -> bool {
    cfg!(target_os = "ios")
}

struct Shared {
    tx: Option<mpsc::UnboundedSender<Event>>,
    /// Events from before the app listened (a link the app was started with).
    early: Vec<Event>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { tx: None, early: Vec::new() });

/// Tells the app (or keeps it until the app listens).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn send(e: Event) {
    let Ok(mut s) = SHARED.lock() else { return };
    if let Some(tx) = &s.tx
        && tx.unbounded_send(e.clone()).is_ok()
    {
        return;
    }
    s.tx = None;
    // Keyboard heights only matter as they are now.
    if matches!(e, Event::Keyboard(_)) {
        s.early.retain(|x| !matches!(x, Event::Keyboard(_)));
    }
    s.early.push(e);
}

/// What iPadOS tells the app, as it happens (and what it told before anyone listened).
pub fn subscription() -> Subscription<Event> {
    if !supported() {
        return Subscription::none();
    }
    Subscription::run(|| {
        let (tx, rx) = mpsc::unbounded();
        if let Ok(mut s) = SHARED.lock() {
            for e in s.early.drain(..) {
                let _ = tx.unbounded_send(e);
            }
            s.tx = Some(tx);
        }
        rx
    })
}

/// Lets the person pick PDFs, `.n0te` notebooks or design files in Files; each picked file
/// arrives as [`Event::File`] (a copy of it). Nothing happens elsewhere.
pub fn pick_files() {
    #[cfg(target_os = "ios")]
    files::pick();
}

/// Lets the person pick (or make) a folder in Files, for the cloud: iCloud Drive. It arrives as
/// [`Event::Folder`]. Nothing happens elsewhere.
pub fn pick_folder() {
    #[cfg(target_os = "ios")]
    files::pick_folder();
}

/// Signs in to Google or Microsoft in the system's sign-in sheet (the app stays in front, so
/// the sync service inside it catches the answer). Nothing happens elsewhere.
pub fn sign_in(url: &str) {
    #[cfg(target_os = "ios")]
    auth::sign_in(url);
    #[cfg(not(target_os = "ios"))]
    let _ = url;
}

/// Opens `target`: a link in the browser, a file in the share sheet. Err off iOS.
pub fn open(target: &std::ffi::OsStr) -> std::io::Result<()> {
    #[cfg(target_os = "ios")]
    {
        files::open(target)
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = target;
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "not iOS"))
    }
}

/// The edges of the window the app should keep its controls out of: the screen's rounded
/// corners and the home indicator (safe area), and below that the on-screen keyboard while it
/// shows. Zero elsewhere.
pub fn insets() -> Padding {
    #[cfg(target_os = "ios")]
    {
        imp::insets()
    }
    #[cfg(not(target_os = "ios"))]
    {
        Padding::ZERO
    }
}

/// The person's first preferred language on the iPad ("de-DE", "en-GB" …); None elsewhere.
pub fn preferred_language() -> Option<String> {
    #[cfg(target_os = "ios")]
    {
        objc2_foundation::NSLocale::preferredLanguages().firstObject().map(|l| l.to_string())
    }
    #[cfg(not(target_os = "ios"))]
    {
        None
    }
}

/// The device's name for paired devices and guests ("iPad"; iPadOS only gives apps the model).
pub fn device_name() -> String {
    #[cfg(target_os = "ios")]
    {
        imp::device_name()
    }
    #[cfg(not(target_os = "ios"))]
    {
        "iPad".to_string()
    }
}

/// The iPad: system fonts as fallbacks for what n0te's own fonts lack (arrows, symbols, other
/// scripts). Elsewhere fontdb finds the system's fonts itself; on iOS there is no font folder
/// to scan, so CoreText says where a few are and they are read once (a few MB). Empty
/// elsewhere.
pub fn fallback_fonts() -> Vec<&'static [u8]> {
    #[cfg(target_os = "ios")]
    {
        imp::fallback_fonts()
    }
    #[cfg(not(target_os = "ios"))]
    {
        Vec::new()
    }
}

/// Before the app starts (from `main`, on the main thread): what has to be in place before
/// UIKit launches (the application class that receives opened links and files) and the
/// opener for `n0te_platform::open_path`.
pub fn before_launch() {
    #[cfg(target_os = "ios")]
    imp::before_launch();
}

/// Once the window is there (main thread; `view` is winit's `UIView`): keyboard and safe
/// area, the background save, the Apple Pencil's double tap / squeeze. The pencil's strokes
/// are hooked by `tablet::pen::attach` itself.
///
/// # Safety
/// `view` must be the live `UIView` of the app's window, called on the main thread.
#[cfg(target_os = "ios")]
pub unsafe fn attach(view: *mut std::ffi::c_void) {
    unsafe { imp::attach(view) }
}

/// A file's name without anything that could leave a folder.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn safe_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c }).collect();
    let n = n.trim_start_matches('.').trim();
    if n.is_empty() { "Datei".to_string() } else { n.to_string() }
}

/// A free path for `name` in `dir` ("x.pdf", "x 2.pdf", …).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn free_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (2..).map(|i| dir.join(format!("{stem} {i}{ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opened_files_keep_safe_names_and_never_overwrite() {
        assert_eq!(safe_name("Skript.pdf"), "Skript.pdf");
        assert_eq!(safe_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_name(".hidden"), "hidden");
        assert_eq!(safe_name("  "), "Datei");
        let dir = std::env::temp_dir().join(format!("n0te-ios-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_path(&dir, "a.pdf"), dir.join("a.pdf"));
        std::fs::write(dir.join("a.pdf"), b"x").unwrap();
        assert_eq!(free_path(&dir, "a.pdf"), dir.join("a 2.pdf"));
        std::fs::write(dir.join("a 2.pdf"), b"x").unwrap();
        assert_eq!(free_path(&dir, "a.pdf"), dir.join("a 3.pdf"));
        std::fs::write(dir.join("noext"), b"x").unwrap();
        assert_eq!(free_path(&dir, "noext"), dir.join("noext 2"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn events_before_anyone_listens_are_kept_and_keyboard_heights_only_as_they_are_now() {
        // No subscriber in tests: everything waits in `early`.
        send(Event::Link("n0te://invite/abc".into()));
        send(Event::Keyboard(300.0));
        send(Event::Keyboard(0.0));
        let s = SHARED.lock().unwrap();
        assert!(s.early.contains(&Event::Link("n0te://invite/abc".into())));
        assert_eq!(s.early.iter().filter(|e| matches!(e, Event::Keyboard(_))).count(), 1);
        assert!(s.early.contains(&Event::Keyboard(0.0)));
    }
}
