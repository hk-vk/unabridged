//! Book metadata extraction and zero-load phonetic name alignment for read-along.
//!
//! Turns a book's existing metadata (title, subtitle, series, authors, narrators,
//! chapter titles, blurb, and optional cached online cast names) into:
//! 1. Weighted raw text sources for TinyASR's language-agnostic BPE biasing.
//! 2. Ranked proper-noun lists (max 64) for Whisper, Android Parakeet, and display alignment.
//! 3. A `<0.2 ms` OOV-guarded phonetic/consonant-skeleton post-aligner for Latin scripts
//!    that rescues residual mishearings (e.g. `Abraham Virgiz` → `Abraham Verghese`,
//!    `cotteym` → `Kottayam`, `Imanum` → `Ayemenem`) while preserving word timings.

use std::collections::{HashMap, HashSet};

/// Maximum proper-noun terms kept per book (matches Parakeet's `k_vocab_max_terms`).
pub const MAX_TERMS: usize = 64;

/// Maximum rare/OOV terms formatted into Whisper's `Glossary:` prompt.
pub const MAX_WHISPER_TERMS: usize = 24;

/// Book-scoped context passed to speech engines and display alignment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookContext {
    /// Prioritized raw text sources `(text, weight)` for TinyASR's BPE-fertility ranker.
    pub sources: Vec<(String, f32)>,
    /// Ranked, deduplicated proper nouns and book-specific terms (up to [`MAX_TERMS`]).
    pub terms: Vec<String>,
    /// Rare/OOV subset of [`Self::terms`] excluding common words — safe for Whisper's prompt.
    pub whisper_terms: Vec<String>,
}

/// Raw metadata fields collected for a book before extraction.
#[derive(Clone, Debug, Default)]
pub struct BookMetadata<'a> {
    /// Book title.
    pub title: &'a str,
    /// Subtitle, if any.
    pub subtitle: &'a str,
    /// Series names.
    pub series: &'a [String],
    /// Author names.
    pub authors: &'a [String],
    /// Narrator names.
    pub narrators: &'a [String],
    /// Chapter titles in order.
    pub chapters: &'a [String],
    /// Plain-text summary / blurb paragraphs (HTML already stripped).
    pub summary: &'a [String],
    /// Extra terms from cached online enrichment (Wikipedia / Open Library).
    pub enriched_terms: &'a [String],
}

impl BookContext {
    /// Whether this context has any usable hints.
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty() && self.terms.is_empty()
    }

    /// Builds a [`BookContext`] from a book's metadata.
    pub fn from_metadata(meta: &BookMetadata<'_>) -> Self {
        let mut sources: Vec<(String, f32)> = Vec::new();
        let mut ranked: HashMap<String, (String, f32)> = HashMap::new();

        let mut push_term = |raw: &str, weight: f32| {
            let term = clean_phrase(raw);
            if term.chars().count() < 3 || term.chars().count() > 64 {
                return;
            }
            if is_boilerplate_phrase(&term) {
                return;
            }
            let key = term.to_lowercase();
            match ranked.get_mut(&key) {
                Some((_, best)) => {
                    if weight > *best {
                        *best = weight;
                    } else {
                        // Gentle frequency boost for repeated names.
                        *best += 0.15;
                    }
                }
                None => {
                    ranked.insert(key, (term, weight));
                }
            }
        };

        // 1. Online-enriched cast & place names (highest signal for sparse books).
        // Push each term as its own source entry so TinyASR's phrase extractor
        // does not create fake cross-comma bigrams between adjacent names.
        for term in meta.enriched_terms {
            let trimmed = term.trim();
            if !trimmed.is_empty() {
                sources.push((trimmed.to_owned(), 2.2));
                push_term(trimmed, 2.4);
                add_rare_parts(trimmed, 2.0, &mut push_term);
            }
        }

        // 2. Title, subtitle, and series.
        let mut head = String::new();
        if !meta.title.trim().is_empty() {
            head.push_str(meta.title.trim());
            push_term(meta.title, 2.0);
            extract_proper_nouns(meta.title, 1.9, true, &mut push_term);
        }
        if !meta.subtitle.trim().is_empty() {
            if !head.is_empty() {
                head.push_str(": ");
            }
            head.push_str(meta.subtitle.trim());
            extract_proper_nouns(meta.subtitle, 1.6, true, &mut push_term);
        }
        if !head.is_empty() {
            sources.push((head, 2.0));
        }
        for s in meta.series {
            let s = s.trim();
            if !s.is_empty() {
                sources.push((s.to_owned(), 2.0));
                push_term(s, 2.0);
                add_rare_parts(s, 1.7, &mut push_term);
            }
        }

        // 3. Authors and narrators (also add standalone surnames — crucial for biography/fiction).
        // Push each person as a separate source so TinyASR never joins adjacent people.
        let people: Vec<&str> = meta
            .authors
            .iter()
            .chain(meta.narrators.iter())
            .map(|s| strip_role_suffix(s))
            .filter(|s| !s.is_empty())
            .collect();
        for person in &people {
            sources.push(((*person).to_owned(), 1.8));
            push_term(person, 2.1);
            add_rare_parts(person, 1.9, &mut push_term);
        }

        // 4. Non-generic chapter titles (e.g. POV character / place chapters).
        let meaningful_chapters: Vec<String> = meta
            .chapters
            .iter()
            .filter_map(|ch| clean_chapter_title(ch))
            .collect();
        for ch in meaningful_chapters.iter().take(64) {
            sources.push((ch.clone(), 1.7));
            extract_proper_nouns(ch, 1.8, true, &mut push_term);
        }

        // 5. Blurb / publisher summary (drop marketing review quotes).
        let clean_summary: Vec<&str> = meta
            .summary
            .iter()
            .map(String::as_str)
            .filter(|p| !is_review_blurb(p))
            .collect();
        if !clean_summary.is_empty() {
            let joined = clean_summary.join(" ");
            let capped: String = joined.chars().take(3000).collect();
            sources.push((capped, 1.1));
            for para in &clean_summary {
                extract_proper_nouns(para, 1.3, false, &mut push_term);
            }
        }

        let mut sorted: Vec<(String, f32)> = ranked.into_values().collect();
        sorted.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let terms: Vec<String> = sorted
            .iter()
            .take(MAX_TERMS)
            .map(|(t, _)| t.clone())
            .collect();

        // Whisper prompt terms: strictly rare/OOV terms (never phrases composed mostly of
        // everyday words like "The Covenant of Water", which can bleed into normal speech).
        let whisper_terms: Vec<String> = terms
            .iter()
            .filter(|t| is_whisper_safe_term(t))
            .take(MAX_WHISPER_TERMS)
            .cloned()
            .collect();

        Self {
            sources,
            terms,
            whisper_terms,
        }
    }

    /// Formats a compact `Glossary: ...` prompt for Whisper, capped to `max_chars`.
    pub fn whisper_prompt(&self, max_chars: usize) -> Option<String> {
        if self.whisper_terms.is_empty() || max_chars < 16 {
            return None;
        }
        let mut out = String::from("Glossary: ");
        let mut added = 0usize;
        for term in &self.whisper_terms {
            let sep = if added == 0 { "" } else { ", " };
            if out.len() + sep.len() + term.len() + 1 > max_chars {
                continue;
            }
            out.push_str(sep);
            out.push_str(term);
            added += 1;
        }
        if added == 0 {
            return None;
        }
        out.push('.');
        Some(out)
    }
}

fn strip_role_suffix(name: &str) -> &str {
    name.split(" - ").next().unwrap_or(name).trim()
}

fn clean_phrase(raw: &str) -> String {
    raw.trim()
        .trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\''
                    | '“'
                    | '”'
                    | '‘'
                    | '’'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | ','
                    | '.'
                    | ';'
                    | ':'
                    | '!'
                    | '?'
            )
        })
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clean_chapter_title(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip leading "Chapter 12:", "Part I:", "12.", "III." prefixes.
    let rest = strip_chapter_prefix(trimmed);
    let cleaned = clean_phrase(rest);
    if cleaned.chars().count() < 3 || is_boilerplate_phrase(&cleaned) {
        return None;
    }
    if cleaned
        .chars()
        .all(|c| c.is_ascii_digit() || c.is_whitespace())
    {
        return None;
    }
    Some(cleaned)
}

fn strip_chapter_prefix(s: &str) -> &str {
    let lower = s.to_ascii_lowercase();
    for prefix in ["chapter ", "part ", "book ", "section ", "act "] {
        if lower.starts_with(prefix) {
            if let Some((_, after)) = s.split_once([':', '—', '–', '-']) {
                return after.trim();
            }
            // "Chapter 3" with no subtitle
            let tail = s[prefix.len()..].trim();
            if tail
                .split_whitespace()
                .next()
                .is_some_and(is_number_or_roman)
                && tail.split_whitespace().count() == 1
            {
                return "";
            }
        }
    }
    if let Some((lead, after)) = s.split_once(['.', ':'])
        && is_number_or_roman(lead.trim())
    {
        return after.trim();
    }
    s
}

fn is_number_or_roman(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric());
    if w.is_empty() {
        return false;
    }
    w.chars().all(|c| c.is_ascii_digit())
        || w.chars()
            .all(|c| matches!(c.to_ascii_uppercase(), 'I' | 'V' | 'X' | 'L' | 'C'))
}

fn is_boilerplate_phrase(s: &str) -> bool {
    let low = s.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "opening credits"
            | "end credits"
            | "credits"
            | "intro"
            | "introduction"
            | "preface"
            | "foreword"
            | "prologue"
            | "epilogue"
            | "afterword"
            | "dedication"
            | "acknowledgments"
            | "acknowledgements"
            | "about the author"
            | "copyright"
            | "title page"
            | "unabridged"
            | "abridged"
            | "a novel"
            | "audible original"
            | "new york times"
            | "new york times bestseller"
            | "new york times bestselling"
            | "gma book club pick"
            | "book club pick"
            | "appendix"
            | "glossary"
            | "notes"
            | "index"
    )
}

fn is_review_blurb(paragraph: &str) -> bool {
    let low = paragraph.to_ascii_lowercase();
    (paragraph.contains('—') || paragraph.contains("--"))
        && (low.contains("new york times")
            || low.contains("washington post")
            || low.contains("guardian")
            || low.contains("kirkus")
            || low.contains("publishers weekly")
            || low.contains("bestselling author"))
}

fn add_rare_parts(phrase: &str, weight: f32, push: &mut impl FnMut(&str, f32)) {
    let parts: Vec<&str> = phrase.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    for part in parts {
        let p = clean_phrase(part);
        if p.chars().count() >= 4 && !is_common_word(&p) {
            push(&p, weight);
        }
    }
}

/// Extracts capitalized multi-word names and mid-sentence capitalized proper nouns.
fn extract_proper_nouns(
    text: &str,
    weight: f32,
    treat_as_heading: bool,
    push: &mut impl FnMut(&str, f32),
) {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut sentence_start = true;
    let mut i = 0;
    while i < tokens.len() {
        let raw = tokens[i];
        let cleaned = clean_phrase(raw);
        let ends_sentence = raw.ends_with(['.', '!', '?', '…', ':', ';']);

        if is_capitalized_word(&cleaned) {
            // Collect consecutive capitalized tokens (up to 3 words) as a phrase,
            // allowing short 2–3 letter surnames (e.g. "Arundhati Roy", "Baby Mol", "Sun Tzu").
            let mut end = i + 1;
            while end < tokens.len() && end - i < 3 {
                let prev = tokens[end - 1];
                if prev.ends_with([',', '.', '!', '?', ';', ':', ')']) {
                    break;
                }
                let next_clean = clean_phrase(tokens[end]);
                if is_capitalized_word(&next_clean) && is_name_continuation(&next_clean) {
                    end += 1;
                } else {
                    break;
                }
            }
            let phrase_parts: Vec<String> =
                tokens[i..end].iter().map(|t| clean_phrase(t)).collect();
            let phrase = phrase_parts.join(" ");
            if phrase_parts.len() >= 2 {
                // Allow multi-word proper nouns even at sentence start if the first word isn't a glue word.
                if (!sentence_start || treat_as_heading || !is_common_word(&phrase_parts[0]))
                    && !phrase_parts.iter().all(|w| is_common_word(w))
                {
                    push(&phrase, weight + 0.2);
                    for part in &phrase_parts {
                        if part.chars().count() >= 5 && !is_common_word(part) {
                            push(part, weight);
                        }
                    }
                }
            } else if (!sentence_start || treat_as_heading)
                && cleaned.chars().count() >= 4
                && !is_common_word(&cleaned)
            {
                push(&cleaned, weight);
            }
            sentence_start = tokens[end - 1].ends_with(['.', '!', '?', '…', ':', ';']);
            i = end;
            continue;
        }
        sentence_start = ends_sentence;
        i += 1;
    }
}

fn is_name_continuation(word: &str) -> bool {
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() < 2 {
        return false;
    }
    if letters.iter().all(|c| c.is_ascii_alphabetic()) && letters.len() <= 3 {
        let low: String = letters.iter().map(|c| c.to_ascii_lowercase()).collect();
        return !matches!(
            low.as_str(),
            "the"
                | "and"
                | "for"
                | "but"
                | "not"
                | "our"
                | "his"
                | "her"
                | "its"
                | "was"
                | "are"
                | "has"
                | "had"
                | "who"
                | "why"
                | "how"
                | "now"
                | "all"
                | "any"
                | "one"
                | "two"
                | "out"
                | "off"
                | "yet"
                | "nor"
                | "too"
                | "can"
                | "may"
                | "did"
        );
    }
    !is_common_word(word)
}

fn is_capitalized_word(word: &str) -> bool {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_uppercase() && chars.any(|c| c.is_alphabetic())
}

/// Only keep terms that contain at least one uncommon / non-everyday word so
/// Whisper never bleeds common title words (like "Water") into normal sentences.
fn is_whisper_safe_term(term: &str) -> bool {
    let words: Vec<&str> = term.split_whitespace().collect();
    if words.is_empty() || words.len() > 3 {
        return false;
    }
    // Reject titles with leading articles ("The Covenant of Water") — keep the
    // distinct proper nouns inside them instead.
    if words.len() >= 2
        && matches!(
            words[0].to_ascii_lowercase().as_str(),
            "the" | "a" | "an" | "of" | "in" | "on" | "for" | "from"
        )
    {
        return false;
    }
    let rare_count = words.iter().filter(|w| !is_common_word(w)).count();
    rare_count > 0 && rare_count * 2 >= words.len()
}

/// Whether `locale` uses a Latin script where our ASCII phonetic aligner is valid.
pub fn is_latin_locale(locale: &str) -> bool {
    let lang = locale
        .split(['-', '_'])
        .next()
        .unwrap_or(locale)
        .to_ascii_lowercase();
    matches!(
        lang.as_str(),
        "en" | "es"
            | "fr"
            | "de"
            | "it"
            | "pt"
            | "nl"
            | "sv"
            | "da"
            | "no"
            | "nb"
            | "fi"
            | "is"
            | "af"
            | "ca"
            | "pl"
            | "cs"
            | "sk"
            | "hu"
            | "ro"
            | "hr"
            | "bs"
            | "sl"
            | "sq"
            | "et"
            | "lv"
            | "lt"
            | "tr"
            | "az"
            | "id"
            | "ms"
            | "vi"
    )
}

/// Zero-load (<0.2 ms) phonetic/consonant-skeleton display aligner.
///
/// Rescues phonetically mangled proper nouns (e.g. `Abraham Virgiz` → `Abraham Verghese`,
/// `Rubindrunath Tagore` → `Rabindranath Tagore`, `cotteym` → `Kottayam`,
/// `Imanum` → `Ayemenem`) on English locales while keeping word timestamps
/// aligned 1:1 with `words`. Returns the input unchanged on non-English locales
/// (Malayalam, Hindi, Arabic, French/German accented scripts, Japanese, etc.)
/// or when `terms` is empty.
pub fn align_line(
    text: &str,
    word_times: &[(f64, f64)],
    terms: &[String],
    locale: &str,
) -> (String, Vec<(f64, f64)>) {
    let lang = locale.split(['-', '_']).next().unwrap_or(locale);
    if text.is_empty() || terms.is_empty() || !lang.eq_ignore_ascii_case("en") {
        return (text.to_owned(), word_times.to_vec());
    }

    // Prepare candidate terms partitioned by word count (1 or 2 words).
    let mut one_word: Vec<(&str, String, String)> = Vec::new();
    let mut two_word: Vec<(&str, String, String)> = Vec::new();
    for term in terms {
        let parts: Vec<&str> = term.split_whitespace().collect();
        let pk = phonetic_key(term);
        if pk.len() < 3 {
            continue;
        }
        let low = alpha_only(term);
        if parts.len() == 1 {
            if low.len() >= 5 && !is_common_word(term) {
                one_word.push((term.as_str(), pk, low));
            }
        } else if parts.len() == 2
            && !is_leading_glue_word(parts[0])
            && !parts.iter().copied().all(is_common_word)
        {
            two_word.push((term.as_str(), pk, low));
        }
    }
    if one_word.is_empty() && two_word.is_empty() {
        return (text.to_owned(), word_times.to_vec());
    }

    let orig_words: Vec<&str> = text.split_whitespace().collect();
    if !word_times.is_empty() && word_times.len() != orig_words.len() {
        return (text.to_owned(), word_times.to_vec());
    }
    let has_times = word_times.len() == orig_words.len();
    let mut out_words: Vec<String> = Vec::with_capacity(orig_words.len());
    let mut out_times: Vec<(f64, f64)> = if has_times {
        Vec::with_capacity(word_times.len())
    } else {
        Vec::new()
    };

    let mut i = 0;
    while i < orig_words.len() {
        // Try 3-word → 2-word merge first (e.g. "Arun Dati Roy" → "Arundhati Roy").
        // Never cross internal punctuation (periods, commas, quotes).
        if i + 2 < orig_words.len() && !two_word.is_empty() {
            let (lead, w0, w0_trail) = split_punct(orig_words[i]);
            let (w1_lead, w1, w1_trail) = split_punct(orig_words[i + 1]);
            let (w2_lead, w2_core, trail) = split_punct(orig_words[i + 2]);
            let (w2, poss) = strip_possessive(w2_core);
            if w0_trail.is_empty()
                && w1_lead.is_empty()
                && w1_trail.is_empty()
                && w2_lead.is_empty()
                && !w0.is_empty()
                && !w1.is_empty()
                && !w2.is_empty()
            {
                let joined = format!("{w0}{w1} {w2}");
                if let Some(matched) = best_two_word(&joined, &two_word, 0.86) {
                    let parts: Vec<&str> = matched.split_whitespace().collect();
                    out_words.push(format!("{lead}{}", parts[0]));
                    out_words.push(format!("{}{poss}{trail}", parts[1]));
                    if has_times {
                        out_times.push((word_times[i].0, word_times[i + 1].1));
                        out_times.push(word_times[i + 2]);
                    }
                    i += 3;
                    continue;
                }
            }
        }

        // Try 2-word span (e.g. "Abraham Virgiz" → "Abraham Verghese").
        if i + 1 < orig_words.len() && !two_word.is_empty() {
            let (lead, w0, mid_trail) = split_punct(orig_words[i]);
            let (w1_lead, w1_core, trail) = split_punct(orig_words[i + 1]);
            let (w1, poss) = strip_possessive(w1_core);
            if mid_trail.is_empty() && w1_lead.is_empty() && !w0.is_empty() && !w1.is_empty() {
                let pair = format!("{w0} {w1}");
                if let Some(matched) = best_two_word(&pair, &two_word, 0.82) {
                    let parts: Vec<&str> = matched.split_whitespace().collect();
                    out_words.push(format!("{lead}{}", parts[0]));
                    out_words.push(format!("{}{poss}{trail}", parts[1]));
                    if has_times {
                        out_times.push(word_times[i]);
                        out_times.push(word_times[i + 1]);
                    }
                    i += 2;
                    continue;
                }
            }
        }

        // Try 1-word span (strictly OOV-guarded so common words / distinct names aren't overwritten).
        let (lead, core, trail) = split_punct(orig_words[i]);
        let (stem, possessive) = strip_possessive(core);
        if stem.chars().count() >= 5
            && !is_common_word(stem)
            && !one_word.is_empty()
            && let Some(matched) = best_one_word(stem, &one_word)
        {
            out_words.push(format!("{lead}{matched}{possessive}{trail}"));
            if has_times {
                out_times.push(word_times[i]);
            }
            i += 1;
            continue;
        }

        out_words.push(orig_words[i].to_owned());
        if has_times {
            out_times.push(word_times[i]);
        }
        i += 1;
    }

    (out_words.join(" "), out_times)
}

fn is_leading_glue_word(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "the" | "a" | "an" | "of" | "in" | "on" | "to" | "for" | "from" | "at" | "by" | "with"
    )
}

fn best_two_word<'a>(
    span: &str,
    candidates: &[(&'a str, String, String)],
    threshold: f32,
) -> Option<&'a str> {
    let low = alpha_only(span);
    let pk = phonetic_key(span);
    if pk.len() < 4 {
        return None;
    }
    let span_has_cap = span
        .split_whitespace()
        .any(|w| w.chars().next().is_some_and(char::is_uppercase));
    let mut best = (0.0f32, None::<&'a str>);
    for &(term, ref t_pk, ref t_low) in candidates {
        let term_has_cap = term
            .split_whitespace()
            .any(|w| w.chars().next().is_some_and(char::is_uppercase));
        if low == *t_low {
            // Never force-capitalize an all-lowercase prose pair just because a title/name matches.
            return (span != term && (span_has_cap || !term_has_cap)).then_some(term);
        }
        // Require at least one capitalized word in the transcript span for capitalized
        // candidates so everyday lowercase prose is never overwritten.
        if term_has_cap && !span_has_cap {
            continue;
        }
        if t_low.starts_with(&low) && t_low.len() >= low.len() + 2 {
            continue;
        }
        let min_len = low.len().min(t_low.len()) as f32;
        let max_len = low.len().max(t_low.len()) as f32;
        if min_len / max_len < 0.72 {
            continue;
        }
        let sc = phonetic_similarity(&pk, &low, t_pk, t_low);
        if sc > best.0 {
            best = (sc, Some(term));
        }
    }
    best.1.filter(|_| best.0 >= threshold)
}

fn best_one_word<'a>(word: &str, candidates: &[(&'a str, String, String)]) -> Option<&'a str> {
    let low = alpha_only(word);
    let pk = phonetic_key(word);
    if pk.len() < 3 {
        return None;
    }
    let word_capitalized = word.chars().next().is_some_and(char::is_uppercase);
    let mut best = (0.0f32, None::<&'a str>);
    for &(term, ref t_pk, ref t_low) in candidates {
        if low == *t_low {
            // Never force-capitalize an everyday lowercase word (e.g. "grant", "chase", "shadow")
            // just because a character shares that name.
            return (word_capitalized && word != term).then_some(term);
        }
        // Guard against turning a shorter real name like "Mariam" into "Mariamma"
        // or "Robert" into "Robertson".
        if t_low.starts_with(&low) && t_low.len() >= low.len() + 2 {
            continue;
        }
        let min_len = low.len().min(t_low.len()) as f32;
        let max_len = low.len().max(t_low.len()) as f32;
        if min_len / max_len < 0.72 {
            continue;
        }
        // Require the consonant skeleton to match closely. Loose raw-similarity
        // phonetic rescues (like "Virgiz" → "Verghese" or "Imanham" → "Ayemenem")
        // require the transcript token to be capitalized so lowercase prose words
        // (e.g. "quarter", "preamble", "pottery") are never rewritten.
        let skel = edit_ratio(&pk, t_pk);
        let raw = edit_ratio(&low, t_low);
        let sc = 0.65 * skel + 0.35 * raw;
        let ok = if skel >= 0.99 {
            raw >= 0.60 || (word_capitalized && pk.len() >= 4 && raw >= 0.24)
        } else {
            word_capitalized && skel >= 0.80 && sc >= 0.84
        };
        if ok && sc > best.0 {
            best = (sc, Some(term));
        }
    }
    best.1
}

fn phonetic_similarity(pk_a: &str, low_a: &str, pk_b: &str, low_b: &str) -> f32 {
    0.65 * edit_ratio(pk_a, pk_b) + 0.35 * edit_ratio(low_a, low_b)
}

fn alpha_only(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Lightweight phonetic consonant-skeleton normalizer (~30 lines, zero deps).
fn phonetic_key(s: &str) -> String {
    let mut norm = alpha_only(s);
    for (from, to) in [
        ("ph", "f"),
        ("gh", "g"),
        ("kh", "k"),
        ("th", "t"),
        ("dh", "d"),
        ("bh", "b"),
        ("ch", "c"),
        ("sh", "s"),
        ("zh", "s"),
        ("ck", "k"),
        ("qu", "k"),
        ("x", "ks"),
        ("v", "w"),
        ("z", "s"),
        ("c", "k"),
        ("y", "i"),
        ("ee", "i"),
        ("oo", "u"),
        ("aa", "a"),
    ] {
        if norm.contains(from) {
            norm = norm.replace(from, to);
        }
    }
    // Collapse consecutive duplicate characters.
    let mut dedup = String::with_capacity(norm.len());
    let mut prev = '\0';
    for ch in norm.chars() {
        if ch != prev {
            dedup.push(ch);
            prev = ch;
        }
    }
    // Keep initial letter + all subsequent consonants (dropping silent medial/trailing 'h'
    // after digraph normalization, and treating leading vowels as a single class).
    let mut out = String::with_capacity(dedup.len());
    for (idx, ch) in dedup.chars().enumerate() {
        if idx == 0 {
            if !matches!(ch, 'a' | 'e' | 'i' | 'o' | 'u') {
                out.push(ch);
            } else {
                out.push('a');
            }
        } else if !matches!(ch, 'a' | 'e' | 'i' | 'o' | 'u' | 'h') {
            out.push(ch);
        }
    }
    out
}

/// Normalized Levenshtein similarity in `0.0..=1.0`.
fn edit_ratio(a: &str, b: &str) -> f32 {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let max_len = a.len().max(b.len());
    if max_len == 0 {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    1.0 - (prev[b.len()] as f32 / max_len as f32)
}

fn split_punct(word: &str) -> (&str, &str, &str) {
    let lead_end = word
        .char_indices()
        .find(|(_, c)| c.is_alphanumeric())
        .map_or(word.len(), |(i, _)| i);
    let rest = &word[lead_end..];
    let trail_start = rest
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric())
        .map_or(0, |(i, c)| i + c.len_utf8());
    (
        &word[..lead_end],
        &rest[..trail_start],
        &rest[trail_start..],
    )
}

fn strip_possessive(word: &str) -> (&str, &str) {
    for suffix in ["'s", "’s"] {
        if let Some(stem) = word.strip_suffix(suffix) {
            return (stem, suffix);
        }
    }
    (word, "")
}

fn is_common_word(word: &str) -> bool {
    static COMMON: std::sync::OnceLock<HashSet<&'static str>> = std::sync::OnceLock::new();
    let set = COMMON.get_or_init(|| {
        [
            "the",
            "and",
            "for",
            "that",
            "with",
            "this",
            "from",
            "have",
            "they",
            "were",
            "been",
            "their",
            "there",
            "where",
            "when",
            "what",
            "which",
            "about",
            "into",
            "over",
            "after",
            "before",
            "under",
            "while",
            "other",
            "these",
            "those",
            "would",
            "could",
            "should",
            "being",
            "through",
            "between",
            "against",
            "during",
            "without",
            "within",
            "along",
            "across",
            "behind",
            "beyond",
            "around",
            "among",
            "until",
            "since",
            "never",
            "always",
            "every",
            "first",
            "second",
            "third",
            "great",
            "small",
            "large",
            "young",
            "little",
            "world",
            "water",
            "earth",
            "house",
            "place",
            "story",
            "novel",
            "books",
            "book",
            "author",
            "mother",
            "father",
            "sister",
            "brother",
            "daughter",
            "family",
            "woman",
            "women",
            "people",
            "person",
            "friend",
            "friends",
            "child",
            "children",
            "night",
            "morning",
            "evening",
            "winter",
            "summer",
            "spring",
            "autumn",
            "years",
            "months",
            "weeks",
            "hours",
            "today",
            "tomorrow",
            "yesterday",
            "again",
            "still",
            "might",
            "shall",
            "almost",
            "already",
            "enough",
            "really",
            "actually",
            "perhaps",
            "maybe",
            "though",
            "although",
            "because",
            "however",
            "therefore",
            "instead",
            "rather",
            "either",
            "neither",
            "nothing",
            "something",
            "anything",
            "everything",
            "someone",
            "anyone",
            "everyone",
            "nobody",
            "myself",
            "himself",
            "herself",
            "itself",
            "themselves",
            "ourselves",
            "yourself",
            "between",
            "below",
            "above",
            "under",
            "front",
            "inside",
            "outside",
            "things",
            "thing",
            "times",
            "place",
            "river",
            "ocean",
            "mountain",
            "valley",
            "forest",
            "garden",
            "street",
            "school",
            "church",
            "state",
            "country",
            "nation",
            "history",
            "future",
            "present",
            "machine",
            "system",
            "systems",
            "design",
            "designing",
            "management",
            "output",
            "reliable",
            "scalable",
            "applications",
            "foundations",
            "data",
            "power",
            "human",
            "truth",
            "light",
            "heart",
            "voice",
            "sound",
            "music",
            "dream",
            "dreams",
            "death",
            "blood",
            "stone",
            "glass",
            "paper",
            "money",
            "black",
            "white",
            "green",
            "brown",
            "golden",
            "silver",
            "south",
            "north",
            "east",
            "west",
            "india",
            "america",
            "london",
            "english",
            "american",
            "british",
            "french",
            "german",
            "spanish",
            "coming",
            "going",
            "making",
            "taking",
            "giving",
            "looking",
            "getting",
            "finding",
            "knowing",
            "thinking",
            "feeling",
            "living",
            "working",
            "writing",
            "reading",
            "playing",
            "called",
            "named",
            "known",
            "written",
            "spoken",
            "heard",
            "found",
            "brought",
            "thought",
            "started",
            "ended",
            "began",
            "begun",
            "became",
            "become",
            "comes",
            "covenant",
            "infinity",
            "brother",
            "doctor",
            "captain",
            "master",
            "general",
            "minister",
            "president",
            "professor",
            "chapter",
            "part",
            "series",
            "edition",
            "original",
            "presents",
            "narrated",
            "audible",
            "penguin",
            "random",
            "simon",
            "schuster",
            "harper",
            "recorded",
            "audio",
            "classic",
            "modern",
            "secret",
            "hidden",
            "broken",
            "quiet",
            "silent",
            "empty",
            "strange",
            "simple",
            "single",
            "double",
            "whole",
            "final",
            "early",
            "later",
            "longer",
            "better",
            "worse",
            "higher",
            "lower",
            "closer",
            "deeper",
            "darker",
            "bright",
            "heavy",
            "strong",
            "sweet",
            "bitter",
            "sharp",
            "clean",
            "clear",
            "close",
            "three",
            "four",
            "five",
            "six",
            "seven",
            "eight",
            "nine",
            "ten",
            "twenty",
            "thirty",
            "hundred",
            "thousand",
            "million",
            "billion",
            "january",
            "february",
            "march",
            "april",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
            "cotton",
            "britain",
            "quarter",
            "pottery",
            "patter",
            "portray",
            "preamble",
            "killer",
            "collar",
            "drain",
            "grant",
            "chase",
            "hunter",
            "frost",
            "shadow",
            "crown",
            "grace",
            "price",
            "miles",
            "storm",
            "steel",
            "woods",
            "field",
            "raven",
            "angel",
            "cross",
            "royal",
            "noble",
            "carter",
            "porter",
            "potter",
            "baker",
            "miller",
            "taylor",
            "walker",
            "turner",
            "cooper",
            "parker",
            "foster",
            "palmer",
            "spencer",
            "barton",
            "keller",
            "dorian",
        ]
        .into_iter()
        .collect()
    });
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return true;
    }
    if letters.iter().all(|c| c.is_ascii_alphabetic()) {
        let low: String = letters.iter().map(|c| c.to_ascii_lowercase()).collect();
        low.len() < 4 || set.contains(low.as_str())
    } else {
        // Non-ASCII scripts (Cyrillic, Indic, Arabic, Greek, CJK, accented Latin) are never
        // matched against the English stopword table; only drop 1-letter symbols/initials.
        letters.len() < 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_rare_names_and_surnames_while_filtering_boilerplate() {
        let meta = BookMetadata {
            title: "The Covenant of Water",
            subtitle: "",
            series: &[],
            authors: &["Abraham Verghese".into()],
            narrators: &["Abraham Verghese".into()],
            chapters: &[
                "Opening Credits".into(),
                "Chapter 1".into(),
                "Chapter 2: Parambil".into(),
                "III. Travancore".into(),
            ],
            summary: &[
                "Set in Kerala near Kottayam, Big Ammachi and Mariamma live at Parambil.".into(),
                "\"A masterpiece.\" — New York Times".into(),
            ],
            enriched_terms: &["Digby Kilgour".into(), "Baby Mol".into()],
        };
        let ctx = BookContext::from_metadata(&meta);
        assert!(ctx.terms.iter().any(|t| t == "Abraham Verghese"));
        assert!(ctx.terms.iter().any(|t| t == "Verghese"));
        assert!(ctx.terms.iter().any(|t| t == "Parambil"));
        assert!(ctx.terms.iter().any(|t| t == "Kottayam"));
        assert!(ctx.terms.iter().any(|t| t == "Travancore"));
        assert!(!ctx.terms.iter().any(|t| t == "Opening Credits"));
        assert!(!ctx.terms.iter().any(|t| t.contains("New York Times")));
        // Whisper prompt must exclude leading-article title phrases like "The Covenant of Water".
        assert!(
            !ctx.whisper_terms
                .iter()
                .any(|t| t == "The Covenant of Water")
        );
        assert!(ctx.whisper_terms.iter().any(|t| t == "Verghese"));
        let prompt = ctx.whisper_prompt(180).unwrap();
        assert!(prompt.starts_with("Glossary: "));
        assert!(prompt.len() <= 180);
    }

    #[test]
    fn phonetic_aligner_fixes_real_audiobook_errors_without_false_positives() {
        let terms: Vec<String> = [
            "Abraham Verghese",
            "Verghese",
            "Rabindranath Tagore",
            "Kottayam",
            "Ayemenem",
            "Arundhati Roy",
            "charu kasera",
            "Mariamma",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let (fixed, times) = align_line(
            "By Abraham Virgiz. For Mariam Virgiz. Rubindrunath Tagore. Ornate charu cesera.",
            &[],
            &terms,
            "en-US",
        );
        assert!(times.is_empty());
        assert!(fixed.contains("Abraham Verghese"), "{fixed}");
        assert!(fixed.contains("Mariam Verghese"), "{fixed}");
        assert!(
            !fixed.contains("Mariamma"),
            "must not overwrite Mariam: {fixed}"
        );
        assert!(fixed.contains("Rabindranath Tagore"), "{fixed}");
        assert!(fixed.contains("charu kasera"), "{fixed}");

        let (kottayam, _) = align_line(
            "They drove to cotteym and came back to Imanham near Arun Dati Roy.",
            &[],
            &terms,
            "en-US",
        );
        assert!(kottayam.contains("Kottayam"), "{kottayam}");
        assert!(kottayam.contains("Ayemenem"), "{kottayam}");
        assert!(kottayam.contains("Arundhati Roy"), "{kottayam}");

        // Must never cross sentence boundaries, force-capitalize common lowercase words,
        // or corrupt everyday prose / accented non-English words.
        let extra: Vec<String> = [
            "Grant",
            "Shadow",
            "Parambil",
            "Carter",
            "Arundhati Roy",
            "Müller",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let (prose, _) = align_line(
            "They will grant a quarter preamble in shadow. Arun. Dati Roy paused.",
            &[],
            &extra,
            "en-US",
        );
        assert_eq!(
            prose,
            "They will grant a quarter preamble in shadow. Arun. Dati Roy paused."
        );
        let (de, _) = align_line("Herr Möller sprach.", &[], &extra, "de-DE");
        assert_eq!(de, "Herr Möller sprach.");
    }

    #[test]
    fn phonetic_aligner_keeps_word_timestamps_aligned_and_skips_malayalam() {
        let terms = vec!["Arundhati Roy".to_owned(), "Kottayam".to_owned()];
        let times = vec![(0.0, 0.3), (0.3, 0.6), (0.6, 0.9), (0.9, 1.2), (1.2, 1.6)];
        let (fixed, fixed_times) = align_line("by Arun Dati Roy in", &times, &terms, "en-US");
        assert_eq!(fixed, "by Arundhati Roy in");
        assert_eq!(fixed_times.len(), 4);
        assert_eq!(fixed_times[1], (0.3, 0.9));

        let ml = "പച്ച മഞ്ഞ ചുവപ്പ് കോട്ടയം";
        let (unchanged, _) = align_line(ml, &[], &terms, "ml-IN");
        assert_eq!(unchanged, ml);

        // Mismatched word_times must be preserved unchanged rather than wiped.
        let mismatched = vec![(0.0, 1.0)];
        let (kept, kept_times) = align_line("Abraham Virgiz paused", &mismatched, &terms, "en-US");
        assert_eq!(kept, "Abraham Virgiz paused");
        assert_eq!(kept_times, mismatched);
    }

    #[test]
    fn leading_article_titles_and_lowercase_prose_are_not_corrupted() {
        let terms: Vec<String> = [
            "The Stand",
            "The Trial",
            "The Stranger",
            "The Castle",
            "The Outsider",
            "Dark Tower",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let line = "He tried to stand up down the trail past the stronger man on the coastal road near the outside door of a dark tower.";
        let (out, _) = align_line(line, &[], &terms, "en-US");
        assert_eq!(out, line);
    }

    #[test]
    fn non_latin_and_accented_names_populate_whisper_terms() {
        let ru = BookContext::from_metadata(&BookMetadata {
            title: "Преступление и наказание",
            authors: &["Фёдор Достоевский".into()],
            ..Default::default()
        });
        assert!(
            ru.whisper_terms.iter().any(|t| t == "Достоевский"),
            "{:?}",
            ru.whisper_terms
        );

        let es = BookContext::from_metadata(&BookMetadata {
            title: "Cien años de soledad",
            authors: &["José García".into()],
            ..Default::default()
        });
        assert!(es.terms.iter().any(|t| t == "José"), "{:?}", es.terms);
        assert!(
            es.whisper_terms.iter().any(|t| t == "José García"),
            "{:?}",
            es.whisper_terms
        );
    }
}
