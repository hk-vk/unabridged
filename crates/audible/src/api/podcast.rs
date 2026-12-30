//! A podcast's episodes, from the store catalog.
//!
//! Audible lists every show in an order of its own (newest first for some,
//! oldest first for others) and ignores `products_sort_by` here, so
//! [`episodes`] finds out which way a show runs and reads it from the end
//! the listener asked for.

use super::library::DEFAULT_IMAGE_SIZES;
use super::{join_groups, join_sizes};
use crate::error::Result;
use crate::http::HttpClient;
use crate::models::{Asin, CatalogPage, Product};

/// Episodes per request, the most the catalog gives.
pub const PAGE_SIZE: u32 = super::catalog::MAX_PAGE_SIZE;

/// Fewer than this on the first page (the end of a long show) and the next
/// page comes with it.
const SHORT_PAGE: usize = 20;

const RESPONSE_GROUPS: &[&str] = &["contributors", "customer_rights", "media", "product_attrs"];

/// Which end of a show comes first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EpisodeOrder {
    /// The latest episode first.
    #[default]
    NewestFirst,
    /// The first episode first.
    OldestFirst,
}

/// Where the next page of a show starts. It belongs to the order it was
/// read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EpisodeCursor {
    /// Zero-based catalog page.
    pub page: u32,
    /// Read towards the start of Audible's list.
    pub backwards: bool,
}

/// Some of a show's episodes.
#[derive(Debug, Clone, PartialEq)]
pub struct EpisodePage {
    /// Episodes in the order asked for.
    pub episodes: Vec<Product>,
    /// How many the show has.
    pub total: u32,
    /// Where to go on, unless these were the last.
    pub next: Option<EpisodeCursor>,
}

async fn page(http: &HttpClient, podcast: &Asin, page: u32) -> Result<CatalogPage> {
    http.get_json(
        "/1.0/catalog/products",
        &[
            ("parent_asin", podcast.to_string()),
            ("num_results", PAGE_SIZE.to_string()),
            ("page", page.to_string()),
            ("response_groups", join_groups(RESPONSE_GROUPS)),
            ("image_sizes", join_sizes(DEFAULT_IMAGE_SIZES)),
        ],
    )
    .await
}

fn is_playable(product: &Product) -> bool {
    product.content_delivery_type.as_deref() != Some("PodcastSeason")
}

/// Whether Audible lists these newest first. A show released all at once
/// runs from its first episode.
fn runs_newest_first(first: &[Product], last: &[Product]) -> bool {
    let first_date = first
        .iter()
        .filter(|p| is_playable(p))
        .find_map(|p| p.release_date.as_deref());
    let last_date = last
        .iter()
        .rev()
        .filter(|p| is_playable(p))
        .find_map(|p| p.release_date.as_deref())
        .or_else(|| {
            first
                .iter()
                .rev()
                .filter(|p| is_playable(p))
                .find_map(|p| p.release_date.as_deref())
        });
    matches!((first_date, last_date), (Some(a), Some(b)) if a > b)
}

/// Seasons are listed among the episodes of some shows; they can't be played.
fn playable(products: Vec<Product>, reversed: bool) -> Vec<Product> {
    let mut episodes: Vec<_> = products.into_iter().filter(is_playable).collect();
    if reversed {
        episodes.reverse();
    }
    episodes
}

/// A page of `podcast`'s episodes: the first in `order`, or the one `after`
/// says.
pub async fn episodes(
    http: &HttpClient,
    podcast: &Asin,
    order: EpisodeOrder,
    after: Option<EpisodeCursor>,
) -> Result<EpisodePage> {
    let last_page = |total: u32| total.div_ceil(PAGE_SIZE).saturating_sub(1);
    let following = |at: EpisodeCursor, total: u32| {
        let page = if at.backwards {
            at.page.checked_sub(1)?
        } else {
            (at.page < last_page(total)).then_some(at.page + 1)?
        };
        Some(EpisodeCursor { page, ..at })
    };
    let count = |page: &CatalogPage| {
        page.total_results
            .map_or(page.products.len() as u32, |total| {
                total.try_into().unwrap_or(u32::MAX)
            })
    };

    if let Some(at) = after {
        let listed = page(http, podcast, at.page).await?;
        let total = count(&listed);
        let empty_raw = listed.products.is_empty();
        return Ok(EpisodePage {
            episodes: playable(listed.products, at.backwards),
            total,
            next: if !at.backwards && empty_raw {
                None
            } else {
                following(at, total)
            },
        });
    }

    let first = page(http, podcast, 0).await?;
    let total = count(&first);
    let end = last_page(total);
    let last = match end {
        0 => None,
        end => Some(page(http, podcast, end).await?),
    };
    let newest_first = runs_newest_first(
        &first.products,
        last.as_ref().map_or(&first.products, |page| &page.products),
    );
    let backwards = newest_first != (order == EpisodeOrder::NewestFirst);
    let at = EpisodeCursor {
        page: if backwards { end } else { 0 },
        backwards,
    };
    let start = if backwards {
        last.unwrap_or(first)
    } else {
        first
    };
    let mut episodes = playable(start.products, backwards);
    let mut next = following(at, total);
    if episodes.len() < SHORT_PAGE
        && let Some(more) = next
    {
        let listed = page(http, podcast, more.page).await?;
        episodes.extend(playable(listed.products, backwards));
        next = following(more, total);
    }
    Ok(EpisodePage {
        episodes,
        total,
        next,
    })
}
