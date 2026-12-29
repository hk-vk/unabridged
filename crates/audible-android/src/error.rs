//! What can go wrong, sorted by what a screen can do about it.

use std::io::ErrorKind;

use audible::Error;

/// The message is for logs. It never holds a token, key or signed address.
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum BridgeError {
    /// The person has to sign in again.
    #[error("signed out: {0}")]
    SignedOut(String),
    /// Audible can't be reached from here.
    #[error("offline: {0}")]
    Offline(String),
    /// Audible answers, but not now.
    #[error("busy: {0}")]
    Busy(String),
    /// Audible won't give this title to this account or this app.
    #[error("not available: {0}")]
    NotAvailable(String),
    /// The phone is full.
    #[error("no space: {0}")]
    NoSpace(String),
    /// The address isn't the page Amazon ends a sign-in on.
    #[error("not the page a sign-in ends on")]
    WrongPage,
    /// The sign-in is for another country's store.
    #[error("the sign-in is for another store")]
    WrongStore,
    /// Anything else.
    #[error("{0}")]
    Other(String),
}

impl From<Error> for BridgeError {
    fn from(error: Error) -> Self {
        let message = error.to_string();
        match error {
            Error::Unauthorized { .. } | Error::MissingCredential(_) => Self::SignedOut(message),
            Error::Network(_) | Error::Incomplete { .. } => Self::Offline(message),
            Error::RateLimited { .. } | Error::Throttled { .. } | Error::UrlExpired { .. } => {
                Self::Busy(message)
            }
            Error::SignInBusy(_) => Self::Busy(message),
            Error::Api { status, .. } if status >= 500 || status == 408 => Self::Busy(message),
            Error::NotFound { .. } | Error::LicenseDenied { .. } | Error::UnsupportedDrm { .. } => {
                Self::NotAvailable(message)
            }
            Error::Io(error) if error.kind() == ErrorKind::StorageFull => Self::NoSpace(message),
            _ => Self::Other(message),
        }
    }
}
