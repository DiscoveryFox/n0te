//! Videos for offline use, for the Android app (core `ytdlp`): what yt-dlp's JSON offers, its
//! arguments, its progress, the check of the result, the plan to join picture and sound
//! (MediaMuxer), the tools' checks and which videos go to other devices. Kotlin runs yt-dlp in
//! its Python, downloads and joins; what is decided is decided here (the same as the desktop).

use std::path::Path;
use std::sync::{Arc, Mutex};

use n0te_core::ytdlp::{self, Merge, MuxPlan, Problem, Programs, Quality, Target, Tracker, VideoSync};

/// A quality offered for a video.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiYtChoice {
    /// "360", "720", "1080", "best", "audio".
    pub quality: String,
    pub label: String,
    pub height: Option<u32>,
    /// Bytes (0: not known).
    pub size: u64,
    /// "mp4", "webm", "m4a" …
    pub container: String,
    /// Plays in every n0te (the iPad too).
    pub everywhere: bool,
}

/// What a video offers (or why it can't be downloaded: `problem`, else "").
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiYtInfo {
    /// "" or "unreadable", "too_big", "playlist", "live", "protected", "no_format", "not_web".
    pub problem: String,
    pub title: String,
    pub uploader: String,
    /// Seconds (0: not known).
    pub duration: f64,
    pub choices: Vec<FfiYtChoice>,
    /// The choice to start with (the setting's quality, else the nearest below).
    pub preferred: u32,
    /// Subtitle languages that will be fetched.
    pub subtitles: Vec<String>,
    pub chapters: u32,
}

fn problem(p: &Problem) -> String {
    match p {
        Problem::Unreadable => "unreadable",
        Problem::TooBig => "too_big",
        Problem::Playlist => "playlist",
        Problem::Live => "live",
        Problem::Protected => "protected",
        Problem::NoFormat => "no_format",
        Problem::NotWeb => "not_web",
    }
    .into()
}

fn choice(c: &ytdlp::Choice) -> FfiYtChoice {
    FfiYtChoice { quality: c.quality.key().into(), label: c.label(), height: c.height, size: c.size.unwrap_or(0), container: c.container.ext().into(), everywhere: c.everywhere }
}

/// One video of a playlist or of a page with several.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiYtEntry {
    pub url: String,
    pub title: String,
    /// Seconds (0: not known).
    pub duration: f64,
}

/// The videos yt-dlp lists for a playlist or a page with several (problem "playlist"): at most 50.
#[uniffi::export]
pub fn ytdlp_entries(json: Vec<u8>) -> Vec<FfiYtEntry> {
    ytdlp::entries(&json).into_iter().map(|e| FfiYtEntry { url: e.url, title: e.title, duration: e.duration.unwrap_or(0.0) }).collect()
}

/// Reads yt-dlp's JSON about a video: what it offers on Android (picture and sound joined by
/// MediaMuxer), starting with quality `want`; subtitles for the app's language `lang`.
#[uniffi::export]
pub fn ytdlp_info(json: Vec<u8>, want: String, lang: String) -> FfiYtInfo {
    let empty = |p: String| FfiYtInfo { problem: p, title: String::new(), uploader: String::new(), duration: 0.0, choices: Vec::new(), preferred: 0, subtitles: Vec::new(), chapters: 0 };
    let info = match ytdlp::parse_info(&json) {
        Ok(i) => i,
        Err(p) => return empty(problem(&p)),
    };
    let choices = ytdlp::choices(&info, Merge::Separate);
    if choices.is_empty() {
        return empty(problem(&Problem::NoFormat));
    }
    FfiYtInfo {
        problem: String::new(),
        title: info.title.clone(),
        uploader: info.uploader.clone(),
        duration: info.duration.unwrap_or(0.0),
        preferred: ytdlp::preferred(&choices, Quality::from_key(&want)).unwrap_or(0) as u32,
        choices: choices.iter().map(choice).collect(),
        subtitles: ytdlp::sub_langs(&info, &lang),
        chapters: info.chapters.len() as u32,
    }
}

/// The arguments that ask yt-dlp about `url` (null: not a web page); `qjs`: n0te's QuickJS
/// (the app's native library folder), `cache`: yt-dlp's cache folder.
#[uniffi::export]
pub fn ytdlp_info_args(url: String, qjs: String, cache: String) -> Option<Vec<String>> {
    ytdlp::info_args(&url, &programs(qjs, cache)).ok()
}

fn programs(qjs: String, cache: String) -> Programs {
    Programs { qjs: Some(qjs).filter(|q| !q.is_empty()), system_js: false, ffmpeg: None, cache: Some(cache).filter(|c| !c.is_empty()) }
}

fn pick(json: &[u8], quality: &str) -> Option<(ytdlp::Info, ytdlp::Choice)> {
    let info = ytdlp::parse_info(json).ok()?;
    let c = ytdlp::choices(&info, Merge::Separate).into_iter().find(|c| c.quality.key() == quality)?;
    Some((info, c))
}

/// The arguments that download `quality` of the video in `json` into `dir` (where `info.json`
/// is) with subtitles `subs` (null: not offered).
#[uniffi::export]
pub fn ytdlp_download_args(json: Vec<u8>, quality: String, dir: String, subs: Vec<String>, qjs: String, cache: String) -> Option<Vec<String>> {
    let (_, c) = pick(&json, &quality)?;
    Some(ytdlp::download_args(&c, Merge::Separate, &dir, &subs, &programs(qjs, cache)))
}

/// What a file is from its first bytes: "mp4", "webm", "m4a", "mkv", "ts", "mp3"; null: not a
/// video or sound file.
#[uniffi::export]
pub fn ytdlp_sniff(head: Vec<u8>) -> Option<String> {
    ytdlp::sniff(&head).map(|c| c.ext().to_string())
}

/// A file of the job's folder and its first bytes.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiYtFile {
    pub name: String,
    pub head: Vec<u8>,
}

/// What to do with a job's files: `kind` "keep" (`from` is the video), "remux" (`from` → `to`,
/// MPEG-TS into MP4), "join" (`video` + `audio` → `to`, `container` "mp4"/"webm"); "" when
/// nothing usable came.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiYtMux {
    pub kind: String,
    pub from: String,
    pub video: String,
    pub audio: String,
    pub to: String,
    pub container: String,
    /// Subtitles: language and file.
    pub subtitles: Vec<String>,
    pub thumbnail: String,
}

/// The plan for the files of a finished job (all its names; the media files with their heads).
#[uniffi::export]
pub fn ytdlp_mux_plan(json: Vec<u8>, quality: String, names: Vec<String>, heads: Vec<FfiYtFile>) -> FfiYtMux {
    let mut out = FfiYtMux { kind: String::new(), from: String::new(), video: String::new(), audio: String::new(), to: String::new(), container: String::new(), subtitles: Vec::new(), thumbnail: String::new() };
    let Some((info, c)) = pick(&json, &quality) else { return out };
    let found = ytdlp::found(&names, &info.auto_captions);
    out.subtitles = found.subtitles.iter().map(|s| s.file.clone()).collect();
    out.thumbnail = found.thumbnail.clone().unwrap_or_default();
    let head_of = |n: &str| heads.iter().find(|h| h.name == n).and_then(|h| ytdlp::sniff(&h.head));
    match ytdlp::mux_plan(&c, &found.media, head_of) {
        Some(MuxPlan::Keep(f)) => {
            out.kind = "keep".into();
            out.from = f;
        }
        Some(MuxPlan::Remux { from, to }) => {
            out.kind = "remux".into();
            out.from = from;
            out.to = to;
            out.container = "mp4".into();
        }
        Some(MuxPlan::Join { video, audio, to, container }) => {
            out.kind = "join".into();
            out.video = video;
            out.audio = audio;
            out.to = to;
            out.container = container.ext().into();
        }
        None => {}
    }
    out
}

/// Checks the finished file (`size` bytes, its first bytes, the length measured in seconds,
/// 0: not measured) and keeps what is known about it as JSON beside it (`n0te-video.json`).
/// Returns "" when taken, else why not: "missing", "not_media", "too_short".
#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn ytdlp_finish(json: Vec<u8>, quality: String, url: String, dir: String, file: String, size: u64, head: Vec<u8>, measured: f64, names: Vec<String>, at: u64) -> String {
    let Some((info, c)) = pick(&json, &quality) else { return "missing".into() };
    let container = match ytdlp::check(size, &head, info.duration, Some(measured).filter(|m| *m > 0.0)) {
        Ok(k) => k,
        Err(ytdlp::Bad::Missing) => return "missing".into(),
        Err(ytdlp::Bad::NotMedia) => return "not_media".into(),
        Err(ytdlp::Bad::TooShort(..)) => return "too_short".into(),
    };
    let found = ytdlp::found(&names, &info.auto_captions);
    let d = ytdlp::downloaded(&url, &info, &c, &file, size, container, &found, at);
    match n0te_core::store::write_atomic(&Path::new(&dir).join(ytdlp::META_FILE), d.to_json().as_bytes()) {
        Ok(()) => String::new(),
        Err(_) => "missing".into(),
    }
}

/// yt-dlp's progress, line by line.
#[derive(uniffi::Object)]
pub struct YtProgress {
    inner: Mutex<Tracker>,
}

#[uniffi::export]
impl YtProgress {
    /// For a download of about `expected` bytes (0: not known).
    #[uniffi::constructor]
    pub fn new(expected: u64) -> Arc<Self> {
        Arc::new(Self { inner: Mutex::new(Tracker::new(Some(expected).filter(|e| *e > 0))) })
    }
    /// One line of output (n0te's progress lines, "[Merger]" …); true when something changed.
    pub fn feed(&self, line: String) -> bool {
        crate::lock(&self.inner).feed(&line)
    }
    /// How far in all, 0..1.
    pub fn fraction(&self) -> f32 {
        crate::lock(&self.inner).fraction()
    }
    /// Bytes per second (0: not known).
    pub fn speed(&self) -> f64 {
        crate::lock(&self.inner).speed.unwrap_or(0.0)
    }
    /// Seconds still (-1: not known).
    pub fn eta(&self) -> i64 {
        crate::lock(&self.inner).eta.map_or(-1, |e| e as i64)
    }
    /// Bytes so far.
    pub fn done(&self) -> u64 {
        crate::lock(&self.inner).done()
    }
}

/// A size as people read it ("84 MB").
#[uniffi::export]
pub fn ytdlp_size_text(bytes: u64) -> String {
    ytdlp::size_text(bytes)
}

/// A file name for a download from its title (no folders, no forbidden characters).
#[uniffi::export]
pub fn ytdlp_file_name(title: String, ext: String) -> String {
    ytdlp::file_name(&title, &ext)
}

/// Whether yt-dlp may be given this address (a web page, one line).
#[uniffi::export]
pub fn ytdlp_url_ok(url: String) -> bool {
    ytdlp::url_ok(&url)
}

/// The notice before the first download.
#[uniffi::export]
pub fn ytdlp_notice() -> String {
    ytdlp::NOTICE.into()
}

/// The qualities (key, label) in the dialog's order.
#[uniffi::export]
pub fn ytdlp_qualities() -> Vec<Vec<String>> {
    Quality::ALL.iter().map(|q| vec![q.key().to_string(), q.label().to_string()]).collect()
}

// --- the tools ---

/// yt-dlp's release file for Android (the zipapp) and where a release's files are.
#[uniffi::export]
pub fn ytdlp_android_asset() -> String {
    ytdlp::ytdlp_asset("android", "aarch64").unwrap_or("yt-dlp").into()
}

/// The newest release's tag from where `…/releases/latest` redirects to (null: not one).
#[uniffi::export]
pub fn ytdlp_tag_from_location(location: String) -> Option<String> {
    ytdlp::tag_from_location(&location)
}

/// A file of yt-dlp's release `tag`.
#[uniffi::export]
pub fn ytdlp_release_url(tag: String, file: String) -> String {
    ytdlp::ytdlp_url(&tag, &file)
}

/// The newest release (redirects to its tag).
#[uniffi::export]
pub fn ytdlp_latest_url() -> String {
    format!("{}/latest", ytdlp::YTDLP_RELEASES)
}

/// Whether the file at `path` is `file` of the checksum list `sums` (SHA-256).
#[uniffi::export]
pub fn ytdlp_verify(sums: String, file: String, path: String) -> bool {
    ytdlp::sha256_file(Path::new(&path)).is_ok_and(|h| ytdlp::verify(&sums, &file, &h))
}

/// Whether version `a` is newer than `b`.
#[uniffi::export]
pub fn ytdlp_newer(a: String, b: String) -> bool {
    ytdlp::newer(&a, &b)
}

/// Whether to look for a newer yt-dlp (last check, now: unix ms).
#[uniffi::export]
pub fn ytdlp_update_due(last: u64, now: u64) -> bool {
    ytdlp::update_due(last, now)
}

/// Whether a failed run's output looks like yt-dlp is out of date.
#[uniffi::export]
pub fn ytdlp_worth_updating(output: String) -> bool {
    ytdlp::worth_updating(&output)
}

/// The error of a failed run for people (null: none found).
#[uniffi::export]
pub fn ytdlp_error_line(output: String) -> Option<String> {
    ytdlp::error_line(&output)
}

// --- a download into a notebook ---

/// A finished download stored in the library: the file's blob, name, size and type, and the
/// transcript made from its subtitles ("" none).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiYtStored {
    pub blob: String,
    pub name: String,
    pub bytes: u64,
    pub mime: String,
    pub transcript: String,
    pub transcript_lang: String,
}

fn meta_in(dir: &str) -> Option<ytdlp::Downloaded> {
    ytdlp::Downloaded::from_json(&std::fs::read_to_string(Path::new(dir).join(ytdlp::META_FILE)).ok()?)
}

/// Stores the finished download in job folder `dir` in the library (the file streamed into a
/// blob, any size; the best subtitles for the app's language `lang` as a transcript). Slow for
/// big files: call it off the main thread. Null: no finished download there.
#[uniffi::export]
pub fn ytdlp_store(lib: Arc<crate::NoteLibrary>, dir: String, lang: String) -> Option<FfiYtStored> {
    let meta = meta_in(&dir)?;
    let p = ytdlp::prepare(&lib.inner, Path::new(&dir), &meta, &lang).ok()?;
    let (transcript, transcript_lang) = p.transcript.unwrap_or_default();
    Some(FfiYtStored { blob: p.file.blob, name: p.file.name, bytes: p.file.bytes, mime: p.file.mime, transcript, transcript_lang })
}

/// Puts the stored download of `dir` into notebook `nb`: the video of its page (found or made),
/// the file attached, its chapters, transcript and length where it has none. The video's id
/// (save the notebook afterwards); null when it can't be.
#[uniffi::export]
pub fn ytdlp_attach(nb: Arc<crate::NotebookHandle>, dir: String, stored: FfiYtStored) -> Option<String> {
    let meta = meta_in(&dir)?;
    let file = n0te_core::video::VideoFile { blob: stored.blob, name: stored.name, bytes: stored.bytes, mime: stored.mime };
    let transcript = Some((stored.transcript, stored.transcript_lang)).filter(|(b, _)| !b.is_empty());
    let p = ytdlp::Prepared { file, transcript };
    ytdlp::attach(&crate::lock(&nb.nb), &meta, &p).ok()
}

// --- which videos go where ---

/// "Videos abgleichen und sichern": the choices (key, label).
#[uniffi::export]
pub fn video_sync_options() -> Vec<Vec<String>> {
    VideoSync::ALL.iter().map(|v| vec![v.key().to_string(), v.label().to_string()]).collect()
}

/// This device's choice (kept in the library `root`).
#[uniffi::export]
pub fn video_sync_get(root: String) -> String {
    ytdlp::read_sync(Path::new(&root)).key().into()
}

/// Keeps this device's choice.
#[uniffi::export]
pub fn video_sync_set(root: String, key: String) -> bool {
    ytdlp::write_sync(Path::new(&root), VideoSync::from_key(&key)).is_ok()
}

/// Whether a video's file (marked or not) goes to `to`: "device", "cloud" or "guest".
#[uniffi::export]
pub fn video_goes(policy: String, marked: bool, to: String) -> bool {
    let t = match to.as_str() {
        "device" => Target::OwnDevice,
        "cloud" => Target::Cloud,
        _ => Target::Guest,
    };
    ytdlp::video_goes(VideoSync::from_key(&policy), marked, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"id":"x","title":"T","duration":10,"language":"en","formats":[
        {"format_id":"136","ext":"mp4","vcodec":"avc1.4d401f","acodec":"none","height":720,"filesize":900},
        {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","filesize":100}],
        "automatic_captions":{"en-orig":[],"de":[]}}"#;

    #[test]
    fn offers_the_choices_and_plans_the_join() {
        let i = ytdlp_info(JSON.as_bytes().to_vec(), "1080".into(), "de".into());
        assert_eq!(i.problem, "");
        assert_eq!(i.choices.iter().map(|c| c.quality.as_str()).collect::<Vec<_>>(), ["720", "audio"], "one picture: offered once");
        assert_eq!(i.choices[0].label, "720p");
        assert_eq!((i.choices[0].size, i.preferred), (1000, 0));
        assert_eq!(i.subtitles, ["en-orig", "de"]);
        assert_eq!(ytdlp_info(b"{\"_type\":\"playlist\"}".to_vec(), "720".into(), "de".into()).problem, "playlist");
        let args = ytdlp_download_args(JSON.as_bytes().to_vec(), "720".into(), "/d/j".into(), vec![], "/lib/libqjs.so".into(), "".into()).unwrap();
        assert!(args.windows(2).any(|w| w == ["-f", "136,140"]));
        assert!(args.windows(2).any(|w| w == ["--js-runtimes", "quickjs:/lib/libqjs.so"]));
        let mp4 = [&[0, 0, 0, 0x18][..], b"ftypisom", &[0; 8]].concat();
        let names = vec!["video.f136.mp4".to_string(), "video.f140.m4a".to_string(), "video.en-orig.vtt".to_string()];
        let heads = vec![FfiYtFile { name: "video.f136.mp4".into(), head: mp4.clone() }];
        let m = ytdlp_mux_plan(JSON.as_bytes().to_vec(), "720".into(), names.clone(), heads);
        assert_eq!((m.kind.as_str(), m.video.as_str(), m.audio.as_str(), m.to.as_str(), m.container.as_str()), ("join", "video.f136.mp4", "video.f140.m4a", "video.mp4", "mp4"));
        assert_eq!(m.subtitles, ["video.en-orig.vtt"]);
        let dir = std::env::temp_dir().join(format!("n0te-ffi-ytdlp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_string_lossy().to_string();
        assert_eq!(ytdlp_finish(JSON.as_bytes().to_vec(), "720".into(), "https://y.t/w".into(), d.clone(), "video.mp4".into(), 1000, mp4.clone(), 9.9, names.clone(), 5), "");
        let meta = n0te_core::ytdlp::Downloaded::from_json(&std::fs::read_to_string(dir.join(ytdlp::META_FILE)).unwrap()).unwrap();
        assert_eq!((meta.file.as_str(), meta.bytes, meta.subtitles.len()), ("video.mp4", 1000, 1));
        assert_eq!(ytdlp_finish(JSON.as_bytes().to_vec(), "720".into(), "".into(), d.clone(), "video.mp4".into(), 1000, mp4, 2.0, names.clone(), 5), "too_short");
        assert_eq!(ytdlp_finish(JSON.as_bytes().to_vec(), "720".into(), "".into(), d, "video.mp4".into(), 10, b"<html>".to_vec(), 0.0, names, 5), "not_media");
        std::fs::remove_dir_all(&dir).unwrap();
        let p = YtProgress::new(1000);
        assert!(p.feed(r#"n0te-progress {"status":"downloading","downloaded_bytes":500,"total_bytes":900,"filename":"/d/j/video.f136.mp4","eta":3}"#.into()));
        assert!((p.fraction() - 0.5).abs() < 1e-6);
        assert_eq!(p.eta(), 3);
        assert!(video_goes("selected".into(), true, "device".into()) && !video_goes("all".into(), true, "guest".into()));
    }
}
