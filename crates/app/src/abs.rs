//! Desktop Audiobookshelf integration (macOS, Windows, Linux), built on the
//! shared `crates/audiobookshelf` client crate.
//!
//! Each server book gets a deterministic ASIN-shaped id (`"ABS00"` + 15 hex
//! digits from SHA-256 of server URL + item id) so the library, shelves,
//! search, bookmarks, player, and read along treat it like any other book.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use audiobookshelf::{
    AbsChapter, AbsClient, AbsItem, AbsPlaySession, AbsSeries, AbsServerStatus, AbsSessionLocal,
    AbsVault, AbsVaultError, probe_server, restore_abs_client, sign_in_abs,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const PREFIX: &str = "ABS00";
/// Dedicated account key under `Accounts/` for Audiobookshelf positions and
/// bookmarks so they stay intact when signing in or out of Audible.
pub(crate) const ABS_ACCOUNT_KEY: &str =
    "1111111111111111111111111111111111111111111111111111111111111111";

/// True when `asin` belongs to an Audiobookshelf server book.
pub fn is_abs(asin: &audible::Asin) -> bool {
    asin.as_str().starts_with(PREFIX)
}

/// Deterministic 20-character ASIN-shaped id for `(server_url, item_id)`.
pub fn make_asin(server_url: &str, item_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(server_url.trim_end_matches('/').as_bytes());
    hasher.update(b"\0");
    hasher.update(item_id.as_bytes());
    let hex = hex::encode_upper(hasher.finalize());
    format!("{PREFIX}{}", &hex[..15])
}

/// Connection info shown in Settings and the library switcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbsConnection {
    pub server_url: String,
    pub host: String,
    pub username: String,
    pub is_http: bool,
    pub offline: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedSeries {
    name: String,
    sequence: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedChapter {
    title: String,
    start_ms: u64,
    end_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AbsBookRecord {
    pub asin: String,
    pub server_url: String,
    pub item_id: String,
    pub library_id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    pub author: String,
    pub narrator: String,
    #[serde(default)]
    pub series: Vec<CachedSeries>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub published_year: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    pub duration_ms: u64,
    pub added_at_ms: i64,
    pub updated_at_ms: i64,
    pub size_bytes: u64,
    pub has_cover: bool,
    #[serde(default)]
    pub podcast: bool,
    #[serde(default)]
    pub chapters: Vec<CachedChapter>,
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub finished: bool,
    #[serde(default)]
    pub progress_updated_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QueuedOfflineSession {
    id: String,
    item_id: String,
    duration_ms: u64,
    current_time_ms: u64,
    time_listened_secs: u64,
    start_time_ms: u64,
    started_at_ms: i64,
    updated_at_ms: i64,
}

/// File-backed token vault stored under the app's private support directory
/// (0600 on Unix). Passwords are never saved.
struct DesktopAbsVault {
    path: PathBuf,
}

impl DesktopAbsVault {
    fn default_path() -> anyhow::Result<Self> {
        Ok(Self {
            path: root_dir()?.join("session.json"),
        })
    }
}

impl AbsVault for DesktopAbsVault {
    fn load(&self) -> Result<Option<Vec<u8>>, AbsVaultError> {
        if !self.path.is_file() {
            return Ok(None);
        }
        std::fs::read(&self.path)
            .map(Some)
            .map_err(|e| AbsVaultError::Failed {
                reason: e.to_string(),
            })
    }

    fn save(&self, secret: Vec<u8>) -> Result<(), AbsVaultError> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AbsVaultError::Failed {
                reason: e.to_string(),
            })?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, &secret).map_err(|e| AbsVaultError::Failed {
            reason: e.to_string(),
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, &self.path).map_err(|e| AbsVaultError::Failed {
            reason: e.to_string(),
        })?;
        Ok(())
    }

    fn delete(&self) -> Result<(), AbsVaultError> {
        if self.path.exists() {
            std::fs::remove_file(&self.path).map_err(|e| AbsVaultError::Failed {
                reason: e.to_string(),
            })?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct State {
    client: Option<Arc<AbsClient>>,
    offline: bool,
    books: Vec<AbsBookRecord>,
    loaded_from_disk: bool,
    /// Active streaming session ids by `item_id`.
    active_sessions: HashMap<String, String>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::default()))
}

fn root_dir() -> anyhow::Result<PathBuf> {
    Ok(crate::paths::support()?.join("Audiobookshelf"))
}

fn books_cache_path() -> anyhow::Result<PathBuf> {
    Ok(root_dir()?.join("books.json"))
}

fn offline_queue_path() -> anyhow::Result<PathBuf> {
    Ok(root_dir()?.join("offline_sessions.json"))
}

fn downloads_dir(asin: &audible::Asin) -> anyhow::Result<PathBuf> {
    Ok(root_dir()?.join("Downloads").join(asin.as_str()))
}

fn ensure_loaded() {
    let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    if guard.loaded_from_disk {
        return;
    }
    guard.loaded_from_disk = true;
    if let Ok(vault) = DesktopAbsVault::default_path()
        && let Ok(Some(client)) = restore_abs_client(Arc::new(vault))
    {
        guard.client = Some(client);
    }
    if let Ok(path) = books_cache_path()
        && let Ok(bytes) = std::fs::read(path)
        && let Ok(books) = serde_json::from_slice::<Vec<AbsBookRecord>>(&bytes)
    {
        guard.books = books;
    }
}

fn save_books_cache(books: &[AbsBookRecord]) {
    if let Ok(path) = books_cache_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec(books) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
}

fn host_of(server_url: &str) -> String {
    reqwest::Url::parse(server_url)
        .ok()
        .and_then(|u| {
            let host = u.host_str()?.to_string();
            match u.port() {
                Some(p) if p != 80 && p != 443 => Some(format!("{host}:{p}")),
                _ => Some(host),
            }
        })
        .unwrap_or_else(|| {
            server_url
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .split('/')
                .next()
                .unwrap_or(server_url)
                .to_string()
        })
}

/// Whether an Audiobookshelf account is currently connected.
pub fn is_connected() -> bool {
    ensure_loaded();
    state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .client
        .is_some()
}

/// Current connection status, if signed in to Audiobookshelf.
pub fn connection() -> Option<AbsConnection> {
    ensure_loaded();
    let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    let client = guard.client.as_ref()?;
    let server_url = client.server_url();
    Some(AbsConnection {
        host: host_of(&server_url),
        server_url,
        username: client.username(),
        is_http: client.is_http(),
        offline: guard.offline,
    })
}

fn active_client() -> anyhow::Result<Arc<AbsClient>> {
    ensure_loaded();
    state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .client
        .clone()
        .ok_or_else(|| anyhow::anyhow!("Connect an Audiobookshelf server first"))
}

fn block_on<F: std::future::Future>(f: F) -> anyhow::Result<F::Output> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    Ok(rt.block_on(f))
}

/// Checks an Audiobookshelf server address via `GET /status`.
pub fn probe(address: String) -> anyhow::Result<AbsServerStatus> {
    block_on(probe_server(address))?.map_err(Into::into)
}

/// Signs in to Audiobookshelf, saves tokens to the private vault, and fetches
/// libraries and books.
pub fn sign_in(address: String, username: String, password: String) -> anyhow::Result<AbsConnection> {
    let vault = Arc::new(DesktopAbsVault::default_path()?);
    let client = block_on(sign_in_abs(address, username, password, vault))??;
    {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        guard.loaded_from_disk = true;
        guard.client = Some(client);
        guard.offline = false;
    }
    let _ = refresh();
    connection().ok_or_else(|| anyhow::anyhow!("Audiobookshelf sign-in didn't stay connected"))
}

/// Signs out of Audiobookshelf without touching Audible or local files.
pub fn sign_out() -> anyhow::Result<()> {
    ensure_loaded();
    let client = {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        guard.books.clear();
        guard.active_sessions.clear();
        guard.offline = false;
        guard.client.take()
    };
    if let Some(client) = client {
        let _ = block_on(client.sign_out());
    }
    if let Ok(path) = books_cache_path() {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

/// Refreshes libraries, items, and progress from the connected Audiobookshelf
/// server, flushing any queued offline listening sessions first.
pub fn refresh() -> anyhow::Result<()> {
    let Ok(client) = active_client() else {
        return Ok(());
    };
    flush_offline_sessions(&client);
    let fetched = block_on(async {
        let libs = client.clone().libraries().await?;
        let user = client.clone().user_state().await?;
        let progress_by_id: HashMap<String, audiobookshelf::AbsMediaProgress> = user
            .progress
            .into_iter()
            .map(|p| (p.item_id.clone(), p))
            .collect();
        let server_url = client.server_url();
        let mut records = Vec::new();
        for lib in libs {
            let items = client.clone().items(lib.id).await?;
            for mut item in items {
                // `/api/libraries/:id/items` omits chapters on some server versions;
                // fetch expanded details when missing so chapters show immediately.
                if item.chapters.is_empty()
                    && let Ok(expanded) = client.clone().item(item.id.clone()).await
                    && !expanded.chapters.is_empty()
                {
                    item.chapters = expanded.chapters;
                }
                let prog = progress_by_id.get(&item.id);
                records.push(record_from_item(&server_url, item, prog));
            }
        }
        Ok::<Vec<AbsBookRecord>, audiobookshelf::AbsError>(records)
    })?;

    match fetched {
        Ok(records) => {
            save_books_cache(&records);
            let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.books = records;
            guard.offline = false;
            Ok(())
        }
        Err(audiobookshelf::AbsError::Offline { reason }) => {
            let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.offline = true;
            Err(anyhow::anyhow!("Offline: {reason}"))
        }
        Err(other) => Err(other.into()),
    }
}

fn record_from_item(
    server_url: &str,
    item: AbsItem,
    progress: Option<&audiobookshelf::AbsMediaProgress>,
) -> AbsBookRecord {
    let asin = make_asin(server_url, &item.id);
    AbsBookRecord {
        asin,
        server_url: server_url.to_string(),
        item_id: item.id,
        library_id: item.library_id,
        title: item.title,
        subtitle: item.subtitle,
        author: item.author,
        narrator: item.narrator,
        series: item
            .series
            .into_iter()
            .map(|s: AbsSeries| CachedSeries {
                name: s.name,
                sequence: s.sequence,
            })
            .collect(),
        description: item.description,
        published_year: item.published_year,
        publisher: item.publisher,
        duration_ms: item.duration_ms,
        added_at_ms: item.added_at_ms,
        updated_at_ms: item.updated_at_ms,
        size_bytes: item.size_bytes,
        has_cover: item.has_cover,
        podcast: item.podcast,
        chapters: item
            .chapters
            .into_iter()
            .map(|c: AbsChapter| CachedChapter {
                title: c.title,
                start_ms: c.start_ms,
                end_ms: c.end_ms,
            })
            .collect(),
        position_ms: progress.map_or(0, |p| p.position_ms),
        finished: progress.is_some_and(|p| p.finished),
        progress_updated_at_ms: progress.map_or(0, |p| p.updated_at_ms),
    }
}

fn find_record(asin: &audible::Asin) -> Option<AbsBookRecord> {
    ensure_loaded();
    state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .books
        .iter()
        .find(|b| b.asin == asin.as_str())
        .cloned()
}

/// Converts cached Audiobookshelf books into `audible::models::LibraryItem`s.
pub fn library_items() -> Vec<audible::models::LibraryItem> {
    ensure_loaded();
    let books = state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .books
        .clone();
    books
        .into_iter()
        .filter_map(|book| {
            let added = chrono::DateTime::from_timestamp_millis(book.added_at_ms)
                .unwrap_or_default()
                .to_rfc3339();
            let percent = if book.finished {
                100.0
            } else if book.duration_ms > 0 && book.position_ms > 0 {
                (book.position_ms as f64 / book.duration_ms as f64 * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            let remaining_secs = if book.finished {
                0
            } else {
                book.duration_ms.saturating_sub(book.position_ms) / 1000
            };
            let authors: Vec<_> = book
                .author
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|name| serde_json::json!({"name": name}))
                .collect();
            let narrators: Vec<_> = book
                .narrator
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|name| serde_json::json!({"name": name}))
                .collect();
            let series: Vec<_> = book
                .series
                .iter()
                .map(|s| {
                    serde_json::json!({
                        "title": s.name,
                        "sequence": s.sequence,
                    })
                })
                .collect();
            let images = if book.has_cover {
                serde_json::json!({"500": format!("abs:{}", book.asin)})
            } else {
                serde_json::json!({})
            };
            serde_json::from_value(serde_json::json!({
                "asin": book.asin,
                "title": book.title,
                "subtitle": book.subtitle,
                "authors": authors,
                "narrators": narrators,
                "series": series,
                "publisher_summary": book.description,
                "publisher_name": book.publisher,
                "release_date": book.published_year,
                "runtime_length_min": book.duration_ms.div_ceil(60_000),
                "content_type": if book.podcast { "Podcast" } else { "Product" },
                "content_delivery_type": "SinglePartBook",
                "format_type": "unabridged",
                "product_images": images,
                "purchase_date": added,
                "is_finished": book.finished,
                "percent_complete": percent,
                "listening_status": {
                    "is_finished": book.finished,
                    "percent_complete": percent,
                    "time_remaining_seconds": remaining_secs,
                },
                "status": "Active",
                "origin_type": "Audiobookshelf",
            }))
            .ok()
        })
        .collect()
}

/// Merges Audiobookshelf books into `items` and records their listening
/// timestamps in `listened`.
pub fn merge(
    items: &mut Vec<audible::models::LibraryItem>,
    listened: &mut HashMap<String, i64>,
) {
    ensure_loaded();
    let abs_items = library_items();
    items.retain(|item| !is_abs(&item.asin));
    if !abs_items.is_empty() {
        items.extend(abs_items);
        items.sort_by(|a, b| b.purchase_date.cmp(&a.purchase_date));
    }
    let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    for book in &guard.books {
        if book.progress_updated_at_ms > 0 {
            let secs = book.progress_updated_at_ms / 1000;
            let entry = listened.entry(book.asin.clone()).or_default();
            *entry = (*entry).max(secs);
        }
    }
}

/// Fetches and caches cover image bytes for an Audiobookshelf book.
pub fn cover(asin: &audible::Asin) -> anyhow::Result<PathBuf> {
    let dir = crate::paths::cache()?.join("Covers");
    let path = dir.join(format!("{asin}.image"));
    if path.is_file() {
        return Ok(path);
    }
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    anyhow::ensure!(record.has_cover, "No cover");
    let client = active_client()?;
    let bytes = block_on(client.cover(record.item_id, 600))??;
    anyhow::ensure!(!bytes.is_empty(), "Empty cover");
    std::fs::create_dir_all(&dir)?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, &path)?;
    Ok(path)
}

/// Chapters for an Audiobookshelf book as `audible::models::ChapterInfo`.
pub fn chapter_info(asin: &audible::Asin) -> Option<audible::models::ChapterInfo> {
    let record = find_record(asin)?;
    chapter_info_from_record(&record)
}

/// Fetches full chapters from `/api/items/:id?expanded=1` when not yet cached.
pub fn fetch_chapters(asin: &audible::Asin) -> anyhow::Result<audible::models::ChapterInfo> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    if !record.chapters.is_empty()
        && let Some(info) = chapter_info_from_record(&record)
    {
        return Ok(info);
    }
    if let Ok(client) = active_client()
        && let Ok(Ok(full)) = block_on(client.item(record.item_id.clone()))
        && !full.chapters.is_empty()
    {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = guard.books.iter_mut().find(|b| b.asin == asin.as_str()) {
            cached.chapters = full
                .chapters
                .into_iter()
                .map(|c| CachedChapter {
                    title: c.title,
                    start_ms: c.start_ms,
                    end_ms: c.end_ms,
                })
                .collect();
            let updated = cached.clone();
            let snapshot = guard.books.clone();
            drop(guard);
            save_books_cache(&snapshot);
            if let Some(info) = chapter_info_from_record(&updated) {
                return Ok(info);
            }
        }
    }
    chapter_info_from_record(&record).ok_or_else(|| anyhow::anyhow!("No chapters"))
}

fn chapter_info_from_record(record: &AbsBookRecord) -> Option<audible::models::ChapterInfo> {
    let chapters: Vec<_> = if !record.chapters.is_empty() {
        record
            .chapters
            .iter()
            .enumerate()
            .map(|(idx, c)| {
                let title = if c.title.trim().is_empty() {
                    format!("Chapter {}", idx + 1)
                } else {
                    c.title.clone()
                };
                serde_json::json!({
                    "title": title,
                    "start_offset_ms": c.start_ms,
                    "length_ms": c.end_ms.saturating_sub(c.start_ms),
                })
            })
            .collect()
    } else if record.duration_ms > crate::local::PART_MS {
        // Books with no chapter tags on the server split cleanly into 20-minute parts,
        // matching local files so chapter skipping, sleep timer, and read along work.
        let part_ms = crate::local::PART_MS;
        let count = record.duration_ms.div_ceil(part_ms);
        (0..count)
            .map(|i| {
                let start = i * part_ms;
                let len = (record.duration_ms - start).min(part_ms);
                serde_json::json!({
                    "title": format!("Part {}", i + 1),
                    "start_offset_ms": start,
                    "length_ms": len,
                })
            })
            .collect()
    } else {
        vec![serde_json::json!({
            "title": record.title,
            "start_offset_ms": 0,
            "length_ms": record.duration_ms,
        })]
    };
    serde_json::from_value(serde_json::json!({
        "brandIntroDurationMs": 0,
        "brandOutroDurationMs": 0,
        "is_accurate": true,
        "runtime_length_ms": record.duration_ms,
        "runtime_length_sec": record.duration_ms / 1000,
        "chapters": chapters,
    }))
    .ok()
}

/// Returns the first downloaded audio file for `asin`, if downloaded.
pub fn downloaded_path(asin: &audible::Asin) -> Option<PathBuf> {
    let parts = joined(asin);
    if !parts.is_empty() && parts.iter().all(|p| p.path.is_file()) {
        return Some(parts[0].path.clone());
    }
    None
}

/// Multi-file parts manifest for a downloaded Audiobookshelf book.
pub fn joined(asin: &audible::Asin) -> Vec<crate::local::AudioPart> {
    let Ok(dir) = downloads_dir(asin) else {
        return Vec::new();
    };
    let manifest = dir.join("parts.json");
    let Ok(bytes) = std::fs::read(manifest) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Every downloaded Audiobookshelf book and its total size on disk.
pub fn downloaded_books() -> Vec<crate::backend::DownloadedBook> {
    let Ok(dir) = root_dir().map(|d| d.join("Downloads")) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(asin) = audible::Asin::new(name) else {
            continue;
        };
        if !is_abs(&asin) || downloaded_path(&asin).is_none() {
            continue;
        }
        let bytes = dir_size(&path);
        out.push(crate::backend::DownloadedBook { asin, bytes });
    }
    out
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Deletes a downloaded Audiobookshelf book's files.
pub fn remove_download(asin: &audible::Asin) -> anyhow::Result<u64> {
    let dir = downloads_dir(asin)?;
    if !dir.exists() {
        return Ok(0);
    }
    let bytes = dir_size(&dir);
    std::fs::remove_dir_all(&dir)?;
    Ok(bytes)
}

/// Downloads all audio files of an Audiobookshelf book for offline listening
/// and read along.
pub fn download(
    asin: &audible::Asin,
    progress: Arc<Mutex<audible::DownloadEvent>>,
) -> anyhow::Result<PathBuf> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let client = active_client()?;
    let dir = downloads_dir(asin)?;
    std::fs::create_dir_all(&dir)?;

    let full = block_on(client.clone().item(record.item_id.clone()))??;
    anyhow::ensure!(
        !full.audio_files.is_empty(),
        "Audiobookshelf server returned no audio files for this book"
    );
    let total_bytes: u64 = full.audio_files.iter().map(|f| f.size_bytes).sum();
    let mut downloaded_so_far = 0u64;
    let mut parts = Vec::with_capacity(full.audio_files.len());
    let mut offset_ms = 0u64;

    for (idx, file) in full.audio_files.iter().enumerate() {
        if let Ok(mut current) = progress.lock() {
            *current = audible::DownloadEvent::Downloading(audible::download::Progress {
                downloaded: downloaded_so_far,
                total: (total_bytes > 0).then_some(total_bytes),
            });
        }
        let safe_name = if file.filename.is_empty() {
            format!("part_{idx:03}.mp3")
        } else {
            format!(
                "{idx:03}_{}",
                file.filename.replace(['/', '\\', '\0'], "_")
            )
        };
        let target = dir.join(safe_name);
        let ev = block_on(client.clone().download_file(
            record.item_id.clone(),
            file.ino.clone(),
            target.to_string_lossy().into_owned(),
        ))??;
        downloaded_so_far += ev.downloaded_bytes;
        let len_ms = if file.duration_ms > 0 {
            file.duration_ms
        } else {
            record.duration_ms / full.audio_files.len().max(1) as u64
        };
        parts.push(crate::local::AudioPart {
            path: target,
            start_ms: offset_ms,
            length_ms: len_ms,
        });
        offset_ms += len_ms;
        if let Ok(mut current) = progress.lock() {
            *current = audible::DownloadEvent::Downloading(audible::download::Progress {
                downloaded: downloaded_so_far,
                total: (total_bytes > 0).then_some(total_bytes),
            });
        }
    }

    // Update cached chapters if expanded item returned richer chapters.
    if !full.chapters.is_empty() {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = guard.books.iter_mut().find(|b| b.asin == asin.as_str()) {
            cached.chapters = full
                .chapters
                .into_iter()
                .map(|c| CachedChapter {
                    title: c.title,
                    start_ms: c.start_ms,
                    end_ms: c.end_ms,
                })
                .collect();
        }
        let snapshot = guard.books.clone();
        drop(guard);
        save_books_cache(&snapshot);
    }

    let manifest = dir.join("parts.json");
    let tmp = dir.join("parts.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&parts)?)?;
    std::fs::rename(tmp, manifest)?;
    Ok(parts[0].path.clone())
}

/// Prepared playback source for an undownloaded Audiobookshelf book.
pub enum AbsPreparedStream {
    /// Single-file HTTP range stream played directly by `Player::open_stream`.
    Single(Arc<AbsStream>),
    /// Multi-file book streamed one track at a time on demand (starts in <1s).
    Multi {
        multi: Arc<AbsMultiStream>,
        track_index: usize,
        stream: Arc<AbsStream>,
    },
}

/// Multi-file Audiobookshelf streaming session: opens only the active track via
/// HTTP Range requests and swaps tracks on seek or track end, so a 30-file
/// audiobook starts playing in under a second with zero full-book download.
pub struct AbsMultiStream {
    client: Arc<AbsClient>,
    tracks: Vec<audiobookshelf::AbsAudioTrack>,
    total_duration_secs: f64,
}

impl AbsMultiStream {
    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    pub fn duration(&self) -> f64 {
        self.total_duration_secs
    }

    pub fn track_start_secs(&self, index: usize) -> f64 {
        self.tracks
            .get(index)
            .map_or(0.0, |t| t.start_offset_ms as f64 / 1000.0)
    }

    pub fn track_duration_secs(&self, index: usize) -> f64 {
        self.tracks
            .get(index)
            .map_or(0.0, |t| t.duration_ms as f64 / 1000.0)
    }

    pub fn track_index_at(&self, book_secs: f64) -> usize {
        if self.tracks.is_empty() {
            return 0;
        }
        let target_ms = (book_secs.max(0.0) * 1000.0) as u64;
        for (i, t) in self.tracks.iter().enumerate() {
            if target_ms < t.start_offset_ms.saturating_add(t.duration_ms) {
                return i;
            }
        }
        self.tracks.len() - 1
    }

    pub fn open_track(&self, index: usize) -> anyhow::Result<Arc<AbsStream>> {
        let track = self
            .tracks
            .get(index)
            .ok_or_else(|| anyhow::anyhow!("Track {index} out of range"))?;
        let stream = AbsStream::open(
            self.client.clone(),
            track.url.clone(),
            track.mime_type.clone(),
            track.duration_ms as f64 / 1000.0,
        )?;
        Ok(Arc::new(stream))
    }
}

/// Starts an Audiobookshelf streaming session at `start_secs`. Both single-file
/// and multi-file books stream on demand via HTTP Range requests and start
/// playing immediately without downloading the whole book.
pub fn open_stream(asin: &audible::Asin, start_secs: f64) -> anyhow::Result<AbsPreparedStream> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let client = active_client()?;
    let device = std::env::consts::OS.to_string();
    let session: AbsPlaySession =
        block_on(client.clone().start_play(record.item_id.clone(), device))??;
    anyhow::ensure!(
        !session.tracks.is_empty(),
        "Audiobookshelf server returned no playable tracks"
    );
    {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .active_sessions
            .insert(record.item_id.clone(), session.session_id.clone());
        if !session.chapters.is_empty()
            && let Some(cached) = guard.books.iter_mut().find(|b| b.asin == asin.as_str())
        {
            cached.chapters = session
                .chapters
                .iter()
                .map(|c| CachedChapter {
                    title: c.title.clone(),
                    start_ms: c.start_ms,
                    end_ms: c.end_ms,
                })
                .collect();
            let snapshot = guard.books.clone();
            drop(guard);
            save_books_cache(&snapshot);
        }
    }

    if session.tracks.len() == 1 {
        let track = &session.tracks[0];
        let stream = AbsStream::open(
            client,
            track.url.clone(),
            track.mime_type.clone(),
            session.duration_ms.max(track.duration_ms) as f64 / 1000.0,
        )?;
        return Ok(AbsPreparedStream::Single(Arc::new(stream)));
    }

    let computed_total_ms: u64 = session.tracks.iter().map(|t| t.duration_ms).sum();
    let total_duration_secs = session.duration_ms.max(computed_total_ms) as f64 / 1000.0;
    let multi = Arc::new(AbsMultiStream {
        client,
        tracks: session.tracks,
        total_duration_secs,
    });
    let track_index = multi.track_index_at(start_secs);
    let stream = multi.open_track(track_index)?;
    Ok(AbsPreparedStream::Multi {
        multi,
        track_index,
        stream,
    })
}

fn uti_for_mime(mime: &str) -> &'static str {
    let lower = mime.to_ascii_lowercase();
    if lower.contains("mpeg") || lower.contains("mp3") {
        "public.mp3"
    } else if lower.contains("mp4")
        || lower.contains("m4a")
        || lower.contains("m4b")
        || lower.contains("aac")
    {
        "com.apple.m4a-audio"
    } else if lower.contains("flac") {
        "org.xiph.flac"
    } else if lower.contains("wav") {
        "com.microsoft.waveform-audio"
    } else if lower.contains("ogg") {
        "org.xiph.ogg-vorbis"
    } else {
        "public.mp3"
    }
}

/// Authenticated random-access HTTP Range stream for a single-file
/// Audiobookshelf book, implementing [`crate::player::StreamRead`].
pub struct AbsStream {
    client: Arc<AbsClient>,
    url: String,
    uti: &'static str,
    total_len: u64,
    duration_secs: f64,
    http: reqwest::Client,
    runtime: tokio::runtime::Runtime,
    /// Small in-memory block cache (512 KiB) to avoid tiny range requests.
    block: Mutex<Option<(u64, Vec<u8>)>>,
}

impl AbsStream {
    fn open(
        client: Arc<AbsClient>,
        url: String,
        mime_type: String,
        duration_secs: f64,
    ) -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("abs-stream")
            .enable_all()
            .build()?;
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .build()?;
        let total_len = runtime.block_on(async {
            let token = client.access_token();
            let mut resp = http
                .get(&url)
                .bearer_auth(&token)
                .header(reqwest::header::RANGE, "bytes=0-0")
                .send()
                .await?;
            if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
                let fresh = client.clone().refresh_auth().await?;
                resp = http
                    .get(&url)
                    .bearer_auth(&fresh)
                    .header(reqwest::header::RANGE, "bytes=0-0")
                    .send()
                    .await?;
            }
            let resp = resp.error_for_status()?;
            if let Some(cr) = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                && let Some(total) = cr.rsplit('/').next().and_then(|s| s.parse::<u64>().ok())
            {
                return Ok::<u64, anyhow::Error>(total);
            }
            resp.content_length()
                .ok_or_else(|| anyhow::anyhow!("Server didn't report audio file length"))
        })?;
        Ok(Self {
            client,
            url,
            uti: uti_for_mime(&mime_type),
            total_len,
            duration_secs,
            http,
            runtime,
            block: Mutex::new(None),
        })
    }

    pub fn len(&self) -> u64 {
        self.total_len
    }

    pub fn content_type(&self) -> &'static str {
        self.uti
    }

    pub fn duration(&self) -> f64 {
        self.duration_secs
    }
}

impl crate::player::StreamRead for AbsStream {
    fn read_at(
        &self,
        offset: u64,
        buf: &mut [u8],
        closed: &dyn Fn() -> bool,
    ) -> anyhow::Result<usize> {
        if offset >= self.total_len || buf.is_empty() || closed() {
            return Ok(0);
        }
        // Check 512 KiB read-ahead block cache first.
        if let Ok(guard) = self.block.lock()
            && let Some((start, data)) = guard.as_ref()
            && offset >= *start
            && offset < *start + data.len() as u64
        {
            let rel = (offset - *start) as usize;
            let n = (data.len() - rel).min(buf.len());
            buf[..n].copy_from_slice(&data[rel..rel + n]);
            return Ok(n);
        }
        const BLOCK_SIZE: u64 = 512 * 1024;
        let fetch_len = (buf.len() as u64).max(BLOCK_SIZE);
        let end = (offset + fetch_len - 1).min(self.total_len - 1);
        let range = format!("bytes={offset}-{end}");
        let url = self.url.clone();
        let client = self.client.clone();
        let http = self.http.clone();
        let data = self.runtime.block_on(async {
            let token = client.access_token();
            let mut resp = http
                .get(&url)
                .bearer_auth(&token)
                .header(reqwest::header::RANGE, &range)
                .send()
                .await?;
            if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
                let fresh = client.clone().refresh_auth().await?;
                resp = http
                    .get(&url)
                    .bearer_auth(&fresh)
                    .header(reqwest::header::RANGE, &range)
                    .send()
                    .await?;
            }
            let resp = resp.error_for_status()?;
            Ok::<Vec<u8>, anyhow::Error>(resp.bytes().await?.to_vec())
        })?;
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        if let Ok(mut guard) = self.block.lock() {
            *guard = Some((offset, data));
        }
        Ok(n)
    }
}

/// Fetches the server's latest listening position (ms) for an Audiobookshelf
/// book, returning `None` if not started.
pub fn remote_position(asin: &audible::Asin) -> anyhow::Result<Option<u64>> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let client = active_client()?;
    let user = block_on(client.user_state())??;
    Ok(user
        .progress
        .into_iter()
        .find(|p| p.item_id == record.item_id)
        .filter(|p| p.position_ms > 0)
        .map(|p| p.position_ms))
}

/// Sends an updated playback position to Audiobookshelf (using active session
/// sync when streaming, or direct progress/local session otherwise). Queues an
/// offline session if the server cannot be reached.
pub fn sync_position(asin: &audible::Asin, millis: u64) -> anyhow::Result<()> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let prev_ms = record.position_ms;
    {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(book) = guard.books.iter_mut().find(|b| b.asin == asin.as_str()) {
            book.position_ms = millis;
            book.progress_updated_at_ms = chrono::Utc::now().timestamp_millis();
        }
        let snapshot = guard.books.clone();
        drop(guard);
        save_books_cache(&snapshot);
    }

    let Ok(client) = active_client() else {
        return Ok(());
    };
    let session_id = state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .active_sessions
        .get(&record.item_id)
        .cloned();
    let listened_secs = millis.saturating_sub(prev_ms) / 1000;
    let res = if let Some(sid) = session_id {
        block_on(client.sync_session(sid, millis, listened_secs, record.duration_ms))?
    } else {
        block_on(client.set_progress(
            record.item_id.clone(),
            millis,
            record.duration_ms,
            false,
        ))?
    };

    if let Err(err) = res {
        let now_ms = chrono::Utc::now().timestamp_millis();
        enqueue_offline_session(QueuedOfflineSession {
            id: format!("desktop-{}-{}", record.item_id, now_ms),
            item_id: record.item_id,
            duration_ms: record.duration_ms,
            current_time_ms: millis,
            time_listened_secs: listened_secs,
            start_time_ms: prev_ms,
            started_at_ms: now_ms.saturating_sub((listened_secs * 1000) as i64),
            updated_at_ms: now_ms,
        });
        return Err(err.into());
    }
    Ok(())
}

/// Marks an Audiobookshelf book finished or unfinished on the server and cache.
pub fn set_finished(asin: &audible::Asin, finished: bool) -> anyhow::Result<()> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let pos = if finished { record.duration_ms } else { 0 };
    {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(book) = guard.books.iter_mut().find(|b| b.asin == asin.as_str()) {
            book.finished = finished;
            book.position_ms = if finished { 0 } else { book.position_ms };
            book.progress_updated_at_ms = chrono::Utc::now().timestamp_millis();
        }
        let snapshot = guard.books.clone();
        drop(guard);
        save_books_cache(&snapshot);
    }
    let client = active_client()?;
    block_on(client.set_progress(record.item_id, pos, record.duration_ms, finished))??;
    Ok(())
}

fn load_offline_queue() -> Vec<QueuedOfflineSession> {
    offline_queue_path()
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_offline_queue(items: &[QueuedOfflineSession]) {
    if let Ok(path) = offline_queue_path() {
        if items.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec(items) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
}

fn enqueue_offline_session(entry: QueuedOfflineSession) {
    let mut queue = load_offline_queue();
    queue.push(entry);
    if queue.len() > 100 {
        let drop = queue.len() - 100;
        queue.drain(..drop);
    }
    save_offline_queue(&queue);
}

fn flush_offline_sessions(client: &Arc<AbsClient>) {
    let queue = load_offline_queue();
    if queue.is_empty() {
        return;
    }
    let mut remaining = Vec::new();
    for entry in queue {
        let sent = block_on(client.clone().report_local_session(AbsSessionLocal {
            id: entry.id.clone(),
            item_id: entry.item_id.clone(),
            duration_ms: entry.duration_ms,
            current_time_ms: entry.current_time_ms,
            time_listened_secs: entry.time_listened_secs,
            start_time_ms: entry.start_time_ms,
            started_at_ms: entry.started_at_ms,
            updated_at_ms: entry.updated_at_ms,
        }))
        .ok()
        .is_some_and(|r| r.is_ok());
        if !sent {
            remaining.push(entry);
        }
    }
    save_offline_queue(&remaining);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_abs_asin_is_valid() {
        let id1 = make_asin("http://audiobookshelf:13378/", "li_abc123");
        let id2 = make_asin("http://audiobookshelf:13378", "li_abc123");
        assert_eq!(id1, id2);
        assert_eq!(id1.len(), 20);
        assert!(id1.starts_with("ABS00"));
        let asin = audible::Asin::new(&id1).unwrap();
        assert!(is_abs(&asin));
    }

    #[test]
    fn host_of_formats_non_default_ports() {
        assert_eq!(host_of("http://audiobookshelf:13378"), "audiobookshelf:13378");
        assert_eq!(host_of("https://books.example.com"), "books.example.com");
        assert_eq!(host_of("https://books.example.com:443/abs"), "books.example.com");
    }

    #[test]
    fn uti_for_mime_maps_audio_formats_for_avplayer() {
        assert_eq!(uti_for_mime("audio/mpeg"), "public.mp3");
        assert_eq!(uti_for_mime("audio/mp4"), "com.apple.m4a-audio");
        assert_eq!(uti_for_mime("audio/x-m4b"), "com.apple.m4a-audio");
        assert_eq!(uti_for_mime("audio/flac"), "org.xiph.flac");
    }
}
