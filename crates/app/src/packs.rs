//! Read along with TinyASR's language packs: a download of 30 to 40 MB reads
//! one language, or a few that go together. Runs on the processor of any
//! computer, and gives a time for every word.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, TryLockError};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use speech::{Pack, Reader, Word};

use crate::transcript::Line;
use crate::whisper::{self, OpenAudio, Request};

/// The pack held in memory, and its ID.
static READER: Mutex<Option<(&'static str, Reader)>> = Mutex::new(None);
static FOREGROUND_REQUESTS: AtomicUsize = AtomicUsize::new(0);
/// The ID of the pack in [`READER`], to be asked while that is in use.
static LOADED: Mutex<Option<&'static str>> = Mutex::new(None);
/// Packs being removed, by ID: whatever reads with one stops.
static REMOVING: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// A pack that reads `locale`: one that's here already, or else the best one
/// to download.
pub fn pack_for(locale: &str) -> Option<&'static Pack> {
    speech::packs_for(locale)
        .find(|pack| installed(pack))
        .or_else(|| speech::packs_for(locale).next())
}

/// Whether `pack` is downloaded and usable on disk. Accepts any valid `.tzf`
/// header (not just the latest unpacked byte count) so an app update that
/// refreshes a pack never strands an offline listener without it.
pub fn installed(pack: &Pack) -> bool {
    path(pack).is_ok_and(|path| is_valid_tzf(&path))
}

fn is_valid_tzf(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    if meta.len() < 16 {
        return false;
    }
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).is_ok() && &magic[..3] == b"TZF" && magic[3].is_ascii_digit()
}

/// Whether a newer version of this same pack ID is available to download.
pub fn update_available(pack: &Pack) -> bool {
    path(pack).is_ok_and(|path| {
        is_valid_tzf(&path) && path.metadata().is_ok_and(|m| m.len() != pack.unpacked)
    })
}

/// A better pack superseding `pack` that isn't installed yet (for example,
/// upgrading existing `en-ru-uk` users to the dedicated `en` pack).
pub fn upgrade_for(pack: &Pack) -> Option<&'static Pack> {
    if pack.id == "en-ru-uk" {
        return speech::packs_for("en").find(|p| p.id == "en" && !installed(p));
    }
    None
}

/// Removes packs superseded by `pack` once it is verified on disk, keeping any
/// pack whose other languages are still used by books in the library.
pub fn retire_superseded(pack: &Pack, library_locales: &[String]) {
    if pack.id != "en" || !installed(pack) {
        return;
    }
    let Some(old) = speech::PACKS.iter().find(|p| p.id == "en-ru-uk") else {
        return;
    };
    if !installed(old) {
        return;
    }
    let needs_old = library_locales.iter().any(|locale| {
        let lang = locale.split(['-', '_']).next().unwrap_or(locale);
        lang.eq_ignore_ascii_case("ru") || lang.eq_ignore_ascii_case("uk")
    });
    if !needs_old {
        let _ = remove(old);
    }
}

/// "Tamil, Telugu, Kannada and Malayalam", with `first` in front when the
/// pack reads it.
pub fn title(pack: &Pack, first: Option<&str>) -> String {
    let mut names = pack.names();
    if let Some(at) = first.and_then(|first| names.iter().position(|name| *name == first)) {
        let first = names.remove(at);
        names.insert(0, first);
    }
    listed(names)
}

/// What Settings says of the packs `here` while their list is closed.
pub fn summed(here: &[&Pack]) -> String {
    match here {
        [] => "None added".into(),
        [pack] => format!("{}, {} MB", title(pack, None), pack.megabytes()),
        packs => format!(
            "{} packs, {} MB",
            packs.len(),
            packs.iter().map(|pack| pack.megabytes()).sum::<u64>()
        ),
    }
}

/// "Telugu, Kannada and Malayalam".
pub fn listed(names: impl IntoIterator<Item = &'static str>) -> String {
    let names: Vec<_> = names.into_iter().collect();
    match names.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

fn path(pack: &Pack) -> Result<PathBuf> {
    Ok(whisper::models_directory()?.join(format!("{}.tzf", pack.id)))
}

/// Downloads `pack`, going on from an earlier try, and unpacks it. Reports
/// progress from zero to one.
pub fn download(pack: &'static Pack, progress: impl FnMut(f32)) -> Result<()> {
    download_from(&pack.url(), pack, &path(pack)?, progress)
}

fn download_from(url: &str, pack: &Pack, path: &Path, mut progress: impl FnMut(f32)) -> Result<()> {
    let _guard = whisper::MODEL_IO
        .lock()
        .map_err(|_| anyhow::anyhow!("Model download lock failed"))?;
    if is_valid_tzf(path) && path.metadata().is_ok_and(|m| m.len() == pack.unpacked) {
        progress(1.);
        return Ok(());
    }
    std::fs::create_dir_all(path.parent().context("No models directory")?)?;
    let packed = path.with_extension("tzf.gz");
    // Include short sha256 prefix so an interrupted partial file from an older pack
    // revision is never resumed with Range against a newer revision.
    let rev_tag = &pack.sha256[..pack.sha256.len().min(8)];
    let partial = path.with_extension(format!("{rev_tag}.tzf.gz.part"));
    let _ = std::fs::remove_file(path.with_extension("tzf.gz.part"));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(whisper::download_and_verify(
            url,
            pack.bytes,
            pack.sha256,
            &partial,
            &packed,
            &mut progress,
        ))?;
    // Unpacked aside and moved into place, so a crash never leaves half of it.
    let unpacked = path.with_extension("tzf.new");
    let result =
        speech::unpack(pack, &packed, &unpacked).and_then(|()| std::fs::rename(&unpacked, path));
    let _ = std::fs::remove_file(&packed);
    if result.is_err() {
        let _ = std::fs::remove_file(&unpacked);
    } else {
        // Stop any active reader for this pack and drop it so an in-place update
        // loads the new file without blocking on a long transcription pass.
        unload_pack(pack.id)?;
        crate::transcript::bump_cache_version();
    }
    Ok(result?)
}

fn unload_pack(pack_id: &'static str) -> Result<()> {
    if loaded() != Some(pack_id) {
        return Ok(());
    }
    struct Leaving(&'static str);
    impl Drop for Leaving {
        fn drop(&mut self) {
            if let Ok(mut removing) = REMOVING.lock()
                && let Some(at) = removing.iter().position(|id| *id == self.0)
            {
                removing.swap_remove(at);
            }
        }
    }
    REMOVING
        .lock()
        .map_err(|_| anyhow::anyhow!("Speech engine lock failed"))?
        .push(pack_id);
    let _leaving = Leaving(pack_id);
    while loaded() == Some(pack_id) {
        match READER.try_lock() {
            Ok(mut reader) => {
                if loaded() == Some(pack_id) {
                    *reader = None;
                    set_loaded(None);
                }
                break;
            }
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(10)),
            Err(TryLockError::Poisoned(_)) => bail!("Speech engine lock failed"),
        }
    }
    Ok(())
}

fn loaded() -> Option<&'static str> {
    LOADED.lock().ok().and_then(|loaded| *loaded)
}

/// Only with [`READER`] locked.
fn set_loaded(id: Option<&'static str>) {
    if let Ok(mut loaded) = LOADED.lock() {
        *loaded = id;
    }
}

/// Whether `pack` is on its way out, so nothing should read with it.
pub fn removing(pack: &Pack) -> bool {
    REMOVING
        .lock()
        .is_ok_and(|removing| removing.contains(&pack.id))
}

/// Deletes a downloaded pack, and lets go of it if it's in memory. Stops a
/// chapter being read with it first. Other downloads aren't waited for, as
/// only a pack that is here can be removed.
pub fn remove(pack: &Pack) -> Result<()> {
    remove_at(&path(pack)?, pack)
}

fn remove_at(path: &Path, pack: &Pack) -> Result<()> {
    unload_pack(pack.id)?;
    let rev_tag = &pack.sha256[..pack.sha256.len().min(8)];
    let _ = std::fs::remove_file(path.with_extension("tzf.gz.part"));
    let _ = std::fs::remove_file(path.with_extension(format!("{rev_tag}.tzf.gz.part")));
    let res = match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    };
    crate::transcript::bump_cache_version();
    res
}

/// Transcribes a `range` of a file in seconds with `pack`, giving each
/// sentence as it is heard. A `prefetch` runs only while nothing else is
/// being read.
#[allow(clippy::too_many_arguments)]
pub fn transcribe(
    pack: &'static Pack,
    audio: &Path,
    range: Range<f64>,
    locale: &str,
    context: &speech::BookContext,
    prefetch: bool,
    stop: &dyn Fn() -> bool,
    on_line: impl FnMut(Line),
) -> Result<Vec<Line>> {
    let stop = || stop() || removing(pack);
    let request = Request::new(&FOREGROUND_REQUESTS, prefetch, &stop);
    let mut reader = request.lock(&READER)?;
    if reader.as_ref().is_none_or(|(id, _)| *id != pack.id) {
        // Free the old pack before loading the new one.
        *reader = None;
        set_loaded(Some(pack.id));
        // Said before looking, so a removal either sees it or is seen.
        request.check()?;
        let loaded = Reader::open(&path(pack)?, threads()).map_err(anyhow::Error::msg)?;
        *reader = Some((pack.id, loaded));
    }
    let (_, reader) = reader.as_ref().context("Speech engine unavailable")?;
    let language = pack.code(locale).context("Not in this language pack")?;
    transcribe_with(
        reader,
        language,
        audio,
        range.start,
        range.end,
        context,
        &request,
        on_line,
    )
}

#[allow(clippy::too_many_arguments)]
fn transcribe_with(
    reader: &Reader,
    language: &str,
    audio: &Path,
    from: f64,
    to: f64,
    context: &speech::BookContext,
    request: &Request<'_>,
    mut on_line: impl FnMut(Line),
) -> Result<Vec<Line>> {
    request.check()?;
    ensure!(
        from.is_finite() && to.is_finite() && from >= 0. && to > from,
        "Invalid transcription range"
    );
    let mut owned_sources: Vec<(String, f32)> = context.sources.clone();
    // Malayalam books on Audible often have Romanized titles/authors/names;
    // convert only the extracted proper-noun terms (not full English blurbs)
    // into Malayalam script so TinyASR's `ml` BPE encoder can bias them cleanly.
    if language == "ml" {
        let candidates = if context.whisper_terms.is_empty() {
            &context.terms
        } else {
            &context.whisper_terms
        };
        // Push each transliterated term as its own source entry so TinyASR's
        // phrase extractor does not create fake cross-comma bigrams at weight >= 1.8.
        for term in candidates
            .iter()
            .filter(|t| t.chars().any(|c| c.is_ascii_alphabetic()))
        {
            let ml = crate::malayalam::from_manglish(term);
            if !ml.trim().is_empty() {
                owned_sources.push((ml, 2.5));
            }
        }
    }
    let source_refs: Vec<(&str, f32)> = owned_sources
        .iter()
        .map(|(text, weight)| (text.as_str(), *weight))
        .collect();
    let mut reading = reader
        .read_with_context(language, &source_refs, &[])
        .map_err(anyhow::Error::msg)?;
    let mut sentences = Sentences::new(from, to);
    let mut lines = Vec::new();
    let mut hear = |reading: &mut speech::Reading<'_>| -> Result<()> {
        loop {
            request.check()?;
            let Some(words) = reading.words() else {
                return Ok(());
            };
            for line in words.into_iter().filter_map(|word| sentences.add(word)) {
                on_line(line.clone());
                lines.push(line);
            }
        }
    };
    // The windows follow on from each other, so the reader hears them as one
    // and no word is cut where they meet.
    OpenAudio::open(audio, from)?.each_window(from, to, request, |samples, _| {
        reading.push(samples);
        hear(&mut reading)
    })?;
    reading.finish();
    hear(&mut reading)?;
    if let Some(line) = sentences.end() {
        on_line(line.clone());
        lines.push(line);
    }
    Ok(lines)
}

/// Two threads read at about 65 times real time on an M5. Four are a fifth
/// faster, for 40% more processor time and 70 MB more memory.
fn threads() -> usize {
    num_cpus::get_physical().clamp(1, 2)
}

/// Gathers words into sentences, with times in the whole file.
struct Sentences {
    offset: f64,
    limit: f64,
    words: Vec<Word>,
}

/// A silence this long ends a sentence, whatever its punctuation.
const PAUSE: f64 = 2.;
/// A sentence this many words long is given out as it is.
const LONGEST: usize = 60;

impl Sentences {
    fn new(offset: f64, limit: f64) -> Self {
        let words = Vec::new();
        Self {
            offset,
            limit,
            words,
        }
    }

    /// Adds a word, and gives the sentence that ended with it or before it.
    fn add(&mut self, word: Word) -> Option<Line> {
        if let Some(last) = self.words.last()
            && word.start - last.end > PAUSE
        {
            let line = self.end();
            self.words.push(word);
            return line;
        }
        let ends = speech::ends_sentence(&word.text) && !speech::is_title(&word.text);
        self.words.push(word);
        (ends || self.words.len() >= LONGEST)
            .then(|| self.end())
            .flatten()
    }

    fn end(&mut self) -> Option<Line> {
        let words = std::mem::take(&mut self.words);
        let at = |time: f64| (self.offset + time).min(self.limit);
        let text: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        Some(Line {
            start: at(words.first()?.start),
            end: at(words.last()?.end),
            text: text.join(" "),
            // One for each piece between spaces, which a word can have inside.
            words: words
                .iter()
                .flat_map(|word| {
                    let times = (at(word.start), at(word.end));
                    std::iter::repeat_n(times, word.text.split_whitespace().count())
                })
                .collect(),
        })
    }
}

/// Lets go of the pack in memory once every chapter asked for is written.
/// Loading it again for the next one takes a moment.
pub fn rest() {
    shutdown();
}

/// Lets go of the pack in memory. For quitting, after `whisper::shutdown`
/// has told every transcription to stop.
pub fn shutdown() {
    if FOREGROUND_REQUESTS.load(Ordering::Relaxed) == 0
        && let Ok(mut reader) = READER.try_lock()
    {
        *reader = None;
        set_loaded(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f64, end: f64) -> Word {
        Word {
            text: text.into(),
            start,
            end,
        }
    }

    #[test]
    fn the_closed_list_sums_up_the_packs_here() {
        let malayalam = speech::packs_for("ml").next().expect("a pack");
        let hindi = speech::packs_for("hi").next().expect("a pack");
        assert_eq!(summed(&[]), "None added");
        assert_eq!(
            summed(&[malayalam]),
            "Tamil, Telugu, Kannada and Malayalam, 39 MB"
        );
        let both = malayalam.megabytes() + hindi.megabytes();
        assert_eq!(summed(&[malayalam, hindi]), format!("2 packs, {both} MB"));
    }

    #[test]
    fn words_become_sentences_at_their_place_in_the_file() {
        let mut sentences = Sentences::new(100., 110.);
        assert!(sentences.add(word("Nobody", 1., 1.5)).is_none());
        let line = sentences.add(word("waved.", 1.5, 2.)).unwrap();
        assert_eq!((line.start, line.end), (101., 102.));
        assert_eq!(line.text, "Nobody waved.");
        assert_eq!(line.words, [(101., 101.5), (101.5, 102.)]);
        // A long silence ends one that has no full stop.
        assert!(sentences.add(word("Chapter", 3., 3.5)).is_none());
        let line = sentences.add(word("Mira", 7., 7.5)).unwrap();
        assert_eq!(line.text, "Chapter");
        // "Mr. Bennet" stays in one piece.
        assert!(sentences.add(word("Mr.", 8., 8.2)).is_none());
        // Never past the end of what was asked for.
        assert!(sentences.add(word("ran", 9., 12.)).is_none());
        assert_eq!(sentences.end().unwrap().end, 110.);
        assert!(sentences.end().is_none());
    }

    #[test]
    fn removing_a_pack_stops_what_reads_with_it() {
        let pack = speech::packs_for("tg").next().unwrap();
        let (reading, started) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            // A chapter that would go on for hours.
            scope.spawn(move || {
                let _reader = READER.lock().unwrap();
                set_loaded(Some(pack.id));
                reading.send(()).unwrap();
                while !removing(pack) {
                    std::thread::yield_now();
                }
            });
            started.recv().unwrap();
            // Another model on its way isn't waited for either.
            let _download = whisper::MODEL_IO.lock().unwrap();
            remove_at(&std::env::temp_dir().join("unabridged-no-pack.tzf"), pack).unwrap();
        });
        assert!(!removing(pack));
        assert_eq!(loaded(), None);

        // A chapter another pack is reading goes on, and isn't waited for.
        let _reader = READER.lock().unwrap();
        set_loaded(Some("ko"));
        remove_at(&std::env::temp_dir().join("unabridged-no-pack.tzf"), pack).unwrap();
        assert_eq!(loaded(), Some("ko"));
        set_loaded(None);
    }

    #[test]
    fn a_pack_is_named_by_its_languages() {
        let pack = speech::packs_for("ml").next().unwrap();
        assert_eq!(title(pack, None), "Tamil, Telugu, Kannada and Malayalam");
        assert_eq!(
            title(pack, Some("Malayalam")),
            "Malayalam, Tamil, Telugu and Kannada"
        );
        assert_eq!(
            title(speech::packs_for("ko").next().unwrap(), None),
            "Korean"
        );
    }

    /// Downloads a pack and reads real narration with it, as the app does.
    /// `PACK_TEST_AUDIO` is an audio file, `PACK_TEST_LOCALE` its language and
    /// `PACK_TEST_WORDS` words that must be heard. `PACK_TEST_FROM` starts some
    /// seconds in. Ignored: it downloads.
    #[test]
    #[ignore]
    fn download_then_read_narration() {
        let set = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} not set"));
        let (audio, locale) = (set("PACK_TEST_AUDIO"), set("PACK_TEST_LOCALE"));
        let pack = speech::packs_for(&locale).next().expect("a pack");
        let folder = std::env::temp_dir().join("unabridged-pack-test");
        let file = folder.join(format!("{}.tzf", pack.id));
        let (mut first, mut last) = (None, 0.);
        download_from(&pack.url(), pack, &file, |progress| {
            first.get_or_insert(progress);
            last = progress;
        })
        .expect("downloads");
        println!("download went from {first:?} to {last}");
        assert_eq!(last, 1.);
        let reader = Reader::open(&file, threads()).expect("loads");
        let request = Request::new(&FOREGROUND_REQUESTS, false, &|| false);
        let from = std::env::var("PACK_TEST_FROM").map_or(0., |from| from.parse().unwrap());
        let start = std::time::Instant::now();
        let lines = transcribe_with(
            &reader,
            pack.code(&locale).unwrap(),
            Path::new(&audio),
            from,
            36_000.,
            &speech::BookContext::default(),
            &request,
            |_| {},
        )
        .expect("transcribes");
        let took = start.elapsed().as_secs_f64();
        let end = lines.last().expect("some lines").end;
        for line in &lines {
            println!("[{:7.2} - {:7.2}] {}", line.start, line.end, line.text);
            assert_eq!(line.words.len(), line.text.split_whitespace().count());
            assert!(line.words.windows(2).all(|pair| pair[0].0 <= pair[1].0));
        }
        let length = end - from;
        println!("{length:.1} s in {took:.2} s, {:.1}x", length / took);
        let heard = lines.iter().map(|line| line.text.to_lowercase());
        let heard = heard.collect::<Vec<_>>().join(" ");
        for wanted in set("PACK_TEST_WORDS").split_whitespace() {
            assert!(heard.contains(wanted), "{wanted} wasn't heard");
        }
    }
}
