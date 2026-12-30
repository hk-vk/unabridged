//! What a book's own page says, for any book Audible has.

use std::path::Path;

use audible::models::{LibraryItem, Product};
use audible::{Asin, AudibleClient};

use crate::account::Account;
use crate::book::{COVER_PX, LARGE_COVER_PX, Series, is_audiobook, is_podcast, names, series};
use crate::error::BridgeError;
use crate::runtime::run;

/// A book, whether or not the listener owns it.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct BookDetails {
    /// Audible's id for the title.
    pub asin: String,
    /// Title.
    pub title: String,
    /// Subtitle.
    pub subtitle: Option<String>,
    /// Who wrote it.
    pub authors: Vec<String>,
    /// Who reads it.
    pub narrators: Vec<String>,
    /// The series it's in.
    pub series: Vec<Series>,
    /// What it is about, in paragraphs of plain text.
    pub summary: Vec<String>,
    /// Length, to the minute.
    pub length_min: Option<u32>,
    /// When it came out, or will (`YYYY-MM-DD`).
    pub release_date: Option<String>,
    /// Who published it.
    pub publisher: Option<String>,
    /// As Audible names it: `english`, `mandarin_chinese`.
    pub language: Option<String>,
    /// The cover's public address.
    pub cover_url: Option<String>,
    /// The same cover, large enough to fill a phone's width.
    pub large_cover_url: Option<String>,
    /// It comes with a PDF the listener may open. Only known of their own books.
    pub has_pdf: bool,
    /// A regular audiobook, rather than a podcast, show or periodical.
    pub audiobook: bool,
    /// A podcast or an episode of one.
    pub podcast: bool,
    /// A podcast show whose episodes are listed and played one by one.
    pub has_episodes: bool,
    /// Part of the Audible Plus catalog or offered free (included without spending a credit).
    pub included: bool,
    /// Offered free on Audible (e.g. Free Tier podcasts) rather than requiring Plus.
    pub free: bool,
}

impl From<Product> for BookDetails {
    fn from(product: Product) -> Self {
        let audiobook = is_audiobook(&product);
        let podcast = is_podcast(&product);
        let has_episodes = product.has_episodes();
        let included = product.is_included();
        let free = product.is_free();
        let summary = product
            .merchandising_summary
            .as_deref()
            .or(product.publisher_summary.as_deref())
            .map(paragraphs)
            .unwrap_or_default();
        Self {
            asin: product.asin.to_string(),
            cover_url: product.cover_url(COVER_PX).map(str::to_owned),
            large_cover_url: product.cover_url(LARGE_COVER_PX).map(str::to_owned),
            title: product.title.unwrap_or_default(),
            subtitle: product.subtitle,
            authors: names(product.authors),
            narrators: names(product.narrators),
            series: product.series.into_iter().filter_map(series).collect(),
            summary,
            length_min: product.runtime_length_min,
            release_date: product.release_date,
            publisher: product.publisher_name,
            language: product.language,
            has_pdf: false,
            audiobook,
            podcast,
            has_episodes,
            included,
            free,
        }
    }
}

impl From<LibraryItem> for BookDetails {
    fn from(item: LibraryItem) -> Self {
        Self {
            has_pdf: item.pdf_url.is_some(),
            ..item.product.into()
        }
    }
}

#[uniffi::export]
impl Account {
    /// A book's details. `owned` books are in the listener's library, which
    /// also has those the store no longer sells.
    pub async fn details(&self, asin: String, owned: bool) -> Result<BookDetails, BridgeError> {
        let client = self.client();
        run(async move {
            let asin = Asin::new(asin)?;
            Ok(if owned {
                client.library_item(&asin).await?.into()
            } else {
                client.catalog_product(&asin).await?.into()
            })
        })
        .await
    }

    /// Fetches the PDF a book comes with to `path`.
    pub async fn companion_pdf(&self, asin: String, path: String) -> Result<(), BridgeError> {
        let client = self.client();
        run(async move {
            let fetched = format!("{path}.part");
            client
                .download_pdf(&Asin::new(asin)?, Path::new(&fetched))
                .await?;
            let is_pdf = tokio::fs::read(&fetched)
                .await
                .map_err(audible::Error::from)?
                .starts_with(b"%PDF-");
            if !is_pdf {
                tokio::fs::remove_file(&fetched).await.ok();
                return Err(BridgeError::Busy("that wasn't a PDF".into()));
            }
            tokio::fs::rename(&fetched, &path)
                .await
                .map_err(audible::Error::from)?;
            Ok(())
        })
        .await
    }
}

/// Audible's HTML as paragraphs, without the lines of underscores publishers
/// put between them.
fn paragraphs(html: &str) -> Vec<String> {
    let mut text = String::with_capacity(html.len());
    let mut tag: Option<String> = None;
    for ch in html.chars() {
        match (&mut tag, ch) {
            (None, '<') => tag = Some(String::new()),
            (Some(name), '>') => {
                let name = name
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let block = matches!(name.as_str(), "p" | "br" | "div" | "li" | "ul" | "ol");
                text.push(if block { '\n' } else { ' ' });
                tag = None;
            }
            (Some(name), _) => name.push(ch),
            (None, _) => text.push(ch),
        }
    }
    let text = text
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    text.split('\n')
        .flat_map(|line| line.split("___"))
        .map(|part| {
            part.split_whitespace()
                .filter(|word| !word.chars().all(|c| c == '_'))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|part| part.chars().any(char::is_alphanumeric))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::testing::{MemoryVault, fixture, sign_in};

    const ASIN: &str = "B002V5D7RU";

    #[test]
    fn a_summary_is_plain_paragraphs() {
        let html = "<p>'A <i>guide</i>.' &amp; more</p><p>________</p>One<br/>Two ___ Three";
        assert_eq!(
            paragraphs(html),
            ["'A guide .' & more", "One", "Two", "Three"]
        );
    }

    #[test]
    fn classifies_audiobooks_podcasts_and_other_store_audio() {
        let parse = |json: serde_json::Value| -> BookDetails {
            serde_json::from_value::<Product>(json).unwrap().into()
        };

        let book = parse(serde_json::json!({
            "asin": "B001",
            "title": "Siddhartha",
            "content_type": "Product",
            "content_delivery_type": "SinglePartBook",
            "is_ayce": true
        }));
        assert!(book.audiobook && !book.podcast && book.included);

        let podcast = parse(serde_json::json!({
            "asin": "B002",
            "title": "Some Podcast",
            "content_type": "Podcast",
            "content_delivery_type": "PodcastParent"
        }));
        assert!(!podcast.audiobook && podcast.podcast);

        let episode = parse(serde_json::json!({
            "asin": "B003",
            "title": "Episode 1",
            "content_type": "Episode",
            "content_delivery_type": "PodcastEpisode"
        }));
        assert!(!episode.audiobook && episode.podcast);

        let show = parse(serde_json::json!({
            "asin": "B004",
            "title": "Radio Drama",
            "content_type": "Show",
            "content_delivery_type": "MultiPartShow"
        }));
        assert!(!show.audiobook && !show.podcast);

        let periodical = parse(serde_json::json!({
            "asin": "B005",
            "title": "Daily News",
            "content_delivery_type": "Periodical"
        }));
        assert!(!periodical.audiobook && !periodical.podcast);

        let sparse = parse(serde_json::json!({"asin": "B006", "title": "Sparse Book"}));
        assert!(sparse.audiobook && !sparse.podcast && !sparse.included);

        let lecture = parse(serde_json::json!({
            "asin": "B007",
            "title": "The Great Courses",
            "content_type": "Lecture",
            "content_delivery_type": "SinglePartBook"
        }));
        assert!(lecture.audiobook && !lecture.podcast);

        let multi_pod = parse(serde_json::json!({
            "asin": "B008",
            "title": "Multi-Part Podcast",
            "content_delivery_type": "MultiPartPodcast"
        }));
        assert!(!multi_pod.audiobook && multi_pod.podcast);

        let blank_type =
            parse(serde_json::json!({"asin": "B009", "title": "Blank", "content_type": ""}));
        assert!(blank_type.audiobook && !blank_type.podcast);

        let aycl = parse(serde_json::json!({
            "asin": "B010",
            "title": "Sherlock Holmes",
            "content_type": "Product",
            "plans": [
                {"plan_name": "Audible-AYCL", "start_date": "2021-09-14T22:18:00Z", "end_date": "2099-12-31T12:00:00Z"},
                {"plan_name": "AccessViaMusic", "start_date": "1970-01-01T00:00:00Z", "end_date": "2099-12-31T00:00:00Z"}
            ]
        }));
        assert!(aycl.audiobook && aycl.included);

        let minerva = parse(serde_json::json!({
            "asin": "B011",
            "title": "1984",
            "content_type": "Product",
            "plans": [
                {"plan_name": "US Minerva", "start_date": "2024-01-09T07:53:00Z", "end_date": "2099-12-31T00:00:00Z"}
            ]
        }));
        assert!(minerva.audiobook && minerva.included);

        let music_only = parse(serde_json::json!({
            "asin": "B012",
            "title": "Atomic Habits",
            "content_type": "Product",
            "plans": [
                {"plan_name": "AccessViaMusic", "start_date": "1970-01-01T00:00:00Z", "end_date": "2099-12-31T00:00:00Z"}
            ]
        }));
        assert!(music_only.audiobook && !music_only.included);

        let expired_plus = parse(serde_json::json!({
            "asin": "B013",
            "title": "Left Plus",
            "content_type": "Product",
            "plans": [
                {"plan_name": "Audible-AYCL", "start_date": "2020-01-01T00:00:00Z", "end_date": "2021-01-01T00:00:00Z"}
            ]
        }));
        assert!(expired_plus.audiobook && !expired_plus.included);

        let future_plus = parse(serde_json::json!({
            "asin": "B014",
            "title": "Coming to Plus",
            "content_type": "Product",
            "plans": [
                {"plan_name": "Audible-AYCL", "start_date": "2099-01-01T00:00:00Z", "end_date": "2099-12-31T00:00:00Z"}
            ]
        }));
        assert!(future_plus.audiobook && !future_plus.included);

        let free_podcast = parse(serde_json::json!({
            "asin": "B015",
            "title": "Today, Explained",
            "content_type": "Podcast",
            "content_delivery_type": "PodcastParent",
            "plans": [
                {"plan_name": "Free Tier", "start_date": "2023-07-26T22:15:44Z", "end_date": "2099-12-31T05:00:00Z"}
            ]
        }));
        assert!(!free_podcast.audiobook && free_podcast.podcast && free_podcast.has_episodes);
        assert!(free_podcast.included && free_podcast.free);
    }

    #[tokio::test]
    async fn an_owned_books_details_come_from_the_library() {
        let server = MockServer::start().await;
        Mock::given(path(format!("/1.0/library/{ASIN}")))
            .respond_with(ResponseTemplate::new(200).set_body_string(fixture("library_item.json")))
            .mount(&server)
            .await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        let book = account.details(ASIN.into(), true).await.unwrap();
        assert_eq!(book.asin, ASIN);
        assert_eq!(
            book.summary,
            ["A great modern classic and the prelude to The Lord of the Rings."]
        );
        let missing = account.details(ASIN.into(), false).await;
        assert!(matches!(missing, Err(BridgeError::NotAvailable(_))));
    }

    #[tokio::test]
    async fn only_a_pdf_is_kept_as_one() {
        let server = MockServer::start().await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("book.pdf");
        let at = || path(format!("/companion-file/{ASIN}"));
        let page = Mock::given(at())
            .respond_with(ResponseTemplate::new(200).set_body_string("<html>"))
            .mount_as_scoped(&server)
            .await;
        let target = file.to_str().unwrap().to_owned();
        assert!(
            account
                .companion_pdf(ASIN.into(), target.clone())
                .await
                .is_err()
        );
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
        drop(page);
        Mock::given(at())
            .respond_with(ResponseTemplate::new(200).set_body_string("%PDF-1.7 maps"))
            .mount(&server)
            .await;
        account.companion_pdf(ASIN.into(), target).await.unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap(), "%PDF-1.7 maps");
    }
}
