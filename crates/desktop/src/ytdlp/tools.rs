//! The programs a video download needs, fetched on request from where their makers publish
//! them and checked before they are used (core `ytdlp`): yt-dlp (its release's SHA2-256SUMS),
//! QuickJS-ng (pinned version and SHA-256), FFmpeg (the system's, else yt-dlp's builds and their
//! checksums.sha256). They live in `<library>/tools` (Windows: `%LOCALAPPDATA%\n0te\tools`: not
//! in the roaming profile), with `state.txt` saying which versions and when yt-dlp was checked.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use n0te_core::ytdlp::{self, Merge, Programs};

/// What is there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// yt-dlp's version (None: not there).
    pub ytdlp: Option<String>,
    /// QuickJS-ng's version.
    pub qjs: Option<String>,
    pub ffmpeg: Ffmpeg,
    /// Deno or Node.js on this system (yt-dlp uses them too: faster than QuickJS).
    pub system_js: bool,
    /// When yt-dlp was last checked for a newer one (unix ms).
    pub checked: u64,
    /// Bytes the tools take.
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Ffmpeg {
    #[default]
    Missing,
    /// The system's (its folder).
    System(PathBuf),
    /// n0te's copy (its build's date).
    Own(String),
}

impl Status {
    /// Everything there to download (FFmpeg isn't required: without it only files with picture
    /// and sound in one are offered).
    pub fn ready(&self) -> bool {
        self.ytdlp.is_some() && self.qjs.is_some()
    }

    pub fn merge(&self) -> Merge {
        if self.ffmpeg == Ffmpeg::Missing { Merge::None } else { Merge::Ffmpeg }
    }
}

/// Downloads work on this system (Linux and Windows; not the iPad: Apple doesn't allow it).
pub fn supported() -> bool {
    cfg!(any(target_os = "linux", windows)) && ytdlp::ytdlp_asset(os(), std::env::consts::ARCH).is_some()
}

fn os() -> &'static str {
    if cfg!(windows) { "windows" } else { "linux" }
}

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

/// The tools' folder.
pub fn dir() -> PathBuf {
    n0te_platform::paths::models_dir().with_file_name("tools")
}

fn ytdlp_path(dir: &Path) -> Option<PathBuf> {
    ytdlp::ytdlp_asset(os(), std::env::consts::ARCH).map(|a| dir.join(a))
}

fn qjs_path(dir: &Path) -> PathBuf {
    dir.join(format!("qjs{EXE}"))
}

fn own_ffmpeg(dir: &Path) -> PathBuf {
    dir.join("ffmpeg")
}

/// A program on the PATH (Linux: executable; Windows: with .exe).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(format!("{name}{EXE}"))).find(|p| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        {
            p.is_file()
        }
    })
}

/// `state.txt`: `key=value` lines.
fn read_state(dir: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(dir.join("state.txt")).unwrap_or_default().lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

fn state(dir: &Path, key: &str) -> Option<String> {
    read_state(dir).into_iter().find(|(k, _)| k == key).map(|(_, v)| v).filter(|v| !v.is_empty())
}

#[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
fn set_state(dir: &Path, key: &str, value: &str) {
    let mut s = read_state(dir);
    s.retain(|(k, _)| k != key);
    s.push((key.to_string(), value.replace(['\n', '\r'], "")));
    let text: String = s.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let _ = std::fs::create_dir_all(dir);
    let _ = n0te_core::store::write_atomic(&dir.join("state.txt"), text.as_bytes());
}

fn size_of(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::read_dir(path).map(|r| r.flatten().map(|e| size_of(&e.path())).sum()).unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// What is there now (quick: reads `state.txt`, looks at the files and the PATH).
pub fn status() -> Status {
    status_in(&dir())
}

pub fn status_in(dir: &Path) -> Status {
    let have = |p: &Path| p.is_file();
    let ytdlp = ytdlp_path(dir).filter(|p| have(p)).and_then(|_| state(dir, "ytdlp").or(Some("?".into())));
    let qjs = have(&qjs_path(dir)).then(|| state(dir, "qjs").unwrap_or_else(|| "?".into()));
    let ffmpeg = if have(&own_ffmpeg(dir).join(format!("ffmpeg{EXE}"))) {
        Ffmpeg::Own(state(dir, "ffmpeg").unwrap_or_else(|| "?".into()))
    } else if let Some(p) = which("ffmpeg") {
        Ffmpeg::System(p.parent().map(Path::to_path_buf).unwrap_or_default())
    } else {
        Ffmpeg::Missing
    };
    Status { ytdlp, qjs, ffmpeg, system_js: which("deno").is_some() || which("node").is_some(), checked: state(dir, "ytdlp_checked").and_then(|v| v.parse().ok()).unwrap_or(0), bytes: size_of(dir) }
}

/// Where the programs are, for a run: yt-dlp, and the rest as arguments ([`Programs`]).
/// `N0TE_YTDLP` names another yt-dlp (tests).
pub fn programs() -> Option<(PathBuf, Programs, Merge)> {
    let d = dir();
    let st = status_in(&d);
    let ytdlp = match std::env::var_os("N0TE_YTDLP") {
        Some(p) => PathBuf::from(p),
        None if st.ready() => ytdlp_path(&d)?,
        None => return None,
    };
    let ffmpeg = match &st.ffmpeg {
        Ffmpeg::Own(_) => Some(own_ffmpeg(&d)),
        Ffmpeg::System(p) => Some(p.clone()),
        Ffmpeg::Missing => None,
    };
    let p = Programs {
        qjs: Some(qjs_path(&d)).filter(|q| q.is_file()).map(|q| q.to_string_lossy().into_owned()),
        system_js: st.system_js,
        ffmpeg: ffmpeg.map(|f| f.to_string_lossy().into_owned()),
        cache: Some(d.join("cache").to_string_lossy().into_owned()),
    };
    Some((ytdlp, p, st.merge()))
}

/// ffprobe beside the FFmpeg used (to measure a download's length).
pub fn ffprobe(p: &Programs) -> Option<PathBuf> {
    let dir = PathBuf::from(p.ffmpeg.as_ref()?);
    let probe = if dir.is_dir() { dir.join(format!("ffprobe{EXE}")) } else { dir.with_file_name(format!("ffprobe{EXE}")) };
    probe.is_file().then_some(probe)
}

/// Takes the tools away (yt-dlp, QuickJS, n0te's FFmpeg, yt-dlp's cache).
pub fn remove() -> Result<(), String> {
    match std::fs::remove_dir_all(dir()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Where the tools come from (tests serve their own on 127.0.0.1).
#[derive(Debug, Clone)]
pub struct Source {
    /// yt-dlp's releases (`…/latest`, `…/download/<tag>/<file>`).
    pub releases: String,
    /// QuickJS-ng: address and SHA-256.
    pub qjs: Option<(String, String, String)>,
    /// FFmpeg builds: the folder with `checksums.sha256` and the archives.
    pub ffmpeg: String,
}

impl Default for Source {
    fn default() -> Self {
        Source {
            releases: ytdlp::YTDLP_RELEASES.into(),
            qjs: ytdlp::qjs_pin(os(), std::env::consts::ARCH).map(|p| (p.url.to_string(), p.sha256.to_string(), p.version.to_string())),
            ffmpeg: ytdlp::FFMPEG_RELEASE.into(),
        }
    }
}

/// How far a tools download is: what (its name), bytes so far, bytes in all (0: unknown).
pub type Progress<'a> = &'a dyn Fn(&str, u64, u64);

#[cfg(any(target_os = "linux", windows))]
mod net {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;

    /// Largest file accepted (yt-dlp ~41 MB, FFmpeg ~92 MB).
    const MAX: u64 = 400 << 20;

    pub fn client(follow: bool) -> Result<reqwest::blocking::Client, String> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::blocking::Client::builder()
            .user_agent(concat!("n0te/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(20))
            .timeout(std::time::Duration::from_secs(1800))
            .redirect(if follow { reqwest::redirect::Policy::limited(8) } else { reqwest::redirect::Policy::none() })
            .build()
            .map_err(|e| e.to_string())
    }

    /// A small text (checksums), at most 1 MB.
    pub fn text(url: &str) -> Result<String, String> {
        let mut r = client(true)?.get(url).send().map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status().as_u16()));
        }
        let mut s = String::new();
        r.by_ref().take(1 << 20).read_to_string(&mut s).map_err(|e| e.to_string())?;
        Ok(s)
    }

    /// The newest release's tag (`…/latest` redirects to `…/tag/<tag>`).
    pub fn latest_tag(releases: &str) -> Result<String, String> {
        let r = client(false)?.get(format!("{releases}/latest")).send().map_err(|e| e.to_string())?;
        let loc = r.headers().get(reqwest::header::LOCATION).and_then(|l| l.to_str().ok()).unwrap_or_default();
        ytdlp::tag_from_location(loc).ok_or_else(|| "GitHub: keine Version gefunden".to_string())
    }

    /// Downloads `url` to `part`, hashing as it comes; returns the SHA-256.
    pub fn fetch(url: &str, part: &Path, what: &str, progress: Progress, stop: &AtomicBool) -> Result<String, String> {
        let mut r = client(true)?.get(url).send().map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("{what}: HTTP {}", r.status().as_u16()));
        }
        let all = r.content_length().unwrap_or(0);
        if all > MAX {
            return Err(format!("{what}: zu groß"));
        }
        let mut out = std::fs::File::create(part).map_err(|e| e.to_string())?;
        let mut h = Sha256::new();
        let (mut got, mut buf) = (0u64, vec![0u8; 256 * 1024]);
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(super::STOPPED.into());
            }
            let n = r.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > MAX {
                return Err(format!("{what}: zu groß"));
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            h.update(&buf[..n]);
            progress(what, got, all);
        }
        out.sync_all().map_err(|e| e.to_string())?;
        Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// What a stopped tools download says.
pub const STOPPED: &str = "abgebrochen";

#[cfg(unix)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn executable(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

#[cfg(not(unix))]
#[cfg_attr(not(windows), allow(dead_code))]
fn executable(_: &Path) -> Result<(), String> {
    Ok(())
}

/// Downloads `url` into the tools folder as `name` when its SHA-256 is `want` (else nothing
/// stays).
#[cfg(any(target_os = "linux", windows))]
fn fetch_checked(dir: &Path, url: &str, name: &str, want: &str, progress: Progress, stop: &AtomicBool) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let part = dir.join(format!(".{name}.part"));
    let r = net::fetch(url, &part, name, progress, stop).and_then(|got| if got.eq_ignore_ascii_case(want) { Ok(()) } else { Err(format!("{name}: Prüfsumme stimmt nicht")) });
    if let Err(e) = r {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    Ok(part)
}

/// Puts a checked download in place (atomically; a running old copy keeps its file on Linux).
#[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
fn put(part: &Path, path: &Path) -> Result<(), String> {
    executable(part)?;
    std::fs::rename(part, path).map_err(|e| {
        let _ = std::fs::remove_file(part);
        e.to_string()
    })
}

/// The newest yt-dlp, when newer than the one there (or none is there). Returns the version
/// now there.
#[cfg(any(target_os = "linux", windows))]
pub fn install_ytdlp(dir: &Path, src: &Source, now_ms: u64, progress: Progress, stop: &AtomicBool) -> Result<String, String> {
    let asset = ytdlp_path(dir).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).ok_or("Dieses System wird nicht unterstützt")?;
    let tag = net::latest_tag(&src.releases)?;
    let have = ytdlp_path(dir).is_some_and(|p| p.is_file());
    let current = state(dir, "ytdlp");
    if have && current.as_deref().is_some_and(|c| !ytdlp::newer(&tag, c)) {
        set_state(dir, "ytdlp_checked", &now_ms.to_string());
        return Ok(current.unwrap_or_default());
    }
    let sums = net::text(&format!("{}/download/{tag}/SHA2-256SUMS", src.releases))?;
    let want = ytdlp::sum_for(&sums, &asset).ok_or_else(|| format!("{asset}: nicht in der Prüfsummenliste"))?;
    let part = fetch_checked(dir, &format!("{}/download/{tag}/{asset}", src.releases), &asset, &want, progress, stop)?;
    put(&part, &dir.join(&asset))?;
    set_state(dir, "ytdlp", &tag);
    set_state(dir, "ytdlp_checked", &now_ms.to_string());
    Ok(tag)
}

/// QuickJS-ng (pinned) unless there.
#[cfg(any(target_os = "linux", windows))]
pub fn install_qjs(dir: &Path, src: &Source, progress: Progress, stop: &AtomicBool) -> Result<(), String> {
    let (url, sha, version) = src.qjs.clone().ok_or("Dieses System wird nicht unterstützt")?;
    if qjs_path(dir).is_file() && state(dir, "qjs").as_deref() == Some(version.as_str()) {
        return Ok(());
    }
    let part = fetch_checked(dir, &url, "QuickJS", &sha, progress, stop)?;
    put(&part, &qjs_path(dir))?;
    set_state(dir, "qjs", &version);
    Ok(())
}

/// yt-dlp's FFmpeg build (when the system has none): the archive, checked, unpacked with the
/// system's tar (Windows 10/11 have one that reads zip), only ffmpeg, ffprobe and their DLLs
/// kept.
#[cfg(any(target_os = "linux", windows))]
pub fn install_ffmpeg(dir: &Path, src: &Source, progress: Progress, stop: &AtomicBool) -> Result<(), String> {
    let asset = ytdlp::ffmpeg_asset(os(), std::env::consts::ARCH).ok_or("Dieses System wird nicht unterstützt")?;
    let sums = net::text(&format!("{}/checksums.sha256", src.ffmpeg))?;
    let want = ytdlp::sum_for(&sums, asset).ok_or_else(|| format!("{asset}: nicht in der Prüfsummenliste"))?;
    let part = fetch_checked(dir, &format!("{}/{asset}", src.ffmpeg), "FFmpeg", &want, progress, stop)?;
    let unpack = dir.join(".ffmpeg-new");
    let _ = std::fs::remove_dir_all(&unpack);
    let r = (|| -> Result<(), String> {
        std::fs::create_dir_all(&unpack).map_err(|e| e.to_string())?;
        let tar = if cfg!(windows) { std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("tar.exe")).unwrap_or_else(|| PathBuf::from("tar.exe")) } else { which("tar").unwrap_or_else(|| PathBuf::from("tar")) };
        let mut cmd = std::process::Command::new(tar);
        cmd.arg(if asset.ends_with(".tar.xz") { "-xJf" } else { "-xf" }).arg(&part).arg("-C").arg(&unpack);
        n0te_platform::no_window(&mut cmd);
        let st = cmd.status().map_err(|e| format!("tar: {e}"))?;
        if !st.success() {
            return Err("FFmpeg: Entpacken fehlgeschlagen".into());
        }
        // <archive>/bin/{ffmpeg, ffprobe, *.dll}
        let bin = std::fs::read_dir(&unpack).map_err(|e| e.to_string())?.flatten().map(|e| e.path().join("bin")).find(|b| b.join(format!("ffmpeg{EXE}")).is_file()).ok_or("FFmpeg: nicht im Archiv")?;
        let target = own_ffmpeg(dir);
        let _ = std::fs::remove_dir_all(&target);
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        for e in std::fs::read_dir(&bin).map_err(|e| e.to_string())?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let keep = name == format!("ffmpeg{EXE}") || name == format!("ffprobe{EXE}") || name.to_ascii_lowercase().ends_with(".dll");
            if keep {
                std::fs::rename(e.path(), target.join(&name)).map_err(|e| e.to_string())?;
                executable(&target.join(&name))?;
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&unpack);
    let _ = std::fs::remove_file(&part);
    r?;
    // The build's date ("latest" is rebuilt daily).
    set_state(dir, "ffmpeg", &format!("{}", crate::ytdlp::today()));
    Ok(())
}

/// Everything missing: yt-dlp, QuickJS-ng, FFmpeg when the system has none (in that order).
#[cfg(any(target_os = "linux", windows))]
pub fn install_all(dir: &Path, src: &Source, now_ms: u64, progress: Progress, stop: &AtomicBool) -> Result<(), String> {
    install_ytdlp(dir, src, now_ms, progress, stop)?;
    install_qjs(dir, src, progress, stop)?;
    if status_in(dir).ffmpeg == Ffmpeg::Missing {
        install_ffmpeg(dir, src, progress, stop)?;
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn install_all(_: &Path, _: &Source, _: u64, _: Progress, _: &AtomicBool) -> Result<(), String> {
    Err("Auf diesem Gerät nicht möglich".into())
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn install_ytdlp(_: &Path, _: &Source, _: u64, _: Progress, _: &AtomicBool) -> Result<String, String> {
    Err("Auf diesem Gerät nicht möglich".into())
}

/// About how much the first download of the tools is (bytes): yt-dlp, QuickJS, FFmpeg if
/// needed.
pub fn first_size(st: &Status) -> u64 {
    let ytdlp = if cfg!(windows) { 24_000_000 } else { 41_000_000 };
    let qjs = if st.qjs.is_some() { 0 } else { 2_500_000 };
    let ffmpeg = if st.ffmpeg != Ffmpeg::Missing { 0 } else if cfg!(windows) { 92_000_000 } else { 65_000_000 };
    (if st.ytdlp.is_some() { 0 } else { ytdlp }) + qjs + ffmpeg
}
