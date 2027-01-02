//! Books the listener took off their listening list. They stay in the library with
//! their place, and playing one puts it back.
use crate::backend::{Library, record_key};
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
}

impl SetAside {
    /// What to carry on with: everything in progress but the books taken off.
    pub fn listening<'a>(&self, library: &'a Library) -> Vec<&'a LibraryItem> {
        let key = &library.account_key;
        let mut items = library.in_progress();
        items.retain(|item| !has(&self.removed, key, &item.asin));
        items
    }

    /// Takes a book off the listening list, or puts it back. False when it was so already.
    pub fn set_removed(&mut self, key: &str, asin: &audible::Asin, removed: bool) -> bool {
        set(&mut self.removed, key, asin, removed)
    }
}

fn has(books: &Books, key: &str, asin: &audible::Asin) -> bool {
    books
        .get(record_key(key, asin))
        .is_some_and(|books| books.contains(asin.as_str()))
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
    fn each_account_keeps_its_own() {
        let mut aside = SetAside::default();
        aside.set_removed("one", &asin("BOOK000002"), true);
        assert!(listening(&aside, &library("two")).contains(&"BOOK000002".to_owned()));
        // The listener's own files are in no account, so they're out of every one.
        let own = asin("LOCALBOOK1");
        aside.set_removed("one", &own, true);
        assert!(has(&aside.removed, "two", &own));
    }

    #[test]
    fn they_are_saved_with_the_settings_and_older_settings_still_load() {
        let mut prefs = crate::backend::PlaybackPrefs::default();
        prefs
            .set_aside
            .set_removed("one", &asin("BOOK000002"), true);
        let saved = serde_json::to_string(&prefs).unwrap();
        let loaded: crate::backend::PlaybackPrefs = serde_json::from_str(&saved).unwrap();
        assert_eq!(listening(&loaded.set_aside, &library("one")).len(), 2);

        let older = serde_json::from_str::<crate::backend::PlaybackPrefs>(r#"{"speed":1.2}"#);
        assert_eq!(older.unwrap().set_aside, SetAside::default());
    }
}
