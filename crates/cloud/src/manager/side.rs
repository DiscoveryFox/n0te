//! pkg F3: the user's Drive as a place to leave things for friends ([`Cloud::drive`]). Nothing here
//! runs by itself.
//!
//! The friends profile lies in the cloud only as part of a device's state (`crate::repo::whole`,
//! which the user can switch off): whoever can open the vault can pose as the person. Test versions
//! put copies here; [`Side::clear`] takes those out.

use super::*;
use crate::backend::gdrive::GDrive;

/// Letters and files waiting for friends lie here too (`n0te_friends_net::drive`), under other names.
pub(super) const DIR: &str = "friends";

/// A vault that is open here.
#[derive(Clone)]
pub struct Side(Arc<Repo>);

impl Side {
    pub fn vault(&self) -> &str {
        &self.0.vault
    }

    /// Takes copies of a friends profile out, and nothing else.
    pub fn clear(&self) -> Result<()> {
        clear(&**self.0.backend())
    }
}

/// How a test version named the two files of a copy: the person's id, shortened.
fn is_copy(name: &str) -> bool {
    name.strip_suffix(".h").or_else(|| name.strip_suffix(".f")).is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

pub(super) fn clear(b: &dyn Backend) -> Result<()> {
    for e in b.list(DIR)?.into_iter().filter(|e| is_copy(&e.name)) {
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

    /// Whether any account is signed in (every own device has its login then).
    pub fn linked(&self) -> bool {
        self.settings.lock().unwrap().accounts.iter().any(|a| a.token.is_some())
    }

    /// The vaults that are open here. (Not while everything is being sealed anew.)
    pub fn sides(&self) -> Vec<Side> {
        let ids: Vec<String> = {
            let s = self.settings.lock().unwrap();
            if s.paused || (s.wifi_only && self.metered.load(Ordering::Relaxed)) {
                return vec![];
            }
            s.accounts.iter().filter(|a| !a.rekey.as_ref().is_some_and(|p| p.confirmed)).map(|a| a.id.clone()).collect()
        };
        ids.iter().filter_map(|id| self.repo(id)).map(Side).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_copies_of_the_profile_go() {
        let b = crate::backend::Mem::new();
        let copy = "0123456789abcdef0123456789abcdef";
        let stay = ["friends/0123456789abcdef0123456789abcdef", "friends/0123456789abcdef.h", "friends/0123456789ABCDEF0123456789ABCDEF.f", "objects/0123456789abcdef0123456789abcdef.h"];
        for n in stay.iter().map(|n| n.to_string()).chain([format!("friends/{copy}.h"), format!("friends/{copy}.f")]) {
            b.put(&n, b"x").unwrap();
        }
        clear(&b).unwrap();
        let mut left = b.paths();
        left.sort();
        let mut stay = stay.map(str::to_string);
        stay.sort();
        assert_eq!(left, stay);
    }
}
