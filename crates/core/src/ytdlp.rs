//! Videos for offline use (yt-dlp): what is decided about a download, the same on every device.
//!
//! The programs come at runtime from where their makers publish them, never from n0te and never
//! inside n0te: yt-dlp (Unlicense) from its GitHub releases, checked against the release's
//! `SHA2-256SUMS`; QuickJS-ng (MIT; yt-dlp needs a JavaScript engine for YouTube) pinned to a
//! version and its SHA-256 here (the Android app builds it into the APK, Android may not run
//! downloaded programs); FFmpeg (to put picture and sound together, desktop) the system's, else
//! yt-dlp's FFmpeg builds, checked against their `checksums.sha256`. The Android app runs the
//! platform-independent yt-dlp (the zipapp) in its own Python and joins picture and sound with
//! the system's MediaMuxer ([`mux_plan`]).
//!
//! Here: reading yt-dlp's JSON about a video (untrusted: sizes limited, names checked)
//! ([`parse_info`]), the choices offered with their sizes ([`choices`]), the program's arguments
//! (argv only, never a shell; no config files, no plugins, no `--exec`; the address after `--`)
//! ([`info_args`], [`download_args`]), its progress lines ([`Tracker`]), the check of the result
//! ([`sniff`], [`check`]), what is kept about a download ([`Downloaded`]), when the tools are
//! updated ([`update_due`], [`worth_updating`]) and which videos go to other devices and the
//! cloud ([`VideoSync`], [`video_goes`]).

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// yt-dlp's JSON about one video is read up to this size (YouTube's is ~0.5–3 MB).
pub const INFO_MAX: usize = 32 << 20;
/// One line of yt-dlp's output is read up to this size.
pub const LINE_MAX: usize = 64 << 10;
/// At most this many formats of a video are looked at.
pub const FORMATS_MAX: usize = 2000;
/// At most this many chapters are kept.
pub const CHAPTERS_MAX: usize = 500;
/// At most this many subtitle languages are fetched.
pub const SUBS_MAX: usize = 3;
/// A download is checked again after this long (ms): one week.
pub const UPDATE_EVERY_MS: u64 = 7 * 24 * 3600 * 1000;
/// The prefix of n0te's progress lines (`--progress-template`).
pub const PROGRESS: &str = "n0te-progress ";
/// The file yt-dlp's JSON about the video is kept in (in the job's folder).
pub const INFO_FILE: &str = "info.json";
/// The file what n0te keeps about a finished download is in (in the job's folder).
pub const META_FILE: &str = "n0te-video.json";
/// The longest address handed to yt-dlp.
pub const URL_MAX: usize = 8192;

// --- what can be downloaded ---------------------------------------------------------------------

/// The qualities offered (the dialog's order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Quality {
    P360,
    P720,
    P1080,
    Best,
    Audio,
}

impl Quality {
    pub const ALL: [Quality; 5] = [Quality::P360, Quality::P720, Quality::P1080, Quality::Best, Quality::Audio];

    pub fn key(self) -> &'static str {
        match self {
            Quality::P360 => "360",
            Quality::P720 => "720",
            Quality::P1080 => "1080",
            Quality::Best => "best",
            Quality::Audio => "audio",
        }
    }

    /// The quality kept as `key`; 720p for anything unknown (the default: sharp enough for
    /// slides and the board, a third of 1080p's size).
    pub fn from_key(key: &str) -> Quality {
        Quality::ALL.into_iter().find(|q| q.key() == key.trim()).unwrap_or(Quality::P720)
    }

    /// What the dialog calls it (German; the apps translate).
    pub fn label(self) -> &'static str {
        match self {
            Quality::P360 => "360p",
            Quality::P720 => "720p",
            Quality::P1080 => "1080p",
            Quality::Best => "Beste",
            Quality::Audio => "Nur Ton",
        }
    }

    /// The highest picture (px) it takes; None: no limit (Beste) or no picture (Nur Ton).
    pub fn height(self) -> Option<u32> {
        match self {
            Quality::P360 => Some(360),
            Quality::P720 => Some(720),
            Quality::P1080 => Some(1080),
            Quality::Best | Quality::Audio => None,
        }
    }
}

/// How picture and sound that come as two files become one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merge {
    /// FFmpeg there (desktop): yt-dlp joins them (`-f V+A`).
    Ffmpeg,
    /// Downloaded as two files, joined by the app (Android's MediaMuxer, `-f V,A`): only
    /// pairs MediaMuxer can write (H.264/H.265/AV1 + AAC as MP4, VP8/VP9 + Opus/Vorbis as WebM).
    Separate,
    /// Nothing joins them: only formats with picture and sound in one file.
    None,
}

/// A codec family of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum VCodec {
    Avc,
    Vp9,
    Av1,
    Vp8,
    Hevc,
    /// yt-dlp doesn't know (often HLS): probably H.264.
    Unknown,
    Other,
}

/// A codec family of the sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ACodec {
    Aac,
    Opus,
    Vorbis,
    Mp3,
    Unknown,
    Other,
}

fn vcodec(s: Option<&str>) -> Option<VCodec> {
    let Some(s) = s else { return Some(VCodec::Unknown) };
    let s = s.to_ascii_lowercase();
    Some(match s.as_str() {
        "none" | "" => return None,
        _ if s.starts_with("avc") || s.starts_with("h264") => VCodec::Avc,
        _ if s.starts_with("vp09") || s.starts_with("vp9") => VCodec::Vp9,
        _ if s.starts_with("vp08") || s.starts_with("vp8") => VCodec::Vp8,
        _ if s.starts_with("av01") || s == "av1" => VCodec::Av1,
        _ if s.starts_with("hev") || s.starts_with("hvc") || s.starts_with("h265") => VCodec::Hevc,
        _ => VCodec::Other,
    })
}

fn acodec(s: Option<&str>) -> Option<ACodec> {
    let Some(s) = s else { return Some(ACodec::Unknown) };
    let s = s.to_ascii_lowercase();
    Some(match s.as_str() {
        "none" | "" => return None,
        "mp4a.40.34" | "mp3" => ACodec::Mp3,
        _ if s.starts_with("mp4a") || s.starts_with("aac") => ACodec::Aac,
        _ if s.starts_with("opus") => ACodec::Opus,
        _ if s.starts_with("vorbis") => ACodec::Vorbis,
        _ => ACodec::Other,
    })
}

/// One format yt-dlp offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Format {
    pub id: String,
    pub ext: String,
    /// None: no picture.
    pub video: Option<VCodec>,
    /// None: no sound.
    pub audio: Option<ACodec>,
    pub height: Option<u32>,
    pub width: Option<u32>,
    pub fps: Option<f32>,
    /// kbit/s.
    pub tbr: Option<f64>,
    /// Bytes: exact when yt-dlp knows, else its estimate, else from the bit rate and length.
    pub size: Option<u64>,
    /// "https", "m3u8_native", …
    pub protocol: String,
    /// yt-dlp's note ("720p", "medium, original" …).
    pub note: String,
    pub language: Option<String>,
    /// Sound with its loudness squeezed (YouTube's "DRC" copies): not taken.
    pub drc: bool,
    /// yt-dlp's language preference (the original sound has the highest).
    pub lang_pref: i64,
}

impl Format {
    fn streamed(&self) -> bool {
        self.protocol.contains("m3u8") || self.protocol.contains("dash") || self.protocol.contains("ism") || self.protocol.contains("f4m")
    }
}

/// A chapter of a video (seconds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    pub start: f64,
    pub end: f64,
    pub title: String,
}

/// What yt-dlp says about a video (the parts n0te uses).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info {
    pub id: String,
    pub title: String,
    /// The page of the video (yt-dlp's `webpage_url`).
    pub page: String,
    pub extractor: String,
    pub uploader: String,
    /// Seconds.
    pub duration: Option<f64>,
    pub formats: Vec<Format>,
    /// Languages with subtitles made by people.
    pub subtitles: Vec<String>,
    /// Languages with automatic captions (YouTube: every language it translates to).
    pub auto_captions: Vec<String>,
    /// The video's own language.
    pub language: Option<String>,
    pub chapters: Vec<Chapter>,
    /// yt-dlp's version that wrote it.
    pub tool: String,
}

/// Why a video can't be downloaded (the apps word it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Not JSON, or not about a video.
    Unreadable,
    /// More than [`INFO_MAX`].
    TooBig,
    /// A playlist, a channel or a page with several videos: [`entries`] lists them.
    Playlist,
    /// Live right now, or not yet started.
    Live,
    /// Copy-protected (DRM).
    Protected,
    /// No format n0te can take (here: [`Merge`]).
    NoFormat,
    /// The address isn't a web page.
    NotWeb,
}

/// Text from the JSON: at most `max` chars, no control characters.
fn text(v: &Value, key: &str, max: usize) -> String {
    v.get(key).and_then(Value::as_str).map(|s| clean(s, max)).unwrap_or_default()
}

/// `s` without control characters (line breaks become spaces), at most `max` chars, trimmed.
pub fn clean(s: &str, max: usize) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(max).collect::<String>().trim().to_string()
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0 && *n < 1e15)
}

/// A format id that can stand in a format selector as it is (letters, digits, `_ . = -`; no
/// operators, not starting with `-`).
pub fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '=' | '-'))
}

/// A language code as yt-dlp's `--sub-langs` takes it literally (letters, digits, `-`).
fn safe_lang(l: &str) -> bool {
    !l.is_empty() && l.len() <= 20 && l.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Reads yt-dlp's `--dump-single-json` (untrusted: limited, names checked; formats that
/// can't be named safely or are copy-protected are left out).
pub fn parse_info(json: &[u8]) -> Result<Info, Problem> {
    if json.len() > INFO_MAX {
        return Err(Problem::TooBig);
    }
    let v: Value = serde_json::from_slice(json).map_err(|_| Problem::Unreadable)?;
    if !v.is_object() {
        return Err(Problem::Unreadable);
    }
    match v.get("_type").and_then(Value::as_str) {
        Some("playlist" | "multi_video") => return Err(Problem::Playlist),
        Some("video") | None => {}
        Some(_) => return Err(Problem::Unreadable),
    }
    if v.get("is_live").and_then(Value::as_bool) == Some(true) || matches!(v.get("live_status").and_then(Value::as_str), Some("is_live" | "is_upcoming")) {
        return Err(Problem::Live);
    }
    let duration = num(&v, "duration");
    let mut formats = Vec::new();
    let mut protected = false;
    for f in v.get("formats").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or_default().iter().take(FORMATS_MAX) {
        if f.get("has_drm").and_then(Value::as_bool) == Some(true) {
            protected = true;
            continue;
        }
        let id = text(f, "format_id", 80);
        if !safe_id(&id) {
            continue;
        }
        let ext = text(f, "ext", 12).to_ascii_lowercase();
        if ext == "mhtml" {
            continue; // storyboards
        }
        let (video, audio) = (vcodec(f.get("vcodec").and_then(Value::as_str)), acodec(f.get("acodec").and_then(Value::as_str)));
        if video.is_none() && audio.is_none() {
            continue;
        }
        // A manifest fetched as a plain file (Wikimedia's .mpd), and Ogg Theora (no browser engine
        // n0te runs in plays it any more): not offered.
        let protocol = text(f, "protocol", 40);
        let streamed = ["m3u8", "dash", "ism", "f4m"].iter().any(|p| protocol.contains(p));
        if (matches!(ext.as_str(), "mpd" | "f4m" | "ism" | "ismc" | "m3u8") && !streamed) || ext == "ogv" || (ext == "ogg" && video.is_some_and(|v| !matches!(v, VCodec::Vp8 | VCodec::Vp9))) {
            continue;
        }
        let note = text(f, "format_note", 120);
        let tbr = num(f, "tbr");
        let size = num(f, "filesize").or_else(|| num(f, "filesize_approx")).or_else(|| Some(tbr? * duration? * 1000.0 / 8.0)).map(|b| b as u64);
        formats.push(Format {
            drc: id.ends_with("-drc") || note.contains("DRC"),
            id,
            ext,
            video,
            audio,
            height: num(f, "height").map(|h| h as u32).filter(|h| *h > 0 && *h < 100_000),
            width: num(f, "width").map(|w| w as u32).filter(|w| *w > 0 && *w < 100_000),
            fps: num(f, "fps").map(|x| x as f32),
            tbr,
            size,
            protocol,
            note,
            language: Some(text(f, "language", 20)).filter(|l| !l.is_empty()),
            lang_pref: f.get("language_preference").and_then(Value::as_i64).unwrap_or(0).clamp(-1000, 1000),
        });
    }
    // One format of its own (sites with a single file): yt-dlp puts it at the top level.
    if formats.is_empty() && !protected && v.get("formats").is_none() {
        let id = text(&v, "format_id", 80);
        let (video, audio) = (vcodec(v.get("vcodec").and_then(Value::as_str)), acodec(v.get("acodec").and_then(Value::as_str)));
        if safe_id(&id) && (video.is_some() || audio.is_some()) {
            formats.push(Format {
                id,
                ext: text(&v, "ext", 12).to_ascii_lowercase(),
                video,
                audio,
                height: num(&v, "height").map(|h| h as u32),
                width: num(&v, "width").map(|w| w as u32),
                fps: num(&v, "fps").map(|x| x as f32),
                tbr: num(&v, "tbr"),
                size: num(&v, "filesize").or_else(|| num(&v, "filesize_approx")).map(|b| b as u64),
                protocol: text(&v, "protocol", 40),
                note: String::new(),
                language: None,
                drc: false,
                lang_pref: 0,
            });
        }
    }
    if formats.is_empty() && (protected || v.get("_has_drm").and_then(Value::as_bool) == Some(true)) {
        return Err(Problem::Protected);
    }
    let langs = |key: &str| -> Vec<String> { v.get(key).and_then(Value::as_object).map(|o| o.keys().filter(|k| safe_lang(k)).take(400).cloned().collect()).unwrap_or_default() };
    let mut chapters = Vec::new();
    for c in v.get("chapters").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or_default().iter().take(CHAPTERS_MAX) {
        if let (Some(start), Some(end)) = (num(c, "start_time"), num(c, "end_time"))
            && end >= start
        {
            chapters.push(Chapter { start, end, title: text(c, "title", 200) });
        }
    }
    Ok(Info {
        id: text(&v, "id", 120),
        title: Some(text(&v, "title", 300)).filter(|t| !t.is_empty()).unwrap_or_else(|| "Video".into()),
        page: Some(text(&v, "webpage_url", URL_MAX)).filter(|u| crate::webshare::is_web(u)).unwrap_or_default(),
        extractor: text(&v, "extractor_key", 60),
        uploader: text(&v, "uploader", 200),
        duration,
        formats,
        subtitles: langs("subtitles"),
        auto_captions: langs("automatic_captions"),
        language: Some(text(&v, "language", 20)).filter(|l| safe_lang(l)),
        chapters,
        tool: v.get("_version").map(|x| text(x, "version", 40)).unwrap_or_default(),
    })
}

/// A container a download ends up in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Container {
    Mp4,
    Webm,
    /// Sound only, MP4 (AAC).
    M4a,
    Mkv,
    /// MPEG-TS (HLS without FFmpeg).
    Ts,
    Mp3,
    Other,
}

impl Container {
    pub fn ext(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Webm => "webm",
            Container::M4a => "m4a",
            Container::Mkv => "mkv",
            Container::Ts => "ts",
            Container::Mp3 => "mp3",
            Container::Other => "bin",
        }
    }

    fn from_ext(ext: &str) -> Container {
        match ext {
            "mp4" | "m4v" | "mov" => Container::Mp4,
            "m4a" => Container::M4a,
            "webm" | "weba" => Container::Webm,
            "mkv" => Container::Mkv,
            "ts" => Container::Ts,
            "mp3" => Container::Mp3,
            _ => Container::Other,
        }
    }
}

/// A quality the dialog offers: which formats, how big, what it becomes.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub quality: Quality,
    /// The picture's format (or the one with both).
    pub video: Option<String>,
    /// The sound's format when it comes as its own file.
    pub audio: Option<String>,
    pub height: Option<u32>,
    /// Bytes (estimated when yt-dlp doesn't know exactly).
    pub size: Option<u64>,
    pub container: Container,
    /// Plays in every n0te (H.264 + AAC, or sound as AAC): the iPad too.
    pub everywhere: bool,
}

impl Choice {
    /// What the dialog calls it: the picture's real height ("720p", "1072p"), "Beste (2160p)",
    /// "Nur Ton" (German; the apps translate "Beste" and "Nur Ton").
    pub fn label(&self) -> String {
        match (self.quality, self.height) {
            (Quality::Audio, _) => Quality::Audio.label().into(),
            (Quality::Best, Some(h)) => format!("Beste ({h}p)"),
            (q, None) => q.label().into(),
            (_, Some(h)) => format!("{h}p"),
        }
    }

    /// yt-dlp's `-f` for it: `V+A` (FFmpeg joins), `V,A` (two files, the app joins), or one id.
    pub fn spec(&self, merge: Merge) -> String {
        match (&self.video, &self.audio) {
            (Some(v), Some(a)) if merge == Merge::Separate => format!("{v},{a}"),
            (Some(v), Some(a)) => format!("{v}+{a}"),
            (Some(v), None) => v.clone(),
            (None, Some(a)) => a.clone(),
            (None, None) => String::new(),
        }
    }
}

fn vrank(c: VCodec) -> u8 {
    match c {
        VCodec::Avc => 0,
        VCodec::Unknown => 1,
        VCodec::Vp9 => 2,
        VCodec::Av1 => 3,
        VCodec::Vp8 => 4,
        VCodec::Hevc => 5,
        VCodec::Other => 6,
    }
}

/// MP4 family (MediaMuxer's MPEG_4) or WebM family of a picture codec.
fn mp4_video(c: VCodec) -> bool {
    matches!(c, VCodec::Avc | VCodec::Hevc | VCodec::Av1 | VCodec::Unknown)
}

/// A pair MediaMuxer can write ([`Merge::Separate`]).
fn muxable(v: VCodec, a: ACodec) -> bool {
    (mp4_video(v) && a == ACodec::Aac) || (matches!(v, VCodec::Vp9 | VCodec::Vp8) && matches!(a, ACodec::Opus | ACodec::Vorbis))
}

/// A single file the app can keep as it is (or remux, TS → MP4) without FFmpeg.
fn single_ok(f: &Format, merge: Merge) -> bool {
    merge != Merge::Separate || matches!(f.ext.as_str(), "mp4" | "m4a" | "webm" | "ts" | "m4v")
}

/// The sound to go with a picture (or alone): the original language, not squeezed, AAC for
/// MP4 pictures (Opus for WebM ones), about 128 kbit/s rather than surround.
fn pick_audio(formats: &[Format], with: Option<VCodec>, merge: Merge) -> Option<&Format> {
    let pool: Vec<&Format> = formats.iter().filter(|f| f.video.is_none() && f.audio.is_some_and(|a| a != ACodec::Unknown && a != ACodec::Other)).collect();
    let pool: Vec<&Format> = match (merge, with) {
        (Merge::Separate, Some(v)) => pool.into_iter().filter(|f| muxable(v, f.audio.unwrap_or(ACodec::Other))).collect(),
        (Merge::Separate, None) => pool.into_iter().filter(|f| matches!(f.ext.as_str(), "m4a" | "mp4" | "webm" | "mp3")).collect(),
        _ => pool,
    };
    let wants_aac = with.is_none_or(mp4_video);
    pool.into_iter().min_by(|a, b| {
        let key = |f: &Format| {
            let codec_ok = match f.audio {
                Some(ACodec::Aac) if wants_aac => 0,
                Some(ACodec::Opus | ACodec::Vorbis) if !wants_aac => 0,
                Some(ACodec::Aac | ACodec::Opus) => 1,
                _ => 2,
            };
            let kbit = f.tbr.unwrap_or(128.0);
            // Up to 160 kbit/s: more is better; above: the nearer the better.
            let rate = if kbit <= 160.0 { (160.0 - kbit) as i64 } else { 1000 + kbit as i64 };
            (u8::from(f.drc), -f.lang_pref, codec_ok, u8::from(f.streamed()), rate)
        };
        key(a).cmp(&key(b))
    })
}

/// The picture for a height limit (None: the highest): the highest picture up to it (the
/// lowest there is when none is that small), H.264 first, a plain download before a stream,
/// at most 30 frames/s when the same height has both, then the higher bit rate.
fn pick_video(formats: &[Format], limit: Option<u32>, merge: Merge, audio_exists: bool) -> Option<&Format> {
    let pool: Vec<&Format> = formats
        .iter()
        .filter(|f| f.video.is_some())
        .filter(|f| match merge {
            // Nothing joins: picture and sound in one file (or sound unknown, no extra sound).
            Merge::None => f.audio.is_some() && (f.audio != Some(ACodec::Unknown) || !audio_exists),
            Merge::Separate => {
                let v = f.video.unwrap_or(VCodec::Other);
                if f.audio.is_some_and(|a| a != ACodec::Unknown) { single_ok(f, merge) && (muxable(v, f.audio.unwrap_or(ACodec::Other)) || f.ext == "ts") } else { mp4_video(v) || matches!(v, VCodec::Vp9 | VCodec::Vp8) }
            }
            Merge::Ffmpeg => true,
        })
        .collect();
    // A limit no picture fits (a 720p-only video and 360p): not offered; heights unknown: any.
    let heights: Vec<u32> = pool.iter().filter_map(|f| f.height).collect();
    let height = match limit {
        _ if heights.is_empty() => None,
        Some(l) => Some(heights.iter().copied().filter(|h| *h <= l).max()?),
        None => heights.iter().copied().max(),
    };
    pool.into_iter().filter(|f| height.is_none() || f.height == height).min_by(|a, b| {
        let key = |f: &Format| {
            let fps = f.fps.unwrap_or(30.0);
            (vrank(f.video.unwrap_or(VCodec::Other)), u8::from(f.streamed()), u8::from(fps > 31.0), -(f.tbr.unwrap_or(0.0) as i64))
        };
        key(a).cmp(&key(b))
    })
}

/// The choices for a video, in [`Quality::ALL`]'s order, without repeats: a quality that would
/// download what a lower one does already (a 720p video: no 1080p, no "Beste") or that no
/// picture fits (a 720p video: no 360p) isn't offered.
pub fn choices(info: &Info, merge: Merge) -> Vec<Choice> {
    let audio_exists = info.formats.iter().any(|f| f.video.is_none() && f.audio.is_some());
    let mut out: Vec<Choice> = Vec::new();
    for q in Quality::ALL {
        let choice = if q == Quality::Audio {
            pick_audio(&info.formats, None, merge).map(|a| Choice {
                quality: q,
                video: None,
                audio: Some(a.id.clone()),
                height: None,
                size: a.size,
                container: match a.audio {
                    Some(ACodec::Aac) => Container::M4a,
                    Some(ACodec::Mp3) => Container::Mp3,
                    _ => Container::from_ext(&a.ext),
                },
                everywhere: matches!(a.audio, Some(ACodec::Aac | ACodec::Mp3)),
            })
        } else {
            pick_video(&info.formats, q.height(), merge, audio_exists).and_then(|v| {
                let vc = v.video.unwrap_or(VCodec::Other);
                // Sound of its own when the picture has none (or may have none: unknown).
                let needs_audio = v.audio.is_none() || (v.audio == Some(ACodec::Unknown) && audio_exists && merge != Merge::None);
                let a = if needs_audio { pick_audio(&info.formats, Some(vc), merge) } else { None };
                if v.audio.is_none() && a.is_none() && audio_exists {
                    return None; // a picture without its sound isn't offered
                }
                let ac = a.and_then(|a| a.audio).or(v.audio);
                let container = match merge {
                    Merge::Ffmpeg if a.is_some() => {
                        if mp4_video(vc) {
                            Container::Mp4
                        } else if matches!(vc, VCodec::Vp9 | VCodec::Vp8) && matches!(ac, Some(ACodec::Opus | ACodec::Vorbis)) {
                            Container::Webm
                        } else {
                            Container::Mkv
                        }
                    }
                    Merge::Separate if a.is_some() => {
                        if mp4_video(vc) {
                            Container::Mp4
                        } else {
                            Container::Webm
                        }
                    }
                    // One file: as it comes (HLS becomes MP4 with FFmpeg, TS without; Android
                    // remuxes TS into MP4).
                    _ if v.streamed() && v.protocol.contains("m3u8") => {
                        if merge == Merge::None {
                            Container::Ts
                        } else {
                            Container::Mp4
                        }
                    }
                    _ => Container::from_ext(&v.ext),
                };
                let size = match (v.size, a.map(|a| a.size)) {
                    (Some(x), Some(Some(y))) => Some(x + y),
                    (Some(x), None) => Some(x),
                    _ => None,
                };
                Some(Choice {
                    quality: q,
                    video: Some(v.id.clone()),
                    audio: a.map(|a| a.id.clone()),
                    height: v.height,
                    size,
                    container,
                    everywhere: matches!(vc, VCodec::Avc | VCodec::Unknown) && matches!(ac, Some(ACodec::Aac | ACodec::Mp3 | ACodec::Unknown) | None) && matches!(container, Container::Mp4),
                })
            })
        };
        if let Some(c) = choice
            && !out.iter().any(|o| o.video == c.video && o.audio == c.audio)
        {
            out.push(c);
        }
    }
    out
}

/// The choice for `want`, else the nearest offered below it, else the first.
pub fn preferred(choices: &[Choice], want: Quality) -> Option<usize> {
    if let Some(i) = choices.iter().position(|c| c.quality == want) {
        return Some(i);
    }
    let rank = |q: Quality| Quality::ALL.iter().position(|x| *x == q).unwrap_or(0);
    choices.iter().enumerate().filter(|(_, c)| c.quality != Quality::Audio && rank(c.quality) <= rank(want)).map(|(i, _)| i).next_back().or(if choices.is_empty() { None } else { Some(0) })
}

/// A size as people read it ("84 MB", "1,4 GB"; German comma).
pub fn size_text(bytes: u64) -> String {
    const MB: f64 = 1_000_000.0;
    let b = bytes as f64;
    if b >= 1000.0 * MB {
        format!("{:.1} GB", b / (1000.0 * MB)).replace('.', ",")
    } else if b >= 10.0 * MB {
        format!("{} MB", (b / MB).round() as u64)
    } else if b >= 0.1 * MB {
        format!("{:.1} MB", b / MB).replace('.', ",")
    } else {
        format!("{} KB", (b / 1000.0).ceil() as u64)
    }
}

/// The subtitle languages fetched (at most [`SUBS_MAX`]): people's subtitles in the app's
/// language, German, English and the video's language; else the automatic captions of the
/// video's own language (its original) and, translated, the app's language.
pub fn sub_langs(info: &Info, app_lang: &str) -> Vec<String> {
    let base = |l: &str| l.split(['-', '_']).next().unwrap_or(l).to_ascii_lowercase();
    let own = info.language.as_deref().map(base);
    let mut wanted: Vec<String> = vec![base(app_lang), "de".into(), "en".into()];
    if let Some(o) = &own {
        wanted.push(o.clone());
    }
    wanted.dedup();
    let mut out: Vec<String> = Vec::new();
    for w in &wanted {
        if let Some(l) = info.subtitles.iter().find(|l| base(l) == *w)
            && !out.contains(l)
        {
            out.push(l.clone());
        }
    }
    if out.is_empty()
        && let Some(o) = &own
    {
        let orig = format!("{o}-orig");
        if let Some(l) = info.auto_captions.iter().find(|l| **l == orig).or_else(|| info.auto_captions.iter().find(|l| **l == *o)) {
            out.push(l.clone());
        }
        let app = base(app_lang);
        if app != *o && info.auto_captions.contains(&app) {
            out.push(app);
        }
    }
    out.truncate(SUBS_MAX);
    out
}

// --- the program's arguments ------------------------------------------------------------------

/// Where the programs are (for the arguments).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Programs {
    /// QuickJS-ng's `qjs` (n0te's copy).
    pub qjs: Option<String>,
    /// Use the system's Deno / Node.js too when there (faster than QuickJS; desktop).
    pub system_js: bool,
    /// FFmpeg's folder or program (desktop).
    pub ffmpeg: Option<String>,
    /// yt-dlp's cache (YouTube's player code …).
    pub cache: Option<String>,
}

/// An address yt-dlp may be given: a web page, one line, not too long.
pub fn url_ok(url: &str) -> bool {
    let u = url.trim();
    crate::webshare::is_web(u) && u.len() <= URL_MAX && !u.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// One video of a playlist or of a page with several (yt-dlp's entries, `--flat-playlist`).
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// What yt-dlp is asked about next: the video's page, or its file.
    pub url: String,
    pub title: String,
    /// Seconds.
    pub duration: Option<f64>,
}

/// The most entries offered; yt-dlp lists only these (`--playlist-items`).
pub const ENTRIES_MAX: usize = 50;
const ENTRIES_ASKED: &str = "1:50";

/// The videos of a playlist or of a page with several in yt-dlp's JSON (untrusted): their
/// addresses (web pages or files, never the list's own page again), each once, at most
/// [`ENTRIES_MAX`]. Empty: not a list.
pub fn entries(json: &[u8]) -> Vec<Entry> {
    if json.len() > INFO_MAX {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_slice::<Value>(json) else { return Vec::new() };
    if !matches!(v.get("_type").and_then(Value::as_str), Some("playlist" | "multi_video")) {
        return Vec::new();
    }
    let own: Vec<String> = ["webpage_url", "original_url", "url"].iter().map(|k| text(&v, k, URL_MAX)).filter(|u| !u.is_empty()).collect();
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for e in v.get("entries").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or_default().iter().take(ENTRIES_MAX * 4) {
        if out.len() >= ENTRIES_MAX {
            break;
        }
        // Its address; else (a file the page shows, resolved) its best format's; else its page.
        let formats = e.get("formats").and_then(Value::as_array).map(|a| a.iter().rev().map(|f| text(f, "url", URL_MAX)).collect::<Vec<_>>()).unwrap_or_default();
        let url = std::iter::once(text(e, "url", URL_MAX)).chain(formats).chain(std::iter::once(text(e, "webpage_url", URL_MAX))).find(|u| url_ok(u) && !own.contains(u));
        let Some(url) = url else { continue };
        if !seen.insert(url.clone()) {
            continue;
        }
        out.push(Entry { url, title: text(e, "title", 300), duration: num(e, "duration") });
    }
    out
}

/// What every run gets: no config files, no plugins, nothing fetched beyond the video, the
/// JavaScript engines, plain output.
fn common(p: &Programs) -> Vec<String> {
    let mut a: Vec<String> = ["--ignore-config", "--no-plugin-dirs", "--no-remote-components", "--no-update", "--color", "never", "--encoding", "utf-8", "--no-playlist", "--no-js-runtimes"].iter().map(|s| s.to_string()).collect();
    if p.system_js {
        for r in ["deno", "node"] {
            a.extend(["--js-runtimes".to_string(), r.to_string()]);
        }
    }
    if let Some(q) = &p.qjs {
        a.extend(["--js-runtimes".to_string(), format!("quickjs:{q}")]);
    }
    match &p.cache {
        Some(c) => a.extend(["--cache-dir".to_string(), c.clone()]),
        None => a.push("--no-cache-dir".into()),
    }
    a
}

/// The arguments that ask about a video (`--dump-single-json`; playlists aren't resolved).
pub fn info_args(url: &str, p: &Programs) -> Result<Vec<String>, Problem> {
    if !url_ok(url) {
        return Err(Problem::NotWeb);
    }
    let mut a = common(p);
    a.extend(["--dump-single-json", "--flat-playlist", "--playlist-items", ENTRIES_ASKED, "--no-warnings", "--"].iter().map(|s| s.to_string()));
    a.push(url.trim().to_string());
    Ok(a)
}

/// The arguments that download `choice` into `dir` from the JSON asked before (`info.json`
/// there: nothing is looked up twice), with subtitles `subs`. The files are named by n0te
/// (`video.*`), never by the video's title.
pub fn download_args(choice: &Choice, merge: Merge, dir: &str, subs: &[String], p: &Programs) -> Vec<String> {
    let mut a = common(p);
    let info = Path::new(dir).join(INFO_FILE).to_string_lossy().into_owned();
    a.extend(["--load-info-json".to_string(), info, "-f".to_string(), choice.spec(merge), "-P".to_string(), dir.to_string()]);
    // Two files for the app to join: each named by its format.
    let name = if merge == Merge::Separate && choice.video.is_some() && choice.audio.is_some() { "video.f%(format_id)s.%(ext)s" } else { "video.%(ext)s" };
    a.extend(["-o".to_string(), name.to_string(), "-o".to_string(), "subtitle:video.%(ext)s".to_string(), "-o".to_string(), "thumbnail:video.%(ext)s".to_string()]);
    a.extend(["--restrict-filenames", "--no-mtime", "--no-part", "--newline", "--progress-delta", "0.5", "--progress-template"].iter().map(|s| s.to_string()));
    a.push(format!("download:{PROGRESS}%(progress)j"));
    a.push("--write-thumbnail".into());
    let subs: Vec<&String> = subs.iter().filter(|l| safe_lang(l)).collect();
    if !subs.is_empty() {
        a.extend(["--write-subs".to_string(), "--write-auto-subs".to_string(), "--sub-langs".to_string(), subs.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","), "--sub-format".to_string(), "vtt/best".to_string()]);
    }
    if merge == Merge::Ffmpeg {
        if let Some(f) = &p.ffmpeg {
            a.extend(["--ffmpeg-location".to_string(), f.clone()]);
        }
        if choice.video.is_some() && choice.audio.is_some() {
            a.extend(["--merge-output-format".to_string(), choice.container.ext().to_string()]);
        }
    }
    a
}

// --- progress ---------------------------------------------------------------------------------

/// What a download is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Downloading,
    /// FFmpeg joins picture and sound, or repairs a stream.
    Joining,
    Done,
}

/// Follows yt-dlp's output: n0te's progress lines (`--progress-template`) and its "[Merger]"
/// lines; how far in all, how fast, how long still.
#[derive(Debug, Clone, PartialEq)]
pub struct Tracker {
    /// The bytes expected in all (the choice's size), if known.
    pub expected: Option<u64>,
    /// Each media file: name, bytes so far, its size.
    files: Vec<(String, u64, Option<u64>)>,
    pub phase: Phase,
    /// Bytes per second.
    pub speed: Option<f64>,
    /// Seconds still.
    pub eta: Option<u64>,
}

/// One of n0te's progress lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub status: String,
    pub file: String,
    pub done: u64,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
}

/// Reads one of n0te's progress lines (None: another line, or not readable).
pub fn parse_progress(line: &str) -> Option<Progress> {
    let json = line.trim_end().strip_prefix(PROGRESS)?;
    if json.len() > LINE_MAX {
        return None;
    }
    let v: Value = serde_json::from_str(json).ok()?;
    let file = text(&v, "filename", 4096);
    // Only the name: where it is was decided by n0te.
    let file = file.rsplit(['/', '\\']).next().unwrap_or("").to_string();
    Some(Progress {
        status: text(&v, "status", 20),
        file,
        done: num(&v, "downloaded_bytes").unwrap_or(0.0) as u64,
        total: num(&v, "total_bytes").or_else(|| num(&v, "total_bytes_estimate")).map(|t| t as u64).filter(|t| *t > 0),
        speed: num(&v, "speed"),
        eta: num(&v, "eta").map(|e| e as u64),
    })
}

/// Files that are not the video (subtitles, the picture): not counted.
fn side_file(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "vtt" | "srt" | "srv1" | "srv2" | "srv3" | "json3" | "ttml" | "ass" | "lrc" | "webp" | "jpg" | "jpeg" | "png" | "json")
}

impl Tracker {
    pub fn new(expected: Option<u64>) -> Tracker {
        Tracker { expected: expected.filter(|e| *e > 0), files: Vec::new(), phase: Phase::Starting, speed: None, eta: None }
    }

    /// Takes one line of yt-dlp's output; true when something changed.
    pub fn feed(&mut self, line: &str) -> bool {
        let line = line.trim_end();
        if line.starts_with("[Merger]") || line.starts_with("[Fixup") || line.starts_with("[VideoRemuxer]") || line.starts_with("[VideoConvertor]") {
            self.phase = Phase::Joining;
            self.speed = None;
            self.eta = None;
            return true;
        }
        let Some(p) = parse_progress(line) else { return false };
        if p.file.is_empty() || side_file(&p.file) {
            return false;
        }
        self.phase = Phase::Downloading;
        let done = if p.status == "finished" { p.total.unwrap_or(p.done).max(p.done) } else { p.done };
        if let Some(f) = self.files.iter_mut().find(|f| f.0 == p.file) {
            f.1 = done;
            f.2 = p.total.or(f.2);
        } else if self.files.len() < 16 {
            self.files.push((p.file, done, p.total));
        }
        self.speed = p.speed;
        self.eta = p.eta;
        true
    }

    /// Bytes downloaded so far.
    pub fn done(&self) -> u64 {
        self.files.iter().map(|f| f.1).sum()
    }

    /// Bytes expected in all (the choice's size, else the files' own; 0: not known).
    pub fn total(&self) -> u64 {
        let known: u64 = self.files.iter().map(|f| f.2.unwrap_or(f.1)).sum();
        self.expected.unwrap_or(0).max(known)
    }

    /// How far in all, 0..=1 (not 1 before it's done).
    pub fn fraction(&self) -> f32 {
        if self.phase == Phase::Done {
            return 1.0;
        }
        if self.phase == Phase::Joining {
            return 0.99;
        }
        let known: u64 = self.files.iter().map(|f| f.2.unwrap_or(f.1)).sum();
        let all = self.expected.unwrap_or(0).max(known);
        if all == 0 {
            return 0.0;
        }
        (self.done() as f64 / all as f64).clamp(0.0, 0.99) as f32
    }
}

// --- the result -------------------------------------------------------------------------------

/// What a file is, from its first bytes.
pub fn sniff(head: &[u8]) -> Option<Container> {
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        return Some(if &head[8..12] == b"M4A " { Container::M4a } else { Container::Mp4 });
    }
    if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        let webm = head.windows(4).take(64).any(|w| w == b"webm");
        return Some(if webm { Container::Webm } else { Container::Mkv });
    }
    if head.len() >= 189 && head[0] == 0x47 && head[188] == 0x47 {
        return Some(Container::Ts);
    }
    if head.starts_with(b"ID3") || (head.len() >= 2 && head[0] == 0xff && head[1] & 0xe0 == 0xe0) {
        return Some(Container::Mp3);
    }
    None
}

/// Why a downloaded file isn't taken.
#[derive(Debug, Clone, PartialEq)]
pub enum Bad {
    /// No file, or an empty one.
    Missing,
    /// Not a video or sound file.
    NotMedia,
    /// Much shorter than the video (seconds: expected, found).
    TooShort(f64, f64),
}

/// Checks a downloaded file: there, a media file, as long as the video (when the length could
/// be measured: within 2 % or 3 s).
pub fn check(size: u64, head: &[u8], expected: Option<f64>, measured: Option<f64>) -> Result<Container, Bad> {
    if size == 0 {
        return Err(Bad::Missing);
    }
    let c = sniff(head).ok_or(Bad::NotMedia)?;
    if let (Some(e), Some(m)) = (expected, measured)
        && e > 0.0
        && m + (e * 0.02).max(3.0) < e
    {
        return Err(Bad::TooShort(e, m));
    }
    Ok(c)
}

/// A subtitle file kept with a download.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubFile {
    pub lang: String,
    pub file: String,
    /// Automatic captions (not by people).
    pub auto: bool,
}

/// What n0te keeps about a finished download ([`META_FILE`], JSON beside the file): enough to
/// make it a video of a notebook later (package V's model) without asking the site again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Downloaded {
    /// The address it was downloaded from (the page the user was on).
    pub url: String,
    /// The video's own page (yt-dlp's `webpage_url`; YouTube: the watch address).
    #[serde(default)]
    pub page: String,
    /// The site's id for it.
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub extractor: String,
    pub title: String,
    #[serde(default)]
    pub uploader: String,
    /// Seconds.
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    #[serde(default)]
    pub subtitles: Vec<SubFile>,
    /// The video's picture (yt-dlp's thumbnail), a file beside it.
    #[serde(default)]
    pub thumbnail: Option<String>,
    /// The video (or sound) file, beside this.
    pub file: String,
    pub bytes: u64,
    pub container: Container,
    #[serde(default)]
    pub height: Option<u32>,
    pub quality: Quality,
    /// Plays in every n0te (H.264/AAC MP4).
    #[serde(default)]
    pub everywhere: bool,
    /// When (unix ms).
    pub at: u64,
    /// yt-dlp's version.
    #[serde(default)]
    pub tool: String,
}

impl Downloaded {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(s: &str) -> Option<Downloaded> {
        if s.len() > 4 << 20 {
            return None;
        }
        serde_json::from_str(s).ok()
    }
}

/// The files in a finished job's folder: the video (or sound), the subtitles, the picture.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub media: Vec<String>,
    pub subtitles: Vec<SubFile>,
    pub thumbnail: Option<String>,
}

/// Sorts a job folder's file names (n0te named them `video.*`).
pub fn found(names: &[String], auto_langs: &[String]) -> Found {
    let mut f = Found::default();
    for n in names {
        if !n.starts_with("video.") || n.ends_with(".part") || n.ends_with(".ytdl") || n.ends_with(".temp") {
            continue;
        }
        let ext = n.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "vtt" | "srt" | "srv3" | "json3" | "ttml" => {
                // video.<lang>.<ext>
                let lang = n.trim_start_matches("video.").rsplit_once('.').map(|(l, _)| l.to_string()).unwrap_or_default();
                if safe_lang(&lang) {
                    f.subtitles.push(SubFile { auto: auto_langs.contains(&lang), lang, file: n.clone() });
                }
            }
            "webp" | "jpg" | "jpeg" | "png" => f.thumbnail = Some(n.clone()),
            "mp4" | "m4a" | "webm" | "mkv" | "ts" | "mp3" | "m4v" | "mov" | "ogg" | "opus" => f.media.push(n.clone()),
            _ => {}
        }
    }
    f.media.sort();
    f.subtitles.sort_by(|a, b| a.lang.cmp(&b.lang));
    f
}

/// What is kept about a finished download of `choice` from `url` (the page it was asked on):
/// the video file `file` (`bytes`, `container` as sniffed) and what came with it.
#[allow(clippy::too_many_arguments)]
pub fn downloaded(url: &str, info: &Info, choice: &Choice, file: &str, bytes: u64, container: Container, found: &Found, at: u64) -> Downloaded {
    Downloaded {
        url: clean(url, URL_MAX),
        page: info.page.clone(),
        id: info.id.clone(),
        extractor: info.extractor.clone(),
        title: info.title.clone(),
        uploader: info.uploader.clone(),
        duration: info.duration,
        chapters: info.chapters.clone(),
        subtitles: found.subtitles.clone(),
        thumbnail: found.thumbnail.clone(),
        file: file.to_string(),
        bytes,
        container,
        height: choice.height,
        quality: choice.quality,
        everywhere: choice.everywhere && matches!(container, Container::Mp4 | Container::M4a),
        at,
        tool: info.tool.clone(),
    }
}

/// A file name for a download from its title: no folders, no characters Windows or Android
/// refuse, not a reserved Windows name, at most 80 characters, never empty.
pub fn file_name(title: &str, ext: &str) -> String {
    let mut s: String = title.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c }).collect();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s = s.chars().take(80).collect();
    let s = s.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let s = if s.is_empty() || reserved.contains(&stem.as_str()) { format!("Video {s}").trim().to_string() } else { s };
    let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    if ext.is_empty() { s } else { format!("{s}.{ext}") }
}

// --- Android: joining picture and sound -------------------------------------------------------

/// What the Android app does with a job's files (MediaMuxer / MediaExtractor).
#[derive(Debug, Clone, PartialEq)]
pub enum MuxPlan {
    /// One file, kept as it is.
    Keep(String),
    /// One MPEG-TS file (HLS): its tracks copied into an MP4.
    Remux { from: String, to: String },
    /// Picture and sound copied into one file of `container` (MP4 or WebM).
    Join { video: String, audio: String, to: String, container: Container },
}

/// The plan for a separate download ([`Merge::Separate`]): which files came (`video.f<id>.<ext>`
/// or `video.<ext>`) and what they become (`video.mp4` / `video.webm`).
pub fn mux_plan(choice: &Choice, media: &[String], head_of: impl Fn(&str) -> Option<Container>) -> Option<MuxPlan> {
    let named = |id: &Option<String>| id.as_ref().and_then(|id| media.iter().find(|m| m.starts_with(&format!("video.f{id}."))).cloned());
    match (named(&choice.video), named(&choice.audio)) {
        (Some(v), Some(a)) => {
            let container = if choice.container == Container::Webm { Container::Webm } else { Container::Mp4 };
            Some(MuxPlan::Join { video: v, audio: a, to: format!("video.{}", container.ext()), container })
        }
        _ => {
            let one = media.first()?.clone();
            match head_of(&one) {
                Some(Container::Ts) => Some(MuxPlan::Remux { from: one, to: "video.mp4".into() }),
                Some(_) => Some(MuxPlan::Keep(one)),
                None => None,
            }
        }
    }
}

// --- the tools --------------------------------------------------------------------------------

/// yt-dlp's release for this system (`os`: "linux", "windows", "android"; `arch`: Rust's
/// `std::env::consts::ARCH`): the program's name in the release.
pub fn ytdlp_asset(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("linux", "x86_64") => "yt-dlp_linux",
        ("linux", "aarch64") => "yt-dlp_linux_aarch64",
        ("windows", "x86_64") => "yt-dlp.exe",
        ("windows", "aarch64") => "yt-dlp_arm64.exe",
        // Python's own: the zipapp, run in the app's Python.
        ("android", _) => "yt-dlp",
        _ => return None,
    })
}

/// yt-dlp's releases.
pub const YTDLP_RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases";

/// Where the newest release redirects to: `…/releases/latest` answers with
/// `…/releases/tag/<tag>`; the tag (digits and dots only).
pub fn tag_from_location(location: &str) -> Option<String> {
    let tag = location.trim().trim_end_matches('/').rsplit_once("/releases/tag/")?.1;
    (!tag.is_empty() && tag.len() <= 32 && tag.chars().all(|c| c.is_ascii_digit() || c == '.')).then(|| tag.to_string())
}

/// A file of yt-dlp's release `tag`.
pub fn ytdlp_url(tag: &str, file: &str) -> String {
    format!("{YTDLP_RELEASES}/download/{tag}/{file}")
}

/// Whether version `a` is newer than `b` (yt-dlp's dotted dates, "2026.12.12[.1]").
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |s: &str| s.trim().split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a) > parts(b)
}

/// The SHA-256 of `file` in a checksum list (`<hex>  <name>` lines; `*name` too).
pub fn sum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, name) = l.trim().split_once(char::is_whitespace)?;
        let hash = hash.to_ascii_lowercase();
        (name.trim().trim_start_matches('*') == file && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())).then_some(hash)
    })
}

/// SHA-256 of bytes, as hex.
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(data))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// SHA-256 of a file, as hex (read in pieces).
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::Digest;
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// Whether a downloaded file is the one the list names: true only when the list has it and the
/// sums are equal.
pub fn verify(sums: &str, file: &str, actual: &str) -> bool {
    sum_for(sums, file).is_some_and(|s| s.eq_ignore_ascii_case(actual.trim()))
}

/// A program pinned to a version and its SHA-256 (QuickJS-ng).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pinned {
    pub version: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
}

/// QuickJS-ng, the JavaScript engine yt-dlp gets (MIT; 0.12 or newer is fast enough).
pub const QJS_VERSION: &str = "0.18.0";

/// QuickJS-ng's `qjs` for this system (the desktop; Android builds it from the source, see
/// scripts/build-android.sh). Windows on ARM runs the x64 one.
pub fn qjs_pin(os: &str, arch: &str) -> Option<Pinned> {
    Some(match (os, arch) {
        ("linux", "x86_64") => Pinned { version: QJS_VERSION, url: "https://github.com/quickjs-ng/quickjs/releases/download/v0.18.0/qjs-linux-x86_64", sha256: "85ded23b9fabe8c1644fc40a8d2bbdd71157affcbd807359c618cc717ee24d7d" },
        ("linux", "aarch64") => Pinned { version: QJS_VERSION, url: "https://github.com/quickjs-ng/quickjs/releases/download/v0.18.0/qjs-linux-aarch64", sha256: "2c005c7171424a598d31c53c8dc4a0ae2e4958eb6fbb37908c885a307c78187c" },
        ("windows", "x86_64" | "aarch64") => Pinned { version: QJS_VERSION, url: "https://github.com/quickjs-ng/quickjs/releases/download/v0.18.0/qjs-windows-x86_64.exe", sha256: "ff03398d74ea6e6bd3a8e58058f7003225abcac229d7d57775b7aaae812a49c7" },
        _ => return None,
    })
}

/// yt-dlp's FFmpeg builds (GPL; downloaded as a program of its own, never part of n0te).
pub const FFMPEG_RELEASE: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest";

/// The FFmpeg build for this system: its archive's name (Linux: a static .tar.xz; Windows:
/// the "shared" zip, half the size).
pub fn ffmpeg_asset(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("linux", "x86_64") => "ffmpeg-master-latest-linux64-gpl.tar.xz",
        ("linux", "aarch64") => "ffmpeg-master-latest-linuxarm64-gpl.tar.xz",
        ("windows", "x86_64") => "ffmpeg-master-latest-win64-gpl-shared.zip",
        ("windows", "aarch64") => "ffmpeg-master-latest-winarm64-gpl-shared.zip",
        _ => return None,
    })
}

/// Whether to look for a newer yt-dlp now: never checked, or the last check is a week old
/// (or in the future: the clock was changed).
pub fn update_due(last_check_ms: u64, now_ms: u64) -> bool {
    last_check_ms == 0 || now_ms < last_check_ms || now_ms - last_check_ms >= UPDATE_EVERY_MS
}

/// Whether a failed run looks like yt-dlp is out of date (a site changed): its extractor
/// errors ask to update; YouTube's JavaScript challenges and signatures fail.
pub fn worth_updating(stderr: &str) -> bool {
    let s = stderr.to_ascii_lowercase();
    ["yt-dlp -u", "unable to extract", "nsig extraction failed", "signature extraction failed", "n challenge", "js challenge", "please report this issue", "unsupported url"].iter().any(|m| s.contains(m)) && !s.contains("http error 404")
}

/// The last error line of yt-dlp's output, for people ("ERROR: [youtube] x: …" → "…").
pub fn error_line(stderr: &str) -> Option<String> {
    let line = stderr.lines().rev().find(|l| l.trim_start().starts_with("ERROR:"))?;
    let msg = line.trim_start().trim_start_matches("ERROR:").trim();
    // "[youtube] id: message"
    let msg = match msg.strip_prefix('[').and_then(|m| m.split_once("] ")) {
        Some((_, rest)) => rest.split_once(": ").map_or(rest, |(_, m)| m),
        None => msg,
    };
    let msg = msg.split("; please report this issue").next().unwrap_or(msg);
    Some(clean(msg, 300))
}

// --- which videos go where --------------------------------------------------------------------

/// "Videos abgleichen und sichern": which video files go to the user's other devices and to
/// the cloud (each device decides for itself; guests never get video files).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoSync {
    /// Every video's file.
    All,
    /// None: each device keeps its own (the notes and the online address still sync).
    None,
    /// Only videos marked "sichern/abgleichen" (the default: a 1 GB lecture doesn't fill the
    /// tablet or the cloud unless someone wants it there).
    #[default]
    Selected,
}

impl VideoSync {
    pub const ALL: [VideoSync; 3] = [VideoSync::All, VideoSync::None, VideoSync::Selected];

    pub fn key(self) -> &'static str {
        match self {
            VideoSync::All => "all",
            VideoSync::None => "none",
            VideoSync::Selected => "selected",
        }
    }

    pub fn from_key(k: &str) -> VideoSync {
        VideoSync::ALL.into_iter().find(|v| v.key() == k.trim()).unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            VideoSync::All => "Alle",
            VideoSync::None => "Keine",
            VideoSync::Selected => "Nur ausgewählte",
        }
    }
}

/// Where a video file would go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The user's other devices (n0te-sync).
    OwnDevice,
    /// Cloud sync and backups.
    Cloud,
    /// Guests of a shared notebook.
    Guest,
}

/// Whether a video's file (marked "sichern/abgleichen" or not) goes to `to`.
pub fn video_goes(policy: VideoSync, marked: bool, to: Target) -> bool {
    match to {
        Target::Guest => false,
        Target::OwnDevice | Target::Cloud => match policy {
            VideoSync::All => true,
            VideoSync::None => false,
            VideoSync::Selected => marked,
        },
    }
}

/// The file in the library (each device's own; read by the app and n0te-sync).
pub const SYNC_FILE: &str = "video-sync.txt";

/// The device's [`VideoSync`] (the default when not set).
pub fn read_sync(library: &Path) -> VideoSync {
    std::fs::read_to_string(library.join(SYNC_FILE)).map(|t| VideoSync::from_key(t.lines().next().unwrap_or(""))).unwrap_or_default()
}

/// Keeps the device's [`VideoSync`].
pub fn write_sync(library: &Path, policy: VideoSync) -> std::io::Result<()> {
    std::fs::create_dir_all(library)?;
    crate::store::write_atomic(&library.join(SYNC_FILE), format!("{}\n", policy.key()).as_bytes()).map_err(|e| std::io::Error::other(e.to_string()))
}

impl From<VideoSync> for crate::video::SyncVideos {
    fn from(p: VideoSync) -> Self {
        match p {
            VideoSync::All => crate::video::SyncVideos::All,
            VideoSync::None => crate::video::SyncVideos::None,
            VideoSync::Selected => crate::video::SyncVideos::Chosen,
        }
    }
}

/// The largest video file that goes into the cloud (and its backups): the cloud encrypts each
/// file whole in memory. Bigger ones still go to own devices (n0te-sync streams them).
pub const CLOUD_VIDEO_MAX: u64 = 256 << 20;

/// The local video files of `nb` that go to the user's other devices and the cloud under
/// `policy` (never to guests: they get only a notebook's pages, PDFs and pictures).
pub fn video_files_to_sync(nb: &crate::notebook::Notebook, policy: VideoSync) -> Vec<String> {
    crate::video::files_to_sync(&nb.video_files(), policy.into())
}

/// The local video files of `nb` this device doesn't fetch from others under `policy`.
pub fn video_files_kept_out(nb: &crate::notebook::Notebook, policy: VideoSync) -> Vec<String> {
    let synced = video_files_to_sync(nb, policy);
    nb.video_files().into_iter().map(|(_, f, _)| f.blob).filter(|b| !synced.contains(b)).collect()
}

// --- a download into a notebook ---------------------------------------------------------------

/// The MIME type of a container (the player's and the PDF attachment's).
pub fn mime(c: Container) -> &'static str {
    match c {
        Container::Mp4 => "video/mp4",
        Container::Webm => "video/webm",
        Container::M4a => "audio/mp4",
        Container::Mkv => "video/x-matroska",
        Container::Ts => "video/mp2t",
        Container::Mp3 => "audio/mpeg",
        Container::Other => "",
    }
}

/// A finished download stored in the library (its file as a blob, its subtitles as a
/// transcript blob), ready to go into a notebook ([`attach`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub file: crate::video::VideoFile,
    /// The transcript's blob and language.
    pub transcript: Option<(String, String)>,
}

/// Stores the download in `dir` (described by `meta`) in the library: the file streamed into a
/// blob (any size), the best subtitles (people's in the app's language `lang`, else people's,
/// else the automatic original ones) as a transcript blob.
pub fn prepare(lib: &crate::store::Library, dir: &Path, meta: &Downloaded, lang: &str) -> crate::Result<Prepared> {
    let name = Path::new(&meta.file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if name.is_empty() {
        return Err(crate::Error::Invalid("no file".into()));
    }
    let path = dir.join(&name);
    let bytes = std::fs::metadata(&path)?.len();
    let blob = lib.put_blob_file(&path)?;
    let file = crate::video::VideoFile { blob, name, bytes, mime: mime(meta.container).to_string() };
    let base = |l: &str| l.split(['-', '_']).next().unwrap_or(l).to_ascii_lowercase();
    let mut subs: Vec<&SubFile> = meta.subtitles.iter().collect();
    subs.sort_by_key(|s| (s.auto, base(&s.lang) != base(lang), !s.lang.ends_with("-orig")));
    let mut transcript = None;
    for s in subs {
        let Some(sub_name) = Path::new(&s.file).file_name() else { continue };
        let Ok(text) = std::fs::read_to_string(dir.join(sub_name)) else { continue };
        let cues = crate::video::captions::parse_any(&text);
        if cues.is_empty() {
            continue;
        }
        let lang = base(&s.lang);
        let blob = lib.put_blob(crate::video::captions::encode(&lang, &cues).as_bytes())?;
        transcript = Some((blob, lang));
        break;
    }
    Ok(Prepared { file, transcript })
}

/// Puts a prepared download into notebook `nb`: the video of its page (found by its address,
/// else made), or a video that is only the file; the file attached; its chapters, transcript and
/// length where the video has none yet. The video's id (save the notebook afterwards).
pub fn attach(nb: &crate::notebook::Notebook, meta: &Downloaded, p: &Prepared) -> crate::Result<String> {
    let url = [meta.page.as_str(), meta.url.as_str()].into_iter().find(|u| crate::webshare::is_web(u) && !crate::video::canonical(u).is_empty());
    let id = match url {
        Some(u) => nb.add_video(u, &meta.title, meta.duration.unwrap_or(0.0))?,
        None => nb.add_video_file(&p.file, &meta.title, meta.duration.unwrap_or(0.0))?,
    };
    nb.set_video_file(&id, Some(&p.file))?;
    let v = nb.video(&id).ok_or_else(|| crate::Error::NotFound(format!("video {id}")))?;
    if v.chapters.is_empty() && !meta.chapters.is_empty() {
        let ch: Vec<crate::video::Chapter> = meta.chapters.iter().map(|c| crate::video::Chapter { t: c.start, title: c.title.clone() }).collect();
        nb.set_video_chapters(&id, &ch)?;
    }
    if v.transcript.is_empty()
        && let Some((blob, lang)) = &p.transcript
    {
        nb.set_video_transcript(&id, blob, lang)?;
    }
    if let Some(d) = meta.duration {
        nb.set_video_duration(&id, d)?;
    }
    Ok(id)
}

/// The notice before the first download (once per device).
pub const NOTICE: &str = "Lade nur Videos herunter, die du speichern darfst — z. B. eigene, frei lizenzierte, Mediatheken oder Kursaufzeichnungen. YouTube erlaubt Herunterladen in seinen Nutzungsbedingungen nicht.";

#[cfg(test)]
mod tests {
    use super::*;

    /// A video like YouTube's (shortened): storyboards, DRC sound, H.264/VP9/AV1, HLS copies,
    /// one progressive format (18), an unknown codec, a surround track.
    fn youtube() -> String {
        let f = |id: &str, ext: &str, v: &str, a: &str, h: u32, fps: u32, tbr: f64, size: u64, proto: &str, note: &str| {
            let v = if v == "null" { "null".to_string() } else { format!("\"{v}\"") };
            let a = if a == "null" { "null".to_string() } else { format!("\"{a}\"") };
            let h = if h == 0 { "null".to_string() } else { h.to_string() };
            let size = if size == 0 { "null".to_string() } else { size.to_string() };
            format!(r#"{{"format_id":"{id}","ext":"{ext}","vcodec":{v},"acodec":{a},"height":{h},"fps":{fps},"tbr":{tbr},"filesize":{size},"protocol":"{proto}","format_note":"{note}"}}"#)
        };
        let formats = [
            f("sb0", "mhtml", "none", "none", 180, 0, 0.2, 0, "mhtml", "storyboard"),
            f("139-drc", "m4a", "none", "mp4a.40.5", 0, 0, 48.0, 3_871_021, "https", "low, DRC"),
            f("139", "m4a", "none", "mp4a.40.5", 0, 0, 48.0, 3_871_021, "https", "low"),
            f("249", "webm", "none", "opus", 0, 0, 49.0, 3_933_552, "https", "low"),
            f("140-drc", "m4a", "none", "mp4a.40.2", 0, 0, 129.0, 10_271_496, "https", "medium, DRC"),
            f("140", "m4a", "none", "mp4a.40.2", 0, 0, 129.0, 10_271_496, "https", "medium"),
            f("251", "webm", "none", "opus", 0, 0, 128.0, 10_206_682, "https", "medium"),
            f("380", "m4a", "none", "ac-3", 0, 0, 384.0, 30_468_809, "https", "high"),
            f("773", "m4a", "null", "null", 0, 0, 336.0, 26_687_260, "https", "medium"),
            f("160", "mp4", "avc1.4D400C", "none", 144, 30, 57.0, 4_541_422, "https", "144p"),
            f("134", "mp4", "avc1.4D401E", "none", 360, 30, 250.0, 19_844_234, "https", "360p"),
            f("18", "mp4", "avc1.42001E", "mp4a.40.2", 360, 30, 379.0, 0, "https", "360p"),
            f("230", "mp4", "avc1.4D401E", "none", 360, 30, 818.0, 0, "m3u8_native", "VISI"),
            f("243", "webm", "vp9", "none", 360, 30, 322.0, 25_547_214, "https", "360p"),
            f("136", "mp4", "avc1.4D401F", "none", 720, 30, 1195.0, 94_822_632, "https", "720p"),
            f("298", "mp4", "avc1.4D4020", "none", 720, 60, 2016.0, 159_981_757, "https", "720p60"),
            f("247", "webm", "vp9", "none", 720, 30, 1034.0, 82_044_010, "https", "720p"),
            f("299", "mp4", "avc1.64002A", "none", 1080, 60, 3557.0, 282_209_171, "https", "1080p60"),
            f("303", "webm", "vp9", "none", 1080, 60, 3289.0, 260_930_709, "https", "1080p60"),
            f("315", "webm", "vp9", "none", 2160, 60, 18517.0, 1_468_852_876, "https", "2160p60"),
            f("401", "mp4", "av01.0.13M.08", "none", 2160, 60, 8844.0, 701_544_095, "https", "2160p60"),
        ];
        format!(
            r#"{{"_type":"video","id":"aqz-KE-bpKQ","title":"Big Buck Bunny\n60fps","webpage_url":"https://www.youtube.com/watch?v=aqz-KE-bpKQ","extractor_key":"Youtube","uploader":"Blender","duration":635,"language":"en","formats":[{}],"subtitles":{{}},"automatic_captions":{{"en-orig":[],"en":[],"de":[],"fr":[],"live_chat":[],"-x":[]}},"chapters":[{{"start_time":0,"end_time":60.5,"title":"Intro"}},{{"start_time":60.5,"end_time":635,"title":"Bunny"}}],"_version":{{"version":"2026.12.12"}}}}"#,
            formats.join(",")
        )
    }

    #[test]
    fn reads_a_youtube_video_and_leaves_out_what_cant_be_taken() {
        let info = parse_info(youtube().as_bytes()).unwrap();
        assert_eq!((info.id.as_str(), info.title.as_str(), info.duration), ("aqz-KE-bpKQ", "Big Buck Bunny 60fps", Some(635.0)), "control characters become spaces");
        assert_eq!(info.page, "https://www.youtube.com/watch?v=aqz-KE-bpKQ");
        assert!(!info.formats.iter().any(|f| f.id == "sb0"), "no storyboards");
        assert_eq!(info.chapters.len(), 2);
        assert_eq!(info.tool, "2026.12.12");
        assert!(info.auto_captions.contains(&"en-orig".to_string()) && !info.auto_captions.contains(&"live_chat".to_string()) && !info.auto_captions.contains(&"-x".to_string()));
        let unknown = info.formats.iter().find(|f| f.id == "773").unwrap();
        assert_eq!((unknown.video, unknown.audio), (Some(VCodec::Unknown), Some(ACodec::Unknown)));
    }

    #[test]
    fn offers_h264_with_aac_and_sizes_and_no_repeats() {
        let info = parse_info(youtube().as_bytes()).unwrap();
        let c = choices(&info, Merge::Ffmpeg);
        let q: Vec<Quality> = c.iter().map(|c| c.quality).collect();
        assert_eq!(q, Quality::ALL);
        let p720 = &c[1];
        assert_eq!((p720.video.as_deref(), p720.audio.as_deref()), (Some("136"), Some("140")), "30 fps rather than 60, not the DRC sound");
        assert_eq!(p720.size, Some(94_822_632 + 10_271_496));
        assert_eq!(p720.container, Container::Mp4);
        assert!(p720.everywhere);
        assert_eq!(p720.spec(Merge::Ffmpeg), "136+140");
        // 360p: YouTube's one file with both (18) beats the HLS copy with the higher rate (230).
        assert_eq!((c[0].video.as_deref(), c[0].audio.as_deref(), c[0].size), (Some("18"), None, Some(379 * 635 * 1000 / 8)));
        assert_eq!(c[2].video.as_deref(), Some("299"));
        // The best: 2160p; VP9 before AV1, with Opus, as WebM; not everywhere.
        assert_eq!((c[3].video.as_deref(), c[3].audio.as_deref(), c[3].container, c[3].everywhere), (Some("315"), Some("251"), Container::Webm, false));
        assert_eq!((c[4].audio.as_deref(), c[4].container), (Some("140"), Container::M4a));
        assert_eq!(size_text(c[1].size.unwrap()), "105 MB");
        assert_eq!(size_text(1_468_852_876), "1,5 GB");
        assert_eq!(size_text(3_871_021), "3,9 MB");
        // A 720p video: no 1080p and no "Beste" (the same as 720p).
        let small = youtube().replace(r#""height":1080"#, r#""height":700"#).replace(r#""height":2160"#, r#""height":700"#);
        let mut info = parse_info(small.as_bytes()).unwrap();
        info.formats.retain(|f| f.height.is_none_or(|h| h <= 720));
        let c = choices(&info, Merge::Ffmpeg);
        assert_eq!(c.iter().map(|c| c.quality).collect::<Vec<_>>(), [Quality::P360, Quality::P720, Quality::Audio]);
        assert_eq!(c.iter().map(|c| c.label()).collect::<Vec<_>>(), ["360p", "720p", "Nur Ton"]);
        assert_eq!(preferred(&c, Quality::P1080), Some(1), "the nearest below");
        assert_eq!(preferred(&c, Quality::Audio), Some(2));
        // Only 720p and more: no 360p; the labels say the real heights.
        let mut big = parse_info(youtube().as_bytes()).unwrap();
        big.formats.retain(|f| f.height.is_none_or(|h| h >= 720));
        let c = choices(&big, Merge::Ffmpeg);
        assert_eq!(c.iter().map(|c| c.label()).collect::<Vec<_>>(), ["720p", "1080p", "Beste (2160p)", "Nur Ton"]);
        assert_eq!(preferred(&c, Quality::P360), Some(0), "nothing that small: the first");
    }

    #[test]
    fn without_ffmpeg_only_files_with_both_and_android_only_pairs_it_can_join() {
        let info = parse_info(youtube().as_bytes()).unwrap();
        let c = choices(&info, Merge::None);
        assert_eq!(c.iter().map(|c| (c.quality, c.video.clone(), c.audio.clone())).collect::<Vec<_>>(), [(Quality::P360, Some("18".into()), None), (Quality::Audio, None, Some("140".into()))]);
        let c = choices(&info, Merge::Separate);
        assert_eq!(c[1].spec(Merge::Separate), "136,140");
        // Beste on Android: VP9 + Opus as WebM (MediaMuxer can write it).
        assert_eq!((c[3].video.as_deref(), c[3].audio.as_deref(), c[3].container), (Some("315"), Some("251"), Container::Webm));
        for c in &c {
            if let (Some(v), Some(a)) = (&c.video, &c.audio) {
                let (v, a) = (info.formats.iter().find(|f| &f.id == v).unwrap(), info.formats.iter().find(|f| &f.id == a).unwrap());
                assert!(muxable(v.video.unwrap(), a.audio.unwrap()), "{c:?}");
            }
        }
    }

    #[test]
    fn hostile_or_odd_json_is_refused_or_cut_down() {
        assert_eq!(parse_info(b"not json"), Err(Problem::Unreadable));
        assert_eq!(parse_info(b"[1,2]"), Err(Problem::Unreadable));
        assert_eq!(parse_info(br#"{"_type":"playlist","entries":[]}"#), Err(Problem::Playlist));
        assert_eq!(parse_info(br#"{"_type":"video","is_live":true,"formats":[]}"#), Err(Problem::Live));
        assert_eq!(parse_info(br#"{"_type":"video","formats":[{"format_id":"1","has_drm":true,"vcodec":"avc1","acodec":"mp4a"}]}"#), Err(Problem::Protected));
        assert_eq!(parse_info(&vec![b' '; INFO_MAX + 1]), Err(Problem::TooBig));
        // Deeply nested: serde_json refuses it (recursion limit), no stack overflow.
        let deep = "[".repeat(100_000);
        assert_eq!(parse_info(deep.as_bytes()), Err(Problem::Unreadable));
        // Format ids that would be selector operators or options; a huge title; bad numbers.
        let long = "x".repeat(100_000);
        let json = format!(
            r#"{{"title":"{long}","webpage_url":"javascript:alert(1)","duration":-5,"formats":[{{"format_id":"1+2","vcodec":"avc1","acodec":"mp4a"}},{{"format_id":"-x","vcodec":"avc1","acodec":"mp4a"}},{{"format_id":"best/worst","vcodec":"avc1","acodec":"mp4a"}},{{"format_id":"ok-1","vcodec":"avc1","acodec":"mp4a","height":1e300,"filesize":-1}}],"subtitles":{{"de;rm":[],"de":[]}}}}"#
        );
        let info = parse_info(json.as_bytes()).unwrap();
        assert_eq!(info.formats.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["ok-1"]);
        assert_eq!(info.title.chars().count(), 300);
        assert!(info.page.is_empty() && info.duration.is_none());
        assert_eq!((info.formats[0].height, info.formats[0].size), (None, None));
        assert_eq!(info.subtitles, ["de"]);
        // Too many formats: only the first FORMATS_MAX are looked at.
        let many: Vec<String> = (0..FORMATS_MAX + 50).map(|i| format!(r#"{{"format_id":"{i}","vcodec":"avc1","acodec":"mp4a","height":{}}}"#, i % 1000 + 1)).collect();
        let info = parse_info(format!(r#"{{"formats":[{}]}}"#, many.join(",")).as_bytes()).unwrap();
        assert_eq!(info.formats.len(), FORMATS_MAX);
        // A site with one file at the top level.
        let one = parse_info(br#"{"id":"a","title":"Vorlesung","url":"https://x.de/a.mp4","format_id":"mp4","ext":"mp4","vcodec":"avc1.64001f","acodec":"mp4a.40.2","height":720}"#).unwrap();
        assert_eq!(choices(&one, Merge::None)[0].video.as_deref(), Some("mp4"));
    }

    #[test]
    fn a_mediathek_hls_video_has_one_file_and_without_ffmpeg_stays_ts() {
        let json = r#"{"id":"m","title":"Tagesschau","duration":900,"formats":[
            {"format_id":"hls-1080","ext":"mp4","vcodec":"avc1.640028","acodec":null,"height":1080,"tbr":5000,"protocol":"m3u8_native"},
            {"format_id":"hls-720","ext":"mp4","vcodec":"avc1.4d401f","acodec":null,"height":720,"tbr":3000,"protocol":"m3u8_native"}]}"#;
        let info = parse_info(json.as_bytes()).unwrap();
        let c = choices(&info, Merge::Ffmpeg);
        assert_eq!(c.iter().map(|c| c.video.clone().unwrap()).collect::<Vec<_>>(), ["hls-720", "hls-1080"]);
        assert_eq!((c[0].audio.clone(), c[0].container, c[0].size), (None, Container::Mp4, Some(3000 * 900 * 1000 / 8)));
        let c = choices(&info, Merge::None);
        assert_eq!(c[0].container, Container::Ts);
        let c = choices(&info, Merge::Separate);
        assert_eq!(c[0].spec(Merge::Separate), "hls-720");
    }

    #[test]
    fn arguments_take_no_config_no_plugins_and_the_address_after_the_options() {
        let p = Programs { qjs: Some("/t/qjs".into()), system_js: true, ffmpeg: Some("/usr/bin/ffmpeg".into()), cache: Some("/t/cache".into()) };
        let a = info_args("https://www.youtube.com/watch?v=x", &p).unwrap();
        assert_eq!(&a[..3], ["--ignore-config", "--no-plugin-dirs", "--no-remote-components"]);
        assert_eq!(a[a.len() - 2..], ["--", "https://www.youtube.com/watch?v=x"]);
        assert!(a.windows(2).any(|w| w == ["--js-runtimes", "quickjs:/t/qjs"]));
        assert!(a.iter().position(|x| x == "--no-js-runtimes") < a.iter().position(|x| x == "--js-runtimes"), "the defaults cleared first");
        assert!(!a.iter().any(|x| x.contains("exec") || x == "--config-locations" || x.contains("cookies")));
        // Not a web page, or an address with options or lines in it: refused.
        for bad in ["file:///etc/passwd", "--exec=rm -rf ~", "https://x.de/a b", "https://x.de/\n--exec", "javascript:alert(1)"] {
            assert_eq!(info_args(bad, &p), Err(Problem::NotWeb), "{bad}");
        }
        let info = parse_info(youtube().as_bytes()).unwrap();
        let c = &choices(&info, Merge::Ffmpeg)[1];
        let subs = sub_langs(&info, "de");
        assert_eq!(subs, ["en-orig", "de"], "the original captions and German");
        let a = download_args(c, Merge::Ffmpeg, "/t/job", &[subs[0].clone(), "de;x".into(), "-live".into()], &p);
        // (The system's separator: "\\" on Windows.)
        let info = Path::new("/t/job").join(INFO_FILE).to_string_lossy().into_owned();
        assert!(a.windows(2).any(|w| w[0] == "--load-info-json" && w[1] == info), "{a:?}");
        assert!(a.windows(2).any(|w| w == ["-f", "136+140"]));
        assert!(a.windows(2).any(|w| w == ["--merge-output-format", "mp4"]));
        assert!(a.windows(2).any(|w| w == ["--sub-langs", "en-orig"]), "unsafe languages dropped");
        assert!(a.windows(2).any(|w| w == ["-o", "video.%(ext)s"]));
        assert!(a.windows(2).any(|w| w == ["--progress-template", "download:n0te-progress %(progress)j"]));
        assert!(!a.iter().any(|x| x.contains("Bunny")), "the title never names a file");
        let a = download_args(c, Merge::Separate, "/t/job", &[], &Programs::default());
        assert!(a.windows(2).any(|w| w == ["-f", "136,140"]) && a.windows(2).any(|w| w == ["-o", "video.f%(format_id)s.%(ext)s"]));
        assert!(!a.iter().any(|x| x == "--ffmpeg-location" || x == "--merge-output-format" || x == "--write-subs"));
        assert!(a.contains(&"--no-cache-dir".to_string()));
    }

    #[test]
    fn subtitles_by_people_come_first() {
        let mut info = Info { language: Some("en".into()), subtitles: vec!["en".into(), "de-DE".into(), "fr".into()], auto_captions: vec!["en-orig".into(), "de".into()], ..Info::default() };
        assert_eq!(sub_langs(&info, "de"), ["de-DE", "en"]);
        info.subtitles.clear();
        assert_eq!(sub_langs(&info, "en"), ["en-orig"]);
        info.language = None;
        assert!(sub_langs(&info, "de").is_empty(), "no language known: no automatic captions");
    }

    #[test]
    fn progress_lines_give_how_far_how_fast_and_joining() {
        let line = |file: &str, status: &str, done: u64, total: u64| format!(r#"n0te-progress {{"status": "{status}", "downloaded_bytes": {done}, "total_bytes": {total}, "filename": "/t/job/{file}", "speed": 1000000.5, "eta": 12, "_percent_str": " 50%"}}"#);
        let mut t = Tracker::new(Some(1000));
        assert_eq!(t.fraction(), 0.0);
        assert!(!t.feed("[info] Downloading 1 format(s): 136+140"));
        assert!(!t.feed(&line("video.en-orig.vtt", "finished", 3000, 3000)), "subtitles don't count");
        assert!(t.feed(&line("video.f136.mp4", "downloading", 450, 900)));
        assert_eq!((t.phase, t.speed, t.eta), (Phase::Downloading, Some(1000000.5), Some(12)));
        assert!((t.fraction() - 0.45).abs() < 1e-6);
        assert_eq!((t.done(), t.total()), (450, 1000));
        t.feed(&line("video.f136.mp4", "finished", 900, 900));
        t.feed(&line("video.f140.m4a", "downloading", 50, 100));
        assert!((t.fraction() - 0.95).abs() < 1e-6);
        t.feed(&line("video.f140.m4a", "finished", 100, 100));
        assert_eq!(t.fraction(), 0.99, "not 100 % before it's checked");
        assert!(t.feed("[Merger] Merging formats into \"/t/job/video.mp4\""));
        assert_eq!(t.phase, Phase::Joining);
        // Hostile lines: not JSON, huge, numbers out of range.
        assert!(parse_progress("n0te-progress {").is_none());
        assert!(parse_progress(&format!("n0te-progress {{\"filename\":\"{}\"}}", "a".repeat(LINE_MAX))).is_none());
        let p = parse_progress(r#"n0te-progress {"status":"downloading","downloaded_bytes":-5,"total_bytes":1e400,"filename":"..\\..\\x.mp4"}"#);
        assert!(p.is_none() || p.as_ref().is_some_and(|p| p.done == 0 && p.total.is_none() && p.file == "x.mp4"));
        // Unknown sizes: the files' own.
        let mut t = Tracker::new(None);
        t.feed(&line("video.mp4", "downloading", 10, 40));
        assert!((t.fraction() - 0.25).abs() < 1e-6);
    }

    #[test]
    fn checksums_and_versions() {
        let sums = "64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf  yt-dlp\n57FB976D662123BE366065E364F0F4A8924007C2988C7B1CA3B309201333CC7A *yt-dlp_linux\nnothex  yt-dlp.exe\n";
        assert_eq!(sum_for(sums, "yt-dlp_linux").as_deref(), Some("57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a"));
        assert!(sum_for(sums, "yt-dlp.exe").is_none() && sum_for(sums, "yt-dlp_linux.zip").is_none());
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(verify(&format!("{}  a.bin\n", sha256_hex(b"abc")), "a.bin", &sha256_hex(b"abc")));
        assert!(!verify(&format!("{}  a.bin\n", sha256_hex(b"abd")), "a.bin", &sha256_hex(b"abc")));
        assert!(!verify("", "a.bin", &sha256_hex(b"abc")), "not in the list: refused");
        let dir = std::env::temp_dir().join(format!("n0te-ytdlp-sum-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("f"), b"abc").unwrap();
        assert_eq!(sha256_file(&dir.join("f")).unwrap(), sha256_hex(b"abc"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(tag_from_location("https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12").as_deref(), Some("2026.12.12"));
        assert!(tag_from_location("https://github.com/yt-dlp/yt-dlp/releases/tag/../../evil").is_none());
        assert!(tag_from_location("https://github.com/yt-dlp/yt-dlp/releases").is_none());
        assert!(newer("2026.12.12", "2026.11.30") && newer("2026.12.12.1", "2026.12.12") && !newer("2026.12.12", "2026.12.12"));
        assert_eq!(ytdlp_url("2026.12.12", "yt-dlp_linux"), "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp_linux");
        assert_eq!(ytdlp_asset("windows", "aarch64"), Some("yt-dlp_arm64.exe"));
        assert_eq!(ytdlp_asset("android", "aarch64"), Some("yt-dlp"));
        assert!(ytdlp_asset("ios", "aarch64").is_none() && qjs_pin("ios", "aarch64").is_none() && ffmpeg_asset("macos", "aarch64").is_none());
        assert!(qjs_pin("windows", "aarch64").unwrap().url.ends_with("x86_64.exe"));
    }

    #[test]
    fn tools_are_checked_weekly_and_after_errors_that_ask_for_it() {
        let week = UPDATE_EVERY_MS;
        assert!(update_due(0, 5));
        assert!(!update_due(1000, 1000 + week - 1));
        assert!(update_due(1000, 1000 + week));
        assert!(update_due(5000, 10), "the clock went back");
        assert!(worth_updating("ERROR: [youtube] x: Unable to extract nsig; please report this issue on https://github.com/yt-dlp/yt-dlp/issues?q= , filling out the appropriate issue template. Confirm you are on the latest version using yt-dlp -U"));
        assert!(worth_updating("WARNING: [youtube] n challenge solving failed"));
        assert!(!worth_updating("ERROR: [generic] Unable to download webpage: HTTP Error 404: Not Found (please report this issue)"));
        assert!(!worth_updating("ERROR: Private video. Sign in if you've been granted access"));
        assert_eq!(error_line("WARNING: x\nERROR: [youtube] abc: Private video. Sign in\n").as_deref(), Some("Private video. Sign in"));
        assert_eq!(error_line("ERROR: Unable to extract title; please report this issue on …").as_deref(), Some("Unable to extract title"));
        assert!(error_line("all fine").is_none());
    }

    #[test]
    fn results_are_checked_and_named_safely() {
        let mp4 = [&[0, 0, 0, 0x18][..], b"ftypisom", &[0; 8]].concat();
        assert_eq!(sniff(&mp4), Some(Container::Mp4));
        assert_eq!(sniff(&[&[0, 0, 0, 0x18][..], b"ftypM4A ", &[0; 8]].concat()), Some(Container::M4a));
        assert_eq!(sniff(&[0x1a, 0x45, 0xdf, 0xa3, 0x9f, 0x42, 0x82, 0x84, b'w', b'e', b'b', b'm']), Some(Container::Webm));
        let mut ts = vec![0u8; 400];
        ts[0] = 0x47;
        ts[188] = 0x47;
        assert_eq!(sniff(&ts), Some(Container::Ts));
        assert_eq!(sniff(b"<html>"), None);
        assert_eq!(check(0, &mp4, Some(60.0), None), Err(Bad::Missing));
        assert_eq!(check(10, b"<html><body>", Some(60.0), None), Err(Bad::NotMedia));
        assert_eq!(check(10, &mp4, Some(635.0), Some(634.69)), Ok(Container::Mp4));
        assert_eq!(check(10, &mp4, Some(635.0), Some(300.0)), Err(Bad::TooShort(635.0, 300.0)));
        assert_eq!(check(10, &mp4, None, Some(1.0)), Ok(Container::Mp4));
        assert_eq!(file_name("Vorlesung 3: Analysis / Teil 1?", "mp4"), "Vorlesung 3 Analysis Teil 1.mp4");
        assert_eq!(file_name("../../etc/passwd", "mp4"), "etc passwd.mp4");
        assert_eq!(file_name("CON", "mp4"), "Video CON.mp4");
        assert_eq!(file_name("  ...  ", "m4a"), "Video.m4a");
        assert_eq!(file_name(&"ä".repeat(200), "mp4").chars().count(), 84);
        assert_eq!(file_name("x\u{0}y\nz", "mp4"), "x y z.mp4");
        assert_eq!(file_name("a", "m p/4"), "a.mp4");
    }

    #[test]
    fn job_files_and_the_android_plan() {
        let names: Vec<String> = ["video.f136.mp4", "video.f140.m4a", "video.en-orig.vtt", "video.de.vtt", "video.webp", "info.json", "video.mp4.part", "other.mp4"].iter().map(|s| s.to_string()).collect();
        let f = found(&names, &["en-orig".into()]);
        assert_eq!(f.media, ["video.f136.mp4", "video.f140.m4a"]);
        assert_eq!(f.subtitles, [SubFile { lang: "de".into(), file: "video.de.vtt".into(), auto: false }, SubFile { lang: "en-orig".into(), file: "video.en-orig.vtt".into(), auto: true }]);
        assert_eq!(f.thumbnail.as_deref(), Some("video.webp"));
        let info = parse_info(youtube().as_bytes()).unwrap();
        let c = choices(&info, Merge::Separate);
        assert_eq!(mux_plan(&c[1], &f.media, |_| Some(Container::Mp4)), Some(MuxPlan::Join { video: "video.f136.mp4".into(), audio: "video.f140.m4a".into(), to: "video.mp4".into(), container: Container::Mp4 }));
        let webm = vec!["video.f251.webm".to_string(), "video.f315.webm".to_string()];
        assert_eq!(mux_plan(&c[3], &webm, |_| Some(Container::Webm)), Some(MuxPlan::Join { video: "video.f315.webm".into(), audio: "video.f251.webm".into(), to: "video.webm".into(), container: Container::Webm }));
        let one = Choice { quality: Quality::P720, video: Some("hls-720".into()), audio: None, height: Some(720), size: None, container: Container::Mp4, everywhere: true };
        assert_eq!(mux_plan(&one, &["video.mp4".into()], |_| Some(Container::Ts)), Some(MuxPlan::Remux { from: "video.mp4".into(), to: "video.mp4".into() }));
        assert_eq!(mux_plan(&one, &["video.mp4".into()], |_| Some(Container::Mp4)), Some(MuxPlan::Keep("video.mp4".into())));
        assert_eq!(mux_plan(&one, &["video.mp4".into()], |_| None), None, "not a media file");
        assert_eq!(mux_plan(&one, &[], |_| Some(Container::Mp4)), None);
    }

    #[test]
    fn what_is_kept_about_a_download_reads_back_and_tolerates_more() {
        let d = Downloaded {
            url: "https://www.youtube.com/watch?v=x&t=5".into(),
            page: "https://www.youtube.com/watch?v=x".into(),
            id: "x".into(),
            extractor: "Youtube".into(),
            title: "T".into(),
            uploader: String::new(),
            duration: Some(1.5),
            chapters: vec![Chapter { start: 0.0, end: 1.5, title: "A".into() }],
            subtitles: vec![],
            thumbnail: None,
            file: "video.mp4".into(),
            bytes: 9,
            container: Container::Mp4,
            height: Some(720),
            quality: Quality::P720,
            everywhere: true,
            at: 1,
            tool: "2026.12.12".into(),
        };
        assert_eq!(Downloaded::from_json(&d.to_json()), Some(d.clone()));
        let newer = d.to_json().replacen('{', r#"{"later_field": [1,2],"#, 1);
        assert_eq!(Downloaded::from_json(&newer), Some(d), "fields of a later n0te are ignored");
        assert!(Downloaded::from_json("{}").is_none());
    }

    #[test]
    fn a_download_goes_into_the_notebook_with_its_chapters_and_transcript() {
        use crate::notebook::Notebook;
        use crate::store::Library;
        let root = std::env::temp_dir().join(format!("n0te-ytdlp-attach-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lib = Library::open(root.join("lib")).unwrap();
        let dir = root.join("job");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Vorlesung.mp4"), b"\0\0\0\x18ftypisom-video-bytes").unwrap();
        std::fs::write(dir.join("video.en-orig.vtt"), "WEBVTT\n\n00:00.000 --> 00:02.000\nauto\n").unwrap();
        std::fs::write(dir.join("video.de.vtt"), "WEBVTT\n\n00:00.000 --> 00:02.000\nHallo Welt\n\n00:02.000 --> 00:04.000\nzwei\n").unwrap();
        let meta = Downloaded {
            url: "https://www.youtube.com/watch?v=abcdefghijk&t=5".into(),
            page: "https://www.youtube.com/watch?v=abcdefghijk".into(),
            id: "abcdefghijk".into(),
            extractor: "Youtube".into(),
            title: "Vorlesung".into(),
            uploader: String::new(),
            duration: Some(4.0),
            chapters: vec![Chapter { start: 0.0, end: 2.0, title: "Anfang".into() }, Chapter { start: 2.0, end: 4.0, title: "Ende".into() }],
            subtitles: vec![SubFile { lang: "en-orig".into(), file: "video.en-orig.vtt".into(), auto: true }, SubFile { lang: "de".into(), file: "../video.de.vtt".into(), auto: false }],
            thumbnail: None,
            file: "Vorlesung.mp4".into(),
            bytes: 26,
            container: Container::Mp4,
            height: Some(720),
            quality: Quality::P720,
            everywhere: true,
            at: 1,
            tool: String::new(),
        };
        let p = prepare(&lib, &dir, &meta, "de").unwrap();
        assert_eq!((p.file.name.as_str(), p.file.bytes, p.file.mime.as_str()), ("Vorlesung.mp4", std::fs::metadata(dir.join("Vorlesung.mp4")).unwrap().len(), "video/mp4"));
        assert!(lib.blob_path(&p.file.blob).unwrap().is_file());
        let (blob, lang) = p.transcript.clone().unwrap();
        assert_eq!(lang, "de", "people's subtitles in the app's language first (a path in the name is cut to the file)");
        let (_, cues) = crate::video::captions::decode(&String::from_utf8(lib.blob(&blob).unwrap()).unwrap());
        assert_eq!(cues.len(), 2);
        // The page's video already in the notebook (from the browser): the file goes to it.
        let nb = Notebook::create(1, "Analysis").unwrap();
        let had = nb.add_video("https://youtu.be/abcdefghijk", "", 0.0).unwrap();
        let id = attach(&nb, &meta, &p).unwrap();
        assert_eq!(id, had);
        let v = nb.video(&id).unwrap();
        assert_eq!(v.file.as_ref().map(|f| f.blob.clone()), Some(p.file.blob.clone()));
        assert_eq!((v.chapters.len(), v.transcript.as_str(), v.duration, v.title.as_str()), (2, blob.as_str(), 4.0, "Vorlesung"));
        assert!(!v.keep, "kept (synced) only when chosen");
        // Under each setting: which files go; never one the setting keeps out.
        assert!(video_files_to_sync(&nb, VideoSync::Selected).is_empty());
        let only = std::slice::from_ref(&p.file.blob);
        assert_eq!(video_files_kept_out(&nb, VideoSync::Selected), only);
        assert_eq!(video_files_to_sync(&nb, VideoSync::All), only);
        nb.set_video_keep(&id, true).unwrap();
        assert_eq!(video_files_to_sync(&nb, VideoSync::Selected), only);
        assert!(video_files_to_sync(&nb, VideoSync::None).is_empty());
        // A notebook's own blobs (what guests may get) never include the file.
        assert!(!nb.pdf_blobs().contains(&p.file.blob));
        // No web address: a video that is only the file.
        let other = Notebook::create(2, "x").unwrap();
        let lone = Downloaded { url: "file:///x".into(), page: String::new(), ..meta.clone() };
        let id = attach(&other, &lone, &p).unwrap();
        assert!(other.video(&id).unwrap().url.is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn videos_go_where_the_setting_says_and_never_to_guests() {
        assert_eq!(VideoSync::default(), VideoSync::Selected);
        for p in VideoSync::ALL {
            assert_eq!(VideoSync::from_key(p.key()), p);
            for m in [false, true] {
                assert!(!video_goes(p, m, Target::Guest));
            }
        }
        assert!(video_goes(VideoSync::All, false, Target::Cloud));
        assert!(!video_goes(VideoSync::None, true, Target::OwnDevice));
        assert!(video_goes(VideoSync::Selected, true, Target::OwnDevice) && !video_goes(VideoSync::Selected, false, Target::Cloud));
        assert_eq!(VideoSync::from_key("whatever"), VideoSync::Selected);
        let dir = std::env::temp_dir().join(format!("n0te-ytdlp-sync-{}", std::process::id()));
        assert_eq!(read_sync(&dir), VideoSync::Selected);
        write_sync(&dir, VideoSync::None).unwrap();
        assert_eq!(read_sync(&dir), VideoSync::None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Quality::from_key("1080"), Quality::P1080);
        assert_eq!(Quality::from_key("8k"), Quality::P720);
    }
    #[test]
    fn wikimedia_commons_gives_its_webm_not_the_manifest_or_theora() {
        // yt-dlp's answer for a Commons video (shortened): a DASH manifest fetched as a file, an
        // MPEG-4 Part 2 picture without sound, WebM with VP9 + Opus, the Ogg Theora original.
        let json = br#"{"id":"4150049","title":"Apollo 11 Landing - first steps on the moon","duration":61.5,"formats":[
            {"format_id":"0","ext":"mpd","height":240,"protocol":"https","tbr":-1},
            {"format_id":"1","ext":"mov","vcodec":"mp4v","acodec":"none","height":240,"protocol":"https","tbr":936},
            {"format_id":"2","ext":"webm","vcodec":"vp9","acodec":"opus","height":240,"protocol":"https","tbr":313},
            {"format_id":"source","ext":"ogv","height":240,"protocol":"https","filesize":4568753}]}"#;
        let info = parse_info(json).unwrap();
        assert_eq!(info.formats.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["1", "2"]);
        for merge in [Merge::Separate, Merge::Ffmpeg, Merge::None] {
            let c = choices(&info, merge);
            assert!(!c.is_empty() && c.iter().all(|c| c.video.as_deref() == Some("2")), "{merge:?}: {c:?}");
        }
    }

    #[test]
    fn a_page_with_several_videos_offers_its_entries() {
        let json = br#"{"_type":"playlist","webpage_url":"https://schule.example/kurs","entries":[
            {"_type":"url","url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","title":"Eins","duration":61},
            {"_type":"url","url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","title":"doppelt"},
            {"id":"v2","title":"Zwei","webpage_url":"https://schule.example/kurs","formats":[{"url":"https://cdn.example/a.mp4"},{"url":"https://cdn.example/b.mp4"}]},
            {"title":"nur die Seite","webpage_url":"https://schule.example/kurs"},
            {"url":"file:///etc/passwd","title":"nein"},
            {"url":"https://x.example/a\nb","title":"Zeilenumbruch"}]}"#;
        let e = entries(json);
        assert_eq!(e.iter().map(|e| (e.url.as_str(), e.title.as_str())).collect::<Vec<_>>(), vec![("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "Eins"), ("https://cdn.example/b.mp4", "Zwei")]);
        assert_eq!(e[0].duration, Some(61.0));
        assert!(entries(br#"{"_type":"video","url":"https://a.example/x"}"#).is_empty());
        let many = format!(r#"{{"_type":"playlist","entries":[{}]}}"#, (0..120).map(|i| format!(r#"{{"url":"https://a.example/{i}"}}"#)).collect::<Vec<_>>().join(","));
        assert_eq!(entries(many.as_bytes()).len(), ENTRIES_MAX);
        let p = Programs { system_js: false, qjs: None, ffmpeg: None, cache: None };
        let a = info_args("https://a.example/x", &p).unwrap();
        assert!(a.windows(2).any(|w| w[0] == "--playlist-items" && w[1] == "1:50"), "{a:?}");
    }
}
