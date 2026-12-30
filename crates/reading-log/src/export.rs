//! A file for the trackers that don't let apps in.
//!
//! Goodreads closed its API and StoryGraph never had one, but both import a
//! list of books in the shape that Goodreads exports.

use crate::matching::plain_isbn;

/// The columns that both read. Goodreads finds them by their names.
const COLUMNS: &str = "Title,Author,ISBN,ISBN13,My Rating,Binding,Number of Pages,Date Read,\
    Date Added,Bookshelves,Exclusive Shelf,My Review,Read Count";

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

/// The books as a list that Goodreads and StoryGraph import.
pub fn goodreads_csv(books: &[ShelfBook]) -> String {
    let mut list = format!("{COLUMNS}\r\n");
    for book in books {
        let isbn = book.isbn.as_deref().and_then(plain_isbn);
        let isbn = isbn.unwrap_or_default();
        let (isbn10, isbn13) = if isbn.len() == 10 {
            (isbn.as_str(), "")
        } else {
            ("", isbn.as_str())
        };
        // Goodreads writes days with slashes.
        let day = book.day.as_deref().unwrap_or_default().replace('-', "/");
        let (shelf, read, count) = if book.finished {
            ("read", day.as_str(), "1")
        } else {
            ("currently-reading", "", "0")
        };
        // It lists one author in this column.
        let author = book.author.split(',').next().unwrap_or_default().trim();
        let fields = [
            book.title.as_str(),
            author,
            isbn10,
            isbn13,
            "0",
            "Audiobook",
            "",
            read,
            &day,
            shelf,
            shelf,
            "",
            count,
        ];
        let fields: Vec<_> = fields.into_iter().map(field).collect();
        list.push_str(&fields.join(","));
        list.push_str("\r\n");
    }
    list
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

    #[test]
    fn a_list_has_a_row_for_every_book() {
        let list = goodreads_csv(&[
            ShelfBook {
                title: "The Lion, the Witch and the \"Wardrobe\"".into(),
                author: "C. S. Lewis, Someone Else".into(),
                isbn: Some("978-0-06-440499-0".into()),
                finished: true,
                day: Some("2026-12-31".into()),
            },
            ShelfBook {
                title: "Dune".into(),
                author: "Frank Herbert".into(),
                isbn: None,
                finished: false,
                day: None,
            },
        ]);
        let rows: Vec<_> = list.split("\r\n").collect();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].split(',').count(), 13);
        assert_eq!(
            rows[1],
            "\"The Lion, the Witch and the \"\"Wardrobe\"\"\",C. S. Lewis,,9780064404990,0,\
             Audiobook,,2026/12/31,2026/12/31,read,read,,1"
        );
        assert_eq!(
            rows[2],
            "Dune,Frank Herbert,,,0,Audiobook,,,,currently-reading,currently-reading,,0"
        );
    }
}
