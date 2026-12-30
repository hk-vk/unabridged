//! A book in the listener's Audible library.

use std::collections::HashMap;

use audible::Asin;
use audible::models::{Contributor, FinishedStatus, LibraryItem, Product, SeriesRef};

use crate::listening::time_ms;

/// Cover widths, in pixels: for lists, and for the player.
pub(crate) const COVER_PX: u32 = 500;
pub(crate) const LARGE_COVER_PX: u32 = 1000;

/// A book the listener owns or may listen to.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LibraryBook {
    /// Audible's id for the title.
    pub asin: String,
    /// Title.
    pub title: String,
    /// Subtitle.
    pub subtitle: Option<String>,
    /// Who wrote it.
    pub authors: Vec<String>,
    /// Who reads it.
    pub narrators: Vec<String>,
    /// The series it's in.
    pub series: Vec<Series>,
    /// Length, to the minute. Audible gives the exact one with the chapters.
    pub length_min: u32,
    /// The cover's public address.
    pub cover_url: Option<String>,
    /// The same cover, large enough to fill a phone's width.
    pub large_cover_url: Option<String>,
    /// How much was heard, from 0 to 100.
    pub percent: f64,
    /// Marked finished.
    pub finished: bool,
    /// When it was last marked, finished or not, in Unix milliseconds.
    pub marked_at_ms: Option<i64>,
    /// When it was added to the library (RFC 3339).
    pub added: Option<String>,
    /// Audible lets it be kept for listening offline.
    pub downloadable: bool,
    /// A podcast or an episode of one.
    pub podcast: bool,
    /// A podcast show whose episodes are listed and played one by one.
    pub has_episodes: bool,
    /// The podcast's ASIN, for an episode of one.
    pub parent_asin: Option<String>,
    /// Release date (`YYYY-MM-DD`), when Audible gives one.
    pub release_date: Option<String>,
}

/// A place in a series.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Series {
    /// The series' name.
    pub title: String,
    /// The book's number in it, as Audible writes it: `1`, `2.5`.
    pub number: Option<String>,
}

impl LibraryBook {
    /// `marks` is Audible's own list of what was marked finished, which the
    /// library's flags can lag behind.
    pub(crate) fn new(item: LibraryItem, marks: &HashMap<Asin, FinishedStatus>) -> Self {
        let mark = marks.get(&item.asin);
        let status = item.listening_status.as_ref();
        let flagged = item.is_finished == Some(true)
            || status.is_some_and(|status| status.is_finished == Some(true));
        let percent = item
            .percent_complete
            .or(status.and_then(|status| status.percent_complete))
            .filter(|percent| percent.is_finite())
            .unwrap_or(0.);
        Self {
            finished: mark.map_or(flagged, |mark| mark.is_marked_as_finished),
            marked_at_ms: mark
                .and_then(|mark| mark.event_timestamp.as_deref())
                .and_then(time_ms),
            percent: percent.clamp(0., 100.),
            cover_url: item.cover_url(COVER_PX).map(str::to_owned),
            large_cover_url: item.cover_url(LARGE_COVER_PX).map(str::to_owned),
            downloadable: item.is_downloadable(),
            podcast: is_podcast(&item.product),
            has_episodes: item.product.content_delivery_type.as_deref() == Some("PodcastParent"),
            asin: item.product.asin.to_string(),
            parent_asin: item.parent_asin,
            release_date: item.product.release_date,
            added: item
                .library_status
                .and_then(|status| status.date_added)
                .or(item.purchase_date),
            title: item.product.title.unwrap_or_default(),
            subtitle: item.product.subtitle,
            authors: names(item.product.authors),
            narrators: names(item.product.narrators),
            series: item.product.series.into_iter().filter_map(series).collect(),
            length_min: item.product.runtime_length_min.unwrap_or(0),
        }
    }

    /// Synthesizes a `LibraryBook` from a catalog `Product` right after `PUT /1.0/library/item`
    /// succeeds, before Audible's library endpoint finishes indexing the newly added title.
    pub(crate) fn from_catalog_added(product: Product) -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        Self {
            finished: false,
            marked_at_ms: None,
            percent: 0.,
            cover_url: product.cover_url(COVER_PX).map(str::to_owned),
            large_cover_url: product.cover_url(LARGE_COVER_PX).map(str::to_owned),
            downloadable: product.is_downloadable(),
            podcast: is_podcast(&product),
            has_episodes: product.has_episodes(),
            asin: product.asin.to_string(),
            parent_asin: None,
            release_date: product.release_date,
            added: Some(now),
            title: product.title.unwrap_or_default(),
            subtitle: product.subtitle,
            authors: names(product.authors),
            narrators: names(product.narrators),
            series: product.series.into_iter().filter_map(series).collect(),
            length_min: product.runtime_length_min.unwrap_or(0),
        }
    }

    /// Converts a catalog podcast episode into a playable `LibraryBook`.
    pub(crate) fn from_episode(
        product: Product,
        parent_asin: &str,
        show_title: &str,
        position_ms: Option<u64>,
        marks: &HashMap<Asin, FinishedStatus>,
    ) -> Self {
        let mark = marks.get(&product.asin);
        let length_min = product.runtime_length_min.unwrap_or(0);
        let percent = match (position_ms, length_min) {
            (Some(ms), mins) if mins > 0 => {
                (ms as f64 / (mins as f64 * 60_000.0) * 100.0).clamp(0., 100.)
            }
            _ => 0.,
        };
        let authors = if !show_title.is_empty() {
            vec![show_title.to_owned()]
        } else {
            names(product.authors.clone())
        };
        Self {
            finished: mark.is_some_and(|mark| mark.is_marked_as_finished),
            marked_at_ms: mark
                .and_then(|mark| mark.event_timestamp.as_deref())
                .and_then(time_ms),
            percent,
            cover_url: product.cover_url(COVER_PX).map(str::to_owned),
            large_cover_url: product.cover_url(LARGE_COVER_PX).map(str::to_owned),
            downloadable: product.is_downloadable(),
            podcast: true,
            has_episodes: false,
            parent_asin: Some(parent_asin.to_owned()),
            release_date: product.release_date,
            asin: product.asin.to_string(),
            added: None,
            title: product.title.unwrap_or_default(),
            subtitle: product.subtitle,
            authors,
            narrators: Vec::new(),
            series: product.series.into_iter().filter_map(series).collect(),
            length_min,
        }
    }
}

pub(crate) fn is_podcast(product: &Product) -> bool {
    [&product.content_type, &product.content_delivery_type]
        .into_iter()
        .flatten()
        .any(|kind| {
            let lower = kind.to_ascii_lowercase();
            lower.contains("podcast") || lower == "episode"
        })
}

/// Whether Audible's metadata marks this as a regular audiobook rather than a podcast, show or periodical.
pub(crate) fn is_audiobook(product: &Product) -> bool {
    if is_podcast(product) {
        return false;
    }
    if let Some(kind) = product
        .content_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let lower = kind.to_ascii_lowercase();
        if !matches!(
            lower.as_str(),
            "product" | "book" | "audiobook" | "lecture" | "performance" | "audioplay" | "speech"
        ) {
            return false;
        }
    }
    if let Some(delivery) = product
        .content_delivery_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let lower = delivery.to_ascii_lowercase();
        if lower.contains("podcast")
            || lower.contains("periodical")
            || lower.contains("show")
            || lower == "episode"
        {
            return false;
        }
    }
    true
}

pub(crate) fn names(people: Vec<Contributor>) -> Vec<String> {
    people.into_iter().map(|person| person.name).collect()
}

pub(crate) fn series(series: SeriesRef) -> Option<Series> {
    Some(Series {
        title: series.title?,
        number: series.sequence.filter(|number| !number.is_empty()),
    })
}
