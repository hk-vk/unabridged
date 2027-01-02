//! Account, library and catalog loading: everything that talks to the backend
//! except playback.
use crate::*;

/// How long Explore and New releases go before they're fetched again.
pub(crate) const STORE_FRESH: std::time::Duration = std::time::Duration::from_secs(60 * 60);

impl Shell {
    pub(crate) fn restore(&mut self, cx: &mut Context<Self>) {
        self.account = Account::Loading;
        self.library_fetched = Some(std::time::Instant::now());
        cx.notify();
        if self.own_files_only() {
            self.load_own_files(cx);
            return;
        }
        self.refreshing = true;
        cx.spawn(async move |this, cx| {
            // Reading positions for a large library can involve hundreds of files.
            if let Some(library) = cx.background_spawn(async { backend::cached() }).await {
                let _ = this.update(cx, |this, cx| {
                    if this.left_account() {
                        return;
                    }
                    this.account = Account::Ready(library);
                    this.index_covers(cx);
                    this.show_saved_explore(cx);
                    cx.notify();
                });
            }
            let result = cx.background_spawn(async { backend::restore() }).await;
            let _ = this.update(cx, |this, cx| {
                this.refreshing = false;
                if this.left_account() {
                    return;
                }
                this.library_fetched = Some(std::time::Instant::now());
                let old_episodes = match &mut this.account {
                    Account::Ready(old) => {
                        Some((old.account_key.clone(), std::mem::take(&mut old.episodes)))
                    }
                    _ => None,
                };
                this.account = match result {
                    Ok(Some(mut library)) => {
                        if let Some((old_key, episodes)) = old_episodes
                            && old_key == library.account_key
                        {
                            for (asin, episode) in episodes {
                                library.episodes.entry(asin).or_insert(episode);
                            }
                        }
                        this.merge_recently_added(&mut library);
                        Account::Ready(library)
                    }
                    Ok(None) => Account::SignedOut,
                    Err(error) => Account::Error(error.to_string()),
                };
                this.index_covers(cx);
                this.refresh_explore(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether the app is showing only the listener's own files, with no
    /// Audible account.
    pub(crate) fn own_files_only(&self) -> bool {
        match &self.account {
            Account::Ready(library) => library.is_own_files(),
            Account::Loading => self.prefs.own_files,
            _ => false,
        }
    }

    /// Whether the listener signed out, or moved on from it, while the
    /// account was still loading. Note: do NOT check `own_files_only()` on
    /// `Account::Ready` here, because ABS-only users load cached `own_files()`
    /// first and still want `restore()`'s refreshed ABS library applied.
    fn left_account(&self) -> bool {
        self.prefs.own_files || matches!(self.account, Account::SignedOut | Account::SigningIn(_))
    }

    fn load_own_files(&mut self, cx: &mut Context<Self>) {
        self.account = Account::Loading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let library = cx.background_spawn(async { backend::own_files() }).await;
            let _ = this.update(cx, |this, cx| {
                this.account = Account::Ready(library);
                this.index_covers(cx);
                if this.abs_connection.is_some() {
                    this.abs_refresh(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Skips Audible: the library is the listener's own files, now and on
    /// later launches.
    pub(crate) fn use_own_files(&mut self, cx: &mut Context<Self>) {
        self.prefs.own_files = true;
        self.save_prefs(cx);
        self.download_notice = None;
        self.page = Page::Library;
        self.load_own_files(cx);
    }

    /// Shows the sign-in screen to someone using only their own files. Until
    /// they sign in, a relaunch returns to those.
    pub(crate) fn connect_audible(&mut self, cx: &mut Context<Self>) {
        self.account = Account::SignedOut;
        self.download_notice = None;
        self.page = Page::Library;
        cx.notify();
    }

    /// Playback reached the end of the book: mark it finished and show the
    /// book-complete screen (or, away from Now Playing, a popup).
    pub(crate) fn book_completed(&mut self, asin: audible::Asin, cx: &mut Context<Self>) {
        let generation = self
            .completed
            .as_ref()
            .map_or(0, |done| done.generation + 1);
        self.completed = Some(Completed {
            asin: asin.clone(),
            synced: None,
            generation,
        });
        let already = matches!(&self.account, Account::Ready(library)
            if library.find(&asin).is_some_and(crate::books::book_finished));
        if already {
            // Their trackers may not know it yet.
            self.log_finished(&asin);
            if let Some(done) = &mut self.completed {
                done.synced = Some(true);
            }
            cx.notify();
        } else {
            self.set_finished(asin, true, cx);
        }
    }

    /// Stops an open Audiobookshelf book that's about to be marked as finished without sync.
    /// Its place stays then, so playing on or saving it would be hearing the book again.
    fn stop_to_finish(&mut self, asin: &audible::Asin) {
        if !crate::abs::is_abs(asin) || crate::sync::is_on(crate::sync::Connection::Audiobookshelf)
        {
            return;
        }
        let Some(active) = self.player.as_mut().filter(|active| {
            active.asin == *asin && active.player.is_ready() && !active.player.failed()
        }) else {
            return;
        };
        active.player.pause();
        active.was_playing = false;
        crate::abs::keep_position(asin, (active.player.position().max(0.) * 1000.) as u64);
        self.finish_listening_span(None);
    }

    /// Marks a book finished or unfinished here at once and on Audible in the
    /// background. A mark that can't be sent now is kept and sent on a later
    /// refresh.
    pub(crate) fn set_finished(
        &mut self,
        asin: audible::Asin,
        finished: bool,
        cx: &mut Context<Self>,
    ) {
        self.set_all_finished(vec![(asin, None)], finished, cx);
    }

    /// Marks books, given with their titles, and offers to undo all of it.
    pub(crate) fn finish_books(
        &mut self,
        books: Vec<(audible::Asin, String)>,
        finished: bool,
        cx: &mut Context<Self>,
    ) {
        let what = match &books[..] {
            [] => return,
            [(_, title)] => title.clone(),
            books => format!("{} books", books.len()),
        };
        let mark = if finished { "finished" } else { "unfinished" };
        let asins = || books.iter().map(|(asin, _)| asin.clone());
        // Audiobookshelf forgets the place of a book that's finished.
        let before: Vec<_> = asins()
            .map(|asin| {
                let place = crate::abs::place(&asin).filter(|_| finished);
                (asin, place)
            })
            .collect();
        self.set_all_finished(asins().map(|asin| (asin, None)).collect(), finished, cx);
        self.offer_undo(format!("{what} marked as {mark}"), cx, move |shell, cx| {
            shell.set_all_finished(before.clone(), !finished, cx)
        });
    }

    /// Marks books, each going back to its place in milliseconds if it has one here.
    fn set_all_finished(
        &mut self,
        mut books: Vec<(audible::Asin, Option<u64>)>,
        finished: bool,
        cx: &mut Context<Self>,
    ) {
        let key = match &mut self.account {
            Account::Ready(library) => {
                for (asin, place) in &books {
                    if let Some(item) = library.find_mut(asin) {
                        crate::books::set_book_finished(item, finished);
                        if let Some(millis) = place {
                            crate::books::apply_position(item, *millis, None);
                        }
                    }
                }
                library.account_key.clone()
            }
            // An own file or Audiobookshelf book can play on while an account is being connected.
            _ => {
                books.retain(|(asin, _)| crate::local::is_local(asin) || crate::abs::is_abs(asin));
                String::new()
            }
        };
        if books.is_empty() {
            return;
        }
        for (asin, _) in &books {
            if finished {
                self.stop_to_finish(asin);
                self.log_finished(asin);
            } else {
                self.log_unfinished(asin);
            }
            self.keep_episode(asin, cx);
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_spawn(async move { backend::set_all_finished(&key, books, finished) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let mut problem = None;
                for (asin, result) in results {
                    if let Some(done) = &mut this.completed
                        && done.asin == asin
                    {
                        done.synced = Some(result.is_ok());
                    } else if let Err(error) = result {
                        problem.get_or_insert_with(|| mark_problem(&asin, &error));
                    }
                }
                if problem.is_some() {
                    this.download_notice = problem;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Re-fetches the library (progress, new books) and, when the loaded book
    /// is paused, its position, at most once a minute. Failures keep what is
    /// on screen.
    pub(crate) fn refresh_library(&mut self, cx: &mut Context<Self>) {
        // Waiting on a purchase: check whenever the user comes back.
        let min_interval = std::time::Duration::from_secs(if self.pending_purchase.is_some() {
            3
        } else {
            60
        });
        if self.refreshing
            || !matches!(self.account, Account::Ready(_))
            || self
                .library_fetched
                .is_some_and(|at| at.elapsed() < min_interval)
        {
            return;
        }
        if self.own_files_only() {
            if self.abs_connection.is_some() {
                self.library_fetched = Some(std::time::Instant::now());
                self.abs_refresh(cx);
            }
            return;
        }
        self.refreshing = true;
        self.library_fetched = Some(std::time::Instant::now());
        if self
            .player
            .as_ref()
            .is_some_and(|active| !active.player.is_playing())
        {
            self.catch_up(cx);
        }
        cx.spawn(async move |this, cx| {
            let library = cx.background_spawn(async { backend::refresh() }).await;
            let _ = this.update(cx, |this, cx| {
                this.refreshing = false;
                if let Ok(Some(mut library)) = library
                    && !library.offline
                    && !this.own_files_only()
                    && matches!(this.account, Account::Ready(_))
                {
                    let bought = this
                        .pending_purchase
                        .clone()
                        .filter(|asin| library.items.iter().any(|item| &item.asin == asin));
                    // Ones listed but never played aren't saved anywhere.
                    if let Account::Ready(old) = &mut this.account {
                        for (asin, episode) in old.episodes.drain() {
                            library.episodes.entry(asin).or_insert(episode);
                        }
                    }
                    this.merge_recently_added(&mut library);
                    this.account = Account::Ready(library);
                    this.index_covers(cx);
                    if let Some(asin) = bought {
                        this.pending_purchase = None;
                        let showing = this.page == Page::CatalogBook
                            && this
                                .selected_catalog_book
                                .as_ref()
                                .is_some_and(|product| product.asin == asin);
                        if showing {
                            this.open_book(asin, cx);
                        }
                        this.download_notice = Some("Added to your library.".into());
                    }
                }
                this.refresh_explore(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Stops the book in the player and closes it, saving its place.
    pub(crate) fn close_player(&mut self, cx: &mut Context<Self>) {
        let abs_to_close = self.player.as_ref().and_then(|active| {
            crate::abs::is_abs(&active.asin).then(|| {
                let trusted_pos = (active.player.is_ready() && !active.player.failed())
                    .then(|| (active.player.position().max(0.) * 1000.) as u64);
                (active.asin.clone(), trusted_pos)
            })
        });
        if let Some(active) = &mut self.player {
            active.player.pause();
            active.was_playing = false;
        }
        self.sync_position(cx);
        if let Some((asin, pos_ms)) = abs_to_close {
            cx.background_spawn(async move {
                crate::abs::close_session(&asin, pos_ms);
            })
            .detach();
        }
        self.close_mini_player(cx);
        self.player = None;
        self.read_along = None;
        self.read_along_open = false;
        self.transcribe_whole_book_asin = None;
        self.confirm_retranscribe_book = false;
        self.sleep = SleepTimer::Off;
    }

    /// Keeps items added via `Add to library` visible for 2 minutes even if
    /// Audible's library endpoint hasn't indexed them yet.
    fn merge_recently_added(&mut self, library: &mut backend::Library) {
        let ttl = std::time::Duration::from_secs(120);
        self.recently_added.retain(|(item, added_at)| {
            added_at.elapsed() < ttl && !library.items.iter().any(|b| b.asin == item.asin)
        });
        for (item, _) in self.recently_added.iter().rev() {
            library.items.insert(0, item.clone());
        }
    }

    /// Signs out so another Audible store can be chosen. Saves the playing
    /// position first; downloads stay on this Mac.
    pub(crate) fn change_store(&mut self, cx: &mut Context<Self>) {
        self.confirm_sign_out = false;
        self.ask_where_to_save_sign_in = false;
        self.close_player(cx);
        self.pending_purchase = None;
        self.adding_to_library = None;
        self.recently_added.clear();
        self.podcast = None;
        self.explore_feed = None;
        self.explore_waiting = None;
        self.explore_fetched = None;
        self.releases = Default::default();
        self.search_results.clear();
        self.page = Page::Library;
        self.account = Account::Loading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async { backend::sign_out() }).await;
            let _ = this.update(cx, |this, cx| {
                this.account = match result {
                    Ok(()) => Account::SignedOut,
                    Err(error) => Account::Error(format!("Could not sign out: {error}")),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn begin_sign_in(&mut self, cx: &mut Context<Self>) {
        let selected = self.marketplace.read(cx).selected_value().copied();
        let Some(marketplace) = Marketplace::ALL
            .into_iter()
            .find(|m| Some(m.display_name()) == selected)
        else {
            self.download_notice = Some("Choose your Audible store to continue.".into());
            cx.notify();
            return;
        };
        self.download_notice = None;
        let session = LoginSession::new(marketplace);
        match session.authorization_url() {
            Ok(url) => {
                cx.open_url(url.as_str());
                self.account = Account::SigningIn(Box::new(session));
                self.sign_in_note = None;
                // Elsewhere the app can't read browser tabs, so the paste
                // option shows from the start.
                self.sign_in_manual = cfg!(not(target_os = "macos"));
                #[cfg(not(target_os = "macos"))]
                {
                    self.sign_in_note = Some(("When the page says it can’t be found, press Ctrl+L then Ctrl+C to copy its address.".into(), false));
                }
                self.watch_sign_in(cx);
            }
            Err(error) => self.account = Account::Error(error.to_string()),
        }
        cx.notify();
    }

    /// Opens Amazon's sign-in page again for the same attempt.
    pub(crate) fn reopen_sign_in(&mut self, cx: &mut Context<Self>) {
        if let Account::SigningIn(session) = &self.account
            && let Ok(url) = session.authorization_url()
        {
            cx.open_url(url.as_str());
        }
    }

    /// Connects with the address pasted into the sign-in field.
    pub(crate) fn submit_sign_in_address(&mut self, cx: &mut Context<Self>) {
        let address = self.sign_in_address.read(cx).value().trim().to_string();
        if address.is_empty() {
            self.sign_in_note = Some((
                "Paste the address of Amazon’s error page first.".into(),
                true,
            ));
            cx.notify();
            return;
        }
        self.connect_sign_in(address, cx);
    }

    pub(crate) fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        self.sign_in_watch += 1;
        self.sign_in_note = None;
        self.account = Account::SignedOut;
        cx.notify();
    }

    /// While signing in, checks the browser tabs and the clipboard about once
    /// a second for Amazon's redirect, and connects as soon as one appears.
    fn watch_sign_in(&mut self, cx: &mut Context<Self>) {
        self.sign_in_watch += 1;
        let watch = self.sign_in_watch;
        self.sign_in_clipboard = cx.read_from_clipboard().and_then(|item| item.text());
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1000))
                    .await;
                let scan = cx
                    .background_spawn(async { browser_tab::find_redirect() })
                    .await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        if this.sign_in_watch != watch
                            || !matches!(this.account, Account::SigningIn(_))
                        {
                            return false;
                        }
                        match scan {
                            #[cfg(target_os = "macos")]
                            browser_tab::Scan::Found(url) => {
                                this.connect_sign_in(url, cx);
                                return false;
                            }
                            #[cfg(target_os = "macos")]
                            browser_tab::Scan::Denied if this.sign_in_note.is_none() => {
                                // It can't continue by itself: show the
                                // paste option straight away.
                                this.sign_in_note = Some((
                                    "Unabridged can’t see your browser’s tabs, so paste the address below.".into(),
                                    false,
                                ));
                                this.sign_in_manual = true;
                                cx.notify();
                            }
                            _ => {}
                        }
                        let copied = cx.read_from_clipboard().and_then(|item| item.text());
                        if copied != this.sign_in_clipboard {
                            this.sign_in_clipboard = copied.clone();
                            if let Some(text) = copied
                                && text.contains("amazon.")
                            {
                                this.connect_sign_in(text, cx);
                                return matches!(this.account, Account::SigningIn(_));
                            }
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    /// Connects with a redirect address, or explains why it is the wrong one
    /// and keeps waiting.
    fn connect_sign_in(&mut self, address: String, cx: &mut Context<Self>) {
        let Account::SigningIn(session) = &self.account else {
            return;
        };
        let address = address.trim().to_owned();
        let expected = format!("www.amazon.{}", session.marketplace().domain());
        let host = reqwest::Url::parse(&address)
            .ok()
            .and_then(|url| (url.scheme() == "https").then(|| url.host_str().map(str::to_owned)))
            .flatten();
        if !LoginSession::is_redirect(&address) {
            self.sign_in_note = Some((
                "That’s a different Amazon page. Copy the address of Amazon’s error page, the one that opened after you signed in.".into(),
                true,
            ));
            cx.notify();
            return;
        }
        if host.as_deref() != Some(expected.as_str()) {
            self.sign_in_note = Some((
                format!(
                    "That sign-in is for {}, but you chose {}. Cancel and choose that store instead.",
                    host.unwrap_or_else(|| "another Amazon site".into()),
                    session.marketplace().display_name()
                )
                .into(),
                true,
            ));
            cx.notify();
            return;
        }
        let session = (**session).clone();
        // The person is still in their browser; bring the app back for them.
        cx.activate(true);
        self.sign_in_watch += 1;
        self.sign_in_note = None;
        self.connecting_after_sign_in = true;
        // Before the result, so a library that fails to load is retried from
        // Audible.
        let had_own_files = std::mem::take(&mut self.prefs.own_files);
        self.save_prefs(cx);
        self.account = Account::Loading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (result, signed_in, unsaved) = cx
                .background_spawn(async move {
                    let result = backend::sign_in(session, address);
                    let signed_in = result.is_ok() || backend::has_sign_in();
                    (result, signed_in, backend::sign_in_unsaved())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.connecting_after_sign_in = false;
                this.ask_where_to_save_sign_in = unsaved;
                if had_own_files && !signed_in {
                    this.prefs.own_files = true;
                    this.save_prefs(cx);
                }
                this.account = match result {
                    Ok(library) => Account::Ready(library),
                    Err(error) => Account::Error(error.to_string()),
                };
                this.index_covers(cx);
                this.load_explore(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves the sign-in the keyring didn't take where the listener chose, or
    /// leaves it in memory until the app closes. Asks again if that fails.
    pub(crate) fn choose_sign_in_place(
        &mut self,
        place: Option<backend::SignInPlace>,
        cx: &mut Context<Self>,
    ) {
        self.ask_where_to_save_sign_in = false;
        cx.notify();
        let Some(place) = place else { return };
        cx.spawn(async move |this, cx| {
            let (result, unsaved) = cx
                .background_spawn(async move {
                    (backend::save_sign_in(place), backend::sign_in_unsaved())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = result {
                    this.ask_where_to_save_sign_in = unsaved;
                    this.download_notice = Some(format!("Couldn’t save your sign-in: {error}"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn search_catalog(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().trim().to_string();
        if query.is_empty() || self.searching {
            return;
        }
        // Results show on Explore.
        if self.page == Page::NewReleases {
            self.page = Page::Explore;
        }
        self.searching = true;
        self.showing_search = true;
        self.search_results.clear();
        self.search_message = Some("Searching Audible…".into());
        cx.notify();
        let display_query = query.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { backend::search_catalog(query) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.searching = false;
                match result {
                    Ok(products) => {
                        this.search_message = Some(if products.is_empty() {
                            format!("No results for “{display_query}”.")
                        } else {
                            format!("{} results for “{display_query}”", products.len())
                        });
                        this.search_results = products;
                        this.index_covers(cx);
                    }
                    Err(error) => this.search_message = Some(format!("Search failed: {error}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Gets Explore ready as it opens: what it has at once, then what's new.
    pub(crate) fn load_explore(&mut self, cx: &mut Context<Self>) {
        if let Some(feed) = self.explore_waiting.take() {
            self.show_explore(feed, cx);
        }
        self.fetch_explore(cx);
    }

    /// Brings the store's pages up to date in the background. The library goes
    /// first: while it's being fetched this does nothing, and is called again
    /// once that's done.
    pub(crate) fn refresh_explore(&mut self, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
        self.fetch_explore(cx);
        self.refresh_releases(cx);
    }

    /// Shows Explore as it was last time, so it's there before it's opened.
    fn show_saved_explore(&mut self, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let key = library.account_key.clone();
        cx.spawn(async move |this, cx| {
            let account = key.clone();
            let saved = cx
                .background_spawn(async move { backend::cached_explore(&account) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(feed) = saved
                    && this.explore_feed.is_none()
                    && this.is_account(&key)
                {
                    this.show_explore(feed, cx);
                }
            });
        })
        .detach();
    }

    /// Fetches Explore unless what it has is recent.
    fn fetch_explore(&mut self, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let fresh = self.explore_feed.is_some()
            && self
                .explore_fetched
                .is_some_and(|at| at.elapsed() < STORE_FRESH);
        if self.explore_loading || fresh || library.is_own_files() {
            return;
        }
        let key = library.account_key.clone();
        let first = self.explore_feed.is_none();
        self.explore_loading = true;
        cx.spawn(async move |this, cx| {
            if first {
                let account = key.clone();
                let cached = cx
                    .background_spawn(async move { backend::cached_explore(&account) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(feed) = cached
                        && this.is_account(&key)
                    {
                        this.show_explore(feed, cx);
                    }
                });
            }
            let account = key.clone();
            let result = cx
                .background_spawn(async move { backend::explore(&account) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.explore_loading = false;
                if !this.is_account(&key) {
                    // Another account signed in meanwhile.
                    this.load_explore(cx);
                } else if let Ok(feed) = result {
                    this.receive_explore(feed, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn is_account(&self, key: &str) -> bool {
        matches!(&self.account, Account::Ready(library) if library.account_key == key)
    }

    /// Shows newly fetched books, unless that would move the page under
    /// someone looking through it: then they wait until Explore is next opened.
    pub(crate) fn receive_explore(&mut self, feed: backend::ExploreFeed, cx: &mut Context<Self>) {
        // One with something missing is fetched again at the next chance.
        if feed.complete {
            self.explore_fetched = Some(std::time::Instant::now());
        }
        let Some(shown) = &self.explore_feed else {
            return self.show_explore(feed, cx);
        };
        // What's shown is better than part of what's new.
        let same = shown
            .books()
            .map(|book| &book.asin)
            .eq(feed.books().map(|b| &b.asin));
        if shown.complete && (!feed.complete || same) {
            return;
        }
        let browsing = self.explore_picked != 0
            || self.explore_shelves.iter().any(|shelf| shelf.at() > 0.)
            || self.scrolls[Page::Explore as usize].offset().y < px(0.);
        if browsing {
            self.explore_waiting = Some(feed);
        } else {
            self.show_explore(feed, cx);
        }
    }

    fn show_explore(&mut self, feed: backend::ExploreFeed, cx: &mut Context<Self>) {
        self.explore_feed = Some(feed);
        self.explore_picked = 0;
        self.explore_shelves = Default::default();
        self.index_covers(cx);
        self.preload_explore_covers(cx);
        cx.notify();
    }

    /// Loads the covers Explore opens with, once the library is up to date and
    /// the covers on screen have loaded.
    fn preload_explore_covers(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
                let waiting = this.update(cx, |this, cx| {
                    if this.refreshing || !this.covers_pending.is_empty() {
                        return true;
                    }
                    let Some(feed) = &this.explore_feed else {
                        return false;
                    };
                    let pick = feed.picks.iter().take(1).map(|pick| &pick.product);
                    let row = feed.shelves.iter().take(1).flat_map(|shelf| &shelf.books);
                    let first: Vec<_> = pick
                        .chain(row.take(6))
                        .map(|book| book.asin.clone())
                        .collect();
                    for asin in &first {
                        this.request_cover(asin, cx);
                    }
                    false
                });
                if !matches!(waiting, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn browse_genre(
        &mut self,
        id: audible::models::CategoryId,
        name: String,
        cx: &mut Context<Self>,
    ) {
        if self.searching {
            return;
        }
        self.showing_search = true;
        self.searching = true;
        self.search_results.clear();
        self.search_message = Some(format!("Loading {name}…"));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { backend::browse_genre(id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.searching = false;
                match result {
                    Ok(products) => {
                        this.search_message = Some(if products.is_empty() {
                            format!("No books found in {name}.")
                        } else {
                            format!("{name} · {} books", products.len())
                        });
                        this.search_results = products;
                        this.index_covers(cx);
                    }
                    Err(error) => {
                        this.search_message = Some(format!("Could not load {name}: {error}"))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // A failed request stays out of the index until the next data refresh.
    pub(crate) fn index_covers(&mut self, cx: &mut Context<Self>) {
        self.cover_urls.clear();
        let Account::Ready(library) = &self.account else {
            return;
        };
        // Imported books without a cover: find one online or draw one.
        if library
            .items
            .iter()
            .any(|item| crate::local::is_local(&item.asin))
            && crate::local::begin_cover_fill()
        {
            cx.spawn(async move |this, cx| {
                let changed = cx
                    .background_spawn(async move { crate::local::fill_covers() })
                    .await;
                if changed {
                    let _ = this.update(cx, |this, cx| this.reload_local_books(cx));
                }
            })
            .detach();
        }
        let explored = self
            .explore_feed
            .iter()
            .flat_map(backend::ExploreFeed::books);
        let products = library
            .items
            .iter()
            .map(|item| &item.product)
            .chain(explored)
            .chain(self.releases.products())
            .chain(&self.search_results);
        for item in products {
            if !self.covers.contains_key(&item.asin)
                && !self.covers_pending.contains(&item.asin)
                && let Some(url) = item.cover_url(500)
            {
                self.cover_urls.insert(item.asin.clone(), url.to_owned());
            }
        }
        // Index episode covers too, falling back to their parent podcast's cover URL.
        for episode in library.episodes.values() {
            if self.covers.contains_key(&episode.asin)
                || self.covers_pending.contains(&episode.asin)
            {
                continue;
            }
            let parent = episode
                .parent_asin
                .as_deref()
                .and_then(|id| audible::Asin::new(id).ok());
            if let Some(parent_asin) = &parent
                && let Some(path) = self.covers.get(parent_asin).cloned()
            {
                self.covers.insert(episode.asin.clone(), path);
                if let Some(palette) = self.palettes.get(parent_asin).copied() {
                    self.palettes.insert(episode.asin.clone(), palette);
                }
                continue;
            }
            let url = episode.cover_url(500).or_else(|| {
                parent
                    .as_ref()
                    .and_then(|p| library.find(p))
                    .and_then(|show| show.cover_url(500))
            });
            if let Some(url) = url {
                self.cover_urls.insert(episode.asin.clone(), url.to_owned());
            }
        }
    }

    pub(crate) fn request_cover(&mut self, asin: &audible::Asin, cx: &mut Context<Self>) {
        // Each completion redraws the viewport. Only books still visible
        // compete for the free slots, even after a long scroll.
        if self.covers_pending.len() >= 8 {
            return;
        }
        let Some(url) = self.cover_urls.remove(asin) else {
            return;
        };
        let key = asin.clone();
        self.covers_pending.insert(key.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let asin = key.clone();
            let result = cx
                .background_spawn(async move { backend::cover(&asin, &url) })
                .await;
            let published = this.update(cx, |this, cx| {
                this.covers_pending.remove(&key);
                cx.notify();
                let path = result.ok()?;
                this.covers.insert(key.clone(), path.clone());
                if let Account::Ready(library) = &this.account {
                    for ep in library.episodes.values() {
                        if ep.parent_asin.as_deref() == Some(key.as_str())
                            && !this.covers.contains_key(&ep.asin)
                        {
                            this.covers.insert(ep.asin.clone(), path.clone());
                        }
                    }
                }
                Some(path)
            });
            let Ok(Some(path)) = published else { return };
            let color = cx.background_spawn(async move { cover_color(&path) }).await;
            if let Some(color) = color {
                let _ = this.update(cx, |this, cx| {
                    let palette = ui::theme::BookPalette::from_cover_color(color);
                    this.palettes.insert(key.clone(), palette);
                    let mut child_active = false;
                    if let Account::Ready(library) = &this.account {
                        for ep in library.episodes.values() {
                            if ep.parent_asin.as_deref() == Some(key.as_str()) {
                                this.palettes.entry(ep.asin.clone()).or_insert(palette);
                                if this.player.as_ref().is_some_and(|p| p.asin == ep.asin)
                                    || this.completed.as_ref().is_some_and(|d| d.asin == ep.asin)
                                {
                                    child_active = true;
                                }
                            }
                        }
                    }
                    let featured = this.explore_pick();
                    if child_active
                        || this
                            .player
                            .as_ref()
                            .is_some_and(|player| player.asin == key)
                        || this.completed.as_ref().is_some_and(|done| done.asin == key)
                        || featured.is_some_and(|pick| pick.product.asin == key)
                    {
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Chooses the quality for downloads from now on.
    pub(crate) fn set_download_quality(
        &mut self,
        quality: backend::DownloadQuality,
        cx: &mut Context<Self>,
    ) {
        self.prefs.download_quality = quality;
        self.save_prefs(cx);
        cx.notify();
    }

    /// The book that must not be deleted right now: the one playing, or the
    /// one downloading.
    pub(crate) fn in_use(&self, asin: &audible::Asin) -> bool {
        self.player.as_ref().is_some_and(|p| &p.asin == asin)
            || self.download.as_ref().is_some_and(|d| &d.asin == asin)
    }

    /// Deletes one downloaded book to free space.
    pub(crate) fn remove_download(&mut self, asin: audible::Asin, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        if self.in_use(&asin) {
            return;
        }
        self.download_notice = Some(
            match backend::remove_download(&library.account_key, &asin) {
                Ok(bytes) => format!(
                    "Removed the download and freed {}.",
                    backend::size_label(bytes)
                ),
                Err(error) => format!("Could not remove the download: {error}"),
            },
        );
        cx.notify();
    }

    /// Deletes every downloaded book except the one playing or downloading.
    pub(crate) fn remove_all_downloads(&mut self, cx: &mut Context<Self>) {
        self.confirm_clear_downloads = false;
        let Account::Ready(library) = &self.account else {
            return;
        };
        let books = backend::downloaded_books(&library.account_key);
        self.remove_downloads(books.into_iter().map(|book| book.asin).collect(), cx);
    }

    /// Deletes the downloads of `asins`, except the one playing or downloading.
    pub(crate) fn remove_downloads(&mut self, asins: Vec<audible::Asin>, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let key = library.account_key.clone();
        let (mut freed, mut removed, mut failed) = (0, 0, 0);
        for asin in asins {
            if self.in_use(&asin) {
                continue;
            }
            match backend::remove_download(&key, &asin) {
                Ok(bytes) => {
                    freed += bytes;
                    removed += 1;
                }
                Err(_) => failed += 1,
            }
        }
        self.download_notice = Some(match (removed, failed) {
            (0, 0) => "Nothing to remove. A book that’s open keeps its download.".to_string(),
            (_, 0) => format!(
                "Removed {} and freed {}.",
                model::format::plural(removed, "download"),
                backend::size_label(freed)
            ),
            _ => format!(
                "Removed {}, but {} could not be removed.",
                model::format::plural(removed, "download"),
                model::format::plural(failed, "book")
            ),
        });
        cx.notify();
    }

    /// Downloads books, given with their titles, one after another.
    pub(crate) fn download_books(
        &mut self,
        books: Vec<(audible::Asin, String)>,
        cx: &mut Context<Self>,
    ) {
        for (asin, title) in books {
            let waits = |(one, _): &(audible::Asin, String)| *one == asin;
            if !self.in_download(&asin) && !self.downloads_waiting.books.iter().any(waits) {
                self.downloads_waiting.books.push_back((asin, title));
            }
        }
        if self.download.is_none() {
            self.download_next(cx);
        }
        cx.notify();
    }

    fn in_download(&self, asin: &audible::Asin) -> bool {
        self.download.as_ref().is_some_and(|one| one.asin == *asin)
    }

    /// Leaves the books that wait for their download as they are.
    pub(crate) fn stop_waiting_downloads(&mut self, cx: &mut Context<Self>) {
        self.downloads_waiting.books.clear();
        cx.notify();
    }

    /// Starts on the next book that waits. False when none does.
    fn download_next(&mut self, cx: &mut Context<Self>) -> bool {
        let Account::Ready(library) = &self.account else {
            // They belong to the account that was signed out.
            self.downloads_waiting.books.clear();
            return false;
        };
        let key = library.account_key.clone();
        let Some((asin, title)) = self.downloads_waiting.books.pop_front() else {
            return false;
        };
        self.download(key, asin, title, cx);
        true
    }

    pub(crate) fn download(
        &mut self,
        key: String,
        asin: audible::Asin,
        title: String,
        cx: &mut Context<Self>,
    ) {
        if crate::local::is_local(&asin) {
            self.locate_local_book(&asin, cx);
            return;
        }
        if self.download.is_some() {
            return;
        }
        self.keep_episode(&asin, cx);
        let event = std::sync::Arc::new(std::sync::Mutex::new(audible::DownloadEvent::Licensing));
        self.download = Some(ActiveDownload {
            asin: asin.clone(),
            title: title.clone(),
            event: event.clone(),
        });
        self.download_notice = None;
        cx.notify();
        let quality = self.prefs.download_quality;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { backend::download(&key, asin, quality, event) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.download = None;
                let waiting = &mut this.downloads_waiting;
                match result {
                    Ok(_) => waiting.done += 1,
                    Err(error) => waiting.failed.push(error.to_string()),
                }
                if !this.download_next(cx) {
                    let waiting = std::mem::take(&mut this.downloads_waiting);
                    this.download_notice = Some(waiting.outcome(&title));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn load_bookmarks(&mut self, cx: &mut Context<Self>) {
        let Account::Ready(library) = &self.account else {
            return;
        };
        let key = library.account_key.clone();
        let asins = library
            .items
            .iter()
            .map(|item| &item.asin)
            .chain(library.episodes.keys())
            .cloned()
            .collect::<Vec<_>>();
        self.bookmarks_loading = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { backend::bookmarks(&key, &asins) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.bookmarks_loading = false;
                match result {
                    Ok(bookmarks) => this.bookmarks = bookmarks,
                    Err(error) => {
                        this.download_notice = Some(format!("Could not load bookmarks: {error}"))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn change_bookmark(
        &mut self,
        asin: audible::Asin,
        position: u64,
        add: bool,
        cx: &mut Context<Self>,
    ) {
        let key = match &self.account {
            Account::Ready(library) => library.account_key.clone(),
            _ if crate::local::is_local(&asin) => String::new(),
            _ if crate::abs::is_abs(&asin) => crate::abs::ABS_ACCOUNT_KEY.to_string(),
            _ => return,
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(
                    async move { backend::update_bookmark(&key, &asin, position, add) },
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                this.download_notice = Some(match result {
                    Ok(()) if add => device_copy("Bookmark saved on this Mac."),
                    Ok(()) => "Bookmark removed.".into(),
                    Err(error) => format!("Could not save bookmark: {error}"),
                });
                this.load_bookmarks(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn add_current_bookmark(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = &self.player {
            let asin = player.asin.clone();
            let position = (player.player.position().max(0.) * 1000.) as u64;
            self.change_bookmark(asin, position, true, cx);
        }
    }
}

/// The cover's dominant colour, saved next to it (`<cover>.color`) so later
/// launches skip decoding every full-size cover just to pick a colour.
fn cover_color(path: &std::path::Path) -> Option<gpui_kit::Hsla> {
    let saved = path.with_extension("color");
    if let Ok(text) = std::fs::read_to_string(&saved) {
        let parts: Vec<f32> = text
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        if let [h, s, l, a] = parts[..] {
            return Some(gpui_kit::hsla(h, s, l, a));
        }
        if text.trim() == "none" {
            return None;
        }
    }
    let color = image::ImageReader::open(path)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.decode().ok())
        .and_then(|image| {
            let pixels = image.thumbnail(128, 128).to_rgba8();
            ui::theme::BookPalette::dominant_color(pixels.as_raw())
        });
    let text = color.map_or_else(
        || "none".to_owned(),
        |c| format!("{} {} {} {}", c.h, c.s, c.l, c.a),
    );
    let _ = std::fs::write(&saved, text);
    color
}

/// What to say when Audible or a server didn't take a mark.
fn mark_problem(asin: &audible::Asin, error: &anyhow::Error) -> String {
    if crate::local::is_local(asin) {
        format!("Could not save that: {error}")
    } else if crate::abs::is_abs(asin) {
        format!("Could not update Audiobookshelf yet: {error}")
    } else if error
        .downcast_ref::<audible::Error>()
        .is_some_and(backend::mark_refused)
    {
        format!("Audible didn’t accept that: {error}")
    } else {
        format!("Could not update Audible yet, will try again: {error}")
    }
}

/// The books to download after this one, and how the ones before it went.
#[derive(Default)]
pub(crate) struct DownloadsWaiting {
    pub(crate) books: std::collections::VecDeque<(audible::Asin, String)>,
    done: u64,
    failed: Vec<String>,
}

impl DownloadsWaiting {
    /// What to say once none is left. `title` is the last one's.
    fn outcome(&self, title: &str) -> String {
        let here = |text| device_copy(text);
        match (self.done, &self.failed[..]) {
            (1, []) => format!("{title} {}", here("is downloaded to this Mac.")),
            (done, []) => format!("{done} books {}", here("are downloaded to this Mac.")),
            (0, [error]) => format!("Download failed: {error}"),
            (done, [error, ..]) => format!(
                "Downloaded {done} of {} books. The rest failed: {error}",
                done + self.failed.len() as u64
            ),
        }
    }
}

/// Where adding the listener's own files stands.
pub(crate) enum LocalImport {
    Idle,
    Reading,
    /// What the last import found, with its questions.
    Done(Box<ImportReview>),
}

pub(crate) struct ImportReview {
    pub(crate) found: crate::local::Imported,
    /// Answers to "split it into parts?", by book.
    pub(crate) split: std::collections::HashMap<String, bool>,
    /// The books being combined, while they are.
    pub(crate) combining: Option<Vec<String>>,
}

impl ImportReview {
    /// Drops a book the library no longer has, with any question about it.
    fn forget(&mut self, asin: &str) {
        self.found.books.retain(|book| book.asin != asin);
        self.split.remove(asin);
        for group in &mut self.found.maybe_one {
            group.asins.retain(|a| a != asin);
        }
        self.found.maybe_one.retain(|group| group.asins.len() > 1);
        if self
            .found
            .part_of
            .as_ref()
            .is_some_and(|part| part.asin == asin)
        {
            self.found.part_of = None;
        }
    }
}

/// Books imported from files on this computer.
impl Shell {
    /// Where the listener's own files are listed, and imports reviewed.
    fn own_files_page(&self) -> Page {
        if self.own_files_only() {
            Page::Library
        } else {
            Page::OnThisMac
        }
    }

    /// Asks for audiobook files or folders and adds them to the library.
    /// Windows and Linux can only ask for files here; see
    /// [Self::add_local_folder].
    pub(crate) fn add_local_books(&mut self, cx: &mut Context<Self>) {
        self.choose_local_books(true, cfg!(target_os = "macos"), cx);
    }

    /// Asks for folders of audiobooks, where one picker can't offer both.
    pub(crate) fn add_local_folder(&mut self, cx: &mut Context<Self>) {
        self.choose_local_books(false, true, cx);
    }

    /// Asks where a missing book went: its file, or its folder when it's
    /// split into several.
    pub(crate) fn locate_local_book(&mut self, asin: &audible::Asin, cx: &mut Context<Self>) {
        if crate::local::parts(asin).is_empty() {
            self.add_local_books(cx);
        } else {
            self.add_local_folder(cx);
        }
    }

    fn choose_local_books(&mut self, files: bool, directories: bool, cx: &mut Context<Self>) {
        if !matches!(self.account, Account::Ready(_)) {
            return;
        }
        let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files,
            directories,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = picked.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => this.import_local_books(paths, cx),
                Ok(Err(error)) => {
                    this.download_notice = Some(format!("Couldn’t choose files: {error}"));
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    pub(crate) fn import_local_books(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.import, LocalImport::Reading) {
            return;
        }
        // The review shows there.
        self.show_from_top(self.own_files_page());
        self.import = LocalImport::Reading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { crate::local::import(paths) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.import = match result {
                    Ok(found) => {
                        this.reload_local_books(cx);
                        LocalImport::Done(Box::new(ImportReview {
                            found,
                            split: Default::default(),
                            combining: None,
                        }))
                    }
                    Err(error) => {
                        this.download_notice =
                            Some(format!("Couldn’t save your imported books: {error}"));
                        LocalImport::Idle
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Splits a book without chapters every 20 minutes, or keeps it whole.
    pub(crate) fn answer_split(&mut self, asin: String, split: bool, cx: &mut Context<Self>) {
        if let Err(error) = crate::local::set_split(&asin, split) {
            self.download_notice = Some(format!("Couldn’t change the chapters: {error}"));
            cx.notify();
            return;
        }
        if let LocalImport::Done(review) = &mut self.import {
            review.split.insert(asin.clone(), split);
        }
        if self
            .player
            .as_ref()
            .is_some_and(|p| p.asin.as_str() == asin)
        {
            self.load_chapters(cx);
        }
        cx.notify();
    }

    /// Keeps the books an import found in one folder apart.
    pub(crate) fn keep_separate(&mut self, asins: &[String], cx: &mut Context<Self>) {
        if let LocalImport::Done(review) = &mut self.import {
            review.found.maybe_one.retain(|group| group.asins != asins);
        }
        cx.notify();
    }

    /// Joins the books an import found in one folder into one book.
    pub(crate) fn combine_books(&mut self, asins: Vec<String>, cx: &mut Context<Self>) {
        let LocalImport::Done(review) = &mut self.import else {
            return;
        };
        if review.combining.is_some() || !review.found.maybe_one.iter().any(|g| g.asins == asins) {
            return;
        }
        review.combining = Some(asins.clone());
        if let Some(player) = &self.player
            && asins.iter().any(|asin| asin == player.asin.as_str())
        {
            self.close_player(cx);
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn({
                    let asins = asins.clone();
                    async move { crate::local::combine(&asins) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                // The review may have closed, or given way to another
                // import, while the books were read.
                if let LocalImport::Done(review) = &mut this.import
                    && review.combining.as_ref() == Some(&asins)
                {
                    review.combining = None;
                    if let Ok(joined) = &result {
                        let at = review
                            .found
                            .books
                            .iter()
                            .position(|b| asins.contains(&b.asin))
                            .unwrap_or(review.found.books.len());
                        for asin in &asins {
                            review.forget(asin);
                        }
                        let at = at.min(review.found.books.len());
                        review.found.books.insert(at, joined.clone());
                    }
                }
                if let Err(error) = result {
                    this.download_notice = Some(format!("Couldn’t combine the books: {error}"));
                }
                this.reload_local_books(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Keeps a part as its own book, without the rest of its folder.
    pub(crate) fn keep_part_alone(&mut self, cx: &mut Context<Self>) {
        if let LocalImport::Done(review) = &mut self.import {
            review.found.part_of = None;
        }
        cx.notify();
    }

    /// Adds the whole folder a part came from, in place of the part alone.
    pub(crate) fn add_part_folder(&mut self, cx: &mut Context<Self>) {
        let LocalImport::Done(review) = &self.import else {
            return;
        };
        if review.combining.is_some() {
            return;
        }
        let Some(part) = review.found.part_of.clone() else {
            return;
        };
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.asin.as_str() == part.asin)
        {
            self.close_player(cx);
        }
        self.import = LocalImport::Reading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { crate::local::add_folder(&part) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.import = match result {
                    Ok(found) => LocalImport::Done(Box::new(ImportReview {
                        found,
                        split: Default::default(),
                        combining: None,
                    })),
                    Err(error) => {
                        this.download_notice = Some(format!("Couldn’t add the folder: {error}"));
                        LocalImport::Idle
                    }
                };
                this.reload_local_books(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn close_import_review(&mut self, cx: &mut Context<Self>) {
        self.import = LocalImport::Idle;
        cx.notify();
    }

    /// Brings the library's imported books in line with the saved list,
    /// keeping the progress already shown for books that stay.
    pub(crate) fn reload_local_books(&mut self, cx: &mut Context<Self>) {
        let Account::Ready(library) = &mut self.account else {
            return;
        };
        let fresh = crate::local::library_items();
        library.items.retain(|item| {
            !crate::local::is_local(&item.asin) || fresh.iter().any(|f| f.asin == item.asin)
        });
        let mut added = Vec::new();
        for item in fresh {
            if let Some(existing) = library.items.iter_mut().find(|i| i.asin == item.asin) {
                existing.product.product_images = item.product.product_images;
            } else {
                added.push(item);
            }
        }
        // As a fresh load orders them.
        let at = if library.is_own_files() {
            0
        } else {
            library.items.len()
        };
        library.items.splice(at..at, added);
        // A cover found or drawn since: drop the old one so it loads again.
        self.covers.retain(|asin, path| {
            !crate::local::is_local(asin) || crate::local::cover(asin).as_ref() == Some(path)
        });
        self.index_covers(cx);
        cx.notify();
    }

    /// Forgets an imported book. The file stays where it is.
    pub(crate) fn remove_local_book(&mut self, asin: audible::Asin, cx: &mut Context<Self>) {
        if self.player.as_ref().is_some_and(|p| p.asin == asin) {
            self.close_player(cx);
        }
        if self.completed.as_ref().is_some_and(|c| c.asin == asin) {
            self.completed = None;
        }
        if self.page == Page::Book && self.selected_book.as_ref() == Some(&asin) {
            self.selected_book = None;
            self.back(cx);
        }
        self.download_notice = Some(match crate::local::remove(&asin) {
            Ok(()) => {
                self.forget_own_book(&asin, cx);
                if let LocalImport::Done(review) = &mut self.import {
                    review.forget(asin.as_str());
                }
                device_copy("Removed from your library. The file is still on this Mac.")
            }
            Err(error) => format!("Could not remove the book: {error}"),
        });
        self.reload_local_books(cx);
    }
}
