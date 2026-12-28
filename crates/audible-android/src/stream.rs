//! Playing a book while it arrives.
//!
//! What was heard is kept as `<asin>.m4b` with `<asin>.m4b.ranges` beside it,
//! for the last few books, so going back doesn't fetch it again.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use audible::models::Quality;
use audible::stream::StreamSource;
use audible::{Asin, Audible, AudibleClient, Error};

use crate::error::BridgeError;
use crate::runtime::run;

/// How many books' audio is kept.
const KEEP_BOOKS: usize = 3;

/// A book that can be read from any place, as the file a player would open.
#[derive(uniffi::Object)]
pub struct BookStream {
    source: StreamSource,
    client: Audible,
    asin: Asin,
}

#[uniffi::export]
impl BookStream {
    /// The whole file's size.
    pub fn size(&self) -> u64 {
        self.source.len()
    }

    /// Up to `length` bytes from `offset`, fetching those that aren't here
    /// yet. Empty at the end.
    pub async fn read(self: Arc<Self>, offset: u64, length: u32) -> Result<Vec<u8>, BridgeError> {
        run(async move {
            match self.source.read(offset, length as usize).await {
                Err(Error::UrlExpired { .. }) => {
                    let license = self.client.license(&self.asin, Quality::High).await?;
                    self.source.set_url(license.download_url);
                    Ok(self.source.read(offset, length as usize).await?)
                }
                read => Ok(read?),
            }
        })
        .await
    }
}

/// Gets the start of `asin`'s file, which says where everything else is.
pub(crate) async fn open(
    client: Audible,
    asin: Asin,
    directory: PathBuf,
) -> Result<Arc<BookStream>, BridgeError> {
    let kept = directory.join(format!("{asin}.m4b"));
    let had_some = kept.exists();
    let license = client.license(&asin, Quality::High).await?;
    let http = client.http().reqwest().clone();
    let source = match StreamSource::open(http.clone(), &license, kept.clone()).await {
        // Damaged audio would fail the same way every time, so start it over.
        Err(Error::InvalidMedia(_) | Error::Crypto(_)) if had_some => {
            remove(&kept);
            StreamSource::open(http, &license, kept.clone()).await?
        }
        opened => opened?,
    };
    if let Ok(file) = std::fs::File::options().write(true).open(&kept) {
        file.set_modified(SystemTime::now()).ok();
    }
    prune(&directory);
    Ok(Arc::new(BookStream {
        source,
        client,
        asin,
    }))
}

fn prune(directory: &Path) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut books: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "m4b"))
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .collect();
    books.sort_by_key(|book| std::cmp::Reverse(book.0));
    for (_, book) in books.iter().skip(KEEP_BOOKS) {
        remove(book);
    }
}

fn remove(book: &Path) {
    std::fs::remove_file(book).ok();
    std::fs::remove_file(book.with_extension("m4b.ranges")).ok();
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    use super::*;
    use crate::testing::{MemoryVault, encrypted, fixture, sign_in};

    const ASIN: &str = "B002V5D7RU";

    /// Answers with the part of the file that was asked for.
    struct Ranges(Vec<u8>);

    impl Respond for Ranges {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            let range = request.headers["range"].to_str().unwrap();
            let (start, end) = range["bytes=".len()..].split_once('-').unwrap();
            let start: usize = start.parse().unwrap();
            let end = end.parse().unwrap_or(usize::MAX).min(self.0.len() - 1);
            ResponseTemplate::new(206)
                .insert_header(
                    "content-range",
                    format!("bytes {start}-{end}/{}", self.0.len()),
                )
                .set_body_bytes(&self.0[start..=end])
        }
    }

    #[tokio::test]
    async fn a_streamed_book_reads_like_a_downloaded_one() {
        let server = MockServer::start().await;
        let license = fixture("license_aaxc.json")
            .replace("https://dcdn.audible.example", &server.uri())
            .replace("638582123", &encrypted().len().to_string());
        Mock::given(path(format!("/1.0/content/{ASIN}/licenserequest")))
            .respond_with(ResponseTemplate::new(200).set_body_string(license))
            .mount(&server)
            .await;
        Mock::given(path(format!("/{ASIN}.aaxc")))
            .respond_with(Ranges(encrypted()))
            .mount(&server)
            .await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().to_str().unwrap().to_owned();
        let stream = account.stream(ASIN.into(), folder).await.unwrap();

        assert_eq!(stream.size(), encrypted().len() as u64);
        let whole = stream.clone().read(0, u32::MAX).await.unwrap();
        assert_eq!(whole.len() as u64, stream.size());
        assert_eq!(&whole[8..12], b"M4B ");
        let middle = stream.clone().read(5_000, 100).await.unwrap();
        assert_eq!(middle, whole[5_000..5_100]);
        assert!(stream.read(1 << 40, 100).await.unwrap().is_empty());
    }

    #[test]
    fn only_the_last_few_books_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        for age in 0..5 {
            let book = folder.path().join(format!("B{age}.m4b"));
            std::fs::write(&book, "audio").unwrap();
            std::fs::write(book.with_extension("m4b.ranges"), "{}").unwrap();
            let used = SystemTime::now() - std::time::Duration::from_secs(60 * age);
            let file = std::fs::File::options().write(true).open(&book).unwrap();
            file.set_modified(used).unwrap();
        }
        prune(folder.path());
        let mut left: Vec<_> = std::fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let kept =
            ["B0", "B1", "B2"].map(|book| [format!("{book}.m4b"), format!("{book}.m4b.ranges")]);
        assert_eq!(left, kept.concat());
    }
}
