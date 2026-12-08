//! The model's files: which (pinned to one revision, each with its SHA-256), where they live,
//! and getting them once with one tap (a download of about 120 MB, checked before it is used).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::{Error, Result};

/// Pix2Text-MFR 1.5 (MIT licence, by breezedeus): TrOCR retrained on formula pictures, printed
/// and handwritten; the encoder reads the picture, the decoder writes LaTeX token by token.
pub const NAME: &str = "Pix2Text-MFR 1.5";
pub const FOLDER: &str = "pix2text-mfr-1.5";
const BASE: &str = "https://huggingface.co/breezedeus/pix2text-mfr-1.5/resolve/1cef9f0bdcd6a4c63df7de1311fb0894593340cc";

/// (file, size in bytes, SHA-256 hex). The small JSON files are checked by size only after the
/// download (they are read as data; the big ones carry the model and are hashed).
pub const FILES: [(&str, u64, &str); 3] = [
    ("encoder_model.onnx", 87_510_770, "080a3f660f08bc9ebcacdd96e34be6b6400f8c7e62d7cd0dd8251badc37f610b"),
    ("decoder_model.onnx", 32_026_253, "917deb98e91a0453c5f234f58a0f32f9fb037de8527c7eb4ed394daf9e692f2a"),
    ("tokenizer.json", 113_168, "4ffbeb2143e6a38324bb6111b7a8109530d38a076a8439aa5777535f0a32758a"),
];

/// All files together (what the download costs).
pub fn total_bytes() -> u64 {
    FILES.iter().map(|f| f.1).sum()
}

/// The model's folder under `models` (e.g. `<library>/models` on a computer, the app's files on
/// Android).
pub fn dir(models: &Path) -> PathBuf {
    models.join(FOLDER)
}

/// Whether every file is there in full (sizes; the hashes were checked when they came).
pub fn installed(dir: &Path) -> bool {
    FILES.iter().all(|(f, size, _)| std::fs::metadata(dir.join(f)).is_ok_and(|m| m.len() == *size))
}

/// Deletes the model (frees about 120 MB).
pub fn remove(dir: &Path) -> Result<()> {
    crate::forget();
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Io(e.to_string())),
        _ => Ok(()),
    }
}

/// Downloads what is missing into `dir` (each file to `.part`, hashed while it comes, renamed
/// once it checks out). `progress(done, total)` in bytes; `cancel` stops it between chunks.
pub fn install(dir: &Path, progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<()> {
    install_from(BASE, &FILES, dir, progress, cancel)
}

/// [`install`] of `files` from another place (tests serve small files on 127.0.0.1).
pub fn install_from(base: &str, files: &[(&str, u64, &str)], dir: &Path, progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| Error::Io(e.to_string()))?;
    let total: u64 = files.iter().map(|f| f.1).sum();
    let mut done = 0u64;
    for &(name, size, sha) in files {
        let path = dir.join(name);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == size) {
            done += size;
            progress(done, total);
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let r = fetch(base, name, size, sha, &part, &path, done, total, progress, cancel);
        if r.is_err() {
            // Nothing half-loaded stays behind (up to 87 MB).
            let _ = std::fs::remove_file(&part);
        }
        r?;
        done += size;
        progress(done, total);
    }
    Ok(())
}

/// One file to `part`, checked, then renamed to `path`.
#[allow(clippy::too_many_arguments)]
fn fetch(base: &str, name: &str, size: u64, sha: &str, part: &Path, path: &Path, done: u64, total: u64, progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<()> {
    {
        let mut resp = client().get(format!("{base}/{name}")).send().map_err(|e| Error::Net(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(Error::Net(format!("{name}: HTTP {}", resp.status().as_u16())));
        }
        let mut out = std::fs::File::create(part).map_err(|e| Error::Io(e.to_string()))?;
        let mut hash = Sha256::new();
        let mut got = 0u64;
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = resp.read(&mut buf).map_err(|e| Error::Net(e.to_string()))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| Error::Io(e.to_string()))?;
            hash.update(&buf[..n]);
            got += n as u64;
            if got > size {
                break;
            }
            progress(done + got, total);
        }
        out.sync_all().map_err(|e| Error::Io(e.to_string()))?;
        drop(out);
        let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != size || (!sha.is_empty() && hex != sha) {
            return Err(Error::Damaged(name.to_string()));
        }
        std::fs::rename(part, path).map_err(|e| Error::Io(e.to_string()))
    }
}

fn client() -> &'static reqwest::blocking::Client {
    static C: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        reqwest::blocking::Client::builder()
            .user_agent(concat!("n0te/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(20))
            // Per read (reqwest's blocking client): a stalled connection fails within a
            // minute instead of hanging (the download goes on from the last whole file).
            .timeout(std::time::Duration::from_secs(60))
            .tls_backend_preconfigured(tls)
            .build()
            .expect("HTTP client")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    /// Serves `body` for every GET on 127.0.0.1 (as many requests as `n`).
    fn serve(body: Vec<u8>, n: usize) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming().take(n) {
                let mut s = s.unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        at
    }

    fn sha(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn a_download_is_checked_and_a_wrong_file_never_stays() {
        let dir = std::env::temp_dir().join(format!("n0te-formula-{}", std::process::id()));
        let body = b"model bytes".to_vec();
        let good = sha(&body);
        let files = [("m.onnx", body.len() as u64, good.as_str())];
        let base = serve(body.clone(), 1);
        let seen = std::sync::Mutex::new(0u64);
        install_from(&base, &files, &dir, &|d, _| *seen.lock().unwrap() = d, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(dir.join("m.onnx")).unwrap(), body);
        assert_eq!(*seen.lock().unwrap(), body.len() as u64);
        // A file that doesn't match its hash is thrown away, nothing half is left.
        let files = [("n.onnx", body.len() as u64, "00")];
        let base = serve(body, 1);
        assert!(matches!(install_from(&base, &files, &dir, &|_, _| {}, &AtomicBool::new(false)), Err(Error::Damaged(_))));
        assert!(!dir.join("n.onnx").exists() && !dir.join("n.onnx.part").exists());
        // Cancelled: no part file either.
        let files = [("c.onnx", 11, "")];
        let base = serve(b"model bytes".to_vec(), 1);
        assert!(matches!(install_from(&base, &files, &dir, &|_, _| {}, &AtomicBool::new(true)), Err(Error::Cancelled)));
        assert!(!dir.join("c.onnx.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
