//! The New releases page's choices and the lists loaded for them.
use crate::*;
use audible::models::{Category, CategoryId, Product};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Order {
    /// Best sellers of the last four weeks.
    #[default]
    Popular,
    Newest,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Language {
    /// The store's main language.
    #[default]
    Store,
    Only(String),
    All,
}

impl Language {
    /// The language to show, as Audible names it, or `None` for every one.
    pub(crate) fn wanted<'a>(&'a self, store: &'a str) -> Option<&'a str> {
        match self {
            Language::Store => Some(store),
            Language::Only(language) => Some(language),
            Language::All => None,
        }
    }
}

pub(crate) enum List {
    Loading,
    Ready(Vec<Product>),
    Failed(String),
}

/// A list, and when it was last fetched.
struct Loaded {
    list: List,
    fetched: Option<std::time::Instant>,
    loading: bool,
}

impl Loaded {
    fn fresh(&self) -> bool {
        self.fetched
            .is_some_and(|at| at.elapsed() < library::STORE_FRESH)
    }
}

#[derive(Default)]
pub(crate) struct Releases {
    pub(crate) order: Order,
    /// `None` for all genres.
    pub(crate) genre: Option<Category>,
    pub(crate) language: Language,
    lists: HashMap<Key, Loaded>,
}

type Key = (Order, Option<CategoryId>);

impl Releases {
    fn key(&self) -> Key {
        (
            self.order,
            self.genre.as_ref().map(|genre| genre.id.clone()),
        )
    }

    /// The list for the current order and genre, once it has been asked for.
    pub(crate) fn list(&self) -> Option<&List> {
        self.lists.get(&self.key()).map(|loaded| &loaded.list)
    }

    /// Marks the current list as loading, unless it already is or is recent. An
    /// older one stays up meanwhile.
    fn begin(&mut self) -> Option<Key> {
        let key = self.key();
        let loaded = self.lists.entry(key.clone()).or_insert(Loaded {
            list: List::Loading,
            fetched: None,
            loading: false,
        });
        if loaded.loading || loaded.fresh() {
            return None;
        }
        if matches!(loaded.list, List::Failed(_)) {
            loaded.list = List::Loading;
        }
        loaded.loading = true;
        Some(key)
    }

    /// Takes what a fetch brought. A failure doesn't replace books, and with
    /// `keep` nothing does; either way they're fetched again next time.
    fn finish(&mut self, key: &Key, result: Result<Vec<Product>, String>, keep: bool) {
        let Some(loaded) = self.lists.get_mut(key) else {
            return;
        };
        loaded.loading = false;
        let has_books = matches!(loaded.list, List::Ready(_));
        match result {
            Ok(_) if has_books && keep => {}
            Ok(products) => {
                loaded.list = List::Ready(products);
                loaded.fetched = Some(std::time::Instant::now());
            }
            Err(_) if has_books => {}
            Err(error) => loaded.list = List::Failed(error),
        }
    }

    /// Every book loaded so far.
    pub(crate) fn products(&self) -> impl Iterator<Item = &Product> {
        self.lists.values().flat_map(|loaded| match &loaded.list {
            List::Ready(products) => products.as_slice(),
            _ => &[],
        })
    }
}

/// "mandarin_chinese" as "Mandarin chinese".
pub(crate) fn language_label(language: &str) -> String {
    let language = language.replace('_', " ");
    let mut letters = language.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// The languages in `products`, most books first, with `wanted` always among them.
pub(crate) fn languages(products: &[Product], wanted: Option<&str>) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    if let Some(wanted) = wanted {
        counts.insert(wanted, 0);
    }
    for language in products.iter().filter_map(|p| p.language.as_deref()) {
        *counts.entry(language).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    counts
        .into_iter()
        .map(|(name, _)| name.to_owned())
        .collect()
}

impl Shell {
    pub(crate) fn open_releases(&mut self, cx: &mut Context<Self>) {
        self.show_from_top(Page::NewReleases);
        self.change_releases(|_| {}, cx);
    }

    /// Changes a choice on the page, shows it from the top and loads its list.
    pub(crate) fn change_releases(
        &mut self,
        change: impl FnOnce(&mut Releases),
        cx: &mut Context<Self>,
    ) {
        change(&mut self.releases);
        self.scroll_to_top();
        self.load_releases(cx);
        cx.notify();
    }

    /// Fetches the page again if it's open and over an hour old, unless someone
    /// is part way down it.
    pub(crate) fn refresh_releases(&mut self, cx: &mut Context<Self>) {
        if self.page == Page::NewReleases && !self.looking_through_releases() {
            self.load_releases(cx);
        }
    }

    fn looking_through_releases(&self) -> bool {
        self.page == Page::NewReleases && self.content_scroll().offset().y < px(0.)
    }

    fn load_releases(&mut self, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let account = library.account_key.clone();
        let Some(key) = self.releases.begin() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let (order, genre) = key.clone();
            let result = cx
                .background_spawn(async move { backend::releases(order, genre) })
                .await;
            let _ = this.update(cx, |this, cx| {
                // The listener may have changed store meanwhile.
                if !matches!(&this.account, Account::Ready(now) if now.account_key == account) {
                    return;
                }
                let keep = this.looking_through_releases() && this.releases.key() == key;
                let result = result.map_err(|error| error.to_string());
                this.releases.finish(&key, result, keep);
                this.index_covers(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
impl Releases {
    pub(crate) fn put(&mut self, products: Vec<Product>) {
        self.begin();
        self.finish(&self.key(), Ok(products), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_list_stays_up_until_a_newer_one_arrives() {
        let books = |asin: &str| -> Vec<Product> {
            vec![serde_json::from_value(serde_json::json!({"asin": asin})).unwrap()]
        };
        let shown = |releases: &Releases| match releases.list() {
            Some(List::Ready(books)) => books[0].asin.to_string(),
            Some(List::Loading) => "loading".into(),
            Some(List::Failed(error)) => error.clone(),
            None => "none".into(),
        };
        let mut releases = Releases::default();
        let key = releases.begin().unwrap();
        assert!(releases.begin().is_none(), "one fetch at a time");
        releases.finish(&key, Err("offline".into()), false);
        assert_eq!(shown(&releases), "offline");
        assert!(releases.begin().is_some(), "a failure is tried again");
        assert_eq!(shown(&releases), "loading");
        releases.finish(&key, Ok(books("OLD")), false);
        assert!(releases.begin().is_none(), "recent enough");

        // An hour on.
        for (result, keep) in [(Err("offline".into()), false), (Ok(books("NEW")), true)] {
            releases.lists.get_mut(&key).unwrap().fetched = None;
            assert!(releases.begin().is_some());
            assert_eq!(shown(&releases), "OLD");
            releases.finish(&key, result, keep);
            assert_eq!(shown(&releases), "OLD");
        }
        assert!(releases.begin().is_some());
        releases.finish(&key, Ok(books("NEW")), false);
        assert_eq!(shown(&releases), "NEW");
    }

    #[test]
    fn languages_put_the_most_common_first_and_keep_the_choice() {
        let book = |language: &str| -> Product {
            serde_json::from_value(serde_json::json!({"asin": "B1", "language": language})).unwrap()
        };
        let books = [book("german"), book("english"), book("german")];
        assert_eq!(
            languages(&books, Some("french")),
            ["german", "english", "french"]
        );
        assert_eq!(language_label("mandarin_chinese"), "Mandarin chinese");
        assert_eq!(Language::Store.wanted("german"), Some("german"));
        assert_eq!(Language::All.wanted("german"), None);
    }
}
