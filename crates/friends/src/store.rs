//! The folder on disk: one small file per thing, each written whole or not at all, each with a
//! checksum. A damaged file is set aside and costs only itself.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::codec::{dec, enc};
use crate::{Error, Result};

const MAGIC: &[u8; 4] = b"n0f1";

pub(crate) struct Store {
    dir: PathBuf,
    /// Wait until the disk has it (off only in tests with thousands of files).
    durable: bool,
    pub damaged: Vec<String>,
}

pub(crate) fn sum(data: &[u8]) -> [u8; 8] {
    blake3::hash(data).as_bytes()[..8].try_into().expect("8 bytes")
}

impl Store {
    pub(crate) fn open(dir: &Path, durable: bool) -> Result<Store> {
        for d in ["", "friends", "groups", "chats", "out", "codes", "pending"] {
            let d = dir.join(d);
            fs::create_dir_all(&d)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&d, fs::Permissions::from_mode(0o700))?;
            }
        }
        Ok(Store { dir: dir.to_path_buf(), durable, damaged: Vec::new() })
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// A file only this user can read, from its first byte on.
    fn create(&self, path: &Path) -> Result<fs::File> {
        let mut o = fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let f = o.open(path)?;
        #[cfg(not(unix))]
        n0te_platform::fs::make_private(path)?;
        Ok(f)
    }

    pub(crate) fn put_bytes(&self, name: &str, data: &[u8]) -> Result<()> {
        let path = self.path(name);
        let tmp = path.with_extension("tmp");
        let mut f = self.create(&tmp)?;
        f.write_all(MAGIC)?;
        f.write_all(&sum(data))?;
        f.write_all(data)?;
        if self.durable {
            f.sync_all()?;
        }
        drop(f);
        fs::rename(&tmp, &path)?;
        #[cfg(unix)]
        if self.durable
            && let Some(d) = path.parent()
        {
            fs::File::open(d)?.sync_all()?;
        }
        Ok(())
    }

    /// None: there is none, or it was damaged (then it lies beside as `.broken`).
    pub(crate) fn get_bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        let b = match fs::read(self.path(name)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if b.len() >= 12 && b[..4] == *MAGIC && b[4..12] == sum(&b[12..]) {
            return Ok(Some(b[12..].to_vec()));
        }
        self.set_aside(name);
        Ok(None)
    }

    pub(crate) fn set_aside(&mut self, name: &str) {
        let p = self.path(name);
        let _ = fs::rename(&p, p.with_extension("broken"));
        self.damaged.push(name.to_string());
    }

    pub(crate) fn put<T: Serialize>(&self, name: &str, v: &T) -> Result<()> {
        self.put_bytes(name, &enc(v))
    }

    pub(crate) fn get<T: DeserializeOwned>(&mut self, name: &str) -> Result<Option<T>> {
        let Some(b) = self.get_bytes(name)? else { return Ok(None) };
        match dec(&b) {
            Ok(v) => Ok(Some(v)),
            Err(_) => {
                self.set_aside(name);
                Ok(None)
            }
        }
    }

    pub(crate) fn remove(&self, name: &str) -> Result<()> {
        match fs::remove_file(self.path(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Io(e)),
            _ => Ok(()),
        }
    }

    /// The names (without ending) of the files with `ending` in a folder.
    pub(crate) fn names(&self, folder: &str, ending: &str) -> Result<Vec<String>> {
        let mut v: Vec<String> = fs::read_dir(self.path(folder))?
            .filter_map(|e| Some(e.ok()?.file_name().to_str()?.strip_suffix(ending)?.strip_suffix('.')?.to_string()))
            .collect();
        v.sort();
        Ok(v)
    }

    pub(crate) fn all<T: DeserializeOwned>(&mut self, folder: &str) -> Result<Vec<(String, T)>> {
        let mut out = Vec::new();
        for n in self.names(folder, "bin")? {
            if let Some(v) = self.get(&format!("{folder}/{n}.bin"))? {
                out.push((n, v));
            }
        }
        Ok(out)
    }

    /// Adds a checked entry to a log file.
    pub(crate) fn append(&self, name: &str, data: &[u8]) -> Result<()> {
        let path = self.path(name);
        let mut f = if path.exists() { fs::OpenOptions::new().append(true).open(&path)? } else { self.create(&path)? };
        let mut e = Vec::with_capacity(12 + data.len());
        e.extend_from_slice(&(data.len() as u32).to_le_bytes());
        e.extend_from_slice(&sum(data));
        e.extend_from_slice(data);
        f.write_all(&e)?;
        if self.durable {
            f.sync_data()?;
        }
        Ok(())
    }

    /// The whole entries of a log, up to the first torn one; and whether all was whole.
    pub(crate) fn entries(&self, name: &str) -> Result<(Vec<Vec<u8>>, bool)> {
        let b = match fs::read(self.path(name)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((vec![], true)),
            Err(e) => return Err(e.into()),
        };
        let (mut out, mut at) = (Vec::new(), 0);
        while at < b.len() {
            let Some(head) = b.get(at..at + 12) else { return Ok((out, false)) };
            let n = u32::from_le_bytes(head[..4].try_into().expect("4 bytes")) as usize;
            match b.get(at + 12..(at + 12).saturating_add(n)) {
                Some(d) if sum(d) == head[4..12] => out.push(d.to_vec()),
                _ => return Ok((out, false)),
            }
            at += 12 + n;
        }
        Ok((out, true))
    }
}
