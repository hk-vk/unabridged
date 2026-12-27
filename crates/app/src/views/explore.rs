//! Explore: featured title, genres, new releases and catalog search results.
use super::grid::CardNav;
use crate::*;
use gpui_kit::Role;
use ui::components::{AccessibleControlExt as _, NavDirection, nav_handles, window_focus_ring};

impl Shell {
    pub(crate) fn explore_view(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let hairline = cx.theme().colors.hairline;
        let hover_fill = cx.theme().colors.fill;
        let ring = window_focus_ring(cx);
        let mut view = div().flex().flex_col().gap(px(36.));
        if self.showing_search {
            let handles = nav_handles("explore-search-nav", self.search_results.len(), window, cx);
            view = view
                .child(
                    div()
                        .flex()
                        .child(
                            BackLink::new("explore-home", "Explore").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.showing_search = false;
                                    this.search_message = None;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .child(if self.searching {
                    loading_placeholders(
                        self.search_message.clone().unwrap_or_default(),
                        super::LoadingLayout::Search,
                        cx,
                    )
                } else {
                    div()
                        .type_style(ui::text::BODY)
                        .text_color(color)
                        .children(self.search_message.clone())
                        .into_any_element()
                })
                .children(self.search_results.iter().enumerate().map(|(index, item)| {
                    let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
                    let authors = item.author_names();
                    let row_label = if authors.is_empty() {
                        title.clone()
                    } else {
                        format!("{title}, {authors}")
                    };
                    let image = self.listing_cover(
                        &item.asin,
                        72.,
                        ui::metrics::radius::COVER,
                        Elevation::CoverThumb,
                        cx,
                    );
                    let product = item.clone();
                    div()
                        .id(format!("catalog-{}", item.asin))
                        .accessible_control(Role::Button, row_label, ring, None, handles.get(index))
                        .arrow_nav(handles.clone(), index, NavDirection::Vertical, false)
                        .cursor_pointer()
                        .rounded(px(8.))
                        .hover(|style| style.bg(hover_fill))
                        .active(|style| style.opacity(0.8))
                        .flex()
                        .items_center()
                        .gap(px(18.))
                        .pb(px(16.))
                        .border_b_1()
                        .border_color(hairline)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_catalog_book(product.clone(), cx)
                        }))
                        .child(image)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .child(div().type_style(ui::text::BOOK_ROW).child(title))
                                .child(
                                    div()
                                        .type_style(ui::text::BODY)
                                        .text_color(color)
                                        .child(authors),
                                ),
                        )
                }));
        } else if let Some(feed) = &self.explore_feed {
            if let Some(message) = &feed.warning {
                view = view.child(
                    div()
                        .type_style(ui::text::BODY)
                        .text_color(color)
                        .child(message.clone()),
                );
            }
            if let Some(item) = feed.new_releases.first() {
                let product = item.clone();
                let palette = self.palettes.get(&item.asin).copied().unwrap_or_default();
                let image = self.listing_cover(
                    &item.asin,
                    168.,
                    ui::metrics::radius::COVER_LARGE,
                    Elevation::CoverOnField,
                    cx,
                );
                view = view.child(
                    div()
                        .rounded(px(ui::metrics::radius::FLOATING))
                        .p(px(28.))
                        .flex()
                        .items_center()
                        .gap(px(28.))
                        .elevation(Elevation::Banner(palette), cx.theme(), window)
                        .child(image)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .type_style(ui::text::CAPTION)
                                        .text_color(palette.on_field_muted)
                                        .child("New release"),
                                )
                                .child(
                                    div()
                                        .mt(px(6.))
                                        .type_style(ui::text::BOOK_BANNER)
                                        .text_color(palette.on_field)
                                        .child(
                                            item.title.clone().unwrap_or_else(|| "Untitled".into()),
                                        ),
                                )
                                .child(
                                    div()
                                        .mt(px(6.))
                                        .type_style(ui::text::CALLOUT)
                                        .text_color(palette.on_field_muted)
                                        .child(item.author_names()),
                                )
                                .child(
                                    div().mt(px(20.)).flex().child(
                                        Button::new("featured-book")
                                            .label("View book")
                                            .variant(ButtonVariant::Light(palette))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_catalog_book(product.clone(), cx)
                                            })),
                                    ),
                                ),
                        ),
                );
            }
            if !feed.genres.is_empty() {
                let genre_count = feed.genres.len().min(6);
                let genre_handles = nav_handles("explore-genres-nav", genre_count, window, cx);
                view = view.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(SectionHeader::new("genres-header", "Browse by genre"))
                        .child(
                            div().flex().gap(px(10.)).children(
                                feed.genres
                                    .iter()
                                    .take(6)
                                    .enumerate()
                                    .map(|(index, genre)| {
                                        let id = genre.id.clone();
                                        let name = genre.name.clone();
                                        let search_name = name.clone();
                                        let genre_label = format!("Browse {name}");
                                        let accent = ui::theme::Accent::resolve(
                                            ui::theme::AccentTheme::ALL
                                                [index % ui::theme::AccentTheme::ALL.len()],
                                            cx.theme().appearance,
                                            cx.theme().colors.window,
                                        );
                                        div()
                                            .id(("genre", index))
                                            .accessible_control(
                                                Role::Button,
                                                genre_label,
                                                ring,
                                                None,
                                                genre_handles.get(index),
                                            )
                                            .arrow_nav(
                                                genre_handles.clone(),
                                                index,
                                                NavDirection::Horizontal,
                                                false,
                                            )
                                            .cursor_pointer()
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(54.))
                                            .px(px(14.))
                                            .flex()
                                            .items_center()
                                            .rounded(px(ui::metrics::radius::TILE))
                                            .bg(accent.tint)
                                            .text_color(accent.on_tint)
                                            .type_style(ui::text::BODY_MEDIUM)
                                            .hover(|style| style.opacity(0.84))
                                            .active(|style| style.opacity(0.72))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.browse_genre(
                                                    id.clone(),
                                                    search_name.clone(),
                                                    cx,
                                                )
                                            }))
                                            .child(div().w_full().min_w_0().truncate().child(name))
                                    }),
                            ),
                        ),
                );
            }
            // The first is the banner above. One row; See all has the rest.
            let (columns, side) = self.shelf_columns(160., window);
            let shelf: Vec<_> = feed.new_releases.iter().skip(1).take(columns).collect();
            if !shelf.is_empty() {
                let handles = nav_handles("explore-releases-nav", shelf.len(), window, cx);
                view = view.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(
                            SectionHeader::new("releases-header", "New releases").action(
                                "See all",
                                cx.listener(|this, _, _, cx| this.open_releases(cx)),
                            ),
                        )
                        .child(super::grid::card_grid().children(
                            shelf.into_iter().enumerate().map(|(index, product)| {
                                let nav = CardNav {
                                    handles: &handles,
                                    index,
                                    direction: NavDirection::Horizontal,
                                };
                                let owned = self.owns(&product.asin);
                                self.release_card("release", product, side, owned, nav, cx)
                            }),
                        )),
                );
            }
            if feed.warning.is_some() {
                view = view.child(Button::new("retry-explore").label("Try again").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.explore_feed = None;
                        this.load_explore(cx);
                        cx.notify();
                    }),
                ));
            }
        } else {
            if self.explore_loading {
                view = view.child(loading_placeholders(
                    "Loading Explore…",
                    super::LoadingLayout::Shelves,
                    cx,
                ));
            } else {
                view = view
                    .child(
                        div()
                            .type_style(ui::text::BODY)
                            .text_color(color)
                            .child("Explore is unavailable right now."),
                    )
                    .child(
                        div().flex().child(
                            Button::new("load-explore")
                                .label("Try again")
                                .on_click(cx.listener(|this, _, _, cx| this.load_explore(cx))),
                        ),
                    );
            }
        }
        view.into_any_element()
    }
}
