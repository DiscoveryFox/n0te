//! Test mode ("Testmodus" in the settings): a detailed record of what the program does, for
//! finding a problem someone else has. While it is on, every process of n0te on the device (the
//! app, the sync service) appends events to `<dir>/log.jsonl`, and the apps add pictures of
//! their screen (`<dir>/frames/<ms>.jpg`, about one a second while something changes), so the
//! record plays back almost like a screen recording. [`export`] packs it all into one zip with a
//! viewer (`index.html`: the pictures with the events beside them on one timeline) to share with
//! one tap (WhatsApp, mail …).
//!
//! The switch is a file (`<dir>/on`), so every process sees it within a few seconds. Logging
//! never fails loudly and costs one atomic load while test mode is off. Nobody's secrets go in:
//! callers log no tokens, codes or keys (the cloud code logs requests without their headers).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Pictures kept (the oldest go first).
const MAX_FRAMES: usize = 900;
/// Bytes of pictures kept.
const MAX_FRAME_BYTES: u64 = 120 << 20;
/// A log file this big starts over (the previous one is kept as `log.1.jsonl`).
const MAX_LOG: u64 = 24 << 20;
/// How often the switch file is looked at again (ms).
const RECHECK_MS: u64 = 2000;

static DIR: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);
static CHECKED: AtomicU64 = AtomicU64::new(0);
static PROCESS: OnceLock<Mutex<String>> = OnceLock::new();
static LOG: Mutex<Option<File>> = Mutex::new(None);
static SEQ: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Where the record is kept: set with [`init`] (Android passes its cache folder), else
/// `<cache>/diag`.
pub fn dir() -> PathBuf {
    let cell = DIR.get_or_init(|| Mutex::new(None));
    let guard = cell.lock().unwrap_or_else(|p| p.into_inner());
    guard.clone().unwrap_or_else(|| crate::paths::cache_dir().join("diag"))
}

/// Uses `dir` for the record (before anything is logged) and names this process in it
/// (`"app"`, `"sync"`, `"tablet"` …).
pub fn init(dir: Option<PathBuf>, process: &str) {
    if let Some(d) = dir {
        *DIR.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|p| p.into_inner()) = Some(d);
        *LOG.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
    *PROCESS.get_or_init(|| Mutex::new(String::new())).lock().unwrap_or_else(|p| p.into_inner()) = process.to_string();
    CHECKED.store(0, Ordering::Relaxed);
}

fn process() -> String {
    PROCESS.get().map(|m| m.lock().unwrap_or_else(|p| p.into_inner()).clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "n0te".into())
}

/// The switch file's contents: when test mode started and when it ends (ms; 0: no limit).
/// Older versions wrote only the start.
fn parse_on(text: &str) -> (u64, u64) {
    let mut it = text.split_whitespace().map(|n| n.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// Whether test mode is on (the switch file, looked at every couple of seconds). Past its time
/// limit it goes off here, for every process (the first to notice deletes the switch and leaves
/// a note for the app, see [`take_expired`]).
pub fn enabled() -> bool {
    let now = now_ms();
    let last = CHECKED.load(Ordering::Relaxed);
    if now.saturating_sub(last) >= RECHECK_MS && CHECKED.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        let d = dir();
        let mut on = false;
        if let Ok(text) = fs::read_to_string(d.join("on")) {
            let (_, end) = parse_on(&text);
            if end > 0 && now >= end {
                write_line("diag", "Testmodus nach Ablauf der Zeit aus");
                let _ = fs::remove_file(d.join("on"));
                let _ = fs::write(d.join("expired"), end.to_string());
            } else {
                on = true;
            }
        } else if d.join("on").is_file() {
            on = true;
        }
        let was = ON.swap(on, Ordering::Relaxed);
        if on && !was {
            session_header();
        }
        if !on && was {
            *LOG.lock().unwrap_or_else(|p| p.into_inner()) = None;
        }
    }
    ON.load(Ordering::Relaxed)
}

/// Turns test mode on or off for every process of n0te on this device, without a time limit.
/// Turning it on starts a fresh record (the old one is deleted: a record is about one problem);
/// on while on already changes nothing (a limit set stays).
pub fn set_enabled(on: bool) -> io::Result<()> {
    if on && dir().join("on").is_file() {
        return Ok(());
    }
    set_enabled_for(on, 0)
}

/// Turns test mode on for `minutes` (0: until it is turned off), or off. On again while on sets
/// a new limit from now and keeps the record.
pub fn set_enabled_for(on: bool, minutes: u64) -> io::Result<()> {
    let d = dir();
    let _ = fs::remove_file(d.join("expired"));
    if on {
        let started = match fs::read_to_string(d.join("on")) {
            Ok(t) => parse_on(&t).0,
            Err(_) => {
                clear()?;
                0
            }
        };
        let now = now_ms();
        let start = if started > 0 { started } else { now };
        let end = if minutes > 0 { now + minutes * 60_000 } else { 0 };
        fs::create_dir_all(d.join("frames"))?;
        fs::write(d.join("on"), format!("{start} {end}"))?;
    } else {
        let _ = fs::remove_file(d.join("on"));
    }
    CHECKED.store(0, Ordering::Relaxed);
    enabled();
    if on {
        log("diag", if minutes > 0 { format!("Testmodus an für {minutes} min") } else { "Testmodus an, ohne Zeitlimit".into() });
    }
    Ok(())
}

/// While test mode is on: when it started and when it ends (unix ms; end 0: no limit).
pub fn times() -> Option<(u64, u64)> {
    if !enabled() {
        return None;
    }
    let text = fs::read_to_string(dir().join("on")).ok()?;
    let (start, end) = parse_on(&text);
    Some((start, end))
}

/// Test mode ran out of time (and is off): when (unix ms), told once (to the app that offers
/// to share the record then).
pub fn take_expired() -> Option<u64> {
    let path = dir().join("expired");
    let at = fs::read_to_string(&path).ok()?.trim().parse().ok();
    let _ = fs::remove_file(path);
    at
}

/// Deletes the record (not the switch).
pub fn clear() -> io::Result<()> {
    let d = dir();
    *LOG.lock().unwrap_or_else(|p| p.into_inner()) = None;
    for name in ["log.jsonl", "log.1.jsonl"] {
        let _ = fs::remove_file(d.join(name));
    }
    let _ = fs::remove_dir_all(d.join("frames"));
    Ok(())
}

fn session_header() {
    write_line(
        "diag",
        &format!("Aufzeichnung läuft: {} {} {} {}", process(), env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH),
    );
}

/// Records an event (`cat`: a short area like "ui", "touch", "sync", "cloud", "http", "error").
pub fn log(cat: &str, msg: impl AsRef<str>) {
    if enabled() {
        write_line(cat, msg.as_ref());
    }
}

/// Records an error (always written while test mode is on, and marked so the viewer shows it red).
pub fn error(cat: &str, msg: impl AsRef<str>) {
    if enabled() {
        write_line(&format!("error:{cat}"), msg.as_ref());
    }
}

fn write_line(cat: &str, msg: &str) {
    let d = dir();
    let path = d.join("log.jsonl");
    let mut guard = LOG.lock().unwrap_or_else(|p| p.into_inner());
    if guard.is_none() {
        let _ = fs::create_dir_all(&d);
        *guard = OpenOptions::new().create(true).append(true).open(&path).ok();
    }
    let Some(f) = guard.as_mut() else { return };
    // Very long messages (a whole JSON answer) are cut: the record stays readable.
    let msg = if msg.len() > 4000 { format!("{}… ({} Zeichen)", &msg[..floor_char(msg, 4000)], msg.len()) } else { msg.to_string() };
    let line = format!(
        "{{\"t\":{},\"n\":{},\"p\":{},\"c\":{},\"m\":{}}}\n",
        now_ms(),
        SEQ.fetch_add(1, Ordering::Relaxed),
        json_str(&process()),
        json_str(cat),
        json_str(&msg)
    );
    if f.write_all(line.as_bytes()).is_err() {
        *guard = None;
        return;
    }
    if f.metadata().map(|m| m.len() > MAX_LOG).unwrap_or(false) {
        *guard = None;
        let _ = fs::rename(&path, d.join("log.1.jsonl"));
    }
}

fn floor_char(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// `s` as a JSON string literal.
pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Stores a picture of the screen (JPEG) taken now. Old pictures go when there are too many.
pub fn frame(jpeg: &[u8]) {
    if !enabled() || jpeg.is_empty() {
        return;
    }
    let d = dir().join("frames");
    let _ = fs::create_dir_all(&d);
    let at = now_ms();
    if fs::write(d.join(format!("{at}.jpg")), jpeg).is_err() {
        return;
    }
    let mut all = frames(&d);
    let mut total: u64 = all.iter().map(|(_, _, n)| n).sum();
    while all.len() > MAX_FRAMES || (total > MAX_FRAME_BYTES && all.len() > 1) {
        let (_, p, n) = all.remove(0);
        let _ = fs::remove_file(p);
        total -= n;
    }
}

/// The pictures in `d`, oldest first: (ms, path, bytes).
fn frames(d: &Path) -> Vec<(u64, PathBuf, u64)> {
    let mut out: Vec<(u64, PathBuf, u64)> = fs::read_dir(d)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let ms = name.strip_suffix(".jpg")?.parse().ok()?;
                    Some((ms, e.path(), e.metadata().map(|m| m.len()).unwrap_or(0)))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|f| f.0);
    out
}

/// Packs the record into a zip at `out` (a folder: a file named after now goes in it) with the
/// viewer, plus `extra` files (name, contents: device facts, crash reports, the cloud's state …).
/// Returns the zip's path.
pub fn export(out: &Path, extra: &[(String, Vec<u8>)]) -> io::Result<PathBuf> {
    let d = dir();
    // Whatever this process still buffers is on disk (each line is written at once anyway).
    *LOG.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let path = if out.extension().is_some_and(|e| e == "zip") {
        out.to_path_buf()
    } else {
        fs::create_dir_all(out)?;
        out.join(format!("n0te-protokoll-{}.zip", crate::local_time(now_ms() / 1000).replace([' ', ':'], "-")))
    };
    let mut zip = Zip::new(File::create(&path)?);
    let mut log = Vec::new();
    for name in ["log.1.jsonl", "log.jsonl"] {
        if let Ok(b) = fs::read(d.join(name)) {
            log.extend_from_slice(&b);
        }
    }
    let frames = frames(&d.join("frames"));
    // The viewer reads its data from a script (browsers don't let a page opened from a file
    // read other files).
    let mut data = String::from("window.N0TE_EVENTS = [\n");
    for line in String::from_utf8_lossy(&log).lines().filter(|l| l.starts_with('{')) {
        data.push_str(line);
        data.push_str(",\n");
    }
    data.push_str("];\nwindow.N0TE_FRAMES = [");
    data.push_str(&frames.iter().map(|(ms, _, _)| ms.to_string()).collect::<Vec<_>>().join(","));
    data.push_str("];\n");
    zip.add("LIESMICH.txt", README.as_bytes())?;
    zip.add("index.html", VIEWER.as_bytes())?;
    zip.add("data.js", data.as_bytes())?;
    zip.add("log.jsonl", &log)?;
    for (ms, p, _) in &frames {
        if let Ok(b) = fs::read(p) {
            zip.add(&format!("frames/{ms}.jpg"), &b)?;
        }
    }
    for (name, bytes) in extra {
        zip.add(name, bytes)?;
    }
    zip.finish()?;
    Ok(path)
}

/// What the record holds now: (events, pictures, bytes on disk).
pub fn summary() -> (usize, usize, u64) {
    let d = dir();
    let mut events = 0;
    let mut bytes = 0;
    for name in ["log.jsonl", "log.1.jsonl"] {
        if let Ok(b) = fs::read(d.join(name)) {
            events += b.iter().filter(|&&c| c == b'\n').count();
            bytes += b.len() as u64;
        }
    }
    let f = frames(&d.join("frames"));
    bytes += f.iter().map(|x| x.2).sum::<u64>();
    (events, f.len(), bytes)
}

const README: &str = "n0te – Protokoll aus dem Testmodus / test mode record\n\n\
index.html öffnen: die Bildschirmbilder mit allem, was dabei passiert ist, auf einer Zeitleiste\n\
(Leertaste spielt ab, Pfeiltasten springen). log.jsonl: die Ereignisse als Text.\n\n\
Open index.html: the screen pictures with everything that happened, on one timeline (space plays,\n\
arrow keys step). log.jsonl: the events as text.\n";

const VIEWER: &str = include_str!("diag_viewer.html");

/// A zip writer that stores files as they are (the pictures are JPEGs already, the rest is
/// small): no compression library needed.
struct Zip<W: Write> {
    out: W,
    offset: u64,
    central: Vec<u8>,
    count: u16,
}

impl<W: Write> Zip<W> {
    fn new(out: W) -> Self {
        Zip { out, offset: 0, central: Vec::new(), count: 0 }
    }

    fn add(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let crc = crc32(data);
        let size = u32::try_from(data.len()).map_err(|_| io::Error::other("file too big for zip"))?;
        let name_b = name.as_bytes();
        let (time, date) = (0u16, (2026 - 1980) << 9 | 1 << 5 | 1);
        let mut local = Vec::with_capacity(30 + name_b.len());
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes()); // version needed
        local.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
        local.extend_from_slice(&0u16.to_le_bytes()); // stored
        local.extend_from_slice(&time.to_le_bytes());
        local.extend_from_slice(&(date as u16).to_le_bytes());
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(name_b);
        self.out.write_all(&local)?;
        self.out.write_all(data)?;

        let c = &mut self.central;
        c.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&0x0800u16.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        c.extend_from_slice(&time.to_le_bytes());
        c.extend_from_slice(&(date as u16).to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&size.to_le_bytes());
        c.extend_from_slice(&size.to_le_bytes());
        c.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        c.extend_from_slice(&[0u8; 8]); // extra, comment, disk, internal attributes
        c.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        c.extend_from_slice(&u32::try_from(self.offset).map_err(|_| io::Error::other("zip too big"))?.to_le_bytes());
        c.extend_from_slice(name_b);
        self.offset += local.len() as u64 + data.len() as u64;
        self.count = self.count.checked_add(1).ok_or_else(|| io::Error::other("too many files for zip"))?;
        Ok(())
    }

    fn finish(mut self) -> io::Result<()> {
        let start = u32::try_from(self.offset).map_err(|_| io::Error::other("zip too big"))?;
        self.out.write_all(&self.central)?;
        let mut end = Vec::with_capacity(22);
        end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        end.extend_from_slice(&[0u8; 4]);
        end.extend_from_slice(&self.count.to_le_bytes());
        end.extend_from_slice(&self.count.to_le_bytes());
        end.extend_from_slice(&(self.central.len() as u32).to_le_bytes());
        end.extend_from_slice(&start.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes());
        self.out.write_all(&end)?;
        self.out.flush()
    }
}

/// CRC-32 (IEEE), as zip wants it.
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *e = c;
        }
        t
    });
    let mut c = !0u32;
    for &b in data {
        c = t[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test: the switch and the folder are process-wide.
    #[test]
    fn records_only_while_on_and_exports_a_zip_with_the_viewer() {
        let d = std::env::temp_dir().join(format!("n0te-diag-{}-{}", std::process::id(), now_ms()));
        init(Some(d.clone()), "test");
        log("ui", "before");
        assert!(!d.join("log.jsonl").exists(), "nothing recorded while off");

        set_enabled(true).unwrap();
        assert!(enabled());
        log("ui", "Klick \"Sichern\"\nzweite Zeile");
        error("cloud", "kaputt");
        frame(b"\xFF\xD8fakejpeg");
        let (events, pics, _) = summary();
        assert!(events >= 3, "{events}");
        assert_eq!(pics, 1);

        let zip = export(&d.join("out"), &[("info.txt".into(), b"Pixel".to_vec())]).unwrap();
        let bytes = fs::read(&zip).unwrap();
        assert_eq!(&bytes[..4], b"PK\x03\x04");
        let text = String::from_utf8_lossy(&bytes);
        for name in ["index.html", "data.js", "log.jsonl", "LIESMICH.txt", "info.txt", "frames/"] {
            assert!(text.contains(name), "zip lacks {name}");
        }
        assert!(text.contains("window.N0TE_EVENTS"));
        assert!(text.contains("\\\"Sichern\\\"\\nzweite"), "messages are escaped JSON");
        assert!(text.contains("error:cloud"));
        // The central directory lists every entry with its CRC.
        assert_eq!(bytes.windows(4).filter(|w| *w == b"PK\x01\x02").count(), 6, "README, viewer, data, log, one picture, info");

        set_enabled(false).unwrap();
        assert!(!enabled());
        let before = fs::metadata(d.join("log.jsonl")).unwrap().len();
        log("ui", "after");
        assert_eq!(fs::metadata(d.join("log.jsonl")).unwrap().len(), before, "off again: nothing more");
        set_enabled(true).unwrap();
        assert!(summary().0 <= 2, "turning it on again starts a fresh record");
        set_enabled(false).unwrap();

        // A time limit: it says when it ends, on again (another process asking) keeps it, and
        // once past it is off for everyone, with a note told once.
        set_enabled_for(true, 30).unwrap();
        let (start, end) = times().unwrap();
        assert!(end >= start + 30 * 60_000 - 1000 && end <= now_ms() + 30 * 60_000, "{start} {end}");
        set_enabled(true).unwrap();
        assert_eq!(times().unwrap().1, end, "the limit stays");
        assert_eq!(take_expired(), None);
        fs::write(d.join("on"), format!("{start} {}", now_ms() - 1)).unwrap();
        CHECKED.store(0, Ordering::Relaxed);
        assert!(!enabled(), "past its time: off");
        assert!(!d.join("on").exists());
        assert!(take_expired().is_some());
        assert_eq!(take_expired(), None, "told once");
        // The switch as older versions write it: on, without a limit.
        fs::write(d.join("on"), now_ms().to_string()).unwrap();
        CHECKED.store(0, Ordering::Relaxed);
        assert!(enabled());
        assert_eq!(times().unwrap().1, 0);
        set_enabled(false).unwrap();
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn crc32_matches_the_standard() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }
}
