//! A signed-in Audible account.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use audible::credentials::{CredentialStore, Credentials};
use audible::{Asin, Audible, AudibleClient, Endpoints, Error};
use sha2::{Digest, Sha256};

use crate::book::LibraryBook;
use crate::chapters::Contents;
use crate::download::{self, DownloadProgress, SoundQuality};
use crate::error::BridgeError;
use crate::podcast::{EpisodeCursor, EpisodeOrder, EpisodePage};
use crate::runtime::run;
use crate::store::{self, Store};
use crate::stream::{self, BookStream};
use crate::vault::{PROFILE, Vault, VaultStore};

/// How long signing out waits for Amazon before it only happens here.
const SIGN_OUT_PATIENCE: Duration = Duration::from_secs(15);

/// A signed-in Audible account.
#[derive(uniffi::Object)]
pub struct Account {
    client: Audible,
    saved: Arc<dyn CredentialStore>,
    key: String,
    name: Option<String>,
}

/// The account kept in `vault`, or nothing when nobody is signed in. Reads
/// from the phone only.
#[uniffi::export]
pub fn restore_account(vault: Arc<dyn Vault>) -> Result<Option<Arc<Account>>, BridgeError> {
    let store: Arc<dyn CredentialStore> = Arc::new(VaultStore::new(vault));
    let Some(credentials) = store.load(PROFILE)? else {
        return Ok(None);
    };
    let endpoints = store::endpoints(credentials.marketplace);
    Ok(Some(Arc::new(Account::new(credentials, endpoints, store)?)))
}

#[uniffi::export]
impl Account {
    /// Names this account's files. Says nothing about whose it is.
    pub fn key(&self) -> String {
        self.key.clone()
    }

    /// The name on the account.
    pub fn name(&self) -> Option<String> {
        self.name.clone()
    }

    /// The store the account belongs to.
    pub fn store(&self) -> Store {
        self.client.marketplace().into()
    }

    /// Every book, the latest added first.
    pub async fn library(&self) -> Result<Vec<LibraryBook>, BridgeError> {
        let client = self.client.clone();
        run(async move {
            let items = client.library(&Default::default()).await?;
            // Without the marks, the library's own flags stand.
            let marks = client
                .finished_statuses()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|status| (status.asin.clone(), status))
                .collect();
            Ok(items
                .into_iter()
                .map(|item| LibraryBook::new(item, &marks))
                .collect())
        })
        .await
    }

    /// Adds an Included (Plus Catalog) book directly to the listener's library,
    /// returning the new library entry when Audible makes it visible right away.
    pub async fn add_to_library(&self, asin: String) -> Result<Option<LibraryBook>, BridgeError> {
        let client = self.client.clone();
        run(async move {
            let asin =
                Asin::new(asin).map_err(|error| BridgeError::NotAvailable(error.to_string()))?;
            match client.add_to_library(&asin).await {
                Ok(()) => {}
                // 400/403/404 means this account isn't eligible for Plus on this title,
                // not that the session expired — let the UI fall back to Audible's page.
                Err(error @ Error::Unauthorized { status: 403, .. })
                | Err(error @ Error::NotFound { .. })
                | Err(
                    error @ Error::Api {
                        status: 400..=407 | 409..=499,
                        ..
                    },
                ) => {
                    return Err(BridgeError::NotAvailable(error.to_string()));
                }
                Err(error) => return Err(error.into()),
            }
            let item = match client.library_item(&asin).await {
                Ok(item) => Some(LibraryBook::new(item, &std::collections::HashMap::new())),
                Err(_) => {
                    // Audible's library index can lag briefly after PUT /1.0/library/item;
                    // retry once, then fall back to the catalog entry so the UI updates at once.
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    match client.library_item(&asin).await {
                        Ok(item) => Some(LibraryBook::new(item, &std::collections::HashMap::new())),
                        Err(_) => client
                            .catalog_product(&asin)
                            .await
                            .ok()
                            .map(LibraryBook::from_catalog_added),
                    }
                }
            };
            Ok(item)
        })
        .await
    }

    /// A page of a podcast's episodes in `order`, starting after `after`.
    /// Set `include_finished` to `false` when doing background discovery to skip
    /// re-fetching the account-wide finished list on every show.
    pub async fn episodes(
        &self,
        podcast_asin: String,
        podcast_title: String,
        order: EpisodeOrder,
        after: Option<EpisodeCursor>,
        include_finished: bool,
    ) -> Result<EpisodePage, BridgeError> {
        let client = self.client.clone();
        run(async move {
            let asin = Asin::new(podcast_asin.clone())?;
            let page = client
                .episodes(&asin, order.into(), after.map(Into::into))
                .await?;
            let asins: Vec<Asin> = page.episodes.iter().map(|p| p.asin.clone()).collect();
            let (positions, marks) = tokio::join!(
                async {
                    if asins.is_empty() {
                        std::collections::HashMap::new()
                    } else {
                        client
                            .last_positions(&asins)
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|p| Some((p.asin, p.last_position_heard.position()?)))
                            .collect()
                    }
                },
                async {
                    if !include_finished {
                        std::collections::HashMap::new()
                    } else {
                        client
                            .finished_statuses()
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .map(|s| (s.asin.clone(), s))
                            .collect::<std::collections::HashMap<_, _>>()
                    }
                }
            );
            let episodes = page
                .episodes
                .into_iter()
                .map(|product| {
                    let pos = positions.get(&product.asin).copied();
                    LibraryBook::from_episode(product, &podcast_asin, &podcast_title, pos, &marks)
                })
                .collect();
            Ok(EpisodePage {
                episodes,
                total: page.total,
                next: page.next.map(Into::into),
            })
        })
        .await
    }

    /// A book's exact length and its chapters.
    pub async fn contents(&self, asin: String) -> Result<Contents, BridgeError> {
        let client = self.client.clone();
        run(async move { Ok(client.chapters(&Asin::new(asin)?).await?.into()) }).await
    }

    /// Downloads a book to `<directory>/<asin>.m4b`, going on from where an
    /// earlier try stopped. Dropping the call stops it, and what was fetched
    /// stays for the next, as long as that asks for the same quality.
    pub async fn download(
        &self,
        asin: String,
        quality: SoundQuality,
        directory: String,
        free_bytes: u64,
        progress: Arc<dyn DownloadProgress>,
    ) -> Result<Contents, BridgeError> {
        let client = self.client.clone();
        run(async move {
            let asin = Asin::new(asin)?;
            let directory = PathBuf::from(directory);
            let license =
                download::download(&client, &asin, quality, &directory, free_bytes, progress)
                    .await?;
            match license.and_then(|license| license.chapter_info) {
                Some(chapters) => Ok(chapters.into()),
                None => Ok(client.chapters(&asin).await?.into()),
            }
        })
        .await
    }

    /// Opens a book to play it while it arrives, keeping what was heard in
    /// `directory`.
    pub async fn stream(
        &self,
        asin: String,
        directory: String,
    ) -> Result<Arc<BookStream>, BridgeError> {
        let client = self.client.clone();
        run(async move { stream::open(client, Asin::new(asin)?, directory.into()).await }).await
    }

    /// Takes this phone off the account's devices and forgets the sign-in,
    /// which is forgotten here even when Amazon can't be reached.
    pub async fn sign_out(&self) -> Result<(), BridgeError> {
        let client = self.client.clone();
        let saved = self.saved.clone();
        run(async move {
            let asked = tokio::time::timeout(SIGN_OUT_PATIENCE, client.sign_out(true)).await;
            if !matches!(asked, Ok(Ok(()))) {
                saved.delete(PROFILE)?;
            }
            Ok(())
        })
        .await
    }
}

impl Account {
    pub(crate) fn client(&self) -> Audible {
        self.client.clone()
    }

    pub(crate) fn new(
        credentials: Credentials,
        endpoints: Endpoints,
        saved: Arc<dyn CredentialStore>,
    ) -> Result<Self, BridgeError> {
        let key = hex::encode(Sha256::digest(credentials.customer_id.as_bytes()));
        let name = credentials.customer_name.clone();
        let client = Audible::builder(credentials)
            .endpoints(endpoints)
            .store(saved.clone(), PROFILE)
            .build()?;
        Ok(Self {
            client,
            saved,
            key,
            name,
        })
    }
}

#[cfg(test)]
impl Account {
    pub(crate) async fn license_for_test(&self, asin: &str) -> audible::api::content::License {
        let asin = Asin::new(asin).unwrap();
        self.client
            .license(&asin, Default::default())
            .await
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::testing::{MemoryVault, fixture, sign_in};

    #[tokio::test]
    async fn stays_signed_in_after_a_restart() {
        let server = MockServer::start().await;
        let vault = Arc::new(MemoryVault::default());
        let account = sign_in(&server, vault.clone()).await;
        let again = restore_account(vault).unwrap().unwrap();
        assert_eq!(again.key(), account.key());
        assert_eq!(again.name().as_deref(), Some("Example Owner"));
        assert_eq!(again.store().code, "us");
        assert!(!account.key().contains("AEXAMPLE"));
    }

    #[tokio::test]
    async fn lists_the_library_with_audibles_own_finished_marks() {
        let server = MockServer::start().await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        Mock::given(path("/1.0/library"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("total-count", "2")
                    .set_body_string(fixture("library_page1.json")),
            )
            .mount(&server)
            .await;
        Mock::given(path("/1.0/stats/status/finished"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                r#"{"mark_as_finished_status_list":[{"asin":"B07PWF7VKB","is_marked_as_finished":false,"event_timestamp":"2024-01-01T00:00:00Z"}]}"#,
            ))
            .mount(&server)
            .await;
        let books = account.library().await.unwrap();
        assert_eq!(books[0].title, "The Hobbit");
        assert_eq!(books[0].authors, ["J. R. R. Tolkien"]);
        assert_eq!((books[0].length_min, books[0].percent), (662, 37.5));
        assert!(books[0].cover_url.as_ref().unwrap().contains("SL500"));
        assert!(!books[1].finished, "the mark wins over the library's flag");
        assert_eq!(books[1].marked_at_ms, Some(1_704_067_200_000));
    }

    #[tokio::test]
    async fn signing_out_takes_the_phone_off_the_account() {
        let server = MockServer::start().await;
        let vault = Arc::new(MemoryVault::default());
        let account = sign_in(&server, vault.clone()).await;
        Mock::given(method("POST"))
            .and(path("/auth/deregister"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        account.sign_out().await.unwrap();
        assert!(restore_account(vault).unwrap().is_none());
    }

    #[tokio::test]
    async fn signing_out_forgets_the_sign_in_even_when_amazon_refuses() {
        let server = MockServer::start().await;
        let vault = Arc::new(MemoryVault::default());
        let account = sign_in(&server, vault.clone()).await;
        account.sign_out().await.unwrap();
        assert!(restore_account(vault.clone()).unwrap().is_none());

        let credentials = account.client.credentials().await;
        account.saved.save(PROFILE, &credentials).unwrap();
        assert!(
            restore_account(vault).unwrap().is_none(),
            "work still running can't put the sign-in back"
        );
    }

    #[tokio::test]
    async fn a_busy_amazon_is_worth_asking_again() {
        let server = MockServer::start().await;
        Mock::given(path("/auth/register"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let busy = crate::testing::attempt(&server)
            .finish(
                crate::testing::ADDRESS.into(),
                Arc::new(MemoryVault::default()),
            )
            .await;
        assert!(matches!(busy, Err(BridgeError::Busy(_))));
    }

    #[tokio::test]
    async fn a_refused_sign_in_keeps_nothing() {
        let server = MockServer::start().await;
        Mock::given(path("/auth/register"))
            .respond_with(
                ResponseTemplate::new(400).set_body_string(fixture("register_error.json")),
            )
            .mount(&server)
            .await;
        let vault = Arc::new(MemoryVault::default());
        let attempt = crate::testing::attempt(&server);
        let refused = attempt
            .finish(crate::testing::ADDRESS.into(), vault.clone())
            .await;
        assert!(matches!(refused, Err(BridgeError::Other(_))));
        assert!(restore_account(vault).unwrap().is_none());
    }

    #[tokio::test]
    async fn adds_an_included_book_to_library_and_handles_ineligible_titles() {
        let server = MockServer::start().await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        let asin = "B002V5D7RU";

        let put = Mock::given(method("PUT"))
            .and(path("/1.0/library/item"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/1.0/library/{asin}")))
            .respond_with(ResponseTemplate::new(200).set_body_string(fixture("library_item.json")))
            .mount(&server)
            .await;

        let added = account.add_to_library(asin.into()).await.unwrap();
        assert_eq!(added.unwrap().asin, asin);
        drop(put);

        Mock::given(method("PUT"))
            .and(path("/1.0/library/item"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;
        let ineligible = account.add_to_library(asin.into()).await;
        assert!(matches!(ineligible, Err(BridgeError::NotAvailable(_))));
    }

    #[tokio::test]
    async fn lists_podcast_episodes_with_progress_and_finished_marks() {
        let server = MockServer::start().await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        let show = "B0SHOW0001";
        Mock::given(method("GET"))
            .and(path("/1.0/catalog/products"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "total_results": 2,
                "products": [
                    {
                        "asin": "B0EP000001",
                        "title": "Episode 1",
                        "release_date": "2024-01-01",
                        "runtime_length_min": 60,
                        "content_delivery_type": "PodcastEpisode",
                    },
                    {
                        "asin": "B0EP000002",
                        "title": "Episode 2",
                        "release_date": "2024-01-08",
                        "runtime_length_min": 30,
                        "content_delivery_type": "PodcastEpisode",
                    }
                ]
            })))
            .mount(&server)
            .await;
        Mock::given(path("/1.0/annotations/lastpositions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "asin_last_position_heard_annots": [
                    {
                        "asin": "B0EP000002",
                        "last_position_heard": { "position_ms": 900_000, "status": "Exists" }
                    }
                ]
            })))
            .mount(&server)
            .await;
        Mock::given(path("/1.0/stats/status/finished"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "mark_as_finished_status_list": [
                    {
                        "asin": "B0EP000001",
                        "is_marked_as_finished": true,
                        "event_timestamp": "2024-01-02T00:00:00Z"
                    }
                ]
            })))
            .mount(&server)
            .await;

        let page = account
            .episodes(
                show.into(),
                "My Show".into(),
                EpisodeOrder::NewestFirst,
                None,
                true,
            )
            .await
            .unwrap();
        assert_eq!(page.total, 2);
        assert!(page.next.is_none());
        assert_eq!(page.episodes.len(), 2);
        assert_eq!(page.episodes[0].asin, "B0EP000002");
        assert_eq!(page.episodes[0].authors, ["My Show"]);
        assert_eq!(page.episodes[0].parent_asin.as_deref(), Some(show));
        assert!(!page.episodes[0].has_episodes);
        assert!((page.episodes[0].percent - 50.0).abs() < 0.1);
        assert_eq!(page.episodes[1].asin, "B0EP000001");
        assert!(page.episodes[1].finished);
    }
}
