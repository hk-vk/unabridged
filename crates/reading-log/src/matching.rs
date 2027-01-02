//! Telling whether a book on a tracker is the one being listened to.
//!
//! Logging the wrong book is worse than asking, so anything short of the same
//! title and a shared author is left to the listener.

/// How far an edition's length may be off, as a share of the book's.
const LENGTH_TOLERANCE: f64 = 0.03;

/// Whether these are the same book, going by its title and authors.
pub(crate) fn same_book(
    (title, author): (&str, &str),
    (their_title, their_subtitle): (&str, Option<&str>),
    their_authors: &[String],
) -> bool {
    let ours = words(title);
    let theirs = words(their_title);
    if ours.is_empty() || theirs.is_empty() {
        return false;
    }
    let their_rest = their_subtitle.unwrap_or_default();
    let (plain, note) = without_brackets(title);
    let (main, rest) = plain.split_once(':').unwrap_or((plain, ""));
    let only_title = their_rest.trim().is_empty();
    let same_title = ours == theirs
        || ours == words(&format!("{their_title} {their_rest}"))
        || ours == words(main_title(their_title))
        // "Paris (Extended Edition)", but not "Thrawn Ascendancy (Book II: Greater Good)".
        || ((is_note(note) || (only_title && !note.contains(':'))) && words(plain) == theirs)
        // "Where the Crawdads Sing: Reese's Book Club".
        || (is_note(rest) && words(main) == theirs)
        // "The Lord of the Rings: The Fellowship of the Ring" is the second of these, not
        // the first. That may be all of them.
        || (!is_note(rest) && words(rest) == theirs);
    let their_part = part(their_title).or_else(|| their_subtitle.and_then(part));
    same_title
        && part(title).map(|part| part.number) == their_part.map(|part| part.number)
        && shares_author(author, their_authors)
}

/// One of the parts that a long book is sold in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    number: u32,
    of: Option<u32>,
}

impl Part {
    /// Whether the book ends with it. Without a count nobody knows, so then it doesn't.
    pub(crate) fn is_last(self) -> bool {
        self.of == Some(self.number)
    }
}

/// The part that `title` says it is: "Part One", "Part 1 of 2" or "(1 of 2)".
pub(crate) fn part(title: &str) -> Option<Part> {
    let words: Vec<_> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let word = |at: usize| words.get(at).map(String::as_str);
    let count = |at: usize| {
        let of = word(at).filter(|word| *word == "of");
        of.and_then(|_| number(word(at + 1)?))
    };
    let found = (0..words.len()).find_map(|at| {
        if word(at) == Some("part") {
            let number = number(word(at + 1)?)?;
            return Some(Part {
                number,
                of: count(at + 2),
            });
        }
        // "Book 1 of 5" is a whole book of a series.
        let before = at.checked_sub(1).and_then(word);
        if matches!(before, Some("book" | "volume" | "vol" | "novel")) {
            return None;
        }
        let number = word(at)?.parse().ok()?;
        let of = count(at + 1).filter(|of| (number..=99).contains(of))?;
        Some(Part {
            number,
            of: Some(of),
        })
    });
    found.filter(|part| part.number > 0 && part.of != Some(1))
}

fn number(word: &str) -> Option<u32> {
    const NAMES: [(&str, &str); 10] = [
        ("one", "i"),
        ("two", "ii"),
        ("three", "iii"),
        ("four", "iv"),
        ("five", "v"),
        ("six", "vi"),
        ("seven", "vii"),
        ("eight", "viii"),
        ("nine", "ix"),
        ("ten", "x"),
    ];
    let named = NAMES
        .iter()
        .zip(1..)
        .find(|((name, roman), _)| word == *name || word == *roman);
    named
        .map(|(_, number)| number)
        .or_else(|| word.parse().ok())
}

/// The edition nearest in length to `length_ms`, if any comes close.
pub(crate) fn nearest_length<T>(
    editions: impl IntoIterator<Item = T>,
    length_ms: u64,
    seconds: impl Fn(&T) -> Option<u64>,
) -> Option<T> {
    let wanted = length_ms as f64 / 1000.;
    editions
        .into_iter()
        .filter_map(|edition| {
            let off = (seconds(&edition)? as f64 - wanted).abs();
            (off <= wanted * LENGTH_TOLERANCE).then_some((off, edition))
        })
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, edition)| edition)
}

/// What to search a tracker for.
pub(crate) fn search_words(title: &str, author: &str) -> String {
    let author = author.split(',').next().unwrap_or_default().trim();
    format!("{} {author}", main_title(title).trim())
        .trim()
        .to_owned()
}

/// The start of a title, for a search that takes words as they are.
pub(crate) fn main_words(title: &str) -> String {
    let main = main_title(title).trim();
    let article = ["The ", "A ", "An "]
        .into_iter()
        .find_map(|article| main.strip_prefix(article));
    article.unwrap_or(main).trim().to_owned()
}

/// `isbn` without its dashes, if it has the length of one.
pub(crate) fn plain_isbn(isbn: &str) -> Option<String> {
    let plain: String = isbn
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    match plain.len() {
        13 if digits(&plain) => Some(plain),
        10 if digits(&plain[..9]) => Some(plain),
        _ => None,
    }
}

/// The title before what is in brackets, and what that is.
fn without_brackets(title: &str) -> (&str, &str) {
    match title.find(['(', '[']) {
        Some(at) if at > 0 => (&title[..at], &title[at..]),
        _ => (title, ""),
    }
}

/// Whether `text` says what kind of book or edition this is, rather than which one.
fn is_note(text: &str) -> bool {
    const KINDS: [&str; 6] = [
        "adaptation",
        "club",
        "edition",
        "memoir",
        "novel",
        "unabridged",
    ];
    let last = words(text).pop();
    last.is_some_and(|last| KINDS.contains(&last.as_str()))
}

/// The title before a subtitle or a note such as "(Unabridged)".
fn main_title(title: &str) -> &str {
    let end = title.find([':', '(', '[']).unwrap_or(title.len());
    let main = &title[..end];
    if main.trim().is_empty() { title } else { main }
}

fn shares_author(author: &str, theirs: &[String]) -> bool {
    let theirs: Vec<_> = theirs.iter().map(|name| words(name)).collect();
    author.split(',').map(words).any(|ours| {
        !ours.is_empty()
            && theirs.iter().any(|name| {
                // "J. R. R. Tolkien" and "John Ronald Reuel Tolkien".
                name == &ours
                    || (name.last() == ours.last()
                        && initial(name).is_some()
                        && initial(name) == initial(&ours))
            })
    })
}

fn initial(name: &[String]) -> Option<char> {
    name.first()?.chars().next()
}

/// The words of `text` in lower case, without marks or a leading article.
fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = text
        // "Don't" is one word.
        .replace(['\'', '’'], "")
        .replace('&', " and ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.len() > 1 && matches!(words[0].as_str(), "the" | "a" | "an") {
        words.remove(0);
    }
    if words.len() > 1 && words.last().is_some_and(|word| word == "unabridged") {
        words.pop();
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(ours: (&str, &str), theirs: (&str, Option<&str>), authors: &[&str]) -> bool {
        let authors: Vec<_> = authors.iter().map(|&name| name.to_owned()).collect();
        same_book(ours, theirs, &authors)
    }

    #[test]
    fn the_same_book_written_differently() {
        let tolkien = ["J.R.R. Tolkien"];
        assert!(same(
            ("The Hobbit", "J. R. R. Tolkien"),
            ("Hobbit", None),
            &tolkien
        ));
        assert!(same(
            ("The Hobbit (Unabridged)", "J.R.R. Tolkien"),
            ("The Hobbit", None),
            &tolkien
        ));
        assert!(same(
            ("Sapiens: A Brief History of Humankind", "Yuval Noah Harari"),
            ("Sapiens", Some("A Brief History of Humankind")),
            &["Yuval Noah Harari"],
        ));
        assert!(same(
            ("Sapiens", "Yuval Noah Harari"),
            ("Sapiens: A Brief History", None),
            &["Yuval N. Harari"]
        ));
        assert!(same(
            ("Good Omens", "Neil Gaiman, Terry Pratchett"),
            ("Good Omens", None),
            &["Terry Pratchett"]
        ));
        assert!(same(
            ("Can’t Hurt Me", "David Goggins"),
            ("Can't Hurt Me", None),
            &["David Goggins"]
        ));
        assert!(same(
            ("Crime & Punishment", "Fyodor Dostoevsky"),
            ("Crime and Punishment", None),
            &["Fyodor Dostoevsky"]
        ));
    }

    #[test]
    fn a_different_book_is_not_taken_for_it() {
        assert!(!same(
            ("The Hobbit", "J.R.R. Tolkien"),
            ("The Hobbit Companion", None),
            &["David Day"]
        ));
        assert!(!same(
            ("Dune", "Frank Herbert"),
            ("Dune Messiah", None),
            &["Frank Herbert"]
        ));
        assert!(!same(
            ("Dune", "Frank Herbert"),
            ("Dune", None),
            &["Kevin Anderson"]
        ));
        assert!(!same(
            ("Dune", "Frank Herbert"),
            ("Dune", None),
            &["Brian Herbert"]
        ));
        assert!(!same(("Dune", ""), ("Dune", None), &["Frank Herbert"]));
        assert!(!same(("", "Frank Herbert"), ("", None), &["Frank Herbert"]));
    }

    #[test]
    fn another_book_of_a_series_is_not_taken_for_it() {
        let ours = ("Star Wars: Heir to the Empire", "Timothy Zahn");
        let by = ["Timothy Zahn"];
        assert!(!same(ours, ("Star Wars", Some("Dark Force Rising")), &by));
        assert!(!same(ours, ("Star Wars: Dark Force Rising", None), &by));
        assert!(same(ours, ("Star Wars", Some("Heir to the Empire")), &by));
        assert!(!same(ours, ("Star Wars", Some("")), &by));
        assert!(same(ours, ("Heir to the Empire", Some("Star Wars")), &by));

        let ours = (
            "The Lord of the Rings: The Fellowship of the Ring",
            "J.R.R. Tolkien",
        );
        let by = ["J.R.R. Tolkien"];
        assert!(!same(ours, ("The Lord of the Rings", None), &by));
        assert!(same(ours, ("The Fellowship of the Ring", None), &by));

        let ours = (
            "Star Wars: Thrawn Ascendancy (Book II: Greater Good)",
            "Timothy Zahn",
        );
        let theirs = ("Star Wars: Thrawn Ascendancy", None);
        assert!(!same(ours, theirs, &["Timothy Zahn"]));
    }

    #[test]
    fn a_note_on_the_edition_makes_no_other_book() {
        let by = ["Delia Owens"];
        let ours = |title| (title, "Delia Owens");
        let theirs = ("Where the Crawdads Sing", None);
        for title in [
            "Where the Crawdads Sing: Reese's Book Club",
            "Where the Crawdads Sing: A Novel",
            "Where the Crawdads Sing (Full-Cast Edition)",
            "Where the Crawdads Sing [Dramatized Adaptation]",
        ] {
            assert!(same(ours(title), theirs, &by), "{title}");
        }
        let extended = ("Paris (Extended Edition)", "Paris Hilton");
        assert!(same(
            extended,
            ("Paris", Some("The Memoir")),
            &["Paris Hilton"]
        ));
    }

    #[test]
    fn a_part_is_not_the_whole_book() {
        let by = ["Frank Herbert"];
        let ours = |title| (title, "Frank Herbert");
        assert!(!same(ours("Dune: Part One"), ("Dune", None), &by));
        assert!(!same(ours("Dune (1 of 2)"), ("Dune", None), &by));
        assert!(!same(ours("Dune"), ("Dune: Part One", None), &by));
        assert!(!same(ours("Dune (Part 1)"), ("Dune (Part 2)", None), &by));
        assert!(same(ours("Dune (Part 1)"), ("Dune", Some("Part 1")), &by));
        assert!(same(ours("Dune, Part 1"), ("Dune, Part 1", None), &by));
    }

    #[test]
    fn parts_are_read_from_titles() {
        let of = |number, of| Some(Part { number, of });
        assert_eq!(part("Dune: Part One"), of(1, None));
        assert_eq!(part("Dune, Part II"), of(2, None));
        assert_eq!(part("Dune (Part 1 of 3)"), of(1, Some(3)));
        assert_eq!(
            part("The Way of Kings (2 of 5) [Dramatized Adaptation]"),
            of(2, Some(5))
        );
        for whole in [
            "Dune",
            "1984",
            "One of Us",
            "Part of Your World",
            "The Way of Kings: The Stormlight Archive, Book 1 of 5",
            "11/22/63",
        ] {
            assert_eq!(part(whole), None, "{whole}");
        }
        assert!(part("Dune (2 of 2)").unwrap().is_last());
        assert!(!part("Dune (1 of 2)").unwrap().is_last());
        assert!(!part("Dune: Part Two").unwrap().is_last());
    }

    #[test]
    fn a_title_that_is_only_marks_doesnt_break() {
        assert_eq!(search_words("(…)", "Someone"), "(…) Someone");
        assert_eq!(
            search_words("Dune: Part One", "Frank Herbert, Scott Brick"),
            "Dune Frank Herbert"
        );
    }

    #[test]
    fn the_edition_of_the_right_length_is_found() {
        let editions = [Some(30_000), Some(34_900), None, Some(35_100)];
        let near = |ms| nearest_length(editions, ms, |seconds| *seconds).flatten();
        assert_eq!(near(35_000_000), Some(34_900));
        assert_eq!(near(35_090_000), Some(35_100));
        assert_eq!(near(50_000_000), None);
    }

    #[test]
    fn isbns_lose_their_dashes() {
        assert_eq!(
            plain_isbn("978-0-261-10221-7").as_deref(),
            Some("9780261102217")
        );
        assert_eq!(plain_isbn("0-8044-2957-x").as_deref(), Some("080442957X"));
        assert_eq!(plain_isbn("B002V5D7RU"), None);
        assert_eq!(plain_isbn(""), None);
    }
}
