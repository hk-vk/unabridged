//! Playback control: the active player, position sync, chapters, sleep timer,
//! speed and volume.
use crate::*;
use gpui_kit::{FocusHandle, KeystrokeEvent};

/// How many chapters after the one playing read along prepares ahead.
const READ_AHEAD_CHAPTERS: usize = 2;

/// Minimum continuous listening wall time before reporting a stats segment.
const MIN_LISTENING_SPAN: std::time::Duration = std::time::Duration::from_secs(5);

/// Flush an active listening stats segment at least this often so long sessions
/// still credit Audible even if the app exits unexpectedly.
const LISTENING_STATS_FLUSH_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// An in-progress continuous Audible listening segment.
pub(crate) struct ListeningSpan {
    account_key: String,
    asin: audible::Asin,
    started_at: chrono::DateTime<chrono::Utc>,
    started_instant: std::time::Instant,
    start_position_ms: u64,
    length_ms: u64,
    streaming: bool,
    speed: f32,
}

#[derive(Default)]
pub(crate) struct HeldSpace(pub(crate) bool);

impl gpui_kit::Global for HeldSpace {}

pub(crate) struct PlaybackShortcutSurface(FocusHandle);

impl PlaybackShortcutSurface {
    pub(crate) fn new<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Self {
        let focus = cx.focus_handle();
        let fallback = focus.clone();
        cx.on_focus_lost(window, move |_, window, cx| {
            window
                .focus_lost_restore_target(cx)
                .unwrap_or_else(|| fallback.clone())
                .focus(window, cx);
        })
        .detach();
        Self(focus)
    }

    pub(crate) fn prepare(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        // Without a focus target, GPUI dispatches only to the window's view node.
        if window.focused(cx).is_none() {
            self.0.focus(window, cx);
        }
    }

    pub(crate) fn wrap(&self, content: impl IntoElement) -> gpui_kit::Stateful<gpui_kit::Div> {
        let fallback = self.0.clone();
        div()
            .id("playback-shortcut-surface")
            .size_full()
            .capture_key_down(|event, _, cx| {
                if event.is_held && event.keystroke.key == "space" {
                    cx.global_mut::<HeldSpace>().0 = true;
                    cx.defer(|cx| cx.global_mut::<HeldSpace>().0 = false);
                }
            })
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape"
                    && event.keystroke.modifiers.number_of_modifiers() == 0
                    && !fallback.is_focused(window)
                {
                    fallback.focus(window, cx);
                }
            })
            .child(content)
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn wrap_standalone(
        &self,
        content: impl IntoElement,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        self.wrap(content)
            .on_key_down(|event, window, cx| {
                let mods = event.keystroke.modifiers;
                if event.keystroke.key == "tab" && !mods.control && !mods.alt && !mods.platform {
                    cx.stop_propagation();
                    if mods.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                }
            })
            .child(div().absolute().size(px(0.)).track_focus(&self.0))
    }
}

impl gpui_kit::base::RootPlugin for PlaybackShortcutSurface {
    fn prepare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        PlaybackShortcutSurface::prepare(self, window, cx);
    }

    fn decorate(
        &self,
        surface: gpui_kit::AnyElement,
        _: &Root,
        _: &mut Window,
        _: &mut gpui_kit::App,
    ) -> impl IntoElement {
        self.wrap(surface)
    }
}

impl Render for PlaybackShortcutSurface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // Rendered inside Root's key_context("Root") so Tab / Shift+Tab reach
        // Root::on_action_tab even while focus rests on this fallback handle.
        div().absolute().size(px(0.)).track_focus(&self.0)
    }
}

pub(crate) fn shortcut_command(event: &KeystrokeEvent, held: bool) -> Option<media::Command> {
    // GPUI text fields set the Input context while focused.
    if event.action.is_some()
        || event.input_preference == gpui_kit::InputPreference::CharacterInput
        || event.keystroke.modifiers.number_of_modifiers() != 0
        || event
            .context_stack
            .iter()
            .any(|context| context.contains("Input"))
    {
        return None;
    }
    let has_context = |name: &str| event.context_stack.iter().any(|ctx| ctx.contains(name));
    match event.keystroke.key.as_str() {
        // When a control, menu or dialog owns focus, Space activates it
        // instead of toggling global playback. (On a playback slider, Space
        // still toggles play/pause while Left/Right scrub.)
        "space"
            if !held
                && !has_context(ui::components::CONTROL_CONTEXT)
                && !has_context("Popover")
                && !has_context("PopoverContent")
                && !has_context("Select")
                && !has_context("BookMenu")
                && !has_context("ModalSheet") =>
        {
            Some(media::Command::Toggle)
        }
        // When a slider, horizontal shelf, menu or modal owns focus, Left/Right
        // belongs to that widget instead of global ±30 s skips.
        "left"
            if !has_context(ui::components::SLIDER_CONTEXT)
                && !has_context(ui::components::HORIZONTAL_LIST_CONTEXT)
                && !has_context("PopoverContent")
                && !has_context("Select")
                && !has_context("BookMenu")
                && !has_context("ModalSheet") =>
        {
            Some(media::Command::Skip(-30.))
        }
        "right"
            if !has_context(ui::components::SLIDER_CONTEXT)
                && !has_context(ui::components::HORIZONTAL_LIST_CONTEXT)
                && !has_context("PopoverContent")
                && !has_context("Select")
                && !has_context("BookMenu")
                && !has_context("ModalSheet") =>
        {
            Some(media::Command::Skip(30.))
        }
        _ => None,
    }
}

impl Shell {
    pub(crate) fn load_chapters(&mut self, cx: &mut Context<Self>) {
        let Some(player) = &self.player else { return };
        let asin = player.asin.clone();
        let key = player.account_key.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn({
                    let asin = asin.clone();
                    async move { backend::chapters(&key, &asin) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(player) = &mut this.player
                    && player.asin == asin
                {
                    player.chapters_loading = false;
                    if let Ok(info) = result {
                        (player.chapters, player.outline) = crate::books::playable_chapters(&info);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn sync_position(&mut self, cx: &mut Context<Self>) {
        // Until the audio connects, the place is only an estimate; once it
        // has failed, the place it reports can't be trusted either. Playing
        // saved it every 30 seconds and on pause.
        let Some(active) = self
            .player
            .as_ref()
            .filter(|active| active.player.is_ready() && !active.player.failed())
        else {
            return;
        };
        let asin = active.asin.clone();
        let key = active.account_key.clone();
        let title = active.title.clone();
        let millis = (active.player.position().max(0.) * 1000.) as u64;
        let length =
            (active.player.duration() > 0.).then(|| (active.player.duration() * 1000.) as u64);
        let version = backend::register_save(&asin);
        // Progress everywhere follows this place straight away.
        let mut persist_episode = false;
        if let Account::Ready(library) = &mut self.account {
            let is_episode = library.episodes.contains_key(&asin);
            if let Some(item) = library.find_mut(&asin) {
                let had_progress = crate::books::book_progress(item).unwrap_or(0.) > 0.;
                let had_runtime = item.product.runtime_length_min.unwrap_or(0) > 0;
                crate::books::apply_position(item, millis, length);
                if is_episode && (!had_progress || !had_runtime) {
                    persist_episode = true;
                }
            }
            library.mark_listened(&asin);
        }
        if persist_episode {
            self.keep_episode(&asin, cx);
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn({
                    let asin = asin.clone();
                    async move { backend::save_position(&key, &asin, millis, version) }
                })
                .await;
            let _ = this.update(cx, |this, cx| this.report_place(&asin, &title, result, cx));
        })
        .detach();
    }

    /// Says when a place can't be saved, once rather than on every save, and
    /// takes the message back when saving works again. Being offline isn't
    /// worth a message: the place is kept here and sent later.
    pub(crate) fn report_place(
        &mut self,
        asin: &audible::Asin,
        title: &str,
        result: anyhow::Result<backend::PlaceSync>,
        cx: &mut Context<Self>,
    ) {
        let problem = match result {
            Ok(backend::PlaceSync::Waiting) => return,
            Ok(backend::PlaceSync::Elsewhere(millis)) => {
                self.ask_which_place(asin, millis, cx);
                return;
            }
            Ok(backend::PlaceSync::Synced) => {
                if self
                    .place_elsewhere
                    .take_if(|(book, _)| book == asin)
                    .is_some()
                {
                    cx.notify();
                }
                None
            }
            Ok(backend::PlaceSync::Refused(reason)) => {
                let server = if crate::abs::is_abs(asin) {
                    "Audiobookshelf"
                } else {
                    "Audible"
                };
                Some(format!(
                    "Your place in {title} is {}: {reason}",
                    device_copy(&format!("saved on this Mac, but {server} didn’t accept it"))
                ))
            }
            Err(error) => Some(format!("Could not save your place in {title}: {error}")),
        };
        if problem == self.place_problem {
            return;
        }
        if problem.is_some() || self.download_notice == self.place_problem {
            self.download_notice = problem.clone();
        }
        self.place_problem = problem;
        cx.notify();
    }

    /// Starts tracking a continuous Audible listening segment when playback is active.
    pub(crate) fn begin_listening_span(&mut self) {
        if self.listening_span.is_some() {
            return;
        }
        let Some(active) = self.player.as_ref().filter(|active| {
            active.player.is_ready()
                && active.player.is_playing()
                && !active.player.failed()
                && !crate::local::is_local(&active.asin)
                && !crate::abs::is_abs(&active.asin)
        }) else {
            return;
        };
        self.listening_span = Some(ListeningSpan {
            account_key: active.account_key.clone(),
            asin: active.asin.clone(),
            started_at: chrono::Utc::now(),
            started_instant: std::time::Instant::now(),
            start_position_ms: (active.player.position().max(0.) * 1000.) as u64,
            length_ms: (active.player.duration().max(0.) * 1000.) as u64,
            streaming: active.is_streaming(),
            speed: active.player.rate(),
        });
    }

    /// Completes the active listening segment and queues it to Audible's stats API.
    pub(crate) fn finish_listening_span(&mut self, end_position_ms: Option<u64>) {
        let Some(span) = self.listening_span.take() else {
            return;
        };
        let elapsed = span.started_instant.elapsed();
        if elapsed < MIN_LISTENING_SPAN {
            return;
        }
        let end_at = chrono::Utc::now();
        let end_pos = end_position_ms.unwrap_or_else(|| {
            self.player
                .as_ref()
                .filter(|active| active.asin == span.asin && active.player.is_ready())
                .map(|active| (active.player.position().max(0.) * 1000.) as u64)
                .unwrap_or_else(|| {
                    let rate = if span.speed.is_finite() && span.speed > 0. {
                        f64::from(span.speed)
                    } else {
                        1.0
                    };
                    let est = span
                        .start_position_ms
                        .saturating_add((elapsed.as_millis() as f64 * rate) as u64);
                    if span.length_ms > 0 {
                        est.min(span.length_ms)
                    } else {
                        est
                    }
                })
        });
        let event = audible::api::stats::ListeningEvent {
            asin: span.asin,
            start_timestamp: span
                .started_at
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            end_timestamp: end_at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            start_position_ms: span.start_position_ms,
            end_position_ms: end_pos,
            length_ms: span.length_ms,
            local_timezone: backend::local_iana_timezone(),
            streaming: span.streaming,
            online: true,
            narration_speed: span.speed,
        };
        backend::record_listening(&span.account_key, event);
    }

    /// Keeps the active listening segment in sync with playback and flushes
    /// checkpoints every few minutes of continuous listening.
    pub(crate) fn tick_listening_span(&mut self) {
        let playing_asin = self
            .player
            .as_ref()
            .filter(|active| {
                active.player.is_ready()
                    && active.player.is_playing()
                    && !active.player.failed()
                    && !crate::local::is_local(&active.asin)
                    && !crate::abs::is_abs(&active.asin)
            })
            .map(|active| active.asin.clone());
        match (&self.listening_span, playing_asin) {
            (Some(span), Some(asin))
                if span.asin == asin
                    && span.started_instant.elapsed() < LISTENING_STATS_FLUSH_EVERY => {}
            (Some(_), Some(_)) => {
                self.finish_listening_span(None);
                self.begin_listening_span();
            }
            (None, Some(_)) => self.begin_listening_span(),
            (Some(_), None) => self.finish_listening_span(None),
            (None, None) => {}
        }
    }

    /// Saves the exact place in the listener's own file before quitting,
    /// which the regular save can be 30 seconds behind. An Audible book's
    /// place needs the network, and one kept only here could later win over
    /// newer listening on a phone, unless its sync is off.
    pub(crate) fn keep_own_place(&mut self) {
        self.finish_listening_span(None);
        if let Some(active) = &self.player
            && active.player.is_ready()
            && !active.player.failed()
        {
            let millis = (active.player.position().max(0.) * 1000.) as u64;
            let only_here = crate::local::is_local(&active.asin)
                || (!crate::abs::is_abs(&active.asin)
                    && !crate::sync::is_on(crate::sync::Connection::Audible));
            if only_here {
                let version = backend::register_save(&active.asin);
                let _ = backend::save_position(&active.account_key, &active.asin, millis, version);
            } else if crate::abs::is_abs(&active.asin) {
                let closed = crate::abs::close_all_sessions(Some((&active.asin, millis)));
                if closed {
                    backend::mark_abs_synced(&active.asin, millis);
                } else {
                    // Downloaded ABS book or offline close: sync directly or queue offline,
                    // keeping Positions/<asin>.json pending if offline.
                    let version = backend::register_save(&active.asin);
                    let _ =
                        backend::save_position(&active.account_key, &active.asin, millis, version);
                }
                return;
            }
        }
        crate::abs::close_all_sessions(None);
    }

    pub(crate) fn start_player(
        &mut self,
        key: String,
        asin: audible::Asin,
        title: String,
        cx: &mut Context<Self>,
    ) {
        self.start_player_at(key, asin, title, None, cx);
    }

    pub(crate) fn start_player_at(
        &mut self,
        key: String,
        asin: audible::Asin,
        title: String,
        start_at: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        // A podcast has nothing to play itself: show what it has.
        if matches!(&self.account, Account::Ready(library)
            if library.find(&asin).is_some_and(podcasts::has_episodes))
        {
            self.open_book(asin, cx);
            return;
        }
        self.keep_episode(&asin, cx);
        self.completed = None;
        // A book whose audio failed opens again, from where it got to.
        let retry = self
            .player
            .as_ref()
            .filter(|p| p.asin == asin && p.player.failed());
        let start_at = start_at.or_else(|| {
            retry
                .filter(|p| p.player.is_ready())
                .map(|p| (p.player.position().max(0.) * 1000.) as u64)
        });
        if retry.is_none() && self.player.as_ref().is_some_and(|p| p.asin == asin) {
            let (seek_target, should_catch_up) = {
                let active = self.player.as_mut().unwrap();
                let start_over = start_at.is_none() && active.player.at_end();
                let target = start_at.or(start_over.then_some(0));
                let resumed = !active.player.is_playing() && !start_over;
                let will_switch = target.is_some_and(|pos| {
                    active.abs_multi.as_ref().is_some_and(|m| {
                        active.player.is_ready()
                            && m.track_index_at(pos as f64 / 1000.) != active.abs_track_index
                    })
                });
                if !will_switch {
                    if let Some(position) = target {
                        active.player.seek(position as f64 / 1000.);
                    }
                    if let Err(error) = active.player.play() {
                        self.download_notice = Some(format!("Could not resume playback: {error}"));
                    } else {
                        active.was_playing = true;
                    }
                } else {
                    active.was_playing = true;
                }
                (
                    will_switch.then_some(target).flatten(),
                    resumed && start_at.is_none() && !will_switch,
                )
            };
            if let Some(position) = seek_target {
                self.seek_to_book_secs(position as f64 / 1000., cx);
            } else if should_catch_up {
                self.catch_up(cx);
            }
            self.return_to_listening(&key, &asin, cx);
            self.open_player(cx);
            cx.notify();
            return;
        }
        self.place_elsewhere = None;
        let local = backend::downloaded_path(&key, &asin);
        if local.is_none() && crate::local::is_local(&asin) {
            self.download_notice = Some(format!(
                "The file for {title} is missing. Choose Locate file… to find it."
            ));
            cx.notify();
            return;
        }
        self.return_to_listening(&key, &asin, cx);
        if let Some(active) = &self.player {
            active.player.pause();
            let prev_asin = active.asin.clone();
            let prev_pos = (active.player.is_ready() && !active.player.failed())
                .then(|| (active.player.position().max(0.) * 1000.) as u64);
            self.finish_listening_span(None);
            self.sync_position(cx);
            if crate::abs::is_abs(&prev_asin) {
                cx.background_spawn(async move {
                    crate::abs::close_session(&prev_asin, prev_pos);
                })
                .detach();
            }
        }
        // Go to Now Playing straight away; the audio connects there. A
        // downloaded book plays from this Mac, any other streams from Audible.
        let streaming = local.is_none();
        let item = match &self.account {
            Account::Ready(library) => library.find(&asin),
            _ => None,
        };
        let duration = item
            .and_then(|item| item.product.runtime_length_min)
            .map_or(0., |minutes| f64::from(minutes) * 60.);
        let position = match start_at {
            Some(millis) => millis as f64 / 1000.,
            None => item
                .and_then(book_progress)
                .map(|percent| duration * percent / 100.)
                .filter(|place| !at_end(*place, duration))
                .unwrap_or(0.),
        };
        let cancelled_timer = matches!(&self.sleep, SleepTimer::EndOfChapter { asin: timer_asin, .. } if timer_asin != &asin);
        if cancelled_timer {
            self.sleep = SleepTimer::Off;
        }
        // The chapters saved last time show straight away, so the timeline
        // opens on the chapter rather than the whole book; the fetch below
        // only refreshes them.
        let (chapters, outline) = backend::cached_chapters(&key, &asin)
            .map(|info| crate::books::playable_chapters(&info))
            .unwrap_or_default();
        self.player = Some(ActivePlayer {
            asin: asin.clone(),
            account_key: key.clone(),
            title: title.clone(),
            player: PlayerSlot::loading(
                position,
                duration,
                self.prefs.speed.unwrap_or(1.),
                self.prefs.volume.unwrap_or(1.),
            ),
            was_playing: true,
            chapters,
            outline,
            chapters_loading: true,
            streaming,
            stream: None,
            abs_stream: None,
            abs_multi: None,
            abs_track_index: 0,
            abs_switching_track: false,
            stall: None,
        });
        self.read_along = None;
        self.transcribe_whole_book_asin = None;
        self.confirm_retranscribe_book = false;
        self.chapters_toggled.clear();
        self.download_notice = cancelled_timer
            .then(|| "Chapter sleep timer turned off when you changed books.".into());
        self.load_chapters(cx);
        self.open_player(cx);
        cx.notify();
        let quality = self.prefs.download_quality;
        cx.spawn(async move |this, cx| {
            let prepared = cx
                .background_spawn({
                    let asin = asin.clone();
                    let key = key.clone();
                    async move {
                        let position = match start_at {
                            Some(position) => Some(position),
                            None => match backend::position(&key, &asin) {
                                // A downloaded book plays without Audible,
                                // from the library's idea of the place.
                                Err(_) if local.is_some() => None,
                                position => position?,
                            },
                        };
                        let cached_length = backend::cached_chapters(&key, &asin)
                            .and_then(|info| info.runtime_length_ms)
                            .map(|millis| millis as f64 / 1000.);
                        let initial_pos = if start_at.is_none() {
                            position.map(|place| resume_from(place, cached_length))
                        } else {
                            position
                        };
                        let parts = if crate::abs::is_abs(&asin) {
                            crate::abs::joined(&asin)
                        } else {
                            crate::local::joined(&asin)
                        };
                        let stream = match local {
                            Some(_) if !parts.is_empty() => {
                                Source::Parts(player::Composition::prepare(&parts)?)
                            }
                            Some(path) => Source::File(path),
                            None if crate::abs::is_abs(&asin) => {
                                let initial_secs =
                                    initial_pos.map_or(0.0, |ms| ms as f64 / 1000.0);
                                match crate::abs::open_stream(&asin, initial_secs)? {
                                    crate::abs::AbsPreparedStream::Single(s) => {
                                        Source::AbsStream(s)
                                    }
                                    crate::abs::AbsPreparedStream::Multi {
                                        multi,
                                        track_index,
                                        stream,
                                    } => Source::AbsMulti {
                                        multi,
                                        track_index,
                                        stream,
                                    },
                                }
                            }
                            None => Source::Stream(streaming::Stream::open(&key, &asin, quality)?),
                        };
                        let length = match &stream {
                            Source::Stream(stream) => stream.duration(),
                            Source::AbsStream(stream) => Some(stream.duration()).filter(|d| *d > 0.),
                            Source::AbsMulti { multi, .. } => {
                                Some(multi.duration()).filter(|d| *d > 0.)
                            }
                            _ => cached_length,
                        };
                        let position = if start_at.is_none() {
                            position.map(|place| resume_from(place, length))
                        } else {
                            position
                        };
                        // If resume_from reset a near-end multi-file book to 0, ensure track 0 is open.
                        let stream = match stream {
                            Source::AbsMulti {
                                multi,
                                track_index,
                                stream,
                            } => {
                                let want_secs = position.map_or(0.0, |ms| ms as f64 / 1000.0);
                                let want_idx = multi.track_index_at(want_secs);
                                if want_idx != track_index {
                                    let switched = multi.open_track(want_idx)?;
                                    Source::AbsMulti {
                                        multi,
                                        track_index: want_idx,
                                        stream: switched,
                                    }
                                } else {
                                    Source::AbsMulti {
                                        multi,
                                        track_index,
                                        stream,
                                    }
                                }
                            }
                            other => other,
                        };
                        anyhow::Ok((position, stream))
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                // Only for the book still waiting in the player.
                let Some(active) = this
                    .player
                    .as_mut()
                    .filter(|active| active.asin == asin && !active.player.is_ready())
                else {
                    return;
                };
                let result = prepared.and_then(|(position, source)| {
                    let (player, stream, abs_stream, abs_multi) = match source {
                        Source::Parts(composition) => (composition.open()?, None, None, None),
                        Source::File(path) => (player::Player::open(&path)?, None, None, None),
                        Source::Stream(source) => {
                            let player = player::Player::open_stream(
                                source.clone(),
                                source.len(),
                                source.content_type(),
                                source.duration(),
                            )?;
                            (player, Some(source), None, None)
                        }
                        Source::AbsStream(source) => {
                            let player = player::Player::open_stream(
                                source.clone(),
                                source.len(),
                                source.content_type(),
                                Some(source.duration()).filter(|d| *d > 0.),
                            )?;
                            (player, None, Some(source), None)
                        }
                        Source::AbsMulti {
                            multi,
                            track_index,
                            stream,
                        } => {
                            let player = player::Player::open_stream(
                                stream.clone(),
                                stream.len(),
                                stream.content_type(),
                                Some(stream.duration()).filter(|d| *d > 0.),
                            )?;
                            (player, None, Some(stream), Some((multi, track_index)))
                        }
                    };
                    let mut post_switch: Option<(usize, f64)> = None;
                    if let Some((multi, track_index)) = abs_multi {
                        let desired_secs = active
                            .player
                            .start(position.map(|millis| millis as f64 / 1000.));
                        let desired_track = multi.track_index_at(desired_secs);
                        let offset = multi.track_start_secs(track_index);
                        let total = multi.duration();
                        if desired_track != track_index {
                            let local_secs =
                                (desired_secs - multi.track_start_secs(desired_track)).max(0.);
                            post_switch = Some((desired_track, local_secs));
                        }
                        active.abs_multi = Some(multi);
                        active.abs_track_index = track_index;
                        active.player.fill_track(
                            player,
                            offset,
                            total,
                            position.map(|millis| millis as f64 / 1000.),
                        )?;
                    } else {
                        active
                            .player
                            .fill(player, position.map(|millis| millis as f64 / 1000.))?;
                    }
                    if stream.is_some() {
                        active.stream = stream;
                    }
                    if abs_stream.is_some() {
                        active.abs_stream = abs_stream;
                    }
                    Ok(post_switch)
                });
                match result {
                    Ok(Some((track_idx, local_secs))) => {
                        this.switch_abs_track(track_idx, local_secs, cx);
                    }
                    Ok(None) => {
                        if this.read_along_open {
                            this.ensure_read_along(cx);
                        }
                    }
                    Err(error) => {
                        let message = if streaming {
                            format!("Couldn’t stream {title}: {error}. Check your connection, or download the book to listen offline.")
                        } else {
                            format!("Could not start playback: {error}")
                        };
                        active.player.fail(error.to_string());
                        active.was_playing = false;
                        this.download_notice = Some(message);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// AVPlayer doesn't retry a stream read that failed (the network
    /// dropped), so a stalled stream is opened again where it was: after 5
    /// seconds, then waiting twice as long each time, up to a minute.
    pub(crate) fn recover_stream(&mut self, cx: &mut Context<Self>) {
        // Advance to the next track when a multi-file Audiobookshelf stream ends a track.
        if let Some(active) = &self.player
            && let Some(multi) = active.abs_multi.clone()
            && !active.abs_switching_track
            && active.player.is_ready()
            && active.abs_track_index + 1 < multi.track_count()
        {
            let offset = multi.track_start_secs(active.abs_track_index);
            let track_dur = multi.track_duration_secs(active.abs_track_index);
            let local_pos = (active.player.position() - offset).max(0.0);
            let near_end = (track_dur > 0.5 && local_pos >= track_dur - 0.5)
                || (!active.player.is_playing()
                    && !active.player.is_buffering()
                    && track_dur > 0.0
                    && local_pos >= track_dur - 2.0);
            if near_end && active.was_playing {
                let next_index = active.abs_track_index + 1;
                self.switch_abs_track(next_index, 0.0, cx);
                return;
            }
        }
        let Some(active) = &mut self.player else {
            return;
        };
        if active.stream.is_none() && active.abs_stream.is_none() {
            return;
        }
        let stalled = active.player.error().is_some() && active.player.is_playing();
        if !stalled {
            // Keep the back-off until audio actually flows again.
            if !active.player.is_buffering() {
                active.stall = None;
            }
            return;
        }
        let now = std::time::Instant::now();
        let (since, attempts) = *active.stall.get_or_insert((now, 0));
        let wait = std::time::Duration::from_secs((5u64 << attempts.min(4)).min(60));
        if now.duration_since(since) < wait {
            return;
        }
        active.stall = Some((now, attempts + 1));
        if let Some(source) = active.stream.clone() {
            if let Ok(player) = player::Player::open_stream(
                source.clone(),
                source.len(),
                source.content_type(),
                source.duration(),
            ) {
                player.set_rate(active.player.rate());
                player.set_volume(active.player.volume());
                player.seek(active.player.position());
                if player.play().is_ok() {
                    active.player = player.into();
                    cx.notify();
                }
            }
        } else if let Some(source) = active.abs_stream.clone() {
            let offset = active
                .abs_multi
                .as_ref()
                .map_or(0.0, |m| m.track_start_secs(active.abs_track_index));
            let total = active
                .abs_multi
                .as_ref()
                .map_or(source.duration(), |m| m.duration());
            let local_pos = (active.player.position() - offset).max(0.0);
            if let Ok(player) = player::Player::open_stream(
                source.clone(),
                source.len(),
                source.content_type(),
                Some(source.duration()).filter(|d| *d > 0.),
            ) && active
                .player
                .swap_track(player, offset, total, local_pos, true)
                .is_ok()
            {
                cx.notify();
            }
        }
    }

    pub(crate) fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        let Some(active) = &mut self.player else {
            return;
        };
        if active.player.is_playing() {
            active.player.pause();
            active.was_playing = false;
            self.finish_listening_span(None);
            self.sync_position(cx);
        } else if active.player.failed() {
            let (key, asin, title) = (
                active.account_key.clone(),
                active.asin.clone(),
                active.title.clone(),
            );
            self.start_player(key, asin, title, cx);
            return;
        } else {
            let (key, asin) = (active.account_key.clone(), active.asin.clone());
            let start_over = active.player.at_end();
            let switch_to_track0 = start_over
                && active.abs_multi.is_some()
                && active.player.is_ready()
                && active.abs_track_index != 0;
            if switch_to_track0 {
                active.was_playing = true;
                self.completed = None;
                self.switch_abs_track(0, 0.0, cx);
                self.return_to_listening(&key, &asin, cx);
                cx.notify();
                return;
            }
            if start_over {
                active.player.seek(0.);
            }
            if let Err(error) = active.player.play() {
                self.download_notice = Some(format!("Could not resume playback: {error}"));
            } else {
                active.was_playing = true;
                if start_over {
                    self.completed = None;
                } else {
                    self.catch_up(cx);
                }
                self.return_to_listening(&key, &asin, cx);
            }
        }
        cx.notify();
    }

    /// Moves the open book on to where another device has got to since it was
    /// last heard here. Asks instead if the book has moved here too: before
    /// this, or by the time the answer comes.
    pub(crate) fn catch_up(&mut self, cx: &mut Context<Self>) {
        let Some(active) = self.player.as_ref().filter(|p| p.player.is_ready()) else {
            return;
        };
        let (key, asin) = (active.account_key.clone(), active.asin.clone());
        let generation = self.seek_generation;
        let asked = std::time::Instant::now();
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn({
                    let asin = asin.clone();
                    async move { backend::position_elsewhere(&key, &asin) }
                })
                .await;
            let Some(found) = found else { return };
            let _ = this.update(cx, |this, cx| {
                // Sync may have been turned off while the answer was on its way.
                let Some(active) = this.player.as_ref().filter(|active| {
                    active.asin == asin && active.player.is_ready() && backend::syncs(&asin)
                }) else {
                    return;
                };
                let untouched = !found.both_moved
                    && this.seek_generation == generation
                    && (!active.player.is_playing()
                        || asked.elapsed() < std::time::Duration::from_secs(10));
                if untouched {
                    backend::place_seen(&active.account_key, &asin, found.millis);
                    this.seek_to_book_secs(found.millis as f64 / 1000., cx);
                    cx.notify();
                } else {
                    this.ask_which_place(&asin, found.millis, cx);
                }
            });
        })
        .detach();
    }

    /// Asks which place to keep when the open book has moved both here and on
    /// another device. Until there's an answer, Audible keeps the other one.
    /// Without sync there is no other device, even if a save sent before it was
    /// turned off found one.
    fn ask_which_place(&mut self, asin: &audible::Asin, millis: u64, cx: &mut Context<Self>) {
        if let Some(active) = &self.player
            && active.asin == *asin
            && backend::syncs(asin)
            && !backend::place_is_seen(&active.account_key, asin, millis)
        {
            self.place_elsewhere = Some((asin.clone(), millis));
            cx.notify();
        }
    }

    /// The listener's answer: go on from the other device's place, or stay
    /// here and have Audible take this one.
    pub(crate) fn choose_place(&mut self, go_there: bool, cx: &mut Context<Self>) {
        let Some((asin, millis)) = self.place_elsewhere.take() else {
            return;
        };
        cx.notify();
        let Some(active) = self.player.as_ref().filter(|p| p.asin == asin) else {
            return;
        };
        backend::place_seen(&active.account_key, &asin, millis);
        let duration = active.player.duration();
        if !go_there {
            self.sync_position(cx);
        } else if duration > 0. {
            self.seek_fraction((millis as f64 / 1000. / duration) as f32, cx);
        }
    }

    /// Moves to the next chapter (`forward`), or back to the start of this
    /// chapter, or to the previous one when already near its start.
    pub(crate) fn step_chapter(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(active) = &self.player else { return };
        let duration = active.player.duration();
        let position_ms = (active.player.position().max(0.) * 1000.) as u64;
        let Some((index, chapter)) = current_chapter(&active.chapters, position_ms) else {
            return;
        };
        let target = if forward {
            active.chapters[index + 1..]
                .iter()
                .find(|entry| entry.length_ms > 0)
        } else if position_ms.saturating_sub(chapter.start_offset_ms) > 3_000 {
            Some(chapter)
        } else {
            active.chapters[..index]
                .iter()
                .rev()
                .find(|entry| entry.length_ms > 0)
                .or(Some(chapter))
        };
        if let Some(target) = target
            && duration > 0.
        {
            let fraction = (target.start_offset_ms as f64 / 1000. / duration) as f32;
            self.seek_fraction(fraction, cx);
        }
    }

    pub(crate) fn skip(&mut self, seconds: f64, cx: &mut Context<Self>) {
        if self.player.is_some() {
            self.finish_listening_span(None);
        }
        if let Some(active) = &mut self.player {
            if let Some(multi) = active.abs_multi.clone()
                && active.player.is_ready()
            {
                let target = (active.player.position() + seconds).clamp(0.0, multi.duration());
                let idx = multi.track_index_at(target);
                if idx != active.abs_track_index {
                    let local_secs = (target - multi.track_start_secs(idx)).max(0.0);
                    // switch_abs_track increments self.seek_generation itself.
                    self.switch_abs_track(idx, local_secs, cx);
                    return;
                }
            }
            let cancelled_switch = std::mem::replace(&mut active.abs_switching_track, false);
            active.player.skip(seconds);
            if cancelled_switch && active.was_playing {
                let _ = active.player.play();
            }
            self.seek_generation += 1;
            self.sync_position(cx);
            cx.notify();
        }
    }

    pub(crate) fn seek_fraction(&mut self, fraction: f32, cx: &mut Context<Self>) {
        if self.player.is_none() {
            return;
        }
        self.finish_listening_span(None);
        let Some(active) = &mut self.player else {
            return;
        };
        let target = active.player.duration() * f64::from(fraction.clamp(0., 1.));
        if let Some(multi) = active.abs_multi.clone()
            && active.player.is_ready()
        {
            let idx = multi.track_index_at(target);
            if idx != active.abs_track_index {
                let local_secs = (target - multi.track_start_secs(idx)).max(0.0);
                // switch_abs_track increments self.seek_generation itself.
                self.switch_abs_track(idx, local_secs, cx);
                return;
            }
        }
        let cancelled_switch = std::mem::replace(&mut active.abs_switching_track, false);
        active.player.seek(target);
        if cancelled_switch && active.was_playing {
            let _ = active.player.play();
        }
        let asin = active.asin.clone();
        self.seek_generation += 1;
        let generation = self.seek_generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(700))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.seek_generation == generation
                    && this.player.as_ref().is_some_and(|p| p.asin == asin)
                {
                    this.sync_position(cx);
                }
            });
        })
        .detach();
    }

    /// Seeks to an absolute book timestamp in seconds, switching tracks
    /// automatically for multi-file Audiobookshelf streams.
    fn seek_to_book_secs(&mut self, target_secs: f64, cx: &mut Context<Self>) {
        let Some(active) = &self.player else { return };
        if let Some(multi) = active.abs_multi.clone()
            && active.player.is_ready()
        {
            let target = target_secs.clamp(0.0, multi.duration());
            let idx = multi.track_index_at(target);
            if idx != active.abs_track_index {
                let local_secs = (target - multi.track_start_secs(idx)).max(0.0);
                self.switch_abs_track(idx, local_secs, cx);
                return;
            }
            active.player.seek(target);
            return;
        }
        active.player.seek(target_secs.max(0.0));
    }

    /// Switches a multi-file Audiobookshelf stream to `track_index` at `local_secs`.
    fn switch_abs_track(&mut self, track_index: usize, local_secs: f64, cx: &mut Context<Self>) {
        let Some(active) = &mut self.player else {
            return;
        };
        let Some(multi) = active.abs_multi.clone() else {
            return;
        };
        let asin = active.asin.clone();
        let was_playing = active.was_playing || active.player.is_playing();
        active.abs_switching_track = true;
        active.player.pause();
        self.seek_generation += 1;
        let switch_gen = self.seek_generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_spawn({
                    let multi = multi.clone();
                    async move { multi.open_track(track_index) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.seek_generation != switch_gen {
                    return;
                }
                let Some(active) = this.player.as_mut().filter(|p| p.asin == asin) else {
                    return;
                };
                active.abs_switching_track = false;
                match opened.and_then(|stream| {
                    let player = player::Player::open_stream(
                        stream.clone(),
                        stream.len(),
                        stream.content_type(),
                        Some(stream.duration()).filter(|d| *d > 0.),
                    )?;
                    let offset = multi.track_start_secs(track_index);
                    active.abs_track_index = track_index;
                    active.abs_stream = Some(stream);
                    active.was_playing = was_playing;
                    active.player.swap_track(
                        player,
                        offset,
                        multi.duration(),
                        local_secs,
                        was_playing,
                    )?;
                    Ok(())
                }) {
                    Ok(()) => this.sync_position(cx),
                    Err(err) => {
                        active.was_playing = false;
                        this.download_notice = Some(format!("Couldn’t switch chapter: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Steps the sleep chip: off, 15 min, 30 min, 1 hour, end of chapter, off.
    pub(crate) fn cycle_sleep(&mut self, cx: &mut Context<Self>) {
        let next = match &self.sleep {
            SleepTimer::Off => "15 minutes",
            SleepTimer::Deadline(deadline) => {
                let left = deadline.saturating_duration_since(std::time::Instant::now());
                if left <= std::time::Duration::from_secs(15 * 60) {
                    "30 minutes"
                } else if left <= std::time::Duration::from_secs(30 * 60) {
                    "1 hour"
                } else {
                    "End of chapter"
                }
            }
            SleepTimer::EndOfChapter { .. } => "Off",
        };
        self.set_sleep(next, cx);
    }

    pub(crate) fn set_sleep(&mut self, choice: &'static str, cx: &mut Context<Self>) {
        let now = std::time::Instant::now();
        self.sleep_choice = choice;
        self.sleep = match choice {
            "15 minutes" => SleepTimer::Deadline(now + std::time::Duration::from_secs(15 * 60)),
            "30 minutes" => SleepTimer::Deadline(now + std::time::Duration::from_secs(30 * 60)),
            "45 minutes" => SleepTimer::Deadline(now + std::time::Duration::from_secs(45 * 60)),
            "1 hour" => SleepTimer::Deadline(now + std::time::Duration::from_secs(60 * 60)),
            "End of chapter" => {
                let count = self.sleep_chapters();
                self.chapter_sleep(count)
            }
            _ => SleepTimer::Off,
        };
        cx.notify();
    }

    /// How many chapters the chapter sleep timer is set for; 1 when it isn't.
    pub(crate) fn sleep_chapters(&self) -> usize {
        match &self.sleep {
            SleepTimer::EndOfChapter { chapters, .. } => *chapters,
            _ => 1,
        }
    }

    /// Chapters from the one playing to the end of the book, and the book
    /// seconds left until the end of `count` of them. `None` without chapters.
    pub(crate) fn chapter_sleep_span(&self, count: usize) -> Option<(usize, f64)> {
        let active = self.player.as_ref()?;
        let position = active.player.position().max(0.);
        let (left, end_ms) = chapters_end(&active.chapters, (position * 1000.) as u64, count)?;
        Some((left, (end_ms as f64 / 1000. - position).max(0.)))
    }

    /// Sets the sleep timer to the end of `count` chapters, the one playing
    /// included.
    pub(crate) fn set_sleep_chapters(&mut self, count: usize, cx: &mut Context<Self>) {
        self.sleep_choice = "End of chapter";
        self.sleep = self.chapter_sleep(count);
        cx.notify();
    }

    fn chapter_sleep(&mut self, count: usize) -> SleepTimer {
        let timer = self.player.as_ref().and_then(|active| {
            let position = (active.player.position().max(0.) * 1000.) as u64;
            let (left, end_ms) = chapters_end(&active.chapters, position, count)?;
            Some(SleepTimer::EndOfChapter {
                asin: active.asin.clone(),
                end_seconds: end_ms as f64 / 1000.,
                chapters: count.clamp(1, left),
            })
        });
        timer.unwrap_or_else(|| {
            self.download_notice =
                Some("Chapter timing is unavailable. Choose a timed sleep option instead.".into());
            SleepTimer::Off
        })
    }

    pub(crate) fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        if let Some(active) = &self.player {
            active.player.set_volume(volume);
            cx.notify();
        }
        self.prefs.volume = Some(volume);
        self.save_prefs(cx);
    }

    /// The speed time left is read at: the player's, else the saved one.
    pub(crate) fn listening_rate(&self) -> f32 {
        self.player
            .as_ref()
            .map(|active| active.player.rate())
            .or(self.prefs.speed)
            .unwrap_or(1.)
    }

    /// Seconds of audio left, as listening time at the current speed.
    pub(crate) fn listening_left(&self, seconds: u64) -> std::time::Duration {
        model::format::at_speed(
            std::time::Duration::from_secs(seconds),
            self.listening_rate(),
        )
    }

    pub(crate) fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        if self.player.is_some() {
            self.finish_listening_span(None);
        }
        if let Some(active) = &self.player {
            active.player.set_rate(speed);
            cx.notify();
        }
        self.prefs.speed = Some(speed);
        self.save_prefs(cx);
    }

    /// Writes speed and volume for the next launch.
    pub(crate) fn save_prefs(&mut self, cx: &mut Context<Self>) {
        let prefs = self.prefs.clone();
        cx.background_spawn(async move {
            let _ = backend::save_playback(&prefs);
        })
        .detach();
    }

    pub(crate) fn cycle_speed(&mut self, cx: &mut Context<Self>) {
        if let Some(active) = &self.player {
            let speed = active.player.rate();
            let next = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0]
                .into_iter()
                .find(|next| *next > speed + 0.01)
                .unwrap_or(0.75);
            self.set_speed(next, cx);
        }
    }
}

/// Whether `position` is the end of a book `duration` seconds long, where
/// playing on would only finish it again.
pub(crate) fn at_end(position: f64, duration: f64) -> bool {
    duration > 0. && position >= duration - 2.
}

/// Where a book saved at `place` (milliseconds) goes on from: there, or the
/// start when it was played to its end.
fn resume_from(place: u64, length: Option<f64>) -> u64 {
    if length.is_some_and(|length| at_end(place as f64 / 1000., length)) {
        0
    } else {
        place
    }
}

/// The book in the player: its audio once it's connected, and until then
/// the place, speed, volume and play/pause the listener has chosen, which
/// carry over when it connects. Its methods mirror [`player::Player`].
pub(crate) struct PlayerSlot {
    audio: Option<player::Player>,
    position: std::cell::Cell<f64>,
    /// The listener moved the playhead while it loaded.
    moved: std::cell::Cell<bool>,
    /// Skips (±30 s) pressed while it loaded, applied to the saved place
    /// once that's known: before then the place is only an estimate.
    skipped: std::cell::Cell<f64>,
    duration: f64,
    /// Non-zero for multi-file streaming: book offset of the active track (s).
    track_offset: std::cell::Cell<f64>,
    /// Non-zero for multi-file streaming: total book duration across all tracks (s).
    total_duration: f64,
    rate: std::cell::Cell<f32>,
    volume: std::cell::Cell<f32>,
    wants_play: std::cell::Cell<bool>,
    error: Option<String>,
}

impl From<player::Player> for PlayerSlot {
    fn from(audio: player::Player) -> Self {
        Self {
            audio: Some(audio),
            ..Self::loading(0., 0., 1., 1.)
        }
    }
}

impl PlayerSlot {
    /// Waiting for the audio, from `position` of a book about `duration`
    /// seconds long (both estimates until it connects).
    pub(crate) fn loading(position: f64, duration: f64, rate: f32, volume: f32) -> Self {
        Self {
            audio: None,
            position: std::cell::Cell::new(position),
            moved: std::cell::Cell::new(false),
            skipped: std::cell::Cell::new(0.),
            duration,
            track_offset: std::cell::Cell::new(0.),
            total_duration: 0.,
            rate: std::cell::Cell::new(rate),
            volume: std::cell::Cell::new(volume),
            wants_play: std::cell::Cell::new(true),
            error: None,
        }
    }

    /// The audio is connected.
    pub(crate) fn is_ready(&self) -> bool {
        self.audio.is_some()
    }

    /// Connects the audio with what was chosen while it loaded: the saved
    /// place (`saved`, seconds) unless the listener moved, speed and volume,
    /// and playing unless they paused.
    fn fill(&mut self, audio: player::Player, saved: Option<f64>) -> anyhow::Result<()> {
        audio.set_rate(self.rate.get());
        audio.set_volume(self.volume.get());
        audio.seek(self.start(saved));
        if self.wants_play.get() {
            audio.play()?;
        }
        self.audio = Some(audio);
        Ok(())
    }

    fn fill_track(
        &mut self,
        audio: player::Player,
        track_offset: f64,
        total_duration: f64,
        saved: Option<f64>,
    ) -> anyhow::Result<()> {
        self.track_offset.set(track_offset);
        self.total_duration = total_duration;
        audio.set_rate(self.rate.get());
        audio.set_volume(self.volume.get());
        let local = (self.start(saved) - track_offset).max(0.);
        audio.seek(local);
        if self.wants_play.get() {
            audio.play()?;
        }
        self.audio = Some(audio);
        Ok(())
    }

    fn swap_track(
        &mut self,
        audio: player::Player,
        track_offset: f64,
        total_duration: f64,
        local_secs: f64,
        play: bool,
    ) -> anyhow::Result<()> {
        let rate = self.rate();
        let volume = self.volume();
        self.track_offset.set(track_offset);
        self.total_duration = total_duration;
        audio.set_rate(rate);
        audio.set_volume(volume);
        audio.seek(local_secs.max(0.));
        if play {
            audio.play()?;
        }
        self.audio = Some(audio);
        Ok(())
    }

    /// Where the audio starts once connected: the place chosen while
    /// loading, or else the saved place (`saved`, seconds) moved by any
    /// skips pressed meanwhile.
    fn start(&self, saved: Option<f64>) -> f64 {
        if self.moved.get() {
            self.position.get()
        } else {
            (saved.unwrap_or(self.position.get()) + self.skipped.get()).max(0.)
        }
    }

    fn fail(&mut self, error: String) {
        self.error = Some(error);
        self.wants_play.set(false);
    }

    pub(crate) fn play(&self) -> anyhow::Result<()> {
        match &self.audio {
            Some(audio) => audio.play(),
            None => match &self.error {
                Some(error) => Err(anyhow::anyhow!("{error}")),
                None => {
                    self.wants_play.set(true);
                    Ok(())
                }
            },
        }
    }

    pub(crate) fn pause(&self) {
        match &self.audio {
            Some(audio) => audio.pause(),
            None => self.wants_play.set(false),
        }
    }

    pub(crate) fn position(&self) -> f64 {
        match &self.audio {
            Some(audio) => self.track_offset.get() + audio.position(),
            None => self.start(None),
        }
    }

    /// Moves `seconds` from the current place. While loading it's kept
    /// relative, so it applies to the saved place rather than the estimate.
    pub(crate) fn skip(&self, seconds: f64) {
        match &self.audio {
            Some(audio) => audio.seek((audio.position() + seconds).max(0.)),
            None if self.moved.get() => self.seek(self.position.get() + seconds),
            None => self.skipped.set(self.skipped.get() + seconds),
        }
    }

    pub(crate) fn duration(&self) -> f64 {
        if self.total_duration > 0. {
            return self.total_duration;
        }
        self.audio
            .as_ref()
            .map_or(self.duration, player::Player::duration)
    }

    /// The audio is at the end of the book.
    pub(crate) fn at_end(&self) -> bool {
        self.is_ready() && at_end(self.position(), self.duration())
    }

    pub(crate) fn seek(&self, seconds: f64) {
        match &self.audio {
            Some(audio) => audio.seek((seconds - self.track_offset.get()).max(0.)),
            None => {
                let end = if self.duration > 0. {
                    self.duration
                } else {
                    f64::MAX
                };
                self.position.set(seconds.clamp(0., end));
                self.moved.set(true);
            }
        }
    }

    /// Wants to play, including while the audio loads or buffers.
    pub(crate) fn is_playing(&self) -> bool {
        match &self.audio {
            Some(audio) => audio.is_playing(),
            None => self.wants_play.get() && self.error.is_none(),
        }
    }

    /// Waiting for audio: loading, or buffering a stream.
    pub(crate) fn is_buffering(&self) -> bool {
        match &self.audio {
            Some(audio) => audio.is_buffering(),
            None => self.wants_play.get() && self.error.is_none(),
        }
    }

    /// The audio can't play: it failed to open, or the item failed. A
    /// stream waiting on reads that fail isn't failed; it's retried.
    pub(crate) fn failed(&self) -> bool {
        match &self.audio {
            Some(audio) => audio.error().is_some() && !audio.is_playing(),
            None => self.error.is_some(),
        }
    }

    pub(crate) fn error(&self) -> Option<String> {
        match &self.audio {
            Some(audio) => audio.error(),
            None => self.error.clone(),
        }
    }

    pub(crate) fn rate(&self) -> f32 {
        self.audio
            .as_ref()
            .map_or_else(|| self.rate.get(), player::Player::rate)
    }

    /// The media flyout entry of the audio, once it has opened.
    #[cfg(target_os = "windows")]
    pub(crate) fn system_controls(&self) -> Option<::windows::Media::SystemMediaTransportControls> {
        self.audio.as_ref()?.system_controls()
    }

    pub(crate) fn set_rate(&self, rate: f32) {
        match &self.audio {
            Some(audio) => audio.set_rate(rate),
            None => self.rate.set(rate),
        }
    }

    pub(crate) fn volume(&self) -> f32 {
        self.audio
            .as_ref()
            .map_or_else(|| self.volume.get(), player::Player::volume)
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        match &self.audio {
            Some(audio) => audio.set_volume(volume),
            None => self.volume.set(volume),
        }
    }
}

/// Where a book's audio comes from.
enum Source {
    /// The listener's own files, or downloaded Audiobookshelf parts, joined.
    Parts(player::Composition),
    File(std::path::PathBuf),
    Stream(std::sync::Arc<streaming::Stream>),
    AbsStream(std::sync::Arc<crate::abs::AbsStream>),
    AbsMulti {
        multi: std::sync::Arc<crate::abs::AbsMultiStream>,
        track_index: usize,
        stream: std::sync::Arc<crate::abs::AbsStream>,
    },
}

/// For a sleep timer at `position_ms`: how many playable short chapters are
/// left, the one playing included, and where the `count`th of them ends
/// (clamped to the last playable chapter). Matches the short-chapter unit the
/// timeline and chapter count play, skipping zero-length outline headings.
pub(crate) fn chapters_end(
    chapters: &[audible::models::Chapter],
    position_ms: u64,
    count: usize,
) -> Option<(usize, u64)> {
    let end = |chapter: &audible::models::Chapter| {
        chapter.start_offset_ms.saturating_add(chapter.length_ms)
    };
    let (index, _) = current_chapter(chapters, position_ms)?;
    let remaining: Vec<&audible::models::Chapter> = chapters[index..]
        .iter()
        .filter(|chapter| chapter.length_ms > 0)
        .collect();
    let left = remaining.len();
    let target = remaining.get(count.clamp(1, left) - 1)?;
    Some((left, end(target)))
}

impl ActivePlayer {
    /// The chapter number (from 1) of `chapters[index]`, and how many the
    /// book has: "9 of 38" counts the short chapters in playing order,
    /// sections and own-stretches included, since the player plays those.
    /// Entries without audio of their own don't count.
    pub(crate) fn chapter_number(&self, index: usize) -> (usize, usize) {
        let playable = |chapter: &&audible::models::Chapter| chapter.length_ms > 0;
        let total = self.chapters.iter().filter(playable).count();
        let number = self
            .chapters
            .iter()
            .take(index + 1)
            .filter(playable)
            .count();
        (number.max(1), total.max(number).max(1))
    }

    /// Whether the book plays from Audible rather than a download.
    pub(crate) fn is_streaming(&self) -> bool {
        self.streaming
    }

    /// The current chapter's timeline: the short chapter playing, or the
    /// whole book's without chapters.
    pub(crate) fn timeline(&self) -> Timeline {
        Timeline::chapter(
            &self.chapters,
            self.player.position(),
            self.player.duration(),
        )
    }

    /// Where the tree's chapter playing starts and ends, its sections
    /// included, in book seconds. The player counts short chapters down,
    /// but read along transcribes and library rows show a whole chapter.
    pub(crate) fn whole_chapter_bounds(&self) -> Option<(f64, f64)> {
        let position_ms = (self.player.position().max(0.) * 1000.) as u64;
        let (index, _) = current_chapter(&self.chapters, position_ms)?;
        let (start_ms, end_ms) = chapter_bounds(&self.chapters, &self.outline, index);
        Some((start_ms as f64 / 1000., end_ms as f64 / 1000.))
    }
}

impl Shell {
    /// Keeps the read-along transcript on the chapter that is playing.
    /// Drops a failed transcript so the next tick transcribes it again.
    pub(crate) fn retry_read_along(&mut self, cx: &mut Context<Self>) {
        self.read_along = None;
        self.read_along_follow.reset();
        self.mini_follow.reset();
        self.ensure_read_along(cx);
        cx.notify();
    }

    pub(crate) fn ensure_read_along(&mut self, cx: &mut Context<Self>) {
        let downloaded = self.speech_downloaded(cx);
        let Some(active) = &self.player else {
            return;
        };
        // Read along transcribes a whole chapter, sections included, so it
        // doesn't start over at every short chapter the player counts down.
        // Without chapter data, read along in ten-minute stretches.
        let position = active.player.position().max(0.);
        let duration = active.player.duration();
        let (start, end) = match active.whole_chapter_bounds() {
            Some((start, end)) => (start, end),
            None => {
                let start = (position / 600.).floor() * 600.;
                (start, (start + 600.).min(duration.max(start + 1.)))
            }
        };
        let start_ms = (start * 1000.) as u64;
        let out_of_range = self.read_along.as_ref().is_some_and(|read| {
            read.asin == active.asin
                && read.start_ms == start_ms
                && !read.downloading
                && read.seek_generation != self.seek_generation
                && read.job.lock().is_ok_and(|job| {
                    matches!(
                        job.phase,
                        transcript::Phase::Fetching(_) | transcript::Phase::Transcribing
                    ) && match (job.lines.first(), job.lines.last()) {
                        (Some(first), Some(last)) => {
                            position > last.end + 30. || position < first.start - 5.
                        }
                        _ => (position - read.started_at).abs() > 30.,
                    }
                })
        });
        if !downloaded
            && !out_of_range
            && self
                .read_along
                .as_ref()
                .is_some_and(|read| read.asin == active.asin && read.start_ms == start_ms)
        {
            return;
        }
        // A download if there is one; otherwise the stream's cache (Audible or
        // Audiobookshelf), which read along fills with the chapter before transcribing.
        let local = backend::downloaded_path(&active.account_key, &active.asin);
        let stream = if local.is_some() {
            None
        } else if let Some(audible) = active.stream.clone() {
            Some(transcript::StreamAudio::Audible(audible))
        } else if let Some(multi) = active.abs_multi.clone() {
            Some(transcript::StreamAudio::AbsMulti(multi))
        } else {
            active
                .abs_stream
                .clone()
                .map(transcript::StreamAudio::AbsSingle)
        };
        let audio = match (local, &stream) {
            (Some(path), _) => path,
            (None, Some(transcript::StreamAudio::Audible(s))) => s.cache_path().to_path_buf(),
            (None, Some(transcript::StreamAudio::AbsSingle(s))) => s.cache_path().to_path_buf(),
            (None, Some(transcript::StreamAudio::AbsMulti(_))) => active
                .abs_stream
                .as_ref()
                .map(|s| s.cache_path().to_path_buf())
                .unwrap_or_default(),
            (None, None) => return,
        };
        let (language, marketplace, book_item) = match &self.account {
            Account::Ready(library) => {
                let item = library.find(&active.asin);
                (
                    item.and_then(|item| item.product.language.clone()),
                    library.marketplace.as_str(),
                    item,
                )
            }
            _ => (None, "", None),
        };
        let book_info = {
            let chapters: Vec<String> = active
                .chapters
                .iter()
                .map(|chapter| chapter.title.clone())
                .collect();
            if let Some(item) = book_item {
                let product = &item.product;
                let mut summary = Vec::new();
                if let Some(html) = product.publisher_summary.as_deref() {
                    summary.extend(crate::books::blurb_paragraphs(html));
                }
                if let Some(html) = product.merchandising_summary.as_deref() {
                    summary.extend(crate::books::blurb_paragraphs(html));
                }
                let authors: Vec<String> = product
                    .authors
                    .iter()
                    .map(|author| author.name.clone())
                    .filter(|name| !name.trim().is_empty())
                    .collect();
                let is_local = crate::local::is_local(&active.asin);
                let is_audible = !is_local && !crate::abs::is_abs(&active.asin);
                let allow_online = !is_local || !authors.is_empty();
                crate::enrichment::BookInfo {
                    title: product
                        .title
                        .clone()
                        .unwrap_or_else(|| active.title.clone()),
                    subtitle: product.subtitle.clone().unwrap_or_default(),
                    series: product
                        .series
                        .iter()
                        .filter_map(|series| series.title.clone())
                        .collect(),
                    authors,
                    narrators: product
                        .narrators
                        .iter()
                        .map(|narrator| narrator.name.clone())
                        .collect(),
                    chapters,
                    summary,
                    allow_online,
                    is_audible,
                }
            } else {
                crate::enrichment::BookInfo {
                    title: active.title.clone(),
                    chapters,
                    ..Default::default()
                }
            }
        };
        let locale = match transcript::locale_for(language.as_deref(), marketplace) {
            Ok(locale) => locale,
            // Say so rather than transcribing with the wrong language's model.
            Err(message) => {
                self.read_along = Some(ReadAlong {
                    asin: active.asin.clone(),
                    start_ms,
                    started_at: position,
                    seek_generation: self.seek_generation,
                    locale: "",
                    job: transcript::unavailable(message),
                    downloading: false,
                });
                self.read_along_follow.reset();
                self.mini_follow.reset();
                return;
            }
        };
        let span = |start: f64, end: f64| transcript::Span {
            key: active.account_key.clone(),
            asin: active.asin.to_string(),
            audio: audio.clone(),
            start,
            end,
            locale,
            stream: stream.clone(),
            book: book_info.clone(),
        };
        // Smart playhead-first lookahead:
        // - Normally (or when streaming), prepare the next READ_AHEAD_CHAPTERS chapters.
        // - When the user picked "Transcribe whole book" on a downloaded book, expand
        //   outward from the current chapter: forward to end of book, then earlier chapters.
        let whole_book =
            self.transcribe_whole_book_asin.as_ref() == Some(&active.asin) && stream.is_none();
        let all_bounds = book_chapter_bounds(&active.chapters, &active.outline, duration);
        let next: Vec<transcript::Span> =
            smart_chapter_order(&all_bounds, start, whole_book, stream.is_some())
                .into_iter()
                .map(|(s, e)| span(s, e))
                .collect();
        let job = transcript::start(span(start, end), next, position);
        // Speech on its way for this language goes on over the chapter's end,
        // unless the next one is written already.
        let coming = self
            .speech_download
            .as_ref()
            .filter(|download| download.wanted && download.locale == locale)
            .filter(|_| {
                job.lock()
                    .is_ok_and(|job| job.phase != transcript::Phase::Ready)
            })
            .map(|download| download.job.clone());
        self.read_along = Some(ReadAlong {
            asin: active.asin.clone(),
            start_ms,
            started_at: position,
            seek_generation: self.seek_generation,
            locale,
            downloading: coming.is_some(),
            job: coming.unwrap_or(job),
        });
        self.read_along_follow.reset();
        self.mini_follow.reset();
        self.transcript_match_cursor = None;
        self.transcript_search_scroll
            .set_offset(point(px(0.), px(0.)));
    }

    /// Uses the speech that was downloaded from here on, once it's here. Not
    /// before: a choice that couldn't be added would hold for every other book
    /// too. True when the open chapter waited for it.
    pub(crate) fn speech_downloaded(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(download) = &self.speech_download else {
            return false;
        };
        let here = match download.job.lock() {
            Ok(job) if matches!(job.phase, transcript::Phase::Downloading(_)) => return false,
            Ok(job) => job.phase == transcript::Phase::Checking,
            Err(_) => false,
        };
        let (source, locale, wanted) = (download.source, download.locale, download.wanted);
        self.speech_download = None;
        if here && wanted {
            self.set_read_along_engine(transcript::preference_for(source, locale), cx);
        }
        here && self.read_along.as_ref().is_some_and(|read| {
            // A pack can be for the language of a book opened since, too.
            read.downloading
                || read
                    .job
                    .lock()
                    .is_ok_and(|job| job.phase == transcript::Phase::NeedsModel)
        })
    }

    /// Another engine was picked while speech was on its way: the later choice
    /// is the one that counts.
    pub(crate) fn outdate_speech_download(&mut self) {
        if let Some(download) = &mut self.speech_download {
            download.wanted = false;
        }
    }

    /// Remembers which engine read along uses. True when it changed; the
    /// caller then starts the chapter's read along again.
    pub(crate) fn set_read_along_engine(
        &mut self,
        preference: transcript::Preference,
        cx: &mut Context<Self>,
    ) -> bool {
        if transcript::preference() == preference {
            return false;
        }
        self.prefs.read_along_engine = preference;
        self.save_prefs(cx);
        transcript::set_preference(preference);
        true
    }

    /// Switches read along to `preference` and reads the chapter again with it.
    pub(crate) fn switch_read_along_engine(
        &mut self,
        preference: transcript::Preference,
        cx: &mut Context<Self>,
    ) {
        if self.set_read_along_engine(preference, cx) {
            self.outdate_speech_download();
            self.retry_read_along(cx);
        }
    }

    /// Sets how Read along learns character and place names for a book.
    pub(crate) fn set_read_along_enrichment(
        &mut self,
        mode: crate::enrichment::Mode,
        cx: &mut Context<Self>,
    ) {
        if crate::enrichment::mode() == mode {
            return;
        }
        self.prefs.read_along_enrichment = mode;
        self.save_prefs(cx);
        crate::enrichment::set_mode(mode);
        if self.read_along.is_some() {
            self.retry_read_along(cx);
        }
    }

    /// Whether the active book's audio is currently streaming (not downloaded locally).
    pub(crate) fn active_book_is_streamed(&self) -> bool {
        let Some(active) = &self.player else {
            return false;
        };
        backend::downloaded_path(&active.account_key, &active.asin).is_none()
    }

    /// Cached `(transcribed, total)` chapter counts for the active book on the
    /// preferred engine, refreshed only when the book, locale, chapter list,
    /// or transcript cache version changes (zero disk I/O per render frame).
    pub(crate) fn chapter_transcription_counts(&self) -> (usize, usize) {
        let (Some(active), Some(read)) = (&self.player, &self.read_along) else {
            return (0, 0);
        };
        if read.locale.is_empty() {
            return (0, 0);
        }
        let version = transcript::cache_version();
        let chapter_len = active.chapters.len();
        if let Some(cache) = self.transcribe_counts_cache.borrow().as_ref()
            && cache.asin == active.asin
            && cache.locale == read.locale
            && cache.version == version
            && cache.chapter_len == chapter_len
        {
            return (cache.done, cache.total);
        }
        let bounds =
            book_chapter_bounds(&active.chapters, &active.outline, active.player.duration());
        let start_ms: Vec<u64> = bounds
            .iter()
            .map(|(start, _)| (*start * 1000.) as u64)
            .collect();
        let (done, total) = transcript::book_cached_counts(
            &active.account_key,
            active.asin.as_ref(),
            read.locale,
            &start_ms,
        );
        *self.transcribe_counts_cache.borrow_mut() = Some(crate::TranscribeCountsCache {
            asin: active.asin.clone(),
            locale: read.locale,
            version,
            chapter_len,
            done,
            total,
        });
        (done, total)
    }

    /// Whether every chapter of the active book is already cached on the preferred engine.
    pub(crate) fn all_chapters_transcribed(&self) -> bool {
        let (done, total) = self.chapter_transcription_counts();
        total > 0 && done >= total
    }

    /// Clears only the current chapter's cached transcript and re-transcribes from playhead.
    pub(crate) fn retranscribe_chapter(&mut self, cx: &mut Context<Self>) {
        self.confirm_retranscribe_book = false;
        let Some(locale) = self
            .read_along
            .as_ref()
            .map(|r| r.locale)
            .filter(|l| !l.is_empty())
        else {
            return;
        };
        let Some((key, asin, start_ms)) = self.player.as_ref().map(|active| {
            let start = active
                .whole_chapter_bounds()
                .map(|(s, _)| s)
                .unwrap_or_else(|| (active.player.position().max(0.) / 600.).floor() * 600.);
            (
                active.account_key.clone(),
                active.asin.to_string(),
                (start * 1000.) as u64,
            )
        }) else {
            return;
        };
        // Drop the current job first so any active worker sees `abandoned()` before we clear files.
        self.read_along = None;
        transcript::clear_chapter(&key, &asin, locale, start_ms);
        if crate::enrichment::mode() == crate::enrichment::Mode::Online {
            crate::enrichment::clear_cached(&key, &asin, locale);
        }
        self.retry_read_along(cx);
    }

    /// Transcribes remaining (and outdated-engine/pack) chapters in smart playhead-first
    /// order, or re-transcribes the whole book fresh if every chapter is already cached.
    pub(crate) fn transcribe_whole_book(&mut self, cx: &mut Context<Self>) {
        self.confirm_retranscribe_book = false;
        if self.active_book_is_streamed() {
            return;
        }
        let Some(locale) = self
            .read_along
            .as_ref()
            .map(|r| r.locale)
            .filter(|l| !l.is_empty())
        else {
            return;
        };
        let all_done = self.all_chapters_transcribed();
        let Some((key, asin, asin_str)) = self.player.as_ref().map(|active| {
            (
                active.account_key.clone(),
                active.asin.clone(),
                active.asin.to_string(),
            )
        }) else {
            return;
        };
        self.transcribe_whole_book_asin = Some(asin);
        // Drop the current job first so any active worker stops before we clear files.
        self.read_along = None;
        if all_done {
            transcript::clear_book(&key, &asin_str, locale);
        } else {
            transcript::clear_outdated_chapters(&key, &asin_str, locale);
        }
        if crate::enrichment::mode() == crate::enrichment::Mode::Online {
            crate::enrichment::clear_cached(&key, &asin_str, locale);
        }
        self.retry_read_along(cx);
    }

    /// Stops background whole-book transcription and returns to normal 2-chapter lookahead.
    pub(crate) fn stop_transcribe_whole_book(&mut self, cx: &mut Context<Self>) {
        self.confirm_retranscribe_book = false;
        if self.transcribe_whole_book_asin.take().is_some() && self.read_along.is_some() {
            self.retry_read_along(cx);
        }
    }

    /// Downloads the `source` the listener picked, then transcribes the
    /// chapter with it.
    pub(crate) fn add_speech(&mut self, source: transcript::Source, cx: &mut Context<Self>) {
        let Some(locale) = self.read_along.as_ref().map(|read| read.locale) else {
            return;
        };
        if let transcript::Source::Whisper(model) = source {
            self.prefs.speech_model = model;
            self.save_prefs(cx);
            crate::whisper::select(model);
        }
        if let Some(read) = &mut self.read_along {
            transcript::install(source, locale, read.job.clone());
            read.downloading = true;
            self.speech_download = Some(crate::SpeechDownload {
                source,
                wanted: true,
                locale,
                job: read.job.clone(),
            });
        }
        cx.notify();
    }

    /// Jumps playback to the next (or previous) transcript match for the
    /// active chapter search query.
    pub(crate) fn jump_transcript_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let query = self.transcript_search.read(cx).value().trim().to_string();
        if query.is_empty() {
            return;
        }
        let Some(duration) = self.player.as_ref().map(|a| a.player.duration().max(1.)) else {
            return;
        };
        let Some(read) = &self.read_along else {
            return;
        };
        let target = {
            let Ok(job) = read.job.lock() else {
                return;
            };
            let matches = views::player::transcript_matches(&job.lines, &query);
            let count = matches.len();
            if count == 0 {
                return;
            }
            let next = match (self.transcript_match_cursor, forward) {
                (None, true) => 0,
                (None, false) => count - 1,
                (Some(current), true) => (current + 1) % count,
                (Some(current), false) => (current + count - 1) % count,
            };
            self.transcript_match_cursor = Some(next);
            self.transcript_search_scroll
                .scroll_to_top_of_item(next.saturating_sub(1));
            let line = &job.lines[matches[next]];
            (line.start / duration).clamp(0., 1.) as f32
        };
        self.seek_fraction(target, cx);
        self.read_along_follow.recenter();
        self.mini_follow.recenter();
    }

    /// Scrolls the transcript so the spoken line sits where the listener
    /// chose: top, upper third or near the bottom.
    pub(crate) fn follow_read_along(&mut self, cx: &Context<Self>) {
        let reduce_motion = cx.reduce_motion();
        let anchor = cx.theme().settings.read_along_anchor;
        let searching = !self.transcript_search.read(cx).value().trim().is_empty();
        let Some(active) = &self.player else {
            return;
        };
        let position = active.player.position();
        let Some(read) = &self.read_along else {
            return;
        };
        let ahead = spoken_lead(active);
        let Some((current, opens, prepended)) = read.job.lock().ok().and_then(|job| {
            let current = transcript::current_line(&job.lines, position + ahead)?;
            Some((current, job.lines[current].opens, job.prepended))
        }) else {
            return;
        };
        if self.read_along_open && self.page == Page::NowPlaying && !searching {
            self.read_along_follow
                .follow(current, opens, prepended, anchor, reduce_motion);
        }
        if self.mini_lyrics && self.mini_window.is_some() {
            self.mini_follow
                .follow(current, opens, prepended, anchor, reduce_motion);
        }
    }

    /// How far the mini player is between its pill (0) and read-along (1)
    /// shapes, and whether it is still moving.
    pub(crate) fn mini_expansion(&self) -> (f32, bool) {
        let target = if self.mini_lyrics { 1. } else { 0. };
        let Some(at) = self.mini_lyrics_at else {
            return (target, false);
        };
        let duration = if self.mini_lyrics {
            MINI_EXPAND
        } else {
            MINI_COLLAPSE
        };
        let t = at.elapsed().as_secs_f32() / duration.as_secs_f32();
        if t >= 1. {
            return (target, false);
        }
        let from = self.mini_lyrics_from;
        (from + (target - from) * ease_sheet(t), true)
    }

    /// Expands the mini player into read along, or folds it back into the
    /// pill. Returns the window height to animate to, and over how long.
    pub(crate) fn toggle_mini_lyrics(
        &mut self,
        cx: &mut Context<Self>,
    ) -> (f32, std::time::Duration) {
        let (now, _) = self.mini_expansion();
        self.mini_lyrics = !self.mini_lyrics;
        self.mini_lyrics_from = now;
        self.mini_lyrics_at = (!cx.reduce_motion()).then(std::time::Instant::now);
        if self.mini_lyrics {
            self.ensure_read_along(cx);
            self.mini_follow.reset();
        }
        cx.notify();
        let (height, duration) = if self.mini_lyrics {
            (mini_player::EXPANDED_HEIGHT, MINI_EXPAND)
        } else {
            (mini_player::SIZE.1, MINI_COLLAPSE)
        };
        let duration = if cx.reduce_motion() {
            std::time::Duration::ZERO
        } else {
            duration
        };
        (height, duration)
    }
}

impl Follow {
    /// Forgets the followed line and scrolls back to the top, for a new
    /// chapter or a view that just appeared.
    pub(crate) fn reset(&mut self) {
        self.followed = None;
        self.previous = None;
        self.prepended_seen = 0;
        self.glide.set(None);
        self.scrolled_at = None;
        self.measured.set(None);
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    /// The listener scrolled by hand: stay where they went for a while.
    pub(crate) fn hold(&mut self) {
        self.glide.set(None);
        self.scrolled_at = Some(std::time::Instant::now());
    }

    /// Whether the listener is looking around, so the list doesn't follow.
    pub(crate) fn held(&self) -> bool {
        self.scrolled_at.is_some_and(|at| at.elapsed() < HOLD)
    }

    /// Goes back to the spoken line on the next tick, wherever the list is.
    pub(crate) fn recenter(&mut self) {
        self.followed = None;
        self.scrolled_at = None;
    }

    /// Moves to the spoken line. The list glides to put it where `anchor`
    /// says when the line `opens` a sentence or has got too far down;
    /// otherwise it stays still and only the highlight moves on.
    fn follow(
        &mut self,
        current: usize,
        opens: bool,
        prepended: usize,
        anchor: ui::theme::ReadAlongAnchor,
        reduce_motion: bool,
    ) {
        let shifted = prepended > self.prepended_seen;
        if shifted {
            let delta = prepended - self.prepended_seen;
            self.prepended_seen = prepended;
            if let Some(followed) = &mut self.followed {
                *followed += delta;
            }
            if let Some(previous) = &mut self.previous {
                *previous += delta;
            }
            self.glide.set(None);
        }
        // A hand scroll's hold that has run out sends the list back to the
        // spoken line, even while that line is still being read.
        let released = self.scrolled_at.is_some() && !self.held();
        if released {
            self.scrolled_at = None;
        }
        if !shifted && !released && self.followed == Some(current) {
            return;
        }
        let handle = &self.scroll;
        let (Some(item), viewport) = (handle.bounds_for_item(current), handle.bounds()) else {
            return;
        };
        // Child bounds are laid out without the scroll applied, so the offset
        // that puts the line at its anchor doesn't depend on the current one.
        let target = viewport.origin.y - item.origin.y
            + anchor_top(anchor, viewport.size.height, item.size.height);
        let target = target.clamp(-handle.max_offset().y, px(0.));
        // Where the line is, or will be once a glide under way lands.
        let offset = self.glide.get().map_or(handle.offset().y, |glide| glide.to);
        let top = item.origin.y + offset - viewport.origin.y;
        let rests = !opens
            && self.followed.is_some()
            && rests_at(anchor, viewport.size.height, top, item.size.height);
        if !shifted && (self.held() || rests) {
            // Only the highlight moves on.
        } else if reduce_motion || shifted {
            handle.set_offset(point(handle.offset().x, target));
        } else {
            // Start from wherever the list is now, so quick line changes
            // redirect the glide instead of restarting it.
            self.glide.set(Some(Glide {
                from: handle.offset().y,
                to: target,
                started: std::time::Instant::now(),
            }));
        }
        if !shifted {
            self.previous = self.followed;
            // With no line before it (a jump, or just opened) there is
            // nothing to fade from.
            if self.previous.is_some() {
                self.changed_at = std::time::Instant::now();
            }
        }
        self.followed = Some(current);
    }
}

/// How far down the view the top of the spoken line sits for `anchor`.
pub(crate) fn anchor_top(
    anchor: ui::theme::ReadAlongAnchor,
    viewport: gpui_kit::Pixels,
    line: gpui_kit::Pixels,
) -> gpui_kit::Pixels {
    // The lowest a line can start with its foot just above where the list fades
    // out, so a long line grows upward instead of into the fade.
    let lowest = (viewport * 0.78 - line).max(px(0.));
    match anchor {
        ui::theme::ReadAlongAnchor::Top => px(0.),
        ui::theme::ReadAlongAnchor::Middle => lowest.min(viewport * 0.3),
        ui::theme::ReadAlongAnchor::Bottom => lowest,
    }
}

/// Whether a line carrying on a sentence can stay where it is, `top` down the
/// view: anywhere from its anchor to a few lines below it. Near the bottom
/// there is no room below, so every line moves up.
fn rests_at(
    anchor: ui::theme::ReadAlongAnchor,
    viewport: gpui_kit::Pixels,
    top: gpui_kit::Pixels,
    line: gpui_kit::Pixels,
) -> bool {
    let lowest = match anchor {
        ui::theme::ReadAlongAnchor::Top => 0.35,
        ui::theme::ReadAlongAnchor::Middle => 0.62,
        ui::theme::ReadAlongAnchor::Bottom => return false,
    };
    top >= anchor_top(anchor, viewport, line) - px(1.) && top + line <= viewport * lowest
}

/// How long the mini player takes to open into read along.
pub(crate) const MINI_EXPAND: std::time::Duration = std::time::Duration::from_millis(460);
/// Folding back is quicker: the user has already decided.
pub(crate) const MINI_COLLAPSE: std::time::Duration = std::time::Duration::from_millis(320);

/// The sheet curve, cubic-bezier(0.32, 0.72, 0, 1): a steep start that settles
/// slowly. The native window resize uses the same control points.
pub(crate) fn ease_sheet(t: f32) -> f32 {
    cubic_bezier(0.32, 0.72, 0., 1., t)
}

/// CSS-style cubic Bézier easing: solves x(s) = t, returns y(s).
fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let curve = |a: f32, b: f32, s: f32| {
        let inv = 1. - s;
        3. * inv * inv * s * a + 3. * inv * s * s * b + s * s * s
    };
    // Bisection: x(s) is monotonic for control x in [0, 1].
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.;
        if curve(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve(y1, y2, (lo + hi) / 2.)
}

/// How far ahead of the voice a line lights up, in seconds of book time, so
/// it is there as the first word is spoken rather than just after.
pub(crate) fn spoken_lead(active: &ActivePlayer) -> f64 {
    0.15 * f64::from(active.player.rate())
}

/// How long a hand scroll keeps the transcript from following.
const HOLD: std::time::Duration = std::time::Duration::from_secs(4);
/// How long the transcript takes to glide to the next line.
pub(crate) const GLIDE: std::time::Duration = std::time::Duration::from_millis(800);
/// How long the highlight takes to move to the next line.
pub(crate) const HIGHLIGHT_FADE: std::time::Duration = std::time::Duration::from_millis(260);

/// Linear blend between two colours.
pub(crate) fn mix(from: gpui_kit::Hsla, to: gpui_kit::Hsla, t: f32) -> gpui_kit::Hsla {
    let t = t.clamp(0., 1.);
    gpui_kit::Hsla {
        h: from.h + (to.h - from.h) * t,
        s: from.s + (to.s - from.s) * t,
        l: from.l + (to.l - from.l) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

impl Follow {
    /// Advances the scroll glide; true while it still needs frames.
    ///
    /// It moves by whole screen pixels. Text is drawn on whole pixels down the
    /// screen, so anything between has each line round its own way and the
    /// gaps between them shimmer.
    pub(crate) fn step_glide(&self, scale: f32) -> bool {
        let handle = &self.scroll;
        let Some(glide) = self.glide.get() else {
            return false;
        };
        let elapsed = glide.started.elapsed();
        handle.set_offset(point(
            handle.offset().x,
            whole_pixels(glide.at(elapsed), scale),
        ));
        if elapsed >= GLIDE {
            self.glide.set(None);
            false
        } else {
            true
        }
    }
}

fn whole_pixels(offset: gpui_kit::Pixels, scale: f32) -> gpui_kit::Pixels {
    gpui_kit::px((f32::from(offset) * scale).round() / scale)
}

impl Glide {
    /// Where the list is `elapsed` after setting off.
    fn at(&self, elapsed: std::time::Duration) -> gpui_kit::Pixels {
        let eased = ease_sheet(elapsed.as_secs_f32() / GLIDE.as_secs_f32());
        self.from + (self.to - self.from) * eased
    }
}

/// Collects deduplicated whole-chapter bounds (in seconds) across the book,
/// or 10-minute stretches when chapter metadata is absent.
pub(crate) fn book_chapter_bounds(
    chapters: &[audible::models::Chapter],
    outline: &[books::OutlineEntry],
    duration: f64,
) -> Vec<(f64, f64)> {
    if chapters.is_empty() {
        let mut stretches = Vec::new();
        let total = duration.max(1.);
        let mut start = 0.;
        while start < total - 0.5 {
            let end = (start + 600.).min(total);
            stretches.push((start, end));
            start = end;
        }
        return stretches;
    }
    let mut bounds: Vec<(f64, f64)> = Vec::new();
    for (index, ch) in chapters.iter().enumerate() {
        if ch.length_ms == 0 {
            continue;
        }
        let (start_ms, end_ms) = chapter_bounds(chapters, outline, index);
        if end_ms <= start_ms {
            continue;
        }
        let (start, end) = (start_ms as f64 / 1000., end_ms as f64 / 1000.);
        if bounds
            .last()
            .is_some_and(|&(prev_s, _)| (prev_s - start).abs() < 0.5)
        {
            continue;
        }
        bounds.push((start, end));
    }
    bounds
}

/// Orders follow-up chapters to transcribe after the current chapter:
/// - Streamed or normal mode: up to `READ_AHEAD_CHAPTERS` forward chapters.
/// - Whole-book mode on downloaded audio: all forward chapters to the end,
///   then earlier chapters moving backward from the current chapter.
pub(crate) fn smart_chapter_order(
    bounds: &[(f64, f64)],
    current_start: f64,
    whole_book: bool,
    streamed: bool,
) -> Vec<(f64, f64)> {
    if bounds.is_empty() {
        return Vec::new();
    }
    let cur = bounds
        .iter()
        .position(|&(s, _)| (s - current_start).abs() < 0.5)
        .unwrap_or_else(|| {
            bounds
                .iter()
                .rposition(|&(s, _)| s <= current_start + 0.5)
                .unwrap_or(0)
        });
    let forward = bounds[cur + 1..].iter().copied();
    if !whole_book || streamed {
        return forward.take(READ_AHEAD_CHAPTERS).collect();
    }
    let backward = bounds[..cur].iter().rev().copied();
    forward.chain(backward).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_glide_lands_where_it_was_sent_at_any_zoom() {
        for zoom in [1., 1.5, 0.7] {
            ui::scale::set_scale(zoom);
            assert_eq!(
                super::whole_pixels(gpui_kit::px(-1000.), 2.),
                gpui_kit::px(-1000.)
            );
        }
    }

    use super::*;
    use gpui_kit::{InputPreference, KeyContext, Keystroke};

    #[test]
    fn playback_shortcuts_leave_text_input_and_existing_shortcuts_alone() {
        use media::Command::{Skip, Toggle};

        for (key, command) in [
            ("space", Toggle),
            ("left", Skip(-30.)),
            ("right", Skip(30.)),
        ] {
            let mut event = KeystrokeEvent {
                keystroke: Keystroke::parse(key).unwrap(),
                input_preference: InputPreference::KeyBindings,
                action: None,
                context_stack: Vec::new(),
            };
            assert_eq!(shortcut_command(&event, false), Some(command));
            assert_eq!(
                shortcut_command(&event, true),
                (key != "space").then_some(command)
            );

            event
                .context_stack
                .push(KeyContext::parse("Input").unwrap());
            assert_eq!(shortcut_command(&event, false), None);
            event.context_stack.clear();

            event.input_preference = InputPreference::CharacterInput;
            assert_eq!(shortcut_command(&event, false), None);
            event.input_preference = InputPreference::KeyBindings;

            event.action = Some(Box::new(FocusSearch));
            assert_eq!(shortcut_command(&event, false), None);
            event.action = None;

            event.keystroke.modifiers.shift = true;
            assert_eq!(shortcut_command(&event, false), None);
        }
    }

    #[test]
    fn playback_shortcuts_yield_to_focused_controls_sliders_and_menus() {
        use media::Command::{Skip, Toggle};

        let make = |key: &'static str, ctx: &str| KeystrokeEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            input_preference: InputPreference::KeyBindings,
            action: None,
            context_stack: vec![KeyContext::parse(ctx).unwrap()],
        };

        // Focused control owns Space, but does not block Left/Right skips.
        assert_eq!(
            shortcut_command(&make("space", ui::components::CONTROL_CONTEXT), false),
            None
        );
        assert_eq!(
            shortcut_command(&make("left", ui::components::CONTROL_CONTEXT), false),
            Some(Skip(-30.))
        );

        // Focused slider owns Left/Right scrubbing while Space still toggles playback.
        assert_eq!(
            shortcut_command(&make("left", ui::components::SLIDER_CONTEXT), false),
            None
        );
        assert_eq!(
            shortcut_command(&make("right", ui::components::SLIDER_CONTEXT), false),
            None
        );
        assert_eq!(
            shortcut_command(&make("space", ui::components::SLIDER_CONTEXT), false),
            Some(Toggle)
        );

        // Focused horizontal shelf owns Left/Right AND Space (as UiControl).
        let shelf_ctx = format!(
            "{} {}",
            ui::components::CONTROL_CONTEXT,
            ui::components::HORIZONTAL_LIST_CONTEXT
        );
        assert_eq!(shortcut_command(&make("left", &shelf_ctx), false), None);
        assert_eq!(shortcut_command(&make("right", &shelf_ctx), false), None);
        assert_eq!(shortcut_command(&make("space", &shelf_ctx), false), None);

        // Menus and modals suppress Space, Left and Right.
        for ctx in ["BookMenu", "ModalSheet", "PopoverContent"] {
            assert_eq!(shortcut_command(&make("space", ctx), false), None);
            assert_eq!(shortcut_command(&make("left", ctx), false), None);
            assert_eq!(shortcut_command(&make("right", ctx), false), None);
        }
    }

    #[test]
    fn the_spoken_line_sits_where_its_anchor_says() {
        use ui::theme::ReadAlongAnchor;
        let view = px(500.);
        let line = px(60.);
        assert_eq!(anchor_top(ReadAlongAnchor::Top, view, line), px(0.));
        assert_eq!(anchor_top(ReadAlongAnchor::Middle, view, line), px(150.));
        // Large text: a tall line moves up so all of it can be read.
        assert_eq!(anchor_top(ReadAlongAnchor::Middle, view, px(340.)), px(50.));
        // Bottom rests the line's foot at 78%, above the fade.
        assert_eq!(anchor_top(ReadAlongAnchor::Bottom, view, line), px(330.));
        // A line taller than the room above that stays in view from the top.
        assert_eq!(anchor_top(ReadAlongAnchor::Bottom, view, px(450.)), px(0.));
    }

    #[test]
    fn the_list_stays_still_while_a_sentence_carries_on() {
        use ui::theme::ReadAlongAnchor::{Bottom, Middle, Top};
        let view = px(500.);
        let line = px(40.);
        // From the anchor down to a few lines below it.
        assert!(rests_at(Middle, view, px(150.), line));
        assert!(rests_at(Middle, view, px(250.), line));
        assert!(!rests_at(Middle, view, px(290.), line));
        assert!(!rests_at(Middle, view, px(60.), line));
        assert!(rests_at(Top, view, px(0.), line));
        assert!(!rests_at(Top, view, px(150.), line));
        assert!(!rests_at(Bottom, view, px(350.), line));
    }

    #[test]
    fn a_sleep_timer_can_run_for_several_chapters() {
        let chapter = |start: u64, length: u64| audible::models::Chapter {
            title: String::new(),
            start_offset_ms: start,
            length_ms: length,
            chapters: Vec::new(),
        };
        let chapters = [chapter(0, 100), chapter(100, 200), chapter(300, 300)];
        // In the first chapter: three left; two end at 300.
        assert_eq!(chapters_end(&chapters, 50, 1), Some((3, 100)));
        assert_eq!(chapters_end(&chapters, 50, 2), Some((3, 300)));
        // More than are left stops at the end of the last.
        assert_eq!(chapters_end(&chapters, 150, 9), Some((2, 600)));
        assert_eq!(chapters_end(&chapters, 700, 1), None);

        // Nested sections and zero-length part/chapter headings: sleep timer
        // follows the short chapters the player plays, skipping zero-length headings.
        let info: audible::models::ChapterInfo = serde_json::from_value(serde_json::json!({
            "chapters": [
                {"title": "Part I", "start_offset_ms": 0, "length_ms": 0, "chapters": [
                    {"title": "1. Reliable", "start_offset_ms": 0, "length_ms": 400, "chapters": [
                        {"title": "Reliability", "start_offset_ms": 0, "length_ms": 100},
                        {"title": "Hardware Faults", "start_offset_ms": 100, "length_ms": 150},
                        {"title": "Scalability", "start_offset_ms": 250, "length_ms": 150},
                    ]},
                ]},
                {"title": "Part II", "start_offset_ms": 400, "length_ms": 0, "chapters": [
                    {"title": "2. Data Models", "start_offset_ms": 400, "length_ms": 200},
                ]},
            ],
            "runtime_length_ms": 600,
            "runtime_length_sec": 1,
            "is_accurate": true
        }))
        .unwrap();
        let (nested, _) = playable_chapters(&info);
        // Inside "Reliability" (0..100): 4 playable short chapters left;
        // "End of chapter" stops at 100, not 400 (the whole tree chapter).
        assert_eq!(chapters_end(&nested, 50, 1), Some((4, 100)));
        // Two short chapters from "Reliability" ends at "Hardware Faults" (250).
        assert_eq!(chapters_end(&nested, 50, 2), Some((4, 250)));
        // Across the zero-length "Part II" heading into "2. Data Models" (400..600).
        assert_eq!(chapters_end(&nested, 300, 1), Some((2, 400)));
        assert_eq!(chapters_end(&nested, 300, 2), Some((2, 600)));
    }

    #[test]
    fn skips_while_loading_apply_to_the_saved_place() {
        // The library's estimate says 1:00:00; the real saved place is 2:00:00.
        let slot = PlayerSlot::loading(3600., 36_000., 1., 1.);
        slot.skip(-30.);
        slot.skip(-30.);
        assert_eq!(slot.position(), 3540.);
        assert_eq!(slot.start(Some(7200.)), 7140.);
        // A scrub is a real place, and later skips move from it.
        slot.seek(100.);
        slot.skip(30.);
        assert_eq!(slot.start(Some(7200.)), 130.);
        // Never before the start of the book.
        let slot = PlayerSlot::loading(10., 600., 1., 1.);
        slot.skip(-30.);
        assert_eq!(slot.start(Some(5.)), 0.);
    }

    #[test]
    fn a_book_played_to_its_end_starts_over() {
        let hour = Some(3600.);
        assert_eq!(resume_from(3_600_000, hour), 0);
        // The place a book finishes at, a little before its length.
        assert_eq!(resume_from(3_598_500, hour), 0);
        assert_eq!(resume_from(3_590_000, hour), 3_590_000);
        assert_eq!(resume_from(3_600_000, None), 3_600_000);
    }

    #[test]
    fn a_failed_slot_says_so_and_refuses_to_play() {
        let mut slot = PlayerSlot::loading(3600., 7200., 1., 1.);
        assert!(!slot.failed());
        slot.fail("network is down".into());
        // start_player_at and toggle_playback reopen a failed book; before,
        // they called play(), which only repeated the error.
        assert!(slot.failed());
        assert!(slot.play().is_err());
        assert!(!slot.is_ready(), "a failed open never syncs its estimate");
    }

    #[test]
    fn smart_chapter_order_expands_from_playhead_and_respects_streaming() {
        let bounds = vec![(0., 10.), (10., 20.), (20., 30.), (30., 40.), (40., 50.)];
        // Normal / streamed mode caps at READ_AHEAD_CHAPTERS (2) forward.
        assert_eq!(
            smart_chapter_order(&bounds, 20., false, false),
            vec![(30., 40.), (40., 50.)]
        );
        assert_eq!(
            smart_chapter_order(&bounds, 10., true, true),
            vec![(20., 30.), (30., 40.)]
        );
        // Whole-book mode on downloaded audio goes forward to end, then outward backward.
        assert_eq!(
            smart_chapter_order(&bounds, 20., true, false),
            vec![(30., 40.), (40., 50.), (10., 20.), (0., 10.)]
        );
    }

    #[test]
    fn book_chapter_bounds_handles_zero_length_parts_and_short_bumpers() {
        let ch = |title: &str, start_ms: u64, length_ms: u64| audible::models::Chapter {
            title: title.into(),
            start_offset_ms: start_ms,
            length_ms,
            chapters: Vec::new(),
        };
        let chapters = vec![
            ch("Part I", 0, 0),
            ch("Intro bumper", 0, 300),
            ch("Chapter 1", 300, 120_000),
            ch("Part II", 120_300, 0),
            ch("Chapter 2", 120_300, 180_000),
        ];
        let bounds = book_chapter_bounds(&chapters, &[], 300.3);
        assert_eq!(bounds.len(), 2, "{bounds:?}");
        assert!((bounds[0].0 - 0.0).abs() < 0.01);
        assert!((bounds[1].0 - 120.3).abs() < 0.01);
    }
}
