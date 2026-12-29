//! Public models exposed through UniFFI and serde helpers for the REST API.

use serde::{Deserialize, Serialize};

/// What `GET /status` tells us about an Audiobookshelf server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsServerStatus {
    /// Normalized server origin + optional base path, with no trailing slash.
    pub server_url: String,
    /// True when the server uses plain `http://` (caller should warn before login).
    pub is_http: bool,
    /// Server version string, e.g. `"2.19.0"`.
    pub version: String,
    /// Whether the server has completed first-run setup.
    pub is_init: bool,
    /// Enabled auth methods (e.g. `["local", "openid"]`).
    pub auth_methods: Vec<String>,
    /// Label for the SSO/OpenID button when enabled.
    pub openid_button_text: Option<String>,
}

/// An Audiobookshelf library.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsLibrary {
    /// Server library id.
    pub id: String,
    /// Human-readable library name.
    pub name: String,
    /// `"book"` or `"podcast"`.
    pub media_type: String,
}

/// A series reference on a book.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsSeries {
    /// Series name.
    pub name: String,
    /// Book number inside the series, if given.
    pub sequence: Option<String>,
}

/// A chapter from the server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsChapter {
    /// Chapter title.
    pub title: String,
    /// Start time in milliseconds.
    pub start_ms: u64,
    /// End time in milliseconds.
    pub end_ms: u64,
}

/// An audio file belonging to a book item.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsAudioFile {
    /// Server inode identifier used by `/api/items/:id/file/:ino/download`.
    pub ino: String,
    /// File order index.
    pub index: u32,
    /// Filename on the server.
    pub filename: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// Duration in milliseconds.
    pub duration_ms: u64,
    /// MIME type, e.g. `audio/mpeg` or `audio/mp4`.
    pub mime_type: String,
}

/// A book (or podcast) from an Audiobookshelf library.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsItem {
    /// Server library item id.
    pub id: String,
    /// Owning library id.
    pub library_id: String,
    /// Title.
    pub title: String,
    /// Subtitle, if any.
    pub subtitle: Option<String>,
    /// Author(s), comma-joined.
    pub author: String,
    /// Narrator(s), comma-joined.
    pub narrator: String,
    /// Series memberships.
    pub series: Vec<AbsSeries>,
    /// Description / blurb (plain or HTML from server).
    pub description: Option<String>,
    /// Published year.
    pub published_year: Option<String>,
    /// Publisher.
    pub publisher: Option<String>,
    /// Language code/name.
    pub language: Option<String>,
    /// Genres.
    pub genres: Vec<String>,
    /// Total duration in milliseconds.
    pub duration_ms: u64,
    /// Added-at timestamp in epoch milliseconds.
    pub added_at_ms: i64,
    /// Updated-at timestamp in epoch milliseconds (useful for cover cache busting).
    pub updated_at_ms: i64,
    /// Total audio size in bytes.
    pub size_bytes: u64,
    /// True if this item has a cover image on the server.
    pub has_cover: bool,
    /// True if this item belongs to a podcast library.
    pub podcast: bool,
    /// True if the server also stores an ebook file.
    pub has_ebook: bool,
    /// Chapters returned with the item (may be empty on minified listings).
    pub chapters: Vec<AbsChapter>,
    /// Audio files belonging to the item (populated by full item fetch).
    pub audio_files: Vec<AbsAudioFile>,
}

/// Listening progress for one item from `/api/me`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsMediaProgress {
    /// Library item id.
    pub item_id: String,
    /// Total duration in milliseconds.
    pub duration_ms: u64,
    /// Current playback position in milliseconds.
    pub position_ms: u64,
    /// Whether the book is marked finished on the server.
    pub finished: bool,
    /// Last update timestamp in epoch milliseconds.
    pub updated_at_ms: i64,
    /// When the book was marked finished, if known.
    pub finished_at_ms: Option<i64>,
}

/// A bookmark stored on the server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsBookmark {
    /// Library item id.
    pub item_id: String,
    /// Position in milliseconds.
    pub time_ms: u64,
    /// Bookmark title/note.
    pub title: String,
    /// Creation timestamp in epoch milliseconds.
    pub created_at_ms: i64,
}

/// User progress and bookmarks snapshot from `GET /api/me`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsUserState {
    /// Server user id.
    pub user_id: String,
    /// Username.
    pub username: String,
    /// Progress entries for every started/finished item.
    pub progress: Vec<AbsMediaProgress>,
    /// Bookmarks across items.
    pub bookmarks: Vec<AbsBookmark>,
}

/// One streamable track from `POST /api/items/:id/play`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsAudioTrack {
    /// 0-based track index.
    pub index: u32,
    /// Offset where this track starts in the full book, in milliseconds.
    pub start_offset_ms: u64,
    /// Duration of this track in milliseconds.
    pub duration_ms: u64,
    /// Absolute URL to stream this track.
    pub url: String,
    /// MIME type.
    pub mime_type: String,
    /// Codec name, if provided.
    pub codec: Option<String>,
}

/// An active streaming session started via `POST /api/items/:id/play`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsPlaySession {
    /// Server playback session id.
    pub session_id: String,
    /// Item id.
    pub item_id: String,
    /// Total book duration in milliseconds.
    pub duration_ms: u64,
    /// Server's current playback position in milliseconds.
    pub current_time_ms: u64,
    /// Ordered audio tracks (single or multi-file).
    pub tracks: Vec<AbsAudioTrack>,
    /// Chapters from the session.
    pub chapters: Vec<AbsChapter>,
}

/// Offline listening session payload sent to `POST /api/session/local`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsSessionLocal {
    /// Client-generated session id (idempotency key on the server).
    pub id: String,
    /// Library item id.
    pub item_id: String,
    /// Total duration in milliseconds.
    pub duration_ms: u64,
    /// Position reached at the end of the session in milliseconds.
    pub current_time_ms: u64,
    /// Total seconds listened in this session.
    pub time_listened_secs: u64,
    /// Start position in milliseconds.
    pub start_time_ms: u64,
    /// Session start epoch milliseconds.
    pub started_at_ms: i64,
    /// Session last-updated epoch milliseconds.
    pub updated_at_ms: i64,
}

/// Progress update emitted while downloading an item file.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DownloadEvent {
    /// Bytes written to disk so far.
    pub downloaded_bytes: u64,
    /// Total expected bytes, if known.
    pub total_bytes: u64,
}

// --- Internal serde wire structs (subset of the public ABS REST API) ---

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireStatus {
    pub(crate) server_version: Option<String>,
    pub(crate) is_init: Option<bool>,
    pub(crate) auth_methods: Option<Vec<String>>,
    pub(crate) auth_form_data: Option<WireAuthFormData>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireAuthFormData {
    #[serde(rename = "authOpenIDButtonText")]
    pub(crate) auth_openid_button_text: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireLoginResponse {
    pub(crate) user: WireUser,
    pub(crate) user_default_library_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireUser {
    pub(crate) id: String,
    pub(crate) username: String,
    pub(crate) access_token: Option<String>,
    pub(crate) refresh_token: Option<String>,
    /// Legacy single token returned by older servers.
    pub(crate) token: Option<String>,
    #[serde(default)]
    pub(crate) media_progress: Vec<WireProgress>,
    #[serde(default)]
    pub(crate) bookmarks: Vec<WireBookmark>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireLibrariesResponse {
    #[serde(default)]
    pub(crate) libraries: Vec<WireLibrary>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireLibrary {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) media_type: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireItemsResponse {
    #[serde(default)]
    pub(crate) results: Vec<WireItem>,
    pub(crate) total: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireItem {
    pub(crate) id: String,
    pub(crate) library_id: String,
    pub(crate) added_at: Option<i64>,
    pub(crate) updated_at: Option<i64>,
    pub(crate) media_type: Option<String>,
    pub(crate) media: Option<WireMedia>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireMedia {
    pub(crate) metadata: Option<WireMetadata>,
    pub(crate) cover_path: Option<String>,
    pub(crate) duration: Option<f64>,
    pub(crate) size: Option<u64>,
    #[serde(default)]
    pub(crate) chapters: Vec<WireChapter>,
    #[serde(default)]
    pub(crate) audio_files: Vec<WireAudioFile>,
    pub(crate) ebook_file: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireMetadata {
    pub(crate) title: Option<String>,
    pub(crate) subtitle: Option<String>,
    pub(crate) author_name: Option<String>,
    #[serde(default)]
    pub(crate) authors: Vec<WireName>,
    pub(crate) narrator_name: Option<String>,
    #[serde(default)]
    pub(crate) narrators: Vec<String>,
    pub(crate) series_name: Option<String>,
    #[serde(default)]
    pub(crate) series: Vec<WireSeries>,
    pub(crate) description: Option<String>,
    pub(crate) published_year: Option<String>,
    pub(crate) publisher: Option<String>,
    pub(crate) language: Option<String>,
    #[serde(default)]
    pub(crate) genres: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireName {
    pub(crate) name: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireSeries {
    pub(crate) name: String,
    pub(crate) sequence: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireChapter {
    pub(crate) title: Option<String>,
    pub(crate) start: Option<f64>,
    pub(crate) end: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireAudioFile {
    pub(crate) ino: Option<String>,
    pub(crate) index: Option<u32>,
    pub(crate) duration: Option<f64>,
    pub(crate) mime_type: Option<String>,
    pub(crate) metadata: Option<WireFileMetadata>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireFileMetadata {
    pub(crate) filename: Option<String>,
    pub(crate) size: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireProgress {
    pub(crate) library_item_id: String,
    pub(crate) duration: Option<f64>,
    pub(crate) current_time: Option<f64>,
    pub(crate) is_finished: Option<bool>,
    pub(crate) last_update: Option<i64>,
    pub(crate) finished_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireBookmark {
    pub(crate) library_item_id: String,
    pub(crate) time: Option<f64>,
    pub(crate) title: Option<String>,
    pub(crate) created_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WirePlayResponse {
    pub(crate) id: String,
    pub(crate) library_item_id: Option<String>,
    pub(crate) duration: Option<f64>,
    pub(crate) current_time: Option<f64>,
    #[serde(default)]
    pub(crate) audio_tracks: Vec<WireAudioTrack>,
    #[serde(default)]
    pub(crate) chapters: Vec<WireChapter>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireAudioTrack {
    pub(crate) index: Option<u32>,
    pub(crate) start_offset: Option<f64>,
    pub(crate) duration: Option<f64>,
    pub(crate) content_url: String,
    pub(crate) mime_type: Option<String>,
    pub(crate) codec: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlayRequest {
    pub(crate) device_info: DeviceInfo,
    pub(crate) supported_mime_types: Vec<&'static str>,
    pub(crate) force_direct_play: bool,
    pub(crate) force_transcode: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceInfo {
    pub(crate) client_name: &'static str,
    pub(crate) client_version: &'static str,
    pub(crate) device_name: String,
}

pub(crate) fn secs_to_ms(secs: Option<f64>) -> u64 {
    match secs {
        Some(v) if v.is_finite() && v > 0.0 => (v * 1000.0).round() as u64,
        _ => 0,
    }
}

pub(crate) fn ms_to_secs(ms: u64) -> f64 {
    ms as f64 / 1000.0
}

pub(crate) fn convert_chapter(c: WireChapter) -> AbsChapter {
    AbsChapter {
        title: c.title.unwrap_or_default(),
        start_ms: secs_to_ms(c.start),
        end_ms: secs_to_ms(c.end),
    }
}

pub(crate) fn convert_item(wire: WireItem) -> AbsItem {
    let media = wire.media;
    let podcast = wire.media_type.as_deref() == Some("podcast");
    let (
        title,
        subtitle,
        author,
        narrator,
        series,
        description,
        published_year,
        publisher,
        language,
        genres,
        duration_ms,
        size_bytes,
        has_cover,
        has_ebook,
        chapters,
        audio_files,
    ) = match media {
        Some(m) => {
            let has_cover = m.cover_path.as_deref().is_some_and(|p| !p.is_empty());
            let has_ebook = m.ebook_file.is_some();
            let duration_ms = secs_to_ms(m.duration);
            let size_bytes = m.size.unwrap_or(0);
            let chapters = m.chapters.into_iter().map(convert_chapter).collect();
            let audio_files = m
                .audio_files
                .into_iter()
                .enumerate()
                .map(|(i, f)| AbsAudioFile {
                    ino: f.ino.unwrap_or_default(),
                    index: f.index.unwrap_or(i as u32),
                    filename: f
                        .metadata
                        .as_ref()
                        .and_then(|md| md.filename.clone())
                        .unwrap_or_default(),
                    size_bytes: f.metadata.as_ref().and_then(|md| md.size).unwrap_or(0),
                    duration_ms: secs_to_ms(f.duration),
                    mime_type: f.mime_type.unwrap_or_else(|| "audio/mpeg".into()),
                })
                .collect();
            match m.metadata {
                Some(md) => {
                    let author = md.author_name.filter(|s| !s.is_empty()).unwrap_or_else(|| {
                        md.authors
                            .into_iter()
                            .map(|a| a.name)
                            .collect::<Vec<_>>()
                            .join(", ")
                    });
                    let narrator = md
                        .narrator_name
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| md.narrators.join(", "));
                    let series = if !md.series.is_empty() {
                        md.series
                            .into_iter()
                            .map(|s| AbsSeries {
                                name: s.name,
                                sequence: s.sequence.filter(|v| !v.is_empty()),
                            })
                            .collect()
                    } else if let Some(raw) = md.series_name.filter(|s| !s.is_empty()) {
                        vec![AbsSeries {
                            name: raw,
                            sequence: None,
                        }]
                    } else {
                        Vec::new()
                    };
                    (
                        md.title.unwrap_or_else(|| "Untitled".into()),
                        md.subtitle.filter(|s| !s.is_empty()),
                        author,
                        narrator,
                        series,
                        md.description.filter(|s| !s.is_empty()),
                        md.published_year.filter(|s| !s.is_empty()),
                        md.publisher.filter(|s| !s.is_empty()),
                        md.language.filter(|s| !s.is_empty()),
                        md.genres,
                        duration_ms,
                        size_bytes,
                        has_cover,
                        has_ebook,
                        chapters,
                        audio_files,
                    )
                }
                None => (
                    "Untitled".into(),
                    None,
                    String::new(),
                    String::new(),
                    Vec::new(),
                    None,
                    None,
                    None,
                    None,
                    Vec::new(),
                    duration_ms,
                    size_bytes,
                    has_cover,
                    has_ebook,
                    chapters,
                    audio_files,
                ),
            }
        }
        None => (
            "Untitled".into(),
            None,
            String::new(),
            String::new(),
            Vec::new(),
            None,
            None,
            None,
            None,
            Vec::new(),
            0,
            0,
            false,
            false,
            Vec::new(),
            Vec::new(),
        ),
    };

    AbsItem {
        id: wire.id,
        library_id: wire.library_id,
        title,
        subtitle,
        author,
        narrator,
        series,
        description,
        published_year,
        publisher,
        language,
        genres,
        duration_ms,
        added_at_ms: wire.added_at.unwrap_or(0),
        updated_at_ms: wire.updated_at.unwrap_or(0),
        size_bytes,
        has_cover,
        podcast,
        has_ebook,
        chapters,
        audio_files,
    }
}

pub(crate) fn convert_progress(p: WireProgress) -> AbsMediaProgress {
    AbsMediaProgress {
        item_id: p.library_item_id,
        duration_ms: secs_to_ms(p.duration),
        position_ms: secs_to_ms(p.current_time),
        finished: p.is_finished.unwrap_or(false),
        updated_at_ms: p.last_update.unwrap_or(0),
        finished_at_ms: p.finished_at,
    }
}

pub(crate) fn convert_bookmark(b: WireBookmark) -> AbsBookmark {
    AbsBookmark {
        item_id: b.library_item_id,
        time_ms: secs_to_ms(b.time),
        title: b.title.unwrap_or_default(),
        created_at_ms: b.created_at.unwrap_or(0),
    }
}
