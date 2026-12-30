//! Listing a podcast's episodes.

use audible::api::podcast;

use crate::book::LibraryBook;

/// Which end of a show comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EpisodeOrder {
    /// The latest episode first.
    NewestFirst,
    /// The first episode first.
    OldestFirst,
}

impl From<EpisodeOrder> for podcast::EpisodeOrder {
    fn from(order: EpisodeOrder) -> Self {
        match order {
            EpisodeOrder::NewestFirst => Self::NewestFirst,
            EpisodeOrder::OldestFirst => Self::OldestFirst,
        }
    }
}

/// Where the next page of a show starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct EpisodeCursor {
    /// Zero-based catalog page.
    pub page: u32,
    /// Read towards the start of Audible's list.
    pub backwards: bool,
}

impl From<EpisodeCursor> for podcast::EpisodeCursor {
    fn from(cursor: EpisodeCursor) -> Self {
        Self {
            page: cursor.page,
            backwards: cursor.backwards,
        }
    }
}

impl From<podcast::EpisodeCursor> for EpisodeCursor {
    fn from(cursor: podcast::EpisodeCursor) -> Self {
        Self {
            page: cursor.page,
            backwards: cursor.backwards,
        }
    }
}

/// Some of a show's episodes.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EpisodePage {
    /// Episodes in the order asked for.
    pub episodes: Vec<LibraryBook>,
    /// How many the show has.
    pub total: u32,
    /// Where to go on, unless these were the last.
    pub next: Option<EpisodeCursor>,
}
