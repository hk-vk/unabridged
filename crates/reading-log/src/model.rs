//! What goes in and out of the reading log.

use serde::{Deserialize, Serialize};

/// A place that keeps track of what someone reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Tracker {
    /// hardcover.app
    Hardcover,
    /// literal.club
    Literal,
    /// Any server of neodb.net
    NeoDb,
    /// The listener's own bookorbit.app server
    BookOrbit,
}

impl Tracker {
    /// Every tracker, in the order they are shown.
    pub const ALL: [Self; 4] = [Self::Hardcover, Self::Literal, Self::NeoDb, Self::BookOrbit];

    /// Its name, as it writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hardcover => "Hardcover",
            Self::Literal => "Literal",
            Self::NeoDb => "NeoDB",
            Self::BookOrbit => "BookOrbit",
        }
    }
}

/// Which trackers this build can connect to.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Whether Literal is offered.
    pub literal: bool,
    /// Whether BookOrbit is offered.
    pub bookorbit: bool,
    /// Stands in for Hardcover's and Literal's servers, for tests.
    pub server: Option<String>,
}

/// Keeps a secret for each tracker, encrypted by whoever provides it.
pub trait Vault: Send + Sync {
    /// The secret, or nothing when none is kept or it can't be read.
    fn load(&self, tracker: Tracker) -> Option<Vec<u8>>;
    /// Replaces the secret. Says why when it couldn't.
    fn save(&self, tracker: Tracker, secret: Vec<u8>) -> Result<(), String>;
    /// Forgets the secret.
    fn delete(&self, tracker: Tracker);
}

/// Signing in without a browser.
#[derive(Clone)]
pub enum SignIn {
    /// Literal has no other way. The password goes there and is forgotten.
    Literal {
        /// The address they signed up with.
        email: String,
        /// Their password.
        password: String,
    },
    /// With a key they made in BookOrbit.
    BookOrbit {
        /// Where their server is.
        server: String,
        /// The key.
        key: String,
    },
}

/// What the listener chose to send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// Books they start and finish.
    pub status: bool,
    /// How far they are, as they listen.
    pub progress: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            status: true,
            progress: true,
        }
    }
}

/// A book being listened to, with what helps to find it elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeardBook {
    /// The app's own id for it.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its authors, separated by commas.
    pub author: String,
    /// Its ISBN, when known.
    pub isbn: Option<String>,
    /// Audible's id for it, when known.
    pub asin: Option<String>,
    /// How long it is.
    pub length_ms: u64,
}

/// Where the listener is in a book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// How far into the audio.
    pub position_ms: u64,
    /// They got to the end, or marked it as finished.
    pub finished: bool,
    /// They stopped listening for now, so this place is worth sending.
    pub settled: bool,
    /// When, in milliseconds since 1970.
    pub at_ms: i64,
    /// The day that was where they are: "2026-12-31".
    pub day: String,
}

/// How things are, for a screen to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    /// The trackers this build offers.
    pub trackers: Vec<TrackerState>,
    /// What the listener chose to send.
    pub choices: Choices,
    /// The books trackers know or ask about, and the ones that are never sent,
    /// the one heard last first.
    pub books: Vec<LoggedBook>,
}

/// A book in the log, which the listener can keep from every tracker at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedBook {
    /// The app's id for it.
    pub id: String,
    /// Its title, unless it was made private before it was heard.
    pub title: Option<String>,
    /// Whether the trackers hear of it.
    pub logged: bool,
}

/// How one tracker is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackerState {
    /// Which one.
    pub tracker: Tracker,
    /// The listener's name there, while connected.
    pub user: Option<String>,
    /// It no longer accepts the sign-in.
    pub needs_sign_in: bool,
    /// Books it couldn't be told of, as it isn't clear which ones they are there.
    pub unmatched: Vec<Unmatched>,
    /// Books it is told of, the one heard last first.
    pub matched: Vec<Matched>,
}

/// A book that is logged on a tracker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched {
    /// The app's id for it.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its authors.
    pub author: String,
    /// How long it is.
    pub length_ms: u64,
    /// What the tracker calls it, when known.
    pub their_title: Option<String>,
}

/// A book that wasn't found on a tracker with certainty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmatched {
    /// The app's id for it.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its authors.
    pub author: String,
    /// How long it is.
    pub length_ms: u64,
}

/// A book on a tracker that may be the one being listened to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The tracker's id for the book.
    pub book_id: String,
    /// The tracker's id for the edition that fits best, when there is one.
    pub edition_id: Option<String>,
    /// Its title there.
    pub title: String,
    /// Its authors there.
    pub author: String,
    /// The length of the audiobook, when that edition is one.
    pub audio_seconds: Option<u64>,
    /// How many pages it has, when it isn't.
    pub pages: Option<u64>,
}
