//! Handwriting → text, so written notes can be searched (like the Android app's Handwriting.kt,
//! which uses ML Kit). On Windows the system's offline ink recognizer reads the lines
//! (Windows.UI.Input.Inking; it needs the handwriting feature of a language, which Windows
//! installs with the language's "Handwriting" option). On the iPad Vision reads a picture of
//! each line ([`render_line`], `crate::ios::vision`). Lines are found and named with
//! [`n0te_core::inklines`], the same as on Android, and stored in the sheet's index, which
//! syncs: a line read on any device is searchable on all of them and never read twice.
//!
//! The work is split so the reading can run on a worker thread: [`prepare`] copies what is
//! needed from the sheet (UI thread), [`read`] recognizes (worker), the result goes back into
//! the sheet with `Sheet::set_index` (UI thread).

use std::collections::{HashMap, HashSet};

use n0te_core::ink::{InkPoint, KIND_MARKER};
use n0te_core::inklines::{self, Box as LineBox};
use n0te_core::sheet::{IndexLine, Sheet};

/// What the reader needs from one sheet.
pub struct Input {
    /// Lines not read yet: (key, strokes left to right with their points, box).
    fresh: Vec<(String, Vec<(String, Vec<InkPoint>)>, [f32; 4])>,
    /// Keys stored for lines that are gone.
    pub drop: Vec<String>,
    /// The text of lines read before, by key, and the reading order (for the text before a line).
    known: HashMap<String, String>,
    order: Vec<String>,
}

impl Input {
    pub fn is_empty(&self) -> bool {
        self.fresh.is_empty() && self.drop.is_empty()
    }
}

/// Whether this system can read handwriting at all.
pub fn available() -> bool {
    #[cfg(windows)]
    {
        win::available()
    }
    #[cfg(target_os = "ios")]
    {
        true
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        false
    }
}

/// The last thing the app does, after everything is stored: ends the program in a way that
/// Windows' handwriting recognizer can't turn into a crash (see `win::end_program`). Returns
/// where there is nothing to take care of; `ok`: whether the program ends well.
pub fn end_program(ok: bool) {
    #[cfg(windows)]
    win::end_program(u32::from(!ok));
    #[cfg(not(windows))]
    let _ = ok;
}

/// The lines of `sheet` that changed since they were last read (None: nothing to do).
pub fn prepare(sheet: &Sheet) -> Option<Input> {
    let boxes: Vec<LineBox> = sheet
        .stroke_boxes()
        .into_iter()
        // Highlighter strokes say nothing.
        .filter(|(_, _, kind)| *kind != KIND_MARKER)
        .map(|(id, r, _)| LineBox::new(id, r.x0, r.y0, r.x1, r.y1))
        .collect();
    let lines = inklines::group(&boxes);
    let keyed: Vec<(String, &Vec<LineBox>)> = lines.iter().map(|l| (inklines::key(l), l)).collect();
    let stored: HashSet<String> = sheet.index_keys().into_iter().collect();
    let live: HashSet<&str> = keyed.iter().map(|(k, _)| k.as_str()).collect();
    let drop: Vec<String> = stored.iter().filter(|k| !live.contains(k.as_str())).cloned().collect();
    let known: HashMap<String, String> = sheet.index_lines().into_iter().map(|l| (l.key, l.text)).collect();
    let mut sorted: Vec<&(String, &Vec<LineBox>)> = keyed.iter().collect();
    let top = |l: &Vec<LineBox>| (l.iter().map(|b| b.y0).fold(f32::INFINITY, f32::min), l.iter().map(|b| b.x0).fold(f32::INFINITY, f32::min));
    sorted.sort_by(|a, b| {
        let (ay, ax) = top(a.1);
        let (by, bx) = top(b.1);
        ay.total_cmp(&by).then(ax.total_cmp(&bx))
    });
    let order: Vec<String> = sorted.iter().map(|(k, _)| k.clone()).collect();
    let mut fresh = Vec::new();
    for (k, line) in sorted {
        if stored.contains(k) {
            continue;
        }
        let mut l: Vec<&LineBox> = line.iter().collect();
        l.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        let strokes: Vec<(String, Vec<InkPoint>)> = l.iter().filter_map(|b| sheet.stroke(&b.id).ok().flatten().map(|s| (s.id, s.points))).collect();
        let r = [
            l.iter().map(|b| b.x0).fold(f32::INFINITY, f32::min),
            l.iter().map(|b| b.y0).fold(f32::INFINITY, f32::min),
            l.iter().map(|b| b.x1).fold(f32::NEG_INFINITY, f32::max),
            l.iter().map(|b| b.y1).fold(f32::NEG_INFINITY, f32::max),
        ];
        fresh.push((k.clone(), strokes, r));
    }
    let input = Input { fresh, drop, known, order };
    (!input.is_empty()).then_some(input)
}

/// Reads the fresh lines (worker thread): the lines to store and the keys to drop.
pub fn read(input: Input) -> (Vec<IndexLine>, Vec<String>) {
    let mut put = Vec::new();
    let mut before = String::new();
    let fresh: HashMap<&str, &(String, Vec<(String, Vec<InkPoint>)>, [f32; 4])> = input.fresh.iter().map(|f| (f.0.as_str(), f)).collect();
    for k in &input.order {
        let Some((key, strokes, r)) = fresh.get(k.as_str()) else {
            if let Some(t) = input.known.get(k) {
                before = t.clone();
            }
            continue;
        };
        let pts: Vec<&[InkPoint]> = strokes.iter().map(|(_, p)| p.as_slice()).collect();
        let read = recognize(&pts, &before);
        let Some(text) = read.first().cloned() else { continue };
        put.push(IndexLine { key: key.clone(), text: text.clone(), alts: read.into_iter().skip(1).take(2).collect(), strokes: strokes.iter().map(|(id, _)| id.clone()).collect(), x0: r[0], y0: r[1], x1: r[2], y1: r[3] });
        before = text;
    }
    (put, input.drop)
}

/// Up to three readings of one line of strokes (page points), best first: the system's
/// recognizer as the search uses it (the tour checks it on the iPad).
pub fn read_line(strokes: &[&[InkPoint]]) -> Vec<String> {
    recognize(strokes, "")
}

/// Up to three readings of one line of strokes, best first (empty: nothing read).
fn recognize(strokes: &[&[InkPoint]], before: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let _ = before;
        win::recognize(strokes).unwrap_or_default()
    }
    #[cfg(target_os = "ios")]
    {
        let _ = before;
        crate::ios::vision::recognize(strokes)
    }
    #[cfg(not(any(windows, target_os = "ios")))]
    {
        let _ = (strokes, before);
        Vec::new()
    }
}

/// How tall a line's letters are drawn for a reader of pictures (px) and the room around them.
const LINE_PX: f32 = 96.0;
const MARGIN_PX: f32 = 24.0;

/// One line of strokes (page points) drawn black on white for a recognizer that reads
/// pictures (iPad: Vision): scaled so the line is about [`LINE_PX`] tall (at most 6000 px
/// wide), round pen of a steady width. (width, height, RGBA bytes); None for no ink.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub fn render_line(strokes: &[&[InkPoint]]) -> Option<(u32, u32, Vec<u8>)> {
    let pts = strokes.iter().flat_map(|s| s.iter());
    let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for p in pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    if !x0.is_finite() || !y0.is_finite() {
        return None;
    }
    let (w_pt, h_pt) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let scale = (LINE_PX / h_pt).clamp(0.5, 12.0).min((6000.0 - 2.0 * MARGIN_PX) / w_pt);
    let w = (w_pt * scale + 2.0 * MARGIN_PX).ceil() as u32;
    let h = (h_pt * scale + 2.0 * MARGIN_PX).ceil() as u32;
    let mut pix = tiny_skia::Pixmap::new(w, h)?;
    pix.fill(tiny_skia::Color::WHITE);
    let mut paint = tiny_skia::Paint::default();
    paint.set_color(tiny_skia::Color::BLACK);
    paint.anti_alias = true;
    let stroke = tiny_skia::Stroke { width: (LINE_PX / 22.0).max(2.0), line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
    let at = |p: &InkPoint| ((p.x - x0) * scale + MARGIN_PX, (p.y - y0) * scale + MARGIN_PX);
    for s in strokes {
        let Some(first) = s.first() else { continue };
        let mut pb = tiny_skia::PathBuilder::new();
        let (fx, fy) = at(first);
        pb.move_to(fx, fy);
        if s.len() == 1 {
            // A dot (the i's).
            pb.line_to(fx + 0.5, fy);
        }
        for p in &s[1..] {
            let (x, y) = at(p);
            pb.line_to(x, y);
        }
        if let Some(path) = pb.finish() {
            pix.stroke_path(&path, &paint, &stroke, tiny_skia::Transform::identity(), None);
        }
    }
    Some((w, h, pix.take()))
}

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock, mpsc};

    use n0te_core::ink::InkPoint;
    use windows_collections::IIterable;
    use windows_numerics::Matrix3x2;
    use windows::Foundation::Point;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    use windows::UI::Input::Inking::{InkPoint as WinPoint, InkRecognitionTarget, InkRecognizerContainer, InkStrokeBuilder, InkStrokeContainer};

    /// One reading asked for: the strokes, and where its words go.
    struct Job {
        strokes: Vec<Vec<InkPoint>>,
        answer: mpsc::Sender<Vec<String>>,
    }

    /// Between two readings. Windows' recognizer isn't done when it has answered: a reading that
    /// follows at once crashes the program now and then (an access violation in its
    /// InkObjCore.dll, after some dozens of lines; 1200 readings in a row went through with this).
    const PAUSE: std::time::Duration = std::time::Duration::from_millis(50);

    /// Windows' recognizer is only ever used by one thread of its own (the indexers and "write to
    /// text" ask it), which keeps one reader, one reading after the other with [`PAUSE`] between
    /// them, and ends before the program does (see [`end`]).
    enum Reader {
        NotStarted,
        Running(mpsc::Sender<Job>, std::thread::JoinHandle<()>),
        /// Ended with the program, or the thread could not be started.
        Gone,
    }

    static READER: Mutex<Reader> = Mutex::new(Reader::NotStarted);
    /// Whether Windows' recognizer was ever loaded into this program.
    static LOADED: AtomicBool = AtomicBool::new(false);

    /// How long [`end`] waits for a reading under way.
    const END_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn TerminateProcess(process: *mut std::ffi::c_void, code: u32) -> i32;
    }

    unsafe extern "C" {
        fn atexit(run: extern "C" fn()) -> i32;
    }

    fn reader() -> Option<mpsc::Sender<Job>> {
        let mut state = READER.lock().unwrap_or_else(|p| p.into_inner());
        if let Reader::NotStarted = *state {
            let (tx, rx) = mpsc::channel::<Job>();
            let thread = std::thread::Builder::new().name("n0te-ink".into()).spawn(move || run(rx));
            *state = match thread {
                Ok(t) => {
                    LOADED.store(true, Ordering::SeqCst);
                    // For a program that ends without [`end_program`] (the test programs, whose
                    // harness leaves by C's `exit`). SAFETY: the function lives as long as it.
                    unsafe { atexit(at_exit) };
                    Reader::Running(tx, t)
                }
                Err(_) => Reader::Gone,
            };
        }
        match &*state {
            Reader::Running(tx, _) => Some(tx.clone()),
            _ => None,
        }
    }

    fn run(jobs: mpsc::Receiver<Job>) {
        // An apartment of this thread's own, left again when the thread ends: COM then lets
        // go of what it loaded while the program is still whole. SAFETY: balanced below.
        let entered = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        read_jobs(jobs);
        if entered {
            // SAFETY: everything made on this thread was released in `read_jobs`.
            unsafe { RoUninitialize() };
        }
    }

    fn read_jobs(jobs: mpsc::Receiver<Job>) {
        let Ok(rec) = InkRecognizerContainer::new() else { return };
        if rec.GetRecognizers().and_then(|r| r.Size()).unwrap_or(0) == 0 {
            return;
        }
        for job in jobs {
            let strokes: Vec<&[InkPoint]> = job.strokes.iter().map(Vec::as_slice).collect();
            let _ = job.answer.send(read(&rec, &strokes).unwrap_or_default());
            if !strokes.is_empty() {
                std::thread::sleep(PAUSE);
            }
        }
        // (`rec` is released here, on the thread that made it.)
    }

    /// Ends the reader's thread, which releases Windows' recognizer; no reading after this.
    /// Whether the recognizer was ever loaded.
    fn end() -> bool {
        let state = std::mem::replace(&mut *READER.lock().unwrap_or_else(|p| p.into_inner()), Reader::Gone);
        if let Reader::Running(tx, thread) = state {
            // (The last sender: the thread's loop ends after the jobs already asked for.)
            drop(tx);
            let until = std::time::Instant::now() + END_WAIT;
            while !thread.is_finished() && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        LOADED.load(Ordering::SeqCst)
    }

    /// The program ends now, everything of it stored. Once Windows' recognizer was loaded it
    /// does not end the usual way: the recognizer brings threads of its own (onnxruntime), and
    /// what Windows runs to unload its libraries afterwards stopped programs with a fast fail
    /// (0xc0000409) now and then. So after the reader's thread has released the recognizer, the
    /// process is terminated, as browsers do. Skipped by that are only the libraries' unload
    /// routines and C's exit functions. Returns if the recognizer was never loaded.
    pub fn end_program(code: u32) {
        if end() {
            // SAFETY: ends this process; nothing of n0te's is left to be written.
            unsafe { TerminateProcess(GetCurrentProcess(), code) };
        }
    }

    /// Run by C's `exit`, which doesn't say with which code the program is leaving (a test
    /// program whose test failed comes here too): it only releases the recognizer, so the code
    /// stays what it was.
    extern "C" fn at_exit() {
        end();
    }

    pub fn available() -> bool {
        static AVAILABLE: OnceLock<bool> = OnceLock::new();
        // (Asked for on the reader's own thread too: an empty reading answers once it has a reader.)
        *AVAILABLE.get_or_init(|| recognize(&[]).is_some())
    }

    /// None: no recognizer on this system.
    pub fn recognize(strokes: &[&[InkPoint]]) -> Option<Vec<String>> {
        let (answer, got) = mpsc::channel();
        reader()?.send(Job { strokes: strokes.iter().map(|s| s.to_vec()).collect(), answer }).ok()?;
        got.recv().ok()
    }

    fn read(rec: &InkRecognizerContainer, strokes: &[&[InkPoint]]) -> windows::core::Result<Vec<String>> {
        if strokes.is_empty() {
            return Ok(Vec::new());
        }
        let builder = InkStrokeBuilder::new()?;
        let container = InkStrokeContainer::new()?;
        let identity = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };
        for s in strokes {
            // WinRT objects in a collection are nullable: Option<InkPoint>.
            let pts: Vec<Option<WinPoint>> = s.iter().filter_map(|p| WinPoint::CreateInkPoint(Point { X: p.x, Y: p.y }, p.pressure.clamp(0.05, 1.0)).ok()).map(Some).collect();
            if pts.len() < 2 {
                continue;
            }
            let it: IIterable<WinPoint> = pts.into();
            let stroke = builder.CreateStrokeFromInkPoints(&it, identity)?;
            container.AddStroke(&stroke)?;
        }
        // In the app's language (German unless English is set) where Windows has that reader.
        let want: &[&str] = if crate::i18n::lang() == crate::i18n::Lang::En { &["English", "Englisch"] } else { &["Deutsch", "German"] };
        if let Ok(all) = rec.GetRecognizers()
            && let Some(r) = all.into_iter().find(|r| r.Name().is_ok_and(|n| want.iter().any(|w| n.to_string().contains(w))))
        {
            let _ = rec.SetDefaultRecognizer(&r);
        }
        let results = rec.RecognizeAsync(&container, InkRecognitionTarget::All)?.join()?;
        // One result per word: the line is the words' best readings; the others vary the first word.
        let mut best = Vec::new();
        let mut alts: Vec<Vec<String>> = Vec::new();
        for r in &results {
            let c = r.GetTextCandidates()?;
            let words: Vec<String> = (0..c.Size()?).filter_map(|i| c.GetAt(i).ok()).map(|h| h.to_string()).collect();
            if let Some(w) = words.first() {
                best.push(w.clone());
            }
            alts.push(words);
        }
        if best.is_empty() {
            return Ok(Vec::new());
        }
        let line = best.join(" ");
        let mut out = vec![line];
        for i in 1..3 {
            if let Some(w) = alts.first().and_then(|a| a.get(i)) {
                let mut v = best.clone();
                v[0] = w.clone();
                out.push(v.join(" "));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use n0te_core::ink::Brush;

    fn word(sheet: &Sheet, x: f32, y: f32, letters: usize) {
        for i in 0..letters {
            let x0 = x + i as f32 * 9.0;
            let pts: Vec<InkPoint> = (0..8).map(|k| InkPoint { x: x0 + k as f32, y: y + if k % 2 == 0 { 0.0 } else { 11.0 }, pressure: 0.5, t_ms: k * 10 }).collect();
            sheet.add_stroke(Brush::default(), &pts).unwrap();
        }
    }

    #[test]
    fn a_line_is_drawn_black_on_white_at_reading_size() {
        let a: Vec<InkPoint> = (0..20).map(|k| InkPoint { x: 10.0 + k as f32, y: 100.0 + (k % 5) as f32 * 3.0, pressure: 0.5, t_ms: k * 10 }).collect();
        let dot = [InkPoint { x: 40.0, y: 98.0, pressure: 0.5, t_ms: 0 }];
        let (w, h, rgba) = render_line(&[&a, &dot]).expect("ink");
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        // 12 pt tall → about LINE_PX plus the margins; width in proportion.
        assert!((h as f32 - (LINE_PX + 2.0 * MARGIN_PX)).abs() < 3.0, "{h}");
        assert!(w > h, "a line is wider than tall: {w}×{h}");
        let dark = rgba.chunks(4).filter(|p| p[0] < 128).count();
        let white = rgba.chunks(4).filter(|p| p[0] == 255 && p[3] == 255).count();
        assert!(dark > 100 && white > dark, "{dark} dark, {white} white");
        assert!(render_line(&[]).is_none(), "nothing to draw");
        // Very long lines stay within what Vision takes.
        let long: Vec<InkPoint> = (0..2).map(|k| InkPoint { x: k as f32 * 5000.0, y: 0.0, pressure: 0.5, t_ms: 0 }).collect();
        let (w, _, _) = render_line(&[&long]).expect("ink");
        assert!(w <= 6001, "{w}");
    }

    /// `N0TE_LINE_DUMP=<file.png> cargo test … -- --ignored line_picture`: the picture a
    /// recognizer of pictures (Vision) gets for printed capitals.
    #[test]
    #[ignore]
    fn line_picture() {
        let line = |x0: f32, y0: f32, x1: f32, y1: f32| -> Vec<InkPoint> { (0..=20).map(|i| i as f32 / 20.0).map(|t| InkPoint { x: x0 + (x1 - x0) * t, y: y0 + (y1 - y0) * t, pressure: 0.6, t_ms: 0 }).collect() };
        let o: Vec<InkPoint> = (0..=40).map(|i| i as f32 / 40.0 * std::f32::consts::TAU).map(|a| InkPoint { x: 140.0 + 12.0 * a.sin(), y: 20.0 - 20.0 * a.cos(), pressure: 0.6, t_ms: 0 }).collect();
        let strokes = [line(0.0, 0.0, 0.0, 40.0), line(24.0, 0.0, 24.0, 40.0), line(0.0, 20.0, 24.0, 20.0), line(34.0, 40.0, 46.0, 0.0), line(46.0, 0.0, 58.0, 40.0), line(38.0, 26.0, 54.0, 26.0), line(68.0, 0.0, 68.0, 40.0), line(68.0, 40.0, 88.0, 40.0), line(98.0, 0.0, 98.0, 40.0), line(98.0, 40.0, 118.0, 40.0), o];
        let refs: Vec<&[InkPoint]> = strokes.iter().map(|s| s.as_slice()).collect();
        let (w, h, rgba) = render_line(&refs).expect("ink");
        if let Some(path) = std::env::var_os("N0TE_LINE_DUMP") {
            let file = std::fs::File::create(path).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
    }

    /// The indexer (one thread per reading) and "write to text" read line after line, also at the
    /// same time: Windows' recognizer crashed the program then (an access violation in
    /// InkObjCore.dll), within some dozens of readings.
    #[test]
    fn many_threads_read_handwriting_without_bringing_the_program_down() {
        let line: Vec<InkPoint> = (0..40).map(|k| InkPoint { x: 10.0 + k as f32 * 2.0, y: 100.0 + (k % 4) as f32 * 4.0, pressure: 0.5, t_ms: k * 10 }).collect();
        std::thread::scope(|scope| {
            for _ in 0..12 {
                scope.spawn(|| (0..20).for_each(|_| drop(read_line(&[&line]))));
            }
        });
    }

    /// A program that has read handwriting ends with the code it means to, the app's way
    /// ([`end_program`]) and a test program's (also a failing one). Windows' recognizer turned
    /// such endings into a fast fail now and then. Without a recognizer it holds by itself.
    #[cfg(windows)]
    #[test]
    fn a_program_that_read_handwriting_ends_with_its_own_code() {
        const WAY: &str = "N0TE_INK_END";
        let me = "tablet::recognize::tests::a_program_that_read_handwriting_ends_with_its_own_code";
        if let Ok(way) = std::env::var(WAY) {
            let line: Vec<InkPoint> = (0..40).map(|k| InkPoint { x: 10.0 + k as f32 * 2.0, y: 100.0 + (k % 4) as f32 * 4.0, pressure: 0.5, t_ms: k * 10 }).collect();
            read_line(&[&line]);
            match way.as_str() {
                "app ok" => end_program(true),
                "app failed" => {
                    end_program(false);
                    // (No recognizer: the app's main returns its error.)
                    std::process::exit(1);
                }
                "test failed" => panic!("on purpose"),
                _ => {}
            }
            return;
        }
        for (way, code) in [("app ok", 0), ("app failed", 1), ("test ok", 0), ("test failed", 101)] {
            for _ in 0..3 {
                let out = std::process::Command::new(std::env::current_exe().unwrap()).args([me, "--exact"]).env(WAY, way).output().unwrap();
                assert_eq!(out.status.code(), Some(code), "{way}: {}", String::from_utf8_lossy(&out.stderr));
            }
        }
    }

    #[test]
    fn lines_to_read_are_found_and_read_ones_are_skipped() {
        let sheet = Sheet::create(1).unwrap();
        word(&sheet, 10.0, 100.0, 5);
        word(&sheet, 10.0, 140.0, 4);
        let input = prepare(&sheet).expect("two lines to read");
        assert_eq!(input.fresh.len(), 2);
        assert!(input.fresh[0].2[1] < input.fresh[1].2[1], "top line first");
        // Pretend the first was read: it isn't offered again; a line whose strokes went is dropped.
        let first = &input.fresh[0];
        let line = IndexLine { key: first.0.clone(), text: "hallo".into(), alts: vec![], strokes: first.1.iter().map(|(id, _)| id.clone()).collect(), x0: 0.0, y0: 0.0, x1: 1.0, y1: 1.0 };
        sheet.set_index(&[line], &[]).unwrap();
        let again = prepare(&sheet).expect("one line left");
        assert_eq!(again.fresh.len(), 1);
        assert!(again.drop.is_empty());
        // What is read is the line left (Windows reads even these zigzags as something);
        // without a recognizer (Linux) nothing is read, nothing breaks.
        let left = again.fresh[0].0.clone();
        let (put, drop) = read(again);
        assert!(drop.is_empty());
        assert!(put.len() <= usize::from(available()), "{}", put.len());
        assert!(put.iter().all(|l| l.key == left && !l.text.is_empty() && !l.strokes.is_empty()), "only the line not read yet");
    }
}
