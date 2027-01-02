//! Linux: MPRIS, which desktop shells read for their media controls and
//! taskbars for the controls in a task's hover tooltip (KDE Plasma, and
//! GNOME through its media notification).
use super::{Command, NowPlaying};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};
use zbus::{
    interface,
    object_server::SignalEmitter,
    zvariant::{ObjectPath, OwnedValue, Value},
};

const NAME: &str = "org.mpris.MediaPlayer2.unabridged";
const PATH: &str = "/org/mpris/MediaPlayer2";
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

enum Message {
    Update(NowPlaying, bool),
    Clear,
}

/// What the bus reads, and when it was set, to work out the place between
/// updates.
#[derive(Default)]
struct Shared {
    now: Option<(NowPlaying, Instant)>,
}

type SharedState = Arc<Mutex<Shared>>;

thread_local! {
    static SENDER: Option<mpsc::Sender<Message>> = start();
}

/// Serves MPRIS from its own thread, so the bus never holds up the window.
fn start() -> Option<mpsc::Sender<Message>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("mpris".into())
        .spawn(move || {
            if let Err(error) = serve(receiver) {
                eprintln!("Media controls are unavailable: {error}");
            }
        })
        .ok()?;
    Some(sender)
}

fn post(message: Message) {
    SENDER.with(|sender| {
        if let Some(sender) = sender {
            let _ = sender.send(message);
        }
    });
}

pub(super) fn update(now: &NowPlaying, seeked: bool) {
    post(Message::Update(now.clone(), seeked));
}

pub(super) fn clear() {
    post(Message::Clear);
}

fn serve(receiver: mpsc::Receiver<Message>) -> zbus::Result<()> {
    let shared = SharedState::default();
    let connection = zbus::blocking::connection::Builder::session()?
        .serve_at(PATH, Root)?
        .serve_at(
            PATH,
            Player {
                shared: shared.clone(),
            },
        )?
        .build()?;
    // A second copy of the app takes a name of its own.
    let instance = format!("{NAME}.instance{}", std::process::id());
    let mut owned: Option<String> = None;
    let player = connection.object_server().interface::<_, Player>(PATH)?;
    for message in receiver {
        let (next, seeked) = match message {
            Message::Update(now, seeked) => (Some(now), seeked),
            Message::Clear => (None, false),
        };
        let before = shared.lock().ok().and_then(|shared| shared.now.clone());
        if let Ok(mut shared) = shared.lock() {
            shared.now = next.clone().map(|now| (now, Instant::now()));
        }
        match (&next, &owned) {
            (Some(_), None) => {
                owned = [NAME.to_owned(), instance.clone()]
                    .into_iter()
                    .find(|name| connection.request_name(name.as_str()).is_ok());
            }
            (None, Some(name)) => {
                let _ = connection.release_name(name.as_str());
                owned = None;
                continue;
            }
            _ => {}
        }
        let emitter = player.signal_emitter();
        let iface = player.get();
        zbus::block_on(async {
            let before = before.as_ref().map(|(now, _)| now);
            let changed = |same: fn(&NowPlaying, &NowPlaying) -> bool| match (before, &next) {
                (Some(before), Some(next)) => !same(before, next),
                (None, None) => false,
                _ => true,
            };
            if changed(|a, b| a.playing == b.playing) {
                let _ = iface.playback_status_changed(emitter).await;
            }
            if changed(|a, b| {
                a.id == b.id
                    && a.title == b.title
                    && a.artist == b.artist
                    && a.book == b.book
                    && a.author == b.author
                    && a.cover == b.cover
                    && a.span_start == b.span_start
                    && (a.duration - b.duration).abs() < 0.5
            }) {
                let _ = iface.metadata_changed(emitter).await;
            }
            if seeked && let Some(next) = &next {
                let _ = Player::seeked(emitter, micros(next.position)).await;
            }
        });
    }
    Ok(())
}

fn micros(seconds: f64) -> i64 {
    (seconds.max(0.) * 1_000_000.) as i64
}

fn value<'a>(value: impl Into<Value<'a>>) -> Option<OwnedValue> {
    OwnedValue::try_from(value.into()).ok()
}

/// `org.mpris.MediaPlayer2`: the app itself.
struct Root;

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        super::send(Command::Raise);
    }
    fn quit(&self) {}
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> String {
        "Unabridged".into()
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> String {
        "unabridged".into()
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// `org.mpris.MediaPlayer2.Player`: the book playing. Next and previous
/// skip or change chapter, as chosen in Settings.
struct Player {
    shared: SharedState,
}

impl Player {
    fn now(&self) -> Option<(NowPlaying, Instant)> {
        self.shared
            .lock()
            .ok()
            .and_then(|shared| shared.now.clone())
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        super::send(Command::Track { forward: true });
    }
    fn previous(&self) {
        super::send(Command::Track { forward: false });
    }
    fn pause(&self) {
        super::send(Command::Pause);
    }
    fn play_pause(&self) {
        super::send(Command::Toggle);
    }
    fn stop(&self) {
        super::send(Command::Pause);
    }
    fn play(&self) {
        super::send(Command::Play);
    }
    /// `offset` is in microseconds of the timeline shown, which is listening
    /// time: at 2× ten seconds of it is twenty of the book.
    fn seek(&self, offset: i64) {
        let rate = self.now().map_or(1., |(now, _)| now.rate);
        super::send(Command::Skip(super::audio(
            offset as f64 / 1_000_000.,
            rate,
        )));
    }
    /// Ignored for a chapter no longer playing, or a place outside it, as
    /// the spec asks.
    fn set_position(&self, track: ObjectPath<'_>, position: i64) {
        let seconds = position as f64 / 1_000_000.;
        if self.now().is_some_and(|(now, _)| {
            track.as_str() == track_id(&now.id, now.span_start)
                && seconds >= 0.
                && seconds <= now.duration
        }) {
            super::send(Command::SeekTo(seconds));
        }
    }
    fn open_uri(&self, _uri: String) {}

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> String {
        match self.now() {
            Some((now, _)) if now.playing => "Playing",
            Some(_) => "Paused",
            None => "Stopped",
        }
        .into()
    }
    /// The times are listening time, so they move at 1× at any speed.
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let mut metadata = HashMap::new();
        let Some((now, _)) = self.now() else {
            if let Some(track) = ObjectPath::try_from(NO_TRACK).ok().and_then(value) {
                metadata.insert("mpris:trackid".into(), track);
            }
            return metadata;
        };
        let id = track_id(&now.id, now.span_start);
        let entries = [
            (
                "mpris:trackid",
                ObjectPath::try_from(id.as_str()).ok().and_then(value),
            ),
            ("xesam:title", value(now.title.as_str())),
            (
                "xesam:artist",
                (!now.artist.is_empty())
                    .then(|| value(vec![now.artist.as_str()]))
                    .flatten(),
            ),
            (
                "xesam:album",
                (!now.book.is_empty())
                    .then(|| value(now.book.as_str()))
                    .flatten(),
            ),
            (
                "xesam:albumArtist",
                (!now.author.is_empty())
                    .then(|| value(vec![now.author.as_str()]))
                    .flatten(),
            ),
            (
                "mpris:length",
                (now.duration > 0.)
                    .then(|| value(micros(now.duration)))
                    .flatten(),
            ),
            (
                "mpris:artUrl",
                now.cover
                    .as_ref()
                    .and_then(|path| value(format!("file://{}", path.display()))),
            ),
        ];
        for (key, entry) in entries {
            if let Some(entry) = entry {
                metadata.insert(key.into(), entry);
            }
        }
        metadata
    }
    /// Microseconds into the timeline shown, moving on from the last update.
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.now().map_or(0, |(now, at)| {
            let position = now.position_after(at.elapsed().as_secs_f64());
            // Not past the end while the next chapter is on its way.
            micros(if now.duration > 0. {
                position.min(now.duration)
            } else {
                position
            })
        })
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }
    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

/// A D-Bus object path for the book `id` (an ASIN: letters and digits).
/// One track per chapter, named by the book and where the chapter starts, so
/// a client sees a new track at each chapter and drops a stale seek.
fn track_id(id: &str, span_start: f64) -> String {
    let safe: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let start = (span_start.max(0.) * 1000.) as u64;
    format!("/org/unabridged/book/{safe}/{start}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_ids_are_valid_object_paths() {
        assert!(ObjectPath::try_from(track_id("B0D1X2Y3Z4", 0.).as_str()).is_ok());
        assert!(ObjectPath::try_from(track_id("weird id/..", 1234.5).as_str()).is_ok());
        // Each chapter is its own track.
        assert_ne!(track_id("B0D1X2Y3Z4", 0.), track_id("B0D1X2Y3Z4", 600.));
    }
}
