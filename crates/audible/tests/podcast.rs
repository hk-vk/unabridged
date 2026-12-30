//! Listing a podcast's episodes.

mod support;

use audible::api::podcast::{self, EpisodeOrder};
use audible::models::Asin;
use support::client;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Serves a show of `total` episodes the way the catalog does: fifty to a
/// page, in the show's own order, whatever sort is asked for.
async fn show(total: usize, newest_first: bool) -> MockServer {
    let server = MockServer::start().await;
    let mut episodes: Vec<_> = (0..total)
        .map(|n| {
            let date =
                chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap() + chrono::Days::new(n as u64);
            serde_json::json!({
                "asin": format!("B0EP{n:06}"),
                "title": format!("Episode {}", n + 1),
                "release_date": date.to_string(),
                "content_delivery_type": "PodcastEpisode",
            })
        })
        .collect();
    if newest_first {
        episodes.reverse();
    }
    for page in 0..total.div_ceil(50).max(1) {
        let products: Vec<_> = episodes.iter().skip(page * 50).take(50).collect();
        Mock::given(method("GET"))
            .and(path("/1.0/catalog/products"))
            .and(query_param("parent_asin", "B0SHOW0001"))
            .and(query_param("page", page.to_string()))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(
                    serde_json::json!({ "products": products, "total_results": total }),
                ),
            )
            .mount(&server)
            .await;
    }
    server
}

async fn listed(server: &MockServer, order: EpisodeOrder) -> (Vec<String>, usize) {
    let http = client(server);
    let podcast = Asin::new("B0SHOW0001").unwrap();
    let mut titles = Vec::new();
    let mut after = None;
    let mut first = 0;
    loop {
        let page = podcast::episodes(&http, &podcast, order, after)
            .await
            .unwrap();
        titles.extend(page.episodes.into_iter().filter_map(|e| e.title));
        if after.is_none() {
            first = titles.len();
        }
        after = page.next;
        if after.is_none() {
            return (titles, first);
        }
    }
}

#[tokio::test]
async fn either_end_first_whichever_way_audible_lists_the_show() {
    let up: Vec<String> = (1..=102).map(|n| format!("Episode {n}")).collect();
    let down: Vec<String> = up.iter().rev().cloned().collect();
    for newest_first in [true, false] {
        let server = show(102, newest_first).await;
        let (titles, first) = listed(&server, EpisodeOrder::NewestFirst).await;
        assert_eq!(titles, down);
        assert!(first >= 50, "a short last page brings the next one along");
        assert_eq!(listed(&server, EpisodeOrder::OldestFirst).await.0, up);
    }
}

#[tokio::test]
async fn short_and_empty_shows() {
    let server = show(3, false).await;
    let (titles, _) = listed(&server, EpisodeOrder::NewestFirst).await;
    assert_eq!(titles, ["Episode 3", "Episode 2", "Episode 1"]);
    let empty = show(0, false).await;
    assert!(listed(&empty, EpisodeOrder::NewestFirst).await.0.is_empty());
}

#[tokio::test]
async fn ignores_seasons_and_undated_items_when_detecting_order() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/1.0/catalog/products"))
        .and(query_param("parent_asin", "B0SHOW0001"))
        .and(query_param("page", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "total_results": 4,
            "products": [
                {
                    "asin": "B0EP000001",
                    "title": "Episode 1",
                    "release_date": "2024-01-01",
                    "content_delivery_type": "PodcastEpisode",
                },
                {
                    "asin": "B0EP000002",
                    "title": "Episode 2",
                    "release_date": "2024-01-08",
                    "content_delivery_type": "PodcastEpisode",
                },
                {
                    "asin": "B0SEASON01",
                    "title": "Season 1",
                    "content_delivery_type": "PodcastSeason",
                },
                {
                    "asin": "B0EP000003",
                    "title": "Bonus (no date)",
                    "content_delivery_type": "PodcastEpisode",
                },
            ]
        })))
        .mount(&server)
        .await;
    let (newest, _) = listed(&server, EpisodeOrder::NewestFirst).await;
    assert_eq!(newest, ["Bonus (no date)", "Episode 2", "Episode 1"]);
    let (oldest, _) = listed(&server, EpisodeOrder::OldestFirst).await;
    assert_eq!(oldest, ["Episode 1", "Episode 2", "Bonus (no date)"]);
}
