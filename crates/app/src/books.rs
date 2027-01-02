//! Pure helpers over library data: progress, chapters, download stages, blurbs.

/// Plain text from Audible's HTML blurbs: tags dropped, entities decoded,
/// whitespace collapsed. Only the tests use it now; blurbs go through
/// `blurb_paragraphs`.
#[cfg(test)]
pub(crate) fn strip_html(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    let text = text
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A publisher summary as plain paragraphs: block tags (`p`, `br`, `div`,
/// `li`) start a new paragraph, and divider lines such as `________` are
/// dropped.
pub(crate) fn blurb_paragraphs(html: &str) -> Vec<String> {
    let mut text = String::with_capacity(html.len());
    let mut tag: Option<String> = None;
    for ch in html.chars() {
        match (&mut tag, ch) {
            (None, '<') => tag = Some(String::new()),
            (Some(name), '>') => {
                let name = name
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let block = matches!(name.as_str(), "p" | "br" | "div" | "li" | "ul" | "ol");
                text.push(if block { '\n' } else { ' ' });
                tag = None;
            }
            (Some(name), _) => name.push(ch),
            (None, _) => text.push(ch),
        }
    }
    let text = text
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    text.split('\n')
        .flat_map(|line| line.split("___"))
        .map(|part| {
            part.split_whitespace()
                .filter(|word| !word.chars().all(|c| c == '_'))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|part| part.chars().any(char::is_alphanumeric))
        .collect()
}

pub(crate) fn download_display(
    event: audible::DownloadEvent,
) -> (&'static str, String, Option<f32>) {
    fn megabytes(bytes: u64) -> f64 {
        bytes as f64 / 1_000_000.0
    }
    match event {
        audible::DownloadEvent::Licensing => {
            ("Preparing download", "Getting the book ready".into(), None)
        }
        audible::DownloadEvent::Downloading(progress) => {
            let amount = match progress.total {
                Some(total) if total > 0 => {
                    format!(
                        "{:.1} of {:.1} MB",
                        megabytes(progress.downloaded),
                        megabytes(total)
                    )
                }
                _ => format!("{:.1} MB downloaded", megabytes(progress.downloaded)),
            };
            let fraction = progress.fraction().map(|value| value as f32);
            let detail = fraction.map_or(amount.clone(), |value| {
                format!("{:.0}% · {amount}", value * 100.)
            });
            ("Downloading", detail, fraction)
        }
        audible::DownloadEvent::Decrypting(progress) => {
            let fraction = progress.fraction().map(|value| value as f32);
            let detail = fraction.map_or_else(
                || "Finishing the audio file".into(),
                |value| format!("{:.0}% · Finishing the audio file", value * 100.),
            );
            ("Preparing audio", detail, fraction)
        }
    }
}

/// Marked finished on Audible. Either of the library's two flags counts:
/// they can disagree, and a `false` in one doesn't undo a `true` in the other.
pub(crate) fn book_finished(item: &audible::models::LibraryItem) -> bool {
    item.is_finished == Some(true)
        || item
            .listening_status
            .as_ref()
            .is_some_and(|status| status.is_finished == Some(true))
}

/// Sets both of the library's finished flags, so [`book_finished`] follows
/// a mark made here or read from Audible's finished list.
pub(crate) fn set_book_finished(item: &mut audible::models::LibraryItem, finished: bool) {
    item.is_finished = Some(finished);
    item.listening_status
        .get_or_insert_with(Default::default)
        .is_finished = Some(finished);
}

pub(crate) fn book_progress(item: &audible::models::LibraryItem) -> Option<f64> {
    item.percent_complete
        .or(item
            .listening_status
            .as_ref()
            .and_then(|status| status.percent_complete))
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0., 100.))
}

/// Gives freshly fetched books the progress and finished marks `ours` have, in
/// place of the server's, for a library that isn't synced. A book new here
/// hasn't been started, whoever else on the account has heard it.
pub(crate) fn keep_own_progress(
    fetched: &mut [audible::models::LibraryItem],
    ours: &[audible::models::LibraryItem],
) {
    let ours: std::collections::HashMap<_, _> =
        ours.iter().map(|item| (&item.asin, item)).collect();
    for item in fetched {
        let own = ours.get(&item.asin);
        item.percent_complete = own.and_then(|own| own.percent_complete);
        item.is_finished = own.and_then(|own| own.is_finished);
        item.listening_status = own.and_then(|own| own.listening_status.clone());
    }
}

/// Puts a listening place into the item's percent and time left, so every
/// view shows where the listener is on this Mac rather than Audible's last
/// figure. `length_ms` is the book's exact length when known (the player's);
/// otherwise the catalog runtime is used. Time left is at 1×, as Audible
/// shows it.
pub(crate) fn apply_position(
    item: &mut audible::models::LibraryItem,
    millis: u64,
    length_ms: Option<u64>,
) {
    let Some(length) = length_ms
        .or(item
            .product
            .runtime_length_min
            .map(|minutes| u64::from(minutes) * 60_000))
        .filter(|length| *length > 0)
    else {
        return;
    };
    if let Some(known) = length_ms
        && known > 0
        && item.product.runtime_length_min.unwrap_or(0) == 0
    {
        item.product.runtime_length_min = Some((known / 60_000).max(1) as u32);
    }
    let position = millis.min(length);
    let percent = position as f64 / length as f64 * 100.;
    item.percent_complete = Some(percent);
    let status = item.listening_status.get_or_insert_with(Default::default);
    status.percent_complete = Some(percent);
    status.time_remaining_seconds = Some((length - position) / 1000);
}

/// Where a playable chapter sits in the book's chapter tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    /// A part's own stretch before its first chapter ("I. Foundations").
    Part,
    /// A chapter: what "3 of 16" and the sleep timer count.
    Chapter,
    /// A section of a chapter, 1 directly under it, 2 under a section...
    Section(u8),
}

/// The tree around one entry of [`playable_chapters`], at the same index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OutlineEntry {
    pub level: Level,
    /// The chapter it belongs to, counting chapters only. A part's own
    /// stretch counts with the chapter after it.
    pub chapter: usize,
}

/// Every chapter in playing order, parts and sections included, and where
/// each sits in the tree. Audible gives a chapter with sections its own
/// stretch before the first section ("Reliability", then "Hardware
/// Faults"), so each level is playable. Each entry ends where the next
/// starts, in case a parent's length spans its sections; sections without
/// audio of their own are dropped, chapters and parts kept for the outline.
pub(crate) fn playable_chapters(
    info: &audible::models::ChapterInfo,
) -> (Vec<audible::models::Chapter>, Vec<OutlineEntry>) {
    use audible::models::Chapter;
    fn sections<'a>(chapters: &'a [Chapter], depth: u8, out: &mut Vec<(&'a Chapter, Level)>) {
        for chapter in chapters {
            out.push((chapter, Level::Section(depth)));
            sections(&chapter.chapters, depth.saturating_add(1), out);
        }
    }
    fn chapter<'a>(chapter: &'a Chapter, out: &mut Vec<(&'a Chapter, Level)>) {
        out.push((chapter, Level::Chapter));
        sections(&chapter.chapters, 1, out);
    }
    let mut tree = Vec::new();
    for top in &info.chapters {
        if is_part(top) {
            tree.push((top, Level::Part));
            for inner in &top.chapters {
                chapter(inner, &mut tree);
            }
        } else {
            chapter(top, &mut tree);
        }
    }
    tree.sort_by_key(|(chapter, _)| chapter.start_offset_ms);
    let mut entries: Vec<(Chapter, OutlineEntry)> = Vec::with_capacity(tree.len());
    let mut number = None::<usize>;
    for (chapter, level) in tree {
        let index = match level {
            Level::Chapter => {
                let next = number.map_or(0, |n| n + 1);
                number = Some(next);
                next
            }
            Level::Part => number.map_or(0, |n| n + 1),
            Level::Section(_) => number.unwrap_or(0),
        };
        entries.push((
            Chapter {
                chapters: Vec::new(),
                ..chapter.clone()
            },
            OutlineEntry {
                level,
                chapter: index,
            },
        ));
    }
    for i in 1..entries.len() {
        let next = entries[i].0.start_offset_ms;
        let chapter = &mut entries[i - 1].0;
        chapter.length_ms = chapter
            .length_ms
            .min(next.saturating_sub(chapter.start_offset_ms));
    }
    entries.retain(|(chapter, outline)| {
        chapter.length_ms > 0 || !matches!(outline.level, Level::Section(_))
    });
    entries.into_iter().unzip()
}

/// A top-level entry that holds chapters rather than being one: its
/// entries have sections of their own, or it is named like a part
/// ("Part One", "Book 2", "III. Derived Data").
fn is_part(chapter: &audible::models::Chapter) -> bool {
    if chapter.chapters.is_empty() {
        return false;
    }
    if chapter
        .chapters
        .iter()
        .any(|inner| !inner.chapters.is_empty())
    {
        return true;
    }
    let title = chapter.title.trim().to_lowercase();
    let first = title.split_whitespace().next().unwrap_or("");
    matches!(first, "part" | "book" | "volume")
        || first.strip_suffix('.').is_some_and(|numeral| {
            !numeral.is_empty() && numeral.chars().all(|c| "ivxlc".contains(c))
        })
}

/// Where the chapter holding `chapters[index]` starts and ends: its
/// sections included when there is an outline, the entry alone otherwise
/// (and for a part's own stretch).
pub(crate) fn chapter_bounds(
    chapters: &[audible::models::Chapter],
    outline: &[OutlineEntry],
    index: usize,
) -> (u64, u64) {
    let end = |chapter: &audible::models::Chapter| {
        chapter.start_offset_ms.saturating_add(chapter.length_ms)
    };
    let entry = &chapters[index];
    match outline.get(index) {
        Some(this) if outline.len() == chapters.len() && this.level != Level::Part => {
            let same =
                |other: &OutlineEntry| other.chapter == this.chapter && other.level != Level::Part;
            let first = outline.iter().position(same).unwrap_or(index);
            let last = outline.iter().rposition(same).unwrap_or(index);
            (chapters[first].start_offset_ms, end(&chapters[last]))
        }
        _ => (entry.start_offset_ms, end(entry)),
    }
}

pub(crate) fn current_chapter(
    chapters: &[audible::models::Chapter],
    position_ms: u64,
) -> Option<(usize, &audible::models::Chapter)> {
    chapters.iter().enumerate().rev().find(|(_, chapter)| {
        chapter.length_ms > 0
            && position_ms >= chapter.start_offset_ms
            && position_ms < chapter.start_offset_ms.saturating_add(chapter.length_ms)
    })
}

/// Where playback sits on its timeline: the current chapter when chapters are
/// known, otherwise the whole book. Every player surface reads time and
/// scrubber position from this, so they agree.
#[derive(Clone, Debug)]
pub(crate) struct Timeline {
    /// Start of the span, in seconds into the book.
    pub start: f64,
    /// End of the span, in seconds into the book.
    pub end: f64,
    /// Playback position, in seconds into the book.
    pub position: f64,
    /// Book length in seconds.
    pub duration: f64,
    /// Zero-based chapter index and display name, when the span is a chapter.
    pub chapter: Option<(usize, String)>,
}

impl Timeline {
    /// The playable chapter containing `position`, or the whole book. The
    /// span is the entry alone — a section while one plays, a chapter's own
    /// stretch before its first section — so the player counts short
    /// chapters down, like Audible. The tree's whole-chapter span, sections
    /// included, is [`chapter_bounds`]; read along and library rows use that.
    pub(crate) fn chapter(
        chapters: &[audible::models::Chapter],
        position: f64,
        duration: f64,
    ) -> Self {
        let position = position.max(0.);
        let duration = duration.max(0.);
        match current_chapter(chapters, (position * 1000.) as u64) {
            Some((index, chapter)) => {
                let start = chapter.start_offset_ms as f64 / 1000.;
                let end = (chapter.start_offset_ms.saturating_add(chapter.length_ms) as f64
                    / 1000.)
                    .min(duration)
                    .max(start);
                let name = if chapter.title.is_empty() {
                    format!("Chapter {}", index + 1)
                } else {
                    chapter.title.clone()
                };
                Self {
                    start,
                    end,
                    position,
                    duration,
                    chapter: Some((index, name)),
                }
            }
            None => Self::book(position, duration),
        }
    }

    /// The whole book.
    pub(crate) fn book(position: f64, duration: f64) -> Self {
        let duration = duration.max(0.);
        Self {
            start: 0.,
            end: duration,
            position: position.clamp(0., duration),
            duration,
            chapter: None,
        }
    }

    pub(crate) fn length(&self) -> f64 {
        (self.end - self.start).max(0.)
    }

    /// Seconds played in the span.
    pub(crate) fn elapsed(&self) -> std::time::Duration {
        std::time::Duration::from_secs((self.position - self.start).clamp(0., self.length()) as u64)
    }

    /// Seconds left in the span.
    pub(crate) fn remaining(&self) -> std::time::Duration {
        std::time::Duration::from_secs((self.end - self.position).clamp(0., self.length()) as u64)
    }

    /// Seconds left in the whole book.
    pub(crate) fn book_remaining(&self) -> std::time::Duration {
        std::time::Duration::from_secs((self.duration - self.position).max(0.) as u64)
    }

    /// Scrubber position within the span (0..=1).
    pub(crate) fn fraction(&self) -> f32 {
        let length = self.length();
        if length > 0. {
            ((self.position - self.start) / length).clamp(0., 1.) as f32
        } else {
            0.
        }
    }

    /// Converts a scrubber position in the span to a fraction of the book.
    pub(crate) fn book_fraction(&self, value: f32) -> f32 {
        if self.duration > 0. {
            ((self.start + self.length() * f64::from(value.clamp(0., 1.))) / self.duration) as f32
        } else {
            0.
        }
    }

    /// The position in words, as the player shows it: "in Chapter 2 at
    /// 15:12", or "at 45:25" without chapters.
    pub(crate) fn place(&self) -> String {
        let time = model::format::clock(self.elapsed());
        match self.chapter_name() {
            Some(name) => format!("in {name} at {time}"),
            None => format!("at {time}"),
        }
    }

    /// The chapter's name, if the span is a chapter.
    pub(crate) fn chapter_name(&self) -> Option<&str> {
        self.chapter.as_ref().map(|(_, name)| name.as_str())
    }
}

#[cfg(test)]
mod blurb_tests {
    use super::blurb_paragraphs;

    #[test]
    fn splits_paragraphs_and_drops_dividers() {
        let html = "<p>'A guide.' Charles Duhigg</p><p>'Refreshing.' Ali Abdaal</p>\
                    <p>________</p><p>Extraordinary results &amp; agency.</p>";
        assert_eq!(
            blurb_paragraphs(html),
            [
                "'A guide.' Charles Duhigg",
                "'Refreshing.' Ali Abdaal",
                "Extraordinary results & agency."
            ]
        );
    }

    #[test]
    fn splits_an_inline_divider() {
        assert_eq!(
            blurb_paragraphs("Praise here ________ Extraordinary results"),
            ["Praise here", "Extraordinary results"]
        );
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[test]
    fn a_chapter_with_sections_keeps_its_own_stretch() {
        // Designing Data-Intensive Applications: "Reliability" plays for three
        // minutes before its first section.
        let info: audible::models::ChapterInfo = serde_json::from_value(serde_json::json!({
            "chapters": [
                {"title": "Preface", "start_offset_ms": 0, "length_ms": 1_000},
                {"title": "Reliability", "start_offset_ms": 1_000, "length_ms": 500, "chapters": [
                    {"title": "Hardware Faults", "start_offset_ms": 1_500, "length_ms": 400},
                    {"title": "Software Errors", "start_offset_ms": 1_900, "length_ms": 300},
                ]},
                // A part whose length spans its sections.
                {"title": "Part II", "start_offset_ms": 2_200, "length_ms": 900, "chapters": [
                    {"title": "Replication", "start_offset_ms": 2_400, "length_ms": 700},
                ]},
            ],
        }))
        .unwrap();
        let (chapters, outline) = playable_chapters(&info);
        let spans: Vec<_> = chapters
            .iter()
            .map(|c| (c.title.as_str(), c.start_offset_ms, c.length_ms))
            .collect();
        assert_eq!(
            spans,
            [
                ("Preface", 0, 1_000),
                ("Reliability", 1_000, 500),
                ("Hardware Faults", 1_500, 400),
                ("Software Errors", 1_900, 300),
                ("Part II", 2_200, 200),
                ("Replication", 2_400, 700),
            ]
        );
        // Every moment of the book is in a chapter.
        for ms in (0..3_100).step_by(50) {
            assert!(current_chapter(&chapters, ms).is_some(), "{ms} ms");
        }
        assert_eq!(
            current_chapter(&chapters, 1_200).unwrap().1.title,
            "Reliability"
        );
        // The tree: Part II is a part, Reliability a chapter with sections.
        let tree: Vec<_> = outline
            .iter()
            .map(|entry| (entry.level, entry.chapter))
            .collect();
        assert_eq!(
            tree,
            [
                (Level::Chapter, 0),
                (Level::Chapter, 1),
                (Level::Section(1), 1),
                (Level::Section(1), 1),
                (Level::Part, 2),
                (Level::Chapter, 2),
            ]
        );
    }

    #[test]
    fn the_bar_covers_the_short_chapter_playing() {
        // 1. Reliable... > Reliability > Hardware Faults, then Scalability.
        let info: audible::models::ChapterInfo = serde_json::from_value(serde_json::json!({
            "chapters": [
                {"title": "Preface", "start_offset_ms": 0, "length_ms": 100},
                {"title": "I. Foundations", "start_offset_ms": 100, "length_ms": 50, "chapters": [
                    {"title": "1. Reliable", "start_offset_ms": 150, "length_ms": 50, "chapters": [
                        {"title": "Reliability", "start_offset_ms": 200, "length_ms": 30, "chapters": [
                            {"title": "Hardware Faults", "start_offset_ms": 230, "length_ms": 70},
                        ]},
                        {"title": "Scalability", "start_offset_ms": 300, "length_ms": 100},
                    ]},
                ]},
            ],
        }))
        .unwrap();
        let (chapters, outline) = playable_chapters(&info);
        let spans: Vec<_> = chapters
            .iter()
            .map(|c| (c.title.as_str(), c.length_ms))
            .collect();
        assert_eq!(
            spans,
            [
                ("Preface", 100),
                ("I. Foundations", 50),
                ("1. Reliable", 50),
                ("Reliability", 30),
                ("Hardware Faults", 70),
                ("Scalability", 100),
            ]
        );
        // In Hardware Faults the bar covers just it; in the part's own
        // stretch, just that stretch. Library rows and read along still see
        // the whole chapter through `chapter_bounds`.
        let timeline = Timeline::chapter(&chapters, 0.25, 1.);
        assert_eq!((timeline.start, timeline.end), (0.23, 0.3));
        assert_eq!(timeline.chapter.unwrap().1, "Hardware Faults");
        let timeline = Timeline::chapter(&chapters, 0.12, 1.);
        assert_eq!((timeline.start, timeline.end), (0.1, 0.15));
        assert_eq!(chapter_bounds(&chapters, &outline, 4), (150, 400));
    }

    #[test]
    fn parts_are_told_from_chapters() {
        let info: audible::models::ChapterInfo = serde_json::from_value(serde_json::json!({
            "chapters": [
                // Named like a part, with plain chapters inside.
                {"title": "III. Derived Data", "start_offset_ms": 0, "length_ms": 10, "chapters": [
                    {"title": "10. Batch Processing", "start_offset_ms": 10, "length_ms": 10},
                ]},
                // A chapter with sections is still a chapter.
                {"title": "Chapter 4", "start_offset_ms": 20, "length_ms": 10, "chapters": [
                    {"title": "Opening", "start_offset_ms": 30, "length_ms": 10},
                ]},
            ],
        }))
        .unwrap();
        let (_, outline) = playable_chapters(&info);
        let levels: Vec<_> = outline.iter().map(|entry| entry.level).collect();
        assert_eq!(
            levels,
            [
                Level::Part,
                Level::Chapter,
                Level::Chapter,
                Level::Section(1)
            ]
        );
    }

    fn item(runtime_min: u32, percent: f64, left: u64) -> audible::models::LibraryItem {
        serde_json::from_value(serde_json::json!({
            "asin": "B000000001",
            "runtime_length_min": runtime_min,
            "percent_complete": percent,
            "listening_status": {
                "percent_complete": percent,
                "time_remaining_seconds": left,
            },
        }))
        .unwrap()
    }

    #[test]
    fn an_unsynced_library_keeps_its_own_progress() {
        let book = |asin: &str, percent, finished| {
            let mut book = item(600, percent, 0);
            book.product.asin = audible::Asin::new(asin).unwrap();
            set_book_finished(&mut book, finished);
            book
        };
        let ours = [
            book("B00000000A", 20., false),
            book("B00000000B", 60., true),
        ];
        // Someone else on the account finished one, restarted another and
        // is halfway through a book that is new here.
        let mut fetched = [
            book("B00000000A", 100., true),
            book("B00000000B", 5., false),
            book("B00000000C", 50., false),
        ];
        keep_own_progress(&mut fetched, &ours);
        let seen = fetched
            .each_ref()
            .map(|b| (book_progress(b), book_finished(b)));
        assert_eq!(seen, [(Some(20.), false), (Some(60.), true), (None, false)]);
    }

    #[test]
    fn a_local_place_sets_percent_and_time_left() {
        // Audible still says halfway through a 10-hour book.
        let mut book = item(600, 51., 5 * 3600);
        // Listening here reached 9 h 50 min of an exact 10-hour length.
        apply_position(&mut book, (9 * 60 + 50) * 60_000, Some(600 * 60_000));
        let percent = book_progress(&book).unwrap();
        assert!((percent - 98.333).abs() < 0.01, "{percent}");
        let status = book.listening_status.unwrap();
        assert_eq!(status.time_remaining_seconds, Some(10 * 60));
    }

    #[test]
    fn without_an_exact_length_the_runtime_is_used() {
        let mut book = item(120, 0., 7200);
        apply_position(&mut book, 30 * 60_000, None);
        assert_eq!(book_progress(&book), Some(25.));
        assert_eq!(
            book.listening_status.unwrap().time_remaining_seconds,
            Some(90 * 60)
        );
    }

    #[test]
    fn either_flag_marks_a_book_finished() {
        let mut book = item(60, 100., 0);
        book.is_finished = Some(false);
        book.listening_status.as_mut().unwrap().is_finished = Some(true);
        assert!(book_finished(&book));
        set_book_finished(&mut book, false);
        assert!(!book_finished(&book));
        set_book_finished(&mut book, true);
        assert!(book_finished(&book));
    }

    #[test]
    fn a_place_past_the_end_reads_as_finished_listening() {
        let mut book = item(60, 10., 3000);
        apply_position(&mut book, 2 * 3600 * 1000, Some(3600 * 1000));
        assert_eq!(book_progress(&book), Some(100.));
        assert_eq!(
            book.listening_status.unwrap().time_remaining_seconds,
            Some(0)
        );
    }
}
