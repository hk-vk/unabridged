//! Library lists: bookmarks, authors and series, and the filtered book lists
//! (On this Mac, Finished, search results, an author or series).
use crate::*;
use gpui_kit::Role;
use ui::components::{AccessibleControlExt as _, NavDirection, nav_handles, window_focus_ring};

/// A book in a list.
const ROW_HEIGHT: f32 = 64.;

/// Where bookmarks are kept, on an empty page or above the list. `abs_sync` is
/// whether Audiobookshelf syncs, or `None` when it isn't connected.
fn bookmarks_note(abs_sync: Option<bool>, empty: bool) -> String {
    device_copy(match (abs_sync, empty) {
        (Some(true), true) => "Audiobookshelf bookmarks sync with your server.",
        (Some(true), false) => "Saved on this Mac · Audiobookshelf bookmarks sync with your server",
        (Some(false), true) => "Bookmarks stay on this Mac while Audiobookshelf sync is off.",
        (Some(false), false) => {
            "Saved on this Mac · Audiobookshelf bookmarks stay here while its sync is off"
        }
        (None, true) => "Bookmarks are stored on this Mac.",
        (None, false) => "Saved on this Mac",
    })
}

impl Shell {
    pub(crate) fn bookmarks_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let theme_ink = cx.theme().colors.ink;
        let theme_fill = cx.theme().colors.fill;
        let hairline = cx.theme().colors.hairline;
        let copy = |text: String| copy(text, color);
        let base = page_base;
        if self.bookmarks_loading {
            return loading_placeholders("Loading bookmarks…", super::LoadingLayout::Bookmarks, cx);
        }
        let abs_sync = self
            .abs_connection
            .as_ref()
            .map(|_| self.prefs.sync.audiobookshelf);
        let source_filter = self.prefs.source_filter;
        let entries: Vec<_> = self
            .bookmarks
            .iter()
            .filter_map(|(asin, position)| {
                let item = library.find(asin)?;
                if !source_filter.keeps(item) {
                    return None;
                }
                Some((asin, *position, item))
            })
            .collect();
        if entries.is_empty() {
            return base()
                .child(heading("No bookmarks yet"))
                .child(copy(format!(
                    "Save a moment from the player and find it here. {}",
                    bookmarks_note(abs_sync, true)
                )))
                .into_any_element();
        }
        let handles = nav_handles("bookmarks-nav", entries.len(), window, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .type_style(ui::text::BODY)
                    .text_color(color)
                    .child(bookmarks_note(abs_sync, false)),
            )
            .children(
                entries
                    .into_iter()
                    .enumerate()
                    .map(|(index, (asin, position, item))| {
                        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
                        let time = model::format::clock(std::time::Duration::from_millis(position));
                        let key = library.account_key.clone();
                        let play_asin = asin.clone();
                        let remove_asin = asin.clone();
                        let bookmark_position = position;
                        let play_title = title.clone();
                        let play_label = format!("Play {title} from {time}");
                        let remove_label = format!("Remove bookmark for {title} at {time}");
                        let nav_row_handles = handles.clone();
                        let mut play_btn = IconButton::new(
                            format!("bookmark-play-{index}-{asin}-{position}"),
                            Icon::Play,
                            16.,
                        )
                        .hit_area(30.)
                        .color(theme_ink)
                        .hover_fill(theme_fill)
                        .tooltip("Play from here")
                        .aria_label(play_label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start_player_at(
                                key.clone(),
                                play_asin.clone(),
                                play_title.clone(),
                                Some(bookmark_position),
                                cx,
                            )
                        }));
                        if let Some(handle) = handles.get(index) {
                            play_btn = play_btn.track_focus(handle);
                        }
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .py(px(14.))
                            .border_b_1()
                            .border_color(hairline)
                            .on_key_down(move |event, window, cx| {
                                if ui::components::handle_nav_key(
                                    event,
                                    &nav_row_handles,
                                    index,
                                    NavDirection::Vertical,
                                    false,
                                    window,
                                    cx,
                                ) {
                                    cx.stop_propagation();
                                }
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(div().type_style(ui::text::BOOK_ROW).child(title))
                                    .child(
                                        div()
                                            .type_style(ui::text::CAPTION)
                                            .text_color(color)
                                            .child(time),
                                    ),
                            )
                            .child(play_btn)
                            .child(
                                IconButton::new(
                                    format!("bookmark-remove-{index}-{asin}-{position}"),
                                    Icon::Delete,
                                    16.,
                                )
                                .hit_area(30.)
                                .hover_fill(theme_fill)
                                .tooltip("Remove bookmark")
                                .aria_label(remove_label)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.change_bookmark(
                                            remove_asin.clone(),
                                            bookmark_position,
                                            false,
                                            cx,
                                        )
                                    },
                                )),
                            )
                    }),
            )
            .into_any_element()
    }

    pub(crate) fn groups_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let hover_fill = cx.theme().colors.fill;
        let ring = window_focus_ring(cx);
        let copy = |text: String| copy(text, color);
        let base = page_base;
        let authors = self.page == Page::Authors;
        let mut groups = std::collections::BTreeMap::<String, usize>::new();
        for item in library
            .items
            .iter()
            .filter(|item| self.prefs.source_filter.keeps(item))
            .filter(|item| !self.prefs.set_aside.hides(&library.account_key, item))
        {
            if authors {
                for author in &item.authors {
                    if !author.name.is_empty() {
                        *groups.entry(author.name.clone()).or_default() += 1;
                    }
                }
            } else {
                for series in &item.series {
                    if let Some(title) = &series.title
                        && !title.is_empty()
                    {
                        *groups.entry(title.clone()).or_default() += 1;
                    }
                }
            }
        }
        if groups.is_empty() {
            return base()
                .child(heading(if authors {
                    "No authors found"
                } else {
                    "No series found"
                }))
                .child(copy(
                    "These details are not available in your library yet.".into(),
                ))
                .into_any_element();
        }
        let handles = nav_handles(("groups-nav", self.page as usize), groups.len(), window, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(
                groups
                    .into_iter()
                    .enumerate()
                    .map(|(index, (name, count))| {
                        let selected = name.clone();
                        let count_label = model::format::plural(count as u64, "book");
                        let row_label = format!("{name}, {count_label}");
                        div()
                            .id(("browse-group", index))
                            .accessible_control(
                                Role::Button,
                                row_label,
                                ring,
                                None,
                                handles.get(index),
                            )
                            .arrow_nav(handles.clone(), index, NavDirection::Vertical, false)
                            .cursor_pointer()
                            .px(px(12.))
                            .py(px(14.))
                            .rounded(px(8.))
                            .hover(|style| style.bg(hover_fill))
                            .active(|style| style.opacity(0.8))
                            .flex()
                            .items_center()
                            .gap(px(20.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.browse_name = Some(selected.clone());
                                this.show_from_top(if authors {
                                    Page::AuthorBooks
                                } else {
                                    Page::SeriesBooks
                                });
                                cx.notify();
                            }))
                            .child(div().flex_1().type_style(ui::text::BOOK_ROW).child(name))
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(color)
                                    .child(count_label),
                            )
                    }),
            )
            .into_any_element()
    }

    pub(crate) fn book_list_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let copy = |text: String| copy(text, color);
        let base = page_base;
        let query = self.library_search.read(cx).value().trim().to_lowercase();
        if self.page == Page::Search && query.is_empty() {
            return base()
                .child(copy("Search the books in your library.".into()))
                .into_any_element();
        }
        let source_filter = self.prefs.source_filter;
        let mut items: Vec<_> = library
            .items
            .iter()
            .filter(|item| source_filter.keeps(item))
            .filter(|item| match self.page {
                // Only comes here when it has nothing to show.
                Page::Progress => false,
                Page::OnThisMac => {
                    crate::local::is_local(&item.asin)
                        || backend::downloaded_path(&library.account_key, &item.asin).is_some()
                        || self
                            .download
                            .as_ref()
                            .is_some_and(|download| download.asin == item.asin)
                }
                Page::Finished => book_finished(item),
                Page::Search => {
                    item.title
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&query)
                        || item.author_names().to_lowercase().contains(&query)
                        || item.narrator_names().to_lowercase().contains(&query)
                }
                Page::AuthorBooks => self
                    .browse_name
                    .as_ref()
                    .is_some_and(|name| item.authors.iter().any(|author| &author.name == name)),
                Page::SeriesBooks => self.browse_name.as_ref().is_some_and(|name| {
                    item.series
                        .iter()
                        .any(|series| series.title.as_ref() == Some(name))
                }),
                _ => true,
            })
            // Hidden books can still be found by name, and their files are still here.
            .filter(|item| {
                matches!(self.page, Page::Search | Page::OnThisMac)
                    || !self.prefs.set_aside.hides(&library.account_key, item)
            })
            .collect();
        if self.page != Page::OnThisMac {
            self.prefs.library_view.sort.arrange(library, &mut items);
        }
        // On this Mac lists the listener's own files, then downloads.
        let sections = self.page == Page::OnThisMac;
        let mut own_files = 0;
        if sections {
            items.sort_by_key(|item| !crate::local::is_local(&item.asin));
            own_files = items.partition_point(|item| crate::local::is_local(&item.asin));
        }
        let count = items.len();
        let add_local = sections.then(|| self.local_import_view(cx));
        if items.is_empty() {
            if let Some(area) = add_local {
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(area)
                    .child(copy(
                        if self.own_files_only() && self.abs_connection.is_some() {
                            "Books you download from Audiobookshelf show here too.".into()
                        } else if self.abs_connection.is_some() {
                            "Books you download from Audible or Audiobookshelf show here too."
                                .into()
                        } else {
                            "Books you download from your Audible library show here too.".into()
                        },
                    ))
                    .into_any_element();
            }
            return base()
                .child(heading(match self.page {
                    Page::Progress => "Nothing in progress",
                    Page::OnThisMac => "No downloads yet",
                    Page::Search => "No matching books",
                    Page::Finished => "No finished books",
                    _ => "Your library is empty",
                }))
                .child(copy(if self.page == Page::OnThisMac {
                    device_copy("Download a title from your library to listen on this Mac.")
                } else if self.page == Page::Search {
                    "Try a different title, author or narrator.".into()
                } else if library.is_own_files()
                    || self.prefs.source_filter != library_view::SourceFilter::All
                {
                    match self.page {
                        Page::Progress => "Books you start listening to show here.",
                        Page::Finished => "Books you finish show here.",
                        _ if self.prefs.source_filter
                            == library_view::SourceFilter::Audiobookshelf =>
                        {
                            "Books from your connected Audiobookshelf server show here."
                        }
                        _ if self.abs_connection.is_some() => {
                            "Books from your Audiobookshelf server or your own files show here."
                        }
                        _ => "Add your own audiobooks in Library.",
                    }
                    .into()
                } else if library.offline {
                    device_copy("Showing the library saved on this Mac.")
                } else if self.abs_connection.is_some() {
                    "Your library has synced.".into()
                } else {
                    "Your Audible library has synced.".into()
                }))
                .into_any_element();
        }
        // On this Mac counts its books in its section headings.
        let tools = (!sections).then(|| self.library_tools(titles(count), window, cx));
        let section = |id: &'static str, title: &'static str, count| {
            div()
                .mt(px(16.))
                .child(SectionHeader::new(id, title).detail(titles(count)))
                .into_any_element()
        };
        let mut grids = Vec::new();
        if self.shows_grid() {
            // The grid takes the place of the rows.
            let items = std::mem::take(&mut items);
            let (own, others) = items.split_at(own_files);
            if !own.is_empty() {
                grids.push(section("your-files", "Your files", own.len()));
                grids.push(self.book_grid("your-files-grid-nav", library, own, window, cx));
            }
            if !others.is_empty() {
                if sections {
                    grids.push(section("downloads", "Downloads", others.len()));
                }
                grids.push(self.book_grid("book-grid-nav", library, others, window, cx));
            }
        }
        let handles = nav_handles(
            ("book-list-nav", self.page as usize),
            items.len(),
            window,
            cx,
        );
        let mut lists = Vec::new();
        let (own, others) = items.split_at(own_files.min(items.len()));
        for (books, first, id, title) in [
            (own, 0, "your-files", "Your files"),
            (others, own.len(), "downloads", "Downloads"),
        ] {
            if books.is_empty() {
                continue;
            }
            if sections {
                let header = div().pb(px(6.)).child(section(id, title, books.len()));
                lists.push(header.into_any_element());
            }
            lists.push(self.book_rows(id, library, books, first, &handles, cx));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(
                matches!(self.page, Page::AuthorBooks | Page::SeriesBooks).then(|| {
                    let target = if self.page == Page::AuthorBooks {
                        Page::Authors
                    } else {
                        Page::Series
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(BackLink::new("browse-back", page_name(target)).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.page = target;
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .id("browse-group-title")
                                .role(Role::Heading)
                                .aria_level(2)
                                .aria_label(self.browse_name.clone().unwrap_or_default())
                                .type_style(ui::text::BOOK_TITLE)
                                .child(self.browse_name.clone().unwrap_or_default()),
                        )
                }),
            )
            .children(add_local)
            .children(tools)
            .children(grids)
            .child(div().flex().flex_col().children(lists))
            .into_any_element()
    }

    /// Books as covers or rows, whichever this page shows.
    pub(super) fn books(
        &self,
        library: &backend::Library,
        items: &[&audible::models::LibraryItem],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        if self.shows_grid() {
            return self.book_grid("book-grid-nav", library, items, window, cx);
        }
        let handles = nav_handles(
            ("book-list-nav", self.page as usize),
            items.len(),
            window,
            cx,
        );
        self.book_rows("books", library, items, 0, &handles, cx)
    }

    /// Books as compact rows, the first of them at `first` in `handles`.
    fn book_rows(
        &self,
        id: &'static str,
        library: &backend::Library,
        books: &[&audible::models::LibraryItem],
        first: usize,
        handles: &std::rc::Rc<[gpui_kit::FocusHandle]>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let places = super::long_list::places(library, books);
        let rows = super::long_list::Rows {
            count: places.len(),
            height: px(ROW_HEIGHT),
            gap: px(0.),
        };
        let all = handles.clone();
        let handles = handles[first..first + books.len()].into();
        self.long_list(
            id,
            rows,
            1,
            handles,
            cx,
            move |shell, library, row, cx| match library.items.get(places[row]) {
                Some(item) => shell.book_row(library, item, first + row, &all, true, cx),
                None => div().into_any_element(),
            },
        )
    }

    /// A library book as a compact row: cover, title and credits, how far along it
    /// is, then its actions. Every row is the same height, and the less common
    /// actions wait for the pointer.
    pub(super) fn book_row(
        &self,
        library: &backend::Library,
        item: &audible::models::LibraryItem,
        index: usize,
        handles: &std::rc::Rc<[gpui_kit::FocusHandle]>,
        // Whether it's in the list books are picked from.
        pickable: bool,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let theme_ink = cx.theme().colors.ink;
        let theme_fill = cx.theme().colors.fill;
        let hairline = cx.theme().colors.hairline;
        let accent = cx.theme().accent.text;
        let bar = cx.theme().accent.fill;
        let row_hover = theme_fill.opacity(0.6);
        let ring = window_focus_ring(cx);
        let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
        let author = self.list_credit(item);
        let mut about = vec![author];
        if !item.narrators.is_empty() {
            about.push(format!("Read by {}", item.narrator_names()));
        }
        about.retain(|part| !part.is_empty());
        let about = about.join(" · ");
        let length = item.runtime_length_min.map(super::length_label);
        let image = self.listing_cover(&item.asin, 48., 6., Elevation::CoverThumb, cx);
        let asin = item.asin.clone();
        let key = library.account_key.clone();
        let button_id = format!("download-{}", asin);
        let local_path = backend::downloaded_path(&key, &asin);
        let downloaded = local_path.is_some();
        let download_title = title.clone();
        let open_asin = asin.clone();
        let open_id = format!("book-{asin}");
        let finished = book_finished(item);
        let finish_asin = asin.clone();
        let percent = book_progress(item).unwrap_or(0.);
        let left = item
            .listening_status
            .as_ref()
            .and_then(|status| status.time_remaining_seconds)
            .map(|seconds| model::format::time_left(self.listening_left(seconds)));
        let progress_text = if finished {
            "Finished".to_string()
        } else {
            book_progress(item)
                .map(|v| format!("{v:.0}% complete"))
                .unwrap_or_else(|| "Not started".into())
        };
        let mut row_a11y = vec![title.clone()];
        if !about.is_empty() {
            row_a11y.push(about.clone());
        }
        row_a11y.extend(length.clone());
        row_a11y.push(progress_text);
        let row_a11y_label = row_a11y.join(", ");
        // One quiet column: time left over a bar once started, "Finished" in the
        // accent colour, and the length until then.
        let status = div()
            .flex_none()
            .w(px(128.))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(6.))
            .type_style(ui::text::CAPTION.tabular())
            .text_color(color)
            .whitespace_nowrap()
            .map(|el| {
                if finished {
                    el.text_color(accent)
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child("Finished")
                } else if percent > 0. {
                    el.child(left.unwrap_or_else(|| format!("{percent:.0}%")))
                        .child(
                            div()
                                .w(px(88.))
                                .h(px(3.))
                                .rounded_full()
                                .bg(hairline)
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui_kit::relative((percent / 100.) as f32))
                                        .rounded_full()
                                        .bg(bar),
                                ),
                        )
                } else {
                    el.children(length)
                }
            });
        let group: gpui_kit::SharedString = format!("book-row-{asin}").into();
        let reveal_label = format!("{}, {title}", crate::file_browser::SHOW_LABEL);
        let finish_label = if finished {
            format!("Mark {title} as unfinished")
        } else {
            format!("Mark {title} as finished")
        };
        let play_label = format!("Play {title}");
        let selectable = pickable && self.can_select();
        let selecting = selectable && self.selecting();
        let selected = selectable && self.is_selected(&asin);
        // Over the cover.
        let circle = selectable.then(|| {
            div()
                .absolute()
                .left(px(21.))
                .top(px(19.))
                .child(self.select_circle(&asin, &title, group.clone(), cx))
        });
        div()
            .debug_selector(|| format!("row-{asin}"))
            .flex()
            .items_center()
            .group(group.clone())
            .relative()
            .gap(px(12.))
            .mx(px(-10.))
            .px(px(10.))
            .h(px(ROW_HEIGHT))
            .rounded(px(10.))
            .when(selected, |row| row.bg(theme_fill))
            .hover(move |style| style.bg(row_hover))
            // Between the titles, clear of the covers.
            .child(
                div()
                    .absolute()
                    .left(px(74.))
                    .right(px(10.))
                    .bottom_0()
                    .h(px(1.))
                    .bg(hairline),
            )
            .child(
                views::book_menu::on_right_click(
                    div()
                        .id(open_id)
                        .rounded(px(8.))
                        .accessible_control(
                            if selecting {
                                Role::CheckBox
                            } else {
                                Role::Button
                            },
                            row_a11y_label,
                            ring,
                            None,
                            handles.get(index),
                        )
                        .when(selecting, |row| row.aria_toggled(selected.into()))
                        .arrow_nav(handles.clone(), index, NavDirection::Vertical, false),
                    asin.clone(),
                    cx,
                )
                .cursor_pointer()
                .active(|style| style.opacity(0.8))
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(16.))
                .on_click(
                    cx.listener(move |this, event: &gpui_kit::ClickEvent, _, cx| {
                        if !selectable || !this.click_selects(&open_asin, event.modifiers(), cx) {
                            this.open_book(open_asin.clone(), cx);
                        }
                    }),
                )
                .child(image)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                // Room for descenders, which the cut-off clips.
                                .pb(px(3.))
                                .truncate()
                                .type_style(ui::text::BOOK_SMALL)
                                .child(title),
                        )
                        .child(
                            div()
                                .type_style(ui::text::CAPTION)
                                .text_color(color)
                                .truncate()
                                .child(about),
                        ),
                ),
            )
            .child(status)
            .children(
                self.lists_hidden()
                    .then(|| self.show_again_button(item, index, handles, cx)),
            )
            .children(circle)
            .children((!selecting).then(|| {
                let is_podcast_show = podcasts::has_episodes(item);
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .min_w(px(94.))
                    .gap(px(2.))
                    .children((!is_podcast_show).then(|| {
                        IconButton::new(format!("finished-{asin}"), Icon::CheckmarkCircle, 16.)
                            .hit_area(30.)
                            .shown_in(group.clone())
                            .color(if finished { accent } else { color })
                            .hover_fill(theme_fill)
                            .tooltip(if finished {
                                "Mark as unfinished"
                            } else {
                                "Mark as finished"
                            })
                            .aria_label(finish_label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_finished(finish_asin.clone(), !finished, cx)
                            }))
                    }))
                    .children(if is_podcast_show {
                        None
                    } else if downloaded {
                        Some(
                            IconButton::new(format!("reveal-{asin}"), Icon::Folder, 16.)
                                .hit_area(30.)
                                .shown_in(group.clone())
                                .hover_fill(theme_fill)
                                .tooltip(crate::file_browser::SHOW_LABEL)
                                .aria_label(reveal_label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(path) = &local_path
                                        && let Err(error) = crate::file_browser::open(path, true)
                                    {
                                        this.download_notice = Some(format!(
                                            "Could not open {}: {error}",
                                            crate::file_browser::NAME
                                        ));
                                        cx.notify();
                                    }
                                }))
                                .into_any_element(),
                        )
                    } else {
                        self.download_icon_in(
                            &button_id,
                            &key,
                            &asin,
                            &download_title,
                            (color, color, theme_fill),
                            cx,
                        )
                    })
                    .child(
                        IconButton::new(format!("play-{asin}"), Icon::Play, 16.)
                            .hit_area(30.)
                            .color(theme_ink)
                            .hover_fill(theme_fill)
                            .tooltip(if is_podcast_show { "Episodes" } else { "Play" })
                            .aria_label(play_label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.start_player(
                                    key.clone(),
                                    asin.clone(),
                                    download_title.clone(),
                                    cx,
                                )
                            })),
                    )
            }))
            .into_any_element()
    }
}

fn titles(count: usize) -> String {
    model::format::plural(count as u64, "title")
}

#[cfg(test)]
mod bookmarks_note_tests {
    #[test]
    fn bookmarks_are_said_to_sync_only_while_they_do() {
        for empty in [true, false] {
            let note = |abs_sync| super::bookmarks_note(abs_sync, empty);
            assert!(note(Some(true)).contains("sync with your server"));
            assert!(note(Some(false)).contains("stay"));
            assert!(!note(Some(false)).contains("with your server"));
            assert!(!note(None).contains("Audiobookshelf"));
        }
    }
}
