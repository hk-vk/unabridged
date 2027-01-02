//! Books the listener took off their listening list or hid from their library.
//! Both keep their place. Playing a book puts it back on the list, and a hidden one
//! stays hidden until it's shown again.
use crate::backend::{Library, record_key};
use crate::library_view::Filter;
use crate::*;
use audible::models::LibraryItem;
use std::collections::{BTreeMap, BTreeSet};

/// Books by the account they belong to, as places and bookmarks are.
type Books = BTreeMap<String, BTreeSet<String>>;

/// Kept with the settings, on this computer only.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SetAside {
    removed: Books,
    hidden: Books,
}

impl SetAside {
    /// What to carry on with: everything in progress but the books taken off
    /// or hidden.
    pub fn listening<'a>(&self, library: &'a Library) -> Vec<&'a LibraryItem> {
        let key = &library.account_key;
        let mut items = library.in_progress();
        items.retain(|item| {
            !has(&self.removed, key, &item.asin, item.asin.as_str()) && !self.hides(key, item)
        });
        items
    }

    /// Whether a book is hidden. A podcast takes its episodes with it.
    pub fn hides(&self, key: &str, item: &LibraryItem) -> bool {
        let parent = item.parent_asin.as_deref().unwrap_or_default();
        [item.asin.as_str(), parent]
            .iter()
            .any(|id| has(&self.hidden, key, &item.asin, id))
    }

    /// The library without its hidden books.
    pub fn shown<'a>(&'a self, library: &'a Library) -> impl Iterator<Item = &'a LibraryItem> {
        library
            .items
            .iter()
            .filter(|item| !self.hides(&library.account_key, item))
    }

    /// Takes a book off the listening list, or puts it back. False when it was so already.
    pub fn set_removed(&mut self, key: &str, asin: &audible::Asin, removed: bool) -> bool {
        set(&mut self.removed, key, asin, removed)
    }

    /// Hides a book, or shows it again. False when it was so already.
    pub fn set_hidden(&mut self, key: &str, asin: &audible::Asin, hidden: bool) -> bool {
        set(&mut self.hidden, key, asin, hidden)
    }
}

/// Whether `id`, which is `asin` or the podcast it's from, is one of `books`.
fn has(books: &Books, key: &str, asin: &audible::Asin, id: &str) -> bool {
    books
        .get(record_key(key, asin))
        .is_some_and(|books| books.contains(id))
}

fn set(books: &mut Books, key: &str, asin: &audible::Asin, on: bool) -> bool {
    let books = books.entry(record_key(key, asin).to_owned()).or_default();
    if on {
        books.insert(asin.to_string())
    } else {
        books.remove(asin.as_str())
    }
}

impl Shell {
    pub(crate) fn remove_from_listening(&mut self, asin: audible::Asin, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let key = library.account_key.clone();
        if self.prefs.set_aside.set_removed(&key, &asin, true) {
            self.save_prefs(cx);
            self.offer_undo(
                "Removed. Play it to bring it back.".into(),
                cx,
                move |shell, cx| shell.return_to_listening(&key, &asin, cx),
            );
        }
    }

    /// Puts a book that was taken off the listening list back, as playing it does.
    pub(crate) fn return_to_listening(
        &mut self,
        key: &str,
        asin: &audible::Asin,
        cx: &mut Context<Self>,
    ) {
        if self.prefs.set_aside.set_removed(key, asin, false) {
            self.save_prefs(cx);
            cx.notify();
        }
    }

    /// The library's hidden books, from the source picked in the sidebar.
    pub(crate) fn hidden_books<'a>(
        &'a self,
        library: &'a Library,
    ) -> impl Iterator<Item = &'a LibraryItem> {
        library.items.iter().filter(|item| {
            self.prefs.source_filter.keeps(item)
                && self.prefs.set_aside.hides(&library.account_key, item)
        })
    }

    /// Hides a book from the library or shows it again, with a way to undo it.
    pub(crate) fn hide_book(
        &mut self,
        asin: audible::Asin,
        title: &str,
        hidden: bool,
        cx: &mut Context<Self>,
    ) {
        self.hide_books(vec![(asin, title.to_owned())], hidden, cx);
    }

    /// Hides books, given with their titles, or shows them again. Undo takes back all of it.
    pub(crate) fn hide_books(
        &mut self,
        books: Vec<(audible::Asin, String)>,
        hidden: bool,
        cx: &mut Context<Self>,
    ) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let key = library.account_key.clone();
        let message = match (&books[..], hidden) {
            ([], _) => return,
            ([(_, title)], true) => format!("{title} is hidden"),
            ([(_, title)], false) => format!("{title} is back in your library"),
            (books, true) => format!("{} books hidden", books.len()),
            (books, false) => format!("{} books are back in your library", books.len()),
        };
        let asins: Vec<_> = books.into_iter().map(|(asin, _)| asin).collect();
        self.set_hidden(&key, &asins, hidden, cx);
        self.offer_undo(message, cx, move |shell, cx| {
            shell.set_hidden(&key, &asins, !hidden, cx)
        });
    }

    fn set_hidden(
        &mut self,
        key: &str,
        asins: &[audible::Asin],
        hidden: bool,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        for asin in asins {
            changed |= self.prefs.set_aside.set_hidden(key, asin, hidden);
        }
        if !changed {
            return;
        }
        // With nothing left to show, the Hidden filter goes.
        if let Account::Ready(library) = &self.account
            && self.library_filters.has(Filter::Hidden)
            && self.hidden_books(library).next().is_none()
        {
            self.library_filters.toggle(Filter::Hidden);
        }
        self.save_prefs(cx);
        cx.notify();
    }

    /// Drops what was kept about one of the listener's own files when it leaves the
    /// library. Added again, it's a new book.
    pub(crate) fn forget_own_book(&mut self, asin: &audible::Asin, cx: &mut Context<Self>) {
        self.return_to_listening("", asin, cx);
        self.set_hidden("", std::slice::from_ref(asin), false, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(key: &str) -> Library {
        let mut library: Library = serde_json::from_value(serde_json::json!({
            "marketplace": "", "account_key": key,
            "listened": {"BOOK000001": 10, "BOOK000002": 30, "EPISODE001": 40, "EPISODE002": 50},
            "items": [
                {"asin": "BOOK000001", "title": "One", "percent_complete": 40},
                {"asin": "BOOK000002", "title": "Two", "percent_complete": 20},
                {"asin": "BOOK000003", "title": "Three"},
                {"asin": "PODCAST001", "title": "Show", "content_delivery_type": "PodcastParent"},
            ],
        }))
        .unwrap();
        for id in ["EPISODE001", "EPISODE002"] {
            let episode = serde_json::json!({
                "asin": id, "percent_complete": 10, "parent_asin": "PODCAST001",
            });
            library
                .episodes
                .insert(asin(id), serde_json::from_value(episode).unwrap());
        }
        library
    }

    fn asin(id: &str) -> audible::Asin {
        audible::Asin::new(id).unwrap()
    }

    fn listening(aside: &SetAside, library: &Library) -> Vec<String> {
        let items = aside.listening(library).into_iter();
        items.map(|item| item.asin.to_string()).collect()
    }

    #[test]
    fn a_book_leaves_the_listening_list_and_comes_back() {
        let library = library("one");
        let mut aside = SetAside::default();
        assert_eq!(
            listening(&aside, &library),
            ["EPISODE002", "BOOK000002", "BOOK000001"]
        );
        assert!(aside.set_removed("one", &asin("BOOK000002"), true));
        assert!(!aside.set_removed("one", &asin("BOOK000002"), true));
        assert_eq!(listening(&aside, &library), ["EPISODE002", "BOOK000001"]);
        // The show's older episode doesn't take a removed one's place.
        aside.set_removed("one", &asin("EPISODE002"), true);
        assert_eq!(listening(&aside, &library), ["BOOK000001"]);
        assert!(aside.set_removed("one", &asin("BOOK000002"), false));
        assert_eq!(listening(&aside, &library), ["BOOK000002", "BOOK000001"]);
    }

    #[test]
    fn a_hidden_book_leaves_every_list_with_its_episodes() {
        let library = library("one");
        let mut aside = SetAside::default();
        let shown = |aside: &SetAside| {
            let items = aside.shown(&library);
            items.map(|item| item.asin.to_string()).collect::<Vec<_>>()
        };
        assert_eq!(shown(&aside).len(), 4);
        assert!(aside.set_hidden("one", &asin("BOOK000002"), true));
        assert!(aside.set_hidden("one", &asin("PODCAST001"), true));
        assert_eq!(shown(&aside), ["BOOK000001", "BOOK000003"]);
        assert_eq!(listening(&aside, &library), ["BOOK000001"]);
        assert!(aside.set_hidden("one", &asin("BOOK000002"), false));
        assert!(!aside.set_hidden("one", &asin("BOOK000002"), false));
        assert_eq!(listening(&aside, &library), ["BOOK000002", "BOOK000001"]);
    }

    #[test]
    fn each_account_keeps_its_own() {
        let mut aside = SetAside::default();
        aside.set_removed("one", &asin("BOOK000002"), true);
        assert!(listening(&aside, &library("two")).contains(&"BOOK000002".to_owned()));
        // The listener's own files are in no account, so they're out of every one.
        let own = asin("LOCALBOOK1");
        aside.set_removed("one", &own, true);
        assert!(has(&aside.removed, "two", &own, own.as_str()));
    }

    #[test]
    fn they_are_saved_with_the_settings_and_older_settings_still_load() {
        let mut prefs = crate::backend::PlaybackPrefs::default();
        prefs
            .set_aside
            .set_removed("one", &asin("BOOK000002"), true);
        prefs.set_aside.set_hidden("one", &asin("BOOK000001"), true);
        let saved = serde_json::to_string(&prefs).unwrap();
        let loaded: crate::backend::PlaybackPrefs = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            listening(&loaded.set_aside, &library("one")),
            ["EPISODE002"]
        );
        assert_eq!(loaded.set_aside.shown(&library("one")).count(), 3);

        let older = serde_json::from_str::<crate::backend::PlaybackPrefs>(r#"{"speed":1.2}"#);
        assert_eq!(older.unwrap().set_aside, SetAside::default());
    }
}
