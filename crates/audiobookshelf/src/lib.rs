//! The Audiobookshelf client as both desktop and Android call it.
//!
//! Written from the Audiobookshelf REST API. Plain `http://` is refused for
//! every host except the listener's configured server origin. Every UniFFI call
//! runs on the crate's own runtime and converts panics into [`AbsError`].

uniffi::setup_scaffolding!();

mod client;
mod error;
mod http;
mod models;
mod runtime;
mod vault;

pub use client::{
    AbsClient, AbsDownloadProgress, is_same_server_origin, probe_server, restore_abs_client,
    sign_in_abs,
};
pub use error::{AbsError, AbsVaultError};
pub use models::{
    AbsAudioFile, AbsAudioTrack, AbsBookmark, AbsChapter, AbsEpisode, AbsItem, AbsLibrary,
    AbsMediaProgress, AbsPlaySession, AbsSeries, AbsServerStatus, AbsSessionLocal, AbsUserState,
    DownloadEvent,
};
pub use runtime::{block_on, spawn};
pub use vault::AbsVault;
