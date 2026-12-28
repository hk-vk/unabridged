//! Read-along font management:
//! - Curated offline fonts bundled in `ui::typography::CURATED_READ_ALONG_FONTS`
//! - Installed device/system fonts via GPUI's `text_system().all_font_names()`
//! - Custom imported fonts saved under `<support>/fonts/` from:
//!   * Google Fonts (plain name, `fonts.google.com/specimen/...`,
//!     `fonts.google.com/share?selection.family=...`, `fonts.googleapis.com/css` or `css2`)
//!   * Direct HTTPS `.ttf` / `.otf` URLs
//!   * Local `.ttf` / `.otf` files or folders

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use gpui_kit::{App, SharedString};
use serde::{Deserialize, Serialize};

/// Maximum accepted font file size (20 MB) to guard against accidental huge downloads.
const MAX_FONT_BYTES: usize = 20 * 1024 * 1024;

/// Where a custom font was imported from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FontSource {
    GoogleFonts,
    DirectUrl,
    LocalFile,
}

impl FontSource {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::GoogleFonts => "Google Fonts",
            Self::DirectUrl => "Web URL",
            Self::LocalFile => "Local file",
        }
    }
}

/// One user-imported font persisted in `<support>/fonts/manifest.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CustomFont {
    /// Exact font family name as reported by its SFNT `name` table (matches GPUI).
    pub family: String,
    /// Display label (usually identical to `family`).
    pub label: String,
    /// Filename inside `<support>/fonts/` (no path separators).
    pub file: String,
    /// How the font was imported.
    pub source: FontSource,
}

/// Parsed import target from the user's text input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FontRequest {
    /// One or more Google Fonts family names to fetch via CSS2 (`wght@400`).
    GoogleFamilies(Vec<String>),
    /// A direct HTTPS URL pointing at a `.ttf` or `.otf` font file.
    DirectUrl(String),
}

fn fonts_dir() -> anyhow::Result<PathBuf> {
    Ok(crate::paths::support()?.join("fonts"))
}

fn manifest_path() -> anyhow::Result<PathBuf> {
    Ok(fonts_dir()?.join("manifest.json"))
}

/// Reads the saved custom-font manifest, skipping entries whose files were removed.
pub(crate) fn load_manifest() -> Vec<CustomFont> {
    let Ok(path) = manifest_path() else {
        return Vec::new();
    };
    let Ok(dir) = fonts_dir() else {
        return Vec::new();
    };
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let entries: Vec<CustomFont> = serde_json::from_slice(&bytes).unwrap_or_default();
    entries
        .into_iter()
        .filter(|entry| {
            !entry.family.trim().is_empty()
                && !entry.file.contains(['/', '\\'])
                && dir.join(&entry.file).is_file()
        })
        .collect()
}

fn save_manifest(entries: &[CustomFont]) -> anyhow::Result<()> {
    let dir = fonts_dir()?;
    std::fs::create_dir_all(&dir)?;
    let bytes = serde_json::to_vec_pretty(entries)?;
    std::fs::write(manifest_path()?, bytes)?;
    Ok(())
}

/// Registers every saved custom font with GPUI's text system at startup.
pub(crate) fn register_saved_fonts(cx: &mut App) {
    let Ok(dir) = fonts_dir() else {
        return;
    };
    let fonts = load_manifest();
    let mut payloads: Vec<Cow<'static, [u8]>> = Vec::new();
    for entry in fonts {
        if let Ok(bytes) = std::fs::read(dir.join(&entry.file))
            && is_valid_sfnt(&bytes)
        {
            payloads.push(Cow::Owned(bytes));
        }
    }
    if !payloads.is_empty() {
        let _ = cx.text_system().add_fonts(payloads);
    }
}

/// Returns a sorted, deduplicated list of user-facing installed system font names
/// (excluding hidden macOS `.`-prefixed fonts, Windows `@`-prefixed vertical CJK
/// aliases, and fonts already in Unabridged's curated/custom lists).
pub(crate) fn system_font_names(cx: &App, custom: &[CustomFont]) -> Vec<String> {
    installed_fonts(cx.text_system().all_font_names(), custom)
}

/// [`system_font_names`] from a list already read from the text system.
pub(crate) fn installed_fonts(all: Vec<String>, custom: &[CustomFont]) -> Vec<String> {
    let mut excluded: HashSet<String> = ui::typography::CURATED_READ_ALONG_FONTS
        .iter()
        .map(|f| f.family.to_ascii_lowercase())
        .collect();
    for c in custom {
        excluded.insert(c.family.to_ascii_lowercase());
    }
    let mut seen = HashSet::new();
    let mut names: Vec<String> = all
        .into_iter()
        .filter(|name| {
            let trimmed = name.trim();
            !trimmed.is_empty()
                && !trimmed.starts_with('.')
                && !trimmed.starts_with('@')
                && !excluded.contains(&trimmed.to_ascii_lowercase())
                && seen.insert(trimmed.to_ascii_lowercase())
        })
        .collect();
    names.sort_by_key(|a| a.to_ascii_lowercase());
    names
}

/// Checks whether `family` is available in GPUI's text system (bundled, custom,
/// or system); falls back to `Literata` if a saved font was later uninstalled.
pub(crate) fn resolve_available_font(saved: &str, cx: &App) -> SharedString {
    let trimmed = saved.trim();
    if trimmed.is_empty() {
        return SharedString::new_static(ui::typography::family::BOOK);
    }
    if ui::typography::CURATED_READ_ALONG_FONTS
        .iter()
        .any(|f| f.family == trimmed)
    {
        return SharedString::from(trimmed.to_owned());
    }
    if cx
        .text_system()
        .all_font_names()
        .iter()
        .any(|name| name == trimmed)
    {
        return SharedString::from(trimmed.to_owned());
    }
    SharedString::new_static(ui::typography::family::BOOK)
}

/// The web links in `raw`: the whole text when it is one link, with or without
/// `https://`, or each link inside pasted embed code (`<link …>`, `@import …`).
fn find_links(raw: &str) -> Vec<String> {
    let text = raw.trim().replace("&amp;", "&");
    let lower = text.to_ascii_lowercase();
    let is_http = |rest: &str| rest.starts_with("https://") || rest.starts_with("http://");
    if is_http(&lower) && lower.matches("://").count() == 1 {
        return vec![text];
    }
    let mut links = Vec::new();
    let mut from = 0;
    while let Some(found) = lower[from..].find("http") {
        let start = from + found;
        if !is_http(&lower[start..]) {
            from = start + 4;
            continue;
        }
        let end = text[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '<' | '>'))
            .map_or(text.len(), |len| start + len);
        // A text field drops line breaks, which runs links pasted on separate
        // lines together. One inside another follows a `/` or `=` instead.
        let end = lower[start + 4..end]
            .match_indices("http")
            .map(|(at, _)| start + 4 + at)
            .find(|&at| is_http(&lower[at..]) && !lower[..at].ends_with(['/', '=', ':']))
            .unwrap_or(end);
        links.push(text[start..end].to_owned());
        from = end;
    }
    if links.is_empty()
        && !text.contains("://")
        && !text.contains(char::is_whitespace)
        && let Some((host, _)) = text.split_once('/')
        && host.contains('.')
    {
        links.push(format!("https://{text}"));
    }
    links
}

/// Whether `raw` is, or contains, a web link rather than a font name.
pub(crate) fn is_link(raw: &str) -> bool {
    !find_links(raw).is_empty()
}

/// Parses a user-entered font query into a Google Fonts request or direct URL.
///
/// Accepts:
/// - Plain Google Font name (`Lora`, `EB Garamond`, `Crimson Pro`)
/// - Google Fonts specimen URL (`https://fonts.google.com/specimen/Merriweather`)
/// - Google Fonts share URL (`https://fonts.google.com/share?selection.family=IBM+Plex+Serif|Lora`)
/// - Google Fonts CSS / CSS2 URL (`https://fonts.googleapis.com/css2?family=Lora:wght@400&display=swap`)
/// - The embed code Google Fonts offers to copy (`<link …>`, `@import …`, `font-family: …`)
/// - Any direct HTTPS `.ttf` or `.otf` font URL, or a font file's page on GitHub
pub(crate) fn parse_font_request(raw: &str) -> anyhow::Result<FontRequest> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Enter a Google Font name, Google Fonts link, or .ttf/.otf URL.");
    }

    // Embed code opens with links to the font servers themselves, so links that
    // name no font only matter if none does.
    let mut linked: Vec<String> = Vec::new();
    let mut first_error = None;
    for link in find_links(trimmed) {
        match parse_font_link(&link) {
            Ok(FontRequest::GoogleFamilies(families)) => {
                for family in families {
                    if !linked.contains(&family) {
                        linked.push(family);
                    }
                }
            }
            Ok(file) if linked.is_empty() => return Ok(file),
            Ok(_) => {}
            Err(error) => first_error = first_error.or(Some(error)),
        }
    }
    if !linked.is_empty() {
        return Ok(FontRequest::GoogleFamilies(linked));
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    if trimmed.contains("://") {
        anyhow::bail!("Only https:// font links are supported.");
    }

    // A CSS rule lists fallbacks after the font it is for.
    let names = match trimmed.get(..12) {
        Some(rule) if rule.eq_ignore_ascii_case("font-family:") => {
            trimmed[12..].split([',', ';']).next().unwrap_or_default()
        }
        _ => trimmed,
    };
    // Plain family name(s), comma-separated or single.
    let families: Vec<String> = names
        .split(',')
        .map(clean_google_family_spec)
        .filter(|s| !s.is_empty())
        .collect();
    if families.is_empty() {
        anyhow::bail!("Enter a font name or link.");
    }
    Ok(FontRequest::GoogleFamilies(families))
}

fn parse_font_link(link: &str) -> anyhow::Result<FontRequest> {
    let mut url = reqwest::Url::parse(link)
        .map_err(|_| anyhow::anyhow!("That link doesn’t look right. Copy it again."))?;
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path_lower = url.path().to_ascii_lowercase();

    // A file's page on GitHub is HTML; the file itself is under `raw`.
    if host == "github.com" && url.path().split('/').nth(3) == Some("blob") {
        url.set_path(&url.path().replacen("/blob/", "/raw/", 1));
    }

    // Direct .ttf / .otf URL on any host
    if path_lower.ends_with(".ttf") || path_lower.ends_with(".otf") {
        if url.scheme() != "https" {
            anyhow::bail!("Use an https:// URL to download font files.");
        }
        return Ok(FontRequest::DirectUrl(url.to_string()));
    }

    // Google Fonts specimen page: https://fonts.google.com/specimen/Merriweather
    if host == "fonts.google.com" || host == "www.fonts.google.com" {
        let segments: Vec<&str> = url
            .path_segments()
            .map(Iterator::collect)
            .unwrap_or_default();
        if let Some(pos) = segments
            .iter()
            .position(|s| s.eq_ignore_ascii_case("specimen"))
            && let Some(raw_name) = segments.get(pos + 1)
        {
            let name = decode_font_name(raw_name);
            if !name.is_empty() {
                return Ok(FontRequest::GoogleFamilies(vec![name]));
            }
        }
        // Share link: https://fonts.google.com/share?selection.family=IBM+Plex+Serif|Lora
        let mut families = Vec::new();
        for (k, v) in url.query_pairs() {
            if k == "selection.family" || k == "family" {
                for part in v.split('|') {
                    let clean = clean_google_family_spec(part);
                    if !clean.is_empty() && !families.contains(&clean) {
                        families.push(clean);
                    }
                }
            }
        }
        if !families.is_empty() {
            return Ok(FontRequest::GoogleFamilies(families));
        }
        anyhow::bail!("Couldn’t find a font name in that Google Fonts link.");
    }

    // Google Fonts CSS / CSS2 stylesheet URL
    if host == "fonts.googleapis.com" {
        let mut families = Vec::new();
        for (k, v) in url.query_pairs() {
            if k == "family" {
                for part in v.split('|') {
                    let clean = clean_google_family_spec(part);
                    if !clean.is_empty() && !families.contains(&clean) {
                        families.push(clean);
                    }
                }
            }
        }
        if !families.is_empty() {
            return Ok(FontRequest::GoogleFamilies(families));
        }
        anyhow::bail!("Couldn’t find a family parameter in that Google Fonts CSS link.");
    }

    anyhow::bail!(
        "Unsupported link. Paste a Google Fonts link, a direct .ttf/.otf URL, or just the font name."
    );
}

fn decode_font_name(raw: &str) -> String {
    let bytes = raw.as_bytes();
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
    clean_google_family_spec(&String::from_utf8_lossy(&out))
}

fn clean_google_family_spec(raw: &str) -> String {
    let base = raw
        .split(':')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(['"', '\'']);
    base.replace('+', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Rejects bytes that are not a font, or are too large to keep, saying which.
fn check_font_bytes(bytes: &[u8]) -> anyhow::Result<()> {
    if bytes.len() > MAX_FONT_BYTES {
        return Err(font_too_large());
    }
    if !is_valid_sfnt(bytes) {
        anyhow::bail!("That file is not a valid TrueType (.ttf) or OpenType (.otf) font.");
    }
    Ok(())
}

fn font_too_large() -> anyhow::Error {
    anyhow::anyhow!(
        "That font is too large. Fonts can be up to {} MB.",
        MAX_FONT_BYTES / (1024 * 1024)
    )
}

/// Validates that `bytes` start with a TrueType / OpenType / TTC header.
pub(crate) fn is_valid_sfnt(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    matches!(
        &bytes[0..4],
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"ttcf"
    )
}

/// Reads the preferred font family name (`nameID 16` typographic family or
/// `nameID 1` font family) directly from an SFNT `.ttf` / `.otf` / `.ttc` buffer.
pub(crate) fn parse_sfnt_family(bytes: &[u8]) -> Option<String> {
    if !is_valid_sfnt(bytes) {
        return None;
    }
    let sfnt_offset = if &bytes[0..4] == b"ttcf" {
        if bytes.len() < 16 {
            return None;
        }
        u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize
    } else {
        0
    };
    if sfnt_offset + 12 > bytes.len() {
        return None;
    }
    let num_tables = u16::from_be_bytes([bytes[sfnt_offset + 4], bytes[sfnt_offset + 5]]) as usize;
    let mut name_table: Option<(usize, usize)> = None;
    for i in 0..num_tables {
        let rec = sfnt_offset + 12 + i * 16;
        if rec + 16 > bytes.len() {
            break;
        }
        if &bytes[rec..rec + 4] == b"name" {
            let off = u32::from_be_bytes([
                bytes[rec + 8],
                bytes[rec + 9],
                bytes[rec + 10],
                bytes[rec + 11],
            ]) as usize;
            let len = u32::from_be_bytes([
                bytes[rec + 12],
                bytes[rec + 13],
                bytes[rec + 14],
                bytes[rec + 15],
            ]) as usize;
            name_table = Some((off, len));
            break;
        }
    }
    let (name_off, name_len) = name_table?;
    if name_off + 6 > bytes.len() || name_off + name_len > bytes.len() {
        return None;
    }
    let count = u16::from_be_bytes([bytes[name_off + 2], bytes[name_off + 3]]) as usize;
    let string_off = u16::from_be_bytes([bytes[name_off + 4], bytes[name_off + 5]]) as usize;
    let storage_base = name_off + string_off;

    // The best name so far and its rank, for nameID 16 (Typographic Family) and
    // nameID 1 (Font Family). Systems list a font by its English name.
    let mut preferred: Option<(u8, String)> = None;
    let mut fallback: Option<(u8, String)> = None;

    for i in 0..count {
        let rec = name_off + 6 + i * 12;
        if rec + 12 > bytes.len() {
            break;
        }
        let platform_id = u16::from_be_bytes([bytes[rec], bytes[rec + 1]]);
        let language = u16::from_be_bytes([bytes[rec + 4], bytes[rec + 5]]);
        let name_id = u16::from_be_bytes([bytes[rec + 6], bytes[rec + 7]]);
        if name_id != 1 && name_id != 16 {
            continue;
        }
        let length = u16::from_be_bytes([bytes[rec + 8], bytes[rec + 9]]) as usize;
        let offset = u16::from_be_bytes([bytes[rec + 10], bytes[rec + 11]]) as usize;
        let start = storage_base + offset;
        let end = start + length;
        if end > bytes.len() {
            continue;
        }
        let raw = &bytes[start..end];
        let decoded = match platform_id {
            0 | 3 => {
                if !raw.len().is_multiple_of(2) {
                    continue;
                }
                let units: Vec<u16> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16(&units).ok()
            }
            1 => Some(raw.iter().map(|&b| b as char).collect()),
            _ => None,
        };
        let Some(value) = decoded
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let rank = match (platform_id, language) {
            (3, 0x409) => 2,
            (3, _) => 1,
            _ => 0,
        };
        let best = if name_id == 16 {
            &mut preferred
        } else {
            &mut fallback
        };
        if best.as_ref().is_none_or(|(held, _)| rank > *held) {
            *best = Some((rank, value));
        }
    }
    preferred.or(fallback).map(|(_, name)| name)
}

fn sanitize_filename(family: &str, ext: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in family.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug = slug.trim_matches('-');
    let stem = if slug.is_empty() { "custom-font" } else { slug };
    format!("{stem}.{ext}")
}

fn store_font_bytes(
    bytes: Vec<u8>,
    fallback_name: &str,
    source: FontSource,
) -> anyhow::Result<(CustomFont, Vec<u8>)> {
    check_font_bytes(&bytes)?;
    let family = parse_sfnt_family(&bytes)
        .or_else(|| {
            let clean = fallback_name.trim();
            (!clean.is_empty()).then(|| clean.to_owned())
        })
        .ok_or_else(|| anyhow::anyhow!("Could not read the font’s family name."))?;

    let ext = if &bytes[0..4] == b"OTTO" {
        "otf"
    } else {
        "ttf"
    };
    let file = sanitize_filename(&family, ext);
    let dir = fonts_dir()?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(&file), &bytes)?;

    let mut entries = load_manifest();
    entries.retain(|existing| !existing.family.eq_ignore_ascii_case(&family));
    // Google lists some fonts under a different name than the file carries
    // ("M PLUS Rounded 1c" is "Rounded Mplus 1c" inside); show the one searched for.
    let label = match source {
        FontSource::GoogleFonts => fallback_name.to_owned(),
        FontSource::DirectUrl | FontSource::LocalFile => family.clone(),
    };
    let entry = CustomFont {
        label,
        family,
        file,
        source,
    };
    entries.push(entry.clone());
    save_manifest(&entries)?;
    Ok((entry, bytes))
}

/// Extracts the first `url(https://...ttf|otf)` from a Google Fonts CSS stylesheet.
fn extract_ttf_url(css: &str) -> Option<String> {
    let mut rest = css;
    while let Some(start) = rest.find("url(") {
        let after = &rest[start + 4..];
        let end = after.find(')')?;
        let candidate = after[..end].trim().trim_matches(['"', '\'']);
        let lower = candidate.to_ascii_lowercase();
        if candidate.starts_with("https://") && (lower.contains(".ttf") || lower.contains(".otf")) {
            return Some(candidate.to_owned());
        }
        rest = &after[end + 1..];
    }
    None
}

fn percent_encode_family(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte == b' ' {
            out.push('+');
        } else if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// One family in Google Fonts' catalog, with its styles keyed `400`, `700i`…
#[derive(Debug, Deserialize)]
struct CatalogFont {
    family: String,
    #[serde(default)]
    fonts: BTreeMap<String, serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct Catalog {
    #[serde(rename = "familyMetadataList")]
    families: Vec<CatalogFont>,
}

impl CatalogFont {
    /// The CSS2 axis list for the style closest to regular: upright before
    /// italic, then the nearest weight to 400.
    fn regular_axes(&self) -> String {
        self.fonts
            .keys()
            .filter_map(|style| {
                let weight = style.trim_end_matches('i');
                Some((style.ends_with('i'), weight.parse::<u16>().ok()?))
            })
            .min_by_key(|(italic, weight)| (*italic, weight.abs_diff(400)))
            .map_or_else(
                || "wght@400".to_owned(),
                |(italic, weight)| match italic {
                    true => format!("ital,wght@1,{weight}"),
                    false => format!("wght@{weight}"),
                },
            )
    }
}

/// A font name without case, spaces or punctuation, for matching what people type.
fn name_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = diagonal + usize::from(ca != *cb);
            diagonal = row[j + 1];
            row[j + 1] = substitute.min(row[j] + 1).min(row[j + 1] + 1);
        }
    }
    row[b.len()]
}

/// The catalog's name closest to a misspelled `name`, if one is close enough.
fn closest_family<'a>(catalog: &'a [CatalogFont], name: &str) -> Option<&'a str> {
    let key = name_key(name);
    let allowed = (key.chars().count() / 4).min(3);
    catalog
        .iter()
        .map(|font| (edit_distance(&key, &name_key(&font.family)), &font.family))
        .filter(|(distance, _)| *distance <= allowed)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, family)| family.as_str())
}

fn unreachable_host(url: &str) -> anyhow::Error {
    let host = reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| "the server".to_owned());
    anyhow::anyhow!("Couldn’t reach {host}. Check your internet connection and try again.")
}

/// Google Fonts' own list of families. Read once per launch, and only when a
/// name isn't found as typed.
async fn google_catalog(client: &reqwest::Client) -> anyhow::Result<&'static [CatalogFont]> {
    static CATALOG: OnceLock<Vec<CatalogFont>> = OnceLock::new();
    if let Some(catalog) = CATALOG.get() {
        return Ok(catalog);
    }
    let body = client
        .get("https://fonts.google.com/metadata/fonts")
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    // Google sometimes puts an anti-hijacking line ahead of the JSON.
    let json = body.find('{').map_or("", |start| &body[start..]);
    let catalog: Catalog = serde_json::from_str(json)?;
    Ok(CATALOG.get_or_init(|| catalog.families))
}

/// The `.ttf` address of one style of a family, or `None` if Google has no such
/// family or style.
async fn google_ttf_url(
    client: &reqwest::Client,
    family: &str,
    axes: &str,
) -> anyhow::Result<Option<String>> {
    let encoded = percent_encode_family(family);
    let css_url = format!("https://fonts.googleapis.com/css2?family={encoded}:{axes}");
    let resp = client
        .get(&css_url)
        .send()
        .await
        .map_err(|_| unreachable_host(&css_url))?;
    let status = resp.status();
    if status == reqwest::StatusCode::BAD_REQUEST || status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        anyhow::bail!("Google Fonts isn’t answering (HTTP {status}). Try again in a moment.");
    }
    Ok(extract_ttf_url(&resp.text().await?))
}

/// Finds a family on Google Fonts, returning its proper name and `.ttf` address.
async fn find_google_font(
    client: &reqwest::Client,
    family: &str,
) -> anyhow::Result<(String, String)> {
    // Weight 400 by name, so variable fonts don't come back ExtraLight.
    if let Some(url) = google_ttf_url(client, family, "wght@400").await? {
        return Ok((family.to_owned(), url));
    }
    // Google only knows exact names, and a few families have no 400: look up
    // how it is spelled and which styles there are.
    let catalog = google_catalog(client).await.unwrap_or_default();
    let key = name_key(family);
    if let Some(font) = catalog.iter().find(|font| name_key(&font.family) == key)
        && let Some(url) = google_ttf_url(client, &font.family, &font.regular_axes()).await?
    {
        return Ok((font.family.clone(), url));
    }
    if let Some(suggestion) = closest_family(catalog, family) {
        anyhow::bail!("Couldn’t find “{family}” on Google Fonts. Did you mean “{suggestion}”?");
    }
    // Retired families are still served but no longer listed.
    for axes in ["wght@300", "wght@700", "wght@800"] {
        if let Some(url) = google_ttf_url(client, family, axes).await? {
            return Ok((family.to_owned(), url));
        }
    }
    anyhow::bail!("Couldn’t find “{family}” on Google Fonts.")
}

/// Downloads one font file, stopping as soon as it proves too large.
async fn fetch_font(client: &reqwest::Client, url: &str) -> anyhow::Result<Vec<u8>> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|_| unreachable_host(url))?;
    if !resp.status().is_success() {
        anyhow::bail!("Could not download font (HTTP {}).", resp.status());
    }
    if resp
        .content_length()
        .is_some_and(|length| length > MAX_FONT_BYTES as u64)
    {
        return Err(font_too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| unreachable_host(url))? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_FONT_BYTES {
            return Err(font_too_large());
        }
    }
    check_font_bytes(&bytes)?;
    Ok(bytes)
}

/// Downloads and saves one or more fonts from a Google Fonts name/URL or direct
/// `.ttf`/`.otf` URL. Nothing is saved unless every font asked for was found.
/// Runs off the UI thread.
pub(crate) fn download_from_input(raw: &str) -> anyhow::Result<Vec<(CustomFont, Vec<u8>)>> {
    let request = parse_font_request(raw)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let client = reqwest::Client::builder()
        // Fonts for Chinese, Japanese and Korean run past 10 MB, so limit the
        // wait for data rather than the whole download.
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(20))
        // Non-browser User-Agent instructs Google Fonts CSS2 to serve direct
        // TrueType (.ttf) URLs rather than woff2.
        .user_agent(concat!("Unabridged/", env!("CARGO_PKG_VERSION")))
        .build()?;

    let (downloads, source) = rt.block_on(async {
        match request {
            FontRequest::DirectUrl(url) => {
                let fallback = url
                    .rsplit('/')
                    .next()
                    .and_then(|f| f.split('?').next())
                    .map(|f| f.trim_end_matches(".ttf").trim_end_matches(".otf"))
                    .unwrap_or("Custom Font")
                    .to_owned();
                let bytes = fetch_font(&client, &url).await?;
                anyhow::Ok((vec![(fallback, bytes)], FontSource::DirectUrl))
            }
            FontRequest::GoogleFamilies(families) => {
                let mut downloads = Vec::new();
                for family in families {
                    let (name, url) = find_google_font(&client, &family).await?;
                    downloads.push((name, fetch_font(&client, &url).await?));
                }
                Ok((downloads, FontSource::GoogleFonts))
            }
        }
    })?;
    downloads
        .into_iter()
        .map(|(name, bytes)| store_font_bytes(bytes, &name, source))
        .collect()
}

/// Imports local `.ttf` / `.otf` files (or scans chosen folders for font files).
pub(crate) fn import_local_paths(paths: &[PathBuf]) -> anyhow::Result<Vec<(CustomFont, Vec<u8>)>> {
    let mut font_files: Vec<PathBuf> = Vec::new();
    let mut saw_zip = false;
    for path in paths {
        collect_font_paths(path, &mut font_files, &mut saw_zip);
    }
    if font_files.is_empty() {
        if saw_zip {
            anyhow::bail!(
                "That looks like a zip archive. Extract it first, then pick the .ttf or .otf file or folder."
            );
        }
        anyhow::bail!("Choose a .ttf or .otf font file (or a folder containing one).");
    }
    // Prefer Regular static fonts first when a folder contains many weights.
    font_files.sort_by_key(|p| {
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_regular = name.contains("regular") || !name.contains('-');
        let is_italic = name.contains("italic");
        (!is_regular, is_italic, name)
    });

    let mut imported = Vec::new();
    let mut seen_families = HashSet::new();
    let mut rejected = None;
    for path in font_files {
        let bytes = std::fs::read(&path)?;
        if let Err(error) = check_font_bytes(&bytes) {
            rejected = Some(error);
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Custom Font");
        let family_key = parse_sfnt_family(&bytes)
            .unwrap_or_else(|| stem.to_owned())
            .to_ascii_lowercase();
        if !seen_families.insert(family_key) {
            continue;
        }
        imported.push(store_font_bytes(bytes, stem, FontSource::LocalFile)?);
    }
    match rejected {
        Some(error) if imported.is_empty() => Err(error),
        _ => Ok(imported),
    }
}

fn collect_font_paths(path: &Path, out: &mut Vec<PathBuf>, saw_zip: &mut bool) {
    if path.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                collect_font_paths(&entry.path(), out, saw_zip);
            }
        }
        return;
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("ttf" | "otf") => out.push(path.to_path_buf()),
        Some("zip") => *saw_zip = true,
        _ => {}
    }
}

/// Maximum number of recently used font family names persisted in `recent.json`.
const MAX_RECENT_FONTS: usize = 12;

/// Maximum number of installed system fonts surfaced inside the inline `Aa` picker.
const MAX_RECENT_SYSTEM_IN_PICKER: usize = 3;

/// One ordered font row for the inline `Aa` popover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PickerFont {
    pub family: String,
    pub label: String,
    pub detail: Option<String>,
    pub selected: bool,
}

fn recent_path() -> anyhow::Result<PathBuf> {
    Ok(fonts_dir()?.join("recent.json"))
}

/// Loads the MRU list of recently used Read Along font family names.
pub(crate) fn load_recent_fonts() -> Vec<String> {
    let Ok(path) = recent_path() else {
        return Vec::new();
    };
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let raw: Vec<String> = serde_json::from_slice(&bytes).unwrap_or_default();
    let mut out = Vec::new();
    for name in raw {
        let trimmed = name.trim();
        if !trimmed.is_empty()
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
        {
            out.push(trimmed.to_owned());
            if out.len() >= MAX_RECENT_FONTS {
                break;
            }
        }
    }
    out
}

/// Persists the MRU list of recently used Read Along font family names.
pub(crate) fn save_recent_fonts(entries: &[String]) {
    let Ok(dir) = fonts_dir() else {
        return;
    };
    let Ok(path) = recent_path() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_ok()
        && let Ok(bytes) = serde_json::to_vec_pretty(entries)
    {
        let _ = std::fs::write(path, bytes);
    }
}

/// Moves `family` to the front of `recent` (case-insensitively deduplicated).
pub(crate) fn push_recent_font(recent: &mut Vec<String>, family: &str) {
    let trimmed = family.trim();
    if trimmed.is_empty() {
        return;
    }
    recent.retain(|existing| !existing.eq_ignore_ascii_case(trimmed));
    recent.insert(0, trimmed.to_owned());
    recent.truncate(MAX_RECENT_FONTS);
}

/// Removes `family` from `recent`.
pub(crate) fn remove_recent_font(recent: &mut Vec<String>, family: &str) {
    recent.retain(|existing| !existing.eq_ignore_ascii_case(family));
}

/// Builds the ordered font list for the inline `Aa` picker:
/// 1. The active font first, followed by other recently used fonts (MRU order,
///    capping installed system fonts so the popover stays compact).
/// 2. Remaining curated reading fonts in their default order.
/// 3. Remaining user-imported custom fonts.
pub(crate) fn picker_fonts(
    active: &str,
    recent: &[String],
    custom: &[CustomFont],
    system: &[String],
) -> Vec<PickerFont> {
    let describe = |name: &str| -> Option<(String, String, Option<String>, bool)> {
        if let Some(curated) = ui::typography::CURATED_READ_ALONG_FONTS
            .iter()
            .find(|f| f.family.eq_ignore_ascii_case(name))
        {
            return Some((
                curated.family.to_owned(),
                curated.label.to_owned(),
                None,
                false,
            ));
        }
        if let Some(entry) = custom.iter().find(|c| c.family.eq_ignore_ascii_case(name)) {
            return Some((
                entry.family.clone(),
                entry.label.clone(),
                Some(entry.source.label().to_owned()),
                false,
            ));
        }
        if let Some(sys) = system.iter().find(|s| s.eq_ignore_ascii_case(name)) {
            return Some((sys.clone(), sys.clone(), Some("Installed".to_owned()), true));
        }
        None
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut system_count = 0usize;

    let mut try_push = |name: &str, force: bool| {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let Some((family, label, detail, is_system)) = describe(trimmed) else {
            return;
        };
        if is_system && !force && system_count >= MAX_RECENT_SYSTEM_IN_PICKER {
            return;
        }
        if !seen.insert(family.to_ascii_lowercase()) {
            return;
        }
        if is_system {
            system_count += 1;
        }
        let selected = family.eq_ignore_ascii_case(active);
        out.push(PickerFont {
            family,
            label,
            detail,
            selected,
        });
    };

    // 1. Active font always sits at the top.
    try_push(active, true);

    // 2. Recently used fonts in MRU order.
    for name in recent {
        try_push(name, false);
    }

    // 3. Remaining curated fonts in their default order.
    for font in ui::typography::CURATED_READ_ALONG_FONTS {
        try_push(font.family, false);
    }

    // 4. Remaining imported custom fonts.
    for entry in custom {
        try_push(&entry.family, false);
    }

    out
}

/// Removes a custom imported font from disk and the manifest.
pub(crate) fn remove_custom_font(family: &str) -> anyhow::Result<()> {
    let dir = fonts_dir()?;
    let mut entries = load_manifest();
    let mut removed_files = Vec::new();
    entries.retain(|entry| {
        if entry.family.eq_ignore_ascii_case(family) {
            removed_files.push(entry.file.clone());
            false
        } else {
            true
        }
    });
    for file in removed_files {
        let _ = std::fs::remove_file(dir.join(file));
    }
    save_manifest(&entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_google_fonts_and_direct_url_formats() {
        assert_eq!(
            parse_font_request("Lora").unwrap(),
            FontRequest::GoogleFamilies(vec!["Lora".into()])
        );
        assert_eq!(
            parse_font_request("https://fonts.google.com/specimen/Merriweather").unwrap(),
            FontRequest::GoogleFamilies(vec!["Merriweather".into()])
        );
        assert_eq!(
            parse_font_request("https://fonts.google.com/specimen/EB+Garamond?query=eb").unwrap(),
            FontRequest::GoogleFamilies(vec!["EB Garamond".into()])
        );
        assert_eq!(
            parse_font_request(
                "https://fonts.google.com/share?selection.family=IBM+Plex+Serif:wght@400|Lora"
            )
            .unwrap(),
            FontRequest::GoogleFamilies(vec!["IBM Plex Serif".into(), "Lora".into()])
        );
        assert_eq!(
            parse_font_request(
                "https://fonts.googleapis.com/css2?family=Crimson+Pro:wght@400;600&family=Inter&display=swap"
            )
            .unwrap(),
            FontRequest::GoogleFamilies(vec!["Crimson Pro".into(), "Inter".into()])
        );
        assert_eq!(
            parse_font_request("https://example.com/fonts/OpenDyslexic-Regular.otf").unwrap(),
            FontRequest::DirectUrl("https://example.com/fonts/OpenDyslexic-Regular.otf".into())
        );
        // Pasted without https://, as embed code, as CSS, or from GitHub's file page.
        let lora = FontRequest::GoogleFamilies(vec!["Lora".into()]);
        for pasted in [
            "fonts.google.com/specimen/Lora",
            "Fonts.Google.com/specimen/Lora",
            "<link rel=\"preconnect\" href=\"https://fonts.googleapis.com\"> <link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin> <link href=\"https://fonts.googleapis.com/css2?family=Lora:ital,wght@0,400..700;1,400..700&amp;display=swap\" rel=\"stylesheet\">",
            "@import url('https://fonts.googleapis.com/css2?family=Lora:wght@400;700&display=swap');",
            "@import url(https://fonts.googleapis.com/css2?family=Lora:wght@400;700&display=swap);",
            "font-family: \"Lora\", serif;",
            "'Lora'",
            "Lora:wght@400",
        ] {
            assert_eq!(parse_font_request(pasted).unwrap(), lora, "{pasted}");
        }
        assert_eq!(
            parse_font_request(
                "https://github.com/google/fonts/blob/main/ofl/lora/Lora%5Bwght%5D.ttf"
            )
            .unwrap(),
            FontRequest::DirectUrl(
                "https://github.com/google/fonts/raw/main/ofl/lora/Lora%5Bwght%5D.ttf".into()
            )
        );
        assert_eq!(
            parse_font_request(
                "https://fonts.google.com/specimen/Lora https://fonts.google.com/specimen/Cardo"
            )
            .unwrap(),
            FontRequest::GoogleFamilies(vec!["Lora".into(), "Cardo".into()])
        );
        // As a text field leaves two lines.
        assert_eq!(
            parse_font_request(
                "https://fonts.google.com/specimen/Lorahttps://fonts.google.com/specimen/Cardo"
            )
            .unwrap(),
            FontRequest::GoogleFamilies(vec!["Lora".into(), "Cardo".into()])
        );
        assert!(is_link("fonts.google.com/specimen/Lora"));
        assert!(!is_link("M PLUS 1p"));
        assert!(parse_font_request("ftp://example.com/font.ttf").is_err());
        assert!(parse_font_request("   ").is_err());
        assert!(parse_font_request("http://example.com/font.ttf").is_err());
    }

    fn catalog_font(family: &str, styles: &[&str]) -> CatalogFont {
        CatalogFont {
            family: family.into(),
            fonts: styles
                .iter()
                .map(|style| ((*style).to_owned(), serde::de::IgnoredAny))
                .collect(),
        }
    }

    #[test]
    fn asks_google_for_the_style_closest_to_regular() {
        let axes = |styles: &[&str]| catalog_font("Any", styles).regular_axes();
        assert_eq!(axes(&["100", "400", "400i", "700"]), "wght@400");
        assert_eq!(axes(&["300", "500i", "700"]), "wght@300");
        assert_eq!(axes(&["700"]), "wght@700");
        assert_eq!(axes(&["400i"]), "ital,wght@1,400");
    }

    #[test]
    fn matches_font_names_however_they_are_typed() {
        for typed in ["eb garamond", "EBGaramond", "Eb-Garamond", "EB GARAMOND"] {
            assert_eq!(name_key(typed), name_key("EB Garamond"));
        }
        let catalog = [
            catalog_font("Lora", &["400"]),
            catalog_font("Merriweather", &["400"]),
            catalog_font("Merriweather Sans", &["400"]),
        ];
        assert_eq!(
            closest_family(&catalog, "merriwether"),
            Some("Merriweather")
        );
        assert_eq!(closest_family(&catalog, "Comic Sans"), None);
    }

    #[test]
    fn says_when_a_font_is_too_large_rather_than_invalid() {
        let mut bytes = vec![0; MAX_FONT_BYTES + 1];
        bytes[..4].copy_from_slice(&[0, 1, 0, 0]);
        let error = check_font_bytes(&bytes).unwrap_err().to_string();
        assert!(error.contains("too large"), "{error}");
    }

    #[test]
    fn extracts_ttf_url_from_google_css() {
        let css = "@font-face { font-family: 'Lora'; src: url(https://fonts.gstatic.com/s/lora/v37/test.ttf) format('truetype'); }";
        assert_eq!(
            extract_ttf_url(css).as_deref(),
            Some("https://fonts.gstatic.com/s/lora/v37/test.ttf")
        );
    }

    #[test]
    fn reads_sfnt_family_from_all_bundled_curated_fonts() {
        let cases: &[(&[u8], &str)] = &[
            (
                include_bytes!("../../../assets/fonts/literata/Literata-Regular.ttf"),
                "Literata",
            ),
            (
                include_bytes!("../../../assets/fonts/source-serif-4/SourceSerif4-Regular.ttf"),
                "Source Serif 4",
            ),
            (
                include_bytes!("../../../assets/fonts/newsreader/Newsreader-Regular.ttf"),
                "Newsreader",
            ),
            (
                include_bytes!("../../../assets/fonts/source-sans-3/SourceSans3-Regular.ttf"),
                "Source Sans 3",
            ),
            (
                include_bytes!(
                    "../../../assets/fonts/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-Regular.ttf"
                ),
                "Atkinson Hyperlegible Next",
            ),
            (
                include_bytes!("../../../assets/fonts/lexend/Lexend-Regular.ttf"),
                "Lexend",
            ),
        ];
        for (bytes, expected) in cases {
            assert!(is_valid_sfnt(bytes));
            assert_eq!(parse_sfnt_family(bytes).as_deref(), Some(*expected));
        }
        assert!(!is_valid_sfnt(b"not a font file"));
    }

    #[test]
    fn inline_picker_orders_fonts_by_recent_usage_and_caps_system_fonts() {
        let custom = vec![CustomFont {
            family: "Lora".into(),
            label: "Lora".into(),
            file: "lora.ttf".into(),
            source: FontSource::GoogleFonts,
        }];
        let system = vec![
            "Georgia".into(),
            "Helvetica".into(),
            "Iowan Old Style".into(),
            "Palatino".into(),
        ];

        // Fresh user with default Literata gets curated order + custom at end.
        let fresh = picker_fonts("Literata", &[], &custom, &system);
        assert_eq!(fresh[0].family, "Literata");
        assert!(fresh[0].selected);
        assert_eq!(fresh[1].family, "Source Serif 4");
        assert_eq!(fresh.last().unwrap().family, "Lora");

        // Recent usage promotes active + MRU fonts (curated, custom, system)
        // to the top, drops missing fonts, and caps installed system fonts at 3.
        let mut recent = Vec::new();
        for f in [
            "Palatino",
            "Iowan Old Style",
            "Helvetica",
            "Georgia",
            "Uninstalled Font",
            "Lora",
            "Lexend",
        ] {
            push_recent_font(&mut recent, f);
        }
        let ordered = picker_fonts("Lexend", &recent, &custom, &system);
        let families: Vec<&str> = ordered.iter().map(|f| f.family.as_str()).collect();
        assert_eq!(
            &families[..5],
            &["Lexend", "Lora", "Georgia", "Helvetica", "Iowan Old Style"]
        );
        assert!(ordered[0].selected);
        assert!(!families.contains(&"Uninstalled Font"));
        // 4th recent system font ("Palatino") is omitted so the popover stays short.
        assert!(!families.contains(&"Palatino"));
        // Unused curated fonts still follow in default order.
        assert_eq!(families[5], "Literata");
    }

    #[gpui::test]
    fn an_added_font_is_there_next_launch_until_removed(cx: &mut gpui::TestAppContext) {
        let folder =
            std::env::temp_dir().join(format!("unabridged-font-import-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let lexend: &[u8] = include_bytes!("../../../assets/fonts/lexend/Lexend-Regular.ttf");
        for weight in ["Bold", "Regular"] {
            std::fs::write(folder.join(format!("Lexend-{weight}.ttf")), lexend).unwrap();
        }
        assert_eq!(import_local_paths(&[folder]).unwrap().len(), 1);
        let kept = load_manifest();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].family, "Lexend");
        let file = fonts_dir().unwrap().join(&kept[0].file);
        assert_eq!(std::fs::read(&file).unwrap(), lexend);
        remove_custom_font("Lexend").unwrap();
        assert!(load_manifest().is_empty() && !file.exists());
        cx.update(|cx| {
            assert_eq!(resolve_available_font("Lexend", cx), "Lexend");
            assert_eq!(
                resolve_available_font("A Font Since Removed", cx),
                "Literata"
            );
        });
    }
}
