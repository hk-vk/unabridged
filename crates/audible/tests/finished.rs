//! Marking titles finished against a mock Audible API.

mod support;

use std::sync::{Arc, Mutex};

use audible::api::finished::set;
use audible::models::Asin;
use support::client;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const ASIN: &str = "B000000042";

/// An Audible that answers success to every event but drops the first
/// `dropped`. Returns the event types it was sent.
async fn audible(dropped: usize) -> (MockServer, Arc<Mutex<Vec<String>>>) {
    let server = MockServer::start().await;
    let sent = Arc::new(Mutex::new(Vec::<String>::new()));
    let events = sent.clone();
    Mock::given(method("PUT"))
        .and(path("/1.0/stats/events"))
        .respond_with(move |request: &Request| {
            let body: serde_json::Value = request.body_json().unwrap();
            let event = &body["stats"][0];
            assert_eq!(event["asin"], ASIN);
            let kind = event["event_type"].as_str().unwrap().to_owned();
            events.lock().unwrap().push(kind);
            ResponseTemplate::new(200)
        })
        .mount(&server)
        .await;
    let events = sent.clone();
    Mock::given(method("GET"))
        .and(path("/1.0/stats/status/finished"))
        .respond_with(move |_: &Request| {
            let marks: Vec<_> = events
                .lock()
                .unwrap()
                .iter()
                .skip(dropped)
                .next_back()
                .map(|kind| {
                    serde_json::json!({"asin": ASIN,
                        "is_marked_as_finished": kind == "ManualMarkAsFinished"})
                })
                .into_iter()
                .collect();
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"mark_as_finished_status_list": marks}))
        })
        .mount(&server)
        .await;
    (server, sent)
}

/// The mark goes to the API by ASIN alone, so a title's place in the
/// library doesn't matter.
#[tokio::test]
async fn marks_and_unmarks_by_asin() {
    let (server, sent) = audible(0).await;
    let asin = Asin::new(ASIN).unwrap();
    set(&client(&server), &asin, true).await.unwrap();
    set(&client(&server), &asin, false).await.unwrap();
    assert_eq!(
        *sent.lock().unwrap(),
        ["ManualMarkAsFinished", "ManualMarkAsUnfinished"]
    );
}

#[tokio::test]
async fn a_dropped_mark_is_sent_again() {
    let (server, sent) = audible(1).await;
    let asin = Asin::new(ASIN).unwrap();
    set(&client(&server), &asin, true).await.unwrap();
    assert_eq!(sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_mark_that_never_shows_is_an_error() {
    let (server, _) = audible(usize::MAX).await;
    let asin = Asin::new(ASIN).unwrap();
    assert!(set(&client(&server), &asin, true).await.is_err());
}
