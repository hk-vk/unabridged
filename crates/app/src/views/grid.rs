//! Covers in a grid, and the controls above a list of books: view, cover size,
//! order and filter.
use super::menus::PickerOption;
use crate::library_view::{COVER_SIZES, Filter, Sort};
use crate::*;
use gpui_kit::{FocusHandle, Role, Toggled};
use std::rc::Rc;
use ui::components::{AccessibleControlExt as _, NavDirection, nav_handles, window_focus_ring};

/// Between covers in a row.
pub(super) const GAP: f32 = 20.;
/// Between rows.
const ROW_GAP: f32 = 26.;
/// The page's side padding, both sides.
const PAGE_PADDING: f32 = 72.;
/// Above the first row: the page's padding and the controls.
const ABOVE_ROWS: f32 = 84.;
/// A card's title and detail lines, below its cover.
const CARD_TEXT: f32 = 42.;

/// Covers in a row, and the side of each, filling a row `width` wide with covers
/// at least `smallest` wide.
fn columns(width: f32, smallest: f32) -> (usize, f32) {
    let columns = ((width + GAP) / (smallest + GAP)).floor().max(1.);
    let side = ((width - GAP * (columns - 1.)) / columns).floor();
    (columns as usize, side.max(1.))
}

/// Where to scroll so the row at the top stays in view when covers go from one
/// `(columns, side)` to another.
fn keep_place(scrolled: f32, from: (usize, f32), to: (usize, f32)) -> f32 {
    if scrolled <= ABOVE_ROWS {
        return scrolled;
    }
    let height = |side: f32| side + CARD_TEXT + ROW_GAP;
    let row = ((scrolled - ABOVE_ROWS) / height(from.1)).floor() as usize;
    let first = row * from.0;
    ABOVE_ROWS + (first / to.0) as f32 * height(to.1)
}

/// Where a card sits among its neighbours, for the arrow keys.
pub(super) struct CardNav<'a> {
    pub(super) handles: &'a [FocusHandle],
    pub(super) index: usize,
    pub(super) direction: NavDirection,
}

/// Which cards show a play button under the pointer, with the account key to
/// play from.
#[derive(Clone, Copy)]
pub(super) enum PlayButton<'a> {
    InProgress(&'a str),
    Always(&'a str),
}

/// A row of cards that wraps.
pub(super) fn card_grid() -> gpui_kit::Div {
    div().flex().flex_wrap().gap_x(px(GAP)).gap_y(px(ROW_GAP))
}

/// Title and detail styles under a cover `side` wide.
fn card_text(side: f32) -> (ui::TypeStyle, ui::TypeStyle) {
    if side >= COVER_SIZES[2] {
        (ui::text::BODY_MEDIUM, ui::text::CAPTION)
    } else {
        (ui::text::CAPTION_MEDIUM, ui::text::FOOTNOTE)
    }
}

/// One segment of [`segments`].
pub(super) struct Segment {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
    /// Shown instead of the label.
    pub(super) icon: Option<Icon>,
    pub(super) selected: bool,
    pub(super) pick: super::menus::Pick,
}

/// A few choices side by side in one control.
pub(super) fn segments(
    id: &'static str,
    items: Vec<Segment>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> gpui_kit::AnyElement {
    let theme = cx.theme().clone();
    let ring = window_focus_ring(cx);
    let handles = nav_handles(id, items.len(), window, cx);
    div()
        .flex()
        .flex_none()
        .p(px(2.))
        .rounded(px(ui::metrics::radius::CHIP))
        .bg(theme.colors.fill)
        .children(items.into_iter().enumerate().map(|(index, item)| {
            let ink = if item.selected {
                theme.colors.ink
            } else {
                theme.colors.ink_secondary
            };
            let pick = item.pick;
            div()
                .id(item.id)
                .accessible_control(Role::Button, item.label, ring, None, handles.get(index))
                .arrow_nav(handles.clone(), index, NavDirection::Horizontal, false)
                .aria_toggled(if item.selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .cursor_pointer()
                .h(px(26.))
                .px(px(if item.icon.is_some() { 8. } else { 11. }))
                .flex()
                .items_center()
                .rounded(px(ui::metrics::concentric(ui::metrics::radius::CHIP, 2.)))
                .type_style(ui::text::CAPTION_MEDIUM)
                .text_color(ink)
                .when(item.selected, |el| {
                    el.elevation(Elevation::Chip, &theme, window)
                })
                .map(|el| match item.icon {
                    Some(icon) => el
                        .child(ui::icon(icon).size(px(16.)).text_color(ink))
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(item.label).build(window, cx)
                        }),
                    None => el.child(item.label),
                })
                .on_click(cx.listener(move |this, _, _, cx| pick(this, cx)))
        }))
        .into_any_element()
}

impl Shell {
    /// Covers in a row and the side of each, in this window at the chosen size.
    pub(super) fn grid_columns(&self, window: &Window) -> (usize, f32) {
        columns(
            content_width(window),
            COVER_SIZES[self.prefs.library_view.step()],
        )
    }

    /// The same for covers at least `smallest` wide, whatever size is chosen.
    pub(super) fn shelf_columns(&self, smallest: f32, window: &Window) -> (usize, f32) {
        columns(content_width(window), smallest)
    }

    fn set_cover_size(&mut self, step: usize, window: &Window, cx: &mut Context<Self>) {
        if step == self.prefs.library_view.step() {
            return;
        }
        let before = self.grid_columns(window);
        self.prefs.library_view.cover_size = step as u8;
        let after = self.grid_columns(window);
        // Pages with more than one grid have no single row to hold on to.
        if !matches!(self.page, Page::Library | Page::OnThisMac) {
            let scrolled = -f32::from(self.content_scroll().offset().y);
            self.content_scroll()
                .set_offset(point(px(0.), px(-keep_place(scrolled, before, after))));
        }
        self.save_prefs(cx);
        cx.notify();
    }

    /// The cover size slider, between a small and a large cover.
    pub(super) fn cover_size_slider(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let muted = cx.theme().colors.ink_secondary;
        let last = COVER_SIZES.len() - 1;
        let step = self.prefs.library_view.step();
        let shell = cx.weak_entity();
        let cover = |side: f32| {
            div()
                .flex_none()
                .size(px(side))
                .rounded(px(side / 5.))
                .border_1()
                .border_color(muted)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.))
            .child(cover(9.))
            .child(
                div().w(px(92.)).child(
                    Scrubber::new(
                        "cover-size",
                        step as f32 / last as f32,
                        ScrubberColors::window(cx),
                    )
                    .hit_area(24.)
                    .step(1. / last as f32)
                    .aria_label("Cover size")
                    .aria_value(["Small", "Medium", "Large", "Largest"][step])
                    .on_seek(move |fraction, window, cx| {
                        let step = (fraction * last as f32).round() as usize;
                        let _ = shell.update(cx, |this, cx| this.set_cover_size(step, window, cx));
                    }),
                ),
            )
            .child(cover(15.))
            .into_any_element()
    }

    /// Whether this page shows its books as covers.
    pub(super) fn shows_grid(&self) -> bool {
        let view = self.prefs.library_view;
        if self.page == Page::Library {
            !view.home_list
        } else {
            view.grid
        }
    }

    /// Switches this page between list and grid, with the cover size beside it
    /// in a grid.
    pub(super) fn layout_tools(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let grid = self.shows_grid();
        let set_grid = |grid: bool| -> super::menus::Pick {
            Rc::new(move |shell, cx| shell.set_grid(grid, cx))
        };
        let layout = segments(
            "library-layout",
            vec![
                Segment {
                    id: "library-list",
                    label: "List",
                    icon: Some(Icon::List),
                    selected: !grid,
                    pick: set_grid(false),
                },
                Segment {
                    id: "library-grid",
                    label: "Grid",
                    icon: Some(Icon::Grid),
                    selected: grid,
                    pick: set_grid(true),
                },
            ],
            window,
            cx,
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(16.))
            .when(grid, |el| el.child(self.cover_size_slider(cx)))
            .child(layout)
            .into_any_element()
    }

    pub(super) fn set_grid(&mut self, grid: bool, cx: &mut Context<Self>) {
        // Library's switch sits below its hero, so it stays put there.
        if self.page == Page::Library {
            self.prefs.library_view.home_list = !grid;
        } else {
            self.prefs.library_view.grid = grid;
            self.scroll_to_top();
        }
        self.save_prefs(cx);
        cx.notify();
    }

    /// The line above a list of library books: how many, then its controls.
    pub(super) fn library_tools(
        &self,
        count: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        // These two pages keep their own order.
        let sorts = !matches!(self.page, Page::Progress | Page::OnThisMac);
        let filter = self.page == Page::AllBooks;
        let filters = filter.then(|| {
            self.option_picker(
                "library-filter",
                "Show",
                gpui_kit::Anchor::TopRight,
                |shell| {
                    let podcasts = matches!(&shell.account, Account::Ready(library)
                        if library.items.iter().any(library_view::is_podcast));
                    Filter::ALL
                        .into_iter()
                        .filter(|filter| *filter != Filter::Podcasts || podcasts)
                        .map(|filter| PickerOption {
                            label: filter.label().into(),
                            selected: shell.library_filter == filter,
                            pick: Rc::new(move |shell, cx| shell.set_library_filter(filter, cx)),
                        })
                        .collect()
                },
                window,
                cx,
            )
            .into_any_element()
        });
        let sort = sorts.then(|| {
            self.option_picker(
                "library-sort",
                "Sort by",
                gpui_kit::Anchor::TopRight,
                |shell| {
                    Sort::ALL
                        .into_iter()
                        .map(|sort| PickerOption {
                            label: sort.label().into(),
                            selected: shell.prefs.library_view.sort == sort,
                            pick: Rc::new(move |shell, cx| {
                                shell.prefs.library_view.sort = sort;
                                shell.scroll_to_top();
                                shell.save_prefs(cx);
                                cx.notify();
                            }),
                        })
                        .collect()
                },
                window,
                cx,
            )
            .into_any_element()
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .whitespace_nowrap()
                    .type_style(ui::text::BODY)
                    .text_color(cx.theme().colors.ink_secondary)
                    .child(count),
            )
            .children(filters)
            .children(sort)
            .child(self.layout_tools(window, cx))
            .into_any_element()
    }

    pub(super) fn set_library_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.library_filter = filter;
        self.scroll_to_top();
        cx.notify();
    }

    /// Library books as covers.
    pub(super) fn book_grid(
        &self,
        id: &'static str,
        library: &backend::Library,
        items: &[&audible::models::LibraryItem],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let (columns, side) = self.grid_columns(window);
        let handles = nav_handles((id, self.page as usize), items.len(), window, cx);
        card_grid()
            .children(items.iter().enumerate().map(|(index, item)| {
                let nav = CardNav {
                    handles: &handles,
                    index,
                    direction: NavDirection::Grid { columns },
                };
                let play = Some(PlayButton::Always(&library.account_key));
                self.book_card("grid", item, side, play, nav, cx)
            }))
            .into_any_element()
    }

    /// A library book as a cover with its title and progress below.
    pub(super) fn book_card(
        &self,
        id: &'static str,
        item: &audible::models::LibraryItem,
        side: f32,
        play: Option<PlayButton>,
        nav: CardNav,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let ring = window_focus_ring(cx);
        let (name_style, detail_style) = card_text(side);
        let asin = item.asin.clone();
        let open_asin = asin.clone();
        let name = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let author = item.author_names();
        let cover = self.listing_cover(
            &asin,
            side,
            ui::metrics::radius::COVER,
            Elevation::CoverShelf,
            cx,
        );
        let percent = book_progress(item).unwrap_or(0.);
        let in_progress = percent > 0. && !book_finished(item);
        let remaining = item
            .listening_status
            .as_ref()
            .and_then(|status| status.time_remaining_seconds)
            .filter(|_| in_progress)
            .map(|seconds| self.listening_left(seconds));
        let detail_text = match remaining {
            Some(left) if left < std::time::Duration::from_secs(15 * 60) => {
                format!("Almost done, {}", model::format::time_left(left))
            }
            Some(left) => {
                format!("{percent:.0}%, {}", model::format::time_left(left))
            }
            None if book_finished(item) => "Finished".to_string(),
            None => author.clone(),
        };
        // "38% · 5 hr 10 min left"; the last quarter hour reads
        // "Almost done" in the accent colour.
        let detail = match remaining {
            Some(left) if left < std::time::Duration::from_secs(15 * 60) => div()
                .flex()
                .gap(px(4.))
                .child(
                    div()
                        .text_color(theme.accent.text)
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child("Almost done"),
                )
                .child(format!("· {}", model::format::time_left(left))),
            Some(left) => div().child(format!(
                "{percent:.0}% · {}",
                model::format::time_left(left)
            )),
            None if book_finished(item) => div()
                .text_color(theme.accent.text)
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .child("Finished"),
            None => div().child(author),
        };
        let is_your_file = self.says_your_file(&asin);
        let mut a11y_parts = vec![name.clone()];
        if !detail_text.is_empty() {
            a11y_parts.push(detail_text);
        }
        let card_a11y_label = a11y_parts.join(", ");
        let group: gpui_kit::SharedString = format!("{id}-card-{asin}").into();
        let key = match play {
            Some(PlayButton::Always(key)) => Some(key),
            Some(PlayButton::InProgress(key)) => in_progress.then_some(key),
            None => None,
        };
        let resume = key.map(|key| {
            let key = key.to_string();
            let asin = asin.clone();
            let title = name.clone();
            let play_label = format!("Play {name}");
            // Sibling of the open-book button so VoiceOver can
            // reach both controls without nested AXButton roles.
            div()
                .id(format!("{id}-play-{asin}"))
                .absolute()
                .right(px(8.))
                .top(px(side - 20. - 34.))
                .size(px(34.))
                .rounded_full()
                .bg(gpui_kit::white().opacity(0.94))
                .shadow_md()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.)
                .group_hover(group.clone(), |style| style.opacity(1.))
                .accessible_control(Role::Button, play_label, ring, None, None)
                .focus_visible(move |style| {
                    ui::components::apply_focus_ring(style.opacity(1.), ring, None)
                })
                .cursor_pointer()
                .child(
                    ui::icon(Icon::Play)
                        .size(px(14.))
                        .text_color(gpui_kit::black().opacity(0.85)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.resume_book(key.clone(), asin.clone(), title.clone(), cx);
                }))
        });
        // Your own file, marked where a line of text would be cut
        // off. Sibling of the book button so VoiceOver reads the
        // folder badge directly as "Your file".
        let your_file = is_your_file.then(|| {
            div()
                .id(format!("{id}-your-file-{asin}"))
                .role(Role::Label)
                .aria_label(super::YOUR_FILE)
                .absolute()
                .left(px(8.))
                .top(px(side - if in_progress { 20. } else { 8. } - 24.))
                .size(px(24.))
                .rounded_full()
                .bg(gpui_kit::black().opacity(0.55))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    ui::icon(Icon::Folder)
                        .size(px(13.))
                        .text_color(gpui_kit::white()),
                )
                .tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(super::YOUR_FILE).build(window, cx)
                })
        });
        let card = div()
            .id(format!("{id}-{asin}"))
            .rounded(px(ui::metrics::radius::COVER))
            .accessible_control(
                Role::Button,
                card_a11y_label,
                ring,
                None,
                nav.handles.get(nav.index),
            )
            .arrow_nav(nav.handles.to_vec(), nav.index, nav.direction, false);
        let open_button =
            views::book_menu::on_right_click(card, asin.clone(), cx)
                .w(px(side))
                .cursor_pointer()
                .hover(|style| style.opacity(0.86))
                .active(|style| style.opacity(0.72))
                .on_click(cx.listener(move |this, _, _, cx| this.open_book(open_asin.clone(), cx)))
                .flex()
                .flex_col()
                .child(
                    div()
                        .relative()
                        .child(cover)
                        // Progress on the cover itself: a white bar on
                        // a dark strip reads on any cover colour.
                        .when(in_progress, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .left(px(8.))
                                    .right(px(8.))
                                    .bottom(px(8.))
                                    .h(px(4.))
                                    .rounded_full()
                                    .bg(gpui_kit::black().opacity(0.45))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui_kit::relative(
                                                (percent / 100.).clamp(0., 1.) as f32
                                            ))
                                            .rounded_full()
                                            .bg(gpui_kit::white()),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .mt(px(10.))
                        .truncate()
                        .type_style(name_style)
                        .child(name),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .truncate()
                        .type_style(detail_style.tabular())
                        .text_color(theme.colors.ink_secondary)
                        .child(detail),
                );
        div()
            .relative()
            .group(group)
            .w(px(side))
            .flex_none()
            .child(open_button)
            .children(your_file)
            .children(resume)
            .into_any_element()
    }

    /// A store book as a cover with its title, author and length below.
    pub(super) fn release_card(
        &self,
        id: &'static str,
        product: &audible::models::Product,
        side: f32,
        owned: bool,
        nav: CardNav,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let (name_style, detail_style) = card_text(side);
        let title = product.title.clone().unwrap_or_else(|| "Untitled".into());
        let credit = if owned {
            "In your library".to_string()
        } else {
            product.author_names()
        };
        let length = product.runtime_length_min.map(super::length_label);
        let label: Vec<String> = [Some(title.clone()), Some(credit.clone()), length.clone()]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect();
        let line = || {
            div()
                .mt(px(2.))
                .truncate()
                .type_style(detail_style)
                .text_color(theme.colors.ink_secondary)
        };
        let opened = product.clone();
        div()
            .id(format!("{id}-{}", product.asin))
            .rounded(px(ui::metrics::radius::COVER))
            .accessible_control(
                Role::Button,
                label.join(", "),
                window_focus_ring(cx),
                None,
                nav.handles.get(nav.index),
            )
            .arrow_nav(nav.handles.to_vec(), nav.index, nav.direction, false)
            .w(px(side))
            .flex_none()
            .cursor_pointer()
            .hover(|style| style.opacity(0.86))
            .active(|style| style.opacity(0.72))
            .on_click(cx.listener(move |this, _, _, cx| this.open_catalog_book(opened.clone(), cx)))
            .flex()
            .flex_col()
            .child(self.listing_cover(
                &product.asin,
                side,
                ui::metrics::radius::COVER,
                Elevation::CoverShelf,
                cx,
            ))
            .child(
                div()
                    .mt(px(10.))
                    .truncate()
                    .type_style(name_style)
                    .child(title),
            )
            .child(
                line()
                    .when(owned, |el| {
                        el.text_color(theme.accent.text)
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                    })
                    .child(credit),
            )
            .children(length.map(|length| line().child(length)))
            .into_any_element()
    }
}

/// The width a page's content has beside the sidebar.
fn content_width(window: &Window) -> f32 {
    // Linux windows draw their own shadow inside the window's bounds.
    let shadow = window.client_inset().map_or(0., f32::from) * 2.;
    f32::from(window.viewport_size().width) - shadow - ui::metrics::size::SIDEBAR - PAGE_PADDING
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_fill_the_row_at_every_width() {
        for width in (300..2400).map(|w| w as f32) {
            for smallest in COVER_SIZES {
                let (columns, side) = columns(width, smallest);
                let used = side * columns as f32 + GAP * (columns - 1) as f32;
                assert!(side >= smallest, "{width} {smallest}: {side}");
                assert!(
                    used <= width && width - used < columns as f32,
                    "{width} {smallest}"
                );
            }
        }
    }

    #[test]
    fn changing_size_keeps_the_top_row_in_view() {
        let (small, large) = ((8, 100.), (4, 230.));
        assert_eq!(keep_place(30., small, large), 30.);
        // Row 5 of 8 covers starts at book 40, which is row 10 of 4.
        let scrolled = ABOVE_ROWS + 5. * (100. + CARD_TEXT + ROW_GAP) + 3.;
        let expected = ABOVE_ROWS + 10. * (230. + CARD_TEXT + ROW_GAP);
        assert_eq!(keep_place(scrolled, small, large), expected);
    }
}
