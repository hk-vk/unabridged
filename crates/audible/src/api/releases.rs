//! New releases: titles already out, by popularity or by date.
//!
//! The catalog has no filter for "released". Its date order starts with
//! pre-orders, months of them in some US genres, and every listing stops at
//! [`LAST_PAGE`], so these functions page past the pre-orders and drop the rest.

use std::collections::HashSet;

use chrono::NaiveDate;
use futures_util::future::join_all;

use super::catalog::{self, CatalogQuery, CatalogSort, MAX_PAGE_SIZE};
use crate::error::Result;
use crate::http::HttpClient;
use crate::models::{CategoryId, Product};

/// The last 1-based page of a listing (Audible's 0-based `page=10`). Later
/// pages repeat this one.
const LAST_PAGE: u32 = 11;

/// How long a title counts as a new release in [`popular`].
const RECENT_DAYS: i64 = 28;

/// Days since `product` came out: negative for a pre-order, `None` when its date
/// is missing.
pub fn days_out(product: &Product, today: NaiveDate) -> Option<i64> {
    let date = product.release_date.as_deref()?;
    let date = NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    Some((today - date).num_days())
}

fn is_out(product: &Product, today: NaiveDate) -> bool {
    days_out(product, today).is_some_and(|days| days >= 0)
}

/// One full page of a listing.
fn page_query(category: Option<&CategoryId>, sort: CatalogSort, page: u32) -> CatalogQuery {
    CatalogQuery {
        category_id: category.cloned(),
        sort,
        page,
        page_size: MAX_PAGE_SIZE,
        ..Default::default()
    }
}

/// Every title on `pages`, fetched together and kept in order. A page or two
/// missing still leaves a useful list, so it fails only when all of them do.
async fn fetch_all(
    http: &HttpClient,
    category: Option<&CategoryId>,
    sort: CatalogSort,
    pages: std::ops::RangeInclusive<u32>,
) -> Result<Vec<Product>> {
    let queries: Vec<_> = pages.map(|n| page_query(category, sort, n)).collect();
    let results = join_all(queries.iter().map(|query| catalog::search(http, query))).await;
    let mut products = Vec::new();
    let mut failure = None;
    let mut any = false;
    for result in results {
        match result {
            Ok(page) => {
                any = true;
                products.extend(page.products);
            }
            Err(error) => failure = Some(error),
        }
    }
    match failure {
        Some(error) if !any => Err(error),
        _ => Ok(without_repeats(products)),
    }
}

fn without_repeats(products: impl IntoIterator<Item = Product>) -> Vec<Product> {
    let mut seen = HashSet::new();
    products
        .into_iter()
        .filter(|product| seen.insert(product.asin.clone()))
        .collect()
}

/// Titles out in the last four weeks, best sellers first.
pub async fn popular(
    http: &HttpClient,
    category: Option<&CategoryId>,
    today: NaiveDate,
) -> Result<Vec<Product>> {
    let mut products = fetch_all(http, category, CatalogSort::BestSellers, 1..=LAST_PAGE).await?;
    products.retain(|product| {
        days_out(product, today).is_some_and(|days| (0..=RECENT_DAYS).contains(&days))
    });
    Ok(products)
}

/// The first page of the date order with a title that's out, or `None` when
/// pre-orders fill the whole listing.
async fn first_page_out(
    http: &HttpClient,
    category: Option<&CategoryId>,
    today: NaiveDate,
) -> Result<Option<u32>> {
    // Only dates are needed, which keeps these replies small.
    let probes: Vec<_> = (1..=LAST_PAGE)
        .map(|n| CatalogQuery {
            response_groups: vec!["product_attrs".into()],
            ..page_query(category, CatalogSort::NewestFirst, n)
        })
        .collect();
    let pages = join_all(probes.iter().map(|query| catalog::search(http, query))).await;
    for (n, page) in (1..).zip(pages) {
        if page?.products.iter().any(|product| is_out(product, today)) {
            return Ok(Some(n));
        }
    }
    Ok(None)
}

/// About `want` titles that are out, newest first, or as many as Audible lists.
pub async fn newest(
    http: &HttpClient,
    category: Option<&CategoryId>,
    today: NaiveDate,
    want: u32,
) -> Result<Vec<Product>> {
    let Some(first) = first_page_out(http, category, today).await? else {
        let mut products = popular(http, category, today).await?;
        products.sort_by(|a, b| b.release_date.cmp(&a.release_date));
        return Ok(products);
    };
    // The first page is part pre-orders, so one more than `want` fills.
    let last = (first + want.div_ceil(MAX_PAGE_SIZE)).min(LAST_PAGE);
    let mut products = fetch_all(http, category, CatalogSort::NewestFirst, first..=last).await?;
    products.retain(|product| is_out(product, today));
    Ok(products)
}
