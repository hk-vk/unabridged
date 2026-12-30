//! Listening position sync: `GET /1.0/annotations/lastpositions` and
//! `PUT /1.0/lastpositions/{asin}`.

use futures_util::future::join_all;
use serde_json::json;

use crate::error::Result;
use crate::http::HttpClient;
use crate::models::{Asin, LastPositionsResponse, TitlePosition};

/// ASINs per lookup request. The API takes a comma-separated list; the
/// limit is undocumented, so lookups are chunked conservatively.
pub const ASINS_PER_REQUEST: usize = 25;

/// Max concurrent batch lookups so large libraries or podcast checks don't burst.
const MAX_CONCURRENT_CHUNKS: usize = 4;

/// Fetch the last position heard for each ASIN. Chunks run with bounded
/// concurrency; if some chunks succeed and one fails, partial results are returned.
pub async fn get(http: &HttpClient, asins: &[Asin]) -> Result<Vec<TitlePosition>> {
    if asins.is_empty() {
        return Ok(Vec::new());
    }
    let all_chunks: Vec<&[Asin]> = asins.chunks(ASINS_PER_REQUEST).collect();
    let mut results = Vec::with_capacity(all_chunks.len());
    for batch in all_chunks.chunks(MAX_CONCURRENT_CHUNKS) {
        let futs = batch.iter().map(|chunk| async move {
            let list = chunk.iter().map(Asin::as_str).collect::<Vec<_>>().join(",");
            http.get_json::<LastPositionsResponse>(
                "/1.0/annotations/lastpositions",
                &[("asins", list)],
            )
            .await
        });
        results.extend(join_all(futs).await);
    }
    let mut out = Vec::with_capacity(asins.len());
    let mut failure = None;
    let mut any = false;
    for result in results {
        match result {
            Ok(body) => {
                any = true;
                out.extend(body.asin_last_position_heard_annots);
            }
            Err(error) => {
                if failure.is_none() {
                    failure = Some(error);
                }
            }
        }
    }
    match failure {
        Some(error) if !any => Err(error),
        _ => Ok(out),
    }
}

/// Write the last position heard. `acr` comes from the title's
/// [`crate::models::ContentReference`] (content metadata or license).
pub async fn set(http: &HttpClient, asin: &Asin, acr: &str, position_ms: u64) -> Result<()> {
    http.put_json(
        &format!("/1.0/lastpositions/{asin}"),
        &json!({ "acr": acr, "asin": asin.as_str(), "position_ms": position_ms }),
    )
    .await
}
