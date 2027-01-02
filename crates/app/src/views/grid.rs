//! Covers in a grid, and the controls above a list of books: view, cover size,
//! order and filter.
use super::menus::PickerOption;
use crate::library_view::{COVER_SIDES, Filter, Sort};
use crate::*;
use gpui_kit::{FocusHandle, Role, Toggled};
use std::rc::Rc;
use ui::components::{
    AccessibleControlExt as _, NavDirection, Scrubber, ScrubberColors, nav_handles,
    window_focus_ring,
};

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

/// Between a cover and its title.
const ABOVE_NAME: f32 = 10.;
/// Between a card's title and its detail line.
const ABOVE_DETAIL: f32 = 2.;

/// Covers in a row, and the side of each, filling a row `width` wide with covers
/// at least `smallest` wide. Each side is whole pixels at the display's `scale`,
/// since layout rounds covers one by one and a row that rounds up would wrap.
fn columns(width: f32, smallest: f32, scale: f32) -> (usize, f32) {
    let columns = ((width + GAP) / (smallest + GAP)).floor().max(1.);
    let side = ((width - GAP * (columns - 1.)) / columns).floor();
    (columns as usize, ((side * scale).floor() / scale).max(1.))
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
    pub(super) handles: &'a Rc<[FocusHandle]>,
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
    if side >= 180. {
        (ui::text::BODY_MEDIUM, ui::text::CAPTION)
    } else {
        (ui::text::CAPTION_MEDIUM, ui::text::FOOTNOTE)
    }
}

/// A cover `side` wide with its two lines of text, as [`Shell::book_card`] lays
/// them out: a long list has to know before building one.
fn card_height(side: f32, window: &Window) -> gpui_kit::Pixels {
    let (name, detail) = card_text(side);
    let line = |style: ui::TypeStyle| window.pixel_snap(px(style.size * style.leading));
    // Layout rounds each length to whole pixels at the display's scale.
    let gap = |length: f32| window.pixel_snap(px(length));
    px(side) + gap(ABOVE_NAME) + line(name) + gap(ABOVE_DETAIL) + line(detail)
}

/// One segment of [`segments`].
pub(super) struct Segment {
    pub(super) id: &'static str,
    pub(super) label: &'static str,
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
                .h(px(ui::metrics::size::TOOLBAR_BUTTON - 4.))
                .px(px(11.))
                .flex()
                .items_center()
                .rounded(px(ui::metrics::concentric(ui::metrics::radius::CHIP, 2.)))
                .type_style(ui::text::CAPTION_MEDIUM)
                .text_color(ink)
                .when(item.selected, |el| {
                    el.elevation(Elevation::Chip, &theme, window)
                })
                .child(item.label)
                .on_click(cx.listener(move |this, _, _, cx| pick(this, cx)))
        }))
        .into_any_element()
}

impl Shell {
    /// Covers in a row and the side of each, in this window at the chosen size.
    pub(super) fn grid_columns(&self, window: &Window) -> (usize, f32) {
        self.shelf_columns(self.prefs.library_view.side(), window)
    }

    /// The same for covers at least `smallest` wide, whatever size is chosen.
    pub(super) fn shelf_columns(&self, smallest: f32, window: &Window) -> (usize, f32) {
        columns(content_width(window), smallest, window.scale_factor())
    }

    /// Covers at least `side` wide.
    pub(super) fn set_cover_side(&mut self, side: f32, window: &Window, cx: &mut Context<Self>) {
        let side = (side.round() as u16).clamp(*COVER_SIDES.start(), *COVER_SIDES.end());
        if side == self.prefs.library_view.cover_side {
            return;
        }
        let before = self.grid_columns(window);
        self.prefs.library_view.cover_side = side;
        let after = self.grid_columns(window);
        // Pages with more than one grid have no single row to hold on to.
        if before.0 != after.0 && !matches!(self.page, Page::Library | Page::OnThisMac) {
            let scrolled = -ui::scale::design(self.content_scroll().offset().y);
            self.content_scroll()
                .set_offset(point(px(0.), px(-keep_place(scrolled, before, after))));
        }
        cx.notify();
        // Saved once a drag settles.
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(300))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.prefs.library_view.cover_side == side {
                    this.save_prefs(cx);
                }
            });
        })
        .detach();
    }

    /// One cover fewer in each row, or one more.
    fn step_cover_side(&mut self, larger: bool, window: &Window, cx: &mut Context<Self>) {
        let columns = self.grid_columns(window).0;
        let columns = if larger {
            columns.saturating_sub(1).max(1)
        } else {
            columns + 1
        };
        let side = (content_width(window) + GAP) / columns as f32 - GAP;
        self.set_cover_side(side.floor(), window, cx);
    }

    /// Whether this page shows its books as covers.
    pub(super) fn shows_grid(&self) -> bool {
        let view = self.prefs.library_view;
        match self.page {
            Page::NewReleases => true,
            Page::Library => !view.home_list,
            _ => view.grid,
        }
    }

    /// The window bar's View menu, in the same place on every page of books: list
    /// or grid, and how large the covers are. New releases is always a grid.
    pub(super) fn view_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !matches!(&self.account, Account::Ready(library) if !library.items.is_empty())
            || !matches!(
                self.page,
                Page::NewReleases
                    | Page::Library
                    | Page::AllBooks
                    | Page::Progress
                    | Page::OnThisMac
                    | Page::Finished
                    | Page::Search
                    | Page::AuthorBooks
                    | Page::SeriesBooks
            )
        {
            return None;
        }
        let theme = cx.theme().clone();
        let grid = self.shows_grid();
        let label = if grid { "View, grid" } else { "View, list" };
        let hover = theme.colors.fill;
        let glyph = |icon, side: f32, ink| ui::icon(icon).size(px(side)).text_color(ink);
        // Outlined like the search field beside it.
        let trigger = div()
            .id("view-menu-button")
            .h(px(ui::metrics::size::SEARCH_HEIGHT))
            .pl(px(8.))
            .pr(px(5.))
            .flex()
            .items_center()
            .gap(px(1.))
            .rounded(px(ui::metrics::radius::FIELD))
            .elevation(Elevation::Field, &theme, window)
            .hover(move |style| style.bg(hover))
            .child(glyph(
                if grid { Icon::Grid } else { Icon::List },
                16.,
                theme.colors.ink,
            ))
            .child(glyph(Icon::ChevronDown, 10., theme.colors.ink_secondary))
            .tooltip(|window, cx| {
                gpui_kit::component::tooltip::Tooltip::new("View and cover size").build(window, cx)
            });
        Some(
            super::menus::panel("view-menu", 220., trigger, label, view_panel, window, cx)
                .into_any_element(),
        )
    }

    pub(super) fn set_grid(&mut self, grid: bool, cx: &mut Context<Self>) {
        if self.page == Page::Library {
            self.prefs.library_view.home_list = !grid;
        } else {
            self.prefs.library_view.grid = grid;
        }
        self.scroll_to_top();
        self.save_prefs(cx);
        cx.notify();
    }

    /// The line above a list of library books: how many, then its filter
    /// and order.
    pub(super) fn library_tools(
        &self,
        count: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        // In progress keeps its own order.
        let sorts = self.page != Page::Progress;
        let filter = self.page == Page::AllBooks;
        let filters = filter.then(|| {
            self.option_picker(
                "library-filter",
                "Show",
                gpui_kit::Anchor::TopRight,
                |shell| {
                    let podcasts = matches!(&shell.account, Account::Ready(library)
                        if library.items.iter().any(|item| shell.prefs.source_filter.keeps(item) && library_view::is_podcast(item)));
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
            .into_any_element()
    }

    pub(super) fn set_library_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.library_filter = filter;
        self.scroll_to_top();
        cx.notify();
    }

    /// Library books (and in-progress podcast episodes) as covers.
    pub(super) fn book_grid(
        &self,
        id: &'static str,
        _library: &backend::Library,
        items: &[&audible::models::LibraryItem],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let (columns, side) = self.grid_columns(window);
        let handles = nav_handles((id, self.page as usize), items.len(), window, cx);
        let asins: std::rc::Rc<[audible::Asin]> =
            items.iter().map(|item| item.asin.clone()).collect();
        let rows = super::long_list::Rows {
            count: asins.len().div_ceil(columns),
            height: card_height(side, window),
            gap: window.pixel_snap(px(ROW_GAP)),
        };
        self.long_list(
            id,
            rows,
            columns,
            handles.clone(),
            cx,
            move |shell, library, row, cx| {
                let first = row * columns;
                let end = (first + columns).min(asins.len());
                card_grid()
                    .children((first..end).filter_map(|index| {
                        let item = library.find(&asins[index])?;
                        let nav = CardNav {
                            handles: &handles,
                            index,
                            direction: NavDirection::Grid { columns },
                        };
                        let play = Some(PlayButton::Always(&library.account_key));
                        Some(shell.book_card("grid", item, side, play, nav, cx))
                    }))
                    .into_any_element()
            },
        )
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
        let is_abs_badge = self.says_audiobookshelf(&asin);
        let is_audible_badge = self.says_audible(&asin);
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
        // Source badge (Audible, Audiobookshelf, or Your file) on the cover corner
        // when viewing All books across multiple sources; hidden in single-source views.
        let source_badge = if is_abs_badge {
            Some((Icon::Audiobookshelf, "Audiobookshelf"))
        } else if is_your_file {
            Some((Icon::Folder, super::YOUR_FILE))
        } else if is_audible_badge {
            Some((Icon::Headphones, "Audible"))
        } else {
            None
        };
        let your_file = source_badge.map(|(badge_icon, badge_label)| {
            div()
                .id(format!("{id}-your-file-{asin}"))
                .role(Role::Label)
                .aria_label(badge_label)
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
                    ui::icon(badge_icon)
                        .size(px(13.))
                        .text_color(gpui_kit::white()),
                )
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(badge_label).build(window, cx)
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
            .arrow_nav(nav.handles.clone(), nav.index, nav.direction, false);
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
                        .mt(px(ABOVE_NAME))
                        .truncate()
                        .type_style(name_style)
                        .child(name),
                )
                .child(
                    div()
                        .mt(px(ABOVE_DETAIL))
                        .truncate()
                        .type_style(detail_style.tabular())
                        .text_color(theme.colors.ink_secondary)
                        .child(detail),
                );
        div()
            .debug_selector(|| format!("{id}-{}", item.asin))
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
            .arrow_nav(nav.handles.clone(), nav.index, nav.direction, false)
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

/// What the View menu shows: List and Grid, then the cover sizes. Choices apply
/// at once and leave it open, so sizes can be compared.
fn view_panel(
    entity: &gpui_kit::Entity<Shell>,
    colors: super::menus::PickerColors,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> gpui_kit::Div {
    let shell = entity.read(cx);
    let grid = shell.shows_grid();
    let layouts = shell.page != Page::NewReleases;
    let side = shell.prefs.library_view.side();
    let across = shell.grid_columns(window).0;
    let accent = cx.theme().accent.text;
    let layout_handles = nav_handles("view-layouts", 2, window, cx);
    let slider_colors = ScrubberColors {
        track: colors.hairline,
        fill: cx.theme().accent.fill,
        knob: gpui_kit::white(),
        knob_shadow: true,
        ..ScrubberColors::window(cx)
    };
    let choice = |id: (&'static str, usize), label, selected, handle: &FocusHandle| {
        div()
            .id(id)
            .accessible_control(
                Role::MenuItemRadio,
                label,
                colors.focus_ring,
                None,
                Some(handle),
            )
            .aria_toggled(if selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .flex()
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .hover(move |style| style.bg(colors.selected))
    };
    let layout_rows = layouts.then(|| {
        let rows = [("List", Icon::List), ("Grid", Icon::Grid)];
        div()
            .flex()
            .flex_col()
            .children(rows.into_iter().enumerate().map(|(index, (label, icon))| {
                let as_grid = index == 1;
                let selected = as_grid == grid;
                let entity = entity.clone();
                choice(
                    ("view-layout", index),
                    label,
                    selected,
                    &layout_handles[index],
                )
                .h(px(32.))
                .px(px(8.))
                .gap(px(10.))
                .child(ui::icon(icon).size(px(16.)).text_color(colors.muted))
                .child(
                    div()
                        .flex_1()
                        .type_style(ui::text::BODY)
                        .text_color(colors.ink)
                        .child(label),
                )
                .when(selected, |el| {
                    el.child(ui::icon(Icon::Tick).size(px(15.)).text_color(accent))
                })
                .on_click(move |_, _, cx| {
                    entity.update(cx, |shell, cx| shell.set_grid(as_grid, cx))
                })
            }))
    });
    let smallest = f32::from(*COVER_SIDES.start());
    let range = f32::from(*COVER_SIDES.end()) - smallest;
    let slid = entity.clone();
    let reset = entity.clone();
    let usual = crate::library_view::LibraryView::default().side();
    // A small and a large cover at the slider's ends, to click instead.
    let size_button = |id: &'static str, label: &'static str, cover: f32, larger: bool| {
        let entity = entity.clone();
        div()
            .id(id)
            .accessible_control(Role::Button, label, colors.focus_ring, None, None)
            .size(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .cursor_pointer()
            .hover(move |style| style.bg(colors.selected))
            .child(
                div()
                    .size(px(cover))
                    .rounded(px(cover / 5.))
                    .bg(colors.muted),
            )
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(label).build(window, cx)
            })
            .on_click(move |_, window, cx| {
                entity.update(cx, |shell, cx| shell.step_cover_side(larger, window, cx))
            })
    };
    let sizes = grid.then(|| {
        div()
            .flex()
            .flex_col()
            .when(layouts, |el| {
                el.child(div().h(px(1.)).mx(px(8.)).my(px(6.)).bg(colors.hairline))
            })
            .child(
                div()
                    .pl(px(8.))
                    .pr(px(2.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .type_style(ui::text::FOOTNOTE)
                    .text_color(colors.muted)
                    .child("Cover size")
                    .child(
                        div()
                            .id("reset-cover-size")
                            .accessible_control(
                                Role::Button,
                                "Reset cover size",
                                colors.focus_ring,
                                None,
                                None,
                            )
                            .size(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            // Dimmed rather than gone at the usual size, so
                            // keyboard focus stays in the menu.
                            .map(|el| {
                                if side == usual {
                                    el.opacity(0.45)
                                } else {
                                    el.cursor_pointer()
                                        .hover(move |style| style.bg(colors.selected))
                                }
                            })
                            .child(ui::icon(Icon::Reset).size(px(14.)).text_color(
                                if side == usual {
                                    colors.muted
                                } else {
                                    colors.ink
                                },
                            ))
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new("Reset cover size")
                                    .build(window, cx)
                            })
                            .on_click(move |_, window, cx| {
                                reset
                                    .update(cx, |shell, cx| shell.set_cover_side(usual, window, cx))
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    // Clear of the knob, which hangs past the slider's ends.
                    .gap(px(8.))
                    .child(size_button("smaller-covers", "Smaller covers", 9., false))
                    .child(
                        div().flex_1().child(
                            Scrubber::new("cover-size", (side - smallest) / range, slider_colors)
                                .thickness(4., 16.)
                                .hit_area(36.)
                                .step(0.1)
                                .aria_label("Cover size")
                                .aria_value(format!("{across} in a row"))
                                .on_seek(move |fraction, window, cx| {
                                    slid.update(cx, |shell, cx| {
                                        shell.set_cover_side(
                                            smallest + fraction * range,
                                            window,
                                            cx,
                                        )
                                    })
                                }),
                        ),
                    )
                    .child(size_button("larger-covers", "Larger covers", 16., true)),
            )
    });
    // Up and Down choose between List and Grid. Tab goes
    // on to the slider.
    div()
        .flex()
        .flex_col()
        .on_key_down(move |event, window, cx| {
            let target = match event.keystroke.key.as_str() {
                "down" => 1,
                "up" => 0,
                _ => return,
            };
            if !layouts || event.keystroke.modifiers.number_of_modifiers() != 0 {
                return;
            }
            cx.stop_propagation();
            layout_handles[target].focus(window, cx);
        })
        .children(layout_rows)
        .children(sizes)
}

/// The width a page's content has beside the sidebar.
fn content_width(window: &Window) -> f32 {
    // Linux windows draw their own shadow inside the window's bounds.
    let shadow = window.client_inset().map_or(0., f32::from) * 2.;
    ui::scale::design(window.viewport_size().width - gpui_kit::px(shadow))
        - ui::metrics::size::SIDEBAR
        - PAGE_PADDING
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_fill_the_row_at_every_width() {
        for width in (300..2400).map(|w| w as f32) {
            for smallest in [96., 144., 180., 240.] {
                let (columns, side) = columns(width, smallest, 2.);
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
