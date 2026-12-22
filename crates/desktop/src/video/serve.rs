//! Local video files for the player (n0te Laptop / Tablet): n0te's player page (core
//! `video::player::PLAYER_HTML`) and the file, served from 127.0.0.1 on a port of its own under
//! a path of 128 random bits that only the player is told. Every engine plays it the same way
//! (seeking asks for parts of the file: `Range`). Nothing else is served: no listing, no other
//! file, no other method than GET and HEAD; a page that doesn't know the path gets 404.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use n0te_core::video::player;

struct Server {
    port: u16,
    /// Secret path → the file and its type.
    files: Mutex<HashMap<String, (PathBuf, &'static str)>>,
}

static SERVER: OnceLock<Option<Server>> = OnceLock::new();

fn server() -> Option<&'static Server> {
    SERVER
        .get_or_init(|| {
            let listener = TcpListener::bind("127.0.0.1:0").ok()?;
            let port = listener.local_addr().ok()?.port();
            std::thread::Builder::new()
                .name("n0te-video".into())
                .spawn(move || {
                    for stream in listener.incoming().flatten() {
                        let _ = std::thread::Builder::new().name("n0te-video-file".into()).spawn(move || answer(stream));
                    }
                })
                .ok()?;
            Some(Server { port, files: Mutex::new(HashMap::new()) })
        })
        .as_ref()
}

fn secret() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    format!("{:016x}{:016x}", n0te_core::ids::random_u64(now ^ 0x5eed), n0te_core::ids::random_u64(now.rotate_left(17) ^ std::process::id() as u64))
}

/// The address of n0te's player page for the file at `path` (named `name`: its type), or None
/// when nothing can be served here.
pub fn player_url(path: PathBuf, name: &str) -> Option<String> {
    let s = server()?;
    let key = secret();
    let mut files = s.files.lock().unwrap_or_else(|p| p.into_inner());
    // A few files at a time at most (the player plays one).
    if files.len() > 8 {
        files.clear();
    }
    files.insert(key.clone(), (path, player::mime_of(name)));
    Some(format!("http://127.0.0.1:{}/{key}/player.html", s.port))
}

/// The file stops being served (the player closed).
pub fn forget(url: &str) {
    let Some(s) = server() else { return };
    let key = url.split('/').nth(3).unwrap_or("");
    s.files.lock().unwrap_or_else(|p| p.into_inner()).remove(key);
}

fn answer(stream: TcpStream) {
    let end = stream.try_clone();
    reply(stream);
    if let Ok(end) = end {
        close(end);
    }
}

/// Says that the answer is complete, then waits a moment for the player to close its side. A
/// socket closed at once can reset the connection, and the player loses the end of the answer.
fn close(mut stream: TcpStream) {
    if stream.shutdown(std::net::Shutdown::Write).is_err() {
        return;
    }
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut rest = [0u8; 1024];
    while std::time::Instant::now() < until && matches!(stream.read(&mut rest), Ok(n) if n > 0) {}
}

fn reply(stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut out = stream;
    let mut line = String::new();
    if reader.by_ref().take(4096).read_line(&mut line).is_err() {
        return;
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut range: Option<String> = None;
    for _ in 0..64 {
        let mut h = String::new();
        if reader.by_ref().take(8192).read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':')
            && k.trim().eq_ignore_ascii_case("range")
        {
            range = Some(v.trim().to_string());
        }
    }
    let head = method == "HEAD";
    if method != "GET" && !head {
        let _ = out.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let mut seg = target.trim_start_matches('/').splitn(2, '/');
    let (key, file) = (seg.next().unwrap_or(""), seg.next().unwrap_or("").split(['?', '#']).next().unwrap_or(""));
    let found = server().and_then(|s| s.files.lock().unwrap_or_else(|p| p.into_inner()).get(key).cloned());
    let Some((path, mime)) = found.filter(|_| key.len() == 32) else {
        let _ = out.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    const NO_STORE: &str = "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n";
    match file {
        "player.html" => {
            let body = player::PLAYER_HTML.as_bytes();
            let _ = write!(out, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n{NO_STORE}\r\n", body.len());
            if !head {
                let _ = out.write_all(body);
            }
        }
        "video" => {
            let Ok(mut f) = std::fs::File::open(&path) else {
                let _ = out.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                return;
            };
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            let (status, first, last) = match player::byte_range(range.as_deref(), len) {
                Ok(None) => ("200 OK", 0, len.saturating_sub(1)),
                Ok(Some((a, b))) => ("206 Partial Content", a, b),
                Err(()) => {
                    let _ = write!(out, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\n{NO_STORE}\r\n");
                    return;
                }
            };
            let n = if len == 0 { 0 } else { last - first + 1 };
            let content_range = if status.starts_with("206") { format!("Content-Range: bytes {first}-{last}/{len}\r\n") } else { String::new() };
            if write!(out, "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\n{content_range}Content-Length: {n}\r\n{NO_STORE}\r\n").is_err() || head || n == 0 {
                return;
            }
            if f.seek(SeekFrom::Start(first)).is_err() {
                return;
            }
            let _ = std::io::copy(&mut f.take(n), &mut out);
        }
        _ => {
            let _ = out.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(url: &str, range: Option<&str>) -> (String, Vec<u8>) {
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        let r = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
        write!(s, "GET /{path} HTTP/1.1\r\nHost: {host}\r\n{r}\r\n").unwrap();
        let mut all = Vec::new();
        if let Err(e) = s.read_to_end(&mut all) {
            panic!("{path} {range:?}: {e} after {} bytes: {}", all.len(), String::from_utf8_lossy(&all[..all.len().min(80)]));
        }
        let split = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8_lossy(&all[..split]).to_string(), all[split + 4..].to_vec())
    }

    #[test]
    fn the_player_and_its_file_are_served_in_parts_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("n0te-serve-{}", n0te_core::ids::new_id(3)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("v.webm");
        std::fs::write(&file, (0..=255u8).collect::<Vec<_>>()).unwrap();
        let url = player_url(file.clone(), "v.webm").unwrap();
        let (h, body) = get(&url, None);
        assert!(h.starts_with("HTTP/1.1 200") && h.contains("text/html"), "{h}");
        assert_eq!(body, player::PLAYER_HTML.as_bytes());
        let video = url.replace("player.html", "video");
        let (h, body) = get(&video, Some("bytes=10-19"));
        assert!(h.starts_with("HTTP/1.1 206") && h.contains("Content-Range: bytes 10-19/256") && h.contains("video/webm"), "{h}");
        assert_eq!(body, (10..20u8).collect::<Vec<_>>());
        let (h, body) = get(&video, None);
        assert!(h.starts_with("HTTP/1.1 200") && h.contains("Accept-Ranges: bytes"));
        assert_eq!(body.len(), 256);
        assert!(get(&video, Some("bytes=999-")).0.starts_with("HTTP/1.1 416"));
        // Another path, another file, a guess: nothing.
        let port_root = url.split('/').take(3).collect::<Vec<_>>().join("/");
        assert!(get(&format!("{port_root}/"), None).0.starts_with("HTTP/1.1 404"));
        assert!(get(&url.replace("player.html", "../etc/passwd"), None).0.starts_with("HTTP/1.1 404"));
        assert!(get(&format!("{port_root}/0000000000000000aaaaaaaaaaaaaaaa/video"), None).0.starts_with("HTTP/1.1 404"));
        forget(&url);
        assert!(get(&video, None).0.starts_with("HTTP/1.1 404"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
