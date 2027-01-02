//! A file for the trackers that don't let apps in.
//!
//! Goodreads closed its API and StoryGraph never had one, but both import a
//! list of books in the shape that Goodreads exports.

use crate::matching::plain_isbn;

/// The headings of Goodreads' own file. StoryGraph wants exactly these:
/// <https://thestorygraph.freshdesk.com/support/solutions/articles/79000146300-bulk-import-template>
const COLUMNS: [&str; 24] = [
    "Book Id",
    "Title",
    "Author",
    "Author l-f",
    "Additional Authors",
    "ISBN",
    "ISBN13",
    "My Rating",
    "Average Rating",
    "Publisher",
    "Binding",
    "Number of Pages",
    "Year Published",
    "Original Publication Year",
    "Date Read",
    "Date Added",
    "Bookshelves",
    "Bookshelves with positions",
    "Exclusive Shelf",
    "My Review",
    "Spoiler",
    "Private Notes",
    "Read Count",
    "Owned Copies",
];

/// A book in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfBook {
    /// Its title.
    pub title: String,
    /// Its authors, separated by commas.
    pub author: String,
    /// Its ISBN, when known.
    pub isbn: Option<String>,
    /// They finished it.
    pub finished: bool,
    /// The day they last listened to it: "2026-12-31". When they finished it, for a finished book.
    pub day: Option<String>,
}

/// The books as a list that Goodreads and StoryGraph import, made on `today`: "2026-12-31".
pub fn goodreads_csv(books: &[ShelfBook], today: &str) -> String {
    let mut list = COLUMNS.join(",") + "\r\n";
    for book in books {
        let isbn = book.isbn.as_deref().and_then(plain_isbn);
        let isbn = isbn.unwrap_or_default();
        let (isbn10, isbn13) = if isbn.len() == 10 {
            (isbn.as_str(), "")
        } else {
            ("", isbn.as_str())
        };
        // Goodreads writes days with slashes.
        let day = book.day.as_deref().map(|day| day.replace('-', "/"));
        let day = day.as_deref();
        let today = today.replace('-', "/");
        let (shelf, read, count) = if book.finished {
            ("read", day.unwrap_or_default(), "1")
        } else {
            ("currently-reading", "", "0")
        };
        // It lists one author in this column.
        let author = book.author.split(',').next().unwrap_or_default().trim();
        let title = plain_title(&book.title);
        let value = |column| match column {
            "Title" => title,
            "Author" if author.is_empty() => "Unknown",
            "Author" => author,
            "ISBN" => isbn10,
            "ISBN13" => isbn13,
            "My Rating" => "0",
            "Binding" => "Audiobook",
            "Date Read" => read,
            // StoryGraph turns a file down when this is empty.
            "Date Added" => day.unwrap_or(&today),
            // Goodreads only looks here, and takes a book without a shelf for a
            // finished one. Its own file leaves this empty for those.
            "Bookshelves" if !book.finished => shelf,
            "Exclusive Shelf" => shelf,
            "Read Count" => count,
            _ => "",
        };
        list.push_str(&COLUMNS.map(|column| field(value(column))).join(","));
        list.push_str("\r\n");
    }
    list
}

/// The title without "(Unabridged)", which isn't part of a book's name there.
fn plain_title(title: &str) -> &str {
    const NOTE: &str = "(unabridged)";
    let title = title.trim();
    match title.len().checked_sub(NOTE.len()) {
        Some(at) if title.is_char_boundary(at) && title[at..].eq_ignore_ascii_case(NOTE) => {
            title[..at].trim_end()
        }
        _ => title,
    }
}

fn field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first line of StoryGraph's sample file.
    const SAMPLE: &str = "Book Id,Title,Author,Author l-f,Additional Authors,ISBN,ISBN13,\
        My Rating,Average Rating,Publisher,Binding,Number of Pages,Year Published,\
        Original Publication Year,Date Read,Date Added,Bookshelves,Bookshelves with positions,\
        Exclusive Shelf,My Review,Spoiler,Private Notes,Read Count,Owned Copies";

    #[test]
    fn a_list_has_storygraphs_headings_and_a_row_for_every_book() {
        let books = [
            ShelfBook {
                title: "The Lion, the Witch and the \"Wardrobe\"".into(),
                author: "C. S. Lewis, Someone Else".into(),
                isbn: Some("978-0-06-440499-0".into()),
                finished: true,
                day: Some("2026-12-31".into()),
            },
            ShelfBook {
                title: "Dune (Unabridged)".into(),
                author: String::new(),
                isbn: None,
                finished: false,
                day: None,
            },
        ];
        let list = goodreads_csv(&books, "2027-01-02");
        let rows: Vec<_> = list.split("\r\n").collect();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0], SAMPLE);
        assert_eq!(
            rows[1],
            ",\"The Lion, the Witch and the \"\"Wardrobe\"\"\",C. S. Lewis,,,,9780064404990,0,,,\
             Audiobook,,,,2026/12/31,2026/12/31,,,read,,,,1,"
        );
        // The author and the day it was added have to be there.
        assert_eq!(
            rows[2],
            ",Dune,Unknown,,,,,0,,,Audiobook,,,,,2027/01/02,currently-reading,,\
             currently-reading,,,,0,"
        );
    }
}
