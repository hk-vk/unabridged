//! Where the app keeps the sign-in. Kotlin encrypts it with a key that never
//! leaves the phone's keystore.

use std::sync::{Arc, Mutex, PoisonError};

use audible::credentials::{CredentialStore, Credentials};
use audible::{Error, Result};
use zeroize::Zeroizing;

/// The name the crate files the one account under.
pub(crate) const PROFILE: &str = "default";

/// Keeps one secret.
#[uniffi::export(with_foreign)]
pub trait Vault: Send + Sync {
    /// The secret, or nothing when none is kept or it can no longer be read.
    fn load(&self) -> std::result::Result<Option<Vec<u8>>, VaultError>;
    /// Replaces the secret.
    fn save(&self, secret: Vec<u8>) -> std::result::Result<(), VaultError>;
    /// Forgets the secret.
    fn delete(&self) -> std::result::Result<(), VaultError>;
}

/// The vault couldn't do it.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum VaultError {
    /// Why, without the secret.
    #[error("{reason}")]
    Failed {
        /// For logs.
        reason: String,
    },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for VaultError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Failed {
            reason: error.reason,
        }
    }
}

impl From<VaultError> for Error {
    fn from(error: VaultError) -> Self {
        Self::CredentialStore(error.to_string())
    }
}

/// The crate's credential store, on top of a [`Vault`].
pub(crate) struct VaultStore {
    vault: Arc<dyn Vault>,
    /// Set by signing out, so work still running can't put the sign-in back.
    signed_out: Mutex<bool>,
}

impl VaultStore {
    pub(crate) fn new(vault: Arc<dyn Vault>) -> Self {
        Self {
            vault,
            signed_out: Mutex::new(false),
        }
    }
}

impl CredentialStore for VaultStore {
    fn load(&self, _profile: &str) -> Result<Option<Credentials>> {
        let Some(secret) = self.vault.load()?.map(Zeroizing::new) else {
            return Ok(None);
        };
        // The parser's own message could quote the secret.
        serde_json::from_slice(&secret)
            .map(Some)
            .map_err(|_| Error::CredentialStore("the saved sign-in is unreadable".into()))
    }

    fn save(&self, _profile: &str, credentials: &Credentials) -> Result<()> {
        let secret = serde_json::to_vec(credentials)
            .map_err(|_| Error::CredentialStore("the sign-in can't be saved".into()))?;
        let signed_out = self
            .signed_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !*signed_out {
            self.vault.save(secret)?;
        }
        Ok(())
    }

    fn delete(&self, _profile: &str) -> Result<()> {
        let mut signed_out = self
            .signed_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *signed_out = true;
        Ok(self.vault.delete()?)
    }
}
