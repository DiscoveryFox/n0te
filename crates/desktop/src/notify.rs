//! The system's notifications (0.52.0): video downloads say how far they are and when they are
//! done, also while n0te is behind other windows.
//!
//! - Linux: the desktop's notification service (org.freedesktop.Notifications) through `gdbus`
//!   (part of GLib, there wherever WebKitGTK is): one notification per download, replaced as it
//!   goes on (a progress hint where the service shows one), then "Video geladen".
//! - Windows: a toast (WinRT) for the end of a download; n0te's id is registered for the user
//!   (HKCU\Software\Classes\AppUserModelId) so Windows shows it without a Start menu entry.
//! - The iPad: nothing (no downloads there).
//!
//! Off until the real app turns them on ([`enable`]): tests and tools never show any. All of it
//! runs on one thread of its own, in order, never on the UI's.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};

static ON: AtomicBool = AtomicBool::new(false);

/// Turns notifications on (the app's `run_as`; never in tests).
pub fn enable() {
    ON.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// One notification of a download (`key`: the download's number).
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub key: u64,
    pub summary: String,
    pub body: String,
    /// How far (0–100) while it runs; None: no bar.
    pub progress: Option<u8>,
    /// The last word about it (done or failed): shown normally, not quietly.
    pub last: bool,
}

enum Job {
    Show(Note),
    Close(u64),
}

fn worker() -> Option<&'static Mutex<Sender<Job>>> {
    static TX: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("n0te-notify".into())
            .spawn(move || {
                let mut ids: HashMap<u64, u32> = HashMap::new();
                for job in rx {
                    match job {
                        Job::Show(n) => {
                            let id = show_now(&n, ids.get(&n.key).copied().unwrap_or(0));
                            match id {
                                Some(id) if !n.last => {
                                    ids.insert(n.key, id);
                                }
                                _ => {
                                    ids.remove(&n.key);
                                }
                            }
                        }
                        Job::Close(key) => {
                            if let Some(id) = ids.remove(&key) {
                                close_now(id);
                            }
                        }
                    }
                }
            })
            .ok()?;
        Some(Mutex::new(tx))
    })
    .as_ref()
}

/// Shows (or replaces) the notification of download `n.key`; nothing while they are off.
pub fn show(n: Note) {
    if !enabled() {
        return;
    }
    if let Some(tx) = worker() {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(Job::Show(n));
    }
}

/// Takes the notification of download `key` away (it was stopped).
pub fn close(key: u64) {
    if !enabled() {
        return;
    }
    if let Some(tx) = worker() {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(Job::Close(key));
    }
}

// --- Linux: org.freedesktop.Notifications through gdbus ------------------------------------------

/// `s` as a GVariant string in its text form (`'…'`): quotes and backslashes escaped, control
/// characters as `\uXXXX` — whatever a title says, gdbus reads it as that text and nothing else.
pub fn gvariant_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// gdbus's arguments for Notify (typed, so they read the same whether or not the service tells
/// its method's types).
pub fn notify_args(n: &Note, replaces: u32) -> Vec<String> {
    let mut hints = vec![format!("'desktop-entry': <{}>", gvariant_str("n0te")), format!("'urgency': <byte {}>", if n.last { 1 } else { 0 })];
    if let Some(p) = n.progress {
        hints.push(format!("'value': <int32 {}>", p.min(100)));
    }
    if !n.last {
        hints.push("'transient': <true>".into());
    }
    let mut a: Vec<String> = ["call", "--session", "--timeout", "5", "--dest", "org.freedesktop.Notifications", "--object-path", "/org/freedesktop/Notifications", "--method", "org.freedesktop.Notifications.Notify"].iter().map(|s| s.to_string()).collect();
    a.push(gvariant_str("n0te"));
    a.push(format!("uint32 {replaces}"));
    a.push(gvariant_str("n0te"));
    a.push(gvariant_str(&clip(&n.summary, 200)));
    // (The body may be read as markup — Quickshell, GNOME, KDE, dunst do: "Q&A" stays text.)
    a.push(gvariant_str(&markup_text(&clip(&n.body, 400))));
    a.push("@as []".into());
    a.push(format!("@a{{sv}} {{{}}}", hints.join(", ")));
    a.push("int32 -1".into());
    a
}

/// `s` as text in a notification body that may be read as markup: `& < >` as entities.
pub fn markup_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// The id gdbus printed: `(uint32 17,)`.
pub fn parse_id(out: &str) -> Option<u32> {
    let t = out.trim();
    let rest = t.strip_prefix("(uint32 ")?;
    rest.split([',', ')']).next()?.trim().parse().ok()
}

#[cfg(target_os = "linux")]
fn gdbus(args: &[String]) -> Option<String> {
    use std::process::{Command, Stdio};
    let out = Command::new("gdbus").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(target_os = "linux")]
fn show_now(n: &Note, replaces: u32) -> Option<u32> {
    gdbus(&notify_args(n, replaces)).and_then(|o| parse_id(&o))
}

#[cfg(target_os = "linux")]
fn close_now(id: u32) {
    let args: Vec<String> = ["call", "--session", "--timeout", "5", "--dest", "org.freedesktop.Notifications", "--object-path", "/org/freedesktop/Notifications", "--method", "org.freedesktop.Notifications.CloseNotification"].iter().map(|s| s.to_string()).chain(std::iter::once(format!("uint32 {id}"))).collect();
    let _ = gdbus(&args);
}

// --- Windows: a toast ----------------------------------------------------------------------------

/// n0te's id for its toasts.
#[cfg(windows)]
const AUMID: &str = "n0te.Desktop";

/// XML text: `& < > " '` escaped.
pub fn xml_text(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&apos;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// A toast's XML: its title and line.
pub fn toast_xml(summary: &str, body: &str) -> String {
    format!("<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>", xml_text(&clip(summary, 200)), xml_text(&clip(body, 400)))
}

#[cfg(windows)]
fn register() {
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegSetValueExW};
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let path = wide(&format!("Software\\Classes\\AppUserModelId\\{AUMID}"));
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: plain registry calls with NUL-terminated wide strings; the key is closed.
        unsafe {
            if RegCreateKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, std::ptr::null(), &mut key, std::ptr::null_mut()) == 0 {
                let name = wide("DisplayName");
                let value = wide("n0te");
                RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, value.as_ptr() as *const u8, (value.len() * 2) as u32);
                RegCloseKey(key);
            }
        }
    });
}

#[cfg(windows)]
fn show_now(n: &Note, _replaces: u32) -> Option<u32> {
    // Only the last word (done, failed): a toast for every step would pile up in the centre.
    if !n.last {
        return Some(0);
    }
    register();
    let toast = || -> windows::core::Result<()> {
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
        use windows::core::HSTRING;
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(toast_xml(&n.summary, &n.body)))?;
        let t = ToastNotification::CreateToastNotification(&doc)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))?.Show(&t)
    };
    // SAFETY: this thread's COM/WinRT apartment (the notifier's own thread).
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let _ = toast();
    None
}

#[cfg(windows)]
fn close_now(_id: u32) {}

#[cfg(not(any(target_os = "linux", windows)))]
fn show_now(_n: &Note, _replaces: u32) -> Option<u32> {
    None
}

#[cfg(not(any(target_os = "linux", windows)))]
fn close_now(_id: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_reach_gdbus_as_text_whatever_they_say() {
        assert_eq!(gvariant_str("Vorlesung 3"), "'Vorlesung 3'");
        assert_eq!(gvariant_str("it's \\ <b>"), r"'it\'s \\ <b>'");
        assert_eq!(gvariant_str("a\nb\u{0}"), r"'a\u000ab\u0000'");
        assert_eq!(gvariant_str("Grüße 🎬"), "'Grüße 🎬'");
        let n = Note { key: 3, summary: "Video wird geladen".into(), body: "Titel'); rm -rf /".into(), progress: Some(140), last: false };
        let a = notify_args(&n, 17);
        assert_eq!(&a[..2], ["call", "--session"]);
        assert!(a.contains(&"uint32 17".to_string()) && a.contains(&"int32 -1".to_string()) && a.contains(&"@as []".to_string()));
        assert!(a.contains(&r"'Titel\'); rm -rf /'".to_string()), "{a:?}");
        let hints = a.iter().find(|x| x.starts_with("@a{sv}")).unwrap();
        assert!(hints.contains("'value': <int32 100>") && hints.contains("<byte 0>") && hints.contains("'transient': <true>"), "{hints}");
        let done = notify_args(&Note { progress: None, last: true, ..n }, 0);
        let hints = done.iter().find(|x| x.starts_with("@a{sv}")).unwrap();
        assert!(!hints.contains("value") && hints.contains("<byte 1>") && !hints.contains("transient"), "{hints}");
        assert_eq!(parse_id("(uint32 17,)\n"), Some(17));
        let qa = notify_args(&Note { key: 4, summary: "Q&A".into(), body: "Q&A <live>".into(), progress: None, last: true }, 0);
        assert!(qa.contains(&"'Q&A'".to_string()) && qa.contains(&"'Q&amp;A &lt;live&gt;'".to_string()), "{qa:?}");
        assert_eq!(parse_id("Error: nope"), None);
        assert_eq!(toast_xml("A & B", "<x>\"'"), "<toast><visual><binding template=\"ToastGeneric\"><text>A &amp; B</text><text>&lt;x&gt;&quot;&apos;</text></binding></visual></toast>");
    }

    #[test]
    fn off_unless_the_app_turns_them_on() {
        // Nothing here turns them on: tests and tools never show any.
        assert!(!enabled());
        show(Note { key: 1, summary: "x".into(), body: String::new(), progress: None, last: true });
        close(1);
    }
}
