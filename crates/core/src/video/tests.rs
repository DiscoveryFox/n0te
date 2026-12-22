use super::*;
use crate::ink::{Brush, InkPoint};
use crate::notebook::{Background, SheetSpec};
use crate::sheet::Sheet;

#[test]
fn times_read_and_write_as_people_write_them() {
    assert_eq!(fmt_time(0.0), "0:00");
    assert_eq!(fmt_time(5.9), "0:05");
    assert_eq!(fmt_time(754.2), "12:34");
    assert_eq!(fmt_time(3723.0), "1:02:03");
    assert_eq!(fmt_time(f64::NAN), "0:00");
    assert_eq!(fmt_time(-3.0), "0:00");
    for (s, t) in [("12:34", 754.0), ("1:02:03", 3723.0), ("754", 754.0), ("754s", 754.0), ("12m34s", 754.0), ("1h2m3s", 3723.0), ("1.5", 1.5), ("0:05.5", 5.5), ("2m", 120.0)] {
        assert_eq!(parse_time(s), Some(t), "{s}");
    }
    for s in ["", "1:60", "a:b", "1::2", "1:2:3:4", "12x", "-5", "1h2x", "99999999", "1e9"] {
        assert_eq!(parse_time(s), None, "{s}");
    }
}

#[test]
fn youtube_addresses_become_one_and_take_a_time() {
    let id = "dQw4w9WgXcQ";
    for u in [
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtube.com/watch?feature=share&v=dQw4w9WgXcQ&t=42",
        "https://m.youtube.com/watch?v=dQw4w9WgXcQ#x",
        "https://youtu.be/dQw4w9WgXcQ?si=abc&t=10",
        "https://www.youtube.com/embed/dQw4w9WgXcQ?start=5",
        "https://www.youtube.com/shorts/dQw4w9WgXcQ",
        "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
        "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=x",
        "HTTPS://WWW.YOUTUBE.COM/live/dQw4w9WgXcQ",
    ] {
        assert_eq!(youtube_id(u).as_deref(), Some(id), "{u}");
        assert_eq!(canonical(u), format!("https://www.youtube.com/watch?v={id}"), "{u}");
    }
    for u in ["https://www.youtube.com/watch?v=short", "https://www.youtube.com/@channel", "https://notyoutube.com/watch?v=dQw4w9WgXcQ", "file:///watch?v=dQw4w9WgXcQ", "javascript:alert(1)"] {
        assert_eq!(youtube_id(u), None, "{u}");
    }
    assert_eq!(link_at("https://youtu.be/dQw4w9WgXcQ", 754.7), "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=754s");
    assert_eq!(link_at("https://youtu.be/dQw4w9WgXcQ", 0.0), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    assert_eq!(link_at("https://vimeo.com/12345", 61.0), "https://vimeo.com/12345#t=61s");
    assert_eq!(link_at("https://moodle.uni.test/mod/video/view.php?id=7&t=3#frag", 90.0), "https://moodle.uni.test/mod/video/view.php?id=7#t=90");
    assert_eq!(time_in_url("https://youtu.be/dQw4w9WgXcQ?t=1m2s"), Some(62.0));
    assert_eq!(time_in_url("https://www.youtube.com/embed/dQw4w9WgXcQ?start=5"), Some(5.0));
    assert_eq!(time_in_url("https://x.test/v.mp4#t=10,20"), Some(10.0));
    assert_eq!(time_in_url("https://x.test/v.mp4#t=npt:12"), Some(12.0));
    assert_eq!(time_in_url("https://x.test/v.mp4"), None);
    assert!(same_video("https://www.ardmediathek.de/video/abc?utm_source=x", "https://WWW.ardmediathek.de/video/abc#t=4"));
    assert!(!same_video("https://x.test/a", "https://x.test/b"));
    assert!(!same_video("", ""));
    assert_eq!(canonical("ftp://x"), "");
    assert_eq!(canonical("https://x.test"), "https://x.test/");
}

#[test]
fn chips_link_to_the_time_and_fit_their_text() {
    assert_eq!(chip_label(754.0), "▶ 12:34");
    assert_eq!(chip_text(754.0, Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=754s")), "[▶ 12:34](https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=754s)");
    assert_eq!(chip_text(754.0, None), "▶ 12:34");
    assert_eq!(chip_text(754.0, Some("javascript:alert(1)")), "▶ 12:34");
    assert_eq!(chip_text(1.0, Some("https://x.test/a b)c")), "[▶ 0:01](https://x.test/a%20b%29c)");
    let (w1, h) = chip_box(5.0);
    let (w2, _) = chip_box(3723.0);
    assert!(w2 > w1 && h > CHIP_SIZE && w1 > 40.0, "{w1} {w2} {h}");
    // At the pen's last spot (on the page), else the top left of the view.
    assert_eq!(chip_spot(Some((100.0, 200.0)), (0.0, 0.0, 595.0, 842.0), 595.0, 842.0, (60.0, 20.0)), (108.0, 190.0));
    assert_eq!(chip_spot(Some((590.0, 2.0)), (0.0, 0.0, 595.0, 842.0), 595.0, 842.0, (60.0, 20.0)), (535.0, 0.0));
    assert_eq!(chip_spot(None, (0.0, 300.0, 595.0, 400.0), 595.0, 842.0, (60.0, 20.0)), (35.7, 324.0));
    assert_eq!(chip_spot(Some((f32::NAN, 0.0)), (-50.0, -50.0, 100.0, 100.0), 595.0, 842.0, (60.0, 20.0)), (6.0, 6.0));
}

#[test]
fn stills_go_under_the_last_stroke_or_in_the_middle() {
    let (x, y, w, h) = still_spot(Some((50.0, 300.0)), (0.0, 0.0, 595.0, 842.0), 595.0, 842.0, 16.0 / 9.0);
    assert_eq!((x, y, w), (50.0, 308.0, 267.75));
    assert!((h - w * 9.0 / 16.0).abs() < 0.01);
    let (x, y, w, h) = still_spot(None, (0.0, 400.0, 595.0, 300.0), 595.0, 842.0, 1.0);
    assert_eq!((x, y, w, h), ((595.0 - 267.75) / 2.0, 400.0 + (300.0 - 267.75) / 2.0, 267.75, 267.75));
    // Near the bottom: kept on the page.
    let (_, y, _, h) = still_spot(Some((0.0, 840.0)), (0.0, 0.0, 595.0, 842.0), 595.0, 842.0, f32::NAN);
    assert_eq!(y, 842.0 - h);
}

#[test]
fn a_video_page_has_the_video_on_top() {
    let (x, y, w, h) = frame_rect(595.0, 842.0, 16.0 / 9.0);
    assert!((x - 29.75).abs() < 0.01 && (y - 29.75).abs() < 0.01 && (w - 535.5).abs() < 0.01, "{x} {y} {w} {h}");
    assert!((h - w * 9.0 / 16.0).abs() < 0.01);
    // Landscape: at most half the page tall.
    let (x, _, w, h) = frame_rect(842.0, 595.0, f32::NAN);
    assert!((h - 297.5).abs() < 0.01 && (x - (842.0 - w) / 2.0).abs() < 0.01, "{h}");
    for f in PAGE_FORMATS {
        assert!(crate::webpage::format(f).is_some(), "{f}");
    }
}

#[test]
fn videos_added_at_once_are_listed_in_the_order_added() {
    let nb = Notebook::create(1, "Viele").unwrap();
    let file = |n: usize| VideoFile { blob: format!("b{n}"), name: format!("{n}.mp4"), bytes: 1, mime: "video/mp4".into() };
    // Faster than any clock ticks.
    let ids: Vec<String> = (0..50).map(|n| nb.add_video_file(&file(n), "", 0.0).unwrap()).collect();
    assert_eq!(nb.videos().into_iter().map(|v| v.id).collect::<Vec<_>>(), ids);
}

#[test]
fn a_notebook_keeps_its_videos() {
    let nb = Notebook::create(1, "Analysis").unwrap();
    assert!(nb.videos().is_empty());
    let a = nb.add_video("https://youtu.be/dQw4w9WgXcQ?t=5", "Vorlesung 1", 0.0).unwrap();
    // The same video by another address: the same entry, gaps filled in.
    assert_eq!(nb.add_video("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "", 3600.0).unwrap(), a);
    assert!(nb.add_video("file:///x.mp4", "", 0.0).is_err());
    let v = nb.video(&a).unwrap();
    assert_eq!((v.url.as_str(), v.title.as_str(), v.duration), ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "Vorlesung 1", 3600.0));
    assert_eq!(v.name(), "Vorlesung 1");
    assert_eq!(v.link_at(60.0).as_deref(), Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=60s"));
    nb.set_video_poster(&a, "poster-blob").unwrap();
    nb.set_video_transcript(&a, "subs-blob", "de").unwrap();
    nb.set_video_chapters(&a, &[Chapter { t: 600.0, title: "Zwei".into() }, Chapter { t: 0.0, title: "Eins\u{1e}x".into() }, Chapter { t: 9000.0, title: "nach dem Ende".into() }]).unwrap();
    nb.set_video_position(&a, 1390.44).unwrap();
    let m1 = nb.add_video_mark(&a, 754.0, "Prüfungsrelevant!").unwrap();
    let m2 = nb.add_video_mark(&a, 12.0, "").unwrap();
    nb.set_video_mark(&a, &m2, 13.0, "Definition").unwrap();
    assert!(nb.set_video_mark(&a, "nope", 1.0, "").is_err());
    let file = VideoFile { blob: "file-blob".into(), name: "v.mp4".into(), bytes: 1234, mime: "video/mp4".into() };
    let b = nb.add_video_file(&file, "Eigene Aufnahme", 42.0).unwrap();
    assert!(nb.add_video_file(&VideoFile::default(), "", 0.0).is_err());

    // Through a snapshot (another device, a reopened notebook).
    let copy = Notebook::load(2, &nb.snapshot().unwrap()).unwrap();
    let vs = copy.videos();
    assert_eq!(vs.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), vec![a.as_str(), b.as_str()]);
    let v = &vs[0];
    assert_eq!((v.poster.as_str(), v.transcript.as_str(), v.transcript_lang.as_str()), ("poster-blob", "subs-blob", "de"));
    assert_eq!(v.chapters, vec![Chapter { t: 0.0, title: "Einsx".into() }, Chapter { t: 600.0, title: "Zwei".into() }]);
    assert_eq!(v.position, 1390.4);
    assert!(v.position_at > 0);
    assert_eq!(v.resume_at(), 1390.4);
    assert_eq!(v.marks.iter().map(|m| (m.id.as_str(), m.t, m.note.as_str())).collect::<Vec<_>>(), vec![(m2.as_str(), 13.0, "Definition"), (m1.as_str(), 754.0, "Prüfungsrelevant!")]);
    assert_eq!(vs[1].file.as_ref(), Some(&file));
    assert_eq!(vs[1].url, "");
    assert_eq!(copy.video_for_url("https://youtu.be/dQw4w9WgXcQ").map(|v| v.id), Some(a.clone()));

    // Package D's slot and the per-video keep flag.
    copy.set_video_file(&a, Some(&VideoFile { blob: "dl".into(), name: "dl.mp4".into(), bytes: 9, mime: "video/mp4".into() })).unwrap();
    copy.set_video_keep(&a, true).unwrap();
    let files = copy.video_files();
    assert_eq!(files.len(), 2);
    assert_eq!(files_to_sync(&files, SyncVideos::Chosen), vec!["dl".to_string()]);
    assert_eq!(files_to_sync(&files, SyncVideos::All).len(), 2);
    assert!(files_to_sync(&files, SyncVideos::None).is_empty());
    copy.set_video_file(&a, None).unwrap();
    assert!(copy.video(&a).unwrap().file.is_none());

    // Pictures and transcripts travel with the notebook (sync, backups), files don't.
    let blobs = copy.pdf_blobs();
    assert!(blobs.contains(&"poster-blob".to_string()) && blobs.contains(&"subs-blob".to_string()));
    assert!(!blobs.iter().any(|b| b == "file-blob" || b == "dl"));

    // Taken off the list: pages pointing at it still find it.
    copy.remove_video(&b).unwrap();
    assert_eq!(copy.videos().len(), 1);
    assert!(copy.video(&b).is_some());
    copy.remove_video_mark(&a, &m1).unwrap();
    assert_eq!(copy.video(&a).unwrap().marks.len(), 1);
    // Video edits are no page edits: the page undo doesn't take them back.
    assert!(!copy.can_undo());
}

#[test]
fn concurrent_marks_and_positions_merge() {
    let one = Notebook::create(1, "x").unwrap();
    let v = one.add_video("https://youtu.be/dQw4w9WgXcQ", "", 0.0).unwrap();
    let two = Notebook::load(2, &one.snapshot().unwrap()).unwrap();
    one.add_video_mark(&v, 10.0, "eins").unwrap();
    two.add_video_mark(&v, 20.0, "zwei").unwrap();
    one.set_video_position(&v, 100.0).unwrap();
    two.set_video_position(&v, 200.0).unwrap();
    one.import(&two.updates_since(&one.version()).unwrap()).unwrap();
    two.import(&one.updates_since(&two.version()).unwrap()).unwrap();
    let (a, b) = (one.video(&v).unwrap(), two.video(&v).unwrap());
    assert_eq!(a.marks.len(), 2);
    assert_eq!(a, b, "both see the same");
}

#[test]
fn an_older_notebook_and_older_apps_get_along_with_videos() {
    // A notebook from before videos: nothing there, nothing breaks.
    let old = Notebook::create(1, "alt").unwrap();
    old.add_sheet(None, 0, &SheetSpec::a4(Background::Grid)).unwrap();
    let nb = Notebook::load(3, &old.snapshot().unwrap()).unwrap();
    assert!(nb.videos().is_empty() && nb.video("x").is_none());
    // An app that knows nothing of videos edits the notebook: the videos stay.
    let v = nb.add_video("https://x.test/v", "V", 0.0).unwrap();
    let other = Notebook::load(4, &nb.snapshot().unwrap()).unwrap();
    other.set_title("umbenannt").unwrap();
    other.add_sheet(None, 1, &SheetSpec::a4(Background::Blank)).unwrap();
    nb.import(&other.updates_since(&nb.version()).unwrap()).unwrap();
    assert_eq!(nb.video(&v).map(|v| v.title), Some("V".into()));
    // Hostile values from another device are read within limits.
    let m = nb.doc().get_map(VIDEOS).insert_container("evil", LoroMap::new()).unwrap();
    m.insert("dur", f64::INFINITY).unwrap();
    m.insert("pos", -5.0).unwrap();
    m.insert("chapters", "x\u{1f}y\u{1e}NaN\u{1f}z\u{1e}1e99\u{1f}w").unwrap();
    m.insert("marks", "not a map").unwrap();
    let e = nb.video("evil").unwrap();
    assert_eq!((e.duration, e.position, e.chapters.len(), e.marks.len()), (0.0, 0.0, 0, 0));
    assert!(nb.set_video_title("missing", "x").is_err());
    assert!(nb.add_video_mark("evil", 1.0, "x").is_ok(), "a broken marks entry is replaced");
}

const PEN: Brush = Brush { width: 2.0, thinning: 0.0, color: 0xff000000, kind: 0 };

fn line(y: f32) -> Vec<InkPoint> {
    (0..10).map(|i| InkPoint { x: 10.0 + i as f32 * 5.0, y, pressure: 0.5, t_ms: i * 10 }).collect()
}

#[test]
fn pages_point_into_videos() {
    let s = Sheet::create(1).unwrap();
    let link = link_at("https://youtu.be/dQw4w9WgXcQ", 754.0);
    let chip = s.add_video_chip(100.0, 50.0, "vid", 754.3, Some(&link)).unwrap();
    let still = s.add_video_picture("still-blob", 10.0, 100.0, 320.0, 180.0, "vid", 800.0, false).unwrap();
    let frame = s.add_video_picture("poster", 30.0, 10.0, 535.0, 301.0, "vid", 0.0, true).unwrap();
    assert!(s.add_video_chip(0.0, 0.0, "", 1.0, None).is_err());
    let refs = s.video_refs();
    assert_eq!(refs.iter().map(|r| (r.id.as_str(), r.kind, r.t)).collect::<Vec<_>>(), vec![(frame.as_str(), RefKind::Frame, 0.0), (chip.as_str(), RefKind::Chip, 754.3), (still.as_str(), RefKind::Still, 800.0)]);
    // What apps without video notes see: a text box with a link, an ordinary picture.
    let tb = s.text_box(&chip).unwrap();
    assert_eq!(tb.text, format!("[▶ 12:34]({link})"));
    assert_eq!((tb.size, tb.w), (CHIP_SIZE, chip_box(754.3).0));
    assert_eq!(s.images().len(), 2);
    // Moving keeps them pointing.
    s.transform(&[chip.clone(), still.clone()], 5.0, 5.0, 1.0, 0.0, 0.0).unwrap();
    assert_eq!(s.video_refs().len(), 3);
    // A frame's picture renewed is no edit of the user's.
    s.set_video_picture(&frame, "where-we-were").unwrap();
    assert_eq!(s.images().iter().find(|i| i.id == frame).map(|i| i.blob.clone()), Some("where-we-were".into()));
    // One undo takes a still whole (picture and its video fields).
    let t = Sheet::create(1).unwrap();
    t.add_image("x", 0.0, 0.0, 10.0, 10.0).unwrap();
    t.add_video_picture("still", 0.0, 0.0, 10.0, 10.0, "vid", 3.0, false).unwrap();
    t.undo().unwrap();
    assert!(t.video_refs().is_empty());
    assert_eq!(t.images().len(), 1);
}

#[test]
fn strokes_remember_the_video_time() {
    let s = Sheet::create(1).unwrap();
    let a = s.add_stroke_at(PEN, &line(10.0), Some(("vid", 61.25))).unwrap();
    let b = s.add_stroke_at(PEN, &line(30.0), Some(("vid", 70.0))).unwrap();
    let c = s.add_stroke_at(PEN, &line(50.0), None).unwrap();
    let times = s.stroke_times();
    assert_eq!(times.get(&a), Some(&("vid".to_string(), 61.3)));
    assert_eq!(times.get(&b), Some(&("vid".to_string(), 70.0)));
    assert!(!times.contains_key(&c));
    assert_eq!(s.video_time_of(&[c.clone(), b.clone(), a.clone()]), Some(("vid".into(), 61.3)));
    assert_eq!(s.video_time_of(std::slice::from_ref(&c)), None);
    // Undo takes the last stroke (one step) and its time goes with it.
    s.undo().unwrap();
    s.undo().unwrap();
    assert!(!s.stroke_times().contains_key(&b), "{:?}", s.stroke_times());
    assert!(s.stroke(&b).unwrap().is_none());
    // Recoloured or moved: the same stroke, the same time.
    s.recolor(std::slice::from_ref(&a), 0xff0000ff).unwrap();
    s.transform(std::slice::from_ref(&a), 3.0, 0.0, 1.0, 0.0, 0.0).unwrap();
    assert!(s.stroke_times().contains_key(&a));
    // Copied to another page (a board made pages): the times come along.
    let to = Sheet::create(2).unwrap();
    s.copy_objects_into(std::slice::from_ref(&a), &to, 0.0, 0.0).unwrap();
    assert_eq!(to.stroke_times().get(&a).map(|x| x.1), Some(61.3));
    // Through a snapshot.
    let copy = Sheet::load(3, &s.snapshot().unwrap()).unwrap();
    assert_eq!(copy.stroke_times().get(&a).map(|x| x.0.clone()), Some("vid".into()));
}

#[test]
fn the_search_finds_titles_chapters_marks_and_what_was_said() {
    let v = Video {
        id: "v".into(),
        title: "Analysis Vorlesung".into(),
        chapters: vec![Chapter { t: 60.0, title: "Grenzwerte".into() }],
        marks: vec![Mark { id: "m".into(), t: 90.0, note: "Grenzwert prüfen!".into() }],
        transcript: "blob".into(),
        ..Video::default()
    };
    let cues = vec![captions::Cue { start: 30.0, end: 32.0, text: "der Grenzwert\nvon f".into() }, captions::Cue { start: 40.0, end: 41.0, text: "Ableitung".into() }];
    let hits = search(std::slice::from_ref(&v), "grenzwert", |v| if v.transcript == "blob" { cues.clone() } else { Vec::new() });
    assert_eq!(hits.iter().map(|h| (h.kind, h.t)).collect::<Vec<_>>(), vec![(HitKind::Chapter, 60.0), (HitKind::Mark, 90.0), (HitKind::Transcript, 30.0)]);
    assert_eq!(hits[2].text, "der Grenzwert von f");
    assert_eq!(search(std::slice::from_ref(&v), "pruefen", |_| Vec::new()).len(), 1, "umlauts as the notebook search reads them");
    assert_eq!(search(std::slice::from_ref(&v), "vorlesung", |_| Vec::new())[0].kind, HitKind::Title);
    assert!(search(std::slice::from_ref(&v), "  ", |_| cues.clone()).is_empty());
}

#[test]
fn a_video_file_goes_into_the_library_without_being_read_whole() {
    let dir = std::env::temp_dir().join(format!("n0te-video-{}", crate::ids::new_id(7)));
    std::fs::create_dir_all(&dir).unwrap();
    let lib = crate::store::Library::open(dir.join("lib")).unwrap();
    let bytes: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
    let file = dir.join("v.webm");
    std::fs::write(&file, &bytes).unwrap();
    let id = lib.put_blob_file(&file).unwrap();
    assert_eq!(id, crate::store::blob_id(&bytes));
    assert_eq!(lib.blob(&id).unwrap().len(), bytes.len());
    // Again: the same blob, nothing left behind.
    assert_eq!(lib.put_blob_file(&file).unwrap(), id);
    let left: Vec<_> = std::fs::read_dir(dir.join("lib").join("blobs")).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with(".in-")).collect();
    assert!(left.is_empty());
    assert!(lib.put_blob_file(&dir.join("missing")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chapters_go_into_the_outline_as_typed_headings() {
    let s = Sheet::create(1).unwrap();
    let chip = s.add_video_chip(20.0, 40.0, "vid", 90.0, None).unwrap();
    let title = s.add_text_box(80.0, 38.0, 300.0, 14.0, "**Definition**").unwrap();
    s.add_heading("Definition", &[title.clone(), chip.clone()]).unwrap();
    let h = s.headings();
    assert_eq!(h.len(), 1);
    assert_eq!((h[0].text.as_str(), h[0].x0, h[0].y0), ("Definition", 20.0, 38.0));
    // Both gone: the heading goes too.
    s.remove(&[title, chip]).unwrap();
    assert!(s.headings().is_empty());
}

#[test]
fn chips_print_as_pills_and_link_where_the_video_is_on_the_web() {
    let nb = Notebook::create(1, "x").unwrap();
    let vid = nb.add_video("https://youtu.be/dQw4w9WgXcQ", "V", 0.0).unwrap();
    let file = nb.add_video_file(&VideoFile { blob: "b".into(), name: "f.mp4".into(), bytes: 1, mime: "video/mp4".into() }, "F", 0.0).unwrap();
    let s = Sheet::create(1).unwrap();
    s.add_video_chip(100.0, 50.0, &vid, 754.0, Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=754s")).unwrap();
    s.add_video_chip(100.0, 90.0, &file, 3.0, None).unwrap();
    s.add_video_picture("p", 10.0, 200.0, 160.0, 90.0, &vid, 800.0, false).unwrap();
    let mut texts = s.text_boxes();
    let mut strokes = Vec::new();
    let links = for_export(&s, &mut texts, &mut strokes, |id| nb.video(id), true);
    assert_eq!(texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), vec!["12:34", "0:03"]);
    assert_eq!(strokes.len(), 4, "a pill and a triangle per chip");
    assert!(strokes.iter().all(|s| s.points.len() > 2 && !s.bounds.is_empty()));
    let (w, h) = chip_box(754.0);
    assert_eq!(links, vec![([100.0, 50.0, 100.0 + w, 50.0 + h], "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=754s".to_string()), ([10.0, 200.0, 170.0, 290.0], "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=800s".to_string())]);
    let mut texts = s.text_boxes();
    assert!(for_export(&s, &mut texts, &mut Vec::new(), |id| nb.video(id), false).is_empty());
}
