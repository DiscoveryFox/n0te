//! n0te in the user's own cloud: Google Drive, OneDrive, or a folder another program syncs
//! (iCloud Drive on the iPad). Optional, next to the direct sync between devices:
//!
//! - **Sync through the cloud**: devices that never meet still get each other's changes (the
//!   cloud is a mailbox; devices merge what the others uploaded).
//! - **Backups**: points in time to go back to after losing a device or an update that broke
//!   something: a notebook or everything, as a copy, or in place on all devices.
//!
//! Every file is sealed (see [`crypto`]); end-to-end protection with a recovery code is the
//! user's choice (off by default: the key then sits in vault.json, see [`repo::Rekey`] for
//! switching it on). Signed in once, an
//! account goes to the user's other paired devices too. [`manager::Cloud`] runs it all inside
//! the sync engine; [`repo`] is what lies in the cloud; [`backend`] talks to the providers.

pub mod backend;
pub mod crypto;
pub mod manager;
pub mod oauth;
pub mod repo;
pub mod settings;

pub use manager::{Cloud, CloudEvent};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Core(#[from] n0te_core::error::Error),
    #[error("Speicher: {0}")]
    Io(#[from] std::io::Error),
    #[error("Netzwerk: {0}")]
    Net(String),
    #[error("{0}")]
    Auth(String),
    #[error("{0}")]
    Full(String),
    #[error("Antwort unverständlich: {0}")]
    Protocol(String),
    #[error("beschädigt: {0}")]
    Damaged(String),
    #[error("{0}")]
    Invalid(String),
    #[error("abgebrochen")]
    Cancelled,
    #[error("{0}")]
    NotConfigured(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
