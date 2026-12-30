//! What can go wrong with a tracker, sorted by what to do about it.

/// The message is for logs. It never holds a password or a token.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LogError {
    /// The tracker can't be reached from here.
    #[error("offline: {0}")]
    Offline(String),
    /// The tracker answers, but not now. Try again after so many seconds.
    #[error("busy for {0} s")]
    Busy(u64),
    /// The tracker no longer accepts the sign-in, or never did.
    #[error("signed out: {0}")]
    SignedOut(String),
    /// The key may only look, not change anything.
    #[error("the key is read-only")]
    ReadOnly,
    /// The tracker understood and said no. Asking again won't help.
    #[error("rejected: {0}")]
    Rejected(String),
    /// Anything else.
    #[error("{0}")]
    Other(String),
}
