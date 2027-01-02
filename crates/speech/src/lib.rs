//! Turns narration into sentences with a time for every word, using TinyASR's
//! language packs. Desktop and Android share it, so a language reads the same
//! on both.
//!
//! Everything runs on the device. Downloading a pack is up to the app; this
//! says which file to get ([`packs_for`]) and unpacks it ([`unpack`]).

#[cfg(target_os = "android")]
mod android;
pub mod context;
mod packs;

use std::io::Read;
use std::path::Path;

pub use context::{BookContext, BookMetadata, align_line};
pub use packs::{PACKS, Pack, REVISION};

/// The audio rate everything here takes: 16 kHz mono.
pub const RATE: u32 = tinyasr::SAMPLE_RATE;

/// Tells speech from silence and music. Every pack needs it, and it is small,
/// so it is part of the app rather than one more download. Silero VAD, MIT.
static VOICE_DETECTOR: &[u8] = include_bytes!("../assets/silero_vad.onnx.gz");

impl Pack {
    /// Where to download it.
    pub fn url(&self) -> String {
        format!(
            "https://raw.githubusercontent.com/dkaraush/tinyasr/{REVISION}/models/{}.tzf.gz",
            self.id
        )
    }

    /// Rounded-up decimal megabytes for download labels.
    pub fn megabytes(&self) -> u64 {
        self.bytes.div_ceil(1_000_000)
    }

    /// The languages it reads, by name: `["Tamil", "Telugu", …]`.
    pub fn names(&self) -> Vec<&'static str> {
        let mut names: Vec<_> = self
            .languages
            .iter()
            .map(|code| packs::name(code))
            .collect();
        names.dedup();
        names
    }

    /// The code this pack uses for `language`, or `None` when it can't read
    /// it. `"no"` finds the first Norwegian, `"zh-TW"` the traditional script.
    pub fn code(&self, language: &str) -> Option<&'static str> {
        let wanted = match language.to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" => "zh-Hans".to_owned(),
            "zh-tw" | "zh-hk" => "zh-Hant".to_owned(),
            "nb" => "no".to_owned(),
            other => other.to_owned(),
        };
        let primary = |code: &str| code.split(['-', '_']).next().unwrap_or(code).to_owned();
        let find = |same: &dyn Fn(&str) -> bool| self.languages.iter().copied().find(|c| same(c));
        find(&|code| code.eq_ignore_ascii_case(&wanted))
            .or_else(|| find(&|code| primary(code) == primary(&wanted)))
    }
}

/// The packs that read `language` (`"ml"`, `"ml-IN"`), the best first.
pub fn packs_for(language: &str) -> impl Iterator<Item = &'static Pack> {
    PACKS
        .iter()
        .filter(move |pack| pack.code(language).is_some())
}

/// Unpacks a downloaded pack into the file [`Reader::open`] takes.
pub fn unpack(pack: &Pack, download: &Path, to: &Path) -> std::io::Result<()> {
    let from = flate2::read::GzDecoder::new(std::fs::File::open(download)?);
    let mut file = std::fs::File::create(to)?;
    // One byte more than expected is enough to know it's the wrong file.
    let size = std::io::copy(&mut from.take(pack.unpacked + 1), &mut file)?;
    if size != pack.unpacked {
        return Err(std::io::Error::other("The language pack is the wrong size"));
    }
    file.sync_all()
}

/// One word, with its times in seconds from the start of the audio.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    /// As written, with its punctuation.
    pub text: String,
    /// When it is first heard.
    pub start: f64,
    /// When it has been said.
    pub end: f64,
}

/// A language pack held in memory.
pub struct Reader {
    models: tinyasr::Models,
}

impl Reader {
    /// Loads an unpacked pack, to read with that many threads.
    pub fn open(pack: &Path, threads: usize) -> Result<Self, String> {
        let mut detector = Vec::new();
        flate2::read::GzDecoder::new(VOICE_DETECTOR)
            .read_to_end(&mut detector)
            .map_err(|error| error.to_string())?;
        let asr = std::fs::read(pack).map_err(|error| error.to_string())?;
        let mut models = tinyasr::Models::load(tinyasr::Files {
            asr: &asr,
            vad: &detector,
        })?;
        models.set_threads(threads);
        Ok(Self { models })
    }

    /// Starts on a stretch of audio in one of the pack's languages.
    pub fn read(&self, language: &str) -> Result<Reading<'_>, String> {
        self.read_with_context(language, &[], &[])
    }

    /// Starts on a stretch of audio in one of the pack's languages, biasing
    /// beam search toward rare words in `sources` `(text, weight)` or explicit
    /// `phrases`.
    pub fn read_with_context(
        &self,
        language: &str,
        sources: &[(&str, f32)],
        phrases: &[&str],
    ) -> Result<Reading<'_>, String> {
        tinyasr::Transcription::new(&self.models, language, tinyasr::DEFAULT_BEAM).map(
            |mut heard| {
                if !sources.is_empty() {
                    heard.set_context(sources, 0.0);
                } else if !phrases.is_empty() {
                    heard.set_context_phrases(phrases, 0.0);
                }
                let english = language
                    .split(['-', '_'])
                    .next()
                    .is_some_and(|code| code.eq_ignore_ascii_case("en"));
                Reading {
                    heard,
                    gate: Gate::default(),
                    samples: 0,
                    finished: false,
                    english,
                }
            },
        )
    }
}

/// Audio being read, a stretch at a time.
pub struct Reading<'a> {
    heard: tinyasr::Transcription<'a>,
    gate: Gate,
    samples: usize,
    finished: bool,
    english: bool,
}

impl Reading<'_> {
    /// Adds the 16 kHz mono audio that follows.
    pub fn push(&mut self, samples: &[f32]) {
        self.samples += samples.len();
        self.heard.push(samples);
    }

    /// Says that no more audio follows, so the end of it is read too.
    pub fn finish(&mut self) {
        self.finished = true;
        self.heard.finish();
    }

    /// The next words, usually a sentence or a few. `None` until there is
    /// more audio, or at the end.
    pub fn words(&mut self) -> Option<Vec<Word>> {
        let english = self.english;
        for heard in self.heard.by_ref() {
            let mut words = self.gate.pass(whole_words(heard));
            normalize_english_quotes(english, &mut words);
            if !words.is_empty() {
                return Some(words);
            }
        }
        if !self.finished {
            return None;
        }
        let mut words = self.gate.end(self.samples as f64 / f64::from(RATE))?;
        normalize_english_quotes(english, &mut words);
        Some(words)
    }
}

fn normalize_english_quotes(english: bool, words: &mut [Word]) {
    if !english {
        return;
    }
    for word in words {
        if word.text.contains(['«', '»']) {
            word.text = word.text.replace(['«', '»'], "\"");
        }
    }
}

/// Keeps out words nobody said. Over music some packs hear a single "okay" or
/// "thank you", with nothing around it. Narration has more words close by, so
/// one or two by themselves wait until those come.
#[derive(Default)]
struct Gate {
    /// When the last word let through ended. The start of the audio is no
    /// word: what came before it is unknown.
    until: Option<f64>,
    alone: Vec<Word>,
}

/// Words with no others this many seconds before or after aren't narration.
const ALONE: f64 = 6.;
/// As many words as are doubted when they come alone.
const FEW: usize = 2;

impl Gate {
    fn pass(&mut self, mut words: Vec<Word>) -> Vec<Word> {
        let Some(start) = words.first().map(|word| word.start) else {
            return words;
        };
        let mut said = std::mem::take(&mut self.alone);
        if said.last().is_some_and(|word| start - word.end > ALONE) {
            said.clear();
        }
        let far = self.until.is_none_or(|until| start - until > ALONE);
        if words.len() <= FEW && said.is_empty() && far {
            self.alone = words;
            return Vec::new();
        }
        said.append(&mut words);
        self.until = said.last().map(|word| word.end);
        said
    }

    /// The words still waiting when the audio ends, `length` seconds in, if
    /// more could have followed them.
    fn end(&mut self, length: f64) -> Option<Vec<Word>> {
        let words = std::mem::take(&mut self.alone);
        let end = words.last()?.end;
        (length - end <= ALONE).then_some(words)
    }
}

/// Puts words the engine cut into syllables or characters back together, and
/// lets each word last until the next one starts.
///
/// Languages written without spaces come one character at a time. Read along
/// tells words apart by their spaces, so those are joined up to the next
/// punctuation.
fn whole_words(heard: Vec<tinyasr::Word>) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::with_capacity(heard.len());
    for piece in heard {
        let (start, end) = (f64::from(piece.start), f64::from(piece.end));
        // "はい。." has the full stop of two scripts.
        let text = piece.text.trim();
        let text = match text.strip_suffix('.') {
            Some(before) if before.ends_with(['。', '！', '？', '।', '۔']) => before,
            _ => text,
        };
        if text.is_empty() {
            continue;
        }
        match words.last_mut() {
            Some(last) if piece.join && !ends_clause(&last.text) => {
                last.text.push_str(text);
                last.end = end.max(last.end);
            }
            // Punctuation that came by itself belongs to the word before it.
            Some(last) if !text.chars().any(char::is_alphanumeric) => {
                if !ends_sentence(&last.text) {
                    last.text.push_str(text);
                }
                last.end = end.max(last.end);
            }
            _ => words.push(Word {
                text: text.to_owned(),
                start,
                end,
            }),
        }
    }
    // It ends a sentence that is cut off with dots. Audio is read a stretch at
    // a time, so that is where the stretch ended and not the narrator.
    if let Some(last) = words.last_mut()
        && let Some(text) = last.text.strip_suffix("...")
        && !text.is_empty()
    {
        last.text = text.to_owned();
    }
    // The engine often ends a word a few hundredths of a second after it
    // starts, which would light it up for a blink.
    let starts: Vec<f64> = words.iter().skip(1).map(|word| word.start).collect();
    for (index, word) in words.iter_mut().enumerate() {
        let rest = starts.get(index).copied().unwrap_or(f64::INFINITY);
        word.end = if rest - word.end <= LONGEST_CARRY {
            rest.max(word.start)
        } else {
            word.end + SHORT_CARRY
        };
    }
    words
}

/// A gap up to this long after a word is taken as part of it.
const LONGEST_CARRY: f64 = 0.45;
/// How much longer a word before a real pause lasts than the engine says.
const SHORT_CARRY: f64 = 0.2;

fn ends_clause(text: &str) -> bool {
    text.ends_with(['。', '，', '！', '？', '、', '；', '：', '…', '។', '၊', '။'])
}

/// Whether a sentence ends with `word`.
pub fn ends_sentence(word: &str) -> bool {
    word.trim_end_matches(['"', '\'', '”', '’', '»', ')', ']', '」', '』'])
        .ends_with([
            '.', '!', '?', '…', '。', '！', '？', '।', '॥', '؟', '۔', '።', '។', '။', '։',
        ])
}

/// Whether `word` is a title before a name, whose full stop ends nothing:
/// "Mr. Bennet".
pub fn is_title(word: &str) -> bool {
    word.trim_start_matches(['"', '\'', '“', '‘', '«', '(', '['])
        .strip_suffix('.')
        .is_some_and(|word| {
            [
                "Mr", "Mrs", "Ms", "Dr", "Prof", "St", "Rev", "Gen", "Capt", "Lt", "Sgt", "Mme",
                "Mlle", "Hr", "Fr", "Sr", "Sra", "Dra",
            ]
            .contains(&word)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_no_end_of_a_sentence() {
        for word in ["Mr.", "“Mrs.", "Dr.", "St."] {
            assert!(is_title(word), "{word}");
        }
        for word in ["Mr", "sister.", "him.”", "."] {
            assert!(!is_title(word), "{word}");
        }
    }

    fn piece(text: &str, start: f32, end: f32, join: bool) -> tinyasr::Word {
        tinyasr::Word {
            text: text.into(),
            start,
            end,
            join,
        }
    }

    #[test]
    fn a_language_finds_its_pack() {
        let first = |language: &str| packs_for(language).next().map(|pack| pack.id);
        assert_eq!(first("ml-IN"), Some("ta-te-kn-ml"));
        assert_eq!(first("hi"), Some("hi-mr-ur"));
        assert_eq!(first("en-GB"), Some("en"));
        assert_eq!(first("ru"), Some("en-ru-uk"));
        assert_eq!(first("no"), Some("nl-sv-no-da-is-af"));
        assert_eq!(first("ca-ES"), None);
        // Malay and Malayalam, Kannada and Kashmiri: close, but not the same.
        assert_eq!(first("ms"), Some("id-ms"));
        assert_eq!(first("ks-IN"), None);
    }

    #[test]
    fn a_pack_knows_its_own_code_for_a_language() {
        let code = |language: &str| packs_for(language).next().and_then(|p| p.code(language));
        assert_eq!(code("en"), Some("en-US"));
        assert_eq!(code("en-GB"), Some("en-GB"));
        assert_eq!(code("en-AU"), Some("en-AU"));
        assert_eq!(code("en-NZ"), Some("en-US"));
        assert_eq!(code("zh-CN"), Some("zh-Hans"));
        assert_eq!(code("zh-TW"), Some("zh-Hant"));
        assert_eq!(code("yue-CN"), Some("yue"));
        assert_eq!(code("pt-BR"), Some("pt"));
        assert_eq!(code("ku"), Some("ku-Kurmanji"));
    }

    #[test]
    fn packs_are_told_apart_and_small() {
        for (index, pack) in PACKS.iter().enumerate() {
            assert!(PACKS[..index].iter().all(|other| other.id != pack.id));
            assert_eq!(pack.sha256.len(), 64);
            assert!(pack.megabytes() <= 40 && pack.unpacked > pack.bytes);
        }
    }

    #[test]
    fn every_language_has_a_name() {
        for pack in PACKS {
            assert!(!pack.names().contains(&"Other"), "{}", pack.id);
        }
        let ours = packs_for("ml").next().unwrap();
        assert_eq!(ours.names(), ["Tamil", "Telugu", "Kannada", "Malayalam"]);
    }

    #[test]
    fn words_last_until_the_next_one_or_a_pause() {
        let words = whole_words(vec![
            piece("It", 1.0, 1.04, false),
            piece("was.", 1.4, 1.44, false),
            piece("Then", 4.0, 4.5, false),
        ]);
        assert!((words[0].end - 1.4).abs() < 1e-6);
        assert!((words[1].end - 1.64).abs() < 1e-6);
        assert!((words[2].end - 4.7).abs() < 1e-6);
    }

    #[test]
    fn a_word_alone_in_music_is_left_out() {
        let word = |start: f64| {
            vec![Word {
                text: "Okay.".into(),
                start,
                end: start + 0.5,
            }]
        };
        let mut gate = Gate::default();
        assert!(gate.pass(word(2.)).is_empty());
        assert!(gate.end(30.).is_none());
        // Twenty seconds in, then nothing for another ten.
        assert!(gate.pass(word(20.)).is_empty());
        assert!(gate.end(30.).is_none());
        // "Prologue." after the opening music, and then the narration.
        assert!(gate.pass(word(20.)).is_empty());
        assert_eq!(gate.pass(word(23.)).len(), 2);
        // A short answer in a conversation goes straight through.
        assert_eq!(gate.pass(word(25.)).len(), 1);
        // One word at the end of a stretch may be the start of more.
        assert!(gate.pass(word(40.)).is_empty());
        assert_eq!(gate.end(41.).unwrap().len(), 1);
    }

    #[test]
    fn dots_where_the_audio_was_cut_are_dropped() {
        let words = whole_words(vec![
            piece("the", 0., 0.1, false),
            piece("way...", 0.2, 0.4, false),
        ]);
        assert_eq!(words[1].text, "way");
    }

    #[test]
    fn characters_join_into_clauses() {
        let words = whole_words(vec![
            piece("今", 0.0, 0.1, false),
            piece("天，", 0.1, 0.2, true),
            piece("好", 0.4, 0.5, true),
            piece("。", 0.5, 0.5, false),
        ]);
        let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        assert_eq!(texts, ["今天，", "好。"]);
    }

    #[test]
    fn sentences_end_in_every_script() {
        for word in ["end.", "है।", "رہا۔", "吗？", "“stop!”"] {
            assert!(ends_sentence(word), "{word}");
        }
        assert!(!ends_sentence("Mr"));
    }

    #[test]
    fn an_unpacked_file_of_the_wrong_size_is_refused() {
        let folder = std::env::temp_dir().join("unabridged-speech-unpack");
        std::fs::create_dir_all(&folder).unwrap();
        let (from, to) = (folder.join("pack.gz"), folder.join("pack"));
        // The voice detector is a gzip file of another size.
        std::fs::write(&from, VOICE_DETECTOR).unwrap();
        assert!(unpack(&PACKS[0], &from, &to).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
