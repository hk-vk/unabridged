//! Keeping the listener's book trackers up to date, with the desktop app's own crate.

use std::path::PathBuf;
use std::sync::Arc;

use reading_log::{Config, LogError, SignIn};

use crate::error::BridgeError;
use crate::runtime;
use crate::vault::VaultError;

/// Every address a browser comes back on starts with this. The app's manifest
/// has it too.
const HOME: &str = "unabridged://";

type Tracker = reading_log::Tracker;
type LogChoices = reading_log::Choices;
type HeardBook = reading_log::HeardBook;
type Heard = reading_log::Heard;
type LogState = reading_log::State;
type TrackerState = reading_log::TrackerState;
type LoggedBook = reading_log::LoggedBook;
type BookOn = reading_log::BookOn;
type Standing = reading_log::Standing;
type TrackerBook = reading_log::Candidate;
type ShelfBook = reading_log::ShelfBook;

/// A place that keeps track of what someone reads.
#[uniffi::remote(Enum)]
pub enum Tracker {
    Hardcover,
    Literal,
    NeoDb,
    BookOrbit,
}

/// What the listener chose to send.
#[uniffi::remote(Record)]
pub struct LogChoices {
    pub status: bool,
    pub progress: bool,
}

/// A book being listened to, with what helps to find it elsewhere.
#[uniffi::remote(Record)]
pub struct HeardBook {
    pub id: String,
    pub title: String,
    pub author: String,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    pub length_ms: u64,
}

/// Where the listener is in a book.
#[uniffi::remote(Record)]
pub struct Heard {
    pub position_ms: u64,
    pub finished: bool,
    pub settled: bool,
    pub at_ms: i64,
    pub day: String,
}

/// How things are, for a screen to show.
#[uniffi::remote(Record)]
pub struct LogState {
    pub trackers: Vec<TrackerState>,
    pub choices: LogChoices,
    pub books: Vec<LoggedBook>,
}

/// A book in the log, which the listener can keep from every tracker at once.
#[uniffi::remote(Record)]
pub struct LoggedBook {
    pub id: String,
    pub heard: Option<HeardBook>,
    pub logged: bool,
    pub on: Vec<BookOn>,
}

/// How a book stands on one tracker.
#[uniffi::remote(Record)]
pub struct BookOn {
    pub tracker: Tracker,
    pub standing: Standing,
    pub their_title: Option<String>,
}

/// Whether a book was found on a tracker.
#[uniffi::remote(Enum)]
pub enum Standing {
    Found,
    Unsure,
    Absent,
}

/// How one tracker is doing.
#[uniffi::remote(Record)]
pub struct TrackerState {
    pub tracker: Tracker,
    pub user: Option<String>,
    pub needs_sign_in: bool,
}

/// A book on a tracker that may be the one being listened to.
#[uniffi::remote(Record)]
pub struct TrackerBook {
    pub book_id: String,
    pub edition_id: Option<String>,
    pub title: String,
    pub author: String,
    pub audio_seconds: Option<u64>,
    pub pages: Option<u64>,
}

/// A book in the list that other trackers import.
#[uniffi::remote(Record)]
pub struct ShelfBook {
    pub title: String,
    pub author: String,
    pub isbn: Option<String>,
    pub finished: bool,
    pub day: Option<String>,
}

/// The books as a list that Goodreads and StoryGraph import.
#[uniffi::export]
pub fn goodreads_list(books: Vec<ShelfBook>) -> String {
    reading_log::goodreads_csv(&books)
}

/// Keeps the sign-in of each tracker.
#[uniffi::export(with_foreign)]
pub trait TrackerVault: Send + Sync {
    /// The secret, or nothing when none is kept or it can no longer be read.
    fn load(&self, tracker: Tracker) -> Result<Option<Vec<u8>>, VaultError>;
    /// Replaces the secret.
    fn save(&self, tracker: Tracker, secret: Vec<u8>) -> Result<(), VaultError>;
    /// Forgets the secret.
    fn delete(&self, tracker: Tracker) -> Result<(), VaultError>;
}

struct Safe(Arc<dyn TrackerVault>);

impl reading_log::Vault for Safe {
    fn load(&self, tracker: Tracker) -> Option<Vec<u8>> {
        self.0.load(tracker).ok().flatten()
    }

    fn save(&self, tracker: Tracker, secret: Vec<u8>) -> Result<(), String> {
        let saved = self.0.save(tracker, secret);
        saved.map_err(|error| error.to_string())
    }

    fn delete(&self, tracker: Tracker) {
        // One that can't be deleted can't be read either, or is replaced by the next.
        let _ = self.0.delete(tracker);
    }
}

/// The listener's reading log.
#[derive(uniffi::Object)]
pub struct ReadingLog(Arc<reading_log::ReadingLog>);

#[uniffi::export]
impl ReadingLog {
    /// Opens the one log there is, kept in `file`.
    #[uniffi::constructor]
    pub fn new(
        file: String,
        literal: bool,
        bookorbit: bool,
        vault: Arc<dyn TrackerVault>,
    ) -> Result<Self, BridgeError> {
        let config = Config {
            literal,
            bookorbit,
            server: None,
        };
        let vault = Arc::new(Safe(vault));
        let log = reading_log::ReadingLog::open(PathBuf::from(file), config, vault)?;
        Ok(Self(Arc::new(log)))
    }

    /// How things are.
    pub fn state(&self) -> LogState {
        self.0.state()
    }

    /// Changes what is sent.
    pub fn choose(&self, choices: LogChoices) {
        self.0.choose(choices);
    }

    /// Never sends a book, or does again.
    pub fn keep_private(&self, id: String, private: bool) {
        self.0.keep_private(&id, private);
    }

    /// Takes back that a book was finished on `day`, which is today.
    pub fn unfinish(&self, id: String, day: String) {
        self.0.unfinish(&id, &day);
    }

    /// Hears where the listener is in `book`. Says whether there is something to send.
    pub fn hear(&self, book: HeardBook, heard: Heard) -> bool {
        self.0.hear(book, &heard)
    }

    /// Tells the trackers what they don't know yet. Returns in how many seconds
    /// to try again, or none when there is nothing left to tell.
    pub async fn send(&self, now_ms: i64) -> Result<Option<u64>, BridgeError> {
        let log = self.0.clone();
        runtime::run(async move { Ok(log.send(now_ms).await) }).await
    }

    /// Starts signing in to Hardcover, or to the NeoDB `server`. Returns the
    /// page to open in a browser.
    pub async fn start(&self, tracker: Tracker, server: String) -> Result<String, BridgeError> {
        let log = self.0.clone();
        runtime::run(async move { Ok(log.start(tracker, &server, HOME).await?) }).await
    }

    /// Ends a sign-in with the address the browser came back on. Returns the
    /// tracker that is connected now, or none when the listener said no.
    pub async fn finish(
        &self,
        address: String,
        now_ms: i64,
    ) -> Result<Option<Tracker>, BridgeError> {
        let log = self.0.clone();
        runtime::run(async move { Ok(log.finish(&address, now_ms).await?) }).await
    }

    /// Signs in to Literal. The password goes there and is forgotten.
    pub async fn sign_in_literal(
        &self,
        email: String,
        password: String,
        now_ms: i64,
    ) -> Result<(), BridgeError> {
        let log = self.0.clone();
        let with = SignIn::Literal { email, password };
        runtime::run(async move { Ok(log.sign_in(with, now_ms).await?) }).await
    }

    /// Connects BookOrbit with a key the listener made there.
    pub async fn connect_book_orbit(
        &self,
        server: String,
        key: String,
        now_ms: i64,
    ) -> Result<(), BridgeError> {
        let log = self.0.clone();
        let with = SignIn::BookOrbit { server, key };
        runtime::run(async move { Ok(log.sign_in(with, now_ms).await?) }).await
    }

    /// Disconnects a tracker. What was logged there stays.
    pub async fn disconnect(&self, tracker: Tracker) -> Result<(), BridgeError> {
        let log = self.0.clone();
        runtime::run(async move {
            log.disconnect(tracker).await;
            Ok(())
        })
        .await
    }

    /// Books on `tracker` that the book `id` may be, best first. Searches for
    /// `words`, or for the book's title and author when they are empty.
    pub async fn candidates(
        &self,
        tracker: Tracker,
        id: String,
        words: String,
        now_ms: i64,
    ) -> Result<Vec<TrackerBook>, BridgeError> {
        let log = self.0.clone();
        runtime::run(async move { Ok(log.candidates(tracker, &id, Some(&words), now_ms).await?) })
            .await
    }

    /// Says which book on `tracker` the book `id` is.
    pub fn choose_match(&self, tracker: Tracker, id: String, book: TrackerBook) {
        self.0.choose_match(tracker, &id, &book);
    }

    /// Says that `tracker` doesn't have the book `id`. The others still hear of it.
    pub fn leave_out(&self, tracker: Tracker, id: String) {
        self.0.leave_out(tracker, &id);
    }
}

impl From<LogError> for BridgeError {
    fn from(error: LogError) -> Self {
        let message = error.to_string();
        match error {
            LogError::Offline(_) => Self::Offline(message),
            LogError::Busy(_) => Self::Busy(message),
            LogError::SignedOut(_) => Self::SignedOut(message),
            LogError::ReadOnly => Self::NotAvailable(message),
            LogError::Rejected(_) | LogError::Other(_) => Self::Other(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Pocket(Mutex<HashMap<Tracker, Vec<u8>>>);

    impl TrackerVault for Pocket {
        fn load(&self, tracker: Tracker) -> Result<Option<Vec<u8>>, VaultError> {
            Ok(self.0.lock().unwrap().get(&tracker).cloned())
        }

        fn save(&self, tracker: Tracker, secret: Vec<u8>) -> Result<(), VaultError> {
            self.0.lock().unwrap().insert(tracker, secret);
            Ok(())
        }

        fn delete(&self, tracker: Tracker) -> Result<(), VaultError> {
            self.0.lock().unwrap().remove(&tracker);
            Ok(())
        }
    }

    #[tokio::test]
    async fn only_trackers_this_build_can_talk_to_are_offered() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("log.json").display().to_string();
        let offered = |literal, bookorbit| {
            let vault = Arc::new(Pocket::default());
            let log = ReadingLog::new(file.clone(), literal, bookorbit, vault).unwrap();
            let trackers = log.state().trackers.into_iter();
            trackers.map(|state| state.tracker).collect::<Vec<_>>()
        };
        assert_eq!(offered(false, false), [Tracker::Hardcover, Tracker::NeoDb]);
        assert_eq!(
            offered(false, true),
            [Tracker::Hardcover, Tracker::NeoDb, Tracker::BookOrbit]
        );
        assert_eq!(offered(true, true), Tracker::ALL);
    }

    #[tokio::test]
    async fn a_sign_in_starts_on_hardcovers_own_page() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("log.json").display().to_string();
        let vault = Arc::new(Pocket::default());
        let log = ReadingLog::new(file, false, false, vault.clone()).unwrap();
        let page = log.start(Tracker::Hardcover, String::new()).await.unwrap();
        assert!(page.starts_with("https://hardcover.app/oauth2/authorize?"));
        assert!(vault.load(Tracker::Hardcover).unwrap().is_some());
        assert_eq!(log.send(0).await.unwrap(), None);
    }
}
