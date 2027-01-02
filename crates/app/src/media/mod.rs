//! What is playing, as the system shows it: Now Playing and the Dock tile on
//! macOS, the media flyout and taskbar thumbnail buttons on Windows, and MPRIS
//! on Linux (taskbar tooltips, the shell's media controls). Commands from
//! those places queue here and run on the next playback tick.
use crate::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_os = "windows")]
use windows as platform;

#[cfg(target_os = "windows")]
pub(crate) use windows::attach_window;

/// How far (seconds) the place may drift from where it should be before the
/// system is told about a seek.
const SEEK_TOLERANCE: f64 = 2.;
/// How often (seconds) the place is refreshed while nothing else changes, for
/// the Dock tile's progress and the flyout's timeline.
const HEARTBEAT: f64 = 5.;

/// The book playing, as the system shows it. Its timeline spans what the
/// app's own player bar spans: the chapter playing, or the whole book
/// without chapters. Times are listening time, so the time left matches the
/// app's countdown: at 2× a 30-minute chapter shows as 15 minutes, and the
/// system's clock ticks at 1× through it. (The app's elapsed time stays in
/// audio time; the system can't show the two apart.)
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NowPlaying {
    pub id: String,
    /// The chapter playing, or the book's title without chapters.
    pub title: String,
    /// The second line: the book's title under a chapter, else the author.
    pub artist: String,
    /// The book's title.
    pub book: String,
    pub author: String,
    pub cover: Option<std::path::PathBuf>,
    /// Listening seconds in the timeline; zero while unknown.
    pub duration: f64,
    /// Listening seconds into the timeline.
    pub position: f64,
    pub playing: bool,
    /// The playback speed, already counted into the times above.
    pub rate: f32,
    /// Where the timeline starts, in seconds into the book.
    pub span_start: f64,
    /// Seconds of the book the timeline spans.
    pub span_length: f64,
    /// macOS: show the cover and progress as the Dock icon.
    pub dock_cover: bool,
}

impl NowPlaying {
    /// Where the timeline is expected to be `elapsed` seconds after this.
    /// It is in listening time, so it moves at 1× whatever the speed.
    pub(super) fn position_after(&self, elapsed: f64) -> f64 {
        if self.playing {
            self.position + elapsed
        } else {
            self.position
        }
    }

    /// Seconds into the book for `listening` seconds into this timeline,
    /// kept within it. Seeks map against what the system was shown, so one
    /// queued as a chapter ends still lands in the chapter it was meant for.
    pub(super) fn book_seconds(&self, listening: f64) -> f64 {
        self.span_start + audio(listening, self.rate).clamp(0., self.span_length)
    }

    /// How far through the timeline, 0 to 1.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(super) fn progress(&self) -> f64 {
        if self.duration > 0. {
            (self.position / self.duration).clamp(0., 1.)
        } else {
            0.
        }
    }

    /// Everything but the place, which moves on its own.
    fn same_item(&self, other: &Self) -> bool {
        self.id == other.id
            && self.title == other.title
            && self.artist == other.artist
            && self.book == other.book
            && self.author == other.author
            && self.cover == other.cover
            && self.playing == other.playing
            && self.rate == other.rate
            && self.span_start == other.span_start
            && self.dock_cover == other.dock_cover
            && (self.duration - other.duration).abs() < 0.5
    }
}

/// `rate` as the times use it: like the app's countdown, a speed that isn't
/// finite or is below 0.1× reads as 1×.
fn speed(rate: f32) -> f64 {
    if rate.is_finite() && rate >= 0.1 {
        f64::from(rate)
    } else {
        1.
    }
}

/// Listening seconds for `audio` seconds of the book at `rate`.
fn listening(audio: f64, rate: f32) -> f64 {
    audio / speed(rate)
}

/// Seconds of the book `listening` seconds take at `rate`.
pub(super) fn audio(listening: f64, rate: f32) -> f64 {
    listening * speed(rate)
}

/// A request from outside the app's windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    Play,
    Pause,
    Toggle,
    /// Seconds of the book to move, back when negative.
    Skip(f64),
    /// The next button, or the previous one: skips or changes chapter, as
    /// chosen in Settings.
    Track {
        forward: bool,
    },
    /// Listening seconds into the timeline the system shows: the chapter
    /// playing, or the whole book without chapters.
    SeekTo(f64),
    /// Bring the app forward.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Raise,
}

static COMMANDS: std::sync::Mutex<Vec<Command>> = std::sync::Mutex::new(Vec::new());

/// Queues `command`; safe from any thread.
pub(crate) fn send(command: Command) {
    if let Ok(mut queue) = COMMANDS.lock() {
        queue.push(command);
    }
}

fn take_commands() -> Vec<Command> {
    COMMANDS
        .lock()
        .map(|mut queue| std::mem::take(&mut *queue))
        .unwrap_or_default()
}

/// What was last sent to the system, and when.
#[derive(Default)]
pub(crate) struct Published {
    shown: Option<(NowPlaying, std::time::Instant)>,
}

impl Published {
    /// Whether `next` should go to the system now, and whether it is a seek.
    fn due(&self, next: &NowPlaying, now: std::time::Instant) -> Option<bool> {
        let Some((shown, at)) = &self.shown else {
            return Some(false);
        };
        let elapsed = now.saturating_duration_since(*at).as_secs_f64();
        let seeked = (shown.position_after(elapsed) - next.position).abs() > SEEK_TOLERANCE;
        if seeked {
            Some(true)
        } else if !shown.same_item(next) || elapsed >= HEARTBEAT {
            Some(false)
        } else {
            None
        }
    }
}

impl Shell {
    /// Tells the system what is playing, when that has changed.
    pub(crate) fn sync_media(&mut self, cx: &mut Context<Self>) {
        let next = self.player.as_ref().map(|active| {
            let author = match &self.account {
                Account::Ready(library) => library
                    .find(&active.asin)
                    .map(|item| item.author_names())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let timeline = active.timeline();
            let (title, artist) = match timeline.chapter.clone() {
                Some((_, name)) => (name, active.title.clone()),
                None => (active.title.clone(), author.clone()),
            };
            let rate = active.player.rate();
            let into = (timeline.position - timeline.start).clamp(0., timeline.length());
            NowPlaying {
                id: active.asin.to_string(),
                title,
                artist,
                book: active.title.clone(),
                author,
                cover: self.covers.get(&active.asin).cloned(),
                duration: listening(timeline.length(), rate),
                position: listening(into, rate),
                playing: active.player.is_playing(),
                rate,
                span_start: timeline.start,
                span_length: timeline.length(),
                dock_cover: self.prefs.dock_cover,
            }
        });
        #[cfg(target_os = "windows")]
        windows::set_controls(
            self.player
                .as_ref()
                .and_then(|active| active.player.system_controls()),
        );
        let Some(next) = next else {
            if self.media.shown.take().is_some() {
                platform::clear();
                #[cfg(target_os = "macos")]
                macos::set_dock_menu(None, cx);
            }
            return;
        };
        let now = std::time::Instant::now();
        let Some(seeked) = self.media.due(&next, now) else {
            return;
        };
        #[cfg(target_os = "macos")]
        if self
            .media
            .shown
            .as_ref()
            .is_none_or(|(shown, _)| shown.book != next.book || shown.playing != next.playing)
        {
            macos::set_dock_menu(Some(&next), cx);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = cx;
        platform::update(&next, seeked);
        self.media.shown = Some((next, now));
    }

    /// Runs what the system's controls asked for since the last tick.
    pub(crate) fn run_media_commands(&mut self, cx: &mut Context<Self>) {
        for command in take_commands() {
            self.run_media_command(command, cx);
        }
    }

    pub(crate) fn run_media_command(&mut self, command: Command, cx: &mut Context<Self>) {
        let playing = self
            .player
            .as_ref()
            .is_some_and(|active| active.player.is_playing());
        match command {
            Command::Play if !playing => self.toggle_playback(cx),
            Command::Pause if playing => self.toggle_playback(cx),
            Command::Toggle => self.toggle_playback(cx),
            Command::Skip(seconds) => self.skip(seconds, cx),
            Command::Track { forward } => {
                // Without chapters to move between, the buttons still skip.
                let chapters = self
                    .player
                    .as_ref()
                    .is_some_and(|active| active.chapters.len() > 1);
                match self.prefs.track_buttons {
                    backend::TrackButtons::Chapter if chapters => self.step_chapter(forward, cx),
                    _ => self.skip(if forward { 30. } else { -30. }, cx),
                }
            }
            Command::SeekTo(seconds) => {
                let Some(active) = &self.player else { return };
                let duration = active.player.duration();
                if let Some((shown, _)) = &self.media.shown
                    && shown.id == active.asin.as_str()
                    && seconds.is_finite()
                    && duration > 0.
                    && shown.span_length > 0.
                {
                    let book = shown.book_seconds(seconds);
                    self.seek_fraction((book / duration) as f32, cx);
                }
            }
            Command::Raise => {
                self.show_main_window(cx);
                cx.activate(true);
            }
            Command::Play | Command::Pause => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(position: f64, playing: bool) -> NowPlaying {
        NowPlaying {
            id: "B1".into(),
            title: "Book".into(),
            artist: "Author".into(),
            book: "Book".into(),
            author: "Author".into(),
            cover: None,
            duration: 600.,
            position,
            playing,
            rate: 1.,
            span_start: 0.,
            span_length: 600.,
            dock_cover: false,
        }
    }

    #[test]
    fn publishes_changes_seeks_and_a_heartbeat_but_not_every_tick() {
        let start = std::time::Instant::now();
        let mut published = Published::default();
        assert_eq!(published.due(&book(10., true), start), Some(false));
        published.shown = Some((book(10., true), start));
        let later = start + std::time::Duration::from_secs(1);
        // Playing on as expected: nothing to say.
        assert_eq!(published.due(&book(11., true), later), None);
        // A jump is a seek.
        assert_eq!(published.due(&book(40., true), later), Some(true));
        // Pausing is a change.
        assert_eq!(published.due(&book(11., false), later), Some(false));
        // The heartbeat refreshes the place.
        let beat = start + std::time::Duration::from_secs(5);
        assert_eq!(published.due(&book(15., true), beat), Some(false));
    }

    #[test]
    fn the_timeline_counts_listening_time_at_the_speed_playing() {
        // At 2× a ten-minute chapter is five minutes away, and the system's
        // clock moves at 1× through it.
        assert_eq!(listening(600., 2.), 300.);
        assert_eq!(listening(600., 0.5), 1200.);
        // A seek in the menu bar maps back to the book.
        assert_eq!(audio(150., 2.), 300.);
        let fast = NowPlaying {
            rate: 2.,
            ..book(100., true)
        };
        assert_eq!(fast.position_after(10.), 110.);
        // A damaged speed reads as 1×, as in the app's countdown.
        assert_eq!(listening(600., f32::NAN), 600.);
        assert_eq!(listening(600., 0.), 600.);
    }

    #[test]
    fn seeks_map_back_to_the_book_through_the_chapter_shown() {
        // A ten-minute chapter starting 20 minutes in, at 2×: the system
        // shows it as five minutes long.
        let chapter = NowPlaying {
            rate: 2.,
            span_start: 1200.,
            span_length: 600.,
            duration: 300.,
            ..book(0., true)
        };
        // Halfway along the system's bar is halfway through the chapter.
        assert_eq!(chapter.book_seconds(150.), 1500.);
        // Past either end stays within the chapter shown.
        assert_eq!(chapter.book_seconds(-5.), 1200.);
        assert_eq!(chapter.book_seconds(900.), 1800.);
    }

    #[test]
    fn commands_queue_until_taken() {
        let _ = take_commands();
        send(Command::Skip(30.));
        send(Command::Toggle);
        assert_eq!(take_commands(), vec![Command::Skip(30.), Command::Toggle]);
        assert!(take_commands().is_empty());
    }
}
