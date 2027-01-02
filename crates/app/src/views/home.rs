//! Library home and In progress: hero, shelves, progress rows, resume action.
use super::grid::{CardNav, PlayButton};
use crate::*;
use gpui_kit::{FocusHandle, Role};
use ui::components::{AccessibleControlExt as _, NavDirection, nav_handles, window_focus_ring};

impl Shell {
    /// The books after the hero's, most recently listened to first. Books in
    /// progress get a play button under the pointer.
    fn listening_shelf(
        &self,
        books: &[&audible::models::LibraryItem],
        library: &backend::Library,
        summary: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let handles = nav_handles("shelf-nav-listening", books.len(), window, cx);
        let header = SectionHeader::new("listening-all", "Still listening")
            .action(
                "See all",
                cx.listener(move |this, _, _, cx| {
                    this.show_from_top(Page::Progress);
                    cx.notify();
                }),
            )
            .detail(summary);
        let shelf = if self.shows_grid() {
            let side = self.grid_columns(window).1;
            super::grid::card_grid().children(books.iter().enumerate().map(|(index, item)| {
                let nav = CardNav {
                    handles: &handles,
                    index,
                    direction: NavDirection::Horizontal,
                };
                let play = Some(PlayButton::InProgress(&library.account_key));
                self.book_card("listening", item, side, play, nav, cx)
            }))
        } else {
            div().flex().flex_col().children(
                books
                    .iter()
                    .enumerate()
                    .map(|(index, item)| self.book_row(library, item, index, &handles, false, cx)),
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(header)
            .child(shelf)
            .into_any_element()
    }

    /// The books Library lists below its shelves, with its filters and order.
    pub(super) fn library_books<'a>(
        &'a self,
        library: &'a backend::Library,
    ) -> Vec<&'a audible::models::LibraryItem> {
        let filters = &self.library_filters;
        let downloads: std::collections::HashSet<_> = if filters.need_downloads() {
            backend::downloaded_books(&library.account_key)
                .into_iter()
                .map(|book| book.asin)
                .collect()
        } else {
            Default::default()
        };
        let listed: Vec<_> = if self.lists_hidden() {
            self.hidden_books(library).collect()
        } else {
            self.prefs
                .set_aside
                .shown(library)
                .filter(|item| self.prefs.source_filter.keeps(item))
                .collect()
        };
        let mut books: Vec<_> = listed
            .into_iter()
            .filter(|item| {
                let here = crate::local::is_local(&item.asin) || downloads.contains(&item.asin);
                filters.keeps(item, here)
            })
            .collect();
        self.prefs.library_view.sort.arrange(library, &mut books);
        books
    }

    /// Every book, below the hero and Still listening, with its filters and order.
    fn all_books(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let books = self.library_books(library);
        let menu = nav_handles("library-filter-trigger", 1, window, cx)[0].clone();
        let header = SectionHeader::new("all-books", "All books")
            .detail(model::format::plural(books.len() as u64, "book"))
            .trailing(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(self.filter_menu(menu.clone(), window, cx))
                    .child(self.sort_picker(window, cx)),
            );
        let list = if books.is_empty() {
            div()
                .py(px(30.))
                .text_center()
                .child(super::copy(
                    if self.library_filters.is_empty() {
                        "All your books are hidden".into()
                    } else {
                        "No books match these filters".into()
                    },
                    cx.theme().colors.ink_secondary,
                ))
                .into_any_element()
        } else {
            self.books(library, &books, window, cx)
        };
        let top = window.use_keyed_state("all-books-top", cx, |_, _| {
            gpui_kit::ScrollAnchor::for_handle(self.content_scroll().clone())
        });
        let top = top.read(cx).clone();
        div()
            .id("all-books-list")
            .anchor_scroll(Some(top.clone()))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(header)
            .children(self.filter_pills(&menu, window, cx))
            .child(list)
            .children(self.hidden_line(library, menu, top, cx))
            .into_any_element()
    }

    /// Resumes a book from a shelf: toggles it when it is in the player,
    /// otherwise plays it (from this Mac, or streamed).
    pub(super) fn resume_book(
        &mut self,
        key: String,
        asin: audible::Asin,
        title: String,
        cx: &mut Context<Self>,
    ) {
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.asin == asin)
        {
            self.toggle_playback(cx);
        } else {
            self.start_player(key, asin, title, cx);
        }
    }

    /// The small download control beside a book's play button: a download
    /// icon, the download's progress, or nothing once it's on this Mac.
    pub(crate) fn download_icon(
        &self,
        id: &str,
        key: &str,
        asin: &audible::Asin,
        title: &str,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let colors = cx.theme().colors;
        self.download_icon_in(
            id,
            key,
            asin,
            title,
            (colors.ink, colors.ink_secondary, colors.fill),
            cx,
        )
    }

    /// [`Self::download_icon`] in given colours: icon, muted, hover fill.
    pub(crate) fn download_icon_in(
        &self,
        id: &str,
        key: &str,
        asin: &audible::Asin,
        title: &str,
        (ink, muted, fill): (gpui_kit::Hsla, gpui_kit::Hsla, gpui_kit::Hsla),
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if let Some(download) = &self.download
            && &download.asin == asin
        {
            let label = download
                .event
                .lock()
                .map(|event| {
                    let (stage, _, fraction) = download_display(*event);
                    fraction.map_or_else(
                        || format!("{stage}…"),
                        |fraction| format!("{stage} {:.0}%", fraction * 100.),
                    )
                })
                .unwrap_or_else(|_| "Downloading…".into());
            return Some(
                div()
                    .type_style(ui::text::CAPTION.tabular())
                    .text_color(muted)
                    .child(label)
                    .into_any_element(),
            );
        }

        if backend::downloaded_path(key, asin).is_some() {
            return None;
        }
        if crate::local::is_local(asin) {
            return Some(
                Button::new(format!("{id}-locate"))
                    .label("Locate file…")
                    .on_click({
                        let asin = asin.clone();
                        cx.listener(move |this, _, _, cx| this.locate_local_book(&asin, cx))
                    })
                    .into_any_element(),
            );
        }
        let button = IconButton::new(format!("{id}-download"), Icon::Download, 16.)
            .hit_area(30.)
            .hover_fill(fill);
        Some(if self.download.is_some() {
            button
                .color(muted)
                .tooltip("Another download is in progress")
                .into_any_element()
        } else {
            let (key, asin, title) = (key.to_string(), asin.clone(), title.to_string());
            let tip = crate::device_copy("Download to this Mac");
            let a11y_label = format!("{tip}, {title}");
            button
                .color(ink)
                .tooltip(tip)
                .aria_label(a11y_label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.download(key.clone(), asin.clone(), title.clone(), cx)
                }))
                .into_any_element()
        })
    }

    /// The resume action for a book: pause or play when it's in the player,
    /// otherwise play it (from this Mac, or streamed), with the small
    /// download icon beside it.
    pub(crate) fn resume_action(
        &self,
        id: &str,
        account_key: &str,
        item: &audible::models::LibraryItem,
        primary: bool,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let variant = if primary {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Secondary
        };
        let asin = item.asin.clone();
        let key = account_key.to_string();
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let download = self.download_icon(id, &key, &asin, &title, cx);
        let button = if self
            .player
            .as_ref()
            .is_some_and(|player| player.asin == asin)
        {
            let playing = self
                .player
                .as_ref()
                .is_some_and(|player| player.player.is_playing());
            let action = if playing { "Pause" } else { "Play" };
            Button::new(format!("{id}-player"))
                .label(action)
                .aria_label(format!("{action}, {title}"))
                .icon(if playing { Icon::Pause } else { Icon::Play })
                .variant(variant)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_playback(cx)))
        } else {
            let started = book_progress(item).unwrap_or(0.) > 0. && !book_finished(item);
            let action = if started { "Resume" } else { "Play" };
            Button::new(format!("{id}-resume"))
                .label(action)
                .aria_label(format!("{action}, {title}"))
                .icon(Icon::Play)
                .variant(variant)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_player(key.clone(), asin.clone(), title.clone(), cx)
                }))
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .children(download)
            .child(button)
            .into_any_element()
    }

    /// One "In progress" row: cover, title, credit and progress bar, then the
    /// percentage in pixel type, time left, and the resume action.
    pub(crate) fn progress_row(
        &self,
        index: usize,
        handles: std::rc::Rc<[FocusHandle]>,
        account_key: &str,
        item: &audible::models::LibraryItem,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let ring = window_focus_ring(cx);
        let asin = item.asin.clone();
        let open_asin = asin.clone();
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let percent = book_progress(item).unwrap_or(0.);
        let left = item
            .listening_status
            .as_ref()
            .and_then(|status| status.time_remaining_seconds)
            .map(|seconds| model::format::time_left(self.listening_left(seconds)));
        let cover =
            self.listing_cover(&asin, 88., ui::metrics::radius::COVER, Elevation::Cover, cx);
        let mut row_a11y = vec![title.clone()];
        let credit = self.list_credit(item);
        if !credit.is_empty() {
            row_a11y.push(credit);
        }
        row_a11y.push(format!("{}%", percent.round() as u32));
        if let Some(left) = &left {
            row_a11y.push(left.clone());
        }
        let row_label = row_a11y.join(", ");
        div()
            .flex()
            .items_center()
            .gap(px(24.))
            .py(px(16.))
            .border_b_1()
            .border_color(theme.colors.hairline)
            .child(
                views::book_menu::on_right_click(
                    div()
                        .id(format!("progress-open-{asin}"))
                        .rounded(px(8.))
                        .accessible_control(Role::Button, row_label, ring, None, handles.get(index))
                        .arrow_nav(handles, index, NavDirection::Vertical, false),
                    asin.clone(),
                    cx,
                )
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(20.))
                .cursor_pointer()
                .active(|style| style.opacity(0.8))
                .on_click(cx.listener(move |this, _, _, cx| this.open_book(open_asin.clone(), cx)))
                .child(cover)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(420.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .pb(px(4.))
                                .truncate()
                                .type_style(ui::text::BOOK_ROW)
                                .child(title),
                        )
                        .child(
                            super::credits(
                                item,
                                ui::text::BODY,
                                theme.colors.ink_secondary,
                                theme.colors.ink,
                            )
                            .when(self.says_audiobookshelf(&item.asin), |credits| {
                                credits.child(
                                    div()
                                        .text_color(theme.colors.ink_secondary)
                                        .child("Audiobookshelf"),
                                )
                            })
                            .when(self.says_audible(&item.asin), |credits| {
                                credits.child(
                                    div()
                                        .text_color(theme.colors.ink_secondary)
                                        .child("Audible"),
                                )
                            })
                            .when(self.says_your_file(&item.asin), |credits| {
                                credits.child(
                                    div()
                                        .text_color(theme.colors.ink_secondary)
                                        .child(super::YOUR_FILE),
                                )
                            })
                            .mt(px(-1.)),
                        )
                        .child(div().mt(px(14.)).child(SegmentedProgress::new(
                            0.,
                            (percent / 100.) as f32,
                            0.,
                        ))),
                ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(4.))
                    .whitespace_nowrap()
                    .child(
                        div()
                            .type_style(ui::text::STAT)
                            .child(model::format::percent(percent.round() as u32)),
                    )
                    .children(left.map(|left| {
                        div()
                            .type_style(ui::text::CAPTION)
                            .text_color(theme.colors.ink_secondary)
                            .child(left)
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .min_w(px(158.))
                    .flex()
                    .justify_end()
                    .child(self.resume_action(
                        &format!("progress-{asin}"),
                        account_key,
                        item,
                        index == 0,
                        cx,
                    )),
            )
            .into_any_element()
    }

    pub(crate) fn home_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let ring = window_focus_ring(cx);
        let source_filter = self.prefs.source_filter;
        let listening: Vec<_> = self
            .prefs
            .set_aside
            .listening(library)
            .into_iter()
            .filter(|item| source_filter.keeps(item))
            .collect();
        let any = library.items.iter().any(|item| source_filter.keeps(item));
        if listening.is_empty() && !any {
            let (title, message) = match source_filter {
                library_view::SourceFilter::Audiobookshelf => (
                    "No Audiobookshelf books yet",
                    "Books from your connected Audiobookshelf server show here.",
                ),
                library_view::SourceFilter::Local => (
                    "No files of your own yet",
                    "Add MP3, M4B, or M4A audiobooks from On this Mac.",
                ),
                library_view::SourceFilter::Audible => (
                    "No Audible books yet",
                    "Books in your Audible library show here.",
                ),
                library_view::SourceFilter::All => (
                    "Your library is empty",
                    "Connect a library or add your own audiobooks to get started.",
                ),
            };
            return super::page_base()
                .child(super::heading(title))
                .child(super::copy(device_copy(message), color))
                .into_any_element();
        }
        let mut view = div().flex().flex_col().gap(px(40.));
        if let Some(item) = listening.first() {
            let details_asin = item.asin.clone();
            let chapters_asin = item.asin.clone();
            let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
            // Follows the page's layout: a compact card above rows, and a cover
            // as large as the grid's size asks for above covers.
            let compact = !self.shows_grid();
            let side = if compact {
                104.
            } else {
                self.prefs.library_view.side() + 76.
            };
            let title_style = if compact {
                ui::text::BOOK_TITLE
            } else if side < 200. || title.chars().count() > 48 {
                ui::text::BOOK_HEADLINE
            } else {
                ui::text::BOOK_DISPLAY
            };
            let cover = self.listing_cover(
                &item.asin,
                side,
                ui::metrics::radius::COVER_LARGE,
                Elevation::CoverHero,
                cx,
            );
            let active = self
                .player
                .as_ref()
                .filter(|player| player.asin == item.asin);
            let playing = active.is_some_and(|player| player.player.is_playing());
            // Progress is shown as a bar with a quiet caption, not a sentence.
            let percent = book_progress(item).unwrap_or(0.);
            let left = item
                .listening_status
                .as_ref()
                .and_then(|status| status.time_remaining_seconds)
                .map(|seconds| model::format::time_left(self.listening_left(seconds)));
            // When this book is in the player the bar shows its chapters,
            // weighted by length: done, the one playing (the tree's whole
            // chapter, sections included), still to come.
            let timeline = active.map(|player| (player.timeline(), player));
            let bar = match &timeline {
                Some((timeline, player)) if timeline.chapter.is_some() => {
                    let position = timeline.position;
                    let duration = timeline.duration;
                    match player.whole_chapter_bounds() {
                        Some((start, end)) if end > start => {
                            let span = end - start;
                            SegmentedProgress::new(
                                (start / span) as f32,
                                ((position - start) / span) as f32,
                                ((duration - end).max(0.) / span) as f32,
                            )
                        }
                        _ => SegmentedProgress::new(0., (percent / 100.) as f32, 0.),
                    }
                }
                _ => SegmentedProgress::new(0., (percent / 100.) as f32, 0.),
            };
            let mut caption = vec![format!("{percent:.0}%")];
            if let Some((timeline, player)) = &timeline
                && let Some((index, _)) = &timeline.chapter
            {
                let (number, total) = player.chapter_number(*index);
                caption.push(format!("chapter {number} of {total}"));
            }
            caption.extend(left);
            let caption = caption.join(" · ");
            view = view.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(if compact { 24. } else { 36. }))
                    .child(
                        views::book_menu::on_right_click(
                            div()
                                .id("hero-book")
                                .rounded(px(ui::metrics::radius::COVER_LARGE))
                                .accessible_control(
                                    Role::Button,
                                    format!("Open {title}"),
                                    ring,
                                    None,
                                    None,
                                )
                                .cursor_pointer()
                                .active(|style| style.opacity(0.86))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_book(details_asin.clone(), cx)
                                })),
                            item.asin.clone(),
                            cx,
                        )
                        .child(cover),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(if playing {
                                        cx.theme().accent.text
                                    } else {
                                        color
                                    })
                                    .child(if playing {
                                        "Playing now"
                                    } else {
                                        "Continue listening"
                                    }),
                            )
                            .child(
                                div()
                                    .mt(px(if compact { 2. } else { 8. }))
                                    .type_style(title_style)
                                    .pb(px(6.))
                                    .line_clamp(if compact { 1 } else { 3 })
                                    .text_ellipsis()
                                    .child(title),
                            )
                            .child(
                                super::credits(
                                    item,
                                    if compact {
                                        ui::text::BODY
                                    } else {
                                        ui::text::CALLOUT
                                    },
                                    color,
                                    cx.theme().colors.ink,
                                )
                                .when(self.says_audiobookshelf(&item.asin), |credits| {
                                    credits.child(div().text_color(color).child("Audiobookshelf"))
                                })
                                .when(self.says_audible(&item.asin), |credits| {
                                    credits.child(div().text_color(color).child("Audible"))
                                })
                                .when(self.says_your_file(&item.asin), |credits| {
                                    credits.child(div().text_color(color).child(super::YOUR_FILE))
                                })
                                .mt(px(if compact {
                                    2.
                                } else {
                                    8.
                                })),
                            )
                            .child(
                                div()
                                    .mt(px(if compact { 12. } else { 18. }))
                                    .w(px(440.))
                                    .max_w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.))
                                    .child(bar)
                                    .child(
                                        div()
                                            .type_style(ui::text::CAPTION.tabular())
                                            .text_color(color)
                                            .child(caption),
                                    ),
                            )
                            .children((!compact).then(|| {
                                div()
                                    .mt(px(20.))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(self.resume_action(
                                        "hero",
                                        &library.account_key,
                                        item,
                                        true,
                                        cx,
                                    ))
                                    .child(
                                        Button::new("hero-details")
                                            .label(
                                                if item.parent_asin.as_deref().is_some_and(|p| {
                                                    library.items.iter().any(|b| {
                                                        b.asin.as_str() == p
                                                            && crate::podcasts::has_episodes(b)
                                                    })
                                                }) {
                                                    "Episodes"
                                                } else {
                                                    "Details"
                                                },
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_book(chapters_asin.clone(), cx)
                                            })),
                                    )
                            })),
                    )
                    // The cover opens its details here.
                    .children(compact.then(|| {
                        div().flex_none().child(self.resume_action(
                            "hero",
                            &library.account_key,
                            item,
                            true,
                            cx,
                        ))
                    })),
            );
            let others = &listening[1..];
            if !others.is_empty() {
                let seconds: u64 = others
                    .iter()
                    .filter_map(|item| {
                        item.listening_status
                            .as_ref()
                            .and_then(|status| status.time_remaining_seconds)
                    })
                    .sum();
                let summary = format!(
                    "{} · {}",
                    model::format::plural(others.len() as u64, "book"),
                    model::format::time_left(self.listening_left(seconds))
                );
                // About four books, in whole rows when they're covers.
                let shown = if self.shows_grid() {
                    let columns = self.grid_columns(window).0;
                    4_usize.div_ceil(columns) * columns
                } else {
                    4
                };
                let shown = &others[..shown.min(others.len())];
                view = view.child(self.listening_shelf(shown, library, summary, window, cx));
            }
        }
        view = view.child(self.all_books(library, window, cx));
        view.into_any_element()
    }

    pub(crate) fn progress_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let hairline = cx.theme().colors.hairline;
        let source_filter = self.prefs.source_filter;
        let items: Vec<_> = self
            .prefs
            .set_aside
            .listening(library)
            .into_iter()
            .filter(|item| source_filter.keeps(item))
            .collect();
        if !items.is_empty() {
            let remaining: u64 = items
                .iter()
                .filter_map(|item| {
                    item.listening_status
                        .as_ref()
                        .and_then(|status| status.time_remaining_seconds)
                })
                .sum();
            let summary =
                model::format::library_summary(items.len(), self.listening_left(remaining));
            let tools = self.library_tools(summary, window, cx);
            if self.shows_grid() {
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(tools)
                    .child(self.book_grid("progress-grid-nav", library, &items, window, cx))
                    .into_any_element();
            }
            let key = library.account_key.clone();
            let handles = nav_handles("progress-list-nav", items.len(), window, cx);
            return div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .pb(px(12.))
                        .border_b_1()
                        .border_color(hairline)
                        .child(tools),
                )
                .children(
                    items.iter().enumerate().map(|(index, item)| {
                        self.progress_row(index, handles.clone(), &key, item, cx)
                    }),
                )
                .into_any_element();
        }
        self.book_list_view(library, window, cx)
    }
}
