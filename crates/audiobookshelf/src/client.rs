//! Audiobookshelf REST API client and UniFFI entry points.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::StreamExt;
use reqwest::{Method, Response, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::AsyncWriteExt;
use url::Url;

use crate::error::AbsError;
use crate::http::{
    build_client, build_download_client, ensure_allowed_scheme, join_server_url,
    normalize_server_url, same_origin,
};
use crate::models::{
    AbsAudioTrack, AbsBookmark, AbsItem, AbsLibrary, AbsMediaProgress, AbsPlaySession,
    AbsServerStatus, AbsSessionLocal, AbsUserState, DeviceInfo, DownloadEvent, PlayRequest,
    WireItemsResponse, WireLibrariesResponse, WireLoginResponse, WirePlayResponse, WireProgress,
    WireStatus, WireUser, convert_bookmark, convert_chapter, convert_item, convert_progress,
    ms_to_secs, secs_to_ms,
};
use crate::runtime::run;
use crate::vault::{AbsVault, SavedSession, VaultStore};

/// `path` for a book, or with the episode's id after it for a podcast episode.
fn with_episode(path: String, episode_id: Option<&str>) -> String {
    match episode_id.filter(|id| !id.is_empty()) {
        Some(id) => format!("{path}/{id}"),
        None => path,
    }
}

const ITEMS_PAGE_SIZE: usize = 100;
const SUPPORTED_MIME_TYPES: &[&str] = &[
    "audio/mpeg",
    "audio/mp4",
    "audio/aac",
    "audio/ogg",
    "audio/flac",
    "audio/x-m4b",
    "audio/x-m4a",
    "audio/webm",
];

/// Callback for streaming chunk-by-chunk download progress across UniFFI.
#[uniffi::export(with_foreign)]
pub trait AbsDownloadProgress: Send + Sync {
    /// Called periodically as bytes are written to disk.
    fn on_progress(&self, downloaded_bytes: u64, total_bytes: u64);
}

/// Checks whether `target_url` shares the exact scheme, host, and port as `server_url`.
#[uniffi::export]
pub fn is_same_server_origin(server_url: String, target_url: String) -> bool {
    let Ok(base) = Url::parse(&server_url) else {
        return false;
    };
    let Ok(target) = Url::parse(&target_url) else {
        return false;
    };
    same_origin(&base, &target)
}

/// Checks an address with `GET /status` before asking for credentials.
#[uniffi::export]
pub async fn probe_server(address: String) -> Result<AbsServerStatus, AbsError> {
    run(async move {
        let base = normalize_server_url(&address)?;
        let client = build_client(&base)?;
        let url = join_server_url(&base, "/status")?;
        let response = client
            .get(url)
            .send()
            .await
            .map_err(AbsError::from_reqwest)?;
        if !response.status().is_success() {
            return Err(AbsError::NotAudiobookshelf);
        }
        let body: WireStatus = response
            .json()
            .await
            .map_err(|_| AbsError::NotAudiobookshelf)?;
        let Some(version) = body.server_version.filter(|v| !v.is_empty()) else {
            return Err(AbsError::NotAudiobookshelf);
        };
        Ok(AbsServerStatus {
            server_url: base.as_str().trim_end_matches('/').to_string(),
            is_http: base.scheme() == "http",
            version,
            is_init: body.is_init.unwrap_or(true),
            auth_methods: body.auth_methods.unwrap_or_else(|| vec!["local".into()]),
            openid_button_text: body
                .auth_form_data
                .and_then(|d| d.auth_openid_button_text)
                .filter(|s| !s.is_empty()),
        })
    })
    .await
}

/// Signs in with username and password using `x-return-tokens: true` and saves
/// only the tokens to `vault`. The password is never persisted.
#[uniffi::export]
pub async fn sign_in_abs(
    address: String,
    username: String,
    password: String,
    vault: Arc<dyn AbsVault>,
) -> Result<Arc<AbsClient>, AbsError> {
    run(async move {
        let base = normalize_server_url(&address)?;
        let client = build_client(&base)?;
        let url = join_server_url(&base, "/login")?;
        let response = client
            .post(url)
            .header("x-return-tokens", "true")
            .json(&serde_json::json!({ "username": username, "password": password }))
            .send()
            .await
            .map_err(AbsError::from_reqwest)?;

        if response.status() == StatusCode::UNAUTHORIZED {
            return Err(AbsError::Unauthorized {
                reason: "wrong username or password".into(),
            });
        }
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }

        let login: WireLoginResponse = response
            .json()
            .await
            .map_err(|_| AbsError::NotAudiobookshelf)?;
        let access_token = login
            .user
            .access_token
            .or(login.user.token)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| AbsError::Unauthorized {
                reason: "server didn't return an access token".into(),
            })?;

        let saved = SavedSession {
            server_url: base.as_str().trim_end_matches('/').to_string(),
            username: login.user.username,
            user_id: login.user.id,
            default_library_id: login.user_default_library_id,
            access_token,
            refresh_token: login.user.refresh_token.filter(|t| !t.is_empty()),
        };

        let store = VaultStore::new(vault);
        store.save(&saved)?;

        Ok(Arc::new(AbsClient::from_session(
            base, client, saved, store,
        )?))
    })
    .await
}

/// Restores a previously saved Audiobookshelf sign-in from `vault`.
#[uniffi::export]
pub fn restore_abs_client(vault: Arc<dyn AbsVault>) -> Result<Option<Arc<AbsClient>>, AbsError> {
    let store = VaultStore::new(vault);
    let Some(saved) = store.load()? else {
        return Ok(None);
    };
    let base = normalize_server_url(&saved.server_url)?;
    let client = build_client(&base)?;
    Ok(Some(Arc::new(AbsClient::from_session(
        base, client, saved, store,
    )?)))
}

/// Connected Audiobookshelf client for one server account.
#[derive(uniffi::Object)]
pub struct AbsClient {
    base: Url,
    http: reqwest::Client,
    download_http: reqwest::Client,
    session: Mutex<SavedSession>,
    vault: VaultStore,
    /// Ensures concurrent 401 responses trigger only one `/auth/refresh`.
    refresh_lock: tokio::sync::Mutex<()>,
}

impl AbsClient {
    fn from_session(
        base: Url,
        http: reqwest::Client,
        session: SavedSession,
        vault: VaultStore,
    ) -> Result<Self, AbsError> {
        let download_http = build_download_client(&base)?;
        Ok(Self {
            base,
            http,
            download_http,
            session: Mutex::new(session),
            vault,
            refresh_lock: tokio::sync::Mutex::new(()),
        })
    }

    fn current_access_token(&self) -> String {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .access_token
            .clone()
    }

    async fn send_authed(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl Serialize>,
    ) -> Result<Response, AbsError> {
        let url = join_server_url(&self.base, path)?;
        let token = self.current_access_token();
        let response = self.send_once(&method, url.clone(), &token, body).await?;

        if response.status() != StatusCode::UNAUTHORIZED {
            return Ok(response);
        }

        // Token expired: refresh once under the lock, then retry with the new token.
        let new_token = self.refresh_token_if_needed(&token).await?;
        self.send_once(&method, url, &new_token, body).await
    }

    async fn send_once(
        &self,
        method: &Method,
        url: Url,
        token: &str,
        body: Option<&impl Serialize>,
    ) -> Result<Response, AbsError> {
        ensure_allowed_scheme(&self.base, &url)?;
        let mut req = self.http.request(method.clone(), url).bearer_auth(token);
        if let Some(payload) = body {
            req = req.json(payload);
        }
        req.send().await.map_err(AbsError::from_reqwest)
    }

    async fn refresh_token_if_needed(&self, failed_token: &str) -> Result<String, AbsError> {
        let _guard = self.refresh_lock.lock().await;
        // Another request may have already refreshed while we waited.
        let (current_access, refresh_token) = {
            let guard = self.session.lock().unwrap_or_else(PoisonError::into_inner);
            (guard.access_token.clone(), guard.refresh_token.clone())
        };
        if current_access != failed_token {
            return Ok(current_access);
        }
        let Some(refresh) = refresh_token.filter(|t| !t.is_empty()) else {
            return Err(AbsError::Unauthorized {
                reason: "your session expired; sign in again".into(),
            });
        };

        let url = join_server_url(&self.base, "/auth/refresh")?;
        let response = self
            .http
            .post(url)
            .header("x-refresh-token", &refresh)
            .send()
            .await
            .map_err(AbsError::from_reqwest)?;

        if response.status() == StatusCode::UNAUTHORIZED
            || response.status() == StatusCode::FORBIDDEN
        {
            return Err(AbsError::Unauthorized {
                reason: "your session expired; sign in again".into(),
            });
        }
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }

        let refreshed: WireLoginResponse = response
            .json()
            .await
            .map_err(|_| AbsError::NotAudiobookshelf)?;
        let new_access = refreshed
            .user
            .access_token
            .or(refreshed.user.token)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| AbsError::Unauthorized {
                reason: "server didn't return a new access token".into(),
            })?;
        let new_refresh = refreshed
            .user
            .refresh_token
            .filter(|t| !t.is_empty())
            .or(Some(refresh));

        let updated = {
            let mut guard = self.session.lock().unwrap_or_else(PoisonError::into_inner);
            guard.access_token = new_access.clone();
            guard.refresh_token = new_refresh;
            guard.clone()
        };
        self.vault.save(&updated)?;
        Ok(new_access)
    }

    async fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, AbsError> {
        let response = self.send_authed(Method::GET, path, None::<&()>).await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Err(AbsError::Unauthorized {
                reason: "your session expired; sign in again".into(),
            });
        }
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }
        response.json().await.map_err(|e| AbsError::Other {
            reason: format!("couldn't read server response: {e}"),
        })
    }

    /// Pooled HTTP client for streaming/downloads with cleartext-redirect policy (Rust callers).
    pub fn download_http(&self) -> &reqwest::Client {
        &self.download_http
    }

    /// Validates `url` against the server's plain-`http://` policy (Rust callers).
    pub fn validate_stream_url(&self, url: &str) -> Result<Url, AbsError> {
        let parsed = Url::parse(url).map_err(|e| AbsError::InvalidUrl {
            reason: format!("invalid stream url: {e}"),
        })?;
        ensure_allowed_scheme(&self.base, &parsed)?;
        Ok(parsed)
    }

    async fn download_file_inner(
        &self,
        item_id: String,
        ino: String,
        destination: String,
        progress: Option<Arc<dyn AbsDownloadProgress>>,
    ) -> Result<DownloadEvent, AbsError> {
        let path = format!("/api/items/{item_id}/file/{ino}/download");
        let url = join_server_url(&self.base, &path)?;
        ensure_allowed_scheme(&self.base, &url)?;

        let dest = PathBuf::from(&destination);
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| AbsError::Other {
                    reason: format!("couldn't create folder: {e}"),
                })?;
        }
        let existing = tokio::fs::metadata(&dest)
            .await
            .map(|m| m.len())
            .unwrap_or(0);

        let token = self.current_access_token();
        let mut req = self.download_http.get(url.clone()).bearer_auth(&token);
        if existing > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={existing}-"));
        }
        let mut response = req.send().await.map_err(AbsError::from_reqwest)?;
        if response.status() == StatusCode::UNAUTHORIZED {
            let new_token = self.refresh_token_if_needed(&token).await?;
            let mut retry = self.download_http.get(url.clone()).bearer_auth(&new_token);
            if existing > 0 {
                retry = retry.header(reqwest::header::RANGE, format!("bytes={existing}-"));
            }
            response = retry.send().await.map_err(AbsError::from_reqwest)?;
        }

        if response.status() == StatusCode::UNAUTHORIZED {
            return Err(AbsError::Unauthorized {
                reason: "your session expired; sign in again".into(),
            });
        }
        if response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            let remote_total = response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|cr| cr.rsplit('/').next())
                .and_then(|s| s.parse::<u64>().ok());
            if remote_total.is_none_or(|t| existing == t) {
                if let Some(cb) = &progress {
                    cb.on_progress(existing, existing);
                }
                return Ok(DownloadEvent {
                    downloaded_bytes: existing,
                    total_bytes: existing,
                });
            }
            // Oversized/corrupt partial file: truncate and re-download cleanly from byte 0.
            let _ = tokio::fs::remove_file(&dest).await;
            let token = self.current_access_token();
            response = self
                .download_http
                .get(url)
                .bearer_auth(&token)
                .send()
                .await
                .map_err(AbsError::from_reqwest)?;
            if !response.status().is_success() {
                return Err(read_http_error(response).await);
            }
        }
        if !response.status().is_success() {
            return Err(read_http_error(response).await);
        }

        let appending = response.status() == StatusCode::PARTIAL_CONTENT && existing > 0;
        let content_len = response.content_length().unwrap_or(0);
        let total_bytes = if appending {
            existing + content_len
        } else {
            content_len
        };

        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(appending)
            .truncate(!appending)
            .open(&dest)
            .await
            .map_err(|e| AbsError::Other {
                reason: format!("couldn't open file for download: {e}"),
            })?;

        let mut written = if appending { existing } else { 0 };
        let mut last_reported = written;
        if let Some(cb) = &progress {
            cb.on_progress(written, total_bytes.max(written));
        }
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(AbsError::from_reqwest)?;
            file.write_all(&bytes).await.map_err(|e| AbsError::Other {
                reason: format!("couldn't write download: {e}"),
            })?;
            written += bytes.len() as u64;
            if let Some(cb) = &progress
                && written.saturating_sub(last_reported) >= 65_536
            {
                last_reported = written;
                cb.on_progress(written, total_bytes.max(written));
            }
        }
        file.flush().await.map_err(|e| AbsError::Other {
            reason: format!("couldn't flush download: {e}"),
        })?;
        let final_total = total_bytes.max(written);
        if let Some(cb) = &progress {
            cb.on_progress(written, final_total);
        }
        Ok(DownloadEvent {
            downloaded_bytes: written,
            total_bytes: final_total,
        })
    }
}

#[uniffi::export]
impl AbsClient {
    /// Normalized server URL (no trailing slash).
    pub fn server_url(&self) -> String {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .server_url
            .clone()
    }

    /// Signed-in username.
    pub fn username(&self) -> String {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .username
            .clone()
    }

    /// Current server user id.
    pub fn user_id(&self) -> String {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .user_id
            .clone()
    }

    /// Default library id reported by `/login`, if any.
    pub fn default_library_id(&self) -> Option<String> {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .default_library_id
            .clone()
    }

    /// Current Bearer access token (for authenticated Media3 streaming headers).
    pub fn access_token(&self) -> String {
        self.current_access_token()
    }

    /// True if this server uses plain `http://`.
    pub fn is_http(&self) -> bool {
        self.base.scheme() == "http"
    }

    /// Lists every library available to the signed-in user.
    pub async fn libraries(self: Arc<Self>) -> Result<Vec<AbsLibrary>, AbsError> {
        run(async move {
            let resp: WireLibrariesResponse = self.get_json("/api/libraries").await?;
            Ok(resp
                .libraries
                .into_iter()
                .map(|l| AbsLibrary {
                    id: l.id,
                    name: l.name,
                    media_type: l.media_type.unwrap_or_else(|| "book".into()),
                })
                .collect())
        })
        .await
    }

    /// Fetches every item in a library (paginating automatically, fetching
    /// remaining pages in parallel when `total` is known).
    pub async fn items(self: Arc<Self>, library_id: String) -> Result<Vec<AbsItem>, AbsError> {
        run(async move {
            let first_path = format!(
                "/api/libraries/{library_id}/items?limit={ITEMS_PAGE_SIZE}&page=0&minified=0"
            );
            let first: WireItemsResponse = self.get_json(&first_path).await?;
            let first_count = first.results.len();
            let mut all: Vec<AbsItem> = first.results.into_iter().map(convert_item).collect();
            if first_count < ITEMS_PAGE_SIZE {
                return Ok(all);
            }
            if let Some(total) = first.total {
                if all.len() as u64 >= total {
                    return Ok(all);
                }
                let total_pages = usize::try_from(total)
                    .unwrap_or(usize::MAX)
                    .div_ceil(ITEMS_PAGE_SIZE)
                    .min(500);
                let mut stream = futures_util::stream::iter(1..total_pages)
                    .map(|page| {
                        let client = self.clone();
                        let lib = library_id.clone();
                        async move {
                            let path = format!(
                                "/api/libraries/{lib}/items?limit={ITEMS_PAGE_SIZE}&page={page}&minified=0"
                            );
                            let resp: WireItemsResponse = client.get_json(&path).await?;
                            Ok::<(usize, Vec<AbsItem>), AbsError>((
                                page,
                                resp.results.into_iter().map(convert_item).collect(),
                            ))
                        }
                    })
                    .buffered(4);
                while let Some(res) = stream.next().await {
                    let (_, page_items) = res?;
                    all.extend(page_items);
                }
                return Ok(all);
            }
            let mut page = 1usize;
            loop {
                let path = format!(
                    "/api/libraries/{library_id}/items?limit={ITEMS_PAGE_SIZE}&page={page}&minified=0"
                );
                let resp: WireItemsResponse = self.get_json(&path).await?;
                let count = resp.results.len();
                all.extend(resp.results.into_iter().map(convert_item));
                if count < ITEMS_PAGE_SIZE {
                    break;
                }
                page += 1;
            }
            Ok(all)
        })
        .await
    }

    /// Fetches expanded details for one item (audio files, chapters, description).
    pub async fn item(self: Arc<Self>, item_id: String) -> Result<AbsItem, AbsError> {
        run(async move {
            let path = format!("/api/items/{item_id}?expanded=1");
            let wire = self.get_json(&path).await?;
            Ok(convert_item(wire))
        })
        .await
    }

    /// Fetches cover image bytes for an item.
    pub async fn cover(self: Arc<Self>, item_id: String, width: u32) -> Result<Vec<u8>, AbsError> {
        run(async move {
            let path = format!("/api/items/{item_id}/cover?width={width}");
            let response = self.send_authed(Method::GET, &path, None::<&()>).await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() {
                return Err(read_http_error(response).await);
            }
            response
                .bytes()
                .await
                .map(|b| b.to_vec())
                .map_err(AbsError::from_reqwest)
        })
        .await
    }

    /// Fetches the signed-in user's progress and bookmarks from `GET /api/me`.
    pub async fn user_state(self: Arc<Self>) -> Result<AbsUserState, AbsError> {
        run(async move {
            let user: WireUser = self.get_json("/api/me").await?;
            Ok(AbsUserState {
                user_id: user.id,
                username: user.username,
                progress: user
                    .media_progress
                    .into_iter()
                    .map(convert_progress)
                    .collect(),
                bookmarks: user.bookmarks.into_iter().map(convert_bookmark).collect(),
            })
        })
        .await
    }

    /// Fetches the signed-in user's progress for a book or podcast episode via
    /// `GET /api/me/progress/:itemId/:episodeId?` (returns `None` on 404).
    pub async fn item_progress(
        self: Arc<Self>,
        item_id: String,
        episode_id: Option<String>,
    ) -> Result<Option<AbsMediaProgress>, AbsError> {
        run(async move {
            let path = with_episode(format!("/api/me/progress/{item_id}"), episode_id.as_deref());
            let response = self.send_authed(Method::GET, &path, None::<&()>).await?;
            if response.status() == StatusCode::NOT_FOUND {
                return Ok(None);
            }
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() {
                return Err(read_http_error(response).await);
            }
            let wire: WireProgress = response.json().await.map_err(|e| AbsError::Other {
                reason: format!("couldn't read progress: {e}"),
            })?;
            Ok(Some(convert_progress(wire)))
        })
        .await
    }

    /// Forces a token refresh if `failed_token` is still the active access token,
    /// returning the current (refreshed) access token. Passing the exact token that
    /// received 401 prevents concurrent 401s from triggering duplicate refreshes.
    pub async fn refresh_auth(self: Arc<Self>, failed_token: String) -> Result<String, AbsError> {
        run(async move {
            let token = if failed_token.is_empty() {
                self.current_access_token()
            } else {
                failed_token
            };
            self.refresh_token_if_needed(&token).await
        })
        .await
    }

    /// Starts a playback session for streaming a book or podcast episode via
    /// `POST /api/items/:id/play/:episodeId?`.
    pub async fn start_play(
        self: Arc<Self>,
        item_id: String,
        episode_id: Option<String>,
        device_name: String,
    ) -> Result<AbsPlaySession, AbsError> {
        run(async move {
            let path = with_episode(format!("/api/items/{item_id}/play"), episode_id.as_deref());
            let payload = PlayRequest {
                device_info: DeviceInfo {
                    client_name: "Unabridged",
                    client_version: env!("CARGO_PKG_VERSION"),
                    device_name,
                },
                supported_mime_types: SUPPORTED_MIME_TYPES.to_vec(),
                force_direct_play: true,
                force_transcode: false,
            };
            let response = self
                .send_authed(Method::POST, &path, Some(&payload))
                .await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() {
                return Err(read_http_error(response).await);
            }
            let wire: WirePlayResponse = response.json().await.map_err(|e| AbsError::Other {
                reason: format!("couldn't read play session: {e}"),
            })?;
            let mut tracks = Vec::with_capacity(wire.audio_tracks.len());
            let mut running_offset_ms: u64 = 0;
            for (i, t) in wire.audio_tracks.into_iter().enumerate() {
                let url = if t.content_url.starts_with("http://")
                    || t.content_url.starts_with("https://")
                {
                    let parsed = Url::parse(&t.content_url).map_err(|e| AbsError::InvalidUrl {
                        reason: format!("invalid stream url: {e}"),
                    })?;
                    ensure_allowed_scheme(&self.base, &parsed)?;
                    parsed.to_string()
                } else {
                    join_server_url(&self.base, &t.content_url)?.to_string()
                };
                let duration_ms = secs_to_ms(t.duration);
                let start_offset_ms = match t.start_offset {
                    Some(v) if v.is_finite() && v >= 0.0 => {
                        let ms = secs_to_ms(Some(v));
                        if i > 0 && ms == 0 && running_offset_ms > 0 {
                            running_offset_ms
                        } else {
                            ms
                        }
                    }
                    _ => running_offset_ms,
                };
                running_offset_ms = start_offset_ms.saturating_add(duration_ms);
                tracks.push(AbsAudioTrack {
                    index: t.index.unwrap_or(i as u32),
                    start_offset_ms,
                    duration_ms,
                    url,
                    mime_type: t.mime_type.unwrap_or_else(|| "audio/mpeg".into()),
                    codec: t.codec,
                });
            }
            Ok(AbsPlaySession {
                session_id: wire.id,
                item_id: wire.library_item_id.unwrap_or(item_id),
                duration_ms: secs_to_ms(wire.duration),
                current_time_ms: secs_to_ms(wire.current_time),
                tracks,
                chapters: wire.chapters.into_iter().map(convert_chapter).collect(),
            })
        })
        .await
    }

    /// Syncs playback progress for an active streaming session.
    pub async fn sync_session(
        self: Arc<Self>,
        session_id: String,
        current_time_ms: u64,
        time_listened_secs: u64,
        duration_ms: u64,
    ) -> Result<(), AbsError> {
        run(async move {
            let path = format!("/api/session/{session_id}/sync");
            let body = serde_json::json!({
                "currentTime": ms_to_secs(current_time_ms),
                "timeListened": time_listened_secs,
                "duration": ms_to_secs(duration_ms),
            });
            let response = self.send_authed(Method::POST, &path, Some(&body)).await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() {
                return Err(read_http_error(response).await);
            }
            Ok(())
        })
        .await
    }

    /// Closes an active streaming session with final playback progress.
    pub async fn close_session(
        self: Arc<Self>,
        session_id: String,
        current_time_ms: u64,
        time_listened_secs: u64,
        duration_ms: u64,
    ) -> Result<(), AbsError> {
        run(async move {
            let path = format!("/api/session/{session_id}/close");
            let body = serde_json::json!({
                "currentTime": ms_to_secs(current_time_ms),
                "timeListened": time_listened_secs,
                "duration": ms_to_secs(duration_ms),
            });
            let response = self.send_authed(Method::POST, &path, Some(&body)).await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() && response.status() != StatusCode::NOT_FOUND {
                return Err(read_http_error(response).await);
            }
            Ok(())
        })
        .await
    }

    /// Reports an offline listening session to `POST /api/session/local`.
    pub async fn report_local_session(
        self: Arc<Self>,
        session: AbsSessionLocal,
    ) -> Result<(), AbsError> {
        run(async move {
            let body = serde_json::json!({
                "id": session.id,
                "libraryItemId": session.item_id,
                "episodeId": session.episode_id,
                "duration": ms_to_secs(session.duration_ms),
                "currentTime": ms_to_secs(session.current_time_ms),
                "timeListened": session.time_listened_secs,
                "startTime": ms_to_secs(session.start_time_ms),
                "startedAt": session.started_at_ms,
                "updatedAt": session.updated_at_ms,
                "mediaType": if session.episode_id.is_some() { "podcast" } else { "book" },
                "playMethod": 3,
            });
            let response = self
                .send_authed(Method::POST, "/api/session/local", Some(&body))
                .await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() {
                return Err(read_http_error(response).await);
            }
            Ok(())
        })
        .await
    }

    /// Updates a book or podcast episode's progress or finished state directly
    /// via `PATCH /api/me/progress/:id/:episodeId?`.
    pub async fn set_progress(
        self: Arc<Self>,
        item_id: String,
        episode_id: Option<String>,
        position_ms: u64,
        duration_ms: u64,
        finished: bool,
    ) -> Result<(), AbsError> {
        run(async move {
            let path = with_episode(format!("/api/me/progress/{item_id}"), episode_id.as_deref());
            let progress = if duration_ms > 0 {
                (position_ms as f64 / duration_ms as f64).clamp(0.0, 1.0)
            } else if finished {
                1.0
            } else {
                0.0
            };
            let body = serde_json::json!({
                "progress": progress,
                "currentTime": ms_to_secs(position_ms),
                "duration": ms_to_secs(duration_ms),
                "isFinished": finished,
            });
            let response = self.send_authed(Method::PATCH, &path, Some(&body)).await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() {
                return Err(read_http_error(response).await);
            }
            Ok(())
        })
        .await
    }

    /// Creates a bookmark on the server.
    pub async fn create_bookmark(
        self: Arc<Self>,
        item_id: String,
        time_ms: u64,
        title: String,
    ) -> Result<AbsBookmark, AbsError> {
        run(async move {
            let path = format!("/api/me/item/{item_id}/bookmark");
            // ABS keys bookmarks by integer seconds in DELETE /bookmark/:time.
            let secs = time_ms / 1000;
            let body = serde_json::json!({
                "time": secs,
                "title": title,
            });
            let response = self.send_authed(Method::POST, &path, Some(&body)).await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() {
                return Err(read_http_error(response).await);
            }
            let wire = response.json().await.map_err(|e| AbsError::Other {
                reason: format!("couldn't read bookmark: {e}"),
            })?;
            Ok(convert_bookmark(wire))
        })
        .await
    }

    /// Deletes a bookmark on the server.
    pub async fn delete_bookmark(
        self: Arc<Self>,
        item_id: String,
        time_ms: u64,
    ) -> Result<(), AbsError> {
        run(async move {
            let secs = (time_ms / 1000).to_string();
            let path = format!("/api/me/item/{item_id}/bookmark/{secs}");
            let response = self.send_authed(Method::DELETE, &path, None::<&()>).await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(AbsError::Unauthorized {
                    reason: "your session expired; sign in again".into(),
                });
            }
            if !response.status().is_success() && response.status() != StatusCode::NOT_FOUND {
                return Err(read_http_error(response).await);
            }
            Ok(())
        })
        .await
    }

    /// Downloads one audio file from `/api/items/:id/file/:ino/download` to
    /// `destination`. Resumes automatically if `destination` already has bytes.
    pub async fn download_file(
        self: Arc<Self>,
        item_id: String,
        ino: String,
        destination: String,
    ) -> Result<DownloadEvent, AbsError> {
        run(async move {
            self.download_file_inner(item_id, ino, destination, None)
                .await
        })
        .await
    }

    /// Downloads one audio file while reporting chunk progress to `progress`.
    pub async fn download_file_with_progress(
        self: Arc<Self>,
        item_id: String,
        ino: String,
        destination: String,
        progress: Arc<dyn AbsDownloadProgress>,
    ) -> Result<DownloadEvent, AbsError> {
        run(async move {
            self.download_file_inner(item_id, ino, destination, Some(progress))
                .await
        })
        .await
    }

    /// Signs out locally (and notifies `/logout` best-effort, revoking the refresh token).
    pub async fn sign_out(self: Arc<Self>) -> Result<(), AbsError> {
        run(async move {
            let (token, refresh) = {
                let guard = self.session.lock().unwrap_or_else(PoisonError::into_inner);
                (guard.access_token.clone(), guard.refresh_token.clone())
            };
            let _ = self.vault.delete();
            if let Ok(url) = join_server_url(&self.base, "/logout") {
                let mut req = self.http.post(url).bearer_auth(&token);
                if let Some(ref rt) = refresh
                    && !rt.is_empty()
                {
                    req = req.header("x-refresh-token", rt);
                }
                let _ = req.send().await;
            }
            Ok(())
        })
        .await
    }
}

async fn read_http_error(response: Response) -> AbsError {
    let status = response.status().as_u16();
    let message = response.text().await.unwrap_or_default();
    let short = message.chars().take(200).collect::<String>();
    AbsError::Http {
        status,
        detail: short,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AbsVaultError;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[derive(Default)]
    struct MemVault {
        data: Mutex<Option<Vec<u8>>>,
        saves: AtomicUsize,
    }

    impl AbsVault for MemVault {
        fn load(&self) -> Result<Option<Vec<u8>>, AbsVaultError> {
            Ok(self.data.lock().unwrap().clone())
        }
        fn save(&self, secret: Vec<u8>) -> Result<(), AbsVaultError> {
            self.saves.fetch_add(1, Ordering::SeqCst);
            *self.data.lock().unwrap() = Some(secret);
            Ok(())
        }
        fn delete(&self) -> Result<(), AbsVaultError> {
            *self.data.lock().unwrap() = None;
            Ok(())
        }
    }

    #[tokio::test]
    async fn probe_detects_http_and_auth_methods() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/status"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "serverVersion": "2.19.0",
                "isInit": true,
                "authMethods": ["local", "openid"],
                "authFormData": { "authOpenIDButtonText": "SSO" }
            })))
            .mount(&server)
            .await;

        let status = probe_server(server.uri()).await.unwrap();
        assert!(status.is_http);
        assert_eq!(status.version, "2.19.0");
        assert_eq!(status.auth_methods, vec!["local", "openid"]);
        assert_eq!(status.openid_button_text.as_deref(), Some("SSO"));
    }

    #[tokio::test]
    async fn probe_rejects_non_abs_server() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/status"))
            .respond_with(ResponseTemplate::new(200).set_body_string("<html>hello</html>"))
            .mount(&server)
            .await;

        let err = probe_server(server.uri()).await.unwrap_err();
        assert_eq!(err, AbsError::NotAudiobookshelf);
    }

    #[tokio::test]
    async fn sign_in_never_persists_password_and_refreshes_on_401() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/login"))
            .and(header("x-return-tokens", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "user": {
                    "id": "u1",
                    "username": "maya",
                    "accessToken": "tok-old",
                    "refreshToken": "ref-1"
                },
                "userDefaultLibraryId": "lib-1"
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/api/libraries"))
            .and(header("authorization", "Bearer tok-old"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/auth/refresh"))
            .and(header("x-refresh-token", "ref-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "user": {
                    "id": "u1",
                    "username": "maya",
                    "accessToken": "tok-new",
                    "refreshToken": "ref-2"
                }
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/api/libraries"))
            .and(header("authorization", "Bearer tok-new"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "libraries": [{ "id": "lib-1", "name": "Audiobooks", "mediaType": "book" }]
            })))
            .mount(&server)
            .await;

        let vault = Arc::new(MemVault::default());
        let client = sign_in_abs(
            server.uri(),
            "maya".into(),
            "supersecret!".into(),
            vault.clone(),
        )
        .await
        .unwrap();

        let stored = String::from_utf8(vault.load().unwrap().unwrap()).unwrap();
        assert!(!stored.contains("supersecret!"));

        let libs = client.clone().libraries().await.unwrap();
        assert_eq!(libs.len(), 1);
        assert_eq!(libs[0].name, "Audiobooks");
        assert_eq!(client.access_token(), "tok-new");
        assert_eq!(vault.saves.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn cleartext_guard_refuses_other_hosts() {
        let allowed = Url::parse("http://books.local:13378").unwrap();
        let same = Url::parse("http://books.local:13378/api/libraries").unwrap();
        let other = Url::parse("http://evil.example.com/track.mp3").unwrap();
        let https_other = Url::parse("https://cdn.example.com/track.mp3").unwrap();

        assert!(ensure_allowed_scheme(&allowed, &same).is_ok());
        assert!(ensure_allowed_scheme(&allowed, &https_other).is_ok());
        assert!(matches!(
            ensure_allowed_scheme(&allowed, &other),
            Err(AbsError::CleartextRefused { .. })
        ));
    }

    #[tokio::test]
    async fn multi_file_play_session_and_sync() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/login"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "user": { "id": "u1", "username": "maya", "accessToken": "tok" }
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/items/li-1/play"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "sess-1",
                "libraryItemId": "li-1",
                "duration": 3600.0,
                "currentTime": 120.5,
                "audioTracks": [
                    { "index": 0, "startOffset": 0.0, "duration": 1800.0, "contentUrl": "/public/session/sess-1/track/0", "mimeType": "audio/mpeg" },
                    { "index": 1, "startOffset": 1800.0, "duration": 1800.0, "contentUrl": "/public/session/sess-1/track/1", "mimeType": "audio/mpeg" }
                ],
                "chapters": [
                    { "title": "Chapter 1", "start": 0.0, "end": 1800.0 },
                    { "title": "Chapter 2", "start": 1800.0, "end": 3600.0 }
                ]
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/session/sess-1/sync"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/session/local"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        let vault = Arc::new(MemVault::default());
        let client = sign_in_abs(server.uri(), "maya".into(), "pw".into(), vault)
            .await
            .unwrap();
        let play = client
            .clone()
            .start_play("li-1".into(), None, "Pixel".into())
            .await
            .unwrap();
        assert_eq!(play.tracks.len(), 2);
        assert_eq!(play.tracks[1].start_offset_ms, 1_800_000);
        assert!(
            play.tracks[0]
                .url
                .ends_with("/public/session/sess-1/track/0")
        );
        assert_eq!(play.chapters.len(), 2);

        client
            .clone()
            .sync_session("sess-1".into(), 150_000, 30, 3_600_000)
            .await
            .unwrap();
        client
            .report_local_session(AbsSessionLocal {
                id: "local-1".into(),
                item_id: "li-1".into(),
                episode_id: None,
                duration_ms: 3_600_000,
                current_time_ms: 200_000,
                time_listened_secs: 50,
                start_time_ms: 150_000,
                started_at_ms: 1000,
                updated_at_ms: 2000,
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_podcast_episode_is_listed_played_and_kept_apart() {
        let server = MockServer::start().await;
        let answer = |body: serde_json::Value| ResponseTemplate::new(200).set_body_json(body);
        Mock::given(method("POST"))
            .and(path("/login"))
            .respond_with(answer(serde_json::json!({
                "user": { "id": "u1", "username": "maya", "accessToken": "tok" }
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/items/pod-1"))
            .respond_with(answer(serde_json::json!({
                "id": "pod-1", "libraryId": "lib-2", "mediaType": "podcast",
                "media": {
                    "metadata": { "title": "Harbour Tales", "author": "Mara Quill" },
                    "episodes": [
                        {
                            "id": "ep-1", "title": "Fog signals", "season": "1", "episode": "5",
                            "publishedAt": 1_700_000_000_000_i64, "chapters": [],
                            "audioFile": { "ino": "7", "duration": 61.5, "metadata": { "filename": "fog.mp3", "size": 9 } }
                        },
                        { "id": "ep-2", "title": "Not downloaded" }
                    ]
                }
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/items/pod-1/play/ep-1"))
            .respond_with(answer(serde_json::json!({
                "id": "sess-9", "libraryItemId": "pod-1", "duration": 61.5, "currentTime": 0,
                "audioTracks": [{ "index": 1, "startOffset": 0, "duration": 61.5, "contentUrl": "/public/session/sess-9/track/1" }]
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("PATCH"))
            .and(path("/api/me/progress/pod-1/ep-1"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/me/progress/pod-1/ep-1"))
            .respond_with(answer(serde_json::json!({
                "libraryItemId": "pod-1", "episodeId": "ep-1", "currentTime": 30, "duration": 61.5
            })))
            .mount(&server)
            .await;

        let vault = Arc::new(MemVault::default());
        let client = sign_in_abs(server.uri(), "maya".into(), "pw".into(), vault)
            .await
            .unwrap();
        let podcast = client.clone().item("pod-1".into()).await.unwrap();
        assert!(podcast.podcast);
        assert_eq!(podcast.author, "Mara Quill");
        assert_eq!(podcast.episodes.len(), 1, "only episodes with audio");
        let episode = &podcast.episodes[0];
        assert_eq!(episode.duration_ms, 61_500);
        assert_eq!(episode.audio_file.ino, "7");

        let id = Some(episode.id.clone());
        let play = client
            .clone()
            .start_play("pod-1".into(), id.clone(), "Mac".into())
            .await
            .unwrap();
        assert_eq!(play.tracks.len(), 1);
        client
            .clone()
            .set_progress("pod-1".into(), id.clone(), 30_000, 61_500, false)
            .await
            .unwrap();
        let place = client
            .item_progress("pod-1".into(), id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(place.position_ms, 30_000);
        assert_eq!(place.episode_id.as_deref(), Some("ep-1"));
    }

    #[tokio::test]
    async fn download_resumes_partial_file() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/login"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "user": { "id": "u1", "username": "maya", "accessToken": "tok" }
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/items/li-1/file/42/download"))
            .and(header("range", "bytes=5-"))
            .respond_with(
                ResponseTemplate::new(206)
                    .insert_header("content-length", "6")
                    .set_body_bytes(b" world"),
            )
            .mount(&server)
            .await;

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("book.mp3");
        std::fs::write(&file, b"hello").unwrap();

        let vault = Arc::new(MemVault::default());
        let client = sign_in_abs(server.uri(), "maya".into(), "pw".into(), vault)
            .await
            .unwrap();
        let event = client
            .download_file("li-1".into(), "42".into(), file.to_string_lossy().into())
            .await
            .unwrap();
        assert_eq!(event.downloaded_bytes, 11);
        assert_eq!(std::fs::read(&file).unwrap(), b"hello world");
    }

    #[tokio::test]
    async fn sign_out_prevents_in_flight_save() {
        let vault = Arc::new(MemVault::default());
        let store = VaultStore::new(vault.clone());
        let session = SavedSession {
            server_url: "https://books.example.com".into(),
            username: "maya".into(),
            user_id: "u1".into(),
            default_library_id: None,
            access_token: "tok".into(),
            refresh_token: None,
        };
        store.save(&session).unwrap();
        store.delete().unwrap();
        store.save(&session).unwrap();
        assert!(vault.load().unwrap().is_none());
    }
}
