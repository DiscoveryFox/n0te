//! "Video herunterladen" (pkg2 D; 0.52.0 in the background) with a FAKE yt-dlp (a small shell
//! script that prints canned JSON and progress lines and writes a tiny file): nothing is
//! downloaded, no network. The whole flow in the app (the small menu: notice, quality, "Laden";
//! asking and the download in the background; the ring and its list; what is kept beside the
//! file), an address with several videos, stopping, a failure that asks for a newer yt-dlp, the
//! tools from a server on 127.0.0.1 (checksums checked, a wrong one refused). The system's
//! notifications stay off in tests.
#![cfg(unix)]

mod harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use harness::Harness;
use iced::Size;
use n0te_core::ytdlp::{self, Merge, Programs};
use n0te_desktop::App;
use n0te_desktop::app::Message;
use n0te_desktop::ytdlp::{Msg, Phase, Start, job, tools};

/// One library (and tools / incoming folders) for the whole test binary: the paths come from
/// the environment, which is the process's.
fn env() -> &'static PathBuf {
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("n0te-videodl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let fake = write_fake(&root);
        // SAFETY: set once, before any test thread reads them (the OnceLock runs first).
        unsafe {
            std::env::set_var("N0TE_LIBRARY", root.join("library"));
            std::env::set_var("N0TE_YTDLP", &fake);
            std::env::set_var("FAKE_DIR", &root);
        }
        root
    })
}

/// The canned JSON: a one-file 360p (18), a 720p picture (136) with its sound (140).
const INFO: &str = r#"{"_type":"video","id":"vid1","title":"Vorlesung 3: Analysis","webpage_url":"https://www.youtube.com/watch?v=vid1","extractor_key":"Youtube","uploader":"Uni","duration":2,"language":"de",
"formats":[{"format_id":"18","ext":"mp4","vcodec":"avc1.42001E","acodec":"mp4a.40.2","height":360,"filesize":50000,"protocol":"https"},
{"format_id":"136","ext":"mp4","vcodec":"avc1.4d401f","acodec":"none","height":720,"filesize":90000,"protocol":"https"},
{"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","filesize":10000,"protocol":"https"}],
"subtitles":{"de":[]},"chapters":[{"start_time":0,"end_time":1,"title":"Anfang"}],"_version":{"version":"2026.12.12"}}"#;

fn write_fake(root: &Path) -> PathBuf {
    std::fs::write(root.join("info.json"), INFO).unwrap();
    let script = r#"#!/bin/sh
# A fake yt-dlp for n0te's tests: canned answers, no network.
mode=""; dir=""; prev=""; url=""
for a in "$@"; do
  case "$a" in --dump-single-json) mode=info ;; --load-info-json) mode=dl ;; esac
  [ "$prev" = "-P" ] && dir="$a"
  prev="$a"; url="$a"
done
# (Run in the job's folder: what it was given stays there.)
echo "$@" > last-args
if [ "$mode" = info ]; then
  case "$url" in
    *fail*) echo "ERROR: [youtube] vid1: Unable to extract nsig; please report this issue on https://github.com/yt-dlp/yt-dlp/issues?q= , filling out the appropriate issue template. Confirm you are on the latest version using yt-dlp -U" >&2; exit 1 ;;
    *private*) echo "ERROR: [youtube] vid1: Private video. Sign in if you've been granted access to this video" >&2; exit 1 ;;
    *several*) echo '{"_type":"playlist","id":"p","title":"Kurs","webpage_url":"https://schule.example/several","entries":[{"_type":"url","url":"https://www.youtube.com/watch?v=vid1","title":"Teil 1","duration":2},{"_type":"url","url":"https://www.youtube.com/watch?v=vid2","title":"Teil 2"},{"_type":"url","url":"https://www.youtube.com/watch?v=vid3","title":""}]}'; exit 0 ;;
    *onlyone*) echo '{"_type":"playlist","id":"p","entries":[{"_type":"url","url":"https://www.youtube.com/watch?v=vid1","title":"Der eine"}]}'; exit 0 ;;
  esac
  cat "$FAKE_DIR/info.json"; exit 0
fi
printf 'n0te-progress {"status": "downloading", "downloaded_bytes": 25000, "total_bytes": 50000, "filename": "%s/video.mp4", "speed": 1000000, "eta": 1}\n' "$dir"
[ -f "$dir/slow" ] && sleep 30
printf '\000\000\000\030ftypisom\000\000\000\000isommp41' > "$dir/video.mp4"
head -c 2000 /dev/zero >> "$dir/video.mp4"
printf 'WEBVTT\n\n00:00.000 --> 00:01.000\nHallo\n' > "$dir/video.de.vtt"
printf 'n0te-progress {"status": "finished", "downloaded_bytes": 50000, "total_bytes": 50000, "filename": "%s/video.mp4"}\n' "$dir"
echo "[Merger] Merging formats into \"$dir/video.mp4\""
exit 0
"#;
    let path = root.join("fake-yt-dlp");
    std::fs::write(&path, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// The app's tests one at a time: they share the folder downloads wait in (one looks for
/// leftovers there).
static APP: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn id(what: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("n0te-video-{what}"))
}

/// The ring (in the notebook's bar) opened: its list.
fn open_list(h: &mut Harness) {
    h.events(&[]);
    let ring = h.bounds_of(id("ring")).expect("the downloads' ring");
    h.click(ring.center());
    assert!(h.app.videodl.list.is_some(), "the list at the ring");
    assert!(!h.app.videodl.unseen, "looked at");
    h.events(&[]);
}

#[test]
fn the_whole_download_with_a_fake_yt_dlp() {
    let _one = APP.lock().unwrap_or_else(|p| p.into_inner());
    let root = env().clone();
    let lib = root.join("library");
    std::fs::create_dir_all(&lib).unwrap();
    let mut h = Harness::new(App::new(&lib), "tiny-skia", Size::new(1400.0, 900.0), 1.0).expect("tiny-skia renderer");
    assert!(!n0te_desktop::notify::enabled(), "no system notifications from tests");
    // Not a web page: refused, no menu.
    h.message(Message::VideoDl(Msg::Open("file:///etc/passwd".into(), "x".into())));
    assert!(h.app.videodl.start.is_none());
    // A small menu at once (no dialog, no waiting): the notice first (once per device).
    h.message(Message::VideoDl(Msg::Open("https://www.youtube.com/watch?v=vid1".into(), "Vorlesung – YouTube".into())));
    assert!(h.app.videodl.start.is_some());
    h.events(&[]);
    assert!(h.bounds_of(id("start")).is_none(), "the notice before anything else");
    let ok = h.bounds_of(id("understood")).expect("Verstanden");
    h.click(ok.center());
    assert!(h.app.settings.video_notice, "read once, kept");
    // Then the quality (the setting's chosen) and "Laden".
    h.events(&[]);
    let menu = h.app.videodl.start.as_ref().expect("the menu stays");
    assert_eq!(menu.quality, h.app.settings.video_quality);
    let p360 = h.bounds_of(id("quality-360")).expect("360p");
    h.click(p360.center());
    let start = h.bounds_of(id("start")).expect("Laden");
    assert!(start.width <= 264.0, "inside the small menu");
    h.click(start.center());
    // Asked, chosen and downloaded in the background: the menu closed at once.
    assert!(h.app.videodl.start.is_none(), "the menu closed");
    let job = h.app.videodl.jobs.first().expect("a download");
    let Some(Ok(f)) = &job.result else { panic!("not done: {:?} {:?}", job.phase, job.result.as_ref().map(|r| r.as_ref().err())) };
    assert!(h.app.videodl.unseen, "the ring shows it ended");
    assert_eq!(f.file.file_name().unwrap().to_string_lossy(), "Vorlesung 3 Analysis.mp4", "named after its title, safely");
    assert!(f.file.is_file());
    assert!(f.dir.join(ytdlp::INFO_FILE).is_file(), "yt-dlp's answer kept in the job's folder");
    let meta = ytdlp::Downloaded::from_json(&std::fs::read_to_string(f.dir.join(ytdlp::META_FILE)).unwrap()).unwrap();
    assert_eq!((meta.id.as_str(), meta.page.as_str(), meta.chapters.len(), meta.subtitles.len(), meta.quality), ("vid1", "https://www.youtube.com/watch?v=vid1", 1, 1, ytdlp::Quality::P360));
    assert!(f.dir.starts_with(job::incoming()));
    let args = std::fs::read_to_string(f.dir.join("last-args")).unwrap();
    assert!(args.contains("--load-info-json") && args.contains("-f 18") && args.contains("--sub-langs de"), "{args}");
    assert!(job::waiting().iter().any(|w| w.file == f.file), "the finished download waits for its notebook");
    assert!(h.app.settings.web_downloads.iter().any(|d| d.path == f.file.to_string_lossy()), "listed in ⋮ › Downloads");
    let note = n0te_desktop::ytdlp::note_of(job);
    assert!(note.last && note.summary == "Video geladen" && note.body.starts_with("Vorlesung 3"), "{note:?}");
    let (job_id, file, dir) = (job.id, f.file.clone(), f.dir.clone());
    // No notebook open: the ring in the library's bar; its list has nothing to put it into.
    open_list(&mut h);
    assert!(h.bounds_of(id(&format!("show-{job_id}"))).is_some(), "Im Ordner zeigen");
    assert!(h.bounds_of(id(&format!("attach-{job_id}"))).is_none());
    h.message(Message::VideoDl(Msg::List(None)));
    // A notebook open, with the page's video already in it (from the browser): "In dieses
    // Notizbuch" gives that video the file, its chapters and transcript.
    let nb = {
        let lib = n0te_core::store::Library::open(&lib).unwrap();
        let nb = lib.create_notebook("Analysis").unwrap();
        nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Lines)).unwrap();
        nb.add_video("https://www.youtube.com/watch?v=vid1", "", 0.0).unwrap();
        lib.save_notebook(&nb).unwrap();
        nb.id()
    };
    h.message(Message::Open(nb.clone()));
    // The ring in the notebook's bar (no web page shows): its list.
    open_list(&mut h);
    let attach = h.bounds_of(id(&format!("attach-{job_id}"))).expect("In dieses Notizbuch");
    h.click(attach.center());
    let j = h.app.videodl.jobs.iter().find(|j| j.id == job_id).unwrap();
    let (anb, vid) = j.attached.clone().expect("attached");
    assert_eq!(anb, nb);
    let book = n0te_core::store::Library::open(&lib).unwrap().load_notebook(&nb).unwrap();
    assert_eq!(book.videos().len(), 1, "the video it had, not a second one");
    let v = book.video(&vid).unwrap();
    let vf = v.file.clone().expect("the file");
    assert_eq!((vf.name.as_str(), vf.mime.as_str()), ("Vorlesung 3 Analysis.mp4", "video/mp4"));
    assert!(n0te_core::store::Library::open(&lib).unwrap().blob_path(&vf.blob).unwrap().is_file());
    assert_eq!((v.chapters.len(), v.transcript_lang.as_str(), v.duration), (1, "de", 2.0));
    assert!(!v.keep, "synced only when chosen");
    assert!(!file.exists() && !dir.exists(), "the download's folder goes (the library has it)");
    assert!(!h.app.settings.web_downloads.iter().any(|d| d.path == file.to_string_lossy()));
    h.events(&[]);
    assert!(h.bounds_of(id(&format!("player-{job_id}"))).is_some() && h.bounds_of(id(&format!("page-{job_id}"))).is_some(), "Im Mini-Player, Als Video-Seite");
    let close = h.bounds_of(id(&format!("dismiss-{job_id}"))).expect("its ✕");
    h.click(close.center());
    assert!(h.app.videodl.jobs.is_empty());
    assert!(h.app.videodl.list.is_none(), "nothing left: the list closed");
    h.events(&[]);
    assert!(h.bounds_of(id("ring")).is_none(), "no ring without downloads");
    // A failure that asks for a newer yt-dlp: tried once more after updating (here the update
    // can't reach GitHub-the-fake: the error is said).
    h.app.offline = true;
    h.message(Message::VideoDl(Msg::Open("https://www.youtube.com/watch?v=fail".into(), "x".into())));
    h.message(Message::VideoDl(Msg::Start));
    let j = h.app.videodl.jobs.first().expect("the download");
    match &j.result {
        Some(Err(e)) => assert!(e.contains("Unable to extract nsig") && !e.contains("please report"), "{e}"),
        other => panic!("expected the error, got {:?} {:?}", j.phase, other.as_ref().map(|r| r.is_ok())),
    }
    // Its list says why, with "Nochmal" (which fails the same way here).
    let fid = j.id;
    open_list(&mut h);
    let again = h.bounds_of(id(&format!("again-{fid}"))).expect("Nochmal");
    h.click(again.center());
    assert!(matches!(h.app.videodl.jobs.first().map(|j| &j.result), Some(Some(Err(_)))));
    h.message(Message::VideoDl(Msg::Dismiss(fid)));
    assert!(h.app.videodl.jobs.is_empty());
    // Nothing of the failed asks is left behind.
    let left: Vec<_> = std::fs::read_dir(job::incoming()).unwrap().flatten().filter(|e| !e.path().join(ytdlp::META_FILE).exists()).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn several_videos_are_offered_and_each_one_picked_downloads_by_itself() {
    let _one = APP.lock().unwrap_or_else(|p| p.into_inner());
    let root = env().clone();
    let lib = root.join("library-several");
    std::fs::create_dir_all(&lib).unwrap();
    let nb = {
        let lib = n0te_core::store::Library::open(&lib).unwrap();
        let nb = lib.create_notebook("Kurs").unwrap();
        nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Lines)).unwrap();
        lib.save_notebook(&nb).unwrap();
        nb.id()
    };
    let mut h = Harness::new(App::new(&lib), "tiny-skia", Size::new(1400.0, 900.0), 1.0).expect("tiny-skia renderer");
    h.app.settings.video_notice = true;
    h.message(Message::Open(nb));
    // An address with several videos (a playlist, a page with many): the download waits for a pick.
    h.message(Message::VideoDl(Msg::Open("https://schule.example/several".into(), "Kurs".into())));
    h.message(Message::VideoDl(Msg::Start));
    let j = h.app.videodl.jobs.first().expect("a download");
    let several = j.id;
    let Phase::Several { entries, picked } = &j.phase else { panic!("{:?}", j.phase) };
    assert_eq!(entries.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Teil 1", "Teil 2", ""]);
    assert_eq!(picked, &[true, false, false], "the first ticked");
    assert!(!j.running() && h.app.videodl.unseen);
    assert_eq!(n0te_desktop::ytdlp::note_of(j).summary, "Mehrere Videos gefunden");
    assert_eq!(n0te_desktop::ytdlp::ring_fraction(&h.app.videodl), None, "nothing runs");
    // Its list at the ring: the second ticked too, "Laden (2)": two downloads of their own.
    open_list(&mut h);
    let second = h.bounds_of(id(&format!("entry-{several}-1"))).expect("Teil 2");
    h.click(second.center());
    h.events(&[]);
    let load = h.bounds_of(id(&format!("entries-{several}"))).expect("Laden (2)");
    h.click(load.center());
    let urls: Vec<&str> = h.app.videodl.jobs.iter().map(|j| j.url.as_str()).collect();
    assert_eq!(urls, ["https://www.youtube.com/watch?v=vid1", "https://www.youtube.com/watch?v=vid2"], "the list's download is gone");
    assert!(h.app.videodl.jobs.iter().all(|j| matches!(j.result, Some(Ok(_)))), "both done");
    for j in h.app.videodl.jobs.iter().map(|j| j.id).collect::<Vec<_>>() {
        h.message(Message::VideoDl(Msg::Dismiss(j)));
    }
    // A list of one: just that one.
    h.message(Message::VideoDl(Msg::Open("https://schule.example/onlyone".into(), "Kurs".into())));
    h.message(Message::VideoDl(Msg::Start));
    let j = h.app.videodl.jobs.first().unwrap();
    assert_eq!(j.url, "https://www.youtube.com/watch?v=vid1");
    assert!(matches!(j.result, Some(Ok(_))));
    let one = j.id;
    h.message(Message::VideoDl(Msg::Dismiss(one)));
    // The browser's page with several videos: the small menu ticks them (the playing one
    // first); each ticked one is a download of its own.
    let page = "https://schule.example/kurs";
    let js = r#"{"v":[{"k":"embed","url":"https://www.youtube.com/embed/vid1aaaaaaa","w":560,"h":315,"y":10,"t":"Erklärvideo"},
        {"k":"embed","url":"https://www.youtube.com/embed/vid2bbbbbbb","w":560,"h":315,"y":400,"t":""},
        {"k":"own","i":0,"src":"blob:https://schule.example/x","d":61,"w":640,"h":360,"y":900,"p":true}]}"#;
    let videos = n0te_core::video::player::parse_page_videos(js, page);
    assert_eq!(videos.len(), 3);
    h.app.videodl.start = Some(Start { at: iced::Rectangle::new(iced::Point::new(1000.0, 60.0), Size::new(38.0, 38.0)), url: page.into(), title: "Kurs".into(), videos, picked: vec![false, false, true], quality: ytdlp::Quality::P360, target: None });
    h.events(&[]);
    assert!(h.bounds_of(id("pick-2")).is_some() && h.bounds_of(id("quality-best")).is_some());
    let first = h.bounds_of(id("pick-0")).expect("Erklärvideo");
    h.click(first.center());
    let chosen = h.app.videodl.start.as_ref().unwrap().chosen();
    assert_eq!(chosen, vec![("https://www.youtube.com/watch?v=vid1aaaaaaa".to_string(), "Erklärvideo".to_string()), (page.to_string(), "Kurs · Video 3".to_string())]);
    h.events(&[]);
    let start = h.bounds_of(id("start")).expect("Laden (2)");
    h.click(start.center());
    assert!(h.app.videodl.start.is_none());
    assert_eq!(h.app.videodl.jobs.len(), 2);
    assert!(h.app.videodl.jobs.iter().all(|j| j.quality == ytdlp::Quality::P360 && matches!(j.result, Some(Ok(_)))));
    for j in h.app.videodl.jobs.iter().map(|j| j.id).collect::<Vec<_>>() {
        h.message(Message::VideoDl(Msg::Dismiss(j)));
    }
    // Stopped while it waits for a pick: gone, nothing left behind.
    h.message(Message::VideoDl(Msg::Open("https://schule.example/several".into(), "Kurs".into())));
    h.message(Message::VideoDl(Msg::Start));
    let sid = h.app.videodl.jobs[0].id;
    h.message(Message::VideoDl(Msg::Stop(sid)));
    assert!(h.app.videodl.jobs.is_empty());
}

#[test]
fn stopping_ends_yt_dlp_quickly_and_errors_say_whether_an_update_helps() {
    let root = env().clone();
    let run = job::Run { ytdlp: root.join("fake-yt-dlp"), programs: Programs::default(), merge: Merge::Ffmpeg };
    let stop = Arc::new(AtomicBool::new(false));
    // A folder of its own (not in incoming: the other test looks there).
    let dir = root.join("job-stop");
    std::fs::create_dir_all(&dir).unwrap();
    match job::ask(&run, "https://www.youtube.com/watch?v=fail", &dir, &stop) {
        Err(job::Fail::Tool { update, .. }) => assert!(update),
        other => panic!("{other:?}"),
    }
    match job::ask(&run, "https://www.youtube.com/watch?v=private", &dir, &stop) {
        Err(job::Fail::Tool { update, message }) => assert!(!update && message.starts_with("Private video"), "{message}"),
        other => panic!("{other:?}"),
    }
    let info = job::ask(&run, "https://www.youtube.com/watch?v=vid1", &dir, &stop).unwrap();
    let choice = ytdlp::choices(&info, Merge::Ffmpeg).into_iter().next().unwrap();
    // A slow download, stopped after its first progress line.
    std::fs::write(dir.join("slow"), "").unwrap();
    let t = Instant::now();
    let (s2, d2) = (stop.clone(), dir.clone());
    let worker = std::thread::spawn(move || {
        let mut seen = 0;
        let r = job::download(&run, "https://www.youtube.com/watch?v=vid1", &d2, &info, &choice, &[], &mut |p| seen = (p.fraction() * 100.0) as u32, &s2);
        (r, seen)
    });
    std::thread::sleep(Duration::from_millis(700));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let (r, seen) = worker.join().unwrap();
    assert_eq!(r, Err(job::Fail::Stopped));
    assert_eq!(seen, 50, "the progress line came through");
    assert!(t.elapsed() < Duration::from_secs(10), "stopped quickly, not after the fake's 30 s");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Serves the tools like GitHub: `/releases/latest` → its tag, the checksums, the files.
fn serve(files: Vec<(String, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let b2 = base.clone();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let Ok(mut s) = s else { continue };
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
            if path == "/releases/latest" {
                let _ = write!(s, "HTTP/1.1 302 Found\r\nLocation: {b2}/releases/tag/2026.12.12\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                continue;
            }
            match files.iter().find(|(p, _)| *p == path) {
                Some((_, body)) => {
                    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = s.write_all(body);
                }
                None => {
                    let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            }
        }
    });
    base
}

#[test]
fn tools_come_checked_and_a_wrong_checksum_is_refused() {
    let root = env().clone();
    let Some(asset) = ytdlp::ytdlp_asset("linux", std::env::consts::ARCH) else { return };
    let program = b"#!/bin/sh\necho fake\n".to_vec();
    let qjs = b"qjs".to_vec();
    let sums = format!("{}  {asset}\n{}  other\n", ytdlp::sha256_hex(&program), ytdlp::sha256_hex(b"x"));
    let base = serve(vec![
        ("/releases/download/2026.12.12/SHA2-256SUMS".into(), sums.into_bytes()),
        (format!("/releases/download/2026.12.12/{asset}"), program.clone()),
        ("/qjs".into(), qjs.clone()),
    ]);
    let dir = root.join("tools-test");
    let src = tools::Source { releases: format!("{base}/releases"), qjs: Some((format!("{base}/qjs"), ytdlp::sha256_hex(&qjs), "0.18.0".into())), ffmpeg: format!("{base}/ffmpeg") };
    let never = AtomicBool::new(false);
    assert_eq!(tools::install_ytdlp(&dir, &src, 1000, &|_, _, _| {}, &never).unwrap(), "2026.12.12");
    tools::install_qjs(&dir, &src, &|_, _, _| {}, &never).unwrap();
    let st = tools::status_in(&dir);
    assert_eq!((st.ytdlp.as_deref(), st.qjs.as_deref(), st.checked), (Some("2026.12.12"), Some("0.18.0"), 1000));
    assert!(st.ready());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(dir.join(asset)).unwrap().permissions().mode() & 0o111, 0o111, "executable");
    // The same version again: nothing downloaded, only the check noted.
    assert_eq!(tools::install_ytdlp(&dir, &src, 2000, &|_, _, _| {}, &never).unwrap(), "2026.12.12");
    assert_eq!(tools::status_in(&dir).checked, 2000);
    // A file that isn't the one the list names: refused, nothing stays.
    let bad = tools::Source { qjs: Some((format!("{base}/qjs"), ytdlp::sha256_hex(b"other"), "0.19.0".into())), ..src.clone() };
    let e = tools::install_qjs(&dir, &bad, &|_, _, _| {}, &never).unwrap_err();
    assert!(e.contains("Prüfsumme"), "{e}");
    assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.file_name().to_string_lossy().ends_with(".part")));
    // FFmpeg's list without the archive: refused before anything is downloaded.
    assert!(tools::install_ffmpeg(&dir, &src, &|_, _, _| {}, &never).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The app in a test saves its settings (this one wrote them into the person's own file once),
/// but never outside the tests' folder; the same for everything else n0te keeps.
#[test]
fn a_test_never_touches_the_persons_own_n0te() {
    env();
    let lib = std::env::temp_dir().join(format!("n0te-videodl-apart-{}", std::process::id()));
    let mut h = Harness::new(App::new(&lib), "tiny-skia", Size::new(1000.0, 700.0), 1.0).expect("tiny-skia renderer");
    h.message(Message::VideoDl(Msg::Quality(ytdlp::Quality::P720)));
    let own = std::env::temp_dir().join(format!("n0te-tests-{}", std::process::id()));
    let file = n0te_desktop::settings::path();
    assert!(file.starts_with(&own), "{}", file.display());
    assert!(file.is_file(), "saved there");
    use n0te_platform::paths;
    for p in [paths::config_dir(), paths::cache_dir(), paths::runtime_dir(), paths::models_dir(), paths::downloads().unwrap(), paths::documents().unwrap(), paths::desktop().unwrap()] {
        assert!(p.starts_with(std::env::temp_dir()), "{}", p.display());
    }
    assert!(paths::library_root().starts_with(std::env::temp_dir()));
}
