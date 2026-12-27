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

#[derive(Default)]
pub(crate) struct Releases {
    pub(crate) order: Order,
    /// `None` for all genres.
    pub(crate) genre: Option<Category>,
    pub(crate) language: Language,
    lists: HashMap<(Order, Option<CategoryId>), List>,
}

impl Releases {
    fn key(&self) -> (Order, Option<CategoryId>) {
        (
            self.order,
            self.genre.as_ref().map(|genre| genre.id.clone()),
        )
    }

    /// The list for the current order and genre, once it has been asked for.
    pub(crate) fn list(&self) -> Option<&List> {
        self.lists.get(&self.key())
    }

    /// Every book loaded so far.
    pub(crate) fn products(&self) -> impl Iterator<Item = &Product> {
        self.lists.values().flat_map(|list| match list {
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

    fn load_releases(&mut self, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        if matches!(self.releases.list(), Some(List::Loading | List::Ready(_))) {
            return;
        }
        let account = library.account_key.clone();
        let key = self.releases.key();
        self.releases.lists.insert(key.clone(), List::Loading);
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
                let list = match result {
                    Ok(products) => List::Ready(products),
                    Err(error) => List::Failed(error.to_string()),
                };
                this.releases.lists.insert(key, list);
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
        self.lists.insert(self.key(), List::Ready(products));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
