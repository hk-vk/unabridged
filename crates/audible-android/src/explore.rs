//! The store: Explore, New releases, genres and search.

use std::collections::HashSet;

use audible::api::catalog::{CatalogQuery, MAX_PAGE_SIZE};
use audible::api::home::HomeFeed;
use audible::models::{CategoryId, Product};
use audible::{Audible, AudibleClient};
use chrono::NaiveDate;

use crate::account::Account;
use crate::details::BookDetails;
use crate::error::BridgeError;
use crate::runtime::run;

/// How many books New releases asks for by date.
const NEWEST: u32 = 150;

/// How many Explore asks for in a store without Audible's own home page.
const NEWEST_ON_EXPLORE: u32 = 20;

/// Explore, as Audible fills it for this listener. No book is in it twice.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Explore {
    /// Picked for the listener, or the latest release in stores without picks.
    pub picks: Vec<Pick>,
    /// Recently released.
    pub new_releases: Vec<BookDetails>,
    /// What people are listening to.
    pub popular: Vec<BookDetails>,
    /// Best sellers.
    pub best_sellers: Vec<BookDetails>,
    /// The store's genres.
    pub genres: Vec<Genre>,
    /// The store's main language, as Audible names it.
    pub language: String,
    /// Whether everything the store has came through.
    pub complete: bool,
}

/// A book picked for the listener.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Pick {
    /// Why, in the store's words ("Based on your listening").
    pub reason: String,
    /// The book.
    pub book: BookDetails,
}

/// A genre of the store.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Genre {
    /// What the store knows it by.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// How New releases are ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ReleaseOrder {
    /// Best sellers of the last four weeks.
    Popular,
    /// The latest first.
    Newest,
}

#[uniffi::export]
impl Account {
    /// Explore. Fails only when the store gives nothing at all. `today` is the
    /// listener's date (`YYYY-MM-DD`).
    pub async fn explore(&self, today: String) -> Result<Explore, BridgeError> {
        let client = self.client();
        run(async move { explore(&client, date(&today)?).await }).await
    }

    /// Books that came out lately, of one genre or all, in every language.
    pub async fn releases(
        &self,
        order: ReleaseOrder,
        genre: Option<String>,
        today: String,
    ) -> Result<Vec<BookDetails>, BridgeError> {
        let client = self.client();
        run(async move {
            let genre = genre.map(CategoryId);
            let today = date(&today)?;
            let books = match order {
                ReleaseOrder::Popular => client.popular_releases(genre.as_ref(), today).await?,
                ReleaseOrder::Newest => {
                    client
                        .newest_releases(genre.as_ref(), today, NEWEST)
                        .await?
                }
            };
            Ok(described(books))
        })
        .await
    }

    /// A genre's books, best sellers first.
    pub async fn genre(&self, id: String) -> Result<Vec<BookDetails>, BridgeError> {
        self.find(CatalogQuery::category(CategoryId(id))).await
    }

    /// The store's books for what the listener typed.
    pub async fn search(&self, words: String) -> Result<Vec<BookDetails>, BridgeError> {
        let mut query = CatalogQuery::search(words);
        query.page_size = MAX_PAGE_SIZE;
        self.find(query).await
    }
}

impl Account {
    async fn find(&self, query: CatalogQuery) -> Result<Vec<BookDetails>, BridgeError> {
        let client = self.client();
        run(async move { Ok(described(client.search_catalog(&query).await?.products)) }).await
    }
}

async fn explore(client: &Audible, today: NaiveDate) -> Result<Explore, BridgeError> {
    // Not every store has Audible's home page, and it can change without
    // notice, so Explore does without it when it must.
    let (home, genres) = tokio::join!(client.home_feed(), client.categories());
    let missed_home = home
        .as_ref()
        .is_err_and(|error| error.is_transient() || error.requires_sign_in());
    let mut home = home.unwrap_or_default();
    let language = client.marketplace().language();
    let mut missed_releases = false;
    if home.new_releases.is_empty() {
        match client.newest_releases(None, today, NEWEST_ON_EXPLORE).await {
            Ok(books) => home.new_releases = in_language(books, language),
            Err(_) => missed_releases = true,
        }
    }
    let complete = !missed_home && !missed_releases && genres.is_ok();
    let genres = match genres {
        Err(error) if missed_releases && home == HomeFeed::default() => return Err(error.into()),
        genres => genres.unwrap_or_default(),
    };

    // New releases from the store's list can repeat books in Audible's rows.
    let mut seen: HashSet<_> = home
        .picks
        .iter()
        .map(|pick| pick.product.asin.clone())
        .collect();
    for books in [
        &mut home.new_releases,
        &mut home.popular,
        &mut home.best_sellers,
    ] {
        books.retain(|book| seen.insert(book.asin.clone()));
    }
    let mut picks: Vec<_> = home
        .picks
        .into_iter()
        .map(|pick| Pick {
            reason: pick.reason,
            book: pick.product.into(),
        })
        .collect();
    if picks.is_empty() && !home.new_releases.is_empty() {
        picks.push(Pick {
            reason: "New release".into(),
            book: home.new_releases.remove(0).into(),
        });
    }
    Ok(Explore {
        picks,
        new_releases: described(home.new_releases),
        popular: described(home.popular),
        best_sellers: described(home.best_sellers),
        genres: genres
            .into_iter()
            .map(|genre| Genre {
                id: genre.id.0,
                name: genre.name,
            })
            .collect(),
        language: language.into(),
        complete,
    })
}

fn described(books: Vec<Product>) -> Vec<BookDetails> {
    books.into_iter().map(BookDetails::from).collect()
}

/// The books in `language`, or all of them when none are.
fn in_language(mut books: Vec<Product>, language: &str) -> Vec<Product> {
    let matches = |book: &Product| book.language.as_deref() == Some(language);
    if books.iter().any(matches) {
        books.retain(matches);
    }
    books
}

fn date(text: &str) -> Result<NaiveDate, BridgeError> {
    text.parse()
        .map_err(|_| BridgeError::Other(format!("not a date: {text}")))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::testing::{MemoryVault, fixture, sign_in};

    const TODAY: &str = "2026-02-10";

    async fn answer(server: &MockServer, at: &str, body: ResponseTemplate) {
        Mock::given(path(at)).respond_with(body).mount(server).await;
    }

    fn catalogue() -> ResponseTemplate {
        let book = |asin: &str, date: &str, language: &str| json!({"asin": asin, "title": asin, "release_date": date, "language": language});
        ResponseTemplate::new(200).set_body_json(json!({"products": [
            book("SOON", "2026-03-01", "english"),
            book("NEW", "2026-02-09", "english"),
            book("NEU", "2026-02-08", "german"),
            book("LATE", "2026-02-01", "english"),
        ]}))
    }

    fn asins(books: &[BookDetails]) -> Vec<&str> {
        books.iter().map(|book| book.asin.as_str()).collect()
    }

    #[tokio::test]
    async fn a_store_without_a_home_page_shows_its_newest_books() {
        let server = MockServer::start().await;
        answer(&server, "/1.0/catalog/products", catalogue()).await;
        let genres = ResponseTemplate::new(200).set_body_string(fixture("categories.json"));
        answer(&server, "/1.0/catalog/categories", genres).await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;

        let explore = account.explore(TODAY.into()).await.unwrap();
        assert_eq!(explore.picks[0].reason, "New release");
        assert_eq!(explore.picks[0].book.asin, "NEW");
        assert_eq!(asins(&explore.new_releases), ["LATE"]);
        assert_eq!(explore.genres[0].name, "Literature & Fiction");
        assert!(explore.complete);

        let order = ReleaseOrder::Newest;
        let all = account.releases(order, None, TODAY.into()).await.unwrap();
        assert_eq!(asins(&all), ["NEW", "NEU", "LATE"]);
    }

    #[tokio::test]
    async fn explore_does_without_its_genres_but_says_so() {
        let server = MockServer::start().await;
        answer(&server, "/1.0/catalog/products", catalogue()).await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        let explore = account.explore(TODAY.into()).await.unwrap();
        assert!(explore.genres.is_empty() && !explore.complete);
    }

    #[tokio::test]
    async fn explore_fails_when_nothing_comes() {
        let server = MockServer::start().await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        assert!(account.explore(TODAY.into()).await.is_err());
    }
}
