//! Pictures onto pages (both programs): picked in the file dialog or from the recent ones
//! (Pictures, Screenshots, Downloads, Desktop), dropped on the window, pasted from the system
//! clipboard. Each becomes what n0te stores, as the Android app's `Images.prepare` does: turned
//! upright, at most [`MAX_SIDE`] px on its long side, on white, a JPEG; then a blob of the library
//! and an image object on the page (placed by `n0te_core::pictures::place`).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The file endings taken as pictures (what the `image` crate here decodes; HEIC isn't).
pub const EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "jfif", "webp", "gif", "bmp"];

/// The long side of a stored picture at most (px), as on the tablet.
pub const MAX_SIDE: u32 = 3200;

/// Bigger files aren't read (a picture that size is no photo).
const MAX_BYTES: u64 = 80 * 1024 * 1024;

/// Pictures larger than this on a side, or with more pixels, are refused before a pixel is
/// decoded (a small file may claim 60000 × 60000 px: gigabytes once decoded).
pub const MAX_DECODE_SIDE: u32 = 12_000;
pub const MAX_DECODE_PIXELS: u64 = 100_000_000;
/// What decoding may allocate at most.
const MAX_ALLOC: u64 = 640 * 1024 * 1024;

/// The decoder for `bytes`, refused when the picture claims to be too big (see
/// [`MAX_DECODE_SIDE`]); with the decoder's own allocation limits set too.
fn decoder(bytes: &[u8]) -> Result<impl image::ImageDecoder + '_, String> {
    use image::{ImageDecoder, ImageReader};
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODE_SIDE);
    limits.max_image_height = Some(MAX_DECODE_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let too_big = || crate::i18n::tr("Das Bild ist zu groß").to_string();
    let decoder = reader.into_decoder().map_err(|e| if matches!(e, image::ImageError::Limits(_)) { too_big() } else { e.to_string() })?;
    let (w, h) = decoder.dimensions();
    if w > MAX_DECODE_SIDE || h > MAX_DECODE_SIDE || w as u64 * h as u64 > MAX_DECODE_PIXELS || decoder.total_bytes() > MAX_ALLOC {
        return Err(too_big());
    }
    Ok(decoder)
}

/// A picture made ready to store: JPEG bytes and its size (px).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub jpeg: Vec<u8>,
    pub w: u32,
    pub h: u32,
    /// Where it came from, when from the web (pkg2 Q: kept with the picture).
    pub source: Option<n0te_core::websource::Source>,
}

/// Whether `p` ends like a picture n0te takes.
pub fn is_picture(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// A picture's bytes (any format above) as n0te stores it.
pub fn prepare(bytes: &[u8]) -> Result<Prepared, String> {
    prepare_at_most(bytes, MAX_SIDE)
}

/// [`prepare`] at most `side` px on its long side (a link card's small picture: pkg2 Q).
pub fn prepare_at_most(bytes: &[u8], side: u32) -> Result<Prepared, String> {
    use image::{DynamicImage, ImageDecoder};
    let mut decoder = decoder(bytes)?;
    // A photo taken sideways says so in its EXIF data.
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    let side = side.clamp(16, MAX_SIDE);
    if img.width().max(img.height()) > side {
        img = img.resize(side, side, image::imageops::FilterType::Triangle);
    }
    img.apply_orientation(orientation);
    // Transparent parts on white (JPEG has no alpha; the page is white).
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(w, h);
    for (d, s) in rgb.pixels_mut().zip(rgba.pixels()) {
        let a = s[3] as u32;
        *d = image::Rgb([0, 1, 2].map(|i| ((s[i] as u32 * a + 255 * (255 - a) + 127) / 255) as u8));
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92).encode_image(&rgb).map_err(|e| e.to_string())?;
    Ok(Prepared { jpeg, w, h, source: None })
}

/// A small picture of the file `p` for the dialog (at most `side` px): RGBA and its size; none
/// for what isn't readable or is too big.
pub fn thumbnail(p: &Path, side: u32) -> Option<(Vec<u8>, u32, u32)> {
    if std::fs::metadata(p).ok()?.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(p).ok()?;
    let img = image::DynamicImage::from_decoder(decoder(&bytes).ok()?).ok()?;
    let t = img.thumbnail(side, side).to_rgba8();
    let (w, h) = t.dimensions();
    Some((t.into_raw(), w, h))
}

/// A stored picture's bytes as a small picture (at most `side` px wide or high): RGBA and its
/// size; none for what can't be read or is too big (pkg2 K: the library's page cards).
pub fn small(bytes: &[u8], side: u32) -> Option<(Vec<u8>, u32, u32)> {
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let img = image::DynamicImage::from_decoder(decoder(bytes).ok()?).ok()?;
    let t = img.thumbnail(side, side).to_rgba8();
    let (w, h) = t.dimensions();
    Some((t.into_raw(), w, h))
}

/// A picture file as n0te stores it.
pub fn prepare_file(p: &Path) -> Result<Prepared, String> {
    let size = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(crate::i18n::tr("Das Bild ist zu groß").to_string());
    }
    prepare(&std::fs::read(p).map_err(|e| e.to_string())?)
}

/// Where pictures usually are: Pictures (and its Screenshots), Downloads, the desktop.
fn picture_dirs() -> Vec<PathBuf> {
    use n0te_platform::paths;
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut bases: Vec<PathBuf> = paths::home().into_iter().collect();
    // Windows keeps Pictures beside the desktop, in OneDrive too.
    if let Some(parent) = paths::desktop().and_then(|d| d.parent().map(Path::to_path_buf)) {
        bases.push(parent);
    }
    for base in bases {
        for name in ["Pictures", "Bilder"] {
            dirs.push(base.join(name));
            dirs.push(base.join(name).join("Screenshots"));
        }
    }
    dirs.extend([paths::downloads(), paths::desktop()].into_iter().flatten());
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
    dirs
}

/// The newest pictures there (at most 40, newest first): the list that always works, even
/// where no file dialog does.
pub fn recent() -> Vec<(PathBuf, SystemTime)> {
    let mut out = Vec::new();
    for dir in picture_dirs() {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if is_picture(&p)
                && let Ok(m) = e.metadata().and_then(|m| m.modified())
            {
                out.push((p, m));
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out.truncate(40);
    out
}

/// The system clipboard's picture, if it holds one: Windows (the PNG format, else the bitmap),
/// Linux (wl-paste or xclip). Elsewhere none.
pub fn clipboard() -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        win::clipboard_picture()
    }
    #[cfg(all(unix, not(target_os = "ios"), not(target_os = "macos")))]
    {
        let run = |cmd: &str, args: &[&str]| run_capped(cmd, args, std::time::Duration::from_secs(3), MAX_BYTES as usize);
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            && let Some(types) = run("wl-paste", &["--list-types"])
        {
            let types = String::from_utf8_lossy(&types).to_string();
            let t = ["image/png", "image/jpeg", "image/webp", "image/bmp"].into_iter().find(|t| types.lines().any(|l| l.trim() == *t))?;
            return run("wl-paste", &["--no-newline", "--type", t]);
        }
        run("xclip", &["-selection", "clipboard", "-t", "image/png", "-o"])
    }
    #[cfg(not(any(windows, all(unix, not(target_os = "ios"), not(target_os = "macos")))))]
    {
        None
    }
}

/// What `cmd args` writes to stdout, if it ends well within `wait` and writes at most `cap`
/// bytes (a clipboard helper that hangs or pours out gigabytes is stopped).
#[cfg(all(unix, not(target_os = "ios"), not(target_os = "macos")))]
fn run_capped(cmd: &str, args: &[&str], wait: std::time::Duration, cap: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut child = std::process::Command::new(cmd).args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let n = (&mut out).take(cap as u64 + 1).read_to_end(&mut buf).ok();
        n.map(|_| buf)
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if started.elapsed() < wait => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let buf = reader.join().ok().flatten()?;
    (status?.success() && !buf.is_empty() && buf.len() <= cap).then_some(buf)
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows_sys::Win32::System::Ole::CF_DIB;

    /// The bytes of clipboard format `format` (None: not there).
    unsafe fn bytes_of(format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open; the handle stays valid until it is closed.
        unsafe {
            if IsClipboardFormatAvailable(format) == 0 {
                return None;
            }
            let h = GetClipboardData(format);
            if h.is_null() {
                return None;
            }
            let size = GlobalSize(h);
            // A picture that size is no photo (and decoding it isn't tried).
            if size == 0 || size as u64 > super::MAX_BYTES {
                return None;
            }
            let p = GlobalLock(h) as *const u8;
            if p.is_null() {
                return None;
            }
            let out = std::slice::from_raw_parts(p, size).to_vec();
            GlobalUnlock(h);
            Some(out)
        }
    }

    /// The picture on the clipboard: its PNG (browsers, the snipping tool), else its bitmap
    /// with a file header in front (what the `image` crate reads as BMP).
    pub fn clipboard_picture() -> Option<Vec<u8>> {
        let png: Vec<u16> = "PNG".encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: plain clipboard calls, closed again before returning.
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let png_format = RegisterClipboardFormatW(png.as_ptr());
            let out = (png_format != 0).then(|| bytes_of(png_format)).flatten().or_else(|| bytes_of(CF_DIB as u32).and_then(|dib| super::bmp_from_dib(&dib)));
            CloseClipboard();
            out
        }
    }
}

/// A BMP file from a device-independent bitmap (a BITMAPINFOHEADER, maybe colour masks or a
/// palette, then the pixels): the 14-byte file header in front.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn bmp_from_dib(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let header = u32::from_le_bytes(dib[0..4].try_into().ok()?) as usize;
    let bits = u16::from_le_bytes(dib[14..16].try_into().ok()?) as usize;
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    let used = u32::from_le_bytes(dib[32..36].try_into().ok()?) as usize;
    // BI_BITFIELDS after a plain 40-byte header: three masks follow it.
    let masks = if header == 40 && compression == 3 { 12 } else { 0 };
    let palette = if bits <= 8 { 4 * if used == 0 { 1 << bits } else { used } } else { 4 * used };
    let offset = 14 + header + masks + palette;
    let mut out = Vec::with_capacity(14 + dib.len());
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(offset as u32).to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

// --- the dialog and putting pictures on the page -------------------------------------------------

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Point, Task};

use crate::app::{App, Message, Screen};
use crate::i18n::{tr, trf};
use crate::theme::{self, p};
use crate::ui::{self, Kind};

/// The picture dialog and where pictures go.
#[derive(Debug, Default)]
pub struct State {
    /// The dialog shows.
    pub open: bool,
    /// Where they go (window point: the page's hold menu); None: the middle of the view.
    pub at: Option<Point>,
    /// The newest pictures in the usual folders (read when the dialog opens).
    pub recent: Vec<(PathBuf, SystemTime)>,
    /// Their small pictures, made off the UI thread (by path).
    pub thumbs: std::collections::HashMap<PathBuf, iced::widget::image::Handle>,
    /// Pictures being made ready (in the background).
    pub busy: bool,
    /// The last ones put on a page (when, which sheet, how many): more right after go a little
    /// further down and right (several files dropped at once).
    last: Option<(std::time::Instant, String, usize)>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The dialog: open (where the pictures go: a window point, or the middle of the view), closed.
    Open(Option<Point>),
    Close,
    /// "Datei wählen …": the system's file dialog.
    Pick,
    /// These files onto the page (picked, from the list, dropped on the window).
    Insert(Vec<PathBuf>),
    /// The system clipboard's picture onto the page (Ctrl+V).
    Paste,
    /// pkg G: the picture on the clipboard is ink from another device: set in as ink.
    Ink,
    /// Made ready in the background: the pictures (or why not).
    Ready(Vec<Result<Prepared, String>>),
    /// The small pictures of the recent ones, made in the background (path, RGBA, size).
    Thumbs(Vec<(PathBuf, Vec<u8>, u32, u32)>),
}

fn pm(m: Msg) -> Message {
    Message::Picture(m)
}

/// "Bild einfügen": a file from the system's dialog, or one of the newest pictures.
pub fn dialog(app: &App) -> Element<'_, Message> {
    let st = &app.picture;
    let head = row![theme::heading(tr("Bild einfügen"), 22.0), Space::new().width(Length::Fill), ui::btn(tr("Schließen"), Kind::Quiet).on_press(pm(Msg::Close))].align_y(Alignment::Center);
    let pick = container(ui::btn(tr("Datei wählen …"), Kind::Primary).on_press_maybe((!st.busy).then(|| pm(Msg::Pick)))).id(pick_id());
    let mut col = column![head, row![pick, Space::new().width(12), text("PNG, JPEG, WebP, GIF, BMP").size(12).color(p().muted)].align_y(Alignment::Center), theme::caption(tr("Zuletzt"))].spacing(12);
    if st.recent.is_empty() {
        col = col.push(text(tr("Keine Bilder in Bilder, Downloads oder auf dem Schreibtisch.")).size(13).color(p().muted));
    }
    let mut list = column![].spacing(2);
    for (i, (path, _)) in st.recent.iter().take(20).enumerate() {
        let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let dir = path.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        // Its small picture once made (decoding 20 photos whole on the UI thread froze it).
        let thumb: Element<'_, Message> = match st.thumbs.get(path) {
            Some(h) => iced::widget::image(h.clone()).width(44).height(34).content_fit(iced::ContentFit::Cover).into(),
            None => container(crate::ui::glyph(crate::ui::Glyph::Picture, p().muted, 20.0)).center_x(44).center_y(34).into(),
        };
        list = list.push(
            container(
                button(row![thumb, column![text(crate::library::fit(&name, 48)).size(14), text(dir).size(11.5).font(theme::meta_font()).color(p().muted)].spacing(1)].spacing(14).align_y(Alignment::Center))
                    .padding([6, 10])
                    .width(Length::Fill)
                    .on_press_maybe((!st.busy).then(|| pm(Msg::Insert(vec![path.clone()]))))
                    .style(ui::item_style(false)),
            )
            .id(recent_id(i)),
        );
    }
    col = col.push(scrollable(list).style(theme::scroll_dark).height(Length::Shrink));
    col = col.push(text(tr("Oder Bilder ins Fenster ziehen, oder mit Strg+V einfügen.")).size(12).color(p().muted));
    container(col).padding(24).width(600).max_height(640).style(theme::panel).into()
}

/// "Datei wählen …" in the dialog.
pub fn pick_id() -> iced::widget::Id {
    iced::widget::Id::new("n0te-picture-pick")
}

/// The `i`-th of the newest pictures in the dialog.
pub fn recent_id(i: usize) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-picture-{i}"))
}

impl App {
    pub(crate) fn on_picture(&mut self, m: Msg) -> Task<Message> {
        match m {
            Msg::Open(at) => {
                if self.read_only() {
                    self.say(tr("Nur lesen: einfügen kann, wer dich eingeladen hat"));
                    return Task::none();
                }
                self.close_panels();
                self.picture.open = true;
                self.picture.at = at;
                self.picture.recent = recent();
                let todo: Vec<PathBuf> = self.picture.recent.iter().take(20).map(|(p, _)| p.clone()).filter(|p| !self.picture.thumbs.contains_key(p)).collect();
                if !todo.is_empty() {
                    return Task::perform(crate::dialogs::off_thread(move || todo.into_iter().filter_map(|p| thumbnail(&p, 96).map(|(rgba, w, h)| (p, rgba, w, h))).collect::<Vec<_>>()), |t| pm(Msg::Thumbs(t)));
                }
            }
            Msg::Close => self.picture.open = false,
            Msg::Thumbs(list) => {
                for (p, rgba, w, h) in list {
                    self.picture.thumbs.insert(p, iced::widget::image::Handle::from_rgba(w, h, rgba));
                }
            }
            Msg::Pick => {
                return Task::perform(crate::dialogs::off_thread(|| crate::dialogs::pick_files(tr("Bild einfügen"), &[(tr("Bilder"), &EXTENSIONS[..])], true)), |files| pm(Msg::Insert(files)));
            }
            Msg::Insert(files) => {
                if files.is_empty() {
                    return Task::none();
                }
                if !matches!(self.screen, Screen::Notebook(_)) {
                    self.say(tr("Bilder kommen auf die Seiten eines offenen Notizbuchs"));
                    return Task::none();
                }
                if self.read_only() {
                    self.say(tr("Nur lesen: einfügen kann, wer dich eingeladen hat"));
                    return Task::none();
                }
                self.picture.open = false;
                self.picture.busy = true;
                return Task::perform(crate::dialogs::off_thread(move || files.iter().map(|f| prepare_file(f)).collect::<Vec<_>>()), |r| pm(Msg::Ready(r)));
            }
            Msg::Paste => {
                self.picture.busy = true;
                // pkg G: ink copied on another device lies on the clipboard as its picture: in
                // n0te it goes in as ink.
                let came = self.together.came.clone();
                return Task::perform(
                    crate::dialogs::off_thread(move || match (clipboard(), came) {
                        (Some(b), Some(c)) if crate::together::is_ink(&c, &b) => None,
                        (b, _) => Some(vec![b.ok_or_else(String::new).and_then(|b| prepare(&b))]),
                    }),
                    |r| pm(r.map_or(Msg::Ink, Msg::Ready)),
                );
            }
            Msg::Ink => {
                self.picture.busy = false;
                return self.handle(Message::Tablet(crate::tablet::Msg::Paste));
            }
            Msg::Ready(list) => {
                self.picture.busy = false;
                let mut ok = Vec::new();
                let mut why = None;
                for r in list {
                    match r {
                        Ok(p) => ok.push(p),
                        Err(e) if !e.is_empty() => why = Some(e),
                        Err(_) => {}
                    }
                }
                // pkg2 Q: no picture, but a web address copied: it goes in as a link card.
                if ok.is_empty() && why.is_none() {
                    return iced::clipboard::read().map(|t| Message::Web(crate::web::pane::Msg::Q(crate::web::fromweb::Msg::Pasted(t))));
                }
                if ok.is_empty() {
                    self.say(match why {
                        Some(e) => trf("Bild nicht lesbar: {}", &[&e]),
                        None => tr("Kein Bild in der Zwischenablage").to_string(),
                    });
                    return Task::none();
                }
                self.put_pictures(ok);
                self.picture.at = None;
            }
        }
        Task::none()
    }

    /// Pictures onto the page where they were asked for (the hold menu's spot), else the page
    /// in the middle of the view: each a blob of the library and an image there.
    pub(crate) fn put_pictures(&mut self, list: Vec<Prepared>) {
        let Some(o) = self.pane() else { return };
        let c = o.camera;
        let view = iced::Rectangle::new(c.origin, c.viewport);
        let at = match self.picture.at {
            Some(p) => c.to_page(view, p),
            None => Point::new(c.x + c.viewport.width / c.zoom / 2.0, c.y + c.viewport.height / c.zoom / 2.0),
        };
        let Some(page) = o.pages.sheet_at(at.x, at.y).or_else(|| o.pages.index_of_number(o.pages.current_number(&c)).map(|i| &o.pages.pages[i].placed)).cloned() else { return };
        if page.spec.background == n0te_core::notebook::Background::Text && !page.is_board() {
            self.say(tr("Auf einer Textseite geht das nicht: Bilder gehören auf Papierseiten"));
            return;
        }
        let (mut cx, mut cy) = (at.x - page.rect.x0, at.y - page.rect.y0);
        if !page.is_board() {
            cx = cx.clamp(0.0, page.rect.width().max(0.0));
            cy = cy.clamp(0.0, page.rect.height().max(0.0));
        }
        // Right after others on the same page: a little further on, so they don't cover each other.
        let now = std::time::Instant::now();
        let before = match &self.picture.last {
            Some((t, s, n)) if *s == page.sheet_id && now.duration_since(*t).as_secs_f32() < 3.0 => *n,
            _ => 0,
        };
        let mut put = 0;
        for (i, pic) in list.iter().enumerate() {
            let blob = match self.lib.put_blob(&pic.jpeg) {
                Ok(b) => b,
                Err(e) => {
                    self.say(trf("Speichern fehlgeschlagen: {}", &[&e]));
                    continue;
                }
            };
            let off = 24.0 * (before + i) as f32;
            let (x, y, w, h) = n0te_core::pictures::place(page.rect.width(), page.rect.height(), page.is_board(), pic.w, pic.h, cx + off, cy + off, 0.6);
            // From the web: with its source (pkg2 Q).
            let added = match &pic.source {
                Some(src) => self.edit_sheet(&page.sheet_id, |s| s.add_image_from(&blob, x, y, w, h, src).map(|_| ())),
                None => self.edit_sheet(&page.sheet_id, |s| s.add_image(&blob, x, y, w, h).map(|_| ())),
            };
            if added {
                put += 1;
            }
        }
        self.picture.last = Some((now, page.sheet_id.clone(), before + put));
        if put > 0 {
            self.say(if put == 1 { tr("Bild eingefügt").to_string() } else { trf("{} Bilder eingefügt", &[&put]) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn a_picture_is_stored_as_a_jpeg_on_white_at_most_so_big() {
        let p = prepare(&png(40, 20, [255, 0, 0, 255])).expect("a png");
        assert_eq!((p.w, p.h), (40, 20));
        assert_eq!(&p.jpeg[..2], &[0xFF, 0xD8], "a JPEG");
        // Transparent becomes white.
        let p = prepare(&png(8, 8, [0, 0, 0, 0])).unwrap();
        let back = image::load_from_memory(&p.jpeg).unwrap().to_rgb8();
        assert!(back.get_pixel(4, 4)[0] > 240, "{:?}", back.get_pixel(4, 4));
        // Big ones shrink to MAX_SIDE on the long side.
        let p = prepare(&png(MAX_SIDE * 2, 100, [0, 0, 255, 255])).unwrap();
        assert_eq!(p.w, MAX_SIDE);
        assert!(prepare(b"no picture").is_err());
        assert!(is_picture(Path::new("a/b.JPG")) && is_picture(Path::new("x.webp")) && !is_picture(Path::new("x.pdf")));
    }

    #[test]
    fn a_picture_claiming_a_huge_size_is_refused_before_decoding() {
        // A BMP header saying 60000 × 60000 px at 24 bits (10 GB decoded), no pixels behind it.
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&60_000i32.to_le_bytes());
        dib.extend_from_slice(&60_000i32.to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&24u16.to_le_bytes());
        dib.extend_from_slice(&[0; 24]);
        let bmp = bmp_from_dib(&dib).unwrap();
        assert_eq!(prepare(&bmp), Err(crate::i18n::tr("Das Bild ist zu groß").to_string()));
        // A PNG whose header claims 50000 × 50000 px (only the header: a few dozen bytes).
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let mut ihdr = b"IHDR".to_vec();
        ihdr.extend_from_slice(&50_000u32.to_be_bytes());
        ihdr.extend_from_slice(&50_000u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        png.extend_from_slice(&13u32.to_be_bytes());
        let crc = crc32(&ihdr);
        png.extend_from_slice(&ihdr);
        png.extend_from_slice(&crc.to_be_bytes());
        assert!(prepare(&png).is_err(), "refused, not decoded");
        // Within the limits (11000 × 2 px): read.
        let p = prepare(&{
            let img = image::RgbaImage::from_pixel(11_000, 2, image::Rgba([1, 2, 3, 255]));
            let mut out = Vec::new();
            image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
            out
        })
        .unwrap();
        assert_eq!(p.w, MAX_SIDE);
    }

    /// CRC-32 (PNG's) of `data`.
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }

    #[test]
    #[cfg(all(unix, not(target_os = "ios"), not(target_os = "macos")))]
    fn a_hanging_or_flooding_clipboard_helper_is_stopped() {
        use std::time::{Duration, Instant};
        let t = Instant::now();
        assert_eq!(run_capped("sleep", &["5"], Duration::from_millis(200), 1000), None, "hangs: stopped");
        assert!(t.elapsed() < Duration::from_secs(3));
        assert_eq!(run_capped("head", &["-c", "5000", "/dev/zero"], Duration::from_secs(3), 1000), None, "too much");
        assert_eq!(run_capped("printf", &["abc"], Duration::from_secs(3), 1000).as_deref(), Some(&b"abc"[..]));
    }

    #[test]
    fn a_clipboard_bitmap_reads_as_a_bmp() {
        // A 2 × 1 bitmap, 24 bits: BITMAPINFOHEADER, then one row (padded to 4 bytes).
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&1i32.to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&24u16.to_le_bytes());
        dib.extend_from_slice(&[0; 24]);
        dib.extend_from_slice(&[0, 0, 255, 255, 0, 0, 0, 0]);
        let bmp = bmp_from_dib(&dib).unwrap();
        let p = prepare(&bmp).expect("read as a BMP");
        assert_eq!((p.w, p.h), (2, 1));
    }
}
