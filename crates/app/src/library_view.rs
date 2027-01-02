//! How the library's lists of books look: list or grid, cover size, order and
//! filters. Everything but the filters is saved between launches.
use crate::backend::Library;
use audible::models::LibraryItem;
use std::cmp::Reverse;
use std::collections::BTreeSet;

/// The smallest a grid cover gets, in points, from the smallest choice to the
/// largest. Covers grow from there to fill the row.
pub(crate) const COVER_SIDES: std::ops::RangeInclusive<u16> = 96..=240;

/// The saved look of the library's lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LibraryView {
    pub grid: bool,
    /// Library, the page with shelves, starts as covers rather than a list, so
    /// it has its own choice.
    pub home_list: bool,
    /// Within [`COVER_SIDES`]; read it with [`Self::side`].
    pub cover_side: u16,
    pub sort: Sort,
}

impl Default for LibraryView {
    fn default() -> Self {
        Self {
            grid: false,
            home_list: false,
            cover_side: 144,
            sort: Sort::default(),
        }
    }
}

impl LibraryView {
    /// The cover size, within range whatever the saved file says.
    pub(crate) fn side(&self) -> f32 {
        f32::from(
            self.cover_side
                .clamp(*COVER_SIDES.start(), *COVER_SIDES.end()),
        )
    }
}

/// The order of books in a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Sort {
    #[default]
    Added,
    Listened,
    Title,
    Author,
    Length,
}

impl Sort {
    pub(crate) const ALL: [Sort; 5] = [
        Sort::Added,
        Sort::Listened,
        Sort::Title,
        Sort::Author,
        Sort::Length,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Sort::Added => "Recently added",
            Sort::Listened => "Recently listened",
            Sort::Title => "Title",
            Sort::Author => "Author",
            Sort::Length => "Longest first",
        }
    }

    /// Puts `items`, given in the library's order, in this order.
    pub(crate) fn arrange(self, library: &Library, items: &mut [&LibraryItem]) {
        match self {
            // The library already lists the newest first.
            Sort::Added => {}
            Sort::Listened => library.sort_by_listened(items),
            Sort::Title => items.sort_by_cached_key(|item| title_key(item)),
            Sort::Author => items.sort_by_cached_key(|item| (author_key(item), title_key(item))),
            Sort::Length => items.sort_by_key(|item| Reverse(item.runtime_length_min.unwrap_or(0))),
        }
    }
}

/// A title as a bookshop files it: "The Martian" under M.
fn title_key(item: &LibraryItem) -> String {
    let title = item.title.as_deref().unwrap_or("").to_lowercase();
    ["the ", "a ", "an "]
        .iter()
        .find_map(|article| title.strip_prefix(article))
        .map(str::to_owned)
        .unwrap_or(title)
}

/// The first author's surname, then the whole name. Books with no author go last.
fn author_key(item: &LibraryItem) -> (bool, String, String) {
    let name = item
        .authors
        .first()
        .map(|author| author.name.to_lowercase())
        .unwrap_or_default();
    let surname = name.split_whitespace().last().unwrap_or("").to_owned();
    (surname.is_empty(), surname, name)
}

/// A choice in Library's Filter menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Filter {
    NotStarted,
    InProgress,
    Unfinished,
    Finished,
    Downloaded,
    NotDownloaded,
    Podcasts,
    /// The books hidden from the library, in place of the rest.
    Hidden,
}

impl Filter {
    /// One of these at a time.
    pub(crate) const PROGRESS: [Filter; 4] = [
        Filter::NotStarted,
        Filter::InProgress,
        Filter::Unfinished,
        Filter::Finished,
    ];
    /// And one of these.
    pub(crate) const DOWNLOADS: [Filter; 2] = [Filter::Downloaded, Filter::NotDownloaded];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Filter::NotStarted => "Not started",
            Filter::InProgress => "In progress",
            Filter::Unfinished => "Unfinished",
            Filter::Finished => "Finished",
            Filter::Downloaded => "Downloaded",
            Filter::NotDownloaded => "Not downloaded",
            Filter::Podcasts => "Podcasts",
            Filter::Hidden => "Hidden",
        }
    }

    /// Whether picking this one puts `other` out.
    fn replaces(self, other: Filter) -> bool {
        [&Self::PROGRESS[..], &Self::DOWNLOADS[..]]
            .iter()
            .any(|group| group.contains(&self) && group.contains(&other))
    }

    /// `downloaded` says whether the book is on this computer.
    fn keeps(self, item: &LibraryItem, downloaded: bool) -> bool {
        let finished = crate::books::book_finished(item);
        let started = crate::books::book_progress(item).unwrap_or(0.) > 0.;
        match self {
            Filter::NotStarted => !finished && !started,
            Filter::InProgress => !finished && started,
            Filter::Unfinished => !finished,
            Filter::Finished => finished,
            Filter::Downloaded => downloaded,
            Filter::NotDownloaded => !downloaded,
            Filter::Podcasts => is_podcast(item),
            // Picks which books there are to keep.
            Filter::Hidden => true,
        }
    }
}

/// The filters that are on. A book has to pass every one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Filters(BTreeSet<Filter>);

impl Filters {
    pub(crate) fn has(&self, filter: Filter) -> bool {
        self.0.contains(&filter)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// In the menu's order.
    pub(crate) fn iter(&self) -> impl ExactSizeIterator<Item = Filter> + '_ {
        self.0.iter().copied()
    }

    /// Turns `filter` off, or on in place of the one it can't be combined with.
    pub(crate) fn toggle(&mut self, filter: Filter) {
        if !self.0.remove(&filter) {
            self.0.retain(|other| !filter.replaces(*other));
            self.0.insert(filter);
        }
    }

    /// Whether any of them asks what is on this computer, which takes a look at
    /// the disk.
    pub(crate) fn need_downloads(&self) -> bool {
        Filter::DOWNLOADS.iter().any(|filter| self.has(*filter))
    }

    pub(crate) fn keeps(&self, item: &LibraryItem, downloaded: bool) -> bool {
        self.iter().all(|filter| filter.keeps(item, downloaded))
    }
}

pub(crate) fn is_podcast(item: &LibraryItem) -> bool {
    [&item.content_type, &item.content_delivery_type]
        .into_iter()
        .flatten()
        .any(|kind| kind.starts_with("Podcast") || kind == "Episode")
}

/// Which book source is shown across Home and Library. Saved between launches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SourceFilter {
    #[default]
    All,
    Audible,
    Audiobookshelf,
    Local,
}

impl SourceFilter {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            SourceFilter::All => "All books",
            SourceFilter::Audible => "Audible",
            SourceFilter::Audiobookshelf => "Audiobookshelf",
            SourceFilter::Local => "Your files",
        }
    }

    pub(crate) fn keeps(self, item: &LibraryItem) -> bool {
        match self {
            SourceFilter::All => true,
            SourceFilter::Audible => {
                !crate::local::is_local(&item.asin) && !crate::abs::is_abs(&item.asin)
            }
            SourceFilter::Audiobookshelf => crate::abs::is_abs(&item.asin),
            SourceFilter::Local => crate::local::is_local(&item.asin),
        }
    }
}

/// Clean human label for where a book comes from.
pub(crate) fn book_source_label(asin: &audible::Asin) -> &'static str {
    if crate::abs::is_abs(asin) {
        "Audiobookshelf"
    } else if crate::local::is_local(asin) {
        "Your files"
    } else {
        "Audible"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Library {
        let book = |asin: &str, title: &str, author: &str, minutes: u32, finished: bool| {
            serde_json::json!({"asin": asin, "title": title, "authors": [{"name": author}],
                "runtime_length_min": minutes, "is_finished": finished})
        };
        serde_json::from_value(serde_json::json!({
            "marketplace": "", "account_key": "",
            "listened": {"B3": 20, "B1": 10},
            "items": [
                book("B1", "The Martian", "Andy Weir", 650, true),
                book("B2", "A Wizard of Earthsea", "Ursula K. Le Guin", 440, false),
                book("B3", "dune", "Frank Herbert", 1260, false),
                {"asin": "B4", "title": "Old Notes", "content_type": "Podcast"},
            ],
        }))
        .unwrap()
    }

    fn order(sort: Sort) -> String {
        let library = library();
        let mut items: Vec<_> = library.items.iter().collect();
        sort.arrange(&library, &mut items);
        items.iter().map(|item| &item.asin.as_str()[1..]).collect()
    }

    #[test]
    fn each_order_puts_books_where_a_listener_looks() {
        assert_eq!(order(Sort::Added), "1234");
        assert_eq!(order(Sort::Listened), "3124");
        // Dune, Martian, Old Notes, Wizard: articles and case don't count.
        assert_eq!(order(Sort::Title), "3142");
        // Guin, Herbert, Weir, then the one with no author.
        assert_eq!(order(Sort::Author), "2314");
        assert_eq!(order(Sort::Length), "3124");
    }

    fn kept(picked: &[Filter]) -> String {
        let mut library = library();
        library.items[2].percent_complete = Some(40.);
        let mut filters = Filters::default();
        picked.iter().for_each(|filter| filters.toggle(*filter));
        // B2 and B3 are on this computer.
        let downloaded = |item: &LibraryItem| ["B2", "B3"].contains(&item.asin.as_str());
        let items = library.items.iter();
        items
            .filter(|item| filters.keeps(item, downloaded(item)))
            .map(|item| &item.asin.as_str()[1..])
            .collect()
    }

    #[test]
    fn each_filter_keeps_the_books_it_names() {
        for (filter, books) in [
            (Filter::NotStarted, "24"),
            (Filter::InProgress, "3"),
            (Filter::Unfinished, "234"),
            (Filter::Finished, "1"),
            (Filter::Downloaded, "23"),
            (Filter::NotDownloaded, "14"),
            (Filter::Podcasts, "4"),
        ] {
            assert_eq!(kept(&[filter]), books, "{filter:?}");
        }
        assert_eq!(kept(&[]), "1234");
    }

    #[test]
    fn a_progress_and_a_download_filter_work_together() {
        assert_eq!(kept(&[Filter::NotStarted, Filter::Downloaded]), "2");
        assert_eq!(kept(&[Filter::Unfinished, Filter::NotDownloaded]), "4");
        assert_eq!(kept(&[Filter::Finished, Filter::Downloaded]), "");
        let all = [Filter::Unfinished, Filter::NotDownloaded, Filter::Podcasts];
        assert_eq!(kept(&all), "4");
    }

    #[test]
    fn another_filter_of_the_same_kind_takes_its_place() {
        let on = |picked: &[Filter]| {
            let mut filters = Filters::default();
            picked.iter().for_each(|filter| filters.toggle(*filter));
            filters.iter().collect::<Vec<_>>()
        };
        for group in [&Filter::PROGRESS[..], &Filter::DOWNLOADS[..]] {
            for first in group {
                for second in group.iter().filter(|second| *second != first) {
                    assert_eq!(on(&[*first, *second]), [*second]);
                }
                assert!(on(&[*first, *first]).is_empty());
            }
        }
        // The menu's order, whichever was picked first.
        assert_eq!(
            on(&[Filter::Podcasts, Filter::Downloaded, Filter::Finished]),
            [Filter::Finished, Filter::Downloaded, Filter::Podcasts]
        );
    }

    #[test]
    fn settings_saved_before_this_existed_still_open_as_a_list() {
        let prefs: crate::backend::PlaybackPrefs =
            serde_json::from_str(r#"{"speed":1.2,"volume":0.8}"#).unwrap();
        assert_eq!(prefs.speed, Some(1.2));
        assert_eq!(prefs.library_view, LibraryView::default());
        let odd: LibraryView = serde_json::from_str(r#"{"cover_side":9000}"#).unwrap();
        assert_eq!(odd.side(), 240.);
    }
}
