//! The Now Playing screen.
use crate::*;
use gpui_kit::Role;
use ui::components::{AccessibleControlExt as _, field_focus_ring};

impl Shell {
    pub(crate) fn player_view(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(active) = &self.player else {
            return div().into_any_element();
        };
        if self
            .completed
            .as_ref()
            .is_some_and(|done| done.asin == active.asin)
            && let Some(view) = self.completed_view(window, cx)
        {
            return view;
        }
        let compact = f32::from(window.viewport_size().width) < 1000.;
        let cover_size = if compact { 190. } else { 320. };
        let content_gap = if compact { 24. } else { 64. };
        let gutter = if compact { 24. } else { 56. };
        // Content, progress and the control bar share one centred column, so
        // their edges line up.
        let measure = cover_size + content_gap + 560.;
        let book = match &self.account {
            Account::Ready(library) => library.find(&active.asin),
            _ => None,
        };
        let subtitle = book.and_then(|item| item.subtitle.clone());
        let image = self.covers.get(&active.asin).cloned();
        let palette = cx
            .theme()
            .book_palette(self.palettes.get(&active.asin).copied());
        let timeline = active.timeline();
        let fraction = timeline.fraction();
        let search_field_open = self.transcript_search_is_open(window, cx);
        // The bar is the chapter: time into it on the left, time left in it
        // on the right, and underneath, when it ends on the clock (at the
        // current speed) and how much of the book is left.
        let time = model::format::clock(timeline.elapsed());
        // Time left reads in listening time: at 2× an hour of audio is half
        // an hour away.
        let rate = active.player.rate();
        let chapter_left = model::format::at_speed(timeline.remaining(), rate);
        let chapter_countdown = model::format::countdown(chapter_left);
        let ends = ends_at(chapter_left);
        let book_left =
            model::format::book_left_long(model::format::at_speed(timeline.book_remaining(), rate));
        let progress_note = if active.player.is_buffering() {
            "Loading…".to_string()
        } else if timeline.chapter.is_some() {
            format!("Chapter ends at {ends} · {}", lowercase_first(&book_left))
        } else {
            format!("Ends at {ends}")
        };
        let title = active.title.clone();
        let cover = |side: f32| {
            Cover::new(
                image
                    .clone()
                    .map(gpui_kit::ImageSource::from)
                    .unwrap_or_else(|| gpui_kit::ImageSource::from("")),
                CoverSize::Square(side),
                ui::metrics::radius::COVER_LARGE,
            )
            .alt("now-playing-cover", format!("Cover of {title}"))
            .elevation(Elevation::CoverStage)
        };
        let weak = cx.entity().downgrade();
        let scrubber = Scrubber::new(
            "full-player-seek",
            fraction,
            ScrubberColors::field(&palette, true),
        )
        .hit_area(24.)
        .aria_label("Chapter progress")
        .aria_value(format!("{time} elapsed, {chapter_countdown} remaining"))
        .on_seek({
            let timeline = timeline.clone();
            move |value, _, cx| {
                let target = timeline.book_fraction(value);
                let _ = weak.update(cx, |this, cx| this.seek_fraction(target, cx));
            }
        });
        let field_pill = ChipStyle::Outline {
            outline: palette.on_field_track,
            content: palette.on_field,
        };
        let field_pill_muted = ChipStyle::Outline {
            outline: palette.on_field_track,
            content: palette.on_field_muted,
        };
        let volume_weak = cx.entity().downgrade();
        let volume_level = active.player.volume();
        let volume_control = Scrubber::new(
            "full-volume",
            volume_level,
            ScrubberColors::field(&palette, false),
        )
        .aria_label("Volume")
        .aria_value(format!("{}%", (volume_level * 100.0).round() as u32))
        .on_seek(move |volume, _, cx| {
            let _ = volume_weak.update(cx, |this, cx| this.set_volume(volume, cx));
        });
        let downloading = self.download.as_ref().map(|download| {
            let event = download
                .event
                .lock()
                .map(|event| *event)
                .unwrap_or(audible::DownloadEvent::Licensing);
            let (stage, detail, _) = download_display(event);
            format!("{stage}: {} · {detail}", download.title)
        });
        let radii = gpui_kit::component::window_corner_radii(window, cx);
        let stage = div()
            .size_full()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            // Now Playing renders outside the window frame, so it handles
            // the text size shortcuts itself.
            .on_action(
                cx.listener(|this, _: &ReadAlongLarger, _, cx| this.step_read_along_size(1, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ReadAlongSmaller, _, cx| this.step_read_along_size(-1, cx)),
            )
            .flex()
            .flex_col()
            .font_family(ui::typography::family::UI)
            .bg(linear_gradient(
                180.,
                linear_color_stop(palette.field, 0.),
                linear_color_stop(palette.field_deep, 1.),
            ))
            .text_color(palette.on_field)
            .child({
                let header = div()
                    .relative()
                    .h(px(52.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .pl(px(if cfg!(target_os = "macos") { 84. } else { 20. }))
                    .pr(px(20.))
                    .gap(px(10.))
                    .children(timeline.chapter.as_ref().map(|(index, name)| {
                        let (number, total) = active.chapter_number(*index);
                        // The name truncates; "21 of 30" never does.
                        let trigger = div()
                            .id("current-chapter")
                            .min_w_0()
                            .h(px(ui::metrics::size::POPUP))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded(px(ui::metrics::radius::POPUP))
                            .bg(palette.on_field_track)
                            .cursor_pointer()
                            .hover(|style| style.opacity(0.86))
                            .type_style(ui::text::BODY_MEDIUM)
                            .text_color(palette.on_field)
                            .child(
                                ui::icon(Icon::Chapters)
                                    .flex_none()
                                    .size(px(ui::metrics::icon::MEDIUM))
                                    .text_color(palette.on_field_muted),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(chapter_name(name).to_string()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(palette.on_field_muted)
                                    .child(format!("{number} of {total}")),
                            );
                        let picker = div()
                            .max_w(px(if compact { 300. } else { 460. }))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(self.chapter_picker(
                                "current-chapter-menu",
                                gpui_kit::Anchor::TopCenter,
                                menus::PickerColors::field(&palette),
                                trigger,
                                window,
                                cx,
                            ))
                            // Search the transcript and chapter names,
                            // beside the chapter it searches; only
                            // while read along is showing.
                            .when(self.read_along_open && !search_field_open, |row| {
                                row.child(
                                    div()
                                        .id("open-transcript-search")
                                        .flex_none()
                                        .size(px(ui::metrics::size::POPUP))
                                        .rounded(px(ui::metrics::radius::POPUP))
                                        .bg(palette.on_field_track)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .accessible_control(
                                            Role::Button,
                                            "Search transcript and chapters",
                                            field_focus_ring(&palette),
                                            None,
                                            None,
                                        )
                                        .cursor_pointer()
                                        .hover(|style| style.opacity(0.86))
                                        .child(
                                            ui::icon(Icon::Search)
                                                .size(px(ui::metrics::icon::MEDIUM))
                                                .text_color(palette.on_field_muted),
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.open_transcript_search(window, cx);
                                        })),
                                )
                            });
                        #[cfg(any(target_os = "windows", target_os = "linux"))]
                        let picker = chrome::no_drag(picker);
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(picker)
                    }))
                    .child({
                        let back = div().child(
                            BackLink::new("player-back", self.back_label())
                                .color(palette.on_field_muted)
                                .focus_ring_color(field_focus_ring(&palette))
                                .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                        );
                        #[cfg(any(target_os = "windows", target_os = "linux"))]
                        let back = chrome::no_drag(back);
                        back
                    })
                    .child(div().flex_1().min_w_0())
                    .children(book.filter(|item| item.pdf_url.is_some()).map(|item| {
                        let asin = item.asin.clone();
                        let title = active.title.clone();
                        let pdf = div().child(
                            IconButton::new("open-pdf", Icon::Pdf, 18.)
                                .hit_area(28.)
                                .color(palette.on_field_muted)
                                .focus_ring_color(field_focus_ring(&palette))
                                .hover_fill(palette.on_field_track)
                                .tooltip("Companion PDF")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_book_pdf(asin.clone(), title.clone(), cx);
                                })),
                        );
                        #[cfg(any(target_os = "windows", target_os = "linux"))]
                        let pdf = chrome::no_drag(pdf);
                        pdf
                    }))
                    .child({
                        let mini = div().child(
                            IconButton::new("open-mini", Icon::Pip, 17.)
                                .hit_area(28.)
                                .color(palette.on_field_muted)
                                .focus_ring_color(field_focus_ring(&palette))
                                .hover_fill(palette.on_field_track)
                                .tooltip("Open mini player")
                                .on_click(cx.listener(|this, _, _, cx| this.open_mini_player(cx))),
                        );
                        #[cfg(any(target_os = "windows", target_os = "linux"))]
                        let mini = chrome::no_drag(mini);
                        mini
                    });
                #[cfg(any(target_os = "windows", target_os = "linux"))]
                let header = chrome::drag_surface(header.pr(px(158.)));
                header
            })
            .children(
                self.place_question(Some(palette), cx)
                    .map(|question| question.mx(px(if compact { 24. } else { 56. })).mt(px(8.))),
            )
            .children(self.download_notice.as_ref().map(|message| {
                div()
                    .id("player-status-notice")
                    .role(Role::Alert)
                    .aria_label(message.clone())
                    .mx(px(if compact { 24. } else { 56. }))
                    .mt(px(8.))
                    .px(px(14.))
                    .py(px(9.))
                    .rounded(px(8.))
                    .bg(palette.on_field_track)
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_style(ui::text::CAPTION)
                            .text_color(palette.on_field)
                            .child(message.clone()),
                    )
                    .child(
                        IconButton::new("dismiss-player-status", Icon::Cancel, 14.)
                            .hit_area(24.)
                            .color(palette.on_field_muted)
                            .focus_ring_color(field_focus_ring(&palette))
                            .hover_fill(palette.on_field_track)
                            .tooltip("Dismiss")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.download_notice = None;
                                cx.notify();
                            })),
                    )
            }))
            .children(downloading.map(|message| {
                div()
                    .mx(px(if compact { 24. } else { 56. }))
                    .mt(px(8.))
                    .type_style(ui::text::CAPTION)
                    .text_color(palette.on_field_muted)
                    .child(message)
            }))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(gutter))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(if self.read_along_open {
                        // Cover, title and credits on the left; the transcript
                        // fills the right, top-aligned with the cover.
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .max_w(px(measure))
                            .pt(px(28.))
                            .flex()
                            .gap(px(content_gap))
                            .child(
                                div()
                                    .w(px(cover_size))
                                    .flex_none()
                                    .flex()
                                    .flex_col()
                                    .child(cover(cover_size))
                                    .child(
                                        div()
                                            .id("player-title")
                                            .role(Role::Heading)
                                            .aria_level(1)
                                            .aria_label(title.clone())
                                            .mt(px(24.))
                                            .type_style(ui::text::BOOK_TITLE)
                                            .child(title.clone()),
                                    )
                                    .children(book.map(|item| {
                                        super::credits(
                                            item,
                                            ui::text::CALLOUT,
                                            palette.on_field_muted,
                                            palette.on_field,
                                        )
                                        .mt(px(6.))
                                    })),
                            )
                            .child({
                                let search_bar = search_field_open.then(|| {
                                    let query = self.transcript_search.read(cx).value();
                                    let query = query.trim();
                                    let match_count = if query.is_empty() {
                                        None
                                    } else {
                                        self.read_along.as_ref().and_then(|read| {
                                            let job = read.job.lock().ok()?;
                                            Some(
                                                transcript_matches(&job.lines, query).len()
                                                    + chapter_matches(&active.chapters, query)
                                                        .len(),
                                            )
                                        })
                                    };
                                    self.transcript_search_bar(&palette, match_count, window, cx)
                                });
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .flex()
                                    .flex_col()
                                    .children(search_bar)
                                    .child(
                                        // The hover fill hangs 8pt outside the text, so
                                        // the text lines up with the column edge.
                                        div().flex_1().min_w_0().min_h_0().ml(px(-8.)).child(
                                            read_along_list(
                                                self,
                                                ReadAlongPlace::NowPlaying,
                                                &palette,
                                                cx.entity().downgrade(),
                                                window,
                                                cx,
                                            ),
                                        ),
                                    )
                            })
                    } else {
                        // Cover and the book's name side by side, centred.
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .max_w(px(measure))
                            .flex()
                            .items_center()
                            .gap(px(content_gap))
                            .child(cover(cover_size))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .max_w(px(560.))
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .id("player-title")
                                            .role(Role::Heading)
                                            .aria_level(1)
                                            .aria_label(title.clone())
                                            .type_style(if compact {
                                                ui::text::BOOK_TITLE
                                            } else {
                                                ui::text::BOOK_DISPLAY
                                            })
                                            .child(title.clone()),
                                    )
                                    .children(subtitle.map(|subtitle| {
                                        div()
                                            .mt(px(12.))
                                            .type_style(ui::text::LEAD)
                                            .text_color(palette.on_field_muted)
                                            .child(subtitle)
                                    }))
                                    .children(book.map(|item| {
                                        super::credits(
                                            item,
                                            ui::text::LEAD,
                                            palette.on_field_muted,
                                            palette.on_field,
                                        )
                                        .mt(px(10.))
                                    })),
                            )
                    })
                    .child(
                        // Progress sits right above the controls: time in, when
                        // the chapter ends, time left in it.
                        div()
                            .flex_none()
                            .w_full()
                            .max_w(px(measure))
                            .mt(px(25.))
                            .child(scrubber)
                            .child(
                                div()
                                    .flex()
                                    .gap(px(14.))
                                    .type_style(ui::text::CAPTION.tabular())
                                    .text_color(palette.on_field_muted)
                                    .child(div().flex_none().child(time))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .justify_center()
                                            .child(div().min_w_0().truncate().child(progress_note)),
                                    )
                                    .child(div().flex_none().child(chapter_countdown)),
                            ),
                    )
                    .child(self.player_dock(
                        compact,
                        measure,
                        &palette,
                        field_pill,
                        field_pill_muted,
                        volume_control,
                        window,
                        cx,
                    )),
            );
        // The player rises into place; reduced motion shows it immediately.
        if cx.reduce_motion() {
            return stage.into_any_element();
        }
        gpui_kit::base::animation::EffectTransition::new(std::time::Duration::from_millis(220))
            .slide_y(px(12.), px(0.))
            .fade(0.88, 1.0)
            .apply(
                stage.relative(),
                format!("player-enter-{}", self.navigation_generation),
            )
            .into_any_element()
    }
}

impl Shell {
    /// The control bar: speed, sleep and read along on the left, the transport
    /// in the middle, bookmark and volume on the right.
    #[allow(clippy::too_many_arguments)]
    fn player_dock(
        &self,
        compact: bool,
        measure: f32,
        palette: &ui::theme::BookPalette,
        field_pill: ChipStyle,
        field_pill_muted: ChipStyle,
        volume_control: Scrubber,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let Some(active) = &self.player else {
            return div();
        };
        let playing = active.player.is_playing();
        let speed = active.player.rate();
        let sleep_off = matches!(self.sleep, SleepTimer::Off);
        // In a narrow window Sleep and Read along drop their labels so the
        // left cluster never runs into the transport.
        let mut sleep_chip = Chip::new("full-sleep")
            .icon(
                Icon::Moon,
                if sleep_off {
                    palette.on_field_muted
                } else {
                    palette.on_field
                },
            )
            .height(ui::metrics::size::FIELD_PILL)
            .style(if sleep_off {
                field_pill_muted
            } else {
                field_pill
            });
        if !compact {
            sleep_chip = sleep_chip.label(self.sleep.chip_label(std::time::Instant::now()));
        }
        // Read along keeps the pill shape in both states: muted when off,
        // filled when on.
        let (read_style, read_content) = if self.read_along_open {
            (
                ChipStyle::OutlineSelected {
                    fill: palette.on_field_track,
                    content: palette.on_field,
                },
                palette.on_field,
            )
        } else {
            (field_pill_muted, palette.on_field_muted)
        };
        let mut read_chip = Chip::new("show-read-along")
            .aria_label("Read along")
            .toggled(self.read_along_open)
            .icon(Icon::Subtitle, read_content)
            .height(ui::metrics::size::FIELD_PILL)
            .style(read_style)
            .on_click(cx.listener(|this, _, _, cx| {
                this.read_along_open = !this.read_along_open;
                if this.read_along_open {
                    this.ensure_read_along(cx);
                }
                cx.notify();
            }));
        if !compact {
            read_chip = read_chip.label("Read along");
        }
        div()
            .h(px(112.))
            .flex_none()
            .w_full()
            .max_w(px(measure))
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        self.speed_picker(
                            "full-speed-menu",
                            gpui_kit::Anchor::BottomLeft,
                            menus::PickerColors::field(palette),
                            Chip::new("full-speed")
                                .label(model::format::speed(speed))
                                .height(ui::metrics::size::FIELD_PILL)
                                .style(field_pill)
                                .text(ui::text::BODY_MEDIUM),
                            window,
                            cx,
                        ),
                    )
                    .child(self.sleep_picker(
                        "full-sleep-menu",
                        gpui_kit::Anchor::BottomLeft,
                        menus::PickerColors::field(palette),
                        sleep_chip,
                        window,
                        cx,
                    ))
                    .child(read_chip),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(if compact { 24. } else { 40. }))
                    .child(
                        IconButton::new("full-back30", Icon::Back30, 32.)
                            .hit_area(40.)
                            .color(palette.on_field)
                            .focus_ring_color(field_focus_ring(palette))
                            .tooltip("Back 30 seconds")
                            .on_click(cx.listener(|this, _, _, cx| this.skip(-30., cx))),
                    )
                    .child(
                        Button::new("full-play")
                            .aria_label(if playing { "Pause" } else { "Play" })
                            .icon(if playing { Icon::Pause } else { Icon::Play })
                            .variant(ButtonVariant::LightLarge(*palette))
                            .shape(ButtonShape::Circle {
                                diameter: 72.,
                                icon: 26.,
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_playback(cx))),
                    )
                    .child(
                        IconButton::new("full-forward30", Icon::Forward30, 32.)
                            .hit_area(40.)
                            .color(palette.on_field)
                            .focus_ring_color(field_focus_ring(palette))
                            .tooltip("Forward 30 seconds")
                            .on_click(cx.listener(|this, _, _, cx| this.skip(30., cx))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(18.))
                    // Read along's view menu (text size, where the spoken line
                    // sits, lines ahead) sits on this side: with a sleep
                    // timer's label the left side had no room and ran into the
                    // transport.
                    .when(self.read_along_open, |el| {
                        let font_family = cx.theme().settings.read_along_font_family();
                        el.child(self.read_along_view_picker(
                            "read-along-view-menu",
                            gpui_kit::Anchor::BottomRight,
                            menus::PickerColors::field(palette),
                            read_along_view_trigger(palette, font_family),
                            window,
                            cx,
                        ))
                    })
                    .children(
                        active
                            .is_streaming()
                            .then(|| {
                                self.download_icon_in(
                                    "full",
                                    &active.account_key,
                                    &active.asin,
                                    &active.title,
                                    (
                                        palette.on_field_muted,
                                        palette.on_field_muted,
                                        palette.on_field_track,
                                    ),
                                    cx,
                                )
                            })
                            .flatten(),
                    )
                    .child(
                        IconButton::new("add-bookmark", Icon::BookmarkAdd, 18.)
                            .hit_area(28.)
                            .color(palette.on_field_muted)
                            .focus_ring_color(field_focus_ring(palette))
                            .hover_fill(palette.on_field_track)
                            .tooltip("Add bookmark")
                            .on_click(cx.listener(|this, _, _, cx| this.add_current_bookmark(cx))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                ui::icon(Icon::VolumeLow)
                                    .flex_none()
                                    .size(px(18.))
                                    .text_color(palette.on_field_muted),
                            )
                            .child(
                                div()
                                    .w(px(if compact { 72. } else { 96. }))
                                    .child(volume_control),
                            ),
                    ),
            )
    }
}

impl Shell {
    /// Search bar above the Now Playing transcript for jumping to matching lines.
    fn transcript_search_bar(
        &self,
        palette: &ui::theme::BookPalette,
        match_count: Option<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let palette = *palette;
        self.transcript_search.update(cx, |state, _| {
            state.set_editor_style(gpui_kit::base::input::InputEditorStyle {
                foreground: palette.on_field,
                muted_foreground: palette.on_field_muted,
                selection: palette.on_field.opacity(0.28),
                caret: palette.on_field,
                ..Default::default()
            });
        });
        let focused =
            gpui_kit::Focusable::focus_handle(&self.transcript_search, cx).is_focused(window);
        let searching = match_count.is_some();
        let count_label = match_count.map(|count| match count {
            0 => "No matches".to_string(),
            1 => "1 match".to_string(),
            n => format!("{n} matches"),
        });
        div()
            .id("transcript-search-bar")
            .flex_none()
            .mb(px(14.))
            .h(px(36.))
            .px(px(12.))
            .rounded(px(10.))
            .bg(palette.on_field_track)
            .border_1()
            .border_color(if focused {
                palette.on_field_muted.opacity(0.6)
            } else {
                palette.on_field_track
            })
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_text()
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(
                    &gpui_kit::Focusable::focus_handle(&this.transcript_search, cx),
                    cx,
                );
            }))
            .child(
                ui::icon(Icon::Search)
                    .flex_none()
                    .size(px(14.))
                    .text_color(if focused {
                        palette.on_field
                    } else {
                        palette.on_field_muted
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .type_style(ui::text::BODY)
                    .text_color(palette.on_field)
                    .child(
                        gpui_kit::component::input::Input::new(&self.transcript_search)
                            .appearance(false)
                            .aria_label("Search transcript and chapters"),
                    ),
            )
            .children(count_label.map(|label| {
                div()
                    .flex_none()
                    .type_style(ui::text::CAPTION.tabular())
                    .text_color(palette.on_field_muted)
                    .child(label)
            }))
            .when(!searching, |bar| {
                bar.child(
                    div()
                        .flex_none()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(5.))
                        .bg(palette.on_field_track)
                        .type_style(ui::text::FOOTNOTE)
                        .text_color(palette.on_field_muted)
                        .child(if cfg!(target_os = "macos") {
                            "⌘F"
                        } else {
                            "Ctrl+F"
                        }),
                )
            })
            .child(
                IconButton::new("close-transcript-search", Icon::Cancel, 13.)
                    .hit_area(24.)
                    .color(palette.on_field_muted)
                    .focus_ring_color(field_focus_ring(&palette))
                    .hover_fill(palette.on_field_track)
                    .tooltip("Close search")
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_transcript_search(window, cx);
                    })),
            )
    }

    fn transcript_search_is_open(&self, window: &Window, cx: &Context<Self>) -> bool {
        let has_transcript_lines = self
            .read_along
            .as_ref()
            .is_some_and(|read| read.job.lock().is_ok_and(|job| !job.lines.is_empty()));
        transcript_search_open(
            self.read_along_open,
            has_transcript_lines,
            &self.transcript_search.read(cx).value(),
            gpui_kit::Focusable::focus_handle(&self.transcript_search, cx).is_focused(window),
        )
    }

    pub(crate) fn toggle_transcript_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.transcript_search_is_open(window, cx) {
            self.close_transcript_search(window, cx);
        } else {
            self.open_transcript_search(window, cx);
        }
    }

    /// Opens read along if needed and puts the cursor in its search field.
    pub(crate) fn open_transcript_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.read_along_open {
            self.read_along_open = true;
            self.ensure_read_along(cx);
        }
        window.focus(
            &gpui_kit::Focusable::focus_handle(&self.transcript_search, cx),
            cx,
        );
        cx.notify();
    }

    /// Clears the transcript search and closes it back to the top bar icon;
    /// read along follows playback again.
    pub(crate) fn close_transcript_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.transcript_search
            .update(cx, |state, cx| state.clean(window, cx));
        self.transcript_match_cursor = None;
        self.read_along_follow.recenter();
        window.blur(cx);
        cx.notify();
    }

    /// Makes the read along text `delta` steps larger and saves it.
    pub(crate) fn step_read_along_size(&mut self, delta: i8, cx: &mut Context<Self>) {
        let current = cx.theme().settings.clone();
        let next = current.with_read_along_step(delta);
        if next != current {
            self.apply_appearance(next, cx);
            // Every line changes height, which moves the spoken one away.
            self.read_along_follow.recenter();
            self.mini_follow.recenter();
        }
    }

    /// Changes the typeface used for read along lines and saves it.
    pub(crate) fn set_read_along_font(
        &mut self,
        family: gpui_kit::SharedString,
        cx: &mut Context<Self>,
    ) {
        let trimmed = family.trim();
        let normalized = if trimmed.is_empty() {
            gpui_kit::SharedString::new_static(ui::typography::family::BOOK)
        } else {
            gpui_kit::SharedString::from(trimmed.to_owned())
        };
        let current = cx.theme().settings.clone();
        let already_first = self
            .recent_fonts
            .first()
            .is_some_and(|first| first.eq_ignore_ascii_case(normalized.as_ref()));
        if !already_first {
            fonts::push_recent_font(&mut self.recent_fonts, normalized.as_ref());
            let snapshot = self.recent_fonts.clone();
            cx.background_spawn(async move {
                fonts::save_recent_fonts(&snapshot);
            })
            .detach();
        }
        if current.read_along_font == normalized {
            cx.notify();
            return;
        }
        self.apply_appearance(
            ui::ThemeSettings {
                read_along_font: normalized,
                ..current
            },
            cx,
        );
        self.read_along_follow.recenter();
        self.mini_follow.recenter();
    }

    /// Moves where read along holds the spoken line, and saves it.
    pub(crate) fn set_read_along_anchor(
        &mut self,
        anchor: ui::theme::ReadAlongAnchor,
        cx: &mut Context<Self>,
    ) {
        let current = cx.theme().settings.clone();
        if current.read_along_anchor == anchor {
            return;
        }
        self.apply_appearance(
            ui::ThemeSettings {
                read_along_anchor: anchor,
                ..current
            },
            cx,
        );
        // Scroll to the new place now, and again once the list has been laid
        // out with its new padding.
        self.read_along_follow.recenter();
        self.mini_follow.recenter();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(60))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.read_along_follow.recenter();
                this.mini_follow.recenter();
                this.follow_read_along(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Switches read along between whole sentences and word by word, and saves it.
    pub(crate) fn set_read_along_word_by_word(&mut self, on: bool, cx: &mut Context<Self>) {
        let current = cx.theme().settings.clone();
        if current.read_along_word_by_word == on {
            return;
        }
        self.apply_appearance(
            ui::ThemeSettings {
                read_along_word_by_word: on,
                ..current
            },
            cx,
        );
        // The lines are made as the transcript loads, so load it again.
        transcript::set_word_by_word(on);
        self.retry_read_along(cx);
    }

    /// Sets how the lines ahead of the spoken one draw, and saves it.
    pub(crate) fn set_read_along_ahead(
        &mut self,
        ahead: ui::theme::ReadAlongAhead,
        cx: &mut Context<Self>,
    ) {
        let current = cx.theme().settings.clone();
        if current.read_along_ahead != ahead {
            self.apply_appearance(
                ui::ThemeSettings {
                    read_along_ahead: ahead,
                    ..current
                },
                cx,
            );
        }
    }
}

/// The trigger for read along's view menu: "Aa" in the active read along face,
/// in the field pill the dock's other controls use.
fn read_along_view_trigger(
    palette: &ui::theme::BookPalette,
    font_family: gpui_kit::SharedString,
) -> gpui_kit::Div {
    div()
        .h(px(ui::metrics::size::FIELD_PILL))
        .px(px(12.))
        .flex_none()
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(palette.on_field_track)
        .cursor_pointer()
        .hover(|style| style.bg(palette.on_field_track))
        .font_family(font_family)
        .text_color(palette.on_field)
        .child(div().text_size(px(17.)).child("A"))
        .child(div().text_size(px(13.)).child("a"))
}

fn transcript_search_open(
    read_along_open: bool,
    has_transcript_lines: bool,
    query: &str,
    focused: bool,
) -> bool {
    read_along_open && has_transcript_lines && (focused || !query.trim().is_empty())
}

/// Audible's chapter titles often repeat their own number ("13. Increase
/// Your Surface Area for Luck"), which disagrees with the position count
/// beside it. Drops a leading "13. ", "13: " or "13 - ".
fn chapter_name(name: &str) -> &str {
    let rest = name.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() == name.len() {
        return name;
    }
    [". ", ": ", " - ", ") "]
        .iter()
        .find_map(|sep| rest.strip_prefix(sep))
        .map(str::trim_start)
        .filter(|rest| !rest.is_empty())
        .unwrap_or(name)
}

/// The wall-clock time `remaining` listening time from now: "9:32 PM".
fn ends_at(remaining: std::time::Duration) -> String {
    use chrono::Timelike;
    let seconds = remaining.as_secs_f64();
    let at = chrono::Local::now() + chrono::Duration::seconds(seconds.round() as i64);
    model::format::time_of_day(model::book::TimeOfDay {
        hour: at.hour() as u8,
        minute: at.minute() as u8,
    })
}

/// "About 2 hours left in the book" → "about 2 hours left in the book".
fn lowercase_first(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_lowercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Where a transcript is shown; each place keeps its own scroll and style.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadAlongPlace {
    NowPlaying,
    MiniPlayer,
}

/// The read-along transcript: the spoken line bright, the rest soft,
/// following playback. Click a line to jump there.
///
/// Word by word, sentences are broken into short lines, the spoken line
/// fills in word by word as it is read, and lines recede the further they are
/// from it. Otherwise each sentence is a line, and only the mini player fills
/// it in. Scrolling by hand holds the list still for a
/// moment and brings every line up.
///
/// With lines ahead set to "Hide until read", lines not yet read are veiled in a still
/// grain the shape of their words, and uncover as they are spoken. Search
/// results always show their text: searching is asking to see it.
pub(crate) fn read_along_list(
    shell: &Shell,
    place: ReadAlongPlace,
    palette: &ui::theme::BookPalette,
    entity: gpui_kit::WeakEntity<Shell>,
    window: &Window,
    cx: &gpui_kit::App,
) -> gpui_kit::AnyElement {
    let mini = place == ReadAlongPlace::MiniPlayer;
    let follow = if mini {
        &shell.mini_follow
    } else {
        &shell.read_along_follow
    };
    let reduce_motion = cx.reduce_motion();
    let settings = cx.theme().settings.clone();
    // The mini player is too small for the largest sizes: a sentence would be
    // taller than the window.
    let text_scale = if mini {
        settings.read_along_scale().min(1.5)
    } else {
        settings.read_along_scale()
    };
    let word_by_word = settings.read_along_word_by_word;
    let font_family = settings.read_along_font_family();
    let message = |text: &str| {
        div()
            .type_style(ui::text::BODY)
            .text_color(palette.on_field_muted)
            .child(device_copy(text))
            .into_any_element()
    };
    let Some(active) = &shell.player else {
        return div().into_any_element();
    };
    // An outlined action under a message: Download, Try again.
    let action = |id: &'static str, label: &'static str, glyph: Icon| {
        Chip::new(id)
            .label(label)
            .icon(glyph, palette.on_field)
            .height(ui::metrics::size::POPUP)
            .style(ChipStyle::Outline {
                outline: palette.on_field_track,
                content: palette.on_field,
            })
    };
    let with_action = |text: &str, chip: Chip| {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(14.))
            .child(message(text))
            .child(chip)
            .into_any_element()
    };
    if !active.is_streaming()
        && backend::downloaded_path(&active.account_key, &active.asin).is_none()
    {
        // Read along needs the audio on this Mac; offer the download here
        // and start transcribing once it lands.
        return match &shell.download {
            Some(download) if download.asin == active.asin => {
                message("Downloading this book. Read along starts when it’s on this Mac.")
            }
            Some(_) => message(
                "Read along works for books downloaded to this Mac. You can download this one when the current download finishes.",
            ),
            None => {
                let key = active.account_key.clone();
                let asin = active.asin.clone();
                let title = active.title.clone();
                let entity = entity.clone();
                with_action(
                    "Read along works for books downloaded to this Mac.",
                    action("read-along-download", "Download", Icon::Download).on_click(
                        move |_, _, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.download(key.clone(), asin.clone(), title.clone(), cx)
                            });
                        },
                    ),
                )
            }
        };
    }
    let Some(read) = &shell.read_along else {
        return transcript_placeholder("Getting ready", palette, mini, reduce_motion);
    };
    let Ok(job) = read.job.lock() else {
        return div().into_any_element();
    };
    match &job.phase {
        transcript::Phase::Checking if job.lines.is_empty() => {
            return transcript_placeholder("Getting ready", palette, mini, reduce_motion);
        }
        transcript::Phase::NeedsModel => {
            let language = transcript::speech_name(read.locale);
            let engine = transcript::engine(read.locale);
            let whisper = engine == transcript::Engine::Whisper;
            // A pack of its own language, where that's what read along needs.
            let pack =
                crate::packs::pack_for(read.locale).filter(|_| engine == transcript::Engine::Pack);
            let chip = |id: &'static str, label: String| {
                Chip::new(id)
                    .label(label)
                    .icon(Icon::Download, palette.on_field)
                    .height(ui::metrics::size::POPUP)
                    .style(ChipStyle::Outline {
                        outline: palette.on_field_track,
                        content: palette.on_field,
                    })
            };
            // The other engine, for a listener who'd rather not download
            // this one: Whisper, or back to Apple's where it knows the
            // language and Whisper was picked on purpose.
            let switch = |id: &'static str, label: &'static str, to: transcript::Preference| {
                let entity = entity.clone();
                Chip::new(id)
                    .label(label)
                    .icon(Icon::Refresh, palette.on_field)
                    .height(ui::metrics::size::POPUP)
                    .style(ChipStyle::Outline {
                        outline: palette.on_field_track,
                        content: palette.on_field,
                    })
                    .on_click(move |_, _, cx| {
                        let _ = entity.update(cx, |this, cx| this.switch_read_along_engine(to, cx));
                    })
            };
            // Where read along uses Whisper, the listener picks the model as
            // they download it: the recommended option appears first.
            let actions = if whisper {
                crate::whisper::Model::choices()
                    .into_iter()
                    .map(|model| {
                        let entity = entity.clone();
                        chip(
                            match model {
                                crate::whisper::Model::Turbo => "download-whisper-turbo",
                                crate::whisper::Model::Small => "download-whisper-small",
                            },
                            model.choice_label(),
                        )
                        .on_click(move |_, _, cx| {
                            let _ = entity
                                .update(cx, |this, cx| this.download_whisper_model(model, cx));
                        })
                    })
                    .collect::<Vec<_>>()
            } else {
                let entity = entity.clone();
                let label = match pack {
                    Some(pack) => format!(
                        "Add {} speech ({} MB)",
                        transcript::language_of(read.locale),
                        pack.megabytes()
                    ),
                    None => format!("Add {language} speech"),
                };
                vec![
                    chip("download-speech-model", label).on_click(move |_, _, cx| {
                        let _ = entity.update(cx, |this, cx| this.download_speech_model(cx));
                    }),
                ]
            };
            let to_whisper = || {
                switch(
                    "read-along-use-whisper",
                    "Use Whisper instead",
                    transcript::Preference::Whisper,
                )
            };
            let to_apple = || {
                switch(
                    "read-along-use-apple",
                    "Use built-in speech instead",
                    transcript::Preference::Apple,
                )
            };
            let apple = transcript::apple_available()
                && transcript::apple_known(read.locale) != Some(false);
            let other = match engine {
                transcript::Engine::Pack if apple => Some(to_apple()),
                transcript::Engine::Pack => crate::whisper::language(read.locale)
                    .is_ok()
                    .then(to_whisper),
                transcript::Engine::Apple => Some(to_whisper()),
                transcript::Engine::Whisper
                    if transcript::preference() == transcript::Preference::Whisper && apple =>
                {
                    Some(to_apple())
                }
                transcript::Engine::Whisper => crate::packs::pack_for(read.locale).map(|_| {
                    switch(
                        "read-along-use-pack",
                        "Use a language pack instead",
                        transcript::Preference::Packs,
                    )
                }),
            };
            return div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(
                    div()
                        .type_style(ui::text::BODY)
                        .text_color(palette.on_field_muted)
                        .child(if whisper {
                            "Read along transcribes on this computer with an open speech model, a one-time download. Fast runs smoothly on most computers; Most accurate is better with accents and names on faster machines. Nothing leaves your computer.".to_string()
                        } else if let Some(pack) = pack {
                            let name = transcript::language_of(read.locale);
                            let reads = if pack.names().len() > 1 {
                                format!(
                                    " This one reads {}.",
                                    crate::packs::title(pack, Some(name))
                                )
                            } else {
                                String::new()
                            };
                            format!(
                                "Read along writes the words down on this computer as you listen, with a small one-time download for the language.{reads} Nothing leaves your computer."
                            )
                        } else {
                            format!(
                                "Read along uses your Mac’s built-in speech recognition. macOS needs to add {language} speech first. It’s a one-time download that macOS keeps. Nothing leaves your Mac."
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .children(actions)
                        .children(other),
                )
                .into_any_element();
        }
        transcript::Phase::Downloading(progress) => {
            return div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .w(px(if mini { 240. } else { 280. }))
                .child(
                    div()
                        .type_style(ui::text::CAPTION.tabular())
                        .text_color(palette.on_field_muted)
                        .child(match transcript::engine(read.locale) {
                            transcript::Engine::Whisper => {
                                format!("Downloading speech model… {:.0}%", progress * 100.)
                            }
                            engine => format!(
                                "Adding {} speech… {:.0}%",
                                match engine {
                                    transcript::Engine::Pack => {
                                        transcript::language_of(read.locale)
                                    }
                                    _ => transcript::speech_name(read.locale),
                                },
                                progress * 100.
                            ),
                        }),
                )
                .child(
                    SegmentedProgress::new(0., *progress, 0.)
                        .colors(palette.on_field, palette.on_field_track),
                )
                .into_any_element();
        }
        transcript::Phase::Fetching(progress) if job.lines.is_empty() => {
            return div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .w(px(if mini { 240. } else { 280. }))
                .child(
                    div()
                        .type_style(ui::text::CAPTION.tabular())
                        .text_color(palette.on_field_muted)
                        .child(format!(
                            "Getting this chapter ready… {:.0}%",
                            progress * 100.
                        )),
                )
                .child(
                    SegmentedProgress::new(0., *progress, 0.)
                        .colors(palette.on_field, palette.on_field_track),
                )
                .into_any_element();
        }
        transcript::Phase::Unsupported(text) if job.lines.is_empty() => {
            return message(text);
        }
        transcript::Phase::Failed(text) if job.lines.is_empty() => {
            let entity = entity.clone();
            return with_action(
                text,
                action("read-along-retry", "Try again", Icon::Refresh).on_click(move |_, _, cx| {
                    let _ = entity.update(cx, |this, cx| this.retry_read_along(cx));
                }),
            );
        }
        transcript::Phase::Transcribing if job.lines.is_empty() => {
            return transcript_placeholder(
                "Transcribing this chapter",
                palette,
                mini,
                reduce_motion,
            );
        }
        _ => {}
    }
    let position = active.player.position();
    let duration = active.player.duration().max(1.);
    // The line the list last moved to, so the highlight and the scroll set off
    // together; worked out afresh after a jump or when lines were added above.
    let current = follow
        .followed
        .filter(|at| follow.prepended_seen == job.prepended && *at < job.lines.len())
        .or_else(|| {
            let ahead = playback::spoken_lead(active);
            transcript::current_line(&job.lines, position + ahead)
        });
    let still_working = job.phase == transcript::Phase::Transcribing;
    let query = if mini {
        String::new()
    } else {
        shell.transcript_search.read(cx).value().trim().to_string()
    };
    if !query.is_empty() {
        let chapter_start = active.whole_chapter_bounds().map_or(0., |(start, _)| start);
        let matches = transcript_matches(&job.lines, &query);
        let chapter_hits = chapter_matches(&active.chapters, &query);
        if matches.is_empty() && chapter_hits.is_empty() {
            return div()
                .px(px(8.))
                .pt(px(8.))
                .type_style(ui::text::BODY)
                .text_color(palette.on_field_muted)
                .child(if still_working {
                    ShimmerText::new("No matches yet — still transcribing…").into_any_element()
                } else {
                    "No matches in this chapter.".into_any_element()
                })
                .into_any_element();
        }
        let mut results = div()
            .id("read-along-search")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&shell.transcript_search_scroll)
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(4.))
            .pb(px(120.));
        let group_label = |label: &'static str| {
            div()
                .px(px(8.))
                .pt(px(4.))
                .type_style(ui::text::CAPTION)
                .text_color(palette.on_field_muted)
                .child(label)
        };
        // Chapter titles that match, across the whole book: jump to the
        // start of one.
        let has_chapters = !chapter_hits.is_empty();
        if has_chapters {
            results = results.child(group_label("Chapters"));
        }
        for index in chapter_hits {
            let chapter = &active.chapters[index];
            let start = chapter.start_offset_ms as f64 / 1000.;
            let target = (start / duration).clamp(0., 1.) as f32;
            let starts_at = model::format::clock(std::time::Duration::from_secs_f64(start));
            results = results.child(
                div()
                    .id(("read-along-chapter-match", index))
                    .accessible_control(
                        Role::Button,
                        format!("{}, starts at {starts_at}", chapter.title),
                        field_focus_ring(palette),
                        None,
                        None,
                    )
                    .cursor_pointer()
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .hover(|style| style.bg(palette.on_field_track))
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .on_click({
                        let entity = entity.clone();
                        move |_, window, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.seek_fraction(target, cx);
                                this.mini_follow.recenter();
                                this.close_transcript_search(window, cx);
                            });
                        }
                    })
                    .child(
                        div()
                            .flex_none()
                            .w(px(48.))
                            .type_style(ui::text::CAPTION.tabular())
                            .text_color(palette.on_field_muted)
                            .child(starts_at),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_style(ui::text::BODY_MEDIUM.scaled(text_scale))
                            .text_color(palette.on_field)
                            .child(highlight_matches(
                                &chapter.title,
                                &query,
                                palette.on_field,
                                palette.on_field,
                            )),
                    ),
            );
        }
        if !matches.is_empty() && has_chapters {
            results = results.child(group_label("In this chapter"));
        }
        for (match_pos, line_index) in matches.into_iter().enumerate() {
            let line = &job.lines[line_index];
            let text = match_text(&job.lines, line_index, &query);
            let target = (line.start / duration).clamp(0., 1.) as f32;
            let timestamp = model::format::clock(std::time::Duration::from_secs_f64(
                (line.start - chapter_start).max(0.),
            ));
            let is_current =
                current == Some(line_index) || shell.transcript_match_cursor == Some(match_pos);
            let base_color = if is_current {
                palette.on_field
            } else {
                palette.on_field_muted
            };
            results = results.child(
                div()
                    .id(("read-along-match", line_index))
                    .accessible_control(
                        Role::Button,
                        format!("{timestamp}, {text}"),
                        field_focus_ring(palette),
                        None,
                        None,
                    )
                    .cursor_pointer()
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .when(is_current, |row| row.bg(palette.on_field_track))
                    .hover(|style| style.bg(palette.on_field_track))
                    .flex()
                    .items_baseline()
                    .gap(px(12.))
                    .on_click({
                        let entity = entity.clone();
                        // Jump there and go back to following along.
                        move |_, window, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.seek_fraction(target, cx);
                                this.mini_follow.recenter();
                                this.close_transcript_search(window, cx);
                            });
                        }
                    })
                    .child(
                        div()
                            .flex_none()
                            .w(px(48.))
                            .type_style(ui::text::CAPTION.tabular())
                            .text_color(palette.on_field_muted)
                            .child(timestamp),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .type_style(ui::text::BOOK_CAPTION.scaled(text_scale))
                            .font_family(font_family.clone())
                            .text_color(base_color)
                            .child(highlight_matches(
                                &text,
                                &query,
                                base_color,
                                palette.on_field,
                            )),
                    ),
            );
        }
        if still_working {
            results = results.child(
                div()
                    .px(px(8.))
                    .type_style(ui::text::CAPTION)
                    .text_color(palette.on_field_muted)
                    .child(ShimmerText::new("Still transcribing this chapter…")),
            );
        }
        return results.into_any_element();
    }
    // Glide the list, crossfade the highlight between lines and light up the
    // words as they are spoken.
    let gliding = follow.step_glide(window.scale_factor());
    let fade = follow.changed_at.elapsed().as_secs_f32() / playback::HIGHLIGHT_FADE.as_secs_f32();
    let speaking = !reduce_motion
        && (word_by_word || mini)
        && active.player.is_playing()
        && current.is_some_and(|at| position < job.lines[at].end + GLOW_LEAVING + STEADY);
    if gliding || fade < 1. || speaking {
        window.request_animation_frame();
    }
    let fade = fade.min(1.);
    // A hidden line uncovers a little slower than the highlight moves, so the
    // reveal reads on its own.
    let reveal = follow.changed_at.elapsed().as_secs_f32() / READ_ALONG_REVEAL.as_secs_f32();
    if reveal < 1. && cx.theme().settings.read_along_ahead != ui::theme::ReadAlongAhead::Show {
        window.request_animation_frame();
    }
    let spoken = palette.on_field;
    let upcoming = palette.on_field_muted;
    // While the listener looks around, every line is easy to read.
    let browsing = follow.held();
    // Lines recede the further they are from the spoken one, heard lines
    // sooner than the ones coming up.
    // What has been heard of the sentence stays lit until the sentence is over.
    let same_sentence =
        |heard: usize, at: usize| !job.lines[heard + 1..=at].iter().any(|line| line.opens);
    let resting = |index: usize, at_line: Option<usize>| match at_line {
        // Whole sentences: the spoken line bright, the rest soft. The mini
        // player lets heard lines and those further ahead fall back.
        Some(at) if !word_by_word && at == index => spoken,
        Some(at) if !word_by_word && mini && index < at => upcoming.opacity(0.55),
        Some(at) if !word_by_word && mini && index > at + 2 => upcoming.opacity(0.6),
        _ if !word_by_word => upcoming,
        Some(at) if at == index => spoken,
        Some(at) if index < at && at < job.lines.len() && same_sentence(index, at) => spoken,
        _ if browsing => upcoming,
        Some(at) if index < at => upcoming.opacity(0.5),
        Some(at) => upcoming.opacity(match index - at {
            1 | 2 => UNREAD,
            3 => 0.55,
            _ => 0.45,
        }),
        None => upcoming,
    };
    let id = if mini {
        "mini-read-along-list"
    } else {
        "read-along"
    };
    // Each line fades itself near the edges of the list, by where it sat last
    // frame (laid out without the scroll, so add the offset back).
    let viewport = follow.scroll.bounds();
    let offset = follow.scroll.offset().y;
    let edge_fade = |index: usize| -> f32 {
        // The spoken line never fades, wherever its anchor puts it.
        if viewport.size.height <= px(0.) || current == Some(index) {
            return 1.;
        }
        let Some(item) = follow.scroll.bounds_for_item(index) else {
            return 1.;
        };
        let height = viewport.size.height;
        let top = (item.origin.y + offset - viewport.origin.y) / height;
        let bottom = (item.origin.y + item.size.height + offset - viewport.origin.y) / height;
        // Now Playing lines up with the top of the cover, so a line there
        // only fades as it leaves.
        let from_top = if mini {
            (bottom / 0.16).clamp(0., 1.)
        } else {
            (bottom * height / item.size.height).clamp(0., 1.)
        };
        let from_bottom = ((1. - top) / 0.22).clamp(0., 1.);
        let smooth = |t: f32| t * t * (3. - 2. * t);
        smooth(from_top.min(from_bottom))
    };
    // Whether a line sat in or near the view last frame; veils off screen
    // skip their grain.
    let near_view = |index: usize| -> bool {
        let height = viewport.size.height;
        let Some(item) = follow.scroll.bounds_for_item(index) else {
            return true;
        };
        let top = item.origin.y + offset - viewport.origin.y;
        top < height * 1.2 && top + item.size.height > -(height * 0.2)
    };
    let anchor = settings.read_along_anchor;
    let ahead_style = settings.read_along_ahead;
    // Room above (Bottom) or below (Top) the lines, so the spoken line holds
    // its place at the start and the end of a chapter too.
    let view_height = f32::from(viewport.size.height);
    let (pad_top, pad_bottom) = if mini { (40., 240.) } else { (0., 120.) };
    let pad_top = match anchor {
        ui::theme::ReadAlongAnchor::Bottom => f32::max(pad_top, view_height * 0.7),
        _ => pad_top,
    };
    let pad_bottom = match anchor {
        ui::theme::ReadAlongAnchor::Top => f32::max(pad_bottom, view_height),
        _ => pad_bottom,
    };
    // Rows out of view are blanks of the height they last had, so a long
    // chapter costs no more to animate than a short one. Anything that could
    // change the heights draws every row again once.
    let font_hash = {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        font_family.as_ref().hash(&mut hasher);
        hasher.finish()
    };
    let layout = RowLayout {
        width: viewport.size.width,
        text_scale,
        rows: job.lines.len(),
        ahead: ahead_style,
        font_hash,
    };
    let heights_known = follow.measured.replace(Some(layout)) == Some(layout);
    let mut list = div()
        .id(id)
        .size_full()
        .min_w_0()
        .overflow_x_hidden()
        .overflow_y_scroll()
        .track_scroll(&follow.scroll)
        .when(!mini, |el| {
            let entity = entity.clone();
            el.on_mouse_down(
                gpui_kit::MouseButton::Right,
                move |event: &gpui_kit::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let _ = entity.update(cx, |this, cx| {
                        this.open_read_along_context_menu(event.position, window, cx);
                    });
                },
            )
        })
        .on_scroll({
            let entity = entity.clone();
            move |_, _, cx| {
                let _ = entity.update(cx, |this, cx| {
                    if mini {
                        this.mini_follow.hold();
                    } else {
                        this.read_along_follow.hold();
                    }
                    cx.notify();
                });
            }
        })
        .flex()
        .flex_col()
        .px(px(4.))
        .pt(px(pad_top.max(4.)))
        .pb(px(pad_bottom));
    for (index, line) in job.lines.iter().enumerate() {
        let target = (line.start / duration).clamp(0., 1.) as f32;
        // The phrases of a sentence sit together; a new sentence stands off.
        let slot = div()
            .w_full()
            .min_w_0()
            .flex_none()
            .mt(px(match (index, line.opens, mini) {
                (0, ..) => 0.,
                _ if !word_by_word => {
                    if mini {
                        10.
                    } else {
                        14.
                    }
                }
                (_, true, true) => 12.,
                (_, true, false) => 18.,
                (_, false, _) => 2.,
            }));
        if heights_known
            && !near_view(index)
            && let Some(item) = follow.scroll.bounds_for_item(index)
        {
            list = list.child(slot.h(item.size.height));
            continue;
        }
        let color = if follow.followed == current && follow.previous.is_some() {
            playback::mix(
                resting(index, follow.previous),
                resting(index, current),
                fade,
            )
        } else {
            resting(index, current)
        };
        // Lines ahead draw in the chosen style until they are reached; the
        // spoken line and the ones before it always show in full.
        let veiled =
            ahead_style != ui::theme::ReadAlongAhead::Show && current.is_none_or(|at| index > at);
        let visible = near_view(index);
        let is_tab_stop = current == Some(index) || (current.is_none() && index == 0);
        let row_label = if veiled {
            "Hidden upcoming line".to_string()
        } else {
            line.text.clone()
        };
        let row = div()
            .id((id, index))
            .w_full()
            .min_w_0()
            .opacity(edge_fade(index))
            .when(visible, |el| {
                el.accessible_control(
                    Role::Button,
                    row_label,
                    field_focus_ring(palette),
                    None,
                    None,
                )
                .tab_stop(is_tab_stop)
                .aria_selected(current == Some(index))
            })
            .cursor_pointer()
            .pl(px(8.))
            .pr(px(12.))
            .py(px(if mini { 3. } else { 4. }))
            .rounded(px(8.))
            .hover(|style| style.bg(palette.on_field_track))
            .type_style(
                if mini {
                    ui::text::BOOK_READ_ALONG
                } else if word_by_word {
                    ui::text::BOOK_LYRIC
                } else {
                    ui::text::BOOK_CAPTION
                }
                .scaled(text_scale),
            )
            .font_family(font_family.clone())
            .text_color(color)
            .on_click({
                let entity = entity.clone();
                move |_, _, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        this.seek_fraction(target, cx);
                        this.read_along_follow.recenter();
                        this.mini_follow.recenter();
                    });
                }
            });
        // The spoken line fills in word by word, as each is spoken. The line
        // before it keeps its last word's colour until that has cooled.
        // Whole sentences fill in only in the mini player, without the glow.
        let filling = !reduce_motion
            && (word_by_word || mini)
            && (current == Some(index)
                || (follow.previous == Some(index) && current == Some(index + 1)));
        // The line just reached: its spoiler dissolves as the words fade up
        // into place, so it reads as uncovering, not swapping.
        let revealing = (!veiled
            && ahead_style != ui::theme::ReadAlongAhead::Show
            && current == Some(index)
            && follow.previous.is_some_and(|previous| previous < index))
        .then_some(reveal)
        .filter(|reveal| *reveal < 1.);
        let content = if filling {
            // Words to come read like the next line, which this one just was.
            // It sets off exactly as bright as it waited, so reaching it
            // doesn't flicker.
            let unread = UNREAD * upcoming.a / spoken.a.max(0.01);
            let ink = if current == Some(index) {
                spoken
            } else {
                color
            };
            let glow = if word_by_word {
                palette.glow()
            } else {
                ui::theme::Glow {
                    tail: ink,
                    edge: ink,
                }
            };
            word_fill(line, position, ink, unread, glow).into_any_element()
        } else if veiled {
            line_ahead(
                ahead_style,
                &line.text,
                index,
                near_view(index),
                palette.on_field,
            )
        } else {
            div()
                .w_full()
                .min_w_0()
                .child(line.text.clone())
                .into_any_element()
        };
        list = list.child(slot.child(match revealing {
            Some(t) => {
                // Strong ease-out: most of the change lands at once, then settles.
                let eased = 1. - (1. - t).powi(3);
                let rise = if reduce_motion { 0. } else { 4. * (1. - eased) };
                row.child(
                    div()
                        .relative()
                        .child(div().relative().top(px(rise)).opacity(eased).child(content))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .w_full()
                                .opacity(1. - eased)
                                .child(line_ahead(
                                    ahead_style,
                                    &line.text,
                                    index,
                                    true,
                                    palette.on_field,
                                )),
                        ),
                )
            }
            None => row.child(content),
        }));
    }
    if still_working {
        let catching_up = job
            .lines
            .last()
            .is_some_and(|last| position > last.end + 3.);
        list = list.child(
            div()
                .mt(px(14.))
                .px(px(8.))
                .type_style(ui::text::CAPTION)
                .text_color(palette.on_field_muted)
                .child(ShimmerText::new(if catching_up {
                    "Catching up…"
                } else {
                    "Transcribing…"
                })),
        );
    }
    list.into_any_element()
}

/// How strong words still to come are, as a share of the soft text colour.
const UNREAD: f32 = 0.65;

/// A line lit as far as it has been spoken. The light moves through the
/// letters as a gradient: heard words are solid, the ones just said glow from
/// `glow.tail` into `glow.edge` at the voice, and the glow runs out into the
/// words still to come, which wait at `unread` strength of `ink`.
///
/// The letters are laid out once, in one colour, and tinted as they are
/// painted. Styling them as separate runs would have GPUI shape each run on its
/// own, which drops the kerning between them: words would shift sideways as
/// the light passed.
fn word_fill(
    line: &phrases::Phrase,
    position: f64,
    ink: gpui_kit::Hsla,
    unread: f32,
    glow: ui::theme::Glow,
) -> gpui_kit::Div {
    let edge = steady_edge(line, position);
    let tints: Vec<(usize, gpui_kit::Hsla)> = line
        .text
        .char_indices()
        .enumerate()
        .map(|(letter, (byte, _))| {
            let (lit, warmth) = light_on(edge - letter as f32);
            let glow = ui::color::mix(glow.tail, glow.edge, warmth);
            // Short of solid, so the line's own fading still shows.
            let tint = ink.blend(glow.opacity(warmth.sqrt() * 0.95));
            (byte, tint.opacity(1. - (1. - unread) * (1. - lit)))
        })
        .collect();
    let text = gpui_kit::StyledText::new(line.text.clone());
    let layout = text.layout().clone();
    div()
        .relative()
        .child(
            div()
                .text_color(gpui_kit::Hsla::transparent_black())
                .child(text),
        )
        .child(
            gpui_kit::canvas(
                |_, _, _| (),
                move |_, _, window, _| paint_tinted(&layout, &tints, window),
            )
            .absolute()
            .size_full()
            .top_0()
            .left_0(),
        )
}

/// How lit a letter is, and how strongly it glows, with the light `past`
/// letters beyond it; negative is still to come.
fn light_on(past: f32) -> (f32, f32) {
    let smooth = |t: f32| t * t * (3. - 2. * t);
    if past >= 0. {
        (1., smooth(1. - (past / GLOW_BEHIND).min(1.)))
    } else {
        let near = smooth(1. - (-past / GLOW_AHEAD).min(1.));
        (near, near)
    }
}

/// Paints text already laid out by `layout`, each letter in the tint of the
/// byte it starts at.
fn paint_tinted(
    layout: &gpui_kit::TextLayout,
    tints: &[(usize, gpui_kit::Hsla)],
    window: &mut Window,
) {
    let (bounds, line_height) = (layout.bounds(), layout.line_height());
    window.paint_layer(|window| {
        // A phrase has no line breaks of its own, so it is one wrapped line.
        for wrapped in layout.line_layouts() {
            let shaped = &wrapped.unwrapped_layout;
            let baseline = (line_height - shaped.ascent - shaped.descent) / 2. + shaped.ascent;
            let mut wraps = wrapped.wrap_boundaries.iter().peekable();
            let mut row = point(px(0.), baseline);
            for (run_ix, run) in shaped.runs.iter().enumerate() {
                for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                    if wraps
                        .next_if(|wrap| wrap.run_ix == run_ix && wrap.glyph_ix == glyph_ix)
                        .is_some()
                    {
                        row.x = -glyph.position.x;
                        row.y += line_height;
                    }
                    let letter = tints.partition_point(|(byte, _)| *byte <= glyph.index);
                    let Some((_, tint)) = tints.get(letter.saturating_sub(1)) else {
                        continue;
                    };
                    let origin = bounds.origin + row + glyph.position;
                    let _ = if glyph.is_emoji {
                        window.paint_emoji(origin, run.font_id, glyph.id, shaped.font_size)
                    } else {
                        window.paint_glyph(origin, run.font_id, glyph.id, shaped.font_size, *tint)
                    };
                }
            }
        }
    });
}

/// How many letters the glow trails behind the voice, and runs ahead of it.
const GLOW_BEHIND: f32 = 18.;
const GLOW_AHEAD: f32 = 7.;
/// How long the glow takes to leave a finished line, in seconds.
const GLOW_LEAVING: f64 = 0.45;
/// The light's pace is evened out over this long either side, in seconds.
const STEADY: f64 = 0.15;

/// Where the light is, moving at an even pace: speech runs, stops and starts
/// from word to word, and light that did the same would jerk along.
fn steady_edge(line: &phrases::Phrase, position: f64) -> f32 {
    const SAMPLES: i32 = 8;
    let sum: f32 = (-SAMPLES..=SAMPLES)
        .map(|at| light_edge(line, position + STEADY * f64::from(at) / f64::from(SAMPLES)))
        .sum();
    sum / (2 * SAMPLES + 1) as f32
}

/// How many letters into the line the voice is. It crosses each word in the
/// time the word takes and waits out the pauses. The glow comes in from
/// before the first letter, and once the line is over runs on past the end.
fn light_edge(line: &phrases::Phrase, position: f64) -> f32 {
    /// A clipped word still takes this long to cross, in seconds.
    const QUICKEST: f64 = 0.18;
    /// How long before the first word the glow comes in, in seconds.
    const ARRIVING: f64 = 0.15;
    let letters = |byte: usize| line.text[..byte].chars().count() as f32;
    let length = letters(line.text.len());
    let first = line.words.first().map_or(line.start, |word| word.start);
    if position < first {
        return -GLOW_AHEAD * ((first - position) / ARRIVING).min(1.) as f32;
    }
    let mut edge = 0.;
    for (index, word) in line.words.iter().enumerate() {
        if position < word.start {
            return edge;
        }
        let next = line.words.get(index + 1);
        // Up to the next word, so the light doesn't hop over the space.
        let to = next.map_or(length, |next| letters(next.range.start));
        let mut span = (word.end - word.start).max(QUICKEST);
        if let Some(next) = next {
            span = span.min((next.start - word.start).max(0.01));
        }
        let said = ((position - word.start) / span).clamp(0., 1.) as f32;
        let from = letters(word.range.start);
        edge = from + (to - from) * said;
    }
    let left = ((position - line.end) / GLOW_LEAVING).clamp(0., 1.) as f32;
    edge + GLOW_BEHIND * left
}

/// How long a hidden line takes to uncover once it is reached.
const READ_ALONG_REVEAL: std::time::Duration = std::time::Duration::from_millis(420);

/// A line ahead of the spoken one, drawn in `style` so it doesn't give the
/// story away. Each keeps the line's own wrapping, so nothing shifts when it
/// is reached. `on_screen` false draws it empty, which is cheaper and the
/// same from where nobody can see it.
fn line_ahead(
    style: ui::theme::ReadAlongAhead,
    text: &str,
    seed: usize,
    on_screen: bool,
    ink: gpui_kit::Hsla,
) -> gpui_kit::AnyElement {
    use ui::theme::ReadAlongAhead;
    let clear = gpui_kit::Hsla::transparent_black();
    let plain = |color: gpui_kit::Hsla| {
        div()
            .text_color(color)
            .child(text.to_string())
            .into_any_element()
    };
    if !on_screen {
        return plain(clear);
    }
    match style {
        ReadAlongAhead::Show => plain(ink),
        ReadAlongAhead::Faded => plain(ink.opacity(0.14)),
        ReadAlongAhead::Hidden => plain(clear),
        // GPUI can't blur, so the line is drawn several times around a ring,
        // each copy faint: together they smear into an unreadable haze.
        ReadAlongAhead::Blurred => {
            let copies = [
                (0., 0.),
                (2.5, 0.),
                (-2.5, 0.),
                (0., 2.5),
                (0., -2.5),
                (1.8, 1.8),
                (-1.8, 1.8),
                (1.8, -1.8),
                (-1.8, -1.8),
                (4., 1.),
                (-4., -1.),
                (1., 4.),
                (-1., -4.),
            ];
            div()
                .relative()
                .child(div().text_color(clear).child(text.to_string()))
                .children(copies.into_iter().map(|(x, y)| {
                    div()
                        .absolute()
                        .top(px(y))
                        .left(px(x))
                        .w_full()
                        .text_color(ink.opacity(0.07))
                        .child(text.to_string())
                }))
                .into_any_element()
        }
        // Each letter becomes a random cell of dots, like a chat app's
        // spoiler: the words keep their length and lose their letters.
        ReadAlongAhead::Dots => {
            let dots: String = text
                .chars()
                .enumerate()
                .map(|(cell, ch)| {
                    if ch.is_whitespace() {
                        ch
                    } else {
                        let bits = (grain_noise(seed, cell, 0) * 255.) as u32
                            | (grain_noise(seed, cell, 1) * 255.) as u32;
                        char::from_u32(0x2800 + (bits & 0xFF)).unwrap_or('⣿')
                    }
                })
                .collect();
            plain_text(dots, ink.opacity(0.42))
        }
        // A rounded bar over each word, letters gone, thinner than the line
        // so lines stay apart: a redacted page. Words keep their own widths
        // (the letters are there, invisible), so the line wraps as its text.
        ReadAlongAhead::Blocks => div()
            .flex()
            .flex_wrap()
            .children(text.split_whitespace().map(|word| {
                div()
                    .flex()
                    .child(
                        div()
                            .relative()
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .top(gpui_kit::relative(0.24))
                                    .bottom(gpui_kit::relative(0.2))
                                    .rounded(px(4.))
                                    .bg(ink.opacity(0.16)),
                            )
                            .child(div().text_color(clear).child(word.to_string())),
                    )
                    .child(div().text_color(clear).child("\u{a0}"))
            }))
            .into_any_element(),
    }
}

fn plain_text(text: String, color: gpui_kit::Hsla) -> gpui_kit::AnyElement {
    div().text_color(color).child(text).into_any_element()
}

/// A steady pseudo-random value in 0..1 for one cell of a line.
fn grain_noise(line: usize, cell: usize, phase: u64) -> f32 {
    let mut hash = (line as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (cell as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ phase.wrapping_mul(0x1656_67B1_9E37_79F9);
    hash ^= hash >> 33;
    hash = hash.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    hash ^= hash >> 33;
    (hash >> 40) as f32 / (1u64 << 24) as f32
}

/// Shimmering label and line-shaped bars while a transcript is on its way.
fn transcript_placeholder(
    label: &'static str,
    palette: &ui::theme::BookPalette,
    mini: bool,
    reduced_motion: bool,
) -> gpui_kit::AnyElement {
    let scale = if mini { 0.78 } else { 1. };
    let mut column = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .when(mini, |column| column.pt(px(18.)).px(px(8.)))
        .child(
            div()
                .type_style(ui::text::CAPTION)
                .text_color(palette.on_field_muted)
                .child(ShimmerText::new(label)),
        );
    for (index, width) in [420., 360., 400., 300., 380.].into_iter().enumerate() {
        let width = width * scale;
        column = column.child(if reduced_motion {
            div()
                .w(px(width))
                .h(px(16.))
                .rounded(px(8.))
                .bg(palette.on_field_track)
                .into_any_element()
        } else {
            div()
                .id(("transcript-loading", index))
                .child(Skeleton::new().w(px(width)).h(px(16.)).rounded(px(8.)))
                .into_any_element()
        });
    }
    column.into_any_element()
}

/// Indices of chapters whose title matches `query` (case-insensitive).
pub(crate) fn chapter_matches(chapters: &[audible::models::Chapter], query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    chapters
        .iter()
        .enumerate()
        .filter_map(|(index, chapter)| {
            (!match_ranges(&chapter.title, query).is_empty()).then_some(index)
        })
        .collect()
}

/// Indices of transcript lines matching `query` (case-insensitive), counting
/// a match that runs on into the next line of the same sentence.
pub(crate) fn transcript_matches(lines: &[phrases::Phrase], query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let found = |text: &str| !match_ranges(text, query).is_empty();
    (0..lines.len())
        .filter(|&index| {
            found(&lines[index].text)
                || lines
                    .get(index + 1)
                    .is_some_and(|next| !next.opens && !found(&next.text))
                    && found(&match_text(lines, index, query))
        })
        .collect()
}

/// The text to show for a match at `index`: the line, with the next one added
/// when the match runs on into it.
fn match_text(lines: &[phrases::Phrase], index: usize, query: &str) -> String {
    let line = &lines[index].text;
    match lines.get(index + 1) {
        Some(next) if !next.opens && match_ranges(line, query).is_empty() => {
            format!("{line} {}", next.text)
        }
        _ => line.clone(),
    }
}

/// Non-overlapping byte ranges in `text` matching `query` case-insensitively,
/// guaranteed to fall on UTF-8 char boundaries of `text`.
fn match_ranges(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let haystack: Vec<(usize, usize, char)> = text
        .char_indices()
        .flat_map(|(start, ch)| {
            let end = start + ch.len_utf8();
            ch.to_lowercase().map(move |lower| (start, end, lower))
        })
        .collect();
    let mut ranges = Vec::new();
    let mut i = 0;
    while i + needle.len() <= haystack.len() {
        if (0..needle.len()).all(|j| haystack[i + j].2 == needle[j]) {
            let start = haystack[i].0;
            let end = haystack[i + needle.len() - 1].1;
            ranges.push(start..end);
            i += needle.len();
            while i < haystack.len() && haystack[i].0 < end {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    ranges
}

/// Draws `text` with `query` matches emphasized in `emphasis`.
fn highlight_matches(
    text: &str,
    query: &str,
    base: gpui_kit::Hsla,
    emphasis: gpui_kit::Hsla,
) -> gpui_kit::StyledText {
    let ranges = match_ranges(text, query);
    let mut highlights = Vec::new();
    let mut cursor = 0;
    for range in ranges {
        if cursor < range.start {
            highlights.push((
                cursor..range.start,
                gpui_kit::HighlightStyle {
                    color: Some(base),
                    ..Default::default()
                },
            ));
        }
        highlights.push((
            range.clone(),
            gpui_kit::HighlightStyle {
                color: Some(emphasis),
                font_weight: Some(gpui_kit::FontWeight::SEMIBOLD),
                underline: Some(gpui_kit::UnderlineStyle {
                    thickness: px(1.),
                    color: Some(emphasis.opacity(0.5)),
                    wavy: false,
                }),
                ..Default::default()
            },
        ));
        cursor = range.end;
    }
    if cursor < text.len() {
        highlights.push((
            cursor..text.len(),
            gpui_kit::HighlightStyle {
                color: Some(base),
                ..Default::default()
            },
        ));
    }
    gpui_kit::StyledText::new(text.to_string()).with_highlights(highlights)
}

#[cfg(test)]
mod tests {
    use super::{
        GLOW_AHEAD, chapter_matches, chapter_name, match_ranges, steady_edge, transcript_matches,
        transcript_search_open,
    };
    use crate::phrases::{Phrase, split};
    use crate::transcript::Line;

    #[test]
    fn chapter_names_drop_their_own_number() {
        assert_eq!(
            chapter_name("13. Increase Your Surface Area for Luck"),
            "Increase Your Surface Area for Luck"
        );
        assert_eq!(chapter_name("2: Start"), "Start");
        assert_eq!(chapter_name("Chapter 3"), "Chapter 3");
        assert_eq!(chapter_name("1984"), "1984");
        assert_eq!(chapter_name("12 Rules"), "12 Rules");
    }

    #[test]
    fn the_light_crosses_a_line_without_stepping_back_and_then_leaves() {
        let line = Line {
            start: 10.,
            end: 13.,
            text: "This is not too bad.".into(),
            words: vec![
                (10., 10.3),
                (10.3, 10.35),
                (10.4, 11.),
                (12., 12.3),
                (12.3, 13.),
            ],
        };
        let phrase = &split(&line)[0];
        let length = phrase.text.chars().count() as f32;
        // Nothing is lit until the line is reached.
        assert_eq!(steady_edge(phrase, 9.), -GLOW_AHEAD);
        let mut last = -GLOW_AHEAD;
        let mut pace = 0.;
        for step in 0..=480 {
            let edge = steady_edge(phrase, 9.5 + f64::from(step) / 120.);
            let moved = edge - last;
            assert!(moved >= -1e-3, "stepped back from {last} to {edge}");
            assert!(moved < 0.6, "jumped from {last} to {edge}");
            assert!((moved - pace).abs() < 0.12, "jerked at {edge}");
            (last, pace) = (edge, moved);
        }
        assert!(steady_edge(phrase, 13.2) >= length);
        assert!(last > length + 10., "the glow stayed on a finished line");
    }

    #[test]
    fn search_finds_chapters_by_name() {
        let chapter = |title: &str| audible::models::Chapter {
            title: title.into(),
            start_offset_ms: 0,
            length_ms: 0,
            chapters: Vec::new(),
        };
        let chapters = [
            chapter("Opening Credits"),
            chapter("Chapter 1: The Storm"),
            chapter("Storms"),
        ];
        assert_eq!(chapter_matches(&chapters, "storm"), vec![1, 2]);
        assert!(chapter_matches(&chapters, "  ").is_empty());
    }

    #[test]
    fn transcript_search_stays_open_with_focus_or_a_query() {
        assert!(transcript_search_open(true, true, "", true));
        assert!(transcript_search_open(true, true, "focus", false));
        assert!(!transcript_search_open(true, true, "  ", false));
        assert!(!transcript_search_open(false, true, "focus", true));
        assert!(!transcript_search_open(true, false, "", true));
        assert!(!transcript_search_open(true, false, "focus", false));
    }

    #[test]
    fn transcript_search_matches_case_insensitively_and_safely() {
        let text = "Feel-Good Productivity makes productivity feel natural.";
        let ranges = match_ranges(text, "productivity");
        assert_eq!(ranges.len(), 2);
        assert_eq!(&text[ranges[0].clone()], "Productivity");
        assert_eq!(&text[ranges[1].clone()], "productivity");

        // Turkish dotted I expands in lowercase; slices must stay on char boundaries.
        let unicode = "İstanbul and malayalam മലയാളം";
        let i_ranges = match_ranges(unicode, "i");
        assert_eq!(i_ranges.len(), 1);
        assert_eq!(&unicode[i_ranges[0].clone()], "İ");
        let ml_ranges = match_ranges(unicode, "മലയാളം");
        assert_eq!(ml_ranges.len(), 1);
        assert_eq!(&unicode[ml_ranges[0].clone()], "മലയാളം");

        let sentence = |text: &str| {
            split(&Line {
                start: 0.,
                end: 3.,
                text: text.into(),
                words: Vec::new(),
            })
        };
        let lines: Vec<Phrase> = [
            "First line about habits.",
            "Second line about focus.",
            "Building a better HABIT loop.",
        ]
        .into_iter()
        .flat_map(sentence)
        .collect();
        assert_eq!(transcript_matches(&lines, "habit"), vec![0, 2]);
        assert!(transcript_matches(&lines, "   ").is_empty());
        assert!(transcript_matches(&lines, "nonexistent").is_empty());

        // A search still finds words the line break came between.
        let broken =
            sentence("Review rough drafts of the reports, then look again at the finished ones.");
        assert_eq!(broken.len(), 2);
        assert_eq!(transcript_matches(&broken, "reports, then"), vec![0]);
        assert_eq!(transcript_matches(&broken, "then look"), vec![1]);
    }
}
