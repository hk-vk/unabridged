//! Errors returned by the Audiobookshelf client.

/// A failure from the Audiobookshelf client.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum AbsError {
    /// The server could not be reached or timed out.
    #[error("couldn't reach the server: {reason}")]
    Offline {
        /// For logs and user-facing copy.
        reason: String,
    },
    /// Credentials were rejected or the refresh token expired.
    #[error("{reason}")]
    Unauthorized {
        /// For logs and user-facing copy.
        reason: String,
    },
    /// Plain `http://` was requested for a host other than the configured server.
    #[error("refused an insecure connection to {host}")]
    CleartextRefused {
        /// Host that was refused.
        host: String,
    },
    /// The address responded, but not like an Audiobookshelf server.
    #[error("that address didn't answer like an Audiobookshelf server")]
    NotAudiobookshelf,
    /// The server returned an unexpected HTTP status.
    #[error("server returned {status}: {detail}")]
    Http {
        /// HTTP status code.
        status: u16,
        /// Short body or reason phrase.
        detail: String,
    },
    /// The configured server address is not a valid HTTP(S) URL.
    #[error("{reason}")]
    InvalidUrl {
        /// Why the URL was rejected.
        reason: String,
    },
    /// The credential vault could not load, save, or delete tokens.
    #[error("{reason}")]
    Vault {
        /// Why, without secrets.
        reason: String,
    },
    /// Any other failure.
    #[error("{reason}")]
    Other {
        /// For logs.
        reason: String,
    },
}

/// The credential vault couldn't complete an operation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum AbsVaultError {
    /// Why, without the secret.
    #[error("{reason}")]
    Failed {
        /// For logs.
        reason: String,
    },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for AbsVaultError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Failed {
            reason: error.reason,
        }
    }
}

impl From<AbsVaultError> for AbsError {
    fn from(error: AbsVaultError) -> Self {
        Self::Vault {
            reason: error.to_string(),
        }
    }
}

impl AbsError {
    pub(crate) fn from_reqwest(error: reqwest::Error) -> Self {
        if error.is_timeout() || error.is_connect() {
            return Self::Offline {
                reason: error.to_string(),
            };
        }
        let message = error.to_string();
        if message.contains("insecure connection")
            || message.contains("insecure redirect")
            || message.contains("cleartext")
        {
            return Self::CleartextRefused { host: message };
        }
        Self::Other { reason: message }
    }
}
