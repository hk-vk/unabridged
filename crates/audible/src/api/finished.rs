//! Finished status: read with `GET /1.0/stats/status/finished`, written as
//! a `PUT /1.0/stats/events` event, as Audible's own apps do.
//!
//! Audible answers every event with success but sometimes drops one, so a
//! write counts only once the mark reads back.

use std::time::Duration;

use serde_json::json;

use crate::error::{Error, Result};
use crate::http::HttpClient;
use crate::models::{Asin, FinishedStatus, FinishedStatusPage};

/// Every title's finished record. Titles never marked have none.
pub async fn statuses(http: &HttpClient) -> Result<Vec<FinishedStatus>> {
    let mut out = Vec::new();
    let mut token: Option<String> = None;
    // A guard against a server that hands back the same token forever.
    for _ in 0..50 {
        let mut query = vec![("start_date", "2000-01-01T00:00:00Z".to_owned())];
        if let Some(token) = &token {
            query.push(("continuation_token", token.clone()));
        }
        let page: FinishedStatusPage = http.get_json("/1.0/stats/status/finished", &query).await?;
        out.extend(page.mark_as_finished_status_list);
        match page.continuation_token.filter(|next| !next.is_empty()) {
            Some(next) if token.as_ref() != Some(&next) => token = Some(next),
            _ => break,
        }
    }
    Ok(out)
}

/// Mark `asin` finished or unfinished on Audible, sent again if it doesn't
/// read back.
pub async fn set(http: &HttpClient, asin: &Asin, finished: bool) -> Result<()> {
    for _ in 0..3 {
        send(http, asin, finished).await?;
        // A mark usually shows within half a second.
        for _ in 0..4 {
            tokio::time::sleep(Duration::from_millis(400)).await;
            if marked(http, asin).await? == Some(finished) {
                return Ok(());
            }
        }
    }
    Err(Error::Api {
        status: 200,
        message: format!("the finished mark for {asin} was not saved"),
    })
}

/// The title's mark, or `None` when it was never marked (including a read-back 404).
async fn marked(http: &HttpClient, asin: &Asin) -> Result<Option<bool>> {
    let query = [
        ("asin", asin.to_string()),
        ("start_date", "2000-01-01T00:00:00Z".to_owned()),
    ];
    let page: FinishedStatusPage = match http.get_json("/1.0/stats/status/finished", &query).await {
        Ok(page) => page,
        Err(Error::NotFound { .. }) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(page
        .mark_as_finished_status_list
        .iter()
        .find(|status| status.asin == *asin)
        .map(|status| status.is_marked_as_finished))
}

async fn send(http: &HttpClient, asin: &Asin, finished: bool) -> Result<()> {
    let event_type = if finished {
        "ManualMarkAsFinished"
    } else {
        "ManualMarkAsUnfinished"
    };
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3f%z");
    http.put_json(
        "/1.0/stats/events",
        &json!({ "stats": [{
            "asin": asin.as_str(),
            "asin_owned": true,
            "event_type": event_type,
            "event_timestamp": now.to_string(),
            "local_timezone": "UTC",
            "store": "Audible",
        }] }),
    )
    .await
}
