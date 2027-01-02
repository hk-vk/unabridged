//! Read along: on-device transcripts of the playing chapter.
//!
//! Uses Apple's SpeechAnalyzer helper on macOS 26+ for the languages it's best
//! at, and a downloaded language pack or Whisper model for the rest. Finished
//! chapters are cached per account and engine.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::phrases::{self, Phrase};

/// One recognised sentence, with absolute book times in seconds.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Line {
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// When each whitespace-separated word of `text` is spoken (start, end).
    /// Empty when the engine didn't say, or in transcripts saved before
    /// these were kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<(f64, f64)>,
}

/// Where a chapter's read-along stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Checking,
    /// The selected engine needs a one-time model download.
    NeedsModel,
    Downloading(f32),
    /// A streamed book: fetching this chapter's audio from Audible first.
    Fetching(f32),
    Transcribing,
    Ready,
    Failed(String),
    /// This Mac cannot transcribe (no helper, or macOS before 26).
    Unsupported(String),
}

/// A chapter's transcript in progress, shared with the worker thread.
pub struct Job {
    pub phase: Phase,
    /// What is shown: the sentences, broken into phrases.
    pub lines: Vec<Phrase>,
    /// How many lines were spliced onto the front of `lines` once the audio
    /// before the playhead finished, so views can keep their scroll steady.
    pub prepended: usize,
}

pub type SharedJob = Arc<Mutex<Job>>;

/// Says when work for a job should stop: nobody shows it any more (the
/// listener moved to another chapter or book, so read along dropped it).
type Stop<'a> = &'a dyn Fn() -> bool;

/// The error a stopped job's work returns; it's never shown.
const STOPPED: &str = "Stopped";

/// Whether the read along holding `job` has let go of it, leaving only the
/// worker thread's reference.
fn abandoned(job: &SharedJob) -> bool {
    Arc::strong_count(job) <= 1
}

/// The Apple helper is built for macOS 26: older systems won't start it at
/// all, so they count as having none and read along uses Whisper.
fn helper() -> Option<PathBuf> {
    if !macos_at_least(26) {
        return None;
    }
    let path = std::env::current_exe()
        .ok()?
        .parent()?
        .join("ba-transcribe");
    path.is_file().then_some(path)
}

/// Whether this Mac runs macOS `major` or later (read once, from
/// `kern.osproductversion`). Unknown counts as yes, as before this check.
fn macos_at_least(major: u32) -> bool {
    static MAJOR: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    MAJOR
        .get_or_init(|| {
            let output = std::process::Command::new("/usr/sbin/sysctl")
                .args(["-n", "kern.osproductversion"])
                .output()
                .ok()?;
            major_version(&String::from_utf8_lossy(&output.stdout))
        })
        .is_none_or(|found| found >= major)
}

fn major_version(version: &str) -> Option<u32> {
    version.trim().split('.').next()?.parse().ok()
}

const UNSUPPORTED: &str = "Read along needs macOS 26 or later.";

/// The on-device engine selected for a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// Apple's SpeechAnalyzer helper.
    Apple,
    /// A downloadable TinyASR language pack.
    Pack,
    /// Downloadable open Whisper model.
    Whisper,
}

/// Which engine the listener picked in Settings (or in read along).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Preference {
    /// The best of what this computer has for the language, and the smallest
    /// download where it has nothing: see [`choose`].
    #[default]
    Automatic,
    /// Apple's, chosen on purpose. A book in a language it doesn't know is
    /// read as with Automatic rather than not at all.
    Apple,
    /// Whisper for every book in a language it knows.
    Whisper,
    /// Language packs for every book in a language they know.
    Packs,
}

impl Preference {
    const ALL: [Self; 4] = [Self::Automatic, Self::Apple, Self::Whisper, Self::Packs];
}

static PREFERENCE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static CLEAR_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CACHE_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn clear_generation() -> u64 {
    CLEAR_GENERATION.load(std::sync::atomic::Ordering::Acquire)
}

/// Monotonic version bumped whenever cached transcripts or speech engine/pack
/// availability changes, so UI code can avoid redundant disk checks per frame.
pub fn cache_version() -> u64 {
    CACHE_VERSION.load(std::sync::atomic::Ordering::Acquire)
}

pub fn bump_cache_version() {
    CACHE_VERSION.fetch_add(1, std::sync::atomic::Ordering::Release);
}

pub fn preference() -> Preference {
    Preference::ALL
        .get(PREFERENCE.load(std::sync::atomic::Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or_default()
}

/// Uses `preference` from the next read along on. The caller starts the
/// chapter's read along again.
pub fn set_preference(preference: Preference) {
    let index = Preference::ALL
        .iter()
        .position(|p| *p == preference)
        .unwrap_or(0);
    PREFERENCE.store(index as u8, std::sync::atomic::Ordering::Relaxed);
    bump_cache_version();
}

static WORD_BY_WORD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Breaks sentences into short lines from the next read along on, or keeps
/// them whole. The caller starts the chapter's read along again.
pub fn set_word_by_word(on: bool) {
    WORD_BY_WORD.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Testing: `UNABRIDGED_READ_ALONG_ENGINE=whisper` (or `apple`, `pack`) picks
/// the engine, whatever Settings say.
fn forced() -> Option<Engine> {
    match std::env::var("UNABRIDGED_READ_ALONG_ENGINE").as_deref() {
        Ok("whisper") => Some(Engine::Whisper),
        Ok("apple") => Some(Engine::Apple),
        Ok("pack") => Some(Engine::Pack),
        _ => None,
    }
}

/// What this computer can read a language with.
#[derive(Clone, Copy, Debug, Default)]
struct Offers {
    /// Apple's helper knows it.
    apple: bool,
    /// And reads it better than a language pack does.
    apple_leads: bool,
    /// A language pack reads it.
    pack: bool,
    pack_here: bool,
    /// Whisper reads it well enough to follow.
    whisper: bool,
    whisper_here: bool,
}

impl Offers {
    fn of(locale: &str, apple: bool) -> Self {
        let pack = crate::packs::pack_for(locale);
        let whisper = crate::whisper::language(locale).is_ok();
        Self {
            apple,
            apple_leads: apple_leads(locale),
            pack: pack.is_some(),
            pack_here: pack.is_some_and(crate::packs::installed),
            whisper,
            whisper_here: whisper && crate::whisper::installed(crate::whisper::selected()),
        }
    }
}

/// The languages Apple's transcriber makes fewer mistakes in than a language
/// pack, by the benchmark TinyASR publishes with its packs. Apple's scores in
/// the Indian languages are far worse, and it has no Russian, Arabic, Turkish
/// or Polish at all.
fn apple_leads(locale: &str) -> bool {
    let language = locale.split('-').next().unwrap_or(locale);
    ["en", "es", "pt", "it", "fr", "de", "zh", "yue", "ja", "ko"].contains(&language)
}

/// Picks the engine. What the listener chose comes first, wherever it can read
/// the language. Otherwise the best engine that's already here: nobody is
/// asked to download something for a book this computer can read. With nothing
/// here, a language pack, as the smallest download.
fn choose(preference: Preference, offers: Offers) -> Engine {
    match preference {
        Preference::Apple if offers.apple => return Engine::Apple,
        Preference::Whisper if offers.whisper => return Engine::Whisper,
        Preference::Packs if offers.pack => return Engine::Pack,
        _ => {}
    }
    if offers.apple && (offers.apple_leads || !offers.pack) {
        Engine::Apple
    } else if offers.pack_here {
        Engine::Pack
    } else if offers.whisper_here {
        Engine::Whisper
    } else if offers.pack {
        Engine::Pack
    } else {
        Engine::Whisper
    }
}

/// Something the listener can add to read a book along with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Apple,
    Pack(&'static speech::Pack),
    Whisper(crate::whisper::Model),
}

impl Source {
    fn engine(self) -> Engine {
        match self {
            Self::Apple => Engine::Apple,
            Self::Pack(_) => Engine::Pack,
            Self::Whisper(_) => Engine::Whisper,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Apple => "Built-in speech",
            Self::Pack(_) => "Language pack",
            Self::Whisper(crate::whisper::Model::Small) => "Whisper Small",
            Self::Whisper(crate::whisper::Model::Turbo) => "Whisper Turbo",
        }
    }

    /// The download, and what sets it apart from the others for `locale`,
    /// unless it's the `only` one.
    pub fn note(self, locale: &str, only: bool) -> String {
        match self {
            Self::Apple => "Part of your Mac. macOS downloads the language once.".into(),
            Self::Pack(pack) => {
                let own = language_of(locale);
                let names = pack.names();
                let also = if names.len() > 1 {
                    let others = crate::packs::listed(names.into_iter().filter(|n| *n != own));
                    format!(" Also reads {others}.")
                } else {
                    String::new()
                };
                let smallest = if only { "" } else { " The smallest download." };
                format!("{} MB.{smallest}{also}", pack.megabytes())
            }
            Self::Whisper(model @ crate::whisper::Model::Small) => {
                format!("{} MB. The lighter Whisper model.", model.megabytes())
            }
            Self::Whisper(model @ crate::whisper::Model::Turbo) => format!(
                "{} MB. Good with accents and names, best on a fast computer.",
                model.megabytes()
            ),
        }
    }
}

/// Everything the listener can add for `locale`, the recommended one first.
/// Never waits for Apple's helper, as it's called while drawing.
pub fn sources(locale: &str) -> Vec<Source> {
    let apple = apple_known(locale) == Some(true);
    offered(Offers::of(locale, apple), crate::packs::pack_for(locale))
}

fn offered(offers: Offers, pack: Option<&'static speech::Pack>) -> Vec<Source> {
    let mut sources: Vec<Source> = pack.map(Source::Pack).into_iter().collect();
    if offers.apple {
        let at = usize::from(!offers.apple_leads).min(sources.len());
        sources.insert(at, Source::Apple);
    }
    if offers.whisper {
        sources.extend(crate::whisper::Model::choices().map(Source::Whisper));
    }
    sources
}

/// The preference that has `source` read `locale` once it's here: the one set
/// now if that will do, or else Automatic, or else `source`'s own.
pub fn preference_for(source: Source, locale: &str) -> Preference {
    let apple = apple_known(locale) == Some(true);
    settle(preference(), source, Offers::of(locale, apple))
}

fn settle(now: Preference, source: Source, mut offers: Offers) -> Preference {
    match source {
        Source::Apple => offers.apple = true,
        Source::Pack(_) => offers.pack_here = true,
        Source::Whisper(_) => offers.whisper_here = true,
    }
    let own = match source {
        Source::Apple => Preference::Apple,
        Source::Pack(_) => Preference::Packs,
        Source::Whisper(_) => Preference::Whisper,
    };
    [now, Preference::Automatic]
        .into_iter()
        .find(|preference| choose(*preference, offers) == source.engine())
        .unwrap_or(own)
}

/// The engine that reads `locale` along on this computer.
pub fn engine(locale: &str) -> Engine {
    forced().unwrap_or_else(|| {
        let preference = preference();
        let offers = Offers::of(locale, false);
        // Asking Apple's helper takes a moment, so only where its answer
        // could change anything.
        let ask = match preference {
            Preference::Apple => true,
            Preference::Whisper if offers.whisper => false,
            Preference::Packs if offers.pack => false,
            _ => offers.apple_leads || !offers.pack,
        };
        let apple = ask && apple_knows(locale);
        choose(preference, Offers { apple, ..offers })
    })
}

/// What reads `locale` along on this computer, down to the pack or model. A
/// job asks once and keeps to the answer, so a pack that comes or goes
/// meanwhile never has one engine's text saved as another's.
fn reader(locale: &str) -> Result<Source, String> {
    match engine(locale) {
        Engine::Apple => Ok(Source::Apple),
        Engine::Pack => crate::packs::pack_for(locale)
            .map(Source::Pack)
            .ok_or_else(|| "Read along does not support this book's language yet.".into()),
        Engine::Whisper => Ok(Source::Whisper(crate::whisper::selected())),
    }
}

/// Whether this Mac has Apple's helper at all (macOS 26 or later).
pub fn apple_available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| helper().is_some())
}

/// What the helper said about each locale. It doesn't depend on the
/// preference, so changing that needs nothing forgotten here.
fn apple_locales() -> &'static Mutex<std::collections::HashMap<String, bool>> {
    static LOCALES: std::sync::OnceLock<Mutex<std::collections::HashMap<String, bool>>> =
        std::sync::OnceLock::new();
    LOCALES.get_or_init(Mutex::default)
}

/// Whether Apple's helper can transcribe `locale`, asking it once per locale.
fn apple_knows(locale: &str) -> bool {
    if let Some(known) = apple_known(locale) {
        return known;
    }
    if !apple_available() {
        return false;
    }
    let mut unsupported = false;
    let result = run(&["status", locale], &|| false, |value| {
        unsupported = value["status"].as_str() == Some("unsupported");
    });
    let known = !(unsupported || result.as_ref().is_err_and(|error| error == UNSUPPORTED));
    if let Ok(mut locales) = apple_locales().lock() {
        locales.insert(locale.into(), known);
    }
    known
}

/// [`apple_knows`] without asking the helper, for the main thread: `None`
/// until something has asked about `locale`.
pub fn apple_known(locale: &str) -> Option<bool> {
    if !apple_available() {
        return Some(false);
    }
    apple_locales().lock().ok()?.get(locale).copied()
}

/// Runs the helper and hands each JSON line to `on_line`. A `{"error": …}`
/// line becomes the returned error.
fn run(
    args: &[&str],
    stop: Stop,
    mut on_line: impl FnMut(&serde_json::Value),
) -> Result<(), String> {
    if stop() {
        return Err(STOPPED.into());
    }
    let helper = helper().ok_or_else(|| UNSUPPORTED.to_string())?;
    let mut child = Command::new(helper)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| UNSUPPORTED.to_string())?;
    let mut error = None;
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if stop() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(STOPPED.into());
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            if let Some(message) = value.get("error").and_then(|e| e.as_str()) {
                error = Some(message.to_string());
            } else {
                on_line(&value);
            }
        }
    }
    let status = child.wait().map_err(|error| error.to_string())?;
    match error {
        Some(message) => Err(message),
        // Killed by dyld on an older macOS, for example.
        None if !status.success() => Err(UNSUPPORTED.into()),
        None => Ok(()),
    }
}

/// The speech model locale for a book's Audible `language` ("english",
/// "mandarin_chinese", …), using the store (`marketplace`, its display name,
/// such as "United Kingdom") to pick the regional variant where the language
/// has several.
///
/// Covers every language Apple's on-device transcriber offers (macOS 26), and
/// those there are language packs for.
/// `Err` holds the message to show for any other language, rather than
/// running the book through a model for the wrong language. A book with no
/// language is assumed to be English.
pub fn locale_for(language: Option<&str>, marketplace: &str) -> Result<&'static str, String> {
    let language = language
        .map(|l| l.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
        .filter(|l| !l.is_empty());
    let key = language.as_deref().unwrap_or("english");
    if let Some(locale) = match_locale(key, marketplace) {
        return Ok(locale);
    }
    // Fall back unlisted BCP-47 regional subtags (e.g. `en_nz`, `de_at`, `es_ar`, `fr_ch`)
    // to their primary language subtag.
    if let Some((primary, _)) = key.split_once('_')
        && let Some(locale) = match_locale(primary, marketplace)
    {
        return Ok(locale);
    }
    Err(format!(
        "Read along isn’t available for books in {} yet.",
        language_name(key)
    ))
}

fn match_locale(key: &str, marketplace: &str) -> Option<&'static str> {
    let locale = match key {
        "english" | "en" | "eng" => match marketplace {
            "United Kingdom" => "en-GB",
            "Australia" => "en-AU",
            "Canada" => "en-CA",
            "India" => "en-IN",
            _ => "en-US",
        },
        "en_us" => "en-US",
        "en_gb" | "en_uk" => "en-GB",
        "en_au" => "en-AU",
        "en_ca" => "en-CA",
        "en_in" => "en-IN",
        "french" | "fr" | "fra" | "fre" => match marketplace {
            "Canada" => "fr-CA",
            _ => "fr-FR",
        },
        "fr_fr" => "fr-FR",
        "fr_ca" => "fr-CA",
        "spanish" | "es" | "spa" => match marketplace {
            "Spain" => "es-ES",
            "United States" => "es-US",
            _ => "es-MX",
        },
        "es_es" => "es-ES",
        "es_us" => "es-US",
        "es_mx" => "es-MX",
        // Audible's Portuguese catalogue is mostly Brazilian.
        "portuguese" | "brazilian_portuguese" | "pt" | "por" | "pt_br" => "pt-BR",
        "european_portuguese" | "pt_pt" => "pt-PT",
        "german" | "de" | "deu" | "ger" | "de_de" => "de-DE",
        "italian" | "it" | "ita" | "it_it" => "it-IT",
        "japanese" | "ja" | "jpn" | "ja_jp" => "ja-JP",
        "korean" | "ko" | "kor" | "ko_kr" => "ko-KR",
        "chinese" | "mandarin_chinese" | "simplified_chinese" | "zh" | "zho" | "chi" | "zh_cn"
        | "zh_hans" => "zh-CN",
        "traditional_chinese" | "zh_tw" | "zh_hant" => "zh-TW",
        "cantonese" | "yue" | "yue_cn" | "zh_hk" => "yue-CN",
        "hindi" | "hi" | "hin" | "hi_in" => "hi-IN",
        "bengali" | "bangla" | "bn" | "ben" | "bn_in" => "bn-IN",
        "gujarati" | "gu" | "guj" | "gu_in" => "gu-IN",
        "kannada" | "kn" | "kan" | "kn_in" => "kn-IN",
        "kashmiri" | "ks" | "kas" | "ks_in" => "ks-IN",
        "maithili" | "mai" | "mai_in" => "mai-IN",
        "malayalam" | "ml" | "mal" | "ml_in" => "ml-IN",
        "marathi" | "mr" | "mar" | "mr_in" => "mr-IN",
        "nepali" | "ne" | "nep" | "ne_in" => "ne-IN",
        "odia" | "oriya" | "or" | "ori" | "or_in" => "or-IN",
        "punjabi" | "pa" | "pan" | "pa_in" => "pa-IN",
        "tamil" | "ta" | "tam" | "ta_in" => "ta-IN",
        "telugu" | "te" | "tel" | "te_in" => "te-IN",
        "urdu" | "ur" | "urd" | "ur_in" => "ur-IN",
        // These only have language packs, or Whisper for Catalan.
        "arabic" | "ar" | "ara" | "ar_sa" => "ar-SA",
        "russian" | "ru" | "rus" | "ru_ru" => "ru-RU",
        "ukrainian" | "uk" | "ukr" | "uk_ua" => "uk-UA",
        "dutch" | "nl" | "nld" | "dut" | "nl_nl" => "nl-NL",
        "polish" | "pl" | "pol" | "pl_pl" => "pl-PL",
        "turkish" | "tr" | "tur" | "tr_tr" => "tr-TR",
        "swedish" | "sv" | "swe" | "sv_se" => "sv-SE",
        "danish" | "da" | "dan" | "da_dk" => "da-DK",
        "norwegian" | "no" | "nor" | "nb" | "nob" | "norwegian_bokmal" | "no_no" => "no-NO",
        "finnish" | "fi" | "fin" | "fi_fi" => "fi-FI",
        "icelandic" | "is" | "isl" | "ice" | "is_is" => "is-IS",
        "afrikaans" | "af" | "afr" | "af_za" => "af-ZA",
        "catalan" | "ca" | "cat" | "ca_es" => "ca-ES",
        "czech" | "cs" | "ces" | "cze" | "cs_cz" => "cs-CZ",
        "slovak" | "sk" | "slk" | "slo" | "sk_sk" => "sk-SK",
        "hungarian" | "hu" | "hun" | "hu_hu" => "hu-HU",
        "romanian" | "ro" | "ron" | "rum" | "ro_ro" => "ro-RO",
        "bulgarian" | "bg" | "bul" | "bg_bg" => "bg-BG",
        "serbian" | "sr" | "srp" | "sr_rs" => "sr-RS",
        "croatian" | "hr" | "hrv" | "hr_hr" => "hr-HR",
        "bosnian" | "bs" | "bos" | "bs_ba" => "bs-BA",
        "slovene" | "sl" | "slv" | "slovenian" | "sl_si" => "sl-SI",
        "macedonian" | "mk" | "mkd" | "mac" | "mk_mk" => "mk-MK",
        "albanian" | "sq" | "sqi" | "alb" | "sq_al" => "sq-AL",
        "greek" | "el" | "ell" | "gre" | "el_gr" => "el-GR",
        "estonian" | "et" | "est" | "et_ee" => "et-EE",
        "latvian" | "lv" | "lav" | "lv_lv" => "lv-LV",
        "lithuanian" | "lt" | "lit" | "lt_lt" => "lt-LT",
        "belarusian" | "be" | "bel" | "be_by" => "be-BY",
        "hebrew" | "he" | "heb" | "iw" | "he_il" => "he-IL",
        "persian" | "fa" | "fas" | "per" | "farsi" | "fa_ir" => "fa-IR",
        "kurdish" | "ku" | "kur" | "ku_tr" => "ku-TR",
        "azerbaijani" | "az" | "aze" | "az_az" => "az-AZ",
        "armenian" | "hy" | "hye" | "arm" | "hy_am" => "hy-AM",
        "georgian" | "ka" | "kat" | "geo" | "ka_ge" => "ka-GE",
        "kazakh" | "kk" | "kaz" | "kk_kz" => "kk-KZ",
        "kyrgyz" | "ky" | "kir" | "ky_kg" => "ky-KG",
        "uzbek" | "uz" | "uzb" | "uz_uz" => "uz-UZ",
        "turkmen" | "tk" | "tuk" | "tk_tm" => "tk-TM",
        "tajik" | "tg" | "tgk" | "tg_tj" => "tg-TJ",
        "tatar" | "tt" | "tat" | "tt_ru" => "tt-RU",
        "bashkir" | "ba" | "bak" | "ba_ru" => "ba-RU",
        "mongolian" | "mn" | "mon" | "mn_mn" => "mn-MN",
        "vietnamese" | "vi" | "vie" | "vi_vn" => "vi-VN",
        "thai" | "th" | "tha" | "th_th" => "th-TH",
        "lao" | "lo" | "lo_la" => "lo-LA",
        "khmer" | "km" | "khm" | "cambodian" | "km_kh" => "km-KH",
        "burmese" | "my" | "mya" | "bur" | "my_mm" => "my-MM",
        "indonesian" | "id" | "ind" | "id_id" => "id-ID",
        "malay" | "ms" | "msa" | "may" | "ms_my" => "ms-MY",
        "sinhala" | "si" | "sin" | "sinhalese" | "si_lk" => "si-LK",
        "assamese" | "as" | "asm" | "as_in" => "as-IN",
        "amharic" | "am" | "amh" | "am_et" => "am-ET",
        _ => return None,
    };
    Some(locale)
}

/// The name of a speech language from [`locale_for`], as shown when macOS
/// needs to add it: "English (US)", "Malayalam".
pub fn speech_name(locale: &str) -> &'static str {
    match locale {
        "en-US" => "English (US)",
        "en-GB" => "English (UK)",
        "en-AU" => "English (Australia)",
        "en-CA" => "English (Canada)",
        "en-IN" => "English (India)",
        "fr-FR" => "French",
        "fr-CA" => "French (Canada)",
        "es-ES" => "Spanish (Spain)",
        "es-US" => "Spanish (US)",
        "es-MX" => "Spanish (Mexico)",
        "pt-BR" => "Portuguese (Brazil)",
        "pt-PT" => "Portuguese (Portugal)",
        "de-DE" => "German",
        "it-IT" => "Italian",
        "ja-JP" => "Japanese",
        "ko-KR" => "Korean",
        "zh-CN" => "Chinese (Simplified)",
        "zh-TW" => "Chinese (Traditional)",
        "yue-CN" => "Cantonese",
        "hi-IN" => "Hindi",
        "bn-IN" => "Bengali",
        "gu-IN" => "Gujarati",
        "kn-IN" => "Kannada",
        "ks-IN" => "Kashmiri",
        "mai-IN" => "Maithili",
        "ml-IN" => "Malayalam",
        "mr-IN" => "Marathi",
        "ne-IN" => "Nepali",
        "or-IN" => "Odia",
        "pa-IN" => "Punjabi",
        "ta-IN" => "Tamil",
        "te-IN" => "Telugu",
        "ur-IN" => "Urdu",
        "ar-SA" => "Arabic",
        "ru-RU" => "Russian",
        "uk-UA" => "Ukrainian",
        "nl-NL" => "Dutch",
        "pl-PL" => "Polish",
        "tr-TR" => "Turkish",
        "sv-SE" => "Swedish",
        "da-DK" => "Danish",
        "no-NO" => "Norwegian",
        "fi-FI" => "Finnish",
        "is-IS" => "Icelandic",
        "af-ZA" => "Afrikaans",
        "ca-ES" => "Catalan",
        "cs-CZ" => "Czech",
        "sk-SK" => "Slovak",
        "hu-HU" => "Hungarian",
        "ro-RO" => "Romanian",
        "bg-BG" => "Bulgarian",
        "sr-RS" => "Serbian",
        "hr-HR" => "Croatian",
        "bs-BA" => "Bosnian",
        "sl-SI" => "Slovenian",
        "mk-MK" => "Macedonian",
        "sq-AL" => "Albanian",
        "el-GR" => "Greek",
        "et-EE" => "Estonian",
        "lv-LV" => "Latvian",
        "lt-LT" => "Lithuanian",
        "be-BY" => "Belarusian",
        "he-IL" => "Hebrew",
        "fa-IR" => "Persian",
        "ku-TR" => "Kurdish",
        "az-AZ" => "Azerbaijani",
        "hy-AM" => "Armenian",
        "ka-GE" => "Georgian",
        "kk-KZ" => "Kazakh",
        "ky-KG" => "Kyrgyz",
        "uz-UZ" => "Uzbek",
        "tk-TM" => "Turkmen",
        "tg-TJ" => "Tajik",
        "tt-RU" => "Tatar",
        "ba-RU" => "Bashkir",
        "mn-MN" => "Mongolian",
        "vi-VN" => "Vietnamese",
        "th-TH" => "Thai",
        "lo-LA" => "Lao",
        "km-KH" => "Khmer",
        "my-MM" => "Burmese",
        "id-ID" => "Indonesian",
        "ms-MY" => "Malay",
        "si-LK" => "Sinhala",
        "as-IN" => "Assamese",
        "am-ET" => "Amharic",
        _ => "this language",
    }
}

/// The language alone, for a pack that reads all its regions: "English".
pub fn language_of(locale: &str) -> &'static str {
    let name = speech_name(locale);
    name.split(" (").next().unwrap_or(name)
}

/// "mandarin_chinese" → "Mandarin Chinese".
fn language_name(language: &str) -> String {
    language
        .split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A read-along that can't run for this book, showing `message`.
pub fn unavailable(message: String) -> SharedJob {
    empty(Phase::Unsupported(message))
}

/// A read-along in `phase`, with nothing written yet.
pub fn empty(phase: Phase) -> SharedJob {
    Arc::new(Mutex::new(Job {
        phase,
        lines: Vec::new(),
        prepended: 0,
    }))
}

/// `Transcripts/<asin>/<locale>/<start-ms>.json`: one transcript per
/// language, so a chapter transcribed with the wrong language's model is
/// never shown once the right one is in use.
fn cache_path(
    source: Source,
    key: &str,
    asin: &str,
    locale: &str,
    start_ms: u64,
) -> Option<PathBuf> {
    Some(
        transcripts_directory(key)?
            .join(match source {
                Source::Apple => "apple".into(),
                Source::Pack(pack) => format!("pack-{}-{}", pack.id, pack.code(locale)?),
                Source::Whisper(model) => format!(
                    "whisper-{}-{}",
                    model.id(),
                    crate::whisper::language(locale).ok()?
                ),
            })
            .join(asin)
            .join(locale)
            .join(format!("{start_ms}.json")),
    )
}

/// Before transcripts were kept per language they sat directly under the
/// book, and every one came from the English (US) model.
fn legacy_cache_path(key: &str, asin: &str, start_ms: u64) -> Option<PathBuf> {
    Some(
        transcripts_directory(key)?
            .join(asin)
            .join(format!("{start_ms}.json")),
    )
}

fn transcripts_directory(key: &str) -> Option<PathBuf> {
    Some(
        crate::backend::books_directory(key)?
            .parent()?
            .join("Transcripts"),
    )
}

/// The preferred source for `locale` without asking Apple's helper (safe on main thread).
fn preferred_source(locale: &str) -> Option<Source> {
    let engine = forced().unwrap_or_else(|| {
        let offers = Offers::of(locale, apple_known(locale) != Some(false));
        choose(preference(), offers)
    });
    match engine {
        Engine::Apple => Some(Source::Apple),
        Engine::Pack => crate::packs::pack_for(locale).map(Source::Pack),
        Engine::Whisper => Some(Source::Whisper(crate::whisper::selected())),
    }
}

/// Counts `(cached, total)` chapters already cached on the currently preferred
/// engine/pack, resolving `preferred_source` once for the entire book.
pub fn book_cached_counts(
    key: &str,
    asin: &str,
    locale: &str,
    start_ms_list: &[u64],
) -> (usize, usize) {
    let total = start_ms_list.len();
    if total == 0 {
        return (0, 0);
    }
    let Some(source) = preferred_source(locale) else {
        return (0, total);
    };
    let done = start_ms_list
        .iter()
        .filter(|&&start_ms| {
            if cache_path(source, key, asin, locale, start_ms).is_some_and(|p| p.is_file()) {
                return true;
            }
            if source == Source::Apple {
                let older = transcripts_directory(key)
                    .map(|dir| dir.join(asin).join(locale).join(format!("{start_ms}.json")));
                let oldest = (locale == "en-US")
                    .then(|| legacy_cache_path(key, asin, start_ms))
                    .flatten();
                return older.is_some_and(|p| p.is_file()) || oldest.is_some_and(|p| p.is_file());
            }
            false
        })
        .count();
    (done, total)
}

fn remove_chapter_files(path: PathBuf) {
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("partial.json"));
    let _ = std::fs::remove_file(path.with_extension("partial.tmp"));
}

/// Deletes cached transcripts (and partials) for a single chapter across all engines.
pub fn clear_chapter(key: &str, asin: &str, locale: &str, start_ms: u64) {
    CLEAR_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Release);
    let all = [Engine::Apple, Engine::Pack, Engine::Whisper];
    for source in sources_of(&all, locale) {
        if let Some(path) = cache_path(source, key, asin, locale, start_ms) {
            remove_chapter_files(path);
        }
    }
    if let Some(dir) = transcripts_directory(key) {
        remove_chapter_files(dir.join(asin).join(locale).join(format!("{start_ms}.json")));
    }
    if locale == "en-US"
        && let Some(path) = legacy_cache_path(key, asin, start_ms)
    {
        remove_chapter_files(path);
    }
    bump_cache_version();
}

/// Deletes all cached chapter transcripts (and partials) for a book in `locale`.
pub fn clear_book(key: &str, asin: &str, locale: &str) {
    CLEAR_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Release);
    let all = [Engine::Apple, Engine::Pack, Engine::Whisper];
    for source in sources_of(&all, locale) {
        if let Some(chapter_dir) =
            cache_path(source, key, asin, locale, 0).and_then(|p| p.parent().map(PathBuf::from))
        {
            let _ = std::fs::remove_dir_all(chapter_dir);
        }
    }
    if let Some(dir) = transcripts_directory(key) {
        let _ = std::fs::remove_dir_all(dir.join(asin).join(locale));
        if locale == "en-US"
            && let Ok(entries) = std::fs::read_dir(dir.join(asin))
        {
            for entry in entries.flatten() {
                if entry.path().is_file() {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    bump_cache_version();
}

/// Clears transcripts written by engines or superseded packs other than the
/// current preferred source (e.g. old `en-ru-uk` after upgrading to `en`, or
/// older Whisper files when upgrading to a Pack) so `Transcribe whole book`
/// upgrades those chapters while keeping chapters already on the current engine.
pub fn clear_outdated_chapters(key: &str, asin: &str, locale: &str) {
    let Some(current) = preferred_source(locale) else {
        return;
    };
    CLEAR_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Release);
    let all = [Engine::Apple, Engine::Pack, Engine::Whisper];
    for source in sources_of(&all, locale)
        .into_iter()
        .filter(|s| *s != current)
    {
        if let Some(chapter_dir) =
            cache_path(source, key, asin, locale, 0).and_then(|p| p.parent().map(PathBuf::from))
        {
            let _ = std::fs::remove_dir_all(chapter_dir);
        }
    }
    if current != Source::Apple
        && let Some(dir) = transcripts_directory(key)
    {
        let _ = std::fs::remove_dir_all(dir.join(asin).join(locale));
        if locale == "en-US"
            && let Ok(entries) = std::fs::read_dir(dir.join(asin))
        {
            for entry in entries.flatten() {
                if entry.path().is_file() {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    bump_cache_version();
}

/// A chapter transcribed before, and the engine that did it.
fn cached(key: &str, asin: &str, locale: &str, start_ms: u64) -> Option<(Engine, Vec<Line>)> {
    let read = |path: PathBuf| -> Option<Vec<Line>> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    };
    // An engine picked in Settings reads the chapter again unless it was the
    // one that read it. With Automatic any engine's transcript will do, so a
    // new kind of engine never throws away what the last one wrote. Apple's
    // helper isn't asked about the language here, as this runs on the main
    // thread.
    let only = |engine: Engine| [engine].to_vec();
    let offers = Offers::of(locale, apple_known(locale) != Some(false));
    let engines = match (forced(), preference()) {
        (Some(engine), _) => only(engine),
        (None, Preference::Automatic) => {
            let first = choose(Preference::Automatic, offers);
            let mut engines = [Engine::Apple, Engine::Pack, Engine::Whisper].to_vec();
            engines.sort_by_key(|engine| *engine != first);
            engines
        }
        (None, picked) => only(choose(picked, offers)),
    };
    sources_of(&engines, locale).into_iter().find_map(|source| {
        let engine = source.engine();
        // Transcripts saved before they were kept per engine came from Apple's.
        let older = (engine == Engine::Apple).then(|| {
            let directory = transcripts_directory(key)?;
            let file = format!("{start_ms}.json");
            Some(directory.join(asin).join(locale).join(file))
        });
        let oldest = (engine == Engine::Apple && locale == "en-US")
            .then(|| legacy_cache_path(key, asin, start_ms));
        cache_path(source, key, asin, locale, start_ms)
            .into_iter()
            .chain(older.flatten())
            .chain(oldest.flatten())
            .find_map(read)
            .map(|lines| (engine, lines))
    })
}

/// Everything of `engines` that could have written `locale` down before.
/// Several packs can read one language, and adding another doesn't make the
/// text from the first any worse.
fn sources_of(engines: &[Engine], locale: &str) -> Vec<Source> {
    let mut sources = Vec::new();
    for engine in engines {
        match engine {
            Engine::Apple => sources.push(Source::Apple),
            Engine::Whisper => sources.push(Source::Whisper(crate::whisper::selected())),
            Engine::Pack => {
                let first = crate::packs::pack_for(locale);
                let others = speech::packs_for(locale).filter(|pack| Some(*pack) != first);
                sources.extend(first.into_iter().chain(others).map(Source::Pack));
            }
        }
    }
    sources
}

fn store(source: Source, span: &Span, lines: &[Line]) {
    if let Some(path) = cache_path(source, &span.key, &span.asin, span.locale, span.start_ms())
        && let Some(parent) = path.parent()
        && std::fs::create_dir_all(parent).is_ok()
        && let Ok(bytes) = serde_json::to_vec(lines)
    {
        let _ = std::fs::write(path, bytes);
    }
}

fn set_phase(job: &SharedJob, phase: Phase) {
    if let Ok(mut job) = job.lock() {
        job.phase = phase;
    }
}

/// Where a streamed chapter's audio is prefetched from before transcription.
#[derive(Clone)]
pub enum StreamAudio {
    /// Audible single-file encrypted range stream.
    Audible(Arc<crate::streaming::Stream>),
    /// Audiobookshelf single-file range stream with sparse disk cache.
    AbsSingle(Arc<crate::abs::AbsStream>),
    /// Audiobookshelf multi-file stream (one cached file per track).
    AbsMulti(Arc<crate::abs::AbsMultiStream>),
}

/// A span of audio to transcribe, in seconds.
#[derive(Clone)]
pub struct Span {
    pub key: String,
    pub asin: String,
    pub audio: PathBuf,
    pub start: f64,
    pub end: f64,
    pub locale: &'static str,
    /// For a streamed book, where to fetch `audio` from: it's the stream
    /// cache, which only holds what has been fetched.
    pub stream: Option<StreamAudio>,
    /// Book metadata used to bias proper nouns and spellings during Read along.
    pub book: crate::enrichment::BookInfo,
}

impl Span {
    fn start_ms(&self) -> u64 {
        (self.start * 1000.) as u64
    }
}

/// Makes sure a streamed span's audio for `from..to` is on this Mac,
/// reporting progress into `job`. Nothing to do for a download.
/// A long stretch is fetched a few minutes at a time, checking `stop`
/// between pieces.
fn fetch(
    span: &Span,
    from: f64,
    to: f64,
    job: Option<&SharedJob>,
    stop: Stop,
) -> Result<(), String> {
    let Some(stream) = &span.stream else {
        return Ok(());
    };
    let pieces = fetch_pieces(from, to);
    let count = pieces.len().max(1) as f32;
    for (index, (from, to)) in pieces.into_iter().enumerate() {
        if stop() {
            return Err(STOPPED.into());
        }
        let job = job.cloned();
        let progress = move |fraction: f32| {
            if let Some(job) = &job {
                set_phase(job, Phase::Fetching((index as f32 + fraction) / count));
            }
        };
        progress(0.);
        match stream {
            StreamAudio::Audible(audible) => {
                audible
                    .prefetch(from, to, &progress)
                    .map_err(|error| format!("Couldn’t get this chapter from Audible: {error}"))?;
            }
            StreamAudio::AbsSingle(abs) => {
                abs.prefetch_time(from, to, &progress).map_err(|error| {
                    format!("Couldn’t get this chapter from Audiobookshelf: {error}")
                })?;
            }
            StreamAudio::AbsMulti(multi) => {
                let tracks = multi.tracks_overlapping(from, to);
                let tcount = tracks.len().max(1) as f32;
                for (ti, (track_idx, local_from, local_to)) in tracks.into_iter().enumerate() {
                    if stop() {
                        return Err(STOPPED.into());
                    }
                    let track = multi.open_track(track_idx).map_err(|error| {
                        format!("Couldn’t get this chapter from Audiobookshelf: {error}")
                    })?;
                    let sub_progress = |f: f32| progress((ti as f32 + f) / tcount);
                    track
                        .prefetch_time(local_from, local_to, &sub_progress)
                        .map_err(|error| {
                            format!("Couldn’t get this chapter from Audiobookshelf: {error}")
                        })?;
                }
            }
        }
    }
    Ok(())
}

/// `from..to` in stretches of at most [`STREAM_CHUNK`].
fn fetch_pieces(from: f64, to: f64) -> Vec<(f64, f64)> {
    let mut pieces = Vec::new();
    let mut cursor = from;
    while cursor < to {
        let end = (cursor + STREAM_CHUNK).min(to);
        pieces.push((cursor, end));
        cursor = end;
    }
    pieces
}

/// Transcribes `from..to` of the span's audio, handing each finished line,
/// as the model wrote it, to `on_line`. `background` work yields to read
/// along. Returns the lines too.
#[allow(clippy::too_many_arguments)]
fn transcribe(
    span: &Span,
    source: Source,
    context: &speech::BookContext,
    from: f64,
    to: f64,
    stop: Stop,
    background: bool,
    mut on_line: impl FnMut(Line),
) -> Result<Vec<Line>, String> {
    if let Some(StreamAudio::AbsSingle(abs)) = &span.stream
        && let Some((slice_path, slice_offset)) = abs.extract_mp3_slice(from, to)
    {
        let mut segment = span.clone();
        segment.audio = slice_path.clone();
        let local_from = (from - slice_offset).max(0.);
        let local_to = (to - slice_offset).max(local_from + 0.1);
        let mut lines = Vec::new();
        let res = transcribe_file(
            &segment,
            source,
            context,
            local_from,
            local_to,
            stop,
            background,
            |mut line| {
                line.start += slice_offset;
                line.end += slice_offset;
                for (start, end) in &mut line.words {
                    *start += slice_offset;
                    *end += slice_offset;
                }
                lines.push(line.clone());
                on_line(line);
            },
        );
        let _ = std::fs::remove_file(slice_path);
        return res.map(|_| lines);
    }
    if let Some(StreamAudio::AbsMulti(multi)) = &span.stream {
        let mut lines = Vec::new();
        for (track_idx, local_from, local_to) in multi.tracks_overlapping(from, to) {
            let offset = multi.track_start_secs(track_idx);
            let track = multi
                .open_track(track_idx)
                .map_err(|error| format!("Couldn’t open track from Audiobookshelf: {error}"))?;
            if let Some((slice_path, slice_offset)) = track.extract_mp3_slice(local_from, local_to)
            {
                let mut segment = span.clone();
                segment.audio = slice_path.clone();
                let sf = (local_from - slice_offset).max(0.);
                let st = (local_to - slice_offset).max(sf + 0.1);
                let total_offset = offset + slice_offset;
                let res = transcribe_file(
                    &segment,
                    source,
                    context,
                    sf,
                    st,
                    stop,
                    background,
                    |mut line| {
                        line.start += total_offset;
                        line.end += total_offset;
                        for (start, end) in &mut line.words {
                            *start += total_offset;
                            *end += total_offset;
                        }
                        lines.push(line.clone());
                        on_line(line);
                    },
                );
                let _ = std::fs::remove_file(slice_path);
                res?;
                continue;
            }
            let mut segment = span.clone();
            segment.audio = track.cache_path().to_path_buf();
            transcribe_file(
                &segment,
                source,
                context,
                local_from,
                local_to,
                stop,
                background,
                |mut line| {
                    line.start += offset;
                    line.end += offset;
                    for (start, end) in &mut line.words {
                        *start += offset;
                        *end += offset;
                    }
                    lines.push(line.clone());
                    on_line(line);
                },
            )?;
        }
        return Ok(lines);
    }
    if span.stream.is_none()
        && let Ok(asin) = audible::Asin::new(span.asin.clone())
    {
        let parts = if crate::abs::is_abs(&asin) {
            crate::abs::joined(&asin)
        } else {
            crate::local::parts(&asin)
        };
        if !parts.is_empty() {
            let mut lines = Vec::new();
            for part in parts {
                let offset = part.start_ms as f64 / 1000.;
                let end = offset + part.length_ms as f64 / 1000.;
                if from >= end || to <= offset {
                    continue;
                }
                let mut segment = span.clone();
                segment.audio = part.path;
                transcribe_file(
                    &segment,
                    source,
                    context,
                    (from - offset).max(0.),
                    to.min(end) - offset,
                    stop,
                    background,
                    |mut line| {
                        line.start += offset;
                        line.end += offset;
                        for (start, end) in &mut line.words {
                            *start += offset;
                            *end += offset;
                        }
                        lines.push(line.clone());
                        on_line(line);
                    },
                )?;
            }
            return Ok(lines);
        }
    }
    transcribe_file(span, source, context, from, to, stop, background, on_line)
}

#[allow(clippy::too_many_arguments)]
fn transcribe_file(
    span: &Span,
    source: Source,
    context: &speech::BookContext,
    from: f64,
    to: f64,
    stop: Stop,
    background: bool,
    mut on_line: impl FnMut(Line),
) -> Result<Vec<Line>, String> {
    if source != Source::Apple {
        let (audio, locale) = (&span.audio, span.locale);
        let removing = || matches!(source, Source::Pack(pack) if crate::packs::removing(pack));
        return match source {
            Source::Pack(pack) => {
                let range = from..to;
                crate::packs::transcribe(
                    pack,
                    audio,
                    range,
                    locale,
                    context,
                    background,
                    stop,
                    &mut on_line,
                )
            }
            Source::Whisper(model) if background => {
                let prompt = context.whisper_prompt(220);
                crate::whisper::prefetch(
                    model,
                    audio,
                    from,
                    to,
                    locale,
                    prompt.as_deref(),
                    stop,
                    &mut on_line,
                )
            }
            Source::Whisper(model) => {
                let prompt = context.whisper_prompt(220);
                crate::whisper::transcribe(
                    model,
                    audio,
                    from,
                    to,
                    locale,
                    prompt.as_deref(),
                    stop,
                    &mut on_line,
                )
            }
            Source::Apple => unreachable!("read by Apple's helper below"),
        }
        .map_err(|error| {
            if stop() || removing() {
                STOPPED.into()
            } else {
                error.to_string()
            }
        });
    }
    let mut lines = Vec::new();
    let audio = span.audio.to_string_lossy().to_string();
    let (start, end) = (format!("{from:.3}"), format!("{to:.3}"));
    run(
        &["transcribe", &audio, &start, &end, span.locale],
        stop,
        |value| {
            let text = value["text"].as_str().unwrap_or_default().to_string();
            let line = Line {
                start: value["start"].as_f64().unwrap_or(0.),
                end: value["end"].as_f64().unwrap_or(0.),
                words: word_times(&text, &value["words"]),
                text,
            };
            lines.push(line.clone());
            on_line(line);
        },
    )?;
    Ok(lines)
}

/// Times for each whitespace-separated word of `text`, from the helper's
/// `[["It", 12.3, 12.5], …]`. Its pieces don't always match the words
/// (punctuation can stand alone), so they are matched letter by letter.
/// Empty if the letters don't add up.
fn word_times(text: &str, pieces: &serde_json::Value) -> Vec<(f64, f64)> {
    let mut letters = Vec::new();
    for piece in pieces.as_array().into_iter().flatten() {
        let (Some(word), Some(start), Some(end)) =
            (piece[0].as_str(), piece[1].as_f64(), piece[2].as_f64())
        else {
            return Vec::new();
        };
        let count = word.chars().filter(|ch| !ch.is_whitespace()).count();
        letters.extend(std::iter::repeat_n((start, end), count));
    }
    let mut at = 0;
    let times: Option<Vec<_>> = text
        .split_whitespace()
        .map(|word| {
            let first = letters.get(at)?.0;
            at += word.chars().count();
            Some((first, letters.get(at - 1)?.1))
        })
        .collect();
    times.filter(|_| at == letters.len()).unwrap_or_default()
}

/// How far before the playhead transcription starts, so the sentence being
/// spoken is caught whole without spending the first seconds on old lines.
const LEAD_IN: f64 = 6.;
/// First streamed stretch fetched and transcribed before the rest of the
/// chapter, so the visible lines around the playhead appear within seconds.
const STREAM_FIRST_WINDOW: f64 = 24.;
/// Follow-up streamed stretches fetched and transcribed in the background.
const STREAM_CHUNK: f64 = 120.;
/// A leftover tail shorter than this is folded into the previous stretch.
const STREAM_MIN_TAIL: f64 = 20.;

/// Where to start transcribing a chapter when listening from `playhead`:
/// just before it, or the chapter start when the playhead is near it.
fn split_point(span: &Span, playhead: f64) -> f64 {
    let split = (playhead - LEAD_IN).clamp(span.start, span.end);
    if split - span.start < LEAD_IN * 2. {
        span.start
    } else {
        split
    }
}

/// Splits a streamed range `from..to` into a short first stretch (for fast
/// first-page visibility) followed by background stretches for the rest.
fn stream_windows(from: f64, to: f64) -> Vec<(f64, f64)> {
    if !from.is_finite() || !to.is_finite() || to <= from {
        return Vec::new();
    }
    if to - from <= STREAM_FIRST_WINDOW + STREAM_MIN_TAIL {
        return vec![(from, to)];
    }
    let mut windows = Vec::new();
    let first_end = from + STREAM_FIRST_WINDOW;
    windows.push((from, first_end));
    let mut cursor = first_end;
    while cursor < to {
        if to - cursor <= STREAM_CHUNK + STREAM_MIN_TAIL {
            windows.push((cursor, to));
            break;
        }
        let end = cursor + STREAM_CHUNK;
        windows.push((cursor, end));
        cursor = end;
    }
    windows
}

/// The cache keeps what the model wrote; this is what read along shows.
/// Apple's Malayalam model writes Manglish, so it goes back into Malayalam
/// script here (and improving the conversion never needs a re-transcribe).
/// Sentences are broken into phrases here for the same reason, when read
/// along follows word by word.
fn for_display(locale: &str, engine: Engine, terms: &[String], mut line: Line) -> Vec<Phrase> {
    if locale == "ml-IN" && engine == Engine::Apple {
        line.text = crate::malayalam::from_manglish(&line.text);
    }
    if !terms.is_empty() {
        let (aligned, words) = speech::align_line(&line.text, &line.words, terms, locale);
        line.text = aligned;
        line.words = words;
    }
    if WORD_BY_WORD.load(std::sync::atomic::Ordering::Relaxed) {
        phrases::split(&line)
    } else {
        vec![phrases::whole(&line)]
    }
}

/// Puts `added` among `lines`, in the order they are spoken.
fn insert(lines: &mut Vec<Phrase>, added: Vec<Phrase>) {
    for phrase in added {
        let index = lines.partition_point(|l| l.start <= phrase.start);
        lines.insert(index, phrase);
    }
}

/// Starts reading along `span`: from the cache, or by checking the model and
/// transcribing on a worker thread. `next` is transcribed afterwards into the
/// cache so the following chapter is ready when playback gets there.
///
/// A chapter is transcribed from just before `playhead` to its end first, so
/// the lines being listened to appear within seconds even deep into a long
/// chapter; the part before the playhead follows and is added in one go,
/// so the list moves once instead of with every line.
pub fn start(span: Span, next: Vec<Span>, playhead: f64) -> SharedJob {
    if let Some((engine, lines)) = cached(&span.key, &span.asin, span.locale, span.start_ms()) {
        let cached_ctx =
            crate::enrichment::cached_context(&span.book, &span.key, &span.asin, span.locale);
        let displayed = lines
            .iter()
            .cloned()
            .flat_map(|line| for_display(span.locale, engine, &cached_ctx.terms, line))
            .collect();
        let job = Arc::new(Mutex::new(Job {
            phase: Phase::Ready,
            lines: displayed,
            prepended: 0,
        }));
        let needs_lookup =
            crate::enrichment::needs_online_lookup(&span.book, &span.key, &span.asin, span.locale);
        if needs_lookup || !next.is_empty() {
            let watch = Arc::downgrade(&job);
            std::thread::spawn(move || {
                if needs_lookup && watch.strong_count() > 0 {
                    let full_ctx = crate::enrichment::resolve_context(
                        &span.book,
                        &span.key,
                        &span.asin,
                        span.locale,
                    );
                    if full_ctx.terms != cached_ctx.terms
                        && let Some(job_ref) = watch.upgrade()
                        && let Ok(mut guard) = job_ref.lock()
                    {
                        guard.lines = lines
                            .into_iter()
                            .flat_map(|line| {
                                for_display(span.locale, engine, &full_ctx.terms, line)
                            })
                            .collect();
                    }
                }
                let clear_gen = clear_generation();
                let stop = || watch.strong_count() == 0 || clear_generation() != clear_gen;
                for span in next {
                    if stop() {
                        break;
                    }
                    prefetch(span, &stop, clear_gen);
                }
                crate::packs::rest();
            });
        }
        return job;
    }
    let job = empty(Phase::Checking);
    let worker = job.clone();
    std::thread::spawn(move || {
        let clear_gen = clear_generation();
        let stop = || abandoned(&worker) || clear_generation() != clear_gen;
        let source = match reader(span.locale)
            .and_then(|source| model_status(source, span.locale).map(|here| (source, here)))
        {
            Ok((source, true)) => source,
            Ok((_, false)) => {
                // The options can't ask Apple's helper themselves, as they're
                // drawn on the main thread.
                apple_knows(span.locale);
                return set_phase(&worker, Phase::NeedsModel);
            }
            Err(message) => return set_phase(&worker, Phase::Unsupported(message)),
        };
        let engine = source.engine();
        let progress = load_progress(&span, source);
        let initial_ctx =
            crate::enrichment::cached_context(&span.book, &span.key, &span.asin, span.locale);
        if let Ok(mut job) = worker.lock() {
            job.lines = progress
                .lines
                .iter()
                .cloned()
                .flat_map(|line| for_display(span.locale, engine, &initial_ctx.terms, line))
                .collect();
        }
        set_phase(&worker, Phase::Transcribing);
        let context =
            crate::enrichment::resolve_context(&span.book, &span.key, &span.asin, span.locale);
        if stop() {
            return crate::packs::rest();
        }
        if context.terms != initial_ctx.terms
            && !progress.lines.is_empty()
            && let Ok(mut job) = worker.lock()
        {
            job.lines = progress
                .lines
                .iter()
                .cloned()
                .flat_map(|line| for_display(span.locale, engine, &context.terms, line))
                .collect();
        }
        let split = split_point(&span, playhead);
        let ahead = progress.missing(split, span.end);
        let before = progress.missing(span.start, split);
        let progress = Mutex::new(progress);
        let result = transcribe_ranges(
            &span,
            source,
            &context,
            &ahead,
            Show::Live(&worker),
            &progress,
            &stop,
            clear_gen,
        )
        .and_then(|()| {
            transcribe_ranges(
                &span,
                source,
                &context,
                &before,
                Show::Batch(&worker),
                &progress,
                &stop,
                clear_gen,
            )
        });
        match result {
            Ok(()) => {
                if !stop() && clear_generation() == clear_gen {
                    let progress = progress.into_inner().unwrap_or_default();
                    finish(&span, source, &progress.lines);
                    set_phase(&worker, Phase::Ready);
                } else {
                    return crate::packs::rest();
                }
            }
            // Nobody is watching a stopped job.
            Err(message) if message == STOPPED => return crate::packs::rest(),
            Err(message) => {
                set_phase(&worker, Phase::Failed(message));
                return crate::packs::rest();
            }
        }
        for span in next {
            if stop() {
                break;
            }
            prefetch(span, &stop, clear_gen);
        }
        crate::packs::rest();
    });
    job
}

/// Where a chapter's lines go as they are transcribed.
#[derive(Clone, Copy)]
enum Show<'a> {
    /// Into the list straight away: the stretch being listened to.
    Live(&'a SharedJob),
    /// Into the list once each stretch is done, so it moves once instead of
    /// with every line: the part before the playhead.
    Batch(&'a SharedJob),
    /// Only into the cache: a chapter prepared ahead of time.
    Hidden,
}

/// Transcribes `ranges` of the span, saving every line to the chapter's
/// progress file as it arrives. A streamed span is fetched a stretch at a
/// time, the next stretch downloading while this one is transcribed.
#[allow(clippy::too_many_arguments)]
fn transcribe_ranges(
    span: &Span,
    source: Source,
    context: &speech::BookContext,
    ranges: &[(f64, f64)],
    show: Show<'_>,
    progress: &Mutex<Progress>,
    stop: Stop,
    clear_gen: u64,
) -> Result<(), String> {
    type PendingFetch = (
        Arc<std::sync::atomic::AtomicBool>,
        std::thread::JoinHandle<Result<(), String>>,
    );
    let windows: Vec<(f64, f64)> = ranges
        .iter()
        .flat_map(|&(from, to)| {
            if span.stream.is_some() {
                stream_windows(from, to)
            } else {
                vec![(from, to)]
            }
        })
        .collect();
    let engine = source.engine();
    let mut next_fetch: Option<PendingFetch> = None;
    let mut result = Ok(());
    for (index, &(from, to)) in windows.iter().enumerate() {
        let fetched = match next_fetch.take() {
            Some((_, handle)) => handle
                .join()
                .unwrap_or_else(|_| Err("Audio fetch stopped unexpectedly".into())),
            None => {
                // Fetching shows only while the list is still empty.
                let job = match show {
                    Show::Live(job)
                        if index == 0 && job.lock().is_ok_and(|job| job.lines.is_empty()) =>
                    {
                        Some(job)
                    }
                    _ => None,
                };
                fetch(span, from, to, job, stop)
            }
        };
        if let Err(message) = fetched {
            result = Err(message);
            break;
        }
        if span.stream.is_some()
            && let Some(&(next_from, next_to)) = windows.get(index + 1)
        {
            let span = span.clone();
            let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = cancelled.clone();
            let watch = match show {
                Show::Live(job) | Show::Batch(job) => Some(Arc::downgrade(job)),
                Show::Hidden => None,
            };
            let handle = std::thread::spawn(move || {
                let stop = || {
                    flag.load(std::sync::atomic::Ordering::Relaxed)
                        || watch
                            .as_ref()
                            .is_some_and(|watch| watch.strong_count() <= 1)
                };
                fetch(&span, next_from, next_to, None, &stop)
            });
            next_fetch = Some((cancelled, handle));
        }
        if let Show::Live(job) = show {
            set_phase(job, Phase::Transcribing);
        }
        let mut batch = Vec::new();
        let transcribed = transcribe(
            span,
            source,
            context,
            from,
            to,
            stop,
            matches!(show, Show::Hidden),
            |line| {
                if !stop()
                    && clear_generation() == clear_gen
                    && let Ok(mut progress) = progress.lock()
                {
                    progress.cover(from, line.end);
                    progress.add(line.clone());
                    save_progress(span, source, &progress);
                }
                match show {
                    Show::Live(job) => {
                        if let Ok(mut job) = job.lock() {
                            insert(
                                &mut job.lines,
                                for_display(span.locale, engine, &context.terms, line),
                            );
                        }
                    }
                    Show::Batch(_) => {
                        batch.extend(for_display(span.locale, engine, &context.terms, line))
                    }
                    Show::Hidden => {}
                }
            },
        );
        if let Show::Batch(job) = show
            && !batch.is_empty()
            && let Ok(mut job) = job.lock()
        {
            job.prepended += batch.len();
            insert(&mut job.lines, batch);
        }
        if let Err(message) = transcribed {
            result = Err(message);
            break;
        }
        if !stop()
            && clear_generation() == clear_gen
            && let Ok(mut progress) = progress.lock()
        {
            progress.cover(from, to);
            save_progress(span, source, &progress);
        }
    }
    if let Some((cancelled, _)) = next_fetch {
        cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    result
}

fn prefetch(span: Span, stop: Stop, clear_gen: u64) {
    if stop() || clear_generation() != clear_gen {
        return;
    }
    if cached(&span.key, &span.asin, span.locale, span.start_ms()).is_some() {
        return;
    }
    let Ok(source) = reader(span.locale) else {
        return;
    };
    if stop() || model_status(source, span.locale) != Ok(true) {
        return;
    }
    let context =
        crate::enrichment::resolve_context(&span.book, &span.key, &span.asin, span.locale);
    if stop() || clear_generation() != clear_gen {
        return;
    }
    let progress = load_progress(&span, source);
    let ranges = progress.missing(span.start, span.end);
    let progress = Mutex::new(progress);
    if transcribe_ranges(
        &span,
        source,
        &context,
        &ranges,
        Show::Hidden,
        &progress,
        stop,
        clear_gen,
    )
    .is_ok()
        && !stop()
        && clear_generation() == clear_gen
    {
        let progress = progress.into_inner().unwrap_or_default();
        finish(&span, source, &progress.lines);
    }
}

/// A chapter transcribed so far. Saved after every line, so stopping
/// halfway (another chapter, quitting) keeps the work, and the next visit
/// carries on from the stretches that are missing.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Progress {
    /// Stretches of the chapter already transcribed, sorted and merged.
    covered: Vec<(f64, f64)>,
    lines: Vec<Line>,
}

/// Gaps shorter than this aren't worth a transcription pass.
const MIN_GAP: f64 = 1.;

impl Progress {
    fn add(&mut self, line: Line) {
        let index = self.lines.partition_point(|l| l.start <= line.start);
        self.lines.insert(index, line);
    }

    fn cover(&mut self, from: f64, to: f64) {
        if to <= from {
            return;
        }
        self.covered.push((from, to));
        self.covered.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::with_capacity(self.covered.len());
        for (from, to) in self.covered.drain(..) {
            match merged.last_mut() {
                Some(last) if from <= last.1 + MIN_GAP => last.1 = last.1.max(to),
                _ => merged.push((from, to)),
            }
        }
        self.covered = merged;
    }

    /// The parts of `from..to` not transcribed yet.
    fn missing(&self, from: f64, to: f64) -> Vec<(f64, f64)> {
        let mut gaps = Vec::new();
        let mut cursor = from;
        for &(start, end) in &self.covered {
            if end <= cursor {
                continue;
            }
            if start >= to {
                break;
            }
            if start - cursor >= MIN_GAP {
                gaps.push((cursor, start));
            }
            cursor = cursor.max(end);
        }
        if to - cursor >= MIN_GAP {
            gaps.push((cursor, to));
        }
        gaps
    }
}

fn progress_path(span: &Span, source: Source) -> Option<PathBuf> {
    cache_path(source, &span.key, &span.asin, span.locale, span.start_ms())
        .map(|path| path.with_extension("partial.json"))
}

fn load_progress(span: &Span, source: Source) -> Progress {
    progress_path(span, source)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_progress(span: &Span, source: Source, progress: &Progress) {
    if let Some(path) = progress_path(span, source)
        && let Some(parent) = path.parent()
        && std::fs::create_dir_all(parent).is_ok()
        && let Ok(bytes) = serde_json::to_vec(progress)
    {
        // Written aside and moved into place, so a crash mid-write never
        // leaves a torn file that would lose everything saved before.
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, bytes).is_ok() {
            let _ = std::fs::rename(temporary, path);
        }
    }
}

/// Keeps a finished chapter and drops its progress file.
fn finish(span: &Span, source: Source, lines: &[Line]) {
    store(source, span, lines);
    if let Some(path) = progress_path(span, source) {
        let _ = std::fs::remove_file(path);
    }
    bump_cache_version();
}

/// Whether `source` is here to read `locale`. `Err` when it cannot
/// transcribe the language at all.
fn model_status(source: Source, locale: &str) -> Result<bool, String> {
    if let Source::Pack(pack) = source {
        return Ok(crate::packs::installed(pack));
    }
    if matches!(source, Source::Whisper(_)) {
        crate::whisper::language(locale).map_err(|error| error.to_string())?;
        return crate::whisper::status()
            .map(|status| status == crate::whisper::Status::Ready)
            .map_err(|error| error.to_string());
    }
    let mut status = None;
    run(&["status", locale], &|| false, |value| {
        status = value["status"].as_str().map(str::to_string);
    })?;
    match status.as_deref() {
        Some("installed") => Ok(true),
        Some("supported" | "downloading") => Ok(false),
        _ => Err("Read along does not support this book's language yet.".into()),
    }
}

/// Downloads `source` for `locale`, reporting progress into `job`. The caller
/// restarts the read-along once the phase leaves `Downloading`.
pub fn install(source: Source, locale: &'static str, job: SharedJob) {
    set_phase(&job, Phase::Downloading(0.));
    std::thread::spawn(move || {
        let downloading = |progress| set_phase(&job, Phase::Downloading(progress));
        let result = match source {
            Source::Pack(pack) => {
                crate::packs::download(pack, downloading).map_err(|error| error.to_string())
            }
            Source::Whisper(_) => {
                crate::whisper::download(downloading).map_err(|error| error.to_string())
            }
            Source::Apple => run(&["install", locale], &|| false, |value| {
                if let Some(progress) = value["progress"].as_f64() {
                    downloading(progress as f32);
                }
            }),
        };
        set_phase(
            &job,
            match result {
                Ok(()) => Phase::Checking,
                Err(message) => Phase::Failed(message),
            },
        );
    });
}

/// The index of the line being spoken at `position`, or the last one before it.
pub fn current_line(lines: &[Phrase], position: f64) -> Option<usize> {
    let index = lines.partition_point(|line| line.start <= position);
    index.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_windows_prioritize_the_first_page_then_chunk_the_rest() {
        assert!(stream_windows(10., 10.).is_empty());
        assert_eq!(stream_windows(0., 20.), vec![(0., 20.)]);
        assert_eq!(stream_windows(0., 40.), vec![(0., 40.)]);
        assert_eq!(
            stream_windows(0., 400.),
            vec![(0., 24.), (24., 144.), (144., 264.), (264., 400.)]
        );
        // A tiny leftover tail folds into the previous stretch.
        assert_eq!(stream_windows(0., 160.), vec![(0., 24.), (24., 160.)]);
        // Mid-chapter start keeps the first window tight around the playhead.
        assert_eq!(
            stream_windows(285., 500.),
            vec![(285., 309.), (309., 429.), (429., 500.)]
        );
    }

    #[test]
    fn progress_resumes_from_the_stretches_still_missing() {
        let mut progress = Progress::default();
        assert_eq!(progress.missing(0., 100.), vec![(0., 100.)]);
        progress.cover(20., 50.);
        progress.cover(70., 80.);
        assert_eq!(
            progress.missing(0., 100.),
            vec![(0., 20.), (50., 70.), (80., 100.)]
        );
        assert_eq!(progress.missing(30., 75.), vec![(50., 70.)]);
        // Touching stretches merge, and gaps under a second aren't worth a pass.
        progress.cover(50., 69.5);
        assert_eq!(progress.covered, vec![(20., 80.)]);
        assert_eq!(progress.missing(19.5, 80.5), Vec::<(f64, f64)>::new());
        for start in [30., 10., 20.] {
            progress.add(Line {
                start,
                end: start + 1.,
                text: String::new(),
                words: Vec::new(),
            });
        }
        let starts: Vec<f64> = progress.lines.iter().map(|line| line.start).collect();
        assert_eq!(starts, vec![10., 20., 30.]);
    }

    #[test]
    fn long_fetches_go_in_pieces_so_they_can_stop() {
        assert_eq!(
            fetch_pieces(0., 280.),
            vec![(0., 120.), (120., 240.), (240., 280.)]
        );
        assert!(fetch_pieces(5., 5.).is_empty());
    }

    #[test]
    fn settings_saved_before_the_engine_choice_read_as_automatic() {
        let prefs: crate::backend::PlaybackPrefs =
            serde_json::from_str(r#"{"speed": 1.0, "volume": null}"#).unwrap();
        assert_eq!(prefs.read_along_engine, Preference::Automatic);
        assert_eq!(prefs.read_along_enrichment, crate::enrichment::Mode::Online);
        let prefs: crate::backend::PlaybackPrefs = serde_json::from_str(
            r#"{"speed": null, "volume": null, "read_along_engine": "Whisper", "read_along_enrichment": "Device"}"#,
        )
        .unwrap();
        assert_eq!(prefs.read_along_engine, Preference::Whisper);
        assert_eq!(prefs.read_along_enrichment, crate::enrichment::Mode::Device);
    }

    #[test]
    fn reads_the_major_macos_version() {
        assert_eq!(major_version("14.7.1\n"), Some(14));
        assert_eq!(major_version("26.0"), Some(26));
        assert_eq!(major_version(""), None);
    }

    #[test]
    fn a_job_is_abandoned_once_read_along_lets_go() {
        let job: SharedJob = Arc::new(Mutex::new(Job {
            phase: Phase::Checking,
            lines: Vec::new(),
            prepended: 0,
        }));
        let worker = job.clone();
        assert!(!abandoned(&worker));
        drop(job);
        assert!(abandoned(&worker));
    }

    #[test]
    fn current_line_tracks_the_playhead() {
        let line = |start, end| Phrase {
            start,
            end,
            text: String::new(),
            words: Vec::new(),
            opens: true,
        };
        let lines = [line(10., 12.), line(12.5, 15.), line(16., 20.)];
        assert_eq!(current_line(&lines, 5.), None);
        assert_eq!(current_line(&lines, 10.), Some(0));
        assert_eq!(current_line(&lines, 12.2), Some(0));
        assert_eq!(current_line(&lines, 13.), Some(1));
        assert_eq!(current_line(&lines, 99.), Some(2));
    }

    #[test]
    fn helper_pieces_become_word_times() {
        let pieces = serde_json::json!([
            ["Well", 1.0, 1.4],
            [",", 1.4, 1.4],
            ["don't", 2.0, 2.3],
            ["stop", 2.3, 2.8],
            [".", 2.8, 2.9]
        ]);
        assert_eq!(
            word_times("Well, don't stop.", &pieces),
            vec![(1.0, 1.4), (2.0, 2.3), (2.3, 2.9)]
        );
        // Letters that don't add up give no times rather than wrong ones.
        assert!(word_times("Well, stop.", &pieces).is_empty());
        assert!(word_times("Well", &serde_json::Value::Null).is_empty());
    }

    #[test]
    fn transcripts_saved_without_word_times_still_read() {
        let line: Line = serde_json::from_str(r#"{"start":1.0,"end":2.0,"text":"Hi"}"#).unwrap();
        assert!(line.words.is_empty());
    }

    #[test]
    fn the_engine_already_here_reads_before_anything_is_downloaded() {
        let auto = |offers| choose(Preference::Automatic, offers);
        let hindi = Offers {
            pack: true,
            ..Offers::default()
        };
        let english = Offers {
            whisper: true,
            apple_leads: true,
            ..hindi
        };
        // Nothing here: the pack is the smallest download.
        assert_eq!(auto(english), Engine::Pack);
        // Whisper from before language packs stays in use.
        let had_whisper = Offers {
            whisper_here: true,
            ..english
        };
        assert_eq!(auto(had_whisper), Engine::Whisper);
        // Until there's a pack too, which times each word.
        let has_both = Offers {
            pack_here: true,
            ..had_whisper
        };
        assert_eq!(auto(has_both), Engine::Pack);
        // On a Mac, Apple's reads English and a pack reads Hindi.
        assert_eq!(
            auto(Offers {
                apple: true,
                ..has_both
            }),
            Engine::Apple
        );
        assert_eq!(
            auto(Offers {
                apple: true,
                ..hindi
            }),
            Engine::Pack
        );
        // Nepali: only Apple's. Catalan: only Whisper.
        assert_eq!(
            auto(Offers {
                apple: true,
                ..Offers::default()
            }),
            Engine::Apple
        );
        assert_eq!(auto(Offers::default()), Engine::Whisper);
    }

    #[test]
    fn the_recommended_source_is_offered_first() {
        let pack = speech::packs_for("hi").next();
        let engines = |offers, pack| -> Vec<Engine> {
            let sources = offered(offers, pack);
            sources.into_iter().map(Source::engine).collect()
        };
        let hindi = Offers {
            pack: true,
            ..Offers::default()
        };
        assert_eq!(engines(hindi, pack), [Engine::Pack]);
        let hindi_on_a_mac = Offers {
            apple: true,
            ..hindi
        };
        assert_eq!(engines(hindi_on_a_mac, pack), [Engine::Pack, Engine::Apple]);
        let english_on_a_mac = Offers {
            apple_leads: true,
            whisper: true,
            ..hindi_on_a_mac
        };
        assert_eq!(
            engines(english_on_a_mac, pack),
            [
                Engine::Apple,
                Engine::Pack,
                Engine::Whisper,
                Engine::Whisper
            ]
        );
        // Nepali has only Apple's, and Catalan only Whisper.
        let nepali = Offers {
            apple: true,
            ..Offers::default()
        };
        assert_eq!(engines(nepali, None), [Engine::Apple]);
    }

    #[test]
    fn what_the_listener_adds_is_what_reads() {
        let pack = Source::Pack(speech::packs_for("en").next().unwrap());
        let whisper = Source::Whisper(crate::whisper::Model::Small);
        let english = Offers {
            pack: true,
            whisper: true,
            apple_leads: true,
            ..Offers::default()
        };
        // Automatic goes with whatever is here, so it can stay.
        let settled = |now, source| settle(now, source, english);
        assert_eq!(settled(Preference::Automatic, pack), Preference::Automatic);
        assert_eq!(
            settled(Preference::Automatic, whisper),
            Preference::Automatic
        );
        // A pack instead of the Whisper picked before.
        assert_eq!(settled(Preference::Whisper, pack), Preference::Automatic);
        // On a Mac, Automatic would go on with Apple's.
        let on_a_mac = Offers {
            apple: true,
            ..english
        };
        for source in [pack, whisper, Source::Apple] {
            let preference = settle(Preference::Automatic, source, on_a_mac);
            assert!(choose(preference, on_a_mac) == source.engine());
        }
    }

    #[test]
    fn a_choice_holds_only_where_it_can_read_the_language() {
        let hindi_on_a_mac = Offers {
            apple: true,
            pack: true,
            ..Offers::default()
        };
        let with = |preference| choose(preference, hindi_on_a_mac);
        assert_eq!(with(Preference::Apple), Engine::Apple);
        assert_eq!(with(Preference::Packs), Engine::Pack);
        assert_eq!(with(Preference::Whisper), Engine::Pack);
        let catalan = Offers {
            whisper: true,
            ..Offers::default()
        };
        assert_eq!(choose(Preference::Packs, catalan), Engine::Whisper);
    }

    #[test]
    fn every_pack_language_can_be_asked_for() {
        for pack in speech::PACKS {
            for name in pack.names() {
                let locale = locale_for(Some(name), "United States").unwrap();
                assert!(
                    speech::packs_for(locale).any(|other| other == pack),
                    "{name}"
                );
                assert_eq!(language_of(locale), name);
            }
        }
        // Names that start alike stay apart.
        assert_eq!(locale_for(Some("malay"), ""), Ok("ms-MY"));
        assert_eq!(locale_for(Some("malayalam"), ""), Ok("ml-IN"));
    }

    #[test]
    fn languages_map_to_the_right_model() {
        let us = "United States";
        assert_eq!(locale_for(Some("German"), us), Ok("de-DE"));
        assert_eq!(locale_for(None, us), Ok("en-US"));
        assert_eq!(locale_for(Some(""), us), Ok("en-US"));
        // The store picks the regional variant.
        assert_eq!(locale_for(Some("english"), "United Kingdom"), Ok("en-GB"));
        assert_eq!(locale_for(None, "India"), Ok("en-IN"));
        assert_eq!(locale_for(Some("english"), "Australia"), Ok("en-AU"));
        assert_eq!(locale_for(Some("french"), "Canada"), Ok("fr-CA"));
        assert_eq!(locale_for(Some("french"), "France"), Ok("fr-FR"));
        assert_eq!(locale_for(Some("spanish"), "Spain"), Ok("es-ES"));
        assert_eq!(locale_for(Some("spanish"), us), Ok("es-US"));
        assert_eq!(locale_for(Some("portuguese"), "Brazil"), Ok("pt-BR"));
        // Languages beyond the original ten.
        assert_eq!(locale_for(Some("tamil"), "India"), Ok("ta-IN"));
        assert_eq!(locale_for(Some("Bengali"), "India"), Ok("bn-IN"));
        assert_eq!(locale_for(Some("cantonese"), us), Ok("yue-CN"));
        assert_eq!(locale_for(Some("mandarin_chinese"), us), Ok("zh-CN"));
        // Anything else says so instead of falling back to English.
        assert_eq!(
            locale_for(Some("welsh"), us),
            Err("Read along isn’t available for books in Welsh yet.".into())
        );
        assert_eq!(
            locale_for(Some("brazilian_sign_language"), us),
            Err("Read along isn’t available for books in Brazilian Sign Language yet.".into())
        );
    }

    /// Every locale we map to must be one Apple's transcriber offers
    /// (`SpeechTranscriber.supportedLocales` on macOS 26).
    #[test]
    fn mapped_locales_are_ones_apple_supports() {
        const APPLE: &[&str] = &[
            "bn-IN", "de-AT", "de-CH", "de-DE", "en-AU", "en-CA", "en-GB", "en-IE", "en-IN",
            "en-NZ", "en-SG", "en-US", "en-ZA", "es-CL", "es-ES", "es-MX", "es-US", "fr-BE",
            "fr-CA", "fr-CH", "fr-FR", "gu-IN", "hi-IN", "it-CH", "it-IT", "ja-JP", "kn-IN",
            "ko-KR", "ks-IN", "mai-IN", "ml-IN", "mr-IN", "ne-IN", "or-IN", "pa-IN", "pt-BR",
            "pt-PT", "ta-IN", "te-IN", "ur-IN", "yue-CN", "zh-CN", "zh-HK", "zh-TW",
        ];
        let languages = [
            "english",
            "french",
            "spanish",
            "portuguese",
            "brazilian_portuguese",
            "european_portuguese",
            "german",
            "italian",
            "japanese",
            "korean",
            "chinese",
            "mandarin_chinese",
            "simplified_chinese",
            "traditional_chinese",
            "cantonese",
            "hindi",
            "bengali",
            "bangla",
            "gujarati",
            "kannada",
            "kashmiri",
            "maithili",
            "malayalam",
            "marathi",
            "nepali",
            "odia",
            "oriya",
            "punjabi",
            "tamil",
            "telugu",
            "urdu",
        ];
        for marketplace in audible::Marketplace::ALL {
            for language in languages {
                let locale = locale_for(Some(language), marketplace.display_name()).unwrap();
                assert!(APPLE.contains(&locale), "{language} → {locale}");
            }
        }
    }
}
