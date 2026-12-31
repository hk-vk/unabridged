//! Main-thread AVPlayer for downloaded audio and streamed books.
//!
//! Every `Player` call happens on the UI thread. AVFoundation publishes item
//! and player state through the main queue, which the app's run loop services,
//! so readiness, buffering and errors show up on the next poll. A streamed
//! source is read on background threads.

/// Bytes of a playable audio file, readable at any offset from any thread.
pub trait StreamRead: Send + Sync + 'static {
    /// Fill `buf` with bytes at `offset`; return how many were written (0 = end of file).
    /// May block on the network for a while; should give up soon after
    /// `closed` turns true (the player that asked is gone). Err = give up
    /// this request.
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    fn read_at(
        &self,
        offset: u64,
        buf: &mut [u8],
        closed: &dyn Fn() -> bool,
    ) -> anyhow::Result<usize>;
}

/// A seek target that cannot run past the end of a known duration.
#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn clamp_seek(seconds: f64, duration: f64) -> f64 {
    let seconds = if seconds.is_finite() {
        seconds.max(0.)
    } else {
        0.
    };
    if duration > 0. {
        seconds.min(duration)
    } else {
        seconds
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::StreamRead;
    use std::os::unix::ffi::OsStrExt;
    use std::{
        ffi::{CStr, CString, c_char, c_void},
        panic::{AssertUnwindSafe, catch_unwind},
        path::Path,
        ptr::NonNull,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
    };

    type ReadFn = extern "C" fn(*const c_void, u64, *mut u8, usize) -> i64;
    type ReleaseFn = extern "C" fn(*const c_void);

    unsafe extern "C" {
        fn ba_prepare_parts(json: *const c_char) -> *mut c_void;
        fn ba_release_parts(handle: *mut c_void);
        fn ba_player_open_parts(handle: *mut c_void) -> *mut c_void;
        fn ba_player_open(path: *const c_char) -> *mut c_void;
        fn ba_player_open_stream(
            ctx: *const c_void,
            read: ReadFn,
            release: ReleaseFn,
            length: u64,
            content_type: *const c_char,
            duration: f64,
        ) -> *mut c_void;
        fn ba_player_close(player: *mut c_void);
        fn ba_player_play(player: *mut c_void) -> bool;
        fn ba_player_pause(player: *mut c_void);
        fn ba_player_position(player: *mut c_void) -> f64;
        fn ba_player_duration(player: *mut c_void) -> f64;
        fn ba_player_seek(player: *mut c_void, time: f64);
        fn ba_player_is_playing(player: *mut c_void) -> bool;
        fn ba_player_is_buffering(player: *mut c_void) -> bool;
        fn ba_player_is_stalled(player: *mut c_void) -> bool;
        fn ba_player_rate(player: *mut c_void) -> f32;
        fn ba_player_set_rate(player: *mut c_void, rate: f32);
        fn ba_player_volume(player: *mut c_void) -> f32;
        fn ba_player_set_volume(player: *mut c_void, volume: f32);
        fn ba_player_error(player: *mut c_void) -> *mut c_char;
        fn free(ptr: *mut c_void);
    }

    /// What the Objective-C side holds for a stream: the reader and its last failure.
    struct StreamContext {
        source: Arc<dyn StreamRead>,
        error: Mutex<Option<String>>,
        /// The player closed: reads still waiting on the network stop.
        closed: AtomicBool,
    }

    impl StreamContext {
        fn fail(&self, message: String) {
            *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
        }
        fn last_error(&self) -> Option<String> {
            self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
    }

    /// Called on background queues while a loading request is served.
    extern "C" fn read_stream(ctx: *const c_void, offset: u64, buf: *mut u8, len: usize) -> i64 {
        // SAFETY: ctx is the `Arc<StreamContext>` given to `ba_player_open_stream`, which
        // stays alive until `release_stream`; buf points at `len` writable bytes.
        let ctx = unsafe { &*ctx.cast::<StreamContext>() };
        let buf = unsafe { std::slice::from_raw_parts_mut(buf, len) };
        let closed = || ctx.closed.load(Ordering::Relaxed);
        match catch_unwind(AssertUnwindSafe(|| {
            ctx.source.read_at(offset, buf, &closed)
        })) {
            Ok(Ok(n)) => i64::try_from(n.min(len)).unwrap_or(i64::MAX),
            Ok(Err(error)) => {
                ctx.fail(format!("{error:#}"));
                -1
            }
            Err(_) => {
                ctx.fail("The audio stream stopped unexpectedly".to_owned());
                -1
            }
        }
    }

    /// Called once, after the player is closed and the last read has returned.
    extern "C" fn release_stream(ctx: *const c_void) {
        // SAFETY: balances the `Arc::into_raw` in `open_stream`.
        drop(unsafe { Arc::from_raw(ctx.cast::<StreamContext>()) });
    }

    pub struct Composition(NonNull<c_void>);

    // SAFETY: preparation returns an immutable AVComposition with one retained
    // reference. Only its owner can hand it off to the player.
    unsafe impl Send for Composition {}

    impl Composition {
        pub fn prepare(parts: &[crate::local::AudioPart]) -> anyhow::Result<Self> {
            let json = CString::new(serde_json::to_vec(parts)?)?;
            // SAFETY: the JSON string lives through this synchronous call.
            NonNull::new(unsafe { ba_prepare_parts(json.as_ptr()) })
                .map(Self)
                .ok_or_else(|| anyhow::anyhow!("Couldn’t open all the audiobook chapters"))
        }

        pub fn open(self) -> anyhow::Result<Player> {
            // SAFETY: self owns the composition and BAPlayer retains it.
            let handle = NonNull::new(unsafe { ba_player_open_parts(self.0.as_ptr()) })
                .ok_or_else(|| anyhow::anyhow!("Couldn’t open this audiobook"))?;
            Ok(Player {
                handle,
                stream: None,
            })
        }
    }

    impl Drop for Composition {
        fn drop(&mut self) {
            // SAFETY: release the single reference returned by ba_prepare_parts.
            unsafe { ba_release_parts(self.0.as_ptr()) };
        }
    }

    pub struct Player {
        handle: NonNull<c_void>,
        stream: Option<Arc<StreamContext>>,
    }

    impl Player {
        pub fn open(path: &Path) -> anyhow::Result<Self> {
            let path = CString::new(path.as_os_str().as_bytes())?;
            // The returned object is retained until Drop; all calls occur on the UI thread.
            let ptr = unsafe { ba_player_open(path.as_ptr()) };
            let handle = NonNull::new(ptr)
                .ok_or_else(|| anyhow::anyhow!("macOS could not open this audio file"))?;
            Ok(Self {
                handle,
                stream: None,
            })
        }

        /// A stream of `length` bytes with UTI `content_type` (e.g. "com.apple.m4a-audio",
        /// "public.mp3") and a known duration in seconds if the caller knows it (else 0.0 / None).
        pub fn open_stream(
            source: Arc<dyn StreamRead>,
            length: u64,
            content_type: &str,
            duration: Option<f64>,
        ) -> anyhow::Result<Self> {
            anyhow::ensure!(length > 0, "The audio stream is empty");
            let content_type = CString::new(content_type)?;
            let stream = Arc::new(StreamContext {
                source,
                error: Mutex::new(None),
                closed: AtomicBool::new(false),
            });
            let ctx = Arc::into_raw(stream.clone()).cast::<c_void>();
            // The Objective-C side owns ctx from here and calls release_stream exactly once.
            let ptr = unsafe {
                ba_player_open_stream(
                    ctx,
                    read_stream,
                    release_stream,
                    length,
                    content_type.as_ptr(),
                    duration.unwrap_or(0.),
                )
            };
            let handle = NonNull::new(ptr)
                .ok_or_else(|| anyhow::anyhow!("macOS could not open this audio stream"))?;
            Ok(Self {
                handle,
                stream: Some(stream),
            })
        }

        /// Starts at the chosen rate. Fails if the item has already failed.
        pub fn play(&self) -> anyhow::Result<()> {
            if unsafe { ba_player_play(self.ptr()) } {
                return Ok(());
            }
            Err(anyhow::anyhow!(self.error().unwrap_or_else(|| {
                "macOS could not start audio playback".to_owned()
            })))
        }
        pub fn pause(&self) {
            unsafe { ba_player_pause(self.ptr()) }
        }
        /// Current time, or the target of a seek still in flight.
        pub fn position(&self) -> f64 {
            unsafe { ba_player_position(self.ptr()) }
        }
        /// Seconds, or 0 while a stream without a known duration is still loading.
        pub fn duration(&self) -> f64 {
            unsafe { ba_player_duration(self.ptr()) }
        }
        pub fn seek(&self, seconds: f64) {
            let seconds = super::clamp_seek(seconds, self.duration());
            unsafe { ba_player_seek(self.ptr(), seconds) }
        }
        /// Playback is wanted: playing, or waiting for data.
        pub fn is_playing(&self) -> bool {
            unsafe { ba_player_is_playing(self.ptr()) }
        }
        /// Playback wanted but waiting for data (AVPlayer timeControlStatus == waitingToPlayAtSpecifiedRate).
        pub fn is_buffering(&self) -> bool {
            unsafe { ba_player_is_buffering(self.ptr()) }
        }
        /// The item or player failed (network/decoding); a short human message.
        ///
        /// A stream also reports its last read error while it waits for data
        /// that keeps failing to load; that clears once a read succeeds again.
        pub fn error(&self) -> Option<String> {
            let stream_error = || self.stream.as_ref().and_then(|stream| stream.last_error());
            let ptr = unsafe { ba_player_error(self.ptr()) };
            if ptr.is_null() {
                if !unsafe { ba_player_is_stalled(self.ptr()) } {
                    return None;
                }
                return Some(
                    stream_error().unwrap_or_else(|| "The audio stream stopped loading".to_owned()),
                );
            }
            // SAFETY: a NUL-terminated string from strdup, freed right after copying.
            let message = unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned();
            unsafe { free(ptr.cast()) };
            Some(stream_error().unwrap_or(message))
        }
        /// The chosen rate, also while paused.
        pub fn rate(&self) -> f32 {
            unsafe { ba_player_rate(self.ptr()) }
        }
        /// Takes effect now when playing; a paused player stays paused.
        pub fn set_rate(&self, rate: f32) {
            unsafe { ba_player_set_rate(self.ptr(), rate.clamp(0.5, 2.0)) }
        }
        pub fn volume(&self) -> f32 {
            unsafe { ba_player_volume(self.ptr()) }
        }
        pub fn set_volume(&self, volume: f32) {
            unsafe { ba_player_set_volume(self.ptr(), volume.clamp(0.0, 1.0)) }
        }
        fn ptr(&self) -> *mut c_void {
            self.handle.as_ptr()
        }
    }
    impl Drop for Player {
        fn drop(&mut self) {
            // Reads still in flight keep the stream context alive until they
            // return, which they now do promptly.
            if let Some(stream) = &self.stream {
                stream.closed.store(true, Ordering::Relaxed);
            }
            unsafe { ba_player_close(self.ptr()) }
        }
    }
}
#[cfg(target_os = "macos")]
pub use platform::Composition;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub use platform::Player;

/// A book split into several files, ready to play as one.
#[cfg(any(target_os = "windows", target_os = "linux"))]
pub struct Composition(Box<crate::local::pcm::Pcm>);

#[cfg(any(target_os = "windows", target_os = "linux"))]
impl Composition {
    pub fn prepare(parts: &[crate::local::AudioPart]) -> anyhow::Result<Self> {
        Ok(Self(Box::new(crate::local::pcm::Pcm::open(parts)?)))
    }

    pub fn open(self) -> anyhow::Result<Player> {
        Player::open_pcm(*self.0)
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::{
        path::Path,
        sync::mpsc,
        time::{Duration, Instant},
    };
    use windows::{
        Foundation::{IReference, PropertyValue, TimeSpan, TypedEventHandler},
        Media::{
            Core::{
                AudioStreamDescriptor, MediaSource, MediaStreamSample, MediaStreamSource,
                MediaStreamSourceErrorStatus, MediaStreamSourceSampleRequestedEventArgs,
                MediaStreamSourceStartingEventArgs,
            },
            MediaProperties::AudioEncodingProperties,
            Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerFailedEventArgs},
        },
        Storage::{
            StorageFile,
            Streams::{
                Buffer, IBuffer, IInputStream, IInputStream_Impl, IOutputStream,
                IOutputStream_Impl, IRandomAccessStream, IRandomAccessStream_Impl,
                InputStreamOptions,
            },
        },
        Win32::{
            Foundation::RPC_E_CHANGED_MODE,
            System::WinRT::{
                IBufferByteAccess, RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED, RO_INIT_TYPE,
                RoInitialize, RoUninitialize,
            },
        },
        core::{HSTRING, Interface, implement},
    };

    struct Apartment(bool);
    impl Apartment {
        fn new(mode: RO_INIT_TYPE) -> windows::core::Result<Self> {
            match unsafe { RoInitialize(mode) } {
                Ok(()) => Ok(Self(true)),
                Err(error) if error.code() == RPC_E_CHANGED_MODE => Ok(Self(false)),
                Err(error) => Err(error),
            }
        }
    }
    impl Drop for Apartment {
        fn drop(&mut self) {
            if self.0 {
                unsafe { RoUninitialize() };
            }
        }
    }
    thread_local! {
        static APARTMENT: windows::core::Result<Apartment> = Apartment::new(RO_INIT_SINGLETHREADED);
    }
    pub struct Player {
        media: MediaPlayer,
        /// When Play was pressed, until Windows says it's playing: for a
        /// moment in between it still says it's paused.
        starting: std::cell::Cell<Option<Instant>>,
        _this_thread: std::marker::PhantomData<std::rc::Rc<()>>,
    }

    /// How long Windows gets to start playing before it counts as stopped.
    const START_PATIENCE: Duration = Duration::from_secs(5);

    /// Whether playback is still wanted in this state, and since when it has
    /// been starting, if it still is. Starting can go through buffering and
    /// back to paused, so only sound playing ends it.
    fn still_playing(
        state: MediaPlaybackState,
        starting: Option<Instant>,
        now: Instant,
    ) -> (bool, Option<Instant>) {
        match state {
            MediaPlaybackState::Playing => (true, None),
            MediaPlaybackState::Buffering | MediaPlaybackState::Opening => {
                (true, starting.map(|_| now))
            }
            _ => {
                let starting = starting.filter(|since| now.duration_since(*since) < START_PATIENCE);
                (starting.is_some(), starting)
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Each state a player goes through, seconds after Play was pressed,
        /// and whether the app sees it as playing.
        fn seen(states: &[(f64, MediaPlaybackState)]) -> Vec<bool> {
            let pressed = Instant::now();
            let mut starting = Some(pressed);
            states
                .iter()
                .map(|(at, state)| {
                    let now = pressed + Duration::from_secs_f64(*at);
                    let (playing, next) = still_playing(*state, starting, now);
                    starting = next;
                    playing
                })
                .collect()
        }

        #[test]
        fn a_pause_while_starting_is_not_the_end() {
            // What Windows reported for the first book played.
            let start = [
                (0., MediaPlaybackState::Paused),
                (0.002, MediaPlaybackState::Buffering),
                (0.004, MediaPlaybackState::Paused),
                (0.172, MediaPlaybackState::Playing),
                (43., MediaPlaybackState::Paused),
            ];
            assert_eq!(seen(&start), [true, true, true, true, false]);
        }

        #[test]
        fn a_slow_start_is_not_the_end() {
            let start = [
                (1., MediaPlaybackState::Buffering),
                (9., MediaPlaybackState::Buffering),
                (9.1, MediaPlaybackState::Paused),
                (9.3, MediaPlaybackState::Playing),
            ];
            assert_eq!(seen(&start), [true; 4]);
        }

        #[test]
        fn a_book_that_never_starts_counts_as_stopped() {
            let start = [
                (1., MediaPlaybackState::Paused),
                (6., MediaPlaybackState::Paused),
            ];
            assert_eq!(seen(&start), [true, false]);
        }
    }

    impl Player {
        pub fn open(path: &Path) -> anyhow::Result<Self> {
            APARTMENT.with(|apartment| apartment.as_ref().map(|_| ()).map_err(Clone::clone))?;
            let path = dunce::canonicalize(path)?;
            // Create the agile player without a UI dispatcher so opening cannot re-enter GPUI.
            let player = std::thread::spawn(move || Self::open_media(&path))
                .join()
                .map_err(|_| anyhow::anyhow!("Audio opening thread panicked"))??;
            Ok(Self::new(player))
        }

        fn open_media(path: &Path) -> anyhow::Result<MediaPlayer> {
            let _apartment = Apartment::new(RO_INIT_MULTITHREADED)?;
            let file =
                StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
            let source = MediaSource::CreateFromStorageFile(&file)?;
            Self::finish_opening(&source, "Could not open this audio file")
        }

        fn finish_opening(
            source: &MediaSource,
            failure: &'static str,
        ) -> anyhow::Result<MediaPlayer> {
            let player = MediaPlayer::new()?;
            player.SetAutoPlay(false)?;
            // The app drives the media flyout itself (crate::media), so its
            // buttons go through the same path as the app's own.
            player.CommandManager()?.SetIsEnabled(false)?;
            let (sender, receiver) = mpsc::sync_channel(1);
            let opened_sender = sender.clone();
            let opened = player.MediaOpened(&TypedEventHandler::new(move |_, _| {
                let _ = opened_sender.try_send(Ok(()));
                Ok(())
            }))?;
            let failed = player.MediaFailed(&TypedEventHandler::<
                MediaPlayer,
                MediaPlayerFailedEventArgs,
            >::new(move |_, args| {
                let error = args.as_ref().map_or_else(
                    || anyhow::anyhow!(failure),
                    |args| {
                        let code = args
                            .ExtendedErrorCode()
                            .unwrap_or(windows::core::HRESULT(0x80004005u32 as i32));
                        anyhow::Error::new(windows::core::Error::from_hresult(code)).context(
                            format!("{}: {}", failure, args.ErrorMessage().unwrap_or_default()),
                        )
                    },
                );
                let _ = sender.try_send(Err(error));
                Ok(())
            }))?;
            let result = (|| -> anyhow::Result<()> {
                player.SetSource(source)?;
                receiver.recv_timeout(Duration::from_secs(10))?
            })();
            let _ = player.RemoveMediaOpened(opened);
            let _ = player.RemoveMediaFailed(failed);
            if let Err(error) = result {
                let _ = player.Close();
                return Err(error);
            }
            Ok(player)
        }
        fn new(media: MediaPlayer) -> Self {
            Self {
                media,
                starting: std::cell::Cell::new(None),
                _this_thread: std::marker::PhantomData,
            }
        }
        pub fn play(&self) -> anyhow::Result<()> {
            self.media.Play()?;
            self.starting.set(Some(Instant::now()));
            Ok(())
        }
        pub fn pause(&self) {
            self.starting.set(None);
            let _ = self.media.Pause();
        }
        pub fn position(&self) -> f64 {
            self.media
                .PlaybackSession()
                .and_then(|s| s.Position())
                .map_or(0., |t| t.Duration as f64 / 10_000_000.)
        }
        pub fn duration(&self) -> f64 {
            self.media
                .PlaybackSession()
                .and_then(|s| s.NaturalDuration())
                .map_or(0., |t| t.Duration as f64 / 10_000_000.)
        }
        pub fn seek(&self, seconds: f64) {
            if let Ok(session) = self.media.PlaybackSession() {
                let _ = session.SetPosition(TimeSpan {
                    Duration: (seconds.clamp(0., self.duration()) * 10_000_000.) as i64,
                });
            }
        }
        /// Playback is wanted: playing, or waiting for data (as on macOS and
        /// Linux). A stream that buffers mid-book hasn't stopped.
        pub fn is_playing(&self) -> bool {
            let state = self
                .media
                .PlaybackSession()
                .and_then(|s| s.PlaybackState())
                .unwrap_or(MediaPlaybackState::None);
            let (playing, starting) = still_playing(state, self.starting.get(), Instant::now());
            self.starting.set(starting);
            playing
        }
        pub fn open_stream(
            source: std::sync::Arc<dyn super::StreamRead>,
            length: u64,
            content_type: &str,
            _duration: Option<f64>,
        ) -> anyhow::Result<Self> {
            if length == 0 {
                anyhow::bail!("Cannot play an empty stream");
            }
            APARTMENT.with(|apartment| apartment.as_ref().map(|_| ()).map_err(Clone::clone))?;
            let content_type = content_type.to_string();
            let player =
                std::thread::spawn(move || Self::open_media_stream(source, length, &content_type))
                    .join()
                    .map_err(|_| anyhow::anyhow!("Audio opening thread panicked"))??;
            Ok(Self::new(player))
        }

        fn open_media_stream(
            source: std::sync::Arc<dyn super::StreamRead>,
            length: u64,
            content_type: &str,
        ) -> anyhow::Result<MediaPlayer> {
            let _apartment = Apartment::new(RO_INIT_MULTITHREADED)?;
            let stream: IRandomAccessStream = StreamingRead::new(source, length).into();
            let mime = match content_type {
                "com.apple.m4a-audio" | "public.m4a-audio" | "public.m4b-audio" => "audio/mp4",
                "public.mp3" => "audio/mpeg",
                "org.xiph.flac" => "audio/flac",
                "com.microsoft.waveform-audio" => "audio/wav",
                "org.xiph.ogg-vorbis" => "audio/ogg",
                s if s.contains('/') => s,
                _ => "audio/mp4",
            };
            let source = MediaSource::CreateFromStream(&stream, &HSTRING::from(mime))?;
            Self::finish_opening(&source, "Could not open this audio stream")
        }

        /// Plays samples the app decodes itself: a book split into several
        /// files, or one in a format Windows can't play.
        pub fn open_pcm(pcm: crate::local::pcm::Pcm) -> anyhow::Result<Self> {
            APARTMENT.with(|apartment| apartment.as_ref().map(|_| ()).map_err(Clone::clone))?;
            let player = std::thread::spawn(move || Self::open_media_pcm(pcm))
                .join()
                .map_err(|_| anyhow::anyhow!("Audio opening thread panicked"))??;
            Ok(Self::new(player))
        }

        fn open_media_pcm(pcm: crate::local::pcm::Pcm) -> anyhow::Result<MediaPlayer> {
            let _apartment = Apartment::new(RO_INIT_MULTITHREADED)?;
            let format =
                AudioEncodingProperties::CreatePcm(pcm.rate(), u32::from(pcm.channels()), 16)?;
            let source =
                MediaStreamSource::CreateFromDescriptor(&AudioStreamDescriptor::Create(&format)?)?;
            source.SetDuration(span(pcm.duration()))?;
            source.SetCanSeek(true)?;
            // Windows holds back three seconds of sound by default.
            source.SetBufferTime(span(0.5))?;
            // It plays at normal speed whatever the player asks for otherwise.
            source.SetMaxSupportedPlaybackRate(
                &PropertyValue::CreateDouble(2.)?.cast::<IReference<f64>>()?,
            )?;
            let pcm = std::sync::Arc::new(std::sync::Mutex::new(pcm));
            source.Starting(&TypedEventHandler::<
                MediaStreamSource,
                MediaStreamSourceStartingEventArgs,
            >::new({
                let pcm = pcm.clone();
                move |_, args| {
                    let request = args.ok()?.Request()?;
                    let mut pcm = pcm.lock().unwrap_or_else(|e| e.into_inner());
                    // No start position means carry on from here.
                    if let Ok(position) = request.StartPosition() {
                        pcm.seek(position.Value()?.Duration as f64 / 10_000_000.);
                    }
                    request.SetActualStartPosition(span(pcm.position()))
                }
            }))?;
            source.SampleRequested(&TypedEventHandler::<
                MediaStreamSource,
                MediaStreamSourceSampleRequestedEventArgs,
            >::new(move |source, args| {
                let request = args.ok()?.Request()?;
                let mut pcm = pcm.lock().unwrap_or_else(|e| e.into_inner());
                let start = pcm.position();
                let frames = pcm.rate() as usize / 10;
                match pcm.read(frames) {
                    Ok(samples) if samples.is_empty() => {
                        request.SetSample(None::<&MediaStreamSample>)
                    }
                    Ok(samples) => {
                        let sample =
                            MediaStreamSample::CreateFromBuffer(&bytes(&samples)?, span(start))?;
                        sample.SetDuration(span(pcm.position() - start))?;
                        request.SetSample(&sample)
                    }
                    Err(_) => source
                        .ok()?
                        .NotifyError(MediaStreamSourceErrorStatus::DecodeError),
                }
            }))?;
            let source = MediaSource::CreateFromMediaStreamSource(&source)?;
            Self::finish_opening(&source, "Could not open this audiobook")
        }
        pub fn is_buffering(&self) -> bool {
            self.media
                .PlaybackSession()
                .and_then(|s| s.PlaybackState())
                .is_ok_and(|s| s == MediaPlaybackState::Buffering)
        }
        pub fn error(&self) -> Option<String> {
            None
        }
        pub fn rate(&self) -> f32 {
            self.media
                .PlaybackSession()
                .and_then(|s| s.PlaybackRate())
                .unwrap_or(1.) as f32
        }
        pub fn set_rate(&self, rate: f32) {
            if let Ok(session) = self.media.PlaybackSession() {
                let _ = session.SetPlaybackRate(rate.clamp(0.5, 2.0) as f64);
            }
        }
        pub fn volume(&self) -> f32 {
            self.media.Volume().unwrap_or(0.) as f32
        }
        pub fn set_volume(&self, volume: f32) {
            let _ = self.media.SetVolume(volume.clamp(0., 1.) as f64);
        }
        /// This player's entry in the media flyout.
        pub fn system_controls(&self) -> Option<::windows::Media::SystemMediaTransportControls> {
            self.media.SystemMediaTransportControls().ok()
        }
    }

    fn span(seconds: f64) -> TimeSpan {
        TimeSpan {
            Duration: (seconds * 10_000_000.).round() as i64,
        }
    }

    /// 16-bit samples as a WinRT buffer.
    fn bytes(samples: &[i16]) -> windows::core::Result<Buffer> {
        let length = std::mem::size_of_val(samples);
        let buffer = Buffer::Create(length as u32)?;
        let access: IBufferByteAccess = buffer.cast()?;
        // SAFETY: the buffer was just made with room for `length` bytes, and
        // nothing else has it yet. Windows is little-endian, as PCM is.
        unsafe {
            std::ptr::copy_nonoverlapping(samples.as_ptr().cast::<u8>(), access.Buffer()?, length);
        }
        buffer.SetLength(length as u32)?;
        Ok(buffer)
    }

    /// Audible's byte stream as a WinRT random access stream. Media Foundation
    /// pulls through `ReadAsync`; reads may block on the network like any
    /// streaming source. The stream is read-only; writes are refused.
    struct StreamingReadState {
        source: std::sync::Arc<dyn super::StreamRead>,
        length: u64,
        closed: std::sync::atomic::AtomicBool,
    }

    #[implement(
        IRandomAccessStream,
        IInputStream,
        IOutputStream,
        windows::Foundation::IClosable
    )]
    struct StreamingRead(
        std::sync::Arc<StreamingReadState>,
        std::sync::atomic::AtomicU64,
    );

    impl StreamingRead {
        fn new(source: std::sync::Arc<dyn super::StreamRead>, length: u64) -> Self {
            Self(
                std::sync::Arc::new(StreamingReadState {
                    source,
                    length,
                    closed: false.into(),
                }),
                std::sync::atomic::AtomicU64::new(0),
            )
        }
        fn clone_at(&self, position: u64) -> Self {
            Self(self.0.clone(), std::sync::atomic::AtomicU64::new(position))
        }
    }

    fn not_writable<T>() -> windows::core::Result<T> {
        Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            0x80004001u32 as i32,
        )))
    }

    impl windows::Foundation::IClosable_Impl for StreamingRead_Impl {
        fn Close(&self) -> windows::core::Result<()> {
            self.0
                .closed
                .store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    impl IInputStream_Impl for StreamingRead_Impl {
        fn ReadAsync(
            &self,
            buffer: windows::core::Ref<'_, IBuffer>,
            count: u32,
            _options: InputStreamOptions,
        ) -> windows::core::Result<windows_future::IAsyncOperationWithProgress<IBuffer, u32>>
        {
            use std::sync::atomic::Ordering::SeqCst;
            let result = (|| -> windows::core::Result<IBuffer> {
                let buffer = buffer.ok()?;
                let access: IBufferByteAccess = buffer.cast()?;
                let want = count.min(buffer.Capacity()?) as usize;
                let ptr = unsafe { access.Buffer()? };
                if ptr.is_null() || want == 0 {
                    buffer.SetLength(0)?;
                    return Ok(buffer.clone());
                }
                let position = self.1.load(SeqCst);
                let slice = unsafe { std::slice::from_raw_parts_mut(ptr, want) };
                let source = self.0.source.clone();
                let state = self.0.clone();
                let read = source.read_at(position, slice, &|| state.closed.load(SeqCst));
                match read {
                    Ok(n) => {
                        self.1.fetch_add(n as u64, SeqCst);
                        buffer.SetLength(n as u32)?;
                        Ok(buffer.clone())
                    }
                    Err(_) => Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                        0x80004005u32 as i32,
                    ))),
                }
            })();
            Ok(windows_future::IAsyncOperationWithProgress::ready(result))
        }
    }

    impl IOutputStream_Impl for StreamingRead_Impl {
        fn WriteAsync(
            &self,
            _buffer: windows::core::Ref<'_, IBuffer>,
        ) -> windows::core::Result<windows_future::IAsyncOperationWithProgress<u32, u32>> {
            not_writable()
        }
        fn FlushAsync(&self) -> windows::core::Result<windows_future::IAsyncOperation<bool>> {
            not_writable()
        }
    }

    impl IRandomAccessStream_Impl for StreamingRead_Impl {
        fn Size(&self) -> windows::core::Result<u64> {
            Ok(self.0.length)
        }
        fn SetSize(&self, _value: u64) -> windows::core::Result<()> {
            not_writable()
        }
        fn GetInputStreamAt(&self, position: u64) -> windows::core::Result<IInputStream> {
            Ok(self.clone_at(position).into())
        }
        fn GetOutputStreamAt(&self, _position: u64) -> windows::core::Result<IOutputStream> {
            not_writable()
        }
        fn Position(&self) -> windows::core::Result<u64> {
            Ok(self.1.load(std::sync::atomic::Ordering::SeqCst))
        }
        fn Seek(&self, position: u64) -> windows::core::Result<()> {
            self.1.store(position, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        fn CloneStream(&self) -> windows::core::Result<IRandomAccessStream> {
            Ok(self
                .clone_at(self.1.load(std::sync::atomic::Ordering::SeqCst))
                .into())
        }
        fn CanRead(&self) -> windows::core::Result<bool> {
            Ok(true)
        }
        fn CanWrite(&self) -> windows::core::Result<bool> {
            Ok(false)
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            let _ = self.media.Close();
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::{StreamRead, clamp_seek};
    use gstreamer as gst;
    use gstreamer::prelude::*;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::thread;

    fn init() -> anyhow::Result<()> {
        static RESULT: OnceLock<Result<(), String>> = OnceLock::new();
        RESULT
            .get_or_init(|| {
                gst::init().map_err(|error| format!("Could not start GStreamer: {error}"))
            })
            .as_ref()
            .map_err(|error| anyhow::anyhow!(error.clone()))?;
        Ok(())
    }

    /// What a rate or position change needs; applied once the pipeline can
    /// take a seek (it cannot while still prerolling toward PAUSED).
    #[derive(Clone, Copy, PartialEq)]
    struct PendingSeek {
        rate: f64,
        position: f64,
    }

    struct Shared {
        /// The listener wants sound: playing, or waiting for data.
        want_playing: AtomicBool,
        /// A buffering message below 100% arrived and playback has not caught up.
        buffering: AtomicBool,
        /// The pipeline prerolled at least once; a stream that never did is
        /// failed rather than buffering.
        ready: AtomicBool,
        error: Mutex<Option<String>>,
        rate: Mutex<f64>,
        /// The last seek asked for, until the pipeline has settled at it.
        seek_target: Mutex<Option<f64>>,
        pending: Mutex<Option<PendingSeek>>,
        /// Held while a pending seek is applied, so it is applied once.
        seeking: Mutex<()>,
        /// The caller knows the book's length better than a stream's
        /// container metadata does; when given, it wins.
        duration: Mutex<Option<f64>>,
    }

    impl Shared {
        fn fail(&self, message: String) {
            *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
        }
        fn last_error(&self) -> Option<String> {
            self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
    }

    /// One stream's shared state: the byte source the element reads and the
    /// failure it reports. `reading_since` is set for the length of one
    /// read, so a slow network answers whether the stream is starving.
    struct StreamState {
        source: Arc<dyn StreamRead>,
        length: u64,
        error: Mutex<Option<String>>,
        closed: AtomicBool,
        reading_since: Mutex<Option<std::time::Instant>>,
        /// The pipeline prerolled; failures after this are stalls, before
        /// it they decide whether the book can open at all.
        ready: AtomicBool,
    }

    impl StreamState {
        fn fail(&self, message: String) {
            *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
        }
        fn last_error(&self) -> Option<String> {
            self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
        /// Reads that return quickly are cache or disk; one that is still
        /// waiting after a moment is the network the listener is hearing.
        fn starved(&self) -> bool {
            self.reading_since
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some_and(|since| since.elapsed() > std::time::Duration::from_millis(150))
        }
    }

    /// Streams handed to the audiblestream scheme, by the id in the uri.
    /// The element looks its stream up when the uri is set on it.
    static STREAMS: std::sync::LazyLock<Mutex<std::collections::HashMap<u64, Arc<StreamState>>>> =
        std::sync::LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));
    static STREAM_IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    mod audible_src {
        use super::{Arc, Mutex, STREAMS, StreamRead, StreamState};
        use gst::subclass::prelude::*;
        use gst_base::subclass::base_src::CreateSuccess;
        use gst_base::subclass::prelude::*;
        use gstreamer as gst;
        use gstreamer::glib;
        use gstreamer_base as gst_base;
        use gstreamer_base::prelude::BaseSrcExt;
        use std::sync::atomic::{AtomicBool, Ordering};

        /// A seekable byte source over the app's stream reads. Downstream
        /// elements pull one buffer at a time through create(), so a seek
        /// can only ever land between two reads — there is no queue to
        /// hold stale bytes the way appsrc's does.
        #[derive(Default)]
        pub struct AudibleSrc {
            state: Mutex<SrcState>,
            unlock: AtomicBool,
        }

        #[derive(Default)]
        struct SrcState {
            stream: Option<Arc<StreamState>>,
            position: u64,
            uri: Option<String>,
        }

        #[glib::object_subclass]
        impl ObjectSubclass for AudibleSrc {
            const NAME: &'static str = "AudibleSrc";
            type Type = AudibleSrcObject;
            type ParentType = gst_base::BaseSrc;
            type Interfaces = (gst::URIHandler,);
        }

        impl ObjectImpl for AudibleSrc {
            fn constructed(&self) {
                self.parent_constructed();
                // Pull mode — the demuxer reading exact byte ranges — only
                // exists for a seekable source whose format is bytes.
                self.obj().set_format(gst::Format::Bytes);
                self.obj().set_blocksize(65536);
            }
        }

        impl GstObjectImpl for AudibleSrc {}

        impl ElementImpl for AudibleSrc {
            fn metadata() -> Option<&'static gst::subclass::ElementMetadata> {
                static METADATA: std::sync::LazyLock<gst::subclass::ElementMetadata> =
                    std::sync::LazyLock::new(|| {
                        gst::subclass::ElementMetadata::new(
                            "Audible stream source",
                            "Source/Network",
                            "Reads a seekable Audible stream",
                            "Unabridged",
                        )
                    });
                Some(&METADATA)
            }

            fn pad_templates() -> &'static [gst::PadTemplate] {
                static TEMPLATES: std::sync::LazyLock<Vec<gst::PadTemplate>> =
                    std::sync::LazyLock::new(|| {
                        vec![
                            gst::PadTemplate::new(
                                "src",
                                gst::PadDirection::Src,
                                gst::PadPresence::Always,
                                &gst::Caps::new_any(),
                            )
                            .unwrap(),
                        ]
                    });
                TEMPLATES.as_ref()
            }
        }

        impl BaseSrcImpl for AudibleSrc {
            fn is_seekable(&self) -> bool {
                true
            }

            fn size(&self) -> Option<u64> {
                self.state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .stream
                    .as_ref()
                    .map(|stream| stream.length)
            }

            fn do_seek(&self, segment: &mut gst::Segment) -> bool {
                let Some(segment) = segment.downcast_mut::<gst::format::Bytes>() else {
                    return false;
                };
                let Some(start) = segment.start() else {
                    return false;
                };

                self.state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .position = *start;
                true
            }

            fn unlock(&self) -> Result<(), gst::ErrorMessage> {
                self.unlock.store(true, Ordering::Relaxed);
                Ok(())
            }

            fn unlock_stop(&self) -> Result<(), gst::ErrorMessage> {
                self.unlock.store(false, Ordering::Relaxed);
                Ok(())
            }

            /// Downstream asks for exact byte ranges; the answer is the
            /// read and nothing else, so a seek can never interleave with
            /// stale bytes.
            fn create(
                &self,
                offset: u64,
                _buffer: Option<&mut gst::BufferRef>,
                length: u32,
            ) -> Result<CreateSuccess, gst::FlowError> {
                let stream = {
                    let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    let Some(stream) = stream_or_none(&state) else {
                        return Err(gst::FlowError::Error);
                    };
                    stream
                };
                if stream.closed.load(Ordering::Relaxed) {
                    return Err(gst::FlowError::Flushing);
                }
                if offset >= stream.length {
                    return Err(gst::FlowError::Eos);
                }
                let size = (stream.length - offset).min(u64::from(length)) as usize;
                let mut buf = vec![0u8; size];
                *stream
                    .reading_since
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
                let closed =
                    || stream.closed.load(Ordering::Relaxed) || self.unlock.load(Ordering::Relaxed);
                let result = stream.source.read_at(offset, &mut buf, &closed);
                *stream
                    .reading_since
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                match result {
                    Ok(0) => Err(gst::FlowError::Eos),
                    Ok(n) => {
                        // The demuxer tracks file positions through buffer
                        // offsets; without them every read looks like the
                        // same unknown place.
                        let mut buffer = gst::Buffer::from_slice(buf[..n].to_vec());
                        {
                            let buffer = buffer.get_mut().unwrap();
                            buffer.set_offset(offset);
                            buffer.set_offset_end(offset + n as u64);
                        }
                        Ok(CreateSuccess::NewBuffer(buffer))
                    }
                    Err(error) => {
                        if closed() {
                            return Err(gst::FlowError::Flushing);
                        }
                        stream.fail(format!("{error:#}"));
                        if !stream.ready.load(Ordering::Relaxed) {
                            // Still probing: a dead network is not a broken
                            // file, so end-of-data lets the demuxer work with
                            // what arrived instead of throwing the book away.
                            return Err(gst::FlowError::Eos);
                        }
                        // Playing: a dropped network is a stall, not the end
                        // of the book. Wait out the failure — what is
                        // buffered keeps playing — until a flush or the
                        // player's drop lets this read go.
                        *stream
                            .reading_since
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
                        loop {
                            if closed() {
                                *stream
                                    .reading_since
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner()) = None;
                                return Err(gst::FlowError::Flushing);
                            }
                            std::thread::sleep(std::time::Duration::from_millis(50));
                            match stream.source.read_at(offset, &mut buf, &closed) {
                                Ok(0) => {
                                    *stream
                                        .reading_since
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner()) = None;
                                    return Err(gst::FlowError::Eos);
                                }
                                Ok(n) => {
                                    *stream
                                        .reading_since
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner()) = None;
                                    let mut buffer = gst::Buffer::from_slice(buf[..n].to_vec());
                                    {
                                        let buffer = buffer.get_mut().unwrap();
                                        buffer.set_offset(offset);
                                        buffer.set_offset_end(offset + n as u64);
                                    }
                                    return Ok(CreateSuccess::NewBuffer(buffer));
                                }
                                // Still failing: the stall keeps its start
                                // time so the listener is told it buffers.
                                Err(_) => {}
                            }
                        }
                    }
                }
            }
        }

        fn stream_or_none(state: &SrcState) -> Option<Arc<StreamState>> {
            state.stream.clone()
        }

        impl URIHandlerImpl for AudibleSrc {
            const URI_TYPE: gst::URIType = gst::URIType::Src;

            fn protocols() -> &'static [&'static str] {
                &["audiblestream"]
            }

            fn uri(&self) -> Option<String> {
                self.state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .uri
                    .clone()
            }

            fn set_uri(&self, uri: &str) -> Result<(), glib::Error> {
                let id = uri
                    .strip_prefix("audiblestream://")
                    .and_then(|rest| rest.parse::<u64>().ok())
                    .ok_or_else(|| {
                        glib::Error::new(gst::URIError::BadUri, "Bad audible stream uri")
                    })?;
                let stream = STREAMS
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| {
                        glib::Error::new(gst::URIError::BadUri, "Unknown audible stream")
                    })?;
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                state.stream = Some(stream);
                state.uri = Some(uri.to_owned());
                Ok(())
            }
        }

        glib::wrapper! {
            pub struct AudibleSrcObject(ObjectSubclass<AudibleSrc>)
                @extends gst_base::BaseSrc, gst::Element, gst::Object,
                @implements gst::URIHandler;
        }

        /// Keeps the compile honest about what the element reads.
        #[allow(dead_code)]
        fn assert_stream_read(_: &dyn StreamRead) {}
    }

    /// Decoded books handed to the ownbook scheme, by the id in the uri,
    /// until the element takes them.
    static BOOKS: std::sync::LazyLock<
        Mutex<std::collections::HashMap<u64, crate::local::pcm::Pcm>>,
    > = std::sync::LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

    mod pcm_src {
        use super::{BOOKS, Mutex, clocktime, seconds};
        use crate::local::pcm::Pcm;
        use gst::subclass::prelude::*;
        use gst_base::subclass::base_src::CreateSuccess;
        use gst_base::subclass::prelude::*;
        use gstreamer as gst;
        use gstreamer::glib;
        use gstreamer_base as gst_base;
        use gstreamer_base::prelude::BaseSrcExt;

        /// Plays samples the app decodes itself, timed in seconds rather
        /// than bytes, so a book split into files is one seekable source.
        #[derive(Default)]
        pub struct PcmSrc {
            state: Mutex<Option<(String, Pcm)>>,
        }

        #[glib::object_subclass]
        impl ObjectSubclass for PcmSrc {
            const NAME: &'static str = "UnabridgedPcmSrc";
            type Type = PcmSrcObject;
            type ParentType = gst_base::BaseSrc;
            type Interfaces = (gst::URIHandler,);
        }

        impl ObjectImpl for PcmSrc {
            fn constructed(&self) {
                self.parent_constructed();
                self.obj().set_format(gst::Format::Time);
            }
        }

        impl GstObjectImpl for PcmSrc {}

        impl ElementImpl for PcmSrc {
            fn metadata() -> Option<&'static gst::subclass::ElementMetadata> {
                static METADATA: std::sync::LazyLock<gst::subclass::ElementMetadata> =
                    std::sync::LazyLock::new(|| {
                        gst::subclass::ElementMetadata::new(
                            "Audiobook file source",
                            "Source/Audio",
                            "Decodes an audiobook split into files",
                            "Unabridged",
                        )
                    });
                Some(&METADATA)
            }

            fn pad_templates() -> &'static [gst::PadTemplate] {
                static TEMPLATES: std::sync::LazyLock<Vec<gst::PadTemplate>> =
                    std::sync::LazyLock::new(|| {
                        vec![
                            gst::PadTemplate::new(
                                "src",
                                gst::PadDirection::Src,
                                gst::PadPresence::Always,
                                &gst::Caps::builder("audio/x-raw")
                                    .field("format", "S16LE")
                                    .field("layout", "interleaved")
                                    .build(),
                            )
                            .unwrap(),
                        ]
                    });
                TEMPLATES.as_ref()
            }
        }

        impl BaseSrcImpl for PcmSrc {
            fn caps(&self, filter: Option<&gst::Caps>) -> Option<gst::Caps> {
                let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                let Some((_, pcm)) = state.as_ref() else {
                    return self.parent_caps(filter);
                };
                let caps = gst::Caps::builder("audio/x-raw")
                    .field("format", "S16LE")
                    .field("layout", "interleaved")
                    .field("rate", pcm.rate() as i32)
                    .field("channels", i32::from(pcm.channels()))
                    .build();
                Some(match filter {
                    Some(filter) => {
                        filter.intersect_with_mode(&caps, gst::CapsIntersectMode::First)
                    }
                    None => caps,
                })
            }

            fn is_seekable(&self) -> bool {
                true
            }

            fn do_seek(&self, segment: &mut gst::Segment) -> bool {
                let Some(segment) = segment.downcast_mut::<gst::ClockTime>() else {
                    return false;
                };
                let start = segment.start().unwrap_or(gst::ClockTime::ZERO);
                segment.set_time(start);
                if let Some((_, pcm)) = self
                    .state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_mut()
                {
                    pcm.seek(seconds(start));
                }
                true
            }

            fn create(
                &self,
                _offset: u64,
                _buffer: Option<&mut gst::BufferRef>,
                _length: u32,
            ) -> Result<CreateSuccess, gst::FlowError> {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                let Some((_, pcm)) = state.as_mut() else {
                    return Err(gst::FlowError::Error);
                };
                let start = pcm.position();
                let frames = pcm.rate() as usize / 10;
                let samples = pcm.read(frames).map_err(|error| {
                    gst::element_imp_error!(self, gst::ResourceError::Read, ["{error:#}"]);
                    gst::FlowError::Error
                })?;
                if samples.is_empty() {
                    return Err(gst::FlowError::Eos);
                }
                let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
                let mut buffer = gst::Buffer::from_slice(bytes);
                {
                    let buffer = buffer.get_mut().unwrap();
                    buffer.set_pts(clocktime(start));
                    buffer.set_duration(clocktime(pcm.position() - start));
                }
                Ok(CreateSuccess::NewBuffer(buffer))
            }
        }

        impl URIHandlerImpl for PcmSrc {
            const URI_TYPE: gst::URIType = gst::URIType::Src;

            fn protocols() -> &'static [&'static str] {
                &["ownbook"]
            }

            fn uri(&self) -> Option<String> {
                self.state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .map(|(uri, _)| uri.clone())
            }

            fn set_uri(&self, uri: &str) -> Result<(), glib::Error> {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if state.as_ref().is_some_and(|(own, _)| own == uri) {
                    return Ok(());
                }
                let pcm = uri
                    .strip_prefix("ownbook://")
                    .and_then(|id| id.parse::<u64>().ok())
                    .and_then(|id| BOOKS.lock().unwrap_or_else(|e| e.into_inner()).remove(&id))
                    .ok_or_else(|| {
                        glib::Error::new(gst::URIError::BadUri, "Unknown audiobook uri")
                    })?;
                *state = Some((uri.to_owned(), pcm));
                Ok(())
            }
        }

        glib::wrapper! {
            pub struct PcmSrcObject(ObjectSubclass<PcmSrc>)
                @extends gst_base::BaseSrc, gst::Element, gst::Object,
                @implements gst::URIHandler;
        }
    }

    pub struct Player {
        pipeline: gst::Pipeline,
        shared: Arc<Shared>,
        stream: Option<Arc<StreamState>>,
        stream_id: Option<u64>,
        closed: Arc<AtomicBool>,
    }

    /// Seconds of a clock time query answer.
    fn seconds(time: gst::ClockTime) -> f64 {
        time.nseconds() as f64 / 1_000_000_000.
    }

    fn clocktime(seconds: f64) -> gst::ClockTime {
        gst::ClockTime::from_nseconds((seconds.max(0.) * 1_000_000_000.) as u64)
    }

    /// Seeks at the stored rate, remembering the request while the pipeline
    /// is not ready for it. The position answers with the target at once,
    /// so a stream that never loads still reports its place.
    fn seek_with_rate(pipeline: &gst::Pipeline, shared: &Shared, position: f64) {
        let rate = *shared.rate.lock().unwrap_or_else(|e| e.into_inner());
        let position = position.max(0.);
        // Pending first: `settle` must never find the new target without it.
        *shared.pending.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(PendingSeek { rate, position });
        *shared.seek_target.lock().unwrap_or_else(|e| e.into_inner()) = Some(position);
        apply_pending(pipeline, shared);
    }

    /// Lets the seek target go once the pipeline has settled at it. This asks
    /// the pipeline rather than trusting `AsyncDone`: after two quick seeks
    /// the first one's message arrives while the second is still landing.
    /// Without a settled pipeline, as when a stream fails, the target stays.
    fn settle(pipeline: &gst::Pipeline, shared: &Shared) {
        let mut target = shared.seek_target.lock().unwrap_or_else(|e| e.into_inner());
        if target.is_some()
            && shared
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_none()
            && matches!(
                pipeline.state(gst::ClockTime::ZERO).0,
                Ok(gst::StateChangeSuccess::Success | gst::StateChangeSuccess::NoPreroll)
            )
        {
            *target = None;
        }
    }

    /// Runs the remembered seek once the pipeline can take it. A flushing
    /// seek while prerolling fails; the bus thread retries on every state
    /// change, and each player call retries as well. One at a time: a seek
    /// changes the state itself, and the bus thread repeating it then could
    /// land after a newer seek and undo it.
    fn apply_pending(pipeline: &gst::Pipeline, shared: &Shared) {
        let _seeking = shared.seeking.lock().unwrap_or_else(|e| e.into_inner());
        let Some(seek) = *shared.pending.lock().unwrap_or_else(|e| e.into_inner()) else {
            return;
        };
        let PendingSeek { rate, position } = seek;
        let result = pipeline.seek(
            rate,
            gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
            gst::SeekType::Set,
            clocktime(position),
            gst::SeekType::End,
            gst::ClockTime::ZERO,
        );
        if result.is_ok() {
            // A newer seek may have been asked for meanwhile; that one stays.
            let mut pending = shared.pending.lock().unwrap_or_else(|e| e.into_inner());
            if *pending == Some(seek) {
                *pending = None;
            }
        }
    }

    /// Pumps the bus until the pipeline has prerolled or failed, with the
    /// same patience the Windows backend gives the media player. Runs before
    /// the ongoing bus watch starts, so no message is consumed twice.
    fn wait_for_preroll(pipeline: &gst::Pipeline) -> anyhow::Result<()> {
        let Some(bus) = pipeline.bus() else {
            return Err(anyhow::anyhow!("Could not open this audio file"));
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(anyhow::anyhow!("Timed out opening this audio file"));
            }
            let Some(message) = bus.timed_pop(gst::ClockTime::from_mseconds(
                remaining.as_millis().min(250) as u64,
            )) else {
                continue;
            };
            match message.view() {
                gst::MessageView::Error(error) => {
                    let detail = error
                        .debug()
                        .map(|debug| debug.to_string())
                        .filter(|debug| !debug.is_empty())
                        .unwrap_or_else(|| error.error().message().to_owned());
                    return Err(anyhow::anyhow!("Could not open this audio file: {detail}"));
                }
                gst::MessageView::AsyncDone(_) | gst::MessageView::Eos(_) => return Ok(()),
                _ => {}
            }
        }
    }

    /// Watches the bus for failures, buffering and state changes; retries
    /// the pending seek when the pipeline settles into a seekable state.
    fn spawn_bus_watch(
        pipeline: &gst::Pipeline,
        shared: Arc<Shared>,
        closed: Arc<AtomicBool>,
        stream: Option<Arc<StreamState>>,
    ) {
        let pipeline = pipeline.clone();
        let bus = pipeline.bus();
        thread::spawn(move || {
            let Some(bus) = bus else { return };
            loop {
                if closed.load(Ordering::Relaxed) {
                    return;
                }
                let message = bus.timed_pop(gst::ClockTime::from_mseconds(200));
                settle(&pipeline, &shared);
                let Some(message) = message else {
                    continue;
                };
                match message.view() {
                    gst::MessageView::Error(error) => {
                        let detail = error
                            .debug()
                            .map(|debug| debug.to_string())
                            .filter(|debug| !debug.is_empty())
                            .unwrap_or_else(|| error.error().message().to_owned());
                        shared.fail(format!("Could not play this audio: {detail}"));
                    }
                    gst::MessageView::Eos(_) => {
                        shared.buffering.store(false, Ordering::Relaxed);
                        // The book is over: playback no longer wants anything.
                        shared.want_playing.store(false, Ordering::Relaxed);
                    }
                    gst::MessageView::Buffering(buffering) => {
                        shared
                            .buffering
                            .store(buffering.percent() < 100, Ordering::Relaxed);
                    }
                    gst::MessageView::StateChanged(changed)
                        if changed
                            .src()
                            .is_some_and(|src| src == pipeline.upcast_ref::<gst::Object>())
                            && matches!(
                                changed.current(),
                                gst::State::Paused | gst::State::Playing
                            ) =>
                    {
                        shared.ready.store(true, Ordering::Relaxed);
                        if let Some(stream) = &stream {
                            stream.ready.store(true, Ordering::Relaxed);
                        }
                        apply_pending(&pipeline, &shared);
                    }
                    _ => {}
                }
            }
        });
    }

    fn playbin() -> anyhow::Result<gst::Pipeline> {
        init()?;
        let playbin = gst::ElementFactory::make("playbin")
            .build()
            .map_err(|error| anyhow::anyhow!("Could not create the audio pipeline: {error}"))?;
        let pipeline = playbin
            .dynamic_cast::<gst::Pipeline>()
            .map_err(|_| anyhow::anyhow!("Could not create the audio pipeline"))?;
        // Rate seeks only keep voices human when scaletempo is in the chain;
        // playbin inserts the audio-filter there at every rate.
        if let Ok(scaletempo) = gst::ElementFactory::make("scaletempo").build() {
            pipeline.set_property("audio-filter", &scaletempo);
        }
        // Tests and headless machines can pick the audio sink, since a
        // container has no sound server for autoaudiosink to find.
        if let Some(sink) = std::env::var_os("BETTER_AUDIBLE_AUDIO_SINK").and_then(|name| {
            gst::ElementFactory::make(&name.to_string_lossy())
                .build()
                .ok()
        }) {
            // Real sinks pace themselves against the clock; a test sink like
            // fakesink does not unless asked, and playback would race
            // through the file as fast as the decoder can feed it.
            if sink.find_property("sync").is_some() {
                sink.set_property("sync", true);
            }
            pipeline.set_property("audio-sink", &sink);
        }
        Ok(pipeline)
    }

    fn shared() -> Arc<Shared> {
        Arc::new(Shared {
            want_playing: AtomicBool::new(false),
            buffering: AtomicBool::new(false),
            ready: AtomicBool::new(false),
            error: Mutex::new(None),
            rate: Mutex::new(1.),
            seek_target: Mutex::new(None),
            pending: Mutex::new(None),
            seeking: Mutex::new(()),
            duration: Mutex::new(None),
        })
    }

    fn finish(
        pipeline: gst::Pipeline,
        shared: Arc<Shared>,
        stream: Option<Arc<StreamState>>,
        stream_id: u64,
    ) -> anyhow::Result<Player> {
        let closed = Arc::new(AtomicBool::new(false));
        spawn_bus_watch(&pipeline, shared.clone(), closed.clone(), stream.clone());
        pipeline
            .set_state(gst::State::Paused)
            .map_err(|error| anyhow::anyhow!("Could not start the audio pipeline: {error}"))?;
        Ok(Player {
            pipeline,
            shared,
            stream,
            stream_id: Some(stream_id),
            closed,
        })
    }

    impl Player {
        pub fn open(path: &Path) -> anyhow::Result<Self> {
            anyhow::ensure!(
                path.exists(),
                "This audio file is missing from the downloads folder"
            );
            anyhow::ensure!(
                std::fs::metadata(path)?.len() > 0,
                "This audio file is empty"
            );
            let uri = gst::glib::filename_to_uri(path, None)
                .map_err(|error| anyhow::anyhow!("Could not open this audio file: {error}"))?;
            Self::open_local(uri.as_str(), None)
        }

        /// Plays samples the app decodes itself: a book split into several
        /// files, or one in a format this system has no plugin for.
        pub fn open_pcm(pcm: crate::local::pcm::Pcm) -> anyhow::Result<Self> {
            init()?;
            static REGISTER: std::sync::Once = std::sync::Once::new();
            REGISTER.call_once(|| {
                gst::Element::register(
                    None,
                    "unabridgedpcmsrc",
                    gst::Rank::PRIMARY,
                    pcm_src::PcmSrcObject::static_type(),
                )
                .expect("the audiobook file source registers");
            });
            let duration = pcm.duration();
            let id = STREAM_IDS.fetch_add(1, Ordering::Relaxed);
            BOOKS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id, pcm);
            let opened = Self::open_local(&format!("ownbook://{id}"), Some(duration));
            // Left behind only if the pipeline failed before taking it.
            BOOKS.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            opened
        }

        fn open_local(uri: &str, duration: Option<f64>) -> anyhow::Result<Self> {
            let pipeline = playbin()?;
            pipeline.set_property("uri", uri);
            // The audio is local, so open waits for the preroll: junk input
            // fails here instead of after the caller has moved on, and the
            // duration is known as soon as the player returns.
            let shared = shared();
            *shared.duration.lock().unwrap_or_else(|e| e.into_inner()) = duration;
            let closed = Arc::new(AtomicBool::new(false));
            pipeline
                .set_state(gst::State::Paused)
                .map_err(|error| anyhow::anyhow!("Could not start the audio pipeline: {error}"))?;
            let outcome = wait_for_preroll(&pipeline);
            if let Err(error) = outcome {
                let _ = pipeline.set_state(gst::State::Null);
                return Err(error);
            }
            shared.ready.store(true, Ordering::Relaxed);
            spawn_bus_watch(&pipeline, shared.clone(), closed.clone(), None);
            Ok(Player {
                pipeline,
                shared,
                stream: None,
                stream_id: None,
                closed,
            })
        }

        pub fn open_stream(
            source: Arc<dyn StreamRead>,
            length: u64,
            _content_type: &str,
            duration: Option<f64>,
        ) -> anyhow::Result<Self> {
            anyhow::ensure!(length > 0, "The audio stream is empty");
            init()?;
            // The scheme resolves through the element registry, so the
            // source element is registered once for the whole process.
            static REGISTER: std::sync::Once = std::sync::Once::new();
            REGISTER.call_once(|| {
                gst::Element::register(
                    None,
                    "audiblesrc",
                    gst::Rank::PRIMARY,
                    audible_src::AudibleSrcObject::static_type(),
                )
                .expect("the audible stream source registers");
            });
            let pipeline = playbin()?;
            let shared = shared();
            *shared.duration.lock().unwrap_or_else(|e| e.into_inner()) =
                duration.filter(|duration| *duration > 0.);
            let stream = Arc::new(StreamState {
                source,
                length,
                error: Mutex::new(None),
                closed: AtomicBool::new(false),
                reading_since: Mutex::new(None),
                ready: AtomicBool::new(false),
            });
            let stream_id = STREAM_IDS.fetch_add(1, Ordering::Relaxed);
            STREAMS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(stream_id, stream.clone());
            pipeline.set_property("uri", format!("audiblestream://{stream_id}"));
            finish(pipeline, shared, Some(stream), stream_id)
        }

        pub fn play(&self) -> anyhow::Result<()> {
            if let Some(error) = self.shared.last_error() {
                return Err(anyhow::anyhow!(error));
            }
            // A stream error before the pipeline became ready is fatal —
            // nothing will ever play. After that it is a stall: what is
            // buffered still plays, and the error surfaces through error().
            if !self.shared.ready.load(Ordering::Relaxed)
                && let Some(error) = self.stream.as_ref().and_then(|stream| stream.last_error())
            {
                return Err(anyhow::anyhow!(error));
            }
            self.shared.want_playing.store(true, Ordering::Relaxed);
            apply_pending(&self.pipeline, &self.shared);
            self.pipeline
                .set_state(gst::State::Playing)
                .map_err(|error| anyhow::anyhow!("Could not start audio playback: {error}"))?;
            Ok(())
        }

        pub fn pause(&self) {
            self.shared.want_playing.store(false, Ordering::Relaxed);
            let _ = self.pipeline.set_state(gst::State::Paused);
        }

        pub fn position(&self) -> f64 {
            // A seek answers with its target until the pipeline settles at it,
            // so the bar never jumps back to the place it was leaving — and
            // a stream that never loads still reports its place.
            settle(&self.pipeline, &self.shared);
            if let Some(seek) = *self
                .shared
                .seek_target
                .lock()
                .unwrap_or_else(|e| e.into_inner())
            {
                return seek;
            }
            self.pipeline
                .query_position::<gst::ClockTime>()
                .map_or(0., seconds)
        }

        pub fn duration(&self) -> f64 {
            if let Some(duration) = *self
                .shared
                .duration
                .lock()
                .unwrap_or_else(|e| e.into_inner())
            {
                return duration;
            }
            self.pipeline
                .query_duration::<gst::ClockTime>()
                .map_or(0., seconds)
        }

        pub fn seek(&self, seconds: f64) {
            seek_with_rate(
                &self.pipeline,
                &self.shared,
                clamp_seek(seconds, self.duration()),
            );
        }

        pub fn is_playing(&self) -> bool {
            if !self.shared.want_playing.load(Ordering::Relaxed) {
                return false;
            }
            // A fatal failure ends playback no matter what was wanted; a
            // stream error after the pipeline became ready is a stall,
            // and playback is still wanted while it buffers.
            if self.shared.last_error().is_some() {
                return false;
            }
            if !self.shared.ready.load(Ordering::Relaxed)
                && self
                    .stream
                    .as_ref()
                    .is_some_and(|stream| stream.last_error().is_some())
            {
                return false;
            }
            true
        }

        pub fn is_buffering(&self) -> bool {
            // Waiting for data with playback wanted on a stream that did
            // become ready; one that never prerolled is failed, not buffering.
            self.shared.want_playing.load(Ordering::Relaxed)
                && self.shared.ready.load(Ordering::Relaxed)
                && (self.shared.buffering.load(Ordering::Relaxed)
                    || self.stream.as_ref().is_some_and(|stream| stream.starved()))
        }

        pub fn error(&self) -> Option<String> {
            // The stream's own failure is the cause; the pipeline's complaint
            // about an unreadable stream is only the symptom of it.
            if let Some(error) = self.stream.as_ref().and_then(|stream| stream.last_error()) {
                return Some(error);
            }
            self.shared.last_error()
        }

        pub fn rate(&self) -> f32 {
            *self.shared.rate.lock().unwrap_or_else(|e| e.into_inner()) as f32
        }

        pub fn set_rate(&self, rate: f32) {
            let rate = rate.clamp(0.5, 2.0);
            *self.shared.rate.lock().unwrap_or_else(|e| e.into_inner()) = f64::from(rate);
            seek_with_rate(&self.pipeline, &self.shared, self.position());
        }

        pub fn volume(&self) -> f32 {
            self.pipeline.property::<f64>("volume") as f32
        }

        pub fn set_volume(&self, volume: f32) {
            self.pipeline
                .set_property("volume", f64::from(volume.clamp(0., 1.)));
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            self.closed.store(true, Ordering::Relaxed);
            if let Some(stream) = &self.stream {
                stream.closed.store(true, Ordering::Relaxed);
            }
            if let Some(id) = self.stream_id {
                STREAMS
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
            }
            // Nulling the pipeline unlocks a read parked inside create(),
            // and the bus watch thread then exits.
            let _ = self.pipeline.set_state(gst::State::Null);
        }
    }
}

#[cfg(target_os = "linux")]
pub use platform::Player;

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub struct Player;
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
impl Player {
    pub fn open(_: &std::path::Path) -> anyhow::Result<Self> {
        anyhow::bail!("Playback is not available on this platform")
    }
    pub fn open_stream(
        _source: std::sync::Arc<dyn StreamRead>,
        _length: u64,
        _content_type: &str,
        _duration: Option<f64>,
    ) -> anyhow::Result<Self> {
        anyhow::bail!("Playback is currently available on macOS only")
    }
    pub fn play(&self) -> anyhow::Result<()> {
        anyhow::bail!("Playback is not available on this platform")
    }
    pub fn pause(&self) {}
    pub fn position(&self) -> f64 {
        0.
    }
    pub fn duration(&self) -> f64 {
        0.
    }
    pub fn seek(&self, _: f64) {}
    pub fn is_playing(&self) -> bool {
        false
    }
    pub fn is_buffering(&self) -> bool {
        false
    }
    pub fn error(&self) -> Option<String> {
        None
    }
    pub fn rate(&self) -> f32 {
        1.0
    }
    pub fn set_rate(&self, _rate: f32) {}
    pub fn volume(&self) -> f32 {
        0.
    }
    pub fn set_volume(&self, _volume: f32) {}
}

#[cfg(test)]
mod clamp_tests {
    use super::clamp_seek;

    #[test]
    fn unknown_duration_does_not_clamp_to_zero() {
        assert_eq!(clamp_seek(42., 0.), 42.);
        assert_eq!(clamp_seek(42., 10.), 10.);
        assert_eq!(clamp_seek(-3., 10.), 0.);
        assert_eq!(clamp_seek(f64::NAN, 10.), 0.);
    }
}

/// Windows can't make the AAC books the other tests play (no afconvert or
/// ffmpeg), but its player reads WAV, which is written here.
#[cfg(all(test, target_os = "windows"))]
mod windows_tests {
    use super::{Player, StreamRead};
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    /// One player at a time: the runner has a single virtual sound card.
    pub(super) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// `seconds` of a quiet 440 Hz tone, 16 kHz mono 16-bit.
    fn wav(seconds: u32) -> Vec<u8> {
        let rate = 16_000u32;
        let samples = rate * seconds;
        let mut data = Vec::with_capacity(samples as usize * 2);
        for i in 0..samples {
            let sample = (200.
                * (f64::from(i) * 440. * std::f64::consts::TAU / f64::from(rate)).sin())
                as i16;
            data.extend_from_slice(&sample.to_le_bytes());
        }
        let mut out = Vec::with_capacity(44 + data.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    /// Bytes in memory. Once `slow` is set, reads arrive at
    /// `bytes_per_second`.
    struct Memory {
        bytes: Vec<u8>,
        bytes_per_second: f64,
        slow: AtomicBool,
    }

    impl StreamRead for Memory {
        fn read_at(
            &self,
            offset: u64,
            buf: &mut [u8],
            _closed: &dyn Fn() -> bool,
        ) -> anyhow::Result<usize> {
            let start = (offset as usize).min(self.bytes.len());
            let end = (start + buf.len()).min(self.bytes.len());
            if self.slow.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_secs_f64(
                    (end - start) as f64 / self.bytes_per_second,
                ));
            }
            buf[..end - start].copy_from_slice(&self.bytes[start..end]);
            Ok(end - start)
        }
    }

    fn memory(seconds: u32, bytes_per_second: f64) -> Arc<Memory> {
        Arc::new(Memory {
            bytes: wav(seconds),
            bytes_per_second,
            slow: AtomicBool::new(false),
        })
    }

    fn open(memory: Arc<Memory>) -> Player {
        let length = memory.bytes.len() as u64;
        Player::open_stream(memory, length, "audio/wav", None).unwrap()
    }

    /// Polls until `done`, noting the player's state as it goes, which the
    /// tests print when they fail.
    fn wait_until(
        player: &Player,
        trace: &mut Vec<String>,
        timeout: f64,
        mut done: impl FnMut(&Player) -> bool,
    ) -> bool {
        let start = Instant::now();
        loop {
            let note = format!(
                "{:.2}s playing={} buffering={} at {:.3}/{:.3}",
                start.elapsed().as_secs_f64(),
                player.is_playing(),
                player.is_buffering(),
                player.position(),
                player.duration()
            );
            if trace.last().map(|l| l.split_once(' ').map(|p| p.1))
                != Some(note.split_once(' ').map(|p| p.1))
            {
                trace.push(note);
            }
            if done(player) {
                return true;
            }
            if start.elapsed().as_secs_f64() > timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A stream played out stops at its end with no error: what the app
    /// reads as the book finishing.
    #[test]
    fn a_stream_stops_at_its_end() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let player = open(memory(3, 1.));
        let mut trace = Vec::new();
        player.set_volume(0.);
        assert!(
            wait_until(&player, &mut trace, 10., |p| p.duration() > 0.),
            "never ready: {trace:#?}"
        );
        player.seek(player.duration() - 1.);
        player.set_rate(2.);
        let from = player.position();
        player.play().unwrap();
        // Windows says "paused" for a moment after Play, which the app would
        // take for the book ending.
        assert!(
            wait_until(&player, &mut trace, 10., |p| {
                assert!(p.is_playing(), "stopped right after Play");
                p.position() > from + 0.1
            }),
            "did not start: {trace:#?}"
        );
        assert!(
            wait_until(&player, &mut trace, 10., |p| !p.is_playing()),
            "did not stop: {trace:#?}"
        );
        assert!(player.error().is_none());
        assert!(
            (player.position() - player.duration()).abs() < 0.25,
            "stopped short: {trace:#?}"
        );
    }

    /// Waiting on slow reads isn't stopping: playback stays wanted until the
    /// end, so the app doesn't take a stall for the book ending early.
    ///
    /// Ignored in CI: on the runner's virtual sound card it sometimes buffers
    /// the whole stream and then stops at 0 s without playing. Run it on a
    /// real Windows PC with `cargo test -- --ignored`.
    #[test]
    #[ignore = "flaky on the CI runner's virtual sound card; run on a real PC"]
    fn a_slow_stream_keeps_playing_to_its_end() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        // 2× playback of 16-bit 16 kHz audio needs 64 KB/s; this brings 40.
        let source = memory(4, 40_000.);
        let player = open(source.clone());
        let mut trace = Vec::new();
        player.set_volume(0.);
        assert!(
            wait_until(&player, &mut trace, 10., |p| p.duration() > 0.),
            "never ready: {trace:#?}"
        );
        player.set_rate(2.);
        source.slow.store(true, Ordering::SeqCst);
        player.play().unwrap();
        assert!(
            wait_until(&player, &mut trace, 10., |p| p.is_playing()),
            "did not start: {trace:#?}"
        );
        assert!(
            wait_until(&player, &mut trace, 40., |p| !p.is_playing()),
            "never ended: {trace:#?}"
        );
        assert!(
            player.position() >= player.duration() - 0.25,
            "stopped early: {trace:#?}"
        );
    }
}

/// Books split into files, which Windows and Linux decode and join themselves.
#[cfg(all(test, any(target_os = "windows", target_os = "linux")))]
mod split_tests {
    use super::{Composition, Player};
    use crate::local::AudioPart;
    use std::time::{Duration, Instant};

    /// The two MP3 fixtures, 2 and 3 seconds, as one book.
    fn open() -> Player {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/local/fixtures");
        let part = |name: &str, start_ms, length_ms| AudioPart {
            path: folder.join(name),
            start_ms,
            length_ms,
        };
        let player = Composition::prepare(&[part("one.mp3", 0, 2000), part("two.mp3", 2000, 3000)])
            .unwrap()
            .open()
            .unwrap();
        player.set_volume(0.);
        player
    }

    fn wait_until(player: &Player, seconds: f64, done: impl Fn(&Player) -> bool) {
        let start = Instant::now();
        while !done(player) {
            assert!(
                start.elapsed().as_secs_f64() < seconds,
                "gave up at {:.3}/{:.3}, playing={} buffering={} error={:?}",
                player.position(),
                player.duration(),
                player.is_playing(),
                player.is_buffering(),
                player.error()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_split_book_plays_across_its_files_to_the_end() {
        #[cfg(target_os = "windows")]
        let _one = super::windows_tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let player = open();
        wait_until(&player, 10., |p| (p.duration() - 5.).abs() < 0.01);
        player.seek(1.5);
        player.play().unwrap();
        wait_until(&player, 10., |p| p.position() > 1.6);
        let start = Instant::now();
        // The second file follows without a pause.
        wait_until(&player, 10., |p| p.position() > 2.6);
        assert!(start.elapsed().as_secs_f64() < 2., "stalled between files");
        wait_until(&player, 15., |p| !p.is_playing());
        assert!(player.error().is_none());
        assert!(
            (player.position() - 5.).abs() < 0.25,
            "stopped at {}",
            player.position()
        );
    }

    #[test]
    fn a_split_book_seeks_and_keeps_its_speed_across_files() {
        #[cfg(target_os = "windows")]
        let _one = super::windows_tests::ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let player = open();
        player.play().unwrap();
        player.set_rate(2.);
        player.seek(4.);
        wait_until(&player, 10., |p| (4. ..5.1).contains(&p.position()));
        // Back into the first file, then on into the second at double speed.
        player.seek(0.5);
        wait_until(&player, 10., |p| (0.5..2.).contains(&p.position()));
        let (start, from) = (Instant::now(), player.position());
        wait_until(&player, 10., |p| p.position() > 4.);
        let speed = (player.position() - from) / start.elapsed().as_secs_f64();
        assert!((1.5..2.8).contains(&speed), "played at {speed}x");
        assert!((player.rate() - 2.).abs() < 0.01);
    }

    /// The first skip landing must not end the wait for the second: the
    /// place would jump back to the first one until the second landed too.
    #[test]
    #[cfg(target_os = "linux")]
    fn skipping_again_before_landing_never_shows_the_older_place() {
        let player = open();
        player.play().unwrap();
        for round in 0..60 {
            player.seek(4.);
            // A different gap each round, to meet the first skip as it lands.
            std::thread::sleep(Duration::from_millis(round % 20));
            player.seek(0.5);
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(150) {
                let place = player.position();
                assert!((0.45..1.5).contains(&place), "round {round}: at {place}");
            }
        }
    }

    /// A pause makes the pipeline settle again, as a skip does, but the last
    /// skip is long over: its place must not come back.
    #[test]
    #[cfg(target_os = "linux")]
    fn pausing_keeps_the_place_played_to_since_the_last_skip() {
        let player = open();
        player.play().unwrap();
        player.seek(0.5);
        wait_until(&player, 10., |p| p.position() > 1.5);
        player.pause();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(300) {
            let place = player.position();
            assert!(place > 1.4, "went back to {place}");
        }
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests {
    use super::{Player, StreamRead};
    use std::io::Write;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    fn write_wav(path: &std::path::Path, seconds: u32, tone: bool) {
        let rate = 16_000u32;
        let samples = rate * seconds;
        let mut data = Vec::with_capacity(samples as usize * 2);
        for i in 0..samples {
            // A quiet tone gives the encoder something real; silence when not asked.
            let sample = if tone {
                (200. * (i as f64 * 440. * std::f64::consts::TAU / f64::from(rate)).sin()) as i16
            } else {
                0
            };
            data.extend_from_slice(&sample.to_le_bytes());
        }
        let mut file = std::fs::File::create(path).unwrap();
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + data.len() as u32).to_le_bytes())
            .unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        file.write_all(&16u32.to_le_bytes()).unwrap();
        file.write_all(&1u16.to_le_bytes()).unwrap();
        file.write_all(&1u16.to_le_bytes()).unwrap();
        file.write_all(&rate.to_le_bytes()).unwrap();
        file.write_all(&(rate * 2).to_le_bytes()).unwrap();
        file.write_all(&2u16.to_le_bytes()).unwrap();
        file.write_all(&16u16.to_le_bytes()).unwrap();
        file.write_all(b"data").unwrap();
        file.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        file.write_all(&data).unwrap();
    }

    /// An AAC .m4b of `seconds` — afconvert ships with macOS, ffmpeg covers Linux.
    /// No faststart on purpose: the moov atom lands at the end, like real books.
    fn generated_m4b(name: &str, seconds: u32) -> std::path::PathBuf {
        let base = std::env::temp_dir().join(format!(
            "better-audible-player-{name}-{}",
            std::process::id()
        ));
        let wav = base.with_extension("wav");
        let m4b = base.with_extension("m4b");
        write_wav(&wav, seconds, true);
        #[cfg(target_os = "macos")]
        let status = std::process::Command::new("afconvert")
            .args(["-f", "m4bf", "-d", "aac"])
            .arg(&wav)
            .arg(&m4b)
            .status()
            .unwrap();
        #[cfg(target_os = "linux")]
        let status = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-i"])
            .arg(&wav)
            .args(["-c:a", "aac", "-f", "mp4", "-movflags", "+faststart"])
            .arg(&m4b)
            .status()
            .unwrap();
        assert!(status.success());
        std::fs::remove_file(wav).unwrap();
        m4b
    }

    fn m4b_bytes(name: &str, seconds: u32) -> Vec<u8> {
        let path = generated_m4b(name, seconds);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        bytes
    }

    struct Memory {
        bytes: Vec<u8>,
        reads: AtomicUsize,
        delay: Duration,
        failure: Option<&'static str>,
        /// Reads at or past this offset fail.
        fail_from: u64,
        /// Largest piece one read returns.
        max_read: usize,
    }

    impl Memory {
        fn new(bytes: Vec<u8>) -> Self {
            Self {
                bytes,
                reads: AtomicUsize::new(0),
                delay: Duration::ZERO,
                failure: None,
                fail_from: u64::MAX,
                max_read: usize::MAX,
            }
        }
    }

    impl StreamRead for Memory {
        fn read_at(
            &self,
            offset: u64,
            buf: &mut [u8],
            _closed: &dyn Fn() -> bool,
        ) -> anyhow::Result<usize> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(self.delay);
            if let Some(failure) = self.failure {
                anyhow::bail!(failure);
            }
            if offset >= self.fail_from {
                // A connection takes a while to drop. Failing at once could
                // beat the player to being ready, and that is another case:
                // a stream that never opened.
                std::thread::sleep(Duration::from_secs(1));
                anyhow::bail!("dropped mid-book");
            }
            let start = (offset as usize).min(self.bytes.len());
            let n = buf.len().min(self.bytes.len() - start).min(self.max_read);
            buf[..n].copy_from_slice(&self.bytes[start..start + n]);
            Ok(n)
        }
    }

    const M4A: &str = "com.apple.m4a-audio";

    fn scenario(name: &str) -> fn() {
        match name {
            "stream_plays" => stream_plays,
            "slow_stream_buffers" => slow_stream_buffers,
            "failing_stream_reports_error" => failing_stream_reports_error,
            "drop_while_reading" => drop_while_reading,
            "file_plays_at_rate" => file_plays_at_rate,
            "stream_drops_mid_book" => stream_drops_mid_book,
            "real_stream_plays" => real_stream_plays,
            "failed_open_keeps_its_place" => failed_open_keeps_its_place,
            "stream_runs_to_the_end" => stream_runs_to_the_end,
            _ => panic!("unknown scenario {name}"),
        }
    }

    // AVFoundation delivers item and player state on the main queue. libtest runs
    // tests on worker threads while its main thread blocks, so these scenarios run
    // in a child copy of the test binary that takes the main thread before libtest
    // starts and spins the main run loop while it waits, like the app does.
    // GStreamer threads its own work, so Linux runs the scenarios in process.
    #[cfg(target_os = "macos")]
    const SCENARIO_ENV: &str = "BETTER_AUDIBLE_PLAYER_SCENARIO";

    #[cfg(target_os = "macos")]
    #[used]
    #[unsafe(link_section = "__DATA,__mod_init_func")]
    static RUN_SCENARIO: extern "C" fn() = run_scenario_if_asked;

    #[cfg(target_os = "macos")]
    extern "C" fn run_scenario_if_asked() {
        let Ok(name) = std::env::var(SCENARIO_ENV) else {
            return;
        };
        let ok = std::panic::catch_unwind(scenario(&name)).is_ok();
        std::process::exit(if ok { 0 } else { 1 });
    }

    #[cfg(target_os = "macos")]
    fn on_main_thread(name: &str) {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .env(SCENARIO_ENV, name)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "scenario {name} failed ({}):\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(target_os = "linux")]
    fn on_main_thread(name: &str) {
        scenario(name)();
    }

    #[cfg(target_os = "macos")]
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: *const std::ffi::c_void;
        fn CFRunLoopRunInMode(
            mode: *const std::ffi::c_void,
            seconds: f64,
            return_after_source_handled: u8,
        ) -> i32;
    }

    #[cfg(target_os = "macos")]
    fn pump(seconds: f64) {
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, 0) };
    }

    #[cfg(target_os = "linux")]
    fn pump(seconds: f64) {
        std::thread::sleep(Duration::from_secs_f64(seconds));
    }

    fn wait_until(timeout: f64, mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed().as_secs_f64() < timeout {
            if done() {
                return true;
            }
            pump(0.02);
        }
        done()
    }

    /// Plays a real book from Audible, muted, then seeks far ahead:
    /// `BA_KEY=<account> BA_ASIN=<asin> cargo test -p better-audible real_stream -- --ignored`
    #[test]
    #[ignore = "needs a signed-in account and the network"]
    fn real_stream_plays_and_seeks() {
        on_main_thread("real_stream_plays");
    }

    fn real_stream_plays() {
        let key = std::env::var("BA_KEY").unwrap();
        let asin = audible::Asin::new(std::env::var("BA_ASIN").unwrap()).unwrap();
        let stream =
            crate::streaming::Stream::open(&key, &asin, crate::backend::DownloadQuality::High)
                .unwrap();
        let player = Player::open_stream(
            stream.clone(),
            stream.len(),
            stream.content_type(),
            stream.duration(),
        )
        .unwrap();
        player.set_volume(0.);
        for target in [600., 3000.] {
            player.seek(target);
            player.play().unwrap();
            let started = Instant::now();
            assert!(
                wait_until(30., || player.position() > target + 2.),
                "stuck at {} (error {:?})",
                player.position(),
                player.error()
            );
            eprintln!("{target}: playing after {:?}", started.elapsed());
            player.pause();
        }
        assert!(player.error().is_none());
    }

    fn stream_plays() {
        let bytes = m4b_bytes("stream", 4);
        let memory = Arc::new(Memory::new(bytes));
        let player =
            Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, None).unwrap();
        // Before the item is ready: no duration yet, but a seek still sticks.
        player.seek(1.0);
        assert!((player.position() - 1.0).abs() < 0.01);
        assert!(
            wait_until(10., || player.duration() > 0.),
            "never became ready"
        );
        assert!(
            (player.duration() - 4.).abs() < 0.1,
            "{}",
            player.duration()
        );
        assert!(memory.reads.load(Ordering::SeqCst) > 0);
        pump(0.3);
        assert!(
            (player.position() - 1.0).abs() < 0.05,
            "{}",
            player.position()
        );
        player.seek(2.5);
        assert!((player.position() - 2.5).abs() < 0.01);
        pump(0.3);
        assert!(
            (player.position() - 2.5).abs() < 0.05,
            "{}",
            player.position()
        );
        player.seek(0.5);

        player.set_rate(1.5);
        pump(0.2);
        assert!(!player.is_playing(), "set_rate must not start playback");
        assert!((player.rate() - 1.5).abs() < 0.01);
        player.set_volume(0.3);
        assert!((player.volume() - 0.3).abs() < 0.01);
        player.set_volume(0.);

        player.play().unwrap();
        assert!(player.is_playing());
        let started = Instant::now();
        assert!(
            wait_until(5., || player.position() > 1.1),
            "did not advance"
        );
        let elapsed = started.elapsed().as_secs_f64();
        // Started from the seek target, not from 0.
        assert!(player.position() < 0.5 + elapsed * 1.5 + 0.3);
        assert!((player.rate() - 1.5).abs() < 0.01);
        player.pause();
        assert!(wait_until(2., || !player.is_playing()));
        let paused_at = player.position();
        pump(0.3);
        assert!((player.position() - paused_at).abs() < 0.01);
        assert!(player.error().is_none());
        drop(player);

        // A caller-supplied duration is there at once and clamps seeks.
        let player =
            Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, Some(4.)).unwrap();
        assert!((player.duration() - 4.).abs() < 0.01);
        player.seek(10.);
        assert!((player.position() - 4.).abs() < 0.01);
    }

    fn slow_stream_buffers() {
        let bytes = m4b_bytes("slow", 3);
        let memory = Arc::new(Memory {
            delay: Duration::from_millis(250),
            ..Memory::new(bytes)
        });
        let player =
            Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, Some(3.)).unwrap();
        player.set_volume(0.);
        player.seek(0.5);
        player.play().unwrap();
        let mut saw_buffering = false;
        assert!(
            wait_until(20., || {
                saw_buffering |= player.is_buffering();
                assert!(
                    player.is_playing(),
                    "a buffering stream still wants to play"
                );
                player.position() > 1.2
            }),
            "slow stream never played"
        );
        assert!(saw_buffering, "expected to wait for the first slow reads");
        assert!(player.error().is_none());
    }

    fn failing_stream_reports_error() {
        let memory = Arc::new(Memory {
            failure: Some("network is down"),
            ..Memory::new(vec![0; 64 * 1024])
        });
        let player =
            Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, None).unwrap();
        let _ = player.play();
        assert!(wait_until(15., || player.error().is_some()), "no error");
        assert_eq!(player.error().as_deref(), Some("network is down"));
        // The item itself fails soon after; then play() refuses.
        assert!(
            wait_until(15., || player.play().is_err()),
            "item never failed"
        );
        assert_eq!(player.error().as_deref(), Some("network is down"));
        assert!(!player.is_buffering());
        assert!(!player.is_playing());
    }

    /// A book opened at hour one whose stream fails before the seek lands
    /// still reports hour one, so syncing never writes 0:00 to Audible.
    fn failed_open_keeps_its_place() {
        let memory = Arc::new(Memory {
            failure: Some("network is down"),
            ..Memory::new(vec![0; 64 * 1024])
        });
        let player =
            Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, None).unwrap();
        player.seek(3600.);
        let _ = player.play();
        assert!(
            wait_until(15., || player.play().is_err()),
            "item never failed"
        );
        pump(0.5);
        assert!(
            (player.position() - 3600.).abs() < 0.01,
            "place after failing: {}",
            player.position()
        );
    }

    fn stream_drops_mid_book() {
        // About four minutes of audio; only the first ~40 s can be read.
        let memory = Arc::new(Memory {
            fail_from: 128 * 1024,
            max_read: 64 * 1024,
            ..Memory::new(m4b_bytes("drops", 240))
        });
        let player =
            Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, Some(240.))
                .unwrap();
        player.set_volume(0.);
        player.set_rate(2.);
        player.play().unwrap();
        // AVPlayer would wait forever after the failed read; what loaded still plays.
        assert!(
            wait_until(10., || player.position() > 3.),
            "buffered audio did not play: {:?}",
            player.error()
        );
        player.seek(38.);
        assert!(
            wait_until(15., || player.is_buffering() && player.error().is_some()),
            "stall was not reported"
        );
        assert_eq!(player.error().as_deref(), Some("dropped mid-book"));
        assert!(player.is_playing(), "still wants to play");
        assert!(player.position() < 50., "skipped past the loaded audio");
    }

    /// A stream played out stops at its end, like a file: what the app reads
    /// as the book finishing.
    fn stream_runs_to_the_end() {
        let memory = Arc::new(Memory::new(m4b_bytes("end", 3)));
        let player =
            Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, None).unwrap();
        player.set_volume(0.);
        assert!(
            wait_until(10., || player.duration() > 0.),
            "never became ready"
        );
        player.seek(player.duration() - 1.);
        player.set_rate(2.);
        player.play().unwrap();
        assert!(
            wait_until(10., || !player.is_playing()),
            "did not stop at the end"
        );
        assert!(player.error().is_none(), "{:?}", player.error());
        assert!(
            (player.position() - player.duration()).abs() < 0.25,
            "stopped at {} of {}",
            player.position(),
            player.duration()
        );
    }

    fn drop_while_reading() {
        let bytes = m4b_bytes("drop", 3);
        let memory = Arc::new(Memory {
            delay: Duration::from_millis(150),
            ..Memory::new(bytes)
        });
        for round in 0..5 {
            let player =
                Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, None).unwrap();
            player.set_volume(0.);
            player.play().unwrap();
            let reads = memory.reads.load(Ordering::SeqCst);
            wait_until(2., || memory.reads.load(Ordering::SeqCst) > reads);
            pump(0.05 * f64::from(round));
            drop(player);
            // The context goes once the last in-flight read returns.
            assert!(
                wait_until(5., || Arc::strong_count(&memory) == 1),
                "stream context leaked in round {round}"
            );
        }
    }

    fn file_plays_at_rate() {
        let path = generated_m4b("file", 4);
        let player = Player::open(&path).unwrap();
        player.set_volume(0.);
        player.set_rate(2.0);
        player.seek(1.0);
        player.play().unwrap();
        assert!(player.is_playing());
        let started = Instant::now();
        assert!(
            wait_until(5., || player.position() > 2.0),
            "did not advance"
        );
        let elapsed = started.elapsed().as_secs_f64();
        assert!(player.position() < 1.0 + elapsed * 2. + 0.3);
        // Runs off the end and pauses there.
        assert!(
            wait_until(5., || !player.is_playing()),
            "did not stop at the end"
        );
        assert!((player.position() - player.duration()).abs() < 0.1);
        drop(player);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn streams_from_memory() {
        on_main_thread("stream_plays");
    }

    #[test]
    // GStreamer on the Linux CI runner never starts a stream that stalls
    // before its first bytes; it plays on macOS and Windows.
    #[cfg_attr(
        target_os = "linux",
        ignore = "slow streams don't start under CI's GStreamer"
    )]
    fn slow_stream_waits_then_plays() {
        on_main_thread("slow_stream_buffers");
    }

    #[test]
    fn failing_stream_reports_its_error() {
        on_main_thread("failing_stream_reports_error");
    }

    #[test]
    fn a_failed_open_keeps_its_place() {
        on_main_thread("failed_open_keeps_its_place");
    }

    #[test]
    fn dropping_while_reads_are_in_flight_is_safe() {
        on_main_thread("drop_while_reading");
    }

    #[test]
    fn stream_that_drops_mid_book_plays_what_loaded_then_reports() {
        on_main_thread("stream_drops_mid_book");
    }

    #[test]
    fn a_stream_stops_at_its_end() {
        on_main_thread("stream_runs_to_the_end");
    }

    #[test]
    fn plays_a_local_file_at_the_chosen_rate() {
        on_main_thread("file_plays_at_rate");
    }

    #[test]
    fn stream_seek_sticks_without_a_run_loop() {
        let memory = Arc::new(Memory::new(m4b_bytes("seek", 1)));
        let player =
            Player::open_stream(memory.clone(), memory.bytes.len() as u64, M4A, None).unwrap();
        assert!(player.duration() == 0.);
        player.seek(30.);
        assert!((player.position() - 30.).abs() < 0.01);
        assert!(!player.is_playing());
        assert!(player.error().is_none());
        player.set_rate(0.8);
        assert!((player.rate() - 0.8).abs() < 0.01);
    }

    #[test]
    fn rejects_an_empty_stream() {
        let memory = Arc::new(Memory::new(Vec::new()));
        assert!(Player::open_stream(memory, 0, M4A, None).is_err());
    }

    #[test]
    fn rejects_a_file_that_is_not_audio() {
        let path = std::env::temp_dir().join(format!(
            "better-audible-player-junk-{}.m4b",
            std::process::id()
        ));
        std::fs::write(&path, b"not audio at all").unwrap();
        assert!(Player::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    fn open_test_audio(path: &std::path::Path) -> Option<Player> {
        match Player::open(path) {
            Ok(player) => Some(player),
            Err(error) => {
                #[cfg(target_os = "windows")]
                if error
                    .downcast_ref::<windows::core::Error>()
                    .is_some_and(|error| error.code().0 == 0xC00D36FAu32 as i32)
                {
                    eprintln!(
                        "Skipping playback test: Windows has no usable audio output endpoint (MF_E_CANNOT_CREATE_SINK)."
                    );
                    return None;
                }
                panic!("Could not open test audio: {error:#}");
            }
        }
    }

    #[test]
    fn rejects_a_missing_file() {
        assert!(
            Player::open(&std::env::temp_dir().join("better-audible-missing-file.m4b")).is_err()
        );
    }

    #[test]
    fn rejects_empty_audio() {
        let path =
            std::env::temp_dir().join(format!("better-audible-empty-{}.wav", std::process::id()));
        std::fs::write(&path, []).unwrap();
        assert!(Player::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn opens_a_generated_m4b_when_ffmpeg_is_available() {
        if std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_err()
        {
            eprintln!("Skipping generated m4b playback test: ffmpeg is not installed.");
            return;
        }
        let path =
            std::env::temp_dir().join(format!("better-audible-player-{}.m4b", std::process::id()));
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=mono",
                "-t",
                "1",
                "-c:a",
                "aac",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let Some(player) = open_test_audio(&path) else {
            std::fs::remove_file(path).unwrap();
            return;
        };
        assert!((player.duration() - 1.).abs() < 0.2);
        player.seek(0.5);
        assert!((player.position() - 0.5).abs() < 0.1);
        drop(player);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn opens_and_seeks_a_local_pcm_file() {
        let path =
            std::env::temp_dir().join(format!("better-audible-player-{}.wav", std::process::id()));
        write_wav(&path, 1, false);
        let Some(player) = open_test_audio(&path) else {
            std::fs::remove_file(path).unwrap();
            return;
        };
        assert!((player.duration() - 1.).abs() < 0.05);
        player.seek(0.5);
        assert!((player.position() - 0.5).abs() < 0.05);
        player.set_rate(1.25);
        assert!((player.rate() - 1.25).abs() < 0.01);
        assert!(!player.is_playing());
        player.set_volume(0.4);
        assert!((player.volume() - 0.4).abs() < 0.01);
        drop(player);
        std::fs::remove_file(path).unwrap();
    }
}
