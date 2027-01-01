//! Downloading a book and turning it into a file any player can open.
//!
//! In the books folder, `<asin>.m4b` is a finished book. While it is on its
//! way there is `<asin>.<mark>.aaxc`, or the same with `.part`; the mark stands
//! for the exact file and key, so a download only ever goes on with its own.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use audible::api::content::{ContentDrm, License};
use audible::credentials::Secret;
use audible::download::{Downloader, Progress, ProgressCallback};
use audible::drm::{Decrypter, DecryptionKey, NativeDecrypter};
use audible::models::Quality;
use audible::{Asin, Audible, AudibleClient};
use reqwest::header::HeaderMap;
use sha2::{Digest, Sha256};
use tokio::fs;
use tokio::sync::Mutex;

use crate::error::BridgeError;
use crate::runtime::run;

/// Room to leave on the phone.
const SPARE_BYTES: u64 = 200 * 1024 * 1024;

/// Held while finished files are made or removed. A conversion goes on after
/// its download is stopped, and nothing may touch its files meanwhile.
static FINISHING: Mutex<()> = Mutex::const_new(());

/// How good, and how big, a download is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SoundQuality {
    /// Audible's highest bitrate, usually about 128 kbit/s.
    High,
    /// About 64 kbit/s: half the size, fine for speech.
    Standard,
}

impl From<SoundQuality> for Quality {
    fn from(quality: SoundQuality) -> Self {
        match quality {
            SoundQuality::High => Self::High,
            SoundQuality::Standard => Self::Normal,
        }
    }
}

/// Which part of the work is moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DownloadStep {
    /// Fetching the file.
    Downloading,
    /// Making it playable.
    Preparing,
}

/// Hears how far a download is.
#[uniffi::export(with_foreign)]
pub trait DownloadProgress: Send + Sync {
    /// Called about every half megabyte. `total` is 0 when it isn't known.
    fn moved(&self, step: DownloadStep, done: u64, total: u64);
}

/// The finished file, if `asin` was downloaded to `directory`.
pub(crate) fn finished_file(directory: &Path, asin: &Asin) -> PathBuf {
    directory.join(format!("{asin}.m4b"))
}

/// Deletes everything a download of `asin` left in `directory`. Stop the
/// download first; a conversion still running is waited for.
#[uniffi::export]
pub async fn remove_download(directory: String, asin: String) -> Result<(), BridgeError> {
    run(async move {
        let asin = Asin::new(asin)?;
        let _finishing = FINISHING.lock().await;
        remove_files(Path::new(&directory), &asin, |_| false).await?;
        Ok(())
    })
    .await
}

/// Deletes `asin`'s files, apart from the names `keep` picks. Returns how many
/// bytes that freed.
async fn remove_files(
    directory: &Path,
    asin: &Asin,
    keep: impl Fn(&str) -> bool,
) -> Result<u64, BridgeError> {
    let mut freed = 0;
    let prefix = format!("{asin}.");
    let mut entries = match fs::read_dir(directory).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(audible::Error::from(error).into()),
    };
    while let Some(entry) = entries.next_entry().await.map_err(audible::Error::from)? {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(&prefix) && !keep(&name) {
            let size = length(&entry.path()).await;
            fs::remove_file(entry.path())
                .await
                .map_err(audible::Error::from)?;
            freed += size;
        }
    }
    Ok(freed)
}

/// Downloads `asin` to `directory`, going on from where an earlier try
/// stopped. `free_bytes` is the room on the phone.
pub(crate) async fn download(
    client: &Audible,
    asin: &Asin,
    quality: SoundQuality,
    directory: &Path,
    free_bytes: u64,
    progress: Arc<dyn DownloadProgress>,
) -> Result<Option<License>, BridgeError> {
    let output = finished_file(directory, asin);
    if is_finished(&output).await {
        return Ok(None);
    }
    let license = client.license(asin, quality.into()).await?;
    let size = license
        .content_reference
        .as_ref()
        .and_then(|content| content.content_size_in_bytes)
        .unwrap_or(0);
    let fetched = directory.join(format!("{asin}.{}.aaxc", mark(&license.drm, size)));
    let part = Downloader::part_path(&fetched);
    let freed = {
        let _finishing = FINISHING.lock().await;
        if is_finished(&output).await {
            return Ok(Some(license));
        }
        remove_files(directory, asin, |name| {
            [&fetched, &part].iter().any(|file| file.ends_with(name))
        })
        .await?
    };
    let free_bytes = free_bytes + freed;
    let have = length(&fetched).await.max(length(&part).await);
    // AAXC can be decrypted in place, so room for a second copy isn't required.
    let needed = size.saturating_sub(have) + SPARE_BYTES;
    if free_bytes < needed {
        return Err(BridgeError::NoSpace(format!(
            "{needed} bytes needed, {free_bytes} free"
        )));
    }
    if !is_finished(&fetched).await {
        let report = callback(progress.clone(), DownloadStep::Downloading);
        fetch(client, &license.download_url, &fetched, report).await?;
    }
    // With room for a copy, one that is interrupted here goes on from the
    // fetched file instead of fetching it again.
    let in_place = size == 0 || free_bytes < needed + size;
    let report = callback(progress, DownloadStep::Preparing);
    // Its own task, so stopping the download doesn't free the files under it.
    let key = license.drm.clone();
    tokio::spawn(async move { finish(&fetched, &output, key, in_place, report).await })
        .await
        .map_err(|_| BridgeError::Other("making the book playable failed".into()))??;
    Ok(Some(license))
}

async fn fetch(
    client: &Audible,
    url: &Secret,
    to: &Path,
    report: ProgressCallback,
) -> Result<(), BridgeError> {
    let downloader = Downloader::new(client.http().reqwest().clone());
    match downloader
        .download(url.expose(), &HeaderMap::new(), to, Some(report))
        .await
    {
        Ok(_) => Ok(()),
        // The address ran out, not the sign-in. The next try gets a new one.
        Err(audible::Error::Unauthorized { status, .. }) => Err(BridgeError::Busy(format!(
            "the download address was refused ({status})"
        ))),
        Err(error) => Err(error.into()),
    }
}

async fn finish(
    fetched: &Path,
    output: &Path,
    drm: ContentDrm,
    in_place: bool,
    report: ProgressCallback,
) -> audible::Result<()> {
    let _finishing = FINISHING.lock().await;
    match drm {
        ContentDrm::None => fs::rename(fetched, output).await?,
        ContentDrm::Aaxc(key) => {
            // Both write beside `output` and move it there when it is whole.
            let copied = if in_place {
                None
            } else {
                let made = NativeDecrypter
                    .decrypt(fetched, output, &key, Some(report.clone()))
                    .await;
                // Another download may have taken the room since.
                Some(made).filter(|made| !is_full(made))
            };
            let made = match copied {
                Some(made) => made,
                None => {
                    fs::remove_file(output.with_extension("m4b.tmp")).await.ok();
                    NativeDecrypter
                        .decrypt_in_place(fetched, output, &key, Some(report))
                        .await
                }
            };
            if made.is_err() {
                fs::remove_file(output.with_extension("m4b.tmp")).await.ok();
            }
            // A damaged file would fail the same way every time, so it is
            // fetched again. One there was no room to convert is fine.
            if !matches!(&made, Err(audible::Error::Io(error)) if error.kind() != ErrorKind::UnexpectedEof)
            {
                fs::remove_file(fetched).await.ok();
            }
            made?;
        }
    }
    Ok(())
}

fn is_full(made: &audible::Result<()>) -> bool {
    matches!(made, Err(audible::Error::Io(error)) if error.kind() == ErrorKind::StorageFull)
}

fn callback(progress: Arc<dyn DownloadProgress>, step: DownloadStep) -> ProgressCallback {
    Arc::new(move |at: Progress| progress.moved(step, at.downloaded, at.total.unwrap_or(0)))
}

fn mark(drm: &ContentDrm, size: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(size.to_le_bytes());
    if let ContentDrm::Aaxc(DecryptionKey::Aaxc { key, iv }) = drm {
        hasher.update(key);
        hasher.update(iv);
    }
    hex::encode(&hasher.finalize()[..8])
}

async fn is_finished(file: &Path) -> bool {
    fs::try_exists(file).await.unwrap_or(false)
}

async fn length(file: &Path) -> u64 {
    fs::metadata(file)
        .await
        .map_or(0, |metadata| metadata.len())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex as StdMutex;

    use wiremock::matchers::{body_partial_json, header, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::account::Account;
    use crate::testing::{MemoryVault, encrypted, fixture, sign_in};

    const ASIN: &str = "B002V5D7RU";
    const PLENTY: u64 = 1 << 40;

    #[derive(Default)]
    struct Steps(StdMutex<Vec<(DownloadStep, u64, u64)>>);

    impl DownloadProgress for Steps {
        fn moved(&self, step: DownloadStep, done: u64, total: u64) {
            self.0.lock().unwrap().push((step, done, total));
        }
    }

    async fn account(server: &MockServer) -> Arc<Account> {
        let license = fixture("license_aaxc.json")
            .replace("https://dcdn.audible.example", &server.uri())
            .replace("638582123", &encrypted().len().to_string());
        Mock::given(path(format!("/1.0/content/{ASIN}/licenserequest")))
            .respond_with(ResponseTemplate::new(200).set_body_string(license))
            .mount(server)
            .await;
        sign_in(server, Arc::new(MemoryVault::default())).await
    }

    fn names(directory: &Path) -> Vec<String> {
        std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    async fn start(
        account: &Account,
        directory: &Path,
        free_bytes: u64,
        steps: Arc<Steps>,
    ) -> Result<crate::Contents, BridgeError> {
        let directory = directory.to_str().unwrap().to_owned();
        account
            .download(
                ASIN.into(),
                SoundQuality::High,
                directory,
                free_bytes,
                steps,
            )
            .await
    }

    #[tokio::test]
    async fn an_interrupted_download_goes_on_and_ends_playable() {
        let server = MockServer::start().await;
        let account = account(&server).await;
        let file = encrypted();
        let half = file.len() / 2;
        let cut = Mock::given(path(format!("/{ASIN}.aaxc")))
            .respond_with(ResponseTemplate::new(404))
            .mount_as_scoped(&server)
            .await;
        let books = tempfile::tempdir().unwrap();
        let refused = start(&account, books.path(), PLENTY, Arc::default()).await;
        assert!(matches!(refused, Err(BridgeError::NotAvailable(_))));
        drop(cut);

        // What a stopped download leaves, next to one of another file.
        let license = account.license_for_test(ASIN).await;
        let mark = mark(&license.drm, file.len() as u64);
        let part = books.path().join(format!("{ASIN}.{mark}.aaxc.part"));
        std::fs::write(part, &file[..half]).unwrap();
        std::fs::write(books.path().join(format!("{ASIN}.0000.aaxc.part")), "old").unwrap();
        std::fs::write(books.path().join("B07PWF7VKB.m4b"), "another book").unwrap();
        Mock::given(path(format!("/{ASIN}.aaxc")))
            .and(header("range", format!("bytes={half}-")))
            .respond_with(
                ResponseTemplate::new(206)
                    .insert_header(
                        "content-range",
                        format!("bytes {half}-{}/{}", file.len() - 1, file.len()),
                    )
                    .set_body_bytes(&file[half..]),
            )
            .expect(1)
            .mount(&server)
            .await;

        let steps = Arc::new(Steps::default());
        let contents = start(&account, books.path(), PLENTY, steps.clone())
            .await
            .unwrap();
        assert_eq!(contents.length_ms, 3_205_481);
        let mut left = names(books.path());
        left.sort();
        assert_eq!(left, [format!("{ASIN}.m4b"), "B07PWF7VKB.m4b".into()]);
        let book = std::fs::read(books.path().join(format!("{ASIN}.m4b"))).unwrap();
        assert_eq!(&book[8..12], b"M4B ");
        let steps = steps.0.lock().unwrap();
        assert_eq!(steps[0].1, half as u64);
        assert_eq!(steps.last().unwrap().0, DownloadStep::Preparing);
    }

    #[tokio::test]
    async fn the_smaller_file_is_asked_for() {
        let server = MockServer::start().await;
        let account = sign_in(&server, Arc::new(MemoryVault::default())).await;
        Mock::given(path(format!("/1.0/content/{ASIN}/licenserequest")))
            .and(body_partial_json(
                serde_json::json!({"quality": Quality::Normal.as_str()}),
            ))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;
        let books = tempfile::tempdir().unwrap();
        let directory = books.path().to_str().unwrap().to_owned();
        account
            .download(
                ASIN.into(),
                SoundQuality::Standard,
                directory,
                PLENTY,
                Arc::<Steps>::default(),
            )
            .await
            .unwrap_err();
    }

    #[tokio::test]
    async fn a_full_phone_downloads_nothing() {
        let server = MockServer::start().await;
        let account = account(&server).await;
        let books = tempfile::tempdir().unwrap();
        let full = start(&account, books.path(), SPARE_BYTES, Arc::default()).await;
        assert!(matches!(full, Err(BridgeError::NoSpace(_))));
        assert!(names(books.path()).is_empty());
    }

    #[tokio::test]
    async fn in_place_decryption_needs_no_second_copy() {
        let server = MockServer::start().await;
        let account = account(&server).await;
        let file = encrypted();
        Mock::given(path(format!("/{ASIN}.aaxc")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(file.clone()))
            .expect(1)
            .mount(&server)
            .await;
        let books = tempfile::tempdir().unwrap();
        // Exactly 1x file size + SPARE_BYTES (previously failed because AAXC
        // required 2x file size + SPARE_BYTES).
        start(
            &account,
            books.path(),
            file.len() as u64 + SPARE_BYTES,
            Arc::default(),
        )
        .await
        .unwrap();
        assert_eq!(names(books.path()), [format!("{ASIN}.m4b")]);
        let book = std::fs::read(books.path().join(format!("{ASIN}.m4b"))).unwrap();
        assert_eq!(&book[8..12], b"M4B ");
    }

    #[test]
    fn only_a_full_phone_turns_a_copy_into_decrypting_in_place() {
        let failed = |kind: ErrorKind| Err(audible::Error::Io(kind.into()));
        assert!(is_full(&failed(ErrorKind::StorageFull)));
        assert!(!is_full(&failed(ErrorKind::UnexpectedEof)));
        assert!(!is_full(&Ok(())));
    }

    /// Whether the fetched file is there while the book is made playable.
    struct Fetched(std::path::PathBuf, StdMutex<Option<bool>>);

    impl DownloadProgress for Fetched {
        fn moved(&self, step: DownloadStep, _: u64, _: u64) {
            if step == DownloadStep::Preparing {
                let kept = names(&self.0).iter().any(|name| name.ends_with(".aaxc"));
                *self.1.lock().unwrap() = Some(kept);
            }
        }
    }

    #[tokio::test]
    async fn with_room_the_fetched_file_stays_until_the_book_is_whole() {
        let server = MockServer::start().await;
        let account = account(&server).await;
        let file = encrypted();
        Mock::given(path(format!("/{ASIN}.aaxc")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(file.clone()))
            .mount(&server)
            .await;
        let twice = 2 * file.len() as u64 + SPARE_BYTES;
        for (free, kept) in [(twice, true), (twice - 1, false)] {
            let books = tempfile::tempdir().unwrap();
            let seen = Arc::new(Fetched(books.path().to_owned(), StdMutex::default()));
            let directory = books.path().to_str().unwrap().to_owned();
            account
                .download(
                    ASIN.into(),
                    SoundQuality::High,
                    directory,
                    free,
                    seen.clone(),
                )
                .await
                .unwrap();
            assert_eq!(*seen.1.lock().unwrap(), Some(kept));
            assert_eq!(names(books.path()), [format!("{ASIN}.m4b")]);
        }
    }

    #[tokio::test]
    async fn a_damaged_file_is_fetched_again() {
        let server = MockServer::start().await;
        let account = account(&server).await;
        let books = tempfile::tempdir().unwrap();
        let license = account.license_for_test(ASIN).await;
        let mark = mark(&license.drm, encrypted().len() as u64);
        let fetched = books.path().join(format!("{ASIN}.{mark}.aaxc"));
        std::fs::write(fetched, "not a book").unwrap();
        let damaged = start(&account, books.path(), PLENTY, Arc::default()).await;
        assert!(matches!(damaged, Err(BridgeError::Other(_))));
        assert!(names(books.path()).is_empty());
    }

    #[tokio::test]
    async fn what_a_stopped_conversion_left_counts_as_room() {
        let server = MockServer::start().await;
        let account = account(&server).await;
        let books = tempfile::tempdir().unwrap();
        let license = account.license_for_test(ASIN).await;
        let size = encrypted().len() as u64;
        let mark = mark(&license.drm, size);
        std::fs::write(
            books.path().join(format!("{ASIN}.{mark}.aaxc")),
            encrypted(),
        )
        .unwrap();
        std::fs::write(books.path().join(format!("{ASIN}.m4b.tmp")), encrypted()).unwrap();
        start(&account, books.path(), SPARE_BYTES, Arc::default())
            .await
            .unwrap();
        assert_eq!(names(books.path()), [format!("{ASIN}.m4b")]);
    }

    #[tokio::test]
    async fn a_refused_address_isnt_a_lost_sign_in() {
        let server = MockServer::start().await;
        let account = account(&server).await;
        Mock::given(path(format!("/{ASIN}.aaxc")))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;
        let books = tempfile::tempdir().unwrap();
        let refused = start(&account, books.path(), PLENTY, Arc::default()).await;
        assert!(matches!(refused, Err(BridgeError::Busy(_))));
    }

    #[tokio::test]
    async fn deleting_takes_every_file_of_that_book_only() {
        let books = tempfile::tempdir().unwrap();
        for name in [
            "B1.m4b",
            "B1.77.aaxc",
            "B1.77.aaxc.part",
            "B1.m4b.tmp",
            "B10.m4b",
        ] {
            std::fs::write(books.path().join(name), "audio").unwrap();
        }
        let folder = books.path().to_str().unwrap().to_owned();
        remove_download(folder.clone(), "B1".into()).await.unwrap();
        assert_eq!(names(books.path()), ["B10.m4b"]);
        assert!(remove_download(folder, "../B10".into()).await.is_err());
    }
}
