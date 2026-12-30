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
    /// Codec reported by the server, e.g. `aac`, `mp3`.
    pub codec: Option<String>,
    /// Bitrate in bits per second, if reported.
    pub bit_rate: Option<u32>,
    /// Audio channel count, if reported.
    pub channels: Option<u32>,
    /// Container format, e.g. `M4B`, `MP3`.
    pub format: Option<String>,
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
    /// Structured list of authors (preserves names containing commas).
    pub authors: Vec<String>,
    /// Narrator(s), comma-joined.
    pub narrator: String,
    /// Structured list of narrators.
    pub narrators: Vec<String>,
    /// Series memberships.
    pub series: Vec<AbsSeries>,
    /// Description / blurb (plain or HTML from server).
    pub description: Option<String>,
    /// Plain-text description when provided by server.
    pub description_plain: Option<String>,
    /// Published year.
    pub published_year: Option<String>,
    /// Full published date, if provided.
    pub published_date: Option<String>,
    /// Publisher.
    pub publisher: Option<String>,
    /// Language code/name.
    pub language: Option<String>,
    /// ISBN, if provided.
    pub isbn: Option<String>,
    /// Catalog ASIN, if provided.
    pub asin: Option<String>,
    /// Genres.
    pub genres: Vec<String>,
    /// Tags.
    pub tags: Vec<String>,
    /// Whether the book is abridged (`Some(true)`), unabridged (`Some(false)`), or unspecified.
    pub abridged: Option<bool>,
    /// Whether the book is marked explicit.
    pub explicit: Option<bool>,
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
    /// Ebook format (e.g. `epub`, `pdf`), if present.
    pub ebook_format: Option<String>,
    /// Number of chapters reported on minified listing items (avoids N+1 expands when 0).
    pub num_chapters: Option<u32>,
    /// Number of audio files reported on minified listing items.
    pub num_audio_files: Option<u32>,
    /// Chapters returned with the item (may be empty on minified listings).
    pub chapters: Vec<AbsChapter>,
    /// Audio files belonging to the item (populated by full item fetch).
    pub audio_files: Vec<AbsAudioFile>,
    /// Episodes on the server, for a podcast (populated by full item fetch).
    pub episodes: Vec<AbsEpisode>,
}

/// One episode of a podcast, from `GET /api/items/:id?expanded=1`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsEpisode {
    /// Server episode id.
    pub id: String,
    /// Title.
    pub title: String,
    /// Subtitle, if any.
    pub subtitle: Option<String>,
    /// Show notes (plain or HTML from the feed).
    pub description: Option<String>,
    /// Season, as the feed writes it.
    pub season: Option<String>,
    /// Number inside the season, as the feed writes it.
    pub number: Option<String>,
    /// Release time in epoch milliseconds, or when it was added if the feed has none.
    pub published_at_ms: i64,
    /// Duration in milliseconds.
    pub duration_ms: u64,
    /// Chapters, if the file or feed has any.
    pub chapters: Vec<AbsChapter>,
    /// The episode's one audio file.
    pub audio_file: AbsAudioFile,
}

/// Listening progress for one item from `/api/me`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AbsMediaProgress {
    /// Library item id.
    pub item_id: String,
    /// The podcast episode this is for, rather than a book.
    pub episode_id: Option<String>,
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
    /// The podcast episode, if it is one.
    pub episode_id: Option<String>,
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
    pub(crate) tags: Vec<String>,
    pub(crate) num_chapters: Option<u32>,
    pub(crate) num_audio_files: Option<u32>,
    #[serde(default)]
    pub(crate) chapters: Vec<WireChapter>,
    #[serde(default)]
    pub(crate) audio_files: Vec<WireAudioFile>,
    pub(crate) ebook_file: Option<serde_json::Value>,
    pub(crate) ebook_format: Option<String>,
    #[serde(default)]
    pub(crate) episodes: Vec<WireEpisode>,
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireEpisode {
    pub(crate) id: String,
    pub(crate) title: Option<String>,
    pub(crate) subtitle: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) season: Option<String>,
    pub(crate) episode: Option<String>,
    pub(crate) published_at: Option<i64>,
    pub(crate) added_at: Option<i64>,
    #[serde(default, deserialize_with = "null_default")]
    pub(crate) chapters: Vec<WireChapter>,
    pub(crate) audio_file: Option<WireAudioFile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireMetadata {
    pub(crate) title: Option<String>,
    pub(crate) subtitle: Option<String>,
    pub(crate) author_name: Option<String>,
    /// A podcast's author, which books give as `authorName`.
    pub(crate) author: Option<String>,
    #[serde(default)]
    pub(crate) authors: Vec<WireName>,
    pub(crate) narrator_name: Option<String>,
    #[serde(default)]
    pub(crate) narrators: Vec<String>,
    pub(crate) series_name: Option<String>,
    #[serde(default)]
    pub(crate) series: Vec<WireSeries>,
    pub(crate) description: Option<String>,
    pub(crate) description_plain: Option<String>,
    pub(crate) published_year: Option<String>,
    pub(crate) published_date: Option<String>,
    pub(crate) publisher: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) isbn: Option<String>,
    pub(crate) asin: Option<String>,
    pub(crate) abridged: Option<bool>,
    pub(crate) explicit: Option<bool>,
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
    pub(crate) codec: Option<String>,
    pub(crate) bit_rate: Option<u32>,
    pub(crate) channels: Option<u32>,
    pub(crate) format: Option<String>,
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
    pub(crate) episode_id: Option<String>,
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

fn convert_audio_file(position: usize, f: WireAudioFile) -> AbsAudioFile {
    let (filename, size) = f
        .metadata
        .map(|md| (md.filename, md.size))
        .unwrap_or_default();
    AbsAudioFile {
        ino: f.ino.unwrap_or_default(),
        index: f.index.unwrap_or(position as u32),
        filename: filename.unwrap_or_default(),
        size_bytes: size.unwrap_or(0),
        duration_ms: secs_to_ms(f.duration),
        mime_type: f.mime_type.unwrap_or_else(|| "audio/mpeg".into()),
        codec: f.codec.filter(|s| !s.is_empty()),
        bit_rate: f.bit_rate.filter(|&b| b > 0),
        channels: f.channels.filter(|&c| c > 0),
        format: f.format.filter(|s| !s.is_empty()),
    }
}

/// An episode the server has the audio of, or `None` for one it doesn't.
fn convert_episode(wire: WireEpisode) -> Option<AbsEpisode> {
    let text = |value: Option<String>| value.filter(|s| !s.trim().is_empty());
    let audio_file = convert_audio_file(0, wire.audio_file?);
    Some(AbsEpisode {
        id: wire.id,
        title: text(wire.title).unwrap_or_else(|| "Untitled".into()),
        subtitle: text(wire.subtitle),
        description: text(wire.description),
        season: text(wire.season),
        number: text(wire.episode),
        published_at_ms: wire.published_at.or(wire.added_at).unwrap_or(0),
        duration_ms: audio_file.duration_ms,
        chapters: wire.chapters.into_iter().map(convert_chapter).collect(),
        audio_file,
    })
}

pub(crate) fn convert_item(wire: WireItem) -> AbsItem {
    let media = wire.media;
    let podcast = wire.media_type.as_deref() == Some("podcast");
    let mut item = AbsItem {
        id: wire.id,
        library_id: wire.library_id,
        title: "Untitled".into(),
        subtitle: None,
        author: String::new(),
        authors: Vec::new(),
        narrator: String::new(),
        narrators: Vec::new(),
        series: Vec::new(),
        description: None,
        description_plain: None,
        published_year: None,
        published_date: None,
        publisher: None,
        language: None,
        isbn: None,
        asin: None,
        genres: Vec::new(),
        tags: Vec::new(),
        abridged: None,
        explicit: None,
        duration_ms: 0,
        added_at_ms: wire.added_at.unwrap_or(0),
        updated_at_ms: wire.updated_at.unwrap_or(0),
        size_bytes: 0,
        has_cover: false,
        podcast,
        has_ebook: false,
        ebook_format: None,
        num_chapters: None,
        num_audio_files: None,
        chapters: Vec::new(),
        audio_files: Vec::new(),
        episodes: Vec::new(),
    };

    let Some(m) = media else {
        return item;
    };

    item.has_cover = m.cover_path.as_deref().is_some_and(|p| !p.is_empty());
    item.ebook_format = m.ebook_format.filter(|s| !s.is_empty()).or_else(|| {
        m.ebook_file
            .as_ref()
            .and_then(|v| v.get("ebookFormat"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
    });
    item.has_ebook = m.ebook_file.is_some() || item.ebook_format.is_some();
    item.duration_ms = secs_to_ms(m.duration);
    item.size_bytes = m.size.unwrap_or(0);
    item.tags = m
        .tags
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .collect();
    item.num_chapters = m.num_chapters;
    item.num_audio_files = m.num_audio_files;
    item.chapters = m.chapters.into_iter().map(convert_chapter).collect();
    item.audio_files = m
        .audio_files
        .into_iter()
        .enumerate()
        .map(|(i, f)| convert_audio_file(i, f))
        .collect();
    item.episodes = m.episodes.into_iter().filter_map(convert_episode).collect();

    if let Some(md) = m.metadata {
        let authors_vec: Vec<String> = md
            .authors
            .into_iter()
            .map(|a| a.name.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let author = md
            .author_name
            .or(md.author)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| authors_vec.join(", "));
        let authors = if !authors_vec.is_empty() {
            authors_vec
        } else if !author.is_empty() {
            vec![author.clone()]
        } else {
            Vec::new()
        };

        let narrators_vec: Vec<String> = md
            .narrators
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let narrator = md
            .narrator_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| narrators_vec.join(", "));
        let narrators = if !narrators_vec.is_empty() {
            narrators_vec
        } else if !narrator.is_empty() {
            vec![narrator.clone()]
        } else {
            Vec::new()
        };

        let series = if !md.series.is_empty() {
            md.series
                .into_iter()
                .map(|s| AbsSeries {
                    name: s.name,
                    sequence: s.sequence.filter(|v| !v.is_empty()),
                })
                .collect()
        } else if let Some(raw) = md.series_name.filter(|s| !s.is_empty()) {
            // ABS minified listings format seriesName as "Series #2" or "Series, Book 2"
            if let Some((name, seq)) = raw.rsplit_once(" #") {
                vec![AbsSeries {
                    name: name.trim().to_string(),
                    sequence: Some(seq.trim().to_string()).filter(|s| !s.is_empty()),
                }]
            } else {
                vec![AbsSeries {
                    name: raw,
                    sequence: None,
                }]
            }
        } else {
            Vec::new()
        };

        item.title = md.title.unwrap_or_else(|| "Untitled".into());
        item.subtitle = md.subtitle.filter(|s| !s.trim().is_empty());
        item.author = author;
        item.authors = authors;
        item.narrator = narrator;
        item.narrators = narrators;
        item.series = series;
        item.description = md.description.filter(|s| !s.trim().is_empty());
        item.description_plain = md.description_plain.filter(|s| !s.trim().is_empty());
        item.published_year = md.published_year.filter(|s| !s.trim().is_empty());
        item.published_date = md.published_date.filter(|s| !s.trim().is_empty());
        item.publisher = md.publisher.filter(|s| !s.trim().is_empty());
        item.language = md.language.filter(|s| !s.trim().is_empty());
        item.isbn = md.isbn.filter(|s| !s.trim().is_empty());
        item.asin = md.asin.filter(|s| !s.trim().is_empty());
        item.abridged = md.abridged;
        item.explicit = md.explicit;
        item.genres = md
            .genres
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .collect();
    }

    item
}

pub(crate) fn convert_progress(p: WireProgress) -> AbsMediaProgress {
    AbsMediaProgress {
        item_id: p.library_item_id,
        episode_id: p.episode_id.filter(|id| !id.is_empty()),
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
