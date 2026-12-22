//! The Google Drive and OneDrive backends and the sign-in, against small fake servers on
//! 127.0.0.1 that answer like Drive v3, Microsoft Graph and the OAuth token endpoints (never the
//! real network). They check what n0te sends (paths, bodies, PKCE) and answer with the quirks
//! the real services have: pages of results, upload sessions, redirects for downloads, 401
//! for an old token, 429 with Retry-After.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use n0te_cloud::backend::Backend;
use n0te_cloud::backend::gdrive::{GDrive, read_shared};
use n0te_cloud::backend::http::TokenSource;
use n0te_cloud::backend::onedrive::OneDrive;
use n0te_cloud::oauth::{self, Kind, Provider};
use n0te_cloud::repo::{self, Repo};

// --- a tiny HTTP server --------------------------------------------------------------------

#[derive(Debug)]
struct Req {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn json(status: u16, v: serde_json::Value) -> Resp {
    Resp { status, headers: vec![("content-type".into(), "application/json".into())], body: v.to_string().into_bytes() }
}

fn empty(status: u16) -> Resp {
    Resp { status, headers: vec![], body: vec![] }
}

fn dec(s: &str) -> String {
    n0te_cloud::backend::http::dec(s)
}

type Handler = Arc<dyn Fn(&Req) -> Resp + Send + Sync>;

/// Test mode may be on on this machine: what the tests log must not get into the user's record.
fn own_log() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| n0te_platform::diag::init(Some(std::env::temp_dir().join(format!("n0te-test-log-{}", std::process::id()))), "test"));
}

fn serve(handler: Handler) -> u16 {
    own_log();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conn in l.incoming() {
            let Ok(conn) = conn else { continue };
            let h = handler.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let target = parts.next().unwrap_or("").to_string();
                let mut headers = HashMap::new();
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) <= 2 {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':') {
                        headers.insert(k.trim().to_lowercase(), v.trim().to_string());
                    }
                }
                let n: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut body = vec![0u8; n];
                reader.read_exact(&mut body).unwrap();
                let (path, q) = target.split_once('?').unwrap_or((&target, ""));
                let query = q.split('&').filter(|s| !s.is_empty()).map(|kv| {
                    let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
                    (dec(k), dec(v))
                }).collect();
                let req = Req { method, path: path.to_string(), query, headers, body };
                let resp = h(&req);
                let mut out = format!("HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n", resp.status, resp.body.len());
                for (k, v) in &resp.headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str("\r\n");
                let mut conn = conn;
                let _ = conn.write_all(out.as_bytes());
                let _ = conn.write_all(&resp.body);
            });
        }
    });
    port
}

fn rfc3339(t: u64) -> String {
    let days = (t / 86_400) as i64;
    let secs = t % 86_400;
    // Civil from days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", secs / 3600, secs / 60 % 60, secs % 60)
}

/// Tokens: "old" until told it failed, then "good" (counts how often it was refreshed).
struct Tokens {
    fresh: AtomicU32,
}

impl TokenSource for Tokens {
    fn token(&self) -> n0te_cloud::Result<String> {
        Ok(if self.fresh.load(Ordering::Relaxed) > 0 { "good".into() } else { "old".into() })
    }
    fn invalidate(&self) {
        self.fresh.fetch_add(1, Ordering::Relaxed);
    }
}

// --- fake Google Drive ---------------------------------------------------------------------

#[derive(Clone, Debug)]
struct DFile {
    name: String,
    parent: String,
    folder: bool,
    data: Vec<u8>,
    modified: u64,
    created: u64,
    version: u64,
}

#[derive(Default)]
struct Drive {
    files: Mutex<BTreeMap<String, DFile>>,
    sessions: Mutex<HashMap<String, (Option<String>, String, String)>>,
    clock: AtomicU64,
    next: AtomicU64,
    /// Answer the next n API requests with 429.
    throttle: AtomicU32,
    port: AtomicU32,
    requests: AtomicU32,
    /// Files anyone may read who knows the id.
    shared: Mutex<BTreeSet<String>>,
    /// The account's school doesn't allow links.
    no_links: AtomicU32,
    /// Shared files are answered with a web page (a warning, a limit).
    page: AtomicU32,
}

impl Drive {
    fn tick(&self) -> u64 {
        1_800_000_000 + self.clock.fetch_add(1, Ordering::Relaxed)
    }

    fn new_file(&self, name: &str, parent: &str, folder: bool, data: Vec<u8>) -> String {
        let id = format!("file{:06}", self.next.fetch_add(1, Ordering::Relaxed));
        let t = self.tick();
        self.files.lock().unwrap().insert(id.clone(), DFile { name: name.into(), parent: parent.into(), folder, data, modified: t, created: t, version: 1 });
        id
    }

    fn meta(id: &str, f: &DFile) -> serde_json::Value {
        serde_json::json!({
            "id": id, "name": f.name, "size": f.data.len().to_string(), "modifiedTime": rfc3339(f.modified),
            "createdTime": rfc3339(f.created), "version": f.version.to_string(),
            "mimeType": if f.folder { "application/vnd.google-apps.folder" } else { "application/octet-stream" },
        })
    }

    fn handle(&self, r: &Req) -> Resp {
        self.requests.fetch_add(1, Ordering::Relaxed);
        if let Some(sid) = r.path.strip_prefix("/upload-session/") {
            let s = self.sessions.lock().unwrap().remove(sid);
            let Some((id, name, parent)) = s else { return empty(404) };
            let id = match id {
                Some(id) => {
                    let mut files = self.files.lock().unwrap();
                    let f = files.get_mut(&id).unwrap();
                    f.data = r.body.clone();
                    f.version += 1;
                    f.modified = self.tick();
                    id
                }
                None => self.new_file(&name, &parent, false, r.body.clone()),
            };
            return json(200, serde_json::json!({ "id": id }));
        }
        if r.path == "/download" || r.path == "/uc" {
            assert!(!r.headers.contains_key("authorization") && !r.headers.contains_key("cookie"), "without an account");
            let id = &r.query["id"];
            if self.page.load(Ordering::Relaxed) > 0 && r.path == "/download" {
                return Resp { status: 200, headers: vec![("Content-Type".into(), "text/html; charset=utf-8".into())], body: b"<html>Virus scan warning</html>".to_vec() };
            }
            return match self.files.lock().unwrap().get(id).filter(|_| self.shared.lock().unwrap().contains(id)) {
                Some(f) => Resp { status: 200, headers: vec![("content-type".into(), "application/octet-stream".into())], body: f.data.clone() },
                None => empty(404),
            };
        }
        if r.headers.get("authorization").map(String::as_str) != Some("Bearer good") {
            return json(401, serde_json::json!({"error": {"message": "Invalid Credentials"}}));
        }
        if self.throttle.load(Ordering::Relaxed) > 0 {
            self.throttle.fetch_sub(1, Ordering::Relaxed);
            return Resp { status: 429, headers: vec![("retry-after".into(), "0".into())], body: b"{}".to_vec() };
        }
        let p = r.path.as_str();
        match (r.method.as_str(), p) {
            ("GET", "/drive/v3/files") => {
                let q = r.query.get("q").cloned().unwrap_or_default();
                let grab = |pat: &str| q.split(pat).nth(1).and_then(|rest| rest.split('\'').next()).map(str::to_string);
                let name = grab("name='");
                let parent = q.split("' in parents").next().and_then(|s| s.rsplit('\'').next()).map(str::to_string);
                let folders_only = q.contains("mimeType='application/vnd.google-apps.folder'");
                let files_only = q.contains("mimeType!='");
                let files = self.files.lock().unwrap();
                let all: Vec<serde_json::Value> = files
                    .iter()
                    .filter(|(_, f)| name.as_ref().is_none_or(|n| &f.name == n))
                    .filter(|(_, f)| parent.as_ref().is_none_or(|p| &f.parent == p))
                    .filter(|(_, f)| !(folders_only && !f.folder) && !(files_only && f.folder))
                    .map(|(id, f)| Self::meta(id, f))
                    .collect();
                // Pages of three, to make n0te follow nextPageToken.
                let start: usize = r.query.get("pageToken").and_then(|t| t.parse().ok()).unwrap_or(0);
                let page: Vec<_> = all.iter().skip(start).take(3).cloned().collect();
                let mut v = serde_json::json!({ "files": page });
                if start + 3 < all.len() {
                    v["nextPageToken"] = serde_json::json!((start + 3).to_string());
                }
                json(200, v)
            }
            ("POST", "/drive/v3/files") => {
                let m: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
                let parent = m["parents"][0].as_str().unwrap();
                let parent = if parent == "root" { "root" } else { parent };
                let id = self.new_file(m["name"].as_str().unwrap(), parent, m["mimeType"] == "application/vnd.google-apps.folder", vec![]);
                json(200, serde_json::json!({ "id": id }))
            }
            ("POST", _) if p.starts_with("/drive/v3/files/") && p.ends_with("/permissions") => {
                let id = p.trim_start_matches("/drive/v3/files/").trim_end_matches("/permissions").to_string();
                let m: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
                assert!(m["type"] == "anyone" && m["role"] == "reader");
                if self.no_links.load(Ordering::Relaxed) > 0 {
                    return json(403, serde_json::json!({"error": {"message": "The user does not have sufficient permissions", "errors": [{"reason": "publishOutNotPermitted"}]}}));
                }
                self.shared.lock().unwrap().insert(id);
                json(200, serde_json::json!({ "id": "anyoneWithLink" }))
            }
            ("POST", "/upload/drive/v3/files") if r.query.get("uploadType").map(String::as_str) == Some("multipart") => {
                let ct = r.headers.get("content-type").unwrap();
                let boundary = ct.split("boundary=").nth(1).unwrap();
                let sep = format!("--{boundary}");
                let body = &r.body;
                let find = |hay: &[u8], needle: &[u8], from: usize| hay[from..].windows(needle.len()).position(|w| w == needle).map(|i| i + from);
                let p1 = find(body, b"\r\n\r\n", 0).unwrap() + 4;
                let e1 = find(body, format!("\r\n{sep}").as_bytes(), p1).unwrap();
                let meta: serde_json::Value = serde_json::from_slice(&body[p1..e1]).unwrap();
                let p2 = find(body, b"\r\n\r\n", e1).unwrap() + 4;
                let e2 = find(body, format!("\r\n{sep}--").as_bytes(), p2).unwrap();
                let id = self.new_file(meta["name"].as_str().unwrap(), meta["parents"][0].as_str().unwrap(), false, body[p2..e2].to_vec());
                json(200, serde_json::json!({ "id": id }))
            }
            ("POST", "/upload/drive/v3/files") => {
                let m: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
                let sid = format!("s{}", self.next.fetch_add(1, Ordering::Relaxed));
                self.sessions.lock().unwrap().insert(sid.clone(), (None, m["name"].as_str().unwrap().into(), m["parents"][0].as_str().unwrap().into()));
                Resp { status: 200, headers: vec![("location".into(), format!("http://127.0.0.1:{}/upload-session/{sid}", self.port.load(Ordering::Relaxed)))], body: vec![] }
            }
            ("PATCH", _) if p.starts_with("/upload/drive/v3/files/") => {
                let id = p.trim_start_matches("/upload/drive/v3/files/").to_string();
                if !self.files.lock().unwrap().contains_key(&id) {
                    return json(404, serde_json::json!({"error": {"message": "File not found"}}));
                }
                if r.query.get("uploadType").map(String::as_str) == Some("resumable") {
                    let sid = format!("s{}", self.next.fetch_add(1, Ordering::Relaxed));
                    self.sessions.lock().unwrap().insert(sid.clone(), (Some(id), String::new(), String::new()));
                    return Resp { status: 200, headers: vec![("location".into(), format!("http://127.0.0.1:{}/upload-session/{sid}", self.port.load(Ordering::Relaxed)))], body: vec![] };
                }
                let t = self.tick();
                let mut files = self.files.lock().unwrap();
                let f = files.get_mut(&id).unwrap();
                f.data = r.body.clone();
                f.version += 1;
                f.modified = t;
                json(200, serde_json::json!({ "id": id }))
            }
            ("GET", "/drive/v3/about") => {
                let used: usize = self.files.lock().unwrap().values().map(|f| f.data.len()).sum();
                json(200, serde_json::json!({ "storageQuota": { "limit": "16106127360", "usage": used.to_string() }, "user": { "emailAddress": "anna@example.org", "displayName": "Anna" } }))
            }
            ("GET", _) if p.starts_with("/drive/v3/files/") => {
                let id = p.trim_start_matches("/drive/v3/files/");
                match self.files.lock().unwrap().get(id) {
                    Some(f) if r.query.get("alt").map(String::as_str) == Some("media") => Resp { status: 200, headers: vec![], body: f.data.clone() },
                    _ => json(404, serde_json::json!({"error": {"message": "File not found"}})),
                }
            }
            ("DELETE", _) if p.starts_with("/drive/v3/files/") => {
                let id = p.trim_start_matches("/drive/v3/files/");
                if self.files.lock().unwrap().remove(id).is_some() { empty(204) } else { json(404, serde_json::json!({})) }
            }
            _ => json(400, serde_json::json!({"error": {"message": format!("unexpected {} {}", r.method, r.path)}})),
        }
    }
}

fn fake_drive() -> (Arc<Drive>, String) {
    let d = Arc::new(Drive::default());
    let h = d.clone();
    let port = serve(Arc::new(move |r| h.handle(r)));
    d.port.store(port as u32, Ordering::Relaxed);
    (d, format!("http://127.0.0.1:{port}"))
}

fn exercise(b: &dyn Backend) {
    assert!(b.list("objects").unwrap().is_empty());
    assert_eq!(b.get("objects/a1").unwrap(), None);
    for i in 0..7 {
        b.put(&format!("objects/o{i}"), format!("data {i}").as_bytes()).unwrap();
    }
    b.put("vault.json", b"{\"v\":1}").unwrap();
    let mut names: Vec<String> = b.list("objects").unwrap().into_iter().map(|e| e.name).collect();
    names.sort();
    assert_eq!(names, (0..7).map(|i| format!("o{i}")).collect::<Vec<_>>(), "all pages listed");
    assert_eq!(b.get("objects/o3").unwrap().unwrap(), b"data 3");
    let tag = b.list("objects").unwrap().into_iter().find(|e| e.name == "o3").unwrap().tag;
    b.put("objects/o3", b"replaced").unwrap();
    assert_eq!(b.get("objects/o3").unwrap().unwrap(), b"replaced");
    let e = b.list("objects").unwrap().into_iter().find(|e| e.name == "o3").unwrap();
    assert_ne!(e.tag, tag);
    assert_eq!(e.size, 8);
    assert_eq!(b.list("").unwrap().into_iter().map(|e| e.name).collect::<Vec<_>>(), vec!["vault.json"]);
    b.delete("objects/o3").unwrap();
    b.delete("objects/o3").unwrap();
    assert_eq!(b.get("objects/o3").unwrap(), None);
    // A big file goes up in an upload session.
    let big: Vec<u8> = (0..11 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
    b.put("objects/big", &big).unwrap();
    assert_eq!(b.get("objects/big").unwrap().unwrap(), big);
    b.put("objects/big", &big[..5 * 1024 * 1024]).unwrap();
    assert_eq!(b.get("objects/big").unwrap().unwrap().len(), 5 * 1024 * 1024);
    assert!(b.quota().unwrap().is_some_and(|q| q.used > 0));
}

#[test]
fn google_drive_backend_does_what_n0te_needs() {
    let (drive, base) = fake_drive();
    let tokens = Arc::new(Tokens { fresh: AtomicU32::new(0) });
    let g = GDrive::with_base(&base, tokens.clone(), "n0te");
    exercise(&g);
    assert_eq!(tokens.fresh.load(Ordering::Relaxed), 1, "the old token failed once, then a new one was used");
    // The folder layout: n0te/ in My Drive with its subfolder.
    let files = drive.files.lock().unwrap().clone();
    let root = files.iter().find(|(_, f)| f.folder && f.name == "n0te" && f.parent == "root").expect("app folder").0.clone();
    assert!(files.values().any(|f| f.folder && f.name == "objects" && f.parent == root));
    drop(files);
    assert_eq!(g.account().unwrap().0, "anna@example.org");

    // Rate limits are waited out.
    drive.throttle.store(2, Ordering::Relaxed);
    g.put("devices/x.head", b"h").unwrap();
    assert_eq!(g.get("devices/x.head").unwrap().unwrap(), b"h");

    // A second device (no remembered ids) finds the same folder and files.
    let g2 = GDrive::with_base(&base, Arc::new(Tokens { fresh: AtomicU32::new(1) }), "n0te");
    assert_eq!(g2.get("devices/x.head").unwrap().unwrap(), b"h");
    // Two files with one name (two devices creating at the same moment): the newest counts.
    let parent = drive.files.lock().unwrap().iter().find(|(_, f)| f.name == "devices").unwrap().0.clone();
    drive.new_file("x.head", &parent, false, b"newer".to_vec());
    let g3 = GDrive::with_base(&base, Arc::new(Tokens { fresh: AtomicU32::new(1) }), "n0te");
    assert_eq!(g3.get("devices/x.head").unwrap().unwrap(), b"newer");
    assert_eq!(g3.list("devices").unwrap().len(), 1, "listed once");
    // A file deleted by another device: get says None, put makes it again.
    let id = drive.files.lock().unwrap().iter().find(|(_, f)| f.data == b"newer").unwrap().0.clone();
    drive.files.lock().unwrap().remove(&id);
    let id2 = drive.files.lock().unwrap().iter().find(|(_, f)| f.name == "x.head").unwrap().0.clone();
    drive.files.lock().unwrap().remove(&id2);
    assert_eq!(g3.get("devices/x.head").unwrap(), None);
    g3.put("devices/x.head", b"again").unwrap();
    assert_eq!(g2.get("devices/x.head").unwrap().unwrap(), b"again");
}

#[test]
fn a_file_shared_by_link_is_read_without_an_account() {
    let (drive, base) = fake_drive();
    let g = GDrive::with_base(&base, Arc::new(Tokens { fresh: AtomicU32::new(1) }), "n0te");
    let from = [format!("{base}/download"), format!("{base}/uc")];
    let from: Vec<&str> = from.iter().map(String::as_str).collect();
    let read = |id: &str, max: u64| {
        let mut b = Vec::new();
        read_shared(&from, id, max, &mut b).map(|n| n.map(|n| (n as usize == b.len()).then_some(b).unwrap()))
    };
    let data: Vec<u8> = (0..6 * 1024 * 1024).map(|i| (i % 253) as u8).collect();
    let id = g.publish("friends/ab12", &data).unwrap();
    assert_eq!(read(&id, data.len() as u64).unwrap().unwrap(), data);
    // Never more than was announced.
    assert!(read(&id, data.len() as u64 - 1).is_err());
    // A web page instead of the file is no file: the other address is tried, and else it failed.
    drive.page.store(1, Ordering::Relaxed);
    assert_eq!(read(&id, u64::MAX).unwrap().unwrap(), data);
    assert!(read_shared(&from[..1], &id, u64::MAX, &mut Vec::new()).is_err());
    drive.page.store(0, Ordering::Relaxed);
    // Other files of the account aren't readable that way; ids that aren't any go nowhere.
    g.put("friends/own", b"x").unwrap();
    let own = drive.files.lock().unwrap().iter().find(|(_, f)| f.name == "own").unwrap().0.clone();
    assert_eq!(read(&own, 10).unwrap(), None);
    for bad in ["", "short", "../../../etc/passwd", "file000001&x=y", "file000001/x"] {
        assert!(read(bad, 10).is_err(), "{bad}");
    }
    g.delete("friends/ab12").unwrap();
    assert_eq!(read(&id, u64::MAX).unwrap(), None, "gone");
    // An account that doesn't allow links: nothing stays lying there.
    drive.no_links.store(1, Ordering::Relaxed);
    assert!(g.publish("friends/cd34", b"y").is_err());
    assert!(!drive.files.lock().unwrap().values().any(|f| f.name == "cd34"));
}

// --- fake OneDrive (Graph) -----------------------------------------------------------------

#[derive(Default)]
struct Graph {
    items: Mutex<BTreeMap<String, (Vec<u8>, u64, u64)>>,
    folders: Mutex<std::collections::BTreeSet<String>>,
    sessions: Mutex<HashMap<String, (String, Vec<u8>)>>,
    clock: AtomicU64,
    port: AtomicU32,
    chunks: AtomicU32,
}

impl Graph {
    fn handle(&self, r: &Req) -> Resp {
        let port = self.port.load(Ordering::Relaxed);
        if let Some(path) = r.path.strip_prefix("/download/") {
            return match self.items.lock().unwrap().get(&dec(path)) {
                Some(it) => Resp { status: 200, headers: vec![], body: it.0.clone() },
                None => empty(404),
            };
        }
        if let Some(sid) = r.path.strip_prefix("/upload/") {
            if r.headers.contains_key("authorization") {
                return json(401, serde_json::json!({"error": {"message": "no auth on upload URLs"}}));
            }
            self.chunks.fetch_add(1, Ordering::Relaxed);
            let range = r.headers.get("content-range").cloned().unwrap_or_default();
            let (span, total) = range.trim_start_matches("bytes ").split_once('/').unwrap();
            let (start, end) = span.split_once('-').unwrap();
            let (start, end, total): (usize, usize, usize) = (start.parse().unwrap(), end.parse().unwrap(), total.parse().unwrap());
            let mut sessions = self.sessions.lock().unwrap();
            let s = sessions.get_mut(sid).unwrap();
            assert_eq!(s.1.len(), start, "chunks in order");
            assert_eq!(end + 1 - start, r.body.len());
            assert!(r.body.len() % (320 * 1024) == 0 || end + 1 == total, "chunks are multiples of 320 KiB");
            s.1.extend_from_slice(&r.body);
            if s.1.len() == total {
                let (path, data) = sessions.remove(sid).unwrap();
                let t = 1_800_000_000 + self.clock.fetch_add(1, Ordering::Relaxed);
                self.items.lock().unwrap().insert(path, (data, t, t));
                return json(201, serde_json::json!({"id": "x"}));
            }
            return json(202, serde_json::json!({"nextExpectedRanges": [format!("{}-", s.1.len())]}));
        }
        if r.headers.get("authorization").map(String::as_str) != Some("Bearer good") {
            return json(401, serde_json::json!({"error": {"code": "InvalidAuthenticationToken", "message": "expired"}}));
        }
        match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/v1.0/me") => return json(200, serde_json::json!({"displayName": "Ben", "mail": null, "userPrincipalName": "ben@example.com"})),
            ("GET", "/v1.0/me/drive") => {
                let used: usize = self.items.lock().unwrap().values().map(|i| i.0.len()).sum();
                return json(200, serde_json::json!({"quota": {"used": used, "total": 5_368_709_120u64}}));
            }
            _ => {}
        }
        let rest = r.path.strip_prefix("/v1.0/me/drive/special/approot").expect("app folder path");
        if rest == "/children" {
            if r.method == "POST" {
                let m: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
                let name = m["name"].as_str().unwrap().to_string();
                return if self.folders.lock().unwrap().insert(name) { json(201, serde_json::json!({})) } else { json(409, serde_json::json!({"error": {"message": "nameAlreadyExists"}})) };
            }
            return self.children("", r, port);
        }
        let rest = rest.strip_prefix(":/").expect("path form");
        let (path, tail) = rest.split_once(':').unwrap_or((rest, ""));
        let path = dec(path);
        match (r.method.as_str(), tail) {
            ("GET", "/children") => {
                if !self.folders.lock().unwrap().contains(&path) {
                    return json(404, serde_json::json!({"error": {"code": "itemNotFound"}}));
                }
                self.children(&path, r, port)
            }
            ("PUT", "/content") if r.query.get("@microsoft.graph.conflictBehavior").map(String::as_str) == Some("fail") && self.items.lock().unwrap().contains_key(&path) => {
                json(409, serde_json::json!({"error": {"code": "nameAlreadyExists"}}))
            }
            ("GET", "") => match self.items.lock().unwrap().get(&path) {
                Some(_) => json(200, serde_json::json!({"id": "x"})),
                None => json(404, serde_json::json!({"error": {"code": "itemNotFound"}})),
            },
            ("PUT", "/content") => {
                assert!(r.body.len() <= 4 << 20, "simple uploads are at most 4 MB");
                if let Some((d, _)) = path.rsplit_once('/') {
                    self.folders.lock().unwrap().insert(d.to_string());
                }
                let t = 1_800_000_000 + self.clock.fetch_add(1, Ordering::Relaxed);
                self.items.lock().unwrap().insert(path, (r.body.clone(), t, t));
                json(201, serde_json::json!({"id": "x"}))
            }
            ("GET", "/content") => {
                if self.items.lock().unwrap().contains_key(&path) {
                    Resp { status: 302, headers: vec![("location".into(), format!("http://127.0.0.1:{port}/download/{}", n0te_cloud::backend::http::enc(&path)))], body: vec![] }
                } else {
                    json(404, serde_json::json!({"error": {"code": "itemNotFound"}}))
                }
            }
            ("DELETE", "") => {
                if self.items.lock().unwrap().remove(&path).is_some() { empty(204) } else { json(404, serde_json::json!({"error": {"code": "itemNotFound"}})) }
            }
            ("POST", "/createUploadSession") => {
                if let Some((d, _)) = path.rsplit_once('/') {
                    self.folders.lock().unwrap().insert(d.to_string());
                }
                let sid = format!("u{}", self.clock.fetch_add(1, Ordering::Relaxed));
                self.sessions.lock().unwrap().insert(sid.clone(), (path, Vec::new()));
                json(200, serde_json::json!({"uploadUrl": format!("http://127.0.0.1:{port}/upload/{sid}")}))
            }
            _ => json(400, serde_json::json!({"error": {"message": format!("unexpected {} {}", r.method, r.path)}})),
        }
    }

    fn children(&self, dir: &str, r: &Req, port: u32) -> Resp {
        let items = self.items.lock().unwrap();
        let mut all: Vec<serde_json::Value> = items
            .iter()
            .filter(|(p, _)| p.rsplit_once('/').map(|(d, _)| d).unwrap_or("") == dir)
            .map(|(p, (d, t, v))| serde_json::json!({"name": p.rsplit('/').next().unwrap(), "size": d.len(), "lastModifiedDateTime": rfc3339(*t), "eTag": format!("\"{{E}},{v}\""), "file": {}}))
            .collect();
        if dir.is_empty() {
            for f in self.folders.lock().unwrap().iter() {
                all.push(serde_json::json!({"name": f, "folder": {"childCount": 0}}));
            }
        }
        let skip: usize = r.query.get("skip").and_then(|s| s.parse().ok()).unwrap_or(0);
        let page: Vec<_> = all.iter().skip(skip).take(4).cloned().collect();
        let mut v = serde_json::json!({ "value": page });
        if skip + 4 < all.len() {
            v["@odata.nextLink"] = serde_json::json!(format!("http://127.0.0.1:{port}{}?skip={}", r.path, skip + 4));
        }
        json(200, v)
    }
}

fn fake_graph() -> (Arc<Graph>, String) {
    let g = Arc::new(Graph::default());
    let h = g.clone();
    let port = serve(Arc::new(move |r| h.handle(r)));
    g.port.store(port as u32, Ordering::Relaxed);
    (g, format!("http://127.0.0.1:{port}/v1.0"))
}

#[test]
fn onedrive_backend_does_what_n0te_needs() {
    let (graph, base) = fake_graph();
    let tokens = Arc::new(Tokens { fresh: AtomicU32::new(0) });
    let o = OneDrive::with_base(&base, tokens.clone());
    o.ensure_dir("objects").unwrap();
    o.ensure_dir("objects").unwrap();
    exercise(&o);
    assert!(tokens.fresh.load(Ordering::Relaxed) >= 1);
    assert!(graph.chunks.load(Ordering::Relaxed) >= 3, "the 11 MB file went up in pieces");
    assert_eq!(o.account().unwrap().0, "ben@example.com");
}

#[test]
fn two_devices_sync_through_fake_google_drive_and_onedrive() {
    for provider in ["google", "onedrive"] {
        let make: Box<dyn Fn() -> Arc<dyn Backend>> = if provider == "google" {
            let (_d, base) = fake_drive();
            Box::new(move || Arc::new(GDrive::with_base(&base, Arc::new(Tokens { fresh: AtomicU32::new(1) }), "n0te")))
        } else {
            let (_g, base) = fake_graph();
            Box::new(move || Arc::new(OneDrive::with_base(&base, Arc::new(Tokens { fresh: AtomicU32::new(1) }))))
        };
        let (a_backend, b_backend) = (make(), make());
        let (vf, key, _) = repo::create_vault(&*a_backend, true, 1_800_000_000).unwrap().unwrap();
        let (ra, rb) = (std::env::temp_dir().join(format!("n0te-http-a-{}", n0te_cloud::crypto::random_token(6))), std::env::temp_dir().join(format!("n0te-http-b-{}", n0te_cloud::crypto::random_token(6))));
        let (la, lb) = (n0te_core::store::Library::open(&ra).unwrap(), n0te_core::store::Library::open(&rb).unwrap());
        let a = Repo::new(a_backend, key.clone(), &vf.id, "laptop", "Laptop", &ra.join("cloud"));
        let b = Repo::new(b_backend, key.clone(), &vf.id, "ipad", "iPad", &rb.join("cloud"));
        let nb = la.create_notebook("Über die Cloud").unwrap();
        let (_, s) = nb.add_sheet(None, 0, &n0te_core::notebook::SheetSpec::a4(n0te_core::notebook::Background::Dots)).unwrap();
        la.save_notebook(&nb).unwrap();
        let sh = la.load_sheet(&nb.id(), &s).unwrap();
        sh.add_stroke(n0te_core::ink::Brush::default(), &[n0te_core::ink::InkPoint { x: 1.0, y: 1.0, pressure: 0.4, t_ms: 0 }, n0te_core::ink::InkPoint { x: 9.0, y: 4.0, pressure: 0.6, t_ms: 8 }]).unwrap();
        la.save_sheet(&nb.id(), &s, &sh).unwrap();
        a.push(&la, true, 1_800_000_010).unwrap();
        let r = b.pull(&lb, true).unwrap();
        assert!(r.errors.is_empty(), "{provider}: {:?}", r.errors);
        assert_eq!(lb.load_notebook(&nb.id()).unwrap().title(), "Über die Cloud", "{provider}");
        assert_eq!(lb.load_sheet(&nb.id(), &s).unwrap().len(), 1);
        let bak = b.backup(&lb, "Test", true, true, 1_800_000_020).unwrap();
        assert_eq!(a.backups().unwrap()[0].file, bak.file);
        assert_eq!(a.gc(1_900_000_000, repo::GC_GRACE).unwrap(), 0, "{provider}: everything is still needed");
        let _ = std::fs::remove_dir_all(ra);
        let _ = std::fs::remove_dir_all(rb);
    }
}

// --- signing in ----------------------------------------------------------------------------

#[derive(Default)]
struct TokenServer {
    challenge: Mutex<String>,
    exchanged: AtomicU32,
    refreshed: AtomicU32,
}

fn fake_tokens() -> (Arc<TokenServer>, u16) {
    let t = Arc::new(TokenServer::default());
    let h = t.clone();
    let port = serve(Arc::new(move |r: &Req| {
        assert_eq!(r.path, "/token");
        assert_eq!(r.headers.get("content-type").map(String::as_str), Some("application/x-www-form-urlencoded"));
        let form: HashMap<String, String> = String::from_utf8_lossy(&r.body).split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (dec(k), dec(v))).collect();
        assert_eq!(form["client_id"], "cid");
        assert_eq!(form.get("client_secret").map(String::as_str), Some("sec"));
        match form["grant_type"].as_str() {
            "authorization_code" => {
                if form["code"] != "the-code" {
                    return json(400, serde_json::json!({"error": "invalid_grant", "error_description": "bad code"}));
                }
                use sha2::Digest;
                let challenge = data_encoding::BASE64URL_NOPAD.encode(&sha2::Sha256::digest(form["code_verifier"].as_bytes()));
                if challenge != *h.challenge.lock().unwrap() {
                    return json(400, serde_json::json!({"error": "invalid_grant", "error_description": "PKCE"}));
                }
                assert!(form["redirect_uri"].starts_with("http://127.0.0.1:"));
                h.exchanged.fetch_add(1, Ordering::Relaxed);
                let claims = data_encoding::BASE64URL_NOPAD.encode(br#"{"email":"anna@example.org","name":"Anna"}"#);
                json(200, serde_json::json!({"access_token": "a1", "refresh_token": "r1", "expires_in": 3599, "id_token": format!("h.{claims}.s")}))
            }
            "refresh_token" => {
                h.refreshed.fetch_add(1, Ordering::Relaxed);
                if form["refresh_token"] == "revoked" {
                    return json(400, serde_json::json!({"error": "invalid_grant", "error_description": "Token has been expired or revoked."}));
                }
                json(200, serde_json::json!({"access_token": "a2", "expires_in": 3599}))
            }
            g => json(400, serde_json::json!({"error": format!("grant {g}")})),
        }
    }));
    (t, port)
}

fn test_provider(port: u16) -> Provider {
    Provider {
        kind: Kind::Google,
        auth_url: format!("http://127.0.0.1:{port}/auth"),
        token_url: format!("http://127.0.0.1:{port}/token"),
        client_id: "cid".into(),
        client_secret: Some("sec".into()),
        scope: "drive.file".into(),
        host: "127.0.0.1",
        extra: vec![("access_type".into(), "offline".into())],
    }
}

fn param(url: &str, k: &str) -> String {
    url.split('?').nth(1).unwrap().split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| dec(v))).unwrap()
}

#[test]
fn signing_in_with_pkce_and_a_loopback_redirect() {
    let (server, port) = fake_tokens();
    let pending = oauth::begin(test_provider(port)).unwrap();
    let url = pending.url.clone();
    assert_eq!(param(&url, "code_challenge_method"), "S256");
    assert_eq!(param(&url, "access_type"), "offline");
    *server.challenge.lock().unwrap() = param(&url, "code_challenge");
    let redirect = param(&url, "redirect_uri");
    let state = param(&url, "state");
    let waiter = std::thread::spawn(move || pending.wait(std::time::Duration::from_secs(20), &std::sync::atomic::AtomicBool::new(false)));
    // The browser: first something unrelated, then the provider's redirect.
    let c = n0te_cloud::backend::http::client();
    assert_eq!(c.get(format!("{redirect}favicon.ico")).send().unwrap().status(), 404);
    let page = c.get(format!("{redirect}?state={state}&code=the-code&scope=x")).send().unwrap();
    assert_eq!(page.status(), 200);
    assert!(page.text().unwrap().contains("Verbunden"));
    let tok = waiter.join().unwrap().unwrap();
    assert_eq!((tok.access.as_str(), tok.refresh.as_str(), tok.email.as_str(), tok.name.as_str()), ("a1", "r1", "anna@example.org", "Anna"));
    assert!(tok.expires > 1_700_000_000);
    assert_eq!(server.exchanged.load(Ordering::Relaxed), 1);

    // Refreshing keeps the refresh token when the provider sends none.
    let p = test_provider(port);
    let t2 = oauth::refresh(&p, "r1").unwrap();
    assert_eq!((t2.access.as_str(), t2.refresh.as_str()), ("a2", "r1"));
    let e = oauth::refresh(&p, "revoked").unwrap_err();
    assert!(matches!(e, n0te_cloud::Error::Auth(_)), "{e}");
}

#[test]
fn a_forged_or_refused_sign_in_fails_cleanly() {
    let (_server, port) = fake_tokens();
    let c = n0te_cloud::backend::http::client();
    // Wrong state (another site trying to slip in its code): refused, and the sign-in goes on;
    // the real answer still gets through.
    let pending = oauth::begin(test_provider(port)).unwrap();
    let (redirect, state) = (param(&pending.url, "redirect_uri"), param(&pending.url, "state"));
    let w = std::thread::spawn(move || pending.wait(std::time::Duration::from_secs(20), &std::sync::atomic::AtomicBool::new(false)));
    let page = c.get(format!("{redirect}?state=forged&code=the-code")).send().unwrap();
    assert_eq!(page.status(), 400);
    assert_eq!(c.get(format!("{redirect}?code=the-code")).send().unwrap().status(), 400, "no state at all: same");
    let page = c.get(format!("{redirect}?state={state}&code=wrong-code")).send().unwrap();
    assert!(page.text().unwrap().contains("Verbunden"), "the provider's answer is taken");
    // (The token endpoint refuses that code: PKCE and the code are checked there.)
    assert!(matches!(w.join().unwrap(), Err(n0te_cloud::Error::Auth(_))));
    // The user said no.
    let pending = oauth::begin(test_provider(port)).unwrap();
    let (redirect, state) = (param(&pending.url, "redirect_uri"), param(&pending.url, "state"));
    let w = std::thread::spawn(move || pending.wait(std::time::Duration::from_secs(20), &std::sync::atomic::AtomicBool::new(false)));
    c.get(format!("{redirect}?state={state}&error=access_denied")).send().unwrap();
    assert!(matches!(w.join().unwrap(), Err(n0te_cloud::Error::Cancelled)));
    // Cancelled from n0te while waiting.
    let pending = oauth::begin(test_provider(port)).unwrap();
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let c2 = cancel.clone();
    let w = std::thread::spawn(move || pending.wait(std::time::Duration::from_secs(20), &c2));
    std::thread::sleep(std::time::Duration::from_millis(200));
    cancel.store(true, Ordering::Relaxed);
    assert!(matches!(w.join().unwrap(), Err(n0te_cloud::Error::Cancelled)));
}
