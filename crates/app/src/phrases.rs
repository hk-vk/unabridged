//! Breaks recognised sentences into the short phrases read along shows, so it
//! follows word by word: a line at a time, each word lit as it is spoken.
//!
//! Only for display. The cache keeps whole sentences, so chapters transcribed
//! before this need no second pass.

use std::ops::Range;

use crate::transcript::Line;

/// One word of a phrase: where it sits in the text and when it is spoken.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub range: Range<usize>,
    pub start: f64,
    pub end: f64,
}

/// One line on screen, with absolute book times in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub words: Vec<Word>,
    /// Whether this phrase starts its sentence, rather than carrying it on.
    pub opens: bool,
}

/// A phrase longer than this many characters is broken again.
const LONGEST: usize = 60;
/// No break leaves fewer characters than this on either side.
const SHORTEST: usize = 14;
/// A silence this long (seconds) is a natural place to break.
const PAUSE: f64 = 0.25;

/// The phrases of one recognised sentence.
pub fn split(line: &Line) -> Vec<Phrase> {
    let words = timed_words(line);
    let mut pieces = Vec::new();
    break_up(&line.text, &words, &mut pieces);
    pieces
        .into_iter()
        .enumerate()
        .map(|(index, words)| {
            let base = words[0].range.start;
            let (first, last) = (&words[0], &words[words.len() - 1]);
            Phrase {
                start: first.start,
                end: last.end,
                text: line.text[base..last.range.end].to_string(),
                words: words
                    .iter()
                    .map(|word| Word {
                        range: word.range.start - base..word.range.end - base,
                        ..word.clone()
                    })
                    .collect(),
                opens: index == 0,
            }
        })
        .collect()
}

/// One recognised sentence as a single line.
pub fn whole(line: &Line) -> Phrase {
    Phrase {
        start: line.start,
        end: line.end,
        text: line.text.clone(),
        words: timed_words(line),
        opens: true,
    }
}

/// Byte ranges of the whitespace-separated words of `text`.
fn word_ranges(text: &str) -> Vec<Range<usize>> {
    text.split_whitespace()
        .map(|word| {
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            start..start + word.len()
        })
        .collect()
}

/// The line's words with their times: the engine's when it gave one for each
/// word, otherwise shared out by length, with a breath after punctuation.
fn timed_words(line: &Line) -> Vec<Word> {
    let ranges = word_ranges(&line.text);
    if ranges.len() == line.words.len() {
        // Never before the word ahead of it, so phrases stay in order.
        let mut earliest = line.start;
        return ranges
            .into_iter()
            .zip(&line.words)
            .map(|(range, &(start, end))| {
                let start = start.max(earliest);
                earliest = start;
                Word {
                    range,
                    start,
                    end: end.max(start),
                }
            })
            .collect();
    }
    let weights: Vec<(f64, f64)> = ranges
        .iter()
        .map(|range| {
            let word = &line.text[range.clone()];
            let breath = match ending(word) {
                Some('.' | '!' | '?' | '…') => 6.,
                Some(',' | ';' | ':' | '—' | '–') => 3.,
                _ => 0.,
            };
            (word.chars().count() as f64 + 1., breath)
        })
        .collect();
    // The sentence ends with its last word, so that one takes no breath.
    let spoken: f64 = weights.iter().map(|(word, breath)| word + breath).sum();
    let total = spoken - weights.last().map_or(0., |(_, breath)| *breath);
    let scale = (line.end - line.start).max(0.) / total.max(1.);
    let mut at = line.start;
    ranges
        .into_iter()
        .zip(weights)
        .map(|(range, (word, breath))| {
            let start = at;
            at += (word + breath) * scale;
            Word {
                range,
                start,
                end: start + word * scale,
            }
        })
        .collect()
}

/// Splits `words` at the best break until every piece is short enough.
fn break_up<'a>(text: &str, words: &'a [Word], out: &mut Vec<&'a [Word]>) {
    let (Some(first), Some(last)) = (words.first(), words.last()) else {
        return;
    };
    let count = |from: usize, to: usize| text[from..to].chars().count();
    let total = count(first.range.start, last.range.end);
    let best = (total > LONGEST)
        .then(|| {
            (1..words.len())
                .filter_map(|at| {
                    let left = count(first.range.start, words[at - 1].range.end);
                    let right = count(words[at].range.start, last.range.end);
                    let lopsided = left.abs_diff(right) as f64 / total as f64;
                    (left.min(right) >= SHORTEST).then(|| {
                        (
                            at,
                            break_quality(text, &words[at - 1], &words[at]) - lopsided,
                        )
                    })
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
        })
        .flatten();
    match best {
        Some((at, _)) => {
            break_up(text, &words[..at], out);
            break_up(text, &words[at..], out);
        }
        None => out.push(words),
    }
}

/// How natural it is to start a new line between two words.
fn break_quality(text: &str, before: &Word, after: &Word) -> f64 {
    // Words that open a clause, and words that shouldn't be left hanging at
    // the end of a line.
    const OPENERS: &[&str] = &[
        "and", "as", "because", "before", "but", "for", "if", "in", "into", "like", "or", "so",
        "than", "that", "to", "when", "where", "which", "while", "who", "with",
    ];
    const HANGING: &[&str] = &[
        "a", "an", "and", "are", "at", "be", "been", "but", "by", "can", "could", "for", "from",
        "had", "has", "have", "her", "his", "i", "in", "is", "its", "my", "of", "on", "or", "our",
        "should", "that", "the", "their", "these", "they", "this", "to", "very", "was", "we",
        "were", "will", "with", "would", "you", "your",
    ];
    let word = &text[before.range.clone()];
    // "Mr." ends nothing, and belongs with the name after it.
    if speech::is_title(word) {
        return -0.4;
    }
    let punctuation = match ending(word) {
        Some('.' | '!' | '?' | '…') => 1.,
        Some(';' | ':' | '—' | '–') => 0.9,
        Some(',') => 0.7,
        _ => 0.,
    };
    let is = |list: &[&str], word: &str| list.contains(&word.to_lowercase().as_str());
    let opener = if is(OPENERS, &text[after.range.clone()]) {
        0.3
    } else {
        0.
    };
    let pause = if after.start - before.end >= PAUSE {
        0.5
    } else {
        0.
    };
    let hanging = if is(HANGING, word) { 0.4 } else { 0. };
    f64::max(punctuation, pause).max(opener) - hanging
}

/// The last character of `word`, looking inside closing quotes and brackets.
fn ending(word: &str) -> Option<char> {
    word.trim_end_matches(['"', '\'', '”', '’', ')', ']'])
        .chars()
        .next_back()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64, end: f64, text: &str) -> Line {
        Line {
            start,
            end,
            text: text.into(),
            words: Vec::new(),
        }
    }

    #[test]
    fn a_whole_sentence_is_one_line_with_its_word_times() {
        let sentence = line(
            0.,
            8.,
            "Review rough drafts of the reports, then look again at the finished ones.",
        );
        let phrase = whole(&sentence);
        assert_eq!(phrase.text, sentence.text);
        assert!(phrase.opens);
        assert_eq!(phrase.words.len(), sentence.text.split_whitespace().count());
    }

    #[test]
    fn a_short_sentence_stays_one_line() {
        let phrases = split(&line(10., 12., "And then it rained."));
        assert_eq!(phrases.len(), 1);
        assert_eq!(phrases[0].text, "And then it rained.");
        assert!(phrases[0].opens);
        assert_eq!((phrases[0].start, phrases[0].words.len()), (10., 4));
        assert!((phrases[0].end - 12.).abs() < 1e-9);
    }

    #[test]
    fn a_long_sentence_breaks_into_short_phrases_without_losing_words() {
        let text = "But recall the pencil experiment, and understand that this will very likely go against your emotional grain, because monitoring the results of delegation resembles the monitoring used in quality assurance.";
        let phrases = split(&line(0., 14., text));
        assert!(phrases.len() > 2);
        assert!(phrases.iter().all(|p| p.text.chars().count() <= LONGEST));
        let joined: Vec<&str> = phrases.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(joined.join(" "), text);
        assert!(phrases[0].opens && phrases[1..].iter().all(|p| !p.opens));
        assert!(phrases.windows(2).all(|p| p[0].end <= p[1].start));
        for phrase in &phrases {
            for word in &phrase.words {
                assert!(!phrase.text[word.range.clone()].contains(' '));
            }
        }
    }

    #[test]
    fn lines_break_at_punctuation_before_anywhere_else() {
        let phrases = split(&line(
            0.,
            6.,
            "Review rough drafts of the reports, then look again at the finished ones.",
        ));
        assert_eq!(phrases[0].text, "Review rough drafts of the reports,");
        assert_eq!(phrases[1].text, "then look again at the finished ones.");
    }

    #[test]
    fn a_title_stays_with_its_name() {
        let phrases = split(&line(
            0.,
            8.,
            "She had been waiting all morning for a letter from Mr. Bennet about the dance at the hall.",
        ));
        assert!(phrases.len() > 1);
        assert!(phrases.iter().all(|phrase| !phrase.text.ends_with("Mr.")));
    }

    #[test]
    fn words_use_the_engines_times_when_it_gave_them() {
        let mut spoken = line(5., 9., "Wait for it.");
        spoken.words = vec![(5., 5.4), (7.5, 7.8), (7.8, 9.)];
        let words = split(&spoken).remove(0).words;
        assert_eq!((words[1].start, words[1].end), (7.5, 7.8));
        // A count that doesn't fit the text is ignored.
        spoken.words.pop();
        let words = split(&spoken).remove(0).words;
        assert!(words[1].start < 7.);
    }

    #[test]
    fn text_without_spaces_or_words_is_left_alone() {
        assert!(split(&line(0., 1., "  ")).is_empty());
        let long = "字".repeat(LONGEST * 2);
        assert_eq!(split(&line(0., 9., &long)).len(), 1);
    }
}
