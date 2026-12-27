//! New releases against a mock store whose date order starts with pre-orders.

mod support;

use audible::api::releases::{newest, popular};
use chrono::{Days, NaiveDate};
use support::client;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 27).unwrap()
}

/// A store with one title a day, newest first, starting `ahead` days from now.
/// Like Audible, it repeats page 10 for every later page.
async fn store(ahead: u64, titles: u64) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/1.0/catalog/products"))
        .respond_with(move |request: &Request| {
            let get = |key: &str| -> u64 {
                let pair = request.url.query_pairs().find(|(k, _)| k == key).unwrap();
                pair.1.parse().unwrap()
            };
            let (page, size) = (get("page").min(10), get("num_results"));
            let start = (page - 1) * size;
            let products: Vec<_> = (start..(start + size).min(titles))
                .map(|n| {
                    let date = today() + Days::new(ahead) - Days::new(n);
                    serde_json::json!({"asin": format!("B{n:09}"), "release_date": date.to_string()})
                })
                .collect();
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"products": products}))
        })
        .mount(&server)
        .await;
    server
}

fn dates(products: &[audible::models::Product]) -> Vec<&str> {
    products
        .iter()
        .map(|p| p.release_date.as_deref().unwrap())
        .collect()
}

#[tokio::test]
async fn newest_starts_with_what_came_out_today() {
    // No pre-orders, a few, exactly a page of them, and many pages.
    for ahead in [0, 6, 50, 330] {
        let server = store(ahead, 5000).await;
        let out = newest(&client(&server), None, today(), 60).await.unwrap();
        assert!(out.len() >= 60, "{ahead} ahead gave {}", out.len());
        assert_eq!(
            dates(&out)[..2],
            ["2026-12-27", "2026-12-26"],
            "{ahead} ahead"
        );
    }
}

#[tokio::test]
async fn newest_is_empty_when_a_short_listing_is_all_preorders() {
    let server = store(100, 70).await;
    let out = newest(&client(&server), None, today(), 20).await.unwrap();
    assert!(out.is_empty());
}

#[tokio::test]
async fn newest_stops_at_the_end_of_the_listing() {
    let server = store(5, 80).await;
    let out = newest(&client(&server), None, today(), 500).await.unwrap();
    assert_eq!(out.len(), 75);
}

#[tokio::test]
async fn newest_uses_best_sellers_when_preorders_fill_the_listing() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(|request: &Request| {
            let best = request.url.query().unwrap().contains("BestSellers");
            let products = if best {
                serde_json::json!([
                    {"asin": "OLD", "release_date": "2020-01-01"},
                    {"asin": "WEEK", "release_date": "2026-12-20"},
                    {"asin": "SOON", "release_date": "2027-02-01"},
                    {"asin": "TODAY", "release_date": "2026-12-27"},
                    {"asin": "UNDATED"},
                ])
            } else {
                serde_json::json!([{"asin": "SOON", "release_date": "2028-07-25"}])
            };
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"products": products}))
        })
        .mount(&server)
        .await;
    let http = client(&server);
    let asins = |products: Vec<audible::models::Product>| -> Vec<String> {
        products.iter().map(|p| p.asin.to_string()).collect()
    };
    let by_date = newest(&http, None, today(), 20).await.unwrap();
    assert_eq!(asins(by_date), ["TODAY", "WEEK"]);
    let by_sales = popular(&http, None, today()).await.unwrap();
    assert_eq!(asins(by_sales), ["WEEK", "TODAY"]);
}
