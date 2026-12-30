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
    let with_subtitle = [theirs.clone(), words(their_subtitle.unwrap_or_default())].concat();
    let same_title = ours == theirs
        || ours == with_subtitle
        // One of the two leaves the subtitle out.
        || words(main_title(title)) == theirs
        || ours == words(main_title(their_title));
    same_title && shares_author(author, their_authors)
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
