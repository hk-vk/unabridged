//! Places and finished marks, which every device of an account shares.

use audible::api::stats::ListeningEvent;
use audible::models::TitlePosition;
use audible::{Asin, AudibleClient, Error};
use chrono::{DateTime, NaiveDateTime, SecondsFormat};

use crate::account::Account;
use crate::error::BridgeError;
use crate::runtime::run;

/// Where Audible has a listener in a book.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HeardPlace {
    /// The book.
    pub asin: String,
    /// Milliseconds from the start.
    pub position_ms: u64,
    /// When Audible got it, in Unix milliseconds. It doesn't say from which
    /// device.
    pub heard_at_ms: Option<i64>,
}

/// One completed listening segment to report toward Audible's daily listening
/// time and streaks.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ListeningSpan {
    /// Book ASIN.
    pub asin: String,
    /// When the segment started, in Unix milliseconds.
    pub start_at_ms: i64,
    /// When the segment ended, in Unix milliseconds.
    pub end_at_ms: i64,
    /// Playhead at start, in milliseconds.
    pub start_position_ms: u64,
    /// Playhead at end, in milliseconds.
    pub end_position_ms: u64,
    /// Total book duration in milliseconds (`0` when unknown).
    pub length_ms: u64,
    /// Listener's IANA timezone (e.g. `Asia/Kolkata`).
    pub timezone: String,
    /// `true` when streaming from Audible, `false` when downloaded.
    pub streaming: bool,
    /// `true` when online during playback, `false` when offline.
    pub online: bool,
    /// Playback speed during the segment (e.g. `1.0`, `1.25`).
    pub speed: f32,
}

/// What became of a finished mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MarkSent {
    /// Audible has it.
    Saved,
    /// Audible turned it down, and will again.
    Refused,
    /// Audible took it but doesn't show it, which it does now and then.
    Unsaved,
}

#[uniffi::export]
impl Account {
    /// Audible's places for `asins`. Books never started (and malformed ASINs) are skipped.
    pub async fn places(&self, asins: Vec<String>) -> Result<Vec<HeardPlace>, BridgeError> {
        let client = self.client();
        run(async move {
            let asins: Vec<Asin> = asins
                .into_iter()
                .filter_map(|asin| Asin::new(asin).ok())
                .collect();
            if asins.is_empty() {
                return Ok(Vec::new());
            }
            let titles = client.last_positions(&asins).await?;
            Ok(titles.into_iter().filter_map(heard_place).collect())
        })
        .await
    }

    /// Gives Audible a place in a book, for every device.
    pub async fn set_place(&self, asin: String, position_ms: u64) -> Result<(), BridgeError> {
        let client = self.client();
        run(async move {
            let asin =
                Asin::new(asin).map_err(|error| BridgeError::NotAvailable(error.to_string()))?;
            match client.set_last_position(&asin, position_ms).await {
                Ok(()) => Ok(()),
                // HTTP 403 on a specific title means no entitlement (e.g. expired Plus title),
                // not a signed-out session — report per-title refusal so other books keep syncing.
                Err(error @ Error::Unauthorized { status: 403, .. }) => {
                    Err(BridgeError::NotAvailable(error.to_string()))
                }
                Err(error) => Err(error.into()),
            }
        })
        .await
    }

    /// Marks a book finished or not, for every device. An error means it is
    /// worth sending again later.
    pub async fn set_finished(
        &self,
        asin: String,
        finished: bool,
    ) -> Result<MarkSent, BridgeError> {
        let client = self.client();
        run(async move {
            let Ok(asin) = Asin::new(asin) else {
                return Ok(MarkSent::Refused);
            };
            match client.set_finished(&asin, finished).await {
                Ok(()) => Ok(MarkSent::Saved),
                Err(Error::Api { status: 200, .. }) => Ok(MarkSent::Unsaved),
                // HTTP 408 is a transient request timeout, not a permanent refusal.
                Err(
                    Error::NotFound { .. }
                    | Error::Unauthorized { status: 403, .. }
                    | Error::Api {
                        status: 400..=407 | 409..=499,
                        ..
                    },
                ) => Ok(MarkSent::Refused),
                Err(error) => Err(error.into()),
            }
        })
        .await
    }

    /// Reports completed listening segments to `PUT /1.0/stats/events` so
    /// listening in Unabridged counts toward Audible's daily minutes and streaks.
    pub async fn record_listening(&self, spans: Vec<ListeningSpan>) -> Result<(), BridgeError> {
        let client = self.client();
        run(async move {
            let events: Vec<ListeningEvent> = spans
                .into_iter()
                .filter_map(|span| {
                    if span.end_at_ms <= span.start_at_ms {
                        return None;
                    }
                    let asin = Asin::new(span.asin).ok()?;
                    let start = DateTime::from_timestamp_millis(span.start_at_ms)?;
                    let end = DateTime::from_timestamp_millis(span.end_at_ms)?;
                    Some(ListeningEvent {
                        asin,
                        start_timestamp: start.to_rfc3339_opts(SecondsFormat::Millis, true),
                        end_timestamp: end.to_rfc3339_opts(SecondsFormat::Millis, true),
                        start_position_ms: span.start_position_ms,
                        end_position_ms: span.end_position_ms,
                        length_ms: span.length_ms,
                        local_timezone: span.timezone,
                        streaming: span.streaming,
                        online: span.online,
                        narration_speed: span.speed,
                    })
                })
                .collect();
            if events.is_empty() {
                return Ok(());
            }
            match client.record_listening(&events).await {
                Ok(()) => Ok(()),
                Err(error @ Error::Unauthorized { status: 403, .. })
                | Err(
                    error @ Error::Api {
                        status: 400..=407 | 409..=499,
                        ..
                    },
                ) => Err(BridgeError::NotAvailable(error.to_string())),
                Err(error) => Err(error.into()),
            }
        })
        .await
    }
}

fn heard_place(title: TitlePosition) -> Option<HeardPlace> {
    let place = title.last_position_heard;
    Some(HeardPlace {
        asin: title.asin.to_string(),
        position_ms: place.position()?,
        heard_at_ms: place.last_updated.as_deref().and_then(time_ms),
    })
}

/// RFC 3339, compact `+0000` offsets (as written by stats events), or
/// `2024-01-01 12:34:56.789` in UTC.
pub(crate) fn time_ms(text: &str) -> Option<i64> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Some(time.timestamp_millis());
    }
    if let Ok(time) = DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f%#z") {
        return Some(time.timestamp_millis());
    }
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f")
        .ok()
        .map(|time| time.and_utc().timestamp_millis())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use wiremock::matchers::{body_partial_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::testing::{MemoryVault, fixture, sign_in};

    const ASIN: &str = "B002V5D7RU";

    #[test]
    fn reads_both_ways_audible_writes_a_time() {
        assert_eq!(time_ms("2024-01-01T00:00:00.5Z"), Some(1_704_067_200_500));
        assert_eq!(
            time_ms("2024-01-01T00:00:00.500+0000"),
            Some(1_704_067_200_500)
        );
        assert_eq!(time_ms("2024-01-01 00:00:00.5"), Some(1_704_067_200_500));
        assert_eq!(time_ms("yesterday"), None);
    }

    #[tokio::test]
    async fn a_book_never_started_has_no_place() {
        let server = MockServer::start().await;
        Mock::given(path("/1.0/annotations/lastpositions"))
            .respond_with(ResponseTemplate::new(200).set_body_string(format!(
                r#"{{"asin_last_position_heard_annots":[
                    {{"asin":"{ASIN}","last_position_heard":{{"last_updated":"2024-01-01 00:00:00.0","position_ms":5000,"status":"Exists"}}}},
                    {{"asin":"B07PWF7VKB","last_position_heard":{{"status":"DoesNotExist"}}}}]}}"#
            )))
            .mount(&server)
            .await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        let places = account
            .places(vec![ASIN.into(), "B07PWF7VKB".into()])
            .await
            .unwrap();
        let there = HeardPlace {
            asin: ASIN.into(),
            position_ms: 5000,
            heard_at_ms: Some(1_704_067_200_000),
        };
        assert_eq!(places, [there]);
    }

    #[tokio::test]
    async fn a_place_goes_to_audible() {
        let server = MockServer::start().await;
        Mock::given(path(format!("/1.0/content/{ASIN}/metadata")))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(fixture("content_metadata.json")),
            )
            .mount(&server)
            .await;
        Mock::given(method("PUT"))
            .and(path(format!("/1.0/lastpositions/{ASIN}")))
            .and(body_partial_json(
                serde_json::json!({ "position_ms": 90_000 }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .expect(1)
            .mount(&server)
            .await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        account.set_place(ASIN.into(), 90_000).await.unwrap();
    }

    #[tokio::test]
    async fn a_mark_audible_refuses_is_not_worth_sending_again() {
        let server = MockServer::start().await;
        let refused = Mock::given(path("/1.0/stats/events"))
            .respond_with(ResponseTemplate::new(400))
            .mount_as_scoped(&server)
            .await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        let sent = account.set_finished(ASIN.into(), true).await.unwrap();
        assert_eq!(sent, MarkSent::Refused);
        drop(refused);
        Mock::given(path("/1.0/stats/events"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let later = account.set_finished(ASIN.into(), true).await;
        assert!(matches!(later, Err(BridgeError::Busy(_))));
    }

    #[tokio::test]
    async fn forbidden_and_timeout_and_bad_asin_are_classified_for_sync() {
        let server = MockServer::start().await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;

        // Malformed ASINs are skipped in places() and refused in set_finished() / set_place().
        assert_eq!(
            account.places(vec!["not-an-asin".into()]).await.unwrap(),
            []
        );
        assert_eq!(
            account
                .set_finished("not-an-asin".into(), true)
                .await
                .unwrap(),
            MarkSent::Refused
        );
        assert!(matches!(
            account.set_place("not-an-asin".into(), 1000).await,
            Err(BridgeError::NotAvailable(_))
        ));

        // HTTP 403 on a title is per-title refusal, not SignedOut.
        let forbidden = Mock::given(path(format!("/1.0/content/{ASIN}/metadata")))
            .respond_with(ResponseTemplate::new(403))
            .mount_as_scoped(&server)
            .await;
        assert!(matches!(
            account.set_place(ASIN.into(), 1000).await,
            Err(BridgeError::NotAvailable(_))
        ));
        drop(forbidden);

        let forbidden_mark = Mock::given(path("/1.0/stats/events"))
            .respond_with(ResponseTemplate::new(403))
            .mount_as_scoped(&server)
            .await;
        assert_eq!(
            account.set_finished(ASIN.into(), true).await.unwrap(),
            MarkSent::Refused
        );
        drop(forbidden_mark);

        // HTTP 408 on stats/events is transient Busy, never silently Refused.
        Mock::given(path("/1.0/stats/events"))
            .respond_with(ResponseTemplate::new(408))
            .mount(&server)
            .await;
        assert!(matches!(
            account.set_finished(ASIN.into(), true).await,
            Err(BridgeError::Busy(_))
        ));
    }
}
