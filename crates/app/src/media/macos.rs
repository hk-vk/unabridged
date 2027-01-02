//! macOS: Now Playing (Control Center, media keys), a Dock tile showing the
//! cover with the book's progress, and play controls in the Dock menu.
use super::{Command, NowPlaying};
use std::ffi::{CString, c_char};

unsafe extern "C" {
    fn ba_media_start(on_command: extern "C" fn(i32, f64));
    fn ba_media_update(
        title: *const c_char,
        artist: *const c_char,
        album: *const c_char,
        album_artist: *const c_char,
        cover: *const c_char,
        duration: f64,
        position: f64,
        rate: f64,
        playing: bool,
        dock_cover: bool,
        dock_progress: f64,
        dock_length: f64,
    );
    fn ba_media_clear();
}

extern "C" fn on_command(kind: i32, value: f64) {
    let command = match kind {
        0 => Command::Play,
        1 => Command::Pause,
        2 => Command::Toggle,
        3 => Command::Skip(value),
        4 => Command::SeekTo(value),
        5 => Command::Track { forward: true },
        6 => Command::Track { forward: false },
        _ => return,
    };
    super::send(command);
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

pub(super) fn update(now: &NowPlaying, _seeked: bool) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    // SAFETY: registers a plain function; called on the main thread.
    STARTED.call_once(|| unsafe { ba_media_start(on_command) });
    let title = c_string(&now.title);
    let artist = c_string(&now.artist);
    let album = c_string(&now.book);
    let album_artist = c_string(&now.author);
    let cover = now
        .cover
        .as_ref()
        .map(|path| c_string(&path.to_string_lossy()));
    // SAFETY: the strings outlive the call, which copies them; main thread.
    unsafe {
        ba_media_update(
            title.as_ptr(),
            artist.as_ptr(),
            album.as_ptr(),
            album_artist.as_ptr(),
            cover
                .as_ref()
                .map_or(std::ptr::null(), |cover| cover.as_ptr()),
            now.duration,
            now.position,
            // The times are listening time, so they tick at 1× at any speed.
            1.,
            now.playing,
            now.dock_cover,
            now.progress(),
            now.duration,
        );
    }
}

pub(super) fn clear() {
    // SAFETY: no arguments; main thread.
    unsafe { ba_media_clear() };
}

/// The Dock menu's play controls, or none when nothing is loaded.
pub(super) fn set_dock_menu(now: Option<&NowPlaying>, cx: &mut gpui_kit::App) {
    use gpui_kit::MenuItem;
    let Some(now) = now else {
        cx.set_dock_menu(Vec::new());
        return;
    };
    cx.set_dock_menu(vec![
        MenuItem::action(now.book.clone(), gpui_kit::NoAction).disabled(true),
        MenuItem::separator(),
        MenuItem::action(
            if now.playing { "Pause" } else { "Play" },
            crate::DockTogglePlayback,
        ),
        MenuItem::action("Back 30 Seconds", crate::DockSkipBack),
        MenuItem::action("Forward 30 Seconds", crate::DockSkipForward),
    ]);
}
