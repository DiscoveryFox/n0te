//! Video notes: a notebook knows the videos it was written beside, and its pages point into
//! them. Shared by every app (the Android tablet app, n0te Laptop / Tablet, the iPad).
//!
//! - **The videos** live in the notebook's index document (root map [`VIDEOS`], one map per
//!   video by id): the page the video is on ([`canonical`] address, "" for a file only), title,
//!   duration, a picture of it (blob), a local copy ([`VideoFile`], package D's download or
//!   "Videodatei einfügen"), chapters, the transcript (a blob, [`captions`]), the "Wichtig"
//!   marks, where it was watched last ("Weiter bei 23:10", synced) and whether it is kept and
//!   synced ([`Video::keep`]). Apps that predate videos never read the map and keep it as it is.
//! - **On the pages** ([`crate::sheet::Sheet`]): a timestamp chip ("▶ 12:34") is a text box with
//!   two more fields (`video`, `t`) whose text is a link to the video at that time, so older apps
//!   show (and open) a link; a still is a picture with the same two fields; a video frame (the
//!   video shown on a page: [`video page`](frame_rect)) is a picture of it with `video` and
//!   `frame`; strokes written while a video ran remember its time in a map of their own ([`Sheet::
//!   stroke_times`](crate::sheet::Sheet::stroke_times)), the strokes themselves don't change.
//! - **The player** (every app the same): a page's own `<video>` controlled through
//!   [`player`]'s script, or n0te's player page for local files; [`player`] also holds what the
//!   apps decide alike: the A–B loop, pausing while the pen writes, watching together.

pub mod captions;
pub mod player;
pub mod slides;

use loro::{Container, LoroMap, LoroValue, ValueOrContainer};

use crate::error::{Error, Result};
use crate::ids;
use crate::notebook::Notebook;

/// The index document's root map of videos (by id).
pub const VIDEOS: &str = "videos";

/// Longest title kept.
pub const MAX_TITLE: usize = 300;
/// Longest note on a "Wichtig" mark.
pub const MAX_NOTE: usize = 2000;
/// At most this many chapters per video.
pub const MAX_CHAPTERS: usize = 500;
/// At most this many marks per video.
pub const MAX_MARKS: usize = 2000;
/// Times beyond this (s, two days) are nonsense.
pub const MAX_TIME: f64 = 172_800.0;

/// A video of a notebook.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Video {
    pub id: String,
    /// The page the video is on ([`canonical`]); "" for a video that is only a file.
    pub url: String,
    pub title: String,
    /// Seconds (0: not known yet).
    pub duration: f64,
    /// A picture of it (a JPEG blob); "" none yet.
    pub poster: String,
    /// A copy on the devices (package D's download, "Videodatei einfügen").
    pub file: Option<VideoFile>,
    pub chapters: Vec<Chapter>,
    /// The transcript: a blob of [`captions::encode`] ("" none).
    pub transcript: String,
    /// Its language ("de", "en" … or "").
    pub transcript_lang: String,
    /// Where it was watched last (s) …
    pub position: f64,
    /// … and when (ms since 1970).
    pub position_at: i64,
    /// Its local copy is kept and synced ("Videos abgleichen und sichern: nur ausgewählte").
    pub keep: bool,
    /// When it came into the notebook (ms since 1970).
    pub added: i64,
    /// "Wichtig" marks, by time.
    pub marks: Vec<Mark>,
}

impl Video {
    /// Its name for lists: the title, else the page's host, else "Video".
    pub fn name(&self) -> String {
        if !self.title.trim().is_empty() {
            self.title.trim().to_string()
        } else if !self.url.is_empty() {
            crate::webshare::shown(&self.url)
        } else if let Some(f) = &self.file {
            f.name.clone()
        } else {
            "Video".into()
        }
    }

    /// A link to the video at `t` (s) for a note, a PDF or a person: the page at that time; None
    /// for a video that is only a file.
    pub fn link_at(&self, t: f64) -> Option<String> {
        (!self.url.is_empty()).then(|| link_at(&self.url, t))
    }

    /// Where to go on "Weiter": the last position unless it is at the very start or end.
    pub fn resume_at(&self) -> f64 {
        let p = self.position;
        if p < 5.0 || (self.duration > 0.0 && p > self.duration - 5.0) { 0.0 } else { p }
    }
}

/// A local copy of a video: a blob of the library (the file's bytes), its name, size and type.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VideoFile {
    pub blob: String,
    pub name: String,
    pub bytes: u64,
    /// "video/mp4", "video/webm" … ("" not known).
    pub mime: String,
}

/// A chapter: where it starts (s) and its title.
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub t: f64,
    pub title: String,
}

/// A "Wichtig" mark: its id, time (s) and a short note ("" none).
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub id: String,
    pub t: f64,
    pub note: String,
}

// --- time ------------------------------------------------------------------------------------

/// A time as people read it: "0:05", "12:34", "1:02:03" (whole seconds, rounded down).
pub fn fmt_time(t: f64) -> String {
    let s = if t.is_finite() { t.clamp(0.0, MAX_TIME) as u64 } else { 0 };
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A time typed or found in a link: "12:34", "1:02:03", "754", "754s", "12m34s", "1h2m3s",
/// "1.5" (s); None for anything else.
pub fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() || s.len() > 20 {
        return None;
    }
    let ok = |t: f64| (t.is_finite() && (0.0..=MAX_TIME).contains(&t)).then_some(t);
    if s.contains(':') {
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() > 3 || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit() || b == b'.')) {
            return None;
        }
        let mut t = 0.0;
        for (i, p) in parts.iter().enumerate() {
            let v: f64 = p.parse().ok()?;
            // Minutes and seconds after the first part stay below 60.
            if i > 0 && v >= 60.0 {
                return None;
            }
            t = t * 60.0 + v;
        }
        return ok(t);
    }
    if let Ok(v) = s.strip_suffix('s').unwrap_or(s).parse::<f64>() {
        return ok(v);
    }
    // 1h2m3s
    let (mut t, mut num, mut any) = (0.0, String::new(), false);
    for c in s.chars() {
        match c {
            '0'..='9' | '.' => num.push(c),
            'h' | 'm' | 's' => {
                let v: f64 = num.parse().ok()?;
                t += v * match c {
                    'h' => 3600.0,
                    'm' => 60.0,
                    _ => 1.0,
                };
                num.clear();
                any = true;
            }
            _ => return None,
        }
    }
    if !num.is_empty() || !any {
        return None;
    }
    ok(t)
}

// --- addresses -------------------------------------------------------------------------------

/// A web address cut into its parts (only what this module needs).
struct Url<'a> {
    scheme: String,
    host: String,
    path: &'a str,
    query: &'a str,
}

fn split_url(url: &str) -> Option<Url<'_>> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or("");
    let (before_q, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = match before_q.find('/') {
        Some(i) => (&before_q[..i], &before_q[i..]),
        None => (before_q, ""),
    };
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h).to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    Some(Url { scheme, host, path, query })
}

fn query_get<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').filter_map(|kv| kv.split_once('=').or(Some((kv, "")))).find(|(k, _)| *k == key).map(|(_, v)| v)
}

fn is_youtube_id(s: &str) -> bool {
    s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The YouTube video an address shows (watch, youtu.be, embed, shorts, live, music), or None.
pub fn youtube_id(url: &str) -> Option<String> {
    let u = split_url(url)?;
    let host = u.host.split(':').next().unwrap_or("");
    let host = host.strip_prefix("www.").or_else(|| host.strip_prefix("m.")).or_else(|| host.strip_prefix("music.")).unwrap_or(host);
    let id = match host {
        "youtu.be" => u.path.trim_start_matches('/').split('/').next().map(str::to_string),
        "youtube.com" | "youtube-nocookie.com" => {
            if u.path == "/watch" || u.path == "/watch/" {
                query_get(u.query, "v").map(str::to_string)
            } else {
                let mut parts = u.path.trim_start_matches('/').split('/');
                match parts.next() {
                    Some("embed" | "shorts" | "live" | "v" | "e") => parts.next().map(str::to_string),
                    _ => None,
                }
            }
        }
        _ => None,
    }?;
    is_youtube_id(&id).then_some(id)
}

/// Query keys that only say where to start, or who sent the link: not part of the video.
const DROP_KEYS: &[&str] = &["t", "start", "time_continue", "si", "feature", "pp", "utm_source", "utm_medium", "utm_campaign", "utm_content", "utm_term"];

/// The address a video is known by: YouTube's watch page of its id; else the address without
/// its fragment and without start times or tracking in the query — but with `#n0te-video=k`
/// when it names one of several videos of a page ([`player::hinted`]). Not a web address: "".
pub fn canonical(url: &str) -> String {
    if let Some(id) = youtube_id(url) {
        return format!("https://www.youtube.com/watch?v={id}");
    }
    let Some(u) = split_url(url) else { return String::new() };
    let keep: Vec<&str> = u.query.split('&').filter(|kv| !kv.is_empty() && !DROP_KEYS.contains(&kv.split('=').next().unwrap_or(""))).collect();
    let path = if u.path.is_empty() { "/" } else { u.path };
    let mut out = format!("{}://{}{}", u.scheme, u.host, path);
    if !keep.is_empty() {
        out.push('?');
        out.push_str(&keep.join("&"));
    }
    if let Some(k) = player::hint_of(url) {
        out.push_str(&format!("#n0te-video={k}"));
    }
    out
}

/// Whether two addresses show the same video.
pub fn same_video(a: &str, b: &str) -> bool {
    let (a, b) = (canonical(a), canonical(b));
    !a.is_empty() && a == b
}

/// The address of the video at `t` (s, whole seconds): YouTube `&t=754s`, Vimeo `#t=754s`, any
/// other page `#t=754` (media fragments: files start there, pages ignore it).
pub fn link_at(url: &str, t: f64) -> String {
    let c = canonical(url);
    if c.is_empty() {
        return url.trim().to_string();
    }
    let s = if t.is_finite() { t.clamp(0.0, MAX_TIME) as u64 } else { 0 };
    if youtube_id(&c).is_some() {
        return if s == 0 { c } else { format!("{c}&t={s}s") };
    }
    if s == 0 {
        return c;
    }
    let vimeo = split_url(&c).is_some_and(|u| u.host == "vimeo.com" || u.host.ends_with(".vimeo.com"));
    let sep = if c.contains('#') { '&' } else { '#' };
    if vimeo { format!("{c}{sep}t={s}s") } else { format!("{c}{sep}t={s}") }
}

/// The start time an address asks for (`t=`, `start=`, `#t=`), if any.
pub fn time_in_url(url: &str) -> Option<f64> {
    let url = url.trim();
    let (main, frag) = url.split_once('#').unwrap_or((url, ""));
    let query = main.split_once('?').map_or("", |(_, q)| q);
    for key in ["t", "start", "time_continue"] {
        if let Some(v) = query_get(query, key).and_then(parse_time) {
            return Some(v);
        }
    }
    // #t=754 / #t=1m2s / #t=10,20 (media fragments: the start)
    let frag_t = frag.split('&').find_map(|kv| kv.strip_prefix("t="))?;
    parse_time(frag_t.split(',').next().unwrap_or("").trim_start_matches("npt:"))
}

// --- chips -----------------------------------------------------------------------------------

/// What a chip shows: "▶ 12:34".
pub fn chip_label(t: f64) -> String {
    format!("▶ {}", fmt_time(t))
}

/// A chip's text (what apps without video notes show): a link to the video at `t` where it is
/// on a web page, else just the label.
pub fn chip_text(t: f64, link: Option<&str>) -> String {
    match link.filter(|l| crate::webshare::is_web(l)) {
        Some(l) => format!("[{}]({})", chip_label(t), l.replace(')', "%29").replace(' ', "%20")),
        None => chip_label(t),
    }
}

/// A chip's font size (page points) and its size on the page for `t` (w, h; what apps lay out
/// and move as the text box).
pub const CHIP_SIZE: f32 = 11.0;
pub fn chip_box(t: f64) -> (f32, f32) {
    // Triangle and gap ≈ 1.6 em, digits ≈ 0.6 em, colons ≈ 0.3 em, padding 0.8 em each side.
    let label = fmt_time(t);
    let digits = label.chars().filter(char::is_ascii_digit).count() as f32;
    let colons = label.chars().filter(|c| *c == ':').count() as f32;
    let w = CHIP_SIZE * (1.6 + 0.62 * digits + 0.3 * colons + 1.6);
    (w.ceil(), (CHIP_SIZE * 1.9).ceil())
}

/// How a page object points into a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    /// A timestamp chip (a text box).
    Chip,
    /// A still of the video (a picture).
    Still,
    /// The video itself on the page (a picture of it; a video page's top).
    Frame,
}

/// A page object that points into a video: object id, video id, time (s; a frame: 0) and kind.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoRef {
    pub id: String,
    pub video: String,
    pub t: f64,
    pub kind: RefKind,
}

// --- video pages -----------------------------------------------------------------------------

/// The formats a video page comes in (ids of [`crate::webpage::FORMATS`]): the first is the
/// default (upright A4: the video on top, a page of notes below).
pub const PAGE_FORMATS: &[&str] = &["a4", "a4-landscape", "tablet", "laptop"];

/// Where the video goes on a `w` × `h` pt video page for a video `aspect` wide per tall (16:9
/// when not known): at the top, centred, as wide as the margins allow but at most half the page
/// tall. (x, y, width, height) in page points.
pub fn frame_rect(w: f32, h: f32, aspect: f32) -> (f32, f32, f32, f32) {
    let aspect = if aspect.is_finite() && (0.2..=5.0).contains(&aspect) { aspect } else { 16.0 / 9.0 };
    let margin = (w.min(h) * 0.05).clamp(12.0, 36.0);
    let fw = (w - 2.0 * margin).min(h * 0.5 * aspect).max(40.0);
    let fh = fw / aspect;
    ((w - fw) / 2.0, margin, fw, fh)
}

/// Where a new timestamp chip goes on a `page_w` × `page_h` page: right after the pen's last
/// stroke (`last`: the right end of its box and its middle, page points) when there is one on
/// this page, else at the top left of `view` (the part of the page in view, page points). Kept
/// on the page.
pub fn chip_spot(last: Option<(f32, f32)>, view: (f32, f32, f32, f32), page_w: f32, page_h: f32, chip: (f32, f32)) -> (f32, f32) {
    let (cw, ch) = chip;
    let (x, y) = match last {
        Some((x, y)) if x.is_finite() && y.is_finite() => (x + 8.0, y - ch * 0.5),
        _ => {
            let (vx, vy, vw, vh) = view;
            let (vx, vy) = (vx.max(0.0), vy.max(0.0));
            (vx + (vw.max(cw) * 0.06).min(40.0), vy + (vh.max(ch) * 0.06).min(40.0))
        }
    };
    (x.clamp(0.0, (page_w - cw).max(0.0)), y.clamp(0.0, (page_h - ch).max(0.0)))
}

/// Where a new still (`aspect` wide per tall) goes on a `page_w` × `page_h` page: under the
/// pen's last stroke (`last`: the left and bottom of its box) when there is one on this page,
/// else in the middle of `view` (x, y, w, h of the part in view). About a third of the page
/// wide (at most 300 pt), kept on the page. (x, y, w, h) in page points.
pub fn still_spot(last: Option<(f32, f32)>, view: (f32, f32, f32, f32), page_w: f32, page_h: f32, aspect: f32) -> (f32, f32, f32, f32) {
    let aspect = if aspect.is_finite() && (0.2..=5.0).contains(&aspect) { aspect } else { 16.0 / 9.0 };
    let w = (page_w * 0.45).clamp(80.0, 300.0).min(page_w.max(1.0));
    let h = w / aspect;
    let (x, y) = match last {
        Some((x, y)) if x.is_finite() && y.is_finite() => (x, y + 8.0),
        _ => {
            let (vx, vy, vw, vh) = view;
            (vx + (vw - w) / 2.0, vy + (vh - h) / 2.0)
        }
    };
    (x.clamp(0.0, (page_w - w).max(0.0)), y.clamp(0.0, (page_h - h).max(0.0)), w, h)
}

// --- PDF export --------------------------------------------------------------------------------

/// The colour chips are drawn in (a link's blue).
pub const CHIP_COLOUR: u32 = 0xFF1A5ED1;

/// A page's chips as a PDF shows them (its text has no "▶"): each chip's text box only says its
/// time, after a triangle; the rounded outline and the triangle are ink. With `links`, the
/// chips, stills and videos of the page that are on the web link to the video at their time:
/// (box on the page: x0, y0, x1, y1; address). `video` finds a video of the notebook.
pub fn for_export(sheet: &crate::sheet::Sheet, texts: &mut [crate::sheet::TextBox], strokes: &mut Vec<crate::sheet::Stroke>, video: impl Fn(&str) -> Option<Video>, links: bool) -> Vec<([f32; 4], String)> {
    use crate::ink::{Brush, InkPoint, KIND_FILL, KIND_PEN};
    let refs = sheet.video_refs();
    let images = sheet.images();
    let mut out = Vec::new();
    let pt = |x: f32, y: f32| InkPoint { x, y, pressure: 0.5, t_ms: 0 };
    for r in &refs {
        let at = match r.kind {
            RefKind::Chip => {
                let Some(t) = texts.iter_mut().find(|t| t.id == r.id) else { continue };
                let k = t.size / CHIP_SIZE;
                let (w, h) = chip_box(r.t);
                let (w, h) = (w * k, h * k);
                let (x, y) = (t.x, t.y);
                // The pill: a rounded outline.
                let rad = h / 2.0;
                let mut ring = Vec::new();
                for i in 0..=16 {
                    let a = std::f32::consts::PI * (0.5 + i as f32 / 16.0);
                    ring.push(pt(x + rad + rad * a.cos(), y + rad - rad * a.sin()));
                }
                for i in 0..=16 {
                    let a = std::f32::consts::PI * (1.5 + i as f32 / 16.0);
                    ring.push(pt(x + w - rad + rad * a.cos(), y + rad - rad * a.sin()));
                }
                ring.push(ring[0]);
                let outline = Brush { width: 0.8 * k, thinning: 0.0, color: CHIP_COLOUR & 0x80FF_FFFF, kind: KIND_PEN };
                // The triangle, filled.
                let (tx, ty, ts) = (x + 0.7 * t.size, y + h / 2.0, 0.45 * t.size);
                let tri = vec![pt(tx, ty - ts), pt(tx + ts * 1.6, ty), pt(tx, ty + ts), pt(tx, ty - ts)];
                let fill = Brush { width: 0.5, thinning: 0.0, color: CHIP_COLOUR, kind: KIND_FILL };
                for (i, (brush, points)) in [(outline, ring), (fill, tri)].into_iter().enumerate() {
                    strokes.push(crate::sheet::Stroke { id: format!("{}-chip{i}", r.id), bounds: crate::sheet::bounds_of(&points, brush.width), brush, points });
                }
                t.text = fmt_time(r.t);
                t.x = x + 1.75 * t.size;
                t.y = y + (h - t.size * 1.25) / 2.0;
                t.w = (w - 1.75 * t.size).max(t.size * 3.0);
                [x, y, x + w, y + h]
            }
            _ => match images.iter().find(|i| i.id == r.id) {
                Some(i) => [i.x, i.y, i.x + i.w, i.y + i.h],
                None => continue,
            },
        };
        if links
            && let Some(v) = video(&r.video)
            && let Some(l) = v.link_at(r.t)
        {
            out.push((at, l));
        }
    }
    out
}

// --- the notebook's videos -------------------------------------------------------------------

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() || *c == ' ').take(max).collect::<String>().trim().to_string()
}

fn get_str(m: &LoroMap, key: &str) -> String {
    match m.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => s.to_string(),
        _ => String::new(),
    }
}

fn get_f64(m: &LoroMap, key: &str) -> f64 {
    match m.get(key) {
        Some(ValueOrContainer::Value(LoroValue::Double(d))) if d.is_finite() => d,
        Some(ValueOrContainer::Value(LoroValue::I64(i))) => i as f64,
        _ => 0.0,
    }
}

fn get_bool(m: &LoroMap, key: &str) -> bool {
    matches!(m.get(key), Some(ValueOrContainer::Value(LoroValue::Bool(true))))
}

const SEP: char = '\u{1f}';

fn chapters_text(ch: &[Chapter]) -> String {
    ch.iter().map(|c| format!("{}{SEP}{}", c.t, c.title.replace(['\u{1e}', SEP], " "))).collect::<Vec<_>>().join("\u{1e}")
}

fn parse_chapters(s: &str) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = s
        .split('\u{1e}')
        .filter_map(|c| {
            let (t, title) = c.split_once(SEP)?;
            let t: f64 = t.parse().ok()?;
            (t.is_finite() && (0.0..=MAX_TIME).contains(&t)).then(|| Chapter { t, title: title.to_string() })
        })
        .collect();
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

/// Chapters as kept: sorted, no two at the same second, titles cleaned, at most
/// [`MAX_CHAPTERS`], none past `duration` (when known).
pub fn tidy_chapters(mut ch: Vec<Chapter>, duration: f64) -> Vec<Chapter> {
    ch.retain(|c| c.t.is_finite() && c.t >= 0.0 && c.t <= MAX_TIME && (duration <= 0.0 || c.t < duration));
    for c in &mut ch {
        c.title = clean(&c.title, 200);
    }
    ch.sort_by(|a, b| a.t.total_cmp(&b.t));
    ch.dedup_by(|b, a| (b.t - a.t).abs() < 1.0);
    ch.truncate(MAX_CHAPTERS);
    ch
}

/// The chapter `t` is in (its index), if any.
pub fn chapter_at(ch: &[Chapter], t: f64) -> Option<usize> {
    ch.iter().rposition(|c| c.t <= t + 0.001)
}

fn read_video(id: &str, m: &LoroMap) -> Video {
    let file_blob = get_str(m, "file");
    let file = (!file_blob.is_empty()).then(|| VideoFile { blob: file_blob, name: get_str(m, "file_name"), bytes: get_f64(m, "file_bytes").max(0.0) as u64, mime: get_str(m, "file_mime") });
    let mut marks = Vec::new();
    if let Some(ValueOrContainer::Container(Container::Map(mm))) = m.get("marks") {
        mm.for_each(|k, v| {
            if let ValueOrContainer::Value(LoroValue::String(s)) = v {
                let (t, note) = s.split_once(SEP).unwrap_or((s.as_str(), ""));
                if let Ok(t) = t.parse::<f64>()
                    && t.is_finite()
                {
                    marks.push(Mark { id: k.to_string(), t: t.clamp(0.0, MAX_TIME), note: note.to_string() });
                }
            }
        });
    }
    marks.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.id.cmp(&b.id)));
    Video {
        id: id.to_string(),
        url: get_str(m, "url"),
        title: get_str(m, "title"),
        duration: get_f64(m, "dur").clamp(0.0, MAX_TIME),
        poster: get_str(m, "poster"),
        file,
        chapters: parse_chapters(&get_str(m, "chapters")),
        transcript: get_str(m, "subs"),
        transcript_lang: get_str(m, "subs_lang"),
        position: get_f64(m, "pos").clamp(0.0, MAX_TIME),
        position_at: get_f64(m, "pos_at") as i64,
        keep: get_bool(m, "keep"),
        added: get_f64(m, "added") as i64,
        marks,
    }
}

impl Notebook {
    fn videos_map(&self) -> LoroMap {
        self.doc().get_map(VIDEOS)
    }

    fn video_map(&self, id: &str) -> Result<LoroMap> {
        match self.videos_map().get(id) {
            Some(ValueOrContainer::Container(Container::Map(m))) => Ok(m),
            _ => Err(Error::NotFound(format!("video {id}"))),
        }
    }

    /// The notebook's videos, oldest first.
    pub fn videos(&self) -> Vec<Video> {
        let mut out = Vec::new();
        self.videos_map().for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v
                && !get_bool(&m, "gone")
            {
                out.push(read_video(k, &m));
            }
        });
        out.sort_by(|a, b| a.added.cmp(&b.added).then(a.id.cmp(&b.id)));
        out
    }

    /// One video by id (also one taken out of the list: pages may still point at it).
    pub fn video(&self, id: &str) -> Option<Video> {
        self.video_map(id).ok().map(|m| read_video(id, &m))
    }

    /// The video on the page at `url` (any address of it), if the notebook has it.
    pub fn video_for_url(&self, url: &str) -> Option<Video> {
        let c = canonical(url);
        if c.is_empty() {
            return None;
        }
        self.videos().into_iter().find(|v| v.url == c)
    }

    /// The video on web page `url` (a web address, else an error): the one the notebook has, its
    /// title and duration filled in where they were missing, or a new one. Its id.
    pub fn add_video(&self, url: &str, title: &str, duration: f64) -> Result<String> {
        let c = canonical(url);
        if c.is_empty() {
            return Err(Error::Invalid(format!("no web address: {url}")));
        }
        if let Some(v) = self.video_for_url(&c) {
            if v.title.is_empty() && !title.trim().is_empty() {
                self.set_video_title(&v.id, title)?;
            }
            if v.duration <= 0.0 && duration > 0.0 {
                self.set_video_duration(&v.id, duration)?;
            }
            return Ok(v.id);
        }
        self.new_video(&c, title, duration, None)
    }

    /// A video that is only a file (its blob in the library): a new one, its id.
    pub fn add_video_file(&self, file: &VideoFile, title: &str, duration: f64) -> Result<String> {
        if file.blob.is_empty() {
            return Err(Error::Invalid("video file without a blob".into()));
        }
        self.new_video("", title, duration, Some(file))
    }

    fn new_video(&self, url: &str, title: &str, duration: f64, file: Option<&VideoFile>) -> Result<String> {
        // After every video there is: two added within one tick of the clock (several files at
        // once; Windows) would otherwise be listed in the order of their random ids.
        let mut added = now_ms();
        self.videos_map().for_each(|_, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v {
                added = added.max(get_f64(&m, "added") as i64 + 1);
            }
        });
        let id = ids::new_id(self.doc().peer_id());
        let m = self.videos_map().insert_container(&id, LoroMap::new())?;
        m.insert("url", url)?;
        m.insert("title", clean(title, MAX_TITLE))?;
        m.insert("dur", if duration.is_finite() { duration.clamp(0.0, MAX_TIME) } else { 0.0 })?;
        m.insert("added", added as f64)?;
        if let Some(f) = file {
            write_file(&m, Some(f))?;
        }
        m.insert_container("marks", LoroMap::new())?;
        self.commit_edit();
        Ok(id)
    }

    pub fn set_video_title(&self, id: &str, title: &str) -> Result<()> {
        self.video_map(id)?.insert("title", clean(title, MAX_TITLE))?;
        self.commit_edit();
        Ok(())
    }

    pub fn set_video_duration(&self, id: &str, duration: f64) -> Result<()> {
        if !(duration.is_finite() && duration > 0.0) {
            return Ok(());
        }
        let m = self.video_map(id)?;
        if (get_f64(&m, "dur") - duration).abs() < 0.5 {
            return Ok(());
        }
        m.insert("dur", duration.min(MAX_TIME))?;
        self.commit_edit();
        Ok(())
    }

    /// Its picture (a JPEG blob of the library).
    pub fn set_video_poster(&self, id: &str, blob: &str) -> Result<()> {
        let m = self.video_map(id)?;
        if get_str(&m, "poster") == blob {
            return Ok(());
        }
        m.insert("poster", blob)?;
        self.commit_edit();
        Ok(())
    }

    /// Package D's slot: the local copy of the video (None: none any more). The blob must be in
    /// the library ([`crate::store::Library::put_blob_file`] or `put_blob`); which devices and
    /// backups get it is D's setting with [`Video::keep`].
    pub fn set_video_file(&self, id: &str, file: Option<&VideoFile>) -> Result<()> {
        write_file(&self.video_map(id)?, file)?;
        self.commit_edit();
        Ok(())
    }

    pub fn set_video_chapters(&self, id: &str, chapters: &[Chapter]) -> Result<()> {
        let m = self.video_map(id)?;
        let ch = tidy_chapters(chapters.to_vec(), get_f64(&m, "dur"));
        let text = chapters_text(&ch);
        if get_str(&m, "chapters") == text {
            return Ok(());
        }
        m.insert("chapters", text)?;
        self.commit_edit();
        Ok(())
    }

    /// Its transcript: a blob of [`captions::encode`] and its language.
    pub fn set_video_transcript(&self, id: &str, blob: &str, lang: &str) -> Result<()> {
        let m = self.video_map(id)?;
        if get_str(&m, "subs") == blob && get_str(&m, "subs_lang") == lang {
            return Ok(());
        }
        m.insert("subs", blob)?;
        m.insert("subs_lang", clean(lang, 20))?;
        self.commit_edit();
        Ok(())
    }

    /// Where it was watched last (synced to the other devices: "Weiter bei 23:10"). The same
    /// second again changes nothing.
    pub fn set_video_position(&self, id: &str, t: f64) -> Result<()> {
        if !t.is_finite() {
            return Ok(());
        }
        let m = self.video_map(id)?;
        let t = t.clamp(0.0, MAX_TIME);
        if (get_f64(&m, "pos") - t).abs() < 1.0 {
            return Ok(());
        }
        m.insert("pos", (t * 10.0).round() / 10.0)?;
        m.insert("pos_at", now_ms() as f64)?;
        self.commit_edit();
        Ok(())
    }

    /// Keep and sync its local copy (with "nur ausgewählte Videos").
    pub fn set_video_keep(&self, id: &str, keep: bool) -> Result<()> {
        self.video_map(id)?.insert("keep", keep)?;
        self.commit_edit();
        Ok(())
    }

    /// Out of the notebook's list (the pages that point at it keep working: [`Notebook::video`]
    /// still finds it).
    pub fn remove_video(&self, id: &str) -> Result<()> {
        self.video_map(id)?.insert("gone", true)?;
        self.commit_edit();
        Ok(())
    }

    fn marks_map(&self, id: &str) -> Result<LoroMap> {
        let m = self.video_map(id)?;
        Ok(match m.get("marks") {
            Some(ValueOrContainer::Container(Container::Map(mm))) => mm,
            _ => m.insert_container("marks", LoroMap::new())?,
        })
    }

    /// A "Wichtig" mark at `t` with `note`; its id.
    pub fn add_video_mark(&self, id: &str, t: f64, note: &str) -> Result<String> {
        let mm = self.marks_map(id)?;
        if mm.len() >= MAX_MARKS {
            return Err(Error::Invalid("too many marks".into()));
        }
        let mark = ids::new_id(self.doc().peer_id());
        mm.insert(&mark, mark_text(t, note))?;
        self.commit_edit();
        Ok(mark)
    }

    pub fn set_video_mark(&self, id: &str, mark: &str, t: f64, note: &str) -> Result<()> {
        let mm = self.marks_map(id)?;
        if mm.get(mark).is_none() {
            return Err(Error::NotFound(format!("mark {mark}")));
        }
        mm.insert(mark, mark_text(t, note))?;
        self.commit_edit();
        Ok(())
    }

    pub fn remove_video_mark(&self, id: &str, mark: &str) -> Result<()> {
        let mm = self.marks_map(id)?;
        if mm.get(mark).is_some() {
            mm.delete(mark)?;
            self.commit_edit();
        }
        Ok(())
    }

    /// The blobs the videos need on every device (pictures, transcripts): synced and backed up
    /// like a page's pictures. Local copies are not among them (see [`Notebook::video_files`]).
    pub fn video_blobs(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        self.videos_map().for_each(|k, v| {
            if let ValueOrContainer::Container(Container::Map(m)) = v {
                let _ = k;
                for key in ["poster", "subs"] {
                    let b = get_str(&m, key);
                    if !b.is_empty() && !out.contains(&b) {
                        out.push(b);
                    }
                }
            }
        });
        out
    }

    /// The local copies of the notebook's videos (video id, file, kept): for package D's
    /// setting which of them are synced and backed up ([`files_to_sync`]).
    pub fn video_files(&self) -> Vec<(String, VideoFile, bool)> {
        self.videos().into_iter().filter_map(|v| v.file.clone().map(|f| (v.id.clone(), f, v.keep))).collect()
    }
}

/// "Videos abgleichen und sichern" (package D's setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncVideos {
    All,
    None,
    /// Only the videos marked [`Video::keep`].
    Chosen,
}

/// The local copies that go to the other devices and into backups under `policy`.
pub fn files_to_sync(files: &[(String, VideoFile, bool)], policy: SyncVideos) -> Vec<String> {
    files
        .iter()
        .filter(|(_, _, keep)| match policy {
            SyncVideos::All => true,
            SyncVideos::None => false,
            SyncVideos::Chosen => *keep,
        })
        .map(|(_, f, _)| f.blob.clone())
        .collect()
}

// --- search ----------------------------------------------------------------------------------

/// What a search found in a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    Title,
    Chapter,
    /// A "Wichtig" mark's note.
    Mark,
    Transcript,
}

/// A place in a video the notebook search found: the video, where (s), what and its text.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoHit {
    pub video: String,
    pub t: f64,
    pub kind: HitKind,
    pub text: String,
    /// Slips it took (0: exact; see [`crate::search::score`]).
    pub slips: usize,
}

/// At most this many transcript hits per video.
pub const MAX_TRANSCRIPT_HITS: usize = 50;

/// The places in `videos` holding every word of `query` (as the notebook search reads words:
/// any case, umlauts spelled out, a slip allowed): titles, chapters, marks' notes, and the
/// transcript `transcript` gives for a video (its cues; nothing without one). Per video in that
/// order, each by time.
pub fn search(videos: &[Video], query: &str, transcript: impl Fn(&Video) -> Vec<captions::Cue>) -> Vec<VideoHit> {
    let words = crate::search::words(query);
    if words.is_empty() {
        return Vec::new();
    }
    let hit = |text: &str| crate::search::score(&words, &crate::search::normalize(text));
    let mut out = Vec::new();
    for v in videos {
        let mut push = |t: f64, kind: HitKind, text: &str| {
            if let Some(slips) = hit(text) {
                out.push(VideoHit { video: v.id.clone(), t, kind, text: text.chars().take(200).collect(), slips });
                true
            } else {
                false
            }
        };
        push(0.0, HitKind::Title, &v.name());
        for c in &v.chapters {
            push(c.t, HitKind::Chapter, &c.title);
        }
        for m in &v.marks {
            push(m.t, HitKind::Mark, &m.note);
        }
        let mut n = 0;
        for c in transcript(v) {
            if n >= MAX_TRANSCRIPT_HITS {
                break;
            }
            if push(c.start, HitKind::Transcript, &c.text.replace('\n', " ")) {
                n += 1;
            }
        }
    }
    out
}

fn mark_text(t: f64, note: &str) -> String {
    let t = if t.is_finite() { t.clamp(0.0, MAX_TIME) } else { 0.0 };
    format!("{}{SEP}{}", (t * 10.0).round() / 10.0, clean(note, MAX_NOTE))
}

fn write_file(m: &LoroMap, file: Option<&VideoFile>) -> Result<()> {
    match file {
        Some(f) => {
            m.insert("file", f.blob.as_str())?;
            m.insert("file_name", clean(&f.name, 200))?;
            m.insert("file_bytes", f.bytes as f64)?;
            m.insert("file_mime", clean(&f.mime, 60))?;
        }
        None => {
            m.insert("file", "")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
