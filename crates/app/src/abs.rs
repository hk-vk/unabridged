//! Desktop Audiobookshelf integration (macOS, Windows, Linux), built on the
//! shared `crates/audiobookshelf` client crate.
//!
//! Each server book gets a deterministic ASIN-shaped id (`"ABS00"` + 15 hex
//! digits from SHA-256 of server URL + item id) so the library, shelves,
//! search, bookmarks, player, and read along treat it like any other book.

use crate::sync::Connection;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;

use audiobookshelf::{
    AbsAudioFile, AbsChapter, AbsClient, AbsDownloadProgress, AbsEpisode, AbsItem,
    AbsMediaProgress, AbsPlaySession, AbsSeries, AbsServerStatus, AbsSessionLocal, AbsVault,
    AbsVaultError, block_on as abs_block_on, probe_server, restore_abs_client, sign_in_abs,
    spawn as abs_spawn,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const PREFIX: &str = "ABS00";
/// Dedicated account key under `Accounts/` for Audiobookshelf positions and
/// bookmarks so they stay intact when signing in or out of Audible.
pub(crate) const ABS_ACCOUNT_KEY: &str =
    "1111111111111111111111111111111111111111111111111111111111111111";

/// How many streamed Audiobookshelf books keep their disk cache.
const KEEP_STREAM_BOOKS: usize = 5;
/// Initial fast-open block size (128 KiB ≈ 8–16s of audiobook audio).
const INITIAL_OPEN_BLOCK: u64 = 128 * 1024;
/// Block size for aligned HTTP Range fetches and in-memory LRU cache (256 KiB).
const STREAM_BLOCK_SIZE: u64 = 256 * 1024;
/// Number of 256 KiB blocks kept hot in RAM per open stream (8 MiB total).
const STREAM_LRU_BLOCKS: usize = 32;
/// How many sequential blocks to prefetch ahead in the background (512 KiB).
const READAHEAD_BLOCKS: u64 = 2;
/// Chunk size for Read Along prefetching (512 KiB).
const PREFETCH_CHUNK_SIZE: u64 = 512 * 1024;
/// Parallel HTTP Range requests during Read Along prefetch.
const READ_ALONG_CONCURRENCY: usize = 4;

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

/// The id of an episode, the same way.
fn episode_asin(server_url: &str, item_id: &str, episode_id: &str) -> String {
    make_asin(server_url, &format!("{item_id}/{episode_id}"))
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

/// Rich Audiobookshelf-specific metadata surfaced on the book detail page.
#[derive(Clone, Debug)]
pub struct AbsBookMeta {
    pub language: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub isbn: Option<String>,
    pub catalog_asin: Option<String>,
    pub abridged: Option<bool>,
    pub explicit: Option<bool>,
    pub size_bytes: u64,
    pub has_ebook: bool,
    pub ebook_format: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_bit_rate: Option<u32>,
    pub audio_format: Option<String>,
    pub num_audio_files: Option<u32>,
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
    /// Which of the podcast `item_id`'s episodes this is, if it is one.
    #[serde(default)]
    pub episode_id: Option<String>,
    pub library_id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    pub author: String,
    #[serde(default)]
    pub authors: Vec<String>,
    pub narrator: String,
    #[serde(default)]
    pub narrators: Vec<String>,
    #[serde(default)]
    pub series: Vec<CachedSeries>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub description_plain: Option<String>,
    #[serde(default)]
    pub published_year: Option<String>,
    #[serde(default)]
    pub published_date: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub isbn: Option<String>,
    #[serde(default)]
    pub catalog_asin: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub abridged: Option<bool>,
    #[serde(default)]
    pub explicit: Option<bool>,
    pub duration_ms: u64,
    pub added_at_ms: i64,
    pub updated_at_ms: i64,
    pub size_bytes: u64,
    pub has_cover: bool,
    #[serde(default)]
    pub podcast: bool,
    #[serde(default)]
    pub has_ebook: bool,
    #[serde(default)]
    pub ebook_format: Option<String>,
    #[serde(default)]
    pub audio_codec: Option<String>,
    #[serde(default)]
    pub audio_bit_rate: Option<u32>,
    #[serde(default)]
    pub audio_format: Option<String>,
    #[serde(default)]
    pub num_audio_files: Option<u32>,
    #[serde(default)]
    pub chapters_checked: bool,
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
    #[serde(default)]
    episode_id: Option<String>,
    duration_ms: u64,
    current_time_ms: u64,
    time_listened_secs: u64,
    start_time_ms: u64,
    started_at_ms: i64,
    updated_at_ms: i64,
}

#[derive(Clone, Debug)]
struct ActiveSession {
    session_id: String,
    last_sync_at: std::time::Instant,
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
        crate::paths::write_private(&self.path, &secret).map_err(|e| AbsVaultError::Failed {
            reason: e.to_string(),
        })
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
    /// Episodes of the podcasts opened here, apart from the library's titles.
    episodes: Vec<AbsBookRecord>,
    loaded_from_disk: bool,
    /// Active streaming sessions by ASIN.
    active_sessions: HashMap<String, ActiveSession>,
}

impl State {
    fn record(&self, asin: &str) -> Option<&AbsBookRecord> {
        let mut records = self.books.iter().chain(&self.episodes);
        records.find(|record| record.asin == asin)
    }

    /// The place and length to close the session for `asin` with.
    fn place(&self, asin: &str) -> (u64, u64) {
        self.record(asin)
            .map_or((0, 0), |record| (record.position_ms, record.duration_ms))
    }
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static OFFLINE_QUEUE_LOCK: Mutex<()> = Mutex::new(());
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
static OPEN_STREAMS: Mutex<Option<HashMap<PathBuf, Weak<AbsStream>>>> = Mutex::new(None);

fn unique_tmp_path(path: &Path) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".tmp.{}.{seq}", std::process::id()));
    path.with_file_name(name)
}

fn clean_audio_format(raw: Option<String>) -> Option<String> {
    let s = raw?;
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    if lower.contains("quicktime")
        || lower.contains("mov")
        || lower.contains("mp4")
        || lower.contains("m4b")
    {
        Some("M4B".into())
    } else if lower.contains("mp2/3") || lower.contains("mpeg audio") || lower == "mp3" {
        Some("MP3".into())
    } else if lower.contains("flac") {
        Some("FLAC".into())
    } else if lower.contains("ogg") {
        Some("OGG".into())
    } else if lower.contains("wav") {
        Some("WAV".into())
    } else {
        Some(t.to_string())
    }
}

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::default()))
}

fn root_dir() -> anyhow::Result<PathBuf> {
    Ok(crate::paths::support()?.join("Audiobookshelf"))
}

/// Directory holding downloaded Audiobookshelf books (used by Settings > Storage).
pub fn downloads_root() -> anyhow::Result<PathBuf> {
    Ok(root_dir()?.join("Downloads"))
}

fn books_cache_path() -> anyhow::Result<PathBuf> {
    Ok(root_dir()?.join("books.json"))
}

fn episodes_cache_path() -> anyhow::Result<PathBuf> {
    Ok(root_dir()?.join("episodes.json"))
}

fn offline_queue_path() -> anyhow::Result<PathBuf> {
    Ok(root_dir()?.join("offline_sessions.json"))
}

fn downloads_dir(asin: &audible::Asin) -> anyhow::Result<PathBuf> {
    Ok(downloads_root()?.join(asin.as_str()))
}

fn stream_cache_dir() -> anyhow::Result<PathBuf> {
    Ok(crate::paths::cache()?.join("Streams").join("abs"))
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
    if let Ok(path) = episodes_cache_path()
        && let Ok(bytes) = std::fs::read(path)
        && let Ok(episodes) = serde_json::from_slice::<Vec<AbsBookRecord>>(&bytes)
    {
        guard.episodes = episodes;
    }
}

/// Changes the saved record of `asin`, a book or an episode, and returns it.
fn update_record(
    asin: &audible::Asin,
    change: impl FnOnce(&mut AbsBookRecord),
) -> Option<AbsBookRecord> {
    let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    let State {
        books, episodes, ..
    } = &mut *guard;
    let record = books
        .iter_mut()
        .chain(episodes.iter_mut())
        .find(|record| record.asin == asin.as_str())?;
    change(record);
    let updated = record.clone();
    let (path, records) = if updated.episode_id.is_some() {
        (episodes_cache_path(), episodes.clone())
    } else {
        (books_cache_path(), books.clone())
    };
    drop(guard);
    save_records(path, &records);
    Some(updated)
}

fn save_records(path: anyhow::Result<PathBuf>, books: &[AbsBookRecord]) {
    if let Ok(path) = path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec(books) {
            let tmp = unique_tmp_path(&path);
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

/// Rich metadata for `asin`, if it is a cached Audiobookshelf book.
pub fn book_meta(asin: &audible::Asin) -> Option<AbsBookMeta> {
    let record = find_record(asin)?;
    Some(AbsBookMeta {
        language: record.language,
        genres: record.genres,
        tags: record.tags,
        isbn: record.isbn,
        catalog_asin: record.catalog_asin,
        abridged: record.abridged,
        explicit: record.explicit,
        size_bytes: record.size_bytes,
        has_ebook: record.has_ebook,
        ebook_format: record.ebook_format,
        audio_codec: record.audio_codec,
        audio_bit_rate: record.audio_bit_rate,
        audio_format: record.audio_format,
        num_audio_files: record.num_audio_files,
    })
}

/// Whether listening is shared with the server. A streaming session left open
/// on it is closed only when it is: closing one saves a place.
fn is_synced() -> bool {
    crate::sync::is_on(Connection::Audiobookshelf)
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
    abs_block_on(f).map_err(Into::into)
}

/// Checks an Audiobookshelf server address via `GET /status`.
pub fn probe(address: String) -> anyhow::Result<AbsServerStatus> {
    block_on(probe_server(address))?.map_err(Into::into)
}

/// Signs in to Audiobookshelf, saves tokens to the private vault, and fetches
/// libraries and books.
pub fn sign_in(
    address: String,
    username: String,
    password: String,
) -> anyhow::Result<AbsConnection> {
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

/// Signs out of Audiobookshelf immediately on the calling thread and runs
/// network session-close + `/logout` asynchronously so UI never blocks.
pub fn sign_out() -> anyhow::Result<()> {
    ensure_loaded();
    let (client, sessions) = {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        let active_map = std::mem::take(&mut guard.active_sessions);
        let sessions: Vec<(String, u64, u64)> = active_map
            .into_iter()
            .map(|(asin, active)| {
                let (pos, dur) = guard.place(&asin);
                (active.session_id, pos, dur)
            })
            .collect();
        guard.books.clear();
        guard.episodes.clear();
        guard.offline = false;
        (guard.client.take(), sessions)
    };
    for path in [books_cache_path(), episodes_cache_path()]
        .into_iter()
        .flatten()
    {
        let _ = std::fs::remove_file(path);
    }
    {
        let _guard = OFFLINE_QUEUE_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        save_offline_queue(&[]);
    }
    if let Ok(mut map_guard) = OPEN_STREAMS.lock()
        && let Some(map) = map_guard.as_mut()
    {
        map.clear();
    }
    if let Ok(vault) = DesktopAbsVault::default_path() {
        let _ = vault.delete();
    }
    if let Some(client) = client {
        let synced = is_synced();
        abs_spawn(async move {
            for (sid, pos, dur) in sessions.into_iter().filter(|_| synced) {
                let _ = client.clone().close_session(sid, pos, 0, dur).await;
            }
            let _ = client.sign_out().await;
        });
    }
    Ok(())
}

/// Closes any open streaming session for `asin` with its final playback position.
/// Returns `true` if an active streaming session was closed cleanly on the server.
pub fn close_session(asin: &audible::Asin, position_ms: Option<u64>) -> bool {
    let Some(record) = find_record(asin) else {
        return false;
    };
    let (client, session) = {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        let session = guard.active_sessions.remove(&record.asin);
        (guard.client.clone(), session)
    };
    let (Some(client), Some(active)) = (client, session) else {
        return false;
    };
    if let Some(pos) = position_ms {
        update_record(asin, |book| {
            book.position_ms = pos;
            book.progress_updated_at_ms = chrono::Utc::now().timestamp_millis();
        });
    }
    if !is_synced() {
        return false;
    }
    let pos = position_ms.unwrap_or(record.position_ms);
    let elapsed_secs = active.last_sync_at.elapsed().as_secs().min(3600);
    let dur = record.duration_ms;
    matches!(
        block_on(client.close_session(active.session_id, pos, elapsed_secs, dur)),
        Ok(Ok(()))
    )
}

/// Closes all active streaming sessions (called on app quit).
/// Returns `true` if `active_asin` had an active session that closed cleanly on the server.
pub fn close_all_sessions(active_asin: Option<(&audible::Asin, u64)>) -> bool {
    let active_closed = active_asin.is_some_and(|(asin, pos_ms)| close_session(asin, Some(pos_ms)));
    let (client, remaining) = {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        let active_map = std::mem::take(&mut guard.active_sessions);
        let list: Vec<(String, u64, u64, u64)> = active_map
            .into_iter()
            .map(|(asin, active)| {
                let (pos, dur) = guard.place(&asin);
                (
                    active.session_id,
                    pos,
                    active.last_sync_at.elapsed().as_secs().min(3600),
                    dur,
                )
            })
            .collect();
        (guard.client.clone(), list)
    };
    if let Some(client) = client.filter(|_| is_synced()) {
        for (sid, pos, elapsed, dur) in remaining {
            let _ = block_on(client.clone().close_session(sid, pos, elapsed, dur));
        }
    }
    active_closed
}

/// Refreshes libraries, items, progress, and bookmarks from the connected
/// Audiobookshelf server, flushing any queued offline sessions first.
pub fn refresh() -> anyhow::Result<()> {
    let Ok(client) = active_client() else {
        return Ok(());
    };
    refresh_from(&client)
}

fn refresh_from(client: &Arc<AbsClient>) -> anyhow::Result<()> {
    flush_offline_sessions(client);

    let synced = is_synced();
    // Snapshot previous cached books so unchanged items skip N+1 expanded fetches.
    let previous: HashMap<String, AbsBookRecord> = {
        let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .books
            .iter()
            .map(|b| (b.item_id.clone(), b.clone()))
            .collect()
    };

    let fetched = block_on(async {
        let (libs, user) =
            tokio::try_join!(client.clone().libraries(), client.clone().user_state())?;
        let (episode_progress, progress): (Vec<_>, Vec<_>) = user
            .progress
            .into_iter()
            .filter(|_| synced)
            .partition(|p| p.episode_id.is_some());
        let progress_by_id: HashMap<String, AbsMediaProgress> = progress
            .into_iter()
            .map(|p| (p.item_id.clone(), p))
            .collect();
        let server_url = client.server_url();

        // Fetch all libraries' item lists concurrently.
        let mut lib_handles = Vec::with_capacity(libs.len());
        for lib in libs {
            let c = client.clone();
            lib_handles.push(tokio::spawn(async move { c.items(lib.id).await }));
        }
        let mut raw_items = Vec::new();
        for handle in lib_handles {
            let items = handle.await.map_err(|e| audiobookshelf::AbsError::Other {
                reason: format!("library fetch failed: {e}"),
            })??;
            raw_items.extend(items);
        }

        // Determine which items genuinely need `/api/items/:id?expanded=1`:
        // skip if chapters already present, server reports 0 chapters, or
        // unchanged `updated_at_ms` with `chapters_checked == true`.
        let mut need_expand: Vec<usize> = Vec::new();
        for (idx, item) in raw_items.iter().enumerate() {
            // A podcast's episodes are read when it is opened.
            if item.podcast || !item.chapters.is_empty() || item.num_chapters == Some(0) {
                continue;
            }
            if let Some(prev) = previous.get(&item.id)
                && prev.updated_at_ms == item.updated_at_ms
                && prev.chapters_checked
            {
                continue;
            }
            need_expand.push(idx);
        }

        // Fetch missing expanded details with bounded concurrency (6 in flight).
        let mut expanded_by_idx: HashMap<usize, AbsItem> = HashMap::new();
        for chunk in need_expand.chunks(6) {
            let mut handles = Vec::with_capacity(chunk.len());
            for &idx in chunk {
                let c = client.clone();
                let id = raw_items[idx].id.clone();
                handles.push(tokio::spawn(async move { (idx, c.item(id).await) }));
            }
            for handle in handles {
                if let Ok((idx, Ok(full))) = handle.await {
                    expanded_by_idx.insert(idx, full);
                }
            }
        }

        let mut records = Vec::with_capacity(raw_items.len());
        for (idx, item) in raw_items.into_iter().enumerate() {
            let prev = previous.get(&item.id);
            let prog = progress_by_id.get(&item.id);
            let merged = if let Some(full) = expanded_by_idx.remove(&idx) {
                record_from_item(&server_url, full, prog, true)
            } else {
                let mut rec = record_from_item(&server_url, item, prog, false);
                if rec.chapters.is_empty()
                    && let Some(prev) = prev
                    && prev.updated_at_ms == rec.updated_at_ms
                    && prev.chapters_checked
                {
                    rec.chapters = prev.chapters.clone();
                    rec.chapters_checked = true;
                    if rec.audio_codec.is_none() {
                        rec.audio_codec = prev.audio_codec.clone();
                        rec.audio_bit_rate = prev.audio_bit_rate;
                        rec.audio_format = prev.audio_format.clone();
                    }
                }
                records.push(rec);
                continue;
            };
            records.push(merged);
        }

        // Hydrate any podcast that has active server-side episode progress not
        // yet cached locally, with bounded concurrency.
        let cached_ep_keys: HashSet<(String, String)> = {
            let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            guard
                .episodes
                .iter()
                .filter_map(|ep| Some((ep.item_id.clone(), ep.episode_id.clone()?)))
                .collect()
        };
        let active_podcast_ids: Vec<String> = episode_progress
            .iter()
            .filter(|p| {
                p.position_ms > 0
                    && !p.finished
                    && p.episode_id.as_ref().is_some_and(|eid| {
                        !cached_ep_keys.contains(&(p.item_id.clone(), eid.clone()))
                    })
            })
            .map(|p| p.item_id.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let mut hydrated_episodes: Vec<AbsBookRecord> = Vec::new();
        for batch in active_podcast_ids.chunks(6) {
            let mut handles = Vec::with_capacity(batch.len());
            for show_id in batch {
                let c = client.clone();
                let id = show_id.clone();
                handles.push(tokio::spawn(async move { c.item(id).await.ok() }));
            }
            for (show_id, handle) in batch.iter().zip(handles) {
                if let Some(show) = records.iter().find(|r| &r.item_id == show_id && r.podcast)
                    && let Ok(Some(full)) = handle.await
                {
                    for ep in full.episodes {
                        let mut rec = record_from_episode(show, ep);
                        apply_episode_progress(&mut rec, &episode_progress);
                        if rec.position_ms > 0 && !rec.finished {
                            hydrated_episodes.push(rec);
                        }
                    }
                }
            }
        }

        Ok::<_, audiobookshelf::AbsError>((
            server_url,
            records,
            episode_progress,
            hydrated_episodes,
            user.bookmarks,
        ))
    })?;

    match fetched {
        Ok((server_url, mut records, mut episode_progress, mut hydrated_episodes, bookmarks)) => {
            // Sync may have been turned off while the server was answering.
            let synced = synced && is_synced();
            if synced {
                merge_server_bookmarks(&server_url, &bookmarks);
            }
            let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            if !synced {
                keep_own_progress(&mut records, &guard.books);
                episode_progress.clear();
                hydrated_episodes.clear();
            }
            save_records(books_cache_path(), &records);
            let book_ids: HashSet<String> = records.iter().map(|b| b.item_id.clone()).collect();
            guard.books = records;
            guard.offline = false;
            guard.episodes.retain(|ep| {
                book_ids.contains(&ep.item_id)
                    || audible::Asin::new(&ep.asin)
                        .is_ok_and(|asin| downloaded_path(&asin).is_some())
            });
            for episode in &mut guard.episodes {
                if let Some(place) = episode_progress
                    .iter()
                    .find(|p| p.item_id == episode.item_id && p.episode_id == episode.episode_id)
                    && place.updated_at_ms >= episode.progress_updated_at_ms
                {
                    episode.position_ms = place.position_ms;
                    episode.finished = place.finished;
                    episode.progress_updated_at_ms = place.updated_at_ms;
                }
            }
            for fresh in hydrated_episodes {
                if let Some(existing) = guard.episodes.iter_mut().find(|e| e.asin == fresh.asin) {
                    if fresh.progress_updated_at_ms >= existing.progress_updated_at_ms {
                        *existing = fresh;
                    }
                } else {
                    guard.episodes.push(fresh);
                }
            }
            let episodes = guard.episodes.clone();
            drop(guard);
            save_records(episodes_cache_path(), &episodes);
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

/// Gives freshly fetched books the places and finished marks they have here.
fn keep_own_progress(fetched: &mut [AbsBookRecord], ours: &[AbsBookRecord]) {
    let ours: HashMap<&str, &AbsBookRecord> = ours.iter().map(|b| (b.asin.as_str(), b)).collect();
    for book in fetched {
        let own = ours.get(book.asin.as_str());
        book.position_ms = own.map_or(0, |own| own.position_ms);
        book.finished = own.is_some_and(|own| own.finished);
        book.progress_updated_at_ms = own.map_or(0, |own| own.progress_updated_at_ms);
    }
}

/// Puts the server's place and finished mark into an episode. Without one, it
/// hasn't been started, or it was reset.
fn apply_episode_progress(episode: &mut AbsBookRecord, progress: &[AbsMediaProgress]) {
    let place = progress
        .iter()
        .find(|p| p.item_id == episode.item_id && p.episode_id == episode.episode_id);
    episode.position_ms = place.map_or(0, |p| p.position_ms);
    episode.finished = place.is_some_and(|p| p.finished);
    episode.progress_updated_at_ms = place.map_or(0, |p| p.updated_at_ms);
}

/// A podcast's episodes from the server, newest first, along with when each
/// was last listened to (Unix seconds). When the server can't be reached,
/// returns the ones known from before; the error if there are none.
pub fn episodes(
    podcast: &audible::Asin,
) -> anyhow::Result<(Vec<audible::models::LibraryItem>, HashMap<String, i64>)> {
    let show = find_record(podcast).ok_or_else(|| anyhow::anyhow!("Podcast not found"))?;
    match fetch_episodes(&show) {
        Err(error) if known_episodes(&show).is_empty() => return Err(error),
        _ => {}
    }
    let mut episodes = known_episodes(&show);
    // A steady order for episodes released together: as the server has them.
    episodes.sort_by_key(|episode| std::cmp::Reverse(episode.added_at_ms));
    let listened: HashMap<String, i64> = episodes
        .iter()
        .filter(|ep| ep.progress_updated_at_ms > 0)
        .map(|ep| (ep.asin.clone(), ep.progress_updated_at_ms / 1000))
        .collect();
    Ok((
        episodes.into_iter().filter_map(library_item).collect(),
        listened,
    ))
}

fn known_episodes(show: &AbsBookRecord) -> Vec<AbsBookRecord> {
    let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    let mut episodes = guard.episodes.clone();
    episodes.retain(|episode| episode.item_id == show.item_id);
    episodes
}

fn fetch_episodes(show: &AbsBookRecord) -> anyhow::Result<()> {
    let client = active_client()?;
    flush_offline_sessions(&client);
    let (item, user) = block_on(async {
        tokio::try_join!(
            client.clone().item(show.item_id.clone()),
            client.clone().user_state()
        )
    })??;
    let mut fresh: Vec<_> = item
        .episodes
        .into_iter()
        .map(|episode| record_from_episode(show, episode))
        .collect();
    if is_synced() {
        for episode in &mut fresh {
            apply_episode_progress(episode, &user.progress);
        }
    }
    let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    let prev_by_asin: HashMap<String, (u64, bool, i64)> = guard
        .episodes
        .iter()
        .filter(|old| old.item_id == show.item_id)
        .map(|old| {
            (
                old.asin.clone(),
                (old.position_ms, old.finished, old.progress_updated_at_ms),
            )
        })
        .collect();
    for ep in &mut fresh {
        if let Some(&(pos, fin, updated)) = prev_by_asin.get(&ep.asin)
            && updated > ep.progress_updated_at_ms
        {
            ep.position_ms = pos;
            ep.finished = fin;
            ep.progress_updated_at_ms = updated;
        }
    }
    // One removed from the server still plays from its download.
    guard.episodes.retain(|old| {
        old.item_id != show.item_id
            || (!fresh.iter().any(|new| new.asin == old.asin)
                && audible::Asin::new(&old.asin).is_ok_and(|asin| downloaded_path(&asin).is_some()))
    });
    guard.episodes.extend(fresh);
    let episodes = guard.episodes.clone();
    drop(guard);
    save_records(episodes_cache_path(), &episodes);
    Ok(())
}

/// An episode as a title of its own, credited to its podcast.
fn record_from_episode(show: &AbsBookRecord, episode: AbsEpisode) -> AbsBookRecord {
    let released = chrono::DateTime::from_timestamp_millis(episode.published_at_ms)
        .filter(|_| episode.published_at_ms > 0)
        .map(|time| time.format("%Y-%m-%d").to_string());
    let file = episode.audio_file;
    AbsBookRecord {
        asin: episode_asin(&show.server_url, &show.item_id, &episode.id),
        episode_id: Some(episode.id),
        title: episode.title,
        subtitle: episode.subtitle,
        author: show.title.clone(),
        authors: vec![show.title.clone()],
        // Show notes would make the saved list many times larger.
        description: None,
        description_plain: None,
        published_year: None,
        published_date: released,
        duration_ms: episode.duration_ms,
        added_at_ms: episode.published_at_ms,
        size_bytes: file.size_bytes,
        audio_codec: file.codec,
        audio_bit_rate: file.bit_rate,
        audio_format: clean_audio_format(file.format),
        num_audio_files: Some(1),
        chapters_checked: true,
        chapters: episode.chapters.into_iter().map(cached_chapter).collect(),
        ..show.clone()
    }
}

/// Every episode known here, by its id.
pub fn episode_items() -> HashMap<audible::Asin, audible::models::LibraryItem> {
    ensure_loaded();
    let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    let episodes = guard.episodes.clone();
    drop(guard);
    episodes
        .into_iter()
        .filter_map(library_item)
        .map(|item| (item.asin.clone(), item))
        .collect()
}

fn merge_server_bookmarks(server_url: &str, bookmarks: &[audiobookshelf::AbsBookmark]) {
    for bm in bookmarks {
        let id = make_asin(server_url, &bm.item_id);
        if let Ok(asin) = audible::Asin::new(&id) {
            let _ = crate::backend::merge_remote_bookmark(ABS_ACCOUNT_KEY, &asin, bm.time_ms);
        }
    }
}

/// Mirrors a bookmark addition or deletion to the Audiobookshelf server (best-effort).
pub fn sync_bookmark(asin: &audible::Asin, position_ms: u64, add: bool) {
    if !is_synced() {
        return;
    }
    let Some(record) = find_record(asin) else {
        return;
    };
    // The server keeps bookmarks for a whole podcast, not by episode.
    if record.episode_id.is_some() {
        return;
    }
    let Ok(client) = active_client() else {
        return;
    };
    let item_id = record.item_id;
    let title = format!(
        "Bookmark at {}",
        model::format::clock(Duration::from_millis(position_ms))
    );
    abs_spawn(async move {
        if add {
            let _ = client.create_bookmark(item_id, position_ms, title).await;
        } else {
            let _ = client.delete_bookmark(item_id, position_ms).await;
        }
    });
}

fn cached_chapter(chapter: AbsChapter) -> CachedChapter {
    CachedChapter {
        title: chapter.title,
        start_ms: chapter.start_ms,
        end_ms: chapter.end_ms,
    }
}

fn record_from_item(
    server_url: &str,
    item: AbsItem,
    progress: Option<&AbsMediaProgress>,
    expanded: bool,
) -> AbsBookRecord {
    let asin = make_asin(server_url, &item.id);
    let first_audio = item.audio_files.first();
    let audio_codec = first_audio.and_then(|f| f.codec.clone());
    let audio_bit_rate = first_audio.and_then(|f| f.bit_rate);
    let audio_format = clean_audio_format(first_audio.and_then(|f| f.format.clone()));
    let num_audio_files = item
        .num_audio_files
        .or_else(|| (!item.audio_files.is_empty()).then_some(item.audio_files.len() as u32));
    let chapters_checked = expanded || !item.chapters.is_empty() || item.num_chapters == Some(0);
    AbsBookRecord {
        asin,
        server_url: server_url.to_string(),
        item_id: item.id,
        episode_id: None,
        library_id: item.library_id,
        title: item.title,
        subtitle: item.subtitle,
        author: item.author,
        authors: item.authors,
        narrator: item.narrator,
        narrators: item.narrators,
        series: item
            .series
            .into_iter()
            .map(|s: AbsSeries| CachedSeries {
                name: s.name,
                sequence: s.sequence,
            })
            .collect(),
        description: item.description,
        description_plain: item.description_plain,
        published_year: item.published_year,
        published_date: item.published_date,
        publisher: item.publisher,
        language: item.language,
        isbn: item.isbn,
        catalog_asin: item.asin,
        genres: item.genres,
        tags: item.tags,
        abridged: item.abridged,
        explicit: item.explicit,
        duration_ms: item.duration_ms,
        added_at_ms: item.added_at_ms,
        updated_at_ms: item.updated_at_ms,
        size_bytes: item.size_bytes,
        has_cover: item.has_cover,
        podcast: item.podcast,
        has_ebook: item.has_ebook,
        ebook_format: item.ebook_format,
        audio_codec,
        audio_bit_rate,
        audio_format,
        num_audio_files,
        chapters_checked,
        chapters: item.chapters.into_iter().map(cached_chapter).collect(),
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
        .record(asin.as_str())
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
    books.into_iter().filter_map(library_item).collect()
}

fn library_item(book: AbsBookRecord) -> Option<audible::models::LibraryItem> {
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
    let authors: Vec<_> = if !book.authors.is_empty() {
        book.authors
            .iter()
            .map(|name| serde_json::json!({"name": name}))
            .collect()
    } else {
        book.author
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|name| serde_json::json!({"name": name}))
            .collect()
    };
    let narrators: Vec<_> = if !book.narrators.is_empty() {
        book.narrators
            .iter()
            .map(|name| serde_json::json!({"name": name}))
            .collect()
    } else {
        book.narrator
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|name| serde_json::json!({"name": name}))
            .collect()
    };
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
    let summary = book.description.or(book.description_plain);
    let format_type = if book.abridged == Some(true) {
        "abridged"
    } else {
        "unabridged"
    };
    let release_date = book.published_date.or(book.published_year);
    serde_json::from_value(serde_json::json!({
        "asin": book.asin,
        "title": book.title,
        "subtitle": book.subtitle,
        "authors": authors,
        "narrators": narrators,
        "series": series,
        "publisher_summary": summary,
        "publisher_name": book.publisher,
        "release_date": release_date,
        "language": book.language,
        // A podcast has no length of its own.
            "runtime_length_min": (book.duration_ms > 0 || !book.podcast)
                .then(|| book.duration_ms.div_ceil(60_000)),
        "content_type": if book.podcast { "Podcast" } else { "Product" },
        "content_delivery_type": match (&book.episode_id, book.podcast) {
                (Some(_), _) => "PodcastEpisode",
                (None, true) => "PodcastParent",
                (None, false) => "SinglePartBook",
            },
            "parent_asin": book
                .episode_id
                .is_some()
                .then(|| make_asin(&book.server_url, &book.item_id)),
        "format_type": format_type,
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
}

/// Puts the server's books and known episodes into the library, with when each
/// was last listened to.
pub fn merge(library: &mut crate::backend::Library) {
    let crate::backend::Library {
        items,
        episodes,
        listened,
        ..
    } = library;
    ensure_loaded();
    let abs_items = library_items();
    items.retain(|item| !is_abs(&item.asin));
    episodes.retain(|asin, _| !is_abs(asin));
    episodes.extend(episode_items());
    if !abs_items.is_empty() {
        items.extend(abs_items);
        items.sort_by(|a, b| b.purchase_date.cmp(&a.purchase_date));
    }
    let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    for book in guard.books.iter().chain(&guard.episodes) {
        if book.progress_updated_at_ms > 0 {
            let secs = book.progress_updated_at_ms / 1000;
            let entry = listened.entry(book.asin.clone()).or_default();
            *entry = (*entry).max(secs);
        }
    }
}

/// Fetches and caches cover image bytes for an Audiobookshelf book, refreshing
/// if the server's `updated_at_ms` is newer than the cached file.
pub fn cover(asin: &audible::Asin) -> anyhow::Result<PathBuf> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let dir = crate::paths::cache()?.join("Covers");
    let is_fresh = |p: &Path| {
        p.is_file()
            && !std::fs::metadata(p)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .is_some_and(|d| {
                    record.updated_at_ms > (d.as_millis() as i64).saturating_add(5_000)
                })
    };
    let path = dir.join(format!("{asin}.image"));
    if is_fresh(&path) {
        return Ok(path);
    }
    if record.episode_id.is_some() {
        let parent_asin = make_asin(&record.server_url, &record.item_id);
        let parent_path = dir.join(format!("{parent_asin}.image"));
        if is_fresh(&parent_path) {
            return Ok(parent_path);
        }
    }
    anyhow::ensure!(record.has_cover, "No cover");
    let client = active_client()?;
    let bytes = block_on(client.cover(record.item_id, 600))??;
    anyhow::ensure!(!bytes.is_empty(), "Empty cover");
    std::fs::create_dir_all(&dir)?;
    let tmp = unique_tmp_path(&path);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, &path)?;
    Ok(path)
}

/// Chapters for an Audiobookshelf book as `audible::models::ChapterInfo`.
pub fn chapter_info(asin: &audible::Asin) -> Option<audible::models::ChapterInfo> {
    let record = find_record(asin)?;
    chapter_info_from_record(&record)
}

/// Fetches full chapters from `/api/items/:id?expanded=1` when not yet checked.
pub fn fetch_chapters(asin: &audible::Asin) -> anyhow::Result<audible::models::ChapterInfo> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    if (!record.chapters.is_empty() || record.chapters_checked)
        && let Some(info) = chapter_info_from_record(&record)
    {
        return Ok(info);
    }
    if let Ok(client) = active_client()
        && let Ok(Ok(full)) = block_on(client.item(record.item_id.clone()))
    {
        let updated = update_record(asin, |cached| {
            cached.chapters_checked = true;
            if !full.chapters.is_empty() {
                cached.chapters = full.chapters.into_iter().map(cached_chapter).collect();
            }
            if let Some(first) = full.audio_files.first() {
                cached.audio_codec = first.codec.clone();
                cached.audio_bit_rate = first.bit_rate;
                cached.audio_format = clean_audio_format(first.format.clone());
            }
            if !full.audio_files.is_empty() {
                cached.num_audio_files = Some(full.audio_files.len() as u32);
            }
            if cached.language.is_none() {
                cached.language = full.language;
            }
            if cached.genres.is_empty() {
                cached.genres = full.genres;
            }
            if cached.tags.is_empty() {
                cached.tags = full.tags;
            }
        });
        if let Some(info) = updated.as_ref().and_then(chapter_info_from_record) {
            return Ok(info);
        }
    }
    chapter_info_from_record(&record).ok_or_else(|| anyhow::anyhow!("No chapters"))
}

fn chapter_info_from_record(record: &AbsBookRecord) -> Option<audible::models::ChapterInfo> {
    let max_chapter_end = record
        .chapters
        .iter()
        .map(|c| c.end_ms.max(c.start_ms))
        .max()
        .unwrap_or(0);
    let runtime_ms = record.duration_ms.max(max_chapter_end);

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
                let end_ms = if c.end_ms > c.start_ms {
                    c.end_ms
                } else {
                    record
                        .chapters
                        .get(idx + 1)
                        .map(|next| next.start_ms)
                        .filter(|&next_start| next_start > c.start_ms)
                        .unwrap_or(runtime_ms)
                };
                serde_json::json!({
                    "title": title,
                    "start_offset_ms": c.start_ms,
                    "length_ms": end_ms.saturating_sub(c.start_ms),
                })
            })
            .collect()
    } else if runtime_ms > crate::local::PART_MS {
        let part_ms = crate::local::PART_MS;
        let count = runtime_ms.div_ceil(part_ms);
        (0..count)
            .map(|i| {
                let start = i * part_ms;
                let len = (runtime_ms - start).min(part_ms);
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
            "length_ms": runtime_ms,
        })]
    };
    serde_json::from_value(serde_json::json!({
        "brandIntroDurationMs": 0,
        "brandOutroDurationMs": 0,
        "is_accurate": true,
        "runtime_length_ms": runtime_ms,
        "runtime_length_sec": runtime_ms / 1000,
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
    let Ok(dir) = downloads_root() else {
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

struct FileProgressBridge {
    base_bytes: u64,
    total_book_bytes: u64,
    target: Arc<Mutex<audible::DownloadEvent>>,
}

impl AbsDownloadProgress for FileProgressBridge {
    fn on_progress(&self, downloaded_bytes: u64, total_bytes: u64) {
        let downloaded = self.base_bytes.saturating_add(downloaded_bytes);
        let total = if self.total_book_bytes > 0 {
            Some(self.total_book_bytes.max(downloaded))
        } else if total_bytes > 0 {
            Some(self.base_bytes.saturating_add(total_bytes))
        } else {
            None
        };
        if let Ok(mut current) = self.target.lock() {
            *current = audible::DownloadEvent::Downloading(audible::download::Progress {
                downloaded,
                total,
            });
        }
    }
}

/// Downloads all audio files of an Audiobookshelf book for offline listening
/// and read along, reporting live per-chunk progress.
pub fn download(
    asin: &audible::Asin,
    progress: Arc<Mutex<audible::DownloadEvent>>,
) -> anyhow::Result<PathBuf> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let client = active_client()?;
    let dir = downloads_dir(asin)?;
    std::fs::create_dir_all(&dir)?;

    let full = block_on(client.clone().item(record.item_id.clone()))??;
    let (mut files, chapters): (Vec<AbsAudioFile>, _) = match &record.episode_id {
        Some(id) => full
            .episodes
            .into_iter()
            .find(|episode| &episode.id == id)
            .map(|episode| (vec![episode.audio_file], episode.chapters))
            .ok_or_else(|| anyhow::anyhow!("This episode is no longer on the server"))?,
        None => (full.audio_files, full.chapters),
    };
    files.sort_by_key(|f| f.index);
    anyhow::ensure!(
        !files.is_empty(),
        "Audiobookshelf server returned no audio files for this book"
    );
    let total_bytes: u64 = files.iter().map(|f| f.size_bytes).sum();
    let mut downloaded_so_far = 0u64;
    let mut parts = Vec::with_capacity(files.len());
    let mut offset_ms = 0u64;

    for (idx, file) in files.iter().enumerate() {
        let safe_name = if file.filename.is_empty() {
            format!("part_{idx:03}.mp3")
        } else {
            format!("{idx:03}_{}", file.filename.replace(['/', '\\', '\0'], "_"))
        };
        let target = dir.join(safe_name);
        let bridge = Arc::new(FileProgressBridge {
            base_bytes: downloaded_so_far,
            total_book_bytes: total_bytes,
            target: progress.clone(),
        });
        let ev = block_on(client.clone().download_file_with_progress(
            record.item_id.clone(),
            file.ino.clone(),
            target.to_string_lossy().into_owned(),
            bridge,
        ))??;
        downloaded_so_far += ev.downloaded_bytes;
        let len_ms = if file.duration_ms > 0 {
            file.duration_ms
        } else {
            record.duration_ms / files.len().max(1) as u64
        };
        parts.push(crate::local::AudioPart {
            path: target,
            start_ms: offset_ms,
            length_ms: len_ms,
        });
        offset_ms += len_ms;
    }

    if !chapters.is_empty() {
        update_record(asin, |cached| {
            cached.chapters_checked = true;
            cached.chapters = chapters.into_iter().map(cached_chapter).collect();
        });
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
/// HTTP Range requests and caches opened tracks so switching chapters and Read
/// Along reuse the exact same disk & RAM caches.
pub struct AbsMultiStream {
    asin: String,
    client: Arc<AbsClient>,
    tracks: Vec<audiobookshelf::AbsAudioTrack>,
    total_duration_secs: f64,
    opened: Mutex<HashMap<usize, Arc<AbsStream>>>,
    prewarming: Mutex<HashSet<usize>>,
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

    /// Track indices overlapping `[start_secs, end_secs)`.
    pub fn tracks_overlapping(&self, start_secs: f64, end_secs: f64) -> Vec<(usize, f64, f64)> {
        let mut out = Vec::new();
        for (i, t) in self.tracks.iter().enumerate() {
            let offset = t.start_offset_ms as f64 / 1000.0;
            let dur = t.duration_ms as f64 / 1000.0;
            let track_end = offset + dur;
            if end_secs <= offset || start_secs >= track_end {
                continue;
            }
            let local_start = (start_secs - offset).max(0.0);
            let local_end = (end_secs - offset).min(dur);
            if local_end > local_start {
                out.push((i, local_start, local_end));
            }
        }
        out
    }

    pub fn open_track(self: &Arc<Self>, index: usize) -> anyhow::Result<Arc<AbsStream>> {
        let stream = self.open_track_only(index)?;
        self.prewarm_track(index + 1);
        Ok(stream)
    }

    fn open_track_only(&self, index: usize) -> anyhow::Result<Arc<AbsStream>> {
        if let Ok(guard) = self.opened.lock()
            && let Some(existing) = guard.get(&index)
        {
            return Ok(existing.clone());
        }
        let track = self
            .tracks
            .get(index)
            .ok_or_else(|| anyhow::anyhow!("Track {index} out of range"))?;
        let stream = AbsStream::open(
            self.client.clone(),
            &self.asin,
            index,
            track.url.clone(),
            track.mime_type.clone(),
            track.duration_ms as f64 / 1000.0,
        )?;
        if let Ok(mut guard) = self.opened.lock() {
            guard.insert(index, stream.clone());
        }
        Ok(stream)
    }

    /// Pre-opens the next track in the background so track boundaries are instant.
    fn prewarm_track(self: &Arc<Self>, next_index: usize) {
        if next_index >= self.tracks.len() {
            return;
        }
        if let Ok(guard) = self.opened.lock()
            && guard.contains_key(&next_index)
        {
            return;
        }
        if let Ok(mut guard) = self.prewarming.lock()
            && !guard.insert(next_index)
        {
            return;
        }
        let this = self.clone();
        abs_spawn(async move {
            let _ = tokio::task::spawn_blocking(move || {
                let res = this.open_track_only(next_index);
                if let Ok(mut guard) = this.prewarming.lock() {
                    guard.remove(&next_index);
                }
                if let Ok(stream) = res {
                    stream.warm_for_start(0.0);
                }
            })
            .await;
        });
    }
}

/// Starts an Audiobookshelf streaming session at `start_secs`, closing any
/// prior active session for the same book asynchronously so playback starts fast.
pub fn open_stream(asin: &audible::Asin, start_secs: f64) -> anyhow::Result<AbsPreparedStream> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let client = active_client()?;

    // Close any previous session asynchronously so we don't pay an extra RTT before playback.
    let prior = state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .active_sessions
        .remove(&record.asin);
    if let Some(prev) = prior.filter(|_| is_synced()) {
        let elapsed = prev.last_sync_at.elapsed().as_secs().min(3600);
        let close_client = client.clone();
        let pos = record.position_ms;
        let dur = record.duration_ms;
        abs_spawn(async move {
            let _ = close_client
                .close_session(prev.session_id, pos, elapsed, dur)
                .await;
        });
    }

    let device = std::env::consts::OS.to_string();
    let session: AbsPlaySession = block_on(client.clone().start_play(
        record.item_id.clone(),
        record.episode_id.clone(),
        device,
    ))??;
    anyhow::ensure!(
        !session.tracks.is_empty(),
        "Audiobookshelf server returned no playable tracks"
    );
    state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .active_sessions
        .insert(
            record.asin.clone(),
            ActiveSession {
                session_id: session.session_id.clone(),
                last_sync_at: std::time::Instant::now(),
            },
        );
    if !session.chapters.is_empty() {
        update_record(asin, |cached| {
            cached.chapters_checked = true;
            cached.chapters = session
                .chapters
                .iter()
                .cloned()
                .map(cached_chapter)
                .collect();
        });
    }

    if session.tracks.len() == 1 {
        let track = &session.tracks[0];
        let stream = AbsStream::open(
            client,
            asin.as_str(),
            0,
            track.url.clone(),
            track.mime_type.clone(),
            session.duration_ms.max(track.duration_ms) as f64 / 1000.0,
        )?;
        stream.warm_for_start(start_secs);
        return Ok(AbsPreparedStream::Single(stream));
    }

    let computed_total_ms: u64 = session.tracks.iter().map(|t| t.duration_ms).sum();
    let total_duration_secs = session.duration_ms.max(computed_total_ms) as f64 / 1000.0;
    let multi = Arc::new(AbsMultiStream {
        asin: asin.to_string(),
        client,
        tracks: session.tracks,
        total_duration_secs,
        opened: Mutex::new(HashMap::new()),
        prewarming: Mutex::new(HashSet::new()),
    });
    let track_index = multi.track_index_at(start_secs);
    let stream = multi.open_track(track_index)?;
    let local_start = (start_secs - multi.track_start_secs(track_index)).max(0.0);
    stream.warm_for_start(local_start);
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

fn ext_for_uti(uti: &str) -> &'static str {
    match uti {
        "com.apple.m4a-audio" => "m4b",
        "org.xiph.flac" => "flac",
        "com.microsoft.waveform-audio" => "wav",
        "org.xiph.ogg-vorbis" => "ogg",
        _ => "mp3",
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct RangeIndex {
    total_len: u64,
    ranges: Vec<(u64, u64)>,
}

impl RangeIndex {
    fn contains(&self, start: u64, end: u64) -> bool {
        if start >= end {
            return true;
        }
        self.ranges.iter().any(|&(a, b)| a <= start && b >= end)
    }

    fn insert(&mut self, start: u64, end: u64) {
        if start >= end {
            return;
        }
        self.ranges.push((start, end));
        self.ranges.sort_unstable_by_key(|&(a, _)| a);
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.ranges.len());
        for (a, b) in self.ranges.drain(..) {
            if let Some(last) = merged.last_mut()
                && a <= last.1
            {
                last.1 = last.1.max(b);
            } else {
                merged.push((a, b));
            }
        }
        self.ranges = merged;
    }

    fn missing(&self, start: u64, end: u64) -> Vec<(u64, u64)> {
        if start >= end {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut cursor = start;
        for &(a, b) in &self.ranges {
            if b <= cursor {
                continue;
            }
            if a >= end {
                break;
            }
            if a > cursor {
                out.push((cursor, a.min(end)));
            }
            cursor = cursor.max(b);
            if cursor >= end {
                break;
            }
        }
        if cursor < end {
            out.push((cursor, end));
        }
        out
    }
}

type InFlightBlock = Arc<(Mutex<Option<Result<Arc<Vec<u8>>, String>>>, Condvar)>;

struct StreamCacheState {
    file: std::fs::File,
    index: RangeIndex,
    lru: VecDeque<(u64, Arc<Vec<u8>>)>,
    in_flight: HashMap<u64, InFlightBlock>,
}

/// Authenticated random-access HTTP Range stream for an Audiobookshelf track,
/// backed by a sparse disk cache + 8 MiB RAM LRU + background read-ahead.
/// Powers both instant playback (`StreamRead`) and Read Along (`prefetch_time`).
pub struct AbsStream {
    client: Arc<AbsClient>,
    url: String,
    uti: &'static str,
    total_len: u64,
    duration_secs: f64,
    cache_path: PathBuf,
    ranges_path: PathBuf,
    cache: Arc<Mutex<StreamCacheState>>,
}

impl AbsStream {
    fn open(
        client: Arc<AbsClient>,
        asin: &str,
        track_index: usize,
        url: String,
        mime_type: String,
        duration_secs: f64,
    ) -> anyhow::Result<Arc<Self>> {
        client.validate_stream_url(&url)?;
        let uti = uti_for_mime(&mime_type);
        let ext = ext_for_uti(uti);
        let dir = stream_cache_dir()?;
        std::fs::create_dir_all(&dir)?;
        let cache_path = dir.join(format!("{asin}-t{track_index}.{ext}"));
        let ranges_path = dir.join(format!("{asin}-t{track_index}.{ext}.ranges"));

        // Deduplicate concurrent opens on the same cache file (e.g., player + Read Along).
        if let Ok(mut map_guard) = OPEN_STREAMS.lock() {
            let map = map_guard.get_or_insert_with(HashMap::new);
            map.retain(|_, w| w.strong_count() > 0);
            if let Some(existing) = map.get(&cache_path).and_then(Weak::upgrade) {
                touch_file(&cache_path);
                return Ok(existing);
            }
        }

        // Reuse existing disk cache only when block 0 is present AND file size matches total_len.
        let disk_len = std::fs::metadata(&cache_path).ok().map(|m| m.len());
        let existing_index: Option<RangeIndex> = std::fs::read(&ranges_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(|idx: &RangeIndex| {
                idx.total_len > 0
                    && disk_len == Some(idx.total_len)
                    && idx.contains(0, idx.total_len.min(64 * 1024))
            });

        let (total_len, initial_block, mut index) = if let Some(idx) = existing_index {
            (idx.total_len, None, idx)
        } else {
            // Fetch only the first 128 KiB in a single RTT to discover total_len AND warm block 0 fast.
            let (total, data) =
                block_on(fetch_range_bytes(&client, &url, 0, INITIAL_OPEN_BLOCK - 1))??;
            let mut idx = RangeIndex {
                total_len: total,
                ranges: Vec::new(),
            };
            idx.insert(0, data.len() as u64);
            (total, Some(data), idx)
        };

        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&cache_path)?;
        if file.metadata()?.len() != total_len {
            file.set_len(total_len)?;
        }
        let mut lru = VecDeque::with_capacity(STREAM_LRU_BLOCKS);
        if let Some(data) = initial_block {
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&data)?;
            let _ = file.flush();
            save_range_index(&ranges_path, &index);
            lru.push_front((0, Arc::new(data)));
        } else if index.ranges.is_empty() {
            index.total_len = total_len;
        }
        touch_file(&cache_path);
        prune_stream_cache(&dir, asin);

        let stream = Arc::new(Self {
            client,
            url,
            uti,
            total_len,
            duration_secs,
            cache_path: cache_path.clone(),
            ranges_path,
            cache: Arc::new(Mutex::new(StreamCacheState {
                file,
                index,
                lru,
                in_flight: HashMap::new(),
            })),
        });
        if let Ok(mut map_guard) = OPEN_STREAMS.lock() {
            map_guard
                .get_or_insert_with(HashMap::new)
                .insert(cache_path, Arc::downgrade(&stream));
        }
        Ok(stream)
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

    /// Disk cache path for Read Along (`ba-transcribe` / `whisper`).
    pub fn cache_path(&self) -> &Path {
        &self.cache_path
    }

    /// Ensures the byte range `[start, end)` is written into the sparse disk cache.
    fn ensure_byte_range(&self, start: u64, end: u64) -> anyhow::Result<u64> {
        let end = end.min(self.total_len);
        if start >= end {
            return Ok(0);
        }
        let missing = {
            let guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            guard.index.missing(start, end)
        };
        let mut fetched_total = 0u64;
        for (a, b) in missing {
            let (_, data) = block_on(fetch_range_bytes(&self.client, &self.url, a, b - 1))??;
            let len = data.len() as u64;
            let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            guard.file.seek(SeekFrom::Start(a))?;
            guard.file.write_all(&data)?;
            guard.index.insert(a, a + len);
            save_range_index(&self.ranges_path, &guard.index);
            fetched_total += len;
        }
        Ok(fetched_total)
    }

    /// Reads 8..16 bytes from the stream (using cache if present) for MP4 box scanning.
    fn read_header_bytes(&self, offset: u64, len: usize) -> anyhow::Result<Vec<u8>> {
        let end = (offset + len as u64).min(self.total_len);
        self.ensure_byte_range(offset, end)?;
        let mut buf = vec![0u8; (end - offset) as usize];
        let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        guard.file.seek(SeekFrom::Start(offset))?;
        guard.file.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// For MP4/M4B files, locates the top-level `moov` and `mdat` atoms so
    /// Read Along caches the full sample table and maps time onto `mdat` bytes.
    fn mp4_layout(&self) -> [Option<(u64, u64)>; 2] {
        let mut moov = None;
        let mut mdat = None;
        let mut offset = 0u64;
        for _ in 0..32 {
            if self.total_len.saturating_sub(offset) < 8 {
                break;
            }
            let Ok(header) = self.read_header_bytes(offset, 16) else {
                break;
            };
            if header.len() < 8 {
                break;
            }
            let size32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as u64;
            let kind = &header[4..8];
            let size = if size32 == 1 && header.len() >= 16 {
                u64::from_be_bytes([
                    header[8], header[9], header[10], header[11], header[12], header[13],
                    header[14], header[15],
                ])
            } else if size32 == 0 {
                self.total_len.saturating_sub(offset)
            } else {
                size32
            };
            if size < 8 {
                break;
            }
            let box_end = offset.saturating_add(size).min(self.total_len);
            if kind == b"moov" {
                moov = Some((offset, box_end));
            } else if kind == b"mdat" {
                mdat = Some((offset, box_end));
            }
            if box_end <= offset {
                break;
            }
            offset = box_end;
        }
        [moov, mdat]
    }

    /// Size of a leading ID3v2 tag in bytes (0 if none), used for MP3 byte-to-time mapping.
    fn mp3_audio_start(&self) -> u64 {
        let Ok(hdr) = self.read_header_bytes(0, 10) else {
            return 0;
        };
        if hdr.len() == 10 && &hdr[0..3] == b"ID3" {
            let sz = ((u64::from(hdr[6] & 0x7F)) << 21)
                | ((u64::from(hdr[7] & 0x7F)) << 14)
                | ((u64::from(hdr[8] & 0x7F)) << 7)
                | u64::from(hdr[9] & 0x7F);
            (10 + sz).min(self.total_len)
        } else {
            0
        }
    }

    /// Extracts a standalone frame-aligned `.mp3` slice for `[start_s, end_s)` when
    /// transcribing deep into a large streamed MP3 that still has sparse holes before
    /// the window. Prevents `AVAudioFile` / `symphonia` from scanning megabytes of zeros.
    pub fn extract_mp3_slice(&self, start_s: f64, end_s: f64) -> Option<(PathBuf, f64)> {
        if self.uti != "public.mp3" || self.duration_secs <= 0.0 || self.total_len == 0 {
            return None;
        }
        let audio_start = self.mp3_audio_start();
        let audio_len = self.total_len.saturating_sub(audio_start);
        if audio_len == 0 {
            return None;
        }
        let bytes_per_sec = audio_len as f64 / self.duration_secs;
        let margin_s = 4.0;
        let slice_start_s = (start_s - margin_s).max(0.0);
        let slice_end_s = (end_s + margin_s).min(self.duration_secs);
        let raw_start = audio_start + (slice_start_s * bytes_per_sec) as u64;
        let raw_end = (audio_start + (slice_end_s * bytes_per_sec).ceil() as u64 + 65_536)
            .min(self.total_len);
        // Only slice when there is actually a sparse hole before `raw_start`.
        let needs_slice = {
            let guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            !guard.index.contains(0, raw_start)
        };
        if !needs_slice || raw_end <= raw_start + 16 {
            return None;
        }
        self.ensure_byte_range(raw_start, raw_end).ok()?;
        let mut buf = vec![0u8; (raw_end - raw_start) as usize];
        {
            let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            guard.file.seek(SeekFrom::Start(raw_start)).ok()?;
            guard.file.read_exact(&mut buf).ok()?;
        }
        // Align to the first valid MPEG audio frame sync (11 set bits + valid layer/bitrate).
        let sync = buf
            .windows(4)
            .position(|w| {
                w[0] == 0xFF
                    && (w[1] & 0xE0) == 0xE0
                    && (w[1] & 0x06) != 0x00
                    && (w[2] & 0xF0) != 0xF0
                    && (w[2] & 0x0C) != 0x0C
            })
            .unwrap_or(0);
        let actual_byte = raw_start + sync as u64;
        let actual_start_s =
            (actual_byte.saturating_sub(audio_start) as f64 / bytes_per_sec).max(0.0);
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut slice_name = self
            .cache_path
            .file_name()
            .unwrap_or_default()
            .to_os_string();
        slice_name.push(format!(".slice.{}.{seq}.mp3", std::process::id()));
        let slice_path = self.cache_path.with_file_name(slice_name);
        std::fs::write(&slice_path, &buf[sync..]).ok()?;
        Some((slice_path, actual_start_s))
    }

    /// Prefetches the audio bytes covering `[start_s, end_s)` (plus container
    /// headers / `moov` atom) into the disk cache so Read Along can transcribe it.
    pub fn prefetch_time(
        &self,
        start_s: f64,
        end_s: f64,
        progress: &(dyn Fn(f32) + Send + Sync),
    ) -> anyhow::Result<()> {
        progress(0.0);
        let mut spans: Vec<(u64, u64)> = Vec::new();

        // Always keep container start (ID3 / Xing / ftyp).
        spans.push((0, self.total_len.min(INITIAL_OPEN_BLOCK)));

        // For MP4/M4B, cache the entire `moov` atom and map time onto `mdat` (not 0..total_len).
        let mut data_region = (0u64, self.total_len);
        if self.uti == "com.apple.m4a-audio" {
            let [moov, mdat] = self.mp4_layout();
            if let Some(moov) = moov {
                spans.push(moov);
            } else if self.total_len > 2 * 1024 * 1024 {
                spans.push((self.total_len - 2 * 1024 * 1024, self.total_len));
            }
            if let Some(mdat) = mdat {
                data_region = mdat;
            }
        } else if self.uti == "public.mp3" {
            data_region = (self.mp3_audio_start(), self.total_len);
        }

        // Map [start_s, end_s) with compact safety margin onto audio data bytes.
        let (byte_start, byte_end) = if self.duration_secs > 0.0 && data_region.1 > data_region.0 {
            let data_len = data_region.1 - data_region.0;
            let margin_s = 15.0;
            let from_s = (start_s - margin_s).max(0.0);
            let to_s = (end_s + margin_s).min(self.duration_secs);
            let start_b = data_region.0 + ((from_s / self.duration_secs) * data_len as f64) as u64;
            let end_b =
                data_region.0 + ((to_s / self.duration_secs) * data_len as f64).ceil() as u64;
            let pad = STREAM_BLOCK_SIZE;
            let padded_start = start_b.saturating_sub(pad);
            let padded_end = (end_b.saturating_add(pad)).min(self.total_len);
            (padded_start, padded_end)
        } else {
            (0, self.total_len)
        };
        spans.push((byte_start, byte_end));

        // Build deduplicated missing chunks.
        let mut chunks = Vec::new();
        let mut total_missing = 0u64;
        {
            let guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            let mut merged_spans = RangeIndex {
                total_len: self.total_len,
                ranges: Vec::new(),
            };
            for (a, b) in spans {
                merged_spans.insert(a, b.min(self.total_len));
            }
            for (a, b) in merged_spans.ranges {
                for (ma, mb) in guard.index.missing(a, b) {
                    total_missing += mb - ma;
                    let mut pos = ma;
                    while pos < mb {
                        let ce = (pos + PREFETCH_CHUNK_SIZE).min(mb);
                        chunks.push((pos, ce));
                        pos = ce;
                    }
                }
            }
        }

        if chunks.is_empty() {
            let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = guard.file.flush();
            progress(1.0);
            return Ok(());
        }

        // Fetch up to READ_ALONG_CONCURRENCY chunks in parallel over pooled keep-alive sockets.
        let client = self.client.clone();
        let url = self.url.clone();
        let cache = self.cache.clone();
        let mut done = 0u64;
        block_on(async {
            let mut pending = chunks.into_iter();
            let mut set: tokio::task::JoinSet<anyhow::Result<(u64, Vec<u8>)>> =
                tokio::task::JoinSet::new();
            for _ in 0..READ_ALONG_CONCURRENCY {
                if let Some((a, b)) = pending.next() {
                    let c = client.clone();
                    let u = url.clone();
                    set.spawn(async move {
                        let (_, data) = fetch_range_bytes(&c, &u, a, b - 1).await?;
                        Ok((a, data))
                    });
                }
            }
            while let Some(joined) = set.join_next().await {
                if let Some((a, b)) = pending.next() {
                    let c = client.clone();
                    let u = url.clone();
                    set.spawn(async move {
                        let (_, data) = fetch_range_bytes(&c, &u, a, b - 1).await?;
                        Ok((a, data))
                    });
                }
                let (a, data) =
                    joined.map_err(|e| anyhow::anyhow!("prefetch task failed: {e}"))??;
                let len = data.len() as u64;
                {
                    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
                    guard.file.seek(SeekFrom::Start(a))?;
                    guard.file.write_all(&data)?;
                    guard.index.insert(a, a + len);
                }
                done += len;
                if total_missing > 0 {
                    progress((done as f64 / total_missing as f64).min(1.0) as f32);
                }
            }
            anyhow::Ok(())
        })??;

        let index_snapshot = {
            let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = guard.file.flush();
            guard.index.clone()
        };
        save_range_index(&self.ranges_path, &index_snapshot);
        progress(1.0);
        Ok(())
    }

    /// Speculatively warms blocks right after opening: tail `moov` for M4B plus
    /// the resume offset (or early sequential blocks when starting from 0).
    pub fn warm_for_start(&self, start_secs: f64) {
        if self.total_len == 0 {
            return;
        }
        // For M4B/M4A, warm the last aligned block in case `moov` is at the end of the file.
        if self.uti == "com.apple.m4a-audio" && self.total_len > STREAM_BLOCK_SIZE {
            let tail_block = ((self.total_len - 1) / STREAM_BLOCK_SIZE) * STREAM_BLOCK_SIZE;
            self.start_block_fetch(tail_block);
        }
        if start_secs > 10.0 && self.duration_secs > 0.0 {
            let frac = (start_secs / self.duration_secs).clamp(0.0, 0.99);
            let approx = ((self.total_len as f64) * frac) as u64;
            let resume_block = (approx / STREAM_BLOCK_SIZE) * STREAM_BLOCK_SIZE;
            self.start_block_fetch(resume_block);
            self.start_block_fetch(resume_block + STREAM_BLOCK_SIZE);
        } else {
            // Warm rest of block 0 (if initial open fetched 128 KiB) + block 1.
            self.start_block_fetch(0);
            self.start_block_fetch(STREAM_BLOCK_SIZE);
        }
    }

    /// Ensures the aligned block at `block_start` is either cached or has a
    /// single shared in-flight HTTP fetch. Returns the in-flight slot if fetching.
    fn start_block_fetch(&self, block_start: u64) -> Option<InFlightBlock> {
        if block_start >= self.total_len {
            return None;
        }
        let block_end = (block_start + STREAM_BLOCK_SIZE).min(self.total_len);
        let slot = {
            let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            if guard.index.contains(block_start, block_end) {
                return None;
            }
            if let Some(existing) = guard.in_flight.get(&block_start) {
                return Some(existing.clone());
            }
            let slot: InFlightBlock = Arc::new((Mutex::new(None), Condvar::new()));
            guard.in_flight.insert(block_start, slot.clone());
            slot
        };

        let client = self.client.clone();
        let url = self.url.clone();
        let cache = self.cache.clone();
        let ranges_path = self.ranges_path.clone();
        let task_slot = slot.clone();
        abs_spawn(async move {
            let res = fetch_range_bytes(&client, &url, block_start, block_end - 1).await;
            let (outcome, index_snapshot) = match res {
                Ok((_, data)) => {
                    let arc_data = Arc::new(data);
                    let len = arc_data.len() as u64;
                    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
                    let write_ok = guard.file.seek(SeekFrom::Start(block_start)).is_ok()
                        && guard.file.write_all(&arc_data).is_ok();
                    let snap = if write_ok {
                        guard.index.insert(block_start, block_start + len);
                        push_lru(&mut guard.lru, block_start, arc_data.clone());
                        Some(guard.index.clone())
                    } else {
                        None
                    };
                    guard.in_flight.remove(&block_start);
                    (Ok(arc_data), snap)
                }
                Err(err) => {
                    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
                    guard.in_flight.remove(&block_start);
                    (Err(err.to_string()), None)
                }
            };
            {
                let mut done = task_slot.0.lock().unwrap_or_else(PoisonError::into_inner);
                *done = Some(outcome);
                task_slot.1.notify_all();
            }
            // Persist range index outside the cache lock so readers never block on disk rename.
            if let Some(snap) = index_snapshot {
                let _ = tokio::task::spawn_blocking(move || save_range_index(&ranges_path, &snap))
                    .await;
            }
        });
        Some(slot)
    }

    fn maybe_prefetch_ahead(&self, current_offset: u64) {
        let block_idx = current_offset / STREAM_BLOCK_SIZE;
        for step in 1..=READAHEAD_BLOCKS {
            let next_start = (block_idx + step) * STREAM_BLOCK_SIZE;
            if next_start >= self.total_len {
                break;
            }
            self.start_block_fetch(next_start);
        }
    }
}

fn push_lru(lru: &mut VecDeque<(u64, Arc<Vec<u8>>)>, start: u64, data: Arc<Vec<u8>>) {
    lru.retain(|(s, _)| *s != start);
    lru.push_front((start, data));
    while lru.len() > STREAM_LRU_BLOCKS {
        lru.pop_back();
    }
}

async fn fetch_range_bytes(
    client: &Arc<AbsClient>,
    url: &str,
    start: u64,
    end: u64,
) -> anyhow::Result<(u64, Vec<u8>)> {
    let http = client.download_http();
    let range = format!("bytes={start}-{end}");
    let token = client.access_token();
    let mut resp = http
        .get(url)
        .bearer_auth(&token)
        .header(reqwest::header::RANGE, &range)
        .send()
        .await?;
    if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        let fresh = client.clone().refresh_auth(token).await?;
        resp = http
            .get(url)
            .bearer_auth(&fresh)
            .header(reqwest::header::RANGE, &range)
            .send()
            .await?;
    }
    let resp = resp.error_for_status()?;
    let status = resp.status();
    let total = resp
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|cr| cr.rsplit('/').next())
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| {
            if status == reqwest::StatusCode::OK {
                resp.content_length()
            } else {
                resp.content_length().map(|c| start + c)
            }
        })
        .ok_or_else(|| anyhow::anyhow!("Server didn't report audio file length"))?;
    let bytes = resp.bytes().await?.to_vec();
    // Guard against proxies/servers ignoring Range and returning 200 OK with full file.
    let expected_len = end.saturating_sub(start).saturating_add(1);
    if status == reqwest::StatusCode::OK && (start > 0 || bytes.len() as u64 > expected_len) {
        let s = (start as usize).min(bytes.len());
        let e = ((end as usize).saturating_add(1)).min(bytes.len());
        return Ok((total.max(bytes.len() as u64), bytes[s..e].to_vec()));
    }
    Ok((total, bytes))
}

fn save_range_index(path: &Path, index: &RangeIndex) {
    if let Ok(bytes) = serde_json::to_vec(index) {
        let tmp = unique_tmp_path(path);
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

fn touch_file(path: &Path) {
    if let Ok(file) = std::fs::File::options().write(true).open(path) {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
}

fn prune_stream_cache(dir: &Path, keep_asin: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut by_book: HashMap<String, (std::time::SystemTime, Vec<PathBuf>)> = HashMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(asin) = name.split("-t").next() else {
            continue;
        };
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let slot = by_book
            .entry(asin.to_string())
            .or_insert_with(|| (mtime, Vec::new()));
        if mtime > slot.0 {
            slot.0 = mtime;
        }
        slot.1.push(path);
    }
    let mut books: Vec<(String, std::time::SystemTime, Vec<PathBuf>)> = by_book
        .into_iter()
        .filter(|(asin, _)| asin != keep_asin)
        .map(|(a, (t, files))| (a, t, files))
        .collect();
    books.sort_by_key(|a| std::cmp::Reverse(a.1));
    for (_, _, files) in books.into_iter().skip(KEEP_STREAM_BOOKS.saturating_sub(1)) {
        for f in files {
            let _ = std::fs::remove_file(f);
        }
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
        let wanted_end = (offset + buf.len() as u64).min(self.total_len);

        // 1. Hot RAM LRU check + 2. Sparse disk cache check.
        {
            let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(pos) = guard
                .lru
                .iter()
                .position(|(start, data)| offset >= *start && offset < *start + data.len() as u64)
            {
                let (start, data) = guard.lru.remove(pos).unwrap();
                let rel = (offset - start) as usize;
                let n = (data.len() - rel).min(buf.len());
                buf[..n].copy_from_slice(&data[rel..rel + n]);
                guard.lru.push_front((start, data));
                drop(guard);
                self.maybe_prefetch_ahead(offset + n as u64);
                return Ok(n);
            }
            if guard.index.contains(offset, wanted_end) {
                let to_read = (wanted_end - offset) as usize;
                guard.file.seek(SeekFrom::Start(offset))?;
                guard.file.read_exact(&mut buf[..to_read])?;
                drop(guard);
                self.maybe_prefetch_ahead(offset + to_read as u64);
                return Ok(to_read);
            }
        }

        // 3. Single-flight aligned 256 KiB block fetch: joins any in-flight speculative
        //    or read-ahead fetch instead of firing a duplicate HTTP request.
        //    Trigger read-ahead AFTER the foreground block arrives so prefetch
        //    never competes for bandwidth with an interactive seek.
        let aligned_start = (offset / STREAM_BLOCK_SIZE) * STREAM_BLOCK_SIZE;
        if let Some(slot) = self.start_block_fetch(aligned_start) {
            let mut done = slot.0.lock().unwrap_or_else(PoisonError::into_inner);
            let data = loop {
                if let Some(res) = done.as_ref() {
                    match res {
                        Ok(bytes) => break bytes.clone(),
                        Err(msg) => return Err(anyhow::anyhow!("{msg}")),
                    }
                }
                if closed() {
                    return Err(anyhow::anyhow!("Playback was closed"));
                }
                let (g, _) = slot
                    .1
                    .wait_timeout(done, Duration::from_millis(50))
                    .unwrap_or_else(PoisonError::into_inner);
                done = g;
            };
            let rel = (offset - aligned_start) as usize;
            let n = data.len().saturating_sub(rel).min(buf.len());
            if n > 0 {
                buf[..n].copy_from_slice(&data[rel..rel + n]);
            }
            self.maybe_prefetch_ahead(offset + n as u64);
            return Ok(n);
        }

        // Block completed on disk between our initial check and start_block_fetch.
        let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let to_read = (wanted_end - offset)
            .min((aligned_start + STREAM_BLOCK_SIZE).min(self.total_len) - offset)
            as usize;
        guard.file.seek(SeekFrom::Start(offset))?;
        guard.file.read_exact(&mut buf[..to_read])?;
        drop(guard);
        self.maybe_prefetch_ahead(offset + to_read as u64);
        Ok(to_read)
    }
}

/// Fetches the server's latest listening position (ms) for a single item via
/// `GET /api/me/progress/:id` (lightweight single-item payload).
pub fn remote_position(asin: &audible::Asin) -> anyhow::Result<Option<u64>> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let client = active_client()?;
    let progress = block_on(client.item_progress(record.item_id, record.episode_id))??;
    Ok(progress
        .filter(|p| p.position_ms > 0)
        .map(|p| p.position_ms))
}

/// The place the library shows for a book, without asking the server.
pub fn listed_position(asin: &audible::Asin) -> Option<u64> {
    find_record(asin)
        .filter(|record| !record.finished)
        .map(|record| record.position_ms)
        .filter(|millis| *millis > 0)
}

/// Whether `millis` is close enough to the end for the server to take the book
/// as finished.
fn is_end(millis: u64, duration_ms: u64) -> bool {
    duration_ms > 0 && millis + 10_000 >= duration_ms
}

/// Keeps a place here while the server isn't synced. It waits with the offline
/// listening, without its time, for when sync is turned on.
pub fn keep_position(asin: &audible::Asin, millis: u64) {
    // The last save of a book just marked as finished isn't hearing it again.
    if find_record(asin)
        .is_some_and(|book| book.finished && book.position_ms.abs_diff(millis) < 1_000)
    {
        return;
    }
    let now_ms = chrono::Utc::now().timestamp_millis();
    let Some(record) = update_record(asin, |book| {
        book.position_ms = millis;
        // A finished book heard again is in progress again.
        book.finished &= is_end(millis, book.duration_ms);
        book.progress_updated_at_ms = now_ms;
    }) else {
        return;
    };
    enqueue_offline_session(place_only(record, millis, now_ms));
}

/// Counts listening from now in the open sessions, as what was heard while sync
/// was off isn't the server's to count.
pub fn restart_listening_time() {
    let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    for active in guard.active_sessions.values_mut() {
        active.last_sync_at = std::time::Instant::now();
    }
}

/// A queued place with no listening time.
fn place_only(record: AbsBookRecord, millis: u64, now_ms: i64) -> QueuedOfflineSession {
    QueuedOfflineSession {
        id: format!("desktop-{}-{now_ms}", record.item_id),
        item_id: record.item_id,
        episode_id: record.episode_id,
        duration_ms: record.duration_ms,
        current_time_ms: millis,
        time_listened_secs: 0,
        start_time_ms: millis,
        started_at_ms: now_ms,
        updated_at_ms: now_ms,
    }
}

/// The place of an unfinished Audiobookshelf book, if it was started.
pub fn place(asin: &audible::Asin) -> Option<u64> {
    if !is_abs(asin) {
        return None;
    }
    let record = find_record(asin)?;
    (!record.finished && record.position_ms > 0).then_some(record.position_ms)
}

/// Sends an updated playback position to Audiobookshelf (using active session
/// sync with real wall-clock elapsed time when streaming, or direct progress
/// otherwise). Queues an offline session if the server cannot be reached.
pub fn sync_position(asin: &audible::Asin, millis: u64) -> anyhow::Result<()> {
    let record = find_record(asin).ok_or_else(|| anyhow::anyhow!("Book not found"))?;
    let prev_ms = record.position_ms;
    update_record(asin, |book| {
        book.position_ms = millis;
        book.progress_updated_at_ms = chrono::Utc::now().timestamp_millis();
    });

    let Ok(client) = active_client() else {
        return Ok(());
    };
    let (session_id, listened_secs) = {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(active) = guard.active_sessions.get_mut(&record.asin) {
            let now = std::time::Instant::now();
            let elapsed = now.duration_since(active.last_sync_at).as_secs().min(300);
            active.last_sync_at = now;
            (Some(active.session_id.clone()), elapsed)
        } else {
            (None, 0)
        }
    };

    let res = if let Some(sid) = session_id {
        let sync_res = block_on(client.clone().sync_session(
            sid,
            millis,
            listened_secs,
            record.duration_ms,
        ))?;
        // If the server expired our session (404), drop it and fall back to PATCH progress.
        if matches!(
            sync_res,
            Err(audiobookshelf::AbsError::Http { status: 404, .. })
        ) {
            state()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .active_sessions
                .remove(&record.asin);
            block_on(client.set_progress(
                record.item_id.clone(),
                record.episode_id.clone(),
                millis,
                record.duration_ms,
                false,
            ))?
        } else {
            sync_res
        }
    } else {
        block_on(client.set_progress(
            record.item_id.clone(),
            record.episode_id.clone(),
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
            episode_id: record.episode_id,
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
    let synced = is_synced();
    let pos = if finished { record.duration_ms } else { 0 };
    update_record(asin, |book| {
        book.finished = finished;
        // Without sync the place stays, for when the mark is taken back.
        book.position_ms = if finished && synced {
            0
        } else {
            book.position_ms
        };
        book.progress_updated_at_ms = chrono::Utc::now().timestamp_millis();
    });
    if !synced {
        if finished {
            // The server takes a book heard to its end as finished.
            let now_ms = chrono::Utc::now().timestamp_millis();
            enqueue_offline_session(place_only(record, pos, now_ms));
        } else {
            let kept = crate::backend::abs_place(asin).unwrap_or(record.position_ms);
            let at_end = is_end(kept, record.duration_ms);
            keep_position(asin, if at_end { 0 } else { kept });
        }
        return Ok(());
    }
    let client = active_client()?;
    block_on(client.set_progress(
        record.item_id,
        record.episode_id,
        pos,
        record.duration_ms,
        finished,
    ))??;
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
            let tmp = unique_tmp_path(&path);
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
}

fn enqueue_offline_session(entry: QueuedOfflineSession) {
    let _guard = OFFLINE_QUEUE_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut queue = load_offline_queue();
    // Coalesce consecutive offline entries for the same book so 30s ticks don't spam the server.
    if let Some(existing) = queue
        .iter_mut()
        .rev()
        .find(|q| q.item_id == entry.item_id && q.episode_id == entry.episode_id)
    {
        existing.current_time_ms = entry.current_time_ms;
        existing.time_listened_secs = existing
            .time_listened_secs
            .saturating_add(entry.time_listened_secs);
        existing.updated_at_ms = entry.updated_at_ms;
        if entry.duration_ms > 0 {
            existing.duration_ms = entry.duration_ms;
        }
    } else {
        queue.push(entry);
    }
    save_offline_queue(&queue);
}

fn flush_offline_sessions(client: &Arc<AbsClient>) {
    let snapshot = {
        let _guard = OFFLINE_QUEUE_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        load_offline_queue()
    };
    if snapshot.is_empty() {
        return;
    }
    let server_url = client.server_url();
    // Track id -> flushed updated_at_ms so a concurrently coalesced newer update survives.
    let mut resolved: HashMap<String, i64> = HashMap::new();
    for entry in &snapshot {
        // Sync may be turned off partway. The rest waits.
        if !is_synced() {
            break;
        }
        let outcome = block_on(client.clone().report_local_session(AbsSessionLocal {
            id: entry.id.clone(),
            item_id: entry.item_id.clone(),
            episode_id: entry.episode_id.clone(),
            duration_ms: entry.duration_ms,
            current_time_ms: entry.current_time_ms,
            time_listened_secs: entry.time_listened_secs,
            start_time_ms: entry.start_time_ms,
            started_at_ms: entry.started_at_ms,
            updated_at_ms: entry.updated_at_ms,
        }));
        match outcome {
            Ok(Ok(())) => {
                resolved.insert(entry.id.clone(), entry.updated_at_ms);
                let id = match &entry.episode_id {
                    Some(episode) => episode_asin(&server_url, &entry.item_id, episode),
                    None => make_asin(&server_url, &entry.item_id),
                };
                if let Ok(asin) = audible::Asin::new(&id) {
                    crate::backend::mark_abs_synced(&asin, entry.current_time_ms);
                }
            }
            // Drop permanent client errors (400/404/422) so they don't loop forever.
            Ok(Err(audiobookshelf::AbsError::Http { status, .. }))
                if (400..500).contains(&status)
                    && status != 401
                    && status != 408
                    && status != 429 =>
            {
                resolved.insert(entry.id.clone(), entry.updated_at_ms);
            }
            _ => {}
        }
    }
    if resolved.is_empty() {
        return;
    }
    // Re-read under lock and drop only entries that weren't updated while flushing.
    let _guard = OFFLINE_QUEUE_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut current = load_offline_queue();
    current.retain(|e| {
        resolved
            .get(&e.id)
            .is_none_or(|&flushed_at| e.updated_at_ms > flushed_at)
    });
    save_offline_queue(&current);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_abs_asin_is_valid() {
        let id1 = make_asin("http://books.local:13378/", "li_abc123");
        let id2 = make_asin("http://books.local:13378", "li_abc123");
        assert_eq!(id1, id2);
        assert_eq!(id1.len(), 20);
        assert!(id1.starts_with("ABS00"));
        let asin = audible::Asin::new(&id1).unwrap();
        assert!(is_abs(&asin));
    }

    #[test]
    fn host_of_formats_non_default_ports() {
        assert_eq!(host_of("http://books.local:13378"), "books.local:13378");
        assert_eq!(host_of("https://books.example.com"), "books.example.com");
        assert_eq!(
            host_of("https://books.example.com:443/abs"),
            "books.example.com"
        );
    }

    #[test]
    fn uti_for_mime_maps_audio_formats_for_avplayer() {
        assert_eq!(uti_for_mime("audio/mpeg"), "public.mp3");
        assert_eq!(uti_for_mime("audio/mp4"), "com.apple.m4a-audio");
        assert_eq!(uti_for_mime("audio/x-m4b"), "com.apple.m4a-audio");
        assert_eq!(uti_for_mime("audio/flac"), "org.xiph.flac");
    }

    const SERVER_OFF: crate::sync::Prefs = crate::sync::Prefs {
        audible: true,
        audiobookshelf: false,
    };

    /// A ten-minute book on `server`, or an episode of it.
    fn title(server: &str, item_id: &str, episode_id: Option<&str>) -> AbsBookRecord {
        let asin = match episode_id {
            Some(episode) => episode_asin(server, item_id, episode),
            None => make_asin(server, item_id),
        };
        serde_json::from_value(serde_json::json!({
            "asin": asin, "server_url": server, "item_id": item_id, "episode_id": episode_id,
            "library_id": "lib-1", "title": "A book", "author": "", "narrator": "",
            "duration_ms": 600_000, "added_at_ms": 0, "updated_at_ms": 0, "size_bytes": 0,
            "has_cover": false,
        }))
        .unwrap()
    }

    /// Runs `test` with these titles known here and `prefs` in force.
    fn with_titles(
        prefs: crate::sync::Prefs,
        books: Vec<AbsBookRecord>,
        episodes: Vec<AbsBookRecord>,
        test: impl FnOnce(),
    ) {
        let hold = |books, episodes| {
            let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.loaded_from_disk = true;
            guard.books = books;
            guard.episodes = episodes;
            drop(guard);
            save_offline_queue(&[]);
        };
        crate::sync::with_choice(prefs, || {
            hold(books, episodes);
            test();
            hold(Vec::new(), Vec::new());
        });
    }

    fn listen_to(asin: &audible::Asin, millis: u64) {
        let version = crate::backend::register_save(asin);
        crate::backend::save_position(ABS_ACCOUNT_KEY, asin, millis, version).unwrap();
    }

    /// The place waiting for the server in the only title listened to.
    fn waiting_place() -> u64 {
        let queue = load_offline_queue();
        assert_eq!(queue.len(), 1);
        queue[0].current_time_ms
    }

    #[test]
    fn without_sync_a_finished_book_heard_again_keeps_its_place() {
        let server = "http://again.local";
        let (book, episode) = (
            title(server, "li-1", None),
            title(server, "pod-1", Some("ep-1")),
        );
        let asins = [&book, &episode].map(|title| audible::Asin::new(&title.asin).unwrap());
        with_titles(SERVER_OFF, vec![book], vec![episode], || {
            for asin in &asins {
                set_finished(asin, true).unwrap();
                // The last save as it ends doesn't take the mark back.
                listen_to(asin, 595_000);
                assert!(find_record(asin).unwrap().finished);

                listen_to(asin, 60_000);
                let record = find_record(asin).unwrap();
                assert_eq!((record.position_ms, record.finished), (60_000, false));
            }
        });
    }

    #[test]
    fn without_sync_the_last_save_of_a_finished_book_keeps_its_mark() {
        let book = title("http://open.local", "li-1", None);
        let asin = audible::Asin::new(&book.asin).unwrap();
        with_titles(SERVER_OFF, vec![book], Vec::new(), || {
            listen_to(&asin, 120_000);
            set_finished(&asin, true).unwrap();
            listen_to(&asin, 120_400);
            assert!(find_record(&asin).unwrap().finished);
            assert_eq!(waiting_place(), 600_000);
        });
    }

    #[test]
    fn without_sync_undoing_a_finish_goes_back_to_the_listed_place_here() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (server, client) = server_turning_sync_off(&runtime, "never");
        let requests = || {
            let received = runtime.block_on(server.received_requests());
            received.map_or(0, |requests| requests.len())
        };
        let connect = |client| {
            let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.client = client;
        };
        let mut book = title(&client.server_url(), "li-1", None);
        book.position_ms = 240_000;
        let asin = audible::Asin::new(&book.asin).unwrap();
        with_titles(SERVER_OFF, vec![book], Vec::new(), || {
            connect(Some(client.clone()));
            let asked = requests();
            let before = place(&asin);
            let mark = |place, finished| {
                let books = vec![(asin.clone(), place)];
                let marked = crate::backend::set_all_finished(ABS_ACCOUNT_KEY, books, finished);
                assert!(marked[0].1.is_ok());
            };
            mark(None, true);
            assert_eq!(waiting_place(), 600_000);
            mark(before, false);
            connect(None);
            assert_eq!((place(&asin), waiting_place()), (Some(240_000), 240_000));
            assert_eq!(requests(), asked, "asked the server without sync");
        });
    }

    #[test]
    fn without_sync_a_whole_library_can_wait_as_finished() {
        let books: Vec<_> = (0..150)
            .map(|book| title("http://all.local", &format!("li-{book}"), None))
            .collect();
        let asins: Vec<_> = books
            .iter()
            .map(|book| audible::Asin::new(&book.asin).unwrap())
            .collect();
        with_titles(SERVER_OFF, books, Vec::new(), || {
            for asin in &asins {
                set_finished(asin, true).unwrap();
            }
            assert_eq!(load_offline_queue().len(), 150);
        });
    }

    #[test]
    fn without_sync_taking_a_finished_mark_back_keeps_the_place() {
        let server = "http://undo.local";
        let mut unopened = title(server, "li-2", None);
        unopened.position_ms = 240_000;
        let books = vec![title(server, "li-1", None), unopened];
        let [opened, unopened] =
            [&books[0], &books[1]].map(|book| audible::Asin::new(&book.asin).unwrap());
        with_titles(SERVER_OFF, books, Vec::new(), || {
            let mark_and_undo = |asin| {
                set_finished(asin, true).unwrap();
                assert_eq!(waiting_place(), 600_000);
                set_finished(asin, false).unwrap();
            };
            listen_to(&opened, 120_000);
            mark_and_undo(&opened);
            assert_eq!(waiting_place(), 120_000);
            // Heard to its end, it starts over.
            listen_to(&opened, 595_000);
            mark_and_undo(&opened);
            assert_eq!(waiting_place(), 0);

            // Only the server's place from before sync was turned off.
            save_offline_queue(&[]);
            mark_and_undo(&unopened);
            assert_eq!(waiting_place(), 240_000);
        });
    }

    #[derive(Default)]
    struct MemoryVault(Mutex<Option<Vec<u8>>>);

    impl AbsVault for MemoryVault {
        fn load(&self) -> Result<Option<Vec<u8>>, AbsVaultError> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn save(&self, secret: Vec<u8>) -> Result<(), AbsVaultError> {
            *self.0.lock().unwrap() = Some(secret);
            Ok(())
        }
        fn delete(&self) -> Result<(), AbsVaultError> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    /// A server with one book and one podcast episode, both halfway through and
    /// bookmarked. Sync is turned off as it answers a request for `off_at`.
    fn server_turning_sync_off(
        runtime: &tokio::runtime::Runtime,
        off_at: &'static str,
    ) -> (wiremock::MockServer, Arc<AbsClient>) {
        use wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::any};
        runtime.block_on(async {
            let server = MockServer::start().await;
            let answer = move |request: &Request| {
                let path = request.url.path();
                if path == off_at {
                    crate::sync::choose(SERVER_OFF);
                }
                let body = match path {
                    "/login" => serde_json::json!({
                        "user": { "id": "u1", "username": "maya", "accessToken": "tok" }
                    }),
                    "/api/me" => serde_json::json!({
                        "id": "u1", "username": "maya",
                        "mediaProgress": [
                            { "libraryItemId": "li-1", "currentTime": 300, "duration": 600, "lastUpdate": 9_000_000_000_000_i64 },
                            { "libraryItemId": "pod-1", "episodeId": "ep-1", "currentTime": 300, "duration": 600, "lastUpdate": 9_000_000_000_000_i64 },
                        ],
                        "bookmarks": [{ "libraryItemId": "li-1", "time": 42 }],
                    }),
                    "/api/libraries" => serde_json::json!({
                        "libraries": [{ "id": "lib-1", "name": "Audiobooks" }]
                    }),
                    "/api/libraries/lib-1/items" => serde_json::json!({
                        "results": [
                            { "id": "li-1", "libraryId": "lib-1", "media": { "duration": 600, "numChapters": 0 } },
                            { "id": "pod-1", "libraryId": "lib-1", "mediaType": "podcast", "media": {} },
                        ]
                    }),
                    _ => serde_json::json!({}),
                };
                ResponseTemplate::new(200).set_body_json(body)
            };
            Mock::given(any()).respond_with(answer).mount(&server).await;
            let vault = Arc::new(MemoryVault::default());
            let client = sign_in_abs(server.uri(), "maya".into(), "pw".into(), vault)
                .await
                .unwrap();
            (server, client)
        })
    }

    #[test]
    fn a_refresh_leaves_places_alone_once_sync_is_off() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        // The second server can get the address of the first, and so its bookmarks.
        for (off_at, expected) in [("/api/libraries/lib-1/items", 60_000), ("never", 300_000)] {
            let (_server, client) = server_turning_sync_off(&runtime, off_at);
            let url = client.server_url();
            let mut titles = [
                title(&url, "li-1", None),
                title(&url, "pod-1", Some("ep-1")),
            ];
            for title in &mut titles {
                title.position_ms = 60_000;
                title.progress_updated_at_ms = 1;
            }
            let asins = [&titles[0], &titles[1]].map(|t| audible::Asin::new(&t.asin).unwrap());
            let [book, episode] = titles;
            with_titles(Default::default(), vec![book], vec![episode], || {
                refresh_from(&client).unwrap();
                for asin in &asins {
                    assert_eq!(find_record(asin).unwrap().position_ms, expected);
                }
                let bookmarks = crate::backend::bookmarks(ABS_ACCOUNT_KEY, &asins[..1]).unwrap();
                assert_eq!(bookmarks.is_empty(), expected == 60_000);
            });
        }
    }

    #[test]
    fn waiting_listening_stops_going_out_once_sync_is_off() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (server, client) = server_turning_sync_off(&runtime, "/api/session/local");
        with_titles(Default::default(), Vec::new(), Vec::new(), || {
            let url = client.server_url();
            for item in ["li-1", "li-2"] {
                enqueue_offline_session(place_only(title(&url, item, None), 60_000, 1));
            }
            flush_offline_sessions(&client);
            let asked = runtime.block_on(server.received_requests()).unwrap();
            let sent = asked
                .iter()
                .filter(|request| request.url.path() == "/api/session/local");
            assert_eq!(sent.count(), 1);
            let waiting = load_offline_queue();
            assert_eq!(waiting.len(), 1);
            assert_eq!(waiting[0].item_id, "li-2");
        });
    }

    #[test]
    fn range_index_merges_and_finds_missing() {
        let mut idx = RangeIndex {
            total_len: 1000,
            ranges: Vec::new(),
        };
        idx.insert(0, 200);
        idx.insert(400, 600);
        idx.insert(200, 400);
        assert_eq!(idx.ranges, vec![(0, 600)]);
        assert!(idx.contains(50, 550));
        assert_eq!(idx.missing(100, 900), vec![(600, 900)]);
    }

    #[test]
    #[ignore = "hits the locally signed-in Audiobookshelf server to benchmark streaming latency"]
    fn streaming_latency_benchmark() {
        use crate::player::StreamRead as _;
        use std::time::Instant;

        ensure_loaded();
        let books = {
            let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.books.clone()
        };
        assert!(!books.is_empty(), "No cached Audiobookshelf books found");

        let single_m4b = books
            .iter()
            .find(|b| {
                b.num_audio_files.unwrap_or(1) == 1
                    && b.audio_format.as_deref().is_some_and(|f| {
                        f.contains("M4B") || f.contains("MOV") || f.contains("QuickTime")
                    })
            })
            .or_else(|| books.iter().find(|b| b.num_audio_files.unwrap_or(1) == 1))
            .expect("need a single-file book")
            .clone();
        let single_mp3 = books
            .iter()
            .find(|b| b.num_audio_files.unwrap_or(1) == 1 && b.asin != single_m4b.asin)
            .cloned();
        let multi = books
            .iter()
            .find(|b| b.num_audio_files.unwrap_or(1) > 1)
            .cloned();

        let clear_cache_for = |asin: &str| {
            if let Ok(mut map) = OPEN_STREAMS.lock()
                && let Some(m) = map.as_mut()
            {
                m.clear();
            }
            if let Ok(dir) = stream_cache_dir()
                && let Ok(entries) = std::fs::read_dir(dir)
            {
                for e in entries.flatten() {
                    if e.file_name().to_string_lossy().starts_with(asin) {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        };

        let m4b_asin = audible::Asin::new(&single_m4b.asin).unwrap();
        let never_closed = || false;
        let mut buf = vec![0u8; 64 * 1024];

        // Warm up TCP pool with one quick ping so BEFORE/AFTER aren't skewed by cold DNS.
        let _ = connection();

        // 1. Cold open + first 64 KiB read (start from 0s)
        clear_cache_for(&single_m4b.asin);
        let t0 = Instant::now();
        let prepared = open_stream(&m4b_asin, 0.0).expect("cold open m4b");
        let open_ms = t0.elapsed().as_millis();
        let AbsPreparedStream::Single(s) = prepared else {
            panic!("expected single stream");
        };
        let n = s.read_at(0, &mut buf, &never_closed).expect("first read");
        let first_read_ms = t0.elapsed().as_millis();
        assert!(n > 0);
        println!(
            "BENCH_COLD_OPEN_M4B: open={open_ms}ms total_to_first_audio={first_read_ms}ms len={}",
            s.len()
        );
        drop(s);

        // 2. Cold resume at 50%: open + header read + tail moov probe + mid-book read
        clear_cache_for(&single_m4b.asin);
        let half_secs = (single_m4b.duration_ms as f64 / 1000.0) * 0.5;
        let t0 = Instant::now();
        let AbsPreparedStream::Single(s) =
            open_stream(&m4b_asin, half_secs).expect("cold resume m4b")
        else {
            panic!("expected single stream");
        };
        let resume_open_ms = t0.elapsed().as_millis();
        let len = s.len();
        let _ = s.read_at(0, &mut buf, &never_closed).unwrap();
        let tail_off = len.saturating_sub(64 * 1024);
        let _ = s.read_at(tail_off, &mut buf, &never_closed).unwrap();
        let mid_off = len / 2;
        let _ = s.read_at(mid_off, &mut buf, &never_closed).unwrap();
        let resume_total_ms = t0.elapsed().as_millis();
        println!(
            "BENCH_COLD_RESUME_50_M4B: open={resume_open_ms}ms header_tail_mid_total={resume_total_ms}ms"
        );

        // 3. Three cold uncached random seeks (64 KiB each)
        let mut seek_times = Vec::new();
        for frac in [0.23_f64, 0.67, 0.81] {
            let off = ((len as f64) * frac) as u64;
            let ts = Instant::now();
            let _ = s.read_at(off, &mut buf, &never_closed).unwrap();
            seek_times.push(ts.elapsed().as_millis());
        }
        let avg_seek = seek_times.iter().sum::<u128>() / seek_times.len() as u128;
        println!("BENCH_UNCACHED_SEEK_M4B: runs={seek_times:?}ms avg={avg_seek}ms");

        // 4. Sequential 2 MiB read from uncached offset (simulates sustained playback + prefetch)
        let seq_start = ((len as f64) * 0.35) as u64;
        let tseq = Instant::now();
        let mut pos = seq_start;
        let mut read_total = 0usize;
        while read_total < 2 * 1024 * 1024 {
            let n = s.read_at(pos, &mut buf, &never_closed).unwrap();
            if n == 0 {
                break;
            }
            pos += n as u64;
            read_total += n;
            // Small pacing like AVPlayer decoding ahead (15ms per 64 KiB)
            std::thread::sleep(Duration::from_millis(15));
        }
        let seq_ms = tseq.elapsed().as_millis();
        println!("BENCH_SEQ_2MIB_M4B: total={seq_ms}ms bytes={read_total}");

        // 5. Cold Read Along prefetch_time (180s window at 200m) on M4B
        clear_cache_for(&single_m4b.asin);
        let AbsPreparedStream::Single(s2) = open_stream(&m4b_asin, 12000.0).unwrap() else {
            panic!("expected single");
        };
        let tra = Instant::now();
        s2.prefetch_time(12000.0, 12180.0, &|_| {}).unwrap();
        let ra_m4b_ms = tra.elapsed().as_millis();
        println!("BENCH_READ_ALONG_PREFETCH_M4B_180S: {ra_m4b_ms}ms");
        drop(s2);
        drop(s);
        let _ = close_session(&m4b_asin, Some(0));

        // 6. Cold Read Along prefetch_time (180s window at 200m) on MP3
        if let Some(mp3) = single_mp3 {
            let mp3_asin = audible::Asin::new(&mp3.asin).unwrap();
            clear_cache_for(&mp3.asin);
            let AbsPreparedStream::Single(sm) = open_stream(&mp3_asin, 12000.0).unwrap() else {
                panic!("expected single mp3");
            };
            let tra = Instant::now();
            sm.prefetch_time(12000.0, 12180.0, &|_| {}).unwrap();
            let ra_mp3_ms = tra.elapsed().as_millis();
            println!("BENCH_READ_ALONG_PREFETCH_MP3_180S: {ra_mp3_ms}ms");
            drop(sm);
            let _ = close_session(&mp3_asin, Some(0));
        }

        // 7. Multi-file track switch (open track 0, pause 400ms as if playing, then open track 1)
        if let Some(m) = multi {
            let m_asin = audible::Asin::new(&m.asin).unwrap();
            clear_cache_for(&m.asin);
            let t0 = Instant::now();
            let AbsPreparedStream::Multi {
                multi: ms,
                track_index,
                stream: st0,
            } = open_stream(&m_asin, 0.0).unwrap()
            else {
                panic!("expected multi");
            };
            let m_open_ms = t0.elapsed().as_millis();
            let _ = st0.read_at(0, &mut buf, &never_closed).unwrap();
            // Simulate listening for 400ms before advancing to track 1
            std::thread::sleep(Duration::from_millis(400));
            let t_next = Instant::now();
            let st1 = ms.open_track(track_index + 1).unwrap();
            let _ = st1.read_at(0, &mut buf, &never_closed).unwrap();
            let next_track_ms = t_next.elapsed().as_millis();
            println!("BENCH_MULTI_OPEN_AND_NEXT: open={m_open_ms}ms next_track={next_track_ms}ms");
            drop(st1);
            drop(st0);
            drop(ms);
            let _ = close_session(&m_asin, Some(0));
        }
    }
}
