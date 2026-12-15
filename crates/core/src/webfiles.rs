//! Files between the browser and the device (pkg2 T): downloads (a file that isn't a page goes
//! to the system's Downloads, listed in ⋮ › Downloads) and uploads ("Aus n0te": when a page asks
//! for a file — Moodle's "Datei hochladen" — pages of a notebook go as a PDF, or a page as a
//! picture).
//!
//! Everything a page gives here (addresses, names from its server, what its file field accepts)
//! is untrusted: names are made safe for any file system, sizes are limited, nothing of it ever
//! goes into a script as code.

use crate::browser::keepable;
use crate::webnotes::{disposition_name, percent_decode, url_path};

const ENTRY: char = '\u{1e}';
const FIELD: char = '\u{1f}';

// --- downloads ---------------------------------------------------------------------------------

/// A download at most this big (bytes).
pub const DOWNLOAD_MAX: u64 = 4 * 1024 * 1024 * 1024;

/// The file name for a download: the server's (`Content-Disposition`), else the address's last
/// part, else "Download"; with an extension from its type (`mime`) when it has none. Safe for
/// any file system: no folders, no control or reserved characters, not hidden, no names Windows
/// keeps for itself, at most 120 characters (the extension kept).
pub fn download_name(url: &str, disposition: &str, mime: &str) -> String {
    let from_header = disposition_name(disposition).filter(|n| !n.trim().is_empty());
    let from_url = url_path(url).rsplit('/').next().map(percent_decode).unwrap_or_default();
    let raw = from_header.unwrap_or(from_url);
    let raw = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name = safe_name(raw);
    if name.is_empty() {
        name = "Download".into();
    }
    if !name.contains('.')
        && let Some(ext) = ext_for(mime)
    {
        name = format!("{name}.{ext}");
    }
    name
}

/// `raw` as a file name that is safe everywhere ("" when nothing is left of it).
pub fn safe_name(raw: &str) -> String {
    let cleaned: String = raw.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut name = cleaned.trim_start_matches(['.', ' ']).trim_end_matches(['.', ' ']).to_string();
    if name.chars().all(|c| c == '_') {
        return String::new();
    }
    // Windows' own names (CON, NUL, COM1 …), with any extension.
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        name.insert(0, '_');
    }
    // At most 120 characters, the extension kept.
    if name.chars().count() > 120 {
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if e.chars().count() <= 10 && !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.clone(), String::new()),
        };
        let keep = 120 - ext.chars().count();
        name = format!("{}{ext}", stem.chars().take(keep).collect::<String>().trim_end_matches(['.', ' ']));
    }
    name
}

/// The usual extension of a file type.
fn ext_for(mime: &str) -> Option<&'static str> {
    let m = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    Some(match m.as_str() {
        "application/pdf" => "pdf",
        "application/zip" | "application/x-zip-compressed" => "zip",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.oasis.opendocument.text" => "odt",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "audio/mpeg" => "mp3",
        "video/mp4" => "mp4",
        "application/epub+zip" => "epub",
        _ => return None,
    })
}

/// A free name for `name` in a folder where `taken` says which are used: the name, else
/// "name (2).ext", "name (3).ext" ….
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (2..10_000).map(|n| format!("{stem} ({n}){ext}")).find(|n| !taken(n)).unwrap_or_else(|| format!("{stem} ({}){ext}", std::process::id()))
}

/// Whether opening a downloaded file could run a program (n0te offers only "Im Ordner zeigen"
/// for those, never "Öffnen").
pub fn risky(name: &str) -> bool {
    const RUNS: [&str; 30] = [
        "exe", "msi", "msix", "appx", "bat", "cmd", "com", "scr", "pif", "cpl", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "jar", "sh", "bash", "run", "bin", "appimage", "desktop", "apk", "lnk", "reg", "dmg",
    ];
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).trim().to_ascii_lowercase();
    RUNS.contains(&ext.as_str()) || ext == "deb" || ext == "rpm" || ext == "pkg" || ext == "app" || ext == "command"
}

/// A download in the list (⋮ › Downloads), as kept: its name, where it is, where it came from,
/// how big, when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub name: String,
    /// The file (a path; on Android a content address).
    pub path: String,
    pub url: String,
    pub bytes: u64,
    pub at: u64,
}

/// How many finished downloads the list keeps.
pub const DOWNLOADS_MAX: usize = 50;

/// Download `d` done: first in the list (once per file), at most [`DOWNLOADS_MAX`].
pub fn downloaded(list: &mut Vec<Download>, d: Download) {
    list.retain(|o| o.path != d.path);
    list.insert(0, d);
    list.truncate(DOWNLOADS_MAX);
}

/// The list as one line of text.
pub fn downloads_text(list: &[Download]) -> String {
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    list.iter()
        .filter(|d| !d.path.is_empty())
        .map(|d| format!("{}{FIELD}{}{FIELD}{}{FIELD}{}{FIELD}{}", clean(&d.name), clean(&d.path), keepable(&d.url).unwrap_or(""), d.bytes, d.at))
        .collect::<Vec<_>>()
        .join(&ENTRY.to_string())
}

/// The list kept as [`downloads_text`].
pub fn downloads_parse(text: &str) -> Vec<Download> {
    let mut out: Vec<Download> = Vec::new();
    for e in text.split(ENTRY) {
        let f: Vec<&str> = e.split(FIELD).collect();
        let (Some(name), Some(path)) = (f.first(), f.get(1)) else { continue };
        if path.trim().is_empty() || out.iter().any(|d| d.path == *path) {
            continue;
        }
        let num = |i: usize| f.get(i).and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
        out.push(Download { name: safe_name(name), path: path.to_string(), url: f.get(2).and_then(|u| keepable(u)).unwrap_or("").to_string(), bytes: num(3), at: num(4) });
        if out.len() == DOWNLOADS_MAX {
            break;
        }
    }
    out
}

/// A size for people: "830 KB", "4,2 MB".
pub fn size_text(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        _ if (bytes as f64) < 10.0 * MB => format!("{:.1} MB", bytes as f64 / MB).replace('.', ","),
        _ if (bytes as f64) < 1024.0 * MB => format!("{} MB", (bytes as f64 / MB).round() as u64),
        _ => format!("{:.1} GB", bytes as f64 / MB / 1024.0).replace('.', ","),
    }
}

/// Whether a cookie of `domain` and `path` (secure-only: `secure`) goes with a request for `url`
/// (RFC 6265 domain and path matching; the iPad hands out all of a store's cookies at once and
/// n0te picks the page's for a download).
pub fn cookie_applies(url: &str, domain: &str, path: &str, secure: bool) -> bool {
    let u = url.trim();
    let https = u.to_ascii_lowercase().starts_with("https://");
    if secure && !https {
        return false;
    }
    let rest = u.split_once("://").map_or("", |(_, r)| r);
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host_port.rsplit_once('@').map_or(host_port, |(_, h)| h);
    let host = if host.starts_with('[') { host.split_inclusive(']').next().unwrap_or(host) } else { host.split(':').next().unwrap_or(host) }.to_ascii_lowercase();
    let d = domain.trim().trim_start_matches('.').to_ascii_lowercase();
    if d.is_empty() || !(host == d || host.ends_with(&format!(".{d}"))) {
        return false;
    }
    let req_path = rest.find('/').map_or("/", |i| &rest[i..]);
    let req_path = req_path.split(['?', '#']).next().unwrap_or("/");
    let p = if path.trim().is_empty() { "/" } else { path.trim() };
    req_path == p || (req_path.starts_with(p) && (p.ends_with('/') || req_path[p.len()..].starts_with('/')))
}

/// A `Cookie` header from name–value pairs (pairs that would break it are left out).
pub fn cookie_header<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    pairs.into_iter().filter(|(n, v)| !n.is_empty() && !n.contains([';', '=', '\r', '\n']) && !v.contains([';', '\r', '\n'])).map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join("; ")
}

// --- uploads: "Aus n0te" ------------------------------------------------------------------------

/// A file for a page at most this big (bytes): a notebook's pages as a PDF.
pub const UPLOAD_MAX: u64 = 100 * 1024 * 1024;

/// Whether a file field's `accept` (".pdf,image/*", "" for anything) takes a file of type
/// `mime` named `name`.
pub fn accepts(accept: &str, mime: &str, name: &str) -> bool {
    let rules: Vec<String> = accept.split(',').map(|r| r.trim().to_ascii_lowercase()).filter(|r| !r.is_empty()).collect();
    if rules.is_empty() {
        return true;
    }
    let mime = mime.trim().to_ascii_lowercase();
    let name = name.trim().to_ascii_lowercase();
    rules.iter().any(|r| {
        if r == "*/*" || r == "*" {
            true
        } else if r.starts_with('.') {
            name.ends_with(r.as_str())
        } else if let Some(group) = r.strip_suffix("/*") {
            mime.split('/').next() == Some(group)
        } else {
            *r == mime
        }
    })
}

/// What n0te offers a file field that accepts `accept`: its pages as a PDF, a page as a
/// picture (PNG). Nothing when it takes neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub pdf: bool,
    pub png: bool,
}

pub fn offer(accept: &str) -> Offer {
    Offer { pdf: accepts(accept, "application/pdf", "x.pdf"), png: accepts(accept, "image/png", "x.png") }
}

/// The file's name for notebook `title`: "<title>.pdf" / ".png", safe for any file system.
pub fn upload_name(title: &str, ext: &str) -> String {
    let stem = safe_name(title);
    let stem = if stem.is_empty() { "n0te".to_string() } else { stem.chars().take(100).collect() };
    format!("{stem}.{ext}")
}

/// What MIME types a file field's `accept` names (for a system file chooser: Android's
/// `onShowFileChooser`), "*/*" when it names none.
pub fn accept_mimes(accept: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in accept.split(',').map(|r| r.trim().to_ascii_lowercase()) {
        let m = if let Some(ext) = r.strip_prefix('.') {
            match ext {
                "pdf" => "application/pdf".to_string(),
                "png" => "image/png".into(),
                "jpg" | "jpeg" => "image/jpeg".into(),
                "doc" => "application/msword".into(),
                "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document".into(),
                "txt" => "text/plain".into(),
                "zip" => "application/zip".into(),
                _ => continue,
            }
        } else if r.contains('/') && r.chars().all(|c| c.is_ascii_alphanumeric() || "/*.+-".contains(c)) {
            r
        } else {
            continue;
        };
        if !out.contains(&m) {
            out.push(m);
        }
    }
    if out.is_empty() {
        out.push("*/*".into());
    }
    out
}

/// The page side of "Aus n0te" where the engine has no file chooser of its own to answer (the
/// iPad): a press on a file field (or its label) is noted instead of opening a picker
/// (`window.__n0teFileAsk`: its accept, multiple and a number marking the field), and
/// [`deliver_script`] puts n0te's file in. Runs before the page's own scripts.
pub const UPLOAD_JS: &str = r#"(function(){if(window.__n0teFiles){return;}window.__n0teFiles=1;var n=0;
function field(e){var t=e.target;if(!t||!t.closest){return null;}var i=t.closest('input[type=file]');if(i){return i;}var l=t.closest('label');if(l&&l.control&&l.control.type==='file'){return l.control;}return null;}
document.addEventListener('click',function(e){var i=field(e);if(!i||i.disabled){return;}e.preventDefault();e.stopImmediatePropagation();if(!i.dataset.n0teFile){i.dataset.n0teFile=String(++n);}
window.__n0teFileAsk={field:i.dataset.n0teFile,accept:String(i.accept||'').slice(0,500),multiple:!!i.multiple};},true);})();"#;

/// Asks the page whether a file field was pressed since the last time (the answer: JSON
/// `{"field","accept","multiple"}`, or "").
pub const FILE_ASK_JS: &str = r#"(function(){var a=window.__n0teFileAsk;window.__n0teFileAsk=null;return a?JSON.stringify(a):'';})()"#;

/// A file field's question as [`FILE_ASK_JS`] answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileAsk {
    pub field: String,
    pub accept: String,
    pub multiple: bool,
}

/// The answer of [`FILE_ASK_JS`] (None: no field was pressed, or nonsense).
pub fn file_ask(answer: &str) -> Option<FileAsk> {
    let a = answer.trim();
    let a = if a.starts_with('"') { serde_json::from_str::<String>(a).ok()? } else { a.to_string() };
    let v: serde_json::Value = serde_json::from_str(&a).ok()?;
    let field = v["field"].as_str()?.chars().filter(|c| c.is_ascii_digit()).take(9).collect::<String>();
    if field.is_empty() {
        return None;
    }
    Some(FileAsk { field, accept: v["accept"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect(), multiple: v["multiple"].as_bool().unwrap_or(false) })
}

/// Scripts that hand file `name` (`mime`, `bytes`) to the page's file field `field` (marked by
/// [`UPLOAD_JS`]): the bytes in parts of at most 512 KB (as base64), then the last one makes the
/// file, puts it into the field and tells the page (input, change). Name, type and bytes go in as
/// JSON strings only. Its answer: "ok", or why not.
pub fn deliver_script(field: &str, name: &str, mime: &str, bytes: &[u8]) -> Vec<String> {
    let f: String = field.chars().filter(|c| c.is_ascii_digit()).take(9).collect();
    let q = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into());
    let mut out = vec!["window.__n0teUp=[];'ok'".to_string()];
    for part in bytes.chunks(384 * 1024) {
        out.push(format!("window.__n0teUp.push({});'ok'", q(&crate::webshare::base64(part))));
    }
    out.push(format!(
        r#"(function(f,name,mime){{try{{var i=document.querySelector('input[type=file][data-n0te-file="'+f+'"]');var p=window.__n0teUp||[];window.__n0teUp=null;if(!i){{return 'gone';}}
var parts=p.map(function(b){{var s=atob(b),a=new Uint8Array(s.length);for(var k=0;k<s.length;k++){{a[k]=s.charCodeAt(k);}}return a;}});
var file=new File(parts,name,{{type:mime}});var dt=new DataTransfer();dt.items.add(file);i.files=dt.files;
i.dispatchEvent(new Event('input',{{bubbles:true}}));i.dispatchEvent(new Event('change',{{bubbles:true}}));return 'ok';}}catch(e){{return 'error';}}}})({},{},{})"#,
        q(&f),
        q(name),
        q(mime)
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_names_are_safe_everywhere() {
        assert_eq!(download_name("https://moodle.uni.de/pluginfile.php/12/Blatt%203.docx?forcedownload=1", "", ""), "Blatt 3.docx");
        assert_eq!(download_name("https://x.de/get?id=5", "attachment; filename=\"Lösung.zip\"", "application/zip"), "Lösung.zip");
        assert_eq!(download_name("https://x.de/get", "attachment; filename*=UTF-8''%C3%9Cbung%201.pdf", ""), "Übung 1.pdf");
        assert_eq!(download_name("https://x.de/dl", "", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"), "dl.docx");
        assert_eq!(download_name("https://x.de/", "", "image/png"), "Download.png");
        assert_eq!(download_name("https://x.de/", "attachment; filename=\"../../.bashrc\"", ""), "bashrc");
        assert_eq!(download_name("https://x.de/", "attachment; filename=\"..\\\\..\\\\evil.exe\"", ""), "evil.exe");
        assert_eq!(download_name("https://x.de/CON.txt", "", ""), "_CON.txt");
        assert_eq!(download_name("https://x.de/com1", "", ""), "_com1");
        assert_eq!(download_name("https://x.de/a%00b%0Ac%3A%2A.txt", "", ""), "a_b_c__.txt");
        assert_eq!(download_name("https://x.de/%2E%2E", "", "text/plain"), "Download.txt");
        let long = format!("https://x.de/{}.pdf", "a".repeat(300));
        let n = download_name(&long, "", "");
        assert_eq!(n.chars().count(), 120);
        assert!(n.ends_with(".pdf"));
        assert_eq!(safe_name("  ...  "), "");
    }

    #[test]
    fn free_names_count_up_and_risky_files_are_known() {
        let taken = ["Blatt.pdf", "Blatt (2).pdf", "README"];
        let t = |n: &str| taken.contains(&n);
        assert_eq!(free_name("Blatt.pdf", t), "Blatt (3).pdf");
        assert_eq!(free_name("Neu.pdf", t), "Neu.pdf");
        assert_eq!(free_name("README", t), "README (2)");
        assert!(risky("setup.EXE") && risky("tool.AppImage") && risky("x.sh") && risky("a.desktop") && risky("app.apk"));
        assert!(!risky("Blatt.pdf") && !risky("Foto.jpg") && !risky("noext"));
        assert_eq!((size_text(830), size_text(5 * 1024), size_text(4_404_019), size_text(52_428_800), size_text(3 * 1024 * 1024 * 1024)), ("830 B".into(), "5 KB".into(), "4,2 MB".into(), "50 MB".into(), "3,0 GB".into()));
    }

    #[test]
    fn the_downloads_list_survives_as_text() {
        let mut l = Vec::new();
        downloaded(&mut l, Download { name: "a.pdf".into(), path: "/home/x/Downloads/a.pdf".into(), url: "https://a.de/a.pdf".into(), bytes: 5, at: 1 });
        downloaded(&mut l, Download { name: "b\u{1e}.zip".into(), path: "/home/x/Downloads/b.zip".into(), url: "javascript:x".into(), bytes: 6, at: 2 });
        downloaded(&mut l, Download { name: "a.pdf".into(), path: "/home/x/Downloads/a.pdf".into(), url: "https://a.de/a.pdf".into(), bytes: 7, at: 3 });
        let back = downloads_parse(&downloads_text(&l));
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].bytes, back[1].name.as_str(), back[1].url.as_str()), (7, "b.zip", ""));
        for i in 0..80 {
            downloaded(&mut l, Download { name: format!("{i}"), path: format!("/d/{i}"), url: String::new(), bytes: 0, at: i });
        }
        assert_eq!(l.len(), DOWNLOADS_MAX);
        assert!(downloads_parse("").is_empty());
    }

    #[test]
    fn cookies_go_only_to_their_site_and_path() {
        assert!(cookie_applies("https://moodle.uni.de/pluginfile.php/1/a.pdf", ".uni.de", "/", true));
        assert!(cookie_applies("https://moodle.uni.de/x", "moodle.uni.de", "", false));
        assert!(!cookie_applies("https://evil-uni.de/x", "uni.de", "/", false));
        assert!(!cookie_applies("http://moodle.uni.de/x", "moodle.uni.de", "/", true), "secure only over https");
        assert!(cookie_applies("https://a.de/kurs/5/datei", "a.de", "/kurs", false));
        assert!(!cookie_applies("https://a.de/kursx", "a.de", "/kurs", false));
        assert!(cookie_applies("https://user@a.de:8443/kurs/", "a.de", "/kurs/", false));
        assert!(!cookie_applies("https://a.de/", "", "/", false));
        assert_eq!(cookie_header([("MoodleSession", "abc"), ("bad;", "x"), ("b", "1\r\nX: y"), ("c", "3")]), "MoodleSession=abc; c=3");
    }

    #[test]
    fn file_fields_take_what_their_accept_says() {
        assert!(accepts("", "application/pdf", "x.pdf"));
        assert!(accepts(".pdf,.docx", "application/pdf", "Blatt.PDF"));
        assert!(!accepts(".docx", "application/pdf", "Blatt.pdf"));
        assert!(accepts("image/*", "image/png", "a.png") && !accepts("image/*", "application/pdf", "a.pdf"));
        assert!(accepts("application/pdf", "application/pdf", "a"));
        assert!(accepts(" */* ", "application/zip", "a.zip"));
        assert_eq!(offer(""), Offer { pdf: true, png: true });
        assert_eq!(offer("image/*"), Offer { pdf: false, png: true });
        assert_eq!(offer(".pdf"), Offer { pdf: true, png: false });
        assert_eq!(offer(".docx"), Offer { pdf: false, png: false });
        assert_eq!(upload_name("Mathe 5a: Blatt 3/4", "pdf"), "Mathe 5a_ Blatt 3_4.pdf");
        assert_eq!(upload_name("...", "png"), "n0te.png");
        assert_eq!(accept_mimes(".pdf, image/*,junk,<script>,.xyz"), ["application/pdf", "image/*"]);
        assert_eq!(accept_mimes(""), ["*/*"]);
    }

    #[test]
    fn a_file_question_is_read_safely_and_the_answer_goes_in_as_data() {
        assert_eq!(file_ask(r#""{\"field\":\"3\",\"accept\":\".pdf\",\"multiple\":true}""#), Some(FileAsk { field: "3".into(), accept: ".pdf".into(), multiple: true }));
        assert_eq!(file_ask(r#"{"field":"7x');alert(1)//","accept":5}"#).map(|a| (a.field, a.accept)), Some(("71".into(), String::new())));
        assert_eq!(file_ask(""), None);
        assert_eq!(file_ask("\"\""), None);
        assert_eq!(file_ask(r#"{"field":"abc"}"#), None);
        let bytes = vec![7u8; 900 * 1024];
        let s = deliver_script("4", "Blatt \"1\"</script>.pdf", "application/pdf", &bytes);
        assert_eq!(s.len(), 1 + 3 + 1, "start, three parts, the file");
        let last = s.last().unwrap();
        assert!(last.ends_with(r#"})("4","Blatt \"1\"</script>.pdf","application/pdf")"#), "{last}");
        assert!(s[1].starts_with("window.__n0teUp.push(\"") && !s[1][22..s[1].len() - 7].contains('"'));
    }
}
