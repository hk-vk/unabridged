//! What's new: the changelog, bundled into the app and read into releases.
//!
//! `CHANGELOG.md` is already written for listeners, one bullet per change,
//! most opening with a bold sentence that works as a headline. The app shows
//! it as it is, so there is nothing to download and nothing else to write.

use std::ops::Range;

/// The changelog as it was when this copy was built.
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// Every release with changes, newest first.
pub static RELEASES: std::sync::LazyLock<Vec<Release>> =
    std::sync::LazyLock::new(|| parse(CHANGELOG));

/// One version's section of the changelog.
#[derive(Debug, PartialEq)]
pub struct Release {
    /// "0.3.7", or "Unreleased" in a build made between releases.
    pub version: String,
    /// Text before the bullets, if any.
    pub intro: Option<Text>,
    pub changes: Vec<Change>,
}

/// One bullet.
#[derive(Debug, PartialEq)]
pub struct Change {
    /// The opening bold sentence, when the bullet starts with one.
    pub title: Option<String>,
    /// The rest of the bullet.
    pub body: Text,
}

/// Text with its Markdown marks taken out and kept as ranges.
#[derive(Debug, Default, PartialEq)]
pub struct Text {
    pub plain: String,
    pub marks: Vec<(Range<usize>, Mark)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// `**bold**`
    Strong,
    /// `\`code\``
    Code,
}

/// The releases since `last`, the version the app last offered What's new
/// for: every one someone skipped, newest first. Only the latest when `last`
/// is unknown or not in the changelog.
pub fn since<'a>(releases: &'a [Release], last: Option<&str>) -> &'a [Release] {
    let count = last
        .and_then(|last| releases.iter().position(|release| release.version == last))
        .unwrap_or(1)
        .max(1);
    &releases[..count.min(releases.len())]
}

fn parse(changelog: &str) -> Vec<Release> {
    changelog
        .split("\n## ")
        .skip(1)
        .filter_map(|section| {
            let (heading, rest) = section.split_once('\n').unwrap_or((section, ""));
            let mut intro = Vec::new();
            let mut bullets: Vec<String> = Vec::new();
            for line in rest.lines() {
                if let Some(bullet) = line.strip_prefix("- ") {
                    bullets.push(bullet.trim().to_string());
                } else if line.starts_with(char::is_whitespace) && !line.trim().is_empty() {
                    // A bullet carried on onto the next line.
                    if let Some(last) = bullets.last_mut() {
                        last.push(' ');
                        last.push_str(line.trim());
                    }
                } else if !line.trim().is_empty() && bullets.is_empty() {
                    intro.push(line.trim());
                }
            }
            (!bullets.is_empty() || !intro.is_empty()).then(|| Release {
                version: heading.trim().to_string(),
                intro: (!intro.is_empty()).then(|| marked(&intro.join(" "))),
                changes: bullets.iter().map(|bullet| change(bullet)).collect(),
            })
        })
        .collect()
}

/// A bullet split into its headline, when it opens with a whole bold
/// sentence, and the rest. An emoji may follow the sentence.
fn change(bullet: &str) -> Change {
    if let Some(rest) = bullet.strip_prefix("**")
        && let Some((title, body)) = rest.split_once("**")
    {
        let sentence = title.trim_end_matches(|c: char| {
            c.is_whitespace() || !(c.is_ascii() || c.is_alphanumeric())
        });
        if sentence.ends_with(['.', '!', '?']) {
            let emoji = &title[sentence.len()..];
            return Change {
                title: Some(sentence.trim_end_matches(['.', '!', '?']).to_string() + emoji),
                body: marked(body.trim()),
            };
        }
    }
    Change {
        title: None,
        body: marked(bullet),
    }
}

/// Takes the `**` and backtick marks out of `text`, remembering where they
/// were. Links keep only their words.
fn marked(text: &str) -> Text {
    let text = unlinked(text);
    let mut out = Text::default();
    let mut rest = text.as_str();
    loop {
        let strong = rest.find("**");
        let code = rest.find('`');
        let (at, mark, open) = match (strong, code) {
            (Some(s), Some(c)) if c < s => (c, Mark::Code, "`"),
            (Some(s), _) => (s, Mark::Strong, "**"),
            (None, Some(c)) => (c, Mark::Code, "`"),
            (None, None) => break,
        };
        let inner = &rest[at + open.len()..];
        let Some(end) = inner.find(open) else {
            break;
        };
        out.plain.push_str(&rest[..at]);
        let start = out.plain.len();
        out.plain.push_str(&inner[..end]);
        out.marks.push((start..out.plain.len(), mark));
        rest = &inner[end + open.len()..];
    }
    out.plain.push_str(rest);
    out
}

/// `[words](url)` as `words`.
fn unlinked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some((words, tail)) = after
            .split_once("](")
            .filter(|(words, _)| !words.contains('['))
            .and_then(|(words, tail)| Some((words, &tail[tail.find(')')? + 1..])))
        else {
            out.push_str(&rest[..=open]);
            rest = after;
            continue;
        };
        out.push_str(&rest[..open]);
        out.push_str(words);
        rest = tail;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_changelog_reads_into_releases() {
        assert!(RELEASES.len() > 5);
        assert!(
            RELEASES
                .iter()
                .all(|release| !release.version.starts_with('#'))
        );
        let titled = RELEASES
            .iter()
            .flat_map(|release| &release.changes)
            .filter(|change| change.title.is_some())
            .count();
        assert!(titled > 20);
    }

    #[test]
    fn a_bold_sentence_becomes_the_headline() {
        let change = change("**Sharper numbers.** The speed picker uses the `regular` font.");
        assert_eq!(change.title.as_deref(), Some("Sharper numbers"));
        assert_eq!(change.body.plain, "The speed picker uses the regular font.");
        let code = &change.body.plain[change.body.marks[0].0.clone()];
        assert_eq!((code, change.body.marks[0].1), ("regular", Mark::Code));
    }

    #[test]
    fn an_emoji_after_the_sentence_stays_in_the_headline() {
        let change = change("**Better Read along. ✍️** Cleaner punctuation.");
        assert_eq!(change.title.as_deref(), Some("Better Read along ✍️"));
        assert_eq!(change.body.plain, "Cleaner punctuation.");
    }

    #[test]
    fn every_change_in_the_newest_release_has_a_headline() {
        let newest = RELEASES.first().unwrap();
        for change in &newest.changes {
            assert!(change.title.is_some(), "{}", change.body.plain);
        }
    }

    #[test]
    fn bold_words_inside_a_sentence_stay_in_it() {
        let change = change("**Right-click a book** in your library for Play.");
        assert_eq!(change.title, None);
        assert_eq!(
            change.body.plain,
            "Right-click a book in your library for Play."
        );
        assert_eq!(change.body.marks, vec![(0..18, Mark::Strong)]);
    }

    #[test]
    fn links_keep_their_words() {
        let text = marked("See [the site](https://example.com) and [x] or **[bold](u)**.");
        assert_eq!(text.plain, "See the site and [x] or bold.");
        assert_eq!(text.marks, vec![(24..28, Mark::Strong)]);
    }

    #[test]
    fn skipped_releases_are_all_shown() {
        let releases =
            parse("# Changelog\n\n## 0.4.0\n- A\n## 0.3.9\n- B\n## 0.3.8\n- C\n## 0.3.7\n- D\n");
        let versions = |last| {
            since(&releases, last)
                .iter()
                .map(|release| release.version.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(versions(Some("0.3.7")), ["0.4.0", "0.3.9", "0.3.8"]);
        assert_eq!(versions(Some("0.3.9")), ["0.4.0"]);
        assert_eq!(versions(Some("0.4.0")), ["0.4.0"]);
        assert_eq!(versions(Some("0.1.0")), ["0.4.0"]);
        assert_eq!(versions(None), ["0.4.0"]);
    }

    #[test]
    fn empty_sections_and_intros_are_handled() {
        let releases = parse(
            "# Changelog\n\nIntro.\n\n## Unreleased\n\n## 0.2.0\n\n- **New.** Thing\n  carried on.\n\n## 0.1.0\n\nThe first release.\n",
        );
        assert_eq!(releases.len(), 2);
        assert_eq!(releases[0].version, "0.2.0");
        assert_eq!(releases[0].changes[0].body.plain, "Thing carried on.");
        assert_eq!(
            releases[1].intro.as_ref().unwrap().plain,
            "The first release."
        );
        assert!(releases[1].changes.is_empty());
    }
}
