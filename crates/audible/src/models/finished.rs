//! Finished status ("Mark as finished") models.

use serde::{Deserialize, Serialize};

use super::ids::Asin;

/// Whether a title is marked finished, from `GET /1.0/stats/status/finished`.
///
/// Audible keeps one record per title that was ever marked finished or
/// unfinished, on any device; titles never marked have no record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishedStatus {
    /// Title ASIN.
    pub asin: Asin,
    /// Marked finished (`false` after "Mark as unfinished").
    pub is_marked_as_finished: bool,
    /// When the mark last changed (RFC 3339).
    #[serde(default)]
    pub event_timestamp: Option<String>,
}

/// Body of `GET /1.0/stats/status/finished`.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct FinishedStatusPage {
    #[serde(default, deserialize_with = "super::de::null_default")]
    pub mark_as_finished_status_list: Vec<FinishedStatus>,
    #[serde(default)]
    pub continuation_token: Option<String>,
}
