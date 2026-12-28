//! Discord Rich Presence with two transports:
//!
//! 1. **OAuth2 PKCE + Cloud Headless Sessions (primary):** user signs in once with
//!    Discord in their browser (`openid sdk.social_layer_presence`, zero backend
//!    server, zero client secret). Updates publish directly to Discord via
//!    `POST /api/v10/users/@me/headless-sessions` and appear on Discord Web, Mobile,
//!    and Desktop without requiring the Discord Desktop app.
//! 2. **Local IPC fallback:** when no Discord account is connected, talks directly
//!    to Discord Desktop's local socket (`discord-ipc-0..9` on macOS, Linux, Windows).

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use model::title::{same_title, title_words};

/// Default Discord Developer Portal Application ID for Unabridged.
pub const DEFAULT_APP_ID: &str = "1586066723709390850";

/// Website URL used for organic discovery links.
pub const UNABRIDGED_URL: &str = "https://unabridged.hari.works?ref=discord";

/// Book preview landing page URL for Discord Rich Presence clicks.
pub const LISTENING_BASE_URL: &str = "https://unabridged.hari.works/listening";

const DISCORD_API: &str = "https://discord.com/api/v10";

/// Localhost OAuth2 PKCE redirect URI registered on the Discord application.
const OAUTH_PORT: u16 = 42891;
const OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:42891/discord/callback";
const OAUTH_SCOPE: &str = "openid sdk.social_layer_presence";

/// Brief grace period after pausing before clearing when `hide_when_paused` is on
/// (avoids flicker on seeks or chapter switches without showing a paused timer).
const PAUSE_GRACE: Duration = Duration::from_secs(3);

/// How far (in listening seconds) playback may drift before resending timestamps.
const SEEK_TOLERANCE: f64 = 2.5;

/// Minimum interval between local IPC reconnect attempts while Discord Desktop isn't open.
const RECONNECT_BACKOFF: Duration = Duration::from_secs(8);

/// Minimum interval between cloud headless-session retries after a transient error.
const CLOUD_RETRY_BACKOFF: Duration = Duration::from_secs(30);

/// How long an approved sign-in keeps trying to reach Discord, and how often.
const EXCHANGE_PATIENCE: Duration = Duration::from_secs(60);
const EXCHANGE_RETRY: Duration = Duration::from_millis(400);

/// How long clearing a published status may take while the app keeps running.
const CLEAR_TIMEOUT: Duration = Duration::from_secs(10);

/// How long clearing a published status may take while the app is quitting.
const QUIT_CLEAR_TIMEOUT: Duration = Duration::from_millis(1200);

const CLEAR_FAILED: &str = "Couldn’t clear your Discord status yet. Trying again soon.";

const UNREACHABLE: &str = "Couldn’t reach Discord. Trying again soon.";

/// Maximum time `shutdown()` waits for the worker thread to clear Discord presence.
const SHUTDOWN_WAIT: Duration = Duration::from_millis(1500);

/// Refresh headless session before Discord's 20-minute TTL expires.
const HEADLESS_KEEPALIVE: Duration = Duration::from_secs(12 * 60);

/// Corner badge icon rendered in the bottom-right circle of the book cover (`assets.small_image`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeStyle {
    /// Light Unabridged app icon (high contrast against dark covers).
    #[default]
    Light,
    /// Dark Unabridged app icon.
    Dark,
    /// Small open-book glyph.
    Book,
    /// No corner badge (bare book cover).
    None,
}

impl BadgeStyle {
    /// Every choice, in the order to list them.
    pub const ALL: [Self; 4] = [Self::Dark, Self::Light, Self::Book, Self::None];

    /// How a screen names it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::Book => "Book",
            Self::None => "None",
        }
    }

    /// The picture's name among the Discord app's assets.
    pub const fn asset_key(self) -> Option<&'static str> {
        match self {
            Self::Dark => Some("unabridged_icon_dark"),
            Self::Light => Some("unabridged_icon_light"),
            Self::Book => Some("unabridged_book_badge"),
            Self::None => None,
        }
    }
}

/// Which timeline the live Discord progress bar tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressMode {
    /// Current chapter progress (speed-adjusted).
    #[default]
    Chapter,
    /// Whole-book progress (speed-adjusted).
    Book,
    /// Hide the progress bar.
    Off,
}

impl ProgressMode {
    /// Every choice, in the order to list them.
    pub const ALL: [Self; 3] = [Self::Chapter, Self::Book, Self::Off];

    /// How a screen names it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Chapter => "Chapter",
            Self::Book => "Whole book",
            Self::Off => "Off",
        }
    }
}

/// What appears on Line 3 (`assets.large_text`) of Discord's Listening card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThirdLine {
    /// Current chapter name (e.g. "Ch. 8: Snowline").
    #[default]
    Chapter,
    /// Branded clickable attribution ("on Unabridged").
    OnUnabridged,
    /// Time remaining and playback speed.
    TimeLeft,
}

impl ThirdLine {
    /// Every choice, in the order to list them.
    pub const ALL: [Self; 3] = [Self::Chapter, Self::OnUnabridged, Self::TimeLeft];

    /// How a screen names it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Chapter => "Chapter",
            Self::OnUnabridged => "On Unabridged",
            Self::TimeLeft => "Time left",
        }
    }
}

/// Clickable profile buttons shown at the bottom of the Discord card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonStyle {
    /// Single clean "Get Unabridged" button (book title still links to Audible).
    #[default]
    AppOnly,
    /// "View on Audible" (when Audible book) + "Get Unabridged".
    Both,
    /// No buttons at the bottom of the card.
    None,
}

impl ButtonStyle {
    /// Every choice, in the order to list them.
    pub const ALL: [Self; 3] = [Self::AppOnly, Self::Both, Self::None];

    /// How a screen names it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::AppOnly => "Get Unabridged",
            Self::Both => "Audible + App",
            Self::None => "Off",
        }
    }
}

/// Saved Discord Rich Presence preferences (stored inside `playback.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Whether anything is shared at all.
    pub enabled: bool,
    /// The corner badge.
    pub badge: BadgeStyle,
    /// What the progress bar follows.
    pub progress: ProgressMode,
    /// What the third line says.
    pub third_line: ThirdLine,
    /// The buttons under the card.
    pub buttons: ButtonStyle,
    /// Takes the status down soon after pausing.
    pub hide_when_paused: bool,
    /// Book IDs (ASINs or local IDs) explicitly hidden from Discord.
    pub hidden_books: Vec<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            enabled: false,
            badge: BadgeStyle::Light,
            progress: ProgressMode::Chapter,
            third_line: ThirdLine::Chapter,
            buttons: ButtonStyle::AppOnly,
            hide_when_paused: true,
            hidden_books: Vec::new(),
        }
    }
}

impl Prefs {
    /// Whether this book is kept off Discord.
    pub fn is_book_hidden(&self, id: &str) -> bool {
        self.hidden_books.iter().any(|hidden| hidden == id)
    }

    /// Hides or shows this book, and returns whether it is hidden now.
    pub fn toggle_book_hidden(&mut self, id: &str) -> bool {
        if let Some(pos) = self.hidden_books.iter().position(|hidden| hidden == id) {
            self.hidden_books.remove(pos);
            false
        } else {
            self.hidden_books.push(id.to_owned());
            true
        }
    }
}

/// Stored Discord OAuth2 PKCE tokens (private file in app support dir).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthTokens {
    /// What requests are signed with.
    pub access_token: String,
    /// What gets the next login.
    pub refresh_token: String,
    /// When the login runs out, in Unix seconds.
    pub expires_at: u64,
    /// The person's name on Discord.
    pub username: String,
}

/// Live connection state of Discord Rich Presence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ConnectionState {
    /// Nothing is shared.
    Off = 0,
    /// This build has no Discord app to share as.
    MissingAppId = 1,
    /// Not signed in, and Discord isn't open on this computer.
    WaitingForDiscord = 2,
    /// Sharing through Discord on this computer.
    ConnectedIpc = 3,
    /// The browser is on Discord's sign-in page.
    SigningIn = 4,
    /// Sharing through the signed-in account.
    ConnectedOAuth = 5,
    /// Discord no longer accepts the login.
    AuthError = 6,
}

impl ConnectionState {
    fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::MissingAppId,
            2 => Self::WaitingForDiscord,
            3 => Self::ConnectedIpc,
            4 => Self::SigningIn,
            5 => Self::ConnectedOAuth,
            6 => Self::AuthError,
            _ => Self::Off,
        }
    }

    /// How a screen names it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::MissingAppId => "App ID not set",
            Self::WaitingForDiscord => "Discord desktop not open",
            Self::ConnectedIpc => "Connected (Desktop IPC)",
            Self::SigningIn => "Signing in to Discord…",
            Self::ConnectedOAuth => "Connected to Discord",
            Self::AuthError => "Discord connection needs sign-in",
        }
    }

    /// Whether what is played can reach Discord.
    pub const fn is_connected(self) -> bool {
        matches!(self, Self::ConnectedIpc | Self::ConnectedOAuth)
    }
}

/// Where the login is kept.
static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Keeps the login in `folder`, which only this person's account may read.
/// Until this is called nothing reaches Discord, so it comes before anything else.
pub fn keep_in(folder: PathBuf) {
    let _ = FOLDER.set(folder);
}

fn folder() -> anyhow::Result<PathBuf> {
    #[cfg(test)]
    return Ok(std::env::temp_dir().join(format!("unabridged-discord-{}", std::process::id())));
    #[cfg(not(test))]
    FOLDER
        .get()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("nowhere to keep the Discord login"))
}

static CONNECTION_STATE: AtomicU8 = AtomicU8::new(ConnectionState::Off as u8);
static CONNECTED_USER: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static LAST_ERROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn set_state(state: ConnectionState) {
    CONNECTION_STATE.store(state as u8, Ordering::Relaxed);
}

/// How the connection is doing.
pub fn connection_state() -> ConnectionState {
    ConnectionState::from_u8(CONNECTION_STATE.load(Ordering::Relaxed))
}

fn user_slot() -> &'static Mutex<Option<String>> {
    CONNECTED_USER.get_or_init(|| Mutex::new(load_auth().map(|auth| auth.username)))
}

fn error_slot() -> &'static Mutex<Option<String>> {
    LAST_ERROR.get_or_init(|| Mutex::new(None))
}

fn set_connected_user(name: Option<String>) {
    if let Ok(mut guard) = user_slot().lock() {
        *guard = name;
    }
}

/// Shows `msg` as what went wrong, or nothing.
pub fn set_last_error(msg: Option<String>) {
    if let Ok(mut guard) = error_slot().lock() {
        *guard = msg;
    }
}

/// Connected Discord display name when signed in via PKCE OAuth2.
pub fn connected_username() -> Option<String> {
    user_slot().lock().ok().and_then(|g| g.clone())
}

/// Last sign-in or cloud sync error message, if any.
pub fn last_error() -> Option<String> {
    error_slot().lock().ok().and_then(|g| g.clone())
}

/// Resolves the Discord Application ID from `UNABRIDGED_DISCORD_APP_ID` or `DEFAULT_APP_ID`.
pub fn resolved_app_id() -> Option<String> {
    if let Ok(value) = std::env::var("UNABRIDGED_DISCORD_APP_ID") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    let trimmed = DEFAULT_APP_ID.trim();
    if !trimmed.is_empty() {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

fn headless_session_path() -> anyhow::Result<PathBuf> {
    Ok(folder()?.join("discord_session.txt"))
}

fn load_headless_token() -> Option<String> {
    let path = headless_session_path().ok()?;
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn save_headless_token(token: Option<&str>) {
    let Ok(path) = headless_session_path() else {
        return;
    };
    match token {
        Some(tok) if !tok.is_empty() => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::write(&path, tok).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
        _ => {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn auth_path() -> anyhow::Result<PathBuf> {
    Ok(folder()?.join("discord_auth.json"))
}

fn load_auth() -> Option<AuthTokens> {
    let path = auth_path().ok()?;
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_auth(tokens: &AuthTokens) -> anyhow::Result<()> {
    let path = auth_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(tokens)?;
    std::fs::write(&path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn delete_auth() {
    if let Ok(path) = auth_path() {
        let _ = std::fs::remove_file(path);
    }
}

/// Snapshot of the currently playing book passed to the Discord presence builder.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// The book's ID, to tell hidden ones by.
    pub id: String,
    /// The book's title.
    pub title: String,
    /// Who wrote it, or nothing.
    pub author: String,
    /// The chapter's name.
    pub chapter: Option<String>,
    /// The cover's public address.
    pub cover_url: Option<String>,
    /// The book's page on Audible.
    pub audible_url: Option<String>,
    /// Elapsed audio seconds within the current chapter (or book if no chapters).
    pub chapter_elapsed: f64,
    /// Total audio seconds of the current chapter (or book if no chapters).
    pub chapter_duration: f64,
    /// Elapsed audio seconds within the whole book.
    pub book_elapsed: f64,
    /// Total audio seconds of the whole book.
    pub book_duration: f64,
    /// Playing, not paused.
    pub playing: bool,
    /// How fast it is played.
    pub rate: f32,
}

impl Snapshot {
    /// Builds the intermediate `/listening` book-preview URL on `unabridged.hari.works`,
    /// guaranteed to fit well under Discord's 256-byte activity URL limit.
    pub fn listening_url(&self) -> String {
        const MAX_URL_BYTES: usize = 248;
        let title = self.title.trim();
        if title.is_empty() {
            return UNABRIDGED_URL.to_owned();
        }

        // Extract Audible ASIN and marketplace code from `audible_url` when available.
        let mut suffix = String::new();
        if let Some(url) = self.audible_url.as_deref()
            && let Some((host_part, asin)) = url.split_once("/pd/")
        {
            let asin_clean = asin.split(['?', '#', '/']).next().unwrap_or("").trim();
            if asin_clean.len() == 10 && asin_clean.chars().all(|c| c.is_ascii_alphanumeric()) {
                suffix.push_str("&asin=");
                suffix.push_str(asin_clean);
                if let Some(domain) = host_part.rsplit("audible.").next() {
                    let market = match domain {
                        "co.uk" => Some("uk"),
                        "in" => Some("in"),
                        "ca" => Some("ca"),
                        "com.au" => Some("au"),
                        "de" => Some("de"),
                        "fr" => Some("fr"),
                        "it" => Some("it"),
                        "es" => Some("es"),
                        "co.jp" => Some("jp"),
                        "com.br" => Some("br"),
                        _ => None,
                    };
                    if let Some(m) = market {
                        suffix.push_str("&m=");
                        suffix.push_str(m);
                    }
                }
            }
        }

        let prefix = format!("{LISTENING_BASE_URL}?t=");
        let budget = MAX_URL_BYTES.saturating_sub(prefix.len() + suffix.len());
        let encoded_title = encode_query_capped(title, budget.min(120));
        if encoded_title.is_empty() {
            return UNABRIDGED_URL.to_owned();
        }

        let mut out = format!("{prefix}{encoded_title}");
        let author = self.author.trim();
        if !author.is_empty() {
            let remaining = MAX_URL_BYTES.saturating_sub(out.len() + suffix.len() + 3);
            if remaining >= 6 {
                let encoded_author = encode_query_capped(author, remaining);
                if !encoded_author.is_empty() {
                    out.push_str("&a=");
                    out.push_str(&encoded_author);
                }
            }
        }
        out.push_str(&suffix);
        out
    }

    /// Listening-speed-adjusted elapsed/total seconds for the active progress mode.
    pub fn progress_times(&self, mode: ProgressMode) -> Option<(f64, f64)> {
        let rate = safe_rate(self.rate);
        let (elapsed, total) = match mode {
            ProgressMode::Off => return None,
            ProgressMode::Chapter => (self.chapter_elapsed, self.chapter_duration),
            ProgressMode::Book => (self.book_elapsed, self.book_duration),
        };
        if !total.is_finite() || total <= 1.0 {
            return None;
        }
        let elapsed = elapsed.clamp(0.0, total);
        Some((elapsed / rate, total / rate))
    }

    /// Listening seconds remaining in the whole book.
    pub fn remaining_label(&self) -> String {
        let rate = safe_rate(self.rate);
        let left_secs = ((self.book_duration - self.book_elapsed).max(0.0) / rate) as u64;
        let hours = left_secs / 3600;
        let mins = (left_secs % 3600) / 60;
        let base = if hours > 0 {
            format!("{hours} hr {mins} min left")
        } else {
            format!("{} min left", mins.max(1))
        };
        if (rate - 1.0).abs() >= 0.04 {
            format!("{base} · {}", format_speed(rate))
        } else {
            base
        }
    }

    /// Formatted Line 2 (`state`) for both Discord and the in-app preview.
    pub fn line2(&self) -> String {
        let author = if self.author.trim().is_empty() {
            "Audiobook".to_owned()
        } else {
            self.author.trim().to_owned()
        };
        if self.playing {
            author
        } else {
            format!("Paused · {author}")
        }
    }

    /// Formatted Line 3 (`assets.large_text`) for both Discord and the in-app preview.
    pub fn line3(&self, prefs: &Prefs) -> String {
        match prefs.third_line {
            ThirdLine::Chapter => self
                .chapter
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| "on Unabridged".to_owned()),
            ThirdLine::OnUnabridged => "on Unabridged".to_owned(),
            ThirdLine::TimeLeft => self.remaining_label(),
        }
    }

    /// Percentage through the whole book (0..=100).
    pub fn book_percent(&self) -> u8 {
        if self.book_duration > 0.0 {
            ((self.book_elapsed / self.book_duration).clamp(0.0, 1.0) * 100.0).round() as u8
        } else {
            0
        }
    }

    fn same_metadata(&self, other: &Self) -> bool {
        self.id == other.id
            && self.title == other.title
            && self.author == other.author
            && self.chapter == other.chapter
            && self.cover_url == other.cover_url
            && self.audible_url == other.audible_url
            && self.playing == other.playing
            && (self.rate - other.rate).abs() < 0.001
            && (self.chapter_duration - other.chapter_duration).abs() < 0.5
            && (self.book_duration - other.book_duration).abs() < 0.5
    }
}

fn safe_rate(rate: f32) -> f64 {
    if rate.is_finite() && rate >= 0.1 {
        f64::from(rate)
    } else {
        1.0
    }
}

fn format_speed(rate: f64) -> String {
    let rounded = (rate * 100.0).round() / 100.0;
    if (rounded.fract()).abs() < 0.005 {
        format!("{:.0}×", rounded)
    } else if ((rounded * 10.0).fract()).abs() < 0.05 {
        format!("{:.1}×", rounded)
    } else {
        format!("{:.2}×", rounded)
    }
}

/// Formats seconds as `MM:SS` or `HH:MM:SS` for the in-app Discord preview.
pub fn format_clock(seconds: f64) -> String {
    let total = seconds.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Clamps a string to Discord's 2..=128 character requirement for Rich Presence text fields.
fn discord_text(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let source = if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    };
    let mut out = String::new();
    for ch in source.chars() {
        if out.chars().count() >= 127 {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    if out.chars().count() < 2 {
        out.push(' ');
        if out.chars().count() < 2 {
            out.push('·');
        }
    }
    out
}

/// Builds the official Discord `SET_ACTIVITY` activity JSON object for Local IPC.
pub fn build_activity(snapshot: &Snapshot, prefs: &Prefs, now_unix: u64) -> Value {
    build_activity_inner(snapshot, prefs, now_unix, None, None)
}

/// Builds the activity payload for Cloud Headless Sessions (includes `application_id`,
/// `name`, `platform`, millisecond timestamps, and resolved asset IDs / `mp:` paths).
pub fn build_headless_activity(
    app_id: &str,
    snapshot: &Snapshot,
    prefs: &Prefs,
    now_unix: u64,
    resolved_large_image: Option<&str>,
    resolved_small_image: Option<&str>,
) -> Value {
    let mut act = build_activity_inner(
        snapshot,
        prefs,
        now_unix,
        resolved_large_image,
        resolved_small_image,
    );
    if let Some(obj) = act.as_object_mut() {
        obj.insert("application_id".into(), json!(app_id));
        obj.insert("name".into(), json!("Unabridged"));
        obj.insert("platform".into(), json!("desktop"));
        // Discord Gateway / Headless Sessions use millisecond Unix timestamps.
        if let Some(ts) = obj.get_mut("timestamps").and_then(Value::as_object_mut) {
            if let Some(start) = ts.get("start").and_then(Value::as_u64) {
                ts.insert("start".into(), json!(start * 1000));
            }
            if let Some(end) = ts.get("end").and_then(Value::as_u64) {
                ts.insert("end".into(), json!(end * 1000));
            }
        }
    }
    act
}

fn build_activity_inner(
    snapshot: &Snapshot,
    prefs: &Prefs,
    now_unix: u64,
    large_override: Option<&str>,
    small_override: Option<&str>,
) -> Value {
    let title = discord_text(&snapshot.title, "Audiobook");
    let state = discord_text(&snapshot.line2(), "Unabridged");
    let line3 = discord_text(&snapshot.line3(prefs), "on Unabridged");
    let listening_url = snapshot.listening_url();

    let large_image = large_override.unwrap_or_else(|| {
        snapshot
            .cover_url
            .as_deref()
            .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
            .unwrap_or("unabridged_book_cover")
    });

    let mut assets = json!({
        "large_image": large_image,
        "large_text": line3,
        "large_url": listening_url,
    });

    let small_key = if !snapshot.playing {
        Some("unabridged_paused")
    } else {
        prefs.badge.asset_key()
    };
    if let Some(key) = small_key {
        let final_small = small_override.unwrap_or(key);
        let small_text = if snapshot.playing {
            discord_text(
                &format!("Unabridged · {}", snapshot.remaining_label()),
                "Unabridged",
            )
        } else {
            discord_text(
                &format!("Paused in Unabridged · {}%", snapshot.book_percent()),
                "Paused in Unabridged",
            )
        };
        if let Some(obj) = assets.as_object_mut() {
            obj.insert("small_image".into(), json!(final_small));
            obj.insert("small_text".into(), json!(small_text));
            obj.insert("small_url".into(), json!(UNABRIDGED_URL));
        }
    }

    let mut activity = json!({
        "type": 2,
        "status_display_type": 2,
        "details": title,
        "details_url": listening_url,
        "state": state,
        "assets": assets,
    });

    if snapshot.playing
        && let Some((elapsed, total)) = snapshot.progress_times(prefs.progress)
    {
        let elapsed_secs = elapsed.round() as u64;
        let remaining_secs = (total - elapsed).max(0.0).round() as u64;
        let start = now_unix.saturating_sub(elapsed_secs);
        let end = now_unix.saturating_add(remaining_secs);
        if let Some(obj) = activity.as_object_mut() {
            obj.insert("timestamps".into(), json!({ "start": start, "end": end }));
        }
    }

    let mut buttons = Vec::new();
    match prefs.buttons {
        ButtonStyle::AppOnly => {
            buttons.push(json!({ "label": "Get Unabridged", "url": UNABRIDGED_URL }));
        }
        ButtonStyle::Both => {
            if let Some(audible_url) = &snapshot.audible_url {
                buttons.push(json!({ "label": "View on Audible", "url": audible_url }));
            }
            buttons.push(json!({ "label": "Get Unabridged", "url": UNABRIDGED_URL }));
        }
        ButtonStyle::None => {}
    }
    if !buttons.is_empty()
        && let Some(obj) = activity.as_object_mut()
    {
        obj.insert("buttons".into(), Value::Array(buttons));
    }

    activity
}

/// Tracks what was last sent to Discord so updates only fire on meaningful changes.
#[derive(Default)]
pub struct Published {
    last: Option<SentState>,
    paused_since: Option<SystemTime>,
    last_enabled: bool,
    cleared_stale: bool,
}

struct SentState {
    snapshot: Snapshot,
    prefs: Prefs,
    /// By the clock on the wall, which runs on while the computer sleeps, as
    /// Discord's progress does.
    sent_at: SystemTime,
}

impl Published {
    /// Forces the next `sync_discord` call to resend even if metadata hasn't changed
    /// (used right after OAuth2 sign-in completes). A status the worker may
    /// still be showing is cleared if there turns out to be nothing to send.
    pub fn invalidate(&mut self) {
        self.last = None;
        self.cleared_stale = false;
    }

    /// Shows `snapshot` on Discord, or takes down what is there, when something changed.
    pub fn sync(&mut self, snapshot: Option<&Snapshot>, prefs: &Prefs) {
        if prefs.enabled && resolved_app_id().is_none() {
            set_state(ConnectionState::MissingAppId);
            return;
        }

        let just_enabled = prefs.enabled && !self.last_enabled;
        match self.decide(snapshot, prefs, SystemTime::now()) {
            Action::Noop => {
                if just_enabled {
                    let _ = worker_tx().send(WorkerCommand::Connect);
                }
            }
            Action::Set(pair) => {
                let (snapshot, prefs) = *pair;
                let _ = worker_tx().send(WorkerCommand::SetActivity(Box::new(Listening {
                    snapshot,
                    prefs,
                    at_unix: unix_now(),
                })));
            }
            Action::Clear => {
                let _ = worker_tx().send(WorkerCommand::ClearActivity);
            }
            Action::Disable => {
                let _ = worker_tx().send(WorkerCommand::Disconnect(None));
            }
        }
    }

    fn decide(&mut self, snapshot: Option<&Snapshot>, prefs: &Prefs, now: SystemTime) -> Action {
        let since = |then: SystemTime| now.duration_since(then).unwrap_or_default();
        if !prefs.enabled {
            self.paused_since = None;
            let was_enabled = std::mem::replace(&mut self.last_enabled, false);
            let stale = !std::mem::replace(&mut self.cleared_stale, true);
            if self.last.take().is_some() || was_enabled || stale {
                return Action::Disable;
            }
            return Action::Noop;
        }
        self.last_enabled = true;

        let Some(snapshot) = snapshot.filter(|s| !prefs.is_book_hidden(&s.id)) else {
            self.paused_since = None;
            let stale = !std::mem::replace(&mut self.cleared_stale, true);
            return if self.last.take().is_some() || stale {
                Action::Clear
            } else {
                Action::Noop
            };
        };

        if !snapshot.playing {
            if prefs.hide_when_paused {
                // Never publish a paused activity (Discord renders an inaccurate
                // green elapsed timer whenever `timestamps` are omitted).
                if self.last.is_none() {
                    let stale = !std::mem::replace(&mut self.cleared_stale, true);
                    return if stale { Action::Clear } else { Action::Noop };
                }
                let paused = *self.paused_since.get_or_insert(now);
                return if since(paused) >= PAUSE_GRACE {
                    self.last = None;
                    self.cleared_stale = true;
                    Action::Clear
                } else {
                    Action::Noop
                };
            }
            self.paused_since = None;
        } else {
            self.paused_since = None;
        }
        self.cleared_stale = true;

        if let Some(prev) = &self.last
            && prev.prefs == *prefs
            && prev.snapshot.same_metadata(snapshot)
        {
            if !snapshot.playing {
                return Action::Noop;
            }
            let elapsed = since(prev.sent_at).as_secs_f64();
            let prev_pos = prev
                .snapshot
                .progress_times(prefs.progress)
                .map(|(e, _)| e + elapsed);
            let next_pos = snapshot.progress_times(prefs.progress).map(|(e, _)| e);
            let drifted = match (prev_pos, next_pos) {
                (Some(a), Some(b)) => (a - b).abs() > SEEK_TOLERANCE,
                (None, None) => false,
                _ => true,
            };
            if !drifted {
                return Action::Noop;
            }
        }

        self.last = Some(SentState {
            snapshot: snapshot.clone(),
            prefs: prefs.clone(),
            sent_at: now,
        });
        Action::Set(Box::new((snapshot.clone(), prefs.clone())))
    }
}

enum Action {
    Noop,
    Set(Box<(Snapshot, Prefs)>),
    Clear,
    Disable,
}

/// What to show, and when it was true: every send of it, however late, counts
/// progress from that moment.
struct Listening {
    snapshot: Snapshot,
    prefs: Prefs,
    at_unix: u64,
}

enum WorkerCommand {
    Connect,
    SetActivity(Box<Listening>),
    ClearActivity,
    Disconnect(Option<mpsc::Sender<()>>),
    AuthUpdated(Option<AuthTokens>),
}

static WORKER: OnceLock<mpsc::Sender<WorkerCommand>> = OnceLock::new();

/// Where the worker reaches Discord, and how patient it is.
struct Link {
    api: String,
    retry: Duration,
    tick: Duration,
    desktop: Box<dyn Fn() -> io::Result<IpcStream> + Send>,
}

impl Link {
    fn discord() -> Self {
        Self {
            api: DISCORD_API.into(),
            retry: CLOUD_RETRY_BACKOFF,
            tick: Duration::from_secs(15),
            desktop: Box::new(IpcStream::connect),
        }
    }
}

fn worker_tx() -> &'static mpsc::Sender<WorkerCommand> {
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<WorkerCommand>();
        let _ = std::thread::Builder::new()
            .name("discord-rpc".into())
            .spawn(move || {
                if FOLDER.get().is_none() {
                    // Tests, of this or of an app, must not publish to the Discord on this computer.
                    rx.into_iter().for_each(drop);
                } else {
                    run_worker(rx, Link::discord());
                }
            });
        tx
    })
}

/// Clears any published Discord presence immediately (used on app exit),
/// waiting briefly for the worker to finish clearing cloud/IPC state.
pub fn shutdown() {
    if let Some(tx) = WORKER.get() {
        let (done_tx, done_rx) = mpsc::channel();
        if tx.send(WorkerCommand::Disconnect(Some(done_tx))).is_ok() {
            let _ = done_rx.recv_timeout(SHUTDOWN_WAIT);
        }
    }
    set_state(ConnectionState::Off);
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// OAuth2 PKCE flow (zero backend server, zero client secret)
// ---------------------------------------------------------------------------

fn base64url_nopad(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        }
    }
    out
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    #[cfg(unix)]
    {
        if let Ok(mut f) = std::fs::File::open("/dev/urandom")
            && f.read_exact(&mut buf).is_ok()
        {
            return buf;
        }
    }
    #[cfg(not(unix))]
    {
        use ring::rand::SecureRandom as _;
        if ring::rand::SystemRandom::new().fill(&mut buf).is_ok() {
            return buf;
        }
    }
    // Last-resort fallback only if the OS CSPRNG itself fails.
    let mut seed = Sha256::new();
    seed.update(unix_now().to_le_bytes());
    seed.update(std::process::id().to_le_bytes());
    let mut counter: u64 = 0;
    let mut offset = 0;
    while offset < len {
        let mut h = seed.clone();
        h.update(counter.to_le_bytes());
        let digest = h.finalize();
        let take = (len - offset).min(digest.len());
        buf[offset..offset + take].copy_from_slice(&digest[..take]);
        offset += take;
        counter += 1;
    }
    buf
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn encode_query_capped(input: &str, max_bytes: usize) -> String {
    let mut out = String::with_capacity(max_bytes.min(input.len() * 2));
    for ch in input.chars() {
        let mut piece = String::new();
        if ch == ' ' {
            piece.push('+');
        } else if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            piece.push(ch);
        } else {
            let mut buf = [0u8; 4];
            for byte in ch.encode_utf8(&mut buf).as_bytes() {
                piece.push_str(&format!("%{byte:02X}"));
            }
        }
        if out.len() + piece.len() > max_bytes {
            break;
        }
        out.push_str(&piece);
    }
    out.trim_end_matches('+').to_owned()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex_str, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Reads what the browser was sent back with.
fn read_callback(stream: &mut std::net::TcpStream) -> HashMap<String, String> {
    // Outside Linux it is non-blocking like the listener, and reading before the
    // browser has written would find nothing.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).unwrap_or(0);
    let request = String::from_utf8_lossy(&buf[..n]);
    parse_callback_query(request.lines().next().unwrap_or(""))
}

fn parse_callback_query(request_line: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(path) = request_line.split_whitespace().nth(1) else {
        return map;
    };
    let Some((_, query)) = path.split_once('?') else {
        return map;
    };
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k), percent_decode(v));
        }
    }
    map
}

/// The page of a sign-in still waiting for the browser.
static PENDING_LOGIN: Mutex<Option<String>> = Mutex::new(None);

/// The page of a sign-in still waiting for the browser, to show again when it was closed.
pub fn pending_login() -> Option<String> {
    PENDING_LOGIN.lock().ok().and_then(|url| url.clone())
}

fn set_pending_login(url: Option<String>) {
    if let Ok(mut pending) = PENDING_LOGIN.lock() {
        *pending = url;
    }
}

/// A sign-in under way in the browser.
pub struct Login {
    /// Discord's page to open.
    pub page: String,
    /// Hears once the person approved. It ends without a word when they didn't.
    pub approved: mpsc::Receiver<()>,
    /// Hears how it ended.
    pub done: mpsc::Receiver<Result<AuthTokens, String>>,
}

/// Starts a one-shot localhost OAuth2 PKCE listener for a sign-in in the person's browser.
pub fn start_pkce_login() -> anyhow::Result<Login> {
    let app_id = resolved_app_id().ok_or_else(|| anyhow::anyhow!("Discord App ID not set"))?;
    let listener = TcpListener::bind(("127.0.0.1", OAUTH_PORT))
        .map_err(|e| anyhow::anyhow!("Could not open local callback port {OAUTH_PORT}: {e}"))?;
    listener.set_nonblocking(true)?;

    let verifier = base64url_nopad(&random_bytes(32));
    let challenge = base64url_nopad(&Sha256::digest(verifier.as_bytes()));
    let expected_state = hex::encode(random_bytes(16));

    let authorize_url = format!(
        "https://discord.com/oauth2/authorize?client_id={}&response_type=code&scope={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state={}",
        percent_encode(&app_id),
        percent_encode(OAUTH_SCOPE),
        percent_encode(OAUTH_REDIRECT_URI),
        percent_encode(&challenge),
        percent_encode(&expected_state),
    );

    let (tx, done) = mpsc::channel();
    let (approve, approved) = mpsc::channel();
    set_last_error(None);
    set_state(ConnectionState::SigningIn);
    set_pending_login(Some(authorize_url.clone()));

    std::thread::Builder::new()
        .name("discord-oauth".into())
        .spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(300);
            let code = loop {
                if Instant::now() >= deadline {
                    break Err("Discord sign-in timed out. Try again.".to_owned());
                }
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let params = read_callback(&mut stream);

                        // Any page can call this address, so nothing counts without the state.
                        if params.get("state").map(String::as_str) != Some(expected_state.as_str())
                        {
                            let _ = write!(
                                stream,
                                "HTTP/1.1 400 Bad Request\r\nContent-Length: 13\r\nConnection: close\r\n\r\nInvalid state"
                            );
                            continue;
                        }

                        if let Some(err) = params.get("error") {
                            let desc = params
                                .get("error_description")
                                .map(String::as_str)
                                .unwrap_or(err.as_str());
                            let heading = if err == "access_denied" {
                                "Discord sign-in cancelled".to_owned()
                            } else {
                                format!("Discord sign-in failed ({err})")
                            };
                            let html = format!(
                                "<!doctype html><html><body style=\"font-family:-apple-system,sans-serif;padding:48px;text-align:center;color:#241E2B;\"><h2>{}</h2><p>{}</p><p>You can close this tab and return to Unabridged.</p></body></html>",
                                escape_html(&heading),
                                escape_html(desc)
                            );
                            let _ = write!(
                                stream,
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                html.len(),
                                html
                            );
                            break Err(format!("Discord sign-in failed ({err}): {desc}"));
                        }

                        let Some(code) = params.get("code") else {
                            continue;
                        };

                        let html = "<!doctype html><html><body style=\"font-family:-apple-system,sans-serif;padding:48px;text-align:center;background:#FAF8FB;color:#241E2B;\"><h2>Connected to Discord</h2><p>You can close this tab and return to Unabridged.</p></body></html>";
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            html.len(),
                            html
                        );
                        let _ = stream.flush();

                        break Ok(code.clone());
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(120));
                    }
                    Err(e) => break Err(format!("Local callback error: {e}")),
                }
            };

            drop(listener);
            set_pending_login(None);
            let result = code.and_then(|code| {
                let _ = approve.send(());
                exchange_pkce_code(DISCORD_API, &app_id, &code, &verifier, EXCHANGE_PATIENCE)
            });
            match &result {
                Ok(tokens) => {
                    let _ = save_auth(tokens);
                    set_connected_user(Some(tokens.username.clone()));
                    set_last_error(None);
                    set_state(ConnectionState::ConnectedOAuth);
                    let _ = worker_tx().send(WorkerCommand::AuthUpdated(Some(tokens.clone())));
                }
                Err(err) => {
                    set_last_error(Some(err.clone()));
                    if connected_username().is_some() {
                        set_state(ConnectionState::ConnectedOAuth);
                    } else {
                        set_state(ConnectionState::WaitingForDiscord);
                    }
                }
            }
            let _ = tx.send(result);
        })?;

    Ok(Login {
        page: authorize_url,
        approved,
        done,
    })
}

fn discord_http_client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(5))
        .user_agent(concat!("Unabridged/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

/// Turns the person's approval into a login. A phone gives an app no connection
/// until it is back on the screen, so this keeps trying for as long as `patience`.
fn exchange_pkce_code(
    api: &str,
    app_id: &str,
    code: &str,
    verifier: &str,
    patience: Duration,
) -> Result<AuthTokens, String> {
    let deadline = Instant::now() + patience;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async {
        let client = discord_http_client().map_err(|e| e.to_string())?;
        let resp = loop {
            let sent = client
                .post(format!("{api}/oauth2/token"))
                .form(&[
                    ("client_id", app_id),
                    ("grant_type", "authorization_code"),
                    ("code", code),
                    ("redirect_uri", OAUTH_REDIRECT_URI),
                    ("code_verifier", verifier),
                ])
                .send()
                .await;
            match sent {
                Ok(resp) => break resp,
                // The code works once, so only a request that never left is sent again.
                Err(e) if e.is_connect() && Instant::now() < deadline => {
                    tokio::time::sleep(EXCHANGE_RETRY).await;
                }
                Err(_) => {
                    return Err(
                        "Couldn’t reach Discord. Check your connection and connect again.".into(),
                    );
                }
            }
        };

        let status = resp.status();
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid Discord token response: {e}"))?;
        if !status.is_success() {
            let desc = body["error_description"]
                .as_str()
                .or_else(|| body["error"].as_str())
                .unwrap_or("token exchange failed");
            return Err(format!("Discord OAuth failed ({status}): {desc}"));
        }

        let access_token = body["access_token"]
            .as_str()
            .ok_or_else(|| "Missing access_token from Discord".to_owned())?
            .to_owned();
        let refresh_token = body["refresh_token"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let expires_in = body["expires_in"].as_u64().unwrap_or(604_800);
        let username = fetch_username(&client, api, &access_token)
            .await
            .unwrap_or_else(|| "Discord user".to_owned());

        Ok(AuthTokens {
            access_token,
            refresh_token,
            expires_at: unix_now().saturating_add(expires_in),
            username,
        })
    })
}

/// Why a login couldn't be renewed.
enum RefreshError {
    /// Discord no longer accepts it; only signing in again helps.
    Rejected(String),
    /// Offline, or Discord is having trouble. Worth another try.
    Unreachable,
}

async fn refresh_oauth_token(
    client: &reqwest::Client,
    api: &str,
    app_id: &str,
    tokens: &AuthTokens,
) -> Result<AuthTokens, RefreshError> {
    if tokens.refresh_token.is_empty() {
        return Err(RefreshError::Rejected("Missing refresh token".into()));
    }
    let resp = client
        .post(format!("{api}/oauth2/token"))
        .form(&[
            ("client_id", app_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", tokens.refresh_token.as_str()),
        ])
        .send()
        .await
        .map_err(|_| RefreshError::Unreachable)?;
    let status = resp.status();
    if matches!(status.as_u16(), 400 | 401) {
        return Err(RefreshError::Rejected(format!(
            "Discord token refresh rejected ({status})"
        )));
    }
    if !status.is_success() {
        return Err(RefreshError::Unreachable);
    }
    let body: Value = resp.json().await.map_err(|_| RefreshError::Unreachable)?;
    let access_token = body["access_token"]
        .as_str()
        .ok_or(RefreshError::Unreachable)?
        .to_owned();
    let refresh_token = body["refresh_token"]
        .as_str()
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| tokens.refresh_token.clone());
    let expires_in = body["expires_in"].as_u64().unwrap_or(604_800);
    let refreshed = AuthTokens {
        access_token,
        refresh_token,
        expires_at: unix_now().saturating_add(expires_in),
        username: tokens.username.clone(),
    };
    Ok(refreshed)
}

async fn fetch_username(client: &reqwest::Client, api: &str, access_token: &str) -> Option<String> {
    let resp = client
        .get(format!("{api}/users/@me"))
        .bearer_auth(access_token)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: Value = resp.json().await.ok()?;
    body["global_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| body["username"].as_str())
        .map(ToOwned::to_owned)
}

/// Signs out of the stored Discord OAuth2 account.
pub fn disconnect_oauth() {
    delete_auth();
    set_connected_user(None);
    set_last_error(None);
    let _ = worker_tx().send(WorkerCommand::AuthUpdated(None));
}

// ---------------------------------------------------------------------------
// Background Dual-Transport Worker (PKCE Cloud Headless + Local IPC Fallback)
// ---------------------------------------------------------------------------

struct CloudState {
    api: String,
    rt: tokio::runtime::Runtime,
    http: reqwest::Client,
    tokens: Option<AuthTokens>,
    headless_token: Option<String>,
    /// Signed out here, but Discord hasn't confirmed it: the login is only kept
    /// to clear the status and to revoke itself.
    signing_out: bool,
    last_push: Option<Instant>,
    app_assets: HashMap<String, String>,
    app_assets_loaded: bool,
    external_assets: HashMap<String, String>,
    public_covers: HashMap<(String, String), Option<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PushOutcome {
    Ok,
    TransientError,
    AuthError,
}

impl CloudState {
    fn new(api: String) -> Option<Self> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        let http = discord_http_client().ok()?;
        let tokens = load_auth();
        if let Some(t) = &tokens {
            set_connected_user(Some(t.username.clone()));
        }
        Some(Self {
            api,
            rt,
            http,
            tokens,
            headless_token: load_headless_token(),
            signing_out: false,
            last_push: None,
            app_assets: HashMap::new(),
            app_assets_loaded: false,
            external_assets: HashMap::new(),
            public_covers: HashMap::new(),
        })
    }

    fn has_auth(&self) -> bool {
        self.tokens.is_some()
    }

    fn ensure_fresh_token(&mut self, app_id: &str) -> Result<String, RefreshError> {
        let Some(tokens) = self.tokens.clone() else {
            return Err(RefreshError::Rejected("Not signed in".into()));
        };
        if unix_now() + 120 < tokens.expires_at {
            return Ok(tokens.access_token);
        }
        self.renew_token(app_id)
    }

    /// Swaps the login for a new one, whatever its expiry says.
    fn renew_token(&mut self, app_id: &str) -> Result<String, RefreshError> {
        let Some(tokens) = self.tokens.clone() else {
            return Err(RefreshError::Rejected("Not signed in".into()));
        };
        let refreshed = self
            .rt
            .block_on(refresh_oauth_token(&self.http, &self.api, app_id, &tokens))?;
        // A login being signed out of must not come back at the next launch.
        if !self.signing_out {
            let _ = save_auth(&refreshed);
        }
        let access = refreshed.access_token.clone();
        self.tokens = Some(refreshed);
        Ok(access)
    }

    fn load_app_assets_if_needed(&mut self, app_id: &str) {
        if self.app_assets_loaded {
            return;
        }
        let url = format!("{}/oauth2/applications/{app_id}/assets", self.api);
        let fetched = self.rt.block_on(async {
            let resp = self.http.get(&url).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            resp.json::<Vec<Value>>().await.ok()
        });
        if let Some(items) = fetched {
            for item in items {
                if let (Some(name), Some(id)) = (item["name"].as_str(), item["id"].as_str()) {
                    self.app_assets.insert(name.to_owned(), id.to_owned());
                }
            }
            self.app_assets_loaded = true;
        }
    }

    fn resolve_external_cover(
        &mut self,
        app_id: &str,
        access_token: &str,
        url: &str,
    ) -> Option<String> {
        if let Some(cached) = self.external_assets.get(url) {
            return Some(cached.clone());
        }
        let endpoint = format!("{}/applications/{app_id}/external-assets", self.api);
        let resolved = self.rt.block_on(async {
            let resp = self
                .http
                .post(&endpoint)
                .bearer_auth(access_token)
                .json(&json!({ "urls": [url] }))
                .send()
                .await
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let list: Vec<Value> = resp.json().await.ok()?;
            let path = list.first()?.get("external_asset_path")?.as_str()?;
            Some(if path.starts_with("mp:") {
                path.to_owned()
            } else {
                format!("mp:{path}")
            })
        });
        if let Some(path) = &resolved {
            self.external_assets.insert(url.to_owned(), path.clone());
        }
        resolved
    }

    fn resolve_public_cover(&mut self, title: &str, author: &str) -> Option<String> {
        let title_trimmed = title.trim();
        let author_trimmed = author.trim();
        if title_trimmed.is_empty() {
            return None;
        }
        let cache_key = (
            title_trimmed.to_ascii_lowercase(),
            author_trimmed.to_ascii_lowercase(),
        );
        if let Some(cached) = self.public_covers.get(&cache_key) {
            return cached.clone();
        }

        let query = if author_trimmed.is_empty() {
            title_trimmed.to_owned()
        } else {
            format!("{title_trimmed} {author_trimmed}")
        };
        let itunes_url = format!(
            "https://itunes.apple.com/search?media=audiobook&limit=3&term={}",
            percent_encode(&query)
        );

        let found = self.rt.block_on(async {
            if let Ok(resp) = self
                .http
                .get(&itunes_url)
                .timeout(Duration::from_secs(5))
                .send()
                .await
                && resp.status().is_success()
                && let Ok(body) = resp.json::<Value>().await
                && let Some(cover) = extract_itunes_cover(&body, title_trimmed)
            {
                return Some(cover);
            }

            let mut ol_url = format!(
                "https://openlibrary.org/search.json?limit=5&fields=title,cover_i&title={}",
                percent_encode(title_trimmed)
            );
            if !author_trimmed.is_empty() {
                ol_url.push_str("&author=");
                ol_url.push_str(&percent_encode(author_trimmed));
            }
            if let Ok(resp) = self
                .http
                .get(&ol_url)
                .timeout(Duration::from_secs(5))
                .send()
                .await
                && resp.status().is_success()
                && let Ok(body) = resp.json::<Value>().await
                && let Some(cover_i) = extract_open_library_cover(&body, title_trimmed)
            {
                return Some(format!(
                    "https://covers.openlibrary.org/b/id/{cover_i}-L.jpg"
                ));
            }
            None
        });

        self.public_covers.insert(cache_key, found.clone());
        found
    }

    fn send_headless_post(
        &self,
        access_token: &str,
        payload: &Value,
    ) -> Result<Option<String>, (u16, String)> {
        self.rt.block_on(async {
            let resp = self
                .http
                .post(format!("{}/users/@me/headless-sessions", self.api))
                .bearer_auth(access_token)
                .json(payload)
                .send()
                .await
                .map_err(|_| (0u16, UNREACHABLE.to_owned()))?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if status.is_success() {
                let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                Ok(parsed["token"].as_str().map(ToOwned::to_owned))
            } else {
                Err((status.as_u16(), format!("Discord API {status}: {text}")))
            }
        })
    }

    fn push_activity(&mut self, app_id: &str, listening: &Listening) -> PushOutcome {
        let Listening {
            snapshot,
            prefs,
            at_unix,
        } = listening;
        let mut access_token = match self.ensure_fresh_token(app_id) {
            Ok(token) => token,
            Err(RefreshError::Unreachable) => {
                set_last_error(Some(UNREACHABLE.into()));
                return PushOutcome::TransientError;
            }
            Err(RefreshError::Rejected(err)) => {
                set_last_error(Some(err));
                set_state(ConnectionState::AuthError);
                return PushOutcome::AuthError;
            }
        };

        self.load_app_assets_if_needed(app_id);

        let effective_cover_url = snapshot
            .cover_url
            .as_deref()
            .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
            .map(ToOwned::to_owned)
            .or_else(|| self.resolve_public_cover(&snapshot.title, &snapshot.author));

        let large_resolved = effective_cover_url
            .as_deref()
            .map(|url| {
                self.resolve_external_cover(app_id, &access_token, url)
                    .unwrap_or_else(|| url.to_owned())
            })
            .or_else(|| self.app_assets.get("unabridged_book_cover").cloned());

        let small_key = if !snapshot.playing {
            Some("unabridged_paused")
        } else {
            prefs.badge.asset_key()
        };
        let small_resolved = small_key.and_then(|k| self.app_assets.get(k).cloned());

        let activity = build_headless_activity(
            app_id,
            snapshot,
            prefs,
            *at_unix,
            large_resolved.as_deref(),
            small_resolved.as_deref(),
        );

        let mut payload = json!({ "activities": [activity] });
        if let Some(tok) = &self.headless_token
            && let Some(obj) = payload.as_object_mut()
        {
            obj.insert("token".into(), json!(tok));
        }

        let mut res = self.send_headless_post(&access_token, &payload);
        // On 401, try a single OAuth2 token refresh before asking the user to reconnect.
        if let Err((401, _)) = &res {
            match self.renew_token(app_id) {
                Ok(renewed) => {
                    access_token = renewed;
                    res = self.send_headless_post(&access_token, &payload);
                }
                Err(RefreshError::Unreachable) => res = Err((0, UNREACHABLE.into())),
                Err(RefreshError::Rejected(_)) => {}
            }
        }

        match res {
            Ok(new_token) => {
                if let Some(tok) = new_token {
                    save_headless_token(Some(&tok));
                    self.headless_token = Some(tok);
                }
                self.last_push = Some(Instant::now());
                set_last_error(None);
                set_state(ConnectionState::ConnectedOAuth);
                PushOutcome::Ok
            }
            Err((status, msg)) => {
                set_last_error(Some(msg));
                if status == 401 || status == 403 {
                    self.forget_session();
                    set_state(ConnectionState::AuthError);
                    PushOutcome::AuthError
                } else {
                    // The session has expired; the next try starts a new one.
                    if status == 404 {
                        self.forget_session();
                    }
                    PushOutcome::TransientError
                }
            }
        }
    }

    fn forget_session(&mut self) {
        self.headless_token = None;
        save_headless_token(None);
        self.last_push = None;
    }

    /// Takes the published status off the user's profile. Returns false if
    /// Discord hasn't confirmed it, so it may still be showing.
    fn delete_session(&mut self, app_id: &str, timeout: Duration) -> bool {
        let Some(token) = self.headless_token.clone() else {
            return true;
        };
        let mut login = self.ensure_fresh_token(app_id);
        let mut renewed = false;
        loop {
            let access_token = match login {
                Ok(access_token) => access_token,
                Err(RefreshError::Unreachable) => return false,
                // Without a login it can't be removed; Discord drops it within 20 minutes.
                Err(RefreshError::Rejected(_)) => break,
            };
            let status = self.rt.block_on(async {
                self.http
                    .post(format!("{}/users/@me/headless-sessions/delete", self.api))
                    .timeout(timeout)
                    .bearer_auth(&access_token)
                    .json(&json!({ "token": token }))
                    .send()
                    .await
                    .map(|response| response.status())
            });
            match status {
                Ok(status) if status.as_u16() == 401 && !renewed => {
                    renewed = true;
                    login = self.renew_token(app_id);
                }
                Ok(status) if settled(status) => break,
                _ => return false,
            }
        }
        self.forget_session();
        true
    }

    /// Clears the status, takes Unabridged off the user's authorised apps and
    /// drops the login. Returns false if Discord has yet to hear of it.
    fn sign_out(&mut self, app_id: &str) -> bool {
        self.signing_out = true;
        delete_auth();
        if !self.delete_session(app_id, CLEAR_TIMEOUT) || !self.revoke_login(app_id) {
            return false;
        }
        self.drop_login();
        true
    }

    fn drop_login(&mut self) {
        self.forget_session();
        self.tokens = None;
        self.signing_out = false;
        delete_auth();
    }

    fn revoke_login(&mut self, app_id: &str) -> bool {
        let Some(tokens) = &self.tokens else {
            return true;
        };
        let status = self.rt.block_on(async {
            self.http
                .post(format!("{}/oauth2/token/revoke", self.api))
                .timeout(CLEAR_TIMEOUT)
                .form(&[
                    ("client_id", app_id),
                    ("token", tokens.refresh_token.as_str()),
                    ("token_type_hint", "refresh_token"),
                ])
                .send()
                .await
                .map(|response| response.status())
        });
        status.is_ok_and(settled)
    }
}

/// Whether asking again would change nothing: it worked, or Discord refused it
/// for good.
fn settled(status: reqwest::StatusCode) -> bool {
    status.is_success()
        || (status.is_client_error() && status != reqwest::StatusCode::TOO_MANY_REQUESTS)
}

// ---------------------------------------------------------------------------
// Local Discord IPC wire protocol (macOS / Linux Unix sockets, Windows pipes)
// ---------------------------------------------------------------------------

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;

fn encode_frame(opcode: u32, payload: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(8 + payload.len());
    buf.extend_from_slice(&opcode.to_le_bytes());
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(payload);
    buf
}

fn read_frame(stream: &mut IpcStream) -> io::Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 8];
    stream.read_exact(&mut header)?;
    let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > 1_048_576 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Discord IPC frame too large",
        ));
    }
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body)?;
    Ok((opcode, body))
}

fn send_json(stream: &mut IpcStream, opcode: u32, value: &Value) -> io::Result<()> {
    let bytes =
        serde_json::to_vec(value).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    stream.write_all(&encode_frame(opcode, &bytes))?;
    stream.flush()
}

/// Sharing again after signing out must not go through the old login.
fn abandon_sign_out(cloud: &mut Option<CloudState>) {
    if let Some(cloud) = cloud.as_mut().filter(|cloud| cloud.signing_out) {
        cloud.drop_login();
        set_last_error(None);
    }
}

fn run_worker(rx: mpsc::Receiver<WorkerCommand>, link: Link) {
    let mut ipc_conn: Option<IpcStream> = None;
    let mut cloud = CloudState::new(link.api.clone());
    let mut current: Option<Listening> = None;
    let mut dirty = false;
    let mut clear_pending = false;
    let mut enabled = false;
    let mut last_ipc_attempt: Option<Instant> = None;
    let mut cloud_retry_after: Option<Instant> = None;
    let mut cloud_auth_failed = false;
    let mut nonce: u64 = 1;

    loop {
        let using_cloud = cloud.as_ref().is_some_and(CloudState::has_auth);
        let timeout = if enabled && !using_cloud && ipc_conn.is_none() {
            Duration::from_secs(2).min(link.tick)
        } else {
            link.tick
        };
        match rx.recv_timeout(timeout) {
            Ok(cmd) => match cmd {
                WorkerCommand::Connect => {
                    enabled = true;
                    abandon_sign_out(&mut cloud);
                }
                WorkerCommand::SetActivity(pair) => {
                    enabled = true;
                    abandon_sign_out(&mut cloud);
                    current = Some(*pair);
                    dirty = true;
                    clear_pending = false;
                }
                WorkerCommand::ClearActivity => {
                    enabled = true;
                    current = None;
                    dirty = false;
                    clear_pending = true;
                    cloud_retry_after = None;
                }
                WorkerCommand::AuthUpdated(new_tokens) => {
                    cloud_retry_after = None;
                    cloud_auth_failed = false;
                    let app_id = resolved_app_id();
                    let Some(new_tokens) = new_tokens else {
                        // Signing out stops sharing too. Without this, the book
                        // would go to Discord Desktop before the command that
                        // turns sharing off arrives.
                        enabled = false;
                        current = None;
                        dirty = false;
                        if let Some(c) = cloud.as_mut()
                            && let Some(app_id) = app_id
                        {
                            clear_pending = !c.sign_out(&app_id);
                            if clear_pending {
                                cloud_retry_after = Some(Instant::now() + link.retry);
                                set_last_error(Some(CLEAR_FAILED.into()));
                            }
                        }
                        continue;
                    };
                    if let Some(c) = cloud.as_mut() {
                        if let Some(app_id) = app_id {
                            c.delete_session(&app_id, CLEAR_TIMEOUT);
                        }
                        c.drop_login();
                        // A renewal that finished meanwhile has written the old login back.
                        let _ = save_auth(&new_tokens);
                        c.tokens = Some(new_tokens);
                        if c.has_auth() {
                            // Close local IPC when switching to cloud OAuth so there's no duplicate presence.
                            if let Some(mut stream) = ipc_conn.take() {
                                let _ = send_set_activity(&mut stream, None, &mut nonce);
                                let _ = send_json(&mut stream, OP_CLOSE, &json!({}));
                            }
                            if enabled {
                                set_state(ConnectionState::ConnectedOAuth);
                                dirty = current.is_some();
                            }
                        }
                    }
                }
                WorkerCommand::Disconnect(done) => {
                    enabled = false;
                    current = None;
                    dirty = false;
                    cloud_auth_failed = false;
                    // A sign-out still being retried keeps its own wait and message.
                    let signing_out = cloud.as_ref().is_some_and(|c| c.signing_out);
                    if !signing_out {
                        cloud_retry_after = None;
                        set_last_error(None);
                    }
                    clear_pending = signing_out
                        || cloud
                            .as_ref()
                            .is_some_and(|c| c.has_auth() && c.headless_token.is_some());
                    if let Some(mut stream) = ipc_conn.take() {
                        let _ = send_set_activity(&mut stream, None, &mut nonce);
                        let _ = send_json(&mut stream, OP_CLOSE, &json!({}));
                    }
                    set_state(ConnectionState::Off);
                    if let Some(tx) = done {
                        if let Some(c) = cloud.as_mut()
                            && let Some(app_id) = resolved_app_id()
                        {
                            c.delete_session(&app_id, QUIT_CLEAR_TIMEOUT);
                        }
                        let _ = tx.send(());
                        continue;
                    }
                }
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Discord Desktop may have been closed and reopened, which only
                // shows on a write: send the same status again to find out.
                if ipc_conn.is_some() {
                    dirty |= current.is_some();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(c) = cloud.as_mut()
                    && let Some(app_id) = resolved_app_id()
                {
                    c.delete_session(&app_id, QUIT_CLEAR_TIMEOUT);
                }
                if let Some(mut stream) = ipc_conn.take() {
                    let _ = send_set_activity(&mut stream, None, &mut nonce);
                    let _ = send_json(&mut stream, OP_CLOSE, &json!({}));
                }
                set_state(ConnectionState::Off);
                break;
            }
        }

        // Hiding a book, pausing or turning sharing off must reach Discord, so
        // keep at it until it does, even once sharing is off.
        if clear_pending
            && cloud_retry_after.is_none_or(|at| Instant::now() >= at)
            && let Some(c) = cloud.as_mut().filter(|c| c.has_auth())
            && let Some(app_id) = resolved_app_id()
        {
            let cleared = if c.signing_out {
                c.sign_out(&app_id)
            } else {
                c.delete_session(&app_id, CLEAR_TIMEOUT)
            };
            if cleared {
                clear_pending = false;
                cloud_retry_after = None;
                set_last_error(None);
            } else {
                cloud_retry_after = Some(Instant::now() + link.retry);
                set_last_error(Some(CLEAR_FAILED.into()));
            }
        }

        if !enabled {
            continue;
        }

        let Some(app_id) = resolved_app_id() else {
            set_state(ConnectionState::MissingAppId);
            continue;
        };

        // 1. Primary path: OAuth2 PKCE Cloud Headless Sessions (works on Discord Web, Mobile & Desktop).
        if let Some(c) = cloud.as_mut().filter(|c| c.has_auth()) {
            if !cloud_auth_failed && let Some(listening) = &current {
                let needs_keepalive = c
                    .last_push
                    .is_none_or(|prev| prev.elapsed() >= HEADLESS_KEEPALIVE);
                let backoff_elapsed = cloud_retry_after.is_none_or(|at| Instant::now() >= at);
                if (dirty || needs_keepalive) && backoff_elapsed {
                    match c.push_activity(&app_id, listening) {
                        PushOutcome::Ok => {
                            dirty = false;
                            cloud_retry_after = None;
                        }
                        PushOutcome::TransientError => {
                            cloud_retry_after = Some(Instant::now() + link.retry);
                        }
                        PushOutcome::AuthError => {
                            dirty = false;
                            cloud_auth_failed = true;
                            cloud_retry_after = None;
                        }
                    }
                }
            } else if !cloud_auth_failed
                && connection_state() != ConnectionState::SigningIn
                && connection_state() != ConnectionState::AuthError
            {
                set_state(ConnectionState::ConnectedOAuth);
            }
            continue;
        }

        // 2. Automatic fallback: Local Discord Desktop IPC socket.
        if ipc_conn.is_none() {
            let due =
                last_ipc_attempt.is_none_or(|prev| prev.elapsed() >= RECONNECT_BACKOFF || dirty);
            if due {
                last_ipc_attempt = Some(Instant::now());
                match (link.desktop)().and_then(|stream| handshake(stream, &app_id)) {
                    Ok(stream) => {
                        ipc_conn = Some(stream);
                        set_state(ConnectionState::ConnectedIpc);
                    }
                    Err(_) => {
                        if connection_state() != ConnectionState::SigningIn {
                            set_state(ConnectionState::WaitingForDiscord);
                        }
                    }
                }
            }
        }

        if let Some(stream) = ipc_conn.as_mut() {
            if clear_pending {
                if send_set_activity(stream, None, &mut nonce).is_ok() {
                    clear_pending = false;
                } else {
                    ipc_conn = None;
                    set_state(ConnectionState::WaitingForDiscord);
                }
            } else if dirty && let Some(listening) = &current {
                let mut enriched = listening.snapshot.clone();
                if enriched.cover_url.is_none()
                    && let Some(c) = cloud.as_mut()
                {
                    enriched.cover_url = c.resolve_public_cover(&enriched.title, &enriched.author);
                }
                let activity = build_activity(&enriched, &listening.prefs, listening.at_unix);
                if send_set_activity(stream, Some(&activity), &mut nonce).is_ok() {
                    dirty = false;
                } else {
                    ipc_conn = None;
                    set_state(ConnectionState::WaitingForDiscord);
                }
            }
        }
    }
}

fn extract_open_library_cover(body: &Value, expected_title: &str) -> Option<u64> {
    let words = title_words(expected_title);
    body["docs"].as_array()?.iter().find_map(|doc| {
        same_title(&words, doc["title"].as_str()?)
            .then(|| doc["cover_i"].as_u64())
            .flatten()
    })
}

fn extract_itunes_cover(body: &Value, expected_title: &str) -> Option<String> {
    let words = title_words(expected_title);
    let pick = body["results"].as_array()?.iter().find(|item| {
        item["collectionName"]
            .as_str()
            .is_some_and(|name| same_title(&words, name))
    })?;

    let raw = pick["artworkUrl100"]
        .as_str()
        .or_else(|| pick["artworkUrl60"].as_str())?;
    Some(
        raw.replace("100x100bb", "600x600bb")
            .replace("60x60bb", "600x600bb"),
    )
}

fn handshake(mut stream: IpcStream, app_id: &str) -> io::Result<IpcStream> {
    send_json(
        &mut stream,
        OP_HANDSHAKE,
        &json!({ "v": 1, "client_id": app_id }),
    )?;
    let (opcode, _body) = read_frame(&mut stream)?;
    if opcode == OP_CLOSE {
        return Err(io::Error::new(
            io::ErrorKind::ConnectionReset,
            "Discord closed IPC handshake",
        ));
    }
    Ok(stream)
}

fn send_set_activity(
    stream: &mut IpcStream,
    activity: Option<&Value>,
    nonce: &mut u64,
) -> io::Result<()> {
    *nonce += 1;
    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": activity,
        },
        "nonce": format!("unabridged-{nonce}"),
    });
    send_json(stream, OP_FRAME, &payload)?;
    let (opcode, _body) = read_frame(stream)?;
    if opcode == OP_CLOSE {
        return Err(io::Error::new(
            io::ErrorKind::ConnectionReset,
            "Discord closed IPC connection",
        ));
    }
    Ok(())
}

#[cfg(unix)]
struct IpcStream(std::os::unix::net::UnixStream);

#[cfg(unix)]
impl IpcStream {
    fn connect() -> io::Result<Self> {
        let mut dirs = Vec::new();
        for key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
            if let Ok(val) = std::env::var(key)
                && !val.is_empty()
            {
                let base = PathBuf::from(val);
                dirs.push(base.clone());
                dirs.push(base.join("app/com.discordapp.Discord"));
                dirs.push(base.join("app/com.discordapp.DiscordCanary"));
                dirs.push(base.join("app/com.discordapp.DiscordPTB"));
                dirs.push(base.join("app/dev.vencord.Vesktop"));
                dirs.push(base.join(".flatpak/dev.vencord.Vesktop/xdg-run"));
                dirs.push(base.join("snap.discord"));
            }
        }
        dirs.push(PathBuf::from("/tmp"));

        for dir in dirs {
            for i in 0..10 {
                let path = dir.join(format!("discord-ipc-{i}"));
                if let Ok(stream) = std::os::unix::net::UnixStream::connect(&path) {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                    return Ok(Self(stream));
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Discord IPC socket not found",
        ))
    }
}

#[cfg(unix)]
impl Read for IpcStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

#[cfg(unix)]
impl Write for IpcStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

#[cfg(windows)]
struct IpcStream(std::fs::File);

#[cfg(windows)]
impl IpcStream {
    fn connect() -> io::Result<Self> {
        for i in 0..10 {
            if let Ok(stream) = Self::open(&format!(r"\\.\pipe\discord-ipc-{i}")) {
                return Ok(stream);
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Discord IPC pipe not found",
        ))
    }

    fn open(path: &str) -> io::Result<Self> {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map(Self)
    }

    /// Waits for an answer. Reading a pipe has no timeout of its own, so a
    /// Discord that stops answering would hold up sharing for good.
    fn wait_for_answer(&self) -> io::Result<()> {
        use ::windows::Win32::{Foundation::HANDLE, System::Pipes::PeekNamedPipe};
        use std::os::windows::io::AsRawHandle as _;
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let mut waiting = 0;
            // SAFETY: the handle is open for as long as `self.0`, and `waiting`
            // outlives the call.
            unsafe {
                PeekNamedPipe(
                    HANDLE(self.0.as_raw_handle()),
                    None,
                    0,
                    None,
                    Some(&mut waiting),
                    None,
                )
            }
            .map_err(io::Error::other)?;
            if waiting > 0 {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[cfg(windows)]
impl Read for IpcStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.wait_for_answer()?;
        self.0.read(buf)
    }
}

#[cfg(windows)]
impl Write for IpcStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot(playing: bool) -> Snapshot {
        Snapshot {
            id: "B0LONGWINT".into(),
            title: "Long Winter Light".into(),
            author: "Mara Ellison".into(),
            chapter: Some("Ch. 8: Snowline".into()),
            cover_url: Some("https://m.media-amazon.com/images/I/cover.jpg".into()),
            audible_url: Some("https://www.audible.com/pd/B0LONGWINT".into()),
            chapter_elapsed: 600.0,
            chapter_duration: 1800.0,
            book_elapsed: 3600.0,
            book_duration: 10800.0,
            playing,
            rate: 1.5,
        }
    }

    #[test]
    fn builds_official_three_line_listening_payload() {
        let prefs = Prefs {
            enabled: true,
            ..Default::default()
        };
        let snap = sample_snapshot(true);
        let act = build_activity(&snap, &prefs, 1_700_000_000);

        assert_eq!(act["type"], 2);
        assert_eq!(act["status_display_type"], 2);
        assert_eq!(act["details"], "Long Winter Light");
        assert_eq!(
            act["details_url"],
            "https://unabridged.hari.works/listening?t=Long+Winter+Light&a=Mara+Ellison&asin=B0LONGWINT"
        );
        assert_eq!(act["state"], "Mara Ellison");
        assert_eq!(
            act["assets"]["large_image"],
            "https://m.media-amazon.com/images/I/cover.jpg"
        );
        assert_eq!(act["assets"]["large_text"], "Ch. 8: Snowline");
        assert_eq!(act["assets"]["large_url"], act["details_url"]);
        assert_eq!(act["assets"]["small_image"], "unabridged_icon_light");
        assert_eq!(act["assets"]["small_url"], UNABRIDGED_URL);

        // At 1.5x speed: 600s elapsed = 400s listening; 1200s remaining = 800s listening.
        assert_eq!(act["timestamps"]["start"], 1_700_000_000 - 400);
        assert_eq!(act["timestamps"]["end"], 1_700_000_000 + 800);

        let buttons = act["buttons"].as_array().unwrap();
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0]["label"], "Get Unabridged");
        assert_eq!(buttons[0]["url"], UNABRIDGED_URL);
    }

    #[test]
    fn builds_headless_activity_with_ms_timestamps_and_resolved_assets() {
        let prefs = Prefs {
            enabled: true,
            ..Default::default()
        };
        let snap = sample_snapshot(true);
        let act = build_headless_activity(
            DEFAULT_APP_ID,
            &snap,
            &prefs,
            1_700_000_000,
            Some("mp:external/abc/cover.jpg"),
            Some("1234567890"),
        );
        assert_eq!(act["application_id"], DEFAULT_APP_ID);
        assert_eq!(act["name"], "Unabridged");
        assert_eq!(act["platform"], "desktop");
        assert_eq!(act["assets"]["large_image"], "mp:external/abc/cover.jpg");
        assert_eq!(act["assets"]["small_image"], "1234567890");
        assert_eq!(act["timestamps"]["start"], (1_700_000_000u64 - 400) * 1000);
        assert_eq!(act["timestamps"]["end"], (1_700_000_000u64 + 800) * 1000);
    }

    #[test]
    fn pkce_base64url_and_callback_parsing_match_rfc7636() {
        // RFC 7636 Appendix B test vector:
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = base64url_nopad(&Sha256::digest(verifier.as_bytes()));
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");

        let params =
            parse_callback_query("GET /discord/callback?code=abc123&state=deadbeef HTTP/1.1");
        assert_eq!(params.get("code").map(String::as_str), Some("abc123"));
        assert_eq!(params.get("state").map(String::as_str), Some("deadbeef"));
    }

    #[test]
    fn local_book_falls_back_cleanly_without_audible_links() {
        let prefs = Prefs {
            enabled: true,
            buttons: ButtonStyle::Both,
            badge: BadgeStyle::None,
            ..Default::default()
        };
        let mut snap = sample_snapshot(true);
        snap.cover_url = None;
        snap.audible_url = None;
        let act = build_activity(&snap, &prefs, 1_700_000_000);

        assert_eq!(act["assets"]["large_image"], "unabridged_book_cover");
        assert!(act["assets"].get("small_image").is_none());
        assert_eq!(
            act["details_url"],
            "https://unabridged.hari.works/listening?t=Long+Winter+Light&a=Mara+Ellison"
        );
        let buttons = act["buttons"].as_array().unwrap();
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0]["label"], "Get Unabridged");
    }

    #[test]
    fn listening_url_encodes_marketplace_and_stays_under_discord_limit() {
        let mut snap = sample_snapshot(true);
        snap.title = "Pacha Manja Chuvappu".into();
        snap.author = "T D Ramakrishnan".into();
        snap.audible_url = Some("https://www.audible.in/pd/B0F6Q9NGR8".into());
        assert_eq!(
            snap.listening_url(),
            "https://unabridged.hari.works/listening?t=Pacha+Manja+Chuvappu&a=T+D+Ramakrishnan&asin=B0F6Q9NGR8&m=in"
        );

        snap.title = "A Very Long Audiobook Title ".repeat(15);
        snap.author = "A Very Long Author Name ".repeat(10);
        let capped = snap.listening_url();
        assert!(capped.len() <= 256, "len was {}", capped.len());
        assert!(capped.ends_with("&asin=B0F6Q9NGR8&m=in"));
    }

    #[test]
    fn pause_clears_after_grace_and_hidden_book_never_publishes() {
        let mut prefs = Prefs {
            enabled: true,
            hide_when_paused: true,
            ..Default::default()
        };
        let mut published = Published::default();
        let t0 = SystemTime::now();
        let playing = sample_snapshot(true);
        let paused = sample_snapshot(false);

        // Starting while paused never publishes a bogus paused timer (just clears stale once).
        assert!(matches!(
            published.decide(Some(&paused), &prefs, t0),
            Action::Clear
        ));
        assert!(matches!(
            published.decide(Some(&paused), &prefs, t0 + Duration::from_secs(1)),
            Action::Noop
        ));

        // Playing publishes normally; pausing waits PAUSE_GRACE without sending a Paused card, then clears.
        assert!(matches!(
            published.decide(Some(&playing), &prefs, t0 + Duration::from_secs(2)),
            Action::Set(_)
        ));
        assert!(matches!(
            published.decide(Some(&paused), &prefs, t0 + Duration::from_secs(3)),
            Action::Noop
        ));
        assert!(matches!(
            published.decide(
                Some(&paused),
                &prefs,
                t0 + Duration::from_secs(3) + PAUSE_GRACE
            ),
            Action::Clear
        ));

        // Hidden books clear immediately and never publish.
        prefs.toggle_book_hidden("B0LONGWINT");
        assert!(matches!(
            published.decide(
                Some(&playing),
                &prefs,
                t0 + Duration::from_secs(3) + PAUSE_GRACE
            ),
            Action::Noop
        ));
    }

    #[test]
    fn frame_encoding_uses_little_endian_header() {
        let frame = encode_frame(OP_FRAME, b"{\"ok\":true}");
        assert_eq!(&frame[0..4], &1u32.to_le_bytes());
        assert_eq!(&frame[4..8], &11u32.to_le_bytes());
        assert_eq!(&frame[8..], b"{\"ok\":true}");
    }

    #[test]
    fn prefs_default_cleanly_from_empty_json_and_roundtrip() {
        let loaded: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(loaded, Prefs::default());
        assert!(!loaded.enabled);
        assert_eq!(loaded.badge, BadgeStyle::Light);
        assert_eq!(loaded.progress, ProgressMode::Chapter);
        assert_eq!(loaded.third_line, ThirdLine::Chapter);
        assert_eq!(loaded.buttons, ButtonStyle::AppOnly);
        assert!(loaded.hide_when_paused);

        let custom = Prefs {
            enabled: true,
            badge: BadgeStyle::Dark,
            progress: ProgressMode::Book,
            third_line: ThirdLine::OnUnabridged,
            buttons: ButtonStyle::Both,
            hide_when_paused: false,
            hidden_books: vec!["B0123".into()],
        };
        let encoded = serde_json::to_string(&custom).unwrap();
        let decoded: Prefs = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, custom);
    }

    #[test]
    fn extract_itunes_cover_matches_title_and_upgrades_resolution() {
        let body = json!({
            "results": [
                {
                    "collectionName": "Unrelated Audiobook",
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/other/100x100bb.jpg"
                },
                {
                    "collectionName": "The Covenant of Water (Unabridged)",
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/covenant/100x100bb.jpg"
                }
            ]
        });
        assert_eq!(
            extract_itunes_cover(&body, "The Covenant of Water").as_deref(),
            Some("https://is1-ssl.mzstatic.com/covenant/600x600bb.jpg")
        );
        // Another book's cover is worse than none.
        assert_eq!(extract_itunes_cover(&body, "The Garden Notes"), None);
        let library = json!({ "docs": [
            { "title": "The Garden", "cover_i": 1 },
            { "title": "The Garden Notes: A Diary", "cover_i": 2 },
        ]});
        assert_eq!(
            extract_open_library_cover(&library, "The Garden Notes"),
            Some(2)
        );
        assert_eq!(extract_open_library_cover(&library, "Meeting 2024"), None);
    }

    #[test]
    fn signing_in_or_out_right_after_a_pause_still_clears_the_status() {
        let prefs = Prefs {
            enabled: true,
            ..Default::default()
        };
        let mut published = Published::default();
        let now = SystemTime::now();
        assert!(matches!(
            published.decide(Some(&sample_snapshot(true)), &prefs, now),
            Action::Set(_)
        ));
        let paused = sample_snapshot(false);
        assert!(matches!(
            published.decide(Some(&paused), &prefs, now),
            Action::Noop
        ));
        published.invalidate();
        assert!(matches!(
            published.decide(Some(&paused), &prefs, now),
            Action::Clear
        ));
    }

    #[test]
    fn escape_html_neutralizes_callback_injection() {
        assert_eq!(
            escape_html("<script>alert(\"x\" & 'y')</script>"),
            "&lt;script&gt;alert(&quot;x&quot; &amp; &#39;y&#39;)&lt;/script&gt;"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_discord_that_never_answers_times_out() {
        use tokio::net::windows::named_pipe::ServerOptions;

        let path = format!(r"\\.\pipe\unabridged-test-{}", std::process::id());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _guard = rt.enter();
        let server = ServerOptions::new().create(&path).unwrap();
        let mut stream = IpcStream::open(&path).unwrap();

        let started = Instant::now();
        let error = read_frame(&mut stream).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));

        rt.block_on(async {
            server.connect().await.unwrap();
            server.writable().await.unwrap();
            server.try_write(&encode_frame(1, b"{}")).unwrap();
        });
        assert_eq!(read_frame(&mut stream).unwrap(), (1, b"{}".to_vec()));
    }

    #[test]
    fn random_bytes_returns_distinct_non_zero_entropy() {
        let a = random_bytes(32);
        let b = random_bytes(32);
        assert_eq!(a.len(), 32);
        assert_eq!(b.len(), 32);
        assert!(a.iter().any(|&byte| byte != 0));
        assert_ne!(a, b);
    }
}

#[cfg(test)]
mod worker_tests {
    use super::*;
    use std::io::{BufRead as _, BufReader};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    /// The login and session files are shared by every test in this process.
    static DISK: Mutex<()> = Mutex::new(());

    fn disk() -> std::sync::MutexGuard<'static, ()> {
        assert!(
            std::env::var_os("UNABRIDGED_TEST_REAL_DATA").is_none(),
            "this would delete your own Discord login"
        );
        DISK.lock().unwrap_or_else(|e| e.into_inner())
    }

    struct Request {
        path: String,
        login: String,
        body: Value,
    }

    struct Rig {
        tx: Option<mpsc::Sender<WorkerCommand>>,
        seen: mpsc::Receiver<Request>,
        worker: Option<std::thread::JoinHandle<()>>,
        _disk: std::sync::MutexGuard<'static, ()>,
    }

    impl Rig {
        fn send(&self, command: WorkerCommand) {
            self.tx.as_ref().unwrap().send(command).unwrap();
        }
        /// The next request that isn't about pictures.
        fn next(&self) -> Request {
            loop {
                let request = self
                    .seen
                    .recv_timeout(Duration::from_secs(3))
                    .expect("nothing more was sent to Discord");
                if !request.path.ends_with("assets") {
                    return request;
                }
            }
        }
        /// Quits, and returns what was sent since.
        fn quit(&mut self) -> Vec<Request> {
            self.tx = None;
            self.worker.take().unwrap().join().unwrap();
            self.seen
                .try_iter()
                .filter(|r| !r.path.ends_with("assets"))
                .collect()
        }
    }

    fn login(access: &str) -> AuthTokens {
        AuthTokens {
            access_token: access.into(),
            refresh_token: "refresh".into(),
            expires_at: unix_now() + 9999,
            username: "u".into(),
        }
    }

    fn rig(
        session: Option<&str>,
        signed_in: bool,
        desktop: Box<dyn Fn() -> io::Result<IpcStream> + Send>,
        mut answer: impl FnMut(&Request) -> (u16, Value) + Send + 'static,
    ) -> Rig {
        let disk = disk();
        delete_auth();
        save_headless_token(session);
        if signed_in {
            save_auth(&login("old")).unwrap();
        }
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", server.local_addr().unwrap());
        let (saw, seen) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut first, mut login, mut length) = (String::new(), String::new(), 0);
                reader.read_line(&mut first).unwrap();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let Some((name, value)) = line.trim().split_once(": ") else {
                        break;
                    };
                    match name.to_ascii_lowercase().as_str() {
                        "authorization" => login = value.trim_start_matches("Bearer ").to_owned(),
                        "content-length" => length = value.parse().unwrap(),
                        _ => {}
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let request = Request {
                    path: first.split(' ').nth(1).unwrap().to_owned(),
                    login,
                    body: serde_json::from_slice(&body)
                        .unwrap_or_else(|_| json!(String::from_utf8_lossy(&body))),
                };
                let (code, reply) = if request.path.ends_with("assets") {
                    (200, json!([]))
                } else {
                    answer(&request)
                };
                let _ = saw.send(request);
                let reply = reply.to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        let (tx, rx) = mpsc::channel();
        let link = Link {
            api,
            retry: Duration::from_millis(100),
            tick: Duration::from_millis(50),
            desktop,
        };
        let worker = std::thread::spawn(move || run_worker(rx, link));
        Rig {
            tx: Some(tx),
            seen,
            worker: Some(worker),
            _disk: disk,
        }
    }

    fn no_desktop() -> Box<dyn Fn() -> io::Result<IpcStream> + Send> {
        Box::new(|| Err(io::ErrorKind::NotFound.into()))
    }

    fn book() -> Snapshot {
        Snapshot {
            id: "B0LONGWINT".into(),
            title: "Long Winter Light".into(),
            author: "Mara Ellison".into(),
            chapter: Some("One".into()),
            cover_url: Some("https://x.test/c.jpg".into()),
            audible_url: None,
            chapter_elapsed: 600.,
            chapter_duration: 1800.,
            book_elapsed: 3600.,
            book_duration: 10800.,
            playing: true,
            rate: 1.,
        }
    }

    fn sharing() -> Prefs {
        Prefs {
            enabled: true,
            ..Default::default()
        }
    }

    fn listening(at_unix: u64) -> WorkerCommand {
        WorkerCommand::SetActivity(Box::new(Listening {
            snapshot: book(),
            prefs: sharing(),
            at_unix,
        }))
    }

    /// Fails the first request to each path in `flaky`, then works.
    fn answers(
        flaky: &'static [&'static str],
    ) -> impl FnMut(&Request) -> (u16, Value) + Send + 'static {
        let mut failed = Vec::new();
        move |request| {
            let end = flaky.iter().find(|end| request.path.ends_with(**end));
            if let Some(end) = end
                && !failed.contains(end)
            {
                failed.push(*end);
                return (500, json!({}));
            }
            (200, json!({ "token": "session" }))
        }
    }

    const SHOW: &str = "/headless-sessions";
    const CLEAR: &str = "/headless-sessions/delete";
    const REVOKE: &str = "/token/revoke";

    #[test]
    fn a_status_that_would_not_clear_is_cleared_later() {
        for off in [
            WorkerCommand::ClearActivity,
            WorkerCommand::Disconnect(None),
        ] {
            let mut rig = rig(None, true, no_desktop(), answers(&[CLEAR]));
            rig.send(listening(unix_now()));
            assert!(rig.next().path.ends_with(SHOW));
            rig.send(off);
            assert!(rig.next().path.ends_with(CLEAR));
            let again = rig.next();
            assert!(again.path.ends_with(CLEAR));
            assert_eq!(again.body["token"], "session");
            assert_eq!(rig.quit().len(), 0);
            assert_eq!(load_headless_token(), None);
        }
    }

    #[test]
    fn disconnect_clears_revokes_and_shares_nothing_more() {
        let asked = Arc::new(AtomicBool::new(false));
        let desktop = {
            let asked = asked.clone();
            Box::new(move || {
                asked.store(true, Ordering::SeqCst);
                Err(io::ErrorKind::NotFound.into())
            })
        };
        let mut rig = rig(None, true, desktop, answers(&[CLEAR, REVOKE]));
        rig.send(listening(unix_now()));
        rig.next();
        rig.send(WorkerCommand::AuthUpdated(None));
        let sent: Vec<String> = (0..4).map(|_| rig.next().path).collect();
        std::thread::sleep(Duration::from_millis(200));
        rig.send(WorkerCommand::Disconnect(None));
        assert!(
            sent[0].ends_with(CLEAR) && sent[1].ends_with(CLEAR),
            "{sent:?}"
        );
        assert!(
            sent[2].ends_with(REVOKE) && sent[3].ends_with(REVOKE),
            "{sent:?}"
        );
        assert_eq!(rig.quit().len(), 0);
        assert!(load_auth().is_none());
        assert!(
            !asked.load(Ordering::SeqCst),
            "the book went to Discord Desktop instead"
        );
    }

    #[test]
    fn disconnect_before_discord_agrees_leaves_no_login_on_disk() {
        let mut rig = rig(None, true, no_desktop(), |r: &Request| match r {
            r if r.path.ends_with("oauth2/token") => (
                200,
                json!({"access_token": "new", "refresh_token": "r2", "expires_in": 9999}),
            ),
            r if r.path.ends_with(CLEAR) && r.login == "old" => (401, json!({})),
            r if r.path.ends_with(CLEAR) => (500, json!({})),
            _ => (200, json!({ "token": "session" })),
        });
        rig.send(listening(unix_now()));
        rig.next();
        delete_auth();
        rig.send(WorkerCommand::AuthUpdated(None));
        rig.next();
        rig.next();
        rig.next();
        rig.quit();
        assert!(load_auth().is_none());
    }

    #[test]
    fn quitting_clears_the_status_first() {
        let mut rig = rig(None, true, no_desktop(), answers(&[]));
        rig.send(listening(unix_now()));
        rig.next();
        let (done, finished) = mpsc::channel();
        rig.send(WorkerCommand::Disconnect(Some(done)));
        finished.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(rig.seen.try_iter().any(|r| r.path.ends_with(CLEAR)));
        rig.quit();
    }

    #[test]
    fn a_late_send_still_shows_the_right_time_in_a_new_session() {
        let mut rig = rig(Some("expired"), true, no_desktop(), |r: &Request| {
            if r.body["token"] == "expired" {
                (404, json!({}))
            } else {
                (200, json!({ "token": "session" }))
            }
        });
        let at = unix_now() - 300;
        rig.send(listening(at));
        assert_eq!(rig.next().body["token"], "expired");
        let again = rig.next();
        assert!(again.body.get("token").is_none());
        assert_eq!(
            again.body["activities"][0]["timestamps"]["start"],
            (at - 600) * 1000
        );
        rig.quit();
    }

    fn name(action: Action) -> &'static str {
        match action {
            Action::Noop => "nothing",
            Action::Set(_) => "show",
            Action::Clear => "clear",
            Action::Disable => "off",
        }
    }

    #[test]
    fn nothing_is_shared_while_off_or_hidden_and_what_was_showing_goes() {
        let now = SystemTime::now();
        let off = Prefs::default();
        let mut hidden = sharing();
        hidden.toggle_book_hidden("B0LONGWINT");
        for (prefs, expected) in [(&off, "off"), (&hidden, "clear")] {
            let mut published = Published::default();
            let mut decide = |prefs: &Prefs| name(published.decide(Some(&book()), prefs, now));
            assert_eq!(decide(&sharing()), "show");
            assert_eq!(decide(prefs), expected);
            assert_eq!(decide(prefs), "nothing");
            assert_eq!(decide(&sharing()), "show");
        }
    }

    #[test]
    fn a_browser_slow_to_write_still_signs_in() {
        // Set up like the real one, whose connections may not wait either.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let browser = std::thread::spawn(move || {
            let mut page = std::net::TcpStream::connect(address).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            page.write_all(b"GET /discord/callback?code=1&state=2 HTTP/1.1\r\n\r\n")
                .unwrap();
            page
        });
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(_) => std::thread::sleep(Duration::from_millis(1)),
            }
        };
        let params = read_callback(&mut stream);
        assert_eq!(params.get("code").map(String::as_str), Some("1"));
        browser.join().unwrap();
    }

    #[test]
    fn an_approved_login_waits_for_the_connection() {
        let port = {
            let closed = TcpListener::bind("127.0.0.1:0").unwrap();
            closed.local_addr().unwrap().port()
        };
        let server = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            let server = TcpListener::bind(("127.0.0.1", port)).unwrap();
            for reply in [
                json!({ "access_token": "a", "refresh_token": "r", "expires_in": 60 }),
                json!({ "username": "sample" }),
            ] {
                let (mut stream, _) = server.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]).unwrap();
                let reply = reply.to_string();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
        });
        let api = format!("http://127.0.0.1:{port}");
        let login = exchange_pkce_code(&api, "app", "code", "v", Duration::from_secs(10)).unwrap();
        assert_eq!(login.username, "sample");
        server.join().unwrap();

        let gone = exchange_pkce_code(&api, "app", "code", "v", Duration::ZERO).unwrap_err();
        assert!(!gone.contains("http"), "{gone}");
    }
}
