//! Per-book name & spelling enrichment for Read along.
//!
//! - `Off`: raw speech recognition only.
//! - `Device`: uses book details already on this computer (title, subtitle,
//!   series, authors, narrators, chapter titles, blurb, and local file tags).
//! - `Online` (default): also does a single tiny (~2 KB) background lookup
//!   (Wikipedia / Open Library) per sparse book and caches the extracted names
//!   locally. Safely falls back to device metadata whenever offline.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use speech::{BookContext, BookMetadata};

const MAX_HTTP_BYTES: usize = 128 * 1024;
const OVERALL_LOOKUP_TIMEOUT: Duration = Duration::from_secs(4);
const FAILURE_COOLDOWN: Duration = Duration::from_secs(10 * 60);

/// How Read along learns character and place names for a book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    /// Raw speech recognition only.
    Off,
    /// Use book details on this device only (zero network).
    Device,
    /// Use book details and look up cast/place names once when online,
    /// falling back silently to device metadata when offline.
    #[default]
    Online,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Device, Self::Online];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Device => "On device",
            Self::Online => "Online · Recommended",
        }
    }
}

static MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

pub fn mode() -> Mode {
    Mode::ALL
        .get(MODE.load(std::sync::atomic::Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or_default()
}

pub fn set_mode(value: Mode) {
    let index = Mode::ALL.iter().position(|m| *m == value).unwrap_or(2);
    MODE.store(index as u8, std::sync::atomic::Ordering::Relaxed);
}

/// Owned snapshot of a book's local metadata, built on the main thread when
/// read along starts and enriched on the worker thread.
#[derive(Clone, Debug, Default)]
pub struct BookInfo {
    pub title: String,
    pub subtitle: String,
    pub series: Vec<String>,
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub chapters: Vec<String>,
    pub summary: Vec<String>,
    /// True for published/catalog books (or local files with explicit author
    /// metadata). False for untagged local files so private filenames are never
    /// sent to external lookup APIs.
    pub allow_online: bool,
    /// True for Audible-sourced audiobooks, which open with the English
    /// "This is Audible" bumper even in non-English books.
    pub is_audible: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CachedVocab {
    terms: Vec<String>,
}

fn safe_segment(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 80
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(trimmed)
}

fn wiki_subdomain(locale: &str) -> Option<String> {
    let lang = locale
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if lang == "yue" {
        return Some("zh-yue".into());
    }
    if lang == "nb" || lang == "no" {
        return Some("no".into());
    }
    if (2..=3).contains(&lang.len()) && lang.bytes().all(|b| b.is_ascii_lowercase()) {
        Some(lang)
    } else {
        None
    }
}

fn is_unspaced_lang(locale: &str) -> bool {
    let lang = locale
        .split(['-', '_'])
        .next()
        .unwrap_or(locale)
        .to_ascii_lowercase();
    matches!(
        lang.as_str(),
        "zh" | "yue" | "ja" | "th" | "km" | "lo" | "my"
    )
}

fn cache_path(key: &str, asin: &str, locale: &str) -> Option<PathBuf> {
    let asin = safe_segment(asin)?;
    let lang = wiki_subdomain(locale)?;
    Some(
        crate::backend::books_directory(key)?
            .parent()?
            .join("Transcripts")
            .join("Vocab")
            .join(format!("{asin}-{lang}.json")),
    )
}

fn failed_lookups() -> &'static Mutex<HashMap<String, Instant>> {
    static FAILED: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    FAILED.get_or_init(Mutex::default)
}

fn recently_failed(asin: &str, locale: &str) -> bool {
    let k = format!("{asin}:{locale}");
    failed_lookups()
        .lock()
        .ok()
        .and_then(|map| map.get(&k).copied())
        .is_some_and(|at| at.elapsed() < FAILURE_COOLDOWN)
}

fn note_failure(asin: &str, locale: &str) {
    if let Ok(mut map) = failed_lookups().lock() {
        map.insert(format!("{asin}:{locale}"), Instant::now());
    }
}

fn read_cached(key: &str, asin: &str, locale: &str) -> Option<Vec<String>> {
    let bytes = std::fs::read(cache_path(key, asin, locale)?).ok()?;
    serde_json::from_slice::<CachedVocab>(&bytes)
        .ok()
        .map(|c| c.terms)
}

fn write_cached(key: &str, asin: &str, locale: &str, terms: &[String]) {
    if let Some(path) = cache_path(key, asin, locale)
        && let Some(parent) = path.parent()
        && std::fs::create_dir_all(parent).is_ok()
        && let Ok(bytes) = serde_json::to_vec(&CachedVocab {
            terms: terms.to_vec(),
        })
    {
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

/// Clears cached online terms and failure cooldown for a book so an explicit
/// re-transcribe can fetch fresh metadata once online.
pub fn clear_cached(key: &str, asin: &str, locale: &str) {
    if let Some(path) = cache_path(key, asin, locale) {
        let _ = std::fs::remove_file(path);
    }
    if let Ok(mut map) = failed_lookups().lock() {
        map.remove(&format!("{asin}:{locale}"));
    }
}

/// Builds a [`BookContext`] synchronously from local metadata + any already-cached
/// online lookup (zero network I/O — safe to call on the main thread).
pub fn cached_context(info: &BookInfo, key: &str, asin: &str, locale: &str) -> BookContext {
    match mode() {
        Mode::Off => BookContext::default(),
        Mode::Device => build_with(info, &[], locale),
        Mode::Online => {
            let extra = read_cached(key, asin, locale).unwrap_or_default();
            build_with(info, &extra, locale)
        }
    }
}

/// Whether `resolve_context` would attempt a network lookup for this book.
pub fn needs_online_lookup(info: &BookInfo, key: &str, asin: &str, locale: &str) -> bool {
    mode() == Mode::Online
        && info.allow_online
        && !is_unspaced_lang(locale)
        && !info.title.trim().is_empty()
        && !recently_failed(asin, locale)
        && read_cached(key, asin, locale).is_none()
        && build_with(info, &[], locale).terms.len() < 24
}

/// Resolves a [`BookContext`] on a background worker thread, optionally performing
/// a single bounded (≤4 s overall) online lookup when `Mode::Online` and not cached yet.
/// Silently falls back to local metadata whenever offline or on any error.
pub fn resolve_context(info: &BookInfo, key: &str, asin: &str, locale: &str) -> BookContext {
    match mode() {
        Mode::Off => BookContext::default(),
        Mode::Device => build_with(info, &[], locale),
        Mode::Online => {
            if let Some(extra) = read_cached(key, asin, locale) {
                return build_with(info, &extra, locale);
            }
            let local = build_with(info, &[], locale);
            // Skip network if untagged local file, unspaced script, recently failed
            // this session, or we already have plenty of distinct terms locally.
            if !info.allow_online
                || is_unspaced_lang(locale)
                || local.terms.len() >= 24
                || info.title.trim().is_empty()
                || recently_failed(asin, locale)
            {
                return local;
            }
            let author = info.authors.first().map(String::as_str).unwrap_or("");
            if let Some(fetched) = fetch_online_terms(&info.title, author, locale) {
                write_cached(key, asin, locale, &fetched);
                build_with(info, &fetched, locale)
            } else {
                // Offline or transient network error: remember only in memory for this
                // session so prefetch doesn't stall repeatedly, while still retrying
                // once internet is back later.
                note_failure(asin, locale);
                local
            }
        }
    }
}

fn build_with(info: &BookInfo, enriched_terms: &[String], locale: &str) -> BookContext {
    let mut ctx = BookContext::from_metadata(&BookMetadata {
        title: &info.title,
        subtitle: &info.subtitle,
        series: &info.series,
        authors: &info.authors,
        narrators: &info.narrators,
        chapters: &info.chapters,
        summary: &info.summary,
        enriched_terms,
    });
    // Audible books open with the English "This is Audible" bumper even in
    // non-English recordings; give TinyASR packs a gentle hint so it doesn't
    // transcribe "This is autibular".
    let lang = locale.split(['-', '_']).next().unwrap_or(locale);
    if info.is_audible && !lang.eq_ignore_ascii_case("en") {
        ctx.sources.push(("Audible".into(), 1.4));
    }
    ctx
}

/// Fetches proper nouns / cast & place names for a book from Wikipedia (locale-aware)
/// with an Open Library fallback under a strict 4-second overall budget.
fn fetch_online_terms(title: &str, author: &str, locale: &str) -> Option<Vec<String>> {
    let subdomain = wiki_subdomain(locale)?;
    let lang = locale
        .split(['-', '_'])
        .next()
        .unwrap_or("en")
        .to_ascii_lowercase();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    rt.block_on(async {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(OVERALL_LOOKUP_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("Unabridged/1.0 (https://unabridged.cc)")
            .build()
            .ok()?;

        tokio::time::timeout(OVERALL_LOOKUP_TIMEOUT, async {
            // 1. Try Wikipedia in the book's own language first.
            if let Some(extract) = wikipedia_extract(&client, &subdomain, title, author).await {
                let extracted = terms_from_article(&extract, &lang);
                if !extracted.is_empty() {
                    return Some(extracted);
                }
            }
            // If non-English book has a Romanized Audible title, check English Wikipedia and follow langlink.
            if lang != "en"
                && let Some(extract) =
                    wikipedia_via_english_langlink(&client, &subdomain, title, author).await
            {
                let extracted = terms_from_article(&extract, &lang);
                if !extracted.is_empty() {
                    return Some(extracted);
                }
            }
            // 2. Fallback: Open Library search (persons / places).
            openlibrary_terms(&client, title, author).await
        })
        .await
        .ok()
        .flatten()
    })
}

async fn get_json_bounded(
    client: &reqwest::Client,
    url: &str,
    query: &[(&str, &str)],
) -> Option<serde_json::Value> {
    let mut resp = client
        .get(url)
        .query(query)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if resp
        .content_length()
        .is_some_and(|n| n > MAX_HTTP_BYTES as u64)
    {
        return None;
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if buf.len().saturating_add(chunk.len()) > MAX_HTTP_BYTES {
            return None;
        }
        buf.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&buf).ok()
}

fn title_matches_hit(expected_title: &str, candidate: &str) -> bool {
    // Split on whitespace and punctuation rather than `!is_alphanumeric()`, which
    // would shatter Indic words on Unicode Virama / combining marks (category Mn).
    let expected: Vec<String> = expected_title
        .split(|c: char| {
            c.is_whitespace()
                || c.is_ascii_punctuation()
                || matches!(
                    c,
                    '—' | '–' | '…' | '·' | '“' | '”' | '‘' | '’' | '«' | '»' | '।' | '॥'
                )
        })
        .map(str::to_lowercase)
        .filter(|w| {
            w.chars().count() >= 3
                && !matches!(
                    w.as_str(),
                    "the" | "and" | "for" | "with" | "from" | "book" | "novel" | "volume"
                )
        })
        .collect();
    if expected.is_empty() {
        return false;
    }
    let cand = candidate.to_lowercase();
    let matched = expected
        .iter()
        .filter(|w| cand.contains(w.as_str()))
        .count();
    let required = if expected.len() >= 3 { 2 } else { 1 };
    matched >= required
}

fn pick_matching_wiki_title<'a>(search: &'a serde_json::Value, title: &str) -> Option<&'a str> {
    search["query"]["search"]
        .as_array()?
        .iter()
        .filter_map(|hit| hit["title"].as_str())
        .find(|cand| title_matches_hit(title, cand))
}

async fn wikipedia_extract(
    client: &reqwest::Client,
    subdomain: &str,
    title: &str,
    author: &str,
) -> Option<String> {
    let query = if author.trim().is_empty() {
        if subdomain == "en" {
            format!("{title} novel OR book")
        } else {
            title.to_owned()
        }
    } else {
        format!("{title} {author}")
    };
    let endpoint = format!("https://{subdomain}.wikipedia.org/w/api.php");
    let search = get_json_bounded(
        client,
        &endpoint,
        &[
            ("action", "query"),
            ("list", "search"),
            ("srsearch", query.as_str()),
            ("srlimit", "3"),
            ("format", "json"),
        ],
    )
    .await?;
    let page_title = pick_matching_wiki_title(&search, title)?;
    let page = get_json_bounded(
        client,
        &endpoint,
        &[
            ("action", "query"),
            ("prop", "extracts"),
            ("redirects", "1"),
            ("explaintext", "1"),
            ("exchars", "4500"),
            ("titles", page_title),
            ("format", "json"),
        ],
    )
    .await?;
    let pages = page["query"]["pages"].as_object()?;
    pages
        .values()
        .next()
        .and_then(|p| p["extract"].as_str())
        .map(str::to_owned)
}

async fn wikipedia_via_english_langlink(
    client: &reqwest::Client,
    target_subdomain: &str,
    title: &str,
    author: &str,
) -> Option<String> {
    let query = if author.trim().is_empty() {
        title.to_owned()
    } else {
        format!("{title} {author}")
    };
    let search = get_json_bounded(
        client,
        "https://en.wikipedia.org/w/api.php",
        &[
            ("action", "query"),
            ("list", "search"),
            ("srsearch", query.as_str()),
            ("srlimit", "3"),
            ("format", "json"),
        ],
    )
    .await?;
    let en_title = pick_matching_wiki_title(&search, title)?;
    let links = get_json_bounded(
        client,
        "https://en.wikipedia.org/w/api.php",
        &[
            ("action", "query"),
            ("prop", "langlinks"),
            ("redirects", "1"),
            ("lllang", target_subdomain),
            ("titles", en_title),
            ("format", "json"),
        ],
    )
    .await?;
    let native_title = links["query"]["pages"]
        .as_object()?
        .values()
        .next()?
        .get("langlinks")?
        .get(0)?
        .get("*")?
        .as_str()?;
    let endpoint = format!("https://{target_subdomain}.wikipedia.org/w/api.php");
    let page = get_json_bounded(
        client,
        &endpoint,
        &[
            ("action", "query"),
            ("prop", "extracts"),
            ("redirects", "1"),
            ("explaintext", "1"),
            ("exchars", "4500"),
            ("titles", native_title),
            ("format", "json"),
        ],
    )
    .await?;
    page["query"]["pages"]
        .as_object()?
        .values()
        .next()
        .and_then(|p| p["extract"].as_str())
        .map(str::to_owned)
}

async fn openlibrary_terms(
    client: &reqwest::Client,
    title: &str,
    author: &str,
) -> Option<Vec<String>> {
    let mut params = vec![
        ("title", title),
        ("limit", "1"),
        ("fields", "title,person,place"),
    ];
    if !author.trim().is_empty() {
        params.push(("author", author));
    }
    let resp = get_json_bounded(client, "https://openlibrary.org/search.json", &params).await?;
    let Some(doc) = resp["docs"].get(0) else {
        return Some(Vec::new());
    };
    if !doc["title"]
        .as_str()
        .is_some_and(|cand| title_matches_hit(title, cand))
    {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for field in ["person", "place"] {
        if let Some(arr) = doc[field].as_array() {
            for v in arr.iter().take(20) {
                if let Some(s) = v.as_str() {
                    let s = s.trim();
                    if !s.is_empty() && s.len() <= 48 {
                        out.push(s.to_owned());
                    }
                }
            }
        }
    }
    Some(out)
}

fn terms_from_article(extract: &str, lang: &str) -> Vec<String> {
    // Unspaced scripts cannot be tokenized by whitespace.
    if matches!(lang, "zh" | "yue" | "ja" | "th" | "km" | "lo" | "my") {
        return Vec::new();
    }
    if !speech::context::is_latin_locale(lang) {
        // Non-Latin spaced scripts (Malayalam, Hindi, Arabic, Russian, etc.):
        // keep distinct longer content words (skipping short function words) so
        // TinyASR's BPE ranker can score rare names in that script.
        let mut seen = std::collections::HashSet::new();
        return extract
            .split_whitespace()
            .map(|w| {
                w.trim_matches(|c: char| {
                    c.is_ascii_punctuation()
                        || matches!(c, '“' | '”' | '‘' | '’' | '—' | '–' | '…' | '«' | '»' | '।')
                })
            })
            .filter(|w| w.chars().count() >= 5 && !w.is_ascii())
            .filter(|w| seen.insert((*w).to_owned()))
            .take(40)
            .map(str::to_owned)
            .collect();
    }
    let paragraphs: Vec<String> = extract
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('='))
        .map(str::to_owned)
        .collect();
    BookContext::from_metadata(&BookMetadata {
        summary: &paragraphs,
        ..Default::default()
    })
    .terms
    .into_iter()
    .take(36)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_mode_returns_empty_context() {
        let prev = mode();
        set_mode(Mode::Off);
        let info = BookInfo {
            title: "The Covenant of Water".into(),
            authors: vec!["Abraham Verghese".into()],
            ..Default::default()
        };
        assert!(cached_context(&info, "k", "asin", "en-US").is_empty());
        set_mode(Mode::Device);
        let ctx = cached_context(&info, "k", "asin", "en-US");
        assert!(ctx.terms.iter().any(|t| t == "Abraham Verghese"));
        set_mode(prev);
    }

    #[test]
    fn extracts_latin_and_malayalam_terms_from_articles() {
        let en = "The Covenant of Water is set in Kerala near Kottayam and Travancore. Big Ammachi lives at Parambil with Mariamma and Philipose.";
        let terms = terms_from_article(en, "en");
        assert!(terms.iter().any(|t| t == "Kottayam"));
        assert!(terms.iter().any(|t| t == "Parambil"));
        assert!(terms.iter().any(|t| t == "Travancore"));
        assert!(title_matches_hit("പച്ച മഞ്ഞ ചുവപ്പ്", "പച്ച മഞ്ഞ ചുവപ്പ് (നോവൽ)"));
        assert!(title_matches_hit("धर्म", "धर्म"));
        assert_eq!(wiki_subdomain("nb-NO").as_deref(), Some("no"));

        let ml = "പച്ച മഞ്ഞ ചുവപ്പ് നോവലിൽ ഉപലേന്ദു ചാറ്റർജി സേലം ഡാനിഷ്പേട്ട് റെയിൽവേ അന്വേഷിക്കുന്നു.";
        let ml_terms = terms_from_article(ml, "ml");
        assert!(ml_terms.iter().any(|t| t == "ഉപലേന്ദു"));
        assert!(ml_terms.iter().any(|t| t == "ഡാനിഷ്പേട്ട്"));
    }
}
