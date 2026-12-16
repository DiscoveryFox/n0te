//! One video download: yt-dlp asked about the address (its JSON kept in the job's folder),
//! then the choice downloaded from that JSON, its progress followed, the result checked (a
//! media file, as long as the video) and what is known about it kept beside it
//! (`n0te-video.json`, core `ytdlp::Downloaded`). Argv only, never a shell; the job's folder is
//! n0te's own (`…/videos/incoming/<job>`); stopping ends yt-dlp and everything it started.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use n0te_core::ytdlp::{self, Bad, Choice, Downloaded, Info, Merge, Problem, Programs, Tracker};

/// How a run is made.
#[derive(Debug, Clone)]
pub struct Run {
    pub ytdlp: PathBuf,
    pub programs: Programs,
    pub merge: Merge,
}

/// Why a run didn't give a video.
#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    Stopped,
    /// yt-dlp failed: its message, and whether a newer yt-dlp may help.
    Tool { message: String, update: bool },
    Problem(Problem),
    Bad(Bad),
    Io(String),
}

/// A finished download.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    pub dir: PathBuf,
    pub file: PathBuf,
    pub meta: Downloaded,
}

/// Where downloads wait until they become a notebook's videos: `<library>/videos/incoming`
/// (Windows: `%LOCALAPPDATA%\n0te\videos\incoming`, not in the roaming profile).
pub fn incoming() -> PathBuf {
    n0te_platform::paths::models_dir().with_file_name("videos").join("incoming")
}

/// A new job's folder (made).
pub fn new_dir() -> Result<PathBuf, String> {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let dir = incoming().join(format!("{ms}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn command(run: &Run, args: &[String], cwd: &Path) -> Command {
    let mut c = Command::new(&run.ytdlp);
    c.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Nothing from the environment changes how its Python runs.
    for v in ["PYTHONPATH", "PYTHONHOME", "PYTHONSTARTUP", "PYTHONUSERBASE"] {
        c.env_remove(v);
    }
    c.env("PYTHONIOENCODING", "utf-8");
    n0te_platform::no_window(&mut c);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own group: stopping ends FFmpeg and the PyInstaller child too.
        c.process_group(0);
    }
    c
}

/// Ends yt-dlp and what it started (its process group; Windows: the process tree).
fn kill(child: &mut Child) {
    #[cfg(target_os = "linux")]
    {
        let pid = child.id() as i32;
        // SAFETY: signals to the group this child leads (spawned with process_group(0)).
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if matches!(child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    {
        let taskkill = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("taskkill.exe")).unwrap_or_else(|| PathBuf::from("taskkill.exe"));
        let mut c = Command::new(taskkill);
        c.args(["/PID", &child.id().to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
        n0te_platform::no_window(&mut c);
        let _ = c.status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Reads the child's error output (its last 64 KB) on a thread of its own.
fn stderr_tail(child: &mut Child) -> std::thread::JoinHandle<String> {
    let err = child.stderr.take();
    std::thread::spawn(move || {
        let Some(mut err) = err else { return String::new() };
        let mut tail: Vec<u8> = Vec::new();
        let mut buf = [0u8; 8192];
        while let Ok(n) = err.read(&mut buf) {
            if n == 0 {
                break;
            }
            tail.extend_from_slice(&buf[..n]);
            if tail.len() > 128 << 10 {
                tail.drain(..tail.len() - (64 << 10));
            }
        }
        String::from_utf8_lossy(&tail).into_owned()
    })
}

/// Watches `stop` (and a time limit) and ends the child's group when it is set.
fn watchdog(pid: u32, stop: Arc<AtomicBool>, done: Arc<AtomicBool>, limit: Option<Duration>) {
    std::thread::spawn(move || {
        let start = Instant::now();
        while !done.load(Ordering::Relaxed) {
            if stop.load(Ordering::Relaxed) || limit.is_some_and(|l| start.elapsed() > l) {
                stop.store(true, Ordering::Relaxed);
                kill_pid(pid);
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

fn kill_pid(pid: u32) {
    #[cfg(target_os = "linux")]
    unsafe {
        // SAFETY: the group of a child of ours that hasn't been waited for (done not set).
        libc::kill(-(pid as i32), libc::SIGTERM);
        std::thread::sleep(Duration::from_millis(1500));
        libc::kill(-(pid as i32), libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        let taskkill = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("taskkill.exe")).unwrap_or_else(|| PathBuf::from("taskkill.exe"));
        let mut c = Command::new(taskkill);
        c.args(["/PID", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
        n0te_platform::no_window(&mut c);
        let _ = c.status();
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = pid;
}

fn failed(stderr: &str, code: Option<i32>) -> Fail {
    Fail::Tool { message: ytdlp::error_line(stderr).unwrap_or_else(|| format!("yt-dlp: {}", code.map_or("beendet".to_string(), |c| format!("Fehler {c}")))), update: ytdlp::worth_updating(stderr) }
}

/// What yt-dlp said about an address.
#[derive(Debug, Clone)]
pub enum Asked {
    /// One video (its JSON kept as `info.json`).
    Video(Box<Info>),
    /// A playlist or a page with several videos: theirs (0.52.0: the person picks).
    Several(Vec<ytdlp::Entry>),
}

/// Asks yt-dlp about `url` (one video only: a list is [`Problem::Playlist`]).
pub fn ask(run: &Run, url: &str, dir: &Path, stop: &Arc<AtomicBool>) -> Result<Info, Fail> {
    match ask_any(run, url, dir, stop)? {
        Asked::Video(info) => Ok(*info),
        Asked::Several(_) => Err(Fail::Problem(Problem::Playlist)),
    }
}

/// Asks yt-dlp about `url` (at most 5 minutes: QuickJS solves YouTube's challenges slowly on
/// slow machines); a video's JSON is kept as `info.json` in `dir`; a list's videos are said.
pub fn ask_any(run: &Run, url: &str, dir: &Path, stop: &Arc<AtomicBool>) -> Result<Asked, Fail> {
    let args = ytdlp::info_args(url, &run.programs).map_err(Fail::Problem)?;
    let mut child = command(run, &args, dir).spawn().map_err(|e| Fail::Io(format!("yt-dlp: {e}")))?;
    let done = Arc::new(AtomicBool::new(false));
    watchdog(child.id(), stop.clone(), done.clone(), Some(Duration::from_secs(300)));
    let err = stderr_tail(&mut child);
    let mut json = Vec::new();
    let too_big = match child.stdout.take() {
        Some(out) => {
            let _ = out.take(ytdlp::INFO_MAX as u64 + 1).read_to_end(&mut json);
            json.len() > ytdlp::INFO_MAX
        }
        None => false,
    };
    if too_big {
        kill(&mut child);
    }
    let status = child.wait();
    done.store(true, Ordering::Relaxed);
    let stderr = err.join().unwrap_or_default();
    if stop.load(Ordering::Relaxed) {
        return Err(Fail::Stopped);
    }
    if too_big {
        return Err(Fail::Problem(Problem::TooBig));
    }
    let status = status.map_err(|e| Fail::Io(e.to_string()))?;
    if !status.success() {
        return Err(failed(&stderr, status.code()));
    }
    let info = match ytdlp::parse_info(&json) {
        Ok(info) => info,
        Err(Problem::Playlist) => {
            let entries = ytdlp::entries(&json);
            return if entries.is_empty() { Err(Fail::Problem(Problem::Playlist)) } else { Ok(Asked::Several(entries)) };
        }
        Err(p) => return Err(Fail::Problem(p)),
    };
    std::fs::write(dir.join(ytdlp::INFO_FILE), &json).map_err(|e| Fail::Io(e.to_string()))?;
    Ok(Asked::Video(Box::new(info)))
}

/// Reads lines of at most [`ytdlp::LINE_MAX`] (longer ones are cut there).
fn lines(out: impl Read, mut each: impl FnMut(&str)) {
    let mut r = BufReader::new(out);
    let mut line = Vec::new();
    loop {
        line.clear();
        match r.by_ref().take(ytdlp::LINE_MAX as u64).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                if line.last() != Some(&b'\n') && line.len() >= ytdlp::LINE_MAX {
                    // The rest of a too long line, skipped piece by piece (never held).
                    loop {
                        let Ok(buf) = r.fill_buf() else { return };
                        if buf.is_empty() {
                            return;
                        }
                        match buf.iter().position(|b| *b == b'\n') {
                            Some(i) => {
                                r.consume(i + 1);
                                break;
                            }
                            None => {
                                let n = buf.len();
                                r.consume(n);
                            }
                        }
                    }
                    continue;
                }
                each(String::from_utf8_lossy(&line).trim_end());
            }
        }
    }
}

/// The length of a media file (seconds) by ffprobe.
fn measure(probe: &Path, file: &Path) -> Option<f64> {
    let mut c = Command::new(probe);
    c.args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"]).arg(file).stdin(Stdio::null()).stderr(Stdio::null());
    n0te_platform::no_window(&mut c);
    let out = c.output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0)
}

/// Downloads `choice` of the video asked about in `dir` (its `info.json`); `progress` gets the
/// tracker about five times a second. Checks the file and keeps what is known about it.
#[allow(clippy::too_many_arguments)]
pub fn download(run: &Run, url: &str, dir: &Path, info: &Info, choice: &Choice, subs: &[String], progress: &mut dyn FnMut(&Tracker), stop: &Arc<AtomicBool>) -> Result<Finished, Fail> {
    let args = ytdlp::download_args(choice, run.merge, &dir.to_string_lossy(), subs, &run.programs);
    let mut child = command(run, &args, dir).spawn().map_err(|e| Fail::Io(format!("yt-dlp: {e}")))?;
    let done = Arc::new(AtomicBool::new(false));
    watchdog(child.id(), stop.clone(), done.clone(), None);
    let err = stderr_tail(&mut child);
    let mut t = Tracker::new(choice.size);
    let mut shown = Instant::now() - Duration::from_secs(1);
    if let Some(out) = child.stdout.take() {
        lines(out, |l| {
            let phase = t.phase;
            if t.feed(l) && (t.phase != phase || shown.elapsed() >= Duration::from_millis(200)) {
                shown = Instant::now();
                progress(&t);
            }
        });
    }
    let status = child.wait();
    done.store(true, Ordering::Relaxed);
    let stderr = err.join().unwrap_or_default();
    if stop.load(Ordering::Relaxed) {
        return Err(Fail::Stopped);
    }
    let status = status.map_err(|e| Fail::Io(e.to_string()))?;
    if !status.success() {
        return Err(failed(&stderr, status.code()));
    }
    finish(run, url, dir, info, choice)
}

/// The job's video: checked, named after its title, what is known about it beside it.
pub fn finish(run: &Run, url: &str, dir: &Path, info: &Info, choice: &Choice) -> Result<Finished, Fail> {
    let names: Vec<String> = std::fs::read_dir(dir).map_err(|e| Fail::Io(e.to_string()))?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    let found = ytdlp::found(&names, &info.auto_captions);
    // One file (FFmpeg joined them); else the one named like the container, else the largest.
    let want = format!("video.{}", choice.container.ext());
    let media = found.media.iter().find(|m| **m == want).or_else(|| found.media.iter().max_by_key(|m| std::fs::metadata(dir.join(m)).map(|x| x.len()).unwrap_or(0))).cloned().ok_or(Fail::Bad(Bad::Missing))?;
    let path = dir.join(&media);
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let mut head = vec![0u8; 512];
    let n = std::fs::File::open(&path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    head.truncate(n);
    let measured = super::tools::ffprobe(&run.programs).and_then(|p| measure(&p, &path));
    let container = ytdlp::check(size, &head, info.duration, measured).map_err(Fail::Bad)?;
    let nice = ytdlp::file_name(&info.title, container.ext());
    let file = if std::fs::rename(&path, dir.join(&nice)).is_ok() { nice } else { media };
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let meta = ytdlp::downloaded(url, info, choice, &file, size, container, &found, at);
    n0te_core::store::write_atomic(&dir.join(ytdlp::META_FILE), meta.to_json().as_bytes()).map_err(|e| Fail::Io(e.to_string()))?;
    Ok(Finished { dir: dir.to_path_buf(), file: dir.join(file), meta })
}

/// The finished downloads waiting in [`incoming`] (newest first).
pub fn waiting() -> Vec<Finished> {
    let mut out: Vec<Finished> = std::fs::read_dir(incoming())
        .map(|r| {
            r.flatten()
                .filter_map(|e| {
                    let dir = e.path();
                    let meta = Downloaded::from_json(&std::fs::read_to_string(dir.join(ytdlp::META_FILE)).ok()?)?;
                    // Only a plain name in its own folder.
                    let file = dir.join(Path::new(&meta.file).file_name()?);
                    file.is_file().then_some(Finished { dir, file, meta })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|f| std::cmp::Reverse(f.meta.at));
    out
}
