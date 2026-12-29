//! Playing a book while it arrives.
//!
//! What was heard is kept as `<asin>.m4b` with `<asin>.m4b.ranges` beside it,
//! for the last few books, so going back doesn't fetch it again.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use audible::models::Quality;
use audible::stream::{StreamOptions, StreamSource};
use audible::{Asin, Audible, AudibleClient, Error};
use tokio::task::JoinHandle;

use crate::error::BridgeError;
use crate::runtime::run;

/// How many books' audio is kept.
const KEEP_BOOKS: usize = 3;

/// How far past the player to fetch: three minutes at the highest quality.
const AHEAD: u64 = 3 * 1024 * 1024;

/// How much sound to have ready where the player is about to start, in seconds.
const READY: f64 = 8.;

fn options() -> StreamOptions {
    StreamOptions {
        // Eight seconds of sound, so little is waited for after a jump.
        min_fetch: 128 * 1024,
        past_tables: 64 * 1024,
        prefetch_chunk: 256 * 1024,
        prefetch_parallel: 2,
        // A connection a phone lost never answers. The player has more than
        // this in hand by the time it is tried again.
        request_timeout: Duration::from_secs(20),
        trust_cache: true,
        sound_only: true,
        ..StreamOptions::default()
    }
}

/// A book that can be read from any place, as the file a player would open.
#[derive(uniffi::Object)]
pub struct BookStream {
    source: Arc<StreamSource>,
    client: Audible,
    asin: Asin,
    kept: PathBuf,
    /// What came with the tables ends here. A player reads on into it before
    /// it goes to the listener's place, which is no sign of where that is.
    opening_ends: u64,
    ahead: Mutex<Option<Ahead>>,
    /// One new licence at a time when the address runs out.
    renewing: tokio::sync::Mutex<()>,
    license_ms: u64,
    tables_ms: u64,
}

/// What is being fetched before the player asks for it.
struct Ahead {
    start: u64,
    end: u64,
    fetch: JoinHandle<()>,
}

/// How opening a book went, and what it has cost since.
#[derive(uniffi::Record)]
pub struct StreamCost {
    /// Waiting for Audible to allow it.
    pub license_ms: u64,
    /// Getting the start of the file, which says where everything else is.
    pub tables_ms: u64,
    /// Requests for the file.
    pub requests: u64,
    /// Bytes of the file they brought.
    pub bytes: u64,
}

#[uniffi::export]
impl BookStream {
    /// The whole file's size.
    pub fn size(&self) -> u64 {
        self.source.len()
    }

    /// How opening went, and the traffic so far.
    pub fn cost(&self) -> StreamCost {
        let (requests, bytes) = self.source.traffic();
        StreamCost {
            license_ms: self.license_ms,
            tables_ms: self.tables_ms,
            requests,
            bytes,
        }
    }

    /// Up to `length` bytes from `offset`: those that are here, or else the
    /// next to arrive. Empty at the end.
    pub async fn read(self: Arc<Self>, offset: u64, length: u32) -> Result<Vec<u8>, BridgeError> {
        run(async move {
            self.stop_fetching_elsewhere(offset);
            let bytes = self.next_bytes(offset, length as usize).await?;
            self.fetch_ahead(offset + bytes.len() as u64);
            Ok(bytes)
        })
        .await
    }

    /// Like [`read`](Self::read), for a reader beside the player. It leaves
    /// alone what is being fetched for the player.
    pub async fn read_beside(
        self: Arc<Self>,
        offset: u64,
        length: u32,
    ) -> Result<Vec<u8>, BridgeError> {
        run(async move { Ok(self.next_bytes(offset, length as usize).await?) }).await
    }

    /// Gets the sound at `place_ms` before the player asks for it.
    pub async fn make_ready(self: Arc<Self>, place_ms: u64) -> Result<(), BridgeError> {
        run(async move {
            let place = place_ms as f64 / 1000.;
            let ready = self.source.prefetch_time(place, place + READY, &|_| ());
            Ok(ready.await?)
        })
        .await
    }
}

impl BookStream {
    /// Reads, with a new licence if the address has run out.
    async fn next_bytes(&self, offset: u64, length: usize) -> Result<Vec<u8>, Error> {
        let mut read = self.source.read_some(offset, length).await;
        if matches!(read, Err(Error::UrlExpired { .. })) {
            let _one = self.renewing.lock().await;
            // Another reader may have renewed it by now.
            read = self.source.read_some(offset, length).await;
            if matches!(read, Err(Error::UrlExpired { .. })) {
                let license = self.client.license(&self.asin, Quality::High).await?;
                self.source.set_url(license.download_url);
                read = self.source.read_some(offset, length).await;
            }
        }
        if matches!(read, Err(Error::InvalidMedia(_))) {
            // Audible has another file now, so the next try starts over.
            remove(&self.kept);
        }
        read
    }

    fn stop_fetching_elsewhere(&self, offset: u64) {
        let mut ahead = self.ahead.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(other) = ahead.take_if(|ahead| offset < ahead.start || offset > ahead.end) {
            other.fetch.abort();
        }
    }

    /// Keeps [`AHEAD`] bytes from `offset` coming. A failure is left for the
    /// read that needs those bytes, which tries again and can say so.
    fn fetch_ahead(&self, offset: u64) {
        let mut ahead = self.ahead.lock().unwrap_or_else(PoisonError::into_inner);
        let busy = ahead
            .as_ref()
            .is_some_and(|ahead| !ahead.fetch.is_finished());
        let end = (offset + AHEAD).min(self.source.len());
        let start = self.source.cached_until(offset);
        let enough = start == self.source.len() || start - offset > AHEAD / 2;
        if offset <= self.opening_ends || busy || enough {
            return;
        }
        let source = self.source.clone();
        let fetch = tokio::spawn(async move {
            source.prefetch(start, end).await.ok();
        });
        *ahead = Some(Ahead {
            start: offset,
            end,
            fetch,
        });
    }
}

#[cfg(test)]
impl BookStream {
    /// The stretch being fetched, or last fetched, ahead of the player.
    pub(crate) fn ahead_now(&self) -> Option<(u64, u64)> {
        let ahead = self.ahead.lock().unwrap();
        ahead.as_ref().map(|ahead| (ahead.start, ahead.end))
    }

    pub(crate) fn is_fetching_ahead(&self) -> bool {
        let ahead = self.ahead.lock().unwrap();
        ahead
            .as_ref()
            .is_some_and(|ahead| !ahead.fetch.is_finished())
    }

    pub(crate) fn is_kept(&self, start: u64, end: u64) -> bool {
        self.source.cached_until(start) >= end
    }
}

impl Drop for BookStream {
    fn drop(&mut self) {
        let ahead = self.ahead.get_mut().unwrap_or_else(PoisonError::into_inner);
        if let Some(ahead) = ahead {
            ahead.fetch.abort();
        }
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
    let asked = Instant::now();
    let license = client.license(&asin, Quality::High).await?;
    let license_ms = asked.elapsed().as_millis() as u64;
    let opened = Instant::now();
    let open = |http| StreamSource::open_with(http, &license, kept.clone(), options());
    let http = client.http().reqwest().clone();
    let source = match open(http.clone()).await {
        // Damaged audio would fail the same way every time, so start it over.
        Err(Error::InvalidMedia(_) | Error::Crypto(_)) if had_some => {
            remove(&kept);
            open(http).await?
        }
        source => source?,
    };
    if let Ok(file) = std::fs::File::options().write(true).open(&kept) {
        file.set_modified(SystemTime::now()).ok();
    }
    prune(&directory);
    Ok(Arc::new(BookStream {
        opening_ends: source.cached_until(0),
        source: Arc::new(source),
        client,
        asin,
        kept,
        ahead: Mutex::new(None),
        renewing: Default::default(),
        license_ms,
        tables_ms: opened.elapsed().as_millis() as u64,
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
        let mut whole = Vec::new();
        while (whole.len() as u64) < stream.size() {
            let next = stream.clone().read(whole.len() as u64, u32::MAX).await;
            whole.extend(next.unwrap());
        }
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
