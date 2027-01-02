//! Shell setup and navigation between pages.
use crate::*;

/// How wide the PDF's pages are drawn, in points: fitted to the area (up to
/// a comfortable width), times the zoom.
pub(crate) fn pdf_page_width(view: &BookPdf) -> f32 {
    const PAGE_MAX: f32 = 960.;
    let area = view.area_width.get();
    let fitted = if area > 0. {
        (area - 72.).clamp(200., PAGE_MAX)
    } else {
        PAGE_MAX
    };
    fitted * view.zoom
}

impl Shell {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search the Audible catalog"));
        let library_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search titles, authors or narrators")
        });
        let episode_search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search episodes")
                .clean_on_escape()
        });
        let settings_search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search settings")
                .clean_on_escape()
        });
        let sign_in_address =
            cx.new(|cx| InputState::new(window, cx).placeholder("Paste the address here"));
        let abs_address = cx.new(|cx| InputState::new(window, cx).placeholder("books.example.com"));
        let abs_username = cx.new(|cx| InputState::new(window, cx).placeholder("Username"));
        let abs_password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Password")
                .masked(true)
        });
        let transcript_search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search this chapter and chapter names")
                .clean_on_escape()
        });
        let font_system_search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Filter installed fonts")
                .clean_on_escape()
        });
        let font_import_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Google Font name, link, or .ttf/.otf URL")
                .clean_on_escape()
        });
        let font_picker_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search fonts or type any Google Font name…")
        });
        let custom_fonts = fonts::load_manifest();
        let mut recent_fonts = fonts::load_recent_fonts();
        if recent_fonts.is_empty() {
            fonts::push_recent_font(
                &mut recent_fonts,
                cx.theme().settings.read_along_font_family().as_ref(),
            );
        }
        // Listing every installed font is slow; don't hold up the first window.
        let text_system = cx.text_system().clone();
        cx.spawn(async move |this, cx| {
            let names = cx
                .background_spawn(async move { text_system.all_font_names() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.system_fonts = fonts::installed_fonts(names, &this.custom_fonts);
                cx.notify();
            });
        })
        .detach();
        let log_view = views::trackers::LogView::new(window, cx);
        let mut subscriptions = vec![
            cx.observe_window_appearance(window, |_, window, cx| {
                ui::Theme::sync_system_appearance(window.appearance(), cx);
                sync_app_icon(window.appearance(), cx);
            }),
            // Coming back to the app picks up listening done on other devices
            // and books added since launch.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.refresh_library(cx);
                    this.refresh_explore(cx);
                    this.check_feedback_on_return(cx);
                }
            }),
            // Not by the focus, which a click on a book leaves where it was. Whatever
            // is open above the page takes Escape first.
            cx.observe_keystrokes(|this, event, _, cx| {
                if event.keystroke.key == "escape"
                    && event.keystroke.modifiers.number_of_modifiers() == 0
                    && event.action.is_none()
                {
                    this.stop_selecting(cx);
                }
            }),
            cx.subscribe(
                &library_search,
                |this: &mut Self, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        // Typing in the toolbar field shows results; clearing it
                        // returns to the library.
                        let empty = input.read(cx).value().trim().is_empty();
                        if !empty && this.page != Page::Search {
                            this.page = Page::Search;
                        } else if empty && this.page == Page::Search {
                            this.page = Page::Library;
                        }
                        cx.notify();
                    }
                },
            ),
            cx.subscribe(
                &episode_search,
                |this: &mut Self, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        if this.searching_episodes(cx) {
                            this.load_more_episodes(cx);
                        }
                        cx.notify();
                    }
                },
            ),
            cx.subscribe(
                &settings_search,
                |_: &mut Self, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            ),
            cx.subscribe(&search, |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.search_catalog(cx);
                }
            }),
            cx.subscribe(
                &transcript_search,
                |this: &mut Self, input, event: &InputEvent, cx| match event {
                    InputEvent::Change => {
                        this.transcript_match_cursor = None;
                        this.transcript_search_scroll
                            .set_offset(point(px(0.), px(0.)));
                        if input.read(cx).value().trim().is_empty() {
                            this.read_along_follow.recenter();
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter { shift, .. } => {
                        this.jump_transcript_match(!*shift, cx);
                    }
                    _ => {}
                },
            ),
            cx.subscribe(
                &sign_in_address,
                |this: &mut Self, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.submit_sign_in_address(cx);
                    }
                },
            ),
            cx.subscribe(
                &abs_address,
                |this: &mut Self, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.abs_probe_submit(cx);
                    }
                },
            ),
            cx.subscribe_in(
                &abs_username,
                window,
                |this: &mut Self, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.abs_sign_in_submit(window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &abs_password,
                window,
                |this: &mut Self, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.abs_sign_in_submit(window, cx);
                    }
                },
            ),
            cx.subscribe(
                &font_system_search,
                |_: &mut Self, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            ),
            cx.subscribe(
                &font_import_input,
                |this: &mut Self, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.import_font_from_input(cx);
                    }
                },
            ),
            cx.subscribe_in(
                &font_picker_input,
                window,
                |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.font_picker_cursor = 0;
                        this.font_picker_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        this.activate_font_picker_selection(window, cx);
                    }
                    _ => {}
                },
            ),
        ];
        subscriptions.extend(log_view.subscriptions(window, cx));
        let marketplaces = SearchableVec::new(
            Marketplace::ALL
                .iter()
                .map(|m| m.display_name())
                .collect::<Vec<_>>(),
        );
        let suggested_marketplace = region::suggested_marketplace();
        let selected = suggested_marketplace
            .and_then(|suggestion| {
                Marketplace::ALL
                    .iter()
                    .position(|market| *market == suggestion)
            })
            .map(gpui_kit::component::IndexPath::new);
        let marketplace = cx.new(|cx| SelectState::new(marketplaces, selected, window, cx));
        let mut shell = Self {
            page: Page::Library,
            main_window: Some(window.window_handle()),
            mini_window: None,
            mini_book_time: false,
            mini_opening: false,
            main_opening: false,
            mini_closing: false,
            previous_page: Page::Library,
            selected_book: None,
            selected_catalog_book: None,
            book_pdf: None,
            seek_generation: 0,
            navigation_generation: 0,
            bookmarks: Vec::new(),
            bookmarks_loading: false,
            sleep: SleepTimer::Off,
            account: Account::Loading,
            marketplace,
            suggested_marketplace,
            sign_in_note: None,
            sign_in_watch: 0,
            sign_in_clipboard: None,
            sign_in_address,
            sign_in_manual: false,
            connecting_after_sign_in: false,
            ask_where_to_save_sign_in: false,
            abs_connecting: false,
            abs_address,
            abs_username,
            abs_password,
            abs_probed: None,
            abs_working: false,
            abs_error: None,
            abs_connection: crate::abs::connection(),
            source_menu_open: false,
            search,
            library_search,
            settings_search,
            settings_tab: views::settings::SettingsTab::Appearance,
            settings_tab_pinned: false,
            settings_scroll: Default::default(),
            transcript_search,
            transcript_search_scroll: Default::default(),
            transcript_match_cursor: None,
            browse_name: None,
            podcast: None,
            episode_search,
            _subscriptions: subscriptions,
            search_results: Vec::new(),
            showing_search: false,
            explore_feed: None,
            explore_loading: false,
            explore_waiting: None,
            explore_fetched: None,
            explore_picked: 0,
            explore_shelves: Default::default(),
            releases: Default::default(),
            library_filters: Default::default(),
            selection: None,
            scrolls: Default::default(),
            searching: false,
            search_message: None,
            import: library::LocalImport::Idle,
            download_notice: None,
            place_problem: None,
            listening_span: None,
            place_elsewhere: None,
            book_menu: None,
            book_menu_return_focus: None,
            book_menu_needs_focus: false,
            whats_new_return_focus: None,
            whats_new_needs_focus: false,
            feedback_return_focus: None,
            completed: None,
            undo: None,
            download: None,
            downloads_waiting: Default::default(),
            player: None,
            library_fetched: None,
            refreshing: false,
            pending_purchase: None,
            adding_to_library: None,
            recently_added: Vec::new(),
            confirm_sign_out: false,
            confirm_abs_sign_out: false,
            abs_dialog_focus: cx.focus_handle(),
            confirm_clear_downloads: false,
            confirm_speech_model: None,
            read_along_menu_open: None,
            read_along_context_menu: None,
            read_along_context_menu_return_focus: None,
            read_along_context_menu_needs_focus: false,
            custom_fonts,
            recent_fonts,
            system_fonts: Vec::new(),
            font_system_search,
            font_import_input,
            font_import_busy: false,
            font_import_notice: None,
            font_picker_open: false,
            font_picker_needs_focus: false,
            font_picker_return_focus: None,
            font_picker_input,
            font_picker_cursor: 0,
            font_picker_scroll: Default::default(),
            read_along_open: false,
            sleep_choice: "Off",
            prefs: backend::load_playback(),
            whats_new_row: false,
            whats_new_since: None,
            whats_new_open: false,
            read_along: None,
            transcribe_whole_book_asin: None,
            confirm_retranscribe_book: false,
            transcribe_counts_cache: std::cell::RefCell::new(None),
            speech_model_busy: false,
            speech_model_progress: None,
            speech_download: None,
            pack_removing: None,
            pack_download: None,
            packs_open: false,
            all_packs_shown: false,
            read_along_follow: Default::default(),
            mini_follow: Default::default(),
            mini_lyrics: false,
            mini_lyrics_from: 0.,
            mini_lyrics_at: None,
            chapter_picker_scroll: Default::default(),
            chapters_toggled: Default::default(),
            covers: Default::default(),
            cover_urls: Default::default(),
            covers_pending: Default::default(),
            palettes: Default::default(),
            media: Default::default(),
            discord: Default::default(),
            reading_log: trackers::Log::open()
                .inspect_err(|error| eprintln!("Could not open the reading log: {error:#}"))
                .ok(),
            log_hearing: None,
            log_done: None,
            log_view,
            discord_sheet_open: false,
            discord_return_focus: None,
            discord_sheet_needs_focus: false,
            feedback: None,
            feedback_generation: 0,
            feedback_email: String::new(),
            conversations: conversations::Conversations::load(),
            conversations_sheet: None,
            conversations_return_focus: None,
        };
        shell.restore(cx);
        shell.offer_whats_new(cx);
        shell.check_feedback_on_return(cx);
        // Closing the last window lets go of this view before the app quits.
        cx.on_release(|shell, _| {
            shell.close_reading_log();
            shell.keep_own_place();
            crate::discord::shutdown();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let mut ticks = 0u32;
            let mut shown_second = None;
            let mut shown_buffering = false;
            #[cfg(not(target_os = "macos"))]
            let mut shown_update = false;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        if this.download.is_some() {
                            cx.notify();
                        }
                        this.run_media_commands(cx);
                        // The sidebar's "Update ready" row comes and goes with
                        // the background updater.
                        #[cfg(not(target_os = "macos"))]
                        {
                            let ready = crate::self_update::ready_version().is_some();
                            if ready != shown_update {
                                shown_update = ready;
                                cx.notify();
                            }
                        }
                        let due = this.sleep.due(
                            std::time::Instant::now(),
                            this.player
                                .as_ref()
                                .map(|active| (&active.asin, active.player.position())),
                        );
                        if due {
                            if let Some(active) = &mut this.player {
                                active.player.pause();
                                active.was_playing = false;
                            }
                            this.finish_listening_span(None);
                            this.sleep = SleepTimer::Off;
                            this.sync_position(cx);
                            this.download_notice = Some("Sleep timer stopped playback.".into());
                            cx.notify();
                        }
                        // Advance multi-file ABS tracks and recover stalled streams BEFORE
                        // checking `ended`, so mid-book track ends don't clear `was_playing`.
                        this.recover_stream(cx);
                        let ended = this.player.as_ref().is_some_and(|p| {
                            if p.abs_switching_track {
                                return false;
                            }
                            if let Some(multi) = &p.abs_multi
                                && p.abs_track_index + 1 < multi.track_count()
                                && p.player.error().is_none()
                            {
                                return false;
                            }
                            p.was_playing && !p.player.is_playing()
                        });
                        if ended {
                            // Playback ran out at the end of the book (the last
                            // chapter's end): mark it finished, as Audible does.
                            let reached_end = this
                                .player
                                .as_ref()
                                .filter(|p| p.player.error().is_none())
                                .filter(|p| p.player.at_end())
                                .map(|p| p.asin.clone());
                            if let Some(asin) = reached_end {
                                let end_ms = this
                                    .player
                                    .as_ref()
                                    .map(|p| (p.player.duration().max(0.) * 1000.) as u64);
                                this.finish_listening_span(end_ms);
                                this.book_completed(asin, cx);
                            }
                            if let Some(player) = &mut this.player {
                                player.was_playing = false;
                                // A stream that lost its connection stops too.
                                if let Some(error) = player.player.error() {
                                    this.download_notice = Some(if player.is_streaming() {
                                        format!("Playback stopped: {error}. Check your connection, or download the book to listen offline.")
                                    } else {
                                        format!("Playback stopped: {error}")
                                    });
                                }
                            }
                            this.sync_position(cx);
                            cx.notify();
                        }
                        if (this.read_along_open && this.page == Page::NowPlaying)
                            || (this.mini_lyrics && this.mini_window.is_some())
                        {
                            this.ensure_read_along(cx);
                            this.follow_read_along(cx);
                            cx.notify();
                        }
                        let buffering = this.player.as_ref().is_some_and(|p| p.player.is_buffering());
                        if buffering != shown_buffering {
                            shown_buffering = buffering;
                            cx.notify();
                        }
                        let playing_at = this
                            .player
                            .as_ref()
                            .filter(|p| p.player.is_playing())
                            .map(|active| active.player.position());
                        if let Some(position) = playing_at {
                            ticks += 1;
                            if ticks >= 150 {
                                this.sync_position(cx);
                                ticks = 0;
                            }
                            // Times show whole seconds: redraw once a second, not
                            // on every tick. Each redraw repaints the whole window.
                            let second = position.max(0.) as u64;
                            if shown_second != Some(second) {
                                shown_second = Some(second);
                                cx.notify();
                            }
                        } else {
                            shown_second = None;
                            // A resumed book waits a full turn to be saved, so
                            // catching up with other devices comes first.
                            ticks = 0;
                        }
                        this.sync_media(cx);
                        this.sync_discord();
                        this.tick_listening_span();
                        this.tick_reading_log(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        shell
    }

    pub(crate) fn content_scroll(&self) -> &gpui_kit::ScrollHandle {
        &self.scrolls[self.page as usize]
    }

    pub(crate) fn scroll_to_top(&self) {
        self.content_scroll().set_offset(point(px(0.), px(0.)));
    }

    /// Opens a page at its top. Going back sets `page` instead, which keeps
    /// the place the listener left.
    pub(crate) fn show_from_top(&mut self, page: Page) {
        self.page = page;
        self.navigation_generation += 1;
        self.scroll_to_top();
    }

    pub(crate) fn open_book(&mut self, asin: audible::Asin, cx: &mut Context<Self>) {
        // Opening a podcast episode navigates to its parent podcast page when owned.
        let target = match &self.account {
            Account::Ready(library) => library
                .find(&asin)
                .and_then(|item| item.parent_asin.as_deref())
                .and_then(|parent| audible::Asin::new(parent).ok())
                .filter(|parent| {
                    library
                        .items
                        .iter()
                        .any(|b| &b.asin == parent && podcasts::has_episodes(b))
                })
                .unwrap_or(asin),
            _ => asin,
        };
        let podcast = matches!(&self.account, Account::Ready(library)
            if library.find(&target).is_some_and(podcasts::has_episodes));
        self.selected_book = Some(target.clone());
        if self.page != Page::Book && self.page != Page::CatalogBook {
            self.previous_page = self.page;
        }
        self.show_from_top(Page::Book);
        if podcast {
            self.open_podcast(target, cx);
        }
        cx.notify();
    }

    /// Shows a book's PDF, downloading it and drawing its pages the first time.
    pub(crate) fn open_book_pdf(
        &mut self,
        asin: audible::Asin,
        title: String,
        cx: &mut Context<Self>,
    ) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let key = library.account_key.clone();
        if self.page != Page::BookPdf {
            self.previous_page = self.page;
        }
        self.page = Page::BookPdf;
        self.navigation_generation += 1;
        cx.notify();
        // Already open (or still loading): show it as it is rather than load
        // it a second time alongside.
        if self
            .book_pdf
            .as_ref()
            .is_some_and(|view| view.asin == asin && view.error.is_none())
        {
            return;
        }
        self.book_pdf = Some(BookPdf {
            asin: asin.clone(),
            title,
            file: None,
            pages: Vec::new(),
            list: gpui_kit::ListState::new(0, gpui_kit::ListAlignment::Top, px(600.)),
            page: Default::default(),
            error: None,
            zoom: 1.,
            sharp: None,
            sharp_requested: false,
            area_width: Default::default(),
            text: Default::default(),
            selection: None,
            selecting: None,
        });
        cx.spawn(async move |this, cx| {
            let fetch_asin = asin.clone();
            let fetch_key = key.clone();
            let file = cx
                .background_spawn(async move { backend::book_pdf(&fetch_key, &fetch_asin) })
                .await;
            let file = match file {
                Ok(file) => file,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(view) = this.book_pdf.as_mut().filter(|view| view.asin == asin)
                        {
                            view.error = Some(format!("Could not get the companion PDF: {error}"));
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = this.book_pdf.as_mut().filter(|view| view.asin == asin) {
                    view.file = Some(file.clone());
                }
                cx.notify();
            });
            let draw_asin = asin.clone();
            let key_for_place = key.clone();
            let pages = cx
                .background_spawn(async move {
                    backend::book_pdf_pages(&key, &draw_asin, &file, pdf::PAGE_WIDTH)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let mut restore_zoom = None;
                if let Some(view) = this.book_pdf.as_mut().filter(|view| view.asin == asin) {
                    match pages {
                        Ok(pages) => {
                            view.list.reset(pages.len());
                            view.pages = pages;
                            // The list is mid-scroll when it calls this, so the
                            // place is read once it's done.
                            let shell = cx.entity().downgrade();
                            view.list.set_scroll_handler(move |_, _, cx| {
                                let shell = shell.clone();
                                cx.defer(move |cx| {
                                    let _ = shell.update(cx, |this, cx| this.note_pdf_place(cx));
                                });
                            });
                            // Back where you left off.
                            let place = backend::pdf_place(&key_for_place, &asin);
                            if let Some((page, _)) = place
                                && page < view.pages.len()
                            {
                                view.page.set(page);
                                view.list.scroll_to(gpui_kit::ListOffset {
                                    item_ix: page,
                                    offset_in_item: px(0.),
                                });
                            }
                            if let Some((_, zoom)) = place
                                && zoom != 1.
                            {
                                restore_zoom = Some(zoom);
                            }
                        }
                        Err(error) => view.error = Some(error.to_string()),
                    }
                }
                if let Some(zoom) = restore_zoom {
                    this.zoom_pdf(zoom, cx);
                }
                cx.notify();
            });
            // Then the text on each page, for selecting and copying.
            let Some((key, file)) = this
                .read_with(cx, |this, _| {
                    let view = this.book_pdf.as_ref().filter(|view| view.asin == asin)?;
                    let Account::Ready(library) = &this.account else {
                        return None;
                    };
                    Some((library.account_key.clone(), view.file.clone()?))
                })
                .ok()
                .flatten()
            else {
                return;
            };
            let text_asin = asin.clone();
            let text = cx
                .background_spawn(async move { backend::book_pdf_text(&key, &text_asin, &file) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = this.book_pdf.as_mut().filter(|view| view.asin == asin)
                    && let Ok(text) = text
                    && text.len() == view.pages.len()
                {
                    view.text = std::rc::Rc::new(text);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Zooms the PDF view to `zoom` (1 fits the window), keeping the same
    /// spot of the page at the top.
    pub(crate) fn zoom_pdf(&mut self, zoom: f32, cx: &mut Context<Self>) {
        let Some(view) = self.book_pdf.as_mut() else {
            return;
        };
        let mut zoom = zoom.clamp(0.5, 4.);
        // Settle on "fit" when a gesture passes close by it.
        if (zoom - 1.).abs() < 0.03 {
            zoom = 1.;
        }
        if zoom == view.zoom || view.pages.is_empty() {
            return;
        }
        let top = view.list.logical_scroll_top();
        let ratio = zoom / view.zoom;
        view.zoom = zoom;
        self.save_pdf_place(cx);
        let Some(view) = self.book_pdf.as_mut() else {
            return;
        };
        view.list.remeasure();
        view.list.scroll_to(gpui_kit::ListOffset {
            item_ix: top.item_ix,
            offset_in_item: top.offset_in_item * ratio,
        });
        let wants_sharp = zoom > 1.05 && !view.sharp_requested;
        if wants_sharp {
            view.sharp_requested = true;
        }
        let pending = wants_sharp
            .then(|| view.file.clone())
            .flatten()
            .zip(match &self.account {
                Account::Ready(library) => Some(library.account_key.clone()),
                _ => None,
            });
        if let Some((file, key)) = pending {
            let asin = view.asin.clone();
            cx.spawn(async move |this, cx| {
                let draw_asin = asin.clone();
                let sharp = cx
                    .background_spawn(async move {
                        backend::book_pdf_pages(&key, &draw_asin, &file, pdf::SHARP_WIDTH)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(view) = this.book_pdf.as_mut().filter(|view| view.asin == asin)
                        && let Ok(sharp) = sharp
                        && sharp.len() == view.pages.len()
                    {
                        view.sharp = Some(sharp);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Reads which page is in the middle of the view, for "Page 3 of 12",
    /// and remembers it for next time.
    pub(crate) fn note_pdf_place(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.book_pdf.as_ref() else {
            return;
        };
        let top = view.list.logical_scroll_top();
        let page_height = |index: usize| {
            view.pages
                .get(index)
                .map(|page| pdf_page_width(view) * page.height as f32 / page.width.max(1) as f32)
                .unwrap_or(0.)
        };
        // The page counts as current once its top half has scrolled by.
        let mut current = top.item_ix;
        if ui::scale::design(top.offset_in_item) > page_height(current) / 2. {
            current += 1;
        }
        let current = current.min(view.pages.len().saturating_sub(1));
        if view.page.replace(current) != current {
            self.save_pdf_place(cx);
            cx.notify();
        }
    }

    fn save_pdf_place(&self, cx: &mut Context<Self>) {
        let (Some(view), Account::Ready(library)) = (&self.book_pdf, &self.account) else {
            return;
        };
        let key = library.account_key.clone();
        let asin = view.asin.clone();
        let (page, zoom) = (view.page.get(), view.zoom);
        cx.background_spawn(async move { backend::save_pdf_place(&key, &asin, page, zoom) })
            .detach();
    }

    /// The arrow keys, Page Up and Page Down, Home and End, on the PDF.
    pub(crate) fn scroll_pdf(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.book_pdf.as_ref().filter(|view| !view.pages.is_empty()) else {
            return false;
        };
        let screen = ui::scale::design(view.list.viewport_bounds().size.height).max(200.);
        match key {
            "up" => view.list.scroll_by(px(-60.)),
            "down" => view.list.scroll_by(px(60.)),
            "pageup" => view.list.scroll_by(px(-(screen - 60.))),
            "pagedown" => view.list.scroll_by(px(screen - 60.)),
            "home" => view.list.scroll_to(gpui_kit::ListOffset {
                item_ix: 0,
                offset_in_item: px(0.),
            }),
            "end" => view.list.scroll_to_reveal_item(view.pages.len() - 1),
            _ => return false,
        }
        self.note_pdf_place(cx);
        cx.notify();
        true
    }

    /// Which page a window position is over, and where on it, as fractions
    /// of the page from its top left (held to the page's edges).
    fn pdf_point(&self, position: gpui_kit::Point<gpui_kit::Pixels>) -> Option<pdf::TextPoint> {
        let view = self.book_pdf.as_ref()?;
        let width = f32::from(px(pdf_page_width(view)));
        let viewport = view.list.viewport_bounds();
        let mut best: Option<(f32, usize, f32, f32)> = None;
        for index in view.list.logical_scroll_top().item_ix..view.pages.len() {
            let Some(item) = view.list.bounds_for_item(index) else {
                break;
            };
            if item.origin.y > viewport.origin.y + viewport.size.height {
                break;
            }
            let page = &view.pages[index];
            let height = width * page.height as f32 / page.width.max(1) as f32;
            let left = f32::from(item.origin.x) + (f32::from(item.size.width) - width) / 2.;
            let top = f32::from(item.origin.y);
            let (x, y) = (f32::from(position.x), f32::from(position.y));
            let off = (top - y).max(y - (top + height)).max(0.);
            if best.is_none_or(|(closest, ..)| off < closest) {
                best = Some((
                    off,
                    index,
                    ((x - left) / width).clamp(0., 1.),
                    ((y - top) / height).clamp(0., 1.),
                ));
            }
        }
        let (_, page, x, y) = best?;
        let index = pdf::nearest_char(view.text.get(page)?, x, y)?;
        Some(pdf::TextPoint { page, index })
    }

    /// A press on a page: starts a selection, or with two or three clicks
    /// selects the word or the line.
    pub(crate) fn pdf_press(
        &mut self,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        clicks: usize,
        cx: &mut Context<Self>,
    ) {
        let point = self.pdf_point(position);
        let Some(view) = self.book_pdf.as_mut() else {
            return;
        };
        let Some(point) = point else {
            view.selection = None;
            cx.notify();
            return;
        };
        let page = &view.text[point.page];
        let range = match clicks {
            2 => Some(pdf::word_at(page, point.index)),
            3.. => Some(pdf::line_at(page, point.index)),
            _ => None,
        };
        view.selection = Some(match range {
            Some((start, end)) => (
                pdf::TextPoint {
                    page: point.page,
                    index: start,
                },
                pdf::TextPoint {
                    page: point.page,
                    index: end,
                },
            ),
            None => (point, point),
        });
        view.selecting = Some(clicks > 1);
        cx.notify();
    }

    /// Dragging extends the selection to the character under the pointer.
    pub(crate) fn pdf_drag(
        &mut self,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self
            .book_pdf
            .as_ref()
            .is_none_or(|view| view.selecting.is_none())
        {
            return;
        }
        let point = self.pdf_point(position);
        if let Some(view) = self.book_pdf.as_mut()
            && let (Some(point), Some((anchor, focus))) = (point, view.selection.as_mut())
            && *focus != point
        {
            // A word or line picked by clicking stays whole as it grows.
            if point < *anchor && focus >= anchor {
                std::mem::swap(anchor, focus);
            }
            *focus = point;
            view.selecting = Some(true);
            cx.notify();
        }
    }

    /// Letting go: a click that never moved clears the selection.
    pub(crate) fn pdf_release(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = self.book_pdf.as_mut()
            && let Some(moved) = view.selecting.take()
        {
            if !moved {
                view.selection = None;
            }
            cx.notify();
        }
    }

    pub(crate) fn copy_pdf_text(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.book_pdf.as_ref() else {
            return;
        };
        let Some((anchor, focus)) = view.selection else {
            return;
        };
        let text = pdf::selected_text(&view.text, anchor.min(focus), anchor.max(focus));
        if !text.is_empty() {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        }
    }

    pub(crate) fn select_all_pdf(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.book_pdf.as_mut() else {
            return;
        };
        let Some(last) = view.text.iter().rposition(|page| !page.is_empty()) else {
            return;
        };
        view.selection = Some((
            pdf::TextPoint { page: 0, index: 0 },
            pdf::TextPoint {
                page: last,
                index: view.text[last].len() - 1,
            },
        ));
        cx.notify();
    }

    /// ⌘+ and ⌘− zoom by a quarter.
    pub(crate) fn step_pdf_zoom(&mut self, larger: bool, cx: &mut Context<Self>) {
        if let Some(zoom) = self.book_pdf.as_ref().map(|view| view.zoom) {
            self.zoom_pdf(if larger { zoom * 1.25 } else { zoom / 1.25 }, cx);
        }
    }

    /// Whether a store book is already in the library.
    pub(crate) fn owns(&self, asin: &audible::Asin) -> bool {
        matches!(&self.account, Account::Ready(library)
            if library.items.iter().any(|item| &item.asin == asin))
    }

    pub(crate) fn open_catalog_book(
        &mut self,
        product: audible::models::Product,
        cx: &mut Context<Self>,
    ) {
        if self.owns(&product.asin) {
            self.open_book(product.asin, cx);
            return;
        }
        self.selected_catalog_book = Some(product);
        self.previous_page = if self.page == Page::NewReleases {
            Page::NewReleases
        } else {
            Page::Explore
        };
        self.show_from_top(Page::CatalogBook);
        cx.notify();
    }

    pub(crate) fn open_player(&mut self, cx: &mut Context<Self>) {
        if self.player.is_some() {
            if self.page != Page::NowPlaying {
                self.previous_page = self.page;
            }
            self.page = Page::NowPlaying;
            self.navigation_generation += 1;
            cx.notify();
        }
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        let destination = if self.previous_page == self.page {
            Page::Library
        } else {
            self.previous_page
        };
        self.page = destination;
        self.previous_page = if destination == Page::CatalogBook {
            Page::Explore
        } else {
            Page::Library
        };
        self.navigation_generation += 1;
        cx.notify();
    }

    /// Where the back link goes, named for the destination.
    pub(crate) fn back_label(&self) -> &'static str {
        let destination = if self.previous_page == self.page {
            Page::Library
        } else {
            self.previous_page
        };
        page_name(destination)
    }

    /// True when Audible Explore should be shown in the sidebar.
    pub(crate) fn shows_explore(&self) -> bool {
        !self.own_files_only()
            && matches!(
                self.prefs.source_filter,
                library_view::SourceFilter::All | library_view::SourceFilter::Audible
            )
    }

    /// Switches which book source is shown across Home and Library, saving the
    /// preference between launches.
    pub(crate) fn set_source_filter(
        &mut self,
        filter: library_view::SourceFilter,
        cx: &mut Context<Self>,
    ) {
        self.prefs.source_filter = filter;
        self.source_menu_open = false;
        self.save_prefs(cx);
        if !self.shows_explore()
            && matches!(
                self.page,
                Page::Explore | Page::NewReleases | Page::CatalogBook
            )
        {
            self.page = Page::Library;
        }
        cx.notify();
    }

    /// Opens the Audiobookshelf connect flow (from Welcome, Switcher, or Settings).
    pub(crate) fn open_abs_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.abs_connecting = true;
        self.abs_probed = None;
        self.abs_error = None;
        self.abs_working = false;
        self.source_menu_open = false;
        self.abs_password
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.abs_address
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn close_abs_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.abs_connecting = false;
        self.abs_probed = None;
        self.abs_error = None;
        self.abs_working = false;
        self.abs_password
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    pub(crate) fn abs_probe_submit(&mut self, cx: &mut Context<Self>) {
        if self.abs_working {
            return;
        }
        let address = self.abs_address.read(cx).value().trim().to_string();
        if address.is_empty() {
            self.abs_error = Some("Enter your server address.".into());
            cx.notify();
            return;
        }
        self.abs_working = true;
        self.abs_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { crate::abs::probe(address) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.abs_working = false;
                match result {
                    Ok(status) => {
                        this.abs_probed = Some(status);
                        this.abs_error = None;
                    }
                    Err(err) => {
                        this.abs_error = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn abs_sign_in_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.abs_working {
            return;
        }
        let Some(status) = self.abs_probed.clone() else {
            return;
        };
        let username = self.abs_username.read(cx).value().trim().to_string();
        let password = self.abs_password.read(cx).value().to_string();
        if username.is_empty() {
            self.abs_error = Some("Enter your username.".into());
            cx.notify();
            return;
        }
        // Clear plaintext password from the UI input immediately after reading it.
        self.abs_password
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.abs_working = true;
        self.abs_error = None;
        cx.notify();
        let server_url = status.server_url;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { crate::abs::sign_in(server_url, username, password) },
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                this.abs_working = false;
                match result {
                    Ok(conn) => {
                        this.abs_connection = Some(conn);
                        this.abs_connecting = false;
                        this.abs_probed = None;
                        this.abs_error = None;
                        match &mut this.account {
                            Account::Ready(library) => {
                                crate::abs::merge(library);
                                this.index_covers(cx);
                            }
                            _ => {
                                this.account = Account::Ready(backend::own_files());
                                this.index_covers(cx);
                                this.page = Page::Library;
                            }
                        }
                        this.download_notice = Some("Connected to Audiobookshelf.".into());
                    }
                    Err(err) => {
                        this.abs_error = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn abs_refresh(&mut self, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async {
                    let res = crate::abs::refresh();
                    (res, crate::abs::connection())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.refreshing = false;
                this.abs_connection = result.1;
                if let Account::Ready(library) = &mut this.account {
                    crate::abs::merge(library);
                    this.index_covers(cx);
                }
                if let Err(err) = result.0 {
                    this.download_notice = Some(format!("Audiobookshelf refresh failed: {err}"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Adds a Free Tier or Plus catalog item straight to the Audible library,
    /// transitioning directly to its Book/Podcast page once added (falling back
    /// to opening the Audible web page when ineligible).
    pub(crate) fn add_to_library(
        &mut self,
        asin: audible::Asin,
        fallback_url: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.adding_to_library.is_some() {
            return;
        }
        self.adding_to_library = Some(asin.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn({
                    let asin = asin.clone();
                    async move { backend::add_to_library(&asin) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                // Bail out if the user signed out or started another action while in flight.
                if this.adding_to_library.as_ref() != Some(&asin)
                    || !matches!(this.account, Account::Ready(_))
                {
                    return;
                }
                this.adding_to_library = None;
                let catalog_fallback = this
                    .selected_catalog_book
                    .clone()
                    .filter(|b| b.asin == asin)
                    .map(|product| audible::models::LibraryItem {
                        product,
                        purchase_date: Some(chrono::Utc::now().to_rfc3339()),
                        library_status: None,
                        percent_complete: Some(0.0),
                        is_finished: Some(false),
                        listening_status: None,
                        status: Some("Active".into()),
                        origin_type: None,
                        parent_asin: None,
                        pdf_url: None,
                    });
                match result {
                    Ok(backend::AddToLibrary::Added(item)) => {
                        this.adopt_added_item(*item, cx);
                    }
                    Ok(backend::AddToLibrary::AddedPending) => {
                        if let Some(item) = catalog_fallback {
                            this.adopt_added_item(item, cx);
                        } else {
                            this.library_fetched = None;
                            this.refresh_library(cx);
                        }
                    }
                    Ok(backend::AddToLibrary::Ineligible) => {
                        if let Some(url) = fallback_url {
                            cx.open_url(&url);
                            this.pending_purchase = Some(asin);
                        }
                    }
                    Err(error) => {
                        this.download_notice = Some(format!("Could not add to library: {error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn adopt_added_item(&mut self, item: audible::models::LibraryItem, cx: &mut Context<Self>) {
        let asin = item.asin.clone();
        self.recently_added.retain(|(b, _)| b.asin != asin);
        self.recently_added
            .push((item.clone(), std::time::Instant::now()));
        if let Account::Ready(library) = &mut self.account
            && !library.items.iter().any(|b| b.asin == asin)
        {
            library.items.insert(0, item);
        }
        self.pending_purchase = None;
        self.index_covers(cx);
        if self.page == Page::CatalogBook
            && self
                .selected_catalog_book
                .as_ref()
                .is_some_and(|b| b.asin == asin)
        {
            self.selected_catalog_book = None;
            self.open_book(asin, cx);
        }
        self.library_fetched = None;
        self.refresh_library(cx);
    }

    pub(crate) fn abs_sign_out(&mut self, cx: &mut Context<Self>) {
        self.confirm_abs_sign_out = false;
        if self
            .player
            .as_ref()
            .is_some_and(|active| crate::abs::is_abs(&active.asin))
        {
            self.close_player(cx);
        }
        if self
            .completed
            .as_ref()
            .is_some_and(|done| crate::abs::is_abs(&done.asin))
        {
            self.completed = None;
        }
        if self
            .podcast
            .as_ref()
            .is_some_and(|page| crate::abs::is_abs(&page.podcast))
        {
            self.podcast = None;
        }
        if self.selected_book.as_ref().is_some_and(crate::abs::is_abs) {
            self.selected_book = None;
            if self.page == Page::Book {
                self.page = Page::Library;
            }
        }
        self.bookmarks.retain(|(asin, _)| !crate::abs::is_abs(asin));
        let _ = crate::abs::sign_out();
        self.abs_connection = None;
        if self.prefs.source_filter == library_view::SourceFilter::Audiobookshelf {
            self.prefs.source_filter = library_view::SourceFilter::All;
            self.save_prefs(cx);
        }
        if let Account::Ready(library) = &mut self.account {
            library.items.retain(|item| !crate::abs::is_abs(&item.asin));
            library.episodes.retain(|asin, _| !crate::abs::is_abs(asin));
        }
        cx.notify();
    }
}
