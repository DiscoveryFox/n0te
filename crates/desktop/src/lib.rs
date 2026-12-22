//! n0te laptop app (iced 0.14): the library and the notebook view on the local n0te library,
//! laid out and drawn like on the tablet; `.n0te` bundles carry notebooks between devices.

pub mod app;
pub mod beside;
pub mod bar;
pub mod bar_editor;
pub mod bar_skin;
pub mod blocks;
pub mod board_pages;
pub mod clip_image;
pub mod cloud_ui;
pub mod crash;
pub mod decor;
pub mod demo;
pub mod dialogs;
pub mod editor;
pub mod friends_api;
pub mod formula_ui;
pub mod gestures;
// 1.0 pkg M: guests and invite menus, the join dialog; the hold menu (card, bar, ring).
pub mod guests;
pub mod hold;
pub mod handover;
pub mod i18n;
pub mod importer;
pub mod indexer;
pub mod images;
pub mod inkpic;
pub mod ios;
pub mod laser_ui;
pub mod latex;
pub mod library;
pub mod looks;
pub mod libsearch;
pub mod live;
pub mod markdown;
pub mod ocr;
pub mod me;
pub mod mdstyle;
// 0.52.0: the system's notifications (video downloads).
pub mod new_notebook;
pub mod notify;
pub mod page_menu;
pub mod pages;
pub mod palette;
pub mod pdf;
pub mod pdf_pick;
pub mod plots;
pub mod saver;
pub mod search;
pub mod settings;
pub mod settings_ui;
// 1.0 Einstellungen (pkg E): the seven kinds of rows; where each setting lives here.
pub mod rows;
pub mod settings_map;
pub mod shared_page;
pub mod share_map;
pub mod shelf;
pub mod slides;
pub mod snip;
pub mod sidebar;
pub mod split;
pub mod tablet;
// pkg G: own devices working together (device page, Weitermachen, copy, two views).
pub mod together;
// pkg F2: friends (their page, the chat, notes on pages, sharing).
pub mod friends;
pub mod theme;
pub mod tour;
pub mod turned_text;
#[cfg(feature = "typst-math")]
pub mod typst_math;
pub mod ui;
// pkg2 V: video notes
pub mod video;
pub mod updater;
pub mod web;
pub mod webcam;
pub mod webpages;
pub mod webcards;
pub mod widgets;
pub mod workshop;
// pkg2 D: downloading videos (yt-dlp)
pub mod ytdlp;

pub use app::{App, Message};

/// Which of the two programs this is: the same app, set up for keyboard and mouse ("n0te
/// Laptop", the `n0te` binary) or for pen and touch ("n0te Tablet", `n0te-tablet`, the port of
/// the Android tablet app).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Laptop,
    Tablet,
}

static MODE: std::sync::OnceLock<Mode> = std::sync::OnceLock::new();

/// The program's mode (Laptop unless [`run_as`] said otherwise; tests run as Laptop).
pub fn mode() -> Mode {
    *MODE.get().unwrap_or(&Mode::Laptop)
}

static START_LINK: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// An invite link the program was started with (`n0te://invite/…` or its web form, e.g. a click
/// on it in the browser: the installers register n0te:// for the apps). The join dialog opens
/// with it; joining still takes a click.
pub fn set_start_link(link: &str) {
    if let Some(l) = invite_in(link).or_else(|| friends::code_in(link)) {
        let _ = START_LINK.set(l);
    }
}

/// The web form of an invite link, before its `#` (see n0te-sync's `WEB_INVITE_PREFIX`).
const WEB_INVITE: &str = "https://discoveryfox.github.io/n0te/j";

/// The invite link in `text` as `n0te://invite/<code>`: the link itself or its web form
/// (`https://discoveryfox.github.io/n0te/j#<code>`), also inside a sentence or with a full stop
/// behind it; None if there is none. Older n0te-sync versions read the `n0te://` form only.
pub fn invite_in(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let code_at = |at: usize| -> Option<String> {
        let code: String = text[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        (!code.is_empty()).then(|| format!("n0te://invite/{code}"))
    };
    if let Some(i) = lower.find("n0te://invite/") {
        return code_at(i + "n0te://invite/".len());
    }
    let i = lower.find(WEB_INVITE)? + WEB_INVITE.len();
    let rest = &lower[i..];
    let rest_at = |skip: usize| i + skip;
    let at = if rest.starts_with(".html#") {
        rest_at(6)
    } else if rest.starts_with("/#") {
        rest_at(2)
    } else if rest.starts_with('#') {
        rest_at(1)
    } else {
        return None;
    };
    code_at(at)
}

/// A file given on the command line: a path, or a `file://` URL (the launcher's `%u` passes
/// those for files on some desktops).
pub fn file_arg(arg: &std::ffi::OsStr) -> Option<std::path::PathBuf> {
    let Some(url) = arg.to_str().and_then(|s| s.strip_prefix("file://")) else { return Some(std::path::PathBuf::from(arg)) };
    // file:///home/… or file://localhost/home/…, percent-encoded.
    let path = url.strip_prefix("localhost").unwrap_or(url);
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1).and_then(|b| hex(*b)), bytes.get(i + 2).and_then(|b| hex(*b))) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok().map(std::path::PathBuf::from)
}

pub fn start_link() -> Option<&'static str> {
    START_LINK.get().map(String::as_str)
}

/// Sets the program's mode before the app starts (false if it was set already). [`run_as`]
/// does this; tests of n0te Tablet call it first.
pub fn set_mode(mode: Mode) -> bool {
    MODE.set(mode).is_ok() || self::mode() == mode
}

/// Which writer of the library this program is (see `Library::open_as`): n0te Laptop and n0te
/// Tablet may run at once on one machine, and two writers with one Loro peer id make clashing
/// edits; so n0te Tablet writes as "tablet", n0te Laptop as the app ("").
pub fn library_role() -> &'static str {
    match mode() {
        Mode::Laptop => "",
        Mode::Tablet => "tablet",
    }
}

/// The program's name as people see it: window title, menus.
pub fn app_name() -> &'static str {
    match mode() {
        // On Linux the laptop app has always been plain "n0te".
        Mode::Laptop if cfg!(target_os = "linux") => "n0te",
        Mode::Laptop => "n0te Laptop",
        Mode::Tablet => "n0te Tablet",
    }
}

/// Runs the laptop app in a window. `import`: a `.n0te` file to import first (from the command line).
pub fn run(import: Option<std::path::PathBuf>) -> iced::Result {
    run_as(Mode::Laptop, import)
}

/// The smallest window (logical px).
pub const MIN_WINDOW: (f32, f32) = (480.0, 400.0);

/// Runs the app as `mode` (see [`Mode`]).
pub fn run_as(mode: Mode, import: Option<std::path::PathBuf>) -> iced::Result {
    set_mode(mode);
    // The real app shows the system's notifications (tests never do).
    notify::enable();
    // The iPad: the sync service is part of the app, from the start.
    if ios::supported() {
        live::start_service();
    }
    // Invite links clicked while n0te runs come here (see main: a second start hands them over).
    handover::listen(mode);
    let root = app::default_root();
    let mut app = iced::application(move || App::boot_with(root.clone(), import.clone()), App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        // Small enough for half a 2-in-1's screen (a window snapped to one side): the bars wrap
        // onto more rows, the library's sidebar folds away, the settings' sections go on top.
        .window(iced::window::Settings { icon: window_icon(mode), exit_on_close_request: false, min_size: Some(iced::Size::new(MIN_WINDOW.0, MIN_WINDOW.1)), ..Default::default() })
        .window_size((1440.0, 900.0))
        .antialiasing(true)
        .default_font(theme::BODY_FACE);
    for font in theme::FONT_DATA {
        app = app.font(font);
    }
    // The iPad: system fonts for the characters n0te's fonts don't have.
    for font in ios::fallback_fonts() {
        app = app.font(font);
    }
    let r = app.run();
    // Pages still being stored go to disk before the program ends.
    saver::flush();
    // Windows: once handwriting was read, the program ends here (the last thing done).
    tablet::recognize::end_program(r.is_ok());
    r
}

/// The program's own icon for its windows (Windows, X11; Wayland takes it from the .desktop
/// file): the white page for n0te Laptop, the red nib for n0te Tablet. Rendered from
/// packaging/icons/*.svg by packaging/icons/render.sh.
pub fn window_icon(mode: Mode) -> Option<iced::window::Icon> {
    let png: &[u8] = match mode {
        Mode::Laptop => include_bytes!("../../../packaging/icons/n0te-laptop.png"),
        Mode::Tablet => include_bytes!("../../../packaging/icons/n0te-tablet.png"),
    };
    iced::window::icon::from_file_data(png, None).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_links_are_found_in_both_forms() {
        let code = "AAECAwQF-_x9";
        let want = Some(format!("n0te://invite/{code}"));
        for t in [
            format!("n0te://invite/{code}"),
            format!("Hier: N0TE://invite/{code}."),
            format!("https://discoveryfox.github.io/n0te/j#{code}"),
            format!("Komm dazu: https://discoveryfox.github.io/n0te/j.html#{code} (bis Freitag)"),
            format!("https://discoveryfox.github.io/n0te/j/#{code}"),
        ] {
            assert_eq!(invite_in(&t), want, "{t}");
        }
        for t in ["n0te://invite/", "https://discoveryfox.github.io/n0te/j", "https://discoveryfox.github.io/n0te/jx#AAAA", "https://example.org/n0te/j#AAAA", "/home/me/Notizen.n0te", "ÄÖÜ n0te://invite/ä"] {
            assert_eq!(invite_in(t), None, "{t}");
        }
    }

    #[test]
    fn file_urls_on_the_command_line_are_paths() {
        use std::ffi::OsStr;
        use std::path::PathBuf;
        assert_eq!(file_arg(OsStr::new("/home/me/a.n0te")), Some(PathBuf::from("/home/me/a.n0te")));
        assert_eq!(file_arg(OsStr::new("file:///home/me/Mein%20Heft.n0te")), Some(PathBuf::from("/home/me/Mein Heft.n0te")));
        assert_eq!(file_arg(OsStr::new("file://localhost/tmp/%C3%A4.n0te")), Some(PathBuf::from("/tmp/ä.n0te")));
        assert_eq!(file_arg(OsStr::new("file:///tmp/100%.n0te")), Some(PathBuf::from("/tmp/100%.n0te")));
    }

    #[test]
    fn both_programs_have_a_window_icon() {
        assert!(window_icon(Mode::Laptop).is_some());
        assert!(window_icon(Mode::Tablet).is_some());
    }
}
