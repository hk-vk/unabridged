//! Keeps the listener's book trackers up to date with what they listen to.
//!
//! [`ReadingLog`] hears where each book is, works out what a tracker should be
//! told of it, and tells it when it can. It keeps what is still to be sent, so
//! nothing is lost without a connection. Every tracker is a module that knows
//! its API, and `service` is what they have in common. Trackers that don't let
//! apps in get a file instead, from [`goodreads_csv`].
//!
//! Nothing is kept or sent until the listener connects a tracker, and then only
//! what they listen to from that moment on.

mod bookorbit;
mod error;
mod export;
mod hardcover;
mod http;
mod literal;
mod log;
mod matching;
mod model;
mod neodb;
mod service;

pub use error::LogError;
pub use export::{ShelfBook, goodreads_csv};
pub use log::ReadingLog;
pub use model::{
    Candidate, Choices, Config, Heard, HeardBook, LoggedBook, Matched, SignIn, State, Tracker,
    TrackerState, Unmatched, Vault,
};
