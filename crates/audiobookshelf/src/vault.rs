//! Where the app keeps Audiobookshelf tokens. Passwords are never saved.

use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{AbsError, AbsVaultError};

/// Keeps one encrypted secret blob for an Audiobookshelf server sign-in.
#[uniffi::export(with_foreign)]
pub trait AbsVault: Send + Sync {
    /// Returns the saved secret, or `None` when signed out or unreadable.
    fn load(&self) -> Result<Option<Vec<u8>>, AbsVaultError>;
    /// Replaces the saved secret.
    fn save(&self, secret: Vec<u8>) -> Result<(), AbsVaultError>;
    /// Deletes the saved secret.
    fn delete(&self) -> Result<(), AbsVaultError>;
}

/// Saved session state for one Audiobookshelf server account.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SavedSession {
    pub(crate) server_url: String,
    pub(crate) username: String,
    pub(crate) user_id: String,
    pub(crate) default_library_id: Option<String>,
    pub(crate) access_token: String,
    pub(crate) refresh_token: Option<String>,
}

impl Drop for SavedSession {
    fn drop(&mut self) {
        self.access_token.zeroize();
        if let Some(refresh) = &mut self.refresh_token {
            refresh.zeroize();
        }
    }
}

/// Guards a [`AbsVault`] so signing out stops in-flight refreshes from saving.
pub(crate) struct VaultStore {
    vault: Arc<dyn AbsVault>,
    signed_out: Mutex<bool>,
}

impl VaultStore {
    pub(crate) fn new(vault: Arc<dyn AbsVault>) -> Self {
        Self {
            vault,
            signed_out: Mutex::new(false),
        }
    }

    pub(crate) fn load(&self) -> Result<Option<SavedSession>, AbsError> {
        let Some(bytes) = self.vault.load()?.map(Zeroizing::new) else {
            return Ok(None);
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| AbsError::Vault {
                reason: "the saved Audiobookshelf sign-in is unreadable".into(),
            })
    }

    pub(crate) fn save(&self, session: &SavedSession) -> Result<(), AbsError> {
        let bytes = Zeroizing::new(serde_json::to_vec(session).map_err(|_| AbsError::Vault {
            reason: "the Audiobookshelf sign-in couldn't be saved".into(),
        })?);
        let signed_out = self
            .signed_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !*signed_out {
            self.vault.save(bytes.to_vec())?;
        }
        Ok(())
    }

    pub(crate) fn delete(&self) -> Result<(), AbsError> {
        let mut signed_out = self
            .signed_out
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *signed_out = true;
        Ok(self.vault.delete()?)
    }
}
