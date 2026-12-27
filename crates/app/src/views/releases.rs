//! New releases: the store's recent books, by popularity or date, for one genre
//! or all of them.
use super::grid::{CardNav, Segment, card_grid, segments};
use super::menus::PickerOption;
use crate::releases::{Language, List, Order, language_label, languages};
use crate::*;
use audible::models::Product;
use std::rc::Rc;
use ui::components::{NavDirection, nav_handles};

/// Books in the order they came, under headings by age: this week, last week
/// and earlier.
fn by_week(
    products: Vec<&Product>,
    today: chrono::NaiveDate,
) -> Vec<(&'static str, Vec<&Product>)> {
    let mut weeks = vec![
        ("This week", Vec::new()),
        ("Last week", Vec::new()),
        ("Earlier", Vec::new()),
    ];
    for product in products {
        let days = audible::api::releases::days_out(product, today).unwrap_or(i64::MAX);
        let week = match days {
            ..7 => 0,
            7..14 => 1,
            _ => 2,
        };
        weeks[week].1.push(product);
    }
    weeks.retain(|(_, products)| !products.is_empty());
    weeks
}

impl Shell {
    /// The store's main language, as Audible names it.
    fn store_language(&self) -> &'static str {
        self.explore_feed
            .as_ref()
            .map_or("english", |feed| feed.language)
    }

    pub(crate) fn releases_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let page = div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .child(
                        BackLink::new("releases-back", "Explore").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.page = Page::Explore;
                                this.navigation_generation += 1;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(self.release_tools(window, cx));
        let products = match self.releases.list() {
            Some(List::Ready(products)) => products,
            Some(List::Failed(error)) => {
                return page
                    .child(
                        page_base()
                            .child(heading("Couldn’t load new releases"))
                            .child(copy(error.clone(), cx.theme().colors.ink_secondary))
                            .child(div().flex().child(
                                Button::new("retry-releases").label("Try again").on_click(
                                    cx.listener(|this, _, _, cx| this.change_releases(|_| {}, cx)),
                                ),
                            )),
                    )
                    .into_any_element();
            }
            Some(List::Loading) | None => {
                return page
                    .child(loading_placeholders(
                        "Loading new releases…",
                        super::LoadingLayout::Grid(self.grid_columns(window)),
                        cx,
                    ))
                    .into_any_element();
            }
        };
        let language = self.releases.language.wanted(self.store_language());
        let shown: Vec<_> = products
            .iter()
            .filter(|product| language.is_none_or(|it| product.language.as_deref() == Some(it)))
            .collect();
        if shown.is_empty() {
            return page
                .child(self.no_releases(language, cx))
                .into_any_element();
        }
        let sections = match self.releases.order {
            Order::Popular => vec![("Popular in the last four weeks", shown)],
            Order::Newest => by_week(shown, backend::today()),
        };
        let owned: std::collections::HashSet<_> =
            library.items.iter().map(|item| &item.asin).collect();
        let (columns, side) = self.grid_columns(window);
        let count = sections.iter().map(|(_, products)| products.len()).sum();
        let handles = nav_handles("releases-nav", count, window, cx);
        let mut index = 0;
        page.child(
            div()
                .flex()
                .flex_col()
                .gap(px(38.))
                .children(sections.into_iter().map(|(title, products)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(SectionHeader::new(title, title))
                        .child(card_grid().children(products.into_iter().map(|product| {
                            let nav = CardNav {
                                handles: &handles,
                                index,
                                direction: NavDirection::Grid { columns },
                            };
                            index += 1;
                            let owned = owned.contains(&product.asin);
                            self.release_card("new-release", product, side, owned, nav, cx)
                        })))
                })),
        )
        .into_any_element()
    }

    /// Order, genre and language, then the cover size.
    fn release_tools(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let order = |id, label, order: Order| Segment {
            id,
            label,
            icon: None,
            selected: self.releases.order == order,
            pick: Rc::new(move |shell, cx| shell.change_releases(|it| it.order = order, cx)),
        };
        let orders = vec![
            order("releases-popular", "Popular", Order::Popular),
            order("releases-newest", "Newest", Order::Newest),
        ];
        let orders = segments("releases-order", orders, window, cx);
        let genre = self
            .option_picker(
                "releases-genre",
                "Genre",
                gpui_kit::Anchor::TopLeft,
                |shell| {
                    let genres = shell.explore_feed.iter().flat_map(|feed| &feed.genres);
                    std::iter::once(None)
                        .chain(genres.cloned().map(Some))
                        .map(|genre| PickerOption {
                            label: genre
                                .as_ref()
                                .map_or("All genres".into(), |genre| genre.name.clone()),
                            selected: shell.releases.genre.as_ref().map(|it| &it.id)
                                == genre.as_ref().map(|it| &it.id),
                            pick: Rc::new(move |shell, cx| {
                                let genre = genre.clone();
                                shell.change_releases(|it| it.genre = genre, cx)
                            }),
                        })
                        .collect()
                },
                window,
                cx,
            )
            .into_any_element();
        let language = self
            .option_picker(
                "releases-language",
                "Language",
                gpui_kit::Anchor::TopLeft,
                |shell| {
                    let wanted = shell.releases.language.wanted(shell.store_language());
                    let products = match shell.releases.list() {
                        Some(List::Ready(products)) => products.as_slice(),
                        _ => &[],
                    };
                    let mut options: Vec<_> = languages(products, wanted)
                        .into_iter()
                        .map(|language| PickerOption {
                            label: language_label(&language),
                            selected: wanted == Some(&language),
                            pick: Rc::new(move |shell, cx| {
                                let language = Language::Only(language.clone());
                                shell.change_releases(|it| it.language = language, cx)
                            }),
                        })
                        .collect();
                    options.push(PickerOption {
                        label: "All languages".into(),
                        selected: wanted.is_none(),
                        pick: Rc::new(|shell, cx| {
                            shell.change_releases(|it| it.language = Language::All, cx)
                        }),
                    });
                    options
                },
                window,
                cx,
            )
            .into_any_element();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .child(orders)
            .child(genre)
            .child(language)
            .child(div().flex_1())
            .child(self.cover_size_slider(cx))
            .into_any_element()
    }

    /// Nothing matches: why, and a way to see more.
    fn no_releases(&self, language: Option<&str>, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let mut why = "Nothing new".to_string();
        if let Some(genre) = &self.releases.genre {
            why.push_str(&format!(" in {}", genre.name));
        }
        if let Some(language) = language {
            why.push_str(&format!(" in {}", language_label(language)));
        }
        why.push_str(" right now.");
        // Other languages are already loaded, so try those before other genres.
        let other_languages = language.is_some()
            && matches!(self.releases.list(), Some(List::Ready(products)) if !products.is_empty());
        let more =
            if other_languages {
                Some(
                    Button::new("releases-all-languages")
                        .label("Show all languages")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_releases(|it| it.language = Language::All, cx)
                        })),
                )
            } else {
                self.releases.genre.is_some().then(|| {
                    Button::new("releases-all-genres")
                        .label("Show all genres")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.change_releases(|it| it.genre = None, cx)
                        }))
                })
            };
        page_base()
            .child(heading("No new releases here"))
            .child(copy(why, cx.theme().colors.ink_secondary))
            .children(more.map(|button| div().flex().child(button)))
            .into_any_element()
    }
}
