//! Explore: Audible's picks, new and popular books, genres and catalog search
//! results.
use super::grid::{CardNav, GAP};
use super::placeholder;
use crate::*;
use audible::api::home::Pick;
use gpui_kit::{Role, Toggled};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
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
            if let Some(pick) = self.explore_pick() {
                view = view.child(self.explore_banner(pick, &feed.picks, window, cx));
            }
            let mut shelves = feed.shelves.iter().zip(&self.explore_shelves);
            let new_releases = (feed.shelves.first())
                .filter(|shelf| shelf.title == backend::NEW_RELEASES)
                .and_then(|_| shelves.next());
            if let Some((shelf, scroll)) = new_releases {
                view = view.child(self.explore_shelf(shelf, scroll, window, cx));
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
            for (shelf, scroll) in shelves {
                view = view.child(self.explore_shelf(shelf, scroll, window, cx));
            }
            if feed.warning.is_some() {
                view = view.child(Button::new("retry-explore").label("Try again").on_click(
                    cx.listener(|this, _, _, cx| {
                        this.explore_feed = None;
                        this.explore_fetched = None;
                        this.load_explore(cx);
                        cx.notify();
                    }),
                ));
            }
        } else {
            if self.explore_loading {
                view = view.child(self.explore_placeholder(window, cx));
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

    /// The page's shape while it loads, so nothing moves when it arrives.
    fn explore_placeholder(&self, window: &Window, cx: &Context<Self>) -> gpui_kit::AnyElement {
        let (columns, side) = self.shelf_columns(160., window);
        let shelf = || {
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(
                    div()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .child(placeholder(132., 18., cx)),
                )
                .child(div().flex().gap(px(GAP)).children((0..columns).map(|i| {
                    div()
                        .flex()
                        .flex_col()
                        .child(placeholder(side, side, cx))
                        .child(placeholder(side * [0.8, 0.6, 0.9][i % 3], 11., cx).mt(px(12.)))
                        .child(placeholder(side * 0.5, 9., cx).mt(px(7.)))
                        .child(placeholder(side * 0.35, 9., cx).mt(px(7.)))
                })))
        };
        let page = div()
            .flex()
            .flex_col()
            .gap(px(36.))
            .child(
                placeholder(0., BANNER_TEXT + 56., cx)
                    .w_full()
                    .rounded(px(ui::metrics::radius::FLOATING)),
            )
            .child(shelf())
            .child(shelf());
        div()
            .id("explore-loading")
            .role(Role::Status)
            .aria_label("Loading Explore")
            .child(super::pulse(page, cx))
            .into_any_element()
    }

    /// The book the banner shows.
    pub(crate) fn explore_pick(&self) -> Option<&Pick> {
        self.explore_feed.as_ref()?.picks.get(self.explore_picked)
    }

    fn explore_banner(
        &self,
        pick: &Pick,
        picks: &[Pick],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let item = &pick.product;
        let product = item.clone();
        let palette = self.palettes.get(&item.asin).copied().unwrap_or_default();
        let image = self.listing_cover(
            &item.asin,
            168.,
            ui::metrics::radius::COVER_LARGE,
            Elevation::CoverOnField,
            cx,
        );
        let several = picks.len() > 1;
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
                    // Room for a two-line title, so the covers stay under the
                    // pointer while going through the picks.
                    .when(several, |column| {
                        column.min_h(px(BANNER_TEXT)).justify_between()
                    })
                    .child(
                        div()
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(palette.on_field_muted)
                                    .child(pick.reason.clone()),
                            )
                            .child(
                                div()
                                    .mt(px(6.))
                                    .pb(px(6.))
                                    .type_style(ui::text::BOOK_BANNER)
                                    .text_color(palette.on_field)
                                    .line_clamp(2)
                                    .text_ellipsis()
                                    .child(item.title.clone().unwrap_or_else(|| "Untitled".into())),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .type_style(ui::text::CALLOUT)
                                    .text_color(palette.on_field_muted)
                                    .child(item.author_names()),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(20.))
                            .flex()
                            .flex_wrap()
                            .items_end()
                            .justify_between()
                            .gap(px(16.))
                            .child(
                                Button::new("featured-book")
                                    .label("View book")
                                    .variant(ButtonVariant::Light(palette))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_catalog_book(product.clone(), cx)
                                    })),
                            )
                            .when(several, |row| {
                                row.child(self.explore_picks(picks, palette, window, cx))
                            }),
                    ),
            )
            .into_any_element()
    }

    /// A small cover for each pick; choosing one puts it in the banner.
    fn explore_picks(
        &self,
        picks: &[Pick],
        palette: ui::theme::BookPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let handles = nav_handles("explore-picks-nav", picks.len(), window, cx);
        div()
            .flex()
            .gap(px(6.))
            .children(picks.iter().enumerate().map(|(index, pick)| {
                let chosen = index == self.explore_picked;
                let title = pick.product.title.as_deref().unwrap_or("Untitled");
                div()
                    .id(("explore-pick", index))
                    .accessible_control(
                        Role::Button,
                        format!("{title}, {}", pick.reason),
                        palette.on_field,
                        None,
                        handles.get(index),
                    )
                    .aria_toggled(if chosen {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .arrow_nav(handles.clone(), index, NavDirection::Horizontal, false)
                    .cursor_pointer()
                    .p(px(2.))
                    .rounded(px(ui::metrics::radius::COVER + 4.))
                    .border_2()
                    .border_color(if chosen {
                        palette.on_field
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .when(!chosen, |cover| {
                        cover.opacity(0.62).hover(|style| style.opacity(0.9))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.explore_picked = index;
                        cx.notify();
                    }))
                    .child(self.listing_cover(
                        &pick.product.asin,
                        44.,
                        ui::metrics::radius::COVER,
                        Elevation::CoverThumb,
                        cx,
                    ))
            }))
    }

    /// A row of covers that scrolls sideways, with arrows to go a screenful at
    /// a time.
    fn explore_shelf(
        &self,
        shelf: &backend::Shelf,
        scroll: &ShelfScroll,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let title = shelf.title;
        let (columns, side) = self.shelf_columns(160., window);
        let row = Row {
            step: side + GAP,
            columns,
            count: shelf.books.len(),
        };
        if scroll.advance(&row) {
            window.request_animation_frame();
        }
        let handles = nav_handles(format!("{title}-nav"), row.count, window, cx);
        // Moving through the row with the keyboard brings each book into view.
        let focused = handles.iter().position(|handle| handle.is_focused(window));
        if scroll.focused.replace(focused) != focused
            && let Some(index) = focused
        {
            scroll.show(&row, index);
        }
        let shown = scroll.shown(&row);
        let arrow = |icon: Icon, name: &str, to: usize| {
            let usable = to != shown;
            let scroll = scroll.clone();
            IconButton::new(format!("{title}-{name}"), icon, 16.)
                .hit_area(28.)
                .aria_label(format!("{name}, {title}"))
                .map(|button| {
                    if usable {
                        button
                            .hover_fill(cx.theme().colors.fill)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                scroll.go(&row, to, cx.reduce_motion());
                                cx.notify();
                            }))
                    } else {
                        button.color(cx.theme().colors.ink_secondary.opacity(0.3))
                    }
                })
        };
        let arrows = (row.last() > 0).then(|| {
            div()
                .flex()
                .gap(px(2.))
                .child(arrow(
                    Icon::ArrowLeft,
                    "Back",
                    shown.saturating_sub(columns),
                ))
                .child(arrow(
                    Icon::ChevronRight,
                    "More",
                    (shown + columns).min(row.last()),
                ))
        });
        let mut header = SectionHeader::new(format!("{title}-header"), title);
        if title == backend::NEW_RELEASES {
            header = header.action(
                "See all",
                cx.listener(|this, _, _, cx| this.open_releases(cx)),
            );
        }
        if let Some(arrows) = arrows {
            header = header.trailing(arrows);
        }
        let hand = scroll.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(header)
            .child(
                div()
                    .id(format!("{title}-row"))
                    // Room inside the clipped area for shadows and focus rings.
                    .mx(px(-EDGE))
                    .px(px(EDGE))
                    .mt(px(-EDGE))
                    .pt(px(EDGE))
                    .mb(px(-SHADOW))
                    .pb(px(SHADOW))
                    .flex()
                    .gap(px(GAP))
                    .overflow_x_scroll()
                    // The wheel still scrolls the page when it's over a row.
                    .restrict_scroll_to_axis()
                    .track_scroll(&scroll.handle)
                    .on_scroll(move |_, _, _| hand.glide.set(None))
                    .children(shelf.books.iter().enumerate().map(|(index, product)| {
                        let nav = CardNav {
                            handles: &handles,
                            index,
                            direction: NavDirection::Horizontal,
                        };
                        let owned = self.owns(&product.asin);
                        self.release_card("explore", product, side, owned, nav, cx)
                    })),
            )
            .into_any_element()
    }
}

/// The banner's text and controls with a two-line title.
const BANNER_TEXT: f32 = 184.;
/// Around a row's covers, inside what it clips: less than the gap between two,
/// so the next one doesn't show.
const EDGE: f32 = 6.;
/// Below them, where their shadows fall.
const SHADOW: f32 = 14.;
/// How long the arrows take to bring in the next covers.
const GLIDE: Duration = Duration::from_millis(420);

/// The covers of a scrolling row, `step` apart, `columns` at a time.
#[derive(Clone, Copy)]
struct Row {
    step: f32,
    columns: usize,
    count: usize,
}

impl Row {
    /// The furthest book that can be first in view.
    fn last(&self) -> usize {
        self.count.saturating_sub(self.columns)
    }
}

/// Where one of Explore's rows is scrolled to, and where it's heading.
#[derive(Clone, Default)]
pub(crate) struct ShelfScroll {
    handle: gpui_kit::ScrollHandle,
    glide: Rc<Cell<Option<Glide>>>,
    focused: Rc<Cell<Option<usize>>>,
}

#[derive(Clone, Copy)]
struct Glide {
    from: f32,
    to: usize,
    started: Instant,
}

impl ShelfScroll {
    pub(crate) fn at(&self) -> f32 {
        -ui::scale::design(self.handle.offset().x)
    }

    fn set(&self, x: f32) {
        self.handle.set_offset(point(px(-x), px(0.)));
    }

    /// The book first in view, or about to be.
    fn shown(&self, row: &Row) -> usize {
        match self.glide.get() {
            Some(glide) => glide.to.min(row.last()),
            None => ((self.at() / row.step).round().max(0.) as usize).min(row.last()),
        }
    }

    fn go(&self, row: &Row, to: usize, at_once: bool) {
        if at_once {
            self.glide.set(None);
            self.set(to as f32 * row.step);
        } else {
            self.glide.set(Some(Glide {
                from: self.at(),
                to,
                started: Instant::now(),
            }));
        }
    }

    /// Brings a book into view, moving no further than it has to.
    fn show(&self, row: &Row, index: usize) {
        let shown = self.shown(row);
        let to = shown.clamp((index + 1).saturating_sub(row.columns), index);
        if to != shown {
            self.go(row, to, true);
        }
    }

    /// Moves a glide on; true while it needs another frame.
    fn advance(&self, row: &Row) -> bool {
        let Some(glide) = self.glide.get() else {
            return false;
        };
        let elapsed = glide.started.elapsed().as_secs_f32() / GLIDE.as_secs_f32();
        let to = glide.to.min(row.last()) as f32 * row.step;
        self.set(glide.from + (to - glide.from) * playback::ease_sheet(elapsed));
        if elapsed >= 1. {
            self.glide.set(None);
        }
        elapsed < 1.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: Row = Row {
        step: 200.,
        columns: 5,
        count: 12,
    };

    #[test]
    fn a_row_stops_at_its_last_full_screen() {
        let scroll = ShelfScroll::default();
        assert_eq!(scroll.shown(&ROW), 0);
        scroll.go(&ROW, 5, true);
        assert_eq!((scroll.at(), scroll.shown(&ROW)), (1000., 5));
        // Wider window, fewer to scroll through.
        let wider = Row { columns: 9, ..ROW };
        assert_eq!(scroll.shown(&wider), 3);
        let short = Row { count: 3, ..ROW };
        assert_eq!(short.last(), 0);
    }

    #[test]
    fn a_focused_book_comes_into_view_and_no_further() {
        let scroll = ShelfScroll::default();
        for (index, first) in [(4, 0), (5, 1), (11, 7), (8, 7), (6, 6), (0, 0)] {
            scroll.show(&ROW, index);
            assert_eq!(scroll.shown(&ROW), first, "book {index}");
        }
    }
}
