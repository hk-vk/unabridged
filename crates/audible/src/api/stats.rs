//! Listening-time stats: `PUT /1.0/stats/events` with `"Listening"` events,
//! matching Audible's own Cloud Player SDK so playback counts toward daily
//! listening time, streaks and badges.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::Result;
use crate::http::HttpClient;
use crate::models::Asin;

/// Maximum events per `PUT /1.0/stats/events` batch.
const MAX_EVENTS_PER_REQUEST: usize = 50;

/// One completed continuous listening segment (from play/resume until pause,
/// seek, speed change, book end or periodic flush).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListeningEvent {
    /// Book ASIN.
    pub asin: Asin,
    /// When the segment started (RFC 3339 UTC).
    pub start_timestamp: String,
    /// When the segment ended (RFC 3339 UTC). Must differ from `start_timestamp`.
    pub end_timestamp: String,
    /// Audio playhead when the segment started, in milliseconds.
    pub start_position_ms: u64,
    /// Audio playhead when the segment ended, in milliseconds.
    pub end_position_ms: u64,
    /// Total book length in milliseconds (`0` when unknown).
    pub length_ms: u64,
    /// Listener's IANA timezone (e.g. `Asia/Kolkata`, `America/New_York`).
    pub local_timezone: String,
    /// `true` when streaming from Audible, `false` when playing a downloaded file.
    pub streaming: bool,
    /// `true` when connected during playback, `false` when listening offline.
    pub online: bool,
    /// Playback speed during the segment (e.g. `1.0`, `1.25`).
    pub narration_speed: f32,
}

impl ListeningEvent {
    fn is_valid(&self) -> bool {
        !self.start_timestamp.is_empty()
            && !self.end_timestamp.is_empty()
            && self.start_timestamp != self.end_timestamp
    }

    fn to_wire(&self) -> serde_json::Value {
        let speed = if self.narration_speed.is_finite() && self.narration_speed > 0.0 {
            self.narration_speed
        } else {
            1.0
        };
        let timezone = if self.local_timezone.trim().is_empty() {
            "UTC"
        } else {
            self.local_timezone.trim()
        };
        let mut obj = serde_json::Map::new();
        obj.insert("asin".into(), json!(self.asin.as_str()));
        obj.insert("event_type".into(), json!("Listening"));
        obj.insert("event_timestamp".into(), json!(self.start_timestamp));
        obj.insert("event_end_timestamp".into(), json!(self.end_timestamp));
        obj.insert("local_timezone".into(), json!(timezone));
        if self.length_ms > 0 {
            obj.insert("length_of_book".into(), json!(self.length_ms));
        }
        obj.insert("event_start_position".into(), json!(self.start_position_ms));
        obj.insert("event_end_position".into(), json!(self.end_position_ms));
        obj.insert("audio_type".into(), json!("FullTitle"));
        obj.insert(
            "delivery_type".into(),
            json!(if self.streaming {
                "Streaming"
            } else {
                "Download"
            }),
        );
        obj.insert(
            "listening_mode".into(),
            json!(if self.online { "Online" } else { "Offline" }),
        );
        obj.insert("store".into(), json!("Audible"));
        obj.insert("narration_speed".into(), json!(speed));
        obj.insert("asin_owned".into(), json!(true));
        serde_json::Value::Object(obj)
    }
}

/// Upload one or more listening segments to `PUT /1.0/stats/events`.
/// Segments with identical start and end timestamps are skipped.
pub async fn send(http: &HttpClient, events: &[ListeningEvent]) -> Result<()> {
    let valid: Vec<serde_json::Value> = events
        .iter()
        .filter(|event| event.is_valid())
        .map(ListeningEvent::to_wire)
        .collect();
    for chunk in valid.chunks(MAX_EVENTS_PER_REQUEST) {
        http.put_json("/1.0/stats/events", &json!({ "stats": chunk }))
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::credentials::Secret;
    use crate::http::RetryPolicy;
    use crate::locale::Endpoints;
    use crate::signing::AdpSigner;

    fn test_http(server: &MockServer) -> HttpClient {
        let mut rng = rand::thread_rng();
        let key = rsa::RsaPrivateKey::new(&mut rng, 1024).unwrap();
        let pem = rsa::pkcs8::EncodePrivateKey::to_pkcs8_pem(&key, rsa::pkcs8::LineEnding::LF)
            .unwrap()
            .to_string();
        let signer = AdpSigner::new(&Secret::new("adp-token"), &Secret::new(pem)).unwrap();
        let endpoints = Endpoints::all(&server.uri());
        HttpClient::new(reqwest::Client::new(), endpoints, signer).with_retry(RetryPolicy::none())
    }

    #[tokio::test]
    async fn sends_listening_event_with_audible_schema_and_skips_empty_spans() {
        let server = MockServer::start().await;
        let expected = json!({
            "stats": [{
                "asin": "B002V5D7RU",
                "event_type": "Listening",
                "event_timestamp": "2026-12-29T11:00:00.000Z",
                "event_end_timestamp": "2026-12-29T11:05:00.000Z",
                "local_timezone": "Asia/Kolkata",
                "length_of_book": 3600000,
                "event_start_position": 60000,
                "event_end_position": 360000,
                "audio_type": "FullTitle",
                "delivery_type": "Download",
                "listening_mode": "Online",
                "store": "Audible",
                "narration_speed": 1.25,
                "asin_owned": true,
            }]
        });
        Mock::given(method("PUT"))
            .and(path("/1.0/stats/events"))
            .and(body_json(&expected))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .expect(1)
            .mount(&server)
            .await;

        let asin = Asin::new("B002V5D7RU").unwrap();
        let valid = ListeningEvent {
            asin: asin.clone(),
            start_timestamp: "2026-12-29T11:00:00.000Z".into(),
            end_timestamp: "2026-12-29T11:05:00.000Z".into(),
            start_position_ms: 60_000,
            end_position_ms: 360_000,
            length_ms: 3_600_000,
            local_timezone: "Asia/Kolkata".into(),
            streaming: false,
            online: true,
            narration_speed: 1.25,
        };
        let zero = ListeningEvent {
            end_timestamp: valid.start_timestamp.clone(),
            ..valid.clone()
        };
        send(&test_http(&server), &[valid, zero]).await.unwrap();
    }
}
