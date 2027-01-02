//! The Audible client as the Android app calls it.
//!
//! Every call runs on the bridge's own threads, returns a [`BridgeError`] a
//! screen can act on, and never lets a panic reach the app. The rules about
//! books, places and downloads that aren't Audible's own live in Kotlin.

uniffi::setup_scaffolding!();

mod account;
mod book;
mod chapters;
mod details;
mod discord;
mod download;
mod error;
mod explore;
mod listening;
#[cfg(test)]
mod measure;
#[cfg(feature = "mock-server")]
mod mock_server;
mod podcast;
mod reading_log;
mod runtime;
mod sign_in;
mod store;
mod stream;
#[cfg(test)]
mod testing;
mod vault;

pub use account::{Account, restore_account};
pub use book::{LibraryBook, Series};
pub use chapters::{Chapter, Contents};
pub use details::BookDetails;
pub use discord::{Discord, DiscordCard, DiscordStatus, discord_card};
pub use download::{DownloadProgress, DownloadStep, SoundQuality, remove_download};
pub use error::BridgeError;
pub use explore::{Explore, Genre, Pick, ReleaseOrder};
pub use listening::{HeardPlace, MarkSent};
#[cfg(feature = "mock-server")]
pub use mock_server::{http_status, use_mock_server};
pub use podcast::{EpisodeCursor, EpisodeOrder, EpisodePage};
pub use reading_log::{ReadingLog, TrackerVault, goodreads_list};
pub use sign_in::SignIn;
pub use store::{Store, stores};
pub use stream::{BookStream, StreamCost};
pub use vault::{Vault, VaultError};
