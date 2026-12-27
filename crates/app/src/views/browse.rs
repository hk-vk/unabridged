//! Library lists: bookmarks, authors and series, and the filtered book lists
//! (On this Mac, Finished, search results, an author or series).
use crate::library_view::Filter;
use crate::*;
use gpui_kit::Role;
use ui::components::{AccessibleControlExt as _, NavDirection, nav_handles, window_focus_ring};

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
        if self.bookmarks.is_empty() {
            return base().child(heading("No bookmarks yet")).child(copy(device_copy("Save a moment from the player and find it here. Bookmarks are stored on this Mac."))).into_any_element();
        }
        let entries: Vec<_> = self
            .bookmarks
            .iter()
            .filter_map(|(asin, position)| {
                let item = library.items.iter().find(|item| &item.asin == asin)?;
                Some((asin, *position, item))
            })
            .collect();
        let handles = nav_handles("bookmarks-nav", entries.len(), window, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .type_style(ui::text::BODY)
                    .text_color(color)
                    .child(device_copy("Saved on this Mac")),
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
        for item in &library.items {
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
        let theme_ink = cx.theme().colors.ink;
        let theme_fill = cx.theme().colors.fill;
        let hairline = cx.theme().colors.hairline;
        let accent = cx.theme().accent.text;
        let hover_fill = cx.theme().colors.fill;
        let ring = window_focus_ring(cx);
        let copy = |text: String| copy(text, color);
        let base = page_base;
        let query = self.library_search.read(cx).value().trim().to_lowercase();
        if self.page == Page::Search && query.is_empty() {
            return base()
                .child(copy("Search the books in your library.".into()))
                .into_any_element();
        }
        let mut items: Vec<_> = library
            .items
            .iter()
            .filter(|item| match self.page {
                Page::Progress => book_progress(item).unwrap_or(0.) > 0. && !book_finished(item),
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
                Page::AllBooks => self.library_filter.keeps(item),
                _ => true,
            })
            .collect();
        if self.page == Page::Progress {
            library.sort_by_listened(&mut items);
        } else if self.page != Page::OnThisMac {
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
                        "Books you download from your Audible library show here too.".into(),
                    ))
                    .into_any_element();
            }
            let filter = self.library_filter;
            if self.page == Page::AllBooks && filter != Filter::All && !library.items.is_empty() {
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(32.))
                    .child(self.library_tools(titles(0), true, window, cx))
                    .child(
                        base()
                            .child(heading(match filter {
                                Filter::Finished => "No finished books",
                                Filter::Podcasts => "No podcasts",
                                _ => "You’ve finished every book",
                            }))
                            .child(
                                div().flex().child(
                                    Button::new("show-all-titles")
                                        .label("Show all titles")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.set_library_filter(Filter::All, cx)
                                        })),
                                ),
                            ),
                    )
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
                } else if library.is_own_files() {
                    match self.page {
                        Page::Progress => "Books you start listening to show here.",
                        Page::Finished => "Books you finish show here.",
                        _ => "Add your own audiobooks in Library.",
                    }
                    .into()
                } else if library.offline {
                    device_copy("Showing the library saved on this Mac.")
                } else {
                    "Your Audible library has synced.".into()
                }))
                .into_any_element();
        }
        let tools = (!sections)
            .then(|| self.library_tools(titles(count), self.page == Page::AllBooks, window, cx));
        let grid = (!sections && self.prefs.library_view.grid)
            .then(|| self.book_grid(library, &items, window, cx));
        // The grid takes the place of the rows.
        if grid.is_some() {
            items.clear();
        }
        let handles = nav_handles(
            ("book-list-nav", self.page as usize),
            items.len(),
            window,
            cx,
        );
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
            .children(grid)
            .children(items.into_iter().enumerate().flat_map(|(index, item)| {
                let section = |id: &'static str, title: &'static str, count| {
                    div()
                        .mt(px(16.))
                        .child(SectionHeader::new(id, title).detail(titles(count)))
                        .into_any_element()
                };
                let header = if !sections {
                    None
                } else if index == own_files {
                    Some(section("downloads", "Downloads", count - own_files))
                } else if index == 0 {
                    Some(section("your-files", "Your files", own_files))
                } else {
                    None
                };
                let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
                let author = self.list_credit(item);
                let mut about = vec![author];
                if !item.narrators.is_empty() {
                    about.push(format!("Read by {}", item.narrator_names()));
                }
                about.extend(item.runtime_length_min.map(super::length_label));
                about.retain(|part| !part.is_empty());
                let about = about.join(" · ");
                let image = self.listing_cover(
                    &item.asin,
                    76.,
                    ui::metrics::radius::COVER,
                    Elevation::CoverThumb,
                    cx,
                );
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
                row_a11y.push(progress_text.clone());
                let row_a11y_label = row_a11y.join(", ");
                // "Finished" reads like Home's "Almost done": the accent colour.
                let progress = if finished {
                    div()
                        .text_color(accent)
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child("Finished")
                } else {
                    div().text_color(color).child(progress_text)
                };
                let reveal_label = format!("{}, {title}", crate::file_browser::SHOW_LABEL);
                let finish_label = if finished {
                    format!("Mark {title} as unfinished")
                } else {
                    format!("Mark {title} as finished")
                };
                let play_label = format!("Play {title}");
                let row = div()
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .pb(px(16.))
                    .border_b_1()
                    .border_color(hairline)
                    .child(
                        views::book_menu::on_right_click(
                            div()
                                .id(open_id)
                                .rounded(px(8.))
                                .accessible_control(
                                    Role::Button,
                                    row_a11y_label,
                                    ring,
                                    None,
                                    handles.get(index),
                                )
                                .arrow_nav(handles.clone(), index, NavDirection::Vertical, false),
                            asin.clone(),
                            cx,
                        )
                        .cursor_pointer()
                        .hover(|style| style.bg(hover_fill))
                        .active(|style| style.opacity(0.8))
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(20.))
                        .on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.open_book(open_asin.clone(), cx)
                            }),
                        )
                        .child(image)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .child(div().type_style(ui::text::BOOK_ROW).child(title))
                                .child(
                                    div()
                                        .type_style(ui::text::BODY)
                                        .text_color(color)
                                        .truncate()
                                        .child(about),
                                ),
                        ),
                    )
                    .child(div().flex_none().type_style(ui::text::BODY).child(progress))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .children(if downloaded {
                                Some(
                                    IconButton::new(format!("reveal-{asin}"), Icon::Folder, 16.)
                                        .hit_area(30.)
                                        .hover_fill(theme_fill)
                                        .tooltip(crate::file_browser::SHOW_LABEL)
                                        .aria_label(reveal_label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(path) = &local_path
                                                && let Err(error) =
                                                    crate::file_browser::open(path, true)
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
                                self.download_icon(&button_id, &key, &asin, &download_title, cx)
                            })
                            .child(
                                IconButton::new(
                                    format!("finished-{asin}"),
                                    Icon::CheckmarkCircle,
                                    16.,
                                )
                                .hit_area(30.)
                                .color(theme_ink)
                                .hover_fill(theme_fill)
                                .tooltip(if finished {
                                    "Mark as unfinished"
                                } else {
                                    "Mark as finished"
                                })
                                .aria_label(finish_label)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.set_finished(finish_asin.clone(), !finished, cx)
                                    },
                                )),
                            )
                            .child(
                                IconButton::new(format!("play-{asin}"), Icon::Play, 16.)
                                    .hit_area(30.)
                                    .color(theme_ink)
                                    .hover_fill(theme_fill)
                                    .tooltip("Play")
                                    .aria_label(play_label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.start_player(
                                            key.clone(),
                                            asin.clone(),
                                            download_title.clone(),
                                            cx,
                                        )
                                    })),
                            ),
                    )
                    .into_any_element();
                header.into_iter().chain([row])
            }))
            .into_any_element()
    }
}

fn titles(count: usize) -> String {
    model::format::plural(count as u64, "title")
}
