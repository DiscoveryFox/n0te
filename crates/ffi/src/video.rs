//! Video notes for the Android app (core `video`): the notebook's videos, chips, stills,
//! strokes with their video time, the player's script and what it answers, captions, chapters,
//! slides, the A–B loop, pausing while writing, watching together.

use std::sync::{Arc, Mutex};

use n0te_core::video::{self, Chapter, VideoFile, captions, player, slides};

use crate::{FfiBrush, FfiStroke, N0teError, NoteLibrary, NotebookHandle, SheetHandle, lock};

type R<T> = Result<T, N0teError>;

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiChapter {
    pub t: f64,
    pub title: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiVideoMark {
    pub id: String,
    pub t: f64,
    pub note: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiVideoFile {
    pub blob: String,
    pub name: String,
    pub bytes: u64,
    pub mime: String,
}

/// A video of the notebook (core `video::Video`).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiVideo {
    pub id: String,
    pub url: String,
    pub title: String,
    /// Its name for lists (title, host or file name).
    pub name: String,
    pub duration: f64,
    pub poster: String,
    pub file: Option<FfiVideoFile>,
    pub chapters: Vec<FfiChapter>,
    pub transcript: String,
    pub transcript_lang: String,
    pub position: f64,
    pub position_at: i64,
    /// Where "Weiter" goes (0: from the start).
    pub resume_at: f64,
    pub keep: bool,
    pub added: i64,
    pub marks: Vec<FfiVideoMark>,
}

impl From<video::Video> for FfiVideo {
    fn from(v: video::Video) -> Self {
        FfiVideo {
            name: v.name(),
            resume_at: v.resume_at(),
            file: v.file.map(|f| FfiVideoFile { blob: f.blob, name: f.name, bytes: f.bytes, mime: f.mime }),
            chapters: v.chapters.into_iter().map(|c| FfiChapter { t: c.t, title: c.title }).collect(),
            marks: v.marks.into_iter().map(|m| FfiVideoMark { id: m.id, t: m.t, note: m.note }).collect(),
            id: v.id,
            url: v.url,
            title: v.title,
            duration: v.duration,
            poster: v.poster,
            transcript: v.transcript,
            transcript_lang: v.transcript_lang,
            position: v.position,
            position_at: v.position_at,
            keep: v.keep,
            added: v.added,
        }
    }
}

#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum FfiVideoHitKind {
    Title,
    Chapter,
    Mark,
    Transcript,
}

/// A place in a video the notebook search found.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiVideoHit {
    pub video: String,
    pub t: f64,
    pub kind: FfiVideoHitKind,
    pub text: String,
    pub slips: u32,
}

#[uniffi::export]
impl NotebookHandle {
    /// The notebook's videos, oldest first.
    pub fn videos(&self) -> Vec<FfiVideo> {
        lock(&self.nb).videos().into_iter().map(Into::into).collect()
    }
    /// One video by id (also one taken off the list).
    pub fn video(&self, id: String) -> Option<FfiVideo> {
        lock(&self.nb).video(&id).map(Into::into)
    }
    /// The video on the page at `url`, if the notebook has it.
    pub fn video_for_url(&self, url: String) -> Option<FfiVideo> {
        lock(&self.nb).video_for_url(&url).map(Into::into)
    }
    /// The video on web page `url` (the one there or a new one); its id.
    pub fn add_video(&self, url: String, title: String, duration: f64) -> R<String> {
        Ok(lock(&self.nb).add_video(&url, &title, duration)?)
    }
    /// A video that is only a file (a blob of the library); its id.
    pub fn add_video_file(&self, file: FfiVideoFile, title: String, duration: f64) -> R<String> {
        Ok(lock(&self.nb).add_video_file(&VideoFile { blob: file.blob, name: file.name, bytes: file.bytes, mime: file.mime }, &title, duration)?)
    }
    pub fn set_video_title(&self, id: String, title: String) -> R<()> {
        Ok(lock(&self.nb).set_video_title(&id, &title)?)
    }
    pub fn set_video_duration(&self, id: String, duration: f64) -> R<()> {
        Ok(lock(&self.nb).set_video_duration(&id, duration)?)
    }
    pub fn set_video_poster(&self, id: String, blob: String) -> R<()> {
        Ok(lock(&self.nb).set_video_poster(&id, &blob)?)
    }
    /// Package D's slot: the video's local copy (null: none).
    pub fn set_video_file(&self, id: String, file: Option<FfiVideoFile>) -> R<()> {
        let f = file.map(|f| VideoFile { blob: f.blob, name: f.name, bytes: f.bytes, mime: f.mime });
        Ok(lock(&self.nb).set_video_file(&id, f.as_ref())?)
    }
    pub fn set_video_chapters(&self, id: String, chapters: Vec<FfiChapter>) -> R<()> {
        let ch: Vec<Chapter> = chapters.into_iter().map(|c| Chapter { t: c.t, title: c.title }).collect();
        Ok(lock(&self.nb).set_video_chapters(&id, &ch)?)
    }
    pub fn set_video_transcript(&self, id: String, blob: String, lang: String) -> R<()> {
        Ok(lock(&self.nb).set_video_transcript(&id, &blob, &lang)?)
    }
    pub fn set_video_position(&self, id: String, t: f64) -> R<()> {
        Ok(lock(&self.nb).set_video_position(&id, t)?)
    }
    pub fn set_video_keep(&self, id: String, keep: bool) -> R<()> {
        Ok(lock(&self.nb).set_video_keep(&id, keep)?)
    }
    pub fn remove_video(&self, id: String) -> R<()> {
        Ok(lock(&self.nb).remove_video(&id)?)
    }
    pub fn add_video_mark(&self, id: String, t: f64, note: String) -> R<String> {
        Ok(lock(&self.nb).add_video_mark(&id, t, &note)?)
    }
    pub fn set_video_mark(&self, id: String, mark: String, t: f64, note: String) -> R<()> {
        Ok(lock(&self.nb).set_video_mark(&id, &mark, t, &note)?)
    }
    pub fn remove_video_mark(&self, id: String, mark: String) -> R<()> {
        Ok(lock(&self.nb).remove_video_mark(&id, &mark)?)
    }
    /// A video's transcript (its cues; empty without one).
    pub fn video_transcript(&self, id: String) -> Vec<FfiCue> {
        let Some(v) = lock(&self.nb).video(&id) else { return Vec::new() };
        transcript_of(&self.lib.inner, &v).into_iter().map(Into::into).collect()
    }
    /// Places in the notebook's videos holding every word of `query`: titles, chapters, marks,
    /// transcripts.
    pub fn video_search(&self, query: String) -> Vec<FfiVideoHit> {
        let videos = lock(&self.nb).videos();
        video::search(&videos, &query, |v| transcript_of(&self.lib.inner, v))
            .into_iter()
            .map(|h| FfiVideoHit {
                video: h.video,
                t: h.t,
                kind: match h.kind {
                    video::HitKind::Title => FfiVideoHitKind::Title,
                    video::HitKind::Chapter => FfiVideoHitKind::Chapter,
                    video::HitKind::Mark => FfiVideoHitKind::Mark,
                    video::HitKind::Transcript => FfiVideoHitKind::Transcript,
                },
                text: h.text,
                slips: h.slips as u32,
            })
            .collect()
    }
}

fn transcript_of(lib: &n0te_core::store::Library, v: &video::Video) -> Vec<captions::Cue> {
    if v.transcript.is_empty() {
        return Vec::new();
    }
    lib.blob(&v.transcript).ok().map(|b| captions::decode(&String::from_utf8_lossy(&b)).1).unwrap_or_default()
}

#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum FfiVideoRefKind {
    Chip,
    Still,
    Frame,
}

/// A page object pointing into a video.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiVideoRef {
    pub id: String,
    pub video: String,
    pub t: f64,
    pub kind: FfiVideoRefKind,
}

/// A stroke's video time.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiStrokeTime {
    pub stroke: String,
    pub video: String,
    pub t: f64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiVideoAt {
    pub video: String,
    pub t: f64,
}

#[uniffi::export]
impl SheetHandle {
    /// A timestamp chip (a text box that also names the video and time); its id.
    pub fn add_video_chip(&self, x: f32, y: f32, video: String, t: f64, link: Option<String>) -> R<String> {
        Ok(lock(&self.sheet).add_video_chip(x, y, &video, t, link.as_deref())?)
    }
    /// A still at `t` (`frame` false) or the video itself on the page (`frame` true); its id.
    #[allow(clippy::too_many_arguments)]
    pub fn add_video_picture(&self, blob: String, x: f32, y: f32, w: f32, h: f32, video: String, t: f64, frame: bool) -> R<String> {
        Ok(lock(&self.sheet).add_video_picture(&blob, x, y, w, h, &video, t, frame)?)
    }
    /// A video frame's picture renewed (not undone).
    pub fn set_video_picture(&self, id: String, blob: String) -> R<()> {
        Ok(lock(&self.sheet).set_video_picture(&id, &blob)?)
    }
    /// Chips, stills and frames on the page.
    pub fn video_refs(&self) -> Vec<FfiVideoRef> {
        lock(&self.sheet)
            .video_refs()
            .into_iter()
            .map(|r| FfiVideoRef {
                id: r.id,
                video: r.video,
                t: r.t,
                kind: match r.kind {
                    video::RefKind::Chip => FfiVideoRefKind::Chip,
                    video::RefKind::Still => FfiVideoRefKind::Still,
                    video::RefKind::Frame => FfiVideoRefKind::Frame,
                },
            })
            .collect()
    }
    /// The video times of the page's strokes.
    pub fn stroke_times(&self) -> Vec<FfiStrokeTime> {
        lock(&self.sheet).stroke_times().into_iter().map(|(stroke, (video, t))| FfiStrokeTime { stroke, video, t }).collect()
    }
    /// Stores a finished stroke written at video `video`'s time `t` (empty video: none), one
    /// step with its time; returns it with its outline.
    pub fn add_stroke_at(&self, brush: FfiBrush, samples: Vec<u8>, video: String, t: f64) -> R<FfiStroke> {
        let pts = crate::points(&samples);
        let s = lock(&self.sheet);
        let at = (!video.is_empty()).then_some((video.as_str(), t));
        let id = s.add_stroke_at(brush.into(), &pts, at)?;
        let stroke = s.stroke(&id)?.ok_or_else(|| N0teError::Failed { msg: "stroke vanished".into() })?;
        Ok(crate::to_ffi(stroke))
    }
    /// Strokes `ids` remember video `video`'s `times` (as many as ids).
    pub fn set_stroke_times(&self, video: String, ids: Vec<String>, times: Vec<f64>) -> R<()> {
        let pairs: Vec<(String, f64)> = ids.into_iter().zip(times).collect();
        Ok(lock(&self.sheet).set_stroke_times(&video, &pairs)?)
    }
    /// The earliest video time among `ids` (strokes, chips, stills).
    pub fn video_time_of(&self, ids: Vec<String>) -> Option<FfiVideoAt> {
        lock(&self.sheet).video_time_of(&ids).map(|(video, t)| FfiVideoAt { video, t })
    }
}

// --- times, addresses, chips -----------------------------------------------------------------

#[uniffi::export]
pub fn video_fmt_time(t: f64) -> String {
    video::fmt_time(t)
}
#[uniffi::export]
pub fn video_parse_time(s: String) -> Option<f64> {
    video::parse_time(&s)
}
#[uniffi::export]
pub fn video_youtube_id(url: String) -> Option<String> {
    video::youtube_id(&url)
}
#[uniffi::export]
pub fn video_canonical(url: String) -> String {
    video::canonical(&url)
}
#[uniffi::export]
pub fn video_link_at(url: String, t: f64) -> String {
    video::link_at(&url, t)
}
#[uniffi::export]
pub fn video_time_in_url(url: String) -> Option<f64> {
    video::time_in_url(&url)
}
#[uniffi::export]
pub fn video_chip_label(t: f64) -> String {
    video::chip_label(t)
}
/// A chip's size on the page (w, h) and its font size.
#[uniffi::export]
pub fn video_chip_box(t: f64) -> Vec<f32> {
    let (w, h) = video::chip_box(t);
    vec![w, h, video::CHIP_SIZE]
}
/// Where a new chip goes (x, y): after the pen's last spot (`has_last`) or the view's top left.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn video_chip_spot(has_last: bool, lx: f32, ly: f32, vx: f32, vy: f32, vw: f32, vh: f32, page_w: f32, page_h: f32, cw: f32, ch: f32) -> Vec<f32> {
    let (x, y) = video::chip_spot(has_last.then_some((lx, ly)), (vx, vy, vw, vh), page_w, page_h, (cw, ch));
    vec![x, y]
}
/// Where a new still goes (x, y, w, h): under the pen's last stroke (`has_last`: its left and
/// bottom) or in the middle of the view.
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn video_still_spot(has_last: bool, lx: f32, ly: f32, vx: f32, vy: f32, vw: f32, vh: f32, page_w: f32, page_h: f32, aspect: f32) -> Vec<f32> {
    let (x, y, w, h) = video::still_spot(has_last.then_some((lx, ly)), (vx, vy, vw, vh), page_w, page_h, aspect);
    vec![x, y, w, h]
}
/// Where the video goes on a video page (x, y, w, h).
#[uniffi::export]
pub fn video_frame_rect(w: f32, h: f32, aspect: f32) -> Vec<f32> {
    let (x, y, fw, fh) = video::frame_rect(w, h, aspect);
    vec![x, y, fw, fh]
}
/// The formats a video page comes in (ids of the web page formats; the first is the default).
#[uniffi::export]
pub fn video_page_formats() -> Vec<String> {
    video::PAGE_FORMATS.iter().map(|s| s.to_string()).collect()
}

// --- the player --------------------------------------------------------------------------------

#[derive(Debug, Clone, uniffi::Enum)]
pub enum FfiPlayerCmd {
    State,
    Play,
    Pause,
    Seek { t: f64 },
    Skip { dt: f64 },
    Rate { r: f64 },
    Mute { on: bool },
    Show,
    Grab { max_w: u32 },
    Thumb,
    Info,
    Cues,
    Fetch { url: String },
    Fetched,
}

/// The script that asks the player page `cmd` (its answer: JSON).
#[uniffi::export]
pub fn video_script(cmd: FfiPlayerCmd) -> String {
    player::script(&match cmd {
        FfiPlayerCmd::State => player::Cmd::State,
        FfiPlayerCmd::Play => player::Cmd::Play,
        FfiPlayerCmd::Pause => player::Cmd::Pause,
        FfiPlayerCmd::Seek { t } => player::Cmd::Seek(t),
        FfiPlayerCmd::Skip { dt } => player::Cmd::Skip(dt),
        FfiPlayerCmd::Rate { r } => player::Cmd::Rate(r),
        FfiPlayerCmd::Mute { on } => player::Cmd::Mute(on),
        FfiPlayerCmd::Show => player::Cmd::Show,
        FfiPlayerCmd::Grab { max_w } => player::Cmd::Grab(max_w),
        FfiPlayerCmd::Thumb => player::Cmd::Thumb,
        FfiPlayerCmd::Info => player::Cmd::Info,
        FfiPlayerCmd::Cues => player::Cmd::Cues,
        FfiPlayerCmd::Fetch { url } => player::Cmd::Fetch(url),
        FfiPlayerCmd::Fetched => player::Cmd::Fetched,
    })
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiPlayerState {
    pub ok: bool,
    pub t: f64,
    pub duration: f64,
    pub paused: bool,
    pub playing: bool,
    pub rate: f64,
    pub ended: bool,
    pub muted: bool,
    /// The element on the page (CSS px: x, y, w, h).
    pub rect: Vec<f32>,
    /// The part its picture fills (CSS px: x, y, w, h); empty while not in view.
    pub picture: Vec<f32>,
    pub video_w: u32,
    pub video_h: u32,
    pub aspect: f32,
    pub ready: u8,
    pub url: String,
    pub title: String,
    pub count: u32,
    pub view_w: f32,
    pub view_h: f32,
    pub embeds: Vec<String>,
}

#[uniffi::export]
pub fn video_parse_state(json: String) -> Option<FfiPlayerState> {
    let s = player::parse_state(&json)?;
    Some(FfiPlayerState {
        ok: s.ok,
        t: s.t,
        duration: s.duration,
        paused: s.paused,
        playing: s.playing(),
        rate: s.rate,
        ended: s.ended,
        muted: s.muted,
        rect: s.rect.to_vec(),
        picture: s.picture_rect().map(|r| r.to_vec()).unwrap_or_default(),
        video_w: s.video_w,
        video_h: s.video_h,
        aspect: s.aspect(),
        ready: s.ready,
        url: s.url,
        title: s.title,
        count: s.count,
        view_w: s.view_w,
        view_h: s.view_h,
        embeds: s.embeds,
    })
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiTrack {
    pub kind: String,
    pub label: String,
    pub lang: String,
    pub src: String,
    pub youtube: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiVideoInfo {
    pub url: String,
    pub title: String,
    pub duration: f64,
    pub poster: String,
    pub description: String,
    pub chapters: Vec<FfiChapter>,
    pub tracks: Vec<FfiTrack>,
    pub loaded: Vec<String>,
    pub embeds: Vec<String>,
}

fn track(t: player::Track) -> FfiTrack {
    FfiTrack { kind: t.kind, label: t.label, lang: t.lang, src: t.src, youtube: t.youtube }
}

#[uniffi::export]
pub fn video_parse_info(json: String) -> Option<FfiVideoInfo> {
    let i = player::parse_info(&json)?;
    Some(FfiVideoInfo {
        url: i.url,
        title: i.title,
        duration: i.duration,
        poster: i.poster,
        description: i.description,
        chapters: i.chapters.into_iter().map(|c| FfiChapter { t: c.t, title: c.title }).collect(),
        tracks: i.tracks.into_iter().map(track).collect(),
        loaded: i.loaded,
        embeds: i.embeds,
    })
}

/// The track to show for language `lang` (an index), if any.
#[uniffi::export]
pub fn video_best_track(tracks: Vec<FfiTrack>, lang: String) -> Option<u32> {
    let t: Vec<player::Track> = tracks.into_iter().map(|t| player::Track { kind: t.kind, label: t.label, lang: t.lang, src: t.src, youtube: t.youtube }).collect();
    player::best_track(&t, &lang).map(|i| i as u32)
}

#[uniffi::export]
pub fn video_youtube_caption_url(src: String) -> String {
    player::youtube_caption_url(&src)
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

impl From<captions::Cue> for FfiCue {
    fn from(c: captions::Cue) -> Self {
        FfiCue { start: c.start, end: c.end, text: c.text }
    }
}

fn cues_in(cues: Vec<FfiCue>) -> Vec<captions::Cue> {
    cues.into_iter().map(|c| captions::Cue { start: c.start, end: c.end, text: c.text }).collect()
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiTrackCues {
    pub track: FfiTrack,
    pub cues: Vec<FfiCue>,
}

#[uniffi::export]
pub fn video_parse_cues(json: String) -> Vec<FfiTrackCues> {
    player::parse_cues(&json).into_iter().map(|(t, c)| FfiTrackCues { track: track(t), cues: c.into_iter().map(Into::into).collect() }).collect()
}

/// The answer to `Fetched`: 0 still running (or nothing asked), 1 done (`text`), 2 failed.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiFetched {
    pub state: u8,
    pub text: String,
}

#[uniffi::export]
pub fn video_parse_fetched(json: String) -> FfiFetched {
    match player::parse_fetched(&json) {
        None => FfiFetched { state: 0, text: String::new() },
        Some(Ok(text)) => FfiFetched { state: 1, text },
        Some(Err(())) => FfiFetched { state: 2, text: String::new() },
    }
}

/// A frame: `ok` with a JPEG, else `t` (when known) for a picture of the view instead.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiGrab {
    pub ok: bool,
    pub jpeg: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub t: f64,
    pub has_t: bool,
}

#[uniffi::export]
pub fn video_parse_grab(json: String) -> FfiGrab {
    match player::parse_grab(&json) {
        Ok(g) => FfiGrab { ok: true, jpeg: g.jpeg, w: g.w, h: g.h, t: g.t, has_t: true },
        Err(t) => FfiGrab { ok: false, jpeg: Vec::new(), w: 0, h: 0, t: t.unwrap_or(0.0), has_t: t.is_some() },
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiThumb {
    pub t: f64,
    pub cells: Vec<u8>,
}

#[uniffi::export]
pub fn video_parse_thumb(json: String) -> Option<FfiThumb> {
    player::parse_thumb(&json).map(|(t, cells)| FfiThumb { t, cells })
}

/// RGBA pixels (`w` × `h`) as the grey cells slides are compared by.
#[uniffi::export]
pub fn video_thumb_of(rgba: Vec<u8>, w: u32, h: u32) -> Vec<u8> {
    slides::thumb(&rgba, w as usize, h as usize)
}

#[uniffi::export]
pub fn video_player_html() -> String {
    player::PLAYER_HTML.to_string()
}

/// A `Range` request for a file `len` bytes long: status 200 (whole), 206 (`first..=last`) or
/// 416 (can't).
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiByteRange {
    pub status: u16,
    pub first: u64,
    pub last: u64,
}

#[uniffi::export]
pub fn video_byte_range(header: Option<String>, len: u64) -> FfiByteRange {
    match player::byte_range(header.as_deref(), len) {
        Ok(None) => FfiByteRange { status: 200, first: 0, last: len.saturating_sub(1) },
        Ok(Some((first, last))) => FfiByteRange { status: 206, first, last },
        Err(()) => FfiByteRange { status: 416, first: 0, last: 0 },
    }
}

#[uniffi::export]
pub fn video_mime_of(name: String) -> String {
    player::mime_of(&name).to_string()
}
#[uniffi::export]
pub fn video_is_video_name(name: String) -> bool {
    player::is_video_name(&name)
}
#[uniffi::export]
pub fn video_next_speed(r: f64, up: bool) -> f64 {
    player::next_speed(r, up)
}
#[uniffi::export]
pub fn video_speed_label(r: f64) -> String {
    player::speed_label(r)
}
#[uniffi::export]
pub fn video_speeds() -> Vec<f64> {
    player::SPEEDS.to_vec()
}
/// Where a follower seeks to (None: close enough).
#[uniffi::export]
pub fn video_drift_seek(local_t: f64, t: f64, playing: bool, rate: f64, since_ms: f64) -> Option<f64> {
    player::drift_seek(local_t, t, playing, rate, since_ms)
}

// --- captions and chapters ---------------------------------------------------------------------

/// Cues of a caption file in any format (VTT, SRT, YouTube's).
#[uniffi::export]
pub fn video_captions_parse(text: String) -> Vec<FfiCue> {
    captions::parse_any(&text).into_iter().map(Into::into).collect()
}
/// The transcript blob for `cues`.
#[uniffi::export]
pub fn video_captions_encode(lang: String, cues: Vec<FfiCue>) -> String {
    captions::encode(&lang, &cues_in(cues))
}
#[uniffi::export]
pub fn video_cue_at(cues: Vec<FfiCue>, t: f64) -> Option<u32> {
    captions::cue_at(&cues_in(cues), t).map(|i| i as u32)
}
#[uniffi::export]
pub fn video_cues_find(cues: Vec<FfiCue>, query: String) -> Vec<u32> {
    captions::find(&cues_in(cues), &query).into_iter().map(|i| i as u32).collect()
}
/// Cues as a quote: its time and text.
#[uniffi::export]
pub fn video_quote(cues: Vec<FfiCue>, picked: Vec<u32>) -> Option<FfiCue> {
    let idx: Vec<usize> = picked.into_iter().map(|i| i as usize).collect();
    captions::quote(&cues_in(cues), &idx).map(|(t, text)| FfiCue { start: t, end: t, text })
}
#[uniffi::export]
pub fn video_chapters_from_description(desc: String, duration: f64) -> Vec<FfiChapter> {
    captions::chapters_from_description(&desc, duration).into_iter().map(|c| FfiChapter { t: c.t, title: c.title }).collect()
}
#[uniffi::export]
pub fn video_chapters_from_cues(cues: Vec<FfiCue>) -> Vec<FfiChapter> {
    captions::chapters_from_cues(&cues_in(cues)).into_iter().map(|c| FfiChapter { t: c.t, title: c.title }).collect()
}
#[uniffi::export]
pub fn video_chapter_at(chapters: Vec<FfiChapter>, t: f64) -> Option<u32> {
    let ch: Vec<Chapter> = chapters.into_iter().map(|c| Chapter { t: c.t, title: c.title }).collect();
    video::chapter_at(&ch, t).map(|i| i as u32)
}

// --- state machines the app keeps ------------------------------------------------------------------

/// "Folien sammeln": feeds samples, says when a new slide is to be kept.
#[derive(uniffi::Object, Default)]
pub struct VideoSlideWatch {
    inner: Mutex<slides::SlideWatch>,
}

#[uniffi::export]
impl VideoSlideWatch {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    /// A sample (grey cells) at `t`: the time of a new slide to keep, else null.
    pub fn feed(&self, t: f64, cells: Vec<u8>) -> Option<f64> {
        lock(&self.inner).feed(t, cells)
    }
    pub fn count(&self) -> u32 {
        lock(&self.inner).count() as u32
    }
}

/// The A–B loop.
#[derive(uniffi::Object, Default)]
pub struct VideoLoop {
    inner: Mutex<player::AbLoop>,
}

#[uniffi::export]
impl VideoLoop {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn set_a(&self, t: f64) {
        lock(&self.inner).set_a(t);
    }
    pub fn set_b(&self, t: f64) {
        lock(&self.inner).set_b(t);
    }
    pub fn clear(&self) {
        lock(&self.inner).clear();
    }
    /// A and B as set (NaN: not set).
    pub fn ends(&self) -> Vec<f64> {
        let l = lock(&self.inner);
        vec![l.a.unwrap_or(f64::NAN), l.b.unwrap_or(f64::NAN)]
    }
    pub fn active(&self) -> bool {
        lock(&self.inner).active().is_some()
    }
    /// Where to seek at `t`, if anywhere.
    pub fn check(&self, t: f64, ended: bool) -> Option<f64> {
        lock(&self.inner).check(t, ended)
    }
}

/// "Pause beim Schreiben".
#[derive(uniffi::Object, Default)]
pub struct VideoPenPause {
    inner: Mutex<player::PenPause>,
}

#[uniffi::export]
impl VideoPenPause {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    /// The pen touched down: true when the video is to pause now.
    pub fn pen_down(&self, playing: bool) -> bool {
        lock(&self.inner).pen_down(playing)
    }
    pub fn pen_up(&self, now_ms: f64) {
        lock(&self.inner).pen_up(now_ms);
    }
    pub fn holding(&self) -> bool {
        lock(&self.inner).holding()
    }
    pub fn forget(&self) {
        lock(&self.inner).forget();
    }
    /// How far back to go when the video is to go on now, else null.
    pub fn tick(&self, now_ms: f64, back_s: f64) -> Option<f64> {
        lock(&self.inner).tick(now_ms, back_s)
    }
}

// --- the videos of a page; sound (0.52.0) ---------------------------------------------------------

/// A video on the browser's page.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiPageVideo {
    /// "own" (a video of the page) or "embed" (another site's player in it).
    pub kind: String,
    /// "" not known (say "Video 2").
    pub title: String,
    /// Seconds (0: not known).
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub playing: bool,
    /// What the mini player opens.
    pub player_url: String,
    /// What yt-dlp is given.
    pub download_url: String,
    pub host: String,
}

/// The script that lists the videos of the browser's page (its answer: [`video_parse_page_videos`]).
#[uniffi::export]
pub fn video_page_videos_script() -> String {
    player::PAGE_VIDEOS_JS.to_string()
}

/// The videos of the page `page` from the script's answer, top to bottom.
#[uniffi::export]
pub fn video_parse_page_videos(json: String, page: String) -> Vec<FfiPageVideo> {
    player::parse_page_videos(&json, &page)
        .into_iter()
        .map(|v| FfiPageVideo {
            kind: if v.kind == player::PageVideoKind::Own { "own" } else { "embed" }.into(),
            title: v.title,
            duration: v.duration,
            width: v.w,
            height: v.h,
            playing: v.playing,
            player_url: v.player_url,
            download_url: v.download_url,
            host: v.host,
        })
        .collect()
}

/// Sound in the mini player: a page that muted itself is unmuted, the person's choice stays.
#[derive(uniffi::Object, Default)]
pub struct VideoSound {
    inner: Mutex<player::Sound>,
}

#[uniffi::export]
impl VideoSound {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    /// The person pressed the sound button.
    pub fn user(&self, muted: bool) {
        lock(&self.inner).user(muted);
    }
    pub fn user_muted(&self) -> bool {
        lock(&self.inner).user_muted
    }
    /// The state heard (`ok`, `muted`) at `now_ms`: true when n0te is to unmute it now.
    pub fn check(&self, ok: bool, muted: bool, now_ms: f64) -> bool {
        lock(&self.inner).check(&player::State { ok, muted, ..player::State::default() }, now_ms)
    }
    pub fn reset(&self) {
        lock(&self.inner).reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_round_trips_through_the_ffi() {
        assert!(video_script(FfiPlayerCmd::Seek { t: 3.0 }).ends_with("('seek',3)"));
        let s = video_parse_state(r#"{"ok":true,"t":2,"p":false,"w":160,"h":90,"vw":16,"vh":9,"iw":320,"ih":180}"#.to_string()).unwrap();
        assert!(s.playing && s.picture == vec![0.0, 0.0, 160.0, 90.0]);
        assert_eq!(video_byte_range(Some("bytes=1-".into()), 10).status, 206);
        assert_eq!(video_byte_range(None, 10).last, 9);
        let l = VideoLoop::new();
        l.set_a(1.0);
        l.set_b(3.0);
        assert_eq!(l.check(3.0, false), Some(1.0));
        let p = VideoPenPause::new();
        assert!(p.pen_down(true));
        p.pen_up(0.0);
        assert_eq!(p.tick(2000.0, 2.0), Some(2.0));
        let w = VideoSlideWatch::new();
        assert_eq!(w.feed(0.0, vec![0; 3]), None);
        assert_eq!(video_chip_box(5.0).len(), 3);
        assert_eq!(video_quote(vec![FfiCue { start: 1.0, end: 2.0, text: "a".into() }], vec![0]).map(|c| c.text), Some("a".into()));
        let snd = VideoSound::new();
        assert!(snd.check(true, true, 0.0));
        snd.user(true);
        assert!(snd.user_muted() && !snd.check(true, true, 5000.0));
        let pv = video_parse_page_videos(r#"{"v":[{"k":"embed","url":"https://player.vimeo.com/video/1","w":300,"h":200,"y":1}]}"#.into(), "https://a.example/".into());
        assert_eq!((pv.len(), pv[0].kind.as_str(), pv[0].host.as_str()), (1, "embed", "player.vimeo.com"));
        assert!(video_page_videos_script().starts_with("(function(){"));
    }
}

// --- PDF export with videos -------------------------------------------------------------------

/// How videos go into a PDF export ("Videos" in the export dialog): `links` — their pictures
/// and chips link to the video at that time (the default); `attach` — the local copies of the
/// videos on the pages exported go into the PDF as attached files (only videos with a local
/// copy; can be large); `playable` — each video picture also plays in Adobe Acrobat (a screen
/// annotation; other viewers show the picture and the link).
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct FfiVideoExport {
    pub links: bool,
    pub attach: bool,
    pub playable: bool,
}

#[uniffi::export]
impl NotebookHandle {
    /// `export_pdf_to_file` with videos as `videos` says. Returns the number of pages.
    pub fn export_pdf_to_file_videos(&self, pdf: Arc<crate::pdf::PdfService>, sheet_ids: Option<Vec<String>>, sides_at_end: bool, path: String, videos: FfiVideoExport) -> R<u32> {
        let order = if sides_at_end { n0te_pdf::notebook::ExportOrder::SidesAtEnd } else { n0te_pdf::notebook::ExportOrder::Inline };
        self.export_videos_by(pdf, sheet_ids, order, path, videos)
    }
}

impl NotebookHandle {
    /// `export_pdf_to_file_videos` in any order (1.0: "Seiten teilen" as listed).
    pub(crate) fn export_videos_by(&self, pdf: Arc<crate::pdf::PdfService>, sheet_ids: Option<Vec<String>>, order: n0te_pdf::notebook::ExportOrder, path: String, videos: FfiVideoExport) -> R<u32> {
        // A copy of the index (the notebook stays free for the UI meanwhile).
        let nb = n0te_core::notebook::Notebook::load(0, &lock(&self.nb).snapshot()?)?;
        let id = nb.id();
        let specs = nb.sheet_specs();
        let (pages, mut links) = n0te_pdf::notebook::export_sheets_with_links(
            &nb,
            sheet_ids.as_deref(),
            order,
            |sheet| {
                let width = specs.get(sheet).map(|s| s.width).unwrap_or(595.0);
                let (mut ink, mut texts, images) = self.content_for_export(&id, sheet, width)?;
                let s = match self.open_sheet_handle(sheet) {
                    Some(h) => n0te_core::sheet::Sheet::load(0, &lock(&h.sheet).snapshot()?)?,
                    None => self.lib.inner.load_sheet(&id, sheet)?,
                };
                let mut links = video::for_export(&s, &mut texts, &mut ink, |v| nb.video(v), videos.links);
                let imgs = s.images();
                links.extend(s.video_refs().into_iter().filter(|r| r.kind == video::RefKind::Frame).filter_map(|r| imgs.iter().find(|i| i.id == r.id).map(|i| ([i.x, i.y, i.x + i.w, i.y + i.h], format!("n0te-frame:{}", r.video)))));
                Ok((ink, texts, images, links))
            },
            |blob| self.lib.inner.blob(blob).ok(),
        )?;
        if pages.is_empty() {
            return Err(N0teError::Failed { msg: "nothing to export".into() });
        }
        let bytes = pdf.worker.export(n0te_pdf::worker::priority::INTERACTIVE, &pages)?;
        let files = n0te_pdf::notebook::video_attachments(&self.lib.inner, &nb, &mut links, videos.attach || videos.playable, videos.playable);
        let bytes = n0te_pdf::ink_writer::add_links_and_files(bytes, &links, &files)?;
        n0te_core::store::write_atomic(std::path::Path::new(&path), &bytes)?;
        Ok(pages.len() as u32)
    }
}

#[uniffi::export]
impl NotebookHandle {
    /// The bytes of the local video copies the pages `sheet_ids` (null: all) point at: what
    /// "Video als Anhang" adds to the PDF (0: none to attach).
    pub fn video_attach_bytes(&self, sheet_ids: Option<Vec<String>>) -> u64 {
        let nb = lock(&self.nb);
        let ids = sheet_ids.unwrap_or_else(|| nb.sheet_order());
        let id = nb.id();
        let mut seen = std::collections::HashSet::new();
        for s in ids {
            let refs = match self.open_sheet_handle(&s) {
                Some(h) => lock(&h.sheet).video_refs(),
                None => self.lib.inner.load_sheet(&id, &s).map(|x| x.video_refs()).unwrap_or_default(),
            };
            seen.extend(refs.into_iter().map(|r| r.video));
        }
        seen.iter().filter_map(|v| nb.video(v)).filter_map(|v| v.file).map(|f| f.bytes).sum()
    }
}

#[uniffi::export]
impl NoteLibrary {
    /// Stores the file at `path` as a blob without reading it into memory at once (a video:
    /// gigabytes); its id.
    pub fn put_blob_file(&self, path: String) -> R<String> {
        Ok(self.inner.put_blob_file(std::path::Path::new(&path))?)
    }
}
