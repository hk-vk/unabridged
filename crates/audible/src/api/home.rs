//! Audible's own home page, as its phone apps show it: a few titles picked for
//! the listener, then rows such as New releases and Bestsellers.
//!
//! Not every store has the page, and which rows it holds is up to Audible, so
//! anything missing or unfamiliar comes back empty instead of as an error.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::catalog;
use crate::error::Result;
use crate::http::HttpClient;
use crate::models::{Asin, Product};

/// A title picked for the listener.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    /// Why it was picked, in the store's words ("Based on your listening").
    pub reason: String,
    /// The title.
    pub product: Product,
}

/// The rows of the home page this library knows. No title is in more than one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HomeFeed {
    /// Picked for the listener.
    pub picks: Vec<Pick>,
    /// Recently released.
    pub new_releases: Vec<Product>,
    /// What people are listening to.
    pub popular: Vec<Product>,
    /// Best sellers.
    pub best_sellers: Vec<Product>,
}

/// Audible's names for what fills a row. The same in every language, unlike the
/// row's title.
const POPULAR: &str = "adblp13nmpxx";
const BEST_SELLERS: &str = "adblp13nbssp";
/// New releases, and rows drawn from them such as "Only from Audible".
const NEW_RELEASES: &str = "adblp13nnrp";

/// The titles in one row, before their details are known.
struct Row<'a> {
    source: &'a str,
    title: &'a str,
    asins: Vec<Asin>,
}

fn items(section: &Value) -> &[Value] {
    section["model"]["items"]
        .as_array()
        .map_or(&[], Vec::as_slice)
}

fn read_asin(value: &Value) -> Option<Asin> {
    value.as_str()?.parse().ok()
}

/// The picks' reasons and titles: the only items that say why they're there.
fn read_picks(sections: &[Value]) -> Vec<(String, Asin)> {
    sections
        .iter()
        .flat_map(items)
        .filter(|item| item["contentType"] == "Product")
        .filter_map(|item| {
            let reason = item["contextualCallout"].as_str()?;
            Some((reason.to_owned(), read_asin(&item["asin"])?))
        })
        .collect()
}

fn read_rows(sections: &[Value]) -> Vec<Row<'_>> {
    sections
        .iter()
        .filter_map(|section| {
            let model = &section["model"];
            Some(Row {
                source: model["api_data"]["ref_tags"][0].as_str()?,
                title: model["header"]["model"]["title"]["value"]
                    .as_str()
                    .unwrap_or_default(),
                asins: items(section)
                    .iter()
                    .filter_map(|item| read_asin(&item["model"]["product_metadata"]["asin"]))
                    .collect(),
            })
        })
        .collect()
}

/// The listener's home page, with full details for every title.
pub async fn feed(http: &HttpClient) -> Result<HomeFeed> {
    let body: Value = http.get_json("/1.0/pages/ios-app-home", &[]).await?;
    let sections = body["page"]["sections"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let picks = read_picks(sections);
    let mut rows = read_rows(sections);
    let mut take = |wanted: &dyn Fn(&Row) -> bool| -> Vec<Asin> {
        rows.iter_mut()
            .find(|row| wanted(row))
            .map(|row| std::mem::take(&mut row.asins))
            .unwrap_or_default()
    };
    let is_new = |row: &Row| row.source.starts_with(NEW_RELEASES);
    let mut new_releases =
        take(&|row| is_new(row) && row.title.eq_ignore_ascii_case("New releases"));
    if new_releases.is_empty() {
        new_releases = take(&is_new);
    }
    let popular = take(&|row| row.source == POPULAR);
    let best_sellers = take(&|row| row.source == BEST_SELLERS);

    let mut seen = HashSet::new();
    let wanted: Vec<Asin> = picks
        .iter()
        .map(|(_, asin)| asin)
        .chain(&new_releases)
        .chain(&popular)
        .chain(&best_sellers)
        .filter(|asin| seen.insert(*asin))
        .cloned()
        .collect();
    // Taking each title out as it's placed keeps it to the first row it's in.
    let mut details: HashMap<Asin, Product> = catalog::products(http, &wanted)
        .await?
        .into_iter()
        .filter(|product| product.title.is_some())
        .map(|product| (product.asin.clone(), product))
        .collect();
    let picks = picks
        .into_iter()
        .filter_map(|(reason, asin)| {
            let product = details.remove(&asin)?;
            Some(Pick { reason, product })
        })
        .collect();
    let mut place = |asins: Vec<Asin>| -> Vec<Product> {
        asins
            .iter()
            .filter_map(|asin| details.remove(asin))
            .collect()
    };
    Ok(HomeFeed {
        picks,
        new_releases: place(new_releases),
        popular: place(popular),
        best_sellers: place(best_sellers),
    })
}
