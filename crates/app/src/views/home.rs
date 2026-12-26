//! Library home and In progress: hero, shelves, progress rows, resume action.
use crate::*;
use gpui_kit::{FocusHandle, Role};
use ui::components::{AccessibleControlExt as _, NavDirection, nav_handles, window_focus_ring};

impl Shell {
    /// A row of covers under a section heading. `resume_key` adds a hover
    /// play button to books in progress.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn shelf(
        &self,
        title: &'static str,
        id: &'static str,
        books: &[&audible::models::LibraryItem],
        cover_side: f32,
        target: Page,
        detail: Option<String>,
        resume_key: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let ring = window_focus_ring(cx);
        let handles = nav_handles(
            gpui_kit::SharedString::from(format!("shelf-nav-{id}")),
            books.len(),
            window,
            cx,
        );
        let mut header = SectionHeader::new(format!("{id}-all"), title).action(
            "See all",
            cx.listener(move |this, _, _, cx| {
                this.page = target;
                this.navigation_generation += 1;
                cx.notify();
            }),
        );
        if let Some(detail) = detail {
            header = header.detail(detail);
        }
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(20.))
                    .children(books.iter().enumerate().map(|(index, item)| {
                        let asin = item.asin.clone();
                        let open_asin = asin.clone();
                        let name = item.title.clone().unwrap_or_else(|| "Untitled".into());
                        let author = item.author_names();
                        let cover = self.listing_cover(
                            &asin,
                            cover_side,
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
                        let resume = resume_key.filter(|_| in_progress).map(|key| {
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
                                .top(px(cover_side - 20. - 34.))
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
                                        .text_color(theme.colors.window),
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
                                .top(px(cover_side - if in_progress { 20. } else { 8. } - 24.))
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
                                    gpui_kit::component::tooltip::Tooltip::new(super::YOUR_FILE)
                                        .build(window, cx)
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
                                handles.get(index),
                            )
                            .arrow_nav(handles.clone(), index, NavDirection::Horizontal, false);
                        let open_button = views::book_menu::on_right_click(card, asin.clone(), cx)
                            .w(px(cover_side))
                            .cursor_pointer()
                            .hover(|style| style.opacity(0.86))
                            .active(|style| style.opacity(0.72))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_book(open_asin.clone(), cx)
                            }))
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
                                                            (percent / 100.).clamp(0., 1.) as f32,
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
                                    .type_style(ui::text::CAPTION_MEDIUM)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .mt(px(2.))
                                    .truncate()
                                    .type_style(ui::text::FOOTNOTE.tabular())
                                    .text_color(theme.colors.ink_secondary)
                                    .child(detail),
                            );
                        div()
                            .relative()
                            .group(group)
                            .w(px(cover_side))
                            .flex_none()
                            .child(open_button)
                            .children(your_file)
                            .children(resume)
                    })),
            )
            .into_any_element()
    }

    /// Resumes a book from a shelf: toggles it when it is in the player,
    /// otherwise plays it (from this Mac, or streamed).
    fn resume_book(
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
        handles: Vec<FocusHandle>,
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
                        .child(div().truncate().type_style(ui::text::BOOK_ROW).child(title))
                        .child(
                            super::credits(
                                item,
                                ui::text::BODY,
                                theme.colors.ink_secondary,
                                theme.colors.ink,
                            )
                            .when(self.says_your_file(&item.asin), |credits| {
                                credits.child(
                                    div()
                                        .text_color(theme.colors.ink_secondary)
                                        .child(super::YOUR_FILE),
                                )
                            })
                            .mt(px(3.)),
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
        let listening = library.in_progress();
        let recent: Vec<_> = library.items.iter().take(8).collect();
        let mut view = div().flex().flex_col().gap(px(40.));
        if let Some(item) = listening.first() {
            let details_asin = item.asin.clone();
            let chapters_asin = item.asin.clone();
            let title = item.title.clone().unwrap_or_else(|| "Untitled".into());
            let cover = self.listing_cover(
                &item.asin,
                220.,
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
                    .gap(px(36.))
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
                                    .mt(px(8.))
                                    .type_style(ui::text::BOOK_DISPLAY)
                                    .child(title),
                            )
                            .child(
                                super::credits(
                                    item,
                                    ui::text::CALLOUT,
                                    color,
                                    cx.theme().colors.ink,
                                )
                                .when(self.says_your_file(&item.asin), |credits| {
                                    credits.child(div().text_color(color).child(super::YOUR_FILE))
                                })
                                .mt(px(8.)),
                            )
                            .child(
                                div()
                                    .mt(px(18.))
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
                            .child(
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
                                    .child(Button::new("hero-details").label("Details").on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.open_book(chapters_asin.clone(), cx)
                                        }),
                                    )),
                            ),
                    ),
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
                view = view.child(self.shelf(
                    "Still listening",
                    "listening",
                    &others.iter().take(6).copied().collect::<Vec<_>>(),
                    160.,
                    Page::Progress,
                    Some(summary),
                    Some(&library.account_key),
                    window,
                    cx,
                ));
            }
        }
        view = view.child(self.shelf(
            "Added recently",
            "recent",
            &recent,
            118.,
            Page::AllBooks,
            None,
            None,
            window,
            cx,
        ));
        view.into_any_element()
    }

    pub(crate) fn progress_view(
        &self,
        library: &backend::Library,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let color = cx.theme().colors.ink_secondary;
        let hairline = cx.theme().colors.hairline;
        let items: Vec<_> = library
            .items
            .iter()
            .filter(|item| book_progress(item).unwrap_or(0.) > 0. && !book_finished(item))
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
                        .type_style(ui::text::BODY)
                        .text_color(color)
                        .child(model::format::library_summary(
                            items.len(),
                            self.listening_left(remaining),
                        )),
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
