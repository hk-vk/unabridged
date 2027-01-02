//! The main window frame: sidebar, toolbar, notices, floating player bar.
use crate::*;
use gpui_kit::Role;
use ui::components::{AccessibleControlExt as _, nav_handles, window_focus_ring};

impl Shell {
    pub(crate) fn nav(
        &self,
        label: &'static str,
        icon: Icon,
        page: Page,
        cx: &mut Context<Self>,
    ) -> SidebarItem {
        SidebarItem::new(label, icon, label)
            .selected(
                self.page == page
                    || matches!(
                        (page, self.page),
                        (Page::Explore, Page::Search | Page::NewReleases)
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.show_from_top(page);
                if page == Page::Bookmarks {
                    this.load_bookmarks(cx);
                }
                if page == Page::Explore {
                    this.load_explore(cx);
                }
                cx.notify();
            }))
    }

    /// Windows and Linux: a downloaded, verified update, one click from
    /// restarting into it. Sparkle shows its own window on macOS.
    #[cfg(not(target_os = "macos"))]
    fn update_row(&self, cx: &mut Context<Self>) -> Option<SidebarItem> {
        let version = crate::self_update::ready_version()?;
        let theme = cx.theme().clone();
        Some(
            SidebarItem::new("update-ready", Icon::Refresh, "Update ready")
                .aria_label(format!("Update ready, {version}"))
                .trailing(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .type_style(ui::text::FOOTNOTE)
                        .text_color(theme.colors.ink_secondary)
                        .child(version)
                        .child(div().size(px(6.)).rounded_full().bg(theme.accent.text)),
                )
                .on_click(cx.listener(
                    |this, _, _, cx| match crate::self_update::restart_to_update() {
                        Ok(()) => cx.quit(),
                        Err(error) => {
                            this.download_notice = Some(error.to_string());
                            cx.notify();
                        }
                    },
                )),
        )
    }

    #[cfg(target_os = "macos")]
    fn update_row(&self, _: &mut Context<Self>) -> Option<SidebarItem> {
        None
    }

    /// Asks which place to keep when a book has moved on two devices. On the
    /// player's field with its `palette`, or on the window without one.
    pub(crate) fn place_question(
        &self,
        palette: Option<ui::theme::BookPalette>,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::Div> {
        let (asin, millis) = self.place_elsewhere.as_ref()?;
        let active = self.player.as_ref().filter(|p| p.asin == *asin)?;
        let there = *millis as f64 / 1000.;
        let place = Timeline::chapter(&active.chapters, there, active.player.duration()).place();
        let message = if there > active.player.position() {
            format!("You’re further along on another device, {place}.")
        } else {
            format!("On another device, you were {place}.")
        };
        let colors = &cx.theme().colors;
        let (fill, ink) = palette.map_or((colors.fill, colors.ink), |palette| {
            (palette.on_field_track, palette.on_field)
        });
        let (go, stay) = palette.map_or((ButtonVariant::Primary, ButtonVariant::Secondary), |p| {
            (ButtonVariant::Light(p), ButtonVariant::Glass(p))
        });
        Some(
            div()
                .px(px(16.))
                .py(px(10.))
                .rounded(px(10.))
                .bg(fill)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(200.))
                        .type_style(ui::text::BODY)
                        .text_color(ink)
                        .child(message),
                )
                .child(
                    Button::new("place-stay")
                        .label("Stay here")
                        .variant(stay)
                        .on_click(cx.listener(|this, _, _, cx| this.choose_place(false, cx))),
                )
                .child(
                    Button::new("place-go")
                        .label("Go there")
                        .variant(go)
                        .on_click(cx.listener(|this, _, _, cx| this.choose_place(true, cx))),
                ),
        )
    }

    /// Warns that the keyring didn't take the sign-in, and asks before it goes
    /// into a file instead.
    fn sign_in_place_question(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        use backend::SignInPlace;
        if !self.ask_where_to_save_sign_in {
            return None;
        }
        let message = "Your keyring couldn’t be used, so your Audible sign-in isn’t saved and ends when Unabridged closes. You can save it in a file, but it won’t be encrypted: any program you run could read it and use your account.";
        let colors = &cx.theme().colors;
        Some(
            div()
                .id("sign-in-place")
                .debug_selector(|| "sign-in-place".into())
                .role(Role::Alert)
                .aria_label(message)
                .mx(px(36.))
                .mt(px(12.))
                .px(px(16.))
                .py(px(10.))
                .rounded(px(10.))
                .bg(colors.fill)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(200.))
                        .type_style(ui::text::BODY)
                        .text_color(colors.ink)
                        .child(message),
                )
                .child(
                    Button::new("sign-in-unsaved")
                        .label("Don’t save")
                        .variant(ButtonVariant::Secondary)
                        .on_click(
                            cx.listener(|this, _, _, cx| this.choose_sign_in_place(None, cx)),
                        ),
                )
                .child(
                    Button::new("sign-in-file")
                        .label("Save in a file")
                        .variant(ButtonVariant::Secondary)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.choose_sign_in_place(Some(SignInPlace::File), cx)
                        })),
                )
                .child(
                    Button::new("sign-in-keyring")
                        .label("Try the keyring again")
                        .variant(ButtonVariant::Primary)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.choose_sign_in_place(Some(SignInPlace::Keyring), cx)
                        })),
                )
                .into_any_element(),
        )
    }

    fn notice_view(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let theme = cx.theme().clone();
        if matches!(self.account, Account::Ready(_)) {
            self.download_notice.as_ref().map(|message| {
                div()
                    .id("status-notice")
                    .role(Role::Alert)
                    .aria_label(message.clone())
                    .mx(px(36.))
                    .mt(px(12.))
                    .px(px(16.))
                    .py(px(10.))
                    .rounded(px(10.))
                    .bg(theme.colors.fill)
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .type_style(ui::text::BODY)
                            .text_color(theme.colors.ink)
                            .child(message.clone()),
                    )
                    .child(
                        IconButton::new("dismiss-status", Icon::Cancel, 14.)
                            .hit_area(24.)
                            .hover_fill(theme.colors.fill)
                            .tooltip("Dismiss")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.download_notice = None;
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            })
        } else {
            None
        }
    }

    fn download_panel(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let theme = cx.theme().clone();
        self.download.as_ref().map(|download| {
            let event = download
                .event
                .lock()
                .map(|event| *event)
                .unwrap_or(audible::DownloadEvent::Licensing);
            let (stage, detail, fraction) = download_display(event);
            let title = download.title.clone();
            let waiting = self.downloads_waiting.books.len();
            let detail = if waiting > 0 {
                format!("{detail} · {waiting} more waiting")
            } else {
                detail
            };
            let mut track = div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(theme.colors.hairline);
            if let Some(fraction) = fraction {
                track = track.child(
                    div()
                        .h_full()
                        .w(relative(fraction))
                        .rounded_full()
                        .bg(theme.accent.fill),
                );
            }
            div()
                .mx(px(36.))
                .mt(px(12.))
                .px(px(16.))
                .py(px(12.))
                .rounded(px(10.))
                .bg(theme.accent.tint)
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .type_style(ui::text::BODY)
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(theme.accent.on_tint)
                                        .child(format!("{stage} · {title}")),
                                )
                                .child(
                                    div()
                                        .type_style(ui::text::CAPTION)
                                        .text_color(theme.colors.ink_secondary)
                                        .child(detail),
                                ),
                        )
                        .children((waiting > 0).then(|| {
                            IconButton::new("stop-waiting-downloads", Icon::Cancel, 14.)
                                .hit_area(28.)
                                .hover_fill(theme.colors.fill)
                                .tooltip("Don’t download the rest")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.stop_waiting_downloads(cx);
                                }))
                        }))
                        .child(
                            IconButton::new("view-downloads", Icon::ChevronRight, 16.)
                                .hit_area(28.)
                                .hover_fill(theme.colors.fill)
                                .tooltip("Show downloads")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.page = Page::OnThisMac;
                                    cx.notify();
                                })),
                        ),
                )
                .child(track)
                .into_any_element()
        })
    }

    fn floating_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let theme = cx.theme().clone();
        self.player.as_ref().map(|active| {
            let compact_bar = ui::scale::design(window.viewport_size().width) < 1050.;
            let title = active.title.clone();
            let image = self.covers.get(&active.asin).cloned();
            let playing = active.player.is_playing();
            // Time and scrubber follow the current chapter, like the full player.
            let timeline = active.timeline();
            let fraction = timeline.fraction();
            let elapsed = model::format::clock(timeline.elapsed());
            let speed = active.player.rate();
            let remaining =
                model::format::countdown(model::format::at_speed(timeline.remaining(), speed));
            let subtitle = if active.player.is_buffering() {
                "Buffering…".to_string()
            } else {
                timeline.chapter_name().unwrap_or("Now playing").to_string()
            };
            let download = active
                .is_streaming()
                .then(|| {
                    self.download_icon("bar", &active.account_key, &active.asin, &active.title, cx)
                })
                .flatten();
            let sleeping = !matches!(self.sleep, SleepTimer::Off);
            let sleep_tip = if sleeping {
                self.sleep.label(std::time::Instant::now())
            } else {
                "Sleep timer".into()
            };
            let weak = cx.entity().downgrade();
            let ring = window_focus_ring(cx);
            let scrubber = Scrubber::new("bar-seek", fraction, ScrubberColors::window(cx))
                .aria_label("Chapter progress")
                .aria_value(format!("{elapsed} elapsed, {remaining} remaining"))
                .on_seek(move |value, _, cx| {
                    let target = timeline.book_fraction(value);
                    let _ = weak.update(cx, |this, cx| this.seek_fraction(target, cx));
                });
            let open_label = format!("Open Now Playing, {title}, {subtitle}");
            div()
                .id("floating-player")
                .role(Role::Region)
                .aria_label("Now Playing bar")
                .mx(px(24.))
                .mb(px(20.))
                .h(px(76.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(if compact_bar { 8. } else { 16. }))
                .px(px(14.))
                .rounded(px(18.))
                .elevation(Elevation::FloatingPlayer, &theme, window)
                .child(
                    div()
                        .id("open-now-playing")
                        .rounded(px(10.))
                        .accessible_control(Role::Button, open_label, ring, None, None)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.open_player(cx)))
                        .w(px(if compact_bar { 165. } else { 260. }))
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            Cover::new(
                                image
                                    .map(gpui_kit::ImageSource::from)
                                    .unwrap_or_else(|| gpui_kit::ImageSource::from("")),
                                CoverSize::Square(48.),
                                ui::metrics::radius::COVER,
                            )
                            .elevation(Elevation::CoverThumb),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .truncate()
                                        .type_style(ui::text::BODY_MEDIUM)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .type_style(ui::text::CAPTION)
                                        .text_color(theme.colors.ink_secondary)
                                        .child(subtitle),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(if compact_bar { 12. } else { 24. }))
                                .child(
                                    IconButton::new("back-30", Icon::Back30, 22.)
                                        .hit_area(30.)
                                        .color(theme.colors.ink)
                                        .tooltip("Back 30 seconds")
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.skip(-30., cx)),
                                        ),
                                )
                                .child(
                                    Button::new("toggle-play")
                                        .aria_label(if playing { "Pause" } else { "Play" })
                                        .icon(if playing { Icon::Pause } else { Icon::Play })
                                        .variant(ButtonVariant::Ink)
                                        .shape(ButtonShape::Circle {
                                            diameter: 36.,
                                            icon: 16.,
                                        })
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.toggle_playback(cx)),
                                        ),
                                )
                                .child(
                                    IconButton::new("forward-30", Icon::Forward30, 22.)
                                        .hit_area(30.)
                                        .color(theme.colors.ink)
                                        .tooltip("Forward 30 seconds")
                                        .on_click(cx.listener(|this, _, _, cx| this.skip(30., cx))),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .max_w(px(500.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .type_style(ui::text::FOOTNOTE.tabular())
                                        .text_color(theme.colors.ink_secondary)
                                        .child(elapsed),
                                )
                                .child(div().flex_1().child(scrubber))
                                .child(
                                    div()
                                        .type_style(ui::text::FOOTNOTE.tabular())
                                        .text_color(theme.colors.ink_secondary)
                                        .child(remaining),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(self.speed_picker(
                            "bar-speed-menu",
                            gpui_kit::Anchor::BottomRight,
                            menus::PickerColors::window(cx),
                            Chip::new("bar-speed").label(model::format::speed(speed)),
                            window,
                            cx,
                        ))
                        .child(
                            self.sleep_picker(
                                "bar-sleep-menu",
                                gpui_kit::Anchor::BottomRight,
                                menus::PickerColors::window(cx),
                                IconButton::new("bar-sleep", Icon::Moon, 16.)
                                    .hit_area(28.)
                                    .color(if sleeping {
                                        theme.accent.text
                                    } else {
                                        theme.colors.ink_secondary
                                    })
                                    .hover_fill(theme.colors.fill)
                                    .tooltip(sleep_tip),
                                window,
                                cx,
                            ),
                        )
                        .child(
                            self.chapter_picker(
                                "bar-chapters-menu",
                                gpui_kit::Anchor::BottomRight,
                                menus::PickerColors::window(cx),
                                IconButton::new("bar-chapters", Icon::Chapters, 16.)
                                    .hit_area(28.)
                                    .hover_fill(theme.colors.fill)
                                    .tooltip("Chapters"),
                                window,
                                cx,
                            ),
                        )
                        .children(download)
                        .children((!compact_bar).then(|| {
                            IconButton::new("bar-mini", Icon::Pip, 16.)
                                .hit_area(28.)
                                .hover_fill(theme.colors.fill)
                                .tooltip("Open mini player")
                                .on_click(cx.listener(|this, _, _, cx| this.open_mini_player(cx)))
                        })),
                )
                .into_any_element()
        })
    }

    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let radii = gpui_kit::component::window_corner_radii(window, cx);
        // Explore needs Audible and hides when switched to Audiobookshelf / Your files.
        let own_files = self.own_files_only();
        let show_explore = self.shows_explore();
        let show_on_this_mac = !own_files || self.abs_connection.is_some();
        let whats_new = self.whats_new_row(cx);
        let update = self.update_row(cx);
        // Count the visible rows up front so every item gets a stable focus
        // handle for Up/Down/Home/End navigation across the whole sidebar.
        let count = usize::from(show_explore) // Explore
            + 3 // Library, In progress, Bookmarks
            + usize::from(show_on_this_mac) // On this Mac
            + 3 // Authors, Series, Finished
            + usize::from(whats_new.is_some())
            + usize::from(update.is_some())
            + 1; // Settings
        let handles = nav_handles("sidebar-nav", count, window, cx);
        let mut idx = 0usize;
        let mut next_nav = |item: SidebarItem| {
            let i = idx;
            idx += 1;
            item.nav(handles.clone(), i)
        };
        let explore_item =
            show_explore.then(|| next_nav(self.nav("Explore", Icon::Compass, Page::Explore, cx)));
        let library_item = next_nav(self.nav("Library", Icon::Library, Page::Library, cx));
        let progress_item = next_nav(self.nav("In progress", Icon::Clock, Page::Progress, cx));
        let local_item = show_on_this_mac
            .then(|| next_nav(self.nav(LOCAL_BOOKS_LABEL, Icon::HardDrive, Page::OnThisMac, cx)));
        let bookmarks_item = next_nav(self.nav("Bookmarks", Icon::Bookmark, Page::Bookmarks, cx));
        let authors_item = next_nav(self.nav("Authors", Icon::User, Page::Authors, cx));
        let series_item = next_nav(self.nav("Series", Icon::Layers, Page::Series, cx));
        let finished_item =
            next_nav(self.nav("Finished", Icon::CheckmarkCircle, Page::Finished, cx));
        let whats_new = whats_new.map(&mut next_nav);
        let update = update.map(&mut next_nav);
        let settings_item = self.nav("Settings", Icon::Settings, Page::Settings, cx);
        let settings_item = next_nav(if self.conversations.unread() > 0 {
            settings_item
                .aria_label("Settings, new reply to your feedback")
                .trailing(div().size(px(6.)).rounded_full().bg(theme.accent.text))
        } else {
            settings_item
        });
        let switcher = self.sidebar_source_switcher(cx);

        div()
            .id("sidebar")
            .role(Role::Navigation)
            .aria_label("Sidebar")
            .w(px(220.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .rounded_tl(radii.top_left)
            .rounded_bl(radii.bottom_left)
            .px(px(12.))
            .pt(px(if cfg!(target_os = "macos") { 58. } else { 52. }))
            .relative()
            .when(
                cfg!(any(target_os = "windows", target_os = "linux")),
                |sidebar| {
                    #[cfg(any(target_os = "windows", target_os = "linux"))]
                    {
                        sidebar.child(chrome::drag_surface(
                            div().absolute().top_0().left_0().w_full().h(px(52.)),
                        ))
                    }
                    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
                    sidebar
                },
            )
            .border_r_1()
            .border_color(theme.colors.hairline)
            .bg(theme.colors.sidebar)
            .child(
                div()
                    .id("sidebar-nav-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .when_some(explore_item, |sidebar, item| {
                        sidebar.child(item).child(div().h(px(24.)))
                    })
                    .child(SidebarHeader::new("Your library"))
                    .child(library_item)
                    .child(progress_item)
                    .children(local_item)
                    .child(bookmarks_item)
                    .child(div().h(px(20.)))
                    .child(SidebarHeader::new("Browse"))
                    .child(authors_item)
                    .child(series_item)
                    .child(finished_item),
            )
            .children(whats_new)
            .children(update)
            .children(switcher)
            .child(settings_item)
            .child(div().h(px(18.)))
            .into_any_element()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self
            .podcast
            .as_mut()
            .is_some_and(|page| std::mem::take(&mut page.clear_search))
        {
            self.episode_search
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        if let Some(active) = &self.player {
            self.request_cover(&active.asin.clone(), cx);
        }
        let content = self.render_frame(window, cx);
        let content = match self.file_drop_area(cx) {
            Some(area) => div()
                .size_full()
                .relative()
                .child(content)
                .child(area)
                .into_any_element(),
            None => content,
        };
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            let ink = if self.page == Page::NowPlaying {
                cx.theme()
                    .book_palette(
                        self.player
                            .as_ref()
                            .and_then(|active| self.palettes.get(&active.asin).copied()),
                    )
                    .on_field
            } else {
                cx.theme().colors.ink
            };
            crate::chrome::frame(content, window, cx, ink)
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        content
    }
}

impl Shell {
    fn render_frame(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        if !self.can_select() {
            self.selection = None;
        }
        if self.page == Page::NowPlaying && self.player.is_some() {
            let player = self.player_view(window, cx);
            return div()
                .size_full()
                .child(player)
                .children(self.read_along_context_menu_view(window, cx))
                .children(self.font_picker_sheet(window, cx))
                .into_any_element();
        }
        let theme = cx.theme().clone();
        let title = match self.page {
            Page::Search => "Search",
            Page::BookPdf => "Companion PDF",
            Page::NowPlaying => "Now playing",
            page => page_name(page),
        };
        let place_question = self
            .place_question(None, cx)
            .map(|question| question.mx(px(36.)).mt(px(12.)));
        let sign_in_place_question = self.sign_in_place_question(cx);
        let notice = self.notice_view(cx);
        let download_panel = self.download_panel(cx);
        let bar = self.floating_bar(window, cx);
        let selection_bar = self.selection_bar(window, cx);
        let book_menu = self.book_menu_view(window, cx);
        // One message in the corner at a time.
        let corner = self.undo_message(cx).or_else(|| self.completed_popup(cx));
        let full_bleed = matches!(self.page, Page::BookPdf | Page::Settings);
        let content = div()
            .w_full()
            .when(full_bleed, |content| content.h_full())
            .child(self.content_view(window, cx));
        let content = if matches!(self.page, Page::Book | Page::CatalogBook) && !cx.reduce_motion()
        {
            gpui_kit::base::animation::EffectTransition::new(std::time::Duration::from_millis(180))
                .slide_y(px(8.), px(0.))
                .fade(0.90, 1.0)
                .apply(
                    content.relative(),
                    format!("book-enter-{}", self.navigation_generation),
                )
                .into_any_element()
        } else {
            content.into_any_element()
        };
        let radii = gpui_kit::component::window_corner_radii(window, cx);
        div()
            .size_full()
            .flex()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            // On the PDF, ⌘+ and ⌘− zoom the pages; elsewhere they zoom the
            // interface. Now Playing handles them as read along text size.
            .on_action(cx.listener(|this, _: &ReadAlongLarger, _, cx| {
                if this.page == Page::BookPdf {
                    this.step_pdf_zoom(true, cx);
                } else {
                    crate::zoom_app(1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ReadAlongSmaller, _, cx| {
                if this.page == Page::BookPdf {
                    this.step_pdf_zoom(false, cx);
                } else {
                    crate::zoom_app(-1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ResetZoom, _, cx| {
                if this.page == Page::BookPdf {
                    this.zoom_pdf(1., cx);
                } else {
                    crate::zoom_app(0, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                let input = if this.page == Page::Settings {
                    &this.settings_search
                } else if matches!(
                    this.page,
                    Page::Explore | Page::NewReleases | Page::CatalogBook
                ) {
                    &this.search
                } else {
                    &this.library_search
                };
                window.focus(&gpui_kit::Focusable::focus_handle(input, cx), cx);
            }))
            .bg(theme.colors.window)
            .text_color(theme.colors.ink)
            .font_family(ui::typography::family::UI)
            .child(self.sidebar(window, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child({
                        let search_slot = {
                            let shortcut = if cfg!(target_os = "macos") {
                                "⌘F"
                            } else {
                                "Ctrl+F"
                            };
                            let slot = div().child(if self.page == Page::Settings {
                                SearchField::new(&self.settings_search, shortcut)
                                    .aria_label("Search settings")
                            } else if matches!(
                                self.page,
                                Page::Explore | Page::NewReleases | Page::CatalogBook
                            ) {
                                SearchField::new(&self.search, shortcut)
                                    .aria_label("Search the Audible catalog")
                            } else {
                                SearchField::new(&self.library_search, shortcut)
                                    .aria_label("Search your library")
                            });
                            // Narrower before it would reach the window's buttons.
                            let slot = slot
                                .debug_selector(|| "toolbar-search".into())
                                .flex()
                                .w(px(ui::metrics::size::SEARCH_WIDTH))
                                .min_w(px(160.));
                            #[cfg(any(target_os = "windows", target_os = "linux"))]
                            let slot = chrome::no_drag(slot);
                            slot
                        };
                        let mut trailing = div()
                            .flex()
                            .min_w(px(220.))
                            .items_center()
                            .gap(px(12.))
                            .children(self.view_menu(window, cx).map(|menu| {
                                let menu = div().flex_none().child(menu);
                                #[cfg(any(target_os = "windows", target_os = "linux"))]
                                let menu = chrome::no_drag(menu);
                                menu
                            }))
                            .child(search_slot);
                        // Search gives way before the title is cut short.
                        trailing.style().flex_shrink = Some(1000.);
                        let header = div().child(Toolbar::new(title).trailing(trailing));
                        #[cfg(any(target_os = "windows", target_os = "linux"))]
                        let header = chrome::drag_surface(header.pr(px(138.)));
                        header
                    })
                    .children(download_panel)
                    .children(sign_in_place_question)
                    .children(place_question)
                    .children(notice)
                    .child(if full_bleed {
                        // PDF and Settings manage their own scroll container (Settings keeps
                        // its section jump bar pinned above the scrollable sections).
                        div().id("content").flex_1().min_h_0().child(content)
                    } else {
                        div()
                            .id(("content", self.page as usize))
                            .flex_1()
                            .overflow_y_scroll()
                            .track_scroll(self.content_scroll())
                            .px(px(36.))
                            .pt(px(32.))
                            .pb(px(if selection_bar.is_some() { 88. } else { 36. }))
                            .child(content)
                    })
                    .children(bar)
                    .children(selection_bar),
            )
            .children(corner)
            .children(book_menu)
            .children(self.whats_new_sheet(window, cx))
            .children(self.feedback_sheet(window, cx))
            .children(self.conversations_sheet(window, cx))
            .children(self.discord_sheet(window, cx))
            .children(self.log_sheet(cx))
            .children(self.abs_connect_sheet(window, cx))
            .children(self.read_along_context_menu_view(window, cx))
            .children(self.font_picker_sheet(window, cx))
            .into_any_element()
    }

    /// Sidebar library source switcher matching native macOS sidebar chrome:
    /// hairline separator, clean row alignment with Settings, crisp source icon,
    /// up/down switcher chevrons, and an elevated upward menu.
    fn sidebar_source_switcher(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let Account::Ready(library) = &self.account else {
            return None;
        };
        let theme = cx.theme().clone();
        let has_audible = !library.is_own_files();
        let has_abs = self.abs_connection.is_some();
        let has_local = library
            .items
            .iter()
            .any(|i| crate::local::is_local(&i.asin));
        let current = self.prefs.source_filter;
        let icon_for = |opt: library_view::SourceFilter| match opt {
            library_view::SourceFilter::All => Icon::Layers,
            library_view::SourceFilter::Audible => Icon::Headphones,
            library_view::SourceFilter::Audiobookshelf => Icon::Audiobookshelf,
            library_view::SourceFilter::Local => Icon::Folder,
        };
        let count_for = |opt: library_view::SourceFilter| {
            let shown = self.prefs.set_aside.shown(library);
            shown.filter(|item| opt.keeps(item)).count()
        };
        let mut options: Vec<library_view::SourceFilter> = vec![library_view::SourceFilter::All];
        if has_audible {
            options.push(library_view::SourceFilter::Audible);
        }
        if has_abs {
            options.push(library_view::SourceFilter::Audiobookshelf);
        }
        if has_local || current == library_view::SourceFilter::Local {
            options.push(library_view::SourceFilter::Local);
        }

        let is_open = self.source_menu_open;
        let button = div()
            .id("source-switcher")
            .cursor_pointer()
            .h(px(ui::metrics::size::SIDEBAR_ROW))
            .px(px(10.))
            .rounded(px(ui::metrics::radius::ROW))
            .when(is_open, |el| el.bg(theme.colors.fill))
            .hover(|s| s.bg(theme.colors.fill))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                ui::icon(icon_for(current))
                    .flex_none()
                    .size(px(16.))
                    .text_color(if current == library_view::SourceFilter::All {
                        theme.colors.ink_secondary
                    } else {
                        theme.accent.text
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .type_style(ui::text::BODY_MEDIUM)
                    .text_color(theme.colors.ink)
                    .child(current.label()),
            )
            .child(
                ui::icon(Icon::SwitchVertical)
                    .flex_none()
                    .size(px(14.))
                    .text_color(theme.colors.ink_secondary),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.source_menu_open = !this.source_menu_open;
                cx.notify();
            }));

        let menu = is_open.then(|| {
            let mut list = div()
                .p(px(5.))
                .rounded(px(10.))
                .bg(theme.colors.surface_raised)
                .border_1()
                .border_color(theme.colors.hairline)
                .shadow_md()
                .flex()
                .flex_col()
                .gap(px(2.));
            for option in options {
                let selected = option == current;
                let count = count_for(option);
                list = list.child(
                    div()
                        .id(("source-opt", option as usize))
                        .cursor_pointer()
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(6.))
                        .when(selected, |row| row.bg(theme.colors.fill))
                        .hover(|s| s.bg(theme.colors.fill))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            ui::icon(icon_for(option))
                                .flex_none()
                                .size(px(14.))
                                .text_color(if selected {
                                    theme.accent.text
                                } else {
                                    theme.colors.ink_secondary
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .type_style(if selected {
                                    ui::text::CAPTION_MEDIUM
                                } else {
                                    ui::text::CAPTION
                                })
                                .text_color(theme.colors.ink)
                                .child(option.label()),
                        )
                        .child(
                            div()
                                .type_style(ui::text::FOOTNOTE.tabular())
                                .text_color(theme.colors.ink_secondary)
                                .child(count.to_string()),
                        )
                        .when(selected, |row| {
                            row.child(
                                ui::icon(Icon::Tick)
                                    .flex_none()
                                    .size(px(13.))
                                    .text_color(theme.accent.text),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_source_filter(option, cx);
                        })),
                );
            }
            if !has_abs {
                list =
                    list.child(div().h(px(1.)).my(px(4.)).bg(theme.colors.hairline))
                        .child(
                            div()
                                .id("source-connect-abs")
                                .cursor_pointer()
                                .px(px(8.))
                                .py(px(6.))
                                .rounded(px(6.))
                                .hover(|s| s.bg(theme.colors.fill))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    ui::icon(Icon::Plus)
                                        .flex_none()
                                        .size(px(14.))
                                        .text_color(theme.accent.text),
                                )
                                .child(
                                    div()
                                        .type_style(ui::text::CAPTION)
                                        .text_color(theme.colors.ink)
                                        .child("Connect Audiobookshelf"),
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_abs_connect(window, cx)
                                })),
                        );
            }
            list
        });

        Some(
            div()
                .pt(px(8.))
                .pb(px(8.))
                .mt(px(4.))
                .border_t_1()
                .border_color(theme.colors.hairline)
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(menu)
                .child(button)
                .into_any_element(),
        )
    }

    /// Two-step Audiobookshelf connection modal (Server address -> Sign in).
    fn abs_connect_sheet(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.abs_connecting {
            return None;
        }
        let theme = cx.theme().clone();
        let muted = theme.colors.ink_secondary;
        let probed = self.abs_probed.clone();
        let working = self.abs_working;

        let body = if let Some(status) = probed {
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .type_style(ui::text::BODY_MEDIUM)
                        .text_color(theme.colors.ink)
                        .child(format!("Audiobookshelf server {}", status.version)),
                )
                .when(status.is_http, |col| {
                    col.child(
                        div()
                            .p(px(12.))
                            .rounded(px(8.))
                            .bg(theme.colors.fill)
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION_MEDIUM)
                                    .text_color(theme.accent.text)
                                    .child("Unencrypted connection (http)"),
                            )
                            .child(
                                div()
                                    .type_style(ui::text::CAPTION)
                                    .text_color(muted)
                                    .child("Your password will be sent without HTTPS. Only continue on a private network you trust (like Tailscale or home Wi-Fi)."),
                            ),
                    )
                })
                .child(TextField::new(&self.abs_username).aria_label("Username"))
                .child(TextField::new(&self.abs_password).aria_label("Password"))
                .child(
                    div()
                        .type_style(ui::text::CAPTION)
                        .text_color(muted)
                        .child("Your password goes only to this server. Unabridged doesn’t keep it."),
                )
                .children(self.abs_error.clone().map(|err| {
                    div()
                        .type_style(ui::text::CAPTION)
                        .text_color(theme.accent.text)
                        .child(err)
                }))
                .child(
                    div()
                        .mt(px(4.))
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            Button::new("abs-back")
                                .label("Back")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.abs_probed = None;
                                    this.abs_error = None;
                                    this.abs_password
                                        .update(cx, |input, cx| input.set_value("", window, cx));
                                    this.abs_address
                                        .update(cx, |input, cx| input.focus(window, cx));
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("abs-sign-in")
                                .label(if working { "Signing in…" } else { "Sign in" })
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.abs_sign_in_submit(window, cx);
                                })),
                        ),
                )
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .type_style(ui::text::CAPTION)
                        .text_color(muted)
                        .child("Enter the address you open Audiobookshelf with in your browser."),
                )
                .child(TextField::new(&self.abs_address).aria_label("Server address"))
                .children(self.abs_error.clone().map(|err| {
                    div()
                        .type_style(ui::text::CAPTION)
                        .text_color(theme.accent.text)
                        .child(err)
                }))
                .child(
                    div()
                        .mt(px(4.))
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            Button::new("abs-cancel")
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_abs_connect(window, cx);
                                })),
                        )
                        .child(
                            Button::new("abs-continue")
                                .label(if working { "Checking…" } else { "Continue" })
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.abs_probe_submit(cx);
                                })),
                        ),
                )
        };

        let title = if self.abs_probed.is_some() {
            "Sign in to Audiobookshelf"
        } else {
            "Connect Audiobookshelf"
        };

        Some(
            div()
                .id("abs-connect-backdrop")
                .absolute()
                .inset_0()
                .bg(gpui_kit::black().opacity(0.45))
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(|this, _, window, cx| this.close_abs_connect(window, cx)))
                .on_key_down(
                    cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            this.close_abs_connect(window, cx);
                            cx.stop_propagation();
                        }
                    }),
                )
                .child(
                    div()
                        .id("abs-connect-dialog")
                        .track_focus(&self.abs_dialog_focus)
                        .key_context("ModalSheet")
                        .w(px(420.))
                        .p(px(24.))
                        .rounded(px(16.))
                        .bg(theme.colors.surface_raised)
                        .elevation(Elevation::FloatingPlayer, &theme, window)
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .type_style(ui::text::LEAD)
                                        .text_color(theme.colors.ink)
                                        .child(title),
                                )
                                .child(
                                    IconButton::new("abs-close", Icon::Cancel, 14.)
                                        .hit_area(24.)
                                        .hover_fill(theme.colors.fill)
                                        .tooltip("Close")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_abs_connect(window, cx);
                                        })),
                                ),
                        )
                        .child(body),
                )
                .into_any_element(),
        )
    }
}
