//! Audible's home page against a mock store.

mod support;

use audible::api::home::{HomeFeed, feed};
use audible::models::Product;
use serde_json::{Value, json};
use support::client;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn row(source: &str, title: &str, asins: &[&str]) -> Value {
    let items: Vec<_> = asins
        .iter()
        .map(|asin| json!({"model": {"product_metadata": {"asin": asin}}}))
        .collect();
    json!({"model": {
        "api_data": {"ref_tags": [source]},
        "header": {"model": {"title": {"value": title}}},
        "items": items,
    }})
}

fn pick(asin: &str, reason: &str) -> Value {
    json!({"asin": asin, "contentType": "Product", "contextualCallout": reason})
}

/// A store with this home page that knows every title except `GONE`, and
/// answers details in its own order.
async fn store(sections: Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/1.0/pages/ios-app-home"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"page": {"sections": sections}})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/1.0/catalog/products"))
        .respond_with(|request: &Request| {
            let asins = request.url.query_pairs().find(|(k, _)| k == "asins");
            let asins = asins.unwrap().1.into_owned();
            let mut asins: Vec<_> = asins.split(',').filter(|asin| *asin != "GONE").collect();
            assert!(asins.len() <= 50);
            asins.sort();
            let products: Vec<_> = asins
                .iter()
                .map(|asin| json!({"asin": asin, "title": format!("Title {asin}")}))
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({"products": products}))
        })
        .mount(&server)
        .await;
    server
}

fn asins(products: &[Product]) -> Vec<&str> {
    products.iter().map(|p| p.asin.as_str()).collect()
}

#[tokio::test]
async fn each_title_is_in_the_first_row_it_belongs_to() {
    let server = store(json!([
        {"model": null},
        row("adblp13nbssp", "Bestsellers", &["B2", "N1", "P1", "B1"]),
        row("adblp13nnrpa", "Only from Audible", &["O1", "N1"]),
        row("adblp13nmpps", "Popular podcasts", &["POD"]),
        {"model": {"items": [
            pick("P1", "Based on your listening"),
            {"asin": "POD", "contentType": "Podcast", "contextualCallout": "Trending now"},
            pick("GONE", "Trending now"),
        ]}},
        row("adblp13nmpxx", "Most popular", &["M1", "B2"]),
        row("adblp13nnrpa", "New releases", &["N2", "P1", "N1"]),
    ]))
    .await;
    let home = feed(&client(&server)).await.unwrap();
    assert_eq!(home.picks.len(), 1);
    assert_eq!(home.picks[0].reason, "Based on your listening");
    assert_eq!(home.picks[0].product.asin.as_str(), "P1");
    assert_eq!(asins(&home.new_releases), ["N2", "N1"]);
    assert_eq!(asins(&home.popular), ["M1", "B2"]);
    assert_eq!(asins(&home.best_sellers), ["B1"]);
}

#[tokio::test]
async fn new_releases_are_found_in_other_languages() {
    let server = store(json!([row("adblp13nnrpa", "Neuheiten", &["N1"])])).await;
    let home = feed(&client(&server)).await.unwrap();
    assert_eq!(asins(&home.new_releases), ["N1"]);
}

#[tokio::test]
async fn details_come_in_batches() {
    let many: Vec<String> = (0..120).map(|n| format!("N{n:03}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let server = store(json!([row("adblp13nnrpa", "New releases", &many)])).await;
    let home = feed(&client(&server)).await.unwrap();
    assert_eq!(asins(&home.new_releases), many);
}

#[tokio::test]
async fn an_unfamiliar_page_is_empty() {
    let server = store(json!([{"view": {"template": "GridCollection"}}])).await;
    assert_eq!(feed(&client(&server)).await.unwrap(), HomeFeed::default());
}
