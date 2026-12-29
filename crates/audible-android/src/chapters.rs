//! A book's chapters, as one row the player can follow.

use audible::models::ChapterInfo;

/// A stretch of a book with a name.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Chapter {
    /// Its name.
    pub title: String,
    /// Where it starts, from the start of the book.
    pub start_ms: u64,
    /// How long it is.
    pub length_ms: u64,
}

/// A book's exact length and chapters.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Contents {
    /// The whole book's length.
    pub length_ms: u64,
    /// Chapters in playing order, covering the book without gaps.
    pub chapters: Vec<Chapter>,
}

impl From<ChapterInfo> for Contents {
    /// Audible nests chapters in parts, and a part's own stretch ends where
    /// its first chapter starts. Each entry here lasts until the next one, and
    /// those without audio of their own are left out.
    fn from(info: ChapterInfo) -> Self {
        let mut entries = info.flatten();
        entries.sort_by_key(|entry| entry.start_offset_ms);
        let last_end = entries
            .iter()
            .map(|entry| entry.start_offset_ms.saturating_add(entry.length_ms))
            .max();
        let length_ms = info.runtime_length_ms.or(last_end).unwrap_or(0);
        let mut chapters: Vec<Chapter> = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let end = entries
                .get(index + 1)
                .map_or(length_ms, |next| next.start_offset_ms.min(length_ms));
            let start_ms = if chapters.is_empty() {
                0
            } else {
                entry.start_offset_ms
            };
            if end > start_ms {
                chapters.push(Chapter {
                    title: entry.title.trim().to_owned(),
                    start_ms,
                    length_ms: end - start_ms,
                });
            }
        }
        Self {
            length_ms,
            chapters,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contents(json: &str) -> Contents {
        serde_json::from_str::<ChapterInfo>(json).unwrap().into()
    }

    #[test]
    fn nested_chapters_become_one_row_without_gaps() {
        let contents = contents(
            r#"{"runtime_length_ms": 100, "chapters": [
                {"title": "Credits", "start_offset_ms": 2, "length_ms": 8},
                {"title": "Part One", "start_offset_ms": 10, "length_ms": 5, "chapters": [
                    {"title": "One ", "start_offset_ms": 15, "length_ms": 40},
                    {"title": "Two", "start_offset_ms": 60, "length_ms": 40}]}]}"#,
        );
        let row: Vec<_> = contents
            .chapters
            .iter()
            .map(|chapter| (chapter.title.as_str(), chapter.start_ms, chapter.length_ms))
            .collect();
        assert_eq!(
            row,
            [
                ("Credits", 0, 10),
                ("Part One", 10, 5),
                ("One", 15, 45),
                ("Two", 60, 40)
            ]
        );
    }

    #[test]
    fn a_part_that_only_wraps_its_chapters_is_left_out() {
        let contents = contents(
            r#"{"chapters": [{"title": "Part", "start_offset_ms": 0, "length_ms": 30, "chapters": [
                {"title": "One", "start_offset_ms": 0, "length_ms": 30}]}]}"#,
        );
        assert_eq!(contents.length_ms, 30);
        assert_eq!(contents.chapters.len(), 1);
        assert_eq!(contents.chapters[0].title, "One");
    }
}
