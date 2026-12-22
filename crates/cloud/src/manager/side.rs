//! pkg F3: what else n0te keeps in the user's cloud beside the notebooks, for friends: their
//! Drive as a place to leave things ([`Cloud::drive`]), and small files in the vault, only while a
//! recovery code protects it ([`Cloud::side`]). Nothing here runs by itself.

use super::*;
use crate::backend::gdrive::GDrive;

pub(super) const DIR: &str = "friends";

/// A protected vault that is open here.
#[derive(Clone)]
pub struct Side(Arc<Repo>);

/// Whether there is a vault for things that may only lie in a protected one.
#[derive(Clone)]
pub enum Place {
    /// No cloud, or none that answers right now.
    None,
    /// The vault's key lies beside it: whoever gets into the account can read it.
    Open(Side),
    Protected(Side),
}

/// The most a file may have: a friends profile with years of conversations.
const MAX: usize = 256 << 20;

impl Side {
    pub fn vault(&self) -> &str {
        &self.0.vault
    }

    fn path(name: &str) -> Result<String> {
        let ok = !name.is_empty() && name.len() <= 80 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') && !name.starts_with('.');
        if ok { Ok(format!("{DIR}/{name}")) } else { Err(Error::Invalid("Name".into())) }
    }

    pub fn list(&self) -> Result<Vec<String>> {
        Ok(self.0.backend().list(DIR)?.into_iter().map(|e| e.name).collect())
    }

    pub fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match self.0.backend().get(&Self::path(name)?)? {
            Some(b) if b.len() > MAX => Err(Error::Damaged("zu groß".into())),
            Some(b) => Ok(Some(self.0.key().open(&b)?)),
            None => Ok(None),
        }
    }

    /// Checks first that the vault is still this one and still protected: with a new key, or
    /// without a code, nothing goes there.
    pub fn check(&self) -> Result<()> {
        match repo::probe(&**self.0.backend())? {
            Some(v) if v.id == self.0.vault && v.protected() => Ok(()),
            _ => Err(Error::Invalid("Der Speicher in der Cloud hat sich geändert.".into())),
        }
    }

    /// Takes everything of friends out again (the code was given up elsewhere).
    pub fn clear(&self) -> Result<()> {
        clear(&**self.0.backend())
    }

    pub fn put(&self, name: &str, plain: &[u8]) -> Result<()> {
        self.check()?;
        self.0.backend().put(&Self::path(name)?, &self.0.key().seal(plain))
    }
}

pub(super) fn clear(b: &dyn Backend) -> Result<()> {
    for e in b.list(DIR)? {
        b.delete(&format!("{DIR}/{}", e.name))?;
    }
    Ok(())
}

impl Cloud {
    /// The first Google account that is signed in: its id and its Drive. (Not while the user
    /// paused the cloud.)
    pub fn drive(&self) -> Option<(String, GDrive)> {
        let s = self.settings.lock().unwrap();
        if s.paused {
            return None;
        }
        let id = s.accounts.iter().find(|a| a.kind == Kind::Google && a.token.is_some()).map(|a| a.id.clone())?;
        drop(s);
        let d = GDrive::new(self.tokens(&id, Kind::Google));
        Some((id, d))
    }

    pub fn side(&self) -> Place {
        let ids: Vec<String> = {
            let s = self.settings.lock().unwrap();
            if s.paused || (s.wifi_only && self.metered.load(Ordering::Relaxed)) {
                return Place::None;
            }
            // (Not while everything is being sealed anew.)
            s.accounts.iter().filter(|a| !a.rekey.as_ref().is_some_and(|p| p.confirmed)).map(|a| a.id.clone()).collect()
        };
        let mut found = Place::None;
        for id in ids {
            let Some(repo) = self.repo(&id) else { continue };
            match self.live.lock().unwrap().get(&id).and_then(|l| l.protected) {
                Some(true) => return Place::Protected(Side(repo)),
                Some(false) => found = Place::Open(Side(repo)),
                None => {}
            }
        }
        found
    }
}
